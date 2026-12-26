# Feature profile: Syncthing Continuous File Synchronization
{ ... }:

{
  flake.nixosModules.feature-syncthing =
    { config, lib, ... }:
    let
      cfg = config.services.syncthing;
      feat = config.features.syncthing;
      userHome =
        if cfg.user != null && config.users.users ? ${cfg.user} then
          config.users.users.${cfg.user}.home
        else
          "/home/${cfg.user}";
    in
    {
      options.features.syncthing.extraBindPaths = lib.mkOption {
        type = lib.types.listOf lib.types.str;
        default = [ ];
        description = "Additional host directories exposed read-write inside the sandboxed syncthing.service.";
      };

      config = {
        services.syncthing = lib.mkIf cfg.enable {
          user = lib.mkDefault "nnon";
          dataDir = lib.mkDefault "${userHome}/Sync";
          configDir = lib.mkDefault "${userHome}/.local/state/syncthing";
          openDefaultPorts = lib.mkDefault true;
        };

        systemd.services.syncthing = lib.mkIf cfg.enable {
          wantedBy = lib.mkForce [ ];
          serviceConfig = {
            Nice = 19;
            CPUSchedulingPolicy = "idle";
            IOSchedulingClass = "idle";
            ProtectSystem = "strict";
            ProtectHome = "tmpfs";
            ProtectKernelLogs = true;
            LockPersonality = true;
            InaccessiblePaths = [
              "-/persist"
              "-/.snapshots"
            ];
            BindPaths = [
              cfg.dataDir
              cfg.configDir
            ]
            ++ feat.extraBindPaths;
          };
        };
      };
    };
}
