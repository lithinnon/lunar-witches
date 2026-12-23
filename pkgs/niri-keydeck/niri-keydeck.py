#!@PYTHON@
"""Tabbed bottom-anchored hotkey deck overlay for Niri.

Parses ~/.config/niri/config.kdl directly (section comments + hotkey-overlay-title)
as the single source of truth. Runs on demand and exits cleanly on dismiss (0 idle RAM).
"""

import ctypes
import os
import re
import signal
import sys
from pathlib import Path

# Load libgtk4-layer-shell before libwayland-client without polluting LD_PRELOAD for children.
ctypes.CDLL("@LAYER_SHELL_LIB@", mode=ctypes.RTLD_GLOBAL)

import gi  # noqa: E402

gi.require_version("Gdk", "4.0")
gi.require_version("GLibUnix", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from gi.repository import Gdk, GLib, GLibUnix, Gtk, Pango, Gtk4LayerShell as LayerShell  # noqa: E402

PID_FILE = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "niri-keydeck.pid"

KEY_LABELS = {
    "Slash": "/",
    "Period": ".",
    "Comma": ",",
    "Minus": "-",
    "Equal": "=",
    "Return": "Enter",
    "Escape": "Esc",
    "Space": "Space",
    "Left": "←",
    "Right": "→",
    "Up": "↑",
    "Down": "↓",
    "XF86AudioRaiseVolume": "Vol+",
    "XF86AudioLowerVolume": "Vol−",
    "XF86AudioMute": "Mute",
    "XF86AudioMicMute": "Mic",
    "XF86AudioPlay": "Play",
    "XF86AudioNext": "Next",
    "XF86AudioPrev": "Prev",
    "XF86MonBrightnessUp": "Bright+",
    "XF86MonBrightnessDown": "Bright−",
    "XF86Display": "Display",
    "XF86Launch3": "ROG",
}

CSS = """
window {
    background: transparent;
}
.deck-shell {
    background-color: rgba(20, 22, 27, 0.95);
    border: 2px solid rgba(132, 250, 216, 0.72);
    border-radius: 14px;
    padding: 14px 20px 16px 20px;
    color: #e6ebf5;
}
.deck-title {
    color: #84fad8;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
}
.deck-hint {
    color: #8b93a7;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 11.5px;
}
.tab-btn {
    background: #1e222a;
    color: #8b93a7;
    border: 1px solid #2c3545;
    border-radius: 7px;
    padding: 5px 12px;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 12.5px;
    font-weight: 600;
    min-height: 0;
}
.tab-btn:hover {
    color: #e6ebf5;
    border-color: rgba(132, 250, 216, 0.45);
}
.tab-btn.active {
    background: rgba(132, 250, 216, 0.14);
    color: #84fad8;
    border-color: #84fad8;
}
.close-btn {
    background: transparent;
    color: #8b93a7;
    border: none;
    border-radius: 6px;
    padding: 2px 8px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 14px;
    min-height: 0;
}
.close-btn:hover {
    background: rgba(255, 107, 122, 0.16);
    color: #ff6b7a;
}
.bind-card {
    background: #1e222a;
    border: 1px solid #262d3a;
    border-radius: 8px;
    padding: 7px 12px;
}
.keycap {
    background: #14161b;
    color: #84fad8;
    border: 1px solid #354156;
    border-bottom: 2px solid #354156;
    border-radius: 5px;
    padding: 2px 7px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
}
.plus-sep {
    color: #5d677c;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    margin: 0 2px;
}
.bind-desc {
    color: #e6ebf5;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 12.5px;
}
"""


def toggle_existing() -> bool:
    """If an instance is already running, terminate it and signal caller to exit."""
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


def prettify_action(body: str) -> str:
    body = body.strip().rstrip(";")
    m = re.match(r'^spawn\s+"([^"]+)"(?:\s+"([^"]+)")?', body)
    if m:
        cmd = Path(m.group(1)).name
        arg = m.group(2)
        return f"{cmd} {arg}" if arg else cmd
    return body.replace("-", " ").title()


def parse_config(path: Path) -> list[tuple[str, list[tuple[str, str]]]]:
    if not path.is_file():
        return [("Missing", [("!", f"Config not found: {path}")])]

    lines = path.read_text(encoding="utf-8").splitlines()
    in_binds = False
    depth = 0
    current_section = "General"
    sections: dict[str, list[tuple[str, str]]] = {}

    title_re = re.compile(r'hotkey-overlay-title=(null|"([^"]*)")')

    for raw in lines:
        line = raw.strip()
        if not in_binds:
            if re.match(r"^binds\s*\{", line):
                in_binds = True
                depth = line.count("{") - line.count("}")
            continue

        if depth <= 0:
            break

        if depth == 1 and line.startswith("//"):
            heading = line.lstrip("/").strip()
            if heading:
                current_section = heading
            continue

        if depth == 1 and line and "{" in line and "}" in line:
            head, rest = line.split("{", 1)
            action = rest.rsplit("}", 1)[0]
            key = head.strip().split()[0]

            title_match = title_re.search(head)
            if title_match:
                if title_match.group(1) == "null":
                    continue
                desc = title_match.group(2)
            else:
                desc = prettify_action(action)

            sections.setdefault(current_section, []).append((key, desc))

        depth += line.count("{") - line.count("}")
        if depth <= 0:
            break

    return [(name, items) for name, items in sections.items() if items]


def build_keycaps(combo: str) -> Gtk.Box:
    box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=0)
    box.set_valign(Gtk.Align.CENTER)
    parts = combo.split("+")
    for idx, part in enumerate(parts):
        if idx > 0:
            sep = Gtk.Label(label="+")
            sep.add_css_class("plus-sep")
            box.append(sep)
        cap = Gtk.Label(label=KEY_LABELS.get(part, part))
        cap.add_css_class("keycap")
        box.append(cap)
    return box


