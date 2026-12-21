# lunar-qualia — Disaster Recovery & Impermanence Cheat Sheet

> Remember: Selecting Generation N-1 in systemd-boot ONLY rolls back the NixOS
> closure/kernel — it does NOT restore wiped `@` or `@home` subvolumes! Always restore
> `@` / `@home` first, then boot Generation N-1.

## Built-in Commands (Ready in `$PATH`)
- `sudo recover-root` — Interactive restore of `@`, `@home`, or both (handles `ro=true/false`)
- `sudo lunar-qualia-mount` — Mount NVMe Btrfs top-level (`subvolid=5`) at `/mnt/btrfs`
- `sudo unmount-lunar-qualia` — Sync and cleanly unmount `/mnt/btrfs`

## Manual Btrfs Restore (After `sudo lunar-qualia-mount`)
```bash
ls -la /mnt/btrfs/@old_roots /mnt/btrfs/@old_homes
btrfs property get -ts /mnt/btrfs/@old_roots/<TS> ro

# If ro=false (normal rotated subvolume):
sudo mv /mnt/btrfs/@ /mnt/btrfs/@failed_root_$(date +%s)
sudo mv /mnt/btrfs/@old_roots/<TS> /mnt/btrfs/@

# If ro=true (read-only safety snapshot — NEVER mv directly!):
sudo mv /mnt/btrfs/@ /mnt/btrfs/@failed_root_$(date +%s)
sudo btrfs subvolume snapshot /mnt/btrfs/@pre_impermanence /mnt/btrfs/@

sudo unmount-lunar-qualia && sudo reboot
```
