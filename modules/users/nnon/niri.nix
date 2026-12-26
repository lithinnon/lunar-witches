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
  cursorTheme = "Bibata-Modern-Ice";
  cursorSize = 24;
  bgHex = "#14161b";
  surfaceHex = "#1e222a";
  fgHex = "#e6ebf5";
  mutedHex = "#8b93a7";
  dangerHex = "#ff6b7a";
  notificationTimeout = 7;

  # Exact Plasma desktop/screen-locker wallpaper (~/.config/kscreenlockerrc)
  wallpaperPath = "/home/nnon/Sync/Marie-Eve Assets/Extended Illustrations/screens/16.10/fractal25.bsky.3lq5rmlz2qs2i_upscayl_4x_digital-art-4x.webp";

  lidSyncScript = pkgs.writeShellApplication {
    name = "niri-lid-sync";
    runtimeInputs = [
      pkgs.niri
      pkgs.procps
      pkgs.coreutils
      pkgs.systemd
    ];
    text = builtins.readFile ./scripts/niri-lid-sync.sh;
  };

  screenshotAnnotateScript = pkgs.writeShellApplication {
    name = "screenshot-annotate";
    runtimeInputs = [
      pkgs.slurp
      pkgs.coreutils
      pkgs.grim
      pkgs.wl-clipboard
      pkgs.satty
    ];
    text = builtins.readFile ./scripts/screenshot-annotate.sh;
  };

  gsrHotkeyScript = pkgs.writeShellApplication {
    name = "gsr-hotkey";
    runtimeInputs = [
      pkgs.procps
      pkgs.gpu-screen-recorder-gtk
    ];
    text = builtins.readFile ./scripts/gsr-hotkey.sh;
  };

  copyPathScript = pkgs.writeShellScriptBin "nemo-copy-path" ''
    set -euo pipefail
    printf '%s\n' "$@" | ${pkgs.wl-clipboard}/bin/wl-copy
  '';

  startupHintScript = pkgs.writeShellScriptBin "niri-startup-hint" ''
    set -euo pipefail
    sleep 1
    ${pkgs.libnotify}/bin/notify-send -a "Niri" -t 7000 \
      "Keybindings" \
      "Mod+Shift+/ -> Keydeck  ·  Mod+P -> Display  ·  Mod+S -> Deck"
  '';

  # Safe confirm wrapper for top-level Power Off / Reboot / Log Out entries in quick-menu (--apps).
  powerActionScript = pkgs.writeShellApplication {
    name = "power-action";
    runtimeInputs = [
      pkgs.systemd
      pkgs.niri
      pkgs.niri-menus
    ];
    text = builtins.readFile ./scripts/power-action.sh;
  };

  # Signal-driven keep-awake / idle controller (Waybar custom/idle pill + niri-dmenu).
  idleCtlScript = pkgs.writeShellApplication {
    name = "idle-ctl";
    runtimeInputs = [
      pkgs.procps
      pkgs.coreutils
      pkgs.swayidle
      pkgs.util-linux
      pkgs.bash
      pkgs.systemd
      pkgs.libnotify
      pkgs.niri-menus
      pkgs.swaylock
      pkgs.niri
    ];
    text = builtins.readFile ./scripts/idle-ctl.sh;
  };

  # Qt6ct dark palette matching Waybar/Fuzzel/Mako/Ghostty (#14161b / #1e222a / #84fad8).
  # Columns follow QPalette::ColorRole order (21 entries).
  lunarDarkQtColors = pkgs.writeText "lunar-dark.conf" ''
    [ColorScheme]
    active_colors=#ffe6ebf5, #ff1e222a, #ff353d4d, #ff262d3a, #ff101216, #ff2c3545, #ffe6ebf5, #ffffffff, #ffe6ebf5, #ff14161b, #ff181b22, #ff0d0f12, #ff84fad8, #ff14161b, #ff84fad8, #ff6bc8b0, #ff1b1f27, #ff14161b, #ff1e222a, #ffe6ebf5, #808b93a7
    disabled_colors=#ff6c7487, #ff1b1f27, #ff2c3545, #ff232833, #ff101216, #ff262d3a, #ff6c7487, #ff8b93a7, #ff6c7487, #ff14161b, #ff181b22, #ff0d0f12, #ff2c3545, #ff6c7487, #ff549c89, #ff457a6d, #ff1b1f27, #ff14161b, #ff1e222a, #ff8b93a7, #606c7487
    inactive_colors=#ffc5ccd9, #ff1e222a, #ff303746, #ff242a36, #ff101216, #ff29303f, #ffc5ccd9, #ffe6ebf5, #ffc5ccd9, #ff14161b, #ff181b22, #ff0d0f12, #ff2c3545, #ffe6ebf5, #ff84fad8, #ff6bc8b0, #ff1b1f27, #ff14161b, #ff1e222a, #ffe6ebf5, #808b93a7
  '';

  # Explicit breeze-dark SVG paths for custom utility .desktop entries.
  breezeDark = "${pkgs.kdePackages.breeze-icons}/share/icons/breeze-dark";
