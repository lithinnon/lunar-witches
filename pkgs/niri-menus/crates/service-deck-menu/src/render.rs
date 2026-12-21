//! Cairo + Pango renderer and hit-test geometry for service-deck-menu.

use std::f64::consts::PI;

use cairo::Context;
use menu_core::draw::{draw_button, draw_search_text, make_layout, rgba, rounded_rect, Rect};
use menu_core::input::TextInput;

use crate::deck::{DeckGroup, FlatService};

pub const PANEL_W: f64 = 740.0;
pub const PANEL_PAD_X: f64 = 16.0;
pub const PANEL_PAD_Y: f64 = 14.0;
pub const ROW_H: f64 = 48.0;
pub const LIST_H: f64 = 384.0;

#[derive(Clone, Debug, Default)]
pub struct RowHit {
    pub idx: usize,
    pub rect: Rect,
    pub toggle_btn: Option<Rect>,
    pub restart_btn: Option<Rect>,
    pub auto_btn: Option<Rect>,
    pub logs_btn: Rect,
}

#[derive(Clone, Debug, Default)]
pub struct HitRegions {
    pub panel: Rect,
    pub tabs: Vec<(usize, Rect)>,
    pub grp_start: Option<Rect>,
    pub grp_stop: Option<Rect>,
    pub grp_restart: Option<Rect>,
    pub refresh_btn: Rect,
    pub rows: Vec<RowHit>,
}

pub struct RenderState<'a> {
    pub width: f64,
    pub height: f64,
    pub input: &'a TextInput,
    pub groups: &'a [DeckGroup],
    pub total_active: usize,
    pub total_services: usize,
    pub active_tab: usize, // 0 = All, 1.. = groups[tab - 1]
    pub visible: &'a [FlatService],
    pub selected: usize,
    pub scroll: usize,
    pub hovered_row: Option<usize>,
    pub hover_pos: Option<(f64, f64)>,
    pub banner: Option<&'a (String, bool)>,
}

pub fn visible_capacity() -> usize {
    (LIST_H / ROW_H).floor().max(1.0) as usize
}

