# Historical Session Ledger Archive (November 2026)

> **Context:** This archive captures completed technical milestones, packaging efforts, and hardware proofs graduated from [`HANDOFF.md`](../../HANDOFF.md).

---

## 1. Session Lineage

95. **Gamedev Suite, Privacy Isolation & Spirit World Integration (`eb77839`):**
    - Added `godot_4` and `gdtoolkit_4`; isolated `retrospects` into dedicated branch and worktree.
    - Integrated companion submodule `spirit-world` (`lithinnon/spirit-world`); purged secrets.
    - Socket-activated Open WebUI on port 11111 with 10m idle auto-stop; added dual-closure pre-commit.
96. **Package Hash Upstream Audit & Submodule Sync (`17113da`):**
    - Audited fixed hashes across all in-tree packages (`rocm-therock`, `xrt-amdxdna`, `hrx-runtime`, `hrx-loom`, `radeon-developer-tool-suite`, `digital-egro`); verified all up-to-date.
    - Bump spirit world.
    - Verified dual-closure full-graph system convergence (`lunar-qualia` and `lunar-qualia-standalone`).
97. **S2idle Resume Hang Workaround with IPS On (`e53f928`, ADR 0018):**
    - Traced the wake freeze to `rtsx_pci` via `pm_trace`; hook kept the driver out of the first real S0i3 of each boot.
    - Removed `disableDcIps` (`0x800` never reached S0i3); flashed BIOS 308. T17 and T18 (lid): 3/3 each with 10-33s S0i3.
    - Post-sleep stutter gone with VRR Never on `eDP-1`, persisted in `~/.config/kwinoutputconfig.json`, not in repo.
98. **S2idle Root Cause Fixed Without Workaround (`347e27c`, ADR 0018):**
    - Firmware loses the SD reader's subsystem IDs in S0i3; `pciehp` removes it as replaced and blocks syncing the mounted card.
    - Added `pkgs/rtsx-subsystem-ids` to cache the post-S0i3 IDs at boot; removed the hook. Confirmed by T19 (card unmounted) and T20.
    - T20 (Tera mounted, no hook): 3/3 with 27-29s S0i3, no `pciehp` events, no remount.
99. **Add yt-dlp to Desktop Applications Suite (`1198798`):**
    - Declared `yt-dlp` in `modules/suites/desktop/apps.nix` (`suite-desktop-apps`).
    - Verified dual-closure full-graph convergence (`lunar-qualia` and `lunar-qualia-standalone`).
100. **Add Kafae Suite, Update Flake Inputs & Fix Derivations (`fb6d736`):**
    - Declared `suite-education-kafae` for CEDT Grader CLI (`kafae`).
    - Bumped flake inputs; patched upstream `opencode-node_modules` hash mismatch.
    - Resolved headless font test failures in `digital` and `digital-egro` by skipping tests.
101. **Add Hermes Agent Suite with TokenMe & Lunar-Witch Skin (`0527abb`):**
    - Declared `suite-ai-hermes` with custom `tokenme` provider (`https://api.tokenme.limited/api/v1/`).
    - Wired `TOKENME_API_KEY` and Desktop `sessionTokenFile` via `spirit-world` SOPS secrets.
    - Enabled user linger (`nnon`), installed `lunar-witch` skin, and switched to Gen 234.
102. **Integrate Matt Pocock Skills & Decommission OpenCode (`db548d0`):**
    - Packaged flattened `mattpocock-skills` derivation and wired shared module across AI suites.
    - Wrapped Antigravity packages with basic password-store and `SSH_TTY=/dev/null` keyring bypass.
    - Decommissioned `suite-ai-opencode` and removed OpenCode shell aliases; bumped spirit world.
103. **Flake Inputs Optimization, Brave Migration & AAGL Caching (`8d4712b`):**
    - Updated inputs, migrated Brave to Buckley310 flake, deduplicated home-manager and flake-parts trees.
    - Set up system-wide ezkea Cachix substituter and keys; dropped aagl rust-overlay follow to achieve 100% cache hits.
    - Added anime-game-launcher alongside honkers-launcher in suite-gaming; switched to Generation 238.
