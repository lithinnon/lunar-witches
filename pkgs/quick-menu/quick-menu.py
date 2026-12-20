"""Categorized fuzzel --dmenu command hub for Niri.

Groups items by clear tag prefix so typing a category or keyword filters immediately:
  [Toggle]  live hardware/system toggles (Wi-Fi, Bluetooth, Audio, Mic, Idle, Power Profile)
  [Menu]    dedicated overlays & submenus (Service Deck, Display OSD, Keydeck, Cliphist, Symbols)
  [Power]   session & power actions (Lock, Screen Off, Suspend, Reboot, Shutdown, Quit Niri)
  [App]     common GUI app entrypoints
"""

import json
import shutil
import subprocess
import sys
from collections.abc import Callable


def run_out(cmd: list[str]) -> str:
    try:
        return subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL).strip()
    except Exception:
        return ""


def notify(title: str, body: str) -> None:
    if shutil.which("notify-send"):
        subprocess.run(["notify-send", "-a", "Quick Menu", "-t", "2200", title, body], check=False)


def spawn_detached(cmd: list[str]) -> None:
    subprocess.Popen(
        cmd,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )


def fuzzel_pick(prompt: str, lines: list[str], max_lines: int = 18) -> str:
    proc = subprocess.run(
        [
            "fuzzel",
            "--dmenu",
            "--prompt",
            prompt,
            "--lines",
            str(min(len(lines), max_lines)),
            "--width",
            "58",
        ],
        input="\n".join(lines),
        text=True,
        capture_output=True,
        check=False,
    )
    return proc.stdout.strip()


def confirm(action_label: str) -> bool:
    choice = fuzzel_pick(f"{action_label}? > ", ["Cancel", f"Yes, {action_label}"], max_lines=2)
    return choice == f"Yes, {action_label}"


def wifi_state() -> str:
    return "ON" if run_out(["nmcli", "radio", "wifi"]) == "enabled" else "OFF"


def bt_state() -> str:
    out = run_out(["bluetoothctl", "show"])
    return "ON" if "Powered: yes" in out else "OFF"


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
    raw = run_out(["idle-ctl", "status"])
    try:
        return json.loads(raw).get("text", "IDLE")
    except json.JSONDecodeError:
        return "IDLE"


def power_profile() -> str:
    return run_out(["powerprofilesctl", "get"]) or "unknown"


def toggle_wifi() -> None:
    cur = wifi_state()
    nxt = "off" if cur == "ON" else "on"
    subprocess.run(["nmcli", "radio", "wifi", nxt], check=False)
    notify("Wi-Fi", f"Turned {nxt.upper()}")


def toggle_bt() -> None:
    cur = bt_state()
    nxt = "off" if cur == "ON" else "on"
    subprocess.run(["bluetoothctl", "power", nxt], check=False)
    notify("Bluetooth", f"Turned {nxt.upper()}")


def toggle_mute(node: str, label: str) -> None:
    subprocess.run(["wpctl", "set-mute", node, "toggle"], check=False)
    notify(label, wp_state(node))


def cycle_power_profile() -> None:
    cur = power_profile()
    order = {"power-saver": "balanced", "balanced": "performance", "performance": "power-saver"}
    nxt = order.get(cur, "balanced")
    subprocess.run(["powerprofilesctl", "set", nxt], check=False)
    notify("Power Profile", nxt)


def guarded_action(label: str, cmd: list[str]) -> None:
    if confirm(label):
        subprocess.run(cmd, check=False)


def build_entries() -> list[tuple[str, Callable[[], None]]]:
    wf = wifi_state()
    bt = bt_state()
    vol = wp_state("@DEFAULT_AUDIO_SINK@")
    mic = wp_state("@DEFAULT_AUDIO_SOURCE@")
    idl = idle_state()
    pwr = power_profile()

    return [
        # Toggles
        (f"[Toggle]  Wi-Fi: {wf:<3}  → turn {'off' if wf == 'ON' else 'on'}", toggle_wifi),
        (f"[Toggle]  Bluetooth: {bt:<3}  → turn {'off' if bt == 'ON' else 'on'}", toggle_bt),
        (f"[Toggle]  Audio: {vol:<5}  → mute / unmute", lambda: toggle_mute("@DEFAULT_AUDIO_SINK@", "Audio")),
        (f"[Toggle]  Mic: {mic:<5}    → mute / unmute", lambda: toggle_mute("@DEFAULT_AUDIO_SOURCE@", "Microphone")),
        (f"[Toggle]  Idle: {idl:<11} → toggle keep awake", lambda: spawn_detached(["idle-ctl", "toggle"])),
        (f"[Toggle]  Power Profile: {pwr} → cycle", cycle_power_profile),
        # Menus / overlays
        ("[Menu]    Service Deck", lambda: spawn_detached(["service-deck-menu"])),
        ("[Menu]    Display Mode OSD (Extend / Mirror / Only)", lambda: spawn_detached(["niri-display-osd"])),
        ("[Menu]    Keydeck (Hotkey Overlay)", lambda: spawn_detached(["niri-keydeck"])),
        ("[Menu]    Clipboard History (Pinned + Recent)", lambda: spawn_detached(["cliphist-menu"])),
        ("[Menu]    Symbols (Emoji / Kaomoji / Nerd / Math)", lambda: spawn_detached(["rofimoji"])),
        ("[Menu]    Idle / Keep Awake Options", lambda: spawn_detached(["idle-ctl", "menu"])),
        # Power & session
        ("[Power]   Lock Screen", lambda: spawn_detached(["swaylock", "-f"])),
        ("[Power]   Screen Off", lambda: subprocess.run(["niri", "msg", "action", "power-off-monitors"], check=False)),
        ("[Power]   Suspend", lambda: subprocess.run(["systemctl", "suspend"], check=False)),
        ("[Power]   Quit Niri", lambda: guarded_action("Quit Niri", ["niri", "msg", "action", "quit", "--skip-confirmation"])),
        ("[Power]   Reboot", lambda: guarded_action("Reboot", ["systemctl", "reboot"])),
        ("[Power]   Shutdown", lambda: guarded_action("Shutdown", ["systemctl", "poweroff"])),
        # App entrypoints
        ("[App]     All Applications (fuzzel)", lambda: spawn_detached(["fuzzel"])),
        ("[App]     Terminal (Ghostty)", lambda: spawn_detached(["ghostty"])),
        ("[App]     Files (Nemo)", lambda: spawn_detached(["nemo"])),
        ("[App]     Notes (GNOME Text Editor)", lambda: spawn_detached(["gnome-text-editor"])),
        ("[App]     Calculator (GNOME Calculator)", lambda: spawn_detached(["gnome-calculator"])),
        ("[App]     Audio Mixer (pavucontrol)", lambda: spawn_detached(["pavucontrol"])),
        ("[App]     Network Settings (nm-connection-editor)", lambda: spawn_detached(["nm-connection-editor"])),
        ("[App]     Bluetooth Manager (blueman-manager)", lambda: spawn_detached(["blueman-manager"])),
        ("[App]     ROG Control Center", lambda: spawn_detached(["rog-control-center"])),
    ]


def main() -> int:
    entries = build_entries()
    labels = [label for label, _ in entries]
    if "--dump" in sys.argv:
        print("\n".join(labels))
        return 0
    choice = fuzzel_pick("Quick > ", labels)
    if not choice:
        return 0
    for label, action in entries:
        if label == choice:
            action()
            return 0
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
