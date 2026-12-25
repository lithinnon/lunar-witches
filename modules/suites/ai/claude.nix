# Capability suite: Claude
{ inputs, ... }:

{
  flake.nixosModules.suite-ai-claude = { lib, pkgs, ... }: {
    home-manager.sharedModules = [
      (
        { config, osConfig, ... }:
        {
          home.packages = [
            inputs.claude-desktop.packages.${pkgs.stdenv.hostPlatform.system}.claude-desktop-fhs
            pkgs.claude-code
          ];

          # Relocate Claude config + .claude.json into ~/.config/claude so atomic renameSync()
          # works cleanly on a directory bind-mount under Stage-B impermanence (no EBUSY).
          home.sessionVariables.CLAUDE_CONFIG_DIR = "${config.xdg.configHome}/claude";

          xdg.desktopEntries.claude-code-url-handler = {
            name = "Claude Code URL Handler";
            comment = "Handle claude-cli:// deep links for Claude Code";
            exec = "${lib.getExe pkgs.claude-code} --handle-uri %u";
            noDisplay = true;
            type = "Application";
            mimeType = [ "x-scheme-handler/claude-cli" ];
          };

          programs.claude-code = {
            enable = true;
            package = null;
            mutableSettings = true;
            settings.disableDeepLinkRegistration = "disable";
            mcpServers = {
              nixos = {
                type = "stdio";
                command = "mcp-nixos";
              };
              unity = {
                type = "stdio";
                command = "unity-mcp";
              };
            };
          };

          # Merge-per-skill symlinks into $CLAUDE_CONFIG_DIR/skills so Claude's own
          # `synced/` dir is preserved. Each links back to the read-only pools.
          # Link global CLAUDE.md out-of-store to ~/.agents/AGENTS.md.
          home.file =
            (lib.concatMapAttrs (
              _poolName:
              { pool, names }:
              builtins.listToAttrs (
                map (name: {
                  name = ".config/claude/skills/${name}";
                  value.source = "${pool}/skills/${name}";
                }) names
              )
            ) (osConfig.services.ai-skills.pools or { }))
            // {
              ".config/claude/CLAUDE.md".source =
                config.lib.file.mkOutOfStoreSymlink "${config.home.homeDirectory}/.agents/AGENTS.md";
            };
        }
      )
    ];
  };
}