104. **Pi Suite Migration, DeepSeek Harness & Rust Hook Fixes (`e017582`):**
    - Replaced Hermes suite with `suite-ai-pi` and `suite-ai-deepseek-harness`; wired mattpocock skills.
    - Patched nixpkgs cargo-setup-hook missing buildInputs for codex, primp, and chromadb.
    - Authorized automatic switch in `AGENTS.md`; bumped spirit world; switched to Generation 254.
105. **YubiKey PAM U2F Sudo Integration (`3a957ad`):**
    - Configured `security.pam.u2f` with `sufficient` control and `cue = true` in `hw-peripheral-yubikey`.
    - Scoped PAM U2F specifically to `security.pam.services.sudo` to avoid interfering with SDDM/KWallet.
    - Switched system to Generation 258; installed `pam_u2f` package providing `pamu2fcfg`.
106. **SSH Git Signing, Retired GPG & Polkit U2F (`aefeaac`):**
    - Migrated Git signing from GPG to native SSH via `id_ed25519_sk.pub` and configured `allowed_signers`.
    - Prioritized hardware key in SSH client settings; retired obsolete GPG options and disabled `gpg-agent`.
    - Configured system `/etc/u2f_keys` and character device access in `polkit-agent-helper@`; switched to Gen 264.
107. **Antigravity Non-FHS Migration & nh Workflow Adoption (`b3b9921`):**
    - Switched `google-antigravity` and `google-antigravity-ide` to non-FHS variants (`autoPatchelfHook`).
    - Removed `bwrap` container and `NoNewPrivs` terminal restrictions from `AGENTS.md` and quirks doc.
    - Switched system to Generation 265 via `nh os switch`; cleaned store (7.6 GiB freed) via `nh clean all`.
108. **Phase 1 Declarative Suites, Host Configs & Relog Fixes (`c8c5476`):**
    - Declarative `asusd`, `th_TH.UTF-8`, `mutableUsers` password guards, `nix-flatpak`, `brave` policies, `hytale-launcher`, `acg-config-sync`, `equibop` autostart, and `protonplus` timer.
    - Hardened `pi` (`PI_OFFLINE=1` + offline `pi-extensions`), `claude-code` HM config, RO `sillytavern` extensions, and `plasma-kwin_wayland` / `app-.service` relog drop-ins.
    - Bumped spirit world; Generation 266 live and `c8c5476` built cleanly via `nh os build`.
109. **Chula Flake Native SOPS Integration (`f789732`):**
    - Replaced manual template generation with native upstream `chula.wifi.sops.enable = true`.
    - Remapped `chula-wifi/{identity,password}` secret keys to preserve existing encrypted credentials.
    - Bumped spirit world; switched system to Generation 268 via `nh os switch`.
110. **ASUS Power State Coordinator & SD Card Runtime PM Fix (`b804b66`):**
    - Refactored `sync-power-state` into `pkgs/asus-power-sync` and wired native systemd/udev trigger in `hw-oem-asus-laptop`.
    - Added dynamic Realtek RTS525A PCIe runtime PM coordination (`on` on AC, `auto` on battery) to stop `-110` resume timeouts.
    - Purged PowerDevil `RunScript` ProfileLoadCommand hooks and dropped world-writable `0666` sysfs tmpfiles; Generation 272 live.
111. **KeePassXC Secret Service Integration for Antigravity & VS Code (`5fa813a`):**
    - Routed `google-antigravity`, `google-antigravity-ide`, and VS Code (`argvSettings`) to `--password-store=gnome-libsecret`.
    - Purged non-functional KWallet PAM services on KDE Plasma in favor of native KeePassXC `FdoSecrets` D-Bus integration.
    - Enabled `direnv` in Home Manager; switched to Generation 273 via `nh os switch`.
