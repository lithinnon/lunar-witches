//! Instant native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango dmenu replacement.
//! Drop-in for `fuzzel --dmenu --prompt <P> --lines <N> [--width <PX>]`.

use std::env;
use std::io::{self, BufRead};
use std::process;

use calloop::{EventLoop, LoopHandle};
use calloop_wayland_source::WaylandSource;
use menu_core::draw::{draw_search_text, make_layout, present_shm, rgba, rounded_rect, Rect};
use menu_core::input::TextInput;
use menu_core::sys::{install_term_handler, wl_copy_text, wl_paste_text};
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

const WL_COPY: &str = match option_env!("WL_COPY_BIN") {
    Some(v) => v,
    None => "wl-copy",
};
const WL_PASTE: &str = match option_env!("WL_PASTE_BIN") {
    Some(v) => v,
    None => "wl-paste",
};

const PANEL_PAD_X: f64 = 16.0;
const PANEL_PAD_Y: f64 = 14.0;
const ROW_H: f64 = 38.0;

#[derive(Clone, Debug, Default)]
struct HitRegions {
    panel: Rect,
    rows: Vec<(usize, Rect)>,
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

    prompt: String,
    panel_w: f64,
    max_lines: usize,

    input: TextInput,
    modifiers: Modifiers,

    entries: Vec<String>,
    visible: Vec<usize>,
    selected: usize,
    scroll: usize,
    hovered_row: Option<usize>,

    hits: HitRegions,
    chosen: Option<String>,
}

impl App {
    fn cap(&self) -> usize {
        self.max_lines.max(1)
    }

