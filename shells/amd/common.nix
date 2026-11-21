# Shared foundation for AMD ROCm development shells (TheRock, Loom, HRX)
{ lib, inputs, ... }:

let
  # Shared TheRock (therock-nixos) for a target, built with therock-nixos' own
  # nixpkgs pin: the same store paths as the system (suites.ai.rocm) and projects.
  therockFor =
    pkgs: gfx: version:
    inputs.therock.lib.mkTheRock {
      pkgs = inputs.therock.inputs.nixpkgs.legacyPackages.${pkgs.stdenv.hostPlatform.system};
      gfx = [ gfx ];
      inherit version;
    };
  mkCommonRocm =
    {
      pkgs,
      gfx ? throw "mkCommonRocm: 'gfx' must be explicitly specified (e.g. 'gfx1151', 'gfx1100', 'gfx1201', 'gfx942').",
      version ? "10.2.0",
      rocmPkg ? (therockFor pkgs gfx version).sdk,
      therockPkg ? (therockFor pkgs gfx version).therock,
      torchVersion ? "2.15.0+rocm${rocmPkg.version}",
      tritonVersion ? "3.9.0+git0a6e13e6.rocm${rocmPkg.version}",
      xrtPkg ? null,
    }:
    let
      scripts = import ./scripts.nix { inherit lib pkgs; };

      constraintsFile = scripts.mkConstraintsFile {
        inherit gfx torchVersion tritonVersion;
      };

      initVenvScript = scripts.mkInitVenvScript {
        inherit
          gfx
          rocmPkg
          therockPkg
          torchVersion
          tritonVersion
          xrtPkg
          ;
        loomPkg = pkgs.callPackage ../../pkgs/hrx-loom { };
      };

      commonPackages = [
        rocmPkg
        therockPkg
        initVenvScript
        pkgs.cmake
        pkgs.ninja
        pkgs.pkg-config
        pkgs.git
        pkgs.gcc
        pkgs.gnumake
        pkgs.clang
        pkgs.lld
        pkgs.ccache
        pkgs.sccache
        pkgs.python3
        pkgs.python3Packages.pip
        pkgs.python3Packages.virtualenv
        pkgs.uv
        pkgs.python3Packages.pyyaml
        pkgs.ruff
        pkgs.zlib
        pkgs.openssl
        pkgs.pciutils
        pkgs.libdrm
        pkgs.numactl
        pkgs.elfutils
        pkgs.util-linux
      ];

      commonEnv = {
        ROCM_PATH = "${rocmPkg}";
        HIP_PATH = "${rocmPkg}";
        AMDGPU_TARGETS = gfx;
        GPU_TARGETS = gfx;
        PYTORCH_ROCM_ARCH = gfx;
        HSA_OVERRIDE_GFX_VERSION = if gfx == "gfx1151" then "11.5.1" else null;
        HIP_PLATFORM = "amd";
        HIP_COMPILER = "clang";
        HIP_CLANG_PATH = "${rocmPkg}/lib/llvm/bin";

        # Compiler caching
        CMAKE_C_COMPILER_LAUNCHER = "ccache";
        CMAKE_CXX_COMPILER_LAUNCHER = "ccache";
        AMD_COMGR_CACHE_ENABLE = "1";
        ROCFFT_KERNEL_CACHE_ENABLE = "1";

        # Flash Attention 2 & AITER build/runtime flags
        FLASH_ATTENTION_TRITON_AMD_ENABLE = "TRUE";
        AITER_USE_SYSTEM_TRITON = "1";
        ENABLE_CK = "1";
        PREBUILD_KERNELS = "0";

        # Package management constraints & wheel indexes
        PIP_EXTRA_INDEX_URL = "https://stable.repo.amd.com/rocm/whl-next";
        UV_EXTRA_INDEX_URL = "https://stable.repo.amd.com/rocm/whl-next";
        PIP_CONSTRAINT = "${constraintsFile}";
        UV_CONSTRAINT = "${constraintsFile}";
      };

      commonLdLibraryPath = lib.makeLibraryPath [
        pkgs.stdenv.cc.cc.lib
        rocmPkg
        pkgs.zlib
        pkgs.openssl
        pkgs.libdrm
        pkgs.numactl
        pkgs.elfutils
        pkgs.util-linux.lib
      ];

      venvActivationHook = ''
        if [ -d ".venv" ] && [ -z "''${VIRTUAL_ENV:-}" ]; then
          echo "==> Activating project-local virtual environment (./.venv)..."
          source .venv/bin/activate
        fi
      '';
    in
    {
      inherit
        constraintsFile
        initVenvScript
        commonPackages
        commonEnv
        commonLdLibraryPath
        venvActivationHook
        rocmPkg
        torchVersion
        tritonVersion
        ;
    };
in
{
  flake.lib.mkCommonRocm = mkCommonRocm;
}
