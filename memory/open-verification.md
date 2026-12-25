# Open Verification & Cleanup (`lunar-qualia`)

- **Updated:** 2026-12-25
- **Scope:** project
- **Tags:** s2idle, sleep, suspend, EBUSY, mmc0, vrr, edp, btrfs, impermanence, snapshots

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
