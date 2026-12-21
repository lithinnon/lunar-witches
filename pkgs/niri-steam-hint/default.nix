{
  lib,
  stdenv,
  rustc,
  python3,
  wrapGAppsHook4,
  gobject-introspection,
  gtk4,
  gtk4-layer-shell,
}:

let
  py = python3.withPackages (ps: [ ps.pygobject3 ]);
in
stdenv.mkDerivation {
  pname = "niri-steam-hint";
  version = "0.2.0";

  dontUnpack = true;
  dontWrapGApps = true;

  nativeBuildInputs = [
    rustc
    wrapGAppsHook4
    gobject-introspection
  ];

  buildInputs = [
    gtk4
    gtk4-layer-shell
    py
  ];

  buildPhase = ''
    runHook preBuild
    TOAST_BIN="$out/bin/niri-steam-hint-toast" \
      rustc --edition=2024 -C opt-level=3 -C lto=thin -C panic=abort -C strip=symbols \
      ${./niri-steam-hint.rs} -o niri-steam-hint
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/bin"
    install -m 755 niri-steam-hint "$out/bin/niri-steam-hint"
    substitute ${./niri-steam-hint-toast.py} "$out/bin/niri-steam-hint-toast" \
      --replace-fail "@PYTHON@" "${py}/bin/python3" \
      --replace-fail "@LAYER_SHELL_LIB@" "${gtk4-layer-shell}/lib/libgtk4-layer-shell.so"
    chmod +x "$out/bin/niri-steam-hint-toast"
    runHook postInstall
  '';

  postFixup = ''
    wrapGApp "$out/bin/niri-steam-hint-toast"
  '';

  meta = {
    description = "Event-driven bottom-right Mod+W / Mod+Shift+F hint overlay for Steam games in Niri";
    platforms = lib.platforms.linux;
    mainProgram = "niri-steam-hint";
  };
}
