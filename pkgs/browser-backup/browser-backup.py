"""Atomic CoW + SQLite-consistent backups for browser logins, storage, and keyrings.

Backs up Brave, Waterfox (Flatpak), and matching KWallet / GNOME Keyring databases
into ~/.local/share/browser-backups/<timestamp>/ (mode 0700).

Records cookie prefix counts (v10/v11, zero values/hostnames) in manifest.json so
silent cookie purges are immediately visible via `browser-backup list`.
"""

import argparse
import datetime
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path

CP = "@CP@"
PGREP = "@PGREP@"

HOME = Path.home()
BACKUP_ROOT = Path(os.environ.get("XDG_DATA_HOME", HOME / ".local/share")) / "browser-backups"
BRAVE_ROOT = HOME / ".config/BraveSoftware/Brave-Browser"
WATERFOX_ROOT = HOME / ".var/app/net.waterfox.waterfox/.waterfox"
KWALLET_DIR = HOME / ".local/share/kwalletd"
KEYRINGS_DIR = HOME / ".local/share/keyrings"

BRAVE_SQLITE = ("Cookies", "Extension Cookies", "Login Data", "Login Data For Account", "Web Data")
BRAVE_FILES = ("Bookmarks", "Preferences", "Secure Preferences")
BRAVE_DIRS = ("Local Storage", "IndexedDB", "Local Extension Settings", "Sync Data")

WF_SQLITE = ("cookies.sqlite", "key4.db", "places.sqlite", "favicons.sqlite")
WF_FILES = ("logins.json", "logins-backup.json", "prefs.js", "containers.json")
WF_DIRS = ("storage",)


