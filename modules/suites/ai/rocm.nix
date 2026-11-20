# Capability suite: ROCm (TheRock) AI & GPU Diagnostics and Runtime Environment
# Backed by therock-nixos: one shared ROCm for the system, dev shells and Python venvs.
{ inputs, ... }:

{
  flake.nixosModules.suite-ai-rocm =
    {
      config,
      lib,
      ...
    }:
    let
      cfg = config.suites.ai.rocm;
    in
    {
      imports = [ inputs.therock.nixosModules.default ];

      options.suites.ai.rocm = {
        enable = lib.mkEnableOption "ROCm (TheRock) AI and GPU compute suite";

        gfx = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "gfx1151";
          description = "Target GPU architecture for ROCm (e.g. 'gfx1151', 'gfx1100'). Must be explicitly specified.";
        };

        version = lib.mkOption {
          type = lib.types.str;
          default = "10.2.0";
          description = "ROCm (TheRock) release version.";
        };
      };

      config = lib.mkIf cfg.enable {
        assertions = [
          {
            assertion = cfg.gfx != null;
            message = "suites.ai.rocm.gfx must be explicitly set when suites.ai.rocm is enabled.";
          }
        ];

        therock = {
          enable = true;
          gfx = lib.optional (cfg.gfx != null) cfg.gfx;
          inherit (cfg) version;
          # System: runtime + diagnostics only. Compilers (hipcc, amdclang++) and
          # the full SDK stay confined to developer shells (amd-dev).
          devel = false;
          binaries = [
            "rocminfo"
            "amd-smi"
            "rocm_agent_enumerator"
          ];
        };

        # Runtime dynamic libraries for unpatched binaries & external runners via nix-ld
        programs.nix-ld.libraries = [ config.therock.package ];
      };
    };
}
