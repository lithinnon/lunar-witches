//! Native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango instant Quick Menu & App Launcher.

mod desktop;
mod icons;
mod quick;
mod render;

use std::collections::HashMap;
use std::env;
use std::thread;

use calloop::channel::{self, Sender};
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

use crate::desktop::{launch_app, load_apps, load_frecency, score_app, AppEntry};
use crate::icons::IconCache;
use crate::quick::{
    build_quick_entries, probe_quick_states, run_quick_action, spawn_detached, QuickAction,
    QuickEntry,
};
use crate::render::{render, visible_capacity, HitRegions, Mode, RenderState};

const MAX_APPS_RENDER: usize = 80;
const WL_COPY: &str = env!("WL_COPY_BIN");
const WL_PASTE: &str = env!("WL_PASTE_BIN");

enum BgMsg {
    QuickStates(HashMap<&'static str, String>),
    AppsLoaded(Vec<AppEntry>),
}

#[derive(Default)]
struct PageState {
    input: TextInput,
    selected: usize,
    scroll: usize,
}

struct PendingConfirm {
    label: String,
    cmd: Vec<String>,
}

enum PostAction {
    Quick(QuickAction),
    Cmd(Vec<String>),
    App(AppEntry),
}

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

    mode: Mode,
    quick_page: PageState,
    apps_page: PageState,
    modifiers: Modifiers,

    quick_entries: Vec<QuickEntry>,
    quick_visible: Vec<QuickEntry>,
    apps: Vec<AppEntry>,
    apps_loaded: bool,
    apps_visible: Vec<AppEntry>,
    apps_total: usize,
    frecency: HashMap<String, i64>,

    icons: IconCache,
    hits: HitRegions,
    hover_pos: Option<(f64, f64)>,
    hovered_row: Option<usize>,
    pending_confirm: Option<PendingConfirm>,
    post_action: Option<PostAction>,
    tx: Sender<BgMsg>,
}

impl App {
    fn page(&self) -> &PageState {
        match self.mode {
            Mode::Quick => &self.quick_page,
            Mode::Apps => &self.apps_page,
        }
    }

    fn page_mut(&mut self) -> &mut PageState {
        match self.mode {
            Mode::Quick => &mut self.quick_page,
            Mode::Apps => &mut self.apps_page,
        }
    }

    fn refilter_quick(&mut self, keep_idx: Option<usize>) {
        let q = self.quick_page.input.text.trim().to_lowercase();
        let tokens: Vec<&str> = q.split_whitespace().collect();
        self.quick_visible = self
            .quick_entries
            .iter()
            .filter(|e| {
                if tokens.is_empty() {
                    return true;
                }
                let hay = format!("{} {} {} {}", e.cat, e.label, e.keywords, e.state).to_lowercase();
                tokens.iter().all(|t| hay.contains(t))
            })
            .cloned()
            .collect();
        let len = self.quick_visible.len();
        if len == 0 {
            self.quick_page.selected = 0;
            self.quick_page.scroll = 0;
        } else {
            self.quick_page.selected = keep_idx.unwrap_or(0).min(len - 1);
            let cap = visible_capacity(Mode::Quick);
            if self.quick_page.selected < self.quick_page.scroll {
                self.quick_page.scroll = self.quick_page.selected;
            } else if self.quick_page.selected >= self.quick_page.scroll + cap {
                self.quick_page.scroll = self.quick_page.selected + 1 - cap;
            }
        }
        self.dirty = true;
    }

    fn refilter_apps(&mut self) {
        let q = self.apps_page.input.text.trim().to_lowercase();
        let tokens: Vec<&str> = q.split_whitespace().collect();
        let mut scored: Vec<((i32, i64, String), &AppEntry)> = self
            .apps
            .iter()
            .filter_map(|a| score_app(a, &tokens, &self.frecency).map(|s| (s, a)))
            .collect();
        scored.sort_by(|a, b| a.0.cmp(&b.0));
        self.apps_total = scored.len();
        self.apps_visible = scored
            .into_iter()
            .take(MAX_APPS_RENDER)
            .map(|(_, a)| a.clone())
            .collect();
        self.apps_page.selected = 0;
        self.apps_page.scroll = 0;
        self.dirty = true;
    }