    fn refilter(&mut self) {
        let q = self.input.text.trim().to_lowercase();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, s)| q.is_empty() || s.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect();
        self.selected = 0;
        self.scroll = 0;
        self.dirty = true;
    }

    fn move_sel(&mut self, delta: isize) {
        let len = self.visible.len();
        if len == 0 {
            return;
        }
        let cap = self.cap();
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
        let cap = self.cap();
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

    fn draw(&mut self, _qh: &QueueHandle<Self>) {
        if !self.configured {
            return;
        }
        let w = self.width as f64;
        let h = self.height as f64;
        let cap = self.cap();
        let list_h = cap as f64 * ROW_H;
        let panel_w = self.panel_w.min(w - 40.0);
        let panel_h = PANEL_PAD_Y * 2.0 + 38.0 + 10.0 + list_h + 10.0 + 16.0;
        let px = ((w - panel_w) * 0.5).round();
        let py = ((h - panel_h) * 0.5).round();
        let panel = Rect { x: px, y: py, w: panel_w, h: panel_h };

        if let Some(hits) = present_shm(
            &mut self.pool,
            self.layer.wl_surface(),
            self.width,
            self.height,
            self.scale,
            &mut self.dirty_bounds,
            |cr| {
                let mut hits = HitRegions { panel, rows: Vec::new() };

                rounded_rect(cr, panel, 14.0);
                rgba(cr, 0x14161b, 0.96);
                let _ = cr.fill_preserve();
                rgba(cr, 0x84fad8, 0.72);
                cr.set_line_width(2.0);
                let _ = cr.stroke();

                let inner_x = px + PANEL_PAD_X;
                let inner_w = panel_w - PANEL_PAD_X * 2.0;
                let mut y = py + PANEL_PAD_Y;

                let search_r = Rect { x: inner_x, y, w: inner_w, h: 38.0 };
                rounded_rect(cr, search_r, 9.0);
                rgba(cr, 0x1e222a, 1.0);
                let _ = cr.fill_preserve();
                rgba(cr, 0x84fad8, 0.72);
                cr.set_line_width(1.25);
                let _ = cr.stroke();

                let pl = make_layout(cr, "Inter Bold, Noto Sans Bold 10.5", &self.prompt, None);
                let (pw, ph) = pl.pixel_size();
                cr.move_to(search_r.x + 12.0, search_r.y + (search_r.h - ph as f64) * 0.5);
                rgba(cr, 0x84fad8, 1.0);
                pangocairo::functions::show_layout(cr, &pl);

                let text_x = search_r.x + 12.0 + pw as f64 + 6.0;
                let text_max_w = (search_r.x + search_r.w - text_x - 10.0).max(40.0);
                draw_search_text(cr, text_x, search_r.y, search_r.h, text_max_w, &self.input, "Filter…", true);
                y += 38.0 + 10.0;

                let end = (self.scroll + cap).min(self.visible.len());
                for (slot, vis_idx) in (self.scroll..end).enumerate() {
                    let entry = &self.entries[self.visible[vis_idx]];
                    let ry = y + slot as f64 * ROW_H;
                    let rr = Rect { x: inner_x, y: ry + 1.0, w: inner_w, h: ROW_H - 2.0 };
                    if vis_idx == self.selected {
                        rounded_rect(cr, rr, 8.0);
                        rgba(cr, 0x262d3a, 1.0);
                        let _ = cr.fill_preserve();
                        rgba(cr, 0x84fad8, 0.55);
                        cr.set_line_width(1.0);
                        let _ = cr.stroke();
                    } else if self.hovered_row == Some(vis_idx) {
                        rounded_rect(cr, rr, 8.0);
                        rgba(cr, 0x1e222a, 0.75);
                        let _ = cr.fill();
                    }
                    let ll = make_layout(cr, "Inter, Noto Sans 10.5", entry, Some(inner_w - 20.0));
                    let (_, lh) = ll.pixel_size();
                    cr.move_to(rr.x + 10.0, rr.y + (rr.h - lh as f64) * 0.5);
                    rgba(cr, if vis_idx == self.selected { 0xffffff } else { 0xe6ebf5 }, 1.0);
                    pangocairo::functions::show_layout(cr, &ll);
                    hits.rows.push((vis_idx, rr));
                }

                y += list_h + 10.0;
                let hl = make_layout(cr, "Inter, Noto Sans 8.5", "↑/↓ Select  ·  Enter Confirm  ·  Esc Cancel", Some(inner_w));
                let (hw, _) = hl.pixel_size();
                cr.move_to(inner_x + (inner_w - hw as f64) * 0.5, y);
                rgba(cr, 0x8b93a7, 1.0);
                pangocairo::functions::show_layout(cr, &hl);

                (panel, hits)
            },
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
        self.width = cfg.new_size.0.max(500);
        self.height = cfg.new_size.1.max(400);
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

        if ks == Keysym::Escape { if !is_repeat { self.exit = true; } return; }
        if ks == Keysym::Down || (ctrl && !alt && !sup && matches!(ks, Keysym::j | Keysym::J | Keysym::n | Keysym::N)) { self.move_sel(1); self.draw(qh); return; }
        if ks == Keysym::Up || (ctrl && !alt && !sup && matches!(ks, Keysym::k | Keysym::K | Keysym::p | Keysym::P)) { self.move_sel(-1); self.draw(qh); return; }
        if ks == Keysym::Page_Down || (ctrl && !alt && !sup && matches!(ks, Keysym::f | Keysym::F | Keysym::d | Keysym::D)) { self.move_sel(6); self.draw(qh); return; }
        if ks == Keysym::Page_Up || (ctrl && !alt && !sup && matches!(ks, Keysym::b | Keysym::B | Keysym::u | Keysym::U)) { self.move_sel(-6); self.draw(qh); return; }
        if matches!(ks, Keysym::Return | Keysym::KP_Enter) {
            if !is_repeat {
                if let Some(&idx) = self.visible.get(self.selected) {
                    self.chosen = Some(self.entries[idx].clone());
                }
                self.exit = true;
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
                    let nr = self.hits.rows.iter().find(|(_, r)| r.contains(x, y)).map(|(i, _)| *i);
                    if nr != self.hovered_row { self.hovered_row = nr; self.dirty = true; }
                }
                PointerEventKind::Leave { .. } => { self.hovered_row = None; self.dirty = true; }
                PointerEventKind::Press { button, .. } => {
                    if !self.hits.panel.contains(x, y) { self.exit = true; return; }
                    if button != BTN_LEFT { continue; }
                    if let Some((vis_idx, _)) = self.hits.rows.iter().find(|(_, r)| r.contains(x, y)).copied() {
                        if let Some(&idx) = self.visible.get(vis_idx) {
                            self.chosen = Some(self.entries[idx].clone());
                        }
                        self.exit = true;
                        return;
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
    let mut prompt = ">".to_string();
    let mut req_lines: Option<usize> = None;
    let mut panel_w: f64 = 460.0;

    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--prompt" | "-p" => {
                if let Some(v) = args.next() {
                    prompt = v.trim_end().to_string();
                }
            }
            "--lines" | "-l" => {
                if let Some(v) = args.next() {
                    req_lines = v.parse().ok();
                }
            }
            "--width" | "-w" => {
                if let Some(v) = args.next() {
                    if let Ok(n) = v.parse::<f64>() {
                        panel_w = n.clamp(320.0, 680.0);
                    }
                }
            }
            _ => {}
        }
    }

    let stdin = io::stdin();
    let entries: Vec<String> = stdin
        .lock()
        .lines()
        .map_while(Result::ok)
        .filter(|l| !l.trim().is_empty())
        .collect();
    if entries.is_empty() {
        process::exit(1);
    }

    let max_lines = req_lines.unwrap_or(entries.len()).min(entries.len()).clamp(1, 14);
    let visible: Vec<usize> = (0..entries.len()).collect();

    let conn = Connection::connect_to_env().expect("failed to connect to Wayland");
    let (globals, event_queue) = registry_queue_init(&conn).expect("failed to init globals");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor unavailable");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("wlr-layer-shell unavailable");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm unavailable");
    let pool = SlotPool::new(3440 * 1440 * 4, &shm).expect("failed to create shm pool");

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("niri-dmenu"), None);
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
        prompt,
        panel_w,
        max_lines,
        input: TextInput::default(),
        modifiers: Modifiers::default(),
        entries,
        visible,
        selected: 0,
        scroll: 0,
        hovered_row: None,
        hits: HitRegions::default(),
        chosen: None,
    };

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() {
            break;
        }
    }

    if let Some(choice) = app.chosen {
        println!("{choice}");
    } else {
        process::exit(1);
    }
}
