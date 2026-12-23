# Session Ledger — 2026-12

> Graduated milestones from `HANDOFF.md` (sliding window of last 3 kept active).

---

143. **Bump Spirit World (`d408c31`):**
    - bump spirit world. Gen 355 live.
144. **Add Monaspace Nerd Font (`6c86e95`):**
    - Added `nerd-fonts.monaspace` (`MonaspiceAr`, `MonaspiceXe`, `MonaspiceNe`, `MonaspiceRn`, `MonaspiceKr`) to `modules/suites/desktop/fonts.nix`. Gen 358 live.
145. **Declarative Konsole Profiles (`f9e6856`):**
    - Configured `programs.konsole` in `modules/users/nnon/plasma.nix` with `Terminal` (`MonaspiceXe Nerd Font`, default) and `Prose` (`MonaspiceAr Nerd Font`). Gen 359 live.
146. **Antigravity Usage Monitor, Flake Update, & Bump Spirit World (`9c594bb`, `1b66c04`, `cef6c12`):**
    - Packaged `antigravity-usage-monitor` (`1.5.8`) and enabled in `antigravity.nix`; updated `flake.lock` (kernel `7.3.7`); bump spirit world. Gen 364 live.
147. **Declarative ComfyUI on TheRock ROCm (`d4f751c`, `e543ec5`):**
    - Added `suite-ai-comfyui` (`v0.47.0`, `pytorchProject`, `comfy-kitchen` HIP+Triton, ~18 GiB UMA flags, user socket proxy on `:8188`, Service Deck entry, `~/ComfyUI` symlink) and updated `flake.lock`. Gen 369 live.
148. **Generalized AI Skills Pool & VS Code `argv.json` Fix (`1ae0b4a`):**
    - Added `loom-fun/loom-skills` input; generalized skill pools via `pkgs/skill-pool` and `suite-ai-skills` (`services.ai-skills.pools`) for `mattpocock-skills` (27) and `loom-skills` (11) across Antigravity, Claude Code, and Pi; set `home.file.".vscode/argv.json".force = true`. Gen 371 live.
149. **Bump Spirit World (`01f6cdc`):**
    - bump spirit world. Gen 377 live.
150. **AMD Loom (`hrx-loom`) CLI Suite (`2acb69d`):**
    - Added `lithinnon/loom-nixos` input (`follows = "nixpkgs"`) and `suite-ai-loom` (`services.loom.enable = true`, `enableXdnaUdev = true`, `serve.enable = false`) for CLI binaries without `loom-serve` service. Gen 380 live.
151. **Switch Antigravity Flake & Package/Skill Bumps (`8c36ccd`, `c0428a9`, `2acb69d`):**
    - Replaced `jacopone/antigravity-nix` with `Hy4ri/antigravity-flake` (`antigravity` `2.38.0`, `antigravity-ide` `2.10.0`, `antigravity-cli` `1.5.25`); bumped `antigravity-usage-monitor`/`tandem`/`comfyui` lock; added `local-skills` (`gsq-rco`). Gen 382 live.
152. **Switch `suite-ai-local` to AMD Loom (`coding/inkling-2-mini`) & Remove `hipfire` (`2acb69d`):**
    - Removed `hipfire` completely from `flake.nix`, `flake.lock`, and `modules/suites/ai/local.nix`; rewrote `suite-ai-local` for pure AMD Loom + `llama-swap` (`mkLoomCmd`, `/readyz`, `X-Restart-Triggers`) serving `coding/inkling-2-mini` (`Inkling-2-Mini`, `chat-16gb`, `20500000000` bytes), verified live on `:8080`. Gen 383 live.
153. **Add `creative/artemis-31b-v1.2` Loom Model & XDG-Relative Paths (`5c70d43`):**
    - Added `creative/artemis-31b-v1.2` (`TheDrummer/Artemis-31B-v1.2-GSQ-RCO`, `chat`, `filters.stripParams = "reasoning, reasoning_effort"`) alongside `coding/inkling-2-mini` in exclusive `generative` group (`swap: true`, `exclusive: true`); resolved `modelPath` via `$XDG_DATA_HOME/loom/models` (no hardcoded `/home/nnon`). Gen 384 live.
