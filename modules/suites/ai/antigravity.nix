# Capability suite: Google Antigravity 2.0 & CLI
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
          '';
        };

      antigravityPkgs = inputs.antigravity-flake.packages.${pkgs.stdenv.hostPlatform.system};

      google-antigravity-raw = wrapWithKeyringBypass {
        pkg = antigravityPkgs.antigravity;
        binName = "antigravity-app";
        extraArgs = ''--add-flags "--password-store=gnome-libsecret"'';
      };

      google-antigravity = pkgs.symlinkJoin {
        name = "antigravity-with-atom";
        paths = [ google-antigravity-raw ];
        buildInputs = [ pkgs.makeWrapper ];
        postBuild = ''
          rm "$out/bin/antigravity-app"
          makeWrapper "${pkgs.python3}/bin/python3" "$out/bin/antigravity-app" \
            --add-flags "${pkgs.antigravity-atom}/atom_launch.py" \
            --set ANTIGRAVITY_BIN "${google-antigravity-raw}/bin/antigravity-app" \
            --set ATOM_DEVTOOLS port

          if [ -e "$out/share/applications/antigravity-app.desktop" ]; then
            rm "$out/share/applications/antigravity-app.desktop"
            cp "${google-antigravity-raw}/share/applications/antigravity-app.desktop" \
              "$out/share/applications/antigravity-app.desktop"
            chmod u+w "$out/share/applications/antigravity-app.desktop"
            sed -i "s|^Exec=.*antigravity-app|Exec=$out/bin/antigravity-app|" \
              "$out/share/applications/antigravity-app.desktop"
          fi
        '';
      };

      google-antigravity-ide = wrapWithKeyringBypass {
        pkg = antigravityPkgs.antigravity-ide;
        binName = "antigravity-ide";
        extraArgs = ''--add-flags "--password-store=gnome-libsecret"'';
      };

      google-antigravity-cli = wrapWithKeyringBypass {
        pkg = antigravityPkgs.antigravity-cli;
        binName = "agy";
      };
    in
    {
      environment.sessionVariables = {
        AGY_CLI_HIDE_ACCOUNT_INFO = "1";
      };

      environment.systemPackages = [
        google-antigravity
        google-antigravity-ide
        google-antigravity-cli
        pkgs.mcp-nixos
        pkgs.nodejs
      ];

      # Global Antigravity skills & plugins live under ~/.gemini/config/.
      # Symlink each entry individually so ~/.gemini/config/{skills,plugins}/
      # remain normal writable directories for local agent customizations.
      home-manager.sharedModules = [
        (
          { osConfig, ... }:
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
              ".gemini/config/plugins/atom".source = pkgs.antigravity-atom;
            };
          }
        )
      ];
    };
}
