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

  # Exact Plasma desktop/screen-locker wallpaper (~/.config/kscreenlockerrc)
  wallpaperPath = "/home/nnon/Sync/Marie-Eve Assets/Extended Illustrations/screens/16.10/fractal25.bsky.3lq5rmlz2qs2i_upscayl_4x_digital-art-4x.webp";

  lidSyncScript = pkgs.writeShellScriptBin "niri-lid-sync" ''
    set -euo pipefail
    mode="''${1:-sync}"

    external_connected() {
      local f
      for f in /sys/class/drm/card*-HDMI-*/status /sys/class/drm/card*-DP-*/status; do
        [ -r "$f" ] || continue
        if [ "$(cat "$f" 2>/dev/null || true)" = "connected" ]; then
          return 0
        fi
      done
      return 1
    }

    apply_state() {
      if [ "$1" = "1" ]; then
        ${pkgs.niri}/bin/niri msg output eDP-1 off || true
      else
        ${pkgs.procps}/bin/pkill -x wl-mirror 2>/dev/null || true
        ${pkgs.niri}/bin/niri msg output eDP-1 on || true
      fi
    }

    cur_ext() {
      if external_connected; then echo 1; else echo 0; fi
    }

    case "$mode" in
      sync|close|open)
        apply_state "$(cur_ext)"
        ;;
      watch)
        # Edge-triggered DRM hotplug watcher (pure blocking kernel netlink, 0 polling).
        # Only switches eDP-1 when external connected state actually flips, so manual
        # Mod+P Extend/Mirror choices are never overridden while plugged in.
        prev="$(cur_ext)"
        apply_state "$prev"
        while IFS= read -r line; do
          case "$line" in
            KERNEL*change*drm*)
              now="$(cur_ext)"
              if [ "$now" != "$prev" ]; then
                prev="$now"
                ${pkgs.coreutils}/bin/sleep 0.3
                apply_state "$now"
              fi
              ;;
          esac
        done < <(${pkgs.systemd}/bin/udevadm monitor --kernel --subsystem-match=drm)
        ;;
    esac
  '';

  screenshotAnnotateScript = pkgs.writeShellScriptBin "screenshot-annotate" ''
    set -euo pipefail
    geom="$(${pkgs.slurp}/bin/slurp || true)"
    [ -n "$geom" ] || exit 0
    tmp="$(${pkgs.coreutils}/bin/mktemp --suffix=.png)"
    trap 'rm -f "$tmp"' EXIT
    ${pkgs.grim}/bin/grim -g "$geom" -t png "$tmp"
    ${pkgs.wl-clipboard}/bin/wl-copy --type image/png < "$tmp"
    ${pkgs.satty}/bin/satty \
      --filename "$tmp" \
      --resize smart \
      --floating-hack \
      --auto-copy \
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

  startupHintScript = pkgs.writeShellScriptBin "niri-startup-hint" ''
    set -euo pipefail
    sleep 1
    ${pkgs.libnotify}/bin/notify-send -a "Niri" -t 7000 \
      "Keybindings" \
      "Mod+Shift+/ -> Keydeck  ·  Mod+P -> Display  ·  Mod+S -> Deck"
  '';

  # Safe confirm wrapper for top-level Power Off / Reboot / Log Out entries in quick-menu (--apps).
  powerActionScript = pkgs.writeShellScriptBin "power-action" ''
    set -euo pipefail
    action="''${1:-}"
    case "$action" in
      poweroff) label="Power Off"; cmd=(${pkgs.systemd}/bin/systemctl poweroff) ;;
      reboot)   label="Reboot";    cmd=(${pkgs.systemd}/bin/systemctl reboot) ;;
      logout)   label="Log Out";   cmd=(${pkgs.niri}/bin/niri msg action quit --skip-confirmation) ;;
      *)        echo "usage: power-action {poweroff|reboot|logout}" >&2; exit 1 ;;
    esac
    choice="$(printf '%s\n' "No" "Yes — $label" | ${pkgs.fuzzel}/bin/fuzzel --dmenu --prompt "$label? > " --lines 2 --width 26 || true)"
    if [ "$choice" = "Yes — $label" ]; then
      exec "''${cmd[@]}"
    fi
  '';

  # Single source of truth matching Plasma's built-in defaults (5m lock, 10m display off).
  swayidleArgs = [
    "-w"
    "timeout"
    "300"
    "swaylock -f"
    "timeout"
    "600"
    "niri msg action power-off-monitors"
    "resume"
    "niri msg action power-on-monitors"
    "before-sleep"
    "swaylock -f"
  ];

  # Signal-driven keep-awake / idle controller (Waybar custom/idle pill + fuzzel dmenu).
  # Zero polling daemons: Waybar uses interval="once" + RTMIN+8; timed holds auto-expire.
  idleCtlScript = pkgs.writeShellScriptBin "idle-ctl" ''
    set -euo pipefail
    runtime="''${XDG_RUNTIME_DIR:-/tmp}"
    state_file="$runtime/idle-awake.state"
    cmd="''${1:-status}"

    refresh_bar() {
      ${pkgs.procps}/bin/pkill -RTMIN+8 waybar 2>/dev/null || true
    }

    ensure_swayidle() {
      if ! ${pkgs.procps}/bin/pgrep -x swayidle >/dev/null 2>&1; then
        ${pkgs.coreutils}/bin/nohup ${pkgs.swayidle}/bin/swayidle ${lib.escapeShellArgs swayidleArgs} \
          >/dev/null 2>&1 </dev/null &
      fi
    }

    is_active() {
      [ -f "$state_file" ] || return 1
      local pid
      pid="$(${pkgs.coreutils}/bin/cut -d' ' -f1 "$state_file" 2>/dev/null || true)"
      [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null
    }

    stop_hold() {
      if [ -f "$state_file" ]; then
        local pid
        pid="$(${pkgs.coreutils}/bin/cut -d' ' -f1 "$state_file" 2>/dev/null || true)"
        rm -f "$state_file"
        if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
          kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
        fi
      fi
    }

    start_hold() {
      local mins="''${1:-0}"
      local token secs label until_epoch
      stop_hold
      ${pkgs.procps}/bin/pkill -x swayidle 2>/dev/null || true
      token="$$-$(${pkgs.coreutils}/bin/date +%s%N)"

      if [ "$mins" -gt 0 ] 2>/dev/null; then
        secs=$((mins * 60))
        until_epoch=$(( $(${pkgs.coreutils}/bin/date +%s) + secs ))
        label="''${mins}m"
      else
        secs="infinity"
        until_epoch=0
        label="indefinite"
      fi

      ${pkgs.util-linux}/bin/setsid ${pkgs.bash}/bin/bash -c '
        token="$1"; secs="$2"; state_file="$3"; self="$4"
        trap "exit 0" TERM INT
        ${pkgs.systemd}/bin/systemd-inhibit --what=idle:sleep --who="idle-ctl" --why="Keep Awake" \
          ${pkgs.coreutils}/bin/sleep "$secs"
        if [ -f "$state_file" ] && [ "$(${pkgs.coreutils}/bin/cut -d" " -f3 "$state_file" 2>/dev/null || true)" = "$token" ]; then
          rm -f "$state_file"
          "$self" _ensure-swayidle
          ${pkgs.procps}/bin/pkill -RTMIN+8 waybar 2>/dev/null || true
          ${pkgs.libnotify}/bin/notify-send -a "Idle" -t 2500 "Keep Awake Ended" "Normal idle resumed (5m lock / 10m off)"
        fi
      ' _ "$token" "$secs" "$state_file" "$0" >/dev/null 2>&1 </dev/null &
      local hold_pid=$!
      printf '%s %s %s %s\n' "$hold_pid" "$until_epoch" "$token" "$label" > "$state_file"
      refresh_bar
      if [ "$until_epoch" -gt 0 ]; then
        local until_hm
        until_hm="$(${pkgs.coreutils}/bin/date -d "@$until_epoch" +%H:%M)"
        ${pkgs.libnotify}/bin/notify-send -a "Idle" -t 2500 "Keep Awake" "Active for $label (until $until_hm)"
      else
        ${pkgs.libnotify}/bin/notify-send -a "Idle" -t 2500 "Keep Awake" "Active until turned off"
      fi
    }

    case "$cmd" in
      _ensure-swayidle)
        ensure_swayidle
        ;;
      status)
        if is_active; then
          read -r _pid until_epoch _token label < "$state_file"
          if [ "$until_epoch" -gt 0 ] 2>/dev/null; then
            until_hm="$(${pkgs.coreutils}/bin/date -d "@$until_epoch" +%H:%M)"
            printf '{"text":"AWAKE ->%s","tooltip":"Keep Awake until %s · Click: off · Right-click: menu","class":"awake"}\n' "$until_hm" "$until_hm"
          else
            printf '{"text":"AWAKE","tooltip":"Keep Awake (indefinite) · Click: off · Right-click: menu","class":"awake"}\n'
          fi
        else
          rm -f "$state_file"
          printf '{"text":"IDLE","tooltip":"Normal idle (5m lock / 10m off) · Click: keep awake · Right-click: menu","class":"idle"}\n'
        fi
        ;;
      on)
        start_hold "''${2:-0}"
        ;;
      off)
        stop_hold
        ensure_swayidle
        refresh_bar
        ${pkgs.libnotify}/bin/notify-send -a "Idle" -t 2500 "Normal Idle" "5m lock / 10m screen off"
        ;;
      toggle)
        if is_active; then
          "$0" off
        else
          "$0" on 0
        fi
        ;;
      menu)
        choice="$(printf '%s\n' \
          "Keep Awake (until turned off)" \
          "Keep Awake — 30 min" \
          "Keep Awake — 1 hour" \
          "Keep Awake — 2 hours" \
          "Resume Normal Idle" \
          "Lock Now" \
          "Screen Off" \
          | ${pkgs.fuzzel}/bin/fuzzel --dmenu --prompt 'Idle > ' --lines 7 || true)"
        case "$choice" in
          "Keep Awake (until turned off)") "$0" on 0 ;;
          "Keep Awake — 30 min")           "$0" on 30 ;;
          "Keep Awake — 1 hour")           "$0" on 60 ;;
          "Keep Awake — 2 hours")          "$0" on 120 ;;
          "Resume Normal Idle")            "$0" off ;;
          "Lock Now")                      exec ${pkgs.swaylock}/bin/swaylock -f ;;
          "Screen Off")                    exec ${pkgs.niri}/bin/niri msg action power-off-monitors ;;
        esac
        ;;
      *)
        echo "usage: idle-ctl {status|on [minutes]|off|toggle|menu}" >&2
        exit 1
        ;;
    esac
  '';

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

  # Ensure dark mode across GTK4/libadwaita (gnome-text-editor, gnome-calculator, file-roller)
  # and GTK3 apps (nemo via adw-gtk3).
  dconf.settings = {
    "org/gnome/desktop/interface" = {
      color-scheme = "prefer-dark";
      gtk-theme = "adw-gtk3-dark";
      icon-theme = "breeze-dark";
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
    ${pkgs.python3}/bin/python3 - <<'PYEOF'
    from pathlib import Path

    cfg = Path("${osConfig.users.users.nnon.home}/.config/nomacs/Image Lounge.conf")
    cfg.parent.mkdir(parents=True, exist_ok=True)
    # ARGB uint32 values matching lunar-dark palette (#14161b bg, #e6ebf5 fg, #84fad8 accent)
    updates = {
        "themeName312": "Dark-Theme.css",
        "bgColorNoMacsRGBA": "4279506459",
        "bgColorWidgetRGBA": "2852126720",
        "fgColorNoMacsRGBA": "4293323765",
        "highlightColorRGBA": "4286905048",
        "iconColorRGBA": "4293323765",
    }
    lines = cfg.read_text(encoding="utf-8", errors="surrogateescape").splitlines() if cfg.exists() else []
    out, seen, in_sec, found_sec = [], set(), False, False
    for line in lines:
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            if in_sec:
                for k, v in updates.items():
                    if k not in seen:
                        out.append(f"{k}={v}")
            in_sec = (s == "[DisplaySettings]")
            found_sec = found_sec or in_sec
            out.append(line)
            continue
        if in_sec and "=" in line:
            key = line.split("=", 1)[0].strip()
            if key in updates:
                out.append(f"{key}={updates[key]}")
                seen.add(key)
                continue
        out.append(line)
    if in_sec:
        for k, v in updates.items():
            if k not in seen:
                out.append(f"{k}={v}")
    elif not found_sec:
        if out and out[-1] != "":
            out.append("")
        out.append("[DisplaySettings]")
        for k, v in updates.items():
            out.append(f"{k}={v}")
    cfg.write_text("\n".join(out) + "\n", encoding="utf-8", errors="surrogateescape")
    PYEOF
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

  # dmenu frontend (powers service-deck-menu, power-action, idle-ctl menu)
  programs.fuzzel = {
    enable = true;
    settings = {
      main = {
        font = "JetBrainsMono Nerd Font:size=11";
        icon-theme = "breeze-dark";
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

  # Mako notification daemon config (spawned by Niri).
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
      "bluetooth"
      "battery"
      "custom/idle"
      "custom/display"
      "custom/service-deck"
      "custom/hotkeys"
      "custom/quick-menu"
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
    "custom/idle" = {
      exec = "idle-ctl status";
      return-type = "json";
      interval = "once";
      signal = 8;
      on-click = "idle-ctl toggle";
      on-click-right = "idle-ctl menu";
    };
    "custom/display" = {
      format = "DISP";
      tooltip = "Display mode OSD (Mod+P)";
      on-click = "niri-display-osd";
    };
    "custom/service-deck" = {
      format = "DECK";
      tooltip = "Open Service Deck (Mod+S)";
      on-click = "service-deck-menu";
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
    #custom-idle,
    #custom-display,
    #custom-service-deck,
    #custom-hotkeys,
    #custom-quick-menu,
    #tray {
      background: ${surfaceHex};
      padding: 2px 10px;
      margin: 4px 0;
      border-radius: 6px;
    }

    #language,
    #custom-idle.awake,
    #custom-display,
    #custom-service-deck,
    #custom-hotkeys,
    #custom-quick-menu {
      color: ${accentHex};
      font-weight: 600;
    }

    #custom-idle.idle {
      color: ${mutedHex};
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

  # Core Niri config (companion daemons spawned on session startup).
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

    // Home ultrawide (Xiaomi 34") — exact 99.992Hz because EDID marks 50Hz preferred
    // and Niri falls back to 50Hz if the refresh rate doesn't match the mode list!
    output "HDMI-A-1" {
        mode "3440x1440@99.992"
        variable-refresh-rate on-demand=true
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

    hotkey-overlay {
        skip-at-startup
        hide-not-bound
    }

    xwayland-satellite {
        path "xwayland-satellite"
    }

    environment {
        NIXOS_OZONE_WL "1"
        QT_QPA_PLATFORM "wayland;xcb"
        QT_QPA_PLATFORMTHEME "qt6ct"
        XDG_CURRENT_DESKTOP "niri"
    }

    // Companion desktop stack scoped strictly to Niri sessions.
    // nm-applet, blueman-applet, and polkit-gnome-authentication-agent-1 are owned
    // by XDG autostart (avoiding duplicate spawns/races now that greetd PAM unlocks gnome-keyring).
    spawn-at-startup "swaybg" "-m" "fill" "-i" "${wallpaperPath}"
    spawn-at-startup "waybar"
    spawn-at-startup "mako"
    spawn-at-startup "wl-paste" "--type" "text" "--watch" "cliphist" "store"
    spawn-at-startup "wl-paste" "--type" "image" "--watch" "cliphist" "store"
    spawn-at-startup "udiskie" "--tray"
    spawn-at-startup "swayidle" ${lib.concatMapStringsSep " " (a: ''"${a}"'') swayidleArgs}
    spawn-at-startup "${lidSyncScript}/bin/niri-lid-sync" "watch"
    spawn-at-startup "${startupHintScript}/bin/niri-startup-hint"
    spawn-at-startup "niri-steam-hint"

    // Floating rules for utility dialogs & transient apps
    window-rule {
        match app-id=r#"^org\.gnome\.Calculator$"#
        match app-id=r#"^pavucontrol$"#
        match app-id=r#"^\.blueman-manager-wrapped$"#
        match app-id=r#"^nm-connection-editor$"#
        match app-id=r#"^localsend_app$"#
        match app-id=r#"^org\.gnome\.FileRoller$"#
        match app-id=r#"^bulky\.py$"#
        match app-id=r#"^com\.gabm\.satty$"#
        open-floating true
    }

    // Keep rounded corners minimal and crisp
    window-rule {
        geometry-corner-radius 8
        clip-to-geometry true
    }

    binds {
        // Apps
        Mod+Return hotkey-overlay-title="Terminal (Ghostty)" { spawn "ghostty"; }
        Mod+Space hotkey-overlay-title="Quick Menu" { spawn "quick-menu"; }
        Alt+Space hotkey-overlay-title="App Launcher" { spawn "quick-menu" "--apps"; }
        Mod+D hotkey-overlay-title="App Launcher" { spawn "quick-menu" "--apps"; }
        Mod+E hotkey-overlay-title="Files (Nemo)" { spawn "nemo"; }
        Mod+S hotkey-overlay-title="Service Deck Menu" { spawn "service-deck-menu"; }
        Mod+V hotkey-overlay-title="Clipboard History" { spawn "cliphist-menu"; }
        Mod+Period hotkey-overlay-title="Symbols (Emoji / Kaomoji / Nerd / Math)" { spawn "symbols-menu"; }
        Mod+Alt+L hotkey-overlay-title="LocalSend" { spawn "localsend_app"; }
        Mod+Alt+C hotkey-overlay-title="Google Calendar" { spawn "xdg-open" "https://calendar.google.com"; }
        Mod+Alt+Q hotkey-overlay-title="Notes (Text Editor)" { spawn "gnome-text-editor"; }
        Mod+Alt+D hotkey-overlay-title="Calculator" { spawn "gnome-calculator"; }
        XF86Launch3 hotkey-overlay-title="ROG Control Center" { spawn "rog-control-center"; }

        // Focus
        Mod+H hotkey-overlay-title="Focus column left" { focus-column-left; }
        Mod+L hotkey-overlay-title="Focus column right" { focus-column-right; }
        Mod+J hotkey-overlay-title="Focus window down" { focus-window-down; }
        Mod+K hotkey-overlay-title="Focus window up" { focus-window-up; }
        Mod+Left hotkey-overlay-title=null { focus-column-left; }
        Mod+Right hotkey-overlay-title=null { focus-column-right; }
        Mod+Down hotkey-overlay-title=null { focus-window-down; }
        Mod+Up hotkey-overlay-title=null { focus-window-up; }
        Mod+Home hotkey-overlay-title="First column" { focus-column-first; }
        Mod+End hotkey-overlay-title="Last column" { focus-column-last; }
        Mod+Ctrl+H hotkey-overlay-title="Focus monitor left" { focus-monitor-left; }
        Mod+Ctrl+L hotkey-overlay-title="Focus monitor right" { focus-monitor-right; }
        Mod+WheelScrollDown cooldown-ms=150 hotkey-overlay-title="Focus column right (scroll)" { focus-column-right; }
        Mod+WheelScrollUp cooldown-ms=150 hotkey-overlay-title="Focus column left (scroll)" { focus-column-left; }
        Mod+WheelScrollRight cooldown-ms=150 hotkey-overlay-title=null { focus-column-right; }
        Mod+WheelScrollLeft cooldown-ms=150 hotkey-overlay-title=null { focus-column-left; }

        // Layout
        Mod+Shift+H hotkey-overlay-title="Move column left" { move-column-left; }
        Mod+Shift+L hotkey-overlay-title="Move column right" { move-column-right; }
        Mod+Shift+J hotkey-overlay-title="Move window down" { move-window-down; }
        Mod+Shift+K hotkey-overlay-title="Move window up" { move-window-up; }
        Mod+R hotkey-overlay-title="Cycle column width" { switch-preset-column-width; }
        Mod+F hotkey-overlay-title="Maximize column" { maximize-column; }
        Mod+Shift+F hotkey-overlay-title="Fullscreen window" { fullscreen-window; }
        Mod+W hotkey-overlay-title="Toggle floating" { toggle-window-floating; }
        Mod+Comma hotkey-overlay-title="Consume into column" { consume-window-into-column; }
        Mod+Ctrl+Period hotkey-overlay-title="Expel from column" { expel-window-from-column; }
        Mod+Minus hotkey-overlay-title="Shrink column 10%" { set-column-width "-10%"; }
        Mod+Equal hotkey-overlay-title="Widen column 10%" { set-column-width "+10%"; }
        Mod+O repeat=false hotkey-overlay-title="Toggle overview" { toggle-overview; }
        Mod+Q hotkey-overlay-title="Close window" { close-window; }

        // Workspaces
        Mod+1 hotkey-overlay-title="Workspace 1" { focus-workspace 1; }
        Mod+2 hotkey-overlay-title="Workspace 2" { focus-workspace 2; }
        Mod+3 hotkey-overlay-title="Workspace 3" { focus-workspace 3; }
        Mod+4 hotkey-overlay-title="Workspace 4" { focus-workspace 4; }
        Mod+5 hotkey-overlay-title="Workspace 5" { focus-workspace 5; }
        Mod+6 hotkey-overlay-title="Workspace 6" { focus-workspace 6; }
        Mod+7 hotkey-overlay-title="Workspace 7" { focus-workspace 7; }
        Mod+8 hotkey-overlay-title="Workspace 8" { focus-workspace 8; }
        Mod+9 hotkey-overlay-title="Workspace 9" { focus-workspace 9; }
        Mod+Shift+1 hotkey-overlay-title="Move to workspace 1" { move-column-to-workspace 1; }
        Mod+Shift+2 hotkey-overlay-title="Move to workspace 2" { move-column-to-workspace 2; }
        Mod+Shift+3 hotkey-overlay-title="Move to workspace 3" { move-column-to-workspace 3; }
        Mod+Shift+4 hotkey-overlay-title="Move to workspace 4" { move-column-to-workspace 4; }
        Mod+Shift+5 hotkey-overlay-title="Move to workspace 5" { move-column-to-workspace 5; }

        // Display
        Mod+P hotkey-overlay-title="Display mode OSD" { spawn "niri-display-osd"; }
        XF86Display hotkey-overlay-title="Display mode OSD" { spawn "niri-display-osd"; }

        // Capture
        Print hotkey-overlay-title="Screenshot (region)" { screenshot; }
        Ctrl+Print hotkey-overlay-title="Screenshot (screen)" { screenshot-screen; }
        Alt+Print hotkey-overlay-title="Screenshot (window)" { screenshot-window; }
        Mod+Shift+S hotkey-overlay-title="Screenshot + Annotate (Satty)" { spawn "${screenshotAnnotateScript}/bin/screenshot-annotate"; }
        Alt+1 hotkey-overlay-title="GSR record toggle" { spawn "${gsrHotkeyScript}/bin/gsr-hotkey" "toggle"; }
        Alt+2 hotkey-overlay-title="GSR pause / resume" { spawn "${gsrHotkeyScript}/bin/gsr-hotkey" "pause"; }
        Alt+3 hotkey-overlay-title="GSR save replay" { spawn "${gsrHotkeyScript}/bin/gsr-hotkey" "replay"; }

        // System
        Mod+Shift+Slash hotkey-overlay-title="Keydeck overlay" { spawn "niri-keydeck"; }
        Mod+Alt+Slash hotkey-overlay-title="Native hotkey overlay" { show-hotkey-overlay; }
        Mod+Escape hotkey-overlay-title="Lock screen" { spawn "swaylock" "-f"; }
        Mod+Shift+E hotkey-overlay-title="Quit Niri" { quit; }
        XF86AudioRaiseVolume allow-when-locked=true hotkey-overlay-title="Volume +5%" { spawn "wpctl" "set-volume" "-l" "1.0" "@DEFAULT_AUDIO_SINK@" "5%+"; }
        XF86AudioLowerVolume allow-when-locked=true hotkey-overlay-title="Volume -5%" { spawn "wpctl" "set-volume" "@DEFAULT_AUDIO_SINK@" "5%-"; }
        XF86AudioMute allow-when-locked=true hotkey-overlay-title="Mute audio" { spawn "wpctl" "set-mute" "@DEFAULT_AUDIO_SINK@" "toggle"; }
        XF86AudioMicMute allow-when-locked=true hotkey-overlay-title="Mute microphone" { spawn "wpctl" "set-mute" "@DEFAULT_AUDIO_SOURCE@" "toggle"; }
        XF86AudioPlay allow-when-locked=true hotkey-overlay-title="Play / Pause" { spawn "playerctl" "play-pause"; }
        XF86AudioNext allow-when-locked=true hotkey-overlay-title="Next track" { spawn "playerctl" "next"; }
        XF86AudioPrev allow-when-locked=true hotkey-overlay-title="Previous track" { spawn "playerctl" "previous"; }
        XF86MonBrightnessUp allow-when-locked=true hotkey-overlay-title="Brightness +5%" { spawn "brightnessctl" "set" "5%+"; }
        XF86MonBrightnessDown allow-when-locked=true hotkey-overlay-title="Brightness -5%" { spawn "brightnessctl" "set" "5%-"; }
    }
  '';
}
