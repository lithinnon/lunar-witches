set -euo pipefail

MNT="/mnt/btrfs"

sync
if mountpoint -q "$MNT"; then
  umount "$MNT"
  echo "Synced and unmounted $MNT."
else
  echo "$MNT is not mounted."
fi
