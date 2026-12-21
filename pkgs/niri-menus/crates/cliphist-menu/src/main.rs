//! Native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango instant clipboard picker.

mod clip;
mod render;

use std::fs;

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

use crate::clip::{
    copy_entry, decode_cliphist_bytes, delete_hist_entry, load_entries, notify,
    pin_current_clipboard, save_pin_bytes, wipe_history, ClipEntry, EntryKind, ThumbCache, WL_COPY,
    WL_PASTE,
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
    search_focused: bool,
    managing: bool,
    confirming_wipe: bool,
    modifiers: Modifiers,

    entries: Vec<ClipEntry>,
    visible: Vec<ClipEntry>,
    selected: usize,
    scroll: usize,
    hovered_row: Option<usize>,
    hover_pos: Option<(f64, f64)>,

    thumbs: ThumbCache,
    hits: HitRegions,
    post_copy: Option<ClipEntry>,
}

impl App {
    fn reload(&mut self, keep_idx: Option<usize>) {
        self.entries = load_entries();
        self.refilter(keep_idx);
    }

    fn refilter(&mut self, keep_idx: Option<usize>) {
        let q = self.input.text.trim().to_lowercase();
        self.visible = self.entries.iter().filter(|e| q.is_empty() || e.search_text.contains(&q)).cloned().collect();
        let len = self.visible.len();
        if len == 0 {
            self.selected = 0;
            self.scroll = 0;
        } else {
            self.selected = keep_idx.unwrap_or(0).min(len - 1);
            let cap = visible_capacity();
            if self.selected < self.scroll { self.scroll = self.selected; }
            else if self.selected >= self.scroll + cap { self.scroll = self.selected + 1 - cap; }
        }
        self.dirty = true;
    }

    fn move_sel(&mut self, delta: isize) {
        let len = self.visible.len();
        if len == 0 { return; }
        let cap = visible_capacity();
        self.selected = (self.selected as isize + delta).clamp(0, (len - 1) as isize) as usize;
        if self.selected < self.scroll { self.scroll = self.selected; }
        else if self.selected >= self.scroll + cap { self.scroll = self.selected + 1 - cap; }
        self.dirty = true;
    }

    fn scroll_wheel(&mut self, delta: isize) {
        let len = self.visible.len();
        let cap = visible_capacity();
        if len <= cap { return; }
        self.scroll = (self.scroll as isize + delta).clamp(0, (len - cap) as isize) as usize;
        if self.selected < self.scroll { self.selected = self.scroll; }
        else if self.selected >= self.scroll + cap { self.selected = self.scroll + cap - 1; }
        self.dirty = true;
    }

    fn toggle_manage(&mut self) {
        self.managing = !self.managing;
        self.confirming_wipe = false;
        self.search_focused = !self.managing;
        self.dirty = true;
    }

    fn toggle_pin_at(&mut self, idx: usize) {
        let Some(entry) = self.visible.get(idx).cloned() else { return; };
        match entry.kind {
            EntryKind::Pin => {
                if let Some(p) = &entry.path { let _ = fs::remove_file(p); }
                notify("Unpinned", &entry.preview);
            }
            EntryKind::Hist => {
                if let Some(line) = &entry.raw_line {
                    if let Some(bytes) = decode_cliphist_bytes(line) {
                        save_pin_bytes(&bytes);
                        notify("Pinned", &entry.preview);
                    }
                }
            }
        }
        self.reload(Some(idx));
    }

    fn delete_at(&mut self, idx: usize) {
        let Some(entry) = self.visible.get(idx).cloned() else { return; };
        if entry.kind == EntryKind::Pin {
            notify("Pinned Item Protected", "Unpin it first [p] before deleting");
            return;
        }
        if let Some(line) = &entry.raw_line { delete_hist_entry(line); }
        self.reload(Some(idx));
    }

