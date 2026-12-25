{
  lib,
  craneLib,
  pkg-config,
  cairo,
  pango,
  glib,
  harfbuzz,
  libxkbcommon,
  wayland,
  python3,
  rofimoji,
  cliphist,
  wl-clipboard,
  wtype,
  libnotify,
  wireplumber,
  brightnessctl,
}:

let
  src = craneLib.cleanCargoSource ./.;

  commonArgs = {
    pname = "niri-menus";
    version = "0.6.0";
    inherit src;
    strictDeps = true;

    nativeBuildInputs = [
      pkg-config
    ];

    buildInputs = [
      cairo
      pango
      glib
      harfbuzz
      libxkbcommon
      wayland
    ];
  };

  # Dependency-only derivation cached in /nix/store across workspace .rs edits and runtime-path bumps.
  cargoArtifacts = craneLib.buildDepsOnly commonArgs;
in
craneLib.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;

    DATA_DIR = "${rofimoji}/lib/python${python3.pythonVersion}/site-packages/picker/data";
    CLIPHIST_BIN = "${cliphist}/bin/cliphist";
    WL_COPY_BIN = "${wl-clipboard}/bin/wl-copy";
    WL_PASTE_BIN = "${wl-clipboard}/bin/wl-paste";
    WTYPE_BIN = "${wtype}/bin/wtype";
    NOTIFY_BIN = "${libnotify}/bin/notify-send";
    WPCTL_BIN = "${wireplumber}/bin/wpctl";
    BRIGHTNESSCTL_BIN = "${brightnessctl}/bin/brightnessctl";

    meta = {
      description = "Instant native Rust Wayland (wlr-layer-shell) + Cairo/Pango overlays for Niri (quick-menu, cliphist-menu, symbols-menu, service-deck-menu, niri-dmenu, niri-osd)";
      platforms = lib.platforms.linux;
    };
  }
)
