//! Cairo + Pango renderer for symbols-menu with borderless 2-row flex-packed recent chips.

use std::f64::consts::PI;

use cairo::Context;
use pango::{EllipsizeMode, FontDescription, Layout};

use crate::data::{SymbolEntry, TABS};

pub const PANEL_W: f64 = 640.0;
pub const PANEL_PAD_X: f64 = 16.0;
pub const PANEL_PAD_Y: f64 = 14.0;
pub const ROW_H: f64 = 36.0;
pub const LIST_H: f64 = 364.0;
pub const RECENT_ROW_H: f64 = 32.0;
pub const RECENT_GAP: f64 = 4.0;
pub const MAX_RECENT_ROWS: usize = 2;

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
pub struct HitRegions {
    pub panel: Rect,
    pub tabs: Vec<(usize, Rect)>,
    pub recent_chips: Vec<(usize, Rect)>,
    pub recent_rows: Vec<Vec<usize>>,
    pub rows: Vec<(usize, Rect)>,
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

pub fn visible_capacity() -> usize {
    (LIST_H / ROW_H).floor().max(1.0) as usize
}

pub struct RenderState<'a> {
    pub width: f64,
    pub height: f64,
    pub tab_idx: usize,
    pub input: &'a TextInput,
    pub recent_candidates: &'a [SymbolEntry],
    pub recent_idx: Option<usize>,
    pub visible: &'a [SymbolEntry],
    pub total: usize,
    pub selected: usize,
    pub scroll: usize,
    pub hovered_row: Option<usize>,
    pub hover_pos: Option<(f64, f64)>,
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

fn chip_font(entry: &SymbolEntry) -> &'static str {
    if entry.is_latex {
        "JetBrainsMono Nerd Font 9"
    } else if entry.is_kaomoji || entry.glyph.chars().count() > 2 {
        "JetBrainsMono Nerd Font 10"
    } else {
        "Noto Color Emoji, JetBrainsMono Nerd Font 13.5"
    }
}

/// Flex-packs recent items into at most `MAX_RECENT_ROWS` rows using exact Pango widths.
fn layout_recent(
    cr: &Context,
    candidates: &[SymbolEntry],
    max_w: f64,
) -> (Vec<Vec<(usize, f64)>>, usize) {
    if candidates.is_empty() {
        return (Vec::new(), 0);
    }
    let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new()];
    let mut row_w = 0.0;
    let mut count = 0;

    for (i, item) in candidates.iter().enumerate() {
        let layout = make_layout(cr, chip_font(item), &item.glyph, Some(180.0));
        let (tw, _) = layout.pixel_size();
        let pad_x = if item.is_kaomoji || item.is_latex { 16.0 } else { 14.0 };
        let item_w = (tw as f64 + pad_x).max(30.0);

        if row_w > 0.0 && row_w + RECENT_GAP + item_w > max_w {
            if rows.len() >= MAX_RECENT_ROWS {
                break;
            }
            rows.push(Vec::new());
            row_w = item_w;
        } else {
            row_w = if row_w == 0.0 {
                item_w
            } else {
                row_w + RECENT_GAP + item_w
            };
        }
        rows.last_mut().unwrap().push((i, item_w));
        count += 1;
    }

    if rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    (rows, count)
}

