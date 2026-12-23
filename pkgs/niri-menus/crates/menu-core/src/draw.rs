//! Shared Cairo + Pango drawing primitives and zero-copy direct-to-SHM frame helper.

use std::f64::consts::PI;

use cairo::{Context, Format, ImageSurface};
use pango::{EllipsizeMode, FontDescription, Layout};
use smithay_client_toolkit::shm::slot::SlotPool;
use wayland_client::protocol::{wl_shm, wl_surface};

use crate::input::TextInput;

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn union(&self, other: Rect) -> Rect {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.w).max(other.x + other.w);
        let y1 = (self.y + self.h).max(other.y + other.h);
        Rect {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    pub fn expand(&self, pad: f64) -> Rect {
        Rect {
            x: (self.x - pad).max(0.0),
            y: (self.y - pad).max(0.0),
            w: self.w + pad * 2.0,
            h: self.h + pad * 2.0,
        }
    }
}

pub fn rounded_rect(cr: &Context, r: Rect, rad: f64) {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
    cr.new_sub_path();
    cr.arc(r.x + r.w - rad, r.y + rad, rad, -PI / 2.0, 0.0);
    cr.arc(r.x + r.w - rad, r.y + r.h - rad, rad, 0.0, PI / 2.0);
    cr.arc(r.x + rad, r.y + r.h - rad, rad, PI / 2.0, PI);
    cr.arc(r.x + rad, r.y + rad, rad, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

pub fn rgba(cr: &Context, hex: u32, a: f64) {
    let r = ((hex >> 16) & 0xff) as f64 / 255.0;
    let g = ((hex >> 8) & 0xff) as f64 / 255.0;
    let b = (hex & 0xff) as f64 / 255.0;
    cr.set_source_rgba(r, g, b, a);
}

pub fn make_layout(cr: &Context, font: &str, text: &str, max_w: Option<f64>) -> Layout {
    let layout = pangocairo::functions::create_layout(cr);
    let desc = FontDescription::from_string(font);
    layout.set_font_description(Some(&desc));
    layout.set_text(text);
    if let Some(w) = max_w {
        layout.set_width((w * pango::SCALE as f64) as i32);
        layout.set_ellipsize(EllipsizeMode::End);
    }
    layout
}

pub fn draw_button(
    cr: &Context,
    r: Rect,
    label: &str,
    font: &str,
    bg: (u32, f64),
    border: (u32, f64),
    fg: (u32, f64),
    rad: f64,
) {
    rounded_rect(cr, r, rad);
    rgba(cr, bg.0, bg.1);
    let _ = cr.fill_preserve();
    rgba(cr, border.0, border.1);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    let layout = make_layout(cr, font, label, None);
    let (tw, th) = layout.pixel_size();
    cr.move_to(r.x + (r.w - tw as f64) * 0.5, r.y + (r.h - th as f64) * 0.5);
    rgba(cr, fg.0, fg.1);
    pangocairo::functions::show_layout(cr, &layout);
}

pub fn draw_search_text(
    cr: &Context,
    text_x: f64,
    box_y: f64,
    box_h: f64,
    max_w: f64,
    input: &TextInput,
    placeholder: &str,
    focused: bool,
) {
    let _ = cr.save();
    cr.rectangle(text_x, box_y + 2.0, max_w, box_h - 4.0);
    cr.clip();

    if input.text.is_empty() {
        let ph = make_layout(cr, "Inter, Noto Sans, JetBrainsMono Nerd Font 10.5", placeholder, None);
        let (_, lh) = ph.pixel_size();
        let ty = box_y + (box_h - lh as f64) * 0.5;
        cr.move_to(text_x, ty);
        rgba(cr, 0x6c7487, 1.0);
        pangocairo::functions::show_layout(cr, &ph);
        if focused {
            rgba(cr, 0x84fad8, 0.95);
            cr.rectangle(text_x, ty + 1.0, 2.0, lh as f64 - 2.0);
            let _ = cr.fill();
        }
    } else {
        let layout = make_layout(cr, "Inter, Noto Sans, JetBrainsMono Nerd Font 10.5", &input.text, None);
        let (_, lh) = layout.pixel_size();
        let ty = box_y + (box_h - lh as f64) * 0.5;
        let cx = layout.index_to_pos(input.cursor as i32).x() as f64 / pango::SCALE as f64;
        let sx_off = if cx > max_w - 6.0 {
            cx - (max_w - 6.0)
        } else {
            0.0
        };
        if let Some((s, e)) = input.selection() {
            let sx = layout.index_to_pos(s as i32).x() as f64 / pango::SCALE as f64;
            let ex = layout.index_to_pos(e as i32).x() as f64 / pango::SCALE as f64;
            rgba(cr, 0x2c3545, 1.0);
            cr.rectangle(
                text_x + sx - sx_off,
                ty - 2.0,
                (ex - sx).max(2.0),
                lh as f64 + 4.0,
            );
            let _ = cr.fill();
        }
        cr.move_to(text_x - sx_off, ty);
        rgba(cr, 0xe6ebf5, 1.0);
        pangocairo::functions::show_layout(cr, &layout);
        if focused {
            rgba(cr, 0x84fad8, 0.95);
            cr.rectangle(text_x + cx - sx_off, ty + 1.0, 2.0, lh as f64 - 2.0);
            let _ = cr.fill();
        }
    }
    let _ = cr.restore();
}

/// Renders directly into the Wayland SHM `SlotPool` buffer with zero heap allocation and
/// zero full-screen `memcpy`, clearing only the bounded panel dirty region.
pub fn present_shm<T>(
    pool: &mut SlotPool,
    wl_surf: &wl_surface::WlSurface,
    width: u32,
    height: u32,
    scale: i32,
    dirty_bounds: &mut Option<Rect>,
    draw_fn: impl FnOnce(&Context) -> (Rect, T),
) -> Option<T> {
    if width == 0 || height == 0 {
        return None;
    }
    let scale = scale.max(1);
    let buf_w = width as i32 * scale;
    let buf_h = height as i32 * scale;
    let stride = buf_w * 4;
    let expected_len = (stride as usize).checked_mul(buf_h as usize)?;

    let (buffer, canvas) = pool
        .create_buffer(buf_w, buf_h, stride, wl_shm::Format::Argb8888)
        .ok()?;
    if canvas.len() < expected_len {
        return None;
    }

    // SAFETY: `canvas` is a valid mutable slice of at least `stride * buf_h` bytes,
    // exclusively borrowed for the duration of this block; `surf` is flushed and dropped
    // before `canvas` is released or `buffer` is attached to the Wayland surface.
    let (panel_rect, result) = unsafe {
        let surf = ImageSurface::create_for_data_unsafe(
            canvas.as_mut_ptr(),
            Format::ARgb32,
            buf_w,
            buf_h,
            stride,
        )
        .ok()?;
        let cr = Context::new(&surf).ok()?;
        cr.scale(scale as f64, scale as f64);

        // Clear only the panel's bounding box (or full surface if none recorded yet).
        // Fresh memfd pages from SlotPool are already zeroed; clearing the cumulative
        // panel bounds prevents ghosting across double-buffered slots when height changes.
        cr.set_operator(cairo::Operator::Clear);
        if let Some(prev) = *dirty_bounds {
            cr.rectangle(prev.x, prev.y, prev.w, prev.h);
            let _ = cr.fill();
        } else {
            let _ = cr.paint();
        }
        cr.set_operator(cairo::Operator::Over);

        let out = draw_fn(&cr);
        drop(cr);
        surf.flush();
        drop(surf);
        out
    };

    let padded = panel_rect.expand(6.0);
    let damage = match *dirty_bounds {
        Some(prev) => prev.union(padded),
        None => padded,
    };
    *dirty_bounds = Some(damage);

    wl_surf.set_buffer_scale(scale);
    wl_surf.damage_buffer(
        (damage.x.floor() as i32 * scale).clamp(0, buf_w),
        (damage.y.floor() as i32 * scale).clamp(0, buf_h),
        ((damage.w.ceil() as i32 + 2) * scale).clamp(0, buf_w),
        ((damage.h.ceil() as i32 + 2) * scale).clamp(0, buf_h),
    );
    let _ = buffer.attach_to(wl_surf);
    wl_surf.commit();
    Some(result)
}
