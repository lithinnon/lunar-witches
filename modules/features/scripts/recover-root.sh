set -euo pipefail

MNT="/mnt/btrfs"
DEV="${ROOT_DEVICE:-/dev/disk/by-partlabel/NIXOS}"

cleanup() {
  sync
  umount "$MNT" 2>/dev/null || true
}
trap cleanup EXIT

if grep -q " /sysroot " /proc/mounts 2>/dev/null; then
  echo "Unmounting /sysroot..."
  umount -R /sysroot
fi

mkdir -p "$MNT"
mount -t btrfs -o subvolid=5 "$DEV" "$MNT"

restore_subvol() {
  local target="$1"
  local pre_snap="$2"
  local archive_dir="$3"
  local label="$4"

  local -a candidates=()
  if [ -d "$MNT/$pre_snap" ]; then
    candidates+=("$MNT/$pre_snap")
  fi
  if [ -d "$MNT/$archive_dir" ]; then
    local entry
    while IFS= read -r entry; do
      [ -n "$entry" ] && candidates+=("$entry")
    done < <(find "$MNT/$archive_dir" -mindepth 1 -maxdepth 1 | sort -r)
  fi

  if [ "${#candidates[@]}" -eq 0 ]; then
    echo "No restore candidates found in $MNT/$pre_snap or $MNT/$archive_dir/." >&2
    return 1
  fi

  echo "=== Available $label Snapshots to Restore to $target ==="
  local idx=1 c ro_flag
  for c in "${candidates[@]}"; do
    ro_flag=$(btrfs property get -ts "$c" ro 2>/dev/null | grep -oE 'ro=(true|false)' || echo "ro=unknown")
    printf "  [%d] %s (%s)\n" "$idx" "${c#"$MNT/"}" "$ro_flag"
    idx=$((idx + 1))
  done
  echo ""

  local choice
  read -r -p "Choose number to restore to $target (or 'q' to quit): " choice
  if [ "$choice" = "q" ] || [ "$choice" = "Q" ]; then
    echo "Aborted."
    return 0
  fi

  if ! [[ "$choice" =~ ^[0-9]+$ ]] || [ "$choice" -lt 1 ] || [ "$choice" -gt "${#candidates[@]}" ]; then
    echo "Invalid selection: $choice" >&2
    return 1
  fi

  local chosen="${candidates[$((choice - 1))]}"
  ro_flag=$(btrfs property get -ts "$chosen" ro 2>/dev/null | grep -oE 'ro=(true|false)' || echo "ro=true")

  if [ -e "$MNT/$target" ]; then
    local backup
    backup="$MNT/@failed_${target#@}_$(date +%s)"
    echo "Moving current $target -> ${backup#"$MNT/"}"
    mv "$MNT/$target" "$backup"
  fi

  if [ "$ro_flag" = "ro=false" ]; then
    echo "Moving ${chosen#"$MNT/"} -> $target"
    mv "$chosen" "$MNT/$target"
  else
    echo "Snapshotting read-only ${chosen#"$MNT/"} -> $target (read-write)"
    btrfs subvolume snapshot "$chosen" "$MNT/$target"
  fi
}

echo "=== Btrfs Impermanence Recovery ==="
echo "  [1] Restore Root (@)"
echo "  [2] Restore Home (@home)"
echo "  [3] Restore Both (@ and @home)"
echo ""
read -r -p "Select target (1/2/3, or 'q' to quit): " mode

case "$mode" in
  1)
    restore_subvol "@" "@pre_impermanence" "@old_roots" "Root"
    ;;
  2)
    restore_subvol "@home" "@home_pre_impermanence" "@old_homes" "Home"
    ;;
  3)
    restore_subvol "@" "@pre_impermanence" "@old_roots" "Root"
    echo ""
    restore_subvol "@home" "@home_pre_impermanence" "@old_homes" "Home"
    ;;
  q|Q)
    echo "Aborted."
    exit 0
    ;;
  *)
    echo "Invalid selection: $mode" >&2
    exit 1
    ;;
esac

sync
echo ""
echo "Done! Selected subvolume(s) restored."
echo "Now run 'reboot' and select the previous NixOS generation in systemd-boot."
