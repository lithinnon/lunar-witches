# Hardware trait: Bluetooth sleep & autosuspend quirks
{ ... }:

{
  flake.nixosModules.hw-bluetooth = { lib, ... }: {
    hardware.bluetooth.enable = lib.mkDefault true;
    boot.extraModprobeConfig = ''
      options btusb enable_autosuspend=N
    '';
  };
}