154. **Configure Local Loom Provider (`coding/inkling-2-mini`) in Pi (`b3a8810`):**
    - Added `providers.local` (`http://127.0.0.1:8080/v1`, `coding/inkling-2-mini`, 131K ctx / 32K maxTokens, full 7-level `thinkingLevelMap`) to `modules/suites/ai/pi.nix`; verified live with `pi --provider local --model coding/inkling-2-mini`. Gen 386 live.
155. **Setup Google AI Studio Key via SOPS as env Vars (`3af214f`, `e13de54`):**
    - Added encrypted `gemini_api_key` in spirit-world (bump spirit world; public commit `3af214f`/`e13de54`); fish/bash load `GEMINI_API_KEY` (and `GOOGLE_API_KEY` mirror) from `/run/secrets/gemini_api_key`. Verified live in fish and interactive bash (Gen 388).
156. **Bump Package Pins: Usage Monitor 1.6.1, Atom 1.2.4, Tandem 0.10.0 (`flake.lock`):**
    - `nix flake update` (uplifts: antigravity 2.38→2.39, linux 7.3.7→7.3.8, rtsx-subsystem-ids, claude-code ext); then three in-tree pins — usage-monitor 1.5.9→1.6.1, atom 1.2.3-unstable→1.2.4, tandem 0.9.2→0.10.0. Full `nh os build` green: PATHS 3430 unchanged, 44.7→44.6 GiB (-121 MiB).
157. **Fix `rtw89_8852ce` Wi-Fi LPS Firmware Crash & `rclone-mounts-sleep` Wake Race (`705a734`):**
    - Added `modules/hardware/network/realtek-rtw89.nix` (`disable_ps_mode=y`, `wifi.powersave = lib.mkForce false`) while keeping PCIe ASPM L1/L1ss + CLKPM enabled (`1`); resolved 60% gateway packet loss & 110k+ `firmware failed to ack for leaving ps mode` errors (0% loss after module reload). Updated `rclone-mounts-sleep` `ExecStop` to wait on `nm-online -q -t 20` before restarting `rclone-mount:*`. Gen 402 live.
158. **Declarative `comfy-mcp`, ComfyUI/Anima/Loom Updates, `.gitignore` Python Caches (`a549d55`..`c2fc56b`):**
    - Replaced `uvx` with declarative `comfy-mcp` (`0.13.0`) + `comfy-cli` (`1.32.0`) inside `pkgs/comfyui` (`comfyui.nix` wrapper + `development.nix` MCP registries); added `__pycache__/` & `*.py[cod]` to `.gitignore`; split & signed 5 clean commits (ComfyUI+Anima+MCP, `.gitignore`, Loom Inkling-2-Mini 128k / G4-MeroMero-26B, `lunar-qualia` TTM `5494196` + `#suite-ai-claude`, `flake.lock`), leaving DSH ACP WIP unstaged. Gen 429 live.
159. **Phase 2 Impermanence Stage A — Ephemeral Root Rollback (`59aa114`):**
    - Fast-forwarded `master` to `fd3d137` and branched `feat/impermanence`; added `impermanence` input, `@persist` in `disko.nix`, pinned `uid = 1000`, and `modules/features/impermanence.nix` (Stage-1 `btrfs-rollback` `@blank`→`@` with 30d recursive `@old_roots` pruning, `emergencyAccess = true` + `recover-root` initrd helper, Stage-1 `/persist/var/lib/sops-nix/key.txt` + `/persist/etc/ssh/*`, and conditionally-gated daemon persistence + `random-seed` file mount).
    - Seeded `@persist` via Live USB `--reflink=always`; verified 2-reboot ephemerality test (`/etc/ephemeral-test` wiped), 0 failed units, SOPS/Tailscale/Wi-Fi/rclone/journal intact. Gen 454 live.
