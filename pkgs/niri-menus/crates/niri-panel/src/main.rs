//! Native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango unified control panel for Niri.
//!
//! Architecture:
//! - Ephemeral on-demand single-instance overlay (zero idle daemon, zero idle RSS, 0.00 Hz idle wakeups).
//! - Anchored top-right beneath Waybar (`Audio | Wi-Fi | BT | VPN` tabs), click-outside or `Esc` closes.
//! - Smart IPC over `$XDG_RUNTIME_DIR/niri-panel.sock`: invoking `niri-panel <tab>` while open on
//!   the same tab closes it (toggle), while invoking a different tab switches tabs in-place.

mod audio;
mod bluetooth;
mod render;
mod vpn;
mod wifi;

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use calloop::channel::{self, Sender};
use calloop::generic::Generic;
use calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use calloop_wayland_source::WaylandSource;
use menu_core::draw::{present_shm, Rect};
use menu_core::input::TextInput;
use menu_core::sys::{detached_command, install_term_handler, wl_paste_text};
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

use crate::audio::AudioState;
use crate::bluetooth::BtState;
use crate::render::{render, FocusItemKind, HitAction, HitRegions, RenderState, Tab, WifiPwPrompt};
use crate::vpn::VpnState;
use crate::wifi::WifiState;

const WL_PASTE: &str = env!("WL_PASTE_BIN");
const PAVUCONTROL_BIN: &str = env!("PAVUCONTROL_BIN");
const NM_EDITOR_BIN: &str = env!("NM_EDITOR_BIN");
const BLUEMAN_BIN: &str = env!("BLUEMAN_BIN");
const SWAYNC_CLIENT_BIN: &str = env!("SWAYNC_CLIENT_BIN");

fn runtime_dir() -> PathBuf {
    PathBuf::from(env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into()))
}

fn sock_path() -> PathBuf {
    runtime_dir().join("niri-panel.sock")
}

fn lock_path() -> PathBuf {
    runtime_dir().join("niri-panel.lock")
}

fn swaync_offset_path() -> PathBuf {
    runtime_dir().join("niri-panel-swaync.css")
}

