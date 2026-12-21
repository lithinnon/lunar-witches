"""Patch nomacs [DisplaySettings] to enforce lunar-dark theme while keeping window state writable."""

import sys
from pathlib import Path

# ARGB uint32 values matching lunar-dark palette (#14161b bg, #e6ebf5 fg, #84fad8 accent)
UPDATES = {
    "themeName312": "Dark-Theme.css",
    "bgColorNoMacsRGBA": "4279506459",
    "bgColorWidgetRGBA": "2852126720",
    "fgColorNoMacsRGBA": "4293323765",
    "highlightColorRGBA": "4286905048",
    "iconColorRGBA": "4293323765",
}


def patch_nomacs_conf(cfg: Path) -> None:
    cfg.parent.mkdir(parents=True, exist_ok=True)
    lines = cfg.read_text(encoding="utf-8", errors="surrogateescape").splitlines() if cfg.exists() else []
    out: list[str] = []
    seen: set[str] = set()
    in_sec = False
    found_sec = False

    for line in lines:
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            if in_sec:
                for k, v in UPDATES.items():
                    if k not in seen:
                        out.append(f"{k}={v}")
            in_sec = s == "[DisplaySettings]"
            found_sec = found_sec or in_sec
            out.append(line)
            continue
        if in_sec and "=" in line:
            key = line.split("=", 1)[0].strip()
            if key in UPDATES:
                out.append(f"{key}={UPDATES[key]}")
                seen.add(key)
                continue
        out.append(line)

    if in_sec:
        for k, v in UPDATES.items():
            if k not in seen:
                out.append(f"{k}={v}")
    elif not found_sec:
        if out and out[-1] != "":
            out.append("")
        out.append("[DisplaySettings]")
        for k, v in UPDATES.items():
            out.append(f"{k}={v}")

    cfg.write_text("\n".join(out) + "\n", encoding="utf-8", errors="surrogateescape")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} <path-to-Image-Lounge.conf>")
    patch_nomacs_conf(Path(sys.argv[1]))