def cow_copy_dir(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run([CP, "-a", "--reflink=auto", str(src), str(dst)], check=True)


def copy_file(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)
    try:
        os.chmod(dst, 0o600)
    except OSError:
        pass


def backup_sqlite(src: Path, dst: Path) -> None:
    """Crash-consistent SQLite backup; falls back to temp copy if live DB is exclusively locked."""
    dst.parent.mkdir(parents=True, exist_ok=True)
    try:
        src_con = sqlite3.connect(f"file:{src}?mode=ro", uri=True, timeout=5.0)
        try:
            dst_con = sqlite3.connect(str(dst))
            try:
                src_con.backup(dst_con)
            finally:
                dst_con.close()
        finally:
            src_con.close()
    except sqlite3.OperationalError:
        with tempfile.TemporaryDirectory() as td:
            tmp_db = Path(td) / src.name
            shutil.copy2(src, tmp_db)
            for suffix in ("-wal", "-shm", "-journal"):
                side = src.with_name(src.name + suffix)
                if side.exists():
                    shutil.copy2(side, tmp_db.with_name(tmp_db.name + suffix))
            src_con = sqlite3.connect(f"file:{tmp_db}?mode=ro", uri=True)
            try:
                dst_con = sqlite3.connect(str(dst))
                try:
                    src_con.backup(dst_con)
                finally:
                    dst_con.close()
            finally:
                src_con.close()
    try:
        os.chmod(dst, 0o600)
    except OSError:
        pass


def cookie_prefix_counts(cookies_db: Path) -> dict[str, int]:
    """Count cookie rows by 3-byte os_crypt prefix (NO hostnames or values read)."""
    if not cookies_db.is_file():
        return {}
    counts: dict[str, int] = {}
    con = sqlite3.connect(f"file:{cookies_db}?mode=ro", uri=True)
    try:
        for (ev,) in con.execute("SELECT encrypted_value FROM cookies"):
            prefix = bytes(ev[:3]).decode("latin1", "replace") if ev else "plain"
            counts[prefix] = counts.get(prefix, 0) + 1
    except sqlite3.Error:
        return {}
    finally:
        con.close()
    return counts


def backup_brave(stage: Path) -> dict:
    info: dict = {"profiles": {}}
    if not BRAVE_ROOT.is_dir():
        return info
    dst_root = stage / "brave"
    ls = BRAVE_ROOT / "Local State"
    if ls.is_file():
        copy_file(ls, dst_root / "Local State")
    for prof in sorted(BRAVE_ROOT.iterdir()):
        if not prof.is_dir():
            continue
        if prof.name != "Default" and not prof.name.startswith("Profile "):
            continue
        dst_prof = dst_root / prof.name
        backed: list[str] = []
        for name in BRAVE_SQLITE:
            src = prof / name
            if src.is_file():
                backup_sqlite(src, dst_prof / name)
                backed.append(name)
        for name in BRAVE_FILES:
            src = prof / name
            if src.is_file():
                copy_file(src, dst_prof / name)
                backed.append(name)
        for name in BRAVE_DIRS:
            src = prof / name
            if src.is_dir():
                cow_copy_dir(src, dst_prof / name)
                backed.append(name)
        info["profiles"][prof.name] = {
            "items": backed,
            "cookie_prefixes": cookie_prefix_counts(dst_prof / "Cookies"),
        }
    return info


def backup_waterfox(stage: Path) -> dict:
    info: dict = {"profiles": {}}
    if not WATERFOX_ROOT.is_dir():
        return info
    dst_root = stage / "waterfox"
    for meta in ("profiles.ini", "installs.ini"):
        src = WATERFOX_ROOT / meta
        if src.is_file():
            copy_file(src, dst_root / meta)
    for prof in sorted(WATERFOX_ROOT.iterdir()):
        if not prof.is_dir():
            continue
        if not ((prof / "cookies.sqlite").is_file() or (prof / "places.sqlite").is_file()):
            continue
        dst_prof = dst_root / prof.name
        backed: list[str] = []
        for name in WF_SQLITE:
            src = prof / name
            if src.is_file():
                backup_sqlite(src, dst_prof / name)
                backed.append(name)
        for name in WF_FILES:
            src = prof / name
            if src.is_file():
                copy_file(src, dst_prof / name)
                backed.append(name)
        for name in WF_DIRS:
            src = prof / name
            if src.is_dir():
                cow_copy_dir(src, dst_prof / name)
                backed.append(name)
        info["profiles"][prof.name] = {"items": backed}
    return info


def backup_dir_if_exists(src: Path, dst: Path) -> bool:
    if not src.is_dir():
        return False
    cow_copy_dir(src, dst)
    try:
        os.chmod(dst, 0o700)
    except OSError:
        pass
    return True


def list_snapshots() -> list[Path]:
    if not BACKUP_ROOT.is_dir():
        return []
    snaps = [
        p
        for p in sorted(BACKUP_ROOT.iterdir())
        if p.is_dir() and not p.name.endswith(".tmp") and not p.name.startswith("pre-restore-")
    ]
    return snaps


def prune_snapshots(keep: int) -> list[str]:
    removed: list[str] = []
    snaps = list_snapshots()
    if keep <= 0 or len(snaps) <= keep:
        return removed
    for old in snaps[: len(snaps) - keep]:
        shutil.rmtree(old)
        removed.append(old.name)
    return removed


def cmd_backup(args: argparse.Namespace) -> int:
    BACKUP_ROOT.mkdir(parents=True, exist_ok=True)
    os.chmod(BACKUP_ROOT, 0o700)
    ts = datetime.datetime.now().strftime("%Y-%m-%d_%H%M%S")
    stage = BACKUP_ROOT / f"{ts}.tmp"
    final = BACKUP_ROOT / ts
    if stage.exists():
        shutil.rmtree(stage)
    stage.mkdir(mode=0o700)
    try:
        manifest = {
            "timestamp": ts,
            "brave": backup_brave(stage),
            "waterfox": backup_waterfox(stage),
            "kwalletd": backup_dir_if_exists(KWALLET_DIR, stage / "kwalletd"),
            "keyrings": backup_dir_if_exists(KEYRINGS_DIR, stage / "keyrings"),
        }
        mf = stage / "manifest.json"
        mf.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        os.chmod(mf, 0o600)
        stage.rename(final)
    except Exception:
        shutil.rmtree(stage, ignore_errors=True)
        raise

    pruned = prune_snapshots(args.keep)
    brave_def = manifest["brave"].get("profiles", {}).get("Default", {}).get("cookie_prefixes", {})
    print(f"backup ok: {final.name} (brave Default cookies={brave_def}, kwalletd={manifest['kwalletd']}, keyrings={manifest['keyrings']}, pruned={len(pruned)})")
    return 0


def cmd_list(_args: argparse.Namespace) -> int:
    snaps = list_snapshots()
    if not snaps:
        print(f"no backups in {BACKUP_ROOT}")
        return 0
    for snap in snaps:
        mf = snap / "manifest.json"
        summary = ""
        if mf.is_file():
            try:
                m = json.loads(mf.read_text(encoding="utf-8"))
                bc = m.get("brave", {}).get("profiles", {}).get("Default", {}).get("cookie_prefixes", {})
                wf_n = len(m.get("waterfox", {}).get("profiles", {}))
                kr = [k for k in ("kwalletd", "keyrings") if m.get(k)]
                summary = f"brave_cookies={bc} waterfox_profiles={wf_n} keyrings={','.join(kr) or 'none'}"
            except json.JSONDecodeError:
                summary = "manifest unreadable"
        print(f"{snap.name}  {summary}")
    return 0


def is_running(pattern: str, exact: bool = False) -> bool:
    cmd = [PGREP, "-x", pattern] if exact else [PGREP, "-f", pattern]
    return subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


def cmd_restore(args: argparse.Namespace) -> int:
    snap = BACKUP_ROOT / args.snapshot
    target = args.target
    if not snap.is_dir():
        print(f"error: snapshot not found: {snap}", file=sys.stderr)
        return 1

    if target == "brave" and is_running("brave", exact=True):
        print("error: brave is running; close it before restoring", file=sys.stderr)
        return 1
    if target == "waterfox" and (
        is_running("waterfox-bin", exact=True) or is_running("waterfox", exact=True)
    ):
        print("error: waterfox appears to be running; close it before restoring", file=sys.stderr)
        return 1

    ts = datetime.datetime.now().strftime("%Y-%m-%d_%H%M%S")
    safety = BACKUP_ROOT / f"pre-restore-{ts}" / target

    if target == "brave":
        src_root = snap / "brave"
        if not src_root.is_dir():
            print("error: snapshot has no brave backup", file=sys.stderr)
            return 1
        ls = src_root / "Local State"
        if ls.is_file():
            if (BRAVE_ROOT / "Local State").is_file():
                copy_file(BRAVE_ROOT / "Local State", safety / "Local State")
            copy_file(ls, BRAVE_ROOT / "Local State")
        for prof in sorted(src_root.iterdir()):
            if not prof.is_dir():
                continue
            dst_prof = BRAVE_ROOT / prof.name
            dst_prof.mkdir(parents=True, exist_ok=True)
            for item in prof.iterdir():
                dst = dst_prof / item.name
                if dst.exists():
                    if dst.is_dir():
                        cow_copy_dir(dst, safety / prof.name / item.name)
                        shutil.rmtree(dst)
                    else:
                        copy_file(dst, safety / prof.name / item.name)
                if item.is_dir():
                    cow_copy_dir(item, dst)
                else:
                    copy_file(item, dst)
                    if item.name in BRAVE_SQLITE:
                        for suffix in ("-wal", "-shm", "-journal"):
                            dst.with_name(dst.name + suffix).unlink(missing_ok=True)
        print(f"restored brave from {snap.name} (previous saved to {safety})")
        return 0

    if target == "waterfox":
        src_root = snap / "waterfox"
        if not src_root.is_dir():
            print("error: snapshot has no waterfox backup", file=sys.stderr)
            return 1
        for item in sorted(src_root.iterdir()):
            dst = WATERFOX_ROOT / item.name
            if item.is_file():
                if dst.is_file():
                    copy_file(dst, safety / item.name)
                copy_file(item, dst)
            elif item.is_dir():
                dst.mkdir(parents=True, exist_ok=True)
                for sub in item.iterdir():
                    sub_dst = dst / sub.name
                    if sub_dst.exists():
                        if sub_dst.is_dir():
                            cow_copy_dir(sub_dst, safety / item.name / sub.name)
                            shutil.rmtree(sub_dst)
                        else:
                            copy_file(sub_dst, safety / item.name / sub.name)
                    if sub.is_dir():
                        cow_copy_dir(sub, sub_dst)
                    else:
                        copy_file(sub, sub_dst)
                        if sub.name in WF_SQLITE:
                            for suffix in ("-wal", "-shm", "-journal"):
                                sub_dst.with_name(sub_dst.name + suffix).unlink(missing_ok=True)
        print(f"restored waterfox from {snap.name} (previous saved to {safety})")
        return 0

    if target in ("kwalletd", "keyrings"):
        src_dir = snap / target
        dst_dir = KWALLET_DIR if target == "kwalletd" else KEYRINGS_DIR
        if not src_dir.is_dir():
            print(f"error: snapshot has no {target} backup", file=sys.stderr)
            return 1
        if dst_dir.is_dir():
            cow_copy_dir(dst_dir, safety)
            shutil.rmtree(dst_dir)
        cow_copy_dir(src_dir, dst_dir)
        os.chmod(dst_dir, 0o700)
        print(f"restored {target} from {snap.name} (previous saved to {safety})")
        return 0

    print(f"error: unknown target {target}", file=sys.stderr)
    return 1


def main() -> int:
    parser = argparse.ArgumentParser(description="CoW + SQLite-consistent browser/keyring backups")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_bak = sub.add_parser("backup", help="Create a new snapshot")
    p_bak.add_argument("--keep", type=int, default=14, help="Snapshots to retain (default: 14)")
    p_bak.set_defaults(func=cmd_backup)

    p_ls = sub.add_parser("list", help="List available snapshots and Brave cookie prefix counts")
    p_ls.set_defaults(func=cmd_list)

    p_res = sub.add_parser("restore", help="Restore a target from a snapshot")
    p_res.add_argument("snapshot", help="Snapshot directory name (see `list`)")
    p_res.add_argument("target", choices=("brave", "waterfox", "kwalletd", "keyrings"))
    p_res.set_defaults(func=cmd_restore)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
