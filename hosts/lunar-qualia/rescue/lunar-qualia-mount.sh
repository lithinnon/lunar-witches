set -euo pipefail

MNT="/mnt/btrfs"
DEV="${ROOT_DEVICE:-/dev/disk/by-partlabel/NIXOS}"

mkdir -p "$MNT"
if mountpoint -q "$MNT"; then
  echo "$MNT is already mounted."
else
  mount -t btrfs -o subvolid=5,noatime,compress=zstd:1 "$DEV" "$MNT"
  echo "Mounted lunar-qualia Btrfs top-level at $MNT"
fi
ls -la "$MNT"
