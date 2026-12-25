//! Native Rust Wayland (`wlr-layer-shell`) + Cairo/Pango OSD for volume, mic, and brightness.
//!
//! Architecture:
//! - Ephemeral, on-demand single-instance overlay (zero idle daemon, zero idle RSS, 0.00 Hz idle wakeups).
//! - CLI adjusts volume/mic (`wpctl`) or brightness (`brightnessctl`), reads the updated value, and
//!   sends a JSON line over `$XDG_RUNTIME_DIR/niri-osd.sock`.
//! - Socket creation and shutdown are serialized with `flock(LOCK_EX)` on `$XDG_RUNTIME_DIR/niri-osd.lock`
//!   so rapid 40 Hz key repeats or simultaneous volume+brightness triggers never drop or race.
//! - Anchored bottom-left (`margin_bottom = 20`, `margin_left = 20`), click-through empty input region,
//!   `KeyboardInteractivity::None`, `Layer::Overlay`.
//! - Distinct channels (Audio, Mic, Brightness) stack vertically bottom-up without overlap,
//!   each with its own independent 3-second expiry timer.

mod render;

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction, RegistrationToken};
use calloop_wayland_source::WaylandSource;
use menu_core::draw::present_shm;
use menu_core::sys::install_term_handler;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    registry_handlers,
};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Connection, QueueHandle};

use crate::render::{render, surface_size, OsdEvent, OsdKind};

const WPCTL_BIN: &str = env!("WPCTL_BIN");
const BRIGHTNESSCTL_BIN: &str = env!("BRIGHTNESSCTL_BIN");
const OSD_TIMEOUT: Duration = Duration::from_secs(3);
const MARGIN_BOTTOM: i32 = 20;
const MARGIN_LEFT: i32 = 20;
const LISTEN_FD: RawFd = 3;

fn runtime_dir() -> PathBuf {
    PathBuf::from(env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into()))
}

fn sock_path() -> PathBuf {
    runtime_dir().join("niri-osd.sock")
}

fn lock_path() -> PathBuf {
    runtime_dir().join("niri-osd.lock")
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
        // SAFETY: `file.as_raw_fd()` is a valid open file descriptor for the lifetime of `file`.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
        if rc != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self { _file: file })
    }
}

/// Normalizes `+5%` / `-5%` into `5%+` / `5%-` (expected by both `wpctl` and `brightnessctl`).
fn normalize_step(arg: &str) -> String {
    if let Some(rest) = arg.strip_prefix('+') {
        format!("{rest}+")
    } else if let Some(rest) = arg.strip_prefix('-') {
        format!("{rest}-")
    } else {
        arg.to_string()
    }
}

/// Parses `wpctl get-volume` output, e.g. `Volume: 0.40` or `Volume: 0.40 [MUTED]`.
fn parse_wpctl_volume(out: &str) -> Option<(u32, bool)> {
    let trimmed = out.trim();
    let val = trimmed.split_whitespace().nth(1)?;
    let f: f64 = val.parse().ok()?;
    let pct = (f * 100.0).round().max(0.0) as u32;
    let muted = trimmed.contains("[MUTED]");
    Some((pct, muted))
}

/// Parses `brightnessctl -m` CSV output, e.g. `amdgpu_bl1,backlight,36047,55%,65535`.
fn parse_brightness_csv(out: &str) -> Option<u32> {
    let line = out.lines().find(|l| !l.trim().is_empty())?;
    let mut cols = line.split(',');
    let _dev = cols.next()?;
    let _cls = cols.next()?;
    let cur = cols.next()?.trim().parse::<f64>().ok();
    let pct_col = cols.next()?;
    let max = cols.next().and_then(|s| s.trim().parse::<f64>().ok());

    if let (Some(c), Some(m)) = (cur, max) {
        if m > 0.0 {
            return Some(((c / m) * 100.0).round().clamp(0.0, 100.0) as u32);
        }
    }
    pct_col.trim().trim_end_matches('%').parse::<u32>().ok()
}

fn wpctl_query(node: &str) -> Option<(u32, bool)> {
    let out = Command::new(WPCTL_BIN)
        .args(["get-volume", node])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_wpctl_volume(&String::from_utf8_lossy(&out.stdout))
}

