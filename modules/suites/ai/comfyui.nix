# Capability suite: ComfyUI on AMD TheRock (ROCm)
#
# Declarative ComfyUI backed by therock.lib.pytorchProject:
#   * Shares the host's exact /nix/store ROCm runtime (config.therock.gfx)
#   * Comfy Kitchen HIP INT8 Attention + Triton backend (+ AOTriton experimental SDPA fallback)
#   * Exposes `comfyui` CLI launcher + on-demand `comfyui.service` user unit
#     (never auto-started at boot; zero idle VRAM/CPU wakeups per ADR 0019)
{ ... }:

{
  flake.nixosModules.suite-ai-comfyui =
    {
      config,
      lib,
      pkgs,
      inputs,
      ...
    }:
    let
      cfg = config.suites.ai.comfyui;

      comfyuiSrc = pkgs.fetchFromGitHub {
        owner = "Comfy-Org";
        repo = "ComfyUI";
        tag = "v${cfg.version}";
        hash = "sha256-gZmw9PeNw3ciwHGnoBujQWaExzGykNFVaAlV6dIWyY4=";
      };

      comfyPythonOverlay =
        _final: prev:
        {
          comfy-kitchen = prev.comfy-kitchen.overrideAttrs (old: {
            dontStrip = true;
            preFixup = (old.preFixup or "") + ''
              addAutoPatchelfSearchPath ${config.therock.rock.core}/_rocm_sdk_core/lib
              addAutoPatchelfSearchPath ${config.therock.rock.core}/_rocm_sdk_core/lib/rocm_sysdeps/lib
              addAutoPatchelfSearchPath ${config.therock.rock.libraries}/_rocm_sdk_libraries/lib
            '';
          });
        }
        // lib.mapAttrs (
          _name: drv:
          drv.overrideAttrs (old: {
            pname = "therock-py-${old.pname}";
          })
        ) (lib.filterAttrs (n: _: lib.hasPrefix "rocm-" n) prev);

      comfyProject = inputs.therock.lib.pytorchProject {
        src = ../../../pkgs/comfyui;
        overlays = [ comfyPythonOverlay ] ++ cfg.pythonOverlays;
      };

      comfyVenv = comfyProject.lib.venv config.therock.gfx;

      linkCustomNodes = lib.concatStringsSep "\n" (
        lib.mapAttrsToList (
          name: path: "ln -sfn ${lib.escapeShellArg "${path}"} \"$base_dir/custom_nodes/${name}\"\n"
        ) cfg.customNodes
      );

      backendPort = cfg.port + 1;

      waitForComfy = pkgs.writeShellScript "wait-for-comfyui" ''
        for _ in $(seq 1 300); do
          if ${pkgs.curl}/bin/curl -s -f http://${cfg.listen}:${toString backendPort}/system_stats >/dev/null 2>&1; then
            exit 0
          fi
          sleep 0.2
        done
        exit 1
      '';

      comfyuiBin = pkgs.writeShellApplication {
        name = "comfyui";
        # stdenv.cc is required at runtime by Triton / torch.compile / comfy-kitchen
        runtimeInputs = [
          pkgs.stdenv.cc
          pkgs.ffmpeg
        ];
        text = ''
          export TORCH_ROCM_AOTRITON_ENABLE_EXPERIMENTAL=1
          base_dir="''${COMFYUI_BASE_DIR:-''${XDG_DATA_HOME:-$HOME/.local/share}/comfyui}"
          mkdir -p "$base_dir/custom_nodes"
          ${linkCustomNodes}
          exec ${comfyVenv}/bin/python ${comfyuiSrc}/main.py \
            --base-directory "$base_dir" \
            --listen ${lib.escapeShellArg cfg.listen} \
            --port ${toString cfg.port} \
            ${lib.escapeShellArgs (cfg.extraArgs ++ lib.optionals cfg.enableManager [ "--enable-manager" ])} \
            "$@"
        '';
      };

      comfyMcpBin = pkgs.writeShellApplication {
        name = "comfy-mcp";
        text = ''
          export PATH="${comfyVenv}/bin:$PATH"
          exec ${comfyVenv}/bin/comfy-mcp "$@"
        '';
      };
    in
    {
      options.suites.ai.comfyui = {
        enable = lib.mkEnableOption "ComfyUI declarative suite on TheRock ROCm" // {
          default = true;
        };

        version = lib.mkOption {
          type = lib.types.str;
          default = "0.50.0";
          description = "Pinned Comfy-Org/ComfyUI release version.";
        };

        listen = lib.mkOption {
          type = lib.types.str;
          default = "127.0.0.1";
          description = "Bind address for the ComfyUI server.";
        };

        port = lib.mkOption {
          type = lib.types.port;
          default = 8188;
          description = "Listen port for the ComfyUI server.";
        };

        extraArgs = lib.mkOption {
          type = lib.types.listOf lib.types.str;
          default = [
            "--use-ck-attention"
            "--enable-triton-backend"
            "--reserve-vram"
            "4.4"
            "--disable-smart-memory"
            "--disable-pinned-memory"
            "--cache-ram"
            "3"
            "6"
            "--bf16-vae"
            "--preview-method"
            "latent2rgb"
            "--disable-product-tips"
          ];
          description = "Default CLI flags passed to ComfyUI main.py.";
        };

        enableManager = lib.mkEnableOption "ComfyUI-Manager (install/update/remove custom nodes)" // {
          default = true;
        };

        customNodes = lib.mkOption {
          type = lib.types.attrsOf lib.types.path;
          default = { };
          description = "Declarative custom nodes symlinked into <base-directory>/custom_nodes/<name>.";
        };

        pythonOverlays = lib.mkOption {
          type = lib.types.listOf (lib.types.functionTo (lib.types.functionTo lib.types.attrs));
          default = [ ];
          description = "Extra pyproject.nix overlays applied to the ComfyUI venv after the therock swap.";
        };

        package = lib.mkOption {
          type = lib.types.package;
          default = comfyuiBin;
          readOnly = true;
          description = "The wrapped comfyui launcher package.";
        };
      };

      config = lib.mkIf cfg.enable {
        assertions = [
          {
            assertion = config.therock.enable or false;
            message = "suites.ai.comfyui needs ROCm: enable suites.ai.rocm.";
          }
        ];

        # Installed in home.packages (still on PATH as `comfyui`) alongside the
        # on-demand user service. Keeps pytorchProject's rocm-sdk-* placeholder
        # stubs out of system-path so therock.exclusive stays enabled.
        # Intentionally not WantedBy default.target to avoid idle VRAM/power draw.
        home-manager.sharedModules = [
          (
            hmArgs:
            let
              hmConfig = hmArgs.config;
              comfyDataDir = "${hmConfig.xdg.dataHome}/comfyui";
            in
            {
              home.packages = [
                comfyuiBin
                comfyMcpBin
              ];

              home.file."ComfyUI".source = hmConfig.lib.file.mkOutOfStoreSymlink comfyDataDir;

              home.activation.ensureComfyuiDir = hmArgs.lib.hm.dag.entryAfter [ "writeBoundary" ] ''
                $DRY_RUN_CMD mkdir -p ${lib.escapeShellArg comfyDataDir}
              '';

              # Socket activation on cfg.port (default 8188) -> backendPort (8189).
              # Auto-wakes comfyui.service on first HTTP hit; no idle auto-stop so
              # unattended batch runs survive closing the tab. Stop via Service Deck.
              systemd.user.sockets.comfyui-proxy = {
                Unit = {
                  Description = "ComfyUI On-Demand Socket";
                };
                Socket = {
                  ListenStream = "${cfg.listen}:${toString cfg.port}";
                };
                Install = {
                  WantedBy = [ "sockets.target" ];
                };
              };

              systemd.user.services.comfyui-proxy = {
                Unit = {
                  Description = "ComfyUI Socket Proxy";
                  Requires = [ "comfyui.service" ];
                  After = [ "comfyui.service" ];
                  BindsTo = [ "comfyui.service" ];
                };
                Service = {
                  Type = "simple";
                  ExecStart = "${pkgs.systemd}/lib/systemd/systemd-socket-proxyd ${cfg.listen}:${toString backendPort}";
                };
              };

              systemd.user.services.comfyui = {
                Unit = {
                  Description = "ComfyUI — node-based diffusion UI (TheRock ROCm)";
                };
                Service = {
                  Type = "simple";
                  ExecStart = "${comfyuiBin}/bin/comfyui --port ${toString backendPort}";
                  ExecStartPost = "${waitForComfy}";
                  Restart = "on-failure";
                  RestartSec = 3;
                  Environment = [
                    "HF_HOME=%h/.cache/huggingface"
                    "TRITON_HOME=/tmp/triton"
                    "TRITON_CACHE_DIR=/tmp/triton"
                    "MIOPEN_USER_DB_PATH=/tmp/miopen"
                    "TORCH_HOME=/tmp/torch"
                    "XDG_CACHE_HOME=/tmp/cache"
                  ];
                  NoNewPrivileges = true;
                  PrivateTmp = true;
                  ProtectSystem = "strict";
                  ProtectHome = "tmpfs";
                  InaccessiblePaths = [
                    "-/persist"
                    "-/.snapshots"
                  ];
                  BindPaths = [
                    comfyDataDir
                    "-%h/.cache/huggingface"
                    "-%h/.local/share/rocm"
                  ];
                };
              };
            }
          )
        ];
      };
    };
}
