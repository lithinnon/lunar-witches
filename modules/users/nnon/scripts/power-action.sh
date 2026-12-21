action="${1:-}"
case "$action" in
  poweroff) label="Power Off"; cmd=(systemctl poweroff) ;;
  reboot)   label="Reboot";    cmd=(systemctl reboot) ;;
  logout)   label="Log Out";   cmd=(niri msg action quit --skip-confirmation) ;;
  *)        echo "usage: power-action {poweroff|reboot|logout}" >&2; exit 1 ;;
esac
choice="$(printf '%s\n' "No" "Yes — $label" | fuzzel --dmenu --prompt "$label? > " --lines 2 --width 26 || true)"
if [ "$choice" = "Yes — $label" ]; then
  exec "${cmd[@]}"
fi
