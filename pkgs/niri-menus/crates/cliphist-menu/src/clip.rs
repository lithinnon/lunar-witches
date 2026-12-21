//! Clipboard history (`cliphist`), persistent pins (`~/.local/share/pinned-clipboards`),
//! and lazy image thumbnail decoding into Cairo ARGB32 ImageSurfaces.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use cairo::{Format, ImageSurface};

pub const CLIPHIST: &str = env!("CLIPHIST_BIN");
pub const WL_COPY: &str = env!("WL_COPY_BIN");
pub const WL_PASTE: &str = env!("WL_PASTE_BIN");
pub const NOTIFY: &str = env!("NOTIFY_BIN");

pub fn pin_dir() -> PathBuf {
    let base = env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                .join(".local/share")
        });
    base.join("pinned-clipboards")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Pin,
    Hist,
}

#[derive(Clone, Debug)]
pub struct ClipEntry {
    pub kind: EntryKind,
    pub path: Option<PathBuf>,
    pub is_image: bool,
    pub mime: Option<String>,
    pub preview: String,
    pub search_text: String,
    pub raw_line: Option<String>,
    pub cache_key: String,
}

pub fn notify(title: &str, body: &str) {
    let _ = Command::new(NOTIFY)
        .args(["-a", "Clipboard", "-t", "2000", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn sniff_image(data: &[u8]) -> Option<(&'static str, &'static str)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some(("jpg", "image/jpeg"))
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else {
        None
    }
}

fn fmt_bytes(n: usize) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1} MiB", n as f64 / (1024.0 * 1024.0))
    } else if n >= 1024 {
        format!("{} KiB", (n + 512) / 1024)
    } else {
        format!("{n} B")
    }
}

fn single_line_preview(s: &str) -> String {
    let flat: String = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.is_empty() {
        "(empty)".into()
    } else {
        flat
    }
}

/// Parses `[[ binary data 45 KiB png 800x600 ]]` emitted by `cliphist list`.
fn parse_cliphist_image(display: &str) -> Option<(String, String, String)> {
    let s = display.trim();
    if !s.starts_with("[[ binary data ") || !s.ends_with("]]") {
        return None;
    }
    let inner = s
        .strip_prefix("[[ binary data ")?
        .strip_suffix("]]")?
        .trim();
    let parts: Vec<&str> = inner.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let size_str = format!("{} {}", parts[0], parts[1]);
    let fmt = parts[2].to_lowercase();
    if !matches!(fmt.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp") {
        return None;
    }
    let dims = parts[3];
    let (w, h) = dims.split_once('x')?;
    let mime = if fmt == "jpg" || fmt == "jpeg" {
        "image/jpeg".to_string()
    } else {
        format!("image/{fmt}")
    };
    let preview = format!("{} · {w}×{h} · {size_str}", fmt.to_uppercase());
    Some((mime, preview, format!("image {fmt} {w}x{h} {size_str} {display}").to_lowercase()))
}

pub fn load_entries() -> Vec<ClipEntry> {
    let mut items = Vec::new();
    let pdir = pin_dir();
    if pdir.is_dir() {
        if let Ok(rd) = fs::read_dir(&pdir) {
            let mut paths: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file())
                .collect();
            paths.sort();
            for path in paths {
                let Ok(raw) = fs::read(&path) else {
                    continue;
                };
                let key = format!("pin:{}", path.display());
                if let Some((ext, mime)) = sniff_image(&raw) {
                    let preview = format!("Image · {} · {}", ext.to_uppercase(), fmt_bytes(raw.len()));
                    let search_text = format!("image {ext} pin {}", fmt_bytes(raw.len())).to_lowercase();
                    items.push(ClipEntry {
                        kind: EntryKind::Pin,
                        path: Some(path),
                        is_image: true,
                        mime: Some(mime.to_string()),
                        preview,
                        search_text,
                        raw_line: None,
                        cache_key: key,
                    });
                } else {
                    let text = String::from_utf8_lossy(&raw);
                    let preview = single_line_preview(&text);
                    let search_text = preview.to_lowercase();
                    items.push(ClipEntry {
                        kind: EntryKind::Pin,
                        path: Some(path),
                        is_image: false,
                        mime: None,
                        preview,
                        search_text,
                        raw_line: None,
                        cache_key: key,
                    });
                }
            }
        }
    }

    let out = Command::new(CLIPHIST)
        .arg("list")
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    for line in out.lines() {
        if line.is_empty() {
            continue;
        }
        let display = line.split_once('\t').map(|(_, r)| r).unwrap_or(line);
        let key = format!("hist:{}", line.split_once('\t').map(|(id, _)| id).unwrap_or(line));
        if let Some((mime, preview, search_text)) = parse_cliphist_image(display) {
            items.push(ClipEntry {
                kind: EntryKind::Hist,
                path: None,
                is_image: true,
                mime: Some(mime),
                preview,
                search_text,
                raw_line: Some(line.to_string()),
                cache_key: key,
            });
        } else {
            let preview = single_line_preview(display);
            let search_text = preview.to_lowercase();
            items.push(ClipEntry {
                kind: EntryKind::Hist,
                path: None,
                is_image: false,
                mime: None,
                preview,
                search_text,
                raw_line: Some(line.to_string()),
                cache_key: key,
            });
        }
    }
    items
}

