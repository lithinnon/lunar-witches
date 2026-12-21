//! Cairo + Pango renderer for symbols-menu with borderless 2-row flex-packed recent chips.

use cairo::Context;
use menu_core::draw::{draw_button, draw_search_text, make_layout, rgba, rounded_rect, Rect};
use menu_core::input::TextInput;

use crate::data::{SymbolEntry, TABS};

pub const PANEL_W: f64 = 640.0;
pub const PANEL_PAD_X: f64 = 16.0;
pub const PANEL_PAD_Y: f64 = 14.0;
pub const ROW_H: f64 = 36.0;
pub const LIST_H: f64 = 364.0;
pub const RECENT_ROW_H: f64 = 32.0;
pub const RECENT_GAP: f64 = 4.0;
pub const MAX_RECENT_ROWS: usize = 2;

#[derive(Clone, Debug, Default)]
pub struct HitRegions {
    pub panel: Rect,
    pub tabs: Vec<(usize, Rect)>,
    pub recent_chips: Vec<(usize, Rect)>,
    pub recent_rows: Vec<Vec<usize>>,
    pub rows: Vec<(usize, Rect)>,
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

fn chip_font(entry: &SymbolEntry) -> &'static str {
    if entry.is_latex {
        "JetBrainsMono Nerd Font 9"
    } else if entry.is_kaomoji || entry.glyph.chars().count() > 2 {
        "JetBrainsMono Nerd Font 10"
    } else {
        "Noto Color Emoji, JetBrainsMono Nerd Font 13.5"
    }
}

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
            row_w = if row_w == 0.0 { item_w } else { row_w + RECENT_GAP + item_w };
        }
        rows.last_mut().unwrap().push((i, item_w));
        count += 1;
    }

    if rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    (rows, count)
}

pub fn render(cr: &Context, st: &RenderState<'_>) -> (Rect, HitRegions) {
    let mut hits = HitRegions::default();

    let inner_w = PANEL_W - PANEL_PAD_X * 2.0;
    let (recent_layout, recent_count) = layout_recent(cr, st.recent_candidates, inner_w);
    let recent_block_h = if recent_count > 0 {
        recent_layout.len() as f64 * RECENT_ROW_H
            + (recent_layout.len().saturating_sub(1)) as f64 * 4.0
            + 12.0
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

    let search_r = Rect { x: inner_x, y, w: inner_w, h: 38.0 };
    rounded_rect(cr, search_r, 9.0);
    rgba(cr, 0x1e222a, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(1.25);
    let _ = cr.stroke();

    draw_search_text(
        cr,
        search_r.x + 12.0,
        search_r.y,
        search_r.h,
        search_r.w - 24.0,
        st.input,
        "Search all symbols, emojis, kaomoji, Nerd Font, math, LaTeX…",
        true,
    );
    y += 38.0 + 10.0;

    if recent_count > 0 {
        for row_items in &recent_layout {
            let mut cx = inner_x;
            let mut row_idxs = Vec::new();
            for &(idx, w) in row_items {
                let item = &st.recent_candidates[idx];
                let cr_rect = Rect { x: cx, y, w, h: RECENT_ROW_H };
                if st.recent_idx == Some(idx) {
                    rounded_rect(cr, cr_rect, 7.0);
                    rgba(cr, 0x262d3a, 1.0);
                    let _ = cr.fill_preserve();
                    rgba(cr, 0x84fad8, 1.0);
                    cr.set_line_width(1.0);
                    let _ = cr.stroke();
                } else if hovered(cr_rect) {
                    rounded_rect(cr, cr_rect, 7.0);
                    rgba(cr, 0xffffff, 0.07);
                    let _ = cr.fill_preserve();
                    rgba(cr, 0x84fad8, 0.45);
                    cr.set_line_width(1.0);
                    let _ = cr.stroke();
                }

                let gl = make_layout(cr, chip_font(item), &item.glyph, Some(w - 6.0));
                let (gw, gh) = gl.pixel_size();
                cr.move_to(cr_rect.x + (cr_rect.w - gw as f64) * 0.5, cr_rect.y + (cr_rect.h - gh as f64) * 0.5);
                rgba(cr, if item.is_latex { 0x84fad8 } else { 0xe6ebf5 }, 1.0);
                pangocairo::functions::show_layout(cr, &gl);

                hits.recent_chips.push((idx, cr_rect));
                row_idxs.push(idx);
                cx += w + RECENT_GAP;
            }
            hits.recent_rows.push(row_idxs);
            y += RECENT_ROW_H + 4.0;
        }
        y += 2.0;
        rgba(cr, 0x84fad8, 0.25);
        cr.rectangle(inner_x, y, inner_w, 1.0);
        let _ = cr.fill();
        y += 6.0;
    }

    let cap = visible_capacity();
    let end = (st.scroll + cap).min(st.visible.len());
    for (slot, idx) in (st.scroll..end).enumerate() {
        let item = &st.visible[idx];
        let ry = y + slot as f64 * ROW_H;
        let rr = Rect { x: inner_x, y: ry + 1.0, w: inner_w, h: ROW_H - 2.0 };
        hits.rows.push((idx, rr));

        if st.recent_idx.is_none() && idx == st.selected {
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

    (panel, hits)
}
