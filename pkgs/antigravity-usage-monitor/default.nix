{
  lib,
  stdenvNoCC,
  fetchzip,
}:

stdenvNoCC.mkDerivation rec {
  pname = "antigravity-usage-monitor";
  version = "1.6.6";

  src = fetchzip {
    url = "https://github.com/yuhuan-dev/antigravity-usage-monitor/releases/download/v${version}/usage-monitor.zip";
    hash = "sha256-+tuMipHSyMlKW+17kcgqZEop06TWPvMe3JuVd53wwVg=";
  };

  dontBuild = true;
  dontConfigure = true;

  installPhase = ''
    runHook preInstall
    mkdir -p "$out"
    cp -r . "$out/"
    runHook postInstall
  '';

  meta = with lib; {
    description = "Local usage, speed, context, and quota monitor plugin for Google Antigravity";
    homepage = "https://github.com/yuhuan-dev/antigravity-usage-monitor";
    license = licenses.mit;
    platforms = platforms.all;
  };
}
