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
  pname = "quick-menu";
  version = "0.2.0";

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
    substitute ${./quick-menu.py} "$out/bin/quick-menu" \
      --replace-fail "@PYTHON@" "${py}/bin/python3" \
      --replace-fail "@LAYER_SHELL_LIB@" "${gtk4-layer-shell}/lib/libgtk4-layer-shell.so"
    chmod +x "$out/bin/quick-menu"
    runHook postInstall
  '';

  meta = {
    description = "Tabbed GTK4 layer-shell Quick Menu for toggles, overlays, power actions, and apps";
    platforms = lib.platforms.linux;
    mainProgram = "quick-menu";
  };
}
