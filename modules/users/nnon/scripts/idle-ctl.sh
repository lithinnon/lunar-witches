# Signal-driven keep-awake / idle controller (Waybar custom/idle pill + niri-dmenu).
# Zero polling daemons: Waybar uses interval="once" + RTMIN+8; timed holds auto-expire.
runtime="${XDG_RUNTIME_DIR:-/tmp}"
state_file="$runtime/idle-awake.state"
cmd="${1:-status}"

refresh_bar() {
  pkill -RTMIN+8 waybar 2>/dev/null || true
}

ensure_swayidle() {
  if ! pgrep -x swayidle >/dev/null 2>&1; then
    nohup swayidle -w \
      timeout 300 'swaylock -f' \
      timeout 600 'niri msg action power-off-monitors' \
      resume 'niri msg action power-on-monitors' \
      before-sleep 'swaylock -f' \
      >/dev/null 2>&1 </dev/null &
  fi
}

is_active() {
  [ -f "$state_file" ] || return 1
  local pid
  pid="$(cut -d' ' -f1 "$state_file" 2>/dev/null || true)"
  [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null
}

stop_hold() {
  if [ -f "$state_file" ]; then
    local pid
    pid="$(cut -d' ' -f1 "$state_file" 2>/dev/null || true)"
    rm -f "$state_file"
    if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
      kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
    fi
  fi
}

start_hold() {
  local mins="${1:-0}"
  local token secs label until_epoch
  stop_hold
  pkill -x swayidle 2>/dev/null || true
  token="$$-$(date +%s%N)"

  if [ "$mins" -gt 0 ] 2>/dev/null; then
    secs=$((mins * 60))
    until_epoch=$(( $(date +%s) + secs ))
    label="${mins}m"
  else
    secs="infinity"
    until_epoch=0
    label="indefinite"
  fi

  # shellcheck disable=SC2016
  setsid bash -c '
    token="$1"; secs="$2"; state_file="$3"; self="$4"
    trap "exit 0" TERM INT
    systemd-inhibit --what=idle:sleep --who="idle-ctl" --why="Keep Awake" sleep "$secs"
    if [ -f "$state_file" ] && [ "$(cut -d" " -f3 "$state_file" 2>/dev/null || true)" = "$token" ]; then
      rm -f "$state_file"
      "$self" _ensure-swayidle
      pkill -RTMIN+8 waybar 2>/dev/null || true
      notify-send -a "Idle" -t 2500 "Keep Awake Ended" "Normal idle resumed (5m lock / 10m off)"
    fi
  ' _ "$token" "$secs" "$state_file" "$0" >/dev/null 2>&1 </dev/null &
  local hold_pid=$!
  printf '%s %s %s %s\n' "$hold_pid" "$until_epoch" "$token" "$label" > "$state_file"
  refresh_bar
  if [ "$until_epoch" -gt 0 ]; then
    local until_hm
    until_hm="$(date -d "@$until_epoch" +%H:%M)"
    notify-send -a "Idle" -t 2500 "Keep Awake" "Active for $label (until $until_hm)"
  else
    notify-send -a "Idle" -t 2500 "Keep Awake" "Active until turned off"
  fi
}

case "$cmd" in
  _ensure-swayidle)
    ensure_swayidle
    ;;
  status)
    if is_active; then
      read -r _pid until_epoch _token _label < "$state_file"
      if [ "$until_epoch" -gt 0 ] 2>/dev/null; then
        until_hm="$(date -d "@$until_epoch" +%H:%M)"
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
    start_hold "${2:-0}"
    ;;
  off)
    stop_hold
    ensure_swayidle
    refresh_bar
    notify-send -a "Idle" -t 2500 "Normal Idle" "5m lock / 10m screen off"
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
      | niri-dmenu --prompt 'Idle >' --lines 7 --width 420 || true)"
    case "$choice" in
      "Keep Awake (until turned off)") "$0" on 0 ;;
      "Keep Awake — 30 min")           "$0" on 30 ;;
      "Keep Awake — 1 hour")           "$0" on 60 ;;
      "Keep Awake — 2 hours")          "$0" on 120 ;;
      "Resume Normal Idle")            "$0" off ;;
      "Lock Now")                      exec swaylock -f ;;
      "Screen Off")                    exec niri msg action power-off-monitors ;;
    esac
    ;;
  *)
    echo "usage: idle-ctl {status|on [minutes]|off|toggle|menu}" >&2
    exit 1
    ;;
esac
