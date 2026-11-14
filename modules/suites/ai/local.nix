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

      # Reusable command generator for hipfire serve instances under llama-swap.
      # Covers all native hipfire serve flags and lifecycle settings.
      mkHipfireCmd =
        {
          model,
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
          flags =
            lib.filter (f: f != null) [
              "--model ${model}"
              (if maxSeq != null then "--max-seq ${toString maxSeq}" else null)
              (if kvMode != null then "--kv-mode ${kvMode}" else null)
              (if kvK != null then "--kv-k ${kvK}" else null)
              (if kvV != null then "--kv-v ${kvV}" else null)
              (if kvBackend != null then "--kv-backend ${kvBackend}" else null)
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
          default = inputs.hipfire.packages.${pkgs.stdenv.hostPlatform.system}.default;
          description = "Configured hipfire package.";
        };
      };

      config = lib.mkIf cfg.enable {
        environment.systemPackages = [
          cfg.package
          pkgs.python314Packages.huggingface-hub
          pkgs.llama-swap
        ];

        home-manager.sharedModules = [
          {
            xdg.configFile."llama-swap.yml".source = llamaSwapFormat.generate "llama-swap.yml" ({
              models = {
                "creative/g4-meromero-26b-a4b-it-uncensored-heretic" = {
                  ttl = 1200; # 20 minutes
                  useModelName = "g4-meromero-26b-a4b-it-uncensored-heretic.mq4";
                  cmd = mkHipfireCmd {
                    model = "g4-meromero-26b-a4b-it-uncensored-heretic.mq4";
                    maxSeq = 32768; # 32k context
                  };
                };
                "coding/qwen3.8-27b" = {
                  ttl = 1200; # 20 minutes
                  useModelName = "qwen3.8:27b-mq3";
                  cmd = mkHipfireCmd {
                    model = "qwen3.8:27b-mq3";
                    maxSeq = 131072; # 128k context window
                    kvMode = "q8"; # explicit Q8 KV
                    spec = "dflash"; # DFlash speculative draft acceleration (~225-250 tok/s)
                  };
                };
                "vector/embeddinggemma-2" = {
                  ttl = 300; # 5 minutes
                  useModelName = "embeddinggemma-2.q8";
                  env = [
                    "HIPFIRE_LOCK_DIR=/tmp/hipfire-locks-embed"
                  ];
                  cmd = mkHipfireCmd {
                    model = "embeddinggemma-2.q8";
                    maxSeq = 8192;
                  };
                };
              };

              groups = {
                generative = {
                  swap = true;
                  exclusive = true;
                  members = [
                    "creative/g4-meromero-26b-a4b-it-uncensored-heretic"
                    "coding/qwen3.8-27b"
                  ];
                };
                embeddings = {
                  swap = false;
                  exclusive = false;
                  members = [
                    "vector/embeddinggemma-2"
                  ];
                };
              };
            });

            # Declarative per-model sampling and reasoning defaults for hipfire.
            # Authoritative server fallbacks when incoming requests omit specific fields.
            home.file.".hipfire/models.toml".source = hipfireTomlFormat.generate "models.toml" {
              schema_version = 1;
              models = {
                "g4-meromero-26b-a4b-it-uncensored-heretic.mq4".overrides = {
                  "generation.temperature" = 0.9;
                  "generation.top_p" = 0.95;
                  "generation.top_k" = 20;
                  "generation.min_p" = 0.05;
                  "generation.presence_penalty" = 0.2;
                  "generation.repeat_penalty" = 1.05;
                  "reasoning.mode" = "off";
                };
                "qwen3.8:27b-mq3".overrides = {
                  "generation.temperature" = 1.0;
                  "generation.top_p" = 0.95;
                  "generation.top_k" = 20;
                  "generation.min_p" = 0.0;
                  "generation.presence_penalty" = 0.0;
                  "generation.repeat_penalty" = 1.0;
                  "reasoning.mode" = "on";
                  "reasoning.effort" = "medium";
                  "reasoning.max_tokens" = 8192;
                };
              };
            };

            # User-level proxy service. Loopback-only: local clients (SillyTavern,
            # coding agents, CLI) reach it on 127.0.0.1:8080.
            systemd.user.services.llama-swap = {
              Unit = {
                Description = "llama-swap — on-demand model swapping proxy for hipfire";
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