    fn move_sel(&mut self, delta: isize) {
        let len = match self.mode {
            Mode::Quick => self.quick_visible.len(),
            Mode::Apps => self.apps_visible.len(),
        };
        if len == 0 {
            return;
        }
        let cap = visible_capacity(self.mode);
        let p = self.page_mut();
        let nxt = (p.selected as isize + delta).clamp(0, (len - 1) as isize) as usize;
        p.selected = nxt;
        if nxt < p.scroll {
            p.scroll = nxt;
        } else if nxt >= p.scroll + cap {
            p.scroll = nxt + 1 - cap;
        }
        self.dirty = true;
    }

    fn scroll_wheel(&mut self, delta: isize) {
        let len = match self.mode {
            Mode::Quick => self.quick_visible.len(),
            Mode::Apps => self.apps_visible.len(),
        };
        let cap = visible_capacity(self.mode);
        if len <= cap {
            return;
        }
        let p = self.page_mut();
        p.scroll = (p.scroll as isize + delta).clamp(0, (len - cap) as isize) as usize;
        if p.selected < p.scroll {
            p.selected = p.scroll;
        } else if p.selected >= p.scroll + cap {
            p.selected = p.scroll + cap - 1;
        }
        self.dirty = true;
    }

    fn switch_mode(&mut self, target: Mode) {
        if self.mode == target {
            return;
        }
        self.pending_confirm = None;
        self.mode = target;
        self.hovered_row = None;
        if target == Mode::Apps && !self.apps_loaded {
            self.apps = load_apps();
            self.apps_loaded = true;
            self.refilter_apps();
        }
        self.dirty = true;
    }

    fn activate_quick(&mut self, idx: usize) {
        let Some(item) = self.quick_visible.get(idx).cloned() else {
            return;
        };
        if let Some(cmd) = item.confirm {
            self.pending_confirm = Some(PendingConfirm {
                label: item.label.to_string(),
                cmd,
            });
            self.dirty = true;
            return;
        }
        if item.keep_open {
            let action = item.action.clone();
            let tx = self.tx.clone();
            thread::spawn(move || {
                run_quick_action(&action);
                let _ = tx.send(BgMsg::QuickStates(probe_quick_states()));
            });
            return;
        }
        self.post_action = Some(PostAction::Quick(item.action));
        self.exit = true;
    }

    fn open_quick_panel(&mut self, idx: usize) -> bool {
        let Some(cmd) = self
            .quick_visible
            .get(idx)
            .and_then(|e| e.panel_cmd.clone())
        else {
            return false;
        };
        self.post_action = Some(PostAction::Cmd(cmd));
        self.exit = true;
        true
    }

    fn activate_app(&mut self, idx: usize) {
        if let Some(app) = self.apps_visible.get(idx).cloned() {
            self.post_action = Some(PostAction::App(app));
            self.exit = true;
        }
    }

    fn activate_selected(&mut self) {
        let idx = self.page().selected;
        match self.mode {
            Mode::Quick => self.activate_quick(idx),
            Mode::Apps => self.activate_app(idx),
        }
    }

    fn open_power_confirm(&mut self, label: &str, cmd: &[&str]) {
        self.pending_confirm = Some(PendingConfirm {
            label: label.to_string(),
            cmd: cmd.iter().map(|s| (*s).to_string()).collect(),
        });
        self.dirty = true;
    }

    fn exec_confirm(&mut self) {
        if let Some(c) = self.pending_confirm.take() {
            self.post_action = Some(PostAction::Cmd(c.cmd));
            self.exit = true;
        }
    }

