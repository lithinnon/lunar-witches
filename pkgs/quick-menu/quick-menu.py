#!@PYTHON@
"""Unified GTK4 layer-shell Quick Menu & App Launcher for Niri.

Switches between Quick Menu (toggles, menus, power actions, curated apps) and
App Launcher (all .desktop apps via Gio.AppInfo with native breeze-dark icons
and frecency) via Tab. Each view lives on its own Gtk.Stack page and keeps its
own search text, cursor/selection, category, selected row, and scroll position
until the window is closed (0 idle RAM).
"""

import ctypes
import json
import os
import shlex
import shutil
import signal
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path

ctypes.CDLL("@LAYER_SHELL_LIB@", mode=ctypes.RTLD_GLOBAL)

import gi  # noqa: E402

gi.require_version("Gdk", "4.0")
gi.require_version("Gio", "2.0")
gi.require_version("GioUnix", "2.0")
gi.require_version("GLibUnix", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from gi.repository import (  # noqa: E402
    Gdk,
    Gio,
    GioUnix,
    GLib,
    GLibUnix,
    Gtk,
    Pango,
    Gtk4LayerShell as LayerShell,
)

PID_FILE = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "quick-menu.pid"
FRECENCY_FILE = (
    Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share"))
    / "app-launcher/frecency.json"
)
TERMINAL_CMD = ["ghostty", "-e"]
MAX_APPS_RENDER = 80
FIELD_CODES = {"%f", "%F", "%u", "%U", "%d", "%D", "%n", "%N", "%i", "%c", "%k", "%v", "%m"}
CATEGORIES = ("All", "Toggle", "Menu", "Power", "App")

CSS = """
window { background: transparent; }
.panel {
    background-color: rgba(20, 22, 27, 0.95);
    border: 2px solid rgba(132, 250, 216, 0.72);
    border-radius: 14px;
    padding: 14px 16px;
    color: #e6ebf5;
    min-width: 680px;
}
.mode-btn {
    background: #1a1d24;
    color: #8b93a7;
    border: 1px solid #2c3545;
    border-radius: 8px;
    padding: 5px 13px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
    min-height: 0;
}
.mode-btn:hover { color: #e6ebf5; border-color: rgba(132, 250, 216, 0.45); }
.mode-btn.active {
    background: rgba(132, 250, 216, 0.16);
    color: #84fad8;
    border-color: #84fad8;
}
.mode-hint {
    color: #6c7487;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 10px;
    padding: 0 2px;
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
.prompt {
    color: #84fad8;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 14px;
    font-weight: 700;
}
.search-entry {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #e6ebf5;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 13px;
}
.qlist { background: transparent; }
.qlist row {
    border-radius: 8px;
    padding: 6px 10px;
    margin: 1px 0;
}
.qlist row:selected { background: #262d3a; }
.cat-badge {
    background: #1e222a;
    color: #84fad8;
    border: 1px solid #354156;
    border-radius: 5px;
    padding: 1px 7px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 10px;
    font-weight: 700;
    min-width: 52px;
}
.cat-badge.power { color: #ff9e64; border-color: #5c3c29; }
.item-label {
    color: #e6ebf5;
    font-family: "Noto Sans", sans-serif;
    font-size: 13px;
}
.item-state {
    color: #84fad8;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
}
.app-icon {
    min-width: 28px;
    min-height: 28px;
}
.app-name {
    color: #e6ebf5;
    font-family: "Noto Sans", sans-serif;
    font-size: 13px;
    font-weight: 600;
}
.app-desc {
    color: #8b93a7;
    font-family: "Noto Sans", sans-serif;
    font-size: 11px;
}
.toolbar-btn {
    background: #1e222a;
    color: #e6ebf5;
    border: 1px solid #354156;
    border-radius: 6px;
    padding: 4px 10px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    min-height: 0;
}
.danger-btn {
    background: #2a1d21;
    color: #ff6b7a;
    border: 1px solid #593039;
    border-radius: 6px;
    padding: 4px 10px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
    min-height: 0;
}
.danger-btn:hover { border-color: #ff6b7a; background: #3b2228; }
.top-pwr-btn {
    background: #24191d;
    color: #ff9e64;
    border: 1px solid #59352b;
    border-radius: 7px;
    padding: 4px 9px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
    min-height: 0;
}
.top-pwr-btn:hover { border-color: #ff6b7a; color: #ff6b7a; }
.top-pwr-btn.shutdown { color: #ff6b7a; border-color: #593039; }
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


def run_out(cmd: list[str]) -> str:
    try:
        return subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL).strip()
    except Exception:
        return ""


def notify(title: str, body: str) -> None:
    if shutil.which("notify-send"):
        subprocess.run(["notify-send", "-a", "Quick Menu", "-t", "2000", title, body], check=False)


def spawn_detached(cmd: list[str]) -> None:
    subprocess.Popen(
        cmd,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )


def wifi_state() -> str:
    return "ON" if run_out(["nmcli", "radio", "wifi"]) == "enabled" else "OFF"


def bt_state() -> str:
    return "ON" if "Powered: yes" in run_out(["bluetoothctl", "show"]) else "OFF"


def wp_state(node: str) -> str:
    out = run_out(["wpctl", "get-volume", node])
    if not out:
        return "?"
    if "[MUTED]" in out:
        return "MUTED"
    parts = out.split()
    try:
        return f"{round(float(parts[1]) * 100)}%"
    except (IndexError, ValueError):
        return out


def idle_state() -> str:
    try:
        return json.loads(run_out(["idle-ctl", "status"])).get("text", "IDLE")
    except json.JSONDecodeError:
        return "IDLE"


def power_profile() -> str:
    return run_out(["powerprofilesctl", "get"]) or "unknown"


def toggle_wifi() -> None:
    nxt = "off" if wifi_state() == "ON" else "on"
    subprocess.run(["nmcli", "radio", "wifi", nxt], check=False)
    notify("Wi-Fi", f"Turned {nxt.upper()}")


def toggle_bt() -> None:
    nxt = "off" if bt_state() == "ON" else "on"
    subprocess.run(["bluetoothctl", "power", nxt], check=False)
    notify("Bluetooth", f"Turned {nxt.upper()}")


def toggle_mute(node: str, label: str) -> None:
    subprocess.run(["wpctl", "set-mute", node, "toggle"], check=False)
    notify(label, wp_state(node))


def cycle_power_profile() -> None:
    order = {"power-saver": "balanced", "balanced": "performance", "performance": "power-saver"}
    nxt = order.get(power_profile(), "balanced")
    subprocess.run(["powerprofilesctl", "set", nxt], check=False)
    notify("Power Profile", nxt)


def build_quick_entries() -> list[dict]:
    wf = wifi_state()
    bt = bt_state()
    vol = wp_state("@DEFAULT_AUDIO_SINK@")
    mic = wp_state("@DEFAULT_AUDIO_SOURCE@")
    idl = idle_state()
    pwr = power_profile()

    def mk(
        cat: str,
        label: str,
        state: str,
        action: Callable[[], None],
        keep_open: bool = False,
        confirm: list[str] | None = None,
    ) -> dict:
        return {
            "cat": cat,
            "label": label,
            "state": state,
            "action": action,
            "keep_open": keep_open,
            "confirm": confirm,
        }

    return [
        # Toggle (updates in place!)
        mk("Toggle", "Wi-Fi", wf, toggle_wifi, keep_open=True),
        mk("Toggle", "Bluetooth", bt, toggle_bt, keep_open=True),
        mk("Toggle", "Audio Output", vol, lambda: toggle_mute("@DEFAULT_AUDIO_SINK@", "Audio"), keep_open=True),
        mk("Toggle", "Microphone", mic, lambda: toggle_mute("@DEFAULT_AUDIO_SOURCE@", "Microphone"), keep_open=True),
        mk("Toggle", "Keep Awake / Idle", idl, lambda: subprocess.run(["idle-ctl", "toggle"], check=False), keep_open=True),
        mk("Toggle", "Power Profile", pwr, cycle_power_profile, keep_open=True),
        # Menu
        mk("Menu", "Service Deck", "", lambda: spawn_detached(["service-deck-menu"])),
        mk("Menu", "Display Mode OSD", "Ext/Mir/Only", lambda: spawn_detached(["niri-display-osd"])),
        mk("Menu", "Keydeck (Hotkeys)", "", lambda: spawn_detached(["niri-keydeck"])),
        mk("Menu", "Clipboard History", "Pins+Hist", lambda: spawn_detached(["cliphist-menu"])),
        mk("Menu", "Symbols Picker", "Emoji/Kaomoji", lambda: spawn_detached(["symbols-menu"])),
        mk("Menu", "Idle / Keep Awake Options", "", lambda: spawn_detached(["idle-ctl", "menu"])),
        # Power
        mk("Power", "Lock Screen", "", lambda: spawn_detached(["swaylock", "-f"])),
        mk("Power", "Screen Off", "", lambda: subprocess.run(["niri", "msg", "action", "power-off-monitors"], check=False)),
        mk("Power", "Suspend", "", lambda: subprocess.run(["systemctl", "suspend"], check=False)),
        mk("Power", "Quit Niri", "", lambda: None, confirm=["niri", "msg", "action", "quit", "--skip-confirmation"]),
        mk("Power", "Reboot", "", lambda: None, confirm=["systemctl", "reboot"]),
        mk("Power", "Shutdown", "", lambda: None, confirm=["systemctl", "poweroff"]),
        # Curated App shortcuts
        mk("App", "Terminal (Ghostty)", "", lambda: spawn_detached(["ghostty"])),
        mk("App", "Files (Nemo)", "", lambda: spawn_detached(["nemo"])),
        mk("App", "Notes (GNOME Text Editor)", "", lambda: spawn_detached(["gnome-text-editor"])),
        mk("App", "Calculator (GNOME Calculator)", "", lambda: spawn_detached(["gnome-calculator"])),
        mk("App", "Audio Mixer (pavucontrol)", "", lambda: spawn_detached(["pavucontrol"])),
        mk("App", "Network Settings", "", lambda: spawn_detached(["nm-connection-editor"])),
        mk("App", "Bluetooth Manager", "", lambda: spawn_detached(["blueman-manager"])),
        mk("App", "ROG Control Center", "", lambda: spawn_detached(["rog-control-center"])),
    ]


def load_frecency() -> dict[str, int]:
    if not FRECENCY_FILE.is_file():
        return {}
    try:
        raw = json.loads(FRECENCY_FILE.read_text(encoding="utf-8"))
        if isinstance(raw, dict):
            return {str(k): int(v) for k, v in raw.items()}
    except (OSError, ValueError, TypeError):
        pass
    return {}


def save_frecency(counts: dict[str, int]) -> None:
    try:
        FRECENCY_FILE.parent.mkdir(parents=True, exist_ok=True)
        FRECENCY_FILE.write_text(json.dumps(counts, ensure_ascii=False), encoding="utf-8")
    except OSError:
        pass


def parse_exec_argv(cmdline: str) -> list[str]:
    try:
        tokens = shlex.split(cmdline)
    except ValueError:
        tokens = cmdline.split()
    return [tok.replace("%%", "%") for tok in tokens if tok not in FIELD_CODES]


def load_apps() -> list[dict]:
    apps: list[dict] = []
    for info in Gio.AppInfo.get_all():
        if not info.should_show():
            continue
        app_id = info.get_id() or ""
        name = (info.get_display_name() or info.get_name() or "").strip()
        if not name:
            continue
        desc = (info.get_description() or "").strip()
        generic = ""
        keywords = ""
        is_terminal = False
        if isinstance(info, GioUnix.DesktopAppInfo):
            generic = (info.get_generic_name() or "").strip()
            keywords = " ".join(info.get_keywords() or [])
            is_terminal = bool(info.get_boolean("Terminal"))
        sub = desc or generic
        name_l = name.lower()
        words = [w for w in name_l.replace("-", " ").replace("_", " ").split() if w]
        apps.append(
            {
                "id": app_id,
                "info": info,
                "name": name,
                "name_l": name_l,
                "words": words,
                "sub": sub,
                "search_blob": f"{name} {generic} {keywords} {desc} {app_id}".lower(),
                "icon": info.get_icon(),
                "terminal": is_terminal,
            }
        )
    return apps


def score_app(app: dict, tokens: list[str], frecency: dict[str, int]) -> tuple[int, int, str] | None:
    freq = frecency.get(app["id"], 0)
    if not tokens:
        return (0, -freq, app["name_l"])
    blob = app["search_blob"]
    for tok in tokens:
        if tok not in blob:
            return None
    full = " ".join(tokens)
    name_l = app["name_l"]
    if name_l == full:
        tier = 0
    elif name_l.startswith(full):
        tier = 1
    elif any(w.startswith(tokens[0]) for w in app["words"]):
        tier = 2
    elif full in name_l:
        tier = 3
    else:
        tier = 4
    return (tier, -freq, name_l)


def launch_desktop_app(app: dict) -> None:
    info = app["info"]
    if app.get("terminal"):
        argv = parse_exec_argv(info.get_commandline() or info.get_executable() or "")
        if argv:
            spawn_detached([*TERMINAL_CMD, *argv])
            return
    try:
        disp = Gdk.Display.get_default()
        ctx = disp.get_app_launch_context() if disp else None
        info.launch([], ctx)
    except Exception:
        argv = parse_exec_argv(info.get_commandline() or "")
        if argv:
            spawn_detached(argv)


def entry_is_focused(entry: Gtk.Entry | None) -> bool:
    if entry is None:
        return False
    delegate = entry.get_delegate()
    return entry.has_focus() or (delegate is not None and delegate.has_focus())


class QuickMenuApp(Gtk.Application):
    def __init__(self, initial_mode: str = "quick") -> None:
        super().__init__(application_id="dev.lunar.quick-menu")
        self.mode = initial_mode if initial_mode in ("quick", "apps") else "quick"
        self.stack: Gtk.Stack | None = None
        self.mode_buttons: dict[str, Gtk.Button] = {}
        self.hint_lbl: Gtk.Label | None = None
        self.post_action: Callable[[], None] | None = None

        # Saved cursor/selection per entry across Tab switches until dismissed
        self._entry_state: dict[str, tuple[int, int | None, int | None]] = {}

        # Quick Menu page state
        self.cat_idx = 0
        self.quick_entries: list[dict] = []
        self.quick_visible: list[dict] = []
        self.tab_buttons: list[Gtk.Button] = []
        self.quick_search: Gtk.Entry | None = None
        self.quick_scroller: Gtk.ScrolledWindow | None = None
        self.quick_listbox: Gtk.ListBox | None = None
        self.quick_scroll_tick = 0
        self.confirm_bar: Gtk.Box | None = None
        self.confirm_lbl: Gtk.Label | None = None
        self.pending_confirm: dict | None = None

        # App Launcher page state
        self.apps: list[dict] = []
        self.apps_visible: list[dict] = []
        self.apps_total = 0
        self.frecency = load_frecency()
        self.apps_search: Gtk.Entry | None = None
        self.apps_scroller: Gtk.ScrolledWindow | None = None
        self.apps_listbox: Gtk.ListBox | None = None
        self.apps_scroll_tick = 0

    def do_activate(self) -> None:
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

        win = Gtk.ApplicationWindow(application=self)
        win.set_title("quick-menu")
        win.set_decorated(False)

        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, "quick-menu")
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
            elif was_active[0]:
                self.quit()

        win.connect("notify::is-active", on_active)

        # Top bar: [Quick | Apps] Tab switcher on the left, Power buttons on the right
        top_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        for mkey, mlabel in (("quick", "Quick"), ("apps", "Apps")):
            mb = Gtk.Button(label=mlabel)
            mb.add_css_class("mode-btn")
            mb.set_can_focus(False)
            mb.connect("clicked", lambda _b, k=mkey: self._switch_mode(k))
            self.mode_buttons[mkey] = mb
            top_bar.append(mb)

        tab_tag = Gtk.Label(label="Tab")
        tab_tag.add_css_class("mode-hint")
        tab_tag.set_valign(Gtk.Align.CENTER)
        top_bar.append(tab_tag)

        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        top_bar.append(spacer)

        for lbl, key_hint, cmd, is_danger in (
            ("Log Out", "Alt+L", ["niri", "msg", "action", "quit", "--skip-confirmation"], False),
            ("Reboot", "Alt+R", ["systemctl", "reboot"], False),
            ("Power Off", "Alt+P", ["systemctl", "poweroff"], True),
        ):
            pb = Gtk.Button(label=f"{lbl} [{key_hint}]")
            pb.add_css_class("top-pwr-btn")
            if is_danger:
                pb.add_css_class("shutdown")
            pb.set_can_focus(False)
            pb.connect(
                "clicked",
                lambda _b, l=lbl, c=cmd: self._open_power_confirm(l, c),
            )
            top_bar.append(pb)
        panel.append(top_bar)

        # Independent Gtk.Stack pages: each keeps its own Entry, selection, and scroll state
        stack = Gtk.Stack()
        stack.set_transition_type(Gtk.StackTransitionType.NONE)
        stack.set_hhomogeneous(True)
        stack.set_vhomogeneous(True)
        self.stack = stack
        stack.add_named(self._build_quick_page(), "quick")
        stack.add_named(self._build_apps_page(), "apps")
        panel.append(stack)

        # Shared inline confirm bar for destructive Power items
        cbar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        clbl = Gtk.Label(label="")
        clbl.add_css_class("hint")
        clbl.set_hexpand(True)
        clbl.set_xalign(0.0)
        self.confirm_lbl = clbl
        cbar.append(clbl)

        cancel_b = Gtk.Button(label="Cancel")
        cancel_b.add_css_class("toolbar-btn")
        cancel_b.connect("clicked", lambda _b: self._set_confirm(None))
        cbar.append(cancel_b)

        yes_b = Gtk.Button(label="Yes")
        yes_b.add_css_class("danger-btn")
        yes_b.connect("clicked", lambda _b: self._exec_confirm())
        cbar.append(yes_b)
        cbar.set_visible(False)
        self.confirm_bar = cbar
        panel.append(cbar)

        hint = Gtk.Label(label="")
        hint.add_css_class("hint")
        hint.set_halign(Gtk.Align.CENTER)
        self.hint_lbl = hint
        panel.append(hint)

        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        key_ctrl.connect("key-pressed", self._on_key)
        win.add_controller(key_ctrl)

        self.quick_entries = build_quick_entries()
        self.apps = load_apps()
        self._select_cat(0)
        self._render_apps()
        self._apply_mode(self.mode, save_prev=False)
        win.present()
        self._active_entry().grab_focus()

    def _build_quick_page(self) -> Gtk.Box:
        page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)

        tabs = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        for i, name in enumerate(CATEGORIES):
            btn = Gtk.Button(label=f"{i + 1} {name}")
            btn.add_css_class("tab-btn")
            btn.set_can_focus(False)
            btn.connect("clicked", lambda _b, idx=i: self._select_cat(idx))
            self.tab_buttons.append(btn)
            tabs.append(btn)
        page.append(tabs)

        search_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        search_row.add_css_class("search-row")
        entry = Gtk.Entry()
        entry.set_placeholder_text("Search toggles, menus, power, apps…")
        entry.add_css_class("search-entry")
        entry.set_hexpand(True)
        entry.connect("changed", lambda _e: self._render_quick())
        entry.connect("activate", lambda _e: self._activate_quick_selected())
        self.quick_search = entry
        search_row.append(entry)
        page.append(search_row)

        scroller = Gtk.ScrolledWindow()
        scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroller.set_min_content_height(340)
        scroller.set_max_content_height(460)
        self.quick_scroller = scroller

        lb = Gtk.ListBox()
        lb.add_css_class("qlist")
        lb.set_selection_mode(Gtk.SelectionMode.SINGLE)
        lb.connect("row-activated", lambda _lb, row: self._activate_quick_index(row.get_index()))
        self.quick_listbox = lb
        scroller.set_child(lb)
        page.append(scroller)
        return page

    def _build_apps_page(self) -> Gtk.Box:
        page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)

        search_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        search_row.add_css_class("search-row")
        prompt = Gtk.Label(label=">")
        prompt.add_css_class("prompt")
        search_row.append(prompt)

        entry = Gtk.Entry()
        entry.set_placeholder_text("Search applications…")
        entry.add_css_class("search-entry")
        entry.set_hexpand(True)
        entry.connect("changed", lambda _e: self._render_apps())
        entry.connect("activate", lambda _e: self._launch_app_selected())
        self.apps_search = entry
        search_row.append(entry)
        page.append(search_row)

        scroller = Gtk.ScrolledWindow()
        scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroller.set_min_content_height(340)
        scroller.set_max_content_height(460)
        self.apps_scroller = scroller

        lb = Gtk.ListBox()
        lb.add_css_class("qlist")
        lb.set_selection_mode(Gtk.SelectionMode.SINGLE)
        lb.connect("row-activated", lambda _lb, row: self._launch_app_index(row.get_index()))
        self.apps_listbox = lb
        scroller.set_child(lb)
        page.append(scroller)
        return page

    def _active_entry(self) -> Gtk.Entry | None:
        return self.apps_search if self.mode == "apps" else self.quick_search

    def _active_listbox(self) -> Gtk.ListBox | None:
        return self.apps_listbox if self.mode == "apps" else self.quick_listbox

    def _active_scroller(self) -> Gtk.ScrolledWindow | None:
        return self.apps_scroller if self.mode == "apps" else self.quick_scroller

    def _save_entry_state(self, mode: str) -> None:
        entry = self.apps_search if mode == "apps" else self.quick_search
        if entry is None:
            return
        pos = entry.get_position()
        bounds = entry.get_selection_bounds()
        if bounds:
            self._entry_state[mode] = (pos, bounds[0], bounds[1])
        else:
            self._entry_state[mode] = (pos, None, None)

    def _restore_entry_focus(self, mode: str) -> None:
        entry = self.apps_search if mode == "apps" else self.quick_search
        if entry is None:
            return
        if not entry_is_focused(entry):
            entry.grab_focus()
        saved = self._entry_state.get(mode)
        if saved is not None:
            pos, s0, s1 = saved
            if s0 is not None and s1 is not None:
                entry.select_region(s0, s1)
            else:
                entry.select_region(pos, pos)
        else:
            end = len(entry.get_text())
            entry.select_region(end, end)

    def _apply_mode(self, mode: str, save_prev: bool = True) -> None:
        if save_prev:
            self._save_entry_state(self.mode)
        self.mode = mode
        for mkey, btn in self.mode_buttons.items():
            if mkey == mode:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")
        if self.stack is not None:
            self.stack.set_visible_child_name(mode)
        self._update_hint()
        if save_prev:
            self._restore_entry_focus(mode)

    def _switch_mode(self, mode: str) -> None:
        if mode == self.mode:
            return
        if self.pending_confirm is not None:
            self._set_confirm(None)
        self._apply_mode(mode, save_prev=True)

    def _open_power_confirm(self, label: str, cmd: list[str]) -> None:
        self._set_confirm(
            {"cat": "Power", "label": label, "state": "", "action": lambda: None, "keep_open": False, "confirm": cmd}
        )

    def _update_hint(self) -> None:
        if self.hint_lbl is None:
            return
        if self.pending_confirm is not None:
            self.hint_lbl.set_text("Enter / y Confirm  ·  Esc / n Cancel")
        elif self.mode == "apps":
            shown = len(self.apps_visible)
            count = f"{shown}/{self.apps_total}" if self.apps_total > shown else f"{self.apps_total}"
            self.hint_lbl.set_text(
                f"Tab Quick  ·  ↑/↓ Select  ·  Enter Launch  ·  Ctrl+A Select All  ·  Esc Close  ·  {count}"
            )
        else:
            self.hint_lbl.set_text(
                "Tab Apps  ·  Alt+1–5 Category  ·  ↑/↓ Select  ·  Enter Run  ·  Esc Close"
            )

    def _select_cat(self, idx: int) -> None:
        self.cat_idx = idx % len(CATEGORIES)
        for i, btn in enumerate(self.tab_buttons):
            if i == self.cat_idx:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")
        self._render_quick()
        if self.mode == "quick" and self.quick_search is not None and not entry_is_focused(self.quick_search):
            self.quick_search.grab_focus()

    def _set_confirm(self, item: dict | None) -> None:
        self.pending_confirm = item
        if self.confirm_bar is not None:
            self.confirm_bar.set_visible(item is not None)
        if item is not None and self.confirm_lbl is not None:
            self.confirm_lbl.set_text(f"Confirm: {item['label']}?")
        self._update_hint()

    def _exec_confirm(self) -> None:
        item = self.pending_confirm
        if item and item["confirm"]:
            cmd = item["confirm"]
            self.post_action = lambda c=cmd: spawn_detached(c)
            self.quit()

    def _render_quick(self, keep_idx: int | None = None) -> None:
        if self.quick_listbox is None:
            return
        while (child := self.quick_listbox.get_first_child()) is not None:
            self.quick_listbox.remove(child)

        cat = CATEGORIES[self.cat_idx]
        query = (self.quick_search.get_text() if self.quick_search else "").strip().lower()
        self.quick_visible = [
            e
            for e in self.quick_entries
            if (cat == "All" or e["cat"] == cat)
            and (not query or query in f"{e['cat']} {e['label']} {e['state']}".lower())
        ]

        for item in self.quick_visible:
            row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            badge = Gtk.Label(label=item["cat"])
            badge.add_css_class("cat-badge")
            if item["cat"] == "Power":
                badge.add_css_class("power")
            row.append(badge)

            lbl = Gtk.Label(label=item["label"])
            lbl.add_css_class("item-label")
            lbl.set_xalign(0.0)
            lbl.set_hexpand(True)
            lbl.set_ellipsize(Pango.EllipsizeMode.END)
            row.append(lbl)

            if item["state"]:
                st = Gtk.Label(label=item["state"])
                st.add_css_class("item-state")
                row.append(st)

            self.quick_listbox.append(row)

        if self.quick_visible:
            target_idx = 0 if keep_idx is None else max(0, min(len(self.quick_visible) - 1, keep_idx))
            target = self.quick_listbox.get_row_at_index(target_idx)
            if target is not None:
                self.quick_listbox.select_row(target)
                self._queue_scroll("quick")

    def _render_apps(self) -> None:
        if self.apps_listbox is None:
            return
        while (child := self.apps_listbox.get_first_child()) is not None:
            self.apps_listbox.remove(child)

        query = (self.apps_search.get_text() if self.apps_search else "").strip().lower()
        tokens = [t for t in query.split() if t]
        scored: list[tuple[tuple[int, int, str], dict]] = []
        for app in self.apps:
            s = score_app(app, tokens, self.frecency)
            if s is not None:
                scored.append((s, app))
        scored.sort(key=lambda pair: pair[0])

        self.apps_total = len(scored)
        self.apps_visible = [pair[1] for pair in scored[:MAX_APPS_RENDER]]

        for app in self.apps_visible:
            row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            icon = app.get("icon")
            img = Gtk.Image.new_from_gicon(icon) if icon is not None else Gtk.Image.new_from_icon_name("application-x-executable")
            img.set_pixel_size(28)
            img.add_css_class("app-icon")
            img.set_valign(Gtk.Align.CENTER)
            row.append(img)

            vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1)
            vbox.set_valign(Gtk.Align.CENTER)
            vbox.set_hexpand(True)

            name_lbl = Gtk.Label(label=app["name"])
            name_lbl.add_css_class("app-name")
            name_lbl.set_xalign(0.0)
            name_lbl.set_ellipsize(Pango.EllipsizeMode.END)
            vbox.append(name_lbl)

            if app["sub"]:
                desc_lbl = Gtk.Label(label=app["sub"])
                desc_lbl.add_css_class("app-desc")
                desc_lbl.set_xalign(0.0)
                desc_lbl.set_ellipsize(Pango.EllipsizeMode.END)
                vbox.append(desc_lbl)

            row.append(vbox)
            self.apps_listbox.append(row)

        if self.mode == "apps":
            self._update_hint()

        first = self.apps_listbox.get_row_at_index(0)
        if first is not None:
            self.apps_listbox.select_row(first)
            self._queue_scroll("apps")

    def _activate_quick_selected(self) -> None:
        if self.quick_listbox is None:
            return
        row = self.quick_listbox.get_selected_row()
        if row is not None:
            self._activate_quick_index(row.get_index())

    def _activate_quick_index(self, idx: int) -> None:
        if idx < 0 or idx >= len(self.quick_visible):
            return
        item = self.quick_visible[idx]
        if item["confirm"]:
            self._set_confirm(item)
            return
        if item["keep_open"]:
            item["action"]()
            self.quick_entries = build_quick_entries()
            self._render_quick(keep_idx=idx)
            if self.quick_search is not None and not entry_is_focused(self.quick_search):
                self.quick_search.grab_focus()
            return
        self.post_action = item["action"]
        self.quit()

    def _launch_app_selected(self) -> None:
        if self.apps_listbox is None:
            return
        row = self.apps_listbox.get_selected_row()
        if row is not None:
            self._launch_app_index(row.get_index())

    def _launch_app_index(self, idx: int) -> None:
        if idx < 0 or idx >= len(self.apps_visible):
            return
        app = self.apps_visible[idx]
        app_id = app["id"]
        if app_id:
            self.frecency[app_id] = self.frecency.get(app_id, 0) + 1
            save_frecency(self.frecency)
        self.post_action = lambda a=app: launch_desktop_app(a)
        self.quit()

    def _scroll_to_selected(self, mode: str) -> bool:
        scroller = self.apps_scroller if mode == "apps" else self.quick_scroller
        listbox = self.apps_listbox if mode == "apps" else self.quick_listbox
        if scroller is None or listbox is None:
            return False
        row = listbox.get_selected_row()
        if row is None or not row.get_mapped():
            return False
        adj = scroller.get_vadjustment()
        if adj is None or adj.get_page_size() <= 0:
            return False
        if row.get_index() == 0:
            adj.set_value(adj.get_lower())
            return True
        if row.get_height() <= 0:
            return False
        ok, bounds = row.compute_bounds(listbox)
        if not ok or bounds.get_height() <= 0:
            return False
        pad = 2.0
        top = max(adj.get_lower(), bounds.get_y() - pad)
        bottom = min(adj.get_upper(), bounds.get_y() + bounds.get_height() + pad)
        adj.clamp_page(top, bottom)
        return True

    def _queue_scroll(self, mode: str) -> None:
        listbox = self.apps_listbox if mode == "apps" else self.quick_listbox
        tick_attr = "apps_scroll_tick" if mode == "apps" else "quick_scroll_tick"
        if listbox is None or getattr(self, tick_attr):
            return
        attempts = [0]

        def on_tick(_widget: Gtk.Widget, _clock: Gdk.FrameClock) -> bool:
            attempts[0] += 1
            if self._scroll_to_selected(mode) or attempts[0] >= 6:
                setattr(self, tick_attr, 0)
                return GLib.SOURCE_REMOVE
            return GLib.SOURCE_CONTINUE

        setattr(self, tick_attr, listbox.add_tick_callback(on_tick))

    def _move_sel(self, delta: int) -> None:
        listbox = self._active_listbox()
        items = self.apps_visible if self.mode == "apps" else self.quick_visible
        if listbox is None or not items:
            return
        row = listbox.get_selected_row()
        cur = row.get_index() if row is not None else -1
        nxt = max(0, min(len(items) - 1, cur + delta))
        target = listbox.get_row_at_index(nxt)
        if target is not None:
            listbox.select_row(target)
            if not self._scroll_to_selected(self.mode):
                self._queue_scroll(self.mode)

    def _on_key(
        self, _ctrl: Gtk.EventControllerKey, keyval: int, _keycode: int, state: Gdk.ModifierType
    ) -> bool:
        alt = bool(state & Gdk.ModifierType.ALT_MASK)
        ctrl = bool(state & Gdk.ModifierType.CONTROL_MASK)
        sup = bool(state & Gdk.ModifierType.SUPER_MASK)

        if self.pending_confirm is not None:
            if keyval in (Gdk.KEY_Escape, Gdk.KEY_n, Gdk.KEY_N):
                self._set_confirm(None)
                return True
            if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter, Gdk.KEY_y, Gdk.KEY_Y):
                self._exec_confirm()
                return True
            return True

        entry = self._active_entry()
        if ctrl and not alt and not sup and keyval in (Gdk.KEY_a, Gdk.KEY_A) and entry is not None:
            if not entry_is_focused(entry):
                entry.grab_focus()
                entry.select_region(0, -1)
                return True
            return False

        if keyval == Gdk.KEY_Escape:
            self.quit()
            return True

        if (alt and keyval == Gdk.KEY_space) or (sup and keyval in (Gdk.KEY_space, Gdk.KEY_d, Gdk.KEY_D)):
            self.quit()
            return True

        # Top-right power actions (available from both Quick and Apps via Alt+L/R/P, always confirmed)
        if alt and not ctrl and not sup:
            if keyval in (Gdk.KEY_l, Gdk.KEY_L):
                self._open_power_confirm("Log Out", ["niri", "msg", "action", "quit", "--skip-confirmation"])
                return True
            if keyval in (Gdk.KEY_r, Gdk.KEY_R):
                self._open_power_confirm("Reboot", ["systemctl", "reboot"])
                return True
            if keyval in (Gdk.KEY_p, Gdk.KEY_P):
                self._open_power_confirm("Power Off", ["systemctl", "poweroff"])
                return True

        # Tab / Shift+Tab switches between Quick Menu and App Launcher, keeping each page's state
        if keyval in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab):
            self._switch_mode("apps" if self.mode == "quick" else "quick")
            return True

        # Quick Menu category switching (Alt+1..5 / Alt+Left / Alt+Right)
        if self.mode == "quick":
            if alt and keyval == Gdk.KEY_Right:
                self._select_cat(self.cat_idx + 1)
                return True
            if alt and keyval == Gdk.KEY_Left:
                self._select_cat(self.cat_idx - 1)
                return True
            if alt and Gdk.KEY_1 <= keyval <= Gdk.KEY_5:
                idx = keyval - Gdk.KEY_1
                if idx < len(CATEGORIES):
                    self._select_cat(idx)
                    return True

        if keyval == Gdk.KEY_Down:
            self._move_sel(1)
            return True
        if keyval == Gdk.KEY_Up:
            self._move_sel(-1)
            return True
        if keyval == Gdk.KEY_Page_Down:
            self._move_sel(8)
            return True
        if keyval == Gdk.KEY_Page_Up:
            self._move_sel(-8)
            return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            if self.mode == "apps":
                self._launch_app_selected()
            else:
                self._activate_quick_selected()
            return True
        return False


def main() -> int:
    if "--dump" in sys.argv:
        for e in build_quick_entries():
            st = f"  [{e['state']}]" if e["state"] else ""
            print(f"[{e['cat']}] {e['label']}{st}")
        return 0
    if "--dump-apps" in sys.argv:
        frec = load_frecency()
        apps = load_apps()
        scored = [(score_app(a, [], frec), a) for a in apps]
        scored.sort(key=lambda pair: pair[0])
        for _s, a in scored:
            print(f"{a['name']}  [{a['id']}]")
        return 0
    if toggle_existing():
        return 0
    initial_mode = "apps" if ("--apps" in sys.argv or "-a" in sys.argv) else "quick"
    app = QuickMenuApp(initial_mode=initial_mode)
    try:
        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (app.quit(), False)[1])
        rc = app.run(None)
    finally:
        cleanup_pid()
    if app.post_action is not None:
        app.post_action()
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