fn exec_audio(kind: OsdKind, action: &str) -> Option<OsdEvent> {
    let node = match kind {
        OsdKind::Audio => "@DEFAULT_AUDIO_SINK@",
        OsdKind::Mic => "@DEFAULT_AUDIO_SOURCE@",
        OsdKind::Brightness => return None,
    };

    match action {
        "show" => {}
        "mute" => {
            let _ = Command::new(WPCTL_BIN)
                .args(["set-mute", node, "toggle"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        step => {
            let norm = normalize_step(step);
            let mut cmd = Command::new(WPCTL_BIN);
            cmd.arg("set-volume");
            if norm.ends_with('+') {
                cmd.args(["-l", "1.0"]);
            }
            cmd.args([node, &norm])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let _ = cmd.status();
        }
    }

    let (pct, muted) = wpctl_query(node)?;
    Some(OsdEvent { kind, pct, muted })
}

fn exec_brightness(action: &str) -> Option<OsdEvent> {
    let out = match action {
        "show" => Command::new(BRIGHTNESSCTL_BIN)
            .args(["-m", "info"])
            .stderr(Stdio::null())
            .output()
            .ok()?,
        step => {
            let norm = normalize_step(step);
            Command::new(BRIGHTNESSCTL_BIN)
                .args(["-m", "set", &norm])
                .stderr(Stdio::null())
                .output()
                .ok()?
        }
    };
    if !out.status.success() {
        return None;
    }
    let pct = parse_brightness_csv(&String::from_utf8_lossy(&out.stdout))?;
    Some(OsdEvent {
        kind: OsdKind::Brightness,
        pct,
        muted: false,
    })
}

fn send_line(sock: &Path, line: &str) -> std::io::Result<()> {
    let mut stream = UnixStream::connect(sock)?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()
}

/// Delivers `event` to an existing overlay or spawns `--serve` holding a freshly bound socket.
/// Serialized with `flock(LOCK_EX)` so concurrent triggers never race or drop events.
fn dispatch_event(event: OsdEvent) -> std::io::Result<()> {
    let payload = serde_json::to_string(&event)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let sock = sock_path();

    let _lock = FileLock::acquire()?;
    if send_line(&sock, &payload).is_ok() {
        return Ok(());
    }

    let _ = fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock)?;
    listener.set_nonblocking(true)?;
    let raw_fd = listener.as_raw_fd();

    // Queue our own initial event onto the listening socket BEFORE spawning `--serve`
    // so `--serve` immediately sees it (plus any rapid repeats) on startup.
    let _ = send_line(&sock, &payload);

    let exe = env::current_exe()?;
    let mut cmd = Command::new(exe);
    cmd.arg("--serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    // SAFETY: CLI process is single-threaded; `setsid`, `dup2`, and `fcntl` are all
    // async-signal-safe syscalls. `raw_fd` stays open in the parent until `spawn()` returns.
    unsafe {
        cmd.pre_exec(move || {
            let _ = libc::setsid();
            if raw_fd != LISTEN_FD {
                if libc::dup2(raw_fd, LISTEN_FD) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            if libc::fcntl(LISTEN_FD, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    cmd.spawn()?;
    drop(listener);
    Ok(())
}

// ---------------------------------------------------------------------------
// Overlay Server (`niri-osd --serve`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Slot {
    event: OsdEvent,
    expires_at: Instant,
}

#[derive(Default)]
struct SlotTracker {
    slots: Vec<Slot>,
}

impl SlotTracker {
    /// Updates an existing slot in-place (preserving stack order) or appends a new slot above it.
    fn upsert(&mut self, event: OsdEvent, now: Instant) {
        let expires_at = now + OSD_TIMEOUT;
        if let Some(slot) = self.slots.iter_mut().find(|s| s.event.kind == event.kind) {
            slot.event = event;
            slot.expires_at = expires_at;
        } else {
            self.slots.push(Slot { event, expires_at });
        }
    }

    /// Removes expired slots; returns `true` if any slot was removed.
    fn prune(&mut self, now: Instant) -> bool {
        let before = self.slots.len();
        self.slots.retain(|s| s.expires_at > now);
        self.slots.len() != before
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.slots.iter().map(|s| s.expires_at).min()
    }

    fn events(&self) -> Vec<OsdEvent> {
        self.slots.iter().map(|s| s.event).collect()
    }

    fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

fn drain_listener(listener: &UnixListener, tracker: &mut SlotTracker) -> bool {
    let mut changed = false;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(ev) = serde_json::from_str::<OsdEvent>(line.trim()) {
                        tracker.upsert(ev, Instant::now());
                        changed = true;
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }
    changed
}

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    loop_handle: LoopHandle<'static, App>,

    configured_w: u32,
    configured_h: u32,
    target_w: u32,
    target_h: u32,
    scale: i32,
    configured: bool,
    exit: bool,

    tracker: SlotTracker,
    timer_token: Option<RegistrationToken>,
    listener_fd: RawFd,
}

impl App {
    fn sync_timer(&mut self) {
        if let Some(tok) = self.timer_token.take() {
            self.loop_handle.remove(tok);
        }
        if let Some(deadline) = self.tracker.next_deadline() {
            if let Ok(tok) = self
                .loop_handle
                .insert_source(Timer::from_deadline(deadline), |_, _, app: &mut App| {
                    app.on_timer_fired();
                    TimeoutAction::Drop
                })
            {
                self.timer_token = Some(tok);
            }
        }
    }

    fn on_timer_fired(&mut self) {
        self.timer_token = None;
        let now = Instant::now();
        self.tracker.prune(now);

        if self.tracker.is_empty() {
            // Race-free shutdown: acquire flock, drain any last-microsecond connections,
            // and only unlink & exit if the queue is genuinely empty.
            if let Ok(_lock) = FileLock::acquire() {
                // SAFETY: `listener_fd` is owned by the calloop Generic source for the lifetime of the loop.
                // Dup it temporarily so `UnixListener`'s Drop never closes the live calloop fd.
                let dup_fd = unsafe { libc::dup(self.listener_fd) };
                if dup_fd >= 0 {
                    let tmp_listener = unsafe { UnixListener::from_raw_fd(dup_fd) };
                    let _ = tmp_listener.set_nonblocking(true);
                    drain_listener(&tmp_listener, &mut self.tracker);
                }

                if self.tracker.is_empty() {
                    let _ = fs::remove_file(sock_path());
                    self.exit = true;
                    return;
                }
            } else {
                self.exit = true;
                return;
            }
        }

        self.sync_timer();
        self.sync_surface_or_draw();
    }

    fn sync_surface_or_draw(&mut self) {
        if self.tracker.is_empty() || self.exit {
            return;
        }
        let (want_w, want_h) = surface_size(self.tracker.slots.len());
        if want_w != self.target_w || want_h != self.target_h {
            self.target_w = want_w;
            self.target_h = want_h;
            self.layer.set_size(want_w, want_h);
            self.layer.commit();
            return;
        }
        if self.configured && self.configured_w == want_w && self.configured_h == want_h {
            self.draw();
        }
    }

    fn draw(&mut self) {
        if !self.configured || self.tracker.is_empty() {
            return;
        }
        let items = self.tracker.events();
        let mut dirty_bounds = None;
        present_shm(
            &mut self.pool,
            self.layer.wl_surface(),
            self.configured_w,
            self.configured_h,
            self.scale,
            &mut dirty_bounds,
            |cr| render(cr, &items),
        );
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        f: i32,
    ) {
        if self.scale != f {
            self.scale = f;
            self.draw();
        }
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
    }
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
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
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        cfg: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.configured_w = if cfg.new_size.0 > 0 {
            cfg.new_size.0
        } else {
            self.target_w
        };
        self.configured_h = if cfg.new_size.1 > 0 {
            cfg.new_size.1
        } else {
            self.target_h
        };
        self.configured = true;

        if self.configured_w != self.target_w || self.configured_h != self.target_h {
            self.layer.set_size(self.target_w, self.target_h);
            self.layer.commit();
        } else {
            self.draw();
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
delegate_layer!(App);
delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

fn acquire_server_listener() -> std::io::Result<UnixListener> {
    // Check if our parent passed an already-bound listening socket on fd 3.
    // SAFETY: `fcntl(F_GETFD)` safely probes whether fd 3 is open without modifying state.
    let flags = unsafe { libc::fcntl(LISTEN_FD, libc::F_GETFD) };
    if flags >= 0 {
        let _ = unsafe { libc::fcntl(LISTEN_FD, libc::F_SETFD, flags | libc::FD_CLOEXEC) };
        let listener = unsafe { UnixListener::from_raw_fd(LISTEN_FD) };
        listener.set_nonblocking(true)?;
        return Ok(listener);
    }

    let _lock = FileLock::acquire()?;
    let sock = sock_path();
    let _ = fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn run_server() {
    let listener = match acquire_server_listener() {
        Ok(l) => l,
        Err(_) => return,
    };

    let mut tracker = SlotTracker::default();
    drain_listener(&listener, &mut tracker);
    if tracker.is_empty() {
        if let Ok(_lock) = FileLock::acquire() {
            drain_listener(&listener, &mut tracker);
            if tracker.is_empty() {
                let _ = fs::remove_file(sock_path());
                return;
            }
        } else {
            return;
        }
    }

    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(_) => {
            if let Ok(_lock) = FileLock::acquire() {
                let _ = fs::remove_file(sock_path());
            }
            return;
        }
    };
    let (globals, event_queue) =
        registry_queue_init(&conn).expect("failed to init Wayland globals");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor unavailable");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("wlr-layer-shell unavailable");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm unavailable");

    // Generous memfd for up to 3 vertically stacked cards at 2x scale, double-buffered (~2.6 MB virtual).
    let pool = SlotPool::new(512 * 640 * 4 * 2, &shm).expect("failed to create shm pool");

    let (init_w, init_h) = surface_size(tracker.slots.len());
    let surface = compositor.create_surface(&qh);
    if let Ok(empty_region) = Region::new(&compositor) {
        surface.set_input_region(Some(empty_region.wl_region()));
    }

    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("niri-osd"), None);
    layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
    layer.set_margin(0, 0, MARGIN_BOTTOM, MARGIN_LEFT);
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_size(init_w, init_h);
    layer.commit();

    let mut event_loop: EventLoop<App> = EventLoop::try_new().expect("failed to create calloop");
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue)
        .insert(loop_handle.clone())
        .expect("failed to insert wayland source");

    let listener_fd = listener.as_raw_fd();
    let ipc_source = Generic::new(listener, Interest::READ, Mode::Level);
    loop_handle
        .insert_source(ipc_source, |_, wrapper, app: &mut App| {
            let listener: &UnixListener = wrapper;
            if drain_listener(listener, &mut app.tracker) {
                app.sync_timer();
                app.sync_surface_or_draw();
            }
            Ok(PostAction::Continue)
        })
        .expect("failed to insert IPC socket source");

    install_term_handler(&loop_handle, |app: &mut App| {
        if let Ok(_lock) = FileLock::acquire() {
            let _ = fs::remove_file(sock_path());
        }
        app.exit = true;
    });

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        layer,
        loop_handle,
        configured_w: 0,
        configured_h: 0,
        target_w: init_w,
        target_h: init_h,
        scale: 1,
        configured: false,
        exit: false,
        tracker,
        timer_token: None,
        listener_fd,
    };
    app.sync_timer();

    while !app.exit {
        if event_loop.dispatch(None, &mut app).is_err() {
            break;
        }
    }
}

fn usage() {
    eprintln!(
        "Usage:\n  \
         niri-osd volume <+5%|-5%|5%+|5%-|mute|show>\n  \
         niri-osd mic <mute|show|+5%|-5%>\n  \
         niri-osd brightness <+5%|-5%|5%+|5%-|show>"
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.get(1).map(String::as_str) == Some("--serve") {
        run_server();
        return;
    }

    let (Some(channel), Some(action)) = (args.get(1).map(String::as_str), args.get(2).map(String::as_str)) else {
        usage();
        std::process::exit(2);
    };

    let event = match channel {
        "volume" | "audio" => exec_audio(OsdKind::Audio, action),
        "mic" | "microphone" => exec_audio(OsdKind::Mic, action),
        "brightness" => exec_brightness(action),
        _ => {
            usage();
            std::process::exit(2);
        }
    };

    if let Some(ev) = event {
        let _ = dispatch_event(ev);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_steps() {
        assert_eq!(normalize_step("+5%"), "5%+");
        assert_eq!(normalize_step("-5%"), "5%-");
        assert_eq!(normalize_step("5%+"), "5%+");
        assert_eq!(normalize_step("5%-"), "5%-");
    }

    #[test]
    fn parses_wpctl_output() {
        assert_eq!(parse_wpctl_volume("Volume: 0.40\n"), Some((40, false)));
        assert_eq!(
            parse_wpctl_volume("Volume: 0.65 [MUTED]\n"),
            Some((65, true))
        );
        assert_eq!(parse_wpctl_volume("Volume: 1.00"), Some((100, false)));
        assert_eq!(parse_wpctl_volume(""), None);
    }

    #[test]
    fn parses_brightnessctl_csv() {
        assert_eq!(
            parse_brightness_csv("amdgpu_bl1,backlight,36047,55%,65535\n"),
            Some(55)
        );
        assert_eq!(
            parse_brightness_csv("amdgpu_bl1,backlight,65535,100%,65535\n"),
            Some(100)
        );
        assert_eq!(
            parse_brightness_csv("amdgpu_bl1,backlight,0,0%,65535\n"),
            Some(0)
        );
    }

    #[test]
    fn tracks_stacked_slots_and_independent_expiry() {
        use crate::render::card_y;

        let t0 = Instant::now();
        let mut tr = SlotTracker::default();

        tr.upsert(
            OsdEvent {
                kind: OsdKind::Audio,
                pct: 40,
                muted: false,
            },
            t0,
        );
        assert_eq!(tr.events().len(), 1);
        assert_eq!(surface_size(1), (232, 62));
        assert_eq!(card_y(0, 1), 0.0);

        // 1s later: brightness changes simultaneously -> stacks above audio while audio stays pinned at bottom
        let t1 = t0 + Duration::from_secs(1);
        tr.upsert(
            OsdEvent {
                kind: OsdKind::Brightness,
                pct: 80,
                muted: false,
            },
            t1,
        );
        let evs = tr.events();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].kind, OsdKind::Audio);
        assert_eq!(evs[1].kind, OsdKind::Brightness);
        assert_eq!(surface_size(evs.len()), (232, 134));
        assert_eq!(card_y(0, 2), 72.0);
        assert_eq!(card_y(1, 2), 0.0);

        // 0.5s later: mic toggles -> stacks at top, audio stays bottom, brightness middle
        let t2 = t0 + Duration::from_millis(1500);
        tr.upsert(
            OsdEvent {
                kind: OsdKind::Mic,
                pct: 50,
                muted: true,
            },
            t2,
        );
        let evs = tr.events();
        assert_eq!(evs.len(), 3);
        assert_eq!(surface_size(evs.len()), (232, 206));
        assert_eq!(card_y(0, 3), 144.0);
        assert_eq!(card_y(1, 3), 72.0);
        assert_eq!(card_y(2, 3), 0.0);

        // At t0 + 3s: audio expires, brightness drops to bottom and mic stays above it
        assert!(tr.prune(t0 + Duration::from_secs(3)));
        let evs = tr.events();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].kind, OsdKind::Brightness);
        assert_eq!(evs[1].kind, OsdKind::Mic);
        assert_eq!(surface_size(evs.len()), (232, 134));

        // At t1 + 3s: brightness expires, mic stays alone
        assert!(tr.prune(t1 + Duration::from_secs(3)));
        let evs = tr.events();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].kind, OsdKind::Mic);
        assert_eq!(surface_size(evs.len()), (232, 62));

        // At t2 + 3s: mic expires too
        assert!(tr.prune(t2 + Duration::from_secs(3)));
        assert!(tr.is_empty());
    }
}
