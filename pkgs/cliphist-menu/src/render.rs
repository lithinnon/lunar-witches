//! Cairo + Pango renderer and hit-test geometry for cliphist-menu.

use std::f64::consts::PI;

use cairo::Context;
use pango::{EllipsizeMode, FontDescription, Layout};

use crate::clip::{ClipEntry, EntryKind, ThumbCache};

pub const PANEL_W: f64 = 660.0;
pub const PANEL_PAD_X: f64 = 16.0;
pub const PANEL_PAD_Y: f64 = 14.0;
pub const ROW_H: f64 = 42.0;
pub const LIST_H: f64 = 382.0;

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
}

#[derive(Clone, Debug, Default)]
pub struct RowHit {
    pub idx: usize,
    pub rect: Rect,
    pub pin_btn: Option<Rect>,
    pub del_btn: Option<Rect>,
}

#[derive(Clone, Debug, Default)]
pub struct HitRegions {
    pub panel: Rect,
    pub manage_btn: Rect,
    pub pin_cur_btn: Option<Rect>,
    pub wipe_btn: Option<Rect>,
    pub confirm_cancel: Option<Rect>,
    pub confirm_yes: Option<Rect>,
    pub rows: Vec<RowHit>,
}

#[derive(Clone, Debug, Default)]
pub struct TextInput {
    pub text: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
}

impl TextInput {
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        if a == self.cursor {
            None
        } else if a < self.cursor {
            Some((a, self.cursor))
        } else {
            Some((self.cursor, a))
        }
    }
    pub fn select_all(&mut self) {
        if self.text.is_empty() {
            self.cursor = 0;
            self.anchor = None;
        } else {
            self.anchor = Some(0);
            self.cursor = self.text.len();
        }
    }
    pub fn delete_selection(&mut self) -> bool {
        if let Some((s, e)) = self.selection() {
            self.text.replace_range(s..e, "");
            self.cursor = s;
            self.anchor = None;
            true
        } else {
            false
        }
    }
    pub fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
        self.anchor = None;
    }
    pub fn backspace(&mut self) {
        if self.delete_selection() || self.cursor == 0 {
            return;
        }
        let prev = prev_char(&self.text, self.cursor);
        self.text.replace_range(prev..self.cursor, "");
        self.cursor = prev;
    }
    pub fn delete_forward(&mut self) {
        if self.delete_selection() || self.cursor >= self.text.len() {
            return;
        }
        let next = next_char(&self.text, self.cursor);
        self.text.replace_range(self.cursor..next, "");
    }
    pub fn delete_word_backward(&mut self) {
        if self.delete_selection() || self.cursor == 0 {
            return;
        }
        let mut p = self.cursor;
        while p > 0 {
            let prev = prev_char(&self.text, p);
            if !self.text[prev..p].chars().all(|c| c.is_whitespace()) {
                break;
            }
            p = prev;
        }
        while p > 0 {
            let prev = prev_char(&self.text, p);
            if self.text[prev..p].chars().all(|c| c.is_whitespace()) {
                break;
            }
            p = prev;
        }
        self.text.replace_range(p..self.cursor, "");
        self.cursor = p;
    }
    pub fn move_left(&mut self, shift: bool) {
        if !shift {
            if let Some((s, _)) = self.selection() {
                self.cursor = s;
                self.anchor = None;
                return;
            }
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
        self.cursor = prev_char(&self.text, self.cursor);
    }
    pub fn move_right(&mut self, shift: bool) {
        if !shift {
            if let Some((_, e)) = self.selection() {
                self.cursor = e;
                self.anchor = None;
                return;
            }
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
        self.cursor = next_char(&self.text, self.cursor);
    }
    pub fn move_home(&mut self, shift: bool) {
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        } else if !shift {
            self.anchor = None;
        }
        self.cursor = 0;
    }
    pub fn move_end(&mut self, shift: bool) {
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        } else if !shift {
            self.anchor = None;
        }
        self.cursor = self.text.len();
    }
}

