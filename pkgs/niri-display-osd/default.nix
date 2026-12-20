{
  lib,
  stdenvNoCC,
  python3,
  wrapGAppsHook4,
  gobject-introspection,
  gtk4,
  gtk4-layer-shell,
  niri,
  wl-mirror,
  procps,
  libnotify,
}:

let
  py = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenvNoCC.mkDerivation {
  pname = "niri-display-osd";
  version = "0.1.0";

  dontUnpack = true;

  nativeBuildInputs = [
    wrapGAppsHook4
    gobject-introspection
  ];

  buildInputs = [
    gtk4
    gtk4-layer-shell
    py
  ];

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/bin"
    substitute ${./niri-display-osd.py} "$out/bin/niri-display-osd" \
      --replace-fail "@PYTHON@" "${py}/bin/python3" \
      --replace-fail "@LAYER_SHELL_LIB@" "${gtk4-layer-shell}/lib/libgtk4-layer-shell.so" \
      --replace-fail "@NIRI@" "${niri}/bin/niri" \
      --replace-fail "@WL_MIRROR@" "${wl-mirror}/bin/wl-mirror" \
      --replace-fail "@PKILL@" "${procps}/bin/pkill" \
      --replace-fail "@NOTIFY_SEND@" "${libnotify}/bin/notify-send"
    chmod +x "$out/bin/niri-display-osd"
    runHook postInstall
  '';

  meta = {
    description = "Plasma-style clickable GTK4 display mode OSD (extend/mirror/external/internal) for Niri";
    platforms = lib.platforms.linux;
    mainProgram = "niri-display-osd";
  };
}
