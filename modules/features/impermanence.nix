# Opt-in feature: Tier 3 Impermanence ("Erase Your Darlings") — Stage A (@ root rollback)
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

      # Zero-memorization interactive Btrfs root recovery helper baked into Stage-1 initrd.
      # Run `recover-root` from the Stage-1 emergency shell (or Live USB) to restore @.
      recoverRoot = pkgs.writeShellApplication {
        name = "recover-root";
        runtimeInputs = with pkgs; [
          btrfs-progs
          coreutils
          gnugrep
          util-linux
        ];
        text = ''
          set -euo pipefail

          MNT="/mnt/btrfs"
          DEV=${lib.escapeShellArg cfg.rootDevice}

          cleanup() {
            if mountpoint -q "$MNT"; then
              sync
              umount "$MNT" || true
            fi
          }
          trap cleanup EXIT

          if mountpoint -q /sysroot; then
            echo "Unmounting /sysroot..."
            umount -R /sysroot
          fi

          mkdir -p "$MNT"
          mount -t btrfs -o subvolid=5 "$DEV" "$MNT"

          candidates=()
          if [ -d "$MNT/@pre_impermanence" ]; then
            candidates+=("$MNT/@pre_impermanence")
          fi
          if [ -d "$MNT/@old_roots" ]; then
            while IFS= read -r entry; do
              [ -n "$entry" ] && candidates+=("$entry")
            done < <(ls -1dr "$MNT/@old_roots"/* 2>/dev/null || true)
          fi

          if [ "''${#candidates[@]}" -eq 0 ]; then
            echo "No restore candidates found in $MNT/@pre_impermanence or $MNT/@old_roots/." >&2
            exit 1
          fi

          echo "=== Available Root Snapshots to Restore to @ ==="
          idx=1
          for c in "''${candidates[@]}"; do
            ro_flag=$(btrfs property get -ts "$c" ro 2>/dev/null | grep -oE 'ro=(true|false)' || echo "ro=unknown")
            printf "  [%d] %s (%s)\n" "$idx" "''${c#"$MNT/"}" "$ro_flag"
            idx=$((idx + 1))
          done
          echo ""

          read -r -p "Choose number to restore to @ (or 'q' to quit): " choice
          if [ "$choice" = "q" ] || [ "$choice" = "Q" ]; then
            echo "Aborted."
            exit 0
          fi

          if ! [[ "$choice" =~ ^[0-9]+$ ]] || [ "$choice" -lt 1 ] || [ "$choice" -gt "''${#candidates[@]}" ]; then
            echo "Invalid selection: $choice" >&2
            exit 1
          fi

          chosen="''${candidates[$((choice - 1))]}"
          ro_flag=$(btrfs property get -ts "$chosen" ro 2>/dev/null | grep -oE 'ro=(true|false)' || echo "ro=true")

          if [ -e "$MNT/@" ]; then
            backup="$MNT/@failed_root_$(date +%s)"
            echo "Moving current @ -> ''${backup#"$MNT/"}"
            mv "$MNT/@" "$backup"
          fi

          if [ "$ro_flag" = "ro=false" ]; then
            echo "Moving ''${chosen#"$MNT/"} -> @"
            mv "$chosen" "$MNT/@"
          else
            echo "Snapshotting read-only ''${chosen#"$MNT/"} -> @ (read-write)"
            btrfs subvolume snapshot "$chosen" "$MNT/@"
          fi

          sync
          echo ""
          echo "Done! Root @ has been restored."
          echo "Now run 'reboot' and select the previous NixOS generation in systemd-boot."
        '';
      };
    in
    {
      imports = [ inputs.impermanence.nixosModules.impermanence ];

      options.features.impermanence = {
        rootDevice = lib.mkOption {
          type = lib.types.str;
          default = "/dev/disk/by-partlabel/NIXOS";
          description = "Top-level Btrfs block device hosting @, @blank, @old_roots, and @persist.";
        };

        retentionDays = lib.mkOption {
          type = lib.types.ints.positive;
          default = 30;
          description = "Days to retain archived root snapshots in @old_roots before recursive pruning.";
        };
      };

      config = {
        # Stage-1 mount requirement (Disko subvolumes do not expose neededForBoot)
        fileSystems."/persist".neededForBoot = true;

        # Allow local Stage-1 recovery via root password + zero-memorization `recover-root` helper
        boot.initrd.systemd.emergencyAccess = true;
        boot.initrd.systemd.extraBin."recover-root" = "${recoverRoot}/bin/recover-root";
        environment.systemPackages = [ recoverRoot ];

        # Stage-1 Btrfs snapshot rollback: rotates @ -> @old_roots/<timestamp>
        # and resets @ from immutable @blank before sysroot.mount.
        boot.initrd.systemd.services.btrfs-rollback = {
          description = "Rotate and reset ephemeral Btrfs root subvolume to @blank";
          wantedBy = [ "initrd.target" ];
          after = [ "initrd-root-device.target" ];
          before = [ "sysroot.mount" ];
          unitConfig.DefaultDependencies = false;
          serviceConfig.Type = "oneshot";
          path = with pkgs; [
            btrfs-progs
            coreutils
            findutils
            util-linux
          ];
          script = ''
            mkdir -p /btrfs_tmp
            mount -t btrfs -o subvolid=5 ${lib.escapeShellArg cfg.rootDevice} /btrfs_tmp

            delete_subvolume_recursively() {
              IFS=$'\n'
              for i in $(btrfs subvolume list -o "$1" | cut -f 9- -d ' '); do
                delete_subvolume_recursively "/btrfs_tmp/$i"
              done
              btrfs subvolume delete "$1"
            }

            rotate_and_reset() {
              local subvol="$1"
              local blank="$2"
              local archive_dir="$3"

              mkdir -p "/btrfs_tmp/$archive_dir"
              if [[ -e "/btrfs_tmp/$subvol" ]]; then
                local ts
                ts=$(date --date="@$(stat -c %Y "/btrfs_tmp/$subvol")" "+%Y-%m-%d_%H-%M-%S")
                local dest="/btrfs_tmp/$archive_dir/$ts"
                while [[ -e "$dest" ]]; do
                  dest="''${dest}_dup"
                done
                mv "/btrfs_tmp/$subvol" "$dest"
              fi

              for old in $(find "/btrfs_tmp/$archive_dir" -mindepth 1 -maxdepth 1 -mtime +${toString cfg.retentionDays}); do
                delete_subvolume_recursively "$old"
              done

              btrfs subvolume snapshot "/btrfs_tmp/$blank" "/btrfs_tmp/$subvol"
            }

            rotate_and_reset "@" "@blank" "@old_roots"
            # Stage B (enable only once ready to wipe /home on every boot):
            # rotate_and_reset "@home" "@home_blank" "@old_homes"

            umount /btrfs_tmp
          '';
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

        # Enforce strict 0700 on /var/lib/private for DynamicUser services (e.g. open-webui)
        systemd.tmpfiles.rules = [
          "z /var/lib/private 0700 root root -"
        ];

        # Stage A: System-level state allowlist (@home remains stateful until Stage B).
        # Core NixOS dirs are unconditional; optional daemon dirs auto-wire only when enabled.
        environment.persistence."/persist" = {
          hideMounts = true;

          directories = [
            "/var/lib/nixos"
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
          ++ lib.optionals config.services.displayManager.sddm.enable [
            {
              directory = "/var/lib/sddm";
              user = "sddm";
              group = "sddm";
              mode = "0700";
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
        };
      };
    };
}
