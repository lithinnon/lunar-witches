//! Native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango instant Quick Menu & App Launcher.
//!
//! Cold-starts in ~15-25 ms with 0 idle RAM (one-shot overlay, exits on close).
//! Pure event-driven `calloop` epoll loop; background threads probe Quick states concurrently.

mod desktop;
mod icons;
mod quick;
mod render;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

use cairo::{Context, Format, ImageSurface};
use calloop::channel::{self, Sender};
use calloop::EventLoop;
use calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers,
};
use smithay_client_toolkit::seat::pointer::{
    PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT,
};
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
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, QueueHandle};

use crate::desktop::{launch_app, load_apps, load_frecency, score_app, AppEntry};
use crate::icons::IconCache;
use crate::quick::{
    build_quick_entries, probe_quick_states, run_quick_action, spawn_detached, QuickAction,
    QuickEntry,
};
use crate::render::{render, visible_capacity, HitRegions, Mode, RenderState, TextInput};

const MAX_APPS_RENDER: usize = 80;

enum BgMsg {
    QuickStates(HashMap<&'static str, String>),
    AppsLoaded(Vec<AppEntry>),
}

struct PageState {
    input: TextInput,
    selected: usize,
    scroll: usize,
}

impl Default for PageState {
    fn default() -> Self {
        Self {
            input: TextInput::default(),
            selected: 0,
            scroll: 0,
        }
    }
}

struct PendingConfirm {
    label: String,
    cmd: Vec<String>,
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