160. **Full KDE Plasma → Niri WM Cutover & Custom GTK4 Modal Suite (`46edb03`..`fd50302`):**
    - Replaced KDE Plasma 6 + SDDM with Niri `26.04`, `greetd` + `tuigreet` (`/var/cache/tuigreet` persisted), PAM-unlocked `gnome-keyring` (8/8 secrets migrated, daily CoW `browser-backup`), `qt6ct` + `adw-gtk3-dark` + `breeze-dark` + `nomacs` dark theming, `swaybg` + WebP `swaylock`, `HDMI-A-1` `99.992Hz` + on-demand VRR, edge-triggered DRM hotplug external-only watcher, and extracted `writeShellApplication` scripts (`modules/users/nnon/scripts/`).
    - Engineered unified GTK4 layer-shell overlays (`quick-menu` `Quick`⇄`Apps` Tab-switched `Gtk.Stack`, `cliphist-menu` with thumbnails & pin guard, `symbols-menu` with `3×2` recents/LaTeX/`Shift+Insert` paste, `niri-keydeck`, multi-monitor `niri-display-osd`, `niri-steam-hint`, `service-deck-menu`) with click-outside dismiss and full keyboard/mouse parity; updated `stream.nix` to Ghostty. Gen 497 live (-1.75 GiB net from Plasma drop, 0 failed units).
161. **Flake & Package Updates, Upstream `antigravity-flake` Hub, Override Purge (`b11516d`..`5453dac`):**
    - Updated `flake.lock` (`aagl`, `antigravity-flake`, `bootvine`, `chaotic`, `claude-desktop`, `home-manager`, `mattpocock-skills`, `nix-vscode-extensions`, `sops-nix`), bumped `antigravity-usage-monitor` (`1.6.4`→`1.6.5`) and `ComfyUI` (`0.47.0`→`0.49.0` + `pkgs/comfyui/uv.lock`).
    - Removed hardcoded `pkgs/antigravity-hub` (switched `suite-ai-antigravity` back to upstream `antigravity-flake`'s `antigravity-app` + `antigravity-app.desktop`) and purged all obsolete Python/MCP/posthog/primp/chromadb overlays from `pkgs/default.nix` and `open-webui.nix`; synced `README.md`, `AGENTS.md`, `SKILL.md`, and `retrospects/`. Gen 498 live (0 failed units).
162. **Phase 2 Impermanence Stage B — Ephemeral `@home` Rollback (`8507472`):**
    - Extracted Stage-1 `btrfs-rollback.sh` and interactive `recover-root.sh` (`@`, `@home`, or both) into `modules/features/scripts/` via `writeShellApplication` with `boot.initrd.systemd.storePaths` + build-time `shellcheck`; enabled `features.impermanence.ephemeralHome` (`fileSystems."/home".neededForBoot = true`, `nnon:users` tmpfiles parent guards, Chromium/Electron `Singleton*` purges, `syncthing` `RequiresMountsFor`, `home-manager-nnon` ordering, and `CLAUDE_CONFIG_DIR` in `claude.nix`); bump spirit world.
    - Seeded `@persist/home/nnon` + RO `@home_blank` via Live USB `--reflink=always`; verified `@` + `@home` rollback (`<1s`), 0 failed system units, `~/ephemeral-home-test` & dead Plasma/KDE rc clutter wiped, `gnome-keyring`/Tailscale/Syncthing/rclone/`browser-backup` intact. Gen 513 live.
163. **Niri Menus Workspace, SwayNC, Rescue ISO & Impermanence Fixes (`f8d72ba`..`ee9511e`):**
    - Unified Rust menus into `pkgs/niri-menus` workspace with zero-copy SHM & `SIGTERM` cleanup; replaced `fuzzel` with native `service-deck-menu`/`niri-dmenu` and key repeat; replaced `mako` with SwayNC (`swaync.css`) + `xdg-activation` focus; extracted `config/niri.kdl` & `config/waybar.css` (`Mod+C` center-window) and added quick-menu/power keyword aliases.
    - Added declarative `lunar-qualia-rescue` ISO (`hosts/lunar-qualia/rescue-iso.nix`); persisted `Desktop`/`Videos` XDG dirs + pinned Niri MIME defaults; enabled `allowTrash` and persisted GTK3/Nemo bookmarks. Gen 529 live.
164. **Drop `mattpocock-skills` & Update Flake Inputs (`9a390fb`):**
    - Removed `mattpocock-skills` from `flake.nix`, `flake.lock`, and `modules/suites/ai/skills.nix`; dropped unused per-system `skill-pool` package outputs from `flake.nix`.
    - Updated `flake.lock` inputs (`antigravity-flake`, `BedrockOnLinux`, `chaotic`, `claude-desktop`, `disko`, `home-manager`, `loom-skills`, `nix-vscode-extensions`); pre-commit `nix fmt` + dual closure check green; pushed & switched (`0` diff vs Gen 529, 0 failed units).