fn prev_char(s: &str, idx: usize) -> usize {
    let mut i = idx.saturating_sub(1);
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char(s: &str, idx: usize) -> usize {
    let mut i = (idx + 1).min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

pub struct RenderState<'a> {
    pub width: f64,
    pub height: f64,
    pub input: &'a TextInput,
    pub search_focused: bool,
    pub managing: bool,
    pub confirming_wipe: bool,
    pub visible: &'a [ClipEntry],
    pub selected: usize,
    pub scroll: usize,
    pub hovered_row: Option<usize>,
    pub hover_pos: Option<(f64, f64)>,
}

pub fn visible_capacity() -> usize {
    (LIST_H / ROW_H).floor().max(1.0) as usize
}

fn rounded_rect(cr: &Context, r: Rect, rad: f64) {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
    cr.new_sub_path();
    cr.arc(r.x + r.w - rad, r.y + rad, rad, -PI / 2.0, 0.0);
    cr.arc(r.x + r.w - rad, r.y + r.h - rad, rad, 0.0, PI / 2.0);
    cr.arc(r.x + rad, r.y + r.h - rad, rad, PI / 2.0, PI);
    cr.arc(r.x + rad, r.y + rad, rad, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

fn rgba(cr: &Context, hex: u32, a: f64) {
    let r = ((hex >> 16) & 0xff) as f64 / 255.0;
    let g = ((hex >> 8) & 0xff) as f64 / 255.0;
    let b = (hex & 0xff) as f64 / 255.0;
    cr.set_source_rgba(r, g, b, a);
}

fn make_layout(cr: &Context, font: &str, text: &str, max_w: Option<f64>) -> Layout {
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

fn draw_button(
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

pub fn render(cr: &Context, st: &RenderState<'_>, thumbs: &mut ThumbCache) -> HitRegions {
    let mut hits = HitRegions::default();

    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.set_operator(cairo::Operator::Over);

    let manage_h = if st.managing { 36.0 } else { 0.0 };
    let confirm_h = if st.confirming_wipe { 38.0 } else { 0.0 };
    let panel_h = PANEL_PAD_Y * 2.0 + 38.0 + manage_h + confirm_h + 10.0 + LIST_H + 10.0 + 18.0;
    let px = ((st.width - PANEL_W) * 0.5).round();
    let py = ((st.height - panel_h) * 0.5).round();
    let panel = Rect { x: px, y: py, w: PANEL_W, h: panel_h };
    hits.panel = panel;

    rounded_rect(cr, panel, 14.0);
    rgba(cr, 0x14161b, 0.95);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(2.0);
    let _ = cr.stroke();

    let inner_x = px + PANEL_PAD_X;
    let inner_w = PANEL_W - PANEL_PAD_X * 2.0;
    let mut y = py + PANEL_PAD_Y;
    let hovered = |r: Rect| st.hover_pos.is_some_and(|(hx, hy)| r.contains(hx, hy));

    // Search row with embedded Manage/Done button
    let search_r = Rect { x: inner_x, y, w: inner_w, h: 38.0 };
    rounded_rect(cr, search_r, 9.0);
    rgba(cr, 0x1e222a, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, if st.search_focused { 0x84fad8 } else { 0x354156 }, if st.search_focused { 0.72 } else { 1.0 });
    cr.set_line_width(1.25);
    let _ = cr.stroke();

    let mbtn_w = if st.managing { 64.0 } else { 76.0 };
    let mbtn_r = Rect {
        x: search_r.x + search_r.w - mbtn_w - 6.0,
        y: search_r.y + 5.0,
        w: mbtn_w,
        h: 28.0,
    };
    hits.manage_btn = mbtn_r;
    draw_button(
        cr,
        mbtn_r,
        if st.managing { "Done" } else { "Manage" },
        "JetBrainsMono Nerd Font Bold 9",
        if st.managing { (0x84fad8, 0.16) } else { (0x262d3a, 1.0) },
        if st.managing || hovered(mbtn_r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
        (0x84fad8, 1.0),
        6.0,
    );

    let text_x = search_r.x + 12.0;
    let text_max_w = mbtn_r.x - text_x - 10.0;
    let _ = cr.save();
    cr.rectangle(text_x, search_r.y + 2.0, text_max_w, search_r.h - 4.0);
    cr.clip();

    if st.input.text.is_empty() {
        let ph = make_layout(cr, "JetBrainsMono Nerd Font 10", "Search clipboard…", None);
        let (_, lh) = ph.pixel_size();
        let ty = search_r.y + (search_r.h - lh as f64) * 0.5;
        cr.move_to(text_x, ty);
        rgba(cr, 0x6c7487, 1.0);
        pangocairo::functions::show_layout(cr, &ph);
        if st.search_focused {
            rgba(cr, 0x84fad8, 0.95);
            cr.rectangle(text_x, ty + 1.0, 2.0, lh as f64 - 2.0);
            let _ = cr.fill();
        }
    } else {
        let layout = make_layout(cr, "JetBrainsMono Nerd Font 10", &st.input.text, None);
        let (_, lh) = layout.pixel_size();
        let ty = search_r.y + (search_r.h - lh as f64) * 0.5;
        let cx = layout.index_to_pos(st.input.cursor as i32).x() as f64 / pango::SCALE as f64;
        let sx_off = if cx > text_max_w - 6.0 { cx - (text_max_w - 6.0) } else { 0.0 };
        if let Some((s, e)) = st.input.selection() {
            let sx = layout.index_to_pos(s as i32).x() as f64 / pango::SCALE as f64;
            let ex = layout.index_to_pos(e as i32).x() as f64 / pango::SCALE as f64;
            rgba(cr, 0x2c3545, 1.0);
            cr.rectangle(text_x + sx - sx_off, ty - 2.0, (ex - sx).max(2.0), lh as f64 + 4.0);
            let _ = cr.fill();
        }
        cr.move_to(text_x - sx_off, ty);
        rgba(cr, 0xe6ebf5, 1.0);
        pangocairo::functions::show_layout(cr, &layout);
        if st.search_focused {
            rgba(cr, 0x84fad8, 0.95);
            cr.rectangle(text_x + cx - sx_off, ty + 1.0, 2.0, lh as f64 - 2.0);
            let _ = cr.fill();
        }
    }
    let _ = cr.restore();
    y += 38.0;

    // Manage toolbar
    if st.managing {
        y += 8.0;
        let pin_r = Rect { x: inner_x, y, w: 146.0, h: 28.0 };
        let wipe_r = Rect { x: inner_x + inner_w - 150.0, y, w: 150.0, h: 28.0 };
        hits.pin_cur_btn = Some(pin_r);
        hits.wipe_btn = Some(wipe_r);

        draw_button(
            cr,
            pin_r,
            "Pin Current [c]",
            "JetBrainsMono Nerd Font 9",
            (0x1e222a, 1.0),
            if hovered(pin_r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
            (0xe6ebf5, 1.0),
            6.0,
        );
        draw_button(
            cr,
            wipe_r,
            "Wipe History [w]",
            "JetBrainsMono Nerd Font Bold 9",
            if hovered(wipe_r) { (0x3b2228, 1.0) } else { (0x2a1d21, 1.0) },
            if hovered(wipe_r) { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
            (0xff6b7a, 1.0),
            6.0,
        );
        y += 28.0;
    }

    // Inline wipe confirm bar
    if st.confirming_wipe {
        y += 8.0;
        let ml = make_layout(cr, "Noto Sans Bold 9.5", "Wipe all cliphist history? (pins stay safe)", None);
        let (_, mh) = ml.pixel_size();
        cr.move_to(inner_x + 4.0, y + (30.0 - mh as f64) * 0.5);
        rgba(cr, 0xff9e64, 1.0);
        pangocairo::functions::show_layout(cr, &ml);

        let yes_r = Rect { x: inner_x + inner_w - 88.0, y: y + 2.0, w: 88.0, h: 26.0 };
        let can_r = Rect { x: yes_r.x - 8.0 - 68.0, y: y + 2.0, w: 68.0, h: 26.0 };
        hits.confirm_yes = Some(yes_r);
        hits.confirm_cancel = Some(can_r);

        draw_button(cr, can_r, "Cancel", "JetBrainsMono Nerd Font 9", (0x1e222a, 1.0), (0x354156, 1.0), (0xe6ebf5, 1.0), 6.0);
        draw_button(cr, yes_r, "Yes, Wipe", "JetBrainsMono Nerd Font Bold 9", (0x2a1d21, 1.0), (0xff6b7a, 1.0), (0xff6b7a, 1.0), 6.0);
        y += 30.0;
    }

    y += 10.0;

    // List rows
    let cap = visible_capacity();
    let end = (st.scroll + cap).min(st.visible.len());
    for (slot, idx) in (st.scroll..end).enumerate() {
        let entry = &st.visible[idx];
        let ry = y + slot as f64 * ROW_H;
        let rr = Rect { x: inner_x, y: ry + 1.0, w: inner_w, h: ROW_H - 2.0 };
        let mut rhit = RowHit { idx, rect: rr, pin_btn: None, del_btn: None };

        if idx == st.selected {
            rounded_rect(cr, rr, 8.0);
            rgba(cr, 0x262d3a, 1.0);
            let _ = cr.fill_preserve();
            if !st.search_focused {
                rgba(cr, 0x84fad8, 0.55);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
            } else {
                cr.new_path();
            }
        } else if st.hovered_row == Some(idx) {
            rounded_rect(cr, rr, 8.0);
            rgba(cr, 0x1e222a, 0.7);
            let _ = cr.fill();
        }

        let mut left_x = rr.x + 10.0;

        if entry.kind == EntryKind::Pin {
            let badge = Rect { x: left_x, y: rr.y + (rr.h - 20.0) * 0.5, w: 36.0, h: 20.0 };
            draw_button(cr, badge, "PIN", "JetBrainsMono Nerd Font Bold 8", (0x84fad8, 0.14), (0x84fad8, 0.7), (0x84fad8, 1.0), 5.0);
            left_x += 44.0;
        }

        if entry.is_image {
            if let Some(surf) = thumbs.get(entry, 56, 32) {
                let tw = surf.width() as f64;
                let th = surf.height() as f64;
                let _ = cr.set_source_surface(surf, left_x, rr.y + (rr.h - th) * 0.5);
                let _ = cr.paint();
                left_x += tw + 10.0;
            }
        }

        let mut right_limit = rr.x + rr.w - 10.0;
        if st.managing {
            if entry.kind == EntryKind::Pin {
                let unpin_r = Rect { x: right_limit - 66.0, y: rr.y + (rr.h - 24.0) * 0.5, w: 66.0, h: 24.0 };
                draw_button(
                    cr,
                    unpin_r,
                    "Unpin",
                    "JetBrainsMono Nerd Font Bold 8.5",
                    (0x2a1d21, 1.0),
                    if hovered(unpin_r) { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
                    (0xff6b7a, 1.0),
                    5.0,
                );
                rhit.pin_btn = Some(unpin_r);
                right_limit = unpin_r.x - 10.0;
            } else {
                let del_r = Rect { x: right_limit - 64.0, y: rr.y + (rr.h - 24.0) * 0.5, w: 64.0, h: 24.0 };
                let pin_r = Rect { x: del_r.x - 6.0 - 48.0, y: rr.y + (rr.h - 24.0) * 0.5, w: 48.0, h: 24.0 };
                draw_button(
                    cr,
                    pin_r,
                    "Pin",
                    "JetBrainsMono Nerd Font Bold 8.5",
                    (0x1e222a, 1.0),
                    if hovered(pin_r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
                    (0x84fad8, 1.0),
                    5.0,
                );
                draw_button(
                    cr,
                    del_r,
                    "Delete",
                    "JetBrainsMono Nerd Font Bold 8.5",
                    (0x2a1d21, 1.0),
                    if hovered(del_r) { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
                    (0xff6b7a, 1.0),
                    5.0,
                );
                rhit.pin_btn = Some(pin_r);
                rhit.del_btn = Some(del_r);
                right_limit = pin_r.x - 10.0;
            }
        }

        let max_tw = (right_limit - left_x).max(60.0);
        let ll = make_layout(cr, "JetBrainsMono Nerd Font 9.5", &entry.preview, Some(max_tw));
        let (_, lh) = ll.pixel_size();
        cr.move_to(left_x, rr.y + (rr.h - lh as f64) * 0.5);
        rgba(cr, 0xe6ebf5, 1.0);
        pangocairo::functions::show_layout(cr, &ll);

        hits.rows.push(rhit);
    }

    y += LIST_H + 10.0;

    let hint_txt = if st.confirming_wipe {
        "Enter / y Confirm Wipe  ·  Esc / n Cancel"
    } else if st.managing {
        "p Pin/Unpin  ·  d/Del Delete  ·  c Pin Current  ·  w Wipe  ·  / Search  ·  Tab Done"
    } else {
        "↑/↓ / Ctrl+J/K Select  ·  Ctrl+F/B Page  ·  Enter Copy  ·  Tab Manage  ·  Esc Close"
    };
    let hl = make_layout(cr, "JetBrainsMono Nerd Font 8", hint_txt, Some(inner_w));
    let (hw, _) = hl.pixel_size();
    cr.move_to(inner_x + (inner_w - hw as f64) * 0.5, y);
    rgba(cr, 0x8b93a7, 1.0);
    pangocairo::functions::show_layout(cr, &hl);

    hits
}
