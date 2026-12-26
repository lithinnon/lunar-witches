# Niri status bar: Waybar config, stylesheet, and systemd user service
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

  xdg.configFile."waybar/style.css".source = pkgs.replaceVars ../config/waybar.css {
    inherit (palette)
      fgHex
      mutedHex
      accentHex
      dangerHex
      surfaceHex
      ;
  };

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
}
