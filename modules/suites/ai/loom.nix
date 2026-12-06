# Capability suite: AMD Loom (hrx-loom) CLI tools & hardware permissions
{ inputs, ... }:

{
  flake.nixosModules.suite-ai-loom =
    { lib, ... }:
    {
      imports = [ inputs.loom-nixos.nixosModules.default ];

      services.loom = {
        enable = lib.mkDefault true;
        enableXdnaUdev = lib.mkDefault true;
        serve.enable = lib.mkDefault false;
      };
    };
}