    width: u32,
    height: u32,
    scale: i32,
    configured: bool,
    dirty: bool,
    exit: bool,
    had_focus: bool,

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

enum PostAction {
    Quick(QuickAction),
    Cmd(Vec<String>),
    App(AppEntry),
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
        self.quick_visible = self
            .quick_entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || format!("{} {} {}", e.cat, e.label, e.state)
                        .to_lowercase()
                        .contains(&q)
            })
            .cloned()
            .collect();
        let len = self.quick_visible.len();
        if len == 0 {
            self.quick_page.selected = 0;
            self.quick_page.scroll = 0;
        } else {
            let idx = keep_idx.unwrap_or(0).min(len - 1);
            self.quick_page.selected = idx;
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
        let cur = p.selected as isize;
        let nxt = (cur + delta).clamp(0, (len - 1) as isize) as usize;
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
        let max_scroll = len - cap;
        let p = self.page_mut();
        p.scroll = (p.scroll as isize + delta).clamp(0, max_scroll as isize) as usize;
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

    fn activate_app(&mut self, idx: usize) {
        let Some(app) = self.apps_visible.get(idx).cloned() else {
            return;
        };
        self.post_action = Some(PostAction::App(app));
        self.exit = true;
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

    fn draw(&mut self, qh: &QueueHandle<Self>) {
        if !self.configured || self.width == 0 || self.height == 0 {
            return;
        }
        let scale = self.scale.max(1);
        let buf_w = self.width as i32 * scale;
        let buf_h = self.height as i32 * scale;
        let stride = buf_w * 4;

        let surf_data = vec![0u8; (stride * buf_h) as usize];
        let Ok(mut surf) =
            ImageSurface::create_for_data(surf_data, Format::ARgb32, buf_w, buf_h, stride)
        else {
            return;
        };

        let hits = {
            let Ok(cr) = Context::new(&surf) else {
                return;
            };
            cr.scale(scale as f64, scale as f64);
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
            render(&cr, &st, &mut self.icons)
        };

        let Ok((buffer, canvas)) =
            self.pool
                .create_buffer(buf_w, buf_h, stride, wl_shm::Format::Argb8888)
        else {
            return;
        };

        if let Ok(data) = surf.data() {
            let n = canvas.len().min(data.len());
            canvas[..n].copy_from_slice(&data[..n]);
        }
        self.hits = hits;

        let wl_surf = self.layer.wl_surface();
        wl_surf.set_buffer_scale(scale);
        wl_surf.damage_buffer(0, 0, buf_w, buf_h);
        let _ = buffer.attach_to(wl_surf);
        wl_surf.commit();
        let _ = qh;
        self.dirty = false;
    }
}

fn wl_copy(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
    }
}

fn wl_paste() -> Option<String> {
    Command::new("wl-paste")
        .arg("--no-newline")
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        if self.scale != new_factor {
            self.scale = new_factor;
            self.dirty = true;
        }
    }
    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }
    fn frame(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        if self.dirty {
            self.draw(qh);
        }
    }
    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        self.width = configure.new_size.0.max(720);
        self.height = configure.new_size.1.max(600);
        self.configured = true;
        self.dirty = true;
        self.draw(qh);
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(kb) = self.keyboard.take() {
                kb.release();
            }
        }
        if capability == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.had_focus = true;
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
        if self.had_focus {
            self.exit = true;
        }
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        let ks = event.keysym;
        let ctrl = self.modifiers.ctrl;
        let alt = self.modifiers.alt;
        let sup = self.modifiers.logo;
        let shift = self.modifiers.shift;

        // Confirmation modal intercepts everything
        if self.pending_confirm.is_some() {
            match ks {
                Keysym::Escape | Keysym::n | Keysym::N => {
                    self.pending_confirm = None;
                    self.dirty = true;
                }
                Keysym::Return | Keysym::KP_Enter | Keysym::y | Keysym::Y => {
                    self.exec_confirm();
                }
                _ => {}
            }
            if self.dirty {
                self.draw(qh);
            }
            return;
        }

        if ks == Keysym::Escape
            || (alt && ks == Keysym::space)
            || (sup && matches!(ks, Keysym::space | Keysym::d | Keysym::D))
        {
            self.exit = true;
            return;
        }

        // Top-right Power shortcuts (Alt+L/R/P)
        if alt && !ctrl && !sup {
            match ks {
                Keysym::l | Keysym::L => {
                    self.open_power_confirm(
                        "Log Out",
                        &["niri", "msg", "action", "quit", "--skip-confirmation"],
                    );
                    self.draw(qh);
                    return;
                }
                Keysym::r | Keysym::R => {
                    self.open_power_confirm("Reboot", &["systemctl", "reboot"]);
                    self.draw(qh);
                    return;
                }
                Keysym::p | Keysym::P => {
                    self.open_power_confirm("Power Off", &["systemctl", "poweroff"]);
                    self.draw(qh);
                    return;
                }
                _ => {}
            }
        }

        // Mode switch
        if matches!(ks, Keysym::Tab | Keysym::ISO_Left_Tab) {
            let nxt = if self.mode == Mode::Quick {
                Mode::Apps
            } else {
                Mode::Quick
            };
            self.switch_mode(nxt);
            self.draw(qh);
            return;
        }

        // Navigation (arrows + Vim Ctrl+J/K/N/P, Ctrl+F/D/B/U)
        if ks == Keysym::Down
            || (ctrl && !alt && !sup && matches!(ks, Keysym::j | Keysym::J | Keysym::n | Keysym::N))
        {
            self.move_sel(1);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Up
            || (ctrl && !alt && !sup && matches!(ks, Keysym::k | Keysym::K | Keysym::p | Keysym::P))
        {
            self.move_sel(-1);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Page_Down
            || (ctrl && !alt && !sup && matches!(ks, Keysym::f | Keysym::F | Keysym::d | Keysym::D))
        {
            self.move_sel(8);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Page_Up
            || (ctrl && !alt && !sup && matches!(ks, Keysym::b | Keysym::B | Keysym::u | Keysym::U))
        {
            self.move_sel(-8);
            self.draw(qh);
            return;
        }
        if matches!(ks, Keysym::Return | Keysym::KP_Enter) {
            self.activate_selected();
            if self.dirty && !self.exit {
                self.draw(qh);
            }
            return;
        }

        // Search text editing
        let mut text_changed = false;
        if ctrl && !alt && !sup {
            match ks {
                Keysym::a | Keysym::A => {
                    self.page_mut().input.select_all();
                    self.dirty = true;
                }
                Keysym::c | Keysym::C => {
                    if let Some((s, e)) = self.page().input.selection() {
                        let sel = self.page().input.text[s..e].to_string();
                        wl_copy(&sel);
                    }
                }
                Keysym::x | Keysym::X => {
                    if let Some((s, e)) = self.page().input.selection() {
                        let sel = self.page().input.text[s..e].to_string();
                        wl_copy(&sel);
                        self.page_mut().input.delete_selection();
                        text_changed = true;
                    }
                }
                Keysym::v | Keysym::V => {
                    if let Some(clip) = wl_paste() {
                        let clean = clip.replace(['\r', '\n'], " ");
                        self.page_mut().input.insert_str(&clean);
                        text_changed = true;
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
                Keysym::BackSpace => {
                    self.page_mut().input.backspace();
                    text_changed = true;
                }
                Keysym::Delete => {
                    self.page_mut().input.delete_forward();
                    text_changed = true;
                }
                Keysym::Left => {
                    self.page_mut().input.move_left(shift);
                    self.dirty = true;
                }
                Keysym::Right => {
                    self.page_mut().input.move_right(shift);
                    self.dirty = true;
                }
                Keysym::Home => {
                    self.page_mut().input.move_home(shift);
                    self.dirty = true;
                }
                Keysym::End => {
                    self.page_mut().input.move_end(shift);
                    self.dirty = true;
                }
                _ => {
                    if !alt && !sup {
                        if let Some(utf8) = event.utf8 {
                            let filtered: String =
                                utf8.chars().filter(|c| !c.is_control()).collect();
                            if !filtered.is_empty() {
                                self.page_mut().input.insert_str(&filtered);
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
        if self.dirty {
            self.draw(qh);
        }
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _layout: u32,
    ) {
        self.modifiers = modifiers;
    }
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            let (x, y) = ev.position;
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    self.hover_pos = Some((x, y));
                    let new_row = self
                        .hits
                        .rows
                        .iter()
                        .find(|(_, r)| r.contains(x, y))
                        .map(|(idx, _)| *idx);
                    if new_row != self.hovered_row {
                        self.hovered_row = new_row;
                        self.dirty = true;
                    } else if self.hits.tab_quick.contains(x, y)
                        || self.hits.tab_apps.contains(x, y)
                        || self.hits.pwr_logout.contains(x, y)
                        || self.hits.pwr_reboot.contains(x, y)
                        || self.hits.pwr_shutdown.contains(x, y)
                    {
                        self.dirty = true;
                    }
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
                    if self.pending_confirm.is_some() {
                        if self.hits.confirm_yes.is_some_and(|r| r.contains(x, y)) {
                            self.exec_confirm();
                            return;
                        }
                        if self.hits.confirm_cancel.is_some_and(|r| r.contains(x, y)) {
                            self.pending_confirm = None;
                            self.dirty = true;
                        }
                        continue;
                    }
                    if self.hits.tab_quick.contains(x, y) {
                        self.switch_mode(Mode::Quick);
                    } else if self.hits.tab_apps.contains(x, y) {
                        self.switch_mode(Mode::Apps);
                    } else if self.hits.pwr_logout.contains(x, y) {
                        self.open_power_confirm(
                            "Log Out",
                            &["niri", "msg", "action", "quit", "--skip-confirmation"],
                        );
                    } else if self.hits.pwr_reboot.contains(x, y) {
                        self.open_power_confirm("Reboot", &["systemctl", "reboot"]);
                    } else if self.hits.pwr_shutdown.contains(x, y) {
                        self.open_power_confirm("Power Off", &["systemctl", "poweroff"]);
                    } else if let Some((idx, _)) =
                        self.hits.rows.iter().find(|(_, r)| r.contains(x, y)).copied()
                    {
                        self.page_mut().selected = idx;
                        self.activate_selected();
                        if self.exit {
                            return;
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
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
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
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

fn pid_file() -> PathBuf {
    let dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(dir).join("quick-menu.pid")
}

fn toggle_existing() -> bool {
    let p = pid_file();
    if let Ok(txt) = fs::read_to_string(&p) {
        if let Ok(old_pid) = txt.trim().parse::<i32>() {
            let me = std::process::id() as i32;
            if old_pid > 0 && old_pid != me {
                let status = Command::new("kill")
                    .args(["-TERM", &old_pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let _ = fs::remove_file(&p);
                if status.is_ok_and(|s| s.success()) {
                    return true;
                }
            }
        } else {
            let _ = fs::remove_file(&p);
        }
    }
    let _ = fs::write(&p, std::process::id().to_string());
    false
}

fn cleanup_pid() {
    let p = pid_file();
    if let Ok(txt) = fs::read_to_string(&p) {
        if txt.trim() == std::process::id().to_string() {
            let _ = fs::remove_file(&p);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|a| a == "--dump") {
        let states = probe_quick_states();
        for e in build_quick_entries(Some(&states)) {
            if e.state.is_empty() {
                println!("[{}] {}", e.cat, e.label);
            } else {
                println!("[{}] {}  [{}]", e.cat, e.label, e.state);
            }
        }
        return;
    }

    if args.iter().any(|a| a == "--dump-apps") {
        let frec = load_frecency();
        let apps = load_apps();
        let mut scored: Vec<_> = apps
            .iter()
            .filter_map(|a| score_app(a, &[], &frec).map(|s| (s, a)))
            .collect();
        scored.sort_by(|a, b| a.0.cmp(&b.0));
        for (_, a) in scored.into_iter().take(MAX_APPS_RENDER) {
            println!("{}\t{}", a.name, a.exec_raw);
        }
        return;
    }

    if toggle_existing() {
        return;
    }

    let initial_mode = if args.iter().any(|a| a == "--apps") {
        Mode::Apps
    } else {
        Mode::Quick
    };

    let conn = Connection::connect_to_env().expect("failed to connect to Wayland display");
    let (globals, event_queue) = registry_queue_init(&conn).expect("failed to init Wayland globals");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor unavailable");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("wlr-layer-shell unavailable");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm unavailable");
    let pool = SlotPool::new(1920 * 1080 * 4, &shm).expect("failed to create shm pool");

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(
        &qh,
        surface,
        Layer::Overlay,
        Some("quick-menu"),
        None,
    );
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let mut event_loop: EventLoop<App> = EventLoop::try_new().expect("failed to create calloop");
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue)
        .insert(loop_handle.clone())
        .expect("failed to insert wayland source");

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
                if app.dirty && !app.exit {
                    app.draw(&qh_bg);
                }
            }
        })
        .expect("failed to insert bg channel");

    let quick_entries = build_quick_entries(None);
    let frecency = load_frecency();
    let (apps, apps_loaded) = if initial_mode == Mode::Apps {
        (load_apps(), true)
    } else {
        (Vec::new(), false)
    };

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        layer,
        keyboard: None,
        pointer: None,
        width: 0,
        height: 0,
        scale: 1,
        configured: false,
        dirty: true,
        exit: false,
        had_focus: false,
        mode: initial_mode,
        quick_page: PageState::default(),
        apps_page: PageState::default(),
        modifiers: Modifiers::default(),
        quick_entries,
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
    if app.apps_loaded {
        app.refilter_apps();
    }

    // Spawn concurrent Quick status probes in background
    let tx_probe = tx.clone();
    thread::spawn(move || {
        let _ = tx_probe.send(BgMsg::QuickStates(probe_quick_states()));
    });

    // If opened in Quick mode, pre-load .desktop apps in background so Tab is instant too
    if !app.apps_loaded {
        let tx_apps = tx.clone();
        thread::spawn(move || {
            let _ = tx_apps.send(BgMsg::AppsLoaded(load_apps()));
        });
    }

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() {
            break;
        }
    }

    cleanup_pid();

    if let Some(action) = app.post_action.take() {
        match action {
            PostAction::Quick(act) => run_quick_action(&act),
            PostAction::Cmd(cmd) => spawn_detached(&cmd),
            PostAction::App(entry) => launch_app(&entry, &mut app.frecency),
        }
    }
}
