//! Quick Menu entries, concurrent status probes, and toggle/menu/power actions.

use std::collections::HashMap;
use std::process::Stdio;
use std::thread;

use menu_core::sys::{clean_command, detached_command};

#[derive(Clone, Debug)]
pub enum QuickAction {
    ToggleWifi,
    ToggleBt,
    ToggleMuteSink,
    ToggleMuteSource,
    ToggleVpn,
    ToggleIdle,
    CyclePowerProfile,
    Spawn(Vec<String>),
    RunSync(Vec<String>),
    ConfirmOnly,
}

#[derive(Clone, Debug)]
pub struct QuickEntry {
    pub cat: &'static str,
    pub label: &'static str,
    pub keywords: &'static str,
    pub state: String,
    pub action: QuickAction,
    pub panel_cmd: Option<Vec<String>>,
    pub keep_open: bool,
    pub confirm: Option<Vec<String>>,
}

fn run_out(cmd: &[&str]) -> String {
    let Some((prog, args)) = cmd.split_first() else {
        return String::new();
    };
    clean_command(prog)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn spawn_detached(cmd: &[String]) {
    let Some((prog, args)) = cmd.split_first() else {
        return;
    };
    let _ = detached_command(prog).args(args).spawn();
}

fn notify(title: &str, body: &str) {
    let _ = detached_command("notify-send")
        .args(["-a", "Quick Menu", "-t", "2000", title, body])
        .spawn();
}

fn wifi_state() -> String {
    if run_out(&["nmcli", "radio", "wifi"]) == "enabled" {
        "ON".into()
    } else {
        "OFF".into()
    }
}

fn bt_state() -> String {
    if run_out(&["bluetoothctl", "show"]).contains("Powered: yes") {
        "ON".into()
    } else {
        "OFF".into()
    }
}

fn wp_state(node: &str) -> String {
    let out = run_out(&["wpctl", "get-volume", node]);
    if out.is_empty() {
        return "?".into();
    }
    if out.contains("[MUTED]") {
        return "MUTED".into();
    }
    if let Some(val) = out.split_whitespace().nth(1) {
        if let Ok(f) = val.parse::<f64>() {
            return format!("{}%", (f * 100.0).round() as i64);
        }
    }
    out
}

fn idle_state() -> String {
    let out = run_out(&["idle-ctl", "status"]);
    serde_json::from_str::<serde_json::Value>(&out)
        .ok()
        .and_then(|v| v.get("text").and_then(|t| t.as_str()).map(String::from))
        .unwrap_or_else(|| "IDLE".into())
}

fn vpn_state() -> String {
    let out = run_out(&["tailscale", "status", "--json"]);
    serde_json::from_str::<serde_json::Value>(&out)
        .ok()
        .and_then(|v| {
            v.get("BackendState")
                .and_then(|s| s.as_str())
                .map(|s| s == "Running")
        })
        .map(|on| if on { "ON".into() } else { "OFF".into() })
        .unwrap_or_else(|| "OFF".into())
}

fn power_profile() -> String {
    let out = run_out(&["powerprofilesctl", "get"]);
    if out.is_empty() {
        "unknown".into()
    } else {
        out
    }
}

pub fn probe_quick_states() -> HashMap<&'static str, String> {
    let h_wifi = thread::spawn(wifi_state);
    let h_bt = thread::spawn(bt_state);
    let h_vol = thread::spawn(|| wp_state("@DEFAULT_AUDIO_SINK@"));
    let h_mic = thread::spawn(|| wp_state("@DEFAULT_AUDIO_SOURCE@"));
    let h_vpn = thread::spawn(vpn_state);
    let h_idle = thread::spawn(idle_state);
    let h_pwr = thread::spawn(power_profile);

    let mut map = HashMap::with_capacity(7);
    map.insert("wifi", h_wifi.join().unwrap_or_else(|_| "?".into()));
    map.insert("bt", h_bt.join().unwrap_or_else(|_| "?".into()));
    map.insert("vol", h_vol.join().unwrap_or_else(|_| "?".into()));
    map.insert("mic", h_mic.join().unwrap_or_else(|_| "?".into()));
    map.insert("vpn", h_vpn.join().unwrap_or_else(|_| "OFF".into()));
    map.insert("idle", h_idle.join().unwrap_or_else(|_| "IDLE".into()));
    map.insert("pwr", h_pwr.join().unwrap_or_else(|_| "unknown".into()));
    map
}

