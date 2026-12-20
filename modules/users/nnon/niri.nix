# User Niri Wayland WM and composable desktop stack configuration
{
  lib,
  pkgs,
  osConfig,
  ...
}:

let
  enabled = osConfig.programs.niri.enable or false;

  # Mint accent matching kdeglobals (132,250,216)
  accentHex = "#84fad8";
  bgHex = "#14161b";
  surfaceHex = "#1e222a";
  fgHex = "#e6ebf5";
  mutedHex = "#8b93a7";
  dangerHex = "#ff6b7a";

  lidSyncScript = pkgs.writeShellScriptBin "niri-lid-sync" ''
    set -euo pipefail
    mode="''${1:-open}"
    case "$mode" in
      close)
        if ${pkgs.niri}/bin/niri msg outputs 2>/dev/null | ${pkgs.gnugrep}/bin/grep -q '(HDMI-A-1)'; then
          ${pkgs.niri}/bin/niri msg output eDP-1 off || true
        fi
        ;;
      open)
        ${pkgs.niri}/bin/niri msg output eDP-1 on || true
        ;;
    esac
  '';

  cliphistMenuScript = pkgs.writeShellScriptBin "cliphist-menu" ''
    set -euo pipefail
    selection="$(${pkgs.cliphist}/bin/cliphist list | ${pkgs.fuzzel}/bin/fuzzel --dmenu --prompt 'Clip > ' --lines 15 || true)"
    [ -n "$selection" ] || exit 0
    printf '%s' "$selection" | ${pkgs.cliphist}/bin/cliphist decode | ${pkgs.wl-clipboard}/bin/wl-copy
  '';

  screenshotAnnotateScript = pkgs.writeShellScriptBin "screenshot-annotate" ''
    set -euo pipefail
    geom="$(${pkgs.slurp}/bin/slurp || true)"
    [ -n "$geom" ] || exit 0
    ${pkgs.grim}/bin/grim -g "$geom" -t ppm - | ${pkgs.satty}/bin/satty \
      --filename - \
      --output-filename "$HOME/Pictures/Screenshots/Screenshot-%Y-%m-%d_%H-%M-%S.png" \
      --copy-command "${pkgs.wl-clipboard}/bin/wl-copy"
  '';

  gsrHotkeyScript = pkgs.writeShellScriptBin "gsr-hotkey" ''
    set -euo pipefail
    action="''${1:-toggle}"
    case "$action" in
      toggle)
        if ${pkgs.procps}/bin/pgrep -x gpu-screen-rec >/dev/null || ${pkgs.procps}/bin/pgrep -f 'gpu-screen-recorder ' >/dev/null; then
          ${pkgs.procps}/bin/pkill -SIGINT -f 'gpu-screen-recorder ' || true
        else
          exec ${pkgs.gpu-screen-recorder-gtk}/bin/gpu-screen-recorder-gtk
        fi
        ;;
      pause)
        ${pkgs.procps}/bin/pkill -SIGUSR2 -f 'gpu-screen-recorder ' || true
        ;;
      replay)
        ${pkgs.procps}/bin/pkill -SIGUSR1 -f 'gpu-screen-recorder ' || true
        ;;
    esac
  '';

  copyPathScript = pkgs.writeShellScriptBin "nemo-copy-path" ''
    set -euo pipefail
    printf '%s\n' "$@" | ${pkgs.wl-clipboard}/bin/wl-copy
  '';

  powerProfileCycleScript = pkgs.writeShellScriptBin "power-profile-cycle" ''
    set -euo pipefail
    cur="$(${pkgs.power-profiles-daemon}/bin/powerprofilesctl get)"
    case "$cur" in
      power-saver) next="balanced" ;;
      balanced)    next="performance" ;;
      performance) next="power-saver" ;;
      *)           next="balanced" ;;
    esac
    ${pkgs.power-profiles-daemon}/bin/powerprofilesctl set "$next"
    ${pkgs.libnotify}/bin/notify-send -a "Power" -t 2500 "Power Profile" "$next"
  '';

  startupHintScript = pkgs.writeShellScriptBin "niri-startup-hint" ''
    set -euo pipefail
    sleep 1
    ${pkgs.libnotify}/bin/notify-send -a "Niri" -t 7000 \
      "Keybindings" \
      "Mod+Shift+/ -> Hotkey overlay  ·  Mod+S -> Service Deck"
  '';
