# Feature profile: Power-adaptive global reduced motion (Brave, VS Code, Claude, Antigravity, GTK/libadwaita)
# Runs a zero-polling sd-bus user daemon watching UPower OnBattery over D-Bus
# to toggle XDG Desktop Portal org.freedesktop.appearance reduced-motion and GTK enable-animations.
{ ... }:

{
  flake.nixosModules.feature-battery-reduced-motion =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      cfg = config.features.batteryReducedMotion;
    in
    {
      options.features.batteryReducedMotion.enable = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = "Automatically enable system-wide reduced motion and disable GTK animations when running on battery power.";
      };

      config = lib.mkIf cfg.enable {
        services.upower.enable = lib.mkDefault true;
        programs.dconf.enable = lib.mkDefault true;

        systemd.user.services.battery-reduced-motion = {
          description = "Power-adaptive system-wide reduced-motion sync (UPower -> dconf/XDG Portal)";
          wantedBy = [ "graphical-session.target" ];
          partOf = [ "graphical-session.target" ];
          after = [
            "graphical-session.target"
            "dbus.service"
          ];
          serviceConfig = {
            Type = "simple";
            ExecStart = "${pkgs.battery-reduced-motion}/bin/battery-reduced-motion";
            Restart = "on-failure";
            RestartSec = "5s";
            NoNewPrivileges = true;
            PrivateTmp = true;
            ProtectSystem = "strict";
            MemoryMax = "16M";
          };
        };
      };
    };
}
