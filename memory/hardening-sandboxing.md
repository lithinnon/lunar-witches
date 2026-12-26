# Hardening & Sandboxing Invariants (`lunar-witches`)

- **Updated:** 2026-12-27
- **Scope:** project
- **Tags:** security, hardening, systemd, sandbox, impermanence, persist, snapshots, bwrap, appimage, triton, comfyui, syncthing, input, trusted-users, nftables, resolved, sysctl

Verified repo-specific hardening gotchas and design bounds:

- **Impermanence bypass under `ProtectHome=tmpfs`:** `ProtectHome=tmpfs` + `ProtectSystem=strict` hides `/home` but leaves `/persist` and `/.snapshots` mounted read-only (exposing `/persist/home/nnon/.ssh`, browser profiles, and backups). Every sandboxed system or user service MUST also set `InaccessiblePaths = [ "-/persist" "-/.snapshots" ];`.
- **Read-only fake `$HOME` + inherited `TRITON_HOME`:** `ProtectHome=tmpfs` + `ProtectSystem=strict` mounts `/home/<user>` read-only. For GPU/ROCm user services (`comfyui`), redirect `TRITON_HOME`, `TRITON_CACHE_DIR`, `MIOPEN_USER_DB_PATH`, `TORCH_HOME`, and `XDG_CACHE_HOME` into `PrivateTmp` `/tmp/*` (overrides `TRITON_HOME` inherited from `shell.nix`) while pinning `HF_HOME=%h/.cache/huggingface`.
- **Unprivileged user-unit namespaces block `sudo`/`conduct`:** `systemd --user` mount sandboxing uses `CLONE_NEWUSER`, which prevents setuid escalation even without `NoNewPrivileges=true`. Do not sandbox `antigravity-cli-daemon` or `deepseek-harness` if remote agents need repo roaming or `sudo -A` (`conduct` / `nh os switch`).
- **No global `input` group or `@wheel` `trusted-users`:** Keep `nix.settings.trusted-users = [ "root" ]` (`@wheel` grants passwordless root via `nix-daemon`). Keep `nnon` out of `input` (defeats Wayland input isolation); `stream-input` scopes `seat-stream` / `libvirtualhid*` udev rules while `uaccess` already covers `/dev/uinput`.
- **Firewall, DNS, and `sysctl` bounds:** Keep `networking.nftables.enable = true` (matches `bullvpn` and `tailscale`) and `services.resolved` with `DNSOverTLS = "opportunistic"` + `LLMNR = "false"` (preserves campus/LAN DNS and Tailscale MagicDNS). Keep existing LAN firewall ports open unless the user asks to restrict them. Override upstream `sysctl.nix` defaults like `kernel.kptr_restrict` with `lib.mkOverride 900` (not `lib.mkDefault`, which collides at priority 1000).
- **Double-click AppImages:** Keep `appimage-handler.desktop` wired to `appimage-run-sandboxed` (`bwrap` around `appimage-run` — tmpfs `$HOME`, R/W `~/Downloads`, R/O target under `/run/appimage/`, Wayland/X11/audio/GPU only, no host D-Bus session bus, no `/persist`).
