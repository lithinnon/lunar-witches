#!@PYTHON@
"""Transient bottom-right layer-shell toast reminding Mod+W / Mod+Shift+F for Steam games."""

import ctypes
import signal
import sys

# Load libgtk4-layer-shell before libwayland-client without polluting LD_PRELOAD.
ctypes.CDLL("@LAYER_SHELL_LIB@", mode=ctypes.RTLD_GLOBAL)

import gi  # noqa: E402

gi.require_version("Gdk", "4.0")
gi.require_version("GLibUnix", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Gtk4LayerShell", "1.0")

from gi.repository import Gdk, GLib, GLibUnix, Gtk, Gtk4LayerShell as LayerShell  # noqa: E402

TIMEOUT_SECONDS = 7

CSS = """
window {
    background: transparent;
}
.toast-shell {
    background-color: rgba(20, 22, 27, 0.94);
    border: 2px solid #84fad8;
    border-radius: 12px;
    padding: 12px 16px;
    color: #e6ebf5;
}
.toast-tag {
    color: #84fad8;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 11.5px;
    font-weight: 700;
    letter-spacing: 0.05em;
}
.toast-sub {
    color: #8b93a7;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 11.5px;
}
.keycap {
    background: #1e222a;
    color: #84fad8;
    border: 1px solid #354156;
    border-bottom: 2px solid #354156;
    border-radius: 5px;
    padding: 2px 6px;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    font-weight: 700;
}
.plus-sep {
    color: #5d677c;
    font-family: "JetBrainsMono Nerd Font", monospace;
    font-size: 11px;
    margin: 0 1px;
}
.hint-label {
    color: #e6ebf5;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 12.5px;
    margin-left: 6px;
}
"""


def build_keycaps(parts: list[str]) -> Gtk.Box:
    box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=0)
    for idx, part in enumerate(parts):
        if idx > 0:
            sep = Gtk.Label(label="+")
            sep.add_css_class("plus-sep")
            box.append(sep)
        cap = Gtk.Label(label=part)
        cap.add_css_class("keycap")
        box.append(cap)
    return box


class SteamHintApp(Gtk.Application):
    def __init__(self, game_title: str | None) -> None:
        super().__init__(application_id="dev.lunar.niri-steam-hint-toast")
        self.game_title = game_title

    def do_activate(self) -> None:
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )

        win = Gtk.ApplicationWindow(application=self)
        win.set_title("niri-steam-hint")
        win.set_decorated(False)

        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, "niri-steam-hint")
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        LayerShell.set_anchor(win, LayerShell.Edge.BOTTOM, True)
        LayerShell.set_anchor(win, LayerShell.Edge.RIGHT, True)
        LayerShell.set_margin(win, LayerShell.Edge.BOTTOM, 20)
        LayerShell.set_margin(win, LayerShell.Edge.RIGHT, 20)
        LayerShell.set_exclusive_zone(win, 0)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.NONE)

        shell = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        shell.add_css_class("toast-shell")

        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        tag = Gtk.Label(label="STEAM GAME")
        tag.add_css_class("toast-tag")
        header.append(tag)
        if self.game_title:
            sub = Gtk.Label(label=self.game_title[:28])
            sub.add_css_class("toast-sub")
            header.append(sub)
        shell.append(header)

        row1 = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        row1.append(build_keycaps(["Mod", "W"]))
        l1 = Gtk.Label(label="Toggle Tile / Float")
        l1.add_css_class("hint-label")
        row1.append(l1)
        shell.append(row1)

        row2 = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        row2.append(build_keycaps(["Mod", "Shift", "F"]))
        l2 = Gtk.Label(label="Toggle Fullscreen")
        l2.add_css_class("hint-label")
        row2.append(l2)
        shell.append(row2)

        click = Gtk.GestureClick()
        click.connect("released", lambda *_args: self.quit())
        shell.add_controller(click)

        win.set_child(shell)
        win.present()

        GLib.timeout_add_seconds(TIMEOUT_SECONDS, lambda: (self.quit(), False)[1])


def main() -> int:
    game_title = sys.argv[1] if len(sys.argv) > 1 else None
    app = SteamHintApp(game_title)
    GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: (app.quit(), False)[1])
    return app.run(None)


if __name__ == "__main__":
    raise SystemExit(main())
