//! Cairo + Pango renderer and exact hit-test geometry for the native Wayland Quick Menu.

use std::f64::consts::PI;

use cairo::Context;
use pango::{EllipsizeMode, FontDescription, Layout};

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
    pub tab_quick: Rect,
    pub tab_apps: Rect,
    pub pwr_logout: Rect,
    pub pwr_reboot: Rect,
    pub pwr_shutdown: Rect,
    pub list_area: Rect,
    pub rows: Vec<(usize, Rect)>,
    pub confirm_cancel: Option<Rect>,
    pub confirm_yes: Option<Rect>,
}

#[derive(Clone, Debug)]
pub struct TextInput {
    pub text: String,
    pub cursor: usize,            // byte offset
    pub anchor: Option<usize>,    // byte offset when selecting
}

impl Default for TextInput {
    fn default() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            anchor: None,
        }
    }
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
        if self.delete_selection() {
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let prev = prev_char_boundary(&self.text, self.cursor);
        self.text.replace_range(prev..self.cursor, "");
        self.cursor = prev;
    }

    pub fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }
        if self.cursor >= self.text.len() {
            return;
        }
        let next = next_char_boundary(&self.text, self.cursor);
        self.text.replace_range(self.cursor..next, "");
    }

    pub fn delete_word_backward(&mut self) {
        if self.delete_selection() {
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let mut p = self.cursor;
        while p > 0 {
            let prev = prev_char_boundary(&self.text, p);
            if !self.text[prev..p].chars().all(|c| c.is_whitespace()) {
                break;
            }
            p = prev;
        }
        while p > 0 {
            let prev = prev_char_boundary(&self.text, p);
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
        self.cursor = prev_char_boundary(&self.text, self.cursor);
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
        self.cursor = next_char_boundary(&self.text, self.cursor);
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

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    let mut i = idx - 1;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    let mut i = idx + 1;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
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
    let tx = r.x + (r.w - tw as f64) * 0.5;
    let ty = r.y + (r.h - th as f64) * 0.5;
    cr.move_to(tx, ty);
    rgba(cr, fg.0, fg.1);
    pangocairo::functions::show_layout(cr, &layout);
}

pub fn visible_capacity(mode: Mode) -> usize {
    let rh = match mode {
        Mode::Quick => QUICK_ROW_H,
        Mode::Apps => APP_ROW_H,
    };
    (LIST_H / rh).floor().max(1.0) as usize
}

pub fn render(cr: &Context, st: &RenderState<'_>, icons: &mut IconCache) -> HitRegions {
    let mut hits = HitRegions::default();

    // Clear transparent full-screen backdrop
    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.set_operator(cairo::Operator::Over);

    let confirm_h = if st.confirm_label.is_some() { 40.0 } else { 0.0 };
    let panel_h = PANEL_PAD_Y * 2.0 + 30.0 + 10.0 + 38.0 + 10.0 + LIST_H + confirm_h + 10.0 + 18.0;
    let px = ((st.width - PANEL_W) * 0.5).round();
    let py = ((st.height - panel_h) * 0.5).round();
    let panel = Rect {
        x: px,
        y: py,
        w: PANEL_W,
        h: panel_h,
    };
    hits.panel = panel;

    // Panel background & mint border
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

    // Top bar: Quick / Apps tabs + Tab hint on left, Power buttons on right
    let tab_h = 28.0;
    let tab_quick = Rect { x: inner_x, y, w: 66.0, h: tab_h };
    let tab_apps = Rect { x: inner_x + 72.0, y, w: 62.0, h: tab_h };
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
        draw_button(cr, rect, lbl, "JetBrainsMono Nerd Font Bold 9", bg, border, fg, 8.0);
    }

    let tab_hint = make_layout(cr, "JetBrainsMono Nerd Font 8", "Tab", None);
    let (_, th) = tab_hint.pixel_size();
    cr.move_to(inner_x + 142.0, y + (tab_h - th as f64) * 0.5);
    rgba(cr, 0x6c7487, 1.0);
    pangocairo::functions::show_layout(cr, &tab_hint);

    // Right-aligned Power buttons
    let pwr_h = 26.0;
    let pwr_y = y + 1.0;
    let shutdown_w = 136.0;
    let reboot_w = 114.0;
    let logout_w = 122.0;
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
        let bg = (0x24191d, 1.0);
        let border = if hov {
            (0xff6b7a, 1.0)
        } else if is_shutdown {
            (0x593039, 1.0)
        } else {
            (0x59352b, 1.0)
        };
        let fg = if hov || is_shutdown {
            (0xff6b7a, 1.0)
        } else {
            (0xff9e64, 1.0)
        };
        draw_button(cr, rect, lbl, "JetBrainsMono Nerd Font Bold 8", bg, border, fg, 7.0);
    }

    y += 30.0 + 10.0;

    // Search row
    let search_r = Rect { x: inner_x, y, w: inner_w, h: 38.0 };
    rounded_rect(cr, search_r, 9.0);
    rgba(cr, 0x1e222a, 1.0);
    let _ = cr.fill_preserve();
    rgba(cr, 0x84fad8, 0.72);
    cr.set_line_width(1.25);
    let _ = cr.stroke();

    let prompt = make_layout(cr, "JetBrainsMono Nerd Font Bold 11", ">", None);
    let (pw, ph) = prompt.pixel_size();
    cr.move_to(search_r.x + 12.0, search_r.y + (search_r.h - ph as f64) * 0.5);
    rgba(cr, 0x84fad8, 1.0);
    pangocairo::functions::show_layout(cr, &prompt);

    let text_x = search_r.x + 12.0 + pw as f64 + 10.0;
    let text_max_w = search_r.w - (text_x - search_r.x) - 12.0;

    let _ = cr.save();
    cr.rectangle(text_x, search_r.y + 2.0, text_max_w, search_r.h - 4.0);
    cr.clip();

    if st.input.text.is_empty() {
        let ph_txt = match st.mode {
            Mode::Quick => "Search toggles, menus, power…",
            Mode::Apps => "Search applications…",
        };
        let ph_l = make_layout(cr, "JetBrainsMono Nerd Font 10", ph_txt, None);
        let (_, lh) = ph_l.pixel_size();
        let ty = search_r.y + (search_r.h - lh as f64) * 0.5;
        cr.move_to(text_x, ty);
        rgba(cr, 0x6c7487, 1.0);
        pangocairo::functions::show_layout(cr, &ph_l);

        // Caret at x=0
        rgba(cr, 0x84fad8, 0.95);
        cr.rectangle(text_x, ty + 1.0, 2.0, lh as f64 - 2.0);
        let _ = cr.fill();
    } else {
        let layout = make_layout(cr, "JetBrainsMono Nerd Font 10", &st.input.text, None);
        let (_, lh) = layout.pixel_size();
        let ty = search_r.y + (search_r.h - lh as f64) * 0.5;
        let caret_pos = layout.index_to_pos(st.input.cursor as i32);
        let caret_x = caret_pos.x() as f64 / pango::SCALE as f64;
        let scroll_x = if caret_x > text_max_w - 6.0 {
            caret_x - (text_max_w - 6.0)
        } else {
            0.0
        };

        if let Some((s, e)) = st.input.selection() {
            let sx = layout.index_to_pos(s as i32).x() as f64 / pango::SCALE as f64;
            let ex = layout.index_to_pos(e as i32).x() as f64 / pango::SCALE as f64;
            rgba(cr, 0x2c3545, 1.0);
            cr.rectangle(text_x + sx - scroll_x, ty - 2.0, (ex - sx).max(2.0), lh as f64 + 4.0);
            let _ = cr.fill();
        }

        cr.move_to(text_x - scroll_x, ty);
        rgba(cr, 0xe6ebf5, 1.0);
        pangocairo::functions::show_layout(cr, &layout);

        rgba(cr, 0x84fad8, 0.95);
        cr.rectangle(text_x + caret_x - scroll_x, ty + 1.0, 2.0, lh as f64 - 2.0);
        let _ = cr.fill();
    }
    let _ = cr.restore();

    y += 38.0 + 10.0;

    // List area
    let list_r = Rect { x: inner_x, y, w: inner_w, h: LIST_H };
    hits.list_area = list_r;
    let cap = visible_capacity(st.mode);

    match st.mode {
        Mode::Quick => {
            let end = (st.scroll + cap).min(st.quick_visible.len());
            for (slot, idx) in (st.scroll..end).enumerate() {
                let item = &st.quick_visible[idx];
                let ry = list_r.y + slot as f64 * QUICK_ROW_H;
                let rr = Rect { x: list_r.x, y: ry + 1.0, w: list_r.w, h: QUICK_ROW_H - 2.0 };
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

                // Category badge
                let badge_r = Rect { x: rr.x + 10.0, y: rr.y + (rr.h - 20.0) * 0.5, w: 58.0, h: 20.0 };
                let is_power = item.cat == "Power";
                draw_button(
                    cr,
                    badge_r,
                    item.cat,
                    "JetBrainsMono Nerd Font Bold 8",
                    (0x1e222a, 1.0),
                    if is_power { (0x5c3c29, 1.0) } else { (0x354156, 1.0) },
                    if is_power { (0xff9e64, 1.0) } else { (0x84fad8, 1.0) },
                    5.0,
                );

                // State right-aligned
                let mut state_w = 0.0;
                if !item.state.is_empty() {
                    let sl = make_layout(cr, "JetBrainsMono Nerd Font Bold 9", &item.state, None);
                    let (sw, sh) = sl.pixel_size();
                    state_w = sw as f64 + 16.0;
                    cr.move_to(rr.x + rr.w - 12.0 - sw as f64, rr.y + (rr.h - sh as f64) * 0.5);
                    rgba(cr, 0x84fad8, 1.0);
                    pangocairo::functions::show_layout(cr, &sl);
                }

                // Label
                let lx = badge_r.x + badge_r.w + 12.0;
                let max_lw = (rr.x + rr.w - 12.0 - state_w - lx).max(60.0);
                let ll = make_layout(cr, "Noto Sans 10", item.label, Some(max_lw));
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
                let ry = list_r.y + slot as f64 * APP_ROW_H;
                let rr = Rect { x: list_r.x, y: ry + 1.0, w: list_r.w, h: APP_ROW_H - 2.0 };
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
                    let fallback = Rect { x: ix, y: iy, w: 28.0, h: 28.0 };
                    rounded_rect(cr, fallback, 6.0);
                    rgba(cr, 0x2c3545, 0.8);
                    let _ = cr.fill();
                    let initial = app.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                    let fl = make_layout(cr, "JetBrainsMono Nerd Font Bold 10", &initial, None);
                    let (fw, fh) = fl.pixel_size();
                    cr.move_to(ix + (28.0 - fw as f64) * 0.5, iy + (28.0 - fh as f64) * 0.5);
                    rgba(cr, 0x84fad8, 1.0);
                    pangocairo::functions::show_layout(cr, &fl);
                }

                let tx = ix + 28.0 + 12.0;
                let max_tw = (rr.x + rr.w - 12.0 - tx).max(80.0);
                if app.sub.is_empty() {
                    let nl = make_layout(cr, "Noto Sans SemiBold 10", &app.name, Some(max_tw));
                    let (_, nh) = nl.pixel_size();
                    cr.move_to(tx, rr.y + (rr.h - nh as f64) * 0.5);
                    rgba(cr, 0xe6ebf5, 1.0);
                    pangocairo::functions::show_layout(cr, &nl);
                } else {
                    let nl = make_layout(cr, "Noto Sans SemiBold 10", &app.name, Some(max_tw));
                    let (_, nh) = nl.pixel_size();
                    let dl = make_layout(cr, "Noto Sans 8.5", &app.sub, Some(max_tw));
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

    // Inline confirmation bar
    if let Some(clabel) = st.confirm_label {
        y += 8.0;
        let bar = Rect { x: inner_x, y, w: inner_w, h: 32.0 };
        let msg = format!("Confirm {clabel}?");
        let ml = make_layout(cr, "Noto Sans Bold 10", &msg, None);
        let (_, mh) = ml.pixel_size();
        cr.move_to(bar.x + 4.0, bar.y + (bar.h - mh as f64) * 0.5);
        rgba(cr, 0xff9e64, 1.0);
        pangocairo::functions::show_layout(cr, &ml);

        let yes_r = Rect { x: bar.x + bar.w - 58.0, y: bar.y + 3.0, w: 58.0, h: 26.0 };
        let cancel_r = Rect { x: yes_r.x - 8.0 - 72.0, y: bar.y + 3.0, w: 72.0, h: 26.0 };
        hits.confirm_cancel = Some(cancel_r);
        hits.confirm_yes = Some(yes_r);

        draw_button(
            cr,
            cancel_r,
            "Cancel",
            "JetBrainsMono Nerd Font 9",
            (0x1e222a, 1.0),
            (0x354156, 1.0),
            (0xe6ebf5, 1.0),
            6.0,
        );
        draw_button(
            cr,
            yes_r,
            "Yes",
            "JetBrainsMono Nerd Font Bold 9",
            if hovered(yes_r) { (0x3b2228, 1.0) } else { (0x2a1d21, 1.0) },
            if hovered(yes_r) { (0xff6b7a, 1.0) } else { (0x593039, 1.0) },
            (0xff6b7a, 1.0),
            6.0,
        );
        y += 32.0;
    }

    y += 10.0;

    // Footer hint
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
        "Tab Apps  ·  Alt+L/R/P Power  ·  ↑/↓ / Ctrl+J/K Select  ·  Ctrl+F/B Page  ·  Enter Run  ·  Esc Close".to_string()
    };
    let hl = make_layout(cr, "JetBrainsMono Nerd Font 8", &hint_txt, Some(inner_w));
    let (hw, _) = hl.pixel_size();
    cr.move_to(inner_x + (inner_w - hw as f64) * 0.5, y);
    rgba(cr, 0x8b93a7, 1.0);
    pangocairo::functions::show_layout(cr, &hl);

    hits
}
