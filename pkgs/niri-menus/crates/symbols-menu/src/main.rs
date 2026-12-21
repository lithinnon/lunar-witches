//! Native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango instant tabbed symbol picker.

mod data;
mod render;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use calloop::timer::{TimeoutAction, Timer};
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

use crate::data::{
    copy_utf8, load_all_tabs, load_state, notify_copied, restore_clipboard_if_unchanged,
    save_state, send_shift_insert, snapshot_clipboard, SymbolEntry, MAX_RECENT_SAVED, MAX_RENDER,
    TABS, WL_COPY, WL_PASTE,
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
    inserting: bool,
    dirty_bounds: Option<Rect>,

    tab_idx: usize,
    input: TextInput,
    modifiers: Modifiers,

    tabs: Vec<Vec<SymbolEntry>>,
    lookup: HashMap<String, SymbolEntry>,
    frecency: HashMap<String, i64>,
    recent: Vec<String>,
    recent_candidates: Vec<SymbolEntry>,
    recent_idx: Option<usize>,

    visible: Vec<SymbolEntry>,
    total: usize,
    selected: usize,
    scroll: usize,
    hovered_row: Option<usize>,
    hover_pos: Option<(f64, f64)>,

    hits: HitRegions,
    old_clip: Option<(String, Vec<u8>)>,
    last_typed: Option<Vec<u8>>,
}

impl App {
    fn refilter(&mut self) {
        let q = self.input.text.trim().to_lowercase();
        let source = &self.tabs[self.tab_idx];

        let mut matches: Vec<SymbolEntry> = if q.is_empty() {
            source.clone()
        } else {
            source.iter().filter(|e| e.blob.contains(&q)).cloned().collect()
        };
        matches.sort_by_key(|e| -self.frecency.get(&e.glyph).copied().unwrap_or(0));
        self.total = matches.len();

        self.recent_candidates.clear();
        let mut recent_set = HashSet::new();
        if self.tab_idx == 0 && q.is_empty() && !self.recent.is_empty() {
            for g in &self.recent {
                if let Some(entry) = self.lookup.get(g) {
                    if recent_set.insert(g.clone()) {
                        self.recent_candidates.push(entry.clone());
                    }
                }
            }
        }

        self.visible = matches
            .into_iter()
            .filter(|e| !recent_set.contains(&e.glyph))
            .take(MAX_RENDER)
            .collect();

        self.scroll = 0;
        self.selected = 0;
        self.recent_idx = if !self.recent_candidates.is_empty() { Some(0) } else { None };
        self.dirty = true;
    }

    fn select_tab(&mut self, idx: usize) {
        self.tab_idx = idx % TABS.len();
        self.refilter();
    }

    fn recent_row_pos(&self, idx: usize) -> (usize, usize) {
        for (r, row) in self.hits.recent_rows.iter().enumerate() {
            if let Some(c) = row.iter().position(|&x| x == idx) {
                return (r, c);
            }
        }
        (0, 0)
    }

    fn move_recent_h(&mut self, delta: isize) -> bool {
        let Some(cur) = self.recent_idx else { return false; };
        let n = self.hits.recent_chips.len();
        if n == 0 { return false; }
        self.recent_idx = Some((cur as isize + delta).clamp(0, (n - 1) as isize) as usize);
        self.dirty = true;
        true
    }

    fn move_sel(&mut self, delta: isize) {
        if let Some(cur) = self.recent_idx {
            if !self.hits.recent_rows.is_empty() {
                let (r, c) = self.recent_row_pos(cur);
                if delta > 0 {
                    if r + 1 < self.hits.recent_rows.len() && !self.hits.recent_rows[r + 1].is_empty() {
                        let nxt_row = &self.hits.recent_rows[r + 1];
                        self.recent_idx = Some(nxt_row[c.min(nxt_row.len() - 1)]);
                    } else if !self.visible.is_empty() {
                        self.recent_idx = None;
                        self.selected = 0;
                        self.scroll = 0;
                    }
                } else if delta < 0 && r > 0 && !self.hits.recent_rows[r - 1].is_empty() {
                    let prev_row = &self.hits.recent_rows[r - 1];
                    self.recent_idx = Some(prev_row[c.min(prev_row.len() - 1)]);
                }
                self.dirty = true;
                return;
            }
        }

        let len = self.visible.len();
        if len == 0 { return; }
        let nxt_raw = self.selected as isize + delta;
        if nxt_raw < 0 {
            if let Some(last_row) = self.hits.recent_rows.last() {
                if let Some(&first_idx) = last_row.first() {
                    self.recent_idx = Some(first_idx);
                    self.dirty = true;
                    return;
                }
            }
        }
        let cap = visible_capacity();
        self.selected = nxt_raw.clamp(0, (len - 1) as isize) as usize;
        if self.selected < self.scroll { self.scroll = self.selected; }
        else if self.selected >= self.scroll + cap { self.scroll = self.selected + 1 - cap; }
        self.dirty = true;
    }

