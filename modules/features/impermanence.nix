# Opt-in feature: Tier 3 Impermanence ("Erase Your Darlings") — Stage A (@) + Stage B (@home)
{ inputs, ... }:

{
  flake.nixosModules.feature-impermanence =
    {
      config,
      lib,
      pkgs,
      options,
      ...
    }:
    let
      cfg = config.features.impermanence;

      # Stage-1 Btrfs snapshot rollback helper (extracted to ./scripts/btrfs-rollback.sh for shellcheck).
      btrfsRollback = pkgs.writeShellApplication {
        name = "btrfs-rollback";
        runtimeInputs = with pkgs; [
          btrfs-progs
          coreutils
          findutils
          util-linux
        ];
        text = ''
          ROOT_DEVICE=${lib.escapeShellArg cfg.rootDevice}
          RETENTION_DAYS=${lib.escapeShellArg (toString cfg.retentionDays)}
          ROLLBACK_HOME=${if cfg.ephemeralHome then "1" else "0"}
        ''
        + builtins.readFile ./scripts/btrfs-rollback.sh;
      };

      # Zero-memorization interactive Btrfs root/home recovery helper baked into Stage-1 initrd.
      # Run `recover-root` from the Stage-1 emergency shell (or Live USB) to restore @ and/or @home.
      recoverRoot = pkgs.writeShellApplication {
        name = "recover-root";
        runtimeInputs = with pkgs; [
          btrfs-progs
          coreutils
          findutils
          gnugrep
          util-linux
        ];
        text = ''
          ROOT_DEVICE=${lib.escapeShellArg cfg.rootDevice}
        ''
        + builtins.readFile ./scripts/recover-root.sh;
      };
    in
    {
      imports = [ inputs.impermanence.nixosModules.impermanence ];

      options.features.impermanence = {
        rootDevice = lib.mkOption {
          type = lib.types.str;
          default = "/dev/disk/by-partlabel/NIXOS";
          description = "Top-level Btrfs block device hosting @, @blank, @old_roots, @home, @home_blank, @old_homes, and @persist.";
        };

        retentionDays = lib.mkOption {
          type = lib.types.ints.positive;
          default = 30;
          description = "Days to retain archived snapshots in @old_roots / @old_homes before recursive pruning.";
        };

        ephemeralHome = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = "Enable Stage B: rotate and reset @home from @home_blank on every boot with selective users.nnon persistence.";
        };
      };

      config = {
        # Stage-1 mount requirements (Disko subvolumes do not expose neededForBoot)
        fileSystems."/persist".neededForBoot = true;
        fileSystems."/home".neededForBoot = lib.mkIf cfg.ephemeralHome true;

        # Allow local Stage-1 recovery via root password + zero-memorization `recover-root` helper
        boot.initrd.systemd.emergencyAccess = true;
        boot.initrd.systemd.extraBin."recover-root" = "${recoverRoot}/bin/recover-root";
        boot.initrd.systemd.storePaths = [ "${btrfsRollback}/bin/btrfs-rollback" ];
        environment.systemPackages = [ recoverRoot ];

        # Stage-1 Btrfs snapshot rollback: rotates @ (-> @old_roots) and @home (-> @old_homes)
        # and snapshots immutable @blank / @home_blank before sysroot.mount.
        boot.initrd.systemd.services.btrfs-rollback = {
          description = "Rotate and reset ephemeral Btrfs subvolumes to @blank";
          wantedBy = [ "initrd.target" ];
          after = [ "initrd-root-device.target" ];
          before = [ "sysroot.mount" ];
          unitConfig.DefaultDependencies = false;
          serviceConfig = {
            Type = "oneshot";
            ExecStart = "${btrfsRollback}/bin/btrfs-rollback";
          };
        };

        # Stage-2 activation runs BEFORE Stage-2 impermanence mounts.
        # Point SOPS (native PQ age key) and OpenSSH host keys directly at Stage-1 /persist.
        sops.age = lib.mkIf (options ? sops) {
          sshKeyPaths = [ ];
          keyFile = "/persist/var/lib/sops-nix/key.txt";
          generateKey = false;
        };

        services.openssh.hostKeys = lib.mkIf config.services.openssh.enable [
          {
            type = "rsa";
            bits = 4096;
            path = "/persist/etc/ssh/ssh_host_rsa_key";
          }
          {
            type = "ed25519";
            path = "/persist/etc/ssh/ssh_host_ed25519_key";
          }
          {
            type = "mldsa44-ed25519";
            path = "/persist/etc/ssh/ssh_host_mldsa44_ed25519_key";
          }
        ];

        # Enforce strict 0700 on /var/lib/private for DynamicUser services,
        # keep /home/nnon parent dirs owned by nnon:users (avoiding root:root HM EACCES),
        # and purge stale Chromium/Electron Singleton* locks after ephemeral /tmp wipes.
        systemd.tmpfiles.rules = [
          "z /var/lib/private 0700 root root -"
        ]
        ++ lib.optionals cfg.ephemeralHome [
          "d /home/nnon 0700 nnon users -"
          "d /home/nnon/.config 0755 nnon users -"
          "d /home/nnon/.local 0755 nnon users -"
          "d /home/nnon/.local/share 0755 nnon users -"
          "d /home/nnon/.local/state 0700 nnon users -"
          "d /home/nnon/.cache 0755 nnon users -"
          "d /home/nnon/.var 0755 nnon users -"
          "d /home/nnon/.var/app 0755 nnon users -"
          "r! /home/nnon/.config/BraveSoftware/Brave-Browser/Singleton* - - - -"
          "r! /home/nnon/.config/Claude/Singleton* - - - -"
          "r! /home/nnon/.config/equibop/Singleton* - - - -"
        ];

        # Guard Syncthing and Home Manager activation behind Stage-2 /persist bind-mounts & tmpfiles.
        systemd.services.syncthing.unitConfig.RequiresMountsFor =
          lib.mkIf (cfg.ephemeralHome && config.services.syncthing.enable)
            [
              "/persist/home/nnon/Sync"
              "/persist/home/nnon/.local/state/syncthing"
            ];

        systemd.services."home-manager-nnon" =
          lib.mkIf (cfg.ephemeralHome && (config.home-manager.users or { }) ? nnon)
            {
              after = [
                "local-fs.target"
                "systemd-tmpfiles-setup.service"
              ];
              before = [
                "linger-users.service"
              ];
            };

        # System + Stage B User state allowlist.
        # Private spirit-world paths are appended declaratively inside spirit-world/modules/*.nix.
        environment.persistence."/persist" = {
          hideMounts = true;
          allowTrash = true;

          directories = [
            "/var/lib/nixos"
            "/var/lib/service-deck"
            {
              directory = "/var/lib/private";
              mode = "0700";
            }
            "/var/lib/systemd/backlight"
            "/var/lib/systemd/rfkill"
            "/var/lib/systemd/timers"
            "/var/lib/systemd/timesync"
          ]
          ++ lib.optionals config.networking.networkmanager.enable [
            "/var/lib/NetworkManager"
            "/etc/NetworkManager/system-connections"
          ]
          ++ lib.optionals config.services.accounts-daemon.enable [
            "/var/lib/AccountsService"
          ]
          ++ lib.optionals config.services.greetd.enable [
            {
              directory = "/var/cache/tuigreet";
              user = "greeter";
              group = "greeter";
              mode = "0755";
            }
          ]
          ++ lib.optionals config.hardware.bluetooth.enable [
            {
              directory = "/var/lib/bluetooth";
              mode = "0700";
            }
          ]
          ++ lib.optionals config.services.tailscale.enable [
            {
              directory = "/var/lib/tailscale";
              mode = "0700";
            }
          ]
          ++ lib.optionals config.services.fwupd.enable [
            "/var/lib/fwupd"
          ]
          ++ lib.optionals config.services.power-profiles-daemon.enable [
            "/var/lib/power-profiles-daemon"
          ]
          ++ lib.optionals config.services.upower.enable [
            "/var/lib/upower"
          ]
          ++ lib.optionals config.services.flatpak.enable [
            "/var/lib/flatpak"
          ];

          files = [
            "/var/lib/systemd/random-seed"
          ];

          users.nnon = lib.mkIf cfg.ephemeralHome {
            directories = [
              # --- NixOS Repo & Personal Data ---
              "Desktop"
              "Projects"
              "Downloads"
              "Documents"
              "Pictures"
              "Videos"
              "Sync"
              "lunar-witches"
              "s2idle-test"
              "workspace"
              "work"
              "Zomboid"

              # --- Identity, Keys, Secrets & Keyrings ---
              {
                directory = ".ssh";
                mode = "0700";
              }
              {
                directory = ".gnupg";
                mode = "0700";
              }
              {
                directory = ".pki";
                mode = "0700";
              }
              {
                directory = ".config/sops";
                mode = "0700";
              }
              {
                directory = ".local/share/keyrings";
                mode = "0700";
              }
              {
                directory = ".local/share/browser-backups";
                mode = "0700";
              }
              ".config/Yubico"
              ".config/keepassxc"
              ".local/state/keepassxc"
              ".local/share/pki"
              ".local/share/ykman"
              ".local/share/com.yubico.yubioath"
              ".local/state/syncthing"
              ".local/share/systemd/timers"

              # --- AI Agents, Local LLMs & Models ---
              ".agents"
              ".local/share/agent-memory"
              ".local/state/agent-handoffs"
              ".gemini"
              ".config/claude"
              ".config/Claude"
              ".config/antigravity"
              {
                directory = ".config/Antigravity";
                mode = "0700";
              }
              ".config/dsh"
              ".config/opencode"
              ".config/pi"
              ".local/share/opencode"
              ".local/state/opencode"
              ".local/share/SillyTavern"
              ".local/share/anyst"
              ".local/share/comfyui"
              ".config/comfy-cli"
              ".local/share/loom"
              ".local/share/rocm"
              ".cache/huggingface"
              ".copilot"
              ".gmini"

              # --- Cloud Mounts & VFS Cache ---
              ".cache/rclone"
              ".config/rclone"

              # --- Development Tooling & Education ---
              ".config/Code"
              ".vscode"
              ".vscode-shared"
              ".local/share/fish"
              ".config/gh"
              ".config/java"
              ".java"
              ".dotnet"
              ".local/share/dotnet"
              "Unity"
              ".unity"
              ".config/unityhub"
              ".local/share/unity3d"
              ".local/share/cargo"
              ".cache/sccache"
              ".local/share/uv"
              ".local/share/NuGet"
              ".local/share/fastmcp"
              ".local/share/RadeonGPUAnalyzer-bin"
              ".RadeonGPUProfiler"
              ".rga"
              ".android"
              ".local/share/direnv"
              ".config/sqlitebrowser"
              ".local/state/home-manager"
              ".local/state/service-deck"
              ".local/state/nvim"
              ".local/state/rom"
              ".local/share/ct-learning"
              ".config/grading-webui"
              ".local/state/grading-webui"

              # --- Desktop Apps & Browsers ---
              ".config/Blockbench"
              ".config/blender"
              ".config/BraveSoftware"
              ".var/app/net.waterfox.waterfox/.waterfox"
              ".config/equibop"
              ".config/bullvpn"
              ".config/dconf"
              ".config/glow"
              ".config/gpu-screen-recorder"
              ".config/htop"
              ".config/kafae"
              ".local/state/kafae"
              ".config/kdeconnect"
              ".config/pdfcraft"
              ".local/share/pdfcraft"
              ".config/photocraft"
              ".local/share/filmcraft"
              ".config/pulse"
              ".config/qBittorrent"
              ".local/share/qBittorrent"
              ".config/rog"
              ".config/tandem"
              ".local/state/tandem"
              ".gervill"
              ".zoom"
              ".local/share/TelegramDesktop"
              ".local/share/applications"
              ".local/share/icons"
              ".local/share/com.github.johnfactotum.Foliate"
              ".local/share/org.localsend.localsend_app"
              ".local/share/resourcefullib"
              ".local/state/wireplumber"

              # --- Niri Stack & Custom Overlays ---
              {
                directory = ".local/share/pinned-clipboards";
                mode = "0700";
              }
              {
                directory = ".cache/cliphist";
                mode = "0700";
              }
              ".local/share/symbols-menu"
              ".local/share/app-launcher"
              ".local/share/org.gnome.TextEditor"
              ".config/nomacs"
              ".local/state/satty"

              # --- Gaming & Launchers ---
              ".local/share/Steam"
              ".steam"
              ".var/app/com.valvesoftware.Steam/config"
              ".local/share/bottles"
              ".local/share/PrismLauncher"
              ".local/share/bedrock-on-linux"
              ".local/share/honkers-launcher"
              ".local/share/optiscalers"
              ".local/share/Hytale"
              ".local/share/com.hypixel.HytaleLauncher"
              ".local/share/TIS-100"
              ".local/share/Valve Corporation"
              ".local/share/ftb"
              ".local/share/flatpak"
              ".local/share/Terraria"
              ".config/unity3d"
              ".barony"
              ".config/Upscayl"
              ".config/r2modman"
              ".config/r2modmanPlus-local"
              ".local/state/ProtonPlus"
              ".factorio"
              ".config/VintagestoryData"
              ".config/sunshine"
            ];

            files = [
              ".bash_history"
              ".config/gamestream.conf"
              ".config/gtk-3.0/bookmarks"
              ".config/heaptrack_gui"
              ".config/zoom.conf"
              ".config/zoomus.conf"
              ".local/state/lesshst"
              ".local/state/python_history"
            ];
          };
        };
      };
    };
}
