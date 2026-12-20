#!@PYTHON@
"""GTK4 layer-shell clipboard picker with persistent pins and inline Manage mode.

Reads ~/.local/share/pinned-clipboards/* (0600, never evicted by cliphist rotation)
plus `cliphist list`. Toggleable via PID file; exits cleanly on dismiss (0 idle RAM).
"""

import ctypes
import datetime
import os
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

CLIPHIST = "@CLIPHIST@"
WL_COPY = "@WL_COPY@"
WL_PASTE = "@WL_PASTE@"
NOTIFY = "@NOTIFY@"
PIN_DIR = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share")) / "pinned-clipboards"
PID_FILE = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "cliphist-menu.pid"

CSS = """
window { background: transparent; }
.panel {
    background-color: rgba(20, 22, 27, 0.95);
    border: 2px solid rgba(132, 250, 216, 0.72);
    border-radius: 14px;
    padding: 14px 16px;
    color: #e6ebf5;
    min-width: 620px;
}
.search-row {
    background: #1e222a;
    border: 1px solid #354156;
    border-radius: 9px;
    padding: 4px 6px 4px 10px;
}
.search-entry {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #e6ebf5;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 13px;
}
.manage-btn {
    background: #262d3a;
    color: #84fad8;
    border: 1px solid #354156;
    border-radius: 6px;
    padding: 4px 10px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
    min-height: 0;
}
.manage-btn:hover { border-color: #84fad8; }
.manage-btn.active {
    background: rgba(132, 250, 216, 0.16);
    border-color: #84fad8;
}
.toolbar-btn {
    background: #1e222a;
    color: #e6ebf5;
    border: 1px solid #354156;
    border-radius: 7px;
    padding: 5px 10px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 600;
    min-height: 0;
}
.toolbar-btn:hover { border-color: #84fad8; color: #84fad8; }
.danger-btn {
    background: #2a1d21;
    color: #ff6b7a;
    border: 1px solid #593039;
    border-radius: 6px;
    padding: 3px 9px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 600;
    min-height: 0;
}
.danger-btn:hover { border-color: #ff6b7a; background: #3b2228; }
.mini-btn {
    background: #262d3a;
    color: #84fad8;
    border: 1px solid #354156;
    border-radius: 6px;
    padding: 3px 9px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 600;
    min-height: 0;
}
.mini-btn:hover { border-color: #84fad8; }
.clip-list { background: transparent; }
.clip-list row {
    border-radius: 8px;
    padding: 6px 10px;
    margin: 1px 0;
}
.clip-list row:selected {
    background: #262d3a;
}
.pin-badge {
    background: rgba(132, 250, 216, 0.14);
    color: #84fad8;
    border: 1px solid rgba(132, 250, 216, 0.45);
    border-radius: 5px;
    padding: 1px 6px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 10px;
    font-weight: 700;
}
.clip-text {
    color: #e6ebf5;
    font-family: "JetBrainsMono Nerd Font", monospace;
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


def notify(body: str) -> None:
    subprocess.run([NOTIFY, "-a", "Clipboard", "-t", "2000", "Clipboard", body], check=False)


def single_line_preview(raw: str) -> str:
    return raw.replace("\r", " ").replace("\n", " ⏎ ").replace("\t", " ")[:120]


def load_entries() -> list[dict]:
    items: list[dict] = []
    if PIN_DIR.is_dir():
        for f in sorted(PIN_DIR.iterdir()):
            if not f.is_file():
                continue
            try:
                text = f.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            items.append({
                "kind": "pin",
                "path": f,
                "preview": single_line_preview(text),
                "raw_line": None,
            })

    try:
        out = subprocess.check_output([CLIPHIST, "list"], text=True, stderr=subprocess.DEVNULL)
    except Exception:
        out = ""
    for line in out.splitlines():
        if not line:
            continue
        display = line.split("\t", 1)[1] if "\t" in line else line
        items.append({
            "kind": "hist",
            "path": None,
            "preview": single_line_preview(display),
            "raw_line": line,
        })
    return items


def save_pin_bytes(data: bytes) -> Path:
    PIN_DIR.mkdir(parents=True, exist_ok=True)
    os.chmod(PIN_DIR, 0o700)
    ts = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    dst = PIN_DIR / f"pin-{ts}.txt"
    dst.write_bytes(data)
    os.chmod(dst, 0o600)
    return dst


def copy_bytes(data: bytes) -> None:
    subprocess.run([WL_COPY], input=data, check=False)


class CliphistMenuApp(Gtk.Application):
    def __init__(self) -> None:
        super().__init__(application_id="dev.lunar.cliphist-menu")
        self.managing = False
        self.confirming_wipe = False
        self.entries: list[dict] = []
        self.visible_entries: list[dict] = []
        self.search: Gtk.Entry | None = None
        self.manage_btn: Gtk.Button | None = None
        self.manage_bar: Gtk.Box | None = None
        self.confirm_bar: Gtk.Box | None = None
        self.listbox: Gtk.ListBox | None = None

    def do_activate(self) -> None:
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

        win = Gtk.ApplicationWindow(application=self)
        win.set_title("cliphist-menu")
        win.set_decorated(False)

        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, "cliphist-menu")
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        LayerShell.set_exclusive_zone(win, 0)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.EXCLUSIVE)

        panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        panel.add_css_class("panel")
        win.set_child(panel)

        # Search input with Manage button right inside the box
        search_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        search_row.add_css_class("search-row")
        entry = Gtk.Entry()
        entry.set_placeholder_text("Search clipboard…")
        entry.add_css_class("search-entry")
        entry.set_hexpand(True)
        entry.connect("changed", lambda _e: self._render_list())
        entry.connect("activate", lambda _e: self._activate_selected())
        self.search = entry
        search_row.append(entry)

        manage_btn = Gtk.Button(label="Manage")
        manage_btn.add_css_class("manage-btn")
        manage_btn.connect("clicked", lambda _b: self._toggle_manage())
        self.manage_btn = manage_btn
        search_row.append(manage_btn)
        panel.append(search_row)

        # Manage toolbar (shown only when Manage mode is active)
        mbar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        pin_cur = Gtk.Button(label="Pin Current Clipboard")
        pin_cur.add_css_class("toolbar-btn")
        pin_cur.connect("clicked", lambda _b: self._pin_current())
        mbar.append(pin_cur)

        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        mbar.append(spacer)

        wipe_btn = Gtk.Button(label="Wipe History")
        wipe_btn.add_css_class("danger-btn")
        wipe_btn.connect("clicked", lambda _b: self._set_confirm_wipe(True))
        mbar.append(wipe_btn)
        mbar.set_visible(False)
        self.manage_bar = mbar
        panel.append(mbar)

        # Inline wipe confirmation bar
        cbar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        clbl = Gtk.Label(label="Wipe all cliphist history? (pins stay safe)")
        clbl.add_css_class("hint")
        clbl.set_hexpand(True)
        clbl.set_xalign(0.0)
        cbar.append(clbl)

        cancel_w = Gtk.Button(label="Cancel")
        cancel_w.add_css_class("toolbar-btn")
        cancel_w.connect("clicked", lambda _b: self._set_confirm_wipe(False))
        cbar.append(cancel_w)

        yes_w = Gtk.Button(label="Yes, Wipe")
        yes_w.add_css_class("danger-btn")
        yes_w.connect("clicked", lambda _b: self._wipe_history())
        cbar.append(yes_w)
        cbar.set_visible(False)
        self.confirm_bar = cbar
        panel.append(cbar)

        # Scrollable list
        scroller = Gtk.ScrolledWindow()
        scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroller.set_min_content_height(340)
        scroller.set_max_content_height(460)
        listbox = Gtk.ListBox()
        listbox.add_css_class("clip-list")
        listbox.set_selection_mode(Gtk.SelectionMode.SINGLE)
        listbox.connect("row-activated", lambda _lb, row: self._activate_index(row.get_index()))
        self.listbox = listbox
        scroller.set_child(listbox)
        panel.append(scroller)

        hint = Gtk.Label(label="↑/↓ Select  ·  Enter Copy  ·  Tab Manage  ·  Esc Close")
        hint.add_css_class("hint")
        hint.set_halign(Gtk.Align.CENTER)
        panel.append(hint)

        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        key_ctrl.connect("key-pressed", self._on_key)
        win.add_controller(key_ctrl)

        self._reload()
        win.present()
        entry.grab_focus()

    def _reload(self) -> None:
        self.entries = load_entries()
        self._render_list()

    def _toggle_manage(self) -> None:
        self.managing = not self.managing
        if not self.managing:
            self._set_confirm_wipe(False)
        if self.manage_btn is not None:
            if self.managing:
                self.manage_btn.add_css_class("active")
                self.manage_btn.set_label("Done")
            else:
                self.manage_btn.remove_css_class("active")
                self.manage_btn.set_label("Manage")
        if self.manage_bar is not None:
            self.manage_bar.set_visible(self.managing)
        self._render_list()

    def _set_confirm_wipe(self, active: bool) -> None:
        self.confirming_wipe = active
        if self.confirm_bar is not None:
            self.confirm_bar.set_visible(active)

    def _pin_current(self) -> None:
        try:
            data = subprocess.check_output([WL_PASTE, "--no-newline"], stderr=subprocess.DEVNULL)
        except Exception:
            notify("Nothing text-copyable in current clipboard")
            return
        if not data:
            notify("Clipboard is empty")
            return
        save_pin_bytes(data)
        notify("Pinned current clipboard")
        self._reload()

    def _pin_entry(self, item: dict) -> None:
        if not item.get("raw_line"):
            return
        try:
            data = subprocess.check_output(
                [CLIPHIST, "decode"], input=item["raw_line"].encode("utf-8"), stderr=subprocess.DEVNULL
            )
        except Exception:
            return
        save_pin_bytes(data)
        notify("Pinned item")
        self._reload()

    def _unpin_entry(self, item: dict) -> None:
        path = item.get("path")
        if path and path.is_file():
            path.unlink(missing_ok=True)
            notify("Unpinned item")
            self._reload()

    def _delete_entry(self, item: dict) -> None:
        raw = item.get("raw_line")
        if not raw:
            return
        subprocess.run([CLIPHIST, "delete"], input=(raw + "\n").encode("utf-8"), check=False)
        self._reload()

    def _wipe_history(self) -> None:
        subprocess.run([CLIPHIST, "wipe"], check=False)
        self._set_confirm_wipe(False)
        notify("Cliphist history wiped (pins kept)")
        self._reload()

    def _render_list(self) -> None:
        if self.listbox is None:
            return
        while (child := self.listbox.get_first_child()) is not None:
            self.listbox.remove(child)

        query = (self.search.get_text() if self.search else "").strip().lower()
        self.visible_entries = [
            it for it in self.entries if not query or query in it["preview"].lower()
        ]

        for item in self.visible_entries:
            row_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            if item["kind"] == "pin":
                badge = Gtk.Label(label="PIN")
                badge.add_css_class("pin-badge")
                row_box.append(badge)

            lbl = Gtk.Label(label=item["preview"])
            lbl.add_css_class("clip-text")
            lbl.set_xalign(0.0)
            lbl.set_hexpand(True)
            lbl.set_ellipsize(Pango.EllipsizeMode.END)
            row_box.append(lbl)

            if self.managing:
                if item["kind"] == "pin":
                    ub = Gtk.Button(label="Unpin")
                    ub.add_css_class("danger-btn")
                    ub.connect("clicked", lambda _b, it=item: self._unpin_entry(it))
                    row_box.append(ub)
                else:
                    pb = Gtk.Button(label="Pin")
                    pb.add_css_class("mini-btn")
                    pb.connect("clicked", lambda _b, it=item: self._pin_entry(it))
                    row_box.append(pb)

                    db = Gtk.Button(label="Delete")
                    db.add_css_class("danger-btn")
                    db.connect("clicked", lambda _b, it=item: self._delete_entry(it))
                    row_box.append(db)

            self.listbox.append(row_box)

        first = self.listbox.get_row_at_index(0)
        if first is not None:
            self.listbox.select_row(first)

    def _activate_selected(self) -> None:
        if self.listbox is None:
            return
        row = self.listbox.get_selected_row()
        if row is not None:
            self._activate_index(row.get_index())

    def _activate_index(self, idx: int) -> None:
        if idx < 0 or idx >= len(self.visible_entries):
            return
        item = self.visible_entries[idx]
        if self.managing:
            return
        if item["kind"] == "pin" and item["path"]:
            copy_bytes(item["path"].read_bytes())
        elif item["raw_line"]:
            try:
                data = subprocess.check_output(
                    [CLIPHIST, "decode"],
                    input=item["raw_line"].encode("utf-8"),
                    stderr=subprocess.DEVNULL,
                )
                copy_bytes(data)
            except Exception:
                pass
        self.quit()

    def _move_sel(self, delta: int) -> None:
        if self.listbox is None or not self.visible_entries:
            return
        row = self.listbox.get_selected_row()
        cur = row.get_index() if row is not None else -1
        nxt = max(0, min(len(self.visible_entries) - 1, cur + delta))
        target = self.listbox.get_row_at_index(nxt)
        if target is not None:
            self.listbox.select_row(target)
            target.grab_focus() if self.managing else None

    def _on_key(
        self, _ctrl: Gtk.EventControllerKey, keyval: int, _keycode: int, state: Gdk.ModifierType
    ) -> bool:
        if keyval == Gdk.KEY_Escape:
            if self.confirming_wipe:
                self._set_confirm_wipe(False)
            else:
                self.quit()
            return True
        if keyval in (Gdk.KEY_v, Gdk.KEY_V) and (state & Gdk.ModifierType.SUPER_MASK):
            self.quit()
            return True
        if keyval == Gdk.KEY_Tab:
            self._toggle_manage()
            return True
        if keyval == Gdk.KEY_Down:
            self._move_sel(1)
            return True
        if keyval == Gdk.KEY_Up:
            self._move_sel(-1)
            return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and not self.managing:
            self._activate_selected()
            return True
        return False


def main() -> int:
    if toggle_existing():
        return 0
    try:
        app = CliphistMenuApp()
        GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (app.quit(), False)[1])
        return app.run(None)
    finally:
        cleanup_pid()


if __name__ == "__main__":
    raise SystemExit(main())
