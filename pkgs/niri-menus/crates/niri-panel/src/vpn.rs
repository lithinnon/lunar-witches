//! VPN backend: Tailscale (status, up/down, exit nodes), BullVPN (status + config.toml aliases),
//! and NetworkManager VPN / WireGuard profiles.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;

use menu_core::sys::clean_command;
use serde_json::Value;

use crate::wifi::split_nmcli_terse;

const TAILSCALE_BIN: &str = env!("TAILSCALE_BIN");
const NMCLI_BIN: &str = env!("NMCLI_BIN");

#[derive(Clone, Debug)]
pub struct ExitNodePeer {
    pub hostname: String,
    pub ip: String,
    pub online: bool,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TailscaleState {
    pub running: bool,
    pub ip: Option<String>,
    pub exit_nodes: Vec<ExitNodePeer>,
}

#[derive(Clone, Debug)]
pub struct BullVpnAlias {
    pub alias: String,
    pub server: String,
    pub protocol: String,
}

#[derive(Clone, Debug, Default)]
pub struct BullVpnState {
    pub connected: bool,
    pub status_line: String,
    pub aliases: Vec<BullVpnAlias>,
}

#[derive(Clone, Debug)]
pub struct NmVpn {
    pub name: String,
    pub vpn_type: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct VpnState {
    pub tailscale: TailscaleState,
    pub bullvpn: BullVpnState,
    pub nm_vpns: Vec<NmVpn>,
}

fn probe_tailscale() -> TailscaleState {
    let out = clean_command(TAILSCALE_BIN)
        .args(["status", "--json"])
        .stderr(Stdio::null())
        .output();
    let Ok(o) = out else {
        return TailscaleState::default();
    };
    let Ok(v) = serde_json::from_slice::<Value>(&o.stdout) else {
        return TailscaleState::default();
    };

    let running = v.get("BackendState").and_then(Value::as_str) == Some("Running");
    let ip = v
        .get("TailscaleIPs")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_str)
        .map(String::from);

    let active_exit_id = v
        .pointer("/ExitNodeStatus/ID")
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut exit_nodes = Vec::new();
    if let Some(peers) = v.get("Peer").and_then(Value::as_object) {
        for peer in peers.values() {
            if peer.get("ExitNodeOption").and_then(Value::as_bool) != Some(true) {
                continue;
            }
            let hostname = peer
                .get("HostName")
                .and_then(Value::as_str)
                .unwrap_or("peer")
                .to_string();
            let peer_ip = peer
                .get("TailscaleIPs")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let online = peer.get("Online").and_then(Value::as_bool).unwrap_or(false);
            let id = peer.get("ID").and_then(Value::as_str).unwrap_or("");
            let active = !active_exit_id.is_empty() && id == active_exit_id;
            if !peer_ip.is_empty() {
                exit_nodes.push(ExitNodePeer {
                    hostname,
                    ip: peer_ip,
                    online,
                    active,
                });
            }
        }
    }
    exit_nodes.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.online.cmp(&a.online))
            .then_with(|| a.hostname.cmp(&b.hostname))
    });

    TailscaleState {
        running,
        ip,
        exit_nodes,
    }
}

pub fn parse_bullvpn_aliases(toml_src: &str) -> Vec<BullVpnAlias> {
    let mut aliases = Vec::new();
    let mut current: Option<BullVpnAlias> = None;

    for raw in toml_src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(a) = current.take() {
                aliases.push(a);
            }
            let inner = &line[1..line.len() - 1].trim();
            if let Some(name) = inner.strip_prefix("aliases.") {
                current = Some(BullVpnAlias {
                    alias: name.trim_matches('"').to_string(),
                    server: String::new(),
                    protocol: String::new(),
                });
            }
            continue;
        }
        if let Some(ref mut a) = current {
            if let Some((k, v)) = line.split_once('=') {
                let val = v.trim().trim_matches('"').to_string();
                match k.trim() {
                    "server" => a.server = val,
                    "protocol" => a.protocol = val,
                    _ => {}
                }
            }
        }
    }
    if let Some(a) = current {
        aliases.push(a);
    }
    aliases
}

fn bullvpn_config_path() -> PathBuf {
    let cfg = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".config"));
    cfg.join("bullvpn").join("config.toml")
}

