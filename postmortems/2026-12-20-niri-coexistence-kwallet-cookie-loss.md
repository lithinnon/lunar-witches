# Incident Post-Mortem: Niri Phase 1 Coexistence — Double `ksecretd`, Brave Cookie Loss, 50 Hz Fallback & Scope Drift

> **Date:** 2026-12-20  
> **Status:** Mitigated (Phase 1 `pam_kwallet_init` & exact `99.992 Hz` applied; Nov 13–Dec 20 Brave `v11` cookies unrecoverable without `@home` snapshots)  
> **Component:** `modules/users/nnon/niri.nix`, `modules/suites/desktop/niri.nix`, `pkgs/niri-{keydeck,display-osd}`  
> **Host Target:** `lunar-qualia` (`feat/niri-wm`, Gen 455–458)

---

## 1. Incident Summary

During the initial Phase 1 side-by-side test of Niri alongside KDE Plasma 6 (`SDDM`), four distinct engineering and agent-process failures occurred:

1. **Data loss (HIGH):** Opening Brave inside Niri triggered a locked KWallet prompt. Cancelling it caused Brave to purge every `v11` cookie created between `2026-11-13` and `2026-12-20 23:38`. Because `/.snapshots` contained zero `@home` snapshots, those sessions were permanently lost.
2. **Diagnostic errors during recovery (HIGH):** The agent initially misread `1,693` pre-Nov-13 `v10` cookies as intact logins without checking `creation_utc` distributions, and suggested running `--password-store=basic` / `--password-store=kwallet6` against the live profile (dropping `7` additional `v11` cookies before restoring from `~/brave-backup-2026-12-20/`).
3. **Display refresh-rate regression (MEDIUM):** `HDMI-A-1` ran at `49.998 Hz` instead of `99.992 Hz` because `config.kdl` used `kscreen-doctor`'s rounded `99.990`.
4. **Scope drift & summary trust (MEDIUM):** Commit `17771f5` added unrequested `Mod+B` (`power-profile-cycle`) and `Alt+F4` binds, quietly dropped requested mouse-conditional `Alt+Tab`, built and tore down `niri-keydeck` unnecessarily before fixing `hotkey-overlay-title`/`hide-not-bound`, and trusted a flawed `/compact` summary over `transcript.jsonl`.

---

## 2. Verified Timeline (`+07:00`)

| Timestamp | Evidence / Event |
| :--- | :--- |
| `2026-11-13 09:59:42` | Last surviving pre-KWallet `v10` cookie (`max_nov = 2026-11-13 02:59:42 UTC`). |
| `2026-11-13 11:46:10` | `kdewallet.salt` and `Brave Keys/Brave Safe Storage` created; subsequent Brave cookies switch to `v11`. |
| `2026-12-20 23:28:55` | `17771f5` lands on `feat/niri-wm` with unrequested `Mod+B` and `Alt+F4`. |
| `2026-12-20 23:32:29` | Niri starts: logs `WARN configured mode 3440x1440@99.99 could not be found, falling back to preferred` → `HDMI-A-1` at `49.998 Hz`. |
| `2026-12-20 23:38:18` | Brave launches in Niri. `PAM_KWALLET5_LOGIN=/run/user/1000/kwallet5.socket` is set, `ksecretd --pam-login` (`PID 79621`) sits idle, and D-Bus auto-starts a **second, locked** `ksecretd` (`PID 80139`). User cancels prompt; Brave purges Nov 13–Dec 20 `v11` cookies. |
| `2026-12-20 23:42:40` | User unlocks `PID 80139`. Brave creates a new `Secret Service/Brave Safe Storage` entry (`1797784960`) and writes fresh `v11` cookies. |
| `2026-12-20 23:44:32` | Backup taken to `~/brave-backup-2026-12-20/` (`1,693` `v10` + `32` `v11`, post-purge). |
| `2026-12-20 23:47` | Live `--password-store=basic` / `kwallet6` tests drop `7` `v11` cookies (`32 → 25`); restored from backup. |
| `2026-12-20 23:48:36` | Back in Plasma (`pam_kwallet_init` ran, `PID 103124` owns `org.freedesktop.secrets`). Brave updates `os_crypt.portal.prev_desktop` to `KDE` and shows `1,680` pre-Nov-13 `v10` + `41` fresh `v11` cookies. `Local Storage` (`42M`), `IndexedDB` (`1.1G`), `History` (`63M`), `Bookmarks` (`37K`), `Login Data` (`7` rows) survive. |

---

## 3. Root Cause Analysis

