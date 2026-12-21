//! Shared PID-file toggle (via direct `libc::kill`), clean `SIGTERM` calloop handling,
//! and Wayland clipboard helpers (`wl-copy` / `wl-paste`).

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use calloop::signals::{Signal, Signals};
use calloop::LoopHandle;

pub fn pid_file(name: &str) -> PathBuf {
    let dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(dir).join(format!("{name}.pid"))
}

/// If another instance of `name` is running, sends `SIGTERM` directly via `libc::kill`
/// and returns `true` (caller should exit immediately). Otherwise writes our PID.
pub fn toggle_existing(name: &str) -> bool {
    let p = pid_file(name);
    if let Ok(txt) = fs::read_to_string(&p) {
        if let Ok(old_pid) = txt.trim().parse::<i32>() {
            let me = std::process::id() as i32;
            if old_pid > 0 && old_pid != me {
                // SAFETY: sending SIGTERM to a validated positive PID is async-safe.
                let rc = unsafe { libc::kill(old_pid, libc::SIGTERM) };
                if rc == 0 {
                    return true;
                }
                let _ = fs::remove_file(&p);
            }
        } else {
            let _ = fs::remove_file(&p);
        }
    }
    let _ = fs::write(&p, std::process::id().to_string());
    false
}

pub fn cleanup_pid(name: &str) {
    let p = pid_file(name);
    if let Ok(txt) = fs::read_to_string(&p) {
        if txt.trim() == std::process::id().to_string() {
            let _ = fs::remove_file(&p);
        }
    }
}

/// Registers a `calloop` `SIGTERM`/`SIGINT` source so toggle-close exits the event loop
/// cleanly (ensuring PID cleanup and clipboard restoration run).
pub fn install_term_handler<T: 'static>(
    handle: &LoopHandle<'static, T>,
    mut on_term: impl FnMut(&mut T) + 'static,
) {
    if let Ok(signals) = Signals::new(&[Signal::SIGTERM, Signal::SIGINT]) {
        let _ = handle.insert_source(signals, move |_, _, state: &mut T| {
            on_term(state);
        });
    }
}

pub fn wl_copy_text(wl_copy_bin: &str, text: &str) {
    if let Ok(mut child) = Command::new(wl_copy_bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
    }
}

pub fn wl_paste_text(wl_paste_bin: &str) -> Option<String> {
    Command::new(wl_paste_bin)
        .arg("--no-newline")
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}