pub fn run_quick_action(action: &QuickAction) {
    match action {
        QuickAction::ToggleWifi => {
            let nxt = if wifi_state() == "ON" { "off" } else { "on" };
            let _ = clean_command("nmcli").args(["radio", "wifi", nxt]).status();
            notify("Wi-Fi", &format!("Turned {}", nxt.to_uppercase()));
        }
        QuickAction::ToggleBt => {
            let nxt = if bt_state() == "ON" { "off" } else { "on" };
            let _ = clean_command("bluetoothctl").args(["power", nxt]).status();
            notify("Bluetooth", &format!("Turned {}", nxt.to_uppercase()));
        }
        QuickAction::ToggleMuteSink => {
            let _ = clean_command("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                .status();
            notify("Audio", &wp_state("@DEFAULT_AUDIO_SINK@"));
        }
        QuickAction::ToggleMuteSource => {
            let _ = clean_command("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                .status();
            notify("Microphone", &wp_state("@DEFAULT_AUDIO_SOURCE@"));
        }
        QuickAction::ToggleVpn => {
            let nxt = if vpn_state() == "ON" { "down" } else { "up" };
            let _ = clean_command("tailscale").arg(nxt).status();
            notify(
                "Tailscale",
                if nxt == "up" { "Connected" } else { "Disconnected" },
            );
        }
        QuickAction::ToggleIdle => {
            let _ = clean_command("idle-ctl").arg("toggle").status();
        }
        QuickAction::CyclePowerProfile => {
            let nxt = match power_profile().as_str() {
                "power-saver" => "performance",
                _ => "power-saver",
            };
            let _ = clean_command("powerprofilesctl").args(["set", nxt]).status();
            notify("Power Profile", nxt);
        }
        QuickAction::Spawn(cmd) => spawn_detached(cmd),
        QuickAction::RunSync(cmd) => {
            if let Some((prog, args)) = cmd.split_first() {
                let _ = clean_command(prog).args(args).status();
            }
        }
        QuickAction::ConfirmOnly => {}
    }
}

fn sv(arr: &[&str]) -> Vec<String> {
    arr.iter().map(|s| (*s).to_string()).collect()
}

pub fn build_quick_entries(states: Option<&HashMap<&'static str, String>>) -> Vec<QuickEntry> {
    let get = |k: &'static str| -> String {
        states
            .and_then(|m| m.get(k))
            .cloned()
            .unwrap_or_else(|| "…".into())
    };

    vec![
        QuickEntry {
            cat: "Toggle",
            label: "Wi-Fi",
            keywords: "wifi wlan wireless network internet ssid scan panel",
            state: get("wifi"),
            action: QuickAction::ToggleWifi,
            panel_cmd: Some(sv(&["niri-panel", "wifi"])),
            keep_open: true,
            confirm: None,
        },
        QuickEntry {
            cat: "Toggle",
            label: "Bluetooth",
            keywords: "bt wireless headset pair devices panel",
            state: get("bt"),
            action: QuickAction::ToggleBt,
            panel_cmd: Some(sv(&["niri-panel", "bluetooth"])),
            keep_open: true,
            confirm: None,
        },
        QuickEntry {
            cat: "Toggle",
            label: "Audio Output",
            keywords: "volume sound speaker headphones mixer stream mute pipewire pavucontrol panel",
            state: get("vol"),
            action: QuickAction::ToggleMuteSink,
            panel_cmd: Some(sv(&["niri-panel", "audio"])),
            keep_open: true,
            confirm: None,
        },
        QuickEntry {
            cat: "Toggle",
            label: "Microphone",
            keywords: "mic input mute voice mixer panel",
            state: get("mic"),
            action: QuickAction::ToggleMuteSource,
            panel_cmd: Some(sv(&["niri-panel", "audio"])),
            keep_open: true,
            confirm: None,
        },
        QuickEntry {
            cat: "Toggle",
            label: "VPN (Tailscale / BullVPN)",
            keywords: "vpn tailscale bullvpn wireguard exit node panel",
            state: get("vpn"),
            action: QuickAction::ToggleVpn,
            panel_cmd: Some(sv(&["niri-panel", "vpn"])),
            keep_open: true,
            confirm: None,
        },
        QuickEntry {
            cat: "Toggle",
            label: "Keep Awake / Idle",
            keywords: "caffeine awake inhibit sleep screen lock timer menu",
            state: get("idle"),
            action: QuickAction::ToggleIdle,
            panel_cmd: Some(sv(&["idle-ctl", "menu"])),
            keep_open: true,
            confirm: None,
        },
        QuickEntry {
            cat: "Toggle",
            label: "Power Profile",
            keywords: "performance saver power battery turbo quiet",
            state: get("pwr"),
            action: QuickAction::CyclePowerProfile,
            panel_cmd: None,
            keep_open: true,
            confirm: None,
        },
        QuickEntry {
            cat: "Menu",
            label: "Service Deck",
            keywords: "services systemd daemon unit",
            state: String::new(),
            action: QuickAction::Spawn(sv(&["service-deck-menu"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Menu",
            label: "Display Mode OSD",
            keywords: "monitor screen mirror extend external internal hdmi",
            state: "Ext/Mir/Only".into(),
            action: QuickAction::Spawn(sv(&["niri-display-osd"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Menu",
            label: "Keydeck (Hotkeys)",
            keywords: "shortcuts keybinds cheatsheet help",
            state: String::new(),
            action: QuickAction::Spawn(sv(&["niri-keydeck"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Menu",
            label: "Clipboard History",
            keywords: "clip copy paste pins cliphist",
            state: "Pins+Hist".into(),
            action: QuickAction::Spawn(sv(&["cliphist-menu"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Menu",
            label: "Symbols Picker",
            keywords: "emoji kaomoji nerd font math latex",
            state: "Emoji/Kaomoji".into(),
            action: QuickAction::Spawn(sv(&["symbols-menu"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Power",
            label: "Lock Screen",
            keywords: "lockscreen swaylock",
            state: String::new(),
            action: QuickAction::Spawn(sv(&["swaylock", "-f"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Power",
            label: "Screen Off",
            keywords: "display off monitor off dpms blank",
            state: String::new(),
            action: QuickAction::RunSync(sv(&["niri", "msg", "action", "power-off-monitors"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Power",
            label: "Suspend",
            keywords: "sleep standby s2idle",
            state: String::new(),
            action: QuickAction::RunSync(sv(&["systemctl", "suspend"])),
            panel_cmd: None,
            keep_open: false,
            confirm: None,
        },
        QuickEntry {
            cat: "Power",
            label: "Quit Niri",
            keywords: "logout log out sign out signout exit session",
            state: String::new(),
            action: QuickAction::ConfirmOnly,
            panel_cmd: None,
            keep_open: false,
            confirm: Some(sv(&["niri", "msg", "action", "quit", "--skip-confirmation"])),
        },
        QuickEntry {
            cat: "Power",
            label: "Reboot",
            keywords: "restart reset",
            state: String::new(),
            action: QuickAction::ConfirmOnly,
            panel_cmd: None,
            keep_open: false,
            confirm: Some(sv(&["systemctl", "reboot"])),
        },
        QuickEntry {
            cat: "Power",
            label: "Shutdown",
            keywords: "power off poweroff turn off halt",
            state: String::new(),
            action: QuickAction::ConfirmOnly,
            panel_cmd: None,
            keep_open: false,
            confirm: Some(sv(&["systemctl", "poweroff"])),
        },
    ]
}
