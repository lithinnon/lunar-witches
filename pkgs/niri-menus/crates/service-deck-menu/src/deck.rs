//! Backend client for `service-deck-helper`, log viewer, and notifications.

use std::process::{Command, Stdio};

use serde::Deserialize;

pub const WL_COPY: &str = match option_env!("WL_COPY_BIN") {
    Some(v) => v,
    None => "wl-copy",
};
pub const WL_PASTE: &str = match option_env!("WL_PASTE_BIN") {
    Some(v) => v,
    None => "wl-paste",
};
pub const NOTIFY_BIN: &str = match option_env!("NOTIFY_BIN") {
    Some(v) => v,
    None => "notify-send",
};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DeckStatus {
    #[serde(default)]
    pub groups: Vec<DeckGroup>,
    #[serde(default)]
    pub total_active: usize,
    #[serde(default)]
    pub total_services: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DeckGroup {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub services: Vec<DeckService>,
    #[serde(default)]
    pub active_count: usize,
    #[serde(default)]
    pub total_count: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DeckService {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub active_state: String,
    #[serde(default)]
    pub sub_state: String,
    #[serde(default)]
    pub is_enabled: bool,
    #[serde(default)]
    pub unit_state: String,
    #[serde(default = "default_true")]
    pub is_installed: bool,
}

fn default_true() -> bool {
    true
}

impl DeckService {
    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    pub fn can_toggle_enable(&self) -> bool {
        self.is_installed && self.unit_state != "static" && self.unit_state != "generated"
    }

    pub fn status_label(&self) -> &str {
        if !self.is_installed {
            "not installed"
        } else if self.active_state == "failed" {
            "failed"
        } else if self.active_state == "activating" || self.active_state == "reloading" {
            "starting…"
        } else if self.is_active {
            if self.sub_state.is_empty() {
                "running"
            } else {
                &self.sub_state
            }
        } else {
            "stopped"
        }
    }
}

#[derive(Clone, Debug)]
pub struct FlatService {
    pub group_id: String,
    pub group_name: String,
    pub svc: DeckService,
    pub search_text: String,
}

pub fn fetch_status() -> Result<DeckStatus, String> {
    let out = Command::new("service-deck-helper")
        .arg("status")
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("failed to spawn service-deck-helper: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "service-deck-helper status failed".into()
        } else {
            err
        });
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("invalid status JSON: {e}"))
}

pub fn run_service_action(scope: &str, svc_id: &str, action: &str) -> Result<(), String> {
    let out = Command::new("service-deck-helper")
        .args(["service", action, scope, svc_id])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("failed to run action: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("failed to {action} {svc_id}")
        } else {
            err
        })
    }
}

pub fn run_group_action(group_id: &str, action: &str) -> Result<(), String> {
    let out = Command::new("service-deck-helper")
        .args(["group", action, group_id])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("failed to run group action: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("group action {action} failed")
        } else {
            err
        })
    }
}

pub fn open_logs(scope: &str, svc_id: &str) {
    let mut cmd = Command::new("ghostty");
    cmd.arg("-e").arg("journalctl");
    if scope == "user" {
        cmd.arg("--user");
    }
    cmd.args(["-u", svc_id, "-n", "120", "-f"]);
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn notify(title: &str, body: &str, critical: bool) {
    let mut cmd = Command::new(NOTIFY_BIN);
    if critical {
        cmd.args(["-u", "critical"]);
    } else {
        cmd.args(["-t", "2500"]);
    }
    let _ = cmd
        .args(["-a", "Service Deck", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
