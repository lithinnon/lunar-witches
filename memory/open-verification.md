# Open Verification & Cleanup (`lunar-qualia`)

- **Updated:** 2026-12-30
- **Scope:** project
- **Tags:** s2idle, sleep, suspend, EBUSY, mmc0, vrr, edp, nixpkgs, workarounds, fastmcp, theming, ui, qt6ct, gtk, lxqt

Standing multi-week verification and burn-in cleanup items (graduated out of ephemeral session handoffs):

- **s2idle / sleep & SD card (`mmc0`):**
  - Watch `s2idle` fix (`~/s2idle-test/{run,watch}.sh` via root `systemd-run`).
  - Check `cached subsystem IDs` after BIOS updates and occasional `EBUSY` (`-16`) / 0% shallow sleeps; confirm no `refusing to freeze` after the `rclone` sleep hook.
  - Verify milestone 135: long game session from Tera on AC with zero `mmc0` errors; on a dropout run `sd-release --release`.
- **VRR root cause (unproven):**
  - T21: fresh boot with `Automatic` on `eDP-1` before sleep (check RCG, sleeps, game).
  - T22: `drm.debug=0x2` + KWin CSV.
  - **Constraint:** Never toggle VRR after sleep.
- **Temporary `nixpkgs` 27.05 upstream workarounds (drop once fixed upstream):**
  - `pkgs/default.nix` (`mcp-nixos` scoped `fastmcp` override): `substituteInPlace` adds `"issuer": None` to `tests/server/auth/test_oauth_proxy_storage.py` snapshot (`mcp_1` added optional `issuer` to `OAuthClientInformationFull`, breaking `fastmcp` `3.4.7`). **Drop when:** `fastmcp` updates past `3.4.7` (fails loudly via `--replace-fail`).
- **Theme & UI design consistency (deferred polish):**
  - Harmonize styling across mixed toolkits under Niri: GTK3/GTK4 (`adw-gtk3-dark` / libadwaita), Qt6 (`qt6ct` `Fusion` + `lunar-dark.conf` in `modules/users/nnon/niri/theming.nix`, including `xdg-desktop-portal-lxqt` / `Fm::FileDialog`, `nomacs`, `KeePassXC`), and native Rust/Waybar/SwayNC overlays (`palette.nix`), so file pickers and desktop apps share consistent surface tones, borders, spacing, and typography.
