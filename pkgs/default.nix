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
    radeon-developer-tool-suite = ./radeon-developer-tool-suite;
    tandem = ./tandem;
    antigravity-usage-monitor = ./antigravity-usage-monitor;
    antigravity-atom = ./antigravity-atom;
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
    };
}
