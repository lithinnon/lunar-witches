{
  lib,
  rustPlatform,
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

rustPlatform.buildRustPackage {
  pname = "niri-menus";
  version = "0.6.0";

  src = lib.cleanSourceWith {
    src = ./.;
    filter =
      path: type:
      let
        name = baseNameOf (toString path);
      in
      name != "target" && (lib.cleanSourceFilter path type);
  };

  cargoLock.lockFile = ./Cargo.lock;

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