/// Atomically update SwayNC's runtime panel-offset CSS in `$XDG_RUNTIME_DIR` and trigger a
/// non-blocking CSS reload so floating notifications slide below the open panel and return
/// to the top edge on exit.
fn apply_swaync_offset(offset_px: Option<u32>, detached: bool) {
    let dst = swaync_offset_path();
    let tmp = runtime_dir().join("niri-panel-swaync.css.tmp");
    let css = match offset_px {
        Some(px) if px > 0 => format!(
            ".floating-notifications > scrolledwindow {{\n  margin-top: {px}px;\n}}\n"
        ),
        _ => String::new(),
    };
    if fs::write(&tmp, css).is_ok() {
        let _ = fs::rename(&tmp, &dst);
    }
    if detached {
        let _ = detached_command(SWAYNC_CLIENT_BIN)
            .args(["-rs", "-sw"])
            .spawn();
    } else {
        thread::spawn(|| {
            let _ = std::process::Command::new(SWAYNC_CLIENT_BIN)
                .args(["-rs", "-sw"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        });
    }
}

struct FileLock {
    _file: File,
}

impl FileLock {
    fn acquire() -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(lock_path())?;
        // SAFETY: `file.as_raw_fd()` is a valid open file descriptor.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self { _file: file })
    }
}

enum BgMsg {
    Audio(AudioState),
    Wifi(WifiState),
    Bt(BtState),
    Vpn(VpnState),
    Status(String, bool),
    BtScanDone,
}

struct WifiPromptState {
    ssid: String,
    input: TextInput,
    show_plain: bool,
}

struct DragSlider {
    id: u32,
    track: Rect,
    last_sent: Instant,
    last_pct: u32,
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

    tab: Tab,
    scroll: f64,
    selected: usize,
    kbd_active: bool,
    hover_pos: Option<(f64, f64)>,
    modifiers: Modifiers,
    hits: HitRegions,
    drag: Option<DragSlider>,

    audio: AudioState,
    wifi: WifiState,
    bt: BtState,
    vpn: VpnState,
    probed: [bool; 4],
    loading: bool,
    status_msg: Option<(String, bool)>,
    wifi_pw: Option<WifiPromptState>,
    fallback_cmd: Option<&'static str>,
    swaync_offset: Option<u32>,

    tx: Sender<BgMsg>,
}

impl App {
    fn tab_idx(tab: Tab) -> usize {
        match tab {
            Tab::Audio => 0,
            Tab::Wifi => 1,
            Tab::Bluetooth => 2,
            Tab::Vpn => 3,
        }
    }

    fn probe_tab(&mut self, tab: Tab, force_rescan: bool) {
        self.probed[Self::tab_idx(tab)] = true;
        self.loading = true;
        let tx = self.tx.clone();
        match tab {
            Tab::Audio => {
                thread::spawn(move || {
                    let _ = tx.send(BgMsg::Audio(audio::probe_audio()));
                });
            }
            Tab::Wifi => {
                if force_rescan {
                    self.status_msg = Some(("Scanning Wi-Fi networks…".into(), false));
                }
                thread::spawn(move || {
                    let st = wifi::probe_wifi(force_rescan);
                    let _ = tx.send(BgMsg::Wifi(st));
                    if force_rescan {
                        let _ = tx.send(BgMsg::Status("Wi-Fi scan complete".into(), false));
                    }
                });
            }
            Tab::Bluetooth => {
                if force_rescan {
                    self.bt.scanning = true;
                    self.status_msg = Some(("Scanning Bluetooth (6s)…".into(), false));
                    thread::spawn(move || {
                        bluetooth::scan_short();
                        let _ = tx.send(BgMsg::Bt(bluetooth::probe_bluetooth()));
                        let _ = tx.send(BgMsg::BtScanDone);
                        let _ = tx.send(BgMsg::Status("Bluetooth scan complete".into(), false));
                    });
                } else {
                    thread::spawn(move || {
                        let _ = tx.send(BgMsg::Bt(bluetooth::probe_bluetooth()));
                    });
                }
            }
            Tab::Vpn => {
                thread::spawn(move || {
                    let _ = tx.send(BgMsg::Vpn(vpn::probe_vpn()));
                });
            }
        }
    }

    fn switch_tab(&mut self, target: Tab) {
        if self.tab == target {
            return;
        }
        self.tab = target;
        self.scroll = 0.0;
        self.selected = 0;
        self.drag = None;
        self.wifi_pw = None;
        self.status_msg = None;
        if !self.probed[Self::tab_idx(target)] {
            self.probe_tab(target, false);
        } else if target == Tab::Audio {
            // Audio levels change frequently — always refresh on tab entry.
            self.probe_tab(Tab::Audio, false);
        }
        self.dirty = true;
    }

    fn set_local_volume(&mut self, id: u32, pct: u32) {
        let clamped = pct.min(100);
        for list in [&mut self.audio.sinks, &mut self.audio.streams, &mut self.audio.sources] {
            if let Some(node) = list.iter_mut().find(|n| n.id == id) {
                node.pct = clamped;
                if clamped > 0 {
                    node.muted = false;
                }
                return;
            }
        }
    }

    fn local_volume(&self, id: u32) -> Option<u32> {
        for list in [&self.audio.sinks, &self.audio.streams, &self.audio.sources] {
            if let Some(node) = list.iter().find(|n| n.id == id) {
                return Some(node.pct);
            }
        }
        None
    }

    fn apply_volume(&mut self, id: u32, pct: u32) {
        let clamped = pct.min(100);
        self.set_local_volume(id, clamped);
        self.dirty = true;
        thread::spawn(move || {
            audio::set_volume(id, clamped);
        });
    }

    fn clamp_scroll(&mut self) {
        let max_s = (self.hits.content_h - self.hits.viewport.h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max_s);
    }

    fn move_focus(&mut self, delta: isize) {
        let len = self.hits.focus_items.len();
        if len == 0 {
            return;
        }
        if !self.kbd_active {
            self.kbd_active = true;
            self.selected = self.selected.min(len - 1);
        } else {
            self.selected = (self.selected as isize + delta).clamp(0, (len - 1) as isize) as usize;
        }
        if let Some(item) = self.hits.focus_items.get(self.selected) {
            let vh = self.hits.viewport.h;
            if item.rel_y < self.scroll {
                self.scroll = item.rel_y;
            } else if item.rel_y + item.h > self.scroll + vh {
                self.scroll = item.rel_y + item.h - vh;
            }
            self.clamp_scroll();
        }
        self.dirty = true;
    }

    fn adjust_focused_volume(&mut self, delta: i32) {
        if self.tab != Tab::Audio {
            return;
        }
        let Some(item) = self.hits.focus_items.get(self.selected) else {
            return;
        };
        if let FocusItemKind::Audio { id, .. } = item.kind {
            self.kbd_active = true;
            if let Some(cur) = self.local_volume(id) {
                let nxt = (cur as i32 + delta).clamp(0, 100) as u32;
                self.apply_volume(id, nxt);
            }
        }
    }

    fn activate_focused(&mut self, prefer_mute: bool) {
        let Some(item) = self.hits.focus_items.get(self.selected).cloned() else {
            return;
        };
        self.kbd_active = true;
        match item.kind {
            FocusItemKind::Audio { id, can_default } => {
                if prefer_mute || !can_default {
                    self.handle_action(HitAction::AudioToggleMute(id), 0.0);
                } else {
                    self.handle_action(HitAction::AudioSetDefault(id), 0.0);
                }
            }
            FocusItemKind::Action(act) => self.handle_action(act, 0.0),
        }
    }

    fn handle_action(&mut self, action: HitAction, click_x: f64) {
        match action {
            HitAction::SwitchTab(t) => self.switch_tab(t),
            HitAction::Refresh => {
                let t = self.tab;
                self.probe_tab(t, true);
                self.dirty = true;
            }
            HitAction::OpenFallback => {
                self.fallback_cmd = Some(match self.tab {
                    Tab::Audio => PAVUCONTROL_BIN,
                    Tab::Wifi | Tab::Vpn => NM_EDITOR_BIN,
                    Tab::Bluetooth => BLUEMAN_BIN,
                });
                self.exit = true;
            }
            HitAction::AudioSetDefault(id) => {
                let tx = self.tx.clone();
                thread::spawn(move || {
                    audio::set_default(id);
                    let _ = tx.send(BgMsg::Audio(audio::probe_audio()));
                });
            }
            HitAction::AudioToggleMute(id) => {
                let tx = self.tx.clone();
                thread::spawn(move || {
                    audio::toggle_mute(id);
                    let _ = tx.send(BgMsg::Audio(audio::probe_audio()));
                });
            }
            HitAction::AudioSlider { id, track } => {
                let frac = ((click_x - track.x) / track.w).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round() as u32;
                self.apply_volume(id, pct);
                self.drag = Some(DragSlider {
                    id,
                    track,
                    last_sent: Instant::now(),
                    last_pct: pct,
                });
            }
            HitAction::WifiToggleRadio => {
                let next = !self.wifi.enabled;
                self.status_msg = Some((
                    if next { "Enabling Wi-Fi…".into() } else { "Disabling Wi-Fi…".into() },
                    false,
                ));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match wifi::toggle_radio(next) {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    thread::sleep(Duration::from_millis(350));
                    let _ = tx.send(BgMsg::Wifi(wifi::probe_wifi(next)));
                });
            }
            HitAction::WifiScan => {
                self.probe_tab(Tab::Wifi, true);
                self.dirty = true;
            }
            HitAction::WifiClickNetwork { ssid, active, saved, secured } => {
                if active {
                    self.status_msg = Some((format!("Disconnecting {ssid}…"), false));
                    self.dirty = true;
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        match wifi::disconnect_network(&ssid) {
                            Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                            Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                        }
                        let _ = tx.send(BgMsg::Wifi(wifi::probe_wifi(false)));
                    });
                } else if saved || !secured {
                    self.wifi_pw = None;
                    self.status_msg = Some((format!("Connecting to {ssid}…"), false));
                    self.dirty = true;
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        match wifi::connect_network(&ssid, saved, None) {
                            Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                            Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                        }
                        let _ = tx.send(BgMsg::Wifi(wifi::probe_wifi(false)));
                    });
                } else {
                    self.wifi_pw = Some(WifiPromptState {
                        ssid,
                        input: TextInput::default(),
                        show_plain: false,
                    });
                    self.scroll = 0.0;
                    self.dirty = true;
                }
            }
            HitAction::WifiPwToggleShow => {
                if let Some(ref mut p) = self.wifi_pw {
                    p.show_plain = !p.show_plain;
                    self.dirty = true;
                }
            }
            HitAction::WifiPwCancel => {
                self.wifi_pw = None;
                self.dirty = true;
            }
            HitAction::WifiPwSubmit => self.submit_wifi_pw(),
            HitAction::BtTogglePower => {
                let next = !self.bt.powered;
                self.status_msg = Some((
                    if next { "Enabling Bluetooth…".into() } else { "Disabling Bluetooth…".into() },
                    false,
                ));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match bluetooth::toggle_power(next) {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    thread::sleep(Duration::from_millis(250));
                    let _ = tx.send(BgMsg::Bt(bluetooth::probe_bluetooth()));
                });
            }
            HitAction::BtScan => {
                if !self.bt.scanning {
                    self.probe_tab(Tab::Bluetooth, true);
                    self.dirty = true;
                }
            }
            HitAction::BtToggleDevice { mac, name, connected, paired } => {
                self.status_msg = Some((
                    if connected {
                        format!("Disconnecting {name}…")
                    } else if paired {
                        format!("Connecting {name}…")
                    } else {
                        format!("Pairing & connecting {name}…")
                    },
                    false,
                ));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match bluetooth::toggle_device(&mac, &name, connected, paired) {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    let _ = tx.send(BgMsg::Bt(bluetooth::probe_bluetooth()));
                });
            }
            HitAction::TailscaleToggle => {
                let next = !self.vpn.tailscale.running;
                self.status_msg = Some((
                    if next { "Starting Tailscale…".into() } else { "Stopping Tailscale…".into() },
                    false,
                ));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match vpn::toggle_tailscale(next) {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    let _ = tx.send(BgMsg::Vpn(vpn::probe_vpn()));
                });
            }
            HitAction::TailscaleExitNode(ip) => {
                self.status_msg = Some(("Updating Tailscale exit node…".into(), false));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match vpn::set_tailscale_exit_node(&ip) {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    let _ = tx.send(BgMsg::Vpn(vpn::probe_vpn()));
                });
            }
            HitAction::BullVpnConnect(alias) => {
                self.status_msg = Some((format!("Connecting BullVPN ({alias})…"), false));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match vpn::bullvpn_connect(&alias) {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    let _ = tx.send(BgMsg::Vpn(vpn::probe_vpn()));
                });
            }
            HitAction::BullVpnDisconnect => {
                self.status_msg = Some(("Disconnecting BullVPN…".into(), false));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match vpn::bullvpn_disconnect() {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    let _ = tx.send(BgMsg::Vpn(vpn::probe_vpn()));
                });
            }
            HitAction::NmVpnToggle { name, active } => {
                self.status_msg = Some((
                    format!("{} {name}…", if active { "Disconnecting" } else { "Connecting" }),
                    false,
                ));
                self.dirty = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match vpn::toggle_nm_vpn(&name, active) {
                        Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                        Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
                    }
                    let _ = tx.send(BgMsg::Vpn(vpn::probe_vpn()));
                });
            }
        }
    }

    fn submit_wifi_pw(&mut self) {
        let Some(p) = self.wifi_pw.take() else {
            return;
        };
        let ssid = p.ssid;
        let pw = p.input.text;
        self.status_msg = Some((format!("Connecting to {ssid}…"), false));
        self.dirty = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            match wifi::connect_network(&ssid, false, Some(&pw)) {
                Ok(m) => { let _ = tx.send(BgMsg::Status(m, false)); }
                Err(e) => { let _ = tx.send(BgMsg::Status(e, true)); }
            }
            let _ = tx.send(BgMsg::Wifi(wifi::probe_wifi(false)));
        });
    }

    fn draw(&mut self, _qh: &QueueHandle<Self>) {
        if !self.configured {
            return;
        }
        let st = RenderState {
            width: self.width as f64,
            height: self.height as f64,
            tab: self.tab,
            scroll: self.scroll,
            selected: self.selected,
            kbd_active: self.kbd_active,
            hover_pos: self.hover_pos,
            audio: &self.audio,
            wifi: &self.wifi,
            bt: &self.bt,
            vpn: &self.vpn,
            loading: self.loading,
            status_msg: self
                .status_msg
                .as_ref()
                .map(|(s, err)| (s.as_str(), *err)),
            wifi_pw: self.wifi_pw.as_ref().map(|p| WifiPwPrompt {
                ssid: &p.ssid,
                input: &p.input,
                show_plain: p.show_plain,
            }),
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
            if !self.hits.focus_items.is_empty() {
                self.selected = self.selected.min(self.hits.focus_items.len() - 1);
            } else {
                self.selected = 0;
            }
            self.clamp_scroll();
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
        self.width = cfg.new_size.0.max(500);
        self.height = cfg.new_size.1.max(500);
        self.dirty_bounds = None;
        self.configured = true;
        self.dirty = true;
        self.draw(qh);
        // Waybar reserves 32px at top on Top layer where SwayNC floating toasts anchor;
        // shift toasts cleanly 8px below niri-panel's bottom edge.
        let panel_bottom = self.hits.panel.y + self.hits.panel.h;
        let offset = (panel_bottom - 32.0 + 8.0).max(0.0).round() as u32;
        if self.swaync_offset != Some(offset) {
            self.swaync_offset = Some(offset);
            apply_swaync_offset(Some(offset), false);
        }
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

        // Inline Wi-Fi password input mode
        if self.wifi_pw.is_some() {
            match ks {
                Keysym::Escape => {
                    if !is_repeat {
                        self.wifi_pw = None;
                        self.dirty = true;
                        self.draw(qh);
                    }
                    return;
                }
                Keysym::Return | Keysym::KP_Enter => {
                    if !is_repeat {
                        self.submit_wifi_pw();
                        self.draw(qh);
                    }
                    return;
                }
                _ => {}
            }
            if let Some(ref mut p) = self.wifi_pw {
                if ctrl && !alt && !sup {
                    match ks {
                        Keysym::a | Keysym::A => { p.input.select_all(); self.dirty = true; }
                        Keysym::v | Keysym::V if !is_repeat => {
                            if let Some(clip) = wl_paste_text(WL_PASTE) {
                                p.input.insert_str(clip.trim_matches(&['\r', '\n'][..]));
                                self.dirty = true;
                            }
                        }
                        Keysym::w | Keysym::W | Keysym::BackSpace => {
                            p.input.delete_word_backward();
                            self.dirty = true;
                        }
                        _ => {}
                    }
                } else {
                    match ks {
                        Keysym::BackSpace => { p.input.backspace(); self.dirty = true; }
                        Keysym::Delete => { p.input.delete_forward(); self.dirty = true; }
                        Keysym::Left => { p.input.move_left(shift); self.dirty = true; }
                        Keysym::Right => { p.input.move_right(shift); self.dirty = true; }
                        Keysym::Home => { p.input.move_home(shift); self.dirty = true; }
                        Keysym::End => { p.input.move_end(shift); self.dirty = true; }
                        _ if !alt && !sup => {
                            if let Some(utf8) = ev.utf8 {
                                let clean: String = utf8.chars().filter(|c| !c.is_control()).collect();
                                if !clean.is_empty() {
                                    p.input.insert_str(&clean);
                                    self.dirty = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if self.dirty { self.draw(qh); }
            return;
        }

        if ks == Keysym::Escape || (!ctrl && !alt && !sup && matches!(ks, Keysym::q | Keysym::Q)) {
            if !is_repeat { self.exit = true; }
            return;
        }
        if ks == Keysym::Down || matches!(ks, Keysym::j | Keysym::J) || (ctrl && matches!(ks, Keysym::n | Keysym::N)) {
            self.move_focus(1);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Up || matches!(ks, Keysym::k | Keysym::K) || (ctrl && matches!(ks, Keysym::p | Keysym::P)) {
            self.move_focus(-1);
            self.draw(qh);
            return;
        }
        if ks == Keysym::Right || matches!(ks, Keysym::l | Keysym::L) {
            self.adjust_focused_volume(5);
            if self.dirty { self.draw(qh); }
            return;
        }
        if ks == Keysym::Left || matches!(ks, Keysym::h | Keysym::H) {
            self.adjust_focused_volume(-5);
            if self.dirty { self.draw(qh); }
            return;
        }
        if is_repeat {
            return;
        }
        match ks {
            Keysym::Tab => { self.kbd_active = true; self.switch_tab(if shift { self.tab.prev() } else { self.tab.next() }); }
            Keysym::ISO_Left_Tab => { self.kbd_active = true; self.switch_tab(self.tab.prev()); }
            Keysym::_1 => { self.kbd_active = true; self.switch_tab(Tab::Audio); }
            Keysym::_2 => { self.kbd_active = true; self.switch_tab(Tab::Wifi); }
            Keysym::_3 => { self.kbd_active = true; self.switch_tab(Tab::Bluetooth); }
            Keysym::_4 => { self.kbd_active = true; self.switch_tab(Tab::Vpn); }
            Keysym::Return | Keysym::KP_Enter => self.activate_focused(false),
            Keysym::space | Keysym::m | Keysym::M => self.activate_focused(true),
            Keysym::r | Keysym::R | Keysym::s | Keysym::S => {
                let t = self.tab;
                self.probe_tab(t, true);
                self.dirty = true;
            }
            Keysym::g | Keysym::G => self.handle_action(HitAction::OpenFallback, 0.0),
            _ => {}
        }
        if self.dirty && !self.exit { self.draw(qh); }
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            let (x, y) = ev.position;
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    self.hover_pos = Some((x, y));
                    if self.hits.panel.contains(x, y) {
                        self.kbd_active = false;
                    }
                    if let Some(ref mut drag) = self.drag {
                        let frac = ((x - drag.track.x) / drag.track.w).clamp(0.0, 1.0);
                        let pct = (frac * 100.0).round() as u32;
                        if pct != drag.last_pct {
                            let id = drag.id;
                            let send_now = drag.last_sent.elapsed() >= Duration::from_millis(25);
                            drag.last_pct = pct;
                            if send_now {
                                drag.last_sent = Instant::now();
                            }
                            self.set_local_volume(id, pct);
                            if send_now {
                                thread::spawn(move || audio::set_volume(id, pct));
                            }
                            self.dirty = true;
                        }
                    } else if self.hits.panel.contains(x, y) {
                        self.dirty = true;
                    }
                }
                PointerEventKind::Leave { .. } => {
                    self.hover_pos = None;
                    if self.drag.is_none() {
                        self.dirty = true;
                    }
                }
                PointerEventKind::Press { button, .. } => {
                    if !self.hits.panel.contains(x, y) {
                        self.exit = true;
                        return;
                    }
                    if button != BTN_LEFT {
                        continue;
                    }
                    // Iterate in reverse so smaller nested buttons (mute/toggle) win over outer cards.
                    let hit = self
                        .hits
                        .targets
                        .iter()
                        .rev()
                        .find(|t| t.rect.contains(x, y))
                        .map(|t| t.action.clone());
                    if let Some(action) = hit {
                        self.handle_action(action, x);
                        if self.exit {
                            return;
                        }
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    if button == BTN_LEFT {
                        if let Some(drag) = self.drag.take() {
                            let id = drag.id;
                            let pct = drag.last_pct;
                            thread::spawn(move || audio::set_volume(id, pct));
                            self.dirty = true;
                        }
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let step_down = vertical.discrete > 0 || vertical.absolute > 0.0;
                    let step_up = vertical.discrete < 0 || vertical.absolute < 0.0;
                    if !step_down && !step_up {
                        continue;
                    }
                    // Scroll over an audio card adjusts its volume in ±5% steps when list doesn't need scrolling,
                    // or when pointer is directly over the slider half of the card.
                    let mut handled_vol = false;
                    if self.tab == Tab::Audio {
                        if let Some((id, card_r)) = self
                            .hits
                            .scroll_sliders
                            .iter()
                            .find(|(_, r)| r.contains(x, y))
                            .copied()
                        {
                            let over_slider = y >= card_r.y + 28.0;
                            let list_fits = self.hits.content_h <= self.hits.viewport.h + 1.0;
                            if over_slider || list_fits {
                                if let Some(cur) = self.local_volume(id) {
                                    let nxt = if step_up {
                                        (cur + 5).min(100)
                                    } else {
                                        cur.saturating_sub(5)
                                    };
                                    self.apply_volume(id, nxt);
                                    handled_vol = true;
                                }
                            }
                        }
                    }
                    if !handled_vol && self.hits.viewport.contains(x, y) {
                        self.scroll += if step_down { 38.0 } else { -38.0 };
                        self.clamp_scroll();
                        self.dirty = true;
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

/// If another `niri-panel` instance is running, send `tab` over the IPC socket and return `true`.
fn try_forward_to_existing(tab: Tab) -> bool {
    let sock = sock_path();
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return false;
    };
    let _ = stream.write_all(tab.as_str().as_bytes());
    let _ = stream.write_all(b"\n");
    let _ = stream.flush();
    true
}

fn bind_ipc_listener() -> std::io::Result<UnixListener> {
    let sock = sock_path();
    let _ = fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let initial_tab = args
        .get(1)
        .map(|s| Tab::from_arg(s))
        .unwrap_or(Tab::Audio);

    if args.iter().any(|a| a == "--dump") {
        println!("{:#?}", audio::probe_audio());
        println!("{:#?}", wifi::probe_wifi(false));
        println!("{:#?}", bluetooth::probe_bluetooth());
        println!("{:#?}", vpn::probe_vpn());
        return;
    }

    let listener = {
        let _lock = FileLock::acquire().ok();
        if try_forward_to_existing(initial_tab) {
            return;
        }
        match bind_ipc_listener() {
            Ok(l) => l,
            Err(_) => return,
        }
    };

    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(_) => {
            let _ = fs::remove_file(sock_path());
            return;
        }
    };
    let (globals, event_queue) = registry_queue_init(&conn).expect("failed to init globals");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor unavailable");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("wlr-layer-shell unavailable");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm unavailable");
    let pool = SlotPool::new(3440 * 1440 * 4, &shm).expect("failed to create shm pool");

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("niri-panel"), None);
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

    let qh_ipc = qh.clone();
    let ipc_src = Generic::new(listener, Interest::READ, Mode::Level);
    loop_handle
        .insert_source(ipc_src, move |_, wrapper, app: &mut App| {
            let l: &UnixListener = wrapper;
            loop {
                match l.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
                        let reader = BufReader::new(stream);
                        for line in reader.lines().map_while(Result::ok) {
                            let req = Tab::from_arg(line.trim());
                            if req == app.tab {
                                app.exit = true;
                                return Ok(PostAction::Continue);
                            } else {
                                app.switch_tab(req);
                                if app.dirty && !app.exit {
                                    app.draw(&qh_ipc);
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
            Ok(PostAction::Continue)
        })
        .expect("failed to insert IPC source");

    let (tx, rx) = channel::channel::<BgMsg>();
    let qh_bg = qh.clone();
    loop_handle
        .insert_source(rx, move |ev, _, app: &mut App| {
            if let channel::Event::Msg(msg) = ev {
                match msg {
                    BgMsg::Audio(st) => {
                        app.audio = st;
                        if app.tab == Tab::Audio { app.loading = false; }
                    }
                    BgMsg::Wifi(st) => {
                        app.wifi = st;
                        if app.tab == Tab::Wifi { app.loading = false; }
                    }
                    BgMsg::Bt(st) => {
                        let scanning = app.bt.scanning;
                        app.bt = st;
                        app.bt.scanning = scanning;
                        if app.tab == Tab::Bluetooth { app.loading = false; }
                    }
                    BgMsg::BtScanDone => {
                        app.bt.scanning = false;
                    }
                    BgMsg::Vpn(st) => {
                        app.vpn = st;
                        if app.tab == Tab::Vpn { app.loading = false; }
                    }
                    BgMsg::Status(text, is_err) => {
                        app.status_msg = Some((text, is_err));
                    }
                }
                app.dirty = true;
                if !app.exit {
                    app.draw(&qh_bg);
                }
            }
        })
        .expect("failed to insert bg channel");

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
        tab: initial_tab,
        scroll: 0.0,
        selected: 0,
        kbd_active: true,
        hover_pos: None,
        modifiers: Modifiers::default(),
        hits: HitRegions::default(),
        drag: None,
        audio: AudioState::default(),
        wifi: WifiState::default(),
        bt: BtState::default(),
        vpn: VpnState::default(),
        probed: [false; 4],
        loading: true,
        status_msg: None,
        wifi_pw: None,
        fallback_cmd: None,
        swaync_offset: None,
        tx,
    };
    app.probe_tab(initial_tab, false);

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() {
            break;
        }
    }

    if app.swaync_offset.take().is_some() {
        apply_swaync_offset(None, true);
    }

    if let Ok(_lock) = FileLock::acquire() {
        let _ = fs::remove_file(sock_path());
    }

    if let Some(cmd) = app.fallback_cmd.take() {
        let _ = detached_command(cmd).spawn();
    }
}
