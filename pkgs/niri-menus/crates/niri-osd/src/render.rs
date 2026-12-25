//! Cairo + Pango renderer for bottom-left volume/mic/brightness OSD cards.
//!
//! Multiple active OSD channels stack vertically bottom-up without overlap,
//! matching the Lunar Dark palette (`#14161b` / `#1e222a` / `#84fad8` / `#f9e2af` / `#ff6b7a`).

use cairo::Context;
use menu_core::draw::{make_layout, rgba, rounded_rect, Rect};
use serde::{Deserialize, Serialize};

pub const CARD_W: u32 = 232;
pub const CARD_H: u32 = 62;
pub const CARD_GAP: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OsdKind {
    Audio,
    Mic,
    Brightness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsdEvent {
    pub kind: OsdKind,
    /// Integer percentage (0..=150 for audio if externally boosted, 0..=100 normally).
    pub pct: u32,
    pub muted: bool,
}

/// Computes the exact logical `(width, height)` for `count` vertically stacked cards.
pub fn surface_size(count: usize) -> (u32, u32) {
    let n = count.max(1) as u32;
    let h = n * CARD_H + (n - 1) * CARD_GAP;
    (CARD_W, h)
}

/// Computes the logical top `y` coordinate for slot `index` in a bottom-up stack of `count` cards.
///
/// Slot `0` (oldest active channel) stays pinned at the bottom of the surface so newer channels
/// stack cleanly upward above it without shifting existing cards on a bottom-anchored layer.
pub fn card_y(index: usize, count: usize) -> f64 {
    let from_bottom = count.saturating_sub(1).saturating_sub(index) as u32;
    (from_bottom * (CARD_H + CARD_GAP)) as f64
}

fn glyph_for(ev: &OsdEvent) -> &'static str {
    match ev.kind {
        OsdKind::Audio => {
            if ev.muted || ev.pct == 0 {
                "󰖁"
            } else if ev.pct <= 33 {
                "󰕿"
            } else if ev.pct <= 66 {
                "󰖀"
            } else {
                "󰕾"
            }
        }
        OsdKind::Mic => {
            if ev.muted {
                "󰍭"
            } else {
                "󰍬"
            }
        }
        OsdKind::Brightness => {
            if ev.pct <= 33 {
                "󰃞"
            } else if ev.pct <= 66 {
                "󰃟"
            } else {
                "󰃠"
            }
        }
    }
}

fn title_for(kind: OsdKind) -> &'static str {
    match kind {
        OsdKind::Audio => "VOLUME",
        OsdKind::Mic => "MIC",
        OsdKind::Brightness => "BRIGHTNESS",
    }
}

fn accent_for(ev: &OsdEvent) -> u32 {
    if ev.muted {
        0xff6b7a
    } else {
        match ev.kind {
            OsdKind::Audio | OsdKind::Mic => 0x84fad8,
            OsdKind::Brightness => 0xf9e2af,
        }
    }
}

fn value_text(ev: &OsdEvent) -> String {
    match ev.kind {
        OsdKind::Audio => {
            if ev.muted {
                "MUTED".into()
            } else {
                format!("{}%", ev.pct)
            }
        }
        OsdKind::Mic => {
            if ev.muted {
                "MUTED".into()
            } else {
                format!("{}%", ev.pct)
            }
        }
        OsdKind::Brightness => format!("{}%", ev.pct),
    }
}

fn draw_card(cr: &Context, y: f64, ev: &OsdEvent) {
    let w = CARD_W as f64;
    let h = CARD_H as f64;
    // Inset by 1px so the 2px stroke sits cleanly inside the surface without clipping.
    let card = Rect {
        x: 1.0,
        y: y + 1.0,
        w: w - 2.0,
        h: h - 2.0,
    };
    let accent = accent_for(ev);

    // Card background (translucent) + crisp border; foreground elements stay fully opaque
    rounded_rect(cr, card, 12.0);
    rgba(cr, 0x14161b, 0.50);
    let _ = cr.fill_preserve();
    rgba(cr, accent, if ev.muted { 0.85 } else { 0.78 });
    cr.set_line_width(2.0);
    let _ = cr.stroke();

    // Left icon well
    let icon_box_w = 40.0;
    let icon_x = 12.0;
    let glyph = make_layout(cr, "JetBrainsMono Nerd Font 19", glyph_for(ev), None);
    let (gw, gh) = glyph.pixel_size();
    cr.move_to(
        icon_x + (icon_box_w - gw as f64) * 0.5 - 2.0,
        y + (h - gh as f64) * 0.5,
    );
    rgba(cr, accent, 1.0);
    pangocairo::functions::show_layout(cr, &glyph);

    // Right column: header row (label + value) & progress bar
    let content_x = 54.0;
    let content_w = w - 54.0 - 15.0;

    let lbl = make_layout(cr, "Inter Bold 8", title_for(ev.kind), None);
    let (_, lh) = lbl.pixel_size();

    let val_str = value_text(ev);
    let val = make_layout(cr, "Inter Bold 10.5", &val_str, None);
    let (vw, vh) = val.pixel_size();

    let header_bottom = y + 31.0;
    cr.move_to(content_x, header_bottom - lh as f64 - 1.0);
    rgba(cr, 0xc5cede, 1.0);
    pangocairo::functions::show_layout(cr, &lbl);

    cr.move_to(content_x + content_w - vw as f64, header_bottom - vh as f64);
    rgba(cr, if ev.muted { 0xff6b7a } else { 0xe6ebf5 }, 1.0);
    pangocairo::functions::show_layout(cr, &val);

    // Progress bar track
    let bar_h = 8.0;
    let bar_y = y + 39.0;
    let track = Rect {
        x: content_x,
        y: bar_y,
        w: content_w,
        h: bar_h,
    };
    let bar_rad = bar_h * 0.5;

    rounded_rect(cr, track, bar_rad);
    rgba(cr, 0x1e222a, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, 0x2c3545, 1.0);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    // Clipped progress bar fill so even 1%-5% keeps clean rounded track ends
    let frac = (ev.pct.min(100) as f64) / 100.0;
    if frac > 0.0 {
        let _ = cr.save();
        rounded_rect(cr, track, bar_rad);
        cr.clip();

        let fill_w = (track.w * frac).max(3.0);
        let fill_rect = Rect {
            x: track.x,
            y: track.y,
            w: fill_w,
            h: track.h,
        };
        rounded_rect(cr, fill_rect, bar_rad);
        rgba(cr, accent, if ev.muted { 0.45 } else { 1.0 });
        let _ = cr.fill();
        let _ = cr.restore();
    }
}

pub fn render(cr: &Context, items: &[OsdEvent]) -> (Rect, ()) {
    let count = items.len();
    let (total_w, total_h) = surface_size(count);
    for (idx, ev) in items.iter().enumerate() {
        draw_card(cr, card_y(idx, count), ev);
    }
    (
        Rect {
            x: 0.0,
            y: 0.0,
            w: total_w as f64,
            h: total_h as f64,
        },
        (),
    )
}
