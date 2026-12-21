#!@PYTHON@
"""Tabbed GTK4 layer-shell symbol picker (Emoji | Kaomoji | Nerd Font | Math).

Inserts immediately via wl-copy + Shift+Insert (avoiding Chromium/Electron's 16-bit
wtype keysym truncation on astral-plane emojis) while staying open across picks.
Restores the original clipboard on close unless the user explicitly copied (Alt+c).
Toggleable via PID file (0 idle RAM).
"""

import ctypes
import json
import os
import re
import signal
import subprocess
from pathlib import Path

ctypes.CDLL("@LAYER_SHELL_LIB@", mode=ctypes.RTLD_GLOBAL)

import gi  # noqa: E402

gi.require_version("Gdk", "4.0")
gi.require_version("GLibUnix", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from gi.repository import Gdk, GLib, GLibUnix, Gtk, Pango, Gtk4LayerShell as LayerShell  # noqa: E402

DATA_DIR = Path("@DATA_DIR@")
WL_COPY = "@WL_COPY@"
WL_PASTE = "@WL_PASTE@"
WTYPE = "@WTYPE@"
NOTIFY = "@NOTIFY@"
PID_FILE = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "symbols-menu.pid"
FRECENCY_FILE = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share")) / "symbols-menu/frecency.json"
LEGACY_FRECENCY = Path.home() / ".local/share/rofimoji/frecency"
LEGACY_RECENT_DIR = Path.home() / ".local/share/rofimoji/recent"
MAX_RENDER = 120
MAX_RECENT_ROWS = 2
MAX_RECENT_SAVED = 40
RECENT_ROW_GAP = 4
RECENT_DEFAULT_WIDTH = 568

TABS = (
    ("All", "*all*"),
    ("Emoji", "emojis_*.csv"),
    ("Kaomoji", "kaomoji.csv"),
    ("Nerd Font", "nerd_font.csv"),
    ("Math", "math.csv"),
    ("LaTeX", "*latex*"),
)

# Curated high-signal LaTeX commands (inserts the LaTeX command itself; Unicode glyph shown as preview)
LATEX_ENTRIES: list[tuple[str, str, str]] = [
    # Greek lowercase
    (r"\alpha", "α greek lowercase alpha", ""),
    (r"\beta", "β greek lowercase beta", ""),
    (r"\gamma", "γ greek lowercase gamma", ""),
    (r"\delta", "δ greek lowercase delta", ""),
    (r"\epsilon", "ϵ greek lowercase epsilon", ""),
    (r"\varepsilon", "ε greek lowercase varepsilon", ""),
    (r"\zeta", "ζ greek lowercase zeta", ""),
    (r"\eta", "η greek lowercase eta", ""),
    (r"\theta", "θ greek lowercase theta", ""),
    (r"\vartheta", "ϑ greek lowercase vartheta", ""),
    (r"\iota", "ι greek lowercase iota", ""),
    (r"\kappa", "κ greek lowercase kappa", ""),
    (r"\lambda", "λ greek lowercase lambda", ""),
    (r"\mu", "μ greek lowercase mu", ""),
    (r"\nu", "ν greek lowercase nu", ""),
    (r"\xi", "ξ greek lowercase xi", ""),
    (r"\pi", "π greek lowercase pi", ""),
    (r"\rho", "ρ greek lowercase rho", ""),
    (r"\sigma", "σ greek lowercase sigma", ""),
    (r"\tau", "τ greek lowercase tau", ""),
    (r"\upsilon", "υ greek lowercase upsilon", ""),
    (r"\phi", "ϕ greek lowercase phi", ""),
    (r"\varphi", "φ greek lowercase varphi", ""),
    (r"\chi", "χ greek lowercase chi", ""),
    (r"\psi", "ψ greek lowercase psi", ""),
    (r"\omega", "ω greek lowercase omega", ""),
    # Greek uppercase
    (r"\Gamma", "Γ greek uppercase Gamma", ""),
    (r"\Delta", "Δ greek uppercase Delta", ""),
    (r"\Theta", "Θ greek uppercase Theta", ""),
    (r"\Lambda", "Λ greek uppercase Lambda", ""),
    (r"\Xi", "Ξ greek uppercase Xi", ""),
    (r"\Pi", "Π greek uppercase Pi", ""),
    (r"\Sigma", "Σ greek uppercase Sigma", ""),
    (r"\Upsilon", "Υ greek uppercase Upsilon", ""),
    (r"\Phi", "Φ greek uppercase Phi", ""),
    (r"\Psi", "Ψ greek uppercase Psi", ""),
    (r"\Omega", "Ω greek uppercase Omega", ""),
    # Relations & equality
    (r"\neq", "≠ not equal", ""),
    (r"\leq", "≤ less than or equal", ""),
    (r"\geq", "≥ greater than or equal", ""),
    (r"\ll", "≪ much less than", ""),
    (r"\gg", "≫ much greater than", ""),
    (r"\approx", "≈ approximately equal", ""),
    (r"\equiv", "≡ equivalent / congruent", ""),
    (r"\sim", "∼ similar / distributed as", ""),
    (r"\simeq", "≃ asymptotically equal", ""),
    (r"\cong", "≅ congruent / isomorphic", ""),
    (r"\propto", "∝ proportional to", ""),
    (r"\perp", "⊥ perpendicular / orthogonal", ""),
    (r"\parallel", "∥ parallel", ""),
    (r"\mid", "∣ divides / such that", ""),
    # Sets & logic
    (r"\in", "∈ element of", ""),
    (r"\notin", "∉ not element of", ""),
    (r"\subset", "⊂ proper subset", ""),
    (r"\subseteq", "⊆ subset or equal", ""),
    (r"\supset", "⊃ proper superset", ""),
    (r"\supseteq", "⊇ superset or equal", ""),
    (r"\cup", "∪ union", ""),
    (r"\cap", "∩ intersection", ""),
    (r"\setminus", "∖ set difference", ""),
    (r"\emptyset", "∅ empty set", ""),
    (r"\varnothing", "∅ empty set variant", ""),
    (r"\forall", "∀ for all", ""),
    (r"\exists", "∃ there exists", ""),
    (r"\nexists", "∄ does not exist", ""),
    (r"\neg", "¬ logical not", ""),
    (r"\land", "∧ logical and", ""),
    (r"\lor", "∨ logical or", ""),
    (r"\oplus", "⊕ xor / direct sum", ""),
    (r"\otimes", "⊗ tensor product", ""),
    # Arrows
    (r"\to", "→ right arrow / maps to", ""),
    (r"\leftarrow", "← left arrow", ""),
    (r"\leftrightarrow", "↔ double arrow", ""),
    (r"\implies", "⟹ implies", ""),
    (r"\impliedby", "⟸ implied by", ""),
    (r"\iff", "⟺ if and only if", ""),
    (r"\mapsto", "↦ maps to", ""),
    (r"\uparrow", "↑ up arrow", ""),
    (r"\downarrow", "↓ down arrow", ""),
    # Operators & calculus
    (r"\pm", "± plus-minus", ""),
    (r"\mp", "∓ minus-plus", ""),
    (r"\times", "× times / cross product", ""),
    (r"\cdot", "⋅ dot / scalar product", ""),
    (r"\div", "÷ division", ""),
    (r"\infty", "∞ infinity", ""),
    (r"\partial", "∂ partial derivative", ""),
    (r"\nabla", "∇ nabla / gradient", ""),
    (r"\sum", "∑ summation", ""),
    (r"\prod", "∏ product", ""),
    (r"\int", "∫ integral", ""),
    (r"\iint", "∬ double integral", ""),
    (r"\iiint", "∭ triple integral", ""),
    (r"\oint", "∮ contour integral", ""),
    (r"\lim", "lim limit", ""),
    (r"\sup", "sup supremum", ""),
    (r"\inf", "inf infimum", ""),
    (r"\arg\min", "argmin argument minimum", ""),
    (r"\arg\max", "argmax argument maximum", ""),
    (r"\ldots", "… horizontal ellipsis", ""),
    (r"\cdots", "⋯ centered ellipsis", ""),
    (r"\vdots", "⋮ vertical ellipsis", ""),
    (r"\ddots", "⋱ diagonal ellipsis", ""),
    (r"\angle", "∠ angle", ""),
    (r"\degree", "° degree", ""),
    (r"\prime", "′ prime", ""),
    (r"\checkmark", "✓ checkmark", ""),
    (r"\therefore", "∴ therefore", ""),
    (r"\because", "∵ because", ""),
    (r"\square", "□ QED square", ""),
    (r"\blacksquare", "■ QED filled square", ""),
    # Structures & fonts
    (r"\frac{a}{b}", "fraction a over b", ""),
    (r"\sqrt{x}", "√ square root", ""),
    (r"\vec{x}", "vector arrow accent", ""),
    (r"\hat{x}", "hat / estimator accent", ""),
    (r"\bar{x}", "bar / mean accent", ""),
    (r"\tilde{x}", "tilde accent", ""),
    (r"\dot{x}", "time derivative dot", ""),
    (r"\mathbb{N}", "ℕ natural numbers", ""),
    (r"\mathbb{Z}", "ℤ integers", ""),
    (r"\mathbb{Q}", "ℚ rationals", ""),
    (r"\mathbb{R}", "ℝ real numbers", ""),
    (r"\mathbb{C}", "ℂ complex numbers", ""),
    (r"\mathbb{E}", "𝔼 expectation", ""),
    (r"\mathbb{P}", "ℙ probability", ""),
    (r"\mathcal{O}", "𝒪 big-O complexity", ""),
    (r"\left(  \right)", "auto-sized parentheses", ""),
    (r"\left[  \right]", "auto-sized brackets", ""),
    (r"\left\{  \right\}", "auto-sized braces", ""),
    (r"\left\|  \right\|", "auto-sized norm bars", ""),
    (r"\begin{cases}  \end{cases}", "piecewise cases block", ""),
    (r"\begin{pmatrix}  \end{pmatrix}", "parenthesized matrix", ""),
    (r"\begin{bmatrix}  \end{bmatrix}", "bracketed matrix", ""),
]
LATEX_ENTRIES = [(cmd, desc, f"{cmd} {desc} latex".lower()) for cmd, desc, _ in LATEX_ENTRIES]

SMALL_TAG_RE = re.compile(r"</?small>")

CSS = """
window { background: transparent; }
.panel {
    background-color: rgba(20, 22, 27, 0.95);
    border: 2px solid rgba(132, 250, 216, 0.72);
    border-radius: 14px;
    padding: 14px 16px;
    color: #e6ebf5;
    min-width: 600px;
}
.tab-btn {
    background: #1e222a;
    color: #8b93a7;
    border: 1px solid #2c3545;
    border-radius: 7px;
    padding: 4px 11px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
    min-height: 0;
}
.tab-btn:hover { color: #e6ebf5; border-color: rgba(132, 250, 216, 0.45); }
.tab-btn.active {
    background: rgba(132, 250, 216, 0.14);
    color: #84fad8;
    border-color: #84fad8;
}
.search-row {
    background: #1e222a;
    border: 1px solid #354156;
    border-radius: 9px;
    padding: 4px 10px;
}
.search-row:focus-within {
    border-color: rgba(132, 250, 216, 0.72);
}
.search-entry,
.search-entry:focus-within {
    background: transparent;
    border: none;
    box-shadow: none;
    outline: none;
    color: #e6ebf5;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 13px;
}
.slist { background: transparent; }
.slist row {
    border-radius: 8px;
    padding: 6px 10px;
    margin: 1px 0;
}
.slist row:selected { background: #262d3a; }
.glyph {
    color: #e6ebf5;
    font-family: "JetBrainsMono Nerd Font", "Noto Color Emoji", "Noto Sans", sans-serif;
    font-size: 16px;
    min-width: 34px;
}
.glyph.kaomoji {
    font-size: 13px;
    min-width: 110px;
}
.glyph.latex {
    color: #84fad8;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 12px;
    min-width: 150px;
}
.recent-chip {
    background: transparent;
    color: #e6ebf5;
    border: 1px solid transparent;
    border-radius: 7px;
    padding: 3px 7px;
    font-family: "Noto Color Emoji", "JetBrainsMono Nerd Font", "Noto Sans", sans-serif;
    font-size: 18px;
    min-width: 0;
    min-height: 0;
}
.recent-chip.kaomoji {
    font-family: "JetBrainsMono Nerd Font", "Noto Sans", sans-serif;
    font-size: 13px;
    padding: 4px 8px;
}
.recent-chip.latex {
    color: #84fad8;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 12px;
    padding: 4px 8px;
}
.recent-chip:hover {
    background: rgba(255, 255, 255, 0.07);
    border-color: rgba(132, 250, 216, 0.45);
}
.recent-chip.selected {
    background: #262d3a;
    border-color: #84fad8;
}
.recent-hdr {
    color: #8b93a7;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 10px;
    font-weight: 700;
}
.slist row.sep-row {
    padding: 4px 10px;
    margin: 2px 0;
    background: transparent;
}
.sep-line {
    background-color: rgba(132, 250, 216, 0.25);
    min-height: 1px;
}
.desc {
    color: #c5ccd9;
    font-family: "Noto Sans", sans-serif;
    font-size: 12px;
}
.hint {
    color: #8b93a7;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 10px;
}
"""


def toggle_existing() -> bool:
    if PID_FILE.exists():
        try:
            old_pid = int(PID_FILE.read_text().strip())
            if old_pid != os.getpid():
                os.kill(old_pid, signal.SIGTERM)
                PID_FILE.unlink(missing_ok=True)
                return True
        except (ValueError, ProcessLookupError, PermissionError):
            PID_FILE.unlink(missing_ok=True)
    PID_FILE.write_text(str(os.getpid()))
    return False


def cleanup_pid() -> None:
    try:
        if PID_FILE.exists() and PID_FILE.read_text().strip() == str(os.getpid()):
            PID_FILE.unlink(missing_ok=True)
    except OSError:
        pass


def load_state() -> tuple[dict[str, int], list[str]]:
    if FRECENCY_FILE.is_file():
        try:
            raw = json.loads(FRECENCY_FILE.read_text(encoding="utf-8"))
            if isinstance(raw, dict):
                if "frecency" in raw or "recent" in raw:
                    freq = {str(k): int(v) for k, v in (raw.get("frecency") or {}).items()}
                    rec = [str(x) for x in (raw.get("recent") or []) if x]
                    return freq, rec
                return {str(k): int(v) for k, v in raw.items()}, []
        except (OSError, ValueError, TypeError):
            pass
    # One-time seed from rofimoji frecency & recent history if present
    counts: dict[str, int] = {}
    recent: list[str] = []
    if LEGACY_FRECENCY.is_file():
        try:
            for line in LEGACY_FRECENCY.read_text(encoding="utf-8").splitlines():
                parts = line.split(" ", 1)
                if len(parts) == 2 and parts[0].isdigit():
                    counts[parts[1]] = int(parts[0])
        except OSError:
            pass
    if LEGACY_RECENT_DIR.is_dir():
        for rf in sorted(LEGACY_RECENT_DIR.iterdir(), key=lambda p: p.stat().st_mtime, reverse=True):
            if not rf.is_file():
                continue
            try:
                for line in rf.read_text(encoding="utf-8").splitlines():
                    g = line.strip()
                    if g and g not in recent:
                        recent.append(g)
            except OSError:
                continue
            break
    return counts, recent[:MAX_RECENT_SAVED]


def save_state(counts: dict[str, int], recent: list[str]) -> None:
    try:
        FRECENCY_FILE.parent.mkdir(parents=True, exist_ok=True)
        FRECENCY_FILE.write_text(
            json.dumps({"frecency": counts, "recent": recent[:MAX_RECENT_SAVED]}, ensure_ascii=False),
            encoding="utf-8",
        )
    except OSError:
        pass


def load_tab_entries(pattern: str) -> list[tuple[str, str, str]]:
    """Return list of (glyph, description, search_blob) tuples."""
    seen: set[str] = set()
    out: list[tuple[str, str, str]] = []
    for path in sorted(DATA_DIR.glob(pattern)):
        if path.name.endswith(".additional.csv"):
            continue
        try:
            lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            continue
        for line in lines:
            if not line or " " not in line:
                continue
            glyph, raw_desc = line.split(" ", 1)
            if not glyph or glyph in seen:
                continue
            desc = SMALL_TAG_RE.sub("", raw_desc).strip()
            if not desc:
                continue
            seen.add(glyph)
            out.append((glyph, desc, f"{glyph} {desc}".lower()))
    return out


def snapshot_clipboard() -> tuple[str, bytes] | None:
    try:
        types_out = subprocess.check_output(
            [WL_PASTE, "--list-types"], text=True, stderr=subprocess.DEVNULL
        )
    except Exception:
        return None
    types = [t.strip() for t in types_out.splitlines() if t.strip()]
    if not types:
        return None
    chosen = ""
    for cand in ("image/png", "image/jpeg", "image/webp", "image/gif", "text/plain;charset=utf-8", "text/plain"):
        if cand in types:
            chosen = cand
            break
    if not chosen:
        chosen = types[0]
    try:
        data = subprocess.check_output(
            [WL_PASTE, "--no-newline", "--type", chosen], stderr=subprocess.DEVNULL
        )
        return (chosen, data)
    except Exception:
        return None


def copy_utf8(text: str) -> None:
    subprocess.run(
        [WL_COPY, "--type", "text/plain;charset=utf-8"],
        input=text.encode("utf-8"),
        check=False,
    )


def restore_clipboard_if_unchanged(old: tuple[str, bytes] | None, last_typed: bytes | None) -> None:
    if old is None or not last_typed:
        return
    try:
        cur = subprocess.check_output([WL_PASTE, "--no-newline"], stderr=subprocess.DEVNULL)
    except Exception:
        return
    if cur == last_typed:
        old_mime, old_bytes = old
        subprocess.run([WL_COPY, "--type", old_mime], input=old_bytes, check=False)


class SymbolsMenuApp(Gtk.Application):
    def __init__(self) -> None:
        super().__init__(application_id="dev.lunar.symbols-menu")
        self.tab_idx = 0
        self.tab_data: dict[int, list[tuple[str, str, str]]] = {}
        self.glyph_lookup: dict[str, tuple[str, str, str]] = {}
        self.row_glyphs: list[str | None] = []
        self.recent_glyphs: list[str] = []
        self.recent_buttons: list[Gtk.Button] = []
        self.recent_rows: list[list[int]] = []
        self.recent_idx: int | None = None
        self.frecency, self.recent = load_state()
        self.old_clip = snapshot_clipboard()
        self.last_typed: bytes | None = None
        self.inserting = False
        self.win: Gtk.ApplicationWindow | None = None
        self.tab_buttons: list[Gtk.Button] = []
        self.search: Gtk.Entry | None = None
        self.scroller: Gtk.ScrolledWindow | None = None
        self.listbox: Gtk.ListBox | None = None
        self.hint_lbl: Gtk.Label | None = None
        self._scroll_tick_id = 0

    def do_activate(self) -> None:
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

        win = Gtk.ApplicationWindow(application=self)
        win.set_title("symbols-menu")
        win.set_decorated(False)
        self.win = win

        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, "symbols-menu")
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        for edge in (LayerShell.Edge.TOP, LayerShell.Edge.BOTTOM, LayerShell.Edge.LEFT, LayerShell.Edge.RIGHT):
            LayerShell.set_anchor(win, edge, True)
        LayerShell.set_exclusive_zone(win, 0)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.EXCLUSIVE)

        panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        panel.add_css_class("panel")
        panel.set_halign(Gtk.Align.CENTER)
        panel.set_valign(Gtk.Align.CENTER)
        win.set_child(panel)

        click_ctrl = Gtk.GestureClick()
        click_ctrl.set_button(0)
        click_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)

        def on_backdrop_click(_g: Gtk.GestureClick, _n: int, x: float, y: float) -> None:
            ok, b = panel.compute_bounds(win)
            if ok and not (b.get_x() <= x <= b.get_x() + b.get_width() and b.get_y() <= y <= b.get_y() + b.get_height()):
                self.quit()

        click_ctrl.connect("pressed", on_backdrop_click)
        win.add_controller(click_ctrl)

        was_active = [False]

        def on_active(w: Gtk.Window, _pspec: object) -> None:
            if w.is_active():
                was_active[0] = True
            elif was_active[0] and not self.inserting:
                self.quit()

        win.connect("notify::is-active", on_active)

        # Category tabs right above the search bar
        tabs = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        for i, (name, _pat) in enumerate(TABS):
            btn = Gtk.Button(label=f"{i + 1} {name}")
            btn.add_css_class("tab-btn")
            btn.connect("clicked", lambda _b, idx=i: self._select_tab(idx))
            self.tab_buttons.append(btn)
            tabs.append(btn)
        panel.append(tabs)

        search_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        search_row.add_css_class("search-row")
        entry = Gtk.Entry()
        entry.set_placeholder_text("Search all symbols, emojis, kaomoji, Nerd Font, math, LaTeX…")
        entry.add_css_class("search-entry")
        entry.set_hexpand(True)
        entry.connect("changed", lambda _e: self._render())
        entry.connect("activate", lambda _e: self._insert_selected())
        self.search = entry
        search_row.append(entry)
        panel.append(search_row)

        self.recent_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self.recent_box.set_visible(False)
        panel.append(self.recent_box)

        scroller = Gtk.ScrolledWindow()
        scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroller.set_min_content_height(340)
        scroller.set_max_content_height(460)
        self.scroller = scroller
        lb = Gtk.ListBox()
        lb.add_css_class("slist")
        lb.set_selection_mode(Gtk.SelectionMode.SINGLE)
        lb.connect("row-activated", lambda _lb, row: self._insert_index(row.get_index()))
        self.listbox = lb
        scroller.set_child(lb)
        panel.append(scroller)

        hint = Gtk.Label(label="")
        hint.add_css_class("hint")
        hint.set_halign(Gtk.Align.CENTER)
        self.hint_lbl = hint
        panel.append(hint)

        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        key_ctrl.connect("key-pressed", self._on_key)
        win.add_controller(key_ctrl)

        self._select_tab(0)
        win.present()
        entry.grab_focus()

    def _get_tab_entries(self, idx: int) -> list[tuple[str, str, str]]:
        if idx in self.tab_data:
            return self.tab_data[idx]
        _name, pat = TABS[idx]
        if pat == "*latex*":
            data = list(LATEX_ENTRIES)
        elif pat == "*all*":
            seen: set[str] = set()
            data = []
            for sub_idx in range(len(TABS)):
                if TABS[sub_idx][1] == "*all*":
                    continue
                for entry in self._get_tab_entries(sub_idx):
                    if entry[0] not in seen:
                        seen.add(entry[0])
                        data.append(entry)
        else:
            data = load_tab_entries(pat)
        for entry in data:
            self.glyph_lookup.setdefault(entry[0], entry)
        self.tab_data[idx] = data
        return data

    def _search_focused(self) -> bool:
        if self.search is None:
            return False
        delegate = self.search.get_delegate()
        return self.search.has_focus() or (delegate is not None and delegate.has_focus())

    def _select_tab(self, idx: int) -> None:
        self.tab_idx = idx % len(TABS)
        for i, btn in enumerate(self.tab_buttons):
            if i == self.tab_idx:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")
        self._render()
        if self.search is not None and not self._search_focused():
            self.search.grab_focus()

    def _make_symbol_row(self, glyph: str, desc: str, is_kaomoji: bool, is_latex: bool) -> Gtk.Box:
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        gl = Gtk.Label(label=glyph)
        gl.add_css_class("glyph")
        if is_latex:
            gl.add_css_class("latex")
        elif is_kaomoji:
            gl.add_css_class("kaomoji")
        gl.set_xalign(0.0 if (is_kaomoji or is_latex) else 0.5)
        row.append(gl)

        dl = Gtk.Label(label=desc)
        dl.add_css_class("desc")
        dl.set_xalign(0.0)
        dl.set_hexpand(True)
        dl.set_ellipsize(Pango.EllipsizeMode.END)
        row.append(dl)
        return row

    def _set_recent_idx(self, idx: int | None) -> None:
        self.recent_idx = idx
        for i, btn in enumerate(self.recent_buttons):
            if idx is not None and i == idx:
                btn.add_css_class("selected")
            else:
                btn.remove_css_class("selected")
        if idx is not None and self.listbox is not None:
            self.listbox.unselect_all()

    def _first_list_row_idx(self) -> int | None:
        for i, g in enumerate(self.row_glyphs):
            if g is not None:
                return i
        return None

    def _render(self) -> None:
        if self.listbox is None:
            return
        while (child := self.listbox.get_first_child()) is not None:
            self.listbox.remove(child)
        while (child := self.recent_box.get_first_child()) is not None:
            self.recent_box.remove(child)
        self.row_glyphs = []
        self.recent_glyphs = []
        self.recent_buttons = []
        self.recent_rows = []
        self.recent_idx = None

        tab_name = TABS[self.tab_idx][0]
        query = (self.search.get_text() if self.search else "").strip().lower()
        source = self._get_tab_entries(self.tab_idx)
        if query:
            matches = [e for e in source if query in e[2]]
        else:
            matches = list(source)

        # Float frequently used items to the top; keep original order for ties.
        matches.sort(key=lambda e: -self.frecency.get(e[0], 0))
        total = len(matches)
        is_kaomoji = tab_name == "Kaomoji"
        is_latex = tab_name == "LaTeX"

        recent_candidates: list[str] = []
        if tab_name == "All" and not query and self.recent:
            for g in self.recent:
                if g in self.glyph_lookup and g not in recent_candidates:
                    recent_candidates.append(g)

        recent_shown: list[str] = []
        if recent_candidates:
            max_row_w = RECENT_DEFAULT_WIDTH
            if self.search is not None and self.search.get_width() > 200:
                max_row_w = self.search.get_width()

            rows_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
            self.recent_box.append(rows_wrap)

            cur_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=RECENT_ROW_GAP)
            rows_wrap.append(cur_row)
            self.recent_rows.append([])
            row_w = 0

            for g in recent_candidates:
                _g, desc, _blob = self.glyph_lookup[g]
                btn = Gtk.Button()
                btn.add_css_class("recent-chip")
                if g.startswith("\\"):
                    btn.add_css_class("latex")
                elif len(g) > 2:
                    btn.add_css_class("kaomoji")
                btn.set_can_focus(False)
                btn.set_tooltip_text(desc)
                lbl = Gtk.Label(label=g)
                lbl.set_ellipsize(Pango.EllipsizeMode.END)
                lbl.set_max_width_chars(24)
                btn.set_child(lbl)
                btn.connect("clicked", lambda _b, glyph=g: self._insert_glyph(glyph))

                cur_row.append(btn)
                _min_w, nat_w, _, _ = btn.measure(Gtk.Orientation.HORIZONTAL, -1)
                item_w = max(nat_w, 28)

                if row_w > 0 and row_w + RECENT_ROW_GAP + item_w > max_row_w:
                    cur_row.remove(btn)
                    if len(self.recent_rows) >= MAX_RECENT_ROWS:
                        break
                    cur_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=RECENT_ROW_GAP)
                    rows_wrap.append(cur_row)
                    self.recent_rows.append([])
                    cur_row.append(btn)
                    row_w = item_w
                else:
                    row_w = item_w if row_w == 0 else row_w + RECENT_ROW_GAP + item_w

                idx = len(self.recent_glyphs)
                self.recent_glyphs.append(g)
                self.recent_buttons.append(btn)
                self.recent_rows[-1].append(idx)
                recent_shown.append(g)

            if recent_shown:
                sep = Gtk.Separator(orientation=Gtk.Orientation.HORIZONTAL)
                sep.add_css_class("sep-line")
                self.recent_box.append(sep)
                self.recent_box.set_visible(True)
            else:
                self.recent_box.set_visible(False)
        else:
            self.recent_box.set_visible(False)

        recent_set = set(recent_shown)
        body = [e for e in matches if e[0] not in recent_set][:MAX_RENDER]
        for glyph, desc, _blob in body:
            row_is_latex = is_latex or (tab_name == "All" and glyph.startswith("\\"))
            row_is_kaomoji = is_kaomoji or (tab_name == "All" and len(glyph) > 2 and not row_is_latex)
            self.listbox.append(self._make_symbol_row(glyph, desc, row_is_kaomoji, row_is_latex))
            self.row_glyphs.append(glyph)

        if self.hint_lbl is not None:
            shown = len(body)
            count = f"{shown}/{total}" if total > shown else f"{total}"
            self.hint_lbl.set_text(
                f"Tab / Alt+1–{len(TABS)} Group  ·  Arrows Select  ·  Enter Insert  ·  Alt+c Copy  ·  Esc Close  ·  {count}"
            )

        if recent_shown:
            self._set_recent_idx(0)
            adj = self.scroller.get_vadjustment() if self.scroller else None
            if adj is not None:
                adj.set_value(adj.get_lower())
        else:
            first_idx = self._first_list_row_idx()
            if first_idx is not None:
                first = self.listbox.get_row_at_index(first_idx)
                if first is not None:
                    self.listbox.select_row(first)
                    self._queue_scroll_to_selected()

    def _scroll_to_selected(self) -> bool:
        if self.scroller is None or self.listbox is None:
            return False
        row = self.listbox.get_selected_row()
        if row is None or not row.get_mapped():
            return False
        adj = self.scroller.get_vadjustment()
        if adj is None or adj.get_page_size() <= 0:
            return False
        if row.get_index() == 0:
            adj.set_value(adj.get_lower())
            return True
        if row.get_height() <= 0:
            return False
        ok, bounds = row.compute_bounds(self.listbox)
        if not ok or bounds.get_height() <= 0:
            return False
        pad = 2.0
        top = max(adj.get_lower(), bounds.get_y() - pad)
        bottom = min(adj.get_upper(), bounds.get_y() + bounds.get_height() + pad)
        adj.clamp_page(top, bottom)
        return True

    def _queue_scroll_to_selected(self) -> None:
        if self.listbox is None or self._scroll_tick_id:
            return
        attempts = [0]

        def on_tick(_widget: Gtk.Widget, _clock: Gdk.FrameClock) -> bool:
            attempts[0] += 1
            if self._scroll_to_selected() or attempts[0] >= 6:
                self._scroll_tick_id = 0
                return GLib.SOURCE_REMOVE
            return GLib.SOURCE_CONTINUE

        self._scroll_tick_id = self.listbox.add_tick_callback(on_tick)

    def _recent_row_pos(self, idx: int) -> tuple[int, int]:
        for r, row_idxs in enumerate(self.recent_rows):
            if idx in row_idxs:
                return r, row_idxs.index(idx)
        return 0, 0

    def _move_sel(self, delta: int) -> None:
        if self.listbox is None:
            return
        if self.recent_idx is not None and self.recent_rows:
            r, c = self._recent_row_pos(self.recent_idx)
            if delta > 0:
                if r + 1 < len(self.recent_rows) and self.recent_rows[r + 1]:
                    nxt_row = self.recent_rows[r + 1]
                    self._set_recent_idx(nxt_row[min(c, len(nxt_row) - 1)])
                else:
                    first_idx = self._first_list_row_idx()
                    if first_idx is not None:
                        self._set_recent_idx(None)
                        row = self.listbox.get_row_at_index(first_idx)
                        if row is not None:
                            self.listbox.select_row(row)
                            if not self._scroll_to_selected():
                                self._queue_scroll_to_selected()
            elif delta < 0:
                if r - 1 >= 0 and self.recent_rows[r - 1]:
                    prev_row = self.recent_rows[r - 1]
                    self._set_recent_idx(prev_row[min(c, len(prev_row) - 1)])
            return

        if not self.row_glyphs:
            return
        row = self.listbox.get_selected_row()
        cur = row.get_index() if row is not None else -1
        nxt = cur + delta
        while 0 <= nxt < len(self.row_glyphs) and self.row_glyphs[nxt] is None:
            nxt += delta
        if nxt < 0 and self.recent_rows and self.recent_rows[-1]:
            self._set_recent_idx(self.recent_rows[-1][0])
            return
        if not (0 <= nxt < len(self.row_glyphs)):
            return
        target = self.listbox.get_row_at_index(nxt)
        if target is not None:
            self.listbox.select_row(target)
            if not self._scroll_to_selected():
                self._queue_scroll_to_selected()

    def _move_recent_h(self, delta: int) -> bool:
        if self.recent_idx is None or not self.recent_glyphs:
            return False
        nxt = self.recent_idx + delta
        if 0 <= nxt < len(self.recent_glyphs):
            self._set_recent_idx(nxt)
        return True

    def _bump_frecency(self, glyph: str) -> None:
        self.frecency[glyph] = self.frecency.get(glyph, 0) + 1
        self.recent = [glyph] + [g for g in self.recent if g != glyph]
        self.recent = self.recent[:MAX_RECENT_SAVED]
        save_state(self.frecency, self.recent)

    def _active_glyph(self) -> str | None:
        if self.recent_idx is not None and 0 <= self.recent_idx < len(self.recent_glyphs):
            return self.recent_glyphs[self.recent_idx]
        if self.listbox is None:
            return None
        row = self.listbox.get_selected_row()
        if row is None:
            return None
        idx = row.get_index()
        if 0 <= idx < len(self.row_glyphs):
            return self.row_glyphs[idx]
        return None

    def _copy_selected(self) -> None:
        glyph = self._active_glyph()
        if glyph is not None:
            copy_utf8(glyph)
            self.last_typed = None  # Explicit copy: don't restore old clipboard on exit
            self._bump_frecency(glyph)
            subprocess.run([NOTIFY, "-a", "Symbols", "-t", "1500", "Copied", glyph], check=False)

    def _insert_selected(self) -> None:
        glyph = self._active_glyph()
        if glyph is not None:
            self._insert_glyph(glyph)

    def _insert_index(self, idx: int) -> None:
        if 0 <= idx < len(self.row_glyphs) and self.row_glyphs[idx] is not None:
            self._insert_glyph(self.row_glyphs[idx])

    def _insert_glyph(self, glyph: str) -> None:
        if self.inserting or self.win is None:
            return
        self.inserting = True
        copy_utf8(glyph)
        self.last_typed = glyph.encode("utf-8")
        self._bump_frecency(glyph)

        # Release keyboard grab temporarily so Shift+Insert pastes into the target app
        # while keeping the picker open and visible.
        LayerShell.set_keyboard_mode(self.win, LayerShell.KeyboardMode.NONE)

        def do_paste() -> bool:
            subprocess.run([WTYPE, "-M", "shift", "-P", "Insert", "-p", "Insert", "-m", "shift"], check=False)

            def restore_focus() -> bool:
                if self.win is not None:
                    LayerShell.set_keyboard_mode(self.win, LayerShell.KeyboardMode.EXCLUSIVE)
                    if self.search is not None and not self._search_focused():
                        self.search.grab_focus()
                self.inserting = False
                return False

            GLib.timeout_add(45, restore_focus)
            return False

        GLib.timeout_add(45, do_paste)

    def _on_key(
        self, _ctrl: Gtk.EventControllerKey, keyval: int, _keycode: int, state: Gdk.ModifierType
    ) -> bool:
        alt = bool(state & Gdk.ModifierType.ALT_MASK)
        ctrl = bool(state & Gdk.ModifierType.CONTROL_MASK)
        sup = bool(state & Gdk.ModifierType.SUPER_MASK)
        if keyval == Gdk.KEY_Escape or (sup and keyval == Gdk.KEY_period):
            self.quit()
            return True
        if ctrl and not alt and not sup and keyval in (Gdk.KEY_a, Gdk.KEY_A) and self.search is not None:
            if not self._search_focused():
                self.search.grab_focus()
                self.search.select_region(0, -1)
                return True
            return False
        if keyval == Gdk.KEY_Tab or (alt and keyval == Gdk.KEY_Right):
            self._select_tab(self.tab_idx + 1)
            return True
        if keyval == Gdk.KEY_ISO_Left_Tab or (alt and keyval == Gdk.KEY_Left):
            self._select_tab(self.tab_idx - 1)
            return True
        if alt and Gdk.KEY_1 <= keyval <= Gdk.KEY_6:
            idx = keyval - Gdk.KEY_1
            if idx < len(TABS):
                self._select_tab(idx)
                return True
        if alt and keyval in (Gdk.KEY_c, Gdk.KEY_C):
            self._copy_selected()
            return True
        if not alt and not ctrl and keyval == Gdk.KEY_Left and (not self.search or not self.search.get_text()):
            if self._move_recent_h(-1):
                return True
        if not alt and not ctrl and keyval == Gdk.KEY_Right and (not self.search or not self.search.get_text()):
            if self._move_recent_h(1):
                return True
        if ctrl and not alt and not sup and keyval in (Gdk.KEY_h, Gdk.KEY_H):
            self._move_recent_h(-1)
            return True
        if ctrl and not alt and not sup and keyval in (Gdk.KEY_l, Gdk.KEY_L):
            self._move_recent_h(1)
            return True
        if keyval == Gdk.KEY_Down or (ctrl and not alt and not sup and keyval in (Gdk.KEY_j, Gdk.KEY_J, Gdk.KEY_n, Gdk.KEY_N)):
            self._move_sel(1)
            return True
        if keyval == Gdk.KEY_Up or (ctrl and not alt and not sup and keyval in (Gdk.KEY_k, Gdk.KEY_K, Gdk.KEY_p, Gdk.KEY_P)):
            self._move_sel(-1)
            return True
        if keyval == Gdk.KEY_Page_Down or (ctrl and not alt and not sup and keyval in (Gdk.KEY_f, Gdk.KEY_F, Gdk.KEY_d, Gdk.KEY_D)):
            self._move_sel(8)
            return True
        if keyval == Gdk.KEY_Page_Up or (ctrl and not alt and not sup and keyval in (Gdk.KEY_b, Gdk.KEY_B, Gdk.KEY_u, Gdk.KEY_U)):
            self._move_sel(-8)
            return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            self._insert_selected()
            return True
        return False


def main() -> int:
    if toggle_existing():
        return 0
    app = SymbolsMenuApp()
    try:
        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (app.quit(), False)[1])
        return app.run(None)
    finally:
        if app.last_typed is not None:
            import time
            time.sleep(0.15)
            restore_clipboard_if_unchanged(app.old_clip, app.last_typed)
        cleanup_pid()


if __name__ == "__main__":
    raise SystemExit(main())
