{
  lib,
  stdenvNoCC,
  python3,
  wrapGAppsHook4,
  gobject-introspection,
  gtk4,
  gtk4-layer-shell,
  cliphist,
  wl-clipboard,
  libnotify,
}:

let
  py = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenvNoCC.mkDerivation {
  pname = "cliphist-menu";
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
    substitute ${./cliphist-menu.py} "$out/bin/cliphist-menu" \
      --replace-fail "@PYTHON@" "${py}/bin/python3" \
      --replace-fail "@LAYER_SHELL_LIB@" "${gtk4-layer-shell}/lib/libgtk4-layer-shell.so" \
      --replace-fail "@CLIPHIST@" "${cliphist}/bin/cliphist" \
      --replace-fail "@WL_COPY@" "${wl-clipboard}/bin/wl-copy" \
      --replace-fail "@WL_PASTE@" "${wl-clipboard}/bin/wl-paste" \
      --replace-fail "@NOTIFY@" "${libnotify}/bin/notify-send"
    chmod +x "$out/bin/cliphist-menu"
    runHook postInstall
  '';

  meta = {
    description = "GTK4 layer-shell clipboard picker with pinned items and inline Manage mode";
    platforms = lib.platforms.linux;
    mainProgram = "cliphist-menu";
  };
}