    fn pin_current(&mut self) {
        if pin_current_clipboard() {
            notify("Pinned", "Current clipboard saved to pins");
            self.reload(Some(self.selected));
        } else {
            notify("Clipboard Empty", "Nothing to pin");
        }
    }

    fn do_wipe(&mut self) {
        wipe_history();
        self.confirming_wipe = false;
        notify("History Wiped", "Pins remain intact");
        self.reload(Some(0));
    }

    fn draw(&mut self, _qh: &QueueHandle<Self>) {
        if !self.configured { return; }
        let st = RenderState {
            width: self.width as f64,
            height: self.height as f64,
            input: &self.input,
            search_focused: self.search_focused,
            managing: self.managing,
            confirming_wipe: self.confirming_wipe,
            visible: &self.visible,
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
            |cr| render(cr, &st, &mut self.thumbs),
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
        self.width = cfg.new_size.0.max(700);
        self.height = cfg.new_size.1.max(540);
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
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) { if self.had_focus { self.exit = true; } }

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

        if self.confirming_wipe {
            if is_repeat { return; }
            match ks {
                Keysym::Escape | Keysym::n | Keysym::N => { self.confirming_wipe = false; self.dirty = true; }
                Keysym::Return | Keysym::KP_Enter | Keysym::y | Keysym::Y => self.do_wipe(),
                _ => {}
            }
            if self.dirty { self.draw(qh); }
            return;
        }

        if ctrl && !alt && !sup && matches!(ks, Keysym::a | Keysym::A) {
            self.search_focused = true; self.input.select_all(); self.dirty = true; self.draw(qh); return;
        }
        if ks == Keysym::Escape {
            if is_repeat { return; }
            if self.managing {
                if self.search_focused { self.search_focused = false; self.dirty = true; self.draw(qh); }
                else { self.toggle_manage(); self.draw(qh); }
            } else {
                self.exit = true;
            }
            return;
        }
        if sup && matches!(ks, Keysym::v | Keysym::V) { if !is_repeat { self.exit = true; } return; }
        if ks == Keysym::Tab { if !is_repeat { self.toggle_manage(); self.draw(qh); } return; }

        if ks == Keysym::Down {
            if self.managing && self.search_focused { self.search_focused = false; self.dirty = true; }
            else { self.move_sel(1); }
            self.draw(qh); return;
        }
        if ctrl && !alt && !sup && matches!(ks, Keysym::j | Keysym::J | Keysym::n | Keysym::N) { self.move_sel(1); self.draw(qh); return; }
        if ks == Keysym::Up || (ctrl && !alt && !sup && matches!(ks, Keysym::k | Keysym::K | Keysym::p | Keysym::P)) { self.move_sel(-1); self.draw(qh); return; }
        if ks == Keysym::Page_Down || (ctrl && !alt && !sup && matches!(ks, Keysym::f | Keysym::F | Keysym::d | Keysym::D)) { self.move_sel(8); self.draw(qh); return; }
        if ks == Keysym::Page_Up || (ctrl && !alt && !sup && matches!(ks, Keysym::b | Keysym::B | Keysym::u | Keysym::U)) { self.move_sel(-8); self.draw(qh); return; }

        if self.managing {
            if (!self.search_focused && matches!(ks, Keysym::Delete | Keysym::KP_Delete)) || (alt && matches!(ks, Keysym::d | Keysym::D)) { if !is_repeat { self.delete_at(self.selected); self.draw(qh); } return; }
            if alt && matches!(ks, Keysym::p | Keysym::P) { if !is_repeat { self.toggle_pin_at(self.selected); self.draw(qh); } return; }
            if alt && matches!(ks, Keysym::c | Keysym::C) { if !is_repeat { self.pin_current(); self.draw(qh); } return; }
            if alt && matches!(ks, Keysym::w | Keysym::W) { if !is_repeat { self.confirming_wipe = true; self.dirty = true; self.draw(qh); } return; }
            if !self.search_focused {
                match ks {
                    Keysym::j => self.move_sel(1),
                    Keysym::k => self.move_sel(-1),
                    Keysym::p | Keysym::P | Keysym::Return | Keysym::KP_Enter if !is_repeat => self.toggle_pin_at(self.selected),
                    Keysym::d | Keysym::D | Keysym::BackSpace if !is_repeat => self.delete_at(self.selected),
                    Keysym::c | Keysym::C if !is_repeat => self.pin_current(),
                    Keysym::w | Keysym::W if !is_repeat => { self.confirming_wipe = true; self.dirty = true; }
                    Keysym::slash if !is_repeat => { self.search_focused = true; self.dirty = true; }
                    _ => {}
                }
                if self.dirty { self.draw(qh); }
                return;
            } else if matches!(ks, Keysym::Return | Keysym::KP_Enter) {
                if !is_repeat { self.search_focused = false; self.dirty = true; self.draw(qh); }
                return;
            }
        } else if matches!(ks, Keysym::Return | Keysym::KP_Enter) {
            if !is_repeat {
                if let Some(entry) = self.visible.get(self.selected).cloned() { self.post_copy = Some(entry); self.exit = true; }
            }
            return;
        }

        if self.search_focused {
            let mut changed = false;
            if ctrl && !alt && !sup {
                match ks {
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
            if changed { self.refilter(None); }
            if self.dirty { self.draw(qh); }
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
                    if nr != self.hovered_row || self.managing || self.hits.manage_btn.contains(x, y) {
                        self.hovered_row = nr;
                        self.dirty = true;
                    }
                }
                PointerEventKind::Leave { .. } => { self.hover_pos = None; self.hovered_row = None; self.dirty = true; }
                PointerEventKind::Press { button, .. } => {
                    if !self.hits.panel.contains(x, y) { self.exit = true; return; }
                    if button != BTN_LEFT { continue; }
                    if self.confirming_wipe {
                        if self.hits.confirm_yes.is_some_and(|r| r.contains(x, y)) { self.do_wipe(); }
                        else if self.hits.confirm_cancel.is_some_and(|r| r.contains(x, y)) { self.confirming_wipe = false; self.dirty = true; }
                        continue;
                    }
                    if self.hits.manage_btn.contains(x, y) { self.toggle_manage(); continue; }
                    if self.hits.pin_cur_btn.is_some_and(|r| r.contains(x, y)) { self.pin_current(); continue; }
                    if self.hits.wipe_btn.is_some_and(|r| r.contains(x, y)) { self.confirming_wipe = true; self.dirty = true; continue; }
                    if let Some(rh) = self.hits.rows.iter().find(|r| r.rect.contains(x, y)).cloned() {
                        self.selected = rh.idx;
                        if self.managing {
                            if rh.pin_btn.is_some_and(|b| b.contains(x, y)) { self.toggle_pin_at(rh.idx); }
                            else if rh.del_btn.is_some_and(|b| b.contains(x, y)) { self.delete_at(rh.idx); }
                            else { self.dirty = true; }
                        } else if let Some(entry) = self.visible.get(rh.idx).cloned() {
                            self.post_copy = Some(entry);
                            self.exit = true;
                            return;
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
    if toggle_existing("cliphist-menu") {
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
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("cliphist-menu"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let mut event_loop: EventLoop<App> = EventLoop::try_new().expect("failed to create calloop");
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue).insert(loop_handle.clone()).expect("failed to insert wayland source");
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
        search_focused: true,
        managing: false,
        confirming_wipe: false,
        modifiers: Modifiers::default(),
        entries: Vec::new(),
        visible: Vec::new(),
        selected: 0,
        scroll: 0,
        hovered_row: None,
        hover_pos: None,
        thumbs: ThumbCache::new(),
        hits: HitRegions::default(),
        post_copy: None,
    };
    app.reload(None);

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() { break; }
    }

    cleanup_pid("cliphist-menu");

    if let Some(entry) = app.post_copy.take() {
        copy_entry(&entry);
    }
}