in
lib.mkIf enabled {
  home.packages = [
    lidSyncScript
    cliphistMenuScript
    screenshotAnnotateScript
    gsrHotkeyScript
    copyPathScript
    powerProfileCycleScript
    startupHintScript
  ];

  # Ensure dark mode across GTK4/libadwaita (gnome-text-editor, gnome-calculator, file-roller)
  # and GTK3 apps (nemo via adw-gtk3).
  dconf.settings = {
    "org/gnome/desktop/interface" = {
      color-scheme = "prefer-dark";
      gtk-theme = "adw-gtk3-dark";
      font-name = "Noto Sans 10";
      monospace-font-name = "JetBrainsMono Nerd Font 10";
    };
    "org/nemo/preferences" = {
      default-folder-viewer = "list-view";
      show-hidden-files = false;
      show-full-path-titles = true;
      enable-delete = true;
      always-use-location-entry = false;
      date-format = "iso";
    };
    "org/nemo/list-view" = {
      default-visible-columns = [
        "name"
        "size"
        "type"
        "date_modified"
      ];
    };
    "org/nemo/preferences/menu-config" = {
      selection-menu-copy-to = true;
      selection-menu-move-to = true;
    };
    "org/gnome/TextEditor" = {
      restore-session = true;
      style-scheme = "Adwaita-dark";
      use-system-font = false;
      custom-font = "JetBrainsMono Nerd Font 11";
      show-line-numbers = true;
      highlight-current-line = true;
    };
  };

  # Nemo right-click "Copy Location" action
  xdg.dataFile."nemo/actions/copy-path.nemo_action".text = ''
    [Nemo Action]
    Active=true
    Name=Copy Location
    Comment=Copy selected path(s) to the clipboard
    Exec=${copyPathScript}/bin/nemo-copy-path %F
    Selection=notnone
    Extensions=any;
    Icon-Name=edit-copy
    Quote=double
  '';

  # Fast dark terminal with Kitty graphics protocol + Nerd/CJK/Thai fonts
  programs.ghostty = {
    enable = true;
    settings = {
      font-family = "JetBrainsMono Nerd Font";
      font-size = 11;
      theme = "Atom One Dark";
      background = bgHex;
      foreground = fgHex;
      cursor-color = accentHex;
      selection-background = "#2c3545";
      selection-foreground = fgHex;
      window-padding-x = 8;
      window-padding-y = 6;
      confirm-close-surface = false;
      gtk-titlebar = false;
      copy-on-select = "clipboard";
    };
  };

  # Launcher & dmenu (also powers service-deck-menu, cliphist-menu, rofimoji)
  programs.fuzzel = {
    enable = true;
    settings = {
      main = {
        font = "JetBrainsMono Nerd Font:size=11";
        dpi-aware = "yes";
        terminal = "ghostty -e";
        prompt = "> ";
        width = 48;
        lines = 12;
        horizontal-pad = 16;
        vertical-pad = 12;
        inner-pad = 8;
        layer = "overlay";
      };
      colors = {
        background = "14161be6";
        text = "e6ebf5ff";
        prompt = "84fad8ff";
        input = "e6ebf5ff";
        match = "84fad8ff";
        selection = "262d3aff";
        selection-text = "ffffffff";
        selection-match = "84fad8ff";
        border = "84fad8aa";
      };
      border = {
        width = 2;
        radius = 10;
      };
    };
  };

  # Notifications config only — spawned exclusively from Niri so it never clashes
  # with Plasma's plasmanotify during Phase 1 dual-booting.
  xdg.configFile."mako/config".text = ''
    font=Noto Sans 10
    background-color=${bgHex}e6
    text-color=${fgHex}
    border-color=${accentHex}
    border-size=2
    border-radius=8
    padding=10,14
    margin=12
    default-timeout=5000
    max-visible=5
    sort=-time
    layer=overlay

    [urgency=high]
    border-color=${dangerHex}
    default-timeout=0
  '';

  # Lock screen config only (not a daemon)
  programs.swaylock = {
    enable = true;
    settings = {
      color = "14161b";
      inside-color = "1e222a";
      inside-clear-color = "1e222a";
      inside-ver-color = "1e222a";
      inside-wrong-color = "3a1c22";
      ring-color = "2c3545";
      ring-clear-color = "84fad8";
      ring-ver-color = "84fad8";
      ring-wrong-color = "ff6b7a";
      key-hl-color = "84fad8";
      bs-hl-color = "ff6b7a";
      line-color = "00000000";
      separator-color = "00000000";
      text-color = "e6ebf5";
      text-clear-color = "e6ebf5";
      text-ver-color = "84fad8";
      text-wrong-color = "ff6b7a";
      indicator-radius = 90;
      indicator-thickness = 8;
      show-failed-attempts = true;
      ignore-empty-password = true;
    };
  };

  # Emoji, kaomoji, Nerd Font, and math picker via fuzzel + wtype (in exact order)
  xdg.configFile."rofimoji.rc".text = ''
    selector = fuzzel
    typer = wtype
    clipboarder = wl-copy
    action = copy
    files = [emojis, kaomoji, nerd_font, math]
    prompt = Symbol > 
    max-recent = 10
  '';

  # Waybar config (launched by Niri spawn-at-startup only)
  xdg.configFile."waybar/config.jsonc".text = builtins.toJSON {
    layer = "top";
    position = "top";
    height = 32;
    spacing = 6;
    modules-left = [
      "niri/workspaces"
      "niri/window"
    ];
    modules-center = [
      "clock"
    ];
    modules-right = [
      "niri/language"
      "pulseaudio"
      "network"
      "bluetooth"
      "battery"
      "custom/service-deck"
      "custom/hotkeys"
      "tray"
    ];
    "niri/workspaces" = {
      format = "{index}";
    };
    "niri/window" = {
      max-length = 48;
      separate-outputs = true;
    };
    "niri/language" = {
      format = "{}";
      format-en = "US";
      format-th = "TH";
    };
    clock = {
      format = "{:%a %d %b  %H:%M}";
      tooltip-format = "<tt>{calendar}</tt>";
    };
    pulseaudio = {
      format = "VOL {volume}%";
      format-muted = "MUTED";
      on-click = "pavucontrol";
      on-click-right = "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle";
    };
    network = {
      format-wifi = "WiFi {signalStrength}%";
      format-ethernet = "ETH";
      format-disconnected = "OFFLINE";
      tooltip-format = "{ifname}: {ipaddr}/{cidr}\n{essid}";
      on-click = "nm-connection-editor";
    };
    bluetooth = {
      format = "BT";
      format-connected = "BT {num_connections}";
      format-off = "BT OFF";
      on-click = "blueman-manager";
    };
    battery = {
      states = {
        warning = 30;
        critical = 15;
      };
      format = "BAT {capacity}%";
      format-charging = "CHG {capacity}%";
      format-plugged = "AC {capacity}%";
      tooltip-format = "{timeTo} · {power:.1f}W";
    };
    "custom/service-deck" = {
      format = "DECK";
      tooltip = "Open Service Deck (Mod+S)";
      on-click = "service-deck-menu";
    };
    "custom/hotkeys" = {
      format = "?";
      tooltip = "Show hotkey overlay (Mod+Shift+/)";
      on-click = "niri msg action show-hotkey-overlay";
    };
    tray = {
      spacing = 8;
      icon-size = 16;
    };
  };

  xdg.configFile."waybar/style.css".text = ''
    * {
      font-family: "JetBrainsMono Nerd Font", "Noto Sans", sans-serif;
      font-size: 12px;
      border: none;
      border-radius: 0;
      min-height: 0;
    }

    window#waybar {
      background-color: rgba(20, 22, 27, 0.90);
      color: ${fgHex};
      border-bottom: 1px solid rgba(132, 250, 216, 0.20);
    }

    #workspaces button {
      padding: 0 9px;
      color: ${mutedHex};
      background: transparent;
      border-bottom: 2px solid transparent;
    }

    #workspaces button.active {
      color: ${accentHex};
      border-bottom: 2px solid ${accentHex};
      background: rgba(132, 250, 216, 0.08);
    }

    #workspaces button.urgent {
      color: ${dangerHex};
    }

    #window {
      color: ${fgHex};
      padding: 0 8px;
    }

    #clock {
      color: ${fgHex};
      font-weight: 600;
    }

    #language,
    #pulseaudio,
    #network,
    #bluetooth,
    #battery,
    #custom-service-deck,
    #custom-hotkeys,
    #tray {
      background: ${surfaceHex};
      padding: 2px 10px;
      margin: 4px 0;
      border-radius: 6px;
    }

    #language,
    #custom-service-deck,
    #custom-hotkeys {
      color: ${accentHex};
      font-weight: 600;
    }

    #pulseaudio.muted,
    #network.disconnected,
    #battery.critical {
      color: ${dangerHex};
    }

    #tray {
      margin-right: 6px;
    }
  '';

  # Core Niri config (all companion daemons live in spawn-at-startup so Phase 1
  # never collides with KDE Plasma when booting back into Plasma from SDDM).
  xdg.configFile."niri/config.kdl".text = ''
    input {
        keyboard {
            xkb {
                layout "us,th"
                model "asus_laptop"
                options "grp:alt_shift_toggle"
            }
            numlock
            repeat-delay 288
            repeat-rate 40
        }

        touchpad {
            tap
            natural-scroll
            click-method "clickfinger"
            accel-speed 0.4
            scroll-factor 0.5
        }

        mouse {
            accel-profile "flat"
            accel-speed 0.1
        }
    }

    // Home ultrawide (Xiaomi 34") — explicit 99.99Hz because EDID marks 50Hz preferred!
    output "HDMI-A-1" {
        mode "3440x1440@99.990"
        scale 1.0
        position x=0 y=0
    }

    // Laptop internal panel (ASUS TUF A14)
    output "eDP-1" {
        mode "2560x1600@165.000"
        scale 1.2
        position x=3440 y=0
    }

    switch-events {
        lid-close { spawn "${lidSyncScript}/bin/niri-lid-sync" "close"; }
        lid-open { spawn "${lidSyncScript}/bin/niri-lid-sync" "open"; }
    }

    layout {
        gaps 8
        center-focused-column "never"

        preset-column-widths {
            proportion 0.33333
            proportion 0.5
            proportion 0.66667
        }

        default-column-width { proportion 0.5; }

        focus-ring {
            width 2
            active-color "${accentHex}"
            inactive-color "#2c3545"
        }

        border {
            off
        }

        shadow {
            off
        }
    }

    prefer-no-csd
    screenshot-path "~/Pictures/Screenshots/Screenshot-%Y-%m-%d_%H-%M-%S.png"

    xwayland-satellite {
        path "xwayland-satellite"
    }

    environment {
        NIXOS_OZONE_WL "1"
        QT_QPA_PLATFORM "wayland;xcb"
        XDG_CURRENT_DESKTOP "niri"
    }

    // Companion desktop stack scoped strictly to Niri sessions
    spawn-at-startup "waybar"
    spawn-at-startup "mako"
    spawn-at-startup "${pkgs.polkit_gnome}/libexec/polkit-gnome-authentication-agent-1"
    spawn-at-startup "wl-paste" "--type" "text" "--watch" "cliphist" "store"
    spawn-at-startup "wl-paste" "--type" "image" "--watch" "cliphist" "store"
    spawn-at-startup "udiskie" "--tray"
    spawn-at-startup "nm-applet" "--indicator"
    spawn-at-startup "blueman-applet"
    spawn-at-startup "swayidle" "-w" "timeout" "300" "swaylock -f" "timeout" "600" "niri msg action power-off-monitors" "resume" "niri msg action power-on-monitors" "before-sleep" "swaylock -f"
    spawn-at-startup "${startupHintScript}/bin/niri-startup-hint"

    // Floating rules for utility dialogs & transient apps
    window-rule {
        match app-id=r#"^org\.gnome\.Calculator$"#
        match app-id=r#"^pavucontrol$"#
        match app-id=r#"^\.blueman-manager-wrapped$"#
        match app-id=r#"^nm-connection-editor$"#
        match app-id=r#"^localsend_app$"#
        match app-id=r#"^org\.gnome\.FileRoller$"#
        match app-id=r#"^bulky\.py$"#
        open-floating true
    }

    // Keep rounded corners minimal and crisp
    window-rule {
        geometry-corner-radius 8
        clip-to-geometry true
    }

    binds {
        // Apps
        Mod+Return { spawn "ghostty"; }
        Mod+Space { spawn "fuzzel"; }
        Mod+D { spawn "fuzzel"; }
        Mod+E { spawn "nemo"; }
        Mod+S { spawn "service-deck-menu"; }
        Mod+V { spawn "${cliphistMenuScript}/bin/cliphist-menu"; }
        Mod+Period { spawn "rofimoji"; }
        Mod+Alt+L { spawn "localsend_app"; }
        Mod+Alt+C { spawn "xdg-open" "https://calendar.google.com"; }
        Mod+Alt+Q { spawn "gnome-text-editor"; }
        Mod+Alt+D { spawn "gnome-calculator"; }
        XF86Launch3 { spawn "rog-control-center"; }

        // Focus
        Mod+H { focus-column-left; }
        Mod+L { focus-column-right; }
        Mod+J { focus-window-down; }
        Mod+K { focus-window-up; }
        Mod+Left { focus-column-left; }
        Mod+Right { focus-column-right; }
        Mod+Down { focus-window-down; }
        Mod+Up { focus-window-up; }
        Mod+Home { focus-column-first; }
        Mod+End { focus-column-last; }
        Mod+Ctrl+H { focus-monitor-left; }
        Mod+Ctrl+L { focus-monitor-right; }

        // Layout
        Mod+Shift+H { move-column-left; }
        Mod+Shift+L { move-column-right; }
        Mod+Shift+J { move-window-down; }
        Mod+Shift+K { move-window-up; }
        Mod+R { switch-preset-column-width; }
        Mod+F { maximize-column; }
        Mod+Shift+F { fullscreen-window; }
        Mod+W { toggle-window-floating; }
        Mod+Comma { consume-window-into-column; }
        Mod+Ctrl+Period { expel-window-from-column; }
        Mod+Minus { set-column-width "-10%"; }
        Mod+Equal { set-column-width "+10%"; }
        Mod+O repeat=false { toggle-overview; }
        Mod+Q { close-window; }
        Alt+F4 { close-window; }

        // Workspaces
        Mod+1 { focus-workspace 1; }
        Mod+2 { focus-workspace 2; }
        Mod+3 { focus-workspace 3; }
        Mod+4 { focus-workspace 4; }
        Mod+5 { focus-workspace 5; }
        Mod+6 { focus-workspace 6; }
        Mod+7 { focus-workspace 7; }
        Mod+8 { focus-workspace 8; }
        Mod+9 { focus-workspace 9; }
        Mod+Shift+1 { move-column-to-workspace 1; }
        Mod+Shift+2 { move-column-to-workspace 2; }
        Mod+Shift+3 { move-column-to-workspace 3; }
        Mod+Shift+4 { move-column-to-workspace 4; }
        Mod+Shift+5 { move-column-to-workspace 5; }

        // Capture
        Print { screenshot; }
        Ctrl+Print { screenshot-screen; }
        Alt+Print { screenshot-window; }
        Mod+Shift+S { spawn "${screenshotAnnotateScript}/bin/screenshot-annotate"; }
        Alt+1 { spawn "${gsrHotkeyScript}/bin/gsr-hotkey" "toggle"; }
        Alt+2 { spawn "${gsrHotkeyScript}/bin/gsr-hotkey" "pause"; }
        Alt+3 { spawn "${gsrHotkeyScript}/bin/gsr-hotkey" "replay"; }

        // System
        Mod+Shift+Slash { show-hotkey-overlay; }
        Mod+B { spawn "${powerProfileCycleScript}/bin/power-profile-cycle"; }
        Mod+Escape { spawn "swaylock" "-f"; }
        Mod+Shift+E { quit; }
        XF86AudioRaiseVolume allow-when-locked=true { spawn "wpctl" "set-volume" "-l" "1.0" "@DEFAULT_AUDIO_SINK@" "5%+"; }
        XF86AudioLowerVolume allow-when-locked=true { spawn "wpctl" "set-volume" "@DEFAULT_AUDIO_SINK@" "5%-"; }
        XF86AudioMute allow-when-locked=true { spawn "wpctl" "set-mute" "@DEFAULT_AUDIO_SINK@" "toggle"; }
        XF86AudioMicMute allow-when-locked=true { spawn "wpctl" "set-mute" "@DEFAULT_AUDIO_SOURCE@" "toggle"; }
        XF86AudioPlay allow-when-locked=true { spawn "playerctl" "play-pause"; }
        XF86AudioNext allow-when-locked=true { spawn "playerctl" "next"; }
        XF86AudioPrev allow-when-locked=true { spawn "playerctl" "previous"; }
        XF86MonBrightnessUp allow-when-locked=true { spawn "brightnessctl" "set" "5%+"; }
        XF86MonBrightnessDown allow-when-locked=true { spawn "brightnessctl" "set" "5%-"; }
    }
  '';
}
