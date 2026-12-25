//! NetworkManager Wi-Fi backend (`nmcli` probing, scanning, connect/disconnect).

use std::collections::{HashMap, HashSet};
use std::process::Stdio;

use menu_core::sys::clean_command;

const NMCLI_BIN: &str = env!("NMCLI_BIN");

#[derive(Clone, Debug)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub secured: bool,
    pub security: String,
    pub active: bool,
    pub saved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WifiState {
    pub enabled: bool,
    pub active_ssid: Option<String>,
    pub active_ip: Option<String>,
    pub networks: Vec<WifiNetwork>,
}

fn run_nmcli(args: &[&str]) -> Option<String> {
    let out = clean_command(NMCLI_BIN)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Splits an `nmcli -t` terse line honoring `\:`, `\\` escapes.
pub fn split_nmcli_terse(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            cols.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    cols.push(cur);
    cols
}

pub fn probe_wifi(rescan: bool) -> WifiState {
    let enabled = run_nmcli(&["radio", "wifi"])
        .map(|s| s.trim() == "enabled")
        .unwrap_or(false);

    if !enabled {
        return WifiState {
            enabled: false,
            ..Default::default()
        };
    }

    let mut saved_ssids: HashSet<String> = HashSet::new();
    if let Some(out) = run_nmcli(&["-t", "-f", "NAME,TYPE", "con", "show"]) {
        for line in out.lines() {
            let cols = split_nmcli_terse(line);
            if cols.len() >= 2 && cols[1] == "802-11-wireless" {
                saved_ssids.insert(cols[0].clone());
            }
        }
    }

    let mut active_ip: Option<String> = None;
    if let Some(out) = run_nmcli(&["-t", "-f", "TYPE,STATE,DEVICE", "dev", "status"]) {
        if let Some(dev) = out.lines().find_map(|line| {
            let c = split_nmcli_terse(line);
            if c.len() >= 3 && c[0] == "wifi" && c[1] == "connected" {
                Some(c[2].clone())
            } else {
                None
            }
        }) {
            if let Some(ip_out) = run_nmcli(&["-t", "-g", "IP4.ADDRESS", "dev", "show", &dev]) {
                active_ip = ip_out
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(|s| s.split('/').next().unwrap_or(s).to_string());
            }
        }
    }

    let rescan_arg = if rescan { "yes" } else { "no" };
    let mut by_ssid: HashMap<String, WifiNetwork> = HashMap::new();
    if let Some(out) = run_nmcli(&[
        "-t",
        "-f",
        "ACTIVE,SSID,SIGNAL,SECURITY",
        "dev",
        "wifi",
        "list",
        "--rescan",
        rescan_arg,
    ]) {
        for line in out.lines() {
            let cols = split_nmcli_terse(line);
            if cols.len() < 4 {
                continue;
            }
            let active = cols[0] == "yes";
            let ssid = cols[1].trim().to_string();
            if ssid.is_empty() {
                continue;
            }
            let signal = cols[2].trim().parse::<u8>().unwrap_or(0).min(100);
            let security = cols[3].trim().to_string();
            let secured = !security.is_empty() && security != "--";
            let saved = saved_ssids.contains(&ssid);

            let entry = WifiNetwork {
                ssid: ssid.clone(),
                signal,
                secured,
                security,
                active,
                saved,
            };
            match by_ssid.get(&ssid) {
                Some(prev) if prev.active && !entry.active => {}
                Some(prev) if prev.active == entry.active && prev.signal >= entry.signal => {}
                _ => {
                    by_ssid.insert(ssid, entry);
                }
            }
        }
    }

    let mut networks: Vec<WifiNetwork> = by_ssid.into_values().collect();
    networks.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.saved.cmp(&a.saved))
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    let active_ssid = networks.iter().find(|n| n.active).map(|n| n.ssid.clone());

    WifiState {
        enabled,
        active_ssid,
        active_ip,
        networks,
    }
}

pub fn toggle_radio(enable: bool) -> Result<String, String> {
    let arg = if enable { "on" } else { "off" };
    let out = clean_command(NMCLI_BIN)
        .args(["radio", "wifi", arg])
        .output()
        .map_err(|e| format!("nmcli error: {e}"))?;
    if out.status.success() {
        Ok(format!("Wi-Fi turned {}", arg.to_uppercase()))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn connect_network(ssid: &str, saved: bool, password: Option<&str>) -> Result<String, String> {
    let out = if let Some(pw) = password {
        clean_command(NMCLI_BIN)
            .args(["dev", "wifi", "connect", ssid, "password", pw])
            .output()
    } else if saved {
        clean_command(NMCLI_BIN)
            .args(["con", "up", ssid])
            .output()
    } else {
        clean_command(NMCLI_BIN)
            .args(["dev", "wifi", "connect", ssid])
            .output()
    }
    .map_err(|e| format!("nmcli error: {e}"))?;

    if out.status.success() {
        Ok(format!("Connected to {ssid}"))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if err.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            err
        };
        Err(msg)
    }
}

pub fn disconnect_network(ssid: &str) -> Result<String, String> {
    let out = clean_command(NMCLI_BIN)
        .args(["con", "down", ssid])
        .output()
        .map_err(|e| format!("nmcli error: {e}"))?;
    if out.status.success() {
        Ok(format!("Disconnected {ssid}"))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_escaped_nmcli_terse_lines() {
        assert_eq!(
            split_nmcli_terse(r"yes:My\:WiFi:82:WPA2 WPA3"),
            vec!["yes", "My:WiFi", "82", "WPA2 WPA3"]
        );
    }
}