pub fn render(cr: &Context, st: &RenderState<'_>) -> (Rect, HitRegions) {
    let mut hits = HitRegions::default();
    let hovered = |r: Rect| st.hover_pos.is_some_and(|(hx, hy)| r.contains(hx, hy));

    let group_bar_h = if st.active_tab > 0 { 34.0 } else { 0.0 };
    let banner_h = if st.banner.is_some() { 26.0 } else { 0.0 };
    let panel_h =
        PANEL_PAD_Y * 2.0 + 30.0 + group_bar_h + 10.0 + 38.0 + banner_h + 10.0 + LIST_H + 10.0 + 18.0;
    let px = ((st.width - PANEL_W) * 0.5).round();
    let py = ((st.height - panel_h) * 0.5).round();
    let panel = Rect { x: px, y: py, w: PANEL_W, h: panel_h };
    hits.panel = panel;

    rounded_rect(cr, panel, 14.0);
    rgba(cr, 0x14161b, 0.96);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(2.0);
    let _ = cr.stroke();

    let inner_x = px + PANEL_PAD_X;
    let inner_w = PANEL_W - PANEL_PAD_X * 2.0;
    let mut y = py + PANEL_PAD_Y;

    // ── Category tabs ──
    let mut tx = inner_x;
    let mut tab_labels: Vec<String> = Vec::with_capacity(st.groups.len() + 1);
    tab_labels.push(format!("1 All ({}/{})", st.total_active, st.total_services));
    for (i, g) in st.groups.iter().enumerate() {
        tab_labels.push(format!("{} {} ({}/{})", i + 2, g.name, g.active_count, g.total_count));
    }
    for (tab_idx, lbl) in tab_labels.iter().enumerate() {
        let lay = make_layout(cr, "JetBrainsMono Nerd Font Bold 8.5", lbl, None);
        let (tw, _) = lay.pixel_size();
        let bw = (tw as f64 + 18.0).max(58.0);
        if tx + bw > inner_x + inner_w {
            break;
        }
        let r = Rect { x: tx, y, w: bw, h: 28.0 };
        let is_cur = tab_idx == st.active_tab;
        draw_button(
            cr,
            r,
            lbl,
            "JetBrainsMono Nerd Font Bold 8.5",
            if is_cur { (0x84fad8, 0.16) } else { (0x1e222a, 1.0) },
            if is_cur || hovered(r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
            if is_cur { (0x84fad8, 1.0) } else { (0xc5ccd9, 1.0) },
            7.0,
        );
        hits.tabs.push((tab_idx, r));
        tx += bw + 6.0;
    }
    y += 30.0;

    // ── Group bulk actions (when a specific group tab is active) ──
    if st.active_tab > 0 {
        y += 8.0;
        let grp_name = st
            .groups
            .get(st.active_tab - 1)
            .map(|g| g.name.as_str())
            .unwrap_or("Group");
        let gl = make_layout(cr, "Noto Sans Bold 9.5", &format!("{grp_name} group actions:"), None);
        let (_, gh) = gl.pixel_size();
        cr.move_to(inner_x + 4.0, y + (26.0 - gh as f64) * 0.5);
        rgba(cr, 0x8b93a7, 1.0);
        pangocairo::functions::show_layout(cr, &gl);

        let restart_r = Rect { x: inner_x + inner_w - 92.0, y, w: 92.0, h: 26.0 };
        let stop_r = Rect { x: restart_r.x - 6.0 - 76.0, y, w: 76.0, h: 26.0 };
        let start_r = Rect { x: stop_r.x - 6.0 - 80.0, y, w: 80.0, h: 26.0 };
        hits.grp_start = Some(start_r);
        hits.grp_stop = Some(stop_r);
        hits.grp_restart = Some(restart_r);

        draw_button(
            cr,
            start_r,
            "Start All",
            "JetBrainsMono Nerd Font Bold 8.5",
            (0x84fad8, 0.12),
            if hovered(start_r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
            (0x84fad8, 1.0),
            6.0,
        );
        draw_button(
            cr,
            stop_r,
            "Stop All",
            "JetBrainsMono Nerd Font Bold 8.5",
            (0x2a1d21, 1.0),
            if hovered(stop_r) { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
            (0xff6b7a, 1.0),
            6.0,
        );
        draw_button(
            cr,
            restart_r,
            "Restart All",
            "JetBrainsMono Nerd Font Bold 8.5",
            (0x1e222a, 1.0),
            if hovered(restart_r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
            (0xe6ebf5, 1.0),
            6.0,
        );
        y += 26.0;
    }

    // ── Search box + Refresh button ──
    y += 10.0;
    let search_r = Rect { x: inner_x, y, w: inner_w, h: 38.0 };
    rounded_rect(cr, search_r, 9.0);
    rgba(cr, 0x1e222a, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(1.25);
    let _ = cr.stroke();

    let ref_r = Rect { x: search_r.x + search_r.w - 76.0 - 6.0, y: search_r.y + 5.0, w: 76.0, h: 28.0 };
    hits.refresh_btn = ref_r;
    draw_button(
        cr,
        ref_r,
        "Refresh",
        "JetBrainsMono Nerd Font Bold 8.5",
        (0x262d3a, 1.0),
        if hovered(ref_r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
        (0x84fad8, 1.0),
        6.0,
    );

    let text_x = search_r.x + 12.0;
    let text_max_w = ref_r.x - text_x - 10.0;
    draw_search_text(
        cr,
        text_x,
        search_r.y,
        search_r.h,
        text_max_w,
        st.input,
        "Search services…",
        true,
    );
    y += 38.0;

    // ── Optional status banner ──
    if let Some((msg, is_err)) = st.banner {
        y += 6.0;
        let bl = make_layout(cr, "JetBrainsMono Nerd Font 8.5", msg, Some(inner_w - 8.0));
        cr.move_to(inner_x + 4.0, y + 2.0);
        rgba(cr, if *is_err { 0xff6b7a } else { 0x84fad8 }, 1.0);
        pangocairo::functions::show_layout(cr, &bl);
        y += 20.0;
    }

    // ── Service rows ──
    y += 10.0;
    let cap = visible_capacity();
    let end = (st.scroll + cap).min(st.visible.len());
    if st.visible.is_empty() {
        let el = make_layout(cr, "Noto Sans 10", "No matching services", None);
        let (ew, eh) = el.pixel_size();
        cr.move_to(inner_x + (inner_w - ew as f64) * 0.5, y + (LIST_H - eh as f64) * 0.4);
        rgba(cr, 0x8b93a7, 1.0);
        pangocairo::functions::show_layout(cr, &el);
    }

    for (slot, idx) in (st.scroll..end).enumerate() {
        let item = &st.visible[idx];
        let svc = &item.svc;
        let ry = y + slot as f64 * ROW_H;
        let rr = Rect { x: inner_x, y: ry + 1.0, w: inner_w, h: ROW_H - 2.0 };

        if idx == st.selected {
            rounded_rect(cr, rr, 8.0);
            rgba(cr, 0x262d3a, 1.0);
            let _ = cr.fill_preserve();
            rgba(cr, 0x84fad8, 0.55);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        } else if st.hovered_row == Some(idx) {
            rounded_rect(cr, rr, 8.0);
            rgba(cr, 0x1e222a, 0.75);
            let _ = cr.fill();
        }

        // Status dot
        let dot_color = if !svc.is_installed {
            0x4c5466
        } else if svc.active_state == "failed" {
            0xff6b7a
        } else if svc.active_state == "activating" || svc.active_state == "reloading" {
            0xff9e64
        } else if svc.is_active {
            0x84fad8
        } else {
            0x6c7487
        };
        cr.arc(rr.x + 16.0, rr.y + rr.h * 0.5, 4.5, 0.0, 2.0 * PI);
        rgba(cr, dot_color, 1.0);
        let _ = cr.fill();

        // Inline action buttons (right to left)
        let btn_h = 26.0;
        let btn_y = rr.y + (rr.h - btn_h) * 0.5;
        let mut rx = rr.x + rr.w - 8.0;

        let logs_r = Rect { x: rx - 50.0, y: btn_y, w: 50.0, h: btn_h };
        draw_button(
            cr,
            logs_r,
            "Logs",
            "JetBrainsMono Nerd Font 8.5",
            (0x1e222a, 1.0),
            if hovered(logs_r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
            (0xc5ccd9, 1.0),
            6.0,
        );
        rx = logs_r.x - 6.0;

        let auto_btn = if svc.can_toggle_enable() {
            let r = Rect { x: rx - 62.0, y: btn_y, w: 62.0, h: btn_h };
            let on = svc.is_enabled;
            draw_button(
                cr,
                r,
                if on { "Auto" } else { "Manual" },
                "JetBrainsMono Nerd Font 8.5",
                if on { (0x84fad8, 0.10) } else { (0x1e222a, 1.0) },
                if hovered(r) { (0x84fad8, 1.0) } else if on { (0x84fad8, 0.45) } else { (0x354156, 1.0) },
                if on { (0x84fad8, 1.0) } else { (0x8b93a7, 1.0) },
                6.0,
            );
            rx = r.x - 6.0;
            Some(r)
        } else {
            None
        };

        let restart_btn = if svc.is_installed {
            let r = Rect { x: rx - 66.0, y: btn_y, w: 66.0, h: btn_h };
            draw_button(
                cr,
                r,
                "Restart",
                "JetBrainsMono Nerd Font 8.5",
                (0x1e222a, 1.0),
                if hovered(r) { (0x84fad8, 1.0) } else { (0x354156, 1.0) },
                (0xe6ebf5, 1.0),
                6.0,
            );
            rx = r.x - 6.0;
            Some(r)
        } else {
            None
        };

        let toggle_btn = if svc.is_installed {
            let r = Rect { x: rx - 58.0, y: btn_y, w: 58.0, h: btn_h };
            if svc.is_active {
                draw_button(
                    cr,
                    r,
                    "Stop",
                    "JetBrainsMono Nerd Font Bold 8.5",
                    (0x2a1d21, 1.0),
                    if hovered(r) { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
                    (0xff6b7a, 1.0),
                    6.0,
                );
            } else {
                draw_button(
                    cr,
                    r,
                    "Start",
                    "JetBrainsMono Nerd Font Bold 8.5",
                    (0x84fad8, 0.14),
                    if hovered(r) { (0x84fad8, 1.0) } else { (0x84fad8, 0.55) },
                    (0x84fad8, 1.0),
                    6.0,
                );
            }
            rx = r.x - 10.0;
            Some(r)
        } else {
            None
        };

        // Left text (name + subtitle)
        let left_x = rr.x + 30.0;
        let max_tw = (rx - left_x).max(80.0);
        let nl = make_layout(cr, "Noto Sans Bold 10", svc.display_name(), Some(max_tw));
        cr.move_to(left_x, rr.y + 6.0);
        rgba(cr, 0xe6ebf5, 1.0);
        pangocairo::functions::show_layout(cr, &nl);

        let sub = format!("{} · {} · {}", item.group_name, svc.scope, svc.status_label());
        let sl = make_layout(cr, "JetBrainsMono Nerd Font 8", &sub, Some(max_tw));
        cr.move_to(left_x, rr.y + 25.0);
        rgba(
            cr,
            if svc.active_state == "failed" {
                0xff6b7a
            } else {
                0x8b93a7
            },
            1.0,
        );
        pangocairo::functions::show_layout(cr, &sl);

        hits.rows.push(RowHit {
            idx,
            rect: rr,
            toggle_btn,
            restart_btn,
            auto_btn,
            logs_btn: logs_r,
        });
    }

    // ── Footer hints ──
    y += LIST_H + 10.0;
    let hint = "↑/↓ Select  ·  Enter Start/Stop  ·  Alt+R Restart  ·  Alt+E Auto  ·  Alt+L Logs  ·  Tab Group  ·  Esc Close";
    let hl = make_layout(cr, "JetBrainsMono Nerd Font 8", hint, Some(inner_w));
    let (hw, _) = hl.pixel_size();
    cr.move_to(inner_x + (inner_w - hw as f64) * 0.5, y);
    rgba(cr, 0x8b93a7, 1.0);
    pangocairo::functions::show_layout(cr, &hl);

    (panel, hits)
}
