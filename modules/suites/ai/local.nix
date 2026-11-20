# Capability suite: Local LLM inference engines (hipfire on ROCm)
#
# Manages local inference infrastructure:
#   * hipfire (native RDNA/CDNA HIP inference engine)
#   * llama-swap user service running on 127.0.0.1:8080
#   * On-demand model lifecycle (spawning hipfire serve per model with idle TTL)
#   * hf CLI (huggingface-hub) for pulling models and datasets
{ ... }:

{
  flake.nixosModules.suite-ai-local =
    {
      config,
      lib,
      pkgs,
      inputs,
      ...
    }:
    let
      cfg = config.suites.ai.local;

      # Nix value → YAML converter (pkgs.formats.yaml standard, remarshal-backed)
      llamaSwapFormat = pkgs.formats.yaml { };
      hipfireTomlFormat = pkgs.formats.toml { };

      hipfireBase = inputs.hipfire.packages.${pkgs.stdenv.hostPlatform.system}.default;

      # hipfire compiles kernels with hipcc at runtime: the full shared SDK
      # (suites.ai.rocm / therock-nixos), not just the system runtime.
      rocmSdk = config.therock.rock.sdk;

      # Wrap hipfire-unwrapped and hipfire-daemon-unwrapped with our ROCm 10.2 (TheRock).
      # This removes nixpkgs's old ROCm 7.2.4 clr LD_LIBRARY_PATH wrapper and provides native
      # HIP 7.17 runtime and hipcc device compiler for Strix Halo.
      hipfireRocm10 = pkgs.symlinkJoin {
        name = "hipfire-${hipfireBase.version or "0.4.6"}-rocm10";
        paths = [ hipfireBase ];
        nativeBuildInputs = [ pkgs.makeWrapper ];
        postBuild = ''
          rm -f $out/bin/hipfire $out/bin/hipfire-daemon
          makeWrapper ${hipfireBase}/bin/hipfire-daemon-unwrapped $out/bin/hipfire-daemon \
            --set-default HIPFIRE_ROCM_PATH ${rocmSdk} \
            --prefix PATH : ${rocmSdk}/bin
          makeWrapper ${hipfireBase}/bin/hipfire-unwrapped $out/bin/hipfire \
            --set HIPFIRE_DAEMON_BIN $out/bin/hipfire-daemon \
            --set-default HIPFIRE_ROCM_PATH ${rocmSdk} \
            --prefix PATH : ${rocmSdk}/bin
        '';
      };

      # Reusable command generator for hipfire serve instances under llama-swap.
      # Covers all native hipfire serve flags and lifecycle settings.
      mkHipfireCmd =
        {
          model,
          group ? "generative",
          bindHost ? "127.0.0.1",
          port ? "\${PORT}",
          maxSeq ? null,
          kvMode ? null,
          kvK ? null,
          kvV ? null,
          kvBackend ? null,
          spec ? null, # off, auto, ngram, dflash, mtp, dspark
          vision ? null,
          idleTimeout ? null,
          tp ? null,
          continuousBatchSize ? null,
          swapHostBytes ? 0, # 0 disables host RAM tier, spilling directly to disk
          swapDiskBytes ? (48 * 1024 * 1024 * 1024), # 48 GiB disk spill ceiling for parked snapshots
          swapDir ? null, # null uses native default ($XDG_RUNTIME_DIR/hipfire/swap/<pid>)
          apiKeyFile ? null,
          ui ? false,
          noPrewarm ? false,
          extraFlags ? [ ],
        }:
        let
          effectiveKvBackend =
            if kvBackend != null then kvBackend else (if group == "generative" then "vmm" else null);
          flags =
            lib.filter (f: f != null) [
              "--model ${model}"
              (if maxSeq != null then "--max-seq ${toString maxSeq}" else null)
              (if kvMode != null then "--kv-mode ${kvMode}" else null)
              (if kvK != null then "--kv-k ${kvK}" else null)
              (if kvV != null then "--kv-v ${kvV}" else null)
              (if effectiveKvBackend != null then "--kv-backend ${effectiveKvBackend}" else null)
              (if spec != null then "--spec ${spec}" else null)
              (if vision != null then "--vision ${vision}" else null)
              (if idleTimeout != null then "--idle-timeout ${toString idleTimeout}" else null)
              (if tp != null then "--tp ${toString tp}" else null)
              (
                if continuousBatchSize != null then
                  "--continuous-batch-size ${toString continuousBatchSize}"
                else
                  null
              )
              (if swapHostBytes != null then "--swap-host-bytes ${toString swapHostBytes}" else null)
              (if swapDiskBytes != null then "--swap-disk-bytes ${toString swapDiskBytes}" else null)
              (if swapDir != null then "--swap-dir ${swapDir}" else null)
              (if apiKeyFile != null then "--api-key-file ${apiKeyFile}" else null)
              (if ui then "--ui" else null)
              (if noPrewarm then "--no-prewarm" else null)
            ]
            ++ extraFlags
            ++ [
              "${bindHost}:${port}"
            ];
        in
        ''
          ${cfg.package}/bin/hipfire serve \
              ${lib.concatStringsSep " \\\n    " flags}
        '';
    in
    {
      options.suites.ai.local = {
        enable = lib.mkEnableOption "Local LLM inference suite (hipfire on ROCm)" // {
          default = true;
        };

        package = lib.mkOption {
          type = lib.types.package;
          default = hipfireRocm10;
          description = "Configured hipfire package wrapped for ROCm 10.2 (TheRock, suites.ai.rocm.gfx).";
        };

        models = lib.mkOption {
          description = "Declarative model catalog generating llama-swap.yml and hipfire models.toml.";
          type = lib.types.attrsOf (
            lib.types.submodule (
              { ... }:
              {
                options = {
                  target = lib.mkOption {
                    type = lib.types.str;
                    description = "Hipfire target model file or registry tag (e.g. qwen3.8:27b-mq3).";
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
                    description = "Environment variables for the hipfire serve process.";
                  };

                  serve = {
                    maxSeq = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = null;
                      description = "Maximum context sequence length.";
                    };
                    kvMode = lib.mkOption {
                      type = lib.types.nullOr lib.types.str;
                      default = null;
                      description = "KV cache format (e.g. q8, fp16, fwht4).";
                    };
                    kvK = lib.mkOption {
                      type = lib.types.nullOr lib.types.str;
                      default = null;
                      description = "K cache quantization mode override.";
                    };
                    kvV = lib.mkOption {
                      type = lib.types.nullOr lib.types.str;
                      default = null;
                      description = "V cache quantization mode override.";
                    };
                    kvBackend = lib.mkOption {
                      type = lib.types.nullOr lib.types.str;
                      default = null;
                      description = "KV allocator backend (defaults to 'vmm' for generative models).";
                    };
                    spec = lib.mkOption {
                      type = lib.types.nullOr (
                        lib.types.enum [
                          "off"
                          "auto"
                          "ngram"
                          "dflash"
                          "mtp"
                          "dspark"
                        ]
                      );
                      default = null;
                      description = "Speculative decoding engine.";
                    };
                    vision = lib.mkOption {
                      type = lib.types.nullOr lib.types.str;
                      default = null;
                      description = "Vision encoder model/weights.";
                    };
                    idleTimeout = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = null;
                      description = "In-engine idle timeout in seconds.";
                    };
                    tp = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = null;
                      description = "Tensor parallelism count.";
                    };
                    continuousBatchSize = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = null;
                      description = "Continuous batching capacity.";
                    };
                    swapHostBytes = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = 0;
                      description = "Host RAM swap budget (0 spills directly to disk).";
                    };
                    swapDiskBytes = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = 48 * 1024 * 1024 * 1024;
                      description = "Disk swap budget in bytes (48 GiB default).";
                    };
                    swapDir = lib.mkOption {
                      type = lib.types.nullOr lib.types.str;
                      default = null;
                      description = "Explicit swap directory.";
                    };
                    apiKeyFile = lib.mkOption {
                      type = lib.types.nullOr lib.types.path;
                      default = null;
                      description = "API key file for endpoint authentication.";
                    };
                    ui = lib.mkOption {
                      type = lib.types.bool;
                      default = false;
                      description = "Enable built-in web UI on hipfire serve.";
                    };
                    noPrewarm = lib.mkOption {
                      type = lib.types.bool;
                      default = false;
                      description = "Disable warmup runs on model load.";
                    };
                    extraFlags = lib.mkOption {
                      type = lib.types.listOf lib.types.str;
                      default = [ ];
                      description = "Extra CLI flags passed to hipfire serve.";
                    };
                  };

                  sampling = {
                    temperature = lib.mkOption {
                      type = lib.types.nullOr lib.types.float;
                      default = null;
                      description = "Sampling temperature.";
                    };
                    top_p = lib.mkOption {
                      type = lib.types.nullOr lib.types.float;
                      default = null;
                      description = "Nucleus sampling top_p.";
                    };
                    top_k = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = null;
                      description = "Top_k truncation.";
                    };
                    min_p = lib.mkOption {
                      type = lib.types.nullOr lib.types.float;
                      default = null;
                      description = "Minimum probability threshold min_p.";
                    };
                    presence_penalty = lib.mkOption {
                      type = lib.types.nullOr lib.types.float;
                      default = null;
                      description = "Presence penalty.";
                    };
                    repeat_penalty = lib.mkOption {
                      type = lib.types.nullOr lib.types.float;
                      default = null;
                      description = "Repetition penalty.";
                    };
                  };

                  reasoning = {
                    mode = lib.mkOption {
                      type = lib.types.nullOr (
                        lib.types.enum [
                          "on"
                          "off"
                          "auto"
                        ]
                      );
                      default = null;
                      description = "Reasoning mode gate.";
                    };
                    effort = lib.mkOption {
                      type = lib.types.nullOr (
                        lib.types.enum [
                          "low"
                          "medium"
                          "high"
                          "max"
                        ]
                      );
                      default = null;
                      description = "Effort level for effort-native reasoning models.";
                    };
                    max_tokens = lib.mkOption {
                      type = lib.types.nullOr lib.types.int;
                      default = null;
                      description = "Maximum token cap for reasoning thoughts.";
                    };
                  };
                };
              }
            )
          );
          default = {
            "creative/g4-meromero-26b-a4b-it-uncensored-heretic" = {
              target = "g4-meromero-26b-a4b-it-uncensored-heretic.mq4";
              group = "generative";
              ttl = 1200;
              serve.maxSeq = 32768;
              sampling = {
                temperature = 0.9;
                top_p = 0.95;
                top_k = 20;
                min_p = 0.05;
                presence_penalty = 0.2;
                repeat_penalty = 1.05;
              };
              reasoning = {
                mode = "off";
              };
            };

            "coding/qwen3.8-27b" = {
              target = "qwen3.8:27b-mq3";
              group = "generative";
              ttl = 1200;
              serve = {
                maxSeq = 131072;
                kvMode = "q8";
                spec = "dflash";
              };
              sampling = {
                temperature = 1.0;
                top_p = 0.95;
                top_k = 20;
                min_p = 0.0;
                presence_penalty = 0.0;
                repeat_penalty = 1.0;
              };
              reasoning = {
                mode = "on";
                effort = "medium";
                max_tokens = 8192;
              };
            };

            "vector/embeddinggemma-2" = {
              target = "embeddinggemma-2.q8";
              group = "embeddings";
              ttl = 300;
              env = [
                "HIPFIRE_LOCK_DIR=/tmp/hipfire-locks-embed"
              ];
              serve.maxSeq = 8192;
            };
          };
        };
      };

      config = lib.mkIf cfg.enable {
        assertions = [
          {
            assertion = config.therock.enable or false;
            message = "suites.ai.local (hipfire) needs ROCm: enable suites.ai.rocm.";
          }
        ];

        environment.systemPackages = [
          cfg.package
          pkgs.python314Packages.huggingface-hub
          pkgs.llama-swap
        ];

        home-manager.sharedModules = [
          {
            xdg.configFile."llama-swap.yml".source =
              let
                compiledModels = lib.mapAttrs (
                  alias: m:
                  let
                    metadata = lib.filterAttrs (_k: v: v != null && v != { }) {
                      group = m.group;
                      ttl = m.ttl;
                      context_length = m.serve.maxSeq;
                      kv_mode = m.serve.kvMode;
                      kv_backend =
                        if m.serve.kvBackend != null then
                          m.serve.kvBackend
                        else
                          (if m.group == "generative" then "vmm" else null);
                      spec = m.serve.spec;
                      sampling = lib.filterAttrs (_k: v: v != null) m.sampling;
                      reasoning = lib.filterAttrs (_k: v: v != null) m.reasoning;
                    };
                  in
                  {
                    ttl = m.ttl;
                    useModelName = m.target;
                    cmd = mkHipfireCmd (
                      {
                        model = m.target;
                        group = m.group;
                      }
                      // m.serve
                    );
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
              in
              llamaSwapFormat.generate "llama-swap.yml" {
                models = compiledModels;
                groups = {
                  generative = {
                    swap = true;
                    exclusive = true;
                    members = generativeMembers;
                  };
                  embeddings = {
                    swap = false;
                    exclusive = false;
                    members = embeddingsMembers;
                  };
                };
              };

            # Declarative per-model sampling and reasoning defaults for hipfire.
            # Authoritative server fallbacks compiled from cfg.models.
            home.file.".hipfire/models.toml".source =
              let
                modelEntries = lib.listToAttrs (
                  lib.concatMap (
                    m:
                    let
                      samplingOverrides = lib.mapAttrs' (k: v: lib.nameValuePair "generation.${k}" v) (
                        lib.filterAttrs (_k: v: v != null) m.sampling
                      );
                      reasoningOverrides = lib.mapAttrs' (k: v: lib.nameValuePair "reasoning.${k}" v) (
                        lib.filterAttrs (_k: v: v != null) m.reasoning
                      );
                      overrides = samplingOverrides // reasoningOverrides;
                    in
                    if overrides != { } then
                      [
                        (lib.nameValuePair m.target { inherit overrides; })
                      ]
                    else
                      [ ]
                  ) (builtins.attrValues cfg.models)
                );
              in
              hipfireTomlFormat.generate "models.toml" {
                schema_version = 1;
                models = modelEntries;
              };

            # User-level proxy service. Loopback-only: local clients (SillyTavern,
            # coding agents, CLI) reach it on 127.0.0.1:8080.
            systemd.user.services.llama-swap = {
              Unit = {
                Description = "llama-swap — on-demand model swapping proxy";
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
        ];
      };
    };
}
