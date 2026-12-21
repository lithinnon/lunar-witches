geom="$(slurp || true)"
[ -n "$geom" ] || exit 0
tmp="$(mktemp --suffix=.png)"
trap 'rm -f "$tmp"' EXIT
grim -g "$geom" -t png "$tmp"
wl-copy --type image/png < "$tmp"
satty \
  --filename "$tmp" \
  --resize smart \
  --floating-hack \
  --auto-copy \
  --output-filename "$HOME/Pictures/Screenshots/Screenshot-%Y-%m-%d_%H-%M-%S.png" \
  --copy-command "wl-copy"
