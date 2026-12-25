//! Native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango Service Deck overlay.

mod deck;
mod render;

use calloop::{EventLoop, LoopHandle};
use calloop_wayland_source::WaylandSource;
use menu_core::draw::{present_shm, Rect};
use menu_core::input::TextInput;
use menu_core::sys::{cleanup_pid, install_term_handler, toggle_existing, wl_copy_text, wl_paste_text};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm, registry_handlers,
};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface};
use wayland_client::{Connection, QueueHandle};

use crate::deck::{
    fetch_status, notify, open_logs, run_group_action, run_service_action, DeckStatus, FlatService,
    WL_COPY, WL_PASTE,
};
use crate::render::{render, visible_capacity, HitRegions, RenderState};

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    loop_handle: LoopHandle<'static, App>,

    width: u32,
    height: u32,
    scale: i32,
    configured: bool,
    dirty: bool,
    exit: bool,
    had_focus: bool,
    dirty_bounds: Option<Rect>,

    input: TextInput,
    modifiers: Modifiers,

    status: DeckStatus,
    all_services: Vec<FlatService>,
    active_tab: usize,
    visible: Vec<FlatService>,
    selected: usize,
    scroll: usize,
    hovered_row: Option<usize>,
    hover_pos: Option<(f64, f64)>,
    banner: Option<(String, bool)>,

    hits: HitRegions,
}

impl App {
    fn reload(&mut self, keep_idx: Option<usize>) {
        match fetch_status() {
            Ok(st) => {
                self.all_services.clear();
                for grp in &st.groups {
                    for svc in &grp.services {
                        let search_text = format!(
                            "{} {} {} {} {}",
                            svc.name,
                            svc.id,
                            grp.name,
                            svc.scope,
                            svc.status_label()
                        )
                        .to_lowercase();
                        self.all_services.push(FlatService {
                            group_id: grp.id.clone(),
                            group_name: grp.name.clone(),
                            svc: svc.clone(),
                            search_text,
                        });
                    }
                }
                if self.active_tab > st.groups.len() {
                    self.active_tab = 0;
                }
                self.status = st;
            }
            Err(e) => {
                self.banner = Some((e, true));
            }
        }
        self.refilter(keep_idx);
    }

    fn refilter(&mut self, keep_idx: Option<usize>) {
        let q = self.input.text.trim().to_lowercase();
        let tab_gid = if self.active_tab > 0 {
            self.status.groups.get(self.active_tab - 1).map(|g| g.id.as_str())
        } else {
            None
        };
        self.visible = self
            .all_services
            .iter()
            .filter(|item| {
                tab_gid.is_none_or(|gid| item.group_id == gid)
                    && (q.is_empty() || item.search_text.contains(&q))
            })
            .cloned()
            .collect();
        let len = self.visible.len();
        if len == 0 {
            self.selected = 0;
            self.scroll = 0;
        } else {
            self.selected = keep_idx.unwrap_or(0).min(len - 1);
            let cap = visible_capacity();
            if self.selected < self.scroll {
                self.scroll = self.selected;
            } else if self.selected >= self.scroll + cap {
                self.scroll = self.selected + 1 - cap;
            }
        }
        self.dirty = true;
    }

    fn switch_tab(&mut self, tab: usize) {
        let count = self.status.groups.len() + 1;
        self.active_tab = tab % count;
        self.refilter(None);
    }

    fn move_sel(&mut self, delta: isize) {
        let len = self.visible.len();
        if len == 0 {
            return;
        }
        let cap = visible_capacity();
        self.selected = (self.selected as isize + delta).clamp(0, (len - 1) as isize) as usize;
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + cap {
            self.scroll = self.selected + 1 - cap;
        }
        self.dirty = true;
    }

    fn scroll_wheel(&mut self, delta: isize) {
        let len = self.visible.len();
        let cap = visible_capacity();
        if len <= cap {
            return;
        }
        self.scroll = (self.scroll as isize + delta).clamp(0, (len - cap) as isize) as usize;
        if self.selected < self.scroll {
            self.selected = self.scroll;
        } else if self.selected >= self.scroll + cap {
            self.selected = self.scroll + cap - 1;
        }
        self.dirty = true;
    }

