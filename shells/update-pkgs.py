#!/usr/bin/env python3
"""Check and update upstream-pinned packages in lunar-witches."""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

USER_AGENT = "lunar-witches-update-pkgs/1.0"
GPUOPEN_REPOS = (
    "radeon_gpu_profiler",
    "radeon_memory_visualizer",
    "radeon_raytracing_analyzer",
    "radeon_gpu_analyzer",
    "radeon_gpu_detective",
)
COMFYUI_SYNCED_PINS = (
    "comfyui-frontend-package",
    "comfyui-workflow-templates",
    "comfyui-embedded-docs",
    "comfy-aimdo",
    "comfy-kitchen",
)
COMFYUI_LOCK_UPGRADES = (
    "comfy-mcp",
    "comfy-cli",
)

_PRINT_LOCK = threading.Lock()


def log(msg: str) -> None:
    with _PRINT_LOCK:
        print(msg, flush=True)


@dataclass
class UpdateResult:
    name: str
    status: str  # "up-to-date" | "outdated" | "updated" | "error"
    current: str
    latest: str
    detail: str = ""


def http_get_text(url: str) -> str:
    headers = {"User-Agent": USER_AGENT}
    if "api.github.com" in url:
        headers["Accept"] = "application/vnd.github+json"
        token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
        if token:
            headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=30) as resp:
        return resp.read().decode("utf-8")


def http_get_json(url: str) -> dict:
    return json.loads(http_get_text(url))


def github_latest_release(owner: str, repo: str) -> dict:
    return http_get_json(f"https://api.github.com/repos/{owner}/{repo}/releases/latest")


def pypi_latest_version(package: str) -> str:
    data = http_get_json(f"https://pypi.org/pypi/{package}/json")
    return str(data["info"]["version"])


