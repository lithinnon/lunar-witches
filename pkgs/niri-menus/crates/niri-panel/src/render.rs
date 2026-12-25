//! Cairo + Pango renderer and exact hit-test / keyboard-focus geometry for `niri-panel`.

use cairo::Context;
use menu_core::draw::{draw_button, draw_search_text, make_layout, rgba, rounded_rect, Rect};
use menu_core::input::TextInput;

use crate::audio::{AudioNode, AudioState};
use crate::bluetooth::{BtDevice, BtState};
use crate::vpn::VpnState;
use crate::wifi::{WifiNetwork, WifiState};

pub const PANEL_W: f64 = 436.0;
pub const PANEL_PAD_X: f64 = 14.0;
pub const PANEL_PAD_Y: f64 = 12.0;
pub const TOP_MARGIN: f64 = 38.0;
pub const RIGHT_MARGIN: f64 = 10.0;
pub const VIEW_MAX_H: f64 = 438.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Audio,
    Wifi,
    Bluetooth,
    Vpn,
}

impl Tab {
    pub fn from_arg(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "wifi" | "network" | "net" => Self::Wifi,
            "bt" | "bluetooth" => Self::Bluetooth,
            "vpn" | "vpns" | "tailscale" | "bullvpn" => Self::Vpn,
            _ => Self::Audio,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::Vpn => "vpn",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Audio => Self::Wifi,
            Self::Wifi => Self::Bluetooth,
            Self::Bluetooth => Self::Vpn,
            Self::Vpn => Self::Audio,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Audio => Self::Vpn,
            Self::Wifi => Self::Audio,
            Self::Bluetooth => Self::Wifi,
            Self::Vpn => Self::Bluetooth,
        }
    }
}

#[derive(Clone, Debug)]
pub enum HitAction {
    SwitchTab(Tab),
    Refresh,
    OpenFallback,
    // Audio
    AudioSetDefault(u32),
    AudioToggleMute(u32),
    AudioSlider { id: u32, track: Rect },
    // Wi-Fi
    WifiToggleRadio,
    WifiScan,
    WifiClickNetwork { ssid: String, active: bool, saved: bool, secured: bool },
    WifiPwToggleShow,
    WifiPwSubmit,
    WifiPwCancel,
    // Bluetooth
    BtTogglePower,
    BtScan,
    BtToggleDevice { mac: String, name: String, connected: bool, paired: bool },
    // VPN
    TailscaleToggle,
    TailscaleExitNode(String),
    BullVpnConnect(String),
    BullVpnDisconnect,
    NmVpnToggle { name: String, active: bool },
}

#[derive(Clone, Debug)]
pub struct HitTarget {
    pub rect: Rect,
    pub action: HitAction,
}

#[derive(Clone, Debug)]
pub enum FocusItemKind {
    Audio { id: u32, can_default: bool },
    Action(HitAction),
}

#[derive(Clone, Debug)]
pub struct FocusItem {
    /// Top Y relative to scrollable content origin (0.0 at top of content).
    pub rel_y: f64,
    pub h: f64,
    pub kind: FocusItemKind,
}

#[derive(Clone, Debug, Default)]
pub struct HitRegions {
    pub panel: Rect,
    pub viewport: Rect,
    pub targets: Vec<HitTarget>,
    pub scroll_sliders: Vec<(u32, Rect)>,
    pub focus_items: Vec<FocusItem>,
    pub content_h: f64,
}

pub struct WifiPwPrompt<'a> {
    pub ssid: &'a str,
    pub input: &'a TextInput,
    pub show_plain: bool,
}

pub struct RenderState<'a> {
    pub width: f64,
    pub height: f64,
    pub tab: Tab,
    pub scroll: f64,
    pub selected: usize,
    pub kbd_active: bool,
    pub hover_pos: Option<(f64, f64)>,
    pub audio: &'a AudioState,
    pub wifi: &'a WifiState,
    pub bt: &'a BtState,
    pub vpn: &'a VpnState,
    pub loading: bool,
    pub status_msg: Option<(&'a str, bool)>, // (text, is_error)
    pub wifi_pw: Option<WifiPwPrompt<'a>>,
}