    fn scroll_wheel(&mut self, delta: isize) {
        let len = self.visible.len();
        let cap = visible_capacity();
        if len <= cap { return; }
        self.recent_idx = None;
        self.scroll = (self.scroll as isize + delta).clamp(0, (len - cap) as isize) as usize;
        if self.selected < self.scroll { self.selected = self.scroll; }
        else if self.selected >= self.scroll + cap { self.selected = self.scroll + cap - 1; }
        self.dirty = true;
    }

    fn active_glyph(&self) -> Option<String> {
        if let Some(idx) = self.recent_idx {
            return self.recent_candidates.get(idx).map(|e| e.glyph.clone());
        }
        self.visible.get(self.selected).map(|e| e.glyph.clone())
    }

    fn bump_frecency(&mut self, glyph: &str) {
        *self.frecency.entry(glyph.to_string()).or_insert(0) += 1;
        self.recent.retain(|g| g != glyph);
        self.recent.insert(0, glyph.to_string());
        self.recent.truncate(MAX_RECENT_SAVED);
        save_state(&self.frecency, &self.recent);
    }

    fn copy_selected(&mut self) {
        if let Some(g) = self.active_glyph() {
            copy_utf8(&g);
            self.last_typed = None;
            self.bump_frecency(&g);
            notify_copied(&g);
        }
    }

    fn insert_glyph(&mut self, glyph: String) {
        if self.inserting { return; }
        self.inserting = true;
        copy_utf8(&glyph);
        self.last_typed = Some(glyph.as_bytes().to_vec());
        self.bump_frecency(&glyph);

        self.layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        self.layer.commit();

        let _ = self.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(45)),
            |_, _, app: &mut App| {
                send_shift_insert();
                let _ = app.loop_handle.insert_source(
                    Timer::from_duration(Duration::from_millis(45)),
                    |_, _, app2: &mut App| {
                        app2.layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                        app2.layer.commit();
                        app2.inserting = false;
                        TimeoutAction::Drop
                    },
                );
                TimeoutAction::Drop
            },
        );
    }

    fn draw(&mut self, _qh: &QueueHandle<Self>) {
        if !self.configured { return; }
        let st = RenderState {
            width: self.width as f64,
            height: self.height as f64,
            tab_idx: self.tab_idx,
            input: &self.input,
            recent_candidates: &self.recent_candidates,
            recent_idx: self.recent_idx,
            visible: &self.visible,
            total: self.total,
            selected: self.selected,
            scroll: self.scroll,
            hovered_row: self.hovered_row,
            hover_pos: self.hover_pos,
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
        if self.scale != f { self.scale = f; self.dirty_bounds = None; self.dirty = true; }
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
        self.width = cfg.new_size.0.max(680);
        self.height = cfg.new_size.1.max(560);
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
            self.keyboard = self.seat_state.get_keyboard_with_repeat(
                qh, &seat, None, self.loop_handle.clone(),
                Box::new(move |app, _kbd, ev| { app.handle_key(&qh_rep, ev, true); }),
            ).ok();
        }
        if cap == Capability::Pointer && self.pointer.is_none() { self.pointer = self.seat_state.get_pointer(qh, &seat).ok(); }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard { if let Some(kb) = self.keyboard.take() { kb.release(); } }
        if cap == Capability::Pointer { if let Some(p) = self.pointer.take() { p.release(); } }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) { self.had_focus = true; }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        if self.had_focus && !self.inserting { self.exit = true; }
    }

    fn press_key(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, ev: KeyEvent) {
        self.handle_key(qh, ev, false);
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: u32) { self.modifiers = m; }
}

