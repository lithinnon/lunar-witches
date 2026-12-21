action="${1:-toggle}"
case "$action" in
  toggle)
    if pgrep -x gpu-screen-rec >/dev/null || pgrep -f 'gpu-screen-recorder ' >/dev/null; then
      pkill -SIGINT -f 'gpu-screen-recorder ' || true
    else
      exec gpu-screen-recorder-gtk
    fi
    ;;
  pause)
    pkill -SIGUSR2 -f 'gpu-screen-recorder ' || true
    ;;
  replay)
    pkill -SIGUSR1 -f 'gpu-screen-recorder ' || true
    ;;
  *)
    echo "usage: gsr-hotkey {toggle|pause|replay}" >&2
    exit 1
    ;;
esac
