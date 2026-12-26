# Headless isolated game streaming (Sway + Sunshine + PipeWire virtual sink)
# Control via `systemctl --user {start,stop,status} game-stream` or Service Deck.
{
  pkgs,
  lib,
  ...
}:

let
  # Minimal LD_PRELOAD shim for headless Sway only: libseat's noop backend hardcodes
  # "seat0", which would ignore udev-isolated "seat-stream" devices (or grab seat0).
  libseatNameOverride = pkgs.stdenv.mkDerivation {
    pname = "libseat-name-override";
    version = "0.1.0";
    dontUnpack = true;
    buildPhase = ''
      cat > seat_override.c << 'EOF'
      #include <stdlib.h>
      const char *libseat_seat_name(void *seat) {
          (void)seat;
          const char *s = getenv("XDG_SEAT");
          return (s && *s) ? s : "seat0";
      }
      EOF
      $CC -shared -fPIC -O2 -Wall -Wextra -o libseat-name-override.so seat_override.c
    '';
    installPhase = ''
      install -Dm755 libseat-name-override.so $out/lib/libseat-name-override.so
    '';
  };

  # Minimal LD_PRELOAD shim for Sunshine only: prevents Sunshine from hijacking
  # the desktop's default PipeWire/PulseAudio sink when a client connects, while
  # keeping pa_operation semantics intact via pa_context_noop().
  libpulseNoDefaultSink = pkgs.stdenv.mkDerivation {
    pname = "libpulse-no-default-sink";
    version = "0.1.0";
    dontUnpack = true;
    buildInputs = [ pkgs.libpulseaudio ];
    buildPhase = ''
      cat > no_default_sink.c << 'EOF'
      #include <pulse/context.h>
      pa_operation *pa_context_set_default_sink(
          pa_context *c, const char *name, pa_context_success_cb_t cb, void *userdata) {
          (void)name;
          return pa_context_set_name(c, "Sunshine", cb, userdata);
      }
      EOF
      $CC -shared -fPIC -O2 -Wall -Wextra -o libpulse-no-default-sink.so no_default_sink.c -lpulse
    '';
    installPhase = ''
      install -Dm755 libpulse-no-default-sink.so $out/lib/libpulse-no-default-sink.so
    '';
  };

  gameStreamResize = pkgs.writeShellScriptBin "game-stream-resize" ''
    set -euo pipefail
    cfg_file="''${XDG_CONFIG_HOME:-$HOME/.config}/gamestream.conf"
    if [ ! -f "$cfg_file" ]; then
      ${pkgs.coreutils}/bin/mkdir -p "$(${pkgs.coreutils}/bin/dirname "$cfg_file")"
      ${pkgs.coreutils}/bin/cat > "$cfg_file" <<'EOF'
    # Default headless display mode for game-stream.service.
    # Moonlight/Artemis auto-resizes HEADLESS-1 on connect and resets here on disconnect.
    STREAM_WIDTH=1920
    STREAM_HEIGHT=1080
    STREAM_FPS=60
    EOF
    fi

    STREAM_WIDTH=1920
    STREAM_HEIGHT=1080
    STREAM_FPS=60
    # shellcheck disable=SC1090
    source "$cfg_file"

    env_file="''${XDG_RUNTIME_DIR:?XDG_RUNTIME_DIR not set}/game-stream.env"
    if [ -f "$env_file" ]; then
      set -a
      # shellcheck disable=SC1090
      source "$env_file"
      set +a
    fi

    if [ "''${1:-}" = "reset" ]; then
      w="$STREAM_WIDTH"
      h="$STREAM_HEIGHT"
      fps="$STREAM_FPS"
    elif [ "$#" -eq 3 ]; then
      w="$1"
      h="$2"
      fps="$3"
    else
      w="''${SUNSHINE_CLIENT_WIDTH:-$STREAM_WIDTH}"
      h="''${SUNSHINE_CLIENT_HEIGHT:-$STREAM_HEIGHT}"
      fps="''${SUNSHINE_CLIENT_FPS:-$STREAM_FPS}"
    fi

    exec ${pkgs.sway}/bin/swaymsg output HEADLESS-1 resolution "''${w}x''${h}@''${fps}Hz"
  '';

  pulseStreamConfig = pkgs.writeText "pipewire-pulse-game-stream.conf" ''
    context.properties = { }
    context.spa-libs = {
      audio.convert.* = audioconvert/libspa-audioconvert
      support.*       = support/libspa-support
    }
    context.modules = [
      { name = libpipewire-module-rt
        flags = [ ifexists nofail ]
      }
      { name = libpipewire-module-protocol-native }
      { name = libpipewire-module-client-node }
      { name = libpipewire-module-adapter }
      { name = libpipewire-module-metadata }
      { name = libpipewire-module-protocol-pulse
        args = {
          server.address = [ "unix:game-stream-pulse" ]
        }
      }
    ]
    stream.rules = [
      {
        matches = [ { media.class = "Stream/Output/Audio" } ]
        actions = {
          update-props = {
            target.object = "game-stream-sink"
          }
        }
      }
    ]
  '';

  streamEnvPublish = pkgs.writeShellScript "game-stream-env-publish" ''
    set -euo pipefail
    ${pkgs.coreutils}/bin/ln -sfn "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" "$XDG_RUNTIME_DIR/wayland-stream"
    ${pkgs.coreutils}/bin/cat > "$XDG_RUNTIME_DIR/game-stream.env" <<EOF
    WAYLAND_DISPLAY="wayland-stream"
    DISPLAY="''${DISPLAY:-}"
    SWAYSOCK="''${SWAYSOCK:-}"
    PULSE_SERVER="unix:$XDG_RUNTIME_DIR/pulse/game-stream-pulse"
    PULSE_SINK="game-stream-sink"
    PIPEWIRE_NODE="game-stream-sink"
    PIPEWIRE_PROPS='{ target.object = "game-stream-sink" }'
    EOF
    ${gameStreamResize}/bin/game-stream-resize reset || true
    exec ${pkgs.systemd}/bin/systemd-notify --ready --status="Headless stream ready ($WAYLAND_DISPLAY, DISPLAY=''${DISPLAY:-none})"
  '';

  swayStreamConfig = pkgs.writeText "sway-game-stream.conf" ''
    xwayland force
    swaybg_command -
    default_border none
    default_floating_border none
    focus_follows_mouse no
    popup_during_fullscreen leave_fullscreen
    for_window [window_type="dialog"] floating enable

    output HEADLESS-1 resolution 1920x1080@60Hz

    # seat-stream already isolates this compositor to Sunshine's virtual devices only
    input type:pointer map_to_output HEADLESS-1
    input type:touch map_to_output HEADLESS-1
    input type:tablet_tool map_to_output HEADLESS-1

    exec ${streamEnvPublish}
  '';

  sunshineStreamStart = pkgs.writeShellScript "game-stream-sunshine-start" ''
    set -euo pipefail
    cfg_dir="''${XDG_CONFIG_HOME:-$HOME/.config}/sunshine"
    cfg_file="$cfg_dir/game-stream.conf"
    apps_file="$cfg_dir/game-stream-apps.json"
    mkdir -p "$cfg_dir"

    if [ ! -f "$cfg_file" ]; then
      cat > "$cfg_file" <<EOF
    sunshine_name = lunar-qualia-stream
    capture = wlr
    encoder = vaapi
    adapter_name = /dev/dri/renderD128
    audio_sink = game-stream-sink
    virtual_sink = game-stream-sink
    file_apps = $apps_file
    global_prep_cmd = [{"do":"/run/current-system/sw/bin/game-stream-resize","undo":"/run/current-system/sw/bin/game-stream-resize reset"}]
    EOF
    else
      ${pkgs.gnugrep}/bin/grep -q '^virtual_sink' "$cfg_file" || echo 'virtual_sink = game-stream-sink' >> "$cfg_file"
      ${pkgs.gnugrep}/bin/grep -q '^global_prep_cmd' "$cfg_file" || echo 'global_prep_cmd = [{"do":"/run/current-system/sw/bin/game-stream-resize","undo":"/run/current-system/sw/bin/game-stream-resize reset"}]' >> "$cfg_file"
    fi

    if [ ! -f "$apps_file" ]; then
      cat > "$apps_file" <<'EOF'
    {
      "env": {
        "WAYLAND_DISPLAY": "wayland-stream",
        "PULSE_SINK": "game-stream-sink",
        "PIPEWIRE_NODE": "game-stream-sink"
      },
      "apps": [
        {
          "name": "Headless Desktop",
          "output": ""
        },
        {
          "name": "Steam Big Picture",
          "detached": [
            "bash -c 'if /run/current-system/sw/bin/pgrep -x steam >/dev/null; then /run/current-system/sw/bin/steam -shutdown; for _ in 1 2 3 4 5 6 7 8 9 10; do /run/current-system/sw/bin/pgrep -x steam >/dev/null || break; sleep 0.5; done; /run/current-system/sw/bin/pkill -9 -x steam 2>/dev/null || true; fi; exec stream-run /run/current-system/sw/bin/steam -bigpicture'"
          ],
          "auto-detach": "true"
        },
        {
          "name": "Ghostty",
          "detached": [
            "stream-run /run/current-system/sw/bin/ghostty"
          ],
          "auto-detach": "true"
        }
      ]
    }
    EOF
    fi

    # Load DISPLAY / SWAYSOCK from compositor so apps launched by Sunshine inherit XWayland too
    if [ -f "$XDG_RUNTIME_DIR/game-stream.env" ]; then
      set -a
      # shellcheck disable=SC1091
      source "$XDG_RUNTIME_DIR/game-stream.env"
      set +a
    fi

    # Sunshine itself must talk to the main pipewire-pulse socket (not game-stream-pulse)
    unset PULSE_SERVER
    export WAYLAND_DISPLAY="wayland-stream"
    export XDG_SEAT="seat-stream"
    export PULSE_SINK="game-stream-sink"
    export PIPEWIRE_NODE="game-stream-sink"

    exec ${lib.getExe pkgs.sunshine} "$cfg_file"
  '';

  streamRun = pkgs.writeShellScriptBin "stream-run" ''
    set -euo pipefail
    if [ "$#" -eq 0 ]; then
      echo "Usage: stream-run <command> [args...]" >&2
      echo "Runs a game or app inside the isolated headless game-stream session (1920x1080@60Hz)." >&2
      exit 1
    fi

    env_file="''${XDG_RUNTIME_DIR:?XDG_RUNTIME_DIR not set}/game-stream.env"
    if [ ! -f "$env_file" ]; then
      echo "game-stream.service is not running; starting it..." >&2
      ${pkgs.systemd}/bin/systemctl --user start game-stream.service
    fi

    set -a
    # shellcheck disable=SC1090
    source "$env_file"
    set +a
    unset LD_PRELOAD
    export PATH="$PATH:/etc/profiles/per-user/''${USER:-$(${pkgs.coreutils}/bin/id -un)}/bin:/run/current-system/sw/bin"

    exec "$@"
  '';