impl App {
    fn handle_key(&mut self, qh: &QueueHandle<Self>, ev: KeyEvent, is_repeat: bool) {
        let ks = ev.keysym;
        let (ctrl, alt, sup, shift) = (self.modifiers.ctrl, self.modifiers.alt, self.modifiers.logo, self.modifiers.shift);

        if ks == Keysym::Escape || (sup && ks == Keysym::period) { if !is_repeat { self.exit = true; } return; }
        if ks == Keysym::Tab || (alt && ks == Keysym::Right) { if !is_repeat { self.select_tab(self.tab_idx + 1); self.draw(qh); } return; }
        if ks == Keysym::ISO_Left_Tab || (alt && ks == Keysym::Left) { if !is_repeat { self.select_tab(self.tab_idx + TABS.len() - 1); self.draw(qh); } return; }
        if alt && !ctrl && !sup {
            if is_repeat { return; }
            let num = match ks {
                Keysym::_1 => Some(0), Keysym::_2 => Some(1), Keysym::_3 => Some(2),
                Keysym::_4 => Some(3), Keysym::_5 => Some(4), Keysym::_6 => Some(5),
                _ => None,
            };
            if let Some(i) = num {
                if i < TABS.len() { self.select_tab(i); self.draw(qh); return; }
            }
            if matches!(ks, Keysym::c | Keysym::C) { self.copy_selected(); return; }
        }

        if !alt && !ctrl && ks == Keysym::Left && self.input.text.is_empty() && self.move_recent_h(-1) { self.draw(qh); return; }
        if !alt && !ctrl && ks == Keysym::Right && self.input.text.is_empty() && self.move_recent_h(1) { self.draw(qh); return; }
        if ctrl && !alt && !sup && matches!(ks, Keysym::h | Keysym::H) { self.move_recent_h(-1); self.draw(qh); return; }
        if ctrl && !alt && !sup && matches!(ks, Keysym::l | Keysym::L) { self.move_recent_h(1); self.draw(qh); return; }

        if ks == Keysym::Down || (ctrl && !alt && !sup && matches!(ks, Keysym::j | Keysym::J | Keysym::n | Keysym::N)) { self.move_sel(1); self.draw(qh); return; }
        if ks == Keysym::Up || (ctrl && !alt && !sup && matches!(ks, Keysym::k | Keysym::K | Keysym::p | Keysym::P)) { self.move_sel(-1); self.draw(qh); return; }
        if ks == Keysym::Page_Down || (ctrl && !alt && !sup && matches!(ks, Keysym::f | Keysym::F | Keysym::d | Keysym::D)) { self.move_sel(8); self.draw(qh); return; }
        if ks == Keysym::Page_Up || (ctrl && !alt && !sup && matches!(ks, Keysym::b | Keysym::B | Keysym::u | Keysym::U)) { self.move_sel(-8); self.draw(qh); return; }
        if matches!(ks, Keysym::Return | Keysym::KP_Enter) {
            if !is_repeat {
                if let Some(g) = self.active_glyph() { self.insert_glyph(g); }
            }
            return;
        }

        let mut changed = false;
        if ctrl && !alt && !sup {
            match ks {
                Keysym::a | Keysym::A => { self.input.select_all(); self.dirty = true; }
                Keysym::c | Keysym::C if !is_repeat => { if let Some((s, e)) = self.input.selection() { wl_copy_text(WL_COPY, &self.input.text[s..e]); } }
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
                Keysym::w | Keysym::W | Keysym::BackSpace => { self.input.delete_word_backward(); changed = true; }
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
                            if !clean.is_empty() { self.input.insert_str(&clean); changed = true; }
                        }
                    }
                }
            }
        }

        if changed { self.refilter(); }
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
                    let on_chip = self.hits.recent_chips.iter().any(|(_, r)| r.contains(x, y));
                    let on_tab = self.hits.tabs.iter().any(|(_, r)| r.contains(x, y));
                    if nr != self.hovered_row || on_chip || on_tab {
                        self.hovered_row = nr;
                        self.dirty = true;
                    }
                }
                PointerEventKind::Leave { .. } => { self.hover_pos = None; self.hovered_row = None; self.dirty = true; }
                PointerEventKind::Press { button, .. } => {
                    if !self.hits.panel.contains(x, y) { self.exit = true; return; }
                    if button != BTN_LEFT { continue; }
                    if let Some((idx, _)) = self.hits.tabs.iter().find(|(_, r)| r.contains(x, y)).copied() { self.select_tab(idx); continue; }
                    if let Some((idx, _)) = self.hits.recent_chips.iter().find(|(_, r)| r.contains(x, y)).copied() {
                        if let Some(entry) = self.recent_candidates.get(idx) {
                            self.recent_idx = Some(idx);
                            self.dirty = true;
                            self.insert_glyph(entry.glyph.clone());
                        }
                        continue;
                    }
                    if let Some((idx, _)) = self.hits.rows.iter().find(|(_, r)| r.contains(x, y)).copied() {
                        if let Some(entry) = self.visible.get(idx) {
                            self.recent_idx = None;
                            self.selected = idx;
                            self.dirty = true;
                            self.insert_glyph(entry.glyph.clone());
                        }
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
    if toggle_existing("symbols-menu") {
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
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("symbols-menu"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let mut event_loop: EventLoop<App> = EventLoop::try_new().expect("failed to create calloop");
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue).insert(loop_handle.clone()).expect("failed to insert wayland source");
    install_term_handler(&loop_handle, |app: &mut App| app.exit = true);

    let (tabs, lookup) = load_all_tabs();
    let (frecency, recent) = load_state();
    let old_clip = snapshot_clipboard();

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
        inserting: false,
        dirty_bounds: None,
        tab_idx: 0,
        input: TextInput::default(),
        modifiers: Modifiers::default(),
        tabs,
        lookup,
        frecency,
        recent,
        recent_candidates: Vec::new(),
        recent_idx: None,
        visible: Vec::new(),
        total: 0,
        selected: 0,
        scroll: 0,
        hovered_row: None,
        hover_pos: None,
        hits: HitRegions::default(),
        old_clip,
        last_typed: None,
    };
    app.refilter();

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() { break; }
    }

    if app.last_typed.is_some() {
        std::thread::sleep(Duration::from_millis(120));
        restore_clipboard_if_unchanged(app.old_clip.take(), app.last_typed.as_deref());
    }
    cleanup_pid("symbols-menu");
}
