{
  lib,
  stdenvNoCC,
  python3,
  wrapGAppsHook4,
  gobject-introspection,
  gtk4,
  gtk4-layer-shell,
}:

let
  py = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenvNoCC.mkDerivation {
  pname = "niri-keydeck";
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
    substitute ${./niri-keydeck.py} "$out/bin/niri-keydeck" \
      --replace-fail "@PYTHON@" "${py}/bin/python3" \
      --replace-fail "@LAYER_SHELL_LIB@" "${gtk4-layer-shell}/lib/libgtk4-layer-shell.so"
    chmod +x "$out/bin/niri-keydeck"
    runHook postInstall
  '';

  meta = {
    description = "Tabbed bottom-anchored GTK4 layer-shell hotkey overlay reading Niri config.kdl";
    platforms = lib.platforms.linux;
    mainProgram = "niri-keydeck";
  };
}
