# Storage trait: SD card recovery (`sd-release` releases a dropped-out card without a reboot)
{ ... }:

{
  flake.nixosModules.hw-storage-sd-card =
    { pkgs, ... }:
    {
      environment.systemPackages = [
        pkgs.sd-release
      ];
    };
}