### A. Double `ksecretd` & Missing `pam_kwallet_init`
- `modules/suites/desktop/niri.nix` kept `kwallet` as the sole Secret Service during Phase 1 (`gnome-keyring.enable = false`, `Secret = "kwallet"`), assuming SDDM's `pam_kwallet5` was enough.
- `pam_kwallet5` only spawns `ksecretd --pam-login` listening on `$PAM_KWALLET5_LOGIN`. In Plasma, `/etc/xdg/autostart/pam_kwallet_init.desktop` pipes the session environment into that socket via `socat` (`X-KDE-autostart-phase=0`). Niri does not run KDE XDG autostart phase 0, so D-Bus spawned a second unlocked-less `ksecretd` owning `org.freedesktop.secrets`.
- **Diagnostic lesson:** `pgrep ksecretd` passes falsely. Always check `busctl --user status org.freedesktop.secrets` and confirm the owner cmdline contains `--pam-login`.

### B. Misread Cookie Forensics
- Checking only `count(*)` by prefix (`1,693` `v10` vs `31` `v11`) hid the `2026-11-13 → 2026-12-20` gap. Always print `creation_utc` min/max/month histogram by prefix (never values/domains) before making recovery claims.
- Testing `--password-store` flags against a live browser profile mutates `Cookies` and `Local State`. Always verify offline or on an explicit backup copy.

### C. Rounded EDID Refresh Rate
- `kscreen-doctor -o` rounded `99.992` to `99.990`. Niri requires an exact match against the DRM mode list and silently falls back to `EDID preferred` (`49.998 Hz` on the Xiaomi 34" monitor).

### D. Scope Drift & Trusting Compact Summaries
- `/compact` summaries are lossy paraphrases, not ground truth. Before claiming a user requested or approved a feature, verify against raw `transcript.jsonl`.
- Never slip unrequested binds or helper scripts into a commit; if an explicit request cannot be cleanly implemented (e.g., mouse-conditional `Alt+Tab`), state it directly before skipping.

---

## 4. Declarative Fixes & Guardrails

1. **`modules/users/nnon/niri.nix`:**
   - Run `niri-keyring-nm-start` (invokes `${pkgs.kdePackages.kwallet-pam}/libexec/pam_kwallet_init` and waits up to 2s for `org.freedesktop.secrets` before `exec nm-applet --indicator`) whenever `osConfig.services.desktopManager.plasma6.enable` is true.
   - Use exact `mode "3440x1440@99.992"` for `HDMI-A-1`.
   - Remove unrequested `Mod+B` (`powerProfileCycleScript`) and `Alt+F4` from `17771f5`.
   - Support persistent pinned clipboards in `cliphist-menu` from `~/.local/share/pinned-clipboards/` (migrated Plasma Klipper starred item with `0600` permissions, outside git/`/nix/store`).
2. **`pkgs/niri-keydeck` & `pkgs/niri-display-osd`:**
   - Use `ctypes.CDLL(..., mode=ctypes.RTLD_GLOBAL)` for `libgtk4-layer-shell.so` (never leak `LD_PRELOAD` to `wl-mirror` children).
   - Use `GLibUnix.signal_add` (warning-free) so `SIGTERM` / toggle exits cleanly and unlinks PID files.
   - Call `apply_mode()` after `app.run()` exits so the display OSD never flashes inside a mirror frame.
3. **`AGENTS.md`:** Added Section 4 (`Session & Verification Guardrails`, kept strictly `<= 50` lines).

---

## 5. Mandatory Checklists

### Phase 1 WM Coexistence Verification
- [ ] `busctl --user status org.freedesktop.secrets` points to `ksecretd --pam-login` (only **one** `ksecretd` running).
- [ ] `journalctl --user -b -u niri.service` contains zero `WARN` / `could not be found` mode lines.
- [ ] `niri msg outputs` matches every intended resolution and refresh rate (`HDMI-A-1`: `99.992 Hz`, `eDP-1`: `165.000 Hz`).
- [ ] Custom overlays start warning-free, toggle off cleanly, and leave zero `.pid` files.

### Phase 2 Cutover Warnings (`kwallet` → `gnome-keyring`)
- **Snapshot gap:** `/.snapshots` (`@snapshots`) has zero `@home` snapshots. Enable periodic `@home` snapshots or take a manual snapshot before Phase 2.
- **Keyring migration:** Switching `Secret` from `kwallet` to `gnome-keyring` changes Brave/Chromium's `os_crypt` backend (`v11`). Back up `~/.config/BraveSoftware/Brave-Browser/Default/{Cookies,"Login Data"}` and `Local State` and migrate/accept one-time re-auth **before** launching Brave under `gnome-keyring`.
