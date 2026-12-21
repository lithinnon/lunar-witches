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
  cliphist,
  wl-clipboard,
  libnotify,
}:

rustPlatform.buildRustPackage {
  pname = "cliphist-menu";
  version = "0.3.0";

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

  CLIPHIST_BIN = "${cliphist}/bin/cliphist";
  WL_COPY_BIN = "${wl-clipboard}/bin/wl-copy";
  WL_PASTE_BIN = "${wl-clipboard}/bin/wl-paste";
  NOTIFY_BIN = "${libnotify}/bin/notify-send";

  meta = {
    description = "Instant native Rust Wayland (wlr-layer-shell) + Cairo/Pango clipboard picker with pins and inline Manage mode";
    platforms = lib.platforms.linux;
    mainProgram = "cliphist-menu";
  };
}
