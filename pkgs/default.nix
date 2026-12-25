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
    };
}