    fn draw(&mut self, _qh: &QueueHandle<Self>) {
        if !self.configured {
            return;
        }
        let page = match self.mode {
            Mode::Quick => &self.quick_page,
            Mode::Apps => &self.apps_page,
        };
        let st = RenderState {
            width: self.width as f64,
            height: self.height as f64,
            mode: self.mode,
            input: &page.input,
            quick_visible: &self.quick_visible,
            apps_visible: &self.apps_visible,
            apps_total: self.apps_total,
            selected: page.selected,
            scroll: page.scroll,
            hovered_row: self.hovered_row,
            hover_pos: self.hover_pos,
            confirm_label: self.pending_confirm.as_ref().map(|c| c.label.as_str()),
        };
        if let Some(hits) = present_shm(
            &mut self.pool,
            self.layer.wl_surface(),
            self.width,
            self.height,
            self.scale,
            &mut self.dirty_bounds,
            |cr| render(cr, &st, &mut self.icons),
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
        if self.dirty { self.draw(qh); }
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
        self.width = cfg.new_size.0.max(720);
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
        if self.had_focus { self.exit = true; }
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

        if self.pending_confirm.is_some() {
            if is_repeat { return; }
            match ks {
                Keysym::Escape | Keysym::n | Keysym::N => { self.pending_confirm = None; self.dirty = true; }
                Keysym::Return | Keysym::KP_Enter | Keysym::y | Keysym::Y => self.exec_confirm(),
                _ => {}
            }
            if self.dirty { self.draw(qh); }
            return;
        }

        if ks == Keysym::Escape || (alt && ks == Keysym::space) || (sup && matches!(ks, Keysym::space | Keysym::d | Keysym::D)) {
            if !is_repeat { self.exit = true; }
            return;
        }

        if alt && !ctrl && !sup {
            if is_repeat { return; }
            match ks {
                Keysym::l | Keysym::L => { self.open_power_confirm("Log Out", &["niri", "msg", "action", "quit", "--skip-confirmation"]); self.draw(qh); return; }
                Keysym::r | Keysym::R => { self.open_power_confirm("Reboot", &["systemctl", "reboot"]); self.draw(qh); return; }
                Keysym::p | Keysym::P => { self.open_power_confirm("Power Off", &["systemctl", "poweroff"]); self.draw(qh); return; }
                _ => {}
            }
        }

        if matches!(ks, Keysym::Tab | Keysym::ISO_Left_Tab) {
            if !is_repeat {
                self.switch_mode(if self.mode == Mode::Quick { Mode::Apps } else { Mode::Quick });
                self.draw(qh);
            }
            return;
        }

        if ks == Keysym::Down || (ctrl && !alt && !sup && matches!(ks, Keysym::j | Keysym::J | Keysym::n | Keysym::N)) {
            self.move_sel(1); self.draw(qh); return;
        }
        if ks == Keysym::Up || (ctrl && !alt && !sup && matches!(ks, Keysym::k | Keysym::K | Keysym::p | Keysym::P)) {
            self.move_sel(-1); self.draw(qh); return;
        }
        if ks == Keysym::Page_Down || (ctrl && !alt && !sup && matches!(ks, Keysym::f | Keysym::F | Keysym::d | Keysym::D)) {
            self.move_sel(8); self.draw(qh); return;
        }
        if ks == Keysym::Page_Up || (ctrl && !alt && !sup && matches!(ks, Keysym::b | Keysym::B | Keysym::u | Keysym::U)) {
            self.move_sel(-8); self.draw(qh); return;
        }
        if matches!(ks, Keysym::Return | Keysym::KP_Enter) {
            if !is_repeat {
                if shift && self.mode == Mode::Quick && self.open_quick_panel(self.quick_page.selected) {
                    return;
                }
                self.activate_selected();
                if self.dirty && !self.exit { self.draw(qh); }
            }
            return;
        }

        let mut text_changed = false;
        if ctrl && !alt && !sup {
            match ks {
                Keysym::a | Keysym::A => { self.page_mut().input.select_all(); self.dirty = true; }
                Keysym::c | Keysym::C => {
                    if !is_repeat {
                        if let Some((s, e)) = self.page().input.selection() {
                            wl_copy_text(WL_COPY, &self.page().input.text[s..e]);
                        }
                    }
                }
                Keysym::x | Keysym::X => {
                    if !is_repeat {
                        if let Some((s, e)) = self.page().input.selection() {
                            let sel = self.page().input.text[s..e].to_string();
                            wl_copy_text(WL_COPY, &sel);
                            self.page_mut().input.delete_selection();
                            text_changed = true;
                        }
                    }
                }
                Keysym::v | Keysym::V => {
                    if !is_repeat {
                        if let Some(clip) = wl_paste_text(WL_PASTE) {
                            self.page_mut().input.insert_str(&clip.replace(['\r', '\n'], " "));
                            text_changed = true;
                        }
                    }
                }
                Keysym::w | Keysym::W | Keysym::BackSpace => {
                    self.page_mut().input.delete_word_backward();
                    text_changed = true;
                }
                _ => {}
            }
        } else {
            match ks {
                Keysym::BackSpace => { self.page_mut().input.backspace(); text_changed = true; }
                Keysym::Delete => { self.page_mut().input.delete_forward(); text_changed = true; }
                Keysym::Left => { self.page_mut().input.move_left(shift); self.dirty = true; }
                Keysym::Right => {
                    let at_end = self.page().input.cursor == self.page().input.text.len()
                        && self.page().input.selection().is_none();
                    if !shift && !alt && !sup && at_end && self.mode == Mode::Quick && !is_repeat {
                        if self.open_quick_panel(self.quick_page.selected) {
                            return;
                        }
                    }
                    self.page_mut().input.move_right(shift);
                    self.dirty = true;
                }
                Keysym::Home => { self.page_mut().input.move_home(shift); self.dirty = true; }
                Keysym::End => { self.page_mut().input.move_end(shift); self.dirty = true; }
                _ => {
                    if !alt && !sup {
                        if let Some(utf8) = ev.utf8 {
                            let clean: String = utf8.chars().filter(|c| !c.is_control()).collect();
                            if !clean.is_empty() {
                                self.page_mut().input.insert_str(&clean);
                                text_changed = true;
                            }
                        }
                    }
                }
            }
        }

        if text_changed {
            match self.mode {
                Mode::Quick => self.refilter_quick(None),
                Mode::Apps => self.refilter_apps(),
            }
        }
        if self.dirty { self.draw(qh); }
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            let (x, y) = ev.position;
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    self.hover_pos = Some((x, y));
                    let nr = self.hits.rows.iter().find(|(_, r)| r.contains(x, y)).map(|(i, _)| *i);
                    if nr != self.hovered_row
                        || self.hits.row_panels.iter().any(|(_, r)| r.contains(x, y))
                        || self.hits.tab_quick.contains(x, y)
                        || self.hits.tab_apps.contains(x, y)
                        || self.hits.pwr_logout.contains(x, y)
                        || self.hits.pwr_reboot.contains(x, y)
                        || self.hits.pwr_shutdown.contains(x, y)
                    {
                        self.hovered_row = nr;
                        self.dirty = true;
                    }
                }
                PointerEventKind::Leave { .. } => {
                    self.hover_pos = None;
                    self.hovered_row = None;
                    self.dirty = true;
                }
                PointerEventKind::Press { button, .. } => {
                    if !self.hits.panel.contains(x, y) { self.exit = true; return; }
                    if button != BTN_LEFT { continue; }
                    if self.pending_confirm.is_some() {
                        if self.hits.confirm_yes.is_some_and(|r| r.contains(x, y)) { self.exec_confirm(); return; }
                        if self.hits.confirm_cancel.is_some_and(|r| r.contains(x, y)) { self.pending_confirm = None; self.dirty = true; }
                        continue;
                    }
                    if self.hits.tab_quick.contains(x, y) { self.switch_mode(Mode::Quick); }
                    else if self.hits.tab_apps.contains(x, y) { self.switch_mode(Mode::Apps); }
                    else if self.hits.pwr_logout.contains(x, y) { self.open_power_confirm("Log Out", &["niri", "msg", "action", "quit", "--skip-confirmation"]); }
                    else if self.hits.pwr_reboot.contains(x, y) { self.open_power_confirm("Reboot", &["systemctl", "reboot"]); }
                    else if self.hits.pwr_shutdown.contains(x, y) { self.open_power_confirm("Power Off", &["systemctl", "poweroff"]); }
                    else if let Some((idx, _)) = self.hits.row_panels.iter().find(|(_, r)| r.contains(x, y)).copied() {
                        self.page_mut().selected = idx;
                        if self.open_quick_panel(idx) { return; }
                    }
                    else if let Some((idx, _)) = self.hits.rows.iter().find(|(_, r)| r.contains(x, y)).copied() {
                        self.page_mut().selected = idx;
                        self.activate_selected();
                        if self.exit { return; }
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    if vertical.discrete > 0 || vertical.absolute > 0.0 { self.scroll_wheel(2); }
                    else if vertical.discrete < 0 || vertical.absolute < 0.0 { self.scroll_wheel(-2); }
                }
                _ => {}
            }
        }
        if self.dirty && !self.exit { self.draw(qh); }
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
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|a| a == "--dump") {
        let states = probe_quick_states();
        for e in build_quick_entries(Some(&states)) {
            if e.state.is_empty() { println!("[{}] {}", e.cat, e.label); }
            else { println!("[{}] {}  [{}]", e.cat, e.label, e.state); }
        }
        return;
    }

    if args.iter().any(|a| a == "--dump-apps") {
        let frec = load_frecency();
        let apps = load_apps();
        let mut scored: Vec<_> = apps.iter().filter_map(|a| score_app(a, &[], &frec).map(|s| (s, a))).collect();
        scored.sort_by(|a, b| a.0.cmp(&b.0));
        for (_, a) in scored.into_iter().take(MAX_APPS_RENDER) {
            println!("{}\t{}", a.name, a.exec_raw);
        }
        return;
    }

    if toggle_existing("quick-menu") {
        return;
    }

    let initial_mode = if args.iter().any(|a| a == "--apps") { Mode::Apps } else { Mode::Quick };
    let conn = Connection::connect_to_env().expect("failed to connect to Wayland");
    let (globals, event_queue) = registry_queue_init(&conn).expect("failed to init globals");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor unavailable");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("wlr-layer-shell unavailable");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm unavailable");
    let pool = SlotPool::new(3440 * 1440 * 4, &shm).expect("failed to create shm pool");

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("quick-menu"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let mut event_loop: EventLoop<App> = EventLoop::try_new().expect("failed to create calloop");
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue).insert(loop_handle.clone()).expect("failed to insert wayland source");
    install_term_handler(&loop_handle, |app: &mut App| app.exit = true);

    let (tx, rx) = channel::channel::<BgMsg>();
    let qh_bg = qh.clone();
    loop_handle
        .insert_source(rx, move |ev, _, app: &mut App| {
            if let channel::Event::Msg(msg) = ev {
                match msg {
                    BgMsg::QuickStates(states) => {
                        let keep = Some(app.quick_page.selected);
                        app.quick_entries = build_quick_entries(Some(&states));
                        app.refilter_quick(keep);
                    }
                    BgMsg::AppsLoaded(apps) => {
                        if !app.apps_loaded {
                            app.apps = apps;
                            app.apps_loaded = true;
                            app.refilter_apps();
                        }
                    }
                }
                if app.dirty && !app.exit { app.draw(&qh_bg); }
            }
        })
        .expect("failed to insert bg channel");

    let frecency = load_frecency();
    let (apps, apps_loaded) = if initial_mode == Mode::Apps { (load_apps(), true) } else { (Vec::new(), false) };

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
        mode: initial_mode,
        quick_page: PageState::default(),
        apps_page: PageState::default(),
        modifiers: Modifiers::default(),
        quick_entries: build_quick_entries(None),
        quick_visible: Vec::new(),
        apps,
        apps_loaded,
        apps_visible: Vec::new(),
        apps_total: 0,
        frecency,
        icons: IconCache::new(),
        hits: HitRegions::default(),
        hover_pos: None,
        hovered_row: None,
        pending_confirm: None,
        post_action: None,
        tx: tx.clone(),
    };
    app.refilter_quick(None);
    if app.apps_loaded { app.refilter_apps(); }

    let tx_probe = tx.clone();
    thread::spawn(move || { let _ = tx_probe.send(BgMsg::QuickStates(probe_quick_states())); });
    if !app.apps_loaded {
        let tx_apps = tx.clone();
        thread::spawn(move || { let _ = tx_apps.send(BgMsg::AppsLoaded(load_apps())); });
    }

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() { break; }
    }

    cleanup_pid("quick-menu");

    if let Some(action) = app.post_action.take() {
        match action {
            PostAction::Quick(act) => run_quick_action(&act),
            PostAction::Cmd(cmd) => spawn_detached(&cmd),
            PostAction::App(entry) => launch_app(&entry, &mut app.frecency),
        }
    }
}