in
{
  services.sunshine = {
    enable = true;
    autoStart = false;
    openFirewall = true;
    capSysAdmin = false;
  };

  # Dedicated group for seat-stream virtual input devices so the user never needs global `input`
  # membership (which would expose every physical /dev/input/event* keyboard to every user process).
  users.groups.stream-input = { };

  # Isolate Sunshine's virtual input devices (libvirtualhid + legacy seat-stream) from Niri's seat0
  services.udev.extraRules = ''
    SUBSYSTEM=="input", KERNEL=="input*", ATTR{name}=="libvirtualhid*", TAG+="seat", ENV{ID_SEAT}="seat-stream"
    SUBSYSTEM=="input", KERNEL=="event*", ATTRS{name}=="libvirtualhid*", TAG+="seat", ENV{ID_SEAT}="seat-stream", MODE="0660", GROUP="stream-input"
    SUBSYSTEM=="input", KERNEL=="input*", ATTR{name}=="*(seat-stream)*", TAG+="seat", ENV{ID_SEAT}="seat-stream"
    SUBSYSTEM=="input", KERNEL=="event*", ATTRS{name}=="*(seat-stream)*", TAG+="seat", ENV{ID_SEAT}="seat-stream", MODE="0660", GROUP="stream-input"
  '';

  # Dedicated virtual PipeWire audio sink for streamed games (low priority so desktop audio stays on speakers)
  services.pipewire.extraConfig.pipewire."99-game-stream-sink" = {
    "context.objects" = [
      {
        factory = "adapter";
        args = {
          "factory.name" = "support.null-audio-sink";
          "node.name" = "game-stream-sink";
          "node.description" = "Game Stream Virtual Sink";
          "media.class" = "Audio/Sink";
          "object.linger" = true;
          "audio.position" = [
            "FL"
            "FR"
          ];
          "priority.session" = 100;
          "priority.driver" = 100;
        };
      }
    ];
  };

  environment.systemPackages = [
    pkgs.sway
    streamRun
    gameStreamResize
  ];

  systemd.user.services.game-stream-compositor = {
    description = "Headless Sway compositor for isolated game streaming";
    partOf = [ "game-stream.service" ];
    after = [ "graphical-session.target" ];
    path = [
      pkgs.bash
      pkgs.coreutils
    ];

    environment = {
      WLR_BACKENDS = "headless,libinput";
      WLR_LIBINPUT_NO_DEVICES = "1";
      WLR_RENDERER = "gles2";
      LIBSEAT_BACKEND = "noop";
      XDG_SEAT = "seat-stream";
      LD_PRELOAD = "${libseatNameOverride}/lib/libseat-name-override.so";
    };

    serviceConfig = {
      Type = "notify";
      NotifyAccess = "all";
      ExecStart = "${pkgs.sway}/bin/sway --unsupported-gpu -c ${swayStreamConfig}";
      ExecStopPost = "${pkgs.coreutils}/bin/rm -f %t/wayland-stream %t/game-stream.env";
      Restart = "on-failure";
      RestartSec = "2s";
    };
  };

  systemd.user.services.game-stream-pulse = {
    description = "Isolated PipeWire-Pulse socket routing all streamed game audio to game-stream-sink";
    partOf = [ "game-stream.service" ];
    after = [ "pipewire.service" ];

    serviceConfig = {
      Type = "simple";
      ExecStart = "${pkgs.pipewire}/bin/pipewire-pulse -c ${pulseStreamConfig}";
      ExecStopPost = "${pkgs.coreutils}/bin/rm -f %t/pulse/game-stream-pulse";
      Restart = "on-failure";
      RestartSec = "2s";
    };
  };

  systemd.user.services.game-stream = {
    description = "Isolated headless game streaming (Sunshine + virtual display)";
    requires = [
      "game-stream-compositor.service"
      "game-stream-pulse.service"
    ];
    bindsTo = [
      "game-stream-compositor.service"
      "game-stream-pulse.service"
    ];
    after = [
      "game-stream-compositor.service"
      "game-stream-pulse.service"
      "pipewire-pulse.service"
    ];
    path = [
      pkgs.bash
      pkgs.coreutils
      streamRun
      gameStreamResize
    ];

    environment = {
      LD_PRELOAD = "${libpulseNoDefaultSink}/lib/libpulse-no-default-sink.so";
    };

    serviceConfig = {
      Type = "simple";
      ExecStart = "${sunshineStreamStart}";
      Restart = "on-failure";
      RestartSec = "3s";
    };
  };
}
