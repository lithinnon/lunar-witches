# UEFI bootloader role via systemd-boot
{ inputs, ... }:

{
  flake.nixosModules.boot-systemd =
    { lib, ... }:
    {
      imports = [
        inputs.bootvine.nixosModules.default
      ];

      boot.loader.systemd-boot.enable = true;
      boot.loader.systemd-boot.configurationLimit = 10;
      boot.loader.efi.canTouchEfiVariables = true;

      # Live dependency tree of systemd jobs on boot/shutdown console
      services.bootvine.enable = lib.mkDefault true;

      # Keep early kernel messages quiet so bootvine starts cleanly
      boot.consoleLogLevel = lib.mkDefault 3;
    };
}
