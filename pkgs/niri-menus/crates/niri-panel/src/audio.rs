//! PipeWire / WirePlumber audio backend (`pw-dump` snapshot + `wpctl` mutations).

use std::collections::HashMap;
use std::process::Stdio;

use menu_core::sys::clean_command;
use serde_json::Value;

const PW_DUMP_BIN: &str = env!("PW_DUMP_BIN");
const WPCTL_BIN: &str = env!("WPCTL_BIN");

#[derive(Clone, Debug)]
pub struct AudioNode {
    pub id: u32,
    pub name: String,
    pub pct: u32,
    pub muted: bool,
    pub is_default: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AudioState {
    pub sinks: Vec<AudioNode>,
    pub streams: Vec<AudioNode>,
    pub sources: Vec<AudioNode>,
}

/// Converts PipeWire's cubic channel volume (0.0..=3.375) to perceptual linear percent (0..=150).
fn pw_vol_to_pct(channel_vols: &[f64]) -> u32 {
    let max_v = channel_vols
        .iter()
        .copied()
        .fold(0.0_f64, f64::max)
        .max(0.0);
    (max_v.cbrt() * 100.0).round().clamp(0.0, 150.0) as u32
}

pub fn parse_pw_dump(raw: &str) -> AudioState {
    let Ok(Value::Array(objs)) = serde_json::from_str::<Value>(raw) else {
        return AudioState::default();
    };

    let mut default_sink_name = String::new();
    let mut default_source_name = String::new();
    let mut clients: HashMap<u64, String> = HashMap::new();

    // First pass: extract default metadata and client app names.
    for obj in &objs {
        let typ = obj.get("type").and_then(Value::as_str).unwrap_or("");
        if typ == "PipeWire:Interface:Metadata" {
            let meta_name = obj
                .pointer("/props/metadata.name")
                .and_then(Value::as_str)
                .unwrap_or("");
            if meta_name == "default" {
                if let Some(entries) = obj.get("metadata").and_then(Value::as_array) {
                    for entry in entries {
                        let key = entry.get("key").and_then(Value::as_str).unwrap_or("");
                        let val_name = entry
                            .pointer("/value/name")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        match key {
                            "default.audio.sink" if !val_name.is_empty() => {
                                default_sink_name = val_name.to_string();
                            }
                            "default.audio.source" if !val_name.is_empty() => {
                                default_source_name = val_name.to_string();
                            }
                            _ => {}
                        }
                    }
                }
            }
        } else if typ == "PipeWire:Interface:Client" {
            if let Some(id) = obj.get("id").and_then(Value::as_u64) {
                if let Some(name) = obj
                    .pointer("/info/props/application.name")
                    .and_then(Value::as_str)
                {
                    clients.insert(id, name.to_string());
                }
            }
        }
    }

    let mut state = AudioState::default();

    for obj in &objs {
        if obj.get("type").and_then(Value::as_str) != Some("PipeWire:Interface:Node") {
            continue;
        }
        let Some(id) = obj.get("id").and_then(Value::as_u64).map(|v| v as u32) else {
            continue;
        };
        let Some(props) = obj.pointer("/info/props") else {
            continue;
        };
        let media_class = props
            .get("media.class")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !matches!(
            media_class,
            "Audio/Sink" | "Audio/Source" | "Stream/Output/Audio"
        ) {
            continue;
        }

        let node_name = props
            .get("node.name")
            .and_then(Value::as_str)
            .unwrap_or("");

        // Extract volume & mute from info.params.Props.
        let mut channel_vols: Vec<f64> = Vec::new();
        let mut muted = false;
        if let Some(param_props) = obj
            .pointer("/info/params/Props")
            .and_then(Value::as_array)
        {
            for item in param_props {
                if let Some(arr) = item.get("channelVolumes").and_then(Value::as_array) {
                    channel_vols = arr.iter().filter_map(Value::as_f64).collect();
                } else if channel_vols.is_empty() {
                    if let Some(arr) = item.get("softVolumes").and_then(Value::as_array) {
                        channel_vols = arr.iter().filter_map(Value::as_f64).collect();
                    }
                }
                if let Some(m) = item.get("mute").and_then(Value::as_bool) {
                    muted = m;
                }
            }
        }
        let pct = if channel_vols.is_empty() {
            100
        } else {
            pw_vol_to_pct(&channel_vols)
        };

        let display_name = match media_class {
            "Stream/Output/Audio" => {
                let app = props
                    .get("application.name")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        props
                            .get("client.id")
                            .and_then(Value::as_u64)
                            .and_then(|cid| clients.get(&cid).map(String::as_str))
                    })
                    .unwrap_or(node_name);
                let media = props
                    .get("media.name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !media.is_empty()
                    && !media.eq_ignore_ascii_case(app)
                    && !media.eq_ignore_ascii_case("playback")
                    && !media.eq_ignore_ascii_case("audio stream")
                {
                    format!("{app} — {media}")
                } else {
                    app.to_string()
                }
            }
            _ => props
                .get("node.nick")
                .and_then(Value::as_str)
                .or_else(|| props.get("node.description").and_then(Value::as_str))
                .unwrap_or(node_name)
                .to_string(),
        };

        match media_class {
            "Audio/Sink" => state.sinks.push(AudioNode {
                id,
                name: display_name,
                pct,
                muted,
                is_default: !default_sink_name.is_empty() && node_name == default_sink_name,
            }),
            "Audio/Source" => state.sources.push(AudioNode {
                id,
                name: display_name,
                pct,
                muted,
                is_default: !default_source_name.is_empty() && node_name == default_source_name,
            }),
            "Stream/Output/Audio" => state.streams.push(AudioNode {
                id,
                name: display_name,
                pct,
                muted,
                is_default: false,
            }),
            _ => {}
        }
    }

