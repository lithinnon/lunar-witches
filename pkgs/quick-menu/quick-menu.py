#!@PYTHON@
"""Tabbed GTK4 layer-shell Quick Menu for Niri.

Category pills sit right above the search bar (All | Toggle | Menu | Power | App).
Live toggles update in place so you can flip Wi-Fi, Bluetooth, Audio, Mic, Idle,
and Power Profile without reopening. Toggleable via PID file (0 idle RAM).
"""

import ctypes
import json
import os
import shutil
import signal
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path

ctypes.CDLL("@LAYER_SHELL_LIB@", mode=ctypes.RTLD_GLOBAL)

import gi  # noqa: E402

gi.require_version("Gdk", "4.0")
gi.require_version("GLibUnix", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from gi.repository import Gdk, GLib, GLibUnix, Gtk, Pango, Gtk4LayerShell as LayerShell  # noqa: E402

PID_FILE = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "quick-menu.pid"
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
    padding: 7px 10px;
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


def build_entries() -> list[dict]:
    wf = wifi_state()
    bt = bt_state()
    vol = wp_state("@DEFAULT_AUDIO_SINK@")
    mic = wp_state("@DEFAULT_AUDIO_SOURCE@")
    idl = idle_state()
    pwr = power_profile()

    def mk(cat: str, label: str, state: str, action: Callable[[], None], keep_open: bool = False, confirm: list[str] | None = None) -> dict:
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
        # App
        mk("App", "All Applications (fuzzel)", "", lambda: spawn_detached(["fuzzel"])),
        mk("App", "Terminal (Ghostty)", "", lambda: spawn_detached(["ghostty"])),
        mk("App", "Files (Nemo)", "", lambda: spawn_detached(["nemo"])),
        mk("App", "Notes (GNOME Text Editor)", "", lambda: spawn_detached(["gnome-text-editor"])),
        mk("App", "Calculator (GNOME Calculator)", "", lambda: spawn_detached(["gnome-calculator"])),
        mk("App", "Audio Mixer (pavucontrol)", "", lambda: spawn_detached(["pavucontrol"])),
        mk("App", "Network Settings", "", lambda: spawn_detached(["nm-connection-editor"])),
        mk("App", "Bluetooth Manager", "", lambda: spawn_detached(["blueman-manager"])),
        mk("App", "ROG Control Center", "", lambda: spawn_detached(["rog-control-center"])),
    ]


