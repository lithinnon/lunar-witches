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
  wl-clipboard,
  wtype,
  libnotify,
}:

rustPlatform.buildRustPackage {
  pname = "symbols-menu";
  version = "0.2.0";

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
  WL_COPY_BIN = "${wl-clipboard}/bin/wl-copy";
  WL_PASTE_BIN = "${wl-clipboard}/bin/wl-paste";
  WTYPE_BIN = "${wtype}/bin/wtype";
  NOTIFY_BIN = "${libnotify}/bin/notify-send";

  meta = {
    description = "Instant native Rust Wayland (wlr-layer-shell) + Cairo/Pango tabbed symbol picker with stay-open paste";
    platforms = lib.platforms.linux;
    mainProgram = "symbols-menu";
  };
}