class KeydeckApp(Gtk.Application):
    def __init__(self, tabs: list[tuple[str, list[tuple[str, str]]]]) -> None:
        super().__init__(application_id="dev.lunar.niri-keydeck")
        self.tabs = tabs
        self.tab_buttons: list[Gtk.Button] = []
        self.stack: Gtk.Stack | None = None
        self.active_idx = 0

    def do_activate(self) -> None:
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )

        win = Gtk.ApplicationWindow(application=self)
        win.set_title("niri-keydeck")
        win.set_decorated(False)

        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, "niri-keydeck")
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        for edge in (LayerShell.Edge.TOP, LayerShell.Edge.BOTTOM, LayerShell.Edge.LEFT, LayerShell.Edge.RIGHT):
            LayerShell.set_anchor(win, edge, True)
        LayerShell.set_exclusive_zone(win, 0)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.EXCLUSIVE)

        shell = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        shell.add_css_class("deck-shell")
        shell.set_size_request(1180, -1)
        shell.set_halign(Gtk.Align.CENTER)
        shell.set_valign(Gtk.Align.END)
        shell.set_margin_bottom(16)
        win.set_child(shell)

        click_ctrl = Gtk.GestureClick()
        click_ctrl.set_button(0)
        click_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)

        def on_backdrop_click(_g: Gtk.GestureClick, _n: int, x: float, y: float) -> None:
            ok, b = shell.compute_bounds(win)
            if ok and not (b.get_x() <= x <= b.get_x() + b.get_width() and b.get_y() <= y <= b.get_y() + b.get_height()):
                self.quit()

        click_ctrl.connect("pressed", on_backdrop_click)
        win.add_controller(click_ctrl)

        was_active = [False]

        def on_active(w: Gtk.Window, _pspec: object) -> None:
            if w.is_active():
                was_active[0] = True
            elif was_active[0]:
                self.quit()

        win.connect("notify::is-active", on_active)

        # Header row: title + tabs + hint + close
        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        title = Gtk.Label(label="KEYDECK")
        title.add_css_class("deck-title")
        header.append(title)

        tab_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        tab_bar.set_hexpand(True)
        for idx, (name, _) in enumerate(self.tabs):
            btn = Gtk.Button(label=f"{idx + 1} {name}")
            btn.add_css_class("tab-btn")
            btn.set_can_focus(False)
            btn.connect("clicked", lambda _b, i=idx: self.select_tab(i))
            self.tab_buttons.append(btn)
            tab_bar.append(btn)
        header.append(tab_bar)

        hint = Gtk.Label(label=f"←/→ Tab  ·  1–{len(self.tabs)} Jump  ·  Esc Close")
        hint.add_css_class("deck-hint")
        header.append(hint)

        close_btn = Gtk.Button(label="×")
        close_btn.add_css_class("close-btn")
        close_btn.set_can_focus(False)
        close_btn.connect("clicked", lambda _b: self.quit())
        header.append(close_btn)
        shell.append(header)

        # Content stack: responsive grid of keycap + description cards
        stack = Gtk.Stack()
        stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        stack.set_transition_duration(120)
        self.stack = stack

        for idx, (_name, items) in enumerate(self.tabs):
            flow = Gtk.FlowBox()
            flow.set_selection_mode(Gtk.SelectionMode.NONE)
            flow.set_homogeneous(True)
            flow.set_row_spacing(8)
            flow.set_column_spacing(10)
            flow.set_min_children_per_line(2)
            flow.set_max_children_per_line(3)
            flow.set_valign(Gtk.Align.START)

            for key, desc in items:
                card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
                card.add_css_class("bind-card")
                card.append(build_keycaps(key))

                label = Gtk.Label(label=desc)
                label.add_css_class("bind-desc")
                label.set_xalign(0.0)
                label.set_hexpand(True)
                label.set_ellipsize(Pango.EllipsizeMode.END)
                card.append(label)
                flow.append(card)

            stack.add_named(flow, str(idx))

        shell.append(stack)
        self.select_tab(0)

        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        key_ctrl.connect("key-pressed", self.on_key_pressed)
        win.add_controller(key_ctrl)

        win.present()

    def select_tab(self, idx: int) -> None:
        if not self.tabs:
            return
        self.active_idx = idx % len(self.tabs)
        if self.stack is not None:
            self.stack.set_visible_child_name(str(self.active_idx))
        for i, btn in enumerate(self.tab_buttons):
            if i == self.active_idx:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")

    def on_key_pressed(
        self, _ctrl: Gtk.EventControllerKey, keyval: int, _keycode: int, state: Gdk.ModifierType
    ) -> bool:
        if keyval in (Gdk.KEY_Escape, Gdk.KEY_q):
            self.quit()
            return True
        if keyval in (Gdk.KEY_Right, Gdk.KEY_l):
            self.select_tab(self.active_idx + 1)
            return True
        if keyval in (Gdk.KEY_Left, Gdk.KEY_h):
            self.select_tab(self.active_idx - 1)
            return True
        if keyval == Gdk.KEY_Tab:
            self.select_tab(self.active_idx + 1)
            return True
        if keyval == Gdk.KEY_ISO_Left_Tab:
            self.select_tab(self.active_idx - 1)
            return True
        if keyval in (Gdk.KEY_slash, Gdk.KEY_question) and (state & Gdk.ModifierType.SUPER_MASK):
            self.quit()
            return True
        if Gdk.KEY_1 <= keyval <= Gdk.KEY_9:
            target = keyval - Gdk.KEY_1
            if target < len(self.tabs):
                self.select_tab(target)
                return True
        return False


def main() -> int:
    if toggle_existing():
        return 0
    xdg_cfg = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config"))
    tabs = parse_config(xdg_cfg / "niri" / "config.kdl")
    try:
        app = KeydeckApp(tabs)
        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (app.quit(), False)[1])
        return app.run(None)
    finally:
        cleanup_pid()


if __name__ == "__main__":
    raise SystemExit(main())
