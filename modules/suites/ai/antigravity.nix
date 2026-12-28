# Capability suite: Google Antigravity (CLI & App)
{ inputs, ... }:

{
  flake.nixosModules.suite-ai-antigravity =
    { lib, pkgs, ... }:
    let
      wrapWithKeyringBypass =
        {
          pkg,
          binName,
          extraArgs ? "",
        }:
        pkgs.symlinkJoin {
          name = "${pkg.name or binName}-keyring-bypass";
          paths = [ pkg ];
          buildInputs = [ pkgs.makeWrapper ];
          postBuild = ''
            rm "$out/bin/${binName}"
            makeWrapper "${pkg}/bin/${binName}" "$out/bin/${binName}" \
              --set SSH_TTY /dev/null \
              ${extraArgs}

            if [ -d "$out/share/applications" ]; then
              for desktop in "$out/share/applications/"*.desktop; do
                [ -e "$desktop" ] || continue
                if grep -q "^Exec=.*${binName}" "$desktop"; then
                  real="$(readlink -f "$desktop")"
                  rm "$desktop"
                  cp "$real" "$desktop"
                  chmod u+w "$desktop"
                  sed -i "s|^Exec=.*${binName}|Exec=$out/bin/${binName}|" "$desktop"
                fi
              done
            fi
          '';
        };

      antigravityPkgs = inputs.antigravity-flake.packages.${pkgs.stdenv.hostPlatform.system};

      google-antigravity-cli = wrapWithKeyringBypass {
        pkg = antigravityPkgs.antigravity-cli;
        binName = "agy";
      };

      # Antigravity App (2.0 / Hub) wrapped with an Electron main-process powerMonitor
      # CSS guard (self-strips from NODE_OPTIONS before child spawns; zero app.asar patch).
      batteryGuard = ./scripts/antigravity-battery-guard.cjs;
      google-antigravity-app = pkgs.symlinkJoin {
        name = "${antigravityPkgs.antigravity.name}-battery-guard";
        paths = [ antigravityPkgs.antigravity ];
        nativeBuildInputs = [ pkgs.makeWrapper ];
        postBuild = ''
          rm "$out/bin/antigravity-app"
          makeWrapper "${antigravityPkgs.antigravity}/bin/antigravity-app" "$out/bin/antigravity-app" \
            --prefix NODE_OPTIONS " " "--require=${batteryGuard}"

          if [ -d "$out/share/applications" ]; then
            for desktop in "$out/share/applications/"*.desktop; do
              [ -e "$desktop" ] || continue
              if grep -q "^Exec=.*antigravity-app" "$desktop"; then
                real="$(readlink -f "$desktop")"
                rm "$desktop"
                cp "$real" "$desktop"
                chmod u+w "$desktop"
                sed -i "s|^Exec=.*antigravity-app|Exec=$out/bin/antigravity-app|" "$desktop"
              fi
            done
          fi
        '';
        meta = antigravityPkgs.antigravity.meta;
      };
    in
    {
      environment.sessionVariables = {
        AGY_CLI_HIDE_ACCOUNT_INFO = "1";
      };

      environment.systemPackages = [
        google-antigravity-cli
        google-antigravity-app
        pkgs.mcp-nixos
        pkgs.nodejs
      ];

      # Global Antigravity skills & plugins live under ~/.gemini/config/.
      # Symlink each entry individually so ~/.gemini/config/{skills,plugins}/
      # remain normal writable directories for local agent customizations.
      home-manager.sharedModules = [
        (
          { config, osConfig, ... }:
          let
            skillLinks = lib.concatMapAttrs (
              _poolName:
              { pool, names }:
              builtins.listToAttrs (
                map (name: {
                  name = ".gemini/config/skills/${name}";
                  value.source = "${pool}/skills/${name}";
                }) names
              )
            ) (osConfig.services.ai-skills.pools or { });
          in
          {
            home.file = skillLinks // {
              ".gemini/config/plugins/usage-monitor".source = pkgs.antigravity-usage-monitor;
            };

            # Declarative Remote Control + shared local CLI server daemon
            # (survives Stage-B impermanence and tracks flake store-path upgrades).
            systemd.user.services.antigravity-cli-daemon = {
              Unit = {
                Description = "Antigravity CLI Remote Control daemon";
                After = [ "network.target" ];
                StartLimitIntervalSec = 0;
              };

              Service = {
                Type = "simple";
                ExecStart = "${google-antigravity-cli}/bin/agy remote-control serve";
                Restart = "on-failure";
                RestartSec = "10s";
                RestartPreventExitStatus = 3;
                TimeoutStopSec = "30s";
                Environment = [
                  "PATH=/run/wrappers/bin:/etc/profiles/per-user/${config.home.username}/bin:/run/current-system/sw/bin:${config.home.homeDirectory}/.local/share/cargo/bin:${config.home.homeDirectory}/.local/bin"
                ];
              };
            };
          }
        )
      ];
    };
}
