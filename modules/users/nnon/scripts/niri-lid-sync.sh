mode="${1:-sync}"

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
            sleep 0.3
            apply_state "$now"
          fi
          ;;
      esac
    done < <(udevadm monitor --kernel --subsystem-match=drm)
    ;;
  *)
    echo "usage: niri-lid-sync {sync|close|open|watch}" >&2
    exit 1
    ;;
esac