pub fn render(cr: &Context, st: &RenderState<'_>) -> HitRegions {
    let mut hits = HitRegions::default();

    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.set_operator(cairo::Operator::Over);

    let inner_w = PANEL_W - PANEL_PAD_X * 2.0;
    let (recent_layout, recent_count) = layout_recent(cr, st.recent_candidates, inner_w);
    let recent_block_h = if recent_count > 0 {
        recent_layout.len() as f64 * RECENT_ROW_H
            + (recent_layout.len().saturating_sub(1)) as f64 * 4.0
            + 12.0 // separator + spacing
    } else {
        0.0
    };

    let panel_h =
        PANEL_PAD_Y * 2.0 + 28.0 + 10.0 + 38.0 + 10.0 + recent_block_h + LIST_H + 10.0 + 18.0;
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
    let mut y = py + PANEL_PAD_Y;
    let hovered = |r: Rect| st.hover_pos.is_some_and(|(hx, hy)| r.contains(hx, hy));

    // Category tabs
    let mut tx = inner_x;
    for (i, (name, _)) in TABS.iter().enumerate() {
        let lbl = format!("{} {name}", i + 1);
        let tl = make_layout(cr, "JetBrainsMono Nerd Font Bold 8.5", &lbl, None);
        let (tw, _) = tl.pixel_size();
        let rect = Rect { x: tx, y, w: tw as f64 + 20.0, h: 28.0 };
        let active = i == st.tab_idx;
        let (bg, border, fg) = if active {
            ((0x84fad8, 0.14), (0x84fad8, 1.0), (0x84fad8, 1.0))
        } else if hovered(rect) {
            ((0x1e222a, 1.0), (0x84fad8, 0.45), (0xe6ebf5, 1.0))
        } else {
            ((0x1e222a, 1.0), (0x2c3545, 1.0), (0x8b93a7, 1.0))
        };
        draw_button(cr, rect, &lbl, "JetBrainsMono Nerd Font Bold 8.5", bg, border, fg, 7.0);
        hits.tabs.push((i, rect));
        tx += rect.w + 6.0;
    }

    y += 28.0 + 10.0;

    // Search bar
    let search_r = Rect { x: inner_x, y, w: inner_w, h: 38.0 };
    rounded_rect(cr, search_r, 9.0);
    rgba(cr, 0x1e222a, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(1.25);
    let _ = cr.stroke();

    let text_x = search_r.x + 12.0;
    let text_max_w = search_r.w - 24.0;
    let _ = cr.save();
    cr.rectangle(text_x, search_r.y + 2.0, text_max_w, search_r.h - 4.0);
    cr.clip();

    if st.input.text.is_empty() {
        let ph = make_layout(
            cr,
            "JetBrainsMono Nerd Font 10",
            "Search all symbols, emojis, kaomoji, Nerd Font, math, LaTeX…",
            None,
        );
        let (_, lh) = ph.pixel_size();
        let ty = search_r.y + (search_r.h - lh as f64) * 0.5;
        cr.move_to(text_x, ty);
        rgba(cr, 0x6c7487, 1.0);
        pangocairo::functions::show_layout(cr, &ph);
        rgba(cr, 0x84fad8, 0.95);
        cr.rectangle(text_x, ty + 1.0, 2.0, lh as f64 - 2.0);
        let _ = cr.fill();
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
        rgba(cr, 0x84fad8, 0.95);
        cr.rectangle(text_x + cx - sx_off, ty + 1.0, 2.0, lh as f64 - 2.0);
        let _ = cr.fill();
    }
    let _ = cr.restore();
    y += 38.0 + 10.0;

    // Borderless flex-packed recent chips (max 2 rows)
    if recent_count > 0 {
        for row_items in &recent_layout {
            let mut cx = inner_x;
            let mut row_idxs = Vec::new();
            for &(idx, w) in row_items {
                let item = &st.recent_candidates[idx];
                let cr_rect = Rect { x: cx, y, w, h: RECENT_ROW_H };
                let is_sel = st.recent_idx == Some(idx);
                let is_hov = hovered(cr_rect);
                if is_sel {
                    rounded_rect(cr, cr_rect, 7.0);
                    rgba(cr, 0x262d3a, 1.0);
                    let _ = cr.fill_preserve();
                    rgba(cr, 0x84fad8, 1.0);
                    cr.set_line_width(1.0);
                    let _ = cr.stroke();
                } else if is_hov {
                    rounded_rect(cr, cr_rect, 7.0);
                    rgba(cr, 0xffffff, 0.07);
                    let _ = cr.fill_preserve();
                    rgba(cr, 0x84fad8, 0.45);
                    cr.set_line_width(1.0);
                    let _ = cr.stroke();
                }

                let gl = make_layout(cr, chip_font(item), &item.glyph, Some(w - 6.0));
                let (gw, gh) = gl.pixel_size();
                cr.move_to(
                    cr_rect.x + (cr_rect.w - gw as f64) * 0.5,
                    cr_rect.y + (cr_rect.h - gh as f64) * 0.5,
                );
                if item.is_latex {
                    rgba(cr, 0x84fad8, 1.0);
                } else {
                    rgba(cr, 0xe6ebf5, 1.0);
                }
                pangocairo::functions::show_layout(cr, &gl);

                hits.recent_chips.push((idx, cr_rect));
                row_idxs.push(idx);
                cx += w + RECENT_GAP;
            }
            hits.recent_rows.push(row_idxs);
            y += RECENT_ROW_H + 4.0;
        }
        // Subtle separator line
        y += 2.0;
        rgba(cr, 0x84fad8, 0.25);
        cr.rectangle(inner_x, y, inner_w, 1.0);
        let _ = cr.fill();
        y += 6.0;
    }

    // Main symbol list
    let cap = visible_capacity();
    let end = (st.scroll + cap).min(st.visible.len());
    for (slot, idx) in (st.scroll..end).enumerate() {
        let item = &st.visible[idx];
        let ry = y + slot as f64 * ROW_H;
        let rr = Rect { x: inner_x, y: ry + 1.0, w: inner_w, h: ROW_H - 2.0 };
        hits.rows.push((idx, rr));

        let is_sel = st.recent_idx.is_none() && idx == st.selected;
        if is_sel {
            rounded_rect(cr, rr, 8.0);
            rgba(cr, 0x262d3a, 1.0);
            let _ = cr.fill();
        } else if st.hovered_row == Some(idx) {
            rounded_rect(cr, rr, 8.0);
            rgba(cr, 0x1e222a, 0.7);
            let _ = cr.fill();
        }

        let (g_font, g_col, g_w) = if item.is_latex {
            ("JetBrainsMono Nerd Font 9.5", 0x84fad8, 154.0)
        } else if item.is_kaomoji || item.glyph.chars().count() > 2 {
            ("JetBrainsMono Nerd Font 10", 0xe6ebf5, 130.0)
        } else {
            ("Noto Color Emoji, JetBrainsMono Nerd Font 13.5", 0xe6ebf5, 38.0)
        };

        let gl = make_layout(cr, g_font, &item.glyph, Some(g_w));
        let (_, gh) = gl.pixel_size();
        cr.move_to(rr.x + 10.0, rr.y + (rr.h - gh as f64) * 0.5);
        rgba(cr, g_col, 1.0);
        pangocairo::functions::show_layout(cr, &gl);

        let dx = rr.x + 10.0 + g_w + 10.0;
        let max_dw = (rr.x + rr.w - 10.0 - dx).max(60.0);
        let dl = make_layout(cr, "Noto Sans 9.5", &item.desc, Some(max_dw));
        let (_, dh) = dl.pixel_size();
        cr.move_to(dx, rr.y + (rr.h - dh as f64) * 0.5);
        rgba(cr, 0xc5ccd9, 1.0);
        pangocairo::functions::show_layout(cr, &dl);
    }

    y += LIST_H + 10.0;

    let shown = st.visible.len();
    let count = if st.total > shown {
        format!("{shown}/{}", st.total)
    } else {
        format!("{}", st.total)
    };
    let hint_txt = format!(
        "Tab / Alt+1–{} Group  ·  Arrows / Ctrl+HJKL Select  ·  Enter Insert  ·  Alt+c Copy  ·  Esc Close  ·  {count}",
        TABS.len()
    );
    let hl = make_layout(cr, "JetBrainsMono Nerd Font 8", &hint_txt, Some(inner_w));
    let (hw, _) = hl.pixel_size();
    cr.move_to(inner_x + (inner_w - hw as f64) * 0.5, y);
    rgba(cr, 0x8b93a7, 1.0);
    pangocairo::functions::show_layout(cr, &hl);

    hits
}
