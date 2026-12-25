//! Cairo + Pango renderer for bottom-left volume/mic/brightness OSD cards.
//!
//! Multiple active OSD channels stack vertically bottom-up without overlap,
//! matching the Lunar Dark palette (`#14161b` / `#1e222a` / `#84fad8` / `#f9e2af` / `#ff6b7a`).

use cairo::{Context, Format, ImageSurface};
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

/// Fast 3-pass separable box blur on an `A8` alpha buffer (converges to Gaussian blur),
/// followed by a gentle alpha lift so thin font strokes cast a clearly visible soft shadow.
fn blur_a8_shadow(buf: &mut [u8], w: usize, h: usize, stride: usize, radius: usize) {
    if w == 0 || h == 0 || radius == 0 {
        return;
    }
    let mut tmp = vec![0u8; w * h];
    let d = (2 * radius + 1) as u32;
    let half = d / 2;

    for _ in 0..3 {
        // Horizontal pass: buf (stride) -> tmp (packed w)
        for y in 0..h {
            let row_in = y * stride;
            let row_out = y * w;
            let mut acc: u32 = 0;
            for k in 0..=radius.min(w - 1) {
                acc += buf[row_in + k] as u32;
            }
            for x in 0..w {
                tmp[row_out + x] = ((acc + half) / d) as u8;
                if x >= radius {
                    acc -= buf[row_in + x - radius] as u32;
                }
                let add_x = x + 1 + radius;
                if add_x < w {
                    acc += buf[row_in + add_x] as u32;
                }
            }
        }

        // Vertical pass: tmp (packed w) -> buf (stride)
        for x in 0..w {
            let mut acc: u32 = 0;
            for k in 0..=radius.min(h - 1) {
                acc += tmp[k * w + x] as u32;
            }
            for y in 0..h {
                buf[y * stride + x] = ((acc + half) / d) as u8;
                if y >= radius {
                    acc -= tmp[(y - radius) * w + x] as u32;
                }
                let add_y = y + 1 + radius;
                if add_y < h {
                    acc += tmp[add_y * w + x] as u32;
                }
            }
        }
    }

    // Lift blurred alpha (1.8x, clamped) so thin 8pt text strokes keep a rich, readable shadow core.
    for y in 0..h {
        let row = y * stride;
        for px in &mut buf[row..row + w] {
            *px = ((*px as u32 * 18) / 10).min(255) as u8;
        }
    }
}

