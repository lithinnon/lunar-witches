# User developer tools: VS Code, Antigravity IDE, Git, GPG, SSH, MCP servers
{
  pkgs,
  osConfig,
  config,
  lib,
  ...
}:

let
  # Shared configuration between VS Code and Antigravity IDE (Code-OSS derivative)
  commonEditorSettings = {
    "terminal.integrated.fontFamily" = "'JetBrainsMono Nerd Font Mono'";
    "terminal.integrated.fontSize" = 13;
    "terminal.integrated.cursorBlinking" = true;
    "terminal.integrated.enableImages" = true;
    "terminal.integrated.mouseWheelZoom" = true;
    "terminal.integrated.smoothScrolling" = true;
    "terminal.integrated.gpuAcceleration" = "off";
    "terminal.integrated.enableMultiLinePasteWarning" = "never";
    "editor.mouseWheelZoom" = true;
    "editor.formatOnSave" = true;
    "workbench.iconTheme" = "vscode-icons";
    "redhat.telemetry.enabled" = false;
    "cedtGrader.baseUrl" = "https://cedt-grader.nattee.net";
    "cedtGrader.panel.openOnStartup" = false;
    "claudeCode.hideOnboarding" = true;
    "claudeCode.preferredLocation" = "panel";
  };

  ideMcpConfig = builtins.toJSON {
    servers = {
      nixos = {
        type = "stdio";
        command = "mcp-nixos";
      };
      godot = {
        type = "stdio";
        command = "godot-mcp";
      };
      comfy = {
        type = "stdio";
        command = "comfy-mcp";
        env = {
          COMFYUI_URL = "http://127.0.0.1:8188";
        };
      };
    };
    inputs = [ ];
  };
in
{
  programs.vscode = {
    enable = true;
    mutableExtensionsDir = false;
    argvSettings = {
      "password-store" = "gnome-libsecret";
    };
    profiles.default = {
      userSettings = commonEditorSettings // {
        "files.autoSave" = "afterDelay";
        "chat.disableAIFeatures" = true;
        "workbench.settings.showAISearchToggle" = false;
        "godotTools.lsp.serverPort" = 6005;
        "godotTools.editorPath.godot4" = "${pkgs.godot_4}/bin/godot";
      };
      extensions = with pkgs.vscode-extensions; [
        mkhl.direnv
        divyanshuagrawal.competitive-programming-helper
        jnoortheen.nix-ide
        vscode-icons-team.vscode-icons
        usernamehw.errorlens
        llvm-vs-code-extensions.vscode-clangd
        tamasfe.even-better-toml
        fill-labs.dependi
        rust-lang.rust-analyzer
        myriad-dreamin.tinymist
        geequlim.godot-tools
        pkgs.vscode-marketplace.badvoic3.cedt-grader-submit
        # pkgs.vscode-marketplace.anthropic.claude-code
        pkgs.vscode-marketplace.piotrpalarz.vscode-gitignore-generator
      ];
    };
  };

  programs.ssh = {
    enable = true;
    enableDefaultConfig = false;
    includes = [
      "~/.ssh/config.d/*"
    ];
    settings = {
      "*" = {
        AddKeysToAgent = "yes";
        IdentityFile = [
          "~/.ssh/id_ed25519_sk"
          "~/.ssh/id_ed25519"
        ];
      };
    };
  };

  programs.git = {
    enable = true;
    lfs.enable = true;
    ignores = [
      ".direnv"
    ];
    signing = {
      format = "ssh";
      key = "~/.ssh/id_ed25519_sk.pub";
      signByDefault = true;
    };
    settings = {
      user = {
        name = "lithinnon";
        email = "49898465+lithinnon@users.noreply.github.com";
      };
      gpg.ssh = {
        allowedSignersFile = "~/.ssh/allowed_signers";
      };
      init.defaultBranch = "master";
      safe.directory = "*";
      lfs = {
        concurrenttransfers = 8;
      };
      "lfs \"customtransfer.xet\"" = {
        path = "git-xet";
        args = "transfer";
        concurrent = true;
      };
    };
  };

  programs.gh = {
    enable = true;
    settings = {
      git_protocol = "ssh";
      prompt = "enabled";
    };
  };

  programs.direnv = {
    enable = true;
    nix-direnv.enable = true;
  };

  services.gpg-agent.enable = false;

  # Cross-harness agent-skills CLI (SKILL.md installer) — nixpkgs `skills`
  # (vercel-labs/skills): `skills add owner/repo`, `skills use`, `skills init`.
  # kondo: prompts before deleting build artifacts (target/, node_modules/, …);
  # it does not handle Nix — `result`/`.direnv` GC roots are left to `nh clean`.
  home.packages = with pkgs; [
    git-xet
    kondo
    skills
  ];

  # MCP server registry at ~/.config/mcp/mcp.json — the "generic global"
  # source read by pi's mcp-adapter (and other MCP-aware clients). The
  # `mcp-nixos` binary ships via suite-ai-antigravity (pkgs.mcp-nixos),
  # `godot-mcp` ships via suite-development-gamedev (pkgs.godot-mcp), and
  # `comfy-mcp` ships via suite-ai-comfyui (pkgs/comfyui uv2nix venv).
  # Declarative on purpose: the adapter's interactive setup panel resolves
  # symlinks before writing, so it cannot mutate this file — add servers here.
  home.file.".config/mcp/mcp.json".text = builtins.toJSON {
    mcpServers = {
      nixos.command = "mcp-nixos";
      godot.command = "godot-mcp";
      comfy = {
        command = "comfy-mcp";
        env.COMFYUI_URL = "http://127.0.0.1:8188";
      };
    };
  };

  # Declarative MCP registry for VS Code and Antigravity IDE
  home.file.".config/Code/User/mcp.json".text = ideMcpConfig;
  home.file.".antigravity-ide/User/mcp.json".text = ideMcpConfig;

  # Antigravity IDE declarative settings & shared extensions symlink
  home.file.".antigravity-ide/User/settings.json".text = builtins.toJSON (
    commonEditorSettings
    // (lib.optionalAttrs (config.programs.vscode.profiles.default.userSettings ? "cedtGrader.username")
      {
        "cedtGrader.username" = config.programs.vscode.profiles.default.userSettings."cedtGrader.username";
      }
    )
    // {
      "files.autoSave" = "off";
    }
  );

  # VS Code occasionally replaces ~/.vscode/argv.json with a regular file;
  # force-overwrite so repeated switches don't collide with *.backup.
  home.file.".vscode/argv.json".force = true;

  home.file.".antigravity-ide/extensions".source =
    config.lib.file.mkOutOfStoreSymlink "${config.home.homeDirectory}/.vscode/extensions";
}
