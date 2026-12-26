# Niri notifications, battery alerts, and screen locker: SwayNC, poweralertd, swaylock
{
  lib,
  pkgs,
  osConfig,
  ...
}:

let
  enabled = osConfig.programs.niri.enable or false;
  palette = import ./palette.nix;
in
lib.mkIf enabled {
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
      timeout = palette.notificationTimeout;
      timeout-low = palette.notificationTimeout;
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
    style = pkgs.replaceVars ../config/swaync.css {
      inherit (palette)
        bgHex
        fgHex
        mutedHex
        accentHex
        dangerHex
        surfaceHex
        ;
      notificationTimeout = toString palette.notificationTimeout;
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
      image = palette.wallpaperPath;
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
}
