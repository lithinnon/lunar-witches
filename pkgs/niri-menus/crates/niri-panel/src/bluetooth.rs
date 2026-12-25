//! BlueZ Bluetooth backend (`bluetoothctl` probing, connect/disconnect, discovery scan).

use std::process::Stdio;

use menu_core::sys::clean_command;

const BLUETOOTHCTL_BIN: &str = env!("BLUETOOTHCTL_BIN");

#[derive(Clone, Debug)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub icon: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct BtState {
    pub powered: bool,
    pub scanning: bool,
    pub devices: Vec<BtDevice>,
}

fn run_bt(args: &[&str]) -> Option<String> {
    let out = clean_command(BLUETOOTHCTL_BIN)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn parse_device_info(mac: &str, fallback_name: &str, info: &str) -> BtDevice {
    let mut name = fallback_name.to_string();
    let mut icon = String::new();
    let mut paired = false;
    let mut connected = false;
    let mut battery: Option<u8> = None;

    for line in info.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("Alias:") {
            let v = v.trim();
            if !v.is_empty() {
                name = v.to_string();
            }
        } else if let Some(v) = t.strip_prefix("Icon:") {
            icon = v.trim().to_string();
        } else if let Some(v) = t.strip_prefix("Paired:") {
            paired = v.trim() == "yes";
        } else if let Some(v) = t.strip_prefix("Connected:") {
            connected = v.trim() == "yes";
        } else if let Some(v) = t.strip_prefix("Battery Percentage:") {
            // Format: `0x5a (90)`
            if let Some(open) = v.find('(') {
                if let Some(close) = v[open + 1..].find(')') {
                    battery = v[open + 1..open + 1 + close].trim().parse::<u8>().ok();
                }
            }
        }
    }

    BtDevice {
        mac: mac.to_string(),
        name,
        icon,
        paired,
        connected,
        battery,
    }
}

pub fn probe_bluetooth() -> BtState {
    let powered = run_bt(&["show"])
        .map(|s| s.contains("Powered: yes"))
        .unwrap_or(false);
    if !powered {
        return BtState {
            powered: false,
            scanning: false,
            devices: Vec::new(),
        };
    }

    let mut devices = Vec::new();
    if let Some(out) = run_bt(&["devices"]) {
        for line in out.lines() {
            let Some(rest) = line.trim().strip_prefix("Device ") else {
                continue;
            };
            let mut parts = rest.splitn(2, ' ');
            let Some(mac) = parts.next() else {
                continue;
            };
            let fallback = parts.next().unwrap_or(mac).trim();
            if let Some(info) = run_bt(&["info", mac]) {
                let dev = parse_device_info(mac, fallback, &info);
                // Hide raw MAC-only unnamed BLE beacons unless already paired.
                let is_mac_like = dev.name.replace('-', ":").eq_ignore_ascii_case(&dev.mac);
                if dev.paired || !is_mac_like {
                    devices.push(dev);
                }
            }
        }
    }

    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    BtState {
        powered,
        scanning: false,
        devices,
    }
}

pub fn toggle_power(enable: bool) -> Result<String, String> {
    let arg = if enable { "on" } else { "off" };
    let out = clean_command(BLUETOOTHCTL_BIN)
        .args(["power", arg])
        .output()
        .map_err(|e| format!("bluetoothctl error: {e}"))?;
    if out.status.success() {
        Ok(format!("Bluetooth turned {}", arg.to_uppercase()))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn toggle_device(mac: &str, name: &str, connected: bool, paired: bool) -> Result<String, String> {
    if connected {
        let out = clean_command(BLUETOOTHCTL_BIN)
            .args(["disconnect", mac])
            .output()
            .map_err(|e| format!("bluetoothctl error: {e}"))?;
        if out.status.success() {
            Ok(format!("Disconnected {name}"))
        } else {
            Err(String::from_utf8_lossy(&out.stdout).trim().to_string())
        }
    } else {
        if !paired {
            let _ = clean_command(BLUETOOTHCTL_BIN)
                .args(["pair", mac])
                .output();
            let _ = clean_command(BLUETOOTHCTL_BIN)
                .args(["trust", mac])
                .output();
        }
        let out = clean_command(BLUETOOTHCTL_BIN)
            .args(["connect", mac])
            .output()
            .map_err(|e| format!("bluetoothctl error: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        if out.status.success() && !stdout.contains("Failed to connect") {
            Ok(format!("Connected {name}"))
        } else {
            Err(stdout
                .lines()
                .last()
                .unwrap_or("Connection failed")
                .trim()
                .to_string())
        }
    }
}

pub fn scan_short() {
    let _ = clean_command(BLUETOOTHCTL_BIN)
        .args(["--timeout", "6", "scan", "on"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bt_info_and_battery() {
        let info = "\
Device A8:6E:4E:87:C3:FF (public)
\tName: HUAWEI FreeBuds SE 3
\tAlias: HUAWEI FreeBuds SE 3
\tIcon: audio-headset
\tPaired: yes
\tConnected: yes
\tBattery Percentage: 0x55 (85)
";
        let d = parse_device_info("A8:6E:4E:87:C3:FF", "fallback", info);
        assert_eq!(d.name, "HUAWEI FreeBuds SE 3");
        assert_eq!(d.icon, "audio-headset");
        assert!(d.paired);
        assert!(d.connected);
        assert_eq!(d.battery, Some(85));
    }
}