112. **Bespoke Conduct Privilege Orchestration & Zero-Wakeup Touch Daemon (`a22fb2c`):**
    - Authored ADR 0019; engineered zero-wakeup Touch Coordinator in `conduct watch` (<1MB RSS, 0.00 Hz idle).
    - Added CTAPHID keepalive debouncing and HID report descriptor filtering to eliminate notification flapping.
    - Wired canonical system askpass paths natively into NixOS `programs.ssh` and `SUDO_ASKPASS`.
    - Bump spirit world; switched system to Generation 277 via `nh os switch`.
113. **Lunar Witches Direnv & Shell Hook Integration (`eb6a5f0`):**
    - Added `.envrc` (`use flake`), ignored `.direnv/`, and added `mkhl.direnv` to `.vscode/extensions.json`.
    - Verified `nix-direnv` devShell caching, binary availability (`nixd`, `treefmt`), and auto-hooking (`core.hooksPath`).
114. **Declarative Equibop arRPC Data Wrapper & Game Fixes (`37e078b`):**
    - Engineered `pkgs/equibop` data wrapper to export `ARRPC_DATA_DIR` defaulting to `${XDG_CONFIG_HOME}/equibop`.
    - Declared `xdg.configFile."equibop/detectable_fixes.json"` in `suite-desktop-apps` for Stella Sora Discord RPC.
    - Switched system to Generation 283 (`ffwxpij`) via `nh os switch`.
115. **YubiKey PAM U2F Quiet Logging & Switch (`022df5d`):**
    - Removed `debug` setting from `security.pam.u2f` in `hw-peripheral-yubikey`.
    - Eliminated low-level libfido2 USB/CBOR stderr trace dumps across `sudo` and `polkit-1`.
    - Switched system to Generation 284 (`zg9jyw`) via `nh os switch`.
116. **Conduct Touch Coordinator Lifecycle & Keepalive Fix (`ba98d4b`):**
    - Added `ActiveNotification::disarm` to stop in-place notification updates from sending `CloseNotification` on drop.
    - Filtered `CTAPHID_KEEPALIVE` packets in `watch_hidraw_device` to prevent premature 250ms holdoff dismissals.
    - Bumped `conduct` flake input; verified solid notification persistence across `nh os switch`; Gen 285 live.
117. **Declarative Hipfire Migration & Per-Model Control (`26aff77`, `9afac04`):**
    - Migrated local AI suite from `triellama` to native `hipfire` on Strix Halo Radeon 8060S (`gfx1151`).
    - Configured MeroMero 32k context with concurrent EmbeddingGemma 2 support and Qwen 3.8-27B 128k Q8 KV with DFlash speculation.
    - Declared Home Manager `~/.hipfire/models.toml` for per-model sampling overrides and reasoning gates (`reasoning.mode = "off"` on MeroMero; `medium` effort + `8192` cap on Qwen); expressed swap ceiling as self-documenting byte math; Gen 297 live.
118. **Bootvine Systemd Boot & Shutdown Visualizer Integration (`35450eb`):**
    - Integrated `bootvine` flake input with nixpkgs follow and `wvhulle.cachix.org` binary cache substituter.
    - Declared `services.bootvine.enable = lib.mkDefault true;` and `boot.consoleLogLevel = lib.mkDefault 3;` in `modules/roles/boot-systemd.nix`.
    - Built and enabled systemd initrd and stage 2 units (`bootvine.service`, `bootvine-shutdown.service`); switched to Generation 298 (`4giij2i`).
119. **Unified Local Inference Model Catalog & Compilers (`95c4032`):**
    - Refactored `suite-ai-local` to define serving topology, sampling profiles, and reasoning contracts in a unified `suites.ai.local.models` submodule.
    - Implemented compilers generating `llama-swap.yml` (with dynamic group partitioning and metadata) and `models.toml` (sampling/reasoning overrides).
    - Switched system to Generation 299 (`w36b4x1`); verified live `/v1/models` endpoint output.