    fn exec_service(&mut self, idx: usize, action: &str) {
        let Some(item) = self.visible.get(idx).cloned() else {
            return;
        };
        let svc = &item.svc;
        if action == "logs" {
            open_logs(&svc.scope, &svc.id);
            self.exit = true;
            return;
        }
        if !svc.is_installed && !(action == "stop" && svc.is_active) {
            self.banner = Some((format!("{} is not installed", svc.display_name()), true));
            self.dirty = true;
            return;
        }
        match run_service_action(&svc.scope, &svc.id, action) {
            Ok(()) => {
                let msg = format!("{}: {}", action.to_uppercase(), svc.display_name());
                notify("Service Deck", &msg, false);
                self.banner = Some((msg, false));
                self.reload(Some(idx));
            }
            Err(e) => {
                notify("Service Deck", &e, true);
                self.banner = Some((e, true));
                self.dirty = true;
            }
        }
    }

    fn toggle_service(&mut self, idx: usize) {
        let Some(item) = self.visible.get(idx) else {
            return;
        };
        let act = if item.svc.is_active { "stop" } else { "start" };
        self.exec_service(idx, act);
    }

    fn toggle_enable(&mut self, idx: usize) {
        let Some(item) = self.visible.get(idx) else {
            return;
        };
        if !item.svc.can_toggle_enable() {
            self.banner = Some((
                format!("{} is {} (managed declaratively)", item.svc.display_name(), item.svc.unit_state),
                true,
            ));
            self.dirty = true;
            return;
        }
        let act = if item.svc.is_enabled { "disable" } else { "enable" };
        self.exec_service(idx, act);
    }

    fn exec_group(&mut self, action: &str) {
        if self.active_tab == 0 {
            return;
        }
        let Some(grp) = self.status.groups.get(self.active_tab - 1).cloned() else {
            return;
        };
        match run_group_action(&grp.id, action) {
            Ok(()) => {
                let pretty = action.replace("_all", "").to_uppercase();
                let msg = format!("{pretty} ALL: {}", grp.name);
                notify("Service Deck", &msg, false);
                self.banner = Some((msg, false));
                self.reload(Some(self.selected));
            }
            Err(e) => {
                notify("Service Deck", &e, true);
                self.banner = Some((e, true));
                self.dirty = true;
            }
        }
    }

    fn draw(&mut self, _qh: &QueueHandle<Self>) {
        if !self.configured {
            return;
        }
        let st = RenderState {
            width: self.width as f64,
            height: self.height as f64,
            input: &self.input,
            groups: &self.status.groups,
            total_active: self.status.total_active,
            total_services: self.status.total_services,
            active_tab: self.active_tab,
            visible: &self.visible,
            selected: self.selected,
            scroll: self.scroll,
            hovered_row: self.hovered_row,
            hover_pos: self.hover_pos,
            banner: self.banner.as_ref(),
        };
        if let Some(hits) = present_shm(
            &mut self.pool,
            self.layer.wl_surface(),
            self.width,
            self.height,
            self.scale,
            &mut self.dirty_bounds,
            |cr| render(cr, &st),
        ) {
            self.hits = hits;
            self.dirty = false;
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, f: i32) {
        if self.scale != f {
            self.scale = f;
            self.dirty_bounds = None;
            self.dirty = true;
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        if self.dirty {
            self.draw(qh);
        }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output_state }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) { self.exit = true; }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &LayerSurface, cfg: LayerSurfaceConfigure, _: u32) {
        self.width = cfg.new_size.0.max(780);
        self.height = cfg.new_size.1.max(600);
        self.dirty_bounds = None;
        self.configured = true;
        self.dirty = true;
        self.draw(qh);
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seat_state }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard && self.keyboard.is_none() {
            let qh_rep = qh.clone();
            self.keyboard = self
                .seat_state
                .get_keyboard_with_repeat(
                    qh,
                    &seat,
                    None,
                    self.loop_handle.clone(),
                    Box::new(move |app, _kbd, ev| {
                        app.handle_key(&qh_rep, ev, true);
                    }),
                )
                .ok();
        }
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard { if let Some(kb) = self.keyboard.take() { kb.release(); } }
        if cap == Capability::Pointer { if let Some(p) = self.pointer.take() { p.release(); } }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        self.had_focus = true;
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        if self.had_focus {
            self.exit = true;
        }
    }

    fn press_key(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, ev: KeyEvent) {
        self.handle_key(qh, ev, false);
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: u32) {
        self.modifiers = m;
    }
}

