{
  lib,
  stdenvNoCC,
  fetchFromGitHub,
}:

stdenvNoCC.mkDerivation {
  pname = "antigravity-atom";
  version = "1.2.3-unstable-2026-12-06";

  src = fetchFromGitHub {
    owner = "Arnav8452";
    repo = "atom";
    rev = "ec22084653d239d4bb1f8e5b67390122021cd5cf";
    hash = "sha256-GDv0mOxqZFZcvaV+IMVsH/zLOfCRZ2I/8ptC526z1PQ=";
  };

  dontBuild = true;
  dontConfigure = true;

  patches = [ ./user-skins.patch ];

  postPatch = ''
    substituteInPlace atom_inject.js \
      --replace-fail 'const SIZE = { min: 72, max: 132, ofBar: 0.09 };' \
                     'const SIZE = { min: 96, max: 170, ofBar: 0.13 };'

    substituteInPlace atom_launch.py \
      --replace-fail 'def _launch_posix(binary: str, args: list[str]) -> tuple[subprocess.Popen, Cdp]:' \
        'def _launch_posix(binary: str, args: list[str]) -> tuple[subprocess.Popen, Cdp | WsCdp | None]:
        if os.environ.get("ATOM_DEVTOOLS", "").strip().lower() == "port":
            filtered = [a for a in args if not a.startswith("--remote-debugging-port")]
            port = _pick_free_port()
            app = subprocess.Popen([binary, f"--remote-debugging-port={port}", *filtered])
            ws_url = _discover_ws_url(port, app)
            return app, (ws_connect(ws_url) if ws_url else None)'
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p "$out"
    cp -r . "$out/"
    runHook postInstall
  '';

  meta = with lib; {
    description = "Pixel mascot for Google Antigravity and agy CLI with custom skins";
    homepage = "https://github.com/Arnav8452/atom";
    license = licenses.mit;
    platforms = platforms.all;
  };
}