    state
        .sinks
        .sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
    state
        .sources
        .sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
    state.streams.sort_by(|a, b| a.name.cmp(&b.name));
    state
}

pub fn probe_audio() -> AudioState {
    let out = clean_command(PW_DUMP_BIN)
        .stderr(Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => parse_pw_dump(&String::from_utf8_lossy(&o.stdout)),
        _ => AudioState::default(),
    }
}

pub fn set_volume(id: u32, pct: u32) {
    let clamped = pct.min(100);
    let val = format!("{:.2}", clamped as f64 / 100.0);
    let _ = clean_command(WPCTL_BIN)
        .args(["set-volume", &id.to_string(), &val])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn toggle_mute(id: u32) {
    let _ = clean_command(WPCTL_BIN)
        .args(["set-mute", &id.to_string(), "toggle"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn set_default(id: u32) {
    let _ = clean_command(WPCTL_BIN)
        .args(["set-default", &id.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_pipewire_cubic_volume_to_perceptual_percent() {
        assert_eq!(pw_vol_to_pct(&[0.0, 0.0]), 0);
        assert_eq!(pw_vol_to_pct(&[0.003376, 0.003376]), 15);
        assert_eq!(pw_vol_to_pct(&[0.125, 0.125]), 50);
        assert_eq!(pw_vol_to_pct(&[0.44716, 0.44716]), 76);
        assert_eq!(pw_vol_to_pct(&[1.0, 1.0]), 100);
    }

    #[test]
    fn parses_sinks_sources_streams_and_defaults() {
        let sample = r#"[
            {"id": 1, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"},
             "metadata": [
                {"key": "default.audio.sink", "value": {"name": "sink_hp"}},
                {"key": "default.audio.source", "value": {"name": "src_mic"}}
             ]},
            {"id": 68, "type": "PipeWire:Interface:Node", "info": {
                "props": {"media.class": "Audio/Sink", "node.name": "sink_hp", "node.description": "Headphones"},
                "params": {"Props": [{"channelVolumes": [0.003376, 0.003376], "mute": false}]}
            }},
            {"id": 69, "type": "PipeWire:Interface:Node", "info": {
                "props": {"media.class": "Audio/Source", "node.name": "src_mic", "node.description": "Mic"},
                "params": {"Props": [{"channelVolumes": [0.44716, 0.44716], "mute": true}]}
            }},
            {"id": 106, "type": "PipeWire:Interface:Node", "info": {
                "props": {"media.class": "Stream/Output/Audio", "application.name": "Brave", "media.name": "Playback"},
                "params": {"Props": [{"channelVolumes": [1.0, 1.0], "mute": false}]}
            }}
        ]"#;

        let st = parse_pw_dump(sample);
        assert_eq!(st.sinks.len(), 1);
        assert_eq!(st.sinks[0].id, 68);
        assert_eq!(st.sinks[0].pct, 15);
        assert!(st.sinks[0].is_default);
        assert!(!st.sinks[0].muted);

        assert_eq!(st.sources.len(), 1);
        assert_eq!(st.sources[0].pct, 76);
        assert!(st.sources[0].muted);
        assert!(st.sources[0].is_default);

        assert_eq!(st.streams.len(), 1);
        assert_eq!(st.streams[0].name, "Brave");
        assert_eq!(st.streams[0].pct, 100);
    }
}
