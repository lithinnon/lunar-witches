# Feature: Tailscale Mesh VPN
{ ... }:

{
  flake.nixosModules.feature-tailscale =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      cfg = config.services.tailscale;
    in
    {
      services.tailscale = {
        enable = lib.mkDefault false;
        openFirewall = lib.mkDefault true;
        interfaceName = lib.mkDefault "tailscale0";
        # "client" enables routing over tailscale subnets and exit nodes.
        useRoutingFeatures = lib.mkDefault "client";
      };

      # Firewall & routing invariants:
      # Subnet routing and exit nodes require loose reverse path filtering so the kernel
      # doesn't drop inbound packets arriving over non-default routes.
      networking.firewall = lib.mkIf cfg.enable {
        checkReversePath = lib.mkDefault "loose";
        trustedInterfaces = [ cfg.interfaceName ];
      };

      # Keep NetworkManager from interfering with Tailscale's virtual WireGuard TUN interface
      networking.networkmanager.unmanaged = lib.mkIf cfg.enable [ cfg.interfaceName ];

      environment.systemPackages = lib.mkIf cfg.enable [ pkgs.tailscale ];
    };
}
