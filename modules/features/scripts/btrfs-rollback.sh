set -euo pipefail

ROOT_DEVICE="${ROOT_DEVICE:-/dev/disk/by-partlabel/NIXOS}"
RETENTION_DAYS="${RETENTION_DAYS:-30}"
ROLLBACK_HOME="${ROLLBACK_HOME:-1}"

MNT="/btrfs_tmp"

cleanup() {
  umount "$MNT" 2>/dev/null || true
}
trap cleanup EXIT

mkdir -p "$MNT"
mount -t btrfs -o subvolid=5 "$ROOT_DEVICE" "$MNT"

delete_subvolume_recursively() {
  local target="$1"
  local nested
  while IFS= read -r nested; do
    [ -n "$nested" ] && delete_subvolume_recursively "$MNT/$nested"
  done < <(btrfs subvolume list -o "$target" | cut -f 9- -d ' ')
  btrfs subvolume delete "$target"
}

rotate_and_reset() {
  local subvol="$1"
  local blank="$2"
  local archive_dir="$3"

  mkdir -p "$MNT/$archive_dir"
  if [[ -e "$MNT/$subvol" ]]; then
    local ts dest
    ts=$(date --date="@$(stat -c %Y "$MNT/$subvol")" "+%Y-%m-%d_%H-%M-%S")
    dest="$MNT/$archive_dir/$ts"
    while [[ -e "$dest" ]]; do
      dest="${dest}_dup"
    done
    mv "$MNT/$subvol" "$dest"
  fi

  local old
  while IFS= read -r old; do
    [ -n "$old" ] && delete_subvolume_recursively "$old"
  done < <(find "$MNT/$archive_dir" -mindepth 1 -maxdepth 1 -mtime "+$RETENTION_DAYS")

  btrfs subvolume snapshot "$MNT/$blank" "$MNT/$subvol"
}

rotate_and_reset "@" "@blank" "@old_roots"
if [ "$ROLLBACK_HOME" = "1" ]; then
  rotate_and_reset "@home" "@home_blank" "@old_homes"
fi
