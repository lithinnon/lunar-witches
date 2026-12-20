#!/usr/bin/env python3
"""
service-deck-menu: Interactive fuzzel --dmenu frontend for service-deck-helper.
Zero daemon, zero idle RAM. Launches on demand from a hotkey or Waybar button.
"""

import json
import subprocess
import sys


def run_dmenu(prompt, lines):
    proc = subprocess.run(
        ["fuzzel", "--dmenu", "--prompt", prompt, "--lines", str(min(max(len(lines), 1), 18))],
        input="\n".join(lines),
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    if proc.returncode != 0:
        return None
    choice = proc.stdout.strip()
    return choice if choice else None


def fetch_status():
    res = subprocess.run(
        ["service-deck-helper", "status"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    if res.returncode != 0:
        notify("Service Deck", f"Failed to query status:\n{res.stderr.strip()}", "critical")
        sys.exit(1)
    return json.loads(res.stdout)


def notify(title, body, urgency="normal"):
    subprocess.run(
        ["notify-send", "-u", urgency, "-a", "Service Deck", title, body],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def state_glyph(svc):
    if not svc.get("is_installed", True):
        return "·"
    if svc.get("active_state") == "failed":
        return "✗"
    if svc.get("active_state") in ("activating", "reloading"):
        return "◐"
    if svc.get("is_active"):
        return "●"
    return "○"


def enabled_tag(svc):
    if not svc.get("is_installed", True):
        return "missing"
    unit_state = svc.get("unit_state", "")
    if unit_state in ("enabled", "enabled-runtime"):
        return "en"
    if unit_state == "static":
        return "static"
    if unit_state == "disabled":
        return "dis"
    return unit_state or ("en" if svc.get("is_enabled") else "dis")


def service_menu(svc):
    scope = svc.get("scope", "user")
    svc_id = svc["id"]
    name = svc.get("name", svc_id)
    is_installed = svc.get("is_installed", True)
    active = bool(svc.get("is_active"))
    unit_state = svc.get("unit_state", "")
    is_enabled = bool(svc.get("is_enabled"))

    actions = []
    if is_installed:
        if active:
            actions.append(("stop", "Stop"))
            actions.append(("restart", "Restart"))
        else:
            actions.append(("start", "Start"))

        if unit_state != "static":
            if is_enabled:
                actions.append(("disable", "Disable (boot/login)"))
            else:
                actions.append(("enable", "Enable (boot/login)"))

    actions.append(("logs", "View Logs (ghostty)"))
    actions.append(("back", "← Back"))

    lines = [label for _, label in actions]
    tag = f"{state_glyph(svc)} {name} [{scope} | {enabled_tag(svc)}]"
    picked = run_dmenu(f"{tag} > ", lines)
    if picked is None:
        return "quit"

    action_map = {label: key for key, label in actions}
    act = action_map.get(picked)
    if act == "back" or act is None:
        return "back"

    if act == "logs":
        cmd = ["journalctl"]
        if scope == "user":
            cmd.append("--user")
        cmd.extend(["-u", svc_id, "-n", "120", "-f"])
        subprocess.Popen(["ghostty", "-e"] + cmd)
        return "quit"

    res = subprocess.run(
        ["service-deck-helper", "service", act, scope, svc_id],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    if res.returncode == 0:
        notify("Service Deck", f"{act.title()}: {name} ({svc_id})")
    else:
        notify("Service Deck", f"Failed to {act} {name} ({svc_id})", "critical")
    return "back"


def group_menu(grp):
    grp_id = grp.get("id", "ungrouped")
    grp_name = grp.get("name", grp_id)
    actions = [
        ("start_all", "Start All"),
        ("stop_all", "Stop All"),
        ("restart_all", "Restart All"),
        ("back", "← Back"),
    ]
    picked = run_dmenu(f"Group: {grp_name} ({grp['active_count']}/{grp['total_count']}) > ", [label for _, label in actions])
    if picked is None:
        return "quit"

    act = {label: key for key, label in actions}.get(picked)
    if act == "back" or act is None:
        return "back"

    res = subprocess.run(
        ["service-deck-helper", "group", act, grp_id],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    pretty = act.replace("_all", "").title()
    if res.returncode == 0:
        notify("Service Deck", f"{pretty} group: {grp_name}")
    else:
        notify("Service Deck", f"Failed {pretty.lower()} on group: {grp_name}", "critical")
    return "back"


def main():
    while True:
        data = fetch_status()
        lines = []
        targets = {}

        for grp in data.get("groups", []):
            grp_name = grp.get("name", "Group")
            active_n = grp.get("active_count", 0)
            total_n = grp.get("total_count", 0)
            header = f"▸ {grp_name} ({active_n}/{total_n} active)"
            lines.append(header)
            targets[header] = ("group", grp)

            for svc in grp.get("services", []):
                scope = svc.get("scope", "user")
                display = svc.get("name", svc["id"])
                line = f"  {state_glyph(svc)} {display}  [{scope} · {enabled_tag(svc)}]"
                lines.append(line)
                targets[line] = ("service", svc)

        total_active = data.get("total_active", 0)
        total_services = data.get("total_services", 0)
        picked = run_dmenu(f"Deck ({total_active}/{total_services}) > ", lines)
        if picked is None:
            return

        target = targets.get(picked)
        if target is None:
            return

        kind, obj = target
        res = group_menu(obj) if kind == "group" else service_menu(obj)
        if res == "quit":
            return


if __name__ == "__main__":
    main()
