# Form factor role: Laptop
{ self, ... }:

{
  flake.nixosModules.role-laptop =
    {
      lib,
      pkgs,
      ...
    }:
    {
      imports = [
        self.nixosModules.boot-systemd
      ];

      networking.networkmanager = {
        enable = true;
        wifi = {
          powersave = true;
          scanRandMacAddress = lib.mkDefault true;
          macAddress = lib.mkDefault "stable";
        };
        plugins = with pkgs; [
          networkmanager-openvpn
        ];
      };

      # Do not stop NetworkManager before activation; restart it atomically after activation finishes
      systemd.services.NetworkManager.stopIfChanged = false;

      services.power-profiles-daemon.enable = lib.mkDefault true;
      services.upower = {
        enable = lib.mkDefault true;
        usePercentageForPolicy = lib.mkDefault true;
        percentageLow = lib.mkDefault 20;
        percentageCritical = lib.mkDefault 10;
        percentageAction = lib.mkDefault 5;
        criticalPowerAction = lib.mkDefault "PowerOff";
      };
      powerManagement.powertop.enable = true;

      systemd.tmpfiles.rules = [
        "z /sys/firmware/acpi/platform_profile 0666 root root -"
      ];
    };
}
