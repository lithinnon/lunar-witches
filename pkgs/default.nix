{ self, ... }:

let
  inTreePackages = {
    acg-config-sync = ./acg-config-sync;
    mem-ttm = ./mem-ttm;
    asus-power-sync = ./asus-power-sync;
    sd-release = ./sd-release;
    service-deck-helper = ./service-deck-helper;
    service-deck-menu = ./service-deck-menu;
    cliphist-menu = ./cliphist-menu;
    quick-menu = ./quick-menu;
    symbols-menu = ./symbols-menu;
    browser-backup = ./browser-backup;
    niri-keydeck = ./niri-keydeck;
    niri-display-osd = ./niri-display-osd;
    niri-steam-hint = ./niri-steam-hint;
    plasma-widget-servicedeck = ./plasma-widget-servicedeck;
    radeon-developer-tool-suite = ./radeon-developer-tool-suite;
    tandem = ./tandem;
    antigravity-usage-monitor = ./antigravity-usage-monitor;
    antigravity-atom = ./antigravity-atom;
    antigravity-hub = ./antigravity-hub;
  };
in
{
  perSystem =
    { pkgs, ... }:
    {
      packages = (builtins.mapAttrs (_name: path: pkgs.callPackage path { }) inTreePackages) // {
        equibop = pkgs.callPackage ./equibop { };
      };
    };

  flake.overlays.default =
    final: prev:
    (builtins.mapAttrs (_name: path: final.callPackage path { }) inTreePackages)
    // {
      equibop = final.callPackage ./equibop { equibop = prev.equibop; };

      # Upstream nixpkgs unstable bumped mcp to 2.x where fastmcp-slim is marked broken.
      # Override fastmcp-slim with nixpkgs's backwards-compatible mcp_1 (1.29.0).
      pythonPackagesExtensions = prev.pythonPackagesExtensions ++ [
        (pyFinal: pyPrev: {
          fastmcp-slim = pyPrev.fastmcp-slim.override {
            mcp = pyFinal.mcp_1;
          };

          # primp vendored zstd-sys and aws-lc-sys require pkg-config, zstd, and aws-lc
          # under nixpkgs cargo-setup-hook defaults (ZSTD_SYS_USE_PKG_CONFIG=1, AWS_LC_SYS_USE_SYSTEM=1).
          primp = pyPrev.primp.overridePythonAttrs (old: {
            nativeBuildInputs = (old.nativeBuildInputs or [ ]) ++ [
              final.pkg-config
            ];
            buildInputs = (old.buildInputs or [ ]) ++ [
              final.zstd
              final.aws-lc
            ];
          });

          # chromadb rust bindings (sqlx-macros and tikv-jemalloc-sys) require sqlite and rust-jemalloc-sys
          # under nixpkgs cargo-setup-hook defaults (LIBSQLITE3_SYS_USE_PKG_CONFIG=1, JEMALLOC_OVERRIDE).
          chromadb = pyPrev.chromadb.overridePythonAttrs (old: {
            buildInputs = (old.buildInputs or [ ]) ++ [
              final.sqlite
              final.rust-jemalloc-sys
            ];
          });
        })
      ];
    };
}