pub fn decode_cliphist_bytes(raw_line: &str) -> Option<Vec<u8>> {
    let mut child = Command::new(CLIPHIST)
        .arg("decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(raw_line.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if out.status.success() {
        Some(out.stdout)
    } else {
        None
    }
}

pub fn copy_bytes(data: &[u8], mime: Option<&str>) {
    let mut cmd = Command::new(WL_COPY);
    if let Some(m) = mime {
        cmd.args(["--type", m]);
    }
    if let Ok(mut child) = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(data);
        }
    }
}

pub fn copy_entry(entry: &ClipEntry) {
    match entry.kind {
        EntryKind::Pin => {
            if let Some(p) = &entry.path {
                if let Ok(raw) = fs::read(p) {
                    copy_bytes(&raw, entry.mime.as_deref());
                }
            }
        }
        EntryKind::Hist => {
            if let Some(line) = &entry.raw_line {
                if let Some(raw) = decode_cliphist_bytes(line) {
                    copy_bytes(&raw, entry.mime.as_deref());
                }
            }
        }
    }
}

pub fn save_pin_bytes(data: &[u8]) -> Option<PathBuf> {
    let dir = pin_dir();
    fs::create_dir_all(&dir).ok()?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let ext = sniff_image(data).map(|(e, _)| e).unwrap_or("txt");
    let dst = dir.join(format!("pin-{ns}.{ext}"));
    fs::write(&dst, data).ok()?;
    let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o600));
    Some(dst)
}

pub fn pin_current_clipboard() -> bool {
    let types_out = Command::new(WL_PASTE)
        .arg("--list-types")
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let types: Vec<&str> = types_out.lines().map(str::trim).filter(|s| !s.is_empty()).collect();
    let preferred = [
        "image/png",
        "image/jpeg",
        "image/webp",
        "image/gif",
        "text/plain;charset=utf-8",
        "text/plain",
    ];
    let chosen = preferred
        .iter()
        .find(|p| types.contains(p))
        .copied()
        .or_else(|| types.first().copied());

    let mut cmd = Command::new(WL_PASTE);
    cmd.arg("--no-newline");
    if let Some(t) = chosen {
        cmd.args(["--type", t]);
    }
    let Ok(out) = cmd.stderr(Stdio::null()).output() else {
        return false;
    };
    if !out.status.success() || out.stdout.is_empty() {
        return false;
    }
    save_pin_bytes(&out.stdout).is_some()
}

pub fn delete_hist_entry(raw_line: &str) {
    if let Ok(mut child) = Command::new(CLIPHIST)
        .arg("delete")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(raw_line.as_bytes());
        }
        let _ = child.wait();
    }
}

pub fn wipe_history() {
    let _ = Command::new(CLIPHIST)
        .arg("wipe")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub struct ThumbCache {
    cache: HashMap<String, Option<ImageSurface>>,
}

impl ThumbCache {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
        }
    }

    pub fn get(&mut self, entry: &ClipEntry, max_w: u32, max_h: u32) -> Option<&ImageSurface> {
        if !entry.is_image {
            return None;
        }
        if !self.cache.contains_key(&entry.cache_key) {
            let bytes = match entry.kind {
                EntryKind::Pin => entry.path.as_deref().and_then(|p: &Path| fs::read(p).ok()),
                EntryKind::Hist => entry.raw_line.as_deref().and_then(decode_cliphist_bytes),
            };
            let surf = bytes.and_then(|b| decode_thumb(&b, max_w, max_h));
            self.cache.insert(entry.cache_key.clone(), surf);
        }
        self.cache.get(&entry.cache_key).and_then(|o| o.as_ref())
    }
}

fn decode_thumb(bytes: &[u8], max_w: u32, max_h: u32) -> Option<ImageSurface> {
    let img = image::load_from_memory(bytes).ok()?;
    let thumb = img.thumbnail(max_w, max_h).to_rgba8();
    let (w, h) = thumb.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut argb = vec![0u8; (w * h * 4) as usize];
    for (s, d) in thumb.as_raw().chunks_exact(4).zip(argb.chunks_exact_mut(4)) {
        let a = s[3] as u16;
        d[0] = ((s[2] as u16 * a) / 255) as u8;
        d[1] = ((s[1] as u16 * a) / 255) as u8;
        d[2] = ((s[0] as u16 * a) / 255) as u8;
        d[3] = s[3];
    }
    let stride = Format::ARgb32.stride_for_width(w).ok()?;
    ImageSurface::create_for_data(argb, Format::ARgb32, w as i32, h as i32, stride).ok()
}
