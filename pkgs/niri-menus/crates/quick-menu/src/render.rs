//! Cairo + Pango renderer and exact hit-test geometry for Quick Menu.

use cairo::Context;
use menu_core::draw::{draw_button, draw_search_text, make_layout, rgba, rounded_rect, Rect};
use menu_core::input::TextInput;

use crate::desktop::AppEntry;
use crate::icons::IconCache;
use crate::quick::QuickEntry;

pub const PANEL_W: f64 = 680.0;
pub const PANEL_PAD_X: f64 = 16.0;
pub const PANEL_PAD_Y: f64 = 14.0;
pub const QUICK_ROW_H: f64 = 36.0;
pub const APP_ROW_H: f64 = 46.0;
pub const LIST_H: f64 = 414.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Quick,
    Apps,
}

#[derive(Clone, Debug, Default)]
pub struct HitRegions {
    pub panel: Rect,
    pub tab_quick: Rect,
    pub tab_apps: Rect,
    pub pwr_logout: Rect,
    pub pwr_reboot: Rect,
    pub pwr_shutdown: Rect,
    pub rows: Vec<(usize, Rect)>,
    pub row_panels: Vec<(usize, Rect)>,
    pub confirm_cancel: Option<Rect>,
    pub confirm_yes: Option<Rect>,
}

pub struct RenderState<'a> {
    pub width: f64,
    pub height: f64,
    pub mode: Mode,
    pub input: &'a TextInput,
    pub quick_visible: &'a [QuickEntry],
    pub apps_visible: &'a [AppEntry],
    pub apps_total: usize,
    pub selected: usize,
    pub scroll: usize,
    pub hovered_row: Option<usize>,
    pub hover_pos: Option<(f64, f64)>,
    pub confirm_label: Option<&'a str>,
}

pub fn visible_capacity(mode: Mode) -> usize {
    let rh = match mode {
        Mode::Quick => QUICK_ROW_H,
        Mode::Apps => APP_ROW_H,
    };
    (LIST_H / rh).floor().max(1.0) as usize
}

