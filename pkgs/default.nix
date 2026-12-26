{ inputs, ... }:

let
  inTreePackages = {
    acg-config-sync = ./acg-config-sync;
    agent-memory = ./agent-memory;
    mem-ttm = ./mem-ttm;
    asus-power-sync = ./asus-power-sync;
    sd-release = ./sd-release;
    service-deck-helper = ./service-deck-helper;
    niri-menus = ./niri-menus;
    browser-backup = ./browser-backup;
    niri-keydeck = ./niri-keydeck;
    niri-display-osd = ./niri-display-osd;
    niri-steam-hint = ./niri-steam-hint;
    radeon-developer-tool-suite = ./radeon-developer-tool-suite;
    tandem = ./tandem;
    antigravity-usage-monitor = ./antigravity-usage-monitor;
    dsh-web-search-brave = ./dsh-web-search-brave;
  };
in
{
  perSystem =
    { pkgs, ... }:
    let
      pkgsWithCrane = pkgs.extend (_: prev: { craneLib = inputs.crane.mkLib prev; });
    in
    {
      packages = (builtins.mapAttrs (_name: path: pkgsWithCrane.callPackage path { }) inTreePackages) // {
        equibop = pkgsWithCrane.callPackage ./equibop { };
      };
    };

  flake.overlays.default =
    final: prev:
    {
      craneLib = inputs.crane.mkLib prev;
    }
    // (builtins.mapAttrs (_name: path: final.callPackage path { }) inTreePackages)
    // {
      equibop = final.callPackage ./equibop { equibop = prev.equibop; };
      # Upstream Clang 22/23 fixes missing from nixpkgs gnustep-base 1.29.0
      # (breaks unar -> patool -> bottles):
      # - gnustep/libs-base#589: -fconstant-string-class configure probe type cast
      # - gnustep/libs-base#809: invalid __block on Objective-C ivar
      gnustep-base = prev.gnustep-base.overrideAttrs (old: {
        patches = (old.patches or [ ]) ++ [
          (prev.fetchpatch {
            url = "https://github.com/gnustep/libs-base/commit/bace6f54fd5fb882cb3adc79c87cc82d5c6d9c70.patch";
            hash = "sha256-LyhcG382BTf09zwGP3g2/r7idQp4SUiBrZGC1NXuaJE=";
          })
          (prev.fetchpatch {
            url = "https://github.com/gnustep/libs-base/commit/4a61eee44f537e5f83f68d447c29a6e5b6e40fdc.patch";
            hash = "sha256-5V4hxEth1YzVMYcV8vZa6FGin+6rIYP/lJVW/+UiknE=";
          })
        ];
      });
      # Upstream mcp_1 added optional `issuer: None` to OAuthClientInformationFull,
      # tripping fastmcp 3.4.7's inline snapshot in test_storage_data_structure.
      mcp-nixos = prev.mcp-nixos.override {
        python3Packages = prev.python3Packages.overrideScope (
          _: pyPrev: {
            fastmcp = pyPrev.fastmcp.overridePythonAttrs (old: {
              postPatch = (old.postPatch or "") + ''
                substituteInPlace tests/server/auth/test_oauth_proxy_storage.py \
                  --replace-fail '"cimd_fetched_at": None,' '"cimd_fetched_at": None, "issuer": None,'
              '';
            });
          }
        );
      };
    };
}