class QuickMenuApp(Gtk.Application):
    def __init__(self) -> None:
        super().__init__(application_id="dev.lunar.quick-menu")
        self.cat_idx = 0
        self.entries: list[dict] = []
        self.visible: list[dict] = []
        self.tab_buttons: list[Gtk.Button] = []
        self.search: Gtk.Entry | None = None
        self.scroller: Gtk.ScrolledWindow | None = None
        self.listbox: Gtk.ListBox | None = None
        self._scroll_tick_id = 0
        self.confirm_bar: Gtk.Box | None = None
        self.confirm_lbl: Gtk.Label | None = None
        self.hint_lbl: Gtk.Label | None = None
        self.pending_confirm: dict | None = None
        self.post_action: Callable[[], None] | None = None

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
        LayerShell.set_exclusive_zone(win, 0)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.EXCLUSIVE)

        panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        panel.add_css_class("panel")
        win.set_child(panel)

        # Category pills + top-level power actions (Log Out | Reboot | Power Off)
        tabs = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        for i, name in enumerate(CATEGORIES):
            btn = Gtk.Button(label=name)
            btn.add_css_class("tab-btn")
            btn.connect("clicked", lambda _b, idx=i: self._select_cat(idx))
            self.tab_buttons.append(btn)
            tabs.append(btn)

        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        tabs.append(spacer)

        for lbl, cmd, is_danger in (
            ("Log Out", ["niri", "msg", "action", "quit", "--skip-confirmation"], False),
            ("Reboot", ["systemctl", "reboot"], False),
            ("Power Off", ["systemctl", "poweroff"], True),
        ):
            pb = Gtk.Button(label=lbl)
            pb.add_css_class("top-pwr-btn")
            if is_danger:
                pb.add_css_class("shutdown")
            pb.set_can_focus(False)
            pb.connect(
                "clicked",
                lambda _b, l=lbl, c=cmd: self._set_confirm(
                    {"cat": "Power", "label": l, "state": "", "action": lambda: None, "keep_open": False, "confirm": c}
                ),
            )
            tabs.append(pb)
        panel.append(tabs)

        search_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        search_row.add_css_class("search-row")
        entry = Gtk.Entry()
        entry.set_placeholder_text("Search toggles, menus, power, apps…")
        entry.add_css_class("search-entry")
        entry.set_hexpand(True)
        entry.connect("changed", lambda _e: self._render())
        entry.connect("activate", lambda _e: self._activate_selected())
        self.search = entry
        search_row.append(entry)
        panel.append(search_row)

        # Inline confirm bar for destructive Power items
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

        scroller = Gtk.ScrolledWindow()
        scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroller.set_min_content_height(340)
        scroller.set_max_content_height(460)
        self.scroller = scroller
        lb = Gtk.ListBox()
        lb.add_css_class("qlist")
        lb.set_selection_mode(Gtk.SelectionMode.SINGLE)
        lb.connect("row-activated", lambda _lb, row: self._activate_index(row.get_index()))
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

        self.entries = build_entries()
        self._update_hint()
        self._select_cat(0)
        win.present()
        entry.grab_focus()

    def _update_hint(self) -> None:
        if self.hint_lbl is None:
            return
        if self.pending_confirm is not None:
            self.hint_lbl.set_text("Enter / y Confirm  ·  Esc / n Cancel")
        else:
            self.hint_lbl.set_text("Tab / Alt+1–5 Category  ·  ↑/↓ Select  ·  Enter Run  ·  Esc Close")

    def _search_focused(self) -> bool:
        if self.search is None:
            return False
        delegate = self.search.get_delegate()
        return self.search.has_focus() or (delegate is not None and delegate.has_focus())

    def _select_cat(self, idx: int) -> None:
        self.cat_idx = idx % len(CATEGORIES)
        for i, btn in enumerate(self.tab_buttons):
            if i == self.cat_idx:
                btn.add_css_class("active")
            else:
                btn.remove_css_class("active")
        self._render()
        if self.search is not None and not self._search_focused():
            self.search.grab_focus()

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
            self.post_action = lambda c=cmd: subprocess.Popen(
                c,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            self.quit()

    def _render(self, keep_idx: int | None = None) -> None:
        if self.listbox is None:
            return
        while (child := self.listbox.get_first_child()) is not None:
            self.listbox.remove(child)

        cat = CATEGORIES[self.cat_idx]
        query = (self.search.get_text() if self.search else "").strip().lower()
        self.visible = [
            e
            for e in self.entries
            if (cat == "All" or e["cat"] == cat)
            and (not query or query in f"{e['cat']} {e['label']} {e['state']}".lower())
        ]

        for item in self.visible:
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

            self.listbox.append(row)

        if self.visible:
            target_idx = 0 if keep_idx is None else max(0, min(len(self.visible) - 1, keep_idx))
            target = self.listbox.get_row_at_index(target_idx)
            if target is not None:
                self.listbox.select_row(target)
                self._queue_scroll_to_selected()

    def _activate_selected(self) -> None:
        if self.listbox is None:
            return
        row = self.listbox.get_selected_row()
        if row is not None:
            self._activate_index(row.get_index())

    def _activate_index(self, idx: int) -> None:
        if idx < 0 or idx >= len(self.visible):
            return
        item = self.visible[idx]
        if item["confirm"]:
            self._set_confirm(item)
            return
        if item["keep_open"]:
            item["action"]()
            self.entries = build_entries()
            self._render(keep_idx=idx)
            if self.search is not None and not self._search_focused():
                self.search.grab_focus()
            return
        self.post_action = item["action"]
        self.quit()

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

    def _move_sel(self, delta: int) -> None:
        if self.listbox is None or not self.visible:
            return
        row = self.listbox.get_selected_row()
        cur = row.get_index() if row is not None else -1
        nxt = max(0, min(len(self.visible) - 1, cur + delta))
        target = self.listbox.get_row_at_index(nxt)
        if target is not None:
            self.listbox.select_row(target)
            if not self._scroll_to_selected():
                self._queue_scroll_to_selected()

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
        if ctrl and not alt and not sup and keyval in (Gdk.KEY_a, Gdk.KEY_A) and self.search is not None:
            if not self._search_focused():
                self.search.grab_focus()
                self.search.select_region(0, -1)
                return True
            return False
        if keyval == Gdk.KEY_Escape:
            self.quit()
            return True
        if keyval == Gdk.KEY_Tab or (alt and keyval == Gdk.KEY_Right):
            self._select_cat(self.cat_idx + 1)
            return True
        if keyval == Gdk.KEY_ISO_Left_Tab or (alt and keyval == Gdk.KEY_Left):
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
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            self._activate_selected()
            return True
        return False


def main() -> int:
    if "--dump" in sys.argv:
        for e in build_entries():
            st = f"  [{e['state']}]" if e["state"] else ""
            print(f"[{e['cat']}] {e['label']}{st}")
        return 0
    if toggle_existing():
        return 0
    try:
        app = QuickMenuApp()
        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (app.quit(), False)[1])
        rc = app.run(None)
    finally:
        cleanup_pid()
    if app.post_action is not None:
        app.post_action()
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
