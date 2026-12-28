# Features and services aggregator
{ ... }:

{
  imports = [
    ./battery-reduced-motion.nix
    ./syncthing.nix
    ./chulawifi.nix
    ./openssh.nix
    ./sops.nix
    ./tailscale.nix
    ./impermanence.nix
  ];
}
