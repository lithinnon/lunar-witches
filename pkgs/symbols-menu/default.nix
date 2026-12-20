{
  lib,
  stdenvNoCC,
  python3,
  wrapGAppsHook4,
  gobject-introspection,
  gtk4,
  gtk4-layer-shell,
  rofimoji,
  wl-clipboard,
  wtype,
  libnotify,
}:

let
  py = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenvNoCC.mkDerivation {
  pname = "symbols-menu";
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
    substitute ${./symbols-menu.py} "$out/bin/symbols-menu" \
      --replace-fail "@PYTHON@" "${py}/bin/python3" \
      --replace-fail "@LAYER_SHELL_LIB@" "${gtk4-layer-shell}/lib/libgtk4-layer-shell.so" \
      --replace-fail "@DATA_DIR@" "${rofimoji}/lib/python${python3.pythonVersion}/site-packages/picker/data" \
      --replace-fail "@WL_COPY@" "${wl-clipboard}/bin/wl-copy" \
      --replace-fail "@WL_PASTE@" "${wl-clipboard}/bin/wl-paste" \
      --replace-fail "@WTYPE@" "${wtype}/bin/wtype" \
      --replace-fail "@NOTIFY@" "${libnotify}/bin/notify-send"
    chmod +x "$out/bin/symbols-menu"
    runHook postInstall
  '';

  meta = {
    description = "Tabbed GTK4 layer-shell symbol picker (Emoji, Kaomoji, Nerd Font, Math) with stay-open paste";
    platforms = lib.platforms.linux;
    mainProgram = "symbols-menu";
  };
}
