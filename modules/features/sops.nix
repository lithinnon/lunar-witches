# Feature: Declarative Secret Management via sops-nix
{ inputs, ... }:

{
  flake.nixosModules.feature-sops =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      imports = [ inputs.sops-nix.nixosModules.sops ];

      sops = {
        defaultSopsFormat = lib.mkDefault "yaml";
        age = {
          # Use the host's native PQ hybrid age key (ML-KEM-768 + X25519) for decryption at boot
          sshKeyPaths = lib.mkDefault [ ];
          keyFile = lib.mkDefault "/var/lib/sops-nix/key.txt";
          generateKey = lib.mkDefault false;
        };
      };

      environment.systemPackages = [
        pkgs.sops
        pkgs.age
        pkgs.ssh-to-age
      ];
    };
}