fn clip_rect(r: Rect, clip: Rect) -> Option<Rect> {
    let x0 = r.x.max(clip.x);
    let y0 = r.y.max(clip.y);
    let x1 = (r.x + r.w).min(clip.x + clip.w);
    let y1 = (r.y + r.h).min(clip.y + clip.h);
    if x1 > x0 && y1 > y0 {
        Some(Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    } else {
        None
    }
}

fn draw_section_header(cr: &Context, x: f64, y: f64, title: &str) -> f64 {
    let lbl = make_layout(cr, "Inter Bold 8", title, None);
    cr.move_to(x + 2.0, y);
    rgba(cr, 0x8b93a7, 1.0);
    pangocairo::functions::show_layout(cr, &lbl);
    y + 18.0
}

fn draw_toggle_pill(cr: &Context, r: Rect, on: bool, hovered: bool) {
    let (bg, border, fg, text) = if on {
        (
            if hovered { (0x84fad8, 0.26) } else { (0x84fad8, 0.16) },
            (0x84fad8, 0.95),
            (0x84fad8, 1.0),
            "ON",
        )
    } else {
        (
            if hovered { (0x262d3a, 1.0) } else { (0x1a1d24, 1.0) },
            if hovered { (0x84fad8, 0.45) } else { (0x354156, 1.0) },
            (0x8b93a7, 1.0),
            "OFF",
        )
    };
    draw_button(cr, r, text, "Inter Bold 8.5", bg, border, fg, 6.0);
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_card(
    cr: &Context,
    x: f64,
    y: f64,
    w: f64,
    node: &AudioNode,
    can_default: bool,
    is_source: bool,
    focused: bool,
    hovered: &dyn Fn(Rect) -> bool,
    viewport: Rect,
    content_top: f64,
    hits: &mut HitRegions,
) -> f64 {
    let card_h = 56.0;
    let card = Rect { x, y, w, h: card_h };
    hits.focus_items.push(FocusItem {
        rel_y: y - content_top,
        h: card_h,
        kind: FocusItemKind::Audio {
            id: node.id,
            can_default,
        },
    });

    rounded_rect(cr, card, 9.0);
    rgba(cr, if focused { 0x252c38 } else { 0x1e222a }, 1.0);
    let _ = cr.fill_preserve();
    if focused {
        rgba(cr, 0x84fad8, 0.95);
        cr.set_line_width(1.5);
    } else if node.is_default {
        rgba(cr, 0x84fad8, 0.50);
        cr.set_line_width(1.0);
    } else {
        rgba(cr, 0x2c3545, 0.90);
        cr.set_line_width(1.0);
    }
    let _ = cr.stroke();

    if let Some(cr_clip) = clip_rect(card, viewport) {
        hits.scroll_sliders.push((node.id, cr_clip));
    }

    // Top row: default radio + name + mute/percent button
    let mute_w = 72.0;
    let mute_r = Rect {
        x: x + w - 8.0 - mute_w,
        y: y + 6.0,
        w: mute_w,
        h: 22.0,
    };
    let icon = if is_source {
        if node.muted { "󰍭" } else { "󰍬" }
    } else if node.muted || node.pct == 0 {
        "󰖁"
    } else if node.pct <= 50 {
        "󰖀"
    } else {
        "󰕾"
    };
    let mute_lbl = if node.muted {
        format!("{icon} MUTE")
    } else {
        format!("{icon} {}%", node.pct)
    };
    let mute_hov = hovered(mute_r);
    let (m_bg, m_border, m_fg) = if node.muted {
        (
            (0x2a1d21, 1.0),
            if mute_hov { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
            (0xff6b7a, 1.0),
        )
    } else {
        (
            if mute_hov { (0x262d3a, 1.0) } else { (0x161920, 1.0) },
            if mute_hov { (0x84fad8, 0.70) } else { (0x2c3545, 1.0) },
            (0xe6ebf5, 1.0),
        )
    };
    draw_button(cr, mute_r, &mute_lbl, "JetBrainsMono Nerd Font Bold 8.5", m_bg, m_border, m_fg, 6.0);
    if let Some(r) = clip_rect(mute_r, viewport) {
        hits.targets.push(HitTarget {
            rect: r,
            action: HitAction::AudioToggleMute(node.id),
        });
    }

    let mut name_x = x + 10.0;
    if can_default {
        let dot_r = Rect {
            x: x + 8.0,
            y: y + 6.0,
            w: mute_r.x - (x + 14.0),
            h: 22.0,
        };
        let radio = make_layout(
            cr,
            "JetBrainsMono Nerd Font 10",
            if node.is_default { "●" } else { "○" },
            None,
        );
        let (_, rh) = radio.pixel_size();
        cr.move_to(x + 10.0, y + 6.0 + (22.0 - rh as f64) * 0.5);
        rgba(cr, if node.is_default { 0x84fad8 } else { 0x6c7487 }, 1.0);
        pangocairo::functions::show_layout(cr, &radio);
        name_x = x + 26.0;

        if let Some(r) = clip_rect(dot_r, viewport) {
            hits.targets.push(HitTarget {
                rect: r,
                action: HitAction::AudioSetDefault(node.id),
            });
        }
    }

    let max_name_w = (mute_r.x - name_x - 8.0).max(40.0);
    let nl = make_layout(cr, "Inter SemiBold, Noto Sans SemiBold 9.5", &node.name, Some(max_name_w));
    let (_, nh) = nl.pixel_size();
    cr.move_to(name_x, y + 6.0 + (22.0 - nh as f64) * 0.5);
    rgba(cr, if node.is_default || focused { 0xe6ebf5 } else { 0xc5cede }, 1.0);
    pangocairo::functions::show_layout(cr, &nl);

    // Bottom row: volume slider
    let track_h = 6.0;
    let track = Rect {
        x: x + 10.0,
        y: y + 38.0,
        w: w - 20.0,
        h: track_h,
    };
    let slider_hit = Rect {
        x: track.x - 4.0,
        y: track.y - 8.0,
        w: track.w + 8.0,
        h: track.h + 16.0,
    };
    let rad = track_h * 0.5;
    rounded_rect(cr, track, rad);
    rgba(cr, 0x14161b, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, 0x2c3545, 1.0);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    let frac = (node.pct.min(100) as f64) / 100.0;
    let accent = if node.muted { 0xff6b7a } else { 0x84fad8 };
    if frac > 0.0 {
        let fill_w = (track.w * frac).max(track_h);
        let fill = Rect {
            x: track.x,
            y: track.y,
            w: fill_w,
            h: track.h,
        };
        rounded_rect(cr, fill, rad);
        rgba(cr, accent, if node.muted { 0.55 } else { 0.95 });
        let _ = cr.fill();
    }

    // Slider thumb knob
    let knob_x = track.x + track.w * frac;
    let knob_y = track.y + track.h * 0.5;
    let knob_r = if hovered(slider_hit) || focused { 6.5 } else { 5.5 };
    cr.new_sub_path();
    cr.arc(knob_x, knob_y, knob_r, 0.0, std::f64::consts::TAU);
    rgba(cr, 0xe6ebf5, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, accent, 1.0);
    cr.set_line_width(1.5);
    let _ = cr.stroke();

    if let Some(r) = clip_rect(slider_hit, viewport) {
        hits.targets.push(HitTarget {
            rect: r,
            action: HitAction::AudioSlider { id: node.id, track },
        });
    }

    y + card_h + 7.0
}

fn wifi_glyph(signal: u8) -> &'static str {
    if signal >= 75 {
        "󰤨"
    } else if signal >= 50 {
        "󰤥"
    } else if signal >= 25 {
        "󰤢"
    } else {
        "󰤟"
    }
}

fn bt_glyph(icon: &str) -> &'static str {
    match icon {
        "audio-headset" | "audio-headphones" => "󰋋",
        "audio-card" | "audio-speakers" => "󰓃",
        "input-mouse" => "󰍽",
        "input-keyboard" => "󰌌",
        "input-gaming" => "󰊗",
        "phone" => "󰏲",
        _ => "󰂯",
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_wifi_row(
    cr: &Context,
    x: f64,
    y: f64,
    w: f64,
    net: &WifiNetwork,
    focused: bool,
    hovered: &dyn Fn(Rect) -> bool,
    viewport: Rect,
    content_top: f64,
    hits: &mut HitRegions,
) -> f64 {
    let row_h = 40.0;
    let rr = Rect { x, y, w, h: row_h };
    let hov = hovered(rr) || focused;
    let action = HitAction::WifiClickNetwork {
        ssid: net.ssid.clone(),
        active: net.active,
        saved: net.saved,
        secured: net.secured,
    };
    hits.focus_items.push(FocusItem {
        rel_y: y - content_top,
        h: row_h,
        kind: FocusItemKind::Action(action.clone()),
    });

    rounded_rect(cr, rr, 8.0);
    if net.active {
        rgba(cr, 0x84fad8, if focused { 0.20 } else { 0.12 });
    } else if hov {
        rgba(cr, 0x262d3a, 1.0);
    } else {
        rgba(cr, 0x1e222a, 0.85);
    }
    let _ = cr.fill_preserve();
    if focused {
        rgba(cr, 0x84fad8, 0.95);
        cr.set_line_width(1.5);
    } else if net.active {
        rgba(cr, 0x84fad8, 0.55);
        cr.set_line_width(1.0);
    } else if hov {
        rgba(cr, 0x84fad8, 0.30);
        cr.set_line_width(1.0);
    } else {
        rgba(cr, 0x2c3545, 0.70);
        cr.set_line_width(1.0);
    }
    let _ = cr.stroke();

    let sig_icon = make_layout(cr, "JetBrainsMono Nerd Font 13", wifi_glyph(net.signal), None);
    let (_, sih) = sig_icon.pixel_size();
    cr.move_to(x + 10.0, y + (row_h - sih as f64) * 0.5);
    rgba(cr, if net.active { 0x84fad8 } else { 0xc5cede }, 1.0);
    pangocairo::functions::show_layout(cr, &sig_icon);

    let badge_txt = if net.active {
        if hov { "Disconnect" } else { "Connected" }
    } else if net.saved {
        if hov { "Connect" } else { "Saved" }
    } else if hov {
        "Connect"
    } else {
        ""
    };
    let mut right_reserve = 10.0;
    if !badge_txt.is_empty() {
        let bw = 74.0;
        let br = Rect {
            x: x + w - 8.0 - bw,
            y: y + (row_h - 22.0) * 0.5,
            w: bw,
            h: 22.0,
        };
        let (bg, border, fg) = if net.active && hov {
            ((0x2a1d21, 1.0), (0xff6b7a, 0.85), (0xff6b7a, 1.0))
        } else if net.active {
            ((0x84fad8, 0.16), (0x84fad8, 0.85), (0x84fad8, 1.0))
        } else if hov {
            ((0x84fad8, 0.16), (0x84fad8, 0.70), (0x84fad8, 1.0))
        } else {
            ((0x161920, 1.0), (0x2c3545, 1.0), (0x8b93a7, 1.0))
        };
        draw_button(cr, br, badge_txt, "Inter Bold 8", bg, border, fg, 6.0);
        right_reserve = bw + 14.0;
    }

    let tx = x + 36.0;
    let max_tw = (w - 36.0 - right_reserve).max(60.0);
    let lock = if net.secured { "󰌾 " } else { "" };
    let title = make_layout(cr, "Inter SemiBold, Noto Sans SemiBold 9.5", &net.ssid, Some(max_tw));
    let sub_str = format!(
        "{lock}{}%{}",
        net.signal,
        if net.security.is_empty() || net.security == "--" {
            " · Open".to_string()
        } else {
            format!(" · {}", net.security)
        }
    );
    let sub = make_layout(cr, "Inter, JetBrainsMono Nerd Font 8", &sub_str, Some(max_tw));
    let (_, th) = title.pixel_size();
    let (_, sh) = sub.pixel_size();
    let top_y = y + (row_h - (th + sh) as f64 - 1.0) * 0.5;

    cr.move_to(tx, top_y);
    rgba(cr, 0xe6ebf5, 1.0);
    pangocairo::functions::show_layout(cr, &title);

    cr.move_to(tx, top_y + th as f64 + 1.0);
    rgba(cr, 0x8b93a7, 1.0);
    pangocairo::functions::show_layout(cr, &sub);

    if let Some(r) = clip_rect(rr, viewport) {
        hits.targets.push(HitTarget { rect: r, action });
    }

    y + row_h + 6.0
}

#[allow(clippy::too_many_arguments)]
fn draw_bt_row(
    cr: &Context,
    x: f64,
    y: f64,
    w: f64,
    dev: &BtDevice,
    focused: bool,
    hovered: &dyn Fn(Rect) -> bool,
    viewport: Rect,
    content_top: f64,
    hits: &mut HitRegions,
) -> f64 {
    let row_h = 44.0;
    let rr = Rect { x, y, w, h: row_h };
    let hov = hovered(rr) || focused;
    let action = HitAction::BtToggleDevice {
        mac: dev.mac.clone(),
        name: dev.name.clone(),
        connected: dev.connected,
        paired: dev.paired,
    };
    hits.focus_items.push(FocusItem {
        rel_y: y - content_top,
        h: row_h,
        kind: FocusItemKind::Action(action.clone()),
    });

    rounded_rect(cr, rr, 8.0);
    if dev.connected {
        rgba(cr, 0x84fad8, if focused { 0.20 } else { 0.12 });
    } else if hov {
        rgba(cr, 0x262d3a, 1.0);
    } else {
        rgba(cr, 0x1e222a, 0.85);
    }
    let _ = cr.fill_preserve();
    if focused {
        rgba(cr, 0x84fad8, 0.95);
        cr.set_line_width(1.5);
    } else if dev.connected {
        rgba(cr, 0x84fad8, 0.55);
        cr.set_line_width(1.0);
    } else if hov {
        rgba(cr, 0x84fad8, 0.30);
        cr.set_line_width(1.0);
    } else {
        rgba(cr, 0x2c3545, 0.70);
        cr.set_line_width(1.0);
    }
    let _ = cr.stroke();

    let icon = make_layout(cr, "JetBrainsMono Nerd Font 13.5", bt_glyph(&dev.icon), None);
    let (_, ih) = icon.pixel_size();
    cr.move_to(x + 11.0, y + (row_h - ih as f64) * 0.5);
    rgba(cr, if dev.connected { 0x84fad8 } else { 0xc5cede }, 1.0);
    pangocairo::functions::show_layout(cr, &icon);

    let bw = 78.0;
    let br = Rect {
        x: x + w - 8.0 - bw,
        y: y + (row_h - 22.0) * 0.5,
        w: bw,
        h: 22.0,
    };
    let (lbl, bg, border, fg) = if dev.connected {
        if hov {
            ("Disconnect", (0x2a1d21, 1.0), (0xff6b7a, 0.85), (0xff6b7a, 1.0))
        } else {
            ("Connected", (0x84fad8, 0.16), (0x84fad8, 0.85), (0x84fad8, 1.0))
        }
    } else if dev.paired {
        (
            "Connect",
            if hov { (0x84fad8, 0.16) } else { (0x161920, 1.0) },
            if hov { (0x84fad8, 0.75) } else { (0x2c3545, 1.0) },
            if hov { (0x84fad8, 1.0) } else { (0xc5cede, 1.0) },
        )
    } else {
        (
            "Pair",
            if hov { (0xf9e2af, 0.16) } else { (0x161920, 1.0) },
            if hov { (0xf9e2af, 0.75) } else { (0x2c3545, 1.0) },
            if hov { (0xf9e2af, 1.0) } else { (0x8b93a7, 1.0) },
        )
    };
    draw_button(cr, br, lbl, "Inter Bold 8", bg, border, fg, 6.0);

    let tx = x + 38.0;
    let max_tw = (w - 38.0 - bw - 14.0).max(60.0);
    let title = make_layout(cr, "Inter SemiBold, Noto Sans SemiBold 9.5", &dev.name, Some(max_tw));
    let mut sub_parts = Vec::new();
    if dev.connected {
        sub_parts.push("Connected".to_string());
    } else if dev.paired {
        sub_parts.push("Paired".to_string());
    } else {
        sub_parts.push("Available".to_string());
    }
    if let Some(bat) = dev.battery {
        sub_parts.push(format!("󰁹 {bat}%"));
    }
    let sub_str = sub_parts.join(" · ");
    let sub = make_layout(cr, "Inter, JetBrainsMono Nerd Font 8", &sub_str, Some(max_tw));
    let (_, th) = title.pixel_size();
    let (_, sh) = sub.pixel_size();
    let top_y = y + (row_h - (th + sh) as f64 - 1.0) * 0.5;

    cr.move_to(tx, top_y);
    rgba(cr, 0xe6ebf5, 1.0);
    pangocairo::functions::show_layout(cr, &title);

    cr.move_to(tx, top_y + th as f64 + 1.0);
    rgba(cr, if dev.connected { 0x84fad8 } else { 0x8b93a7 }, 1.0);
    pangocairo::functions::show_layout(cr, &sub);

    if let Some(r) = clip_rect(rr, viewport) {
        hits.targets.push(HitTarget { rect: r, action });
    }

    y + row_h + 6.0
}

pub fn render(cr: &Context, st: &RenderState<'_>) -> (Rect, HitRegions) {
    let mut hits = HitRegions::default();
    let hovered = |r: Rect| st.hover_pos.is_some_and(|(hx, hy)| r.contains(hx, hy));
    let is_focused = |idx: usize| st.kbd_active && st.selected == idx;

    let header_h = 30.0;
    let footer_h = 20.0;
    let view_h = VIEW_MAX_H.min((st.height - TOP_MARGIN - 96.0).max(200.0));
    let panel_h = PANEL_PAD_Y * 2.0 + header_h + 10.0 + view_h + 8.0 + footer_h;

    let px = (st.width - PANEL_W - RIGHT_MARGIN).max(8.0).round();
    let py = TOP_MARGIN;
    let panel = Rect {
        x: px,
        y: py,
        w: PANEL_W,
        h: panel_h,
    };
    hits.panel = panel;

    // Outer panel frame
    rounded_rect(cr, panel, 14.0);
    rgba(cr, 0x14161b, 0.94);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(2.0);
    let _ = cr.stroke();

    let inner_x = px + PANEL_PAD_X;
    let inner_w = PANEL_W - PANEL_PAD_X * 2.0;
    let mut y = py + PANEL_PAD_Y;

    // Header: 4 tabs + Refresh + Gear fallback
    let util_w = 28.0;
    let util_gap = 6.0;
    let gear_r = Rect {
        x: inner_x + inner_w - util_w,
        y: y + 1.0,
        w: util_w,
        h: 28.0,
    };
    let refresh_r = Rect {
        x: gear_r.x - util_gap - util_w,
        y: y + 1.0,
        w: util_w,
        h: 28.0,
    };

    for (r, icon, action) in [
        (refresh_r, "󰑐", HitAction::Refresh),
        (gear_r, "󰒓", HitAction::OpenFallback),
    ] {
        let hov = hovered(r);
        draw_button(
            cr,
            r,
            icon,
            "JetBrainsMono Nerd Font 11",
            if hov { (0x262d3a, 1.0) } else { (0x1a1d24, 1.0) },
            if hov { (0x84fad8, 0.70) } else { (0x2c3545, 1.0) },
            if hov { (0x84fad8, 1.0) } else { (0xc5cede, 1.0) },
            7.0,
        );
        hits.targets.push(HitTarget { rect: r, action });
    }

    let tabs_avail = refresh_r.x - inner_x - 8.0;
    let tab_gap = 5.0;
    let tab_w = ((tabs_avail - tab_gap * 3.0) / 4.0).floor();
    for (idx, (tab, lbl)) in [
        (Tab::Audio, "󰕾 Audio"),
        (Tab::Wifi, "󰤨 Wi-Fi"),
        (Tab::Bluetooth, "󰂯 BT"),
        (Tab::Vpn, "󰦝 VPN"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect {
            x: inner_x + idx as f64 * (tab_w + tab_gap),
            y: y + 1.0,
            w: tab_w,
            h: 28.0,
        };
        let active = st.tab == tab;
        let hov = hovered(r);
        let (bg, border, fg) = if active {
            ((0x84fad8, 0.16), (0x84fad8, 1.0), (0x84fad8, 1.0))
        } else if hov {
            ((0x1e222a, 1.0), (0x84fad8, 0.45), (0xe6ebf5, 1.0))
        } else {
            ((0x1a1d24, 1.0), (0x2c3545, 1.0), (0x8b93a7, 1.0))
        };
        draw_button(cr, r, lbl, "Inter Bold, JetBrainsMono Nerd Font Bold 8.5", bg, border, fg, 7.0);
        hits.targets.push(HitTarget {
            rect: r,
            action: HitAction::SwitchTab(tab),
        });
    }

    y += header_h + 10.0;

    // Clipped scrollable viewport
    let viewport = Rect {
        x: inner_x,
        y,
        w: inner_w,
        h: view_h,
    };
    hits.viewport = viewport;

    let _ = cr.save();
    cr.rectangle(viewport.x, viewport.y, viewport.w, viewport.h);
    cr.clip();

    let content_top = viewport.y - st.scroll;
    let mut cy = content_top;
    let cw = inner_w - 6.0;

    match st.tab {
        Tab::Audio => {
            if st.audio.sinks.is_empty() && st.audio.sources.is_empty() && st.loading {
                let l = make_layout(cr, "Inter 9.5", "Probing PipeWire audio…", None);
                cr.move_to(inner_x + 4.0, cy + 8.0);
                rgba(cr, 0x8b93a7, 1.0);
                pangocairo::functions::show_layout(cr, &l);
                cy += 36.0;
            } else {
                if !st.audio.sinks.is_empty() {
                    cy = draw_section_header(cr, inner_x, cy, "OUTPUTS");
                    for s in &st.audio.sinks {
                        let foc = is_focused(hits.focus_items.len());
                        cy = draw_audio_card(cr, inner_x, cy, cw, s, true, false, foc, &hovered, viewport, content_top, &mut hits);
                    }
                    cy += 4.0;
                }
                if !st.audio.streams.is_empty() {
                    cy = draw_section_header(cr, inner_x, cy, "APPLICATIONS");
                    for s in &st.audio.streams {
                        let foc = is_focused(hits.focus_items.len());
                        cy = draw_audio_card(cr, inner_x, cy, cw, s, false, false, foc, &hovered, viewport, content_top, &mut hits);
                    }
                    cy += 4.0;
                }
                if !st.audio.sources.is_empty() {
                    cy = draw_section_header(cr, inner_x, cy, "INPUTS");
                    for s in &st.audio.sources {
                        let foc = is_focused(hits.focus_items.len());
                        cy = draw_audio_card(cr, inner_x, cy, cw, s, true, true, foc, &hovered, viewport, content_top, &mut hits);
                    }
                }
            }
        }
        Tab::Wifi => {
            let foc_top = is_focused(hits.focus_items.len());
            hits.focus_items.push(FocusItem {
                rel_y: cy - content_top,
                h: 46.0,
                kind: FocusItemKind::Action(HitAction::WifiToggleRadio),
            });
            let top_card = Rect { x: inner_x, y: cy, w: cw, h: 46.0 };
            rounded_rect(cr, top_card, 9.0);
            rgba(cr, if foc_top { 0x252c38 } else { 0x1e222a }, 1.0);
            let _ = cr.fill_preserve();
            rgba(cr, if foc_top { 0x84fad8 } else { 0x2c3545 }, if foc_top { 0.95 } else { 1.0 });
            cr.set_line_width(if foc_top { 1.5 } else { 1.0 });
            let _ = cr.stroke();

            let toggle_r = Rect { x: inner_x + cw - 54.0, y: cy + 11.0, w: 46.0, h: 24.0 };
            draw_toggle_pill(cr, toggle_r, st.wifi.enabled, hovered(toggle_r) || foc_top);
            if let Some(r) = clip_rect(toggle_r, viewport) {
                hits.targets.push(HitTarget { rect: r, action: HitAction::WifiToggleRadio });
            }

            let scan_r = Rect { x: toggle_r.x - 62.0, y: cy + 11.0, w: 56.0, h: 24.0 };
            let scan_hov = hovered(scan_r);
            draw_button(
                cr,
                scan_r,
                "Scan",
                "Inter Bold 8.5",
                if scan_hov { (0x262d3a, 1.0) } else { (0x161920, 1.0) },
                if scan_hov { (0x84fad8, 0.70) } else { (0x2c3545, 1.0) },
                if scan_hov { (0x84fad8, 1.0) } else { (0xc5cede, 1.0) },
                6.0,
            );
            if let Some(r) = clip_rect(scan_r, viewport) {
                hits.targets.push(HitTarget { rect: r, action: HitAction::WifiScan });
            }

            let max_info_w = (scan_r.x - inner_x - 18.0).max(80.0);
            let title_str = match &st.wifi.active_ssid {
                Some(s) if st.wifi.enabled => s.clone(),
                _ if st.wifi.enabled => "Not Connected".to_string(),
                _ => "Wi-Fi Disabled".to_string(),
            };
            let sub_str = match &st.wifi.active_ip {
                Some(ip) if st.wifi.enabled => format!("Connected · {ip}"),
                _ if st.wifi.enabled => "Select a network below".to_string(),
                _ => "Turn on to scan networks".to_string(),
            };
            let tl = make_layout(cr, "Inter Bold 9.5", &title_str, Some(max_info_w));
            let sl = make_layout(cr, "Inter 8", &sub_str, Some(max_info_w));
            cr.move_to(inner_x + 10.0, cy + 8.0);
            rgba(cr, if st.wifi.active_ssid.is_some() { 0x84fad8 } else { 0xe6ebf5 }, 1.0);
            pangocairo::functions::show_layout(cr, &tl);
            cr.move_to(inner_x + 10.0, cy + 25.0);
            rgba(cr, 0x8b93a7, 1.0);
            pangocairo::functions::show_layout(cr, &sl);
            cy += 54.0;

            if let Some(pw) = &st.wifi_pw {
                let pcard = Rect { x: inner_x, y: cy, w: cw, h: 86.0 };
                rounded_rect(cr, pcard, 9.0);
                rgba(cr, 0x1b202b, 1.0);
                let _ = cr.fill_preserve();
                rgba(cr, 0x84fad8, 0.70);
                cr.set_line_width(1.25);
                let _ = cr.stroke();

                let pl = make_layout(cr, "Inter Bold 8.5", &format!("Password for {}", pw.ssid), Some(cw - 20.0));
                cr.move_to(inner_x + 10.0, cy + 8.0);
                rgba(cr, 0x84fad8, 1.0);
                pangocairo::functions::show_layout(cr, &pl);

                let box_r = Rect { x: inner_x + 10.0, y: cy + 26.0, w: cw - 52.0, h: 28.0 };
                rounded_rect(cr, box_r, 6.0);
                rgba(cr, 0x14161b, 1.0);
                let _ = cr.fill_preserve();
                rgba(cr, 0x84fad8, 0.60);
                cr.set_line_width(1.0);
                let _ = cr.stroke();

                let masked_input = if pw.show_plain {
                    pw.input.clone()
                } else {
                    let count = pw.input.text.chars().count();
                    let dots = "•".repeat(count);
                    let mut m = TextInput::default();
                    m.text = dots;
                    let char_cur = pw.input.text[..pw.input.cursor].chars().count();
                    m.cursor = char_cur * '•'.len_utf8();
                    m
                };
                draw_search_text(cr, box_r.x + 8.0, box_r.y, box_r.h, box_r.w - 16.0, &masked_input, "Enter passphrase…", true);

                let eye_r = Rect { x: box_r.x + box_r.w + 6.0, y: box_r.y, w: 26.0, h: 28.0 };
                draw_button(
                    cr,
                    eye_r,
                    if pw.show_plain { "󰈉" } else { "󰈈" },
                    "JetBrainsMono Nerd Font 10",
                    (0x1e222a, 1.0),
                    (0x354156, 1.0),
                    (0xc5cede, 1.0),
                    6.0,
                );
                if let Some(r) = clip_rect(eye_r, viewport) {
                    hits.targets.push(HitTarget { rect: r, action: HitAction::WifiPwToggleShow });
                }

                let ok_r = Rect { x: inner_x + cw - 76.0, y: cy + 59.0, w: 66.0, h: 22.0 };
                let cancel_r = Rect { x: ok_r.x - 68.0, y: cy + 59.0, w: 62.0, h: 22.0 };
                draw_button(cr, cancel_r, "Cancel", "Inter 8.5", (0x1e222a, 1.0), (0x354156, 1.0), (0xc5cede, 1.0), 6.0);
                draw_button(cr, ok_r, "Connect", "Inter Bold 8.5", (0x84fad8, 0.20), (0x84fad8, 0.90), (0x84fad8, 1.0), 6.0);
                if let Some(r) = clip_rect(cancel_r, viewport) {
                    hits.targets.push(HitTarget { rect: r, action: HitAction::WifiPwCancel });
                }
                if let Some(r) = clip_rect(ok_r, viewport) {
                    hits.targets.push(HitTarget { rect: r, action: HitAction::WifiPwSubmit });
                }
                cy += 94.0;
            }

            if st.wifi.enabled {
                cy = draw_section_header(cr, inner_x, cy, "NETWORKS");
                if st.wifi.networks.is_empty() {
                    let msg = if st.loading { "Scanning Wi-Fi networks…" } else { "No networks found — press R to Scan" };
                    let l = make_layout(cr, "Inter 9", msg, None);
                    cr.move_to(inner_x + 4.0, cy + 4.0);
                    rgba(cr, 0x8b93a7, 1.0);
                    pangocairo::functions::show_layout(cr, &l);
                    cy += 28.0;
                } else {
                    for net in &st.wifi.networks {
                        let foc = is_focused(hits.focus_items.len());
                        cy = draw_wifi_row(cr, inner_x, cy, cw, net, foc, &hovered, viewport, content_top, &mut hits);
                    }
                }
            }
        }
        Tab::Bluetooth => {
            let foc_top = is_focused(hits.focus_items.len());
            hits.focus_items.push(FocusItem {
                rel_y: cy - content_top,
                h: 46.0,
                kind: FocusItemKind::Action(HitAction::BtTogglePower),
            });
            let top_card = Rect { x: inner_x, y: cy, w: cw, h: 46.0 };
            rounded_rect(cr, top_card, 9.0);
            rgba(cr, if foc_top { 0x252c38 } else { 0x1e222a }, 1.0);
            let _ = cr.fill_preserve();
            rgba(cr, if foc_top { 0x84fad8 } else { 0x2c3545 }, if foc_top { 0.95 } else { 1.0 });
            cr.set_line_width(if foc_top { 1.5 } else { 1.0 });
            let _ = cr.stroke();

            let toggle_r = Rect { x: inner_x + cw - 54.0, y: cy + 11.0, w: 46.0, h: 24.0 };
            draw_toggle_pill(cr, toggle_r, st.bt.powered, hovered(toggle_r) || foc_top);
            if let Some(r) = clip_rect(toggle_r, viewport) {
                hits.targets.push(HitTarget { rect: r, action: HitAction::BtTogglePower });
            }

            let scan_r = Rect { x: toggle_r.x - 74.0, y: cy + 11.0, w: 68.0, h: 24.0 };
            let scan_hov = hovered(scan_r);
            draw_button(
                cr,
                scan_r,
                if st.bt.scanning { "Scanning" } else { "Scan 6s" },
                "Inter Bold 8.5",
                if st.bt.scanning { (0xf9e2af, 0.16) } else if scan_hov { (0x262d3a, 1.0) } else { (0x161920, 1.0) },
                if st.bt.scanning { (0xf9e2af, 0.85) } else if scan_hov { (0x84fad8, 0.70) } else { (0x2c3545, 1.0) },
                if st.bt.scanning { (0xf9e2af, 1.0) } else if scan_hov { (0x84fad8, 1.0) } else { (0xc5cede, 1.0) },
                6.0,
            );
            if let Some(r) = clip_rect(scan_r, viewport) {
                hits.targets.push(HitTarget { rect: r, action: HitAction::BtScan });
            }

            let connected_cnt = st.bt.devices.iter().filter(|d| d.connected).count();
            let tl = make_layout(
                cr,
                "Inter Bold 9.5",
                if st.bt.powered { "Bluetooth Adapter" } else { "Bluetooth Off" },
                None,
            );
            let sl = make_layout(
                cr,
                "Inter 8",
                &if !st.bt.powered {
                    "Turn on to manage devices".to_string()
                } else if connected_cnt > 0 {
                    format!("{connected_cnt} connected")
                } else {
                    format!("{} paired/known device(s)", st.bt.devices.len())
                },
                None,
            );
            cr.move_to(inner_x + 10.0, cy + 8.0);
            rgba(cr, if st.bt.powered { 0xe6ebf5 } else { 0x8b93a7 }, 1.0);
            pangocairo::functions::show_layout(cr, &tl);
            cr.move_to(inner_x + 10.0, cy + 25.0);
            rgba(cr, 0x8b93a7, 1.0);
            pangocairo::functions::show_layout(cr, &sl);
            cy += 54.0;

            if st.bt.powered {
                cy = draw_section_header(cr, inner_x, cy, "DEVICES");
                if st.bt.devices.is_empty() {
                    let msg = if st.loading { "Probing Bluetooth…" } else { "No paired devices — press R to Scan" };
                    let l = make_layout(cr, "Inter 9", msg, None);
                    cr.move_to(inner_x + 4.0, cy + 4.0);
                    rgba(cr, 0x8b93a7, 1.0);
                    pangocairo::functions::show_layout(cr, &l);
                    cy += 28.0;
                } else {
                    for dev in &st.bt.devices {
                        let foc = is_focused(hits.focus_items.len());
                        cy = draw_bt_row(cr, inner_x, cy, cw, dev, foc, &hovered, viewport, content_top, &mut hits);
                    }
                }
            }
        }
        Tab::Vpn => {
            cy = draw_section_header(cr, inner_x, cy, "TAILSCALE MESH");
            let has_exits = st.vpn.tailscale.running && !st.vpn.tailscale.exit_nodes.is_empty();
            let ts_h = if has_exits { 78.0 } else { 48.0 };
            let foc_ts = is_focused(hits.focus_items.len());
            hits.focus_items.push(FocusItem {
                rel_y: cy - content_top,
                h: ts_h,
                kind: FocusItemKind::Action(HitAction::TailscaleToggle),
            });

            let ts_card = Rect { x: inner_x, y: cy, w: cw, h: ts_h };
            rounded_rect(cr, ts_card, 9.0);
            rgba(cr, if foc_ts { 0x252c38 } else { 0x1e222a }, 1.0);
            let _ = cr.fill_preserve();
            if foc_ts {
                rgba(cr, 0x84fad8, 0.95);
                cr.set_line_width(1.5);
            } else {
                rgba(cr, if st.vpn.tailscale.running { 0x84fad8 } else { 0x2c3545 }, if st.vpn.tailscale.running { 0.50 } else { 1.0 });
                cr.set_line_width(1.0);
            }
            let _ = cr.stroke();

            let ts_toggle = Rect { x: inner_x + cw - 54.0, y: cy + 12.0, w: 46.0, h: 24.0 };
            draw_toggle_pill(cr, ts_toggle, st.vpn.tailscale.running, hovered(ts_toggle) || foc_ts);
            if let Some(r) = clip_rect(ts_toggle, viewport) {
                hits.targets.push(HitTarget { rect: r, action: HitAction::TailscaleToggle });
            }

            let ts_title = make_layout(cr, "Inter Bold 9.5", "󰦝  Tailscale", None);
            let ts_sub_str = if st.vpn.tailscale.running {
                match &st.vpn.tailscale.ip {
                    Some(ip) => format!("Connected · {ip}"),
                    None => "Running".to_string(),
                }
            } else {
                "Disconnected".to_string()
            };
            let ts_sub = make_layout(cr, "Inter 8", &ts_sub_str, Some(cw - 80.0));
            cr.move_to(inner_x + 10.0, cy + 8.0);
            rgba(cr, if st.vpn.tailscale.running { 0x84fad8 } else { 0xe6ebf5 }, 1.0);
            pangocairo::functions::show_layout(cr, &ts_title);
            cr.move_to(inner_x + 10.0, cy + 26.0);
            rgba(cr, 0x8b93a7, 1.0);
            pangocairo::functions::show_layout(cr, &ts_sub);

            if has_exits {
                let chip_y = cy + 48.0;
                let mut cx = inner_x + 10.0;
                let any_active = st.vpn.tailscale.exit_nodes.iter().any(|p| p.active);
                let foc_dir = is_focused(hits.focus_items.len());
                hits.focus_items.push(FocusItem {
                    rel_y: chip_y - content_top,
                    h: 22.0,
                    kind: FocusItemKind::Action(HitAction::TailscaleExitNode(String::new())),
                });
                let direct_r = Rect { x: cx, y: chip_y, w: 56.0, h: 22.0 };
                draw_button(
                    cr,
                    direct_r,
                    "Direct",
                    "Inter Bold 8",
                    if !any_active || foc_dir { (0x84fad8, 0.16) } else { (0x161920, 1.0) },
                    if foc_dir { (0x84fad8, 1.0) } else if !any_active { (0x84fad8, 0.85) } else { (0x2c3545, 1.0) },
                    if !any_active || foc_dir { (0x84fad8, 1.0) } else { (0x8b93a7, 1.0) },
                    6.0,
                );
                if let Some(r) = clip_rect(direct_r, viewport) {
                    hits.targets.push(HitTarget {
                        rect: r,
                        action: HitAction::TailscaleExitNode(String::new()),
                    });
                }
                cx += 62.0;

                for peer in st.vpn.tailscale.exit_nodes.iter().take(3) {
                    let lbl = format!("{} {}", if peer.online { "●" } else { "○" }, peer.hostname);
                    let w_chip = (cw - (cx - inner_x) - 10.0).min(130.0);
                    if w_chip < 50.0 {
                        break;
                    }
                    let foc_p = is_focused(hits.focus_items.len());
                    hits.focus_items.push(FocusItem {
                        rel_y: chip_y - content_top,
                        h: 22.0,
                        kind: FocusItemKind::Action(HitAction::TailscaleExitNode(peer.ip.clone())),
                    });
                    let pr = Rect { x: cx, y: chip_y, w: w_chip, h: 22.0 };
                    let hov = hovered(pr) || foc_p;
                    draw_button(
                        cr,
                        pr,
                        &lbl,
                        "Inter 8",
                        if peer.active { (0x84fad8, 0.16) } else if hov { (0x262d3a, 1.0) } else { (0x161920, 1.0) },
                        if foc_p { (0x84fad8, 1.0) } else if peer.active { (0x84fad8, 0.85) } else { (0x2c3545, 1.0) },
                        if peer.active || foc_p { (0x84fad8, 1.0) } else if peer.online { (0xe6ebf5, 1.0) } else { (0x6c7487, 1.0) },
                        6.0,
                    );
                    if let Some(r) = clip_rect(pr, viewport) {
                        hits.targets.push(HitTarget {
                            rect: r,
                            action: HitAction::TailscaleExitNode(peer.ip.clone()),
                        });
                    }
                    cx += w_chip + 6.0;
                }
            }
            cy += ts_h + 10.0;

            cy = draw_section_header(cr, inner_x, cy, "BULLVPN");
            let foc_bv = st.vpn.bullvpn.connected && is_focused(hits.focus_items.len());
            if st.vpn.bullvpn.connected {
                hits.focus_items.push(FocusItem {
                    rel_y: cy - content_top,
                    h: 42.0,
                    kind: FocusItemKind::Action(HitAction::BullVpnDisconnect),
                });
            }
            let bv_hdr = Rect { x: inner_x, y: cy, w: cw, h: 42.0 };
            rounded_rect(cr, bv_hdr, 9.0);
            rgba(cr, if foc_bv { 0x252c38 } else { 0x1e222a }, 1.0);
            let _ = cr.fill_preserve();
            rgba(
                cr,
                if foc_bv { 0xff6b7a } else if st.vpn.bullvpn.connected { 0x84fad8 } else { 0x2c3545 },
                if foc_bv { 0.95 } else if st.vpn.bullvpn.connected { 0.55 } else { 1.0 },
            );
            cr.set_line_width(if foc_bv { 1.5 } else { 1.0 });
            let _ = cr.stroke();

            let bt = make_layout(cr, "Inter Bold 9.5", "󰖂  BullVPN", None);
            let bs = make_layout(cr, "Inter 8", &st.vpn.bullvpn.status_line, Some(cw - 110.0));
            cr.move_to(inner_x + 10.0, cy + 6.0);
            rgba(cr, if st.vpn.bullvpn.connected { 0x84fad8 } else { 0xe6ebf5 }, 1.0);
            pangocairo::functions::show_layout(cr, &bt);
            cr.move_to(inner_x + 10.0, cy + 23.0);
            rgba(cr, 0x8b93a7, 1.0);
            pangocairo::functions::show_layout(cr, &bs);

            if st.vpn.bullvpn.connected {
                let disc_r = Rect { x: inner_x + cw - 86.0, y: cy + 9.0, w: 78.0, h: 24.0 };
                let hov = hovered(disc_r) || foc_bv;
                draw_button(
                    cr,
                    disc_r,
                    "Disconnect",
                    "Inter Bold 8",
                    if hov { (0x3b2228, 1.0) } else { (0x2a1d21, 1.0) },
                    (0xff6b7a, 0.85),
                    (0xff6b7a, 1.0),
                    6.0,
                );
                if let Some(r) = clip_rect(disc_r, viewport) {
                    hits.targets.push(HitTarget { rect: r, action: HitAction::BullVpnDisconnect });
                }
            }
            cy += 48.0;

            for a in &st.vpn.bullvpn.aliases {
                let row_h = 34.0;
                let foc = is_focused(hits.focus_items.len());
                hits.focus_items.push(FocusItem {
                    rel_y: cy - content_top,
                    h: row_h,
                    kind: FocusItemKind::Action(HitAction::BullVpnConnect(a.alias.clone())),
                });
                let rr = Rect { x: inner_x, y: cy, w: cw, h: row_h };
                let hov = hovered(rr) || foc;
                rounded_rect(cr, rr, 7.0);
                rgba(cr, if hov { 0x262d3a } else { 0x1a1e26 }, 1.0);
                let _ = cr.fill_preserve();
                rgba(cr, if hov { 0x84fad8 } else { 0x2c3545 }, if foc { 0.95 } else if hov { 0.45 } else { 0.70 });
                cr.set_line_width(if foc { 1.5 } else { 1.0 });
                let _ = cr.stroke();

                let connect_r = Rect { x: inner_x + cw - 66.0, y: cy + 6.0, w: 58.0, h: 22.0 };
                draw_button(
                    cr,
                    connect_r,
                    "Connect",
                    "Inter Bold 8",
                    if hov { (0x84fad8, 0.16) } else { (0x161920, 1.0) },
                    if hov { (0x84fad8, 0.80) } else { (0x2c3545, 1.0) },
                    if hov { (0x84fad8, 1.0) } else { (0xc5cede, 1.0) },
                    5.0,
                );

                let proto_w = if a.protocol.is_empty() { 0.0 } else { 58.0 };
                if !a.protocol.is_empty() {
                    let pr = Rect {
                        x: connect_r.x - proto_w - 6.0,
                        y: cy + 7.0,
                        w: proto_w,
                        h: 20.0,
                    };
                    draw_button(cr, pr, &a.protocol, "Inter 7.5", (0x14161b, 1.0), (0x2c3545, 1.0), (0x8b93a7, 1.0), 5.0);
                }

                let max_lw = (connect_r.x - proto_w - inner_x - 22.0).max(60.0);
                let label = if a.server.is_empty() {
                    a.alias.clone()
                } else {
                    format!("{}  ·  {}", a.alias, a.server)
                };
                let ll = make_layout(cr, "Inter 9", &label, Some(max_lw));
                let (_, lh) = ll.pixel_size();
                cr.move_to(inner_x + 10.0, cy + (row_h - lh as f64) * 0.5);
                rgba(cr, 0xe6ebf5, 1.0);
                pangocairo::functions::show_layout(cr, &ll);

                if let Some(r) = clip_rect(rr, viewport) {
                    hits.targets.push(HitTarget {
                        rect: r,
                        action: HitAction::BullVpnConnect(a.alias.clone()),
                    });
                }
                cy += row_h + 5.0;
            }

            if !st.vpn.nm_vpns.is_empty() {
                cy += 4.0;
                cy = draw_section_header(cr, inner_x, cy, "NETWORKMANAGER VPNS");
                for v in &st.vpn.nm_vpns {
                    let row_h = 36.0;
                    let foc = is_focused(hits.focus_items.len());
                    let action = HitAction::NmVpnToggle {
                        name: v.name.clone(),
                        active: v.active,
                    };
                    hits.focus_items.push(FocusItem {
                        rel_y: cy - content_top,
                        h: row_h,
                        kind: FocusItemKind::Action(action.clone()),
                    });
                    let rr = Rect { x: inner_x, y: cy, w: cw, h: row_h };
                    let hov = hovered(rr) || foc;
                    rounded_rect(cr, rr, 7.0);
                    rgba(cr, if v.active { 0x84fad8 } else if hov { 0x262d3a } else { 0x1e222a }, if v.active { 0.12 } else { 1.0 });
                    let _ = cr.fill_preserve();
                    rgba(cr, if v.active || foc { 0x84fad8 } else { 0x2c3545 }, if foc { 0.95 } else if v.active { 0.55 } else { 0.80 });
                    cr.set_line_width(if foc { 1.5 } else { 1.0 });
                    let _ = cr.stroke();

                    let tr = Rect { x: inner_x + cw - 54.0, y: cy + 6.0, w: 46.0, h: 24.0 };
                    draw_toggle_pill(cr, tr, v.active, hov);

                    let nl = make_layout(cr, "Inter SemiBold 9", &format!("{} ({})", v.name, v.vpn_type), Some(cw - 74.0));
                    let (_, nh) = nl.pixel_size();
                    cr.move_to(inner_x + 10.0, cy + (row_h - nh as f64) * 0.5);
                    rgba(cr, 0xe6ebf5, 1.0);
                    pangocairo::functions::show_layout(cr, &nl);

                    if let Some(r) = clip_rect(rr, viewport) {
                        hits.targets.push(HitTarget { rect: r, action });
                    }
                    cy += row_h + 6.0;
                }
            }
        }
    }

    let total_content_h = (cy - content_top).max(0.0);
    hits.content_h = total_content_h;

    if total_content_h > viewport.h + 1.0 {
        let bar_h = ((viewport.h / total_content_h) * viewport.h).max(26.0);
        let max_scroll = total_content_h - viewport.h;
        let bar_y = viewport.y + (st.scroll / max_scroll).clamp(0.0, 1.0) * (viewport.h - bar_h);
        rounded_rect(
            cr,
            Rect {
                x: inner_x + inner_w - 3.0,
                y: bar_y,
                w: 3.0,
                h: bar_h,
            },
            1.5,
        );
        rgba(cr, 0x84fad8, 0.40);
        let _ = cr.fill();
    }

    let _ = cr.restore();

    // Footer status / keyboard hint bar
    let fy = viewport.y + viewport.h + 8.0;
    let (ftxt, fcolor) = match st.status_msg {
        Some((msg, true)) => (msg.to_string(), 0xff6b7a),
        Some((msg, false)) => (msg.to_string(), 0x84fad8),
        None => (
            match st.tab {
                Tab::Audio => "Tab/1-4 Tabs · ↑↓/jk Select · ←→/hl Vol · m Mute · ↵ Default · g App".to_string(),
                Tab::Wifi | Tab::Bluetooth => "Tab/1-4 Tabs · ↑↓/jk Select · ↵ Toggle · r Scan · g App · Esc Close".to_string(),
                Tab::Vpn => "Tab/1-4 Tabs · ↑↓/jk Select · ↵ Connect/Toggle · r Refresh · g App".to_string(),
            },
            0x6c7487,
        ),
    };
    let fl = make_layout(cr, "Inter, JetBrainsMono Nerd Font 8", &ftxt, Some(inner_w));
    let (fw, fh) = fl.pixel_size();
    cr.move_to(inner_x + (inner_w - fw as f64) * 0.5, fy + (footer_h - fh as f64) * 0.5);
    rgba(cr, fcolor, 1.0);
    pangocairo::functions::show_layout(cr, &fl);

    (panel, hits)
}