120. **Native ROCm 10.1 Hipfire Integration & VMM KV Enforcement (`dc28d91`):**
    - Solved TheRock `libstdc++.so.6` resolution via `$ORIGIN/rocm_sysdeps/lib` symlink without `patchelf` ELF corruption.
    - Wrapped Hipfire with `rocm-therock-gfx1151`, purging legacy ROCm 7.2.4 dependencies and enabling native HIP 7.16 runtime and hipcc JIT.
    - Enforced `kvBackend = "vmm"` by default for generative models (failing closed on invalid states); Gen 300 live.
121. **Declarative Native Tailscale Integration (`feat/declarative-phase1`):**
    - Created Tier 4 feature module `modules/features/tailscale.nix` with upstream `services.tailscale` options and `pkgs.tailscale`.
    - Enforced firewall reverse path filtering (`checkReversePath = "loose"`), trusted `tailscale0`, and unmanaged NetworkManager isolation.
    - Integrated into `hosts/lunar-qualia/default.nix`; switched system to Generation 302 (`agprpk8`); verified `tailscaled.service` running.
122. **Add Poppler Utils (pdftotext) to Desktop Apps Suite (`7d254dd`):**
    - Declared `poppler-utils` in `modules/suites/desktop/apps.nix` (`suite-desktop-apps`).
    - Verified dual-closure full-graph convergence (`lunar-qualia` and `lunar-qualia-standalone`).
    - Switched system to Generation 303 (`yiw56a1`); verified `/run/current-system/sw/bin/pdftotext` availability.
123. **Add jq and yq-go to Development Suite (`71af4b6`):**
    - Declared `jq` and `yq-go` in `modules/suites/development/default.nix` (`suite-development`).
    - Verified dual-closure full-graph convergence (`lunar-qualia` and `lunar-qualia-standalone`).
    - Switched system to Generation 304 (`3v8ggfn`); verified `/run/current-system/sw/bin/jq` and `/run/current-system/sw/bin/yq`.



124. **Declarative Thai Font Fallbacks & Legacy Font Suppression (`f389aa4`):**
    - Added `Noto Sans Thai` (sans-serif & monospace) and `Noto Serif Thai` (serif) to `defaultFonts` in `suite-desktop-fonts`.
    - Added fontconfig `localConf` mapping `Noto Sans Thai UI` -> `Noto Sans Thai` and rejecting `*FreeSerif*` / `*unifont*` from hijacking generic fallbacks.
    - Switched system to Generation 305 (`0g3rk0r`); verified `NotoSansThai.ttf` matches across all Thai generic queries (`:charset=e01`, `:lang=th`, `gg sans`, `system-ui`).
