mode="${1:-sync}"

ensure_niri_socket() {
  if [ -n "${NIRI_SOCKET:-}" ] && [ -S "$NIRI_SOCKET" ]; then
    return 0
  fi
  local line sock
  while IFS= read -r line; do
    case "$line" in
      NIRI_SOCKET=*)
        sock="${line#NIRI_SOCKET=}"
        if [ -S "$sock" ]; then
          export NIRI_SOCKET="$sock"
          return 0
        fi
        ;;
    esac
  done < <(systemctl --user show-environment 2>/dev/null || true)
  for sock in "/run/user/$(id -u)"/niri.*.sock; do
    if [ -S "$sock" ]; then
      export NIRI_SOCKET="$sock"
      return 0
    fi
  done
  return 1
}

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
  ensure_niri_socket || return 0
  if [ "$1" = "1" ]; then
    niri msg output eDP-1 off || true
  else
    pkill -x wl-mirror 2>/dev/null || true
    niri msg output eDP-1 on || true
  fi
}

cur_ext() {
  if external_connected; then echo 1; else echo 0; fi
}

case "$mode" in
  init)
    # Run in niri.service ExecStartPost BEFORE graphical-session.target launches
    # GTK3 clients (waybar, polkit-gnome, nm-applet), avoiding the mid-init
    # wl_output global_remove heap corruption when eDP-1 is yanked at T+100ms.
    if [ "$(cur_ext)" = "1" ]; then
      apply_state 1
    fi
    ;;
  sync|close|open)
    apply_state "$(cur_ext)"
    ;;
  watch)
    # Edge-triggered DRM hotplug watcher (pure blocking kernel netlink, 0 polling).
    # Initial eDP-1 state is already applied by `init` in niri.service ExecStartPost;
    # only act when external connected state actually flips, so manual Mod+P
    # Extend/Mirror choices are never overridden while plugged in.
    prev="$(cur_ext)"
    while IFS= read -r line; do
      case "$line" in
        KERNEL*change*drm*)
          now="$(cur_ext)"
          if [ "$now" != "$prev" ]; then
            prev="$now"
            sleep 0.3
            apply_state "$now"
          fi
          ;;
      esac
    done < <(udevadm monitor --kernel --subsystem-match=drm)
    ;;
  *)
    echo "usage: niri-lid-sync {init|sync|close|open|watch}" >&2
    exit 1
    ;;
esac
