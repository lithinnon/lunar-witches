# User shell and CLI environment: fish, bash, aliases, btop, fastfetch
{ config, ... }:

{
  home.sessionVariables = {
    NH_SUDO_ASKPASS = "/run/current-system/sw/bin/conduct";
    SSH_ASKPASS = "/run/current-system/sw/bin/conduct";
    SSH_ASKPASS_REQUIRE = "prefer";

    # Shared compiler cache for local Rust & CMake builds outside Nix (auto-exits after 10m idle)
    RUSTC_WRAPPER = "/run/current-system/sw/bin/sccache";
    CMAKE_C_COMPILER_LAUNCHER = "/run/current-system/sw/bin/sccache";
    CMAKE_CXX_COMPILER_LAUNCHER = "/run/current-system/sw/bin/sccache";
    SCCACHE_DIR = "${config.xdg.cacheHome}/sccache";
    SCCACHE_CACHE_SIZE = "4G";
    SCCACHE_IDLE_TIMEOUT = "600";

    # XDG Base Directory conformances
    CARGO_HOME = "${config.xdg.dataHome}/cargo";
    DOTNET_CLI_HOME = "${config.xdg.dataHome}/dotnet";
    TRITON_HOME = "${config.xdg.cacheHome}/triton";
    PYTHON_HISTORY = "${config.xdg.stateHome}/python_history";
    GTK2_RC_FILES = "${config.xdg.configHome}/gtk-2.0/gtkrc";
    NPM_CONFIG_USERCONFIG = "${config.xdg.configHome}/npm/npmrc";
    NPM_CONFIG_CACHE = "${config.xdg.cacheHome}/npm";
    _JAVA_OPTIONS = "-Djava.util.prefs.userRoot=${config.xdg.configHome}/java";
  };

  xdg.configFile."xdg-ninja/ignore".text = ''
    .gnupg
    .pulse-cookie
    .zoom
  '';

  xdg.configFile."tlrc/config.toml".text = ''
    [cache]
    auto_update = true
    max_age = 336

    [output]
    compact = false
    show_title = true
  '';

  home.shellAliases = {
    wget = "wget --hsts-file=${config.xdg.dataHome}/wget-hsts";
    mesa-vk-trace = "touch /tmp/mesa_vk_trace_trigger; sleep 0.5; rm -f /tmp/mesa_vk_trace_trigger";
    ".." = "cd ..";
    "..." = "cd ...";
    cls = "clear";
    vi = "nvim";
    vim = "nvim";
    g = "git";
    cp = "cp -i";
    mv = "mv -i";
    gq = "ghq get --update -p --look --parallel";
    setup-optiscaler = "chmod +x ./setup_linux.sh && ./setup_linux.sh";
  };

  programs.fish = {
    enable = true;
    shellInit = ''
      # Append user cargo bin AFTER system/wrapper bins so persisted user dirs cannot shadow /run/wrappers/bin
      if not contains "${config.xdg.dataHome}/cargo/bin" $PATH
        set -gx PATH $PATH "${config.xdg.dataHome}/cargo/bin"
      end

      # Load managed sops secrets
      if test -f /run/secrets/hf_token
        set -gx HF_TOKEN (cat /run/secrets/hf_token)
      end
      if test -f /run/secrets/brave_search_api_key
        set -gx BRAVE_SEARCH_API_KEY (cat /run/secrets/brave_search_api_key)
        set -gx BRAVE_API_KEY $BRAVE_SEARCH_API_KEY
      end
      if test -f /run/secrets/gemini_api_key
        set -gx GEMINI_API_KEY (cat /run/secrets/gemini_api_key)
        set -gx GOOGLE_API_KEY $GEMINI_API_KEY
      end
    '';
    interactiveShellInit = ''
      set -g fish_greeting
    '';
  };

  programs.bash = {
    enable = true;
    initExtra = ''
      # Append user cargo bin AFTER system/wrapper bins so persisted user dirs cannot shadow /run/wrappers/bin
      case ":$PATH:" in
        *":${config.xdg.dataHome}/cargo/bin:"*) ;;
        *) export PATH="$PATH:${config.xdg.dataHome}/cargo/bin" ;;
      esac

      # Load managed sops secrets
      if [ -f /run/secrets/hf_token ]; then
        export HF_TOKEN="$(cat /run/secrets/hf_token)"
      fi
      if [ -f /run/secrets/brave_search_api_key ]; then
        export BRAVE_SEARCH_API_KEY="$(cat /run/secrets/brave_search_api_key)"
        export BRAVE_API_KEY="$BRAVE_SEARCH_API_KEY"
      fi
      if [ -f /run/secrets/gemini_api_key ]; then
        export GEMINI_API_KEY="$(cat /run/secrets/gemini_api_key)"
        export GOOGLE_API_KEY="$GEMINI_API_KEY"
      fi
    '';
  };

  programs.fastfetch = {
    enable = true;
    settings = {
      "$schema" = "https://github.com/fastfetch-cli/fastfetch/raw/master/doc/json_schema.json";
      logo = {
        type = "auto";
        source = "${./assets/fastfetch-logo.png}";
        width = 32;
      };
      modules = [
        "title"
        "separator"
        "os"
        "host"
        "kernel"
        "uptime"
        "packages"
        "shell"
        "display"
        "de"
        "wm"
        "wmtheme"
        "theme"
        "icons"
        "font"
        "cursor"
        "terminal"
        "terminalfont"
        "cpu"
        "gpu"
        "memory"
        "swap"
        "disk"
        "localip"
        "battery"
        "poweradapter"
        "locale"
        "break"
        "colors"
      ];
    };
  };

  programs.btop = {
    enable = true;
    settings = {
      update_ms = 2000;
      proc_sorting = "cpu lazy";
      proc_colors = true;
      proc_gradient = true;
      proc_mem_bytes = true;
      proc_cpu_graphs = true;
      show_uptime = true;
      show_cpu_watts = true;
      show_coretemp = true;
      show_cpu_freq = true;
      show_swap = true;
      swap_disk = true;
      show_battery = true;
      show_battery_watts = true;
      gpu_mirror_graph = true;
      rsmi_measure_pcie_speeds = true;
    };
  };
}
