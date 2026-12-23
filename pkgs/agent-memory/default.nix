{
  lib,
  stdenv,
  python3,
}:

stdenv.mkDerivation {
  pname = "agent-memory";
  version = "0.1.0";
  src = ./.;

  nativeBuildInputs = [ python3 ];

  dontBuild = true;

  installPhase = ''
    mkdir -p $out/bin
    cp mem.py $out/bin/mem
    chmod +x $out/bin/mem
    patchShebangs $out/bin/mem
  '';

  meta = with lib; {
    description = "Disposable SQLite FTS5 (porter + trigram) search CLI for plain-markdown agent memory";
    platforms = platforms.linux;
    mainProgram = "mem";
  };
}
