//! Shared PID-file toggle (via direct `libc::kill`), clean `SIGTERM` calloop handling,
//! and Wayland clipboard helpers (`wl-copy` / `wl-paste`).

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use calloop::signals::{Signal, Signals};
use calloop::LoopHandle;

/// Creates a `Command` that resets the child's signal mask (`sigprocmask` to empty)
/// before `exec`, preventing `calloop::signals::Signals` (`SIGINT`/`SIGTERM` blocked
/// for `signalfd`) from leaking into spawned child processes.
pub fn clean_command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    // SAFETY: `sigemptyset` and `sigprocmask` are async-signal-safe POSIX functions.
    unsafe {
        cmd.pre_exec(|| {
            let mut set: libc::sigset_t = std::mem::zeroed();
            if libc::sigemptyset(&mut set) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::sigprocmask(libc::SIG_SETMASK, &set, std::ptr::null_mut()) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    cmd
}

/// Like [`clean_command`], and also detaches the child into a new session (`setsid`)
/// with null stdio so launched apps don't inherit the menu's process group or stdio.
pub fn detached_command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: `sigemptyset`, `sigprocmask`, and `setsid` are async-signal-safe POSIX functions.
    unsafe {
        cmd.pre_exec(|| {
            let mut set: libc::sigset_t = std::mem::zeroed();
            if libc::sigemptyset(&mut set) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::sigprocmask(libc::SIG_SETMASK, &set, std::ptr::null_mut()) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let _ = libc::setsid();
            Ok(())
        });
    }
    cmd
}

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
    if let Ok(mut child) = clean_command(wl_copy_bin)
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
    clean_command(wl_paste_bin)
        .arg("--no-newline")
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn child_sigblk(cmd: &mut Command) -> String {
        let out = cmd
            .arg("/proc/self/status")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .expect("failed to spawn cat /proc/self/status");
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .find_map(|line| line.strip_prefix("SigBlk:"))
            .map(|v| v.trim().to_string())
            .expect("SigBlk missing from /proc/self/status")
    }

    #[test]
    fn spawned_commands_unblock_signals_after_signalfd() {
        let mut prev: libc::sigset_t = unsafe { std::mem::zeroed() };
        unsafe {
            assert_eq!(libc::sigprocmask(libc::SIG_SETMASK, std::ptr::null(), &mut prev), 0);
        }

        let _signals = Signals::new(&[Signal::SIGTERM, Signal::SIGINT])
            .expect("failed to create calloop Signals");

        let raw_mask = u64::from_str_radix(&child_sigblk(&mut Command::new("cat")), 16)
            .expect("invalid hex SigBlk");
        assert_ne!(
            raw_mask & 0x4002,
            0,
            "expected raw Command to inherit blocked SIGINT/SIGTERM"
        );

        assert_eq!(
            child_sigblk(&mut clean_command("cat")),
            "0000000000000000",
            "clean_command must clear blocked signal mask"
        );
        assert_eq!(
            child_sigblk(&mut detached_command("cat")),
            "0000000000000000",
            "detached_command must clear blocked signal mask"
        );

        unsafe {
            let _ = libc::sigprocmask(libc::SIG_SETMASK, &prev, std::ptr::null_mut());
        }
    }
}