/// Renders the card's foreground components (icon, label, value, progress bar) into an `A8` mask
/// at 2x resolution and blurs it to produce a true soft Gaussian drop shadow.
fn build_component_shadow(
    ev: &OsdEvent,
    icon_x: f64,
    icon_box_w: f64,
    content_x: f64,
    content_w: f64,
    header_bottom: f64,
    track: Rect,
    bar_rad: f64,
) -> Option<ImageSurface> {
    const MASK_SCALE: i32 = 2;
    let buf_w = CARD_W as i32 * MASK_SCALE;
    let buf_h = CARD_H as i32 * MASK_SCALE;
    let mut surf = ImageSurface::create(Format::A8, buf_w, buf_h).ok()?;
    surf.set_device_scale(MASK_SCALE as f64, MASK_SCALE as f64);

    {
        let mcr = Context::new(&surf).ok()?;
        let h = CARD_H as f64;
        mcr.set_source_rgba(0.0, 0.0, 0.0, 1.0);

        let glyph = make_layout(&mcr, "JetBrainsMono Nerd Font 19", glyph_for(ev), None);
        let (gw, gh) = glyph.pixel_size();
        mcr.move_to(
            icon_x + (icon_box_w - gw as f64) * 0.5 - 2.0,
            (h - gh as f64) * 0.5,
        );
        pangocairo::functions::show_layout(&mcr, &glyph);

        let lbl = make_layout(&mcr, "Inter Bold 8", title_for(ev.kind), None);
        let (_, lh) = lbl.pixel_size();
        mcr.move_to(content_x, header_bottom - lh as f64 - 1.0);
        pangocairo::functions::show_layout(&mcr, &lbl);

        let val_str = value_text(ev);
        let val = make_layout(&mcr, "Inter Bold 10.5", &val_str, None);
        let (vw, vh) = val.pixel_size();
        mcr.move_to(content_x + content_w - vw as f64, header_bottom - vh as f64);
        pangocairo::functions::show_layout(&mcr, &val);

        rounded_rect(&mcr, track, bar_rad);
        let _ = mcr.fill();
    }

    surf.flush();
    let stride = surf.stride() as usize;
    if let Ok(mut data) = surf.data() {
        // Radius 6 at 2x = 3.0 logical px per box pass (~4.5 logical px smooth Gaussian feather).
        blur_a8_shadow(&mut data, buf_w as usize, buf_h as usize, stride, 6);
    }
    surf.mark_dirty();
    Some(surf)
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

    // Shared card-local component geometry
    let icon_box_w = 40.0;
    let icon_x = 12.0;
    let content_x = 54.0;
    let content_w = w - 54.0 - 15.0;
    let header_bottom_local = 31.0;
    let bar_h = 8.0;
    let bar_y_local = 39.0;
    let track_local = Rect {
        x: content_x,
        y: bar_y_local,
        w: content_w,
        h: bar_h,
    };
    let bar_rad = bar_h * 0.5;

    // Soft Gaussian drop shadow for icon, text, and bar, clipped cleanly inside the card
    if let Some(shadow) = build_component_shadow(
        ev,
        icon_x,
        icon_box_w,
        content_x,
        content_w,
        header_bottom_local,
        track_local,
        bar_rad,
    ) {
        let _ = cr.save();
        rounded_rect(cr, card, 12.0);
        cr.clip();
        rgba(cr, 0x000000, 0.92);
        let _ = cr.mask_surface(&shadow, 1.0, y + 2.0);
        let _ = cr.restore();
    }

    // Left icon well
    let glyph = make_layout(cr, "JetBrainsMono Nerd Font 19", glyph_for(ev), None);
    let (gw, gh) = glyph.pixel_size();
    cr.move_to(
        icon_x + (icon_box_w - gw as f64) * 0.5 - 2.0,
        y + (h - gh as f64) * 0.5,
    );
    rgba(cr, accent, 1.0);
    pangocairo::functions::show_layout(cr, &glyph);

    // Right column: header row (label + value) & progress bar
    let lbl = make_layout(cr, "Inter Bold 8", title_for(ev.kind), None);
    let (_, lh) = lbl.pixel_size();

    let val_str = value_text(ev);
    let val = make_layout(cr, "Inter Bold 10.5", &val_str, None);
    let (vw, vh) = val.pixel_size();

    let header_bottom = y + header_bottom_local;
    cr.move_to(content_x, header_bottom - lh as f64 - 1.0);
    rgba(cr, 0xc5cede, 1.0);
    pangocairo::functions::show_layout(cr, &lbl);

    cr.move_to(content_x + content_w - vw as f64, header_bottom - vh as f64);
    rgba(cr, if ev.muted { 0xff6b7a } else { 0xe6ebf5 }, 1.0);
    pangocairo::functions::show_layout(cr, &val);

    // Progress bar track
    let track = Rect {
        x: track_local.x,
        y: y + track_local.y,
        w: track_local.w,
        h: track_local.h,
    };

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_visible_gaussian_component_shadow() {
        let mut surf = ImageSurface::create(Format::ARgb32, CARD_W as i32, CARD_H as i32)
            .expect("create surface");
        {
            let cr = Context::new(&surf).expect("create context");
            let ev = OsdEvent {
                kind: OsdKind::Audio,
                pct: 60,
                muted: false,
            };
            render(&cr, &[ev]);
        }
        surf.flush();
        let stride = surf.stride() as usize;
        let data = surf.data().expect("surface data");

        // Unshadowed translucent card background near top-center (x=120, y=5): ~50% alpha (~128)
        let bg_a = data[5 * stride + 120 * 4 + 3];
        // Directly underneath the progress bar (bar occupies y=39..47; shadow offset +2px -> y=49)
        let shadow_a = data[49 * stride + 120 * 4 + 3];

        assert!(
            (115..=140).contains(&bg_a),
            "expected ~50% card bg alpha, got {bg_a}"
        );
        assert!(
            shadow_a > bg_a + 60,
            "expected strong visible shadow below bar (bg_a={bg_a}, shadow_a={shadow_a})"
        );
    }
}
