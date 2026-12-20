{
  lib,
  stdenvNoCC,
  python3,
  wrapGAppsHook4,
  gobject-introspection,
  gtk4,
  gtk4-layer-shell,
  niri,
}:

let
  py = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenvNoCC.mkDerivation {
  pname = "niri-steam-hint";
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
    substitute ${./niri-steam-hint-toast.py} "$out/bin/niri-steam-hint-toast" \
      --replace-fail "@PYTHON@" "${py}/bin/python3" \
      --replace-fail "@LAYER_SHELL_LIB@" "${gtk4-layer-shell}/lib/libgtk4-layer-shell.so"
    substitute ${./niri-steam-hint.py} "$out/bin/niri-steam-hint" \
      --replace-fail "@PYTHON@" "${python3}/bin/python3" \
      --replace-fail "@NIRI@" "${niri}/bin/niri" \
      --replace-fail "@TOAST@" "$out/bin/niri-steam-hint-toast"
    chmod +x "$out/bin/niri-steam-hint-toast" "$out/bin/niri-steam-hint"
    runHook postInstall
  '';

  meta = {
    description = "Event-driven bottom-right Mod+W / Mod+Shift+F hint overlay for Steam games in Niri";
    platforms = lib.platforms.linux;
    mainProgram = "niri-steam-hint";
  };
}
