#!@PYTHON@
"""Plasma-style clickable display switcher OSD for Niri.

Supports Extend, External only, Internal only, and wl-mirror based Mirroring.
Runs on demand as a centered layer-shell overlay and exits immediately after selection.
"""

import ctypes
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

# Load libgtk4-layer-shell before libwayland-client without leaking LD_PRELOAD into wl-mirror.
ctypes.CDLL("@LAYER_SHELL_LIB@", mode=ctypes.RTLD_GLOBAL)

import gi  # noqa: E402

gi.require_version("Gdk", "4.0")
gi.require_version("GLibUnix", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Gtk4LayerShell", "1.0")

from gi.repository import Gdk, GLib, GLibUnix, Gtk, Gtk4LayerShell as LayerShell  # noqa: E402

NIRI = "@NIRI@"
WL_MIRROR = "@WL_MIRROR@"
PKILL = "@PKILL@"
NOTIFY = "@NOTIFY_SEND@"
PID_FILE = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "niri-display-osd.pid"

CSS = """
window {
    background: transparent;
}
.osd-shell {
    background-color: rgba(20, 22, 27, 0.94);
    border: 2px solid rgba(132, 250, 216, 0.72);
    border-radius: 16px;
    padding: 18px 22px 16px 22px;
    color: #e6ebf5;
}
.osd-title {
    color: #84fad8;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: 0.05em;
}
.osd-sub {
    color: #8b93a7;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 11.5px;
}
.mode-card {
    background: #1e222a;
    border: 2px solid #2c3545;
    border-radius: 12px;
    padding: 16px 14px;
    min-width: 128px;
    color: #e6ebf5;
}
.mode-card:hover {
    border-color: rgba(132, 250, 216, 0.65);
    background: #232833;
}
.mode-card.active {
    border-color: #84fad8;
    background: rgba(132, 250, 216, 0.12);
}
.mode-card.selected {
    border-color: #84fad8;
    background: #262e3b;
}
.mode-card:disabled {
    opacity: 0.35;
}
.mode-glyph {
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 28px;
    color: #84fad8;
}
.mode-label {
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 13.5px;
    font-weight: 700;
    color: #e6ebf5;
}
.mode-desc {
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 10.5px;
    color: #8b93a7;
}
.mode-key {
    color: #5d677c;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 10.5px;
    margin-top: 2px;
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


def connected_drm_outputs() -> list[str]:
    found: list[str] = []
    for status_file in sorted(Path("/sys/class/drm").glob("card*-*/status")):
        try:
            if status_file.read_text().strip() == "connected":
                # card1-HDMI-A-1 -> HDMI-A-1
                name = status_file.parent.name.split("-", 1)[1]
                found.append(name)
        except OSError:
            continue
    return found


def niri_outputs_json() -> dict:
    try:
        raw = subprocess.check_output([NIRI, "msg", "--json", "outputs"], text=True)
        return json.loads(raw)
    except Exception:
        return {}


def niri_focused_output_name() -> str | None:
    try:
        raw = subprocess.check_output([NIRI, "msg", "--json", "focused-output"], text=True)
        return json.loads(raw).get("name")
    except Exception:
        return None


def active_mirror_target() -> tuple[str, str] | None:
    """Return (source, target) if a wl-mirror process is running, else None."""
    for proc in Path("/proc").iterdir():
        if not proc.name.isdigit():
            continue
        try:
            cmdline = (proc / "cmdline").read_bytes().decode("utf-8", errors="ignore").split("\0")
        except OSError:
            continue
        if not cmdline or not cmdline[0].endswith("wl-mirror"):
            continue
        dst = ""
        src = ""
        i = 1
        while i < len(cmdline):
            tok = cmdline[i]
            if tok == "--fullscreen-output" and i + 1 < len(cmdline):
                dst = cmdline[i + 1]
                i += 2
                continue
            if tok == "--scaling" and i + 1 < len(cmdline):
                i += 2
                continue
            if tok.startswith("-") or not tok:
                i += 1
                continue
            src = tok
            i += 1
        if src and dst:
            return (src, dst)
    return None


def fmt_output_summary(name: str, info: dict | None) -> str:
    if not info or info.get("current_mode") is None:
        return f"{name} (off)"
    modes = info.get("modes") or []
    idx = info["current_mode"]
    if 0 <= idx < len(modes):
        m = modes[idx]
        hz = m["refresh_rate"] / 1000.0
        return f"{name} {m['width']}×{m['height']}@{hz:.0f}Hz"
    return name


def kill_mirrors() -> None:
    subprocess.run([PKILL, "-x", "wl-mirror"], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def niri_output(name: str, *args: str) -> None:
    subprocess.run([NIRI, "msg", "output", name, *args], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def notify(body: str) -> None:
    subprocess.run([NOTIFY, "-a", "Display", "-t", "2200", "Display Mode", body], check=False)


def apply_mode(mode_id: str, internal: str, external: str | None) -> None:
    if mode_id == "internal":
        kill_mirrors()
        niri_output(internal, "on")
        if external:
            niri_output(external, "off")
        notify(f"Internal only ({internal})")
        return

    if not external:
        return

    if mode_id == "external":
        kill_mirrors()
        niri_output(external, "on")
        niri_output(internal, "off")
        notify(f"External only ({external})")
    elif mode_id == "extend":
        kill_mirrors()
        niri_output(external, "on")
        niri_output(internal, "on")
        time.sleep(0.15)
        info = niri_outputs_json().get(external, {})
        ext_w = (info.get("logical") or {}).get("width", 3440)
        niri_output(external, "position", "set", "0", "0")
        niri_output(internal, "position", "set", str(ext_w), "0")
        notify(f"Extend ({external} + {internal})")
    elif mode_id == "mirror_ext":
        kill_mirrors()
        niri_output(internal, "on")
        niri_output(external, "on")
        time.sleep(0.2)
        subprocess.Popen(
            [WL_MIRROR, "--fullscreen-output", external, "--scaling", "fit", internal],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        notify(f"Mirror {internal} → {external}")
    elif mode_id == "mirror_int":
        kill_mirrors()
        niri_output(external, "on")
        niri_output(internal, "on")
        time.sleep(0.2)
        subprocess.Popen(
            [WL_MIRROR, "--fullscreen-output", internal, "--scaling", "fit", external],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        notify(f"Mirror {external} → {internal}")


class DisplayOsdApp(Gtk.Application):
    def __init__(self) -> None:
        super().__init__(application_id="dev.lunar.niri-display-osd")
        connected = connected_drm_outputs()
        self.outputs_info = niri_outputs_json()

        internals = [o for o in connected if o.startswith("eDP")]
        externals = [o for o in connected if not o.startswith("eDP")]
        self.internal = internals[0] if internals else (connected[0] if connected else "eDP-1")
        self.external = externals[0] if externals else None

        self.active_mode = self._detect_active_mode()
        self.modes = [
            ("extend", "󰍺", "Extend", f"Side-by-side", bool(self.external)),
            ("external", "󰍹", "External", self.external or "None", bool(self.external)),
            ("internal", "󰌢", "Internal", self.internal, True),
            ("mirror_ext", "󰹑", "Mirror → Ext", f"{self.internal} on {self.external or '—'}", bool(self.external)),
            ("mirror_int", "󰹑", "Mirror → Int", f"{self.external or '—'} on {self.internal}", bool(self.external)),
        ]
        self.chosen_mode: str | None = None
        self.button_groups: list[list[Gtk.Button]] = []
        enabled_indices = [i for i, m in enumerate(self.modes) if m[4]]
        self.selected = next(
            (i for i, m in enumerate(self.modes) if m[0] == self.active_mode and m[4]),
            enabled_indices[0] if enabled_indices else 0,
        )

    def _detect_active_mode(self) -> str:
        mirror = active_mirror_target()
        if mirror:
            src, dst = mirror
            if dst == self.external and src == self.internal:
                return "mirror_ext"
            if dst == self.internal and src == self.external:
                return "mirror_int"
        int_on = (self.outputs_info.get(self.internal) or {}).get("current_mode") is not None
        ext_on = bool(self.external) and (self.outputs_info.get(self.external) or {}).get("current_mode") is not None
        if int_on and ext_on:
            return "extend"
        if ext_on and not int_on:
            return "external"
        return "internal"

    def _build_window(self, monitor: Gdk.Monitor | None, exclusive_kbd: bool) -> Gtk.ApplicationWindow:
        win = Gtk.ApplicationWindow(application=self)
        win.set_title("niri-display-osd")
        win.set_decorated(False)

        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, "niri-display-osd")
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        if monitor is not None:
            LayerShell.set_monitor(win, monitor)
        for edge in (LayerShell.Edge.TOP, LayerShell.Edge.BOTTOM, LayerShell.Edge.LEFT, LayerShell.Edge.RIGHT):
            LayerShell.set_anchor(win, edge, True)
        LayerShell.set_exclusive_zone(win, 0)
        LayerShell.set_keyboard_mode(
            win,
            LayerShell.KeyboardMode.EXCLUSIVE if exclusive_kbd else LayerShell.KeyboardMode.NONE,
        )

        shell = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        shell.add_css_class("osd-shell")
        shell.set_halign(Gtk.Align.CENTER)
        shell.set_valign(Gtk.Align.CENTER)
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

        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        title = Gtk.Label(label="DISPLAY MODE")
        title.add_css_class("osd-title")
        title.set_hexpand(True)
        title.set_xalign(0.0)
        header.append(title)

        summaries = [fmt_output_summary(self.internal, self.outputs_info.get(self.internal))]
        if self.external:
            summaries.insert(0, fmt_output_summary(self.external, self.outputs_info.get(self.external)))
        sub = Gtk.Label(label="  ·  ".join(summaries))
        sub.add_css_class("osd-sub")
        header.append(sub)
        shell.append(header)

        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        group: list[Gtk.Button] = []
        for idx, (mode_id, glyph, label, desc, enabled) in enumerate(self.modes):
            btn = Gtk.Button()
            btn.add_css_class("mode-card")
            btn.set_can_focus(False)
            if mode_id == self.active_mode:
                btn.add_css_class("active")
            btn.set_sensitive(enabled)

            inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
            inner.set_halign(Gtk.Align.CENTER)

            g_lbl = Gtk.Label(label=glyph)
            g_lbl.add_css_class("mode-glyph")
            inner.append(g_lbl)

            t_lbl = Gtk.Label(label=label)
            t_lbl.add_css_class("mode-label")
            inner.append(t_lbl)

            d_lbl = Gtk.Label(label=desc)
            d_lbl.add_css_class("mode-desc")
            inner.append(d_lbl)

            k_lbl = Gtk.Label(label=f"[{idx + 1}]")
            k_lbl.add_css_class("mode-key")
            inner.append(k_lbl)

            btn.set_child(inner)
            btn.connect("clicked", lambda _b, mid=mode_id: self.choose(mid))
            group.append(btn)
            row.append(btn)
        self.button_groups.append(group)
        shell.append(row)

        footer = Gtk.Label(label="Click or press 1–5  ·  ←/→ + Enter  ·  Esc cancel")
        footer.add_css_class("osd-sub")
        footer.set_halign(Gtk.Align.CENTER)
        shell.append(footer)

        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        key_ctrl.connect("key-pressed", self.on_key_pressed)
        win.add_controller(key_ctrl)

        return win

    def do_activate(self) -> None:
        display = Gdk.Display.get_default()
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            display,
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )

        monitors_model = display.get_monitors()
        monitors = [monitors_model.get_item(i) for i in range(monitors_model.get_n_items())]
        if not monitors:
            win = self._build_window(None, True)
            self._update_selected()
            win.present()
            return

        focused = niri_focused_output_name()
        kbd_idx = next(
            (i for i, m in enumerate(monitors) if focused and m.get_connector() == focused),
            0,
        )
        windows = [self._build_window(mon, i == kbd_idx) for i, mon in enumerate(monitors)]
        self._update_selected()
        for win in windows:
            win.present()

    def _update_selected(self) -> None:
        for group in self.button_groups:
            for i, btn in enumerate(group):
                if i == self.selected:
                    btn.add_css_class("selected")
                else:
                    btn.remove_css_class("selected")

    def _step(self, delta: int) -> None:
        n = len(self.modes)
        for _ in range(n):
            self.selected = (self.selected + delta) % n
            if self.modes[self.selected][4]:
                break
        self._update_selected()

    def choose(self, mode_id: str) -> None:
        self.chosen_mode = mode_id
        self.quit()

    def on_key_pressed(
        self, _ctrl: Gtk.EventControllerKey, keyval: int, _keycode: int, state: Gdk.ModifierType
    ) -> bool:
        if keyval in (Gdk.KEY_Escape, Gdk.KEY_q):
            self.quit()
            return True
        if keyval in (Gdk.KEY_p, Gdk.KEY_P) and (state & Gdk.ModifierType.SUPER_MASK):
            self.quit()
            return True
        if keyval == Gdk.keyval_from_name("XF86Display"):
            self.quit()
            return True
        if keyval in (Gdk.KEY_Right, Gdk.KEY_l, Gdk.KEY_Tab):
            self._step(1)
            return True
        if keyval in (Gdk.KEY_Left, Gdk.KEY_h, Gdk.KEY_ISO_Left_Tab):
            self._step(-1)
            return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter, Gdk.KEY_space):
            if self.modes[self.selected][4]:
                self.choose(self.modes[self.selected][0])
            return True
        if Gdk.KEY_1 <= keyval <= Gdk.KEY_5:
            idx = keyval - Gdk.KEY_1
            if self.modes[idx][4]:
                self.choose(self.modes[idx][0])
            return True
        return False


def main() -> int:
    if toggle_existing():
        return 0
    try:
        app = DisplayOsdApp()
        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (app.quit(), False)[1])
        rc = app.run(None)
    finally:
        cleanup_pid()
    if app.chosen_mode:
        apply_mode(app.chosen_mode, app.internal, app.external)
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
