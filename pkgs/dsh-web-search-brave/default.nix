{
  lib,
  stdenvNoCC,
  nodejs,
}:

stdenvNoCC.mkDerivation {
  pname = "dsh-web-search-brave";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./index.js
      ./package.json
      ./cordis.patch.yml
      ./test.mjs
    ];
  };

  nativeCheckInputs = [ nodejs ];
  doCheck = true;

  checkPhase = ''
    runHook preCheck
    node --test test.mjs
    runHook postCheck
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p $out/lib/dsh-web-search-brave
    install -Dm644 package.json $out/lib/dsh-web-search-brave/package.json
    install -Dm644 cordis.patch.yml $out/lib/dsh-web-search-brave/cordis.patch.yml
    install -Dm644 index.js $out/lib/dsh-web-search-brave/index.js
    runHook postInstall
  '';

  meta = {
    description = "Brave Search API (Web Search and LLM Context) plugin for DeepSeek Harness (dsh)";
    license = lib.licenses.mit;
    platforms = lib.platforms.all;
  };
}
