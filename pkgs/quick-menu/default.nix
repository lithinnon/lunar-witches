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
}:

rustPlatform.buildRustPackage {
  pname = "quick-menu";
  version = "0.4.0";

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

  meta = {
    description = "Instant native Rust Wayland (wlr-layer-shell) + Cairo/Pango Quick Menu & App Launcher for Niri";
    platforms = lib.platforms.linux;
    mainProgram = "quick-menu";
  };
}
