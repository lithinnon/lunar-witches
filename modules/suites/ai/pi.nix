# Capability suite: Pi Coding Agent (pi.dev)
{ ... }:

{
  flake.nixosModules.suite-ai-pi =
    { lib, pkgs, ... }:
    let
      piExtensions = pkgs.callPackage ./pi-extensions { };
    in
    {
      home-manager.sharedModules = [
        (
          { config, osConfig, ... }:
          {
            programs.pi-coding-agent = {
              enable = true;
              package = pkgs.symlinkJoin {
                name = "pi-coding-agent-xdg-${pkgs.pi-coding-agent.version}";
                paths = [ pkgs.pi-coding-agent ];
                nativeBuildInputs = [ pkgs.makeWrapper ];
                postBuild = ''
                  wrapProgram $out/bin/pi \
                    --run 'export PI_CODING_AGENT_DIR="''${PI_CODING_AGENT_DIR:-$HOME/.config/pi/agent}"' \
                    --run 'export PI_CODING_AGENT_SESSION_DIR="''${PI_CODING_AGENT_SESSION_DIR:-$HOME/.local/state/pi/sessions}"' \
                    --run 'export CONTEXT_MODE_DIR="''${CONTEXT_MODE_DIR:-$HOME/.local/state/context-mode}"' \
                    --run 'if [ -f /run/secrets/brave_search_api_key ]; then export BRAVE_API_KEY="''${BRAVE_API_KEY:-$(cat /run/secrets/brave_search_api_key)}"; fi'
                '';
              };
              extraPackages = [
                pkgs.nodejs
                pkgs.bun
                pkgs.curl
                pkgs.git
                pkgs.keyutils
                pkgs.ffmpeg
                pkgs.yt-dlp
                pkgs.sqlite
                pkgs.xdg-utils
              ];
              configDir = "${config.xdg.configHome}/pi/agent";
              mutableSettings = false;
              settings = {
                extensions = [ "-builtin:mcp" ];
                packages = [
                  "${piExtensions}/lib/node_modules/pi-extensions/node_modules/pi-mcp-adapter"
                  "${piExtensions}/lib/node_modules/pi-extensions/node_modules/pi-web-access"
                  "${piExtensions}/lib/node_modules/pi-extensions/node_modules/pi-subagents"
                  "${piExtensions}/lib/node_modules/pi-extensions/node_modules/pi-context-mode"
                ];
              };
              models = {
                providers = {
                  local = {
                    name = "Local (Loom)";
                    baseUrl = "http://127.0.0.1:8080/v1";
                    api = "openai-completions";
                    apiKey = "local";
                    models = [
                      {
                        id = "coding/inkling-2-mini";
                        name = "Inkling-2-Mini";
                        reasoning = true;
                        thinkingLevelMap = {
                          off = "none";
                          minimal = "minimal";
                          low = "low";
                          medium = "medium";
                          high = "high";
                          xhigh = "xhigh";
                          max = "max";
                        };
                        input = [ "text" ];
                        contextWindow = 131072;
                        maxTokens = 32768;
                        cost = {
                          input = 0;
                          output = 0;
                          cacheRead = 0;
                          cacheWrite = 0;
                        };
                        compat = {
                          supportsStore = false;
                          supportsDeveloperRole = false;
                          supportsReasoningEffort = true;
                          thinkingFormat = "openai";
                          maxTokensField = "max_tokens";
                        };
                      }
                    ];
                  };
                };
              };
            };

            home.sessionVariables = {
              PI_CODING_AGENT_SESSION_DIR = "${config.xdg.stateHome}/pi/sessions";
              CONTEXT_MODE_DIR = "${config.xdg.stateHome}/context-mode";
              PI_OFFLINE = "1";
            };

            # Global Pi skills live in <configDir>/skills/
            # Symlink each skill folder individually from the shared skill pools so
            # <configDir>/skills/ remains a normal writable directory for custom skills.
            # Link global AGENTS.md out-of-store so edits apply immediately across harnesses.
            xdg.configFile =
              (lib.concatMapAttrs (
                _poolName:
                { pool, names }:
                builtins.listToAttrs (
                  map (name: {
                    name = "pi/agent/skills/${name}";
                    value.source = "${pool}/skills/${name}";
                  }) names
                )
              ) (osConfig.services.ai-skills.pools or { }))
              // {
                "pi/agent/AGENTS.md".source =
                  config.lib.file.mkOutOfStoreSymlink "${config.home.homeDirectory}/.agents/AGENTS.md";
              };
          }
        )
      ];
    };
}
