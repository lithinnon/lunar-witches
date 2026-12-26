# Open Verification & Cleanup (`lunar-qualia`)

- **Updated:** 2026-12-26
- **Scope:** project
- **Tags:** s2idle, sleep, suspend, EBUSY, mmc0, vrr, edp, btrfs, impermanence, snapshots, nixpkgs, workarounds, gnustep-base, python3-doc, fastmcp

Standing multi-week verification and burn-in cleanup items (graduated out of ephemeral session handoffs):

- **s2idle / sleep & SD card (`mmc0`):**
  - Watch `s2idle` fix (`~/s2idle-test/{run,watch}.sh` via root `systemd-run`).
  - Check `cached subsystem IDs` after BIOS updates and occasional `EBUSY` (`-16`) / 0% shallow sleeps; confirm no `refusing to freeze` after the `rclone` sleep hook.
  - Verify milestone 135: long game session from Tera on AC with zero `mmc0` errors; on a dropout run `sd-release --release`.
- **VRR root cause (unproven):**
  - T21: fresh boot with `Automatic` on `eDP-1` before sleep (check RCG, sleeps, game).
  - T22: `drm.debug=0x2` + KWin CSV.
  - **Constraint:** Never toggle VRR after sleep.
- **Impermanence Stage-B burn-in:**
  - Stage-A (`@pre_impermanence`, `@home_pre_stage_a`) created `2026-12-20 22:17 +0700`; Stage-B (`@home_pre_impermanence`, Gen 513, `8507472`) went live **`2026-12-21`** (`12:11` subvol creation / `12:32` Gen 513 switch).
  - Prune Btrfs safety snapshots (`@pre_impermanence`, `@home_pre_stage_a`, `@home_pre_impermanence`) after 7–14 days of Stage-B burn-in: **`2026-12-28` – `2027-01-04`**.
- **Temporary `nixpkgs` 27.05 upstream workarounds (drop once fixed upstream):**
  - `pkgs/default.nix` (`gnustep-base` overlay, pulled by `bottles` -> `patool` -> `unar`): two upstream `gnustep/libs-base` Clang 22/23 patches (`bace6f54` `#589`, `4a61eee4` `#809`) for `gnustep-base` `1.29.0` under `clang-23.1.7`. **Drop when:** `nixpkgs` updates `gnustep-base` past `1.29.0` or carries both patches.
  - `modules/core/default.nix` (`python3 // { doc = ... }`): `postUnpack` into `Doc/` + `dontInstall = true` + `sphinxRoot = "."` because `cpython/default.nix` runs Sphinx 9.2 from tarball root, breaking `Doc/conf.py`'s relative `tools/static/search_scorer.js`. **Drop when:** `nixpkgs` fixes `python314.doc` `sphinxRoot`/cwd.
  - `pkgs/default.nix` (`mcp-nixos` scoped `fastmcp` override): `substituteInPlace` adds `"issuer": None` to `tests/server/auth/test_oauth_proxy_storage.py` snapshot (`mcp_1` added optional `issuer` to `OAuthClientInformationFull`, breaking `fastmcp` `3.4.7`). **Drop when:** `fastmcp` updates past `3.4.7` (fails loudly via `--replace-fail`).
