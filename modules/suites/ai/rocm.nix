# Capability suite: ROCm (TheRock) AI & GPU Diagnostics and Runtime Environment
# Backed by therock-nixos: the one ROCm for the system and every project linked to it.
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

        # The system's only ROCm. The system gets diagnostics (rocminfo, amd-smi,
        # rocm_agent_enumerator); programs are linked to it in their derivation
        # or flake, and the build fails if another ROCm gets in.
        therock = {
          enable = true;
          gfx = lib.optional (cfg.gfx != null) cfg.gfx;
          inherit (cfg) version;
        };

        # Temporary workaround for Strix Halo (gfx1151) post-s2idle GPU timer reset:
        # CP/MEC AQL clock resets to 0 on resume while AMDKFD_IOC_GET_CLOCK_COUNTERS
        # keeps CLOCK_BOOTTIME, causing ROCR TranslateTime / hipEventElapsedTime to
        # return <= 0 and MIOpen EvaluateInvokers to fail every conv1d/conv2d with
        # miopenStatusUnknownError. MIOPEN_FIND_MODE=2 (FAST) skips event timing while
        # keeping MIOpen active.
        # Remove once fixed upstream:
        #   - https://github.com/ROCm/rocm-systems/issues/18330
        #   - https://github.com/ROCm/MIOpen/issues/3964
        #   - https://github.com/ROCm/rocm-systems/issues/9018
        environment.sessionVariables = lib.mkIf (cfg.gfx == "gfx1151") {
          MIOPEN_FIND_MODE = "2";
        };
      };
    };
}