impl App {
    fn handle_key(&mut self, qh: &QueueHandle<Self>, ev: KeyEvent, is_repeat: bool) {
        let ks = ev.keysym;
        let (ctrl, alt, sup, shift) = (self.modifiers.ctrl, self.modifiers.alt, self.modifiers.logo, self.modifiers.shift);

        if ks == Keysym::Escape || (sup && matches!(ks, Keysym::s | Keysym::S)) {
            if !is_repeat { self.exit = true; }
            return;
        }
        if ks == Keysym::Tab {
            if !is_repeat {
                self.switch_tab(self.active_tab + 1);
                self.draw(qh);
            }
            return;
        }
        if ks == Keysym::ISO_Left_Tab {
            if !is_repeat {
                let count = self.status.groups.len() + 1;
                self.switch_tab((self.active_tab + count - 1) % count);
                self.draw(qh);
            }
            return;
        }
        if alt && !ctrl && !sup {
            if is_repeat { return; }
            let num_tab = match ks {
                Keysym::_1 => Some(0),
                Keysym::_2 => Some(1),
                Keysym::_3 => Some(2),
                Keysym::_4 => Some(3),
                Keysym::_5 => Some(4),
                Keysym::_6 => Some(5),
                Keysym::_7 => Some(6),
                Keysym::_8 => Some(7),
                Keysym::_9 => Some(8),
                _ => None,
            };
            if let Some(t) = num_tab {
                if t <= self.status.groups.len() {
                    self.switch_tab(t);
                    self.draw(qh);
                }
                return;
            }
            match ks {
                Keysym::r | Keysym::R => { self.exec_service(self.selected, "restart"); self.draw(qh); return; }
                Keysym::e | Keysym::E => { self.toggle_enable(self.selected); self.draw(qh); return; }
                Keysym::l | Keysym::L => { self.exec_service(self.selected, "logs"); return; }
                _ => {}
            }
        }
        if ks == Keysym::F5 || (ctrl && !alt && !sup && matches!(ks, Keysym::r | Keysym::R)) {
            if !is_repeat {
                self.banner = Some(("Refreshed".into(), false));
                self.reload(Some(self.selected));
                self.draw(qh);
            }
            return;
        }

        if ks == Keysym::Down || (ctrl && !alt && !sup && matches!(ks, Keysym::j | Keysym::J | Keysym::n | Keysym::N)) {
            self.move_sel(1);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Up || (ctrl && !alt && !sup && matches!(ks, Keysym::k | Keysym::K | Keysym::p | Keysym::P)) {
            self.move_sel(-1);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Page_Down || (ctrl && !alt && !sup && matches!(ks, Keysym::f | Keysym::F | Keysym::d | Keysym::D)) {
            self.move_sel(6);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Page_Up || (ctrl && !alt && !sup && matches!(ks, Keysym::b | Keysym::B | Keysym::u | Keysym::U)) {
            self.move_sel(-6);
            self.draw(qh);
            return;
        }
        if matches!(ks, Keysym::Return | Keysym::KP_Enter) {
            if !is_repeat {
                self.toggle_service(self.selected);
                self.draw(qh);
            }
            return;
        }

        let mut changed = false;
        if ctrl && !alt && !sup {
            match ks {
                Keysym::a | Keysym::A => { self.input.select_all(); self.dirty = true; }
                Keysym::c | Keysym::C if !is_repeat => {
                    if let Some((s, e)) = self.input.selection() {
                        wl_copy_text(WL_COPY, &self.input.text[s..e]);
                    }
                }
                Keysym::x | Keysym::X if !is_repeat => {
                    if let Some((s, e)) = self.input.selection() {
                        wl_copy_text(WL_COPY, &self.input.text[s..e]);
                        self.input.delete_selection();
                        changed = true;
                    }
                }
                Keysym::v | Keysym::V if !is_repeat => {
                    if let Some(clip) = wl_paste_text(WL_PASTE) {
                        self.input.insert_str(&clip.replace(['\r', '\n'], " "));
                        changed = true;
                    }
                }
                Keysym::w | Keysym::W | Keysym::BackSpace => {
                    self.input.delete_word_backward();
                    changed = true;
                }
                _ => {}
            }
        } else {
            match ks {
                Keysym::BackSpace => { self.input.backspace(); changed = true; }
                Keysym::Delete => { self.input.delete_forward(); changed = true; }
                Keysym::Left => { self.input.move_left(shift); self.dirty = true; }
                Keysym::Right => { self.input.move_right(shift); self.dirty = true; }
                Keysym::Home => { self.input.move_home(shift); self.dirty = true; }
                Keysym::End => { self.input.move_end(shift); self.dirty = true; }
                _ => {
                    if !alt && !sup {
                        if let Some(utf8) = ev.utf8 {
                            let clean: String = utf8.chars().filter(|c| !c.is_control()).collect();
                            if !clean.is_empty() {
                                self.input.insert_str(&clean);
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
        if changed {
            self.refilter(None);
        }
        if self.dirty {
            self.draw(qh);
        }
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            let (x, y) = ev.position;
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    self.hover_pos = Some((x, y));
                    let nr = self.hits.rows.iter().find(|r| r.rect.contains(x, y)).map(|r| r.idx);
                    self.hovered_row = nr;
                    self.dirty = true;
                }
                PointerEventKind::Leave { .. } => {
                    self.hover_pos = None;
                    self.hovered_row = None;
                    self.dirty = true;
                }
                PointerEventKind::Press { button, .. } => {
                    if !self.hits.panel.contains(x, y) {
                        self.exit = true;
                        return;
                    }
                    if button != BTN_LEFT {
                        continue;
                    }
                    if let Some((tab_idx, _)) = self.hits.tabs.iter().find(|(_, r)| r.contains(x, y)).copied() {
                        self.switch_tab(tab_idx);
                        continue;
                    }
                    if self.hits.refresh_btn.contains(x, y) {
                        self.banner = Some(("Refreshed".into(), false));
                        self.reload(Some(self.selected));
                        continue;
                    }
                    if self.hits.grp_start.is_some_and(|r| r.contains(x, y)) {
                        self.exec_group("start_all");
                        continue;
                    }
                    if self.hits.grp_stop.is_some_and(|r| r.contains(x, y)) {
                        self.exec_group("stop_all");
                        continue;
                    }
                    if self.hits.grp_restart.is_some_and(|r| r.contains(x, y)) {
                        self.exec_group("restart_all");
                        continue;
                    }
                    if let Some(rh) = self.hits.rows.iter().find(|r| r.rect.contains(x, y)).cloned() {
                        self.selected = rh.idx;
                        if rh.toggle_btn.is_some_and(|b| b.contains(x, y)) {
                            self.toggle_service(rh.idx);
                        } else if rh.restart_btn.is_some_and(|b| b.contains(x, y)) {
                            self.exec_service(rh.idx, "restart");
                        } else if rh.auto_btn.is_some_and(|b| b.contains(x, y)) {
                            self.toggle_enable(rh.idx);
                        } else if rh.logs_btn.contains(x, y) {
                            self.exec_service(rh.idx, "logs");
                            return;
                        } else {
                            self.dirty = true;
                        }
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    if vertical.discrete > 0 || vertical.absolute > 0.0 {
                        self.scroll_wheel(2);
                    } else if vertical.discrete < 0 || vertical.absolute < 0.0 {
                        self.scroll_wheel(-2);
                    }
                }
                _ => {}
            }
        }
        if self.dirty && !self.exit {
            self.draw(qh);
        }
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm { &mut self.shm }
}

delegate_compositor!(App);
delegate_output!(App);
delegate_shm!(App);
delegate_seat!(App);
delegate_keyboard!(App);
delegate_pointer!(App);
delegate_layer!(App);
delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry_state }
    registry_handlers![OutputState, SeatState];
}

fn main() {
    if toggle_existing("service-deck-menu") {
        return;
    }

    let conn = Connection::connect_to_env().expect("failed to connect to Wayland");
    let (globals, event_queue) = registry_queue_init(&conn).expect("failed to init globals");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor unavailable");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("wlr-layer-shell unavailable");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm unavailable");
    let pool = SlotPool::new(3440 * 1440 * 4, &shm).expect("failed to create shm pool");

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("service-deck-menu"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let mut event_loop: EventLoop<App> = EventLoop::try_new().expect("failed to create calloop");
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue)
        .insert(loop_handle.clone())
        .expect("failed to insert wayland source");
    install_term_handler(&loop_handle, |app: &mut App| app.exit = true);

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        layer,
        keyboard: None,
        pointer: None,
        loop_handle,
        width: 0,
        height: 0,
        scale: 1,
        configured: false,
        dirty: true,
        exit: false,
        had_focus: false,
        dirty_bounds: None,
        input: TextInput::default(),
        modifiers: Modifiers::default(),
        status: DeckStatus::default(),
        all_services: Vec::new(),
        active_tab: 0,
        visible: Vec::new(),
        selected: 0,
        scroll: 0,
        hovered_row: None,
        hover_pos: None,
        banner: None,
        hits: HitRegions::default(),
    };
    app.reload(None);

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() {
            break;
        }
    }

    cleanup_pid("service-deck-menu");
}
