# User profile module: nnon
{ inputs, ... }:

{
  flake.nixosModules.user-nnon =
    {
      config,
      pkgs,
      lib,
      options,
      ...
    }:
    {
      options.users.nnon = {
        authorizedKeys = lib.mkOption {
          type = lib.types.listOf lib.types.str;
          default = [
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPvk/9JeTPOjRQqe3FPz0fluRQ4OvXfCwARekR0po3QI DESKTOP-E3G9LEN"
          ];
          description = "SSH authorized public keys for user nnon.";
        };
      };

      config = {
        users.mutableUsers = lib.mkIf (options ? sops && config.sops.secrets ? "nnon_password_hash") (
          lib.mkDefault false
        );

        users.users.nnon = {
          uid = 1000;
          isNormalUser = true;
          description = "nnon";
          hashedPasswordFile = lib.mkIf (
            options ? sops && config.sops.secrets ? "nnon_password_hash"
          ) config.sops.secrets."nnon_password_hash".path;
          openssh.authorizedKeys.keys = config.users.nnon.authorizedKeys;
          extraGroups = [
            "wheel"
            "networkmanager"
            "video"
            "render"
            "audio"
            "input"
          ];
          shell = pkgs.fish;
        };

        # FUSE servers get frozen alongside their clients; a client stuck in a network-backed
        # lookup (kded6 stat-ing a Drive mount as Wi-Fi drops) then refuses to freeze and
        # aborts every suspend attempt. Take the rclone mounts down across sleep instead.
        systemd.services.rclone-mounts-sleep =
          let
            units = lib.filter (lib.hasPrefix "rclone-mount:") (
              lib.attrNames config.home-manager.users.nnon.systemd.user.services
            );
            ctl = verb: "-${pkgs.systemd}/bin/systemctl --user -M nnon@ ${verb} ${lib.escapeShellArgs units}";
            wakeScript = pkgs.writeShellScript "rclone-mounts-wake" ''
              ${pkgs.networkmanager}/bin/nm-online -q -t 20 || true
              ${pkgs.systemd}/bin/systemctl --user -M nnon@ start --no-block ${lib.escapeShellArgs units} || true
            '';
          in
          lib.mkIf (units != [ ]) {
            description = "Unmount nnon's rclone FUSE mounts across sleep";
            before = [ "sleep.target" ];
            wantedBy = [ "sleep.target" ];
            unitConfig.StopWhenUnneeded = true;
            serviceConfig = {
              Type = "oneshot";
              RemainAfterExit = true;
              TimeoutStartSec = "15s";
              TimeoutStopSec = "30s";
              ExecStart = ctl "stop";
              ExecStop = "${wakeScript}";
            };
          };

        home-manager.sharedModules = [
          inputs.plasma-manager.homeModules.plasma-manager
        ];

        home-manager.users.nnon = {
          imports = [
            ./shell.nix
            ./development.nix
            ./desktop.nix
            ./plasma.nix
            ./niri.nix
          ];

          xdg.enable = true;

          home.username = "nnon";
          home.homeDirectory = "/home/nnon";
          home.stateVersion = "26.05";
          programs.home-manager.enable = true;
        };
      };
    };
}
