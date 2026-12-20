#!@PYTHON@
"""Event-driven Niri event-stream listener for Steam game hint toasts.

Blocks on `niri msg --json event-stream` (zero polling, zero GTK memory while idle)
and spawns `niri-steam-hint-toast` once per newly opened `steam_app_*` window.
"""

import json
import subprocess

NIRI = "@NIRI@"
TOAST = "@TOAST@"


def is_steam_game(app_id: str | None) -> bool:
    return bool(app_id) and app_id.startswith("steam_app_")


def show_toast(title: str | None = None) -> None:
    cmd = [TOAST]
    if title:
        cmd.append(title)
    subprocess.Popen(
        cmd,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )


def main() -> int:
    seen: set[int] = set()
    proc = subprocess.Popen(
        [NIRI, "msg", "--json", "event-stream"],
        stdout=subprocess.PIPE,
        text=True,
    )
    assert proc.stdout is not None
    try:
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                continue

            if "WindowsChanged" in event:
                # Seed already-open windows so restarting the listener doesn't falsely toast.
                seen = {
                    int(w["id"])
                    for w in event["WindowsChanged"].get("windows", [])
                    if "id" in w
                }
            elif "WindowOpenedOrChanged" in event:
                w = event["WindowOpenedOrChanged"].get("window") or {}
                wid = w.get("id")
                if wid is None:
                    continue
                wid = int(wid)
                if wid not in seen:
                    seen.add(wid)
                    if is_steam_game(w.get("app_id")):
                        show_toast(w.get("title"))
            elif "WindowClosed" in event:
                wid = event["WindowClosed"].get("id")
                if wid is not None:
                    seen.discard(int(wid))
    finally:
        proc.terminate()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
