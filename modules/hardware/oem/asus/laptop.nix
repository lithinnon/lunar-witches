# OEM trait: ASUS Laptop Platform (Power state coordinator: PPD profile, Panel overdrive, SD reader & card PM)
{ self, ... }:

{
  flake.nixosModules.hw-oem-asus-laptop =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      imports = [
        self.nixosModules.hw-oem-asus-base
      ];

      environment.systemPackages = [
        pkgs.asus-power-sync
      ];

      # Native systemd one-shot service triggered at boot (after PPD & powertop), on resume,
      # and on external power supply / MMC udev events — zero background polling or wakeups.
      systemd.services.asus-power-sync = {
        description = "ASUS Hardware Power State Synchronization";
        # After powertop (--auto-tune resets PCI runtime PM) and after PPD (so boot overrides
        # any stale profile persisted in /var/lib/power-profiles-daemon/state.ini).
        after = [
          "multi-user.target"
          "display-manager.target"
          "powertop.service"
          "suspend.target"
          "hibernate.target"
          "hybrid-sleep.target"
        ]
        ++ lib.optionals config.services.power-profiles-daemon.enable [
          "power-profiles-daemon.service"
        ];
        wants = lib.optionals config.services.power-profiles-daemon.enable [
          "power-profiles-daemon.service"
        ];
        wantedBy = [
          "graphical.target"
          "suspend.target"
          "hibernate.target"
          "hybrid-sleep.target"
        ];
        serviceConfig = {
          Type = "oneshot";
          ExecStart = "${pkgs.asus-power-sync}/bin/asus-power-sync auto";
          RemainAfterExit = false;
        };
      };

      # Trigger power state sync on external AC / USB-C PD changes (excluding Battery capacity ticks)
      # and when an SD card appears (insertion or re-detection resets runtime PM to `auto`).
      services.udev.extraRules = ''
        SUBSYSTEM=="power_supply", ACTION=="change", ENV{POWER_SUPPLY_TYPE}!="Battery", TAG+="systemd", ENV{SYSTEMD_WANTS}+="asus-power-sync.service"
        SUBSYSTEM=="mmc", ACTION=="add", TAG+="systemd", ENV{SYSTEMD_WANTS}+="asus-power-sync.service"
      '';
    };
}