in
lib.mkIf enabled {
  home.packages = [
    lidSyncScript
    screenshotAnnotateScript
    gsrHotkeyScript
    copyPathScript
    idleCtlScript
    startupHintScript
    powerActionScript
  ];

  home.pointerCursor = {
    enable = true;
    package = pkgs.bibata-cursors;
    name = cursorTheme;
    size = cursorSize;
    gtk.enable = true;
    x11.enable = true;
  };

  # Ensure dark mode across GTK4/libadwaita (gnome-text-editor, gnome-calculator, file-roller)
  # and GTK3 apps (nemo via adw-gtk3).
  dconf.settings = {
    "org/gnome/desktop/interface" = {
      color-scheme = "prefer-dark";
      gtk-theme = "adw-gtk3-dark";
      icon-theme = "breeze-dark";
      cursor-theme = cursorTheme;
      cursor-size = cursorSize;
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

  # Enforce dark theme across all Qt6 apps (KeePassXC, nomacs, KDE Connect, etc.) in Niri.
  xdg.configFile."qt6ct/qt6ct.conf".text = ''
    [Appearance]
    color_scheme_path=${lunarDarkQtColors}
    custom_palette=true
    icon_theme=breeze-dark
    standard_dialogs=default
    style=Fusion

    [Fonts]
    fixed="JetBrainsMono Nerd Font,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
    general="Noto Sans,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  '';

  # nomacs defaults to Light-Theme.css and hardcodes #f8f8f8 canvas/icon RGBA colors,
  # ignoring qt6ct's palette. Patch only [DisplaySettings] so window state stays writable.
  home.activation.nomacsDarkTheme = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    ${pkgs.python3}/bin/python3 ${./scripts/nomacs-dark-theme.py} \
      "${osConfig.users.users.nnon.home}/.config/nomacs/Image Lounge.conf"
  '';

  # Seed GTK3/Nemo sidebar bookmarks once if empty, keeping the file writable & persisted.
  home.activation.seedGtkBookmarks = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    bm="${osConfig.users.users.nnon.home}/.config/gtk-3.0/bookmarks"
    mkdir -p "$(dirname "$bm")"
    if [ ! -s "$bm" ]; then
      printf '%s\n' \
        "file://${osConfig.users.users.nnon.home}/Documents" \
        "file://${osConfig.users.users.nnon.home}/Downloads" \
        "file://${osConfig.users.users.nnon.home}/Pictures" \
        "file://${osConfig.users.users.nnon.home}/Videos" \
        "file://${osConfig.users.users.nnon.home}/Projects" \
        "file://${osConfig.users.users.nnon.home}/Sync" \
        > "$bm"
    fi
  '';

  # Accessible from quick-menu --apps (Alt+Space / Mod+D) without adding an unrequested keybind.
  xdg.desktopEntries.idle-menu = {
    name = "Idle / Keep Awake";
    genericName = "Power / Idle Menu";
    comment = "Toggle keep awake (timed or indefinite), lock, or screen off";
    exec = "idle-ctl menu";
    icon = "${breezeDark}/preferences/22/preferences-system-power-management.svg";
    terminal = false;
    type = "Application";
    categories = [ "Utility" ];
    settings.Keywords = "caffeine;awake;inhibit;sleep;lock;";
  };

  # Top-level Power Off / Reboot / Log Out entries for quick-menu --apps (Alt+Space / Mod+D).
  xdg.desktopEntries.power-off = {
    name = "Power Off";
    genericName = "Shut down computer";
    comment = "Shut down the system (with confirmation)";
    exec = "power-action poweroff";
    icon = "${breezeDark}/actions/32/system-shutdown.svg";
    terminal = false;
    type = "Application";
    categories = [ "System" ];
    settings.Keywords = "shutdown;poweroff;turn off;halt;";
  };

  xdg.desktopEntries.reboot = {
    name = "Reboot";
    genericName = "Restart computer";
    comment = "Restart the system (with confirmation)";
    exec = "power-action reboot";
    icon = "${breezeDark}/actions/32/system-reboot.svg";
    terminal = false;
    type = "Application";
    categories = [ "System" ];
    settings.Keywords = "restart;reset;";
  };

  xdg.desktopEntries.log-out = {
    name = "Log Out";
    genericName = "Sign out of Niri";
    comment = "Quit the current Niri session (with confirmation)";
    exec = "power-action logout";
    icon = "${breezeDark}/actions/32/system-log-out.svg";
    terminal = false;
    type = "Application";
    categories = [ "System" ];
    settings.Keywords = "logout;sign out;signout;quit;exit;";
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

  # SwayNC notification daemon & retroactive notification center (replaces mako).
  services.swaync = {
    enable = true;
    settings = {
      positionX = "right";
      positionY = "top";
      # Keep floating toasts on Top layer so Overlay menus (niri-panel, quick-menu, etc.)
      # always stack strictly above notifications regardless of map order.
      layer = "top";
      control-center-layer = "overlay";
      layer-shell = true;
      cssPriority = "user";
      control-center-margin-top = 10;
      control-center-margin-bottom = 10;
      control-center-margin-right = 10;
      control-center-margin-left = 0;
      control-center-width = 420;
      notification-window-width = 380;
      notification-2fa-action = true;
      notification-inline-replies = false;
      timeout = notificationTimeout;
      timeout-low = notificationTimeout;
      timeout-critical = 0;
      notification-visibility = {
        custom-menus-transient = {
          state = "transient";
          app-name = "^(Quick Menu|Service Deck|Symbols|Clipboard|Display|Idle|Niri)$";
        };
      };
      fit-to-screen = true;
      keyboard-shortcuts = true;
      image-visibility = "when-available";
      transition-time = 150;
      hide-on-clear = false;
      hide-on-action = true;
      widgets = [
        "title"
        "dnd"
        "notifications"
      ];
      widget-config = {
        title = {
          text = "Notifications";
          clear-all-button = true;
          button-text = "Clear All";
        };
        dnd = {
          text = "Do Not Disturb";
        };
      };
    };
    style = pkgs.replaceVars ./config/swaync.css {
      inherit
        bgHex
        fgHex
        mutedHex
        accentHex
        dangerHex
        surfaceHex
        ;
      notificationTimeout = toString notificationTimeout;
      panelOffsetCss = "${osConfig.users.users.nnon.home}/.config/swaync/panel-offset.css";
    };
  };

  # Ensure the tmpfs runtime CSS imported by swaync.css always exists before swaync starts
  # (used by niri-panel to shift floating toasts below the panel while it is open).
  systemd.user.services.swaync.Service.ExecStartPre = [
    (pkgs.writeShellScript "swaync-init-panel-offset" ''
      set -euo pipefail
      rt="''${XDG_RUNTIME_DIR:-/tmp}"
      mkdir -p "$HOME/.config/swaync"
      : > "$rt/niri-panel-swaync.css"
      ln -sfn "$rt/niri-panel-swaync.css" "$HOME/.config/swaync/panel-offset.css"
    '')
  ];

  # Event-driven UPower D-Bus battery alerter into SwayNC (0.00 Hz idle wakeups, ADR 0019).
  services.poweralertd = lib.mkIf (osConfig.services.upower.enable or false) {
    enable = true;
    extraArgs = [
      "-s"
      "-i"
      "line power"
    ];
  };

  # Lock screen config only (not a daemon)
  programs.swaylock = {
    enable = true;
    settings = {
      image = wallpaperPath;
      scaling = "fill";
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
      "custom/vpn"
      "bluetooth"
      "group/battery-idle"
      "custom/hotkeys"
      "custom/quick-menu"
      "custom/notification"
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
      on-click = "niri-panel audio";
      on-click-right = "niri-osd volume mute";
      on-scroll-up = "niri-osd volume +5%";
      on-scroll-down = "niri-osd volume -5%";
    };
    network = {
      format-wifi = "WiFi {signalStrength}%";
      format-ethernet = "ETH";
      format-disconnected = "OFFLINE";
      tooltip-format = "{ifname}: {ipaddr}/{cidr}\n{essid}";
      on-click = "niri-panel wifi";
      on-click-right = "nm-connection-editor";
    };
    "custom/vpn" = {
      format = "VPN";
      tooltip = "VPN Panel (Tailscale · BullVPN · NM)";
      on-click = "niri-panel vpn";
      on-click-right = "nm-connection-editor";
    };
    bluetooth = {
      format = "BT";
      format-connected = "BT {num_connections}";
      format-off = "BT OFF";
      on-click = "niri-panel bluetooth";
      on-click-right = "blueman-manager";
    };
    "group/battery-idle" = {
      orientation = "horizontal";
      modules = [
        "custom/idle"
        "battery"
      ];
    };
    battery = {
      states = {
        warning = 20;
        critical = 10;
      };
      format = "BAT {capacity}%";
      format-charging = "CHG {capacity}%";
      format-plugged = "AC {capacity}%";
      tooltip-format = "{timeTo} · {power:.1f}W";
    };
    "custom/idle" = {
      exec = "idle-ctl status";
      return-type = "json";
      interval = "once";
      signal = 8;
      on-click = "idle-ctl toggle";
      on-click-right = "idle-ctl menu";
    };
    "custom/hotkeys" = {
      format = "?";
      tooltip = "Open Keydeck (Mod+Shift+/)";
      on-click = "niri-keydeck";
    };
    "custom/quick-menu" = {
      format = "≡";
      tooltip = "Quick Menu (toggles, menus, power, apps)";
      on-click = "quick-menu";
    };
    "custom/notification" = {
      tooltip = true;
      format = "{icon}{0}";
      format-icons = {
        notification = "󰂚 ";
        none = "󰂜";
        dnd-notification = "󰂛 ";
        dnd-none = "󰪑";
        inhibited-notification = "󰂚 ";
        inhibited-none = "󰂜";
        dnd-inhibited-notification = "󰂛 ";
        dnd-inhibited-none = "󰪑";
      };
      return-type = "json";
      exec-if = "which swaync-client";
      exec = "swaync-client -swb | ${pkgs.jq}/bin/jq --unbuffered -c 'if (.text == \"0\" or .text == 0) then .text = \"\" else . end'";
      on-click = "swaync-client -t -sw";
      on-click-right = "swaync-client -d -sw";
      escape = true;
    };
    tray = {
      spacing = 8;
      icon-size = 16;
    };
  };

  xdg.configFile."waybar/style.css".source = pkgs.replaceVars ./config/waybar.css {
    inherit
      fgHex
      mutedHex
      accentHex
      dangerHex
      surfaceHex
      ;
  };

  # Core Niri config (companion daemons spawned on session startup).
  # Uses pkgs.substitute instead of replaceVars so wpctl's @DEFAULT_AUDIO_SINK@/@DEFAULT_AUDIO_SOURCE@ pass through untouched.
  xdg.configFile."niri/config.kdl".source = pkgs.substitute {
    src = ./config/niri.kdl;
    substitutions = [
      "--replace-fail"
      "@accentHex@"
      accentHex
      "--replace-fail"
      "@cursorTheme@"
      cursorTheme
      "--replace-fail"
      "@cursorSize@"
      (toString cursorSize)
      "--replace-fail"
      "@wallpaperPath@"
      wallpaperPath
      "--replace-fail"
      "@lidSyncScript@"
      "${lidSyncScript}"
      "--replace-fail"
      "@idleCtlScript@"
      "${idleCtlScript}"
      "--replace-fail"
      "@startupHintScript@"
      "${startupHintScript}"
      "--replace-fail"
      "@screenshotAnnotateScript@"
      "${screenshotAnnotateScript}"
      "--replace-fail"
      "@gsrHotkeyScript@"
      "${gsrHotkeyScript}"
    ];
  };

  # Apply initial eDP-1 off state when docked BEFORE graphical-session.target and
  # xdg-desktop-autostart.target launch GTK3 daemons (waybar, polkit-gnome, nm-applet),
  # preventing the mid-init wl_output global_remove heap corruption crash at login.
  xdg.configFile."systemd/user/niri.service.d/20-lid-sync.conf".text = ''
    [Service]
    ExecStartPost=-${lidSyncScript}/bin/niri-lid-sync init
  '';

  # Supervise Waybar under systemd --user instead of fire-and-forget spawn-at-startup.
  systemd.user.services.waybar = {
    Unit = {
      Description = "Waybar status bar";
      PartOf = [ "graphical-session.target" ];
      After = [ "graphical-session.target" ];
    };
    Service = {
      ExecStart = "${pkgs.waybar}/bin/waybar";
      Restart = "on-failure";
      RestartSec = 1;
    };
    Install = {
      WantedBy = [ "graphical-session.target" ];
    };
  };

  systemd.user.services.udiskie = {
    Unit = {
      Description = "Udiskie removable media automounter tray";
      PartOf = [ "graphical-session.target" ];
      After = [ "graphical-session.target" ];
    };
    Service = {
      ExecStart = "${pkgs.udiskie}/bin/udiskie --tray";
      Restart = "on-failure";
      RestartSec = 1;
    };
    Install = {
      WantedBy = [ "graphical-session.target" ];
    };
  };
}
