# Capability suite: Local LLM inference (AMD Loom + llama-swap)
#
# Manages local inference infrastructure:
#   * AMD Loom (`loom-serve`) spawned on demand by llama-swap
#   * llama-swap user service running on 127.0.0.1:8080
#   * On-demand model lifecycle with idle TTL and mutual-exclusion groups
#   * hf CLI (huggingface-hub) for pulling models and datasets
{ ... }:

{
  flake.nixosModules.suite-ai-local =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      cfg = config.suites.ai.local;

      # Nix value → YAML converter (pkgs.formats.yaml standard, remarshal-backed)
      llamaSwapFormat = pkgs.formats.yaml { };

      # Reusable command generator for loom-serve instances under llama-swap.
      mkLoomCmd =
        {
          modelPath,
          preset ? null,
          device ? config.services.loom.serve.device,
          memoryBytes ? null,
          bindHost ? "127.0.0.1",
          port ? "\${PORT}",
          extraFlags ? [ ],
        }:
        let
          flags =
            lib.filter (f: f != null) [
              "--model=${modelPath}"
              (if preset != null then "--preset=${preset}" else null)
              (if device != null then "'--device=${device}'" else null)
              (if memoryBytes != null then "--memory_bytes=${toString memoryBytes}" else null)
              "--listen=${bindHost}:${port}"
            ]
            ++ extraFlags;
        in
        ''
          ${config.services.loom.package}/bin/loom-serve \
              ${lib.concatStringsSep " \\\n    " flags}
        '';
    in
    {
      options.suites.ai.local = {
        enable = lib.mkEnableOption "Local LLM inference suite (AMD Loom + llama-swap)" // {
          default = true;
        };

        models = lib.mkOption {
          description = "Declarative Loom model catalog generating llama-swap.yml.";
          type = lib.types.attrsOf (
            lib.types.submodule (
              { ... }:
              {
                options = {
                  target = lib.mkOption {
                    type = lib.types.str;
                    description = "Loom model ID from model.json (used as llama-swap useModelName).";
                  };

                  modelPath = lib.mkOption {
                    type = lib.types.str;
                    description = "Path to the Loom model directory or model.json card.";
                  };

                  preset = lib.mkOption {
                    type = lib.types.nullOr lib.types.str;
                    default = null;
                    description = "Named preset in the Loom model card.";
                  };

                  device = lib.mkOption {
                    type = lib.types.nullOr lib.types.str;
                    default = config.services.loom.serve.device;
                    description = "Loom device URI (defaults to services.loom.serve.device).";
                  };

                  memoryBytes = lib.mkOption {
                    type = lib.types.nullOr lib.types.int;
                    default = null;
                    description = "Shared elastic physical-backing memory budget in bytes (--memory_bytes).";
                  };

                  checkEndpoint = lib.mkOption {
                    type = lib.types.str;
                    default = "/readyz";
                    description = "Health check endpoint for llama-swap.";
                  };

                  ttl = lib.mkOption {
                    type = lib.types.int;
                    default = 1200;
                    description = "Idle time-to-live in seconds before unloading from GPU.";
                  };

                  group = lib.mkOption {
                    type = lib.types.enum [
                      "generative"
                      "embeddings"
                    ];
                    default = "generative";
                    description = "Llama-swap mutual exclusion group.";
                  };

                  env = lib.mkOption {
                    type = lib.types.listOf lib.types.str;
                    default = [ ];
                    description = "Environment variables for the loom-serve process.";
                  };

                  extraFlags = lib.mkOption {
                    type = lib.types.listOf lib.types.str;
                    default = [ ];
                    description = "Extra CLI flags passed to loom-serve.";
                  };
                };
              }
            )
          );
          default = {
            "coding/inkling-2-mini" = {
              target = "Inkling-2-Mini";
              modelPath = "/home/nnon/.local/share/loom/models/inkling-2-mini-loom";
              preset = "chat-16gb";
              device = "amdgpu://?completion_spin_ns=4294967295";
              memoryBytes = 20500000000;
              group = "generative";
              ttl = 1200;
            };
          };
        };
      };

      config = lib.mkIf cfg.enable {
        assertions = [
          {
            assertion = config.services.loom.enable or false;
            message = "suites.ai.local requires AMD Loom: enable suite-ai-loom / services.loom.";
          }
        ];

        environment.systemPackages = [
          pkgs.python314Packages.huggingface-hub
          pkgs.llama-swap
        ];

        home-manager.sharedModules = [
          (
            let
              llamaSwapConfig =
                let
                  compiledModels = lib.mapAttrs (
                    alias: m:
                    let
                      metadata = lib.filterAttrs (_k: v: v != null && v != { }) {
                        backend = "loom";
                        group = m.group;
                        ttl = m.ttl;
                        preset = m.preset;
                        memory_bytes = m.memoryBytes;
                      };
                    in
                    {
                      ttl = m.ttl;
                      useModelName = m.target;
                      checkEndpoint = m.checkEndpoint;
                      cmd = mkLoomCmd {
                        inherit (m)
                          modelPath
                          preset
                          device
                          memoryBytes
                          extraFlags
                          ;
                      };
                    }
                    // lib.optionalAttrs (metadata != { }) { inherit metadata; }
                    // lib.optionalAttrs (m.env != [ ]) { inherit (m) env; }
                  ) cfg.models;

                  generativeMembers = lib.mapAttrsToList (alias: _m: alias) (
                    lib.filterAttrs (_alias: m: m.group == "generative") cfg.models
                  );
                  embeddingsMembers = lib.mapAttrsToList (alias: _m: alias) (
                    lib.filterAttrs (_alias: m: m.group == "embeddings") cfg.models
                  );
                  compiledGroups =
                    lib.optionalAttrs (generativeMembers != [ ]) {
                      generative = {
                        swap = true;
                        exclusive = true;
                        members = generativeMembers;
                      };
                    }
                    // lib.optionalAttrs (embeddingsMembers != [ ]) {
                      embeddings = {
                        swap = false;
                        exclusive = false;
                        members = embeddingsMembers;
                      };
                    };
                in
                llamaSwapFormat.generate "llama-swap.yml" (
                  {
                    models = compiledModels;
                  }
                  // lib.optionalAttrs (compiledGroups != { }) { groups = compiledGroups; }
                );
            in
            {
              xdg.configFile."llama-swap.yml".source = llamaSwapConfig;

              # User-level proxy service. Loopback-only: local clients (SillyTavern,
              # coding agents, CLI) reach it on 127.0.0.1:8080.
              systemd.user.services.llama-swap = {
                Unit = {
                  Description = "llama-swap — on-demand model swapping proxy";
                  X-Restart-Triggers = [ "${llamaSwapConfig}" ];
                };
                Service = {
                  Type = "simple";
                  ExecStart = "${pkgs.llama-swap}/bin/llama-swap -config %h/.config/llama-swap.yml -listen 127.0.0.1:8080";
                  Restart = "on-failure";
                  RestartSec = 2;
                };
                Install = {
                  WantedBy = [ "default.target" ];
                };
              };
            }
          )
        ];
      };
    };
}
