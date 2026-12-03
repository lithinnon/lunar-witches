{
  lib,
  stdenvNoCC,
  fetchzip,
}:

stdenvNoCC.mkDerivation rec {
  pname = "antigravity-usage-monitor";
  version = "1.5.8";

  src = fetchzip {
    url = "https://github.com/yuhuan-dev/antigravity-usage-monitor/releases/download/v${version}/usage-monitor.zip";
    hash = "sha256-qpGOguvOjmMGDcul/viE7RIEnoFE6ex2+cM+/GG53XQ=";
  };

  dontBuild = true;
  dontConfigure = true;

  # Upstream entrypoints compare `resolve(process.argv[1]) === fileURLToPath(import.meta.url)`.
  # When invoked through the Home Manager symlink (~/.gemini/config/plugins/usage-monitor),
  # `import.meta.url` resolves to /nix/store/... while `resolve(process.argv[1])` stays the
  # symlink path, causing the direct-entry guard to silently skip execution.
  postPatch = ''
    for f in \
      sidecars/panel/cli-statusline.mjs \
      sidecars/panel/mcp-entry.mjs \
      sidecars/panel/standalone.mjs \
      sidecars/panel/bridge-daemon.mjs \
      sidecars/panel/backend/account-switch-posix-worker.mjs
    do
      substituteInPlace "$f" \
        --replace-fail 'resolve(process.argv[1])' '((() => { try { return process.getBuiltinModule("node:fs").realpathSync(process.argv[1]); } catch { return resolve(process.argv[1]); } })())'
    done
  '';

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