fn probe_bullvpn() -> BullVpnState {
    let aliases = fs::read_to_string(bullvpn_config_path())
        .map(|s| parse_bullvpn_aliases(&s))
        .unwrap_or_default();

    // Check active NM connections for bullvpn first (fast, avoids network hit on every open).
    let mut connected = false;
    let mut status_line = "Disconnected".to_string();
    if let Ok(o) = clean_command(NMCLI_BIN)
        .args(["-t", "-f", "NAME,TYPE,STATE", "con", "show", "--active"])
        .stderr(Stdio::null())
        .output()
    {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let cols = split_nmcli_terse(line);
            if cols.len() >= 3
                && cols[0].to_lowercase().contains("bullvpn")
                && cols[2] == "activated"
            {
                connected = true;
                status_line = format!("Connected ({})", cols[0]);
                break;
            }
        }
    }

    BullVpnState {
        connected,
        status_line,
        aliases,
    }
}

fn probe_nm_vpns() -> Vec<NmVpn> {
    let mut vpns = Vec::new();
    let Ok(o) = clean_command(NMCLI_BIN)
        .args(["-t", "-f", "NAME,TYPE,STATE", "con", "show"])
        .stderr(Stdio::null())
        .output()
    else {
        return vpns;
    };

    for line in String::from_utf8_lossy(&o.stdout).lines() {
        let cols = split_nmcli_terse(line);
        if cols.len() < 3 {
            continue;
        }
        let name = &cols[0];
        let typ = &cols[1];
        let active = cols[2] == "activated";
        if matches!(typ.as_str(), "vpn" | "wireguard") && !name.to_lowercase().contains("bullvpn") {
            vpns.push(NmVpn {
                name: name.clone(),
                vpn_type: typ.clone(),
                active,
            });
        }
    }
    vpns.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| a.name.cmp(&b.name)));
    vpns
}

pub fn probe_vpn() -> VpnState {
    VpnState {
        tailscale: probe_tailscale(),
        bullvpn: probe_bullvpn(),
        nm_vpns: probe_nm_vpns(),
    }
}

pub fn toggle_tailscale(enable: bool) -> Result<String, String> {
    let sub = if enable { "up" } else { "down" };
    let out = clean_command(TAILSCALE_BIN)
        .arg(sub)
        .output()
        .map_err(|e| format!("tailscale error: {e}"))?;
    if out.status.success() {
        Ok(format!(
            "Tailscale {}",
            if enable { "connected" } else { "disconnected" }
        ))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn set_tailscale_exit_node(ip: &str) -> Result<String, String> {
    let arg = format!("--exit-node={ip}");
    let out = clean_command(TAILSCALE_BIN)
        .args(["set", &arg])
        .output()
        .map_err(|e| format!("tailscale error: {e}"))?;
    if out.status.success() {
        if ip.is_empty() {
            Ok("Cleared Tailscale exit node".into())
        } else {
            Ok(format!("Exit node set to {ip}"))
        }
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn bullvpn_connect(alias: &str) -> Result<String, String> {
    let out = clean_command("bullvpn")
        .args(["connect", alias])
        .output()
        .map_err(|e| format!("bullvpn error: {e}"))?;
    if out.status.success() {
        Ok(format!("BullVPN connected: {alias}"))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if err.is_empty() {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("BullVPN connect failed")
                .trim()
                .to_string()
        } else {
            err
        };
        Err(msg)
    }
}

pub fn bullvpn_disconnect() -> Result<String, String> {
    let out = clean_command("bullvpn")
        .arg("disconnect")
        .output()
        .map_err(|e| format!("bullvpn error: {e}"))?;
    if out.status.success() {
        Ok("BullVPN disconnected".into())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn toggle_nm_vpn(name: &str, active: bool) -> Result<String, String> {
    let sub = if active { "down" } else { "up" };
    let out = clean_command(NMCLI_BIN)
        .args(["con", sub, name])
        .output()
        .map_err(|e| format!("nmcli error: {e}"))?;
    if out.status.success() {
        Ok(format!(
            "{} {name}",
            if active { "Disconnected" } else { "Connected" }
        ))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bullvpn_toml_aliases() {
        let sample = r#"
prevent_ipv6 = true

[aliases.jp]
server = "Japan 3 (No Ads)"
protocol = "seamless"

[aliases.sadpanda-04]
server = "USA 3 WG"
protocol = "wg"
"#;
        let aliases = parse_bullvpn_aliases(sample);
        assert_eq!(aliases.len(), 2);
        assert_eq!(aliases[0].alias, "jp");
        assert_eq!(aliases[0].server, "Japan 3 (No Ads)");
        assert_eq!(aliases[0].protocol, "seamless");
        assert_eq!(aliases[1].alias, "sadpanda-04");
        assert_eq!(aliases[1].protocol, "wg");
    }
}