125. **Fix ChulaWiFi Boot-Time GKeyFile Password Escaping (`fdb1fbf`):**
    - Identified systemd `EnvironmentFile=` stripping backslashes from credentials before `envsubst` runs.
    - Injected uncorrupted raw secret directly from RAM (`/run/secrets/chula-wifi/password`) with proper GKeyFile escaping (`\` -> `\\`).
    - Switched to Gen 308; verified both `chula-wifi` and `chula-eduroam` keyfiles match working NM form and connect on reload.
126. **Add piotrpalarz.vscode-gitignore-generator to VS Code Extensions (`cd3c69a`):**
    - Declared `pkgs.vscode-marketplace.piotrpalarz.vscode-gitignore-generator` in `modules/users/nnon/development.nix`.
    - Verified dual-closure full-graph convergence (`lunar-qualia` and `lunar-qualia-standalone`).
    - Switched system to Generation 309; verified symlink in `~/.vscode/extensions`.
127. **Flake Update to nixpkgs `1a08097` — Upstream Brave & Polkit U2F Convergence (`e82448c`):**
    - Dropped `brave-browser` input (clashed with new upstream `programs.brave`); migrated `policy` -> `policies`, removed duplicate `brave` package.
    - Removed `polkit-agent-helper@` sandbox override in `yubikey.nix`; upstream polkit now unsandboxes hidraw when `polkit-1.u2f` is enabled.
    - Removed `codex` (package, overlay override, `CODEX_HOME`); switched to Generation 312; nh 4.5.0; both closures evaluate.
128. **Install and Configure tlrc (tldr) in Development Suite & Home Manager (`fc9f32b`):**
    - Declared `tlrc` in `modules/suites/development/default.nix` (`suite-development`).
    - Configured declarative `~/.config/tlrc/config.toml` via `xdg.configFile` in `modules/users/nnon/shell.nix`.
    - Switched system to Generation 313; initialized cache (7,639 pages) and verified `tldr` execution.
129. **TheRock 10.2.0 (HIP 7.17) + Flake Update to nixpkgs `0490633` (`259351e`, `e82448c`):**
    - Bumped `rocm-therock` default to 10.2.0 (pkg, `suites.ai.rocm`, `shells/amd/*`); refreshed all 14 tarball hashes.
    - Shell wheels: torch 2.15.0 + triton 3.9.0 (`+rocm10.2.0`; 2.12/3.8 unpublished for 10.2). `init-venv` untested.
    - Gen 315: gfx1151 hipcc kernel ran, hipfire (HEAD, past v0.4.7) wrapped; Gen 316: inputs updated, kernel 7.3.5.
130. **Declarative Google Drive FUSE Mount via rclone (`a3f2c12`):**
    - Enabled home-manager `programs.rclone` in `modules/users/nnon/desktop.nix`; remote, mount point, and OAuth secrets live in spirit-world (bump spirit world).
    - User `rclone-mount:` service with `vfs-cache-mode=full`, `poll-interval=0` (no idle wakeups per ADR 0019; remote edits surface after 1h `dir-cache-time`).
    - Gen 318: FUSE mount lists Drive root; Gen 319 (`f04c2c4`): declarative `~/GoogleDrive/update.sh` remounts on demand.
131. **Fix rclone FUSE Aborting s2idle (`912d194`):**
    - Cause: `kded6` blocked (D state) in a FUSE lookup on the Drive mount as Wi-Fi dropped; frozen rclone never replied → `Freezing user space processes failed after 20s`, suspend retry loop.
    - Added `rclone-mounts-sleep.service` (`modules/users/nnon/default.nix`): `sleep.target` oneshot stops `rclone-mount:` user units, `StopWhenUnneeded` restarts them on resume; unit list derived from HM config.
    - Gen 321: stop/start path verified manually; real lid-close suspend not yet confirmed.
132. **Bump Spirit World & System Convergence (`89fdf5a`):**
    - bump spirit world
    - Cleaned up stale `.backup` collision in `~/.config/systemd/user/protonplus.*`; switched via `nh os switch` to Gen 323 live.
133. **Flake Inputs Update & Bootvine/PDFcraft Bump (`7599709`):**
    - Updated inputs: `antigravity-nix`, `bootvine` (`v0.1.5`), `chaotic`, `claude-desktop`, `nix-craftapps` (pdfcraft `0.22.0`), `nix-vscode-extensions`, `sops-nix`.
    - Switched system via `nh os switch` to Generation 325 live (`q73zpfp`); verified dual-closure convergence.
134. **Bump Spirit World & System Convergence (`cb46463`):**
    - bump spirit world
    - Switched system via `nh os switch` to Generation 327 live (`vhrn19v`); verified dual-closure convergence.
135. **Keep SD Card Powered on AC (`0c4ab38`, `2906f51`):**
    - Cause: card `mmc0:5048` idle power-off re-inits on each wake; `-110`/`-84` under game I/O dropped it and stalled suspend `Filesystems sync`.
    - `asus-power-sync` pins card `on` on AC, orders after `powertop`, reruns on `mmc` add; ProtonPlus units `force = true`. Gen 328 live.
136. **`sd-release`: Recover Dropped SD Card Without Reboot (`c09b6f3`):**
    - Finds holders of a detached SD filesystem (cwd, files, mmaps, mount namespaces) by block major 179; `--release` closes them, `fsck -p`, restarts automount.
    - New `hw-storage-sd-card` trait; all four holder types verified on a loop-device simulation. Gen 329 live.
