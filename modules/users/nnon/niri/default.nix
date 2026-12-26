# User Niri Wayland WM core: config.kdl, helper scripts, session desktop entries, udiskie
{
  lib,
  pkgs,
  osConfig,
  ...
}:

let
  enabled = osConfig.programs.niri.enable or false;
  palette = import ./palette.nix;

  lidSyncScript = pkgs.writeShellApplication {
    name = "niri-lid-sync";
    runtimeInputs = [
      pkgs.niri
      pkgs.procps
      pkgs.coreutils
      pkgs.systemd
    ];
    text = builtins.readFile ../scripts/niri-lid-sync.sh;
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
    text = builtins.readFile ../scripts/screenshot-annotate.sh;
  };

  gsrHotkeyScript = pkgs.writeShellApplication {
    name = "gsr-hotkey";
    runtimeInputs = [
      pkgs.procps
      pkgs.gpu-screen-recorder-gtk
    ];
    text = builtins.readFile ../scripts/gsr-hotkey.sh;
  };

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
    text = builtins.readFile ../scripts/power-action.sh;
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
    text = builtins.readFile ../scripts/idle-ctl.sh;
  };

  # Explicit breeze-dark SVG paths for custom utility .desktop entries.
  breezeDark = "${pkgs.kdePackages.breeze-icons}/share/icons/breeze-dark";
in
{
  imports = [
    ./theming.nix
    ./swaync.nix
    ./waybar.nix
  ];

  config = lib.mkIf enabled {
    home.packages = [
      lidSyncScript
      screenshotAnnotateScript
      gsrHotkeyScript
      idleCtlScript
      startupHintScript
      powerActionScript
    ];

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

    # Core Niri config (companion daemons spawned on session startup).
    # Uses pkgs.substitute instead of replaceVars so wpctl's @DEFAULT_AUDIO_SINK@/@DEFAULT_AUDIO_SOURCE@ pass through untouched.
    xdg.configFile."niri/config.kdl".source = pkgs.substitute {
      src = ../config/niri.kdl;
      substitutions = [
        "--replace-fail"
        "@accentHex@"
        palette.accentHex
        "--replace-fail"
        "@cursorTheme@"
        palette.cursorTheme
        "--replace-fail"
        "@cursorSize@"
        (toString palette.cursorSize)
        "--replace-fail"
        "@wallpaperPath@"
        palette.wallpaperPath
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
  };
}
