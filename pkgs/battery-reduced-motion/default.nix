{
  lib,
  stdenv,
  pkg-config,
  systemd,
  dconf,
}:

stdenv.mkDerivation {
  pname = "battery-reduced-motion";
  version = "0.1.0";

  dontUnpack = true;

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ systemd ];

  buildPhase = ''
    runHook preBuild
    $CC -O2 -Wall -Wextra -Werror \
      -DDCONF_BIN="\"${dconf}/bin/dconf\"" \
      ${./battery-reduced-motion.c} \
      $(pkg-config --cflags --libs libsystemd) \
      -o battery-reduced-motion
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    install -Dm755 battery-reduced-motion "$out/bin/battery-reduced-motion"
    runHook postInstall
  '';

  meta = {
    description = "Zero-polling UPower D-Bus daemon toggling system-wide prefers-reduced-motion and GTK animations on battery";
    platforms = lib.platforms.linux;
    mainProgram = "battery-reduced-motion";
  };
}