pub fn render(cr: &Context, st: &RenderState<'_>, icons: &mut IconCache) -> (Rect, HitRegions) {
    let mut hits = HitRegions::default();

    let confirm_h = if st.confirm_label.is_some() { 40.0 } else { 0.0 };
    let panel_h =
        PANEL_PAD_Y * 2.0 + 30.0 + 10.0 + 38.0 + 10.0 + LIST_H + confirm_h + 10.0 + 18.0;
    let px = ((st.width - PANEL_W) * 0.5).round();
    let py = ((st.height - panel_h) * 0.5).round();
    let panel = Rect {
        x: px,
        y: py,
        w: PANEL_W,
        h: panel_h,
    };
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

    // Top bar: Quick / Apps tabs on left, Power buttons on right
    let tab_h = 28.0;
    let tab_quick = Rect { x: inner_x, y, w: 70.0, h: tab_h };
    let tab_apps = Rect { x: inner_x + 76.0, y, w: 66.0, h: tab_h };
    hits.tab_quick = tab_quick;
    hits.tab_apps = tab_apps;

    for (rect, lbl, active) in [
        (tab_quick, "Quick", st.mode == Mode::Quick),
        (tab_apps, "Apps", st.mode == Mode::Apps),
    ] {
        let (bg, border, fg) = if active {
            ((0x84fad8, 0.16), (0x84fad8, 1.0), (0x84fad8, 1.0))
        } else if hovered(rect) {
            ((0x1a1d24, 1.0), (0x84fad8, 0.45), (0xe6ebf5, 1.0))
        } else {
            ((0x1a1d24, 1.0), (0x2c3545, 1.0), (0x8b93a7, 1.0))
        };
        draw_button(cr, rect, lbl, "Inter Bold 9.5", bg, border, fg, 8.0);
    }

    let tab_hint = make_layout(cr, "Inter 8.5", "Tab", None);
    let (_, th) = tab_hint.pixel_size();
    cr.move_to(inner_x + 150.0, y + (tab_h - th as f64) * 0.5);
    rgba(cr, 0x6c7487, 1.0);
    pangocairo::functions::show_layout(cr, &tab_hint);

    let pwr_h = 26.0;
    let pwr_y = y + 1.0;
    let shutdown_w = 148.0;
    let reboot_w = 122.0;
    let logout_w = 130.0;
    let gap = 6.0;

    let shutdown_r = Rect { x: inner_x + inner_w - shutdown_w, y: pwr_y, w: shutdown_w, h: pwr_h };
    let reboot_r = Rect { x: shutdown_r.x - gap - reboot_w, y: pwr_y, w: reboot_w, h: pwr_h };
    let logout_r = Rect { x: reboot_r.x - gap - logout_w, y: pwr_y, w: logout_w, h: pwr_h };
    hits.pwr_logout = logout_r;
    hits.pwr_reboot = reboot_r;
    hits.pwr_shutdown = shutdown_r;

    for (rect, lbl, is_shutdown) in [
        (logout_r, "Log Out [Alt+L]", false),
        (reboot_r, "Reboot [Alt+R]", false),
        (shutdown_r, "Power Off [Alt+P]", true),
    ] {
        let hov = hovered(rect);
        let border = if hov {
            (0xff6b7a, 1.0)
        } else if is_shutdown {
            (0x593039, 1.0)
        } else {
            (0x59352b, 1.0)
        };
        let fg = if hov || is_shutdown { (0xff6b7a, 1.0) } else { (0xff9e64, 1.0) };
        draw_button(cr, rect, lbl, "Inter Bold 8.5", (0x24191d, 1.0), border, fg, 7.0);
    }

    y += 30.0 + 10.0;

    // Search box
    let search_r = Rect { x: inner_x, y, w: inner_w, h: 38.0 };
    rounded_rect(cr, search_r, 9.0);
    rgba(cr, 0x1e222a, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(1.25);
    let _ = cr.stroke();

    let prompt = make_layout(cr, "Inter Bold 11.5", ">", None);
    let (pw, ph) = prompt.pixel_size();
    cr.move_to(search_r.x + 12.0, search_r.y + (search_r.h - ph as f64) * 0.5);
    rgba(cr, 0x84fad8, 1.0);
    pangocairo::functions::show_layout(cr, &prompt);

    let text_x = search_r.x + 12.0 + pw as f64 + 10.0;
    let text_max_w = search_r.w - (text_x - search_r.x) - 12.0;
    let placeholder = match st.mode {
        Mode::Quick => "Search toggles, menus, power…",
        Mode::Apps => "Search applications…",
    };
    draw_search_text(cr, text_x, search_r.y, search_r.h, text_max_w, st.input, placeholder, true);

    y += 38.0 + 10.0;

    let cap = visible_capacity(st.mode);
    match st.mode {
        Mode::Quick => {
            let end = (st.scroll + cap).min(st.quick_visible.len());
            for (slot, idx) in (st.scroll..end).enumerate() {
                let item = &st.quick_visible[idx];
                let ry = y + slot as f64 * QUICK_ROW_H;
                let rr = Rect { x: inner_x, y: ry + 1.0, w: inner_w, h: QUICK_ROW_H - 2.0 };
                hits.rows.push((idx, rr));

                if idx == st.selected {
                    rounded_rect(cr, rr, 8.0);
                    rgba(cr, 0x262d3a, 1.0);
                    let _ = cr.fill();
                } else if st.hovered_row == Some(idx) {
                    rounded_rect(cr, rr, 8.0);
                    rgba(cr, 0x1e222a, 0.7);
                    let _ = cr.fill();
                }

                let badge_r = Rect { x: rr.x + 10.0, y: rr.y + (rr.h - 20.0) * 0.5, w: 64.0, h: 20.0 };
                let is_power = item.cat == "Power";
                draw_button(
                    cr,
                    badge_r,
                    item.cat,
                    "Inter Bold 8.5",
                    (0x1e222a, 1.0),
                    if is_power { (0x5c3c29, 1.0) } else { (0x354156, 1.0) },
                    if is_power { (0xff9e64, 1.0) } else { (0x84fad8, 1.0) },
                    5.0,
                );

                let mut right_used = 12.0;
                if item.panel_cmd.is_some() {
                    let pw = 24.0;
                    let pr = Rect {
                        x: rr.x + rr.w - 8.0 - pw,
                        y: rr.y + (rr.h - 22.0) * 0.5,
                        w: pw,
                        h: 22.0,
                    };
                    let phov = hovered(pr);
                    draw_button(
                        cr,
                        pr,
                        "▸",
                        "Inter Bold 10",
                        if phov { (0x84fad8, 0.22) } else { (0x1a1d24, 1.0) },
                        if phov { (0x84fad8, 0.95) } else { (0x354156, 1.0) },
                        if phov { (0x84fad8, 1.0) } else { (0xc5cede, 1.0) },
                        6.0,
                    );
                    hits.row_panels.push((idx, pr));
                    right_used = pw + 18.0;
                }

                let mut state_w = right_used;
                if !item.state.is_empty() {
                    let sl = make_layout(cr, "Inter Bold 9.5", &item.state, None);
                    let (sw, sh) = sl.pixel_size();
                    cr.move_to(rr.x + rr.w - right_used - sw as f64, rr.y + (rr.h - sh as f64) * 0.5);
                    rgba(cr, 0x84fad8, 1.0);
                    pangocairo::functions::show_layout(cr, &sl);
                    state_w = right_used + sw as f64 + 14.0;
                }

                let lx = badge_r.x + badge_r.w + 12.0;
                let max_lw = (rr.x + rr.w - state_w - lx).max(60.0);
                let ll = make_layout(cr, "Inter, Noto Sans 10.5", item.label, Some(max_lw));
                let (_, lh) = ll.pixel_size();
                cr.move_to(lx, rr.y + (rr.h - lh as f64) * 0.5);
                rgba(cr, 0xe6ebf5, 1.0);
                pangocairo::functions::show_layout(cr, &ll);
            }
        }
        Mode::Apps => {
            let end = (st.scroll + cap).min(st.apps_visible.len());
            for (slot, idx) in (st.scroll..end).enumerate() {
                let app = &st.apps_visible[idx];
                let ry = y + slot as f64 * APP_ROW_H;
                let rr = Rect { x: inner_x, y: ry + 1.0, w: inner_w, h: APP_ROW_H - 2.0 };
                hits.rows.push((idx, rr));

                if idx == st.selected {
                    rounded_rect(cr, rr, 8.0);
                    rgba(cr, 0x262d3a, 1.0);
                    let _ = cr.fill();
                } else if st.hovered_row == Some(idx) {
                    rounded_rect(cr, rr, 8.0);
                    rgba(cr, 0x1e222a, 0.7);
                    let _ = cr.fill();
                }

                let ix = rr.x + 10.0;
                let iy = rr.y + (rr.h - 28.0) * 0.5;
                if let Some(surf) = icons.get(&app.icon_name, 28) {
                    let _ = cr.set_source_surface(surf, ix, iy);
                    let _ = cr.paint();
                } else {
                    rounded_rect(cr, Rect { x: ix, y: iy, w: 28.0, h: 28.0 }, 6.0);
                    rgba(cr, 0x2c3545, 0.8);
                    let _ = cr.fill();
                    let initial = app.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                    let fl = make_layout(cr, "Inter Bold 10.5", &initial, None);
                    let (fw, fh) = fl.pixel_size();
                    cr.move_to(ix + (28.0 - fw as f64) * 0.5, iy + (28.0 - fh as f64) * 0.5);
                    rgba(cr, 0x84fad8, 1.0);
                    pangocairo::functions::show_layout(cr, &fl);
                }

                let tx = ix + 28.0 + 12.0;
                let max_tw = (rr.x + rr.w - 12.0 - tx).max(80.0);
                if app.sub.is_empty() {
                    let nl = make_layout(cr, "Inter SemiBold, Noto Sans SemiBold 10.5", &app.name, Some(max_tw));
                    let (_, nh) = nl.pixel_size();
                    cr.move_to(tx, rr.y + (rr.h - nh as f64) * 0.5);
                    rgba(cr, 0xe6ebf5, 1.0);
                    pangocairo::functions::show_layout(cr, &nl);
                } else {
                    let nl = make_layout(cr, "Inter SemiBold, Noto Sans SemiBold 10.5", &app.name, Some(max_tw));
                    let (_, nh) = nl.pixel_size();
                    let dl = make_layout(cr, "Inter, Noto Sans 9", &app.sub, Some(max_tw));
                    let (_, dh) = dl.pixel_size();
                    let total_h = (nh + dh) as f64 + 1.0;
                    let top_y = rr.y + (rr.h - total_h) * 0.5;
                    cr.move_to(tx, top_y);
                    rgba(cr, 0xe6ebf5, 1.0);
                    pangocairo::functions::show_layout(cr, &nl);
                    cr.move_to(tx, top_y + nh as f64 + 1.0);
                    rgba(cr, 0x8b93a7, 1.0);
                    pangocairo::functions::show_layout(cr, &dl);
                }
            }
        }
    }

    y += LIST_H;

    if let Some(clabel) = st.confirm_label {
        y += 8.0;
        let bar = Rect { x: inner_x, y, w: inner_w, h: 32.0 };
        let ml = make_layout(cr, "Inter Bold 10.5", &format!("Confirm {clabel}?"), None);
        let (_, mh) = ml.pixel_size();
        cr.move_to(bar.x + 4.0, bar.y + (bar.h - mh as f64) * 0.5);
        rgba(cr, 0xff9e64, 1.0);
        pangocairo::functions::show_layout(cr, &ml);

        let yes_r = Rect { x: bar.x + bar.w - 62.0, y: bar.y + 3.0, w: 62.0, h: 26.0 };
        let cancel_r = Rect { x: yes_r.x - 8.0 - 76.0, y: bar.y + 3.0, w: 76.0, h: 26.0 };
        hits.confirm_cancel = Some(cancel_r);
        hits.confirm_yes = Some(yes_r);

        draw_button(cr, cancel_r, "Cancel", "Inter 9.5", (0x1e222a, 1.0), (0x354156, 1.0), (0xe6ebf5, 1.0), 6.0);
        draw_button(
            cr,
            yes_r,
            "Yes",
            "Inter Bold 9.5",
            if hovered(yes_r) { (0x3b2228, 1.0) } else { (0x2a1d21, 1.0) },
            if hovered(yes_r) { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
            (0xff6b7a, 1.0),
            6.0,
        );
        y += 32.0;
    }

    y += 10.0;

    let hint_txt = if st.confirm_label.is_some() {
        "Enter / y Confirm  ·  Esc / n Cancel".to_string()
    } else if st.mode == Mode::Apps {
        let shown = st.apps_visible.len();
        let count = if st.apps_total > shown {
            format!("{shown}/{}", st.apps_total)
        } else {
            format!("{}", st.apps_total)
        };
        format!("Tab Quick  ·  Alt+L/R/P Power  ·  ↑/↓ / Ctrl+J/K Select  ·  Ctrl+F/B Page  ·  Enter Launch  ·  {count}")
    } else {
        "Tab Apps · Enter Toggle/Run · Shift+Enter / → Panel · Alt+L/R/P Power · Esc Close".to_string()
    };
    let hl = make_layout(cr, "Inter, Noto Sans 8.5", &hint_txt, Some(inner_w));
    let (hw, _) = hl.pixel_size();
    cr.move_to(inner_x + (inner_w - hw as f64) * 0.5, y);
    rgba(cr, 0x8b93a7, 1.0);
    pangocairo::functions::show_layout(cr, &hl);

    (panel, hits)
}
