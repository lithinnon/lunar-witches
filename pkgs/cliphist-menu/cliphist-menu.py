#!@PYTHON@
"""GTK4 layer-shell clipboard picker with persistent pins and inline Manage mode.

Reads ~/.local/share/pinned-clipboards/* (0600, never evicted by cliphist rotation)
plus `cliphist list`. Toggleable via PID file; exits cleanly on dismiss (0 idle RAM).
"""

import ctypes
import datetime
import os
import re
import signal
import subprocess
from pathlib import Path

ctypes.CDLL("@LAYER_SHELL_LIB@", mode=ctypes.RTLD_GLOBAL)

import gi  # noqa: E402

gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")
gi.require_version("GLibUnix", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from gi.repository import Gdk, GdkPixbuf, GLib, GLibUnix, Gtk, Pango, Gtk4LayerShell as LayerShell  # noqa: E402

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
.img-meta {
    color: #8b93a7;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
}
.thumb-frame {
    background: #14161b;
    border: 1px solid #354156;
    border-radius: 6px;
    padding: 2px;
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


CLIPHIST_IMG_RE = re.compile(
    r"^\[\[ binary data (.+?) (png|jpe?g|webp|gif|bmp) (\d+)x(\d+) \]\]$",
    re.IGNORECASE,
)


def sniff_image_format(data: bytes) -> tuple[str, str] | None:
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return ("png", "image/png")
    if data.startswith(b"\xff\xd8\xff"):
        return ("jpg", "image/jpeg")
    if len(data) >= 12 and data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return ("webp", "image/webp")
    if data.startswith((b"GIF87a", b"GIF89a")):
        return ("gif", "image/gif")
    if data.startswith(b"BM"):
        return ("bmp", "image/bmp")
    return None


def fmt_bytes(n: int) -> str:
    if n < 1024:
        return f"{n} B"
    if n < 1024 * 1024:
        return f"{n / 1024:.0f} KiB"
    return f"{n / (1024 * 1024):.1f} MiB"


def bytes_to_thumbnail(data: bytes, max_w: int = 128, max_h: int = 64) -> Gdk.Texture | None:
    try:
        loader = GdkPixbuf.PixbufLoader()

        def on_size_prepared(ldr: GdkPixbuf.PixbufLoader, w: int, h: int) -> None:
            if w > 0 and h > 0:
                scale = min(max_w / w, max_h / h, 1.0)
                if scale < 1.0:
                    ldr.set_size(max(1, round(w * scale)), max(1, round(h * scale)))

        loader.connect("size-prepared", on_size_prepared)
        loader.write(data)
        loader.close()
        pb = loader.get_pixbuf()
        if pb is None:
            return None
        fmt = Gdk.MemoryFormat.R8G8B8A8 if pb.get_has_alpha() else Gdk.MemoryFormat.R8G8B8
        return Gdk.MemoryTexture.new(
            pb.get_width(),
            pb.get_height(),
            fmt,
            pb.read_pixel_bytes(),
            pb.get_rowstride(),
        )
    except Exception:
        return None


def decode_cliphist_bytes(raw_line: str) -> bytes | None:
    try:
        return subprocess.check_output(
            [CLIPHIST, "decode"], input=raw_line.encode("utf-8"), stderr=subprocess.DEVNULL
        )
    except Exception:
        return None


def load_entries() -> list[dict]:
    items: list[dict] = []
    if PIN_DIR.is_dir():
        for f in sorted(PIN_DIR.iterdir()):
            if not f.is_file():
                continue
            try:
                raw = f.read_bytes()
            except OSError:
                continue
            img_info = sniff_image_format(raw)
            if img_info is not None:
                ext, mime = img_info
                items.append({
                    "kind": "pin",
                    "path": f,
                    "is_image": True,
                    "mime": mime,
                    "preview": f"Image · {ext.upper()} · {fmt_bytes(len(raw))}",
                    "search_text": f"image {ext} pin {fmt_bytes(len(raw))}".lower(),
                    "raw_line": None,
                })
            else:
                text = raw.decode("utf-8", errors="replace")
                preview = single_line_preview(text)
                items.append({
                    "kind": "pin",
                    "path": f,
                    "is_image": False,
                    "mime": None,
                    "preview": preview,
                    "search_text": preview.lower(),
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
        m = CLIPHIST_IMG_RE.match(display.strip())
        if m:
            size_str, fmt, w, h = m.groups()
            fmt_l = fmt.lower()
            mime = "image/jpeg" if fmt_l in ("jpg", "jpeg") else f"image/{fmt_l}"
            preview = f"{fmt.upper()} · {w}×{h} · {size_str}"
            items.append({
                "kind": "hist",
                "path": None,
                "is_image": True,
                "mime": mime,
                "preview": preview,
                "search_text": f"image {fmt_l} {w}x{h} {size_str} {display}".lower(),
                "raw_line": line,
            })
        else:
            preview = single_line_preview(display)
            items.append({
                "kind": "hist",
                "path": None,
                "is_image": False,
                "mime": None,
                "preview": preview,
                "search_text": preview.lower(),
                "raw_line": line,
            })
    return items


def save_pin_bytes(data: bytes) -> Path:
    PIN_DIR.mkdir(parents=True, exist_ok=True)
    os.chmod(PIN_DIR, 0o700)
    ts = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    img_info = sniff_image_format(data)
    ext = img_info[0] if img_info is not None else "txt"
    dst = PIN_DIR / f"pin-{ts}.{ext}"
    dst.write_bytes(data)
    os.chmod(dst, 0o600)
    return dst


def copy_bytes(data: bytes, mime: str | None = None) -> None:
    cmd = [WL_COPY, "--type", mime] if mime else [WL_COPY]
    subprocess.run(cmd, input=data, check=False)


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
        self.hint_lbl: Gtk.Label | None = None
        self.scroller: Gtk.ScrolledWindow | None = None
        self.listbox: Gtk.ListBox | None = None
        self._scroll_tick_id = 0
        self._thumb_cache: dict[str, Gdk.Texture | None] = {}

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
        pin_cur = Gtk.Button(label="Pin Current [c]")
        pin_cur.add_css_class("toolbar-btn")
        pin_cur.connect("clicked", lambda _b: self._pin_current())
        mbar.append(pin_cur)

        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        mbar.append(spacer)

        wipe_btn = Gtk.Button(label="Wipe History [w]")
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
        self.scroller = scroller
        listbox = Gtk.ListBox()
        listbox.add_css_class("clip-list")
        listbox.set_selection_mode(Gtk.SelectionMode.SINGLE)
        listbox.connect("row-activated", lambda _lb, row: self._activate_index(row.get_index()))
        self.listbox = listbox
        scroller.set_child(listbox)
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

        self._update_hint()
        self._reload()
        win.present()
        entry.grab_focus()

    def _update_hint(self) -> None:
        if self.hint_lbl is None:
            return
        if self.confirming_wipe:
            self.hint_lbl.set_text("Enter / y Confirm Wipe  ·  Esc / n Cancel")
        elif self.managing:
            self.hint_lbl.set_text("↑/↓/j/k Select  ·  p Pin/Unpin  ·  d/Del Delete  ·  c Pin Current  ·  w Wipe  ·  / Search  ·  Tab/Esc Done")
        else:
            self.hint_lbl.set_text("↑/↓ Select  ·  Enter Copy  ·  Tab Manage  ·  Esc Close")

    def _get_thumbnail(self, item: dict) -> Gdk.Texture | None:
        key = str(item["path"]) if item.get("path") else str(item.get("raw_line") or "")
        if not key:
            return None
        if key in self._thumb_cache:
            return self._thumb_cache[key]
        raw: bytes | None = None
        if item.get("path"):
            try:
                raw = item["path"].read_bytes()
            except OSError:
                raw = None
        elif item.get("raw_line"):
            raw = decode_cliphist_bytes(item["raw_line"])
        tex = bytes_to_thumbnail(raw) if raw else None
        self._thumb_cache[key] = tex
        return tex

    def _reload(self, keep_idx: int | None = None) -> None:
        self.entries = load_entries()
        live_keys = {
            str(it["path"]) if it.get("path") else str(it.get("raw_line") or "")
            for it in self.entries
        }
        self._thumb_cache = {k: v for k, v in self._thumb_cache.items() if k in live_keys}
        self._render_list(keep_idx=keep_idx)

    def _search_focused(self) -> bool:
        if self.search is None:
            return False
        delegate = self.search.get_delegate()
        return self.search.has_focus() or (delegate is not None and delegate.has_focus())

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
        self._update_hint()
        cur_idx = self._selected_index()
        self._render_list(keep_idx=cur_idx)
        if self.managing and self.listbox is not None:
            row = self.listbox.get_selected_row()
            if row is not None:
                row.grab_focus()
        elif not self.managing and self.search is not None:
            self.search.grab_focus()

    def _set_confirm_wipe(self, active: bool) -> None:
        self.confirming_wipe = active
        if self.confirm_bar is not None:
            self.confirm_bar.set_visible(active)
        self._update_hint()

    def _selected_index(self) -> int:
        if self.listbox is None:
            return 0
        row = self.listbox.get_selected_row()
        return row.get_index() if row is not None else 0

    def _selected_item(self) -> dict | None:
        idx = self._selected_index()
        if 0 <= idx < len(self.visible_entries):
            return self.visible_entries[idx]
        return None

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
        idx = self._selected_index()
        try:
            data = subprocess.check_output(
                [CLIPHIST, "decode"], input=item["raw_line"].encode("utf-8"), stderr=subprocess.DEVNULL
            )
        except Exception:
            return
        save_pin_bytes(data)
        notify("Pinned item")
        self._reload(keep_idx=idx)

    def _unpin_entry(self, item: dict) -> None:
        path = item.get("path")
        if path and path.is_file():
            idx = self._selected_index()
            path.unlink(missing_ok=True)
            notify("Unpinned item")
            self._reload(keep_idx=idx)

    def _toggle_pin_selected(self) -> None:
        item = self._selected_item()
        if item is None:
            return
        if item["kind"] == "pin":
            self._unpin_entry(item)
        else:
            self._pin_entry(item)

    def _delete_entry(self, item: dict) -> None:
        raw = item.get("raw_line")
        if not raw:
            return
        idx = self._selected_index()
        subprocess.run([CLIPHIST, "delete"], input=(raw + "\n").encode("utf-8"), check=False)
        self._reload(keep_idx=idx)

    def _delete_selected(self) -> None:
        item = self._selected_item()
        if item is None:
            return
        if item["kind"] == "pin":
            notify("Item is pinned — unpin it first [p]")
            return
        self._delete_entry(item)

    def _wipe_history(self) -> None:
        subprocess.run([CLIPHIST, "wipe"], check=False)
        self._set_confirm_wipe(False)
        notify("Cliphist history wiped (pins kept)")
        self._reload()

    def _render_list(self, keep_idx: int | None = None) -> None:
        if self.listbox is None:
            return
        while (child := self.listbox.get_first_child()) is not None:
            self.listbox.remove(child)

        query = (self.search.get_text() if self.search else "").strip().lower()
        self.visible_entries = [
            it for it in self.entries if not query or query in it["search_text"]
        ]

        for item in self.visible_entries:
            row_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            if item["kind"] == "pin":
                badge = Gtk.Label(label="PIN")
                badge.add_css_class("pin-badge")
                badge.set_valign(Gtk.Align.CENTER)
                row_box.append(badge)

            if item.get("is_image"):
                tex = self._get_thumbnail(item)
                if tex is not None:
                    frame = Gtk.Frame()
                    frame.add_css_class("thumb-frame")
                    frame.set_valign(Gtk.Align.CENTER)
                    pic = Gtk.Picture.new_for_paintable(tex)
                    pic.set_can_shrink(True)
                    pic.set_content_fit(Gtk.ContentFit.CONTAIN)
                    pic.set_size_request(112, 56)
                    frame.set_child(pic)
                    row_box.append(frame)

                lbl = Gtk.Label(label=item["preview"])
                lbl.add_css_class("img-meta")
                lbl.set_xalign(0.0)
                lbl.set_hexpand(True)
                lbl.set_valign(Gtk.Align.CENTER)
                lbl.set_ellipsize(Pango.EllipsizeMode.END)
                row_box.append(lbl)
            else:
                lbl = Gtk.Label(label=item["preview"])
                lbl.add_css_class("clip-text")
                lbl.set_xalign(0.0)
                lbl.set_hexpand(True)
                lbl.set_ellipsize(Pango.EllipsizeMode.END)
                row_box.append(lbl)

            if self.managing:
                if item["kind"] == "pin":
                    ub = Gtk.Button(label="Unpin [p]")
                    ub.add_css_class("danger-btn")
                    ub.set_can_focus(False)
                    ub.set_valign(Gtk.Align.CENTER)
                    ub.connect("clicked", lambda _b, it=item: self._unpin_entry(it))
                    row_box.append(ub)
                else:
                    pb = Gtk.Button(label="Pin [p]")
                    pb.add_css_class("mini-btn")
                    pb.set_can_focus(False)
                    pb.set_valign(Gtk.Align.CENTER)
                    pb.connect("clicked", lambda _b, it=item: self._pin_entry(it))
                    row_box.append(pb)

                    db = Gtk.Button(label="Delete [d]")
                    db.add_css_class("danger-btn")
                    db.set_can_focus(False)
                    db.set_valign(Gtk.Align.CENTER)
                    db.connect("clicked", lambda _b, it=item: self._delete_entry(it))
                    row_box.append(db)

            self.listbox.append(row_box)

        if self.visible_entries:
            target_idx = 0 if keep_idx is None else max(0, min(len(self.visible_entries) - 1, keep_idx))
            target_row = self.listbox.get_row_at_index(target_idx)
            if target_row is not None:
                self.listbox.select_row(target_row)
                if self.managing and not self._search_focused():
                    target_row.grab_focus()
                self._queue_scroll_to_selected()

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
            raw = item["path"].read_bytes()
            img_info = sniff_image_format(raw)
            copy_bytes(raw, mime=img_info[1] if img_info is not None else None)
        elif item["raw_line"]:
            data = decode_cliphist_bytes(item["raw_line"])
            if data is not None:
                img_info = sniff_image_format(data)
                copy_bytes(data, mime=img_info[1] if img_info is not None else item.get("mime"))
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
        if self.listbox is None or not self.visible_entries:
            return
        row = self.listbox.get_selected_row()
        cur = row.get_index() if row is not None else -1
        nxt = max(0, min(len(self.visible_entries) - 1, cur + delta))
        target = self.listbox.get_row_at_index(nxt)
        if target is not None:
            self.listbox.select_row(target)
            target.grab_focus() if self.managing else None
            if not self._scroll_to_selected():
                self._queue_scroll_to_selected()

    def _on_key(
        self, _ctrl: Gtk.EventControllerKey, keyval: int, _keycode: int, state: Gdk.ModifierType
    ) -> bool:
        alt = bool(state & Gdk.ModifierType.ALT_MASK)
        ctrl = bool(state & Gdk.ModifierType.CONTROL_MASK)
        sup = bool(state & Gdk.ModifierType.SUPER_MASK)
        in_search = self._search_focused()

        if self.confirming_wipe:
            if keyval in (Gdk.KEY_Escape, Gdk.KEY_n, Gdk.KEY_N):
                self._set_confirm_wipe(False)
                return True
            if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter, Gdk.KEY_y, Gdk.KEY_Y):
                self._wipe_history()
                return True
            return True

        if ctrl and not alt and not sup and keyval in (Gdk.KEY_a, Gdk.KEY_A) and self.search is not None:
            if not in_search:
                self.search.grab_focus()
                self.search.select_region(0, -1)
                return True
            return False

        if keyval == Gdk.KEY_Escape:
            if self.managing:
                if in_search and self.listbox is not None:
                    row = self.listbox.get_selected_row()
                    if row is not None:
                        row.grab_focus()
                        return True
                self._toggle_manage()
            else:
                self.quit()
            return True
        if keyval in (Gdk.KEY_v, Gdk.KEY_V) and sup:
            self.quit()
            return True
        if keyval == Gdk.KEY_Tab:
            self._toggle_manage()
            return True
        if keyval == Gdk.KEY_Down:
            if self.managing and in_search and self.listbox is not None:
                row = self.listbox.get_selected_row()
                if row is not None:
                    row.grab_focus()
                return True
            self._move_sel(1)
            return True
        if ctrl and not alt and not sup and keyval in (Gdk.KEY_j, Gdk.KEY_J, Gdk.KEY_n, Gdk.KEY_N):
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

        # Manage-mode actions (single-letter when list focused; Alt+<key> works even in search!)
        if self.managing:
            if (not in_search and keyval in (Gdk.KEY_Delete, Gdk.KEY_KP_Delete)) or (alt and keyval in (Gdk.KEY_d, Gdk.KEY_D)):
                self._delete_selected()
                return True
            if alt and keyval in (Gdk.KEY_p, Gdk.KEY_P):
                self._toggle_pin_selected()
                return True
            if alt and keyval in (Gdk.KEY_c, Gdk.KEY_C):
                self._pin_current()
                return True
            if alt and keyval in (Gdk.KEY_w, Gdk.KEY_W):
                self._set_confirm_wipe(True)
                return True
            if not in_search:
                if keyval in (Gdk.KEY_j,):
                    self._move_sel(1)
                    return True
                if keyval in (Gdk.KEY_k,):
                    self._move_sel(-1)
                    return True
                if keyval in (Gdk.KEY_p, Gdk.KEY_P):
                    self._toggle_pin_selected()
                    return True
                if keyval in (Gdk.KEY_d, Gdk.KEY_D, Gdk.KEY_BackSpace):
                    self._delete_selected()
                    return True
                if keyval in (Gdk.KEY_c, Gdk.KEY_C):
                    self._pin_current()
                    return True
                if keyval in (Gdk.KEY_w, Gdk.KEY_W):
                    self._set_confirm_wipe(True)
                    return True
                if keyval == Gdk.KEY_slash and self.search is not None:
                    self.search.grab_focus()
                    return True
                if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
                    self._toggle_pin_selected()
                    return True
            elif keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and self.listbox is not None:
                row = self.listbox.get_selected_row()
                if row is not None:
                    row.grab_focus()
                return True
            return False

        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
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