def nix_prefetch_sri(url: str, *, unpack: bool, label: str = "") -> str:
    prefix = f"[{label}] " if label else ""
    if not unpack:
        # Multi-connection download via aria2c (e.g. gpuopen.com throttles single streams),
        # then add directly into /nix/store so subsequent `nix build` reuses it.
        filename = Path(urllib.parse.urlparse(url).path).name or "source"
        with tempfile.TemporaryDirectory(prefix="update-pkgs-") as tmpdir:
            log(f"==> {prefix}Downloading {filename} (16 connections via aria2c)...")
            subprocess.run(
                [
                    "aria2c",
                    "--max-connection-per-server=16",
                    "--split=16",
                    "--min-split-size=4M",
                    "--allow-overwrite=true",
                    "--console-log-level=warn",
                    "--summary-interval=0",
                    "-d",
                    tmpdir,
                    "-o",
                    filename,
                    url,
                ],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            local_file = Path(tmpdir) / filename
            subprocess.run(
                ["nix", "store", "add-file", str(local_file)],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            proc = subprocess.run(
                ["nix", "hash", "file", "--sri", "--type", "sha256", str(local_file)],
                check=True,
                capture_output=True,
                text=True,
            )
            return proc.stdout.strip()

    log(f"==> {prefix}Prefetching {url}...")
    proc = subprocess.run(
        ["nix", "store", "prefetch-file", "--json", "--unpack", url],
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    )
    data = json.loads(proc.stdout)
    return str(data["hash"])


def replace_once(
    text: str, pattern: str, replacement: str, label: str, *, flags: int = re.MULTILINE
) -> str:
    new_text, count = re.subn(pattern, replacement, text, count=1, flags=flags)
    if count != 1:
        raise RuntimeError(f"Expected 1 match for {label}, got {count}")
    return new_text


def update_antigravity_usage_monitor(repo: Path, check_only: bool) -> UpdateResult:
    nix_file = repo / "pkgs/antigravity-usage-monitor/default.nix"
    text = nix_file.read_text(encoding="utf-8")
    m_ver = re.search(r'^\s*version = "([^"]+)";', text, re.MULTILINE)
    if not m_ver:
        raise RuntimeError("Could not find version in antigravity-usage-monitor/default.nix")
    current = m_ver.group(1)

    rel = github_latest_release("yuhuan-dev", "antigravity-usage-monitor")
    latest = str(rel["tag_name"]).lstrip("v")
    if latest == current:
        return UpdateResult("antigravity-usage-monitor", "up-to-date", current, latest)
    if check_only:
        return UpdateResult("antigravity-usage-monitor", "outdated", current, latest)

    url = f"https://github.com/yuhuan-dev/antigravity-usage-monitor/releases/download/v{latest}/usage-monitor.zip"
    new_hash = nix_prefetch_sri(url, unpack=True, label="antigravity-usage-monitor")

    text = replace_once(text, r'(^\s*version = )"[^"]+";', rf'\g<1>"{latest}";', "version")
    text = replace_once(text, r'(^\s*hash = )"[^"]+";', rf'\g<1>"{new_hash}";', "hash")
    nix_file.write_text(text, encoding="utf-8")
    return UpdateResult("antigravity-usage-monitor", "updated", current, latest)


def update_tandem(repo: Path, check_only: bool) -> UpdateResult:
    nix_file = repo / "pkgs/tandem/default.nix"
    text = nix_file.read_text(encoding="utf-8")
    m_ver = re.search(r'^\s*version = "([^"]+)";', text, re.MULTILINE)
    if not m_ver:
        raise RuntimeError("Could not find version in tandem/default.nix")
    current = m_ver.group(1)

    rel = github_latest_release("saharshbaiju", "tandem")
    latest = str(rel["tag_name"]).lstrip("v")
    if latest == current:
        return UpdateResult("tandem", "up-to-date", current, latest)
    if check_only:
        return UpdateResult("tandem", "outdated", current, latest)

    url = f"https://github.com/saharshbaiju/tandem/archive/refs/tags/v{latest}.tar.gz"
    new_hash = nix_prefetch_sri(url, unpack=True, label="tandem")

    text = replace_once(text, r'(^\s*version = )"[^"]+";', rf'\g<1>"{latest}";', "version")
    text = replace_once(text, r'(^\s*hash = )"[^"]+";', rf'\g<1>"{new_hash}";', "hash")
    nix_file.write_text(text, encoding="utf-8")
    return UpdateResult("tandem", "updated", current, latest)


def _rdts_sort_key(ver: str) -> tuple[int, ...]:
    return tuple(int(part) for part in ver.split("-"))


def _fetch_gpuopen_candidates(gh_repo: str) -> set[str]:
    try:
        rel = github_latest_release("GPUOpen-Tools", gh_repo)
    except urllib.error.URLError:
        return set()
    body = str(rel.get("body") or "")
    return {
        m.group(1)
        for m in re.finditer(r"RadeonDeveloperToolSuite-([0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9]+)\.tgz", body)
    }


def update_radeon_developer_tool_suite(repo: Path, check_only: bool) -> UpdateResult:
    nix_file = repo / "pkgs/radeon-developer-tool-suite/default.nix"
    text = nix_file.read_text(encoding="utf-8")
    m_ver = re.search(r'^\s*version \? "([^"]+)",', text, re.MULTILINE)
    if not m_ver:
        raise RuntimeError("Could not find version arg in radeon-developer-tool-suite/default.nix")
    current = m_ver.group(1)

    candidates: set[str] = set()
    with concurrent.futures.ThreadPoolExecutor(max_workers=len(GPUOPEN_REPOS)) as pool:
        for found in pool.map(_fetch_gpuopen_candidates, GPUOPEN_REPOS):
            candidates.update(found)

    if not candidates:
        raise RuntimeError("Could not discover any RadeonDeveloperToolSuite-*.tgz in GPUOpen releases")

    latest = max(candidates, key=_rdts_sort_key)
    if _rdts_sort_key(latest) <= _rdts_sort_key(current):
        return UpdateResult("radeon-developer-tool-suite", "up-to-date", current, current)
    if check_only:
        return UpdateResult("radeon-developer-tool-suite", "outdated", current, latest)

    url = f"https://gpuopen.com/download/RadeonDeveloperToolSuite-{latest}.tgz"
    new_hash = nix_prefetch_sri(url, unpack=False, label="radeon-developer-tool-suite")

    text = replace_once(text, r'(^\s*version \? )"[^"]+",', rf'\g<1>"{latest}",', "version arg")
    text = replace_once(text, r'(^\s*hash \? )"[^"]+",', rf'\g<1>"{new_hash}",', "hash arg")
    nix_file.write_text(text, encoding="utf-8")
    return UpdateResult("radeon-developer-tool-suite", "updated", current, latest)


def _parse_requirements_pins(req_text: str) -> dict[str, str]:
    pins: dict[str, str] = {}
    for line in req_text.splitlines():
        line = line.split("#", 1)[0].strip()
        if "==" not in line:
            continue
        name, ver = line.split("==", 1)
        pins[name.strip().lower()] = ver.strip()
    return pins


def _parse_uv_lock_versions(lock_text: str, packages: tuple[str, ...]) -> dict[str, str]:
    versions: dict[str, str] = {}
    for pkg in packages:
        m = re.search(
            rf'^\[\[package\]\]\s*\nname = "{re.escape(pkg)}"\s*\nversion = "([^"]+)"',
            lock_text,
            re.MULTILINE,
        )
        if m:
            versions[pkg] = m.group(1)
    return versions


def update_comfyui(repo: Path, check_only: bool) -> UpdateResult:
    module_file = repo / "modules/suites/ai/comfyui.nix"
    pyproject_file = repo / "pkgs/comfyui/pyproject.toml"
    lock_file = repo / "pkgs/comfyui/uv.lock"
    module_text = module_file.read_text(encoding="utf-8")
    pyproject_text = pyproject_file.read_text(encoding="utf-8")
    lock_versions = _parse_uv_lock_versions(
        lock_file.read_text(encoding="utf-8"), COMFYUI_LOCK_UPGRADES
    )

    m_ver = re.search(
        r'version = lib\.mkOption \{\s*type = lib\.types\.str;\s*default = "([^"]+)";',
        module_text,
        re.DOTALL,
    )
    if not m_ver:
        raise RuntimeError("Could not find options.suites.ai.comfyui.version default in comfyui.nix")
    current = m_ver.group(1)

    pypi_targets = ("comfyui-manager", *COMFYUI_LOCK_UPGRADES)
    with concurrent.futures.ThreadPoolExecutor(max_workers=1 + len(pypi_targets)) as pool:
        rel_fut = pool.submit(github_latest_release, "Comfy-Org", "ComfyUI")
        pypi_futs = {pkg: pool.submit(pypi_latest_version, pkg) for pkg in pypi_targets}
        rel = rel_fut.result()
        pypi_latest = {pkg: fut.result() for pkg, fut in pypi_futs.items()}

    latest = str(rel["tag_name"]).lstrip("v")
    req_url = f"https://raw.githubusercontent.com/Comfy-Org/ComfyUI/v{latest}/requirements.txt"
    upstream_pins = _parse_requirements_pins(http_get_text(req_url))

    desired_pins: dict[str, str] = {}
    for pkg in COMFYUI_SYNCED_PINS:
        if pkg in upstream_pins:
            desired_pins[pkg] = upstream_pins[pkg]
    desired_pins["comfyui-manager"] = pypi_latest["comfyui-manager"]

    pin_diffs: list[str] = []
    for pkg, target_ver in desired_pins.items():
        m_pin = re.search(rf'"{re.escape(pkg)}==([^"]+)"', pyproject_text)
        if m_pin and m_pin.group(1) != target_ver:
            pin_diffs.append(f"{pkg} {m_pin.group(1)}->{target_ver}")
    for pkg in COMFYUI_LOCK_UPGRADES:
        locked_ver = lock_versions.get(pkg)
        if locked_ver and locked_ver != pypi_latest[pkg]:
            pin_diffs.append(f"{pkg} {locked_ver}->{pypi_latest[pkg]}")

    if latest == current and not pin_diffs:
        return UpdateResult("comfyui", "up-to-date", current, latest)

    detail = ", ".join(pin_diffs)
    if check_only:
        return UpdateResult("comfyui", "outdated", current, latest, detail)

    if latest != current:
        src_url = f"https://github.com/Comfy-Org/ComfyUI/archive/refs/tags/v{latest}.tar.gz"
        new_hash = nix_prefetch_sri(src_url, unpack=True, label="comfyui")
        module_text = replace_once(
            module_text,
            r'(comfyuiSrc = pkgs\.fetchFromGitHub \{.*?hash = )"[^"]+";',
            rf'\g<1>"{new_hash}";',
            "comfyuiSrc hash",
            flags=re.DOTALL,
        )
        module_text = replace_once(
            module_text,
            r'(version = lib\.mkOption \{\s*type = lib\.types\.str;\s*default = )"[^"]+";',
            rf'\g<1>"{latest}";',
            "comfyui version default",
            flags=re.DOTALL,
        )
        pyproject_text = replace_once(
            pyproject_text,
            r'(^version = )"[^"]+"',
            rf'\g<1>"{latest}"',
            "pyproject version",
        )

    for pkg, target_ver in desired_pins.items():
        pyproject_text = re.sub(
            rf'("{re.escape(pkg)}==)[^"]+(")',
            rf"\g<1>{target_ver}\g<2>",
            pyproject_text,
            count=1,
        )

    module_file.write_text(module_text, encoding="utf-8")
    pyproject_file.write_text(pyproject_text, encoding="utf-8")

    log("==> [comfyui] Running `uv lock`...")
    uv_cmd = ["uv", "lock"]
    for pkg in COMFYUI_LOCK_UPGRADES:
        uv_cmd.extend(["--upgrade-package", pkg])
    subprocess.run(uv_cmd, cwd=repo / "pkgs/comfyui", check=True)
    return UpdateResult("comfyui", "updated", current, latest, detail)


UPDATERS: dict[str, Callable[[Path, bool], UpdateResult]] = {
    "antigravity-usage-monitor": update_antigravity_usage_monitor,
    "radeon-developer-tool-suite": update_radeon_developer_tool_suite,
    "tandem": update_tandem,
    "comfyui": update_comfyui,
}


def find_repo_root(explicit: str | None) -> Path:
    if explicit:
        root = Path(explicit).resolve()
    else:
        proc = subprocess.run(
            ["git", "rev-parse", "--show-toplevel"],
            capture_output=True,
            text=True,
            check=False,
        )
        root = Path(proc.stdout.strip()).resolve() if proc.returncode == 0 else Path.cwd().resolve()

    if not (root / "flake.nix").is_file() or not (root / "pkgs").is_dir():
        raise SystemExit(f"error: {root} does not look like the lunar-witches flake root")
    return root


def _run_one(name: str, repo: Path, check_only: bool) -> UpdateResult:
    log(f"==> [{name}] Checking...")
    try:
        res = UPDATERS[name](repo, check_only)
    except Exception as exc:
        res = UpdateResult(name, "error", "?", "?", str(exc))
    ver_str = res.current if res.current == res.latest else f"{res.current} -> {res.latest}"
    log(f"==> [{name}] {res.status} ({ver_str})")
    return res


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="update-pkgs",
        description="Check and update upstream-pinned packages in lunar-witches (optionally alongside nix flake update).",
    )
    parser.add_argument(
        "packages",
        nargs="*",
        choices=sorted(UPDATERS.keys()),
        metavar="PACKAGE",
        help=f"Specific package(s) to check/update ({', '.join(sorted(UPDATERS.keys()))}). Default: all.",
    )
    parser.add_argument(
        "-f",
        "--flake",
        action="store_true",
        help="Run `nix flake update` before updating pkgs.",
    )
    parser.add_argument(
        "-c",
        "--check",
        action="store_true",
        help="Check for updates without modifying any files.",
    )
    parser.add_argument(
        "--repo",
        help="Path to the lunar-witches repository root (default: current git toplevel).",
    )
    args = parser.parse_args(argv)

    repo = find_repo_root(args.repo)

    if args.flake:
        if args.check:
            log("==> Skipping `nix flake update` in --check mode")
        else:
            log("==> Running `nix flake update`...")
            subprocess.run(["nix", "flake", "update"], cwd=repo, check=True)

    targets = args.packages or list(UPDATERS.keys())
    results_by_name: dict[str, UpdateResult] = {}

    with concurrent.futures.ThreadPoolExecutor(max_workers=len(targets)) as pool:
        future_map = {
            pool.submit(_run_one, name, repo, args.check): name for name in targets
        }
        for fut in concurrent.futures.as_completed(future_map):
            name = future_map[fut]
            results_by_name[name] = fut.result()

    results = [results_by_name[name] for name in targets]
    had_error = any(r.status == "error" for r in results)

    print("\nSummary:")
    width = max(len(r.name) for r in results)
    for r in results:
        ver_str = r.current if r.current == r.latest else f"{r.current} -> {r.latest}"
        extra = f" ({r.detail})" if r.detail else ""
        print(f"  {r.name:<{width}}  {r.status:<10}  {ver_str}{extra}")

    return 1 if had_error else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
