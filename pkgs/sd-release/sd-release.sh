# sd-release: Release an SD card filesystem left behind after the card dropped out, then check
# and remount the card. Once a card is re-detected, its old filesystem is detached from the mount
# point, so lsof/fuser on the mount point cannot see who holds it. Holders are found by matching
# the SD block major against every process's cwd, root, open files, memory maps and mount
# namespace. Read-only unless --release is given.

usage() {
    cat <<'EOF'
Usage: sd-release [--release [--yes]]

  (no args)   Show stuck SD card filesystems and the processes holding them
  --release   Close those processes, check the card (fsck -p) and restart its automount
  --yes       With --release, skip the confirmation prompt
EOF
}

RELEASE=0
ASSUME_YES=0
for arg in "$@"; do
    case "$arg" in
        --release) RELEASE=1 ;;
        --yes | -y) ASSUME_YES=1 ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            usage >&2
            exit 1
            ;;
    esac
done

if [ "$(id -u)" -ne 0 ]; then
    if [ -n "${SUDO_ASKPASS:-}" ]; then
        exec sudo -A -- "$0" "$@"
    fi
    exec sudo -- "$0" "$@"
fi

shopt -s nullglob

MMC_MAJOR=179

# SD devices mounted in the init mount namespace (major:minor); anything else on the SD major is dead
live_devs() {
    gawk -v major="$MMC_MAJOR" '{ split($3, d, ":"); if (d[1] == major) print $3 }' /proc/1/mountinfo | sort -u
}

# ext4 instances on SD partitions that no longer have a mount in the init namespace
stale_filesystems() {
    local dir name
    for dir in /proc/fs/ext4/mmcblk*; do
        name="${dir##*/}"
        if ! findmnt -n -S "/dev/$name" >/dev/null 2>&1; then
            echo "$name"
        fi
    done
}

# Prints "PID KIND MAJOR:MINOR SOURCE" for every reference to a dead SD filesystem
scan_holders() {
    local live pid1_ns
    live="$(live_devs | tr '\n' ' ')"
    pid1_ns="$(readlink /proc/1/ns/mnt)"

    # Working directory, root and open files: st_dev of the magic-link target
    {
        find -L /proc/[0-9]*/cwd /proc/[0-9]*/root -maxdepth 0 -printf '%D %p\n' 2>/dev/null || true
        find -L /proc/[0-9]*/fd -mindepth 1 -maxdepth 1 -printf '%D %p\n' 2>/dev/null || true
    } | gawk -v major="$MMC_MAJOR" -v live="$live" '
        BEGIN { n = split(live, l, " "); for (i = 1; i <= n; i++) isLive[l[i]] = 1 }
        {
            dev = $1 + 0
            maj = and(rshift(dev, 8), 0xfff)
            min = or(and(dev, 0xff), and(rshift(dev, 12), 0xfff00))
            if (maj != major || ((maj ":" min) in isLive)) next
            split($2, p, "/")
            kind = (p[4] == "fd") ? "file" : p[4]
            print p[3], kind, maj ":" min, $2
        }'

    # Memory-mapped files (game executables and libraries). BEGINFILE skips /proc files that
    # vanished or cannot be read (EINVAL), which gawk otherwise treats as fatal.
    gawk -v major="$MMC_MAJOR" -v live="$live" '
        BEGIN { n = split(live, l, " "); for (i = 1; i <= n; i++) isLive[l[i]] = 1 }
        BEGINFILE { if (ERRNO != "") nextfile; split(FILENAME, p, "/"); pid = p[3] }
        NF >= 6 {
            split($4, mm, ":")
            maj = strtonum("0x" mm[1]); min = strtonum("0x" mm[2])
            if (maj != major || ((maj ":" min) in isLive)) next
            if (!((pid, $6) in seen)) { seen[pid, $6] = 1; print pid, "mmap", maj ":" min, $6 }
        }' /proc/[0-9]*/maps 2>/dev/null || true

    # Mount namespaces (sandboxes such as Steam pressure-vessel) that still carry the dead mount
    local pid kind dev src
    while read -r pid kind dev src; do
        if [ "$(readlink "/proc/$pid/ns/mnt" 2>/dev/null)" != "$pid1_ns" ]; then
            echo "$pid $kind $dev $src"
        fi
    done < <(gawk -v major="$MMC_MAJOR" -v live="$live" '
        BEGIN { n = split(live, l, " "); for (i = 1; i <= n; i++) isLive[l[i]] = 1 }
        BEGINFILE { if (ERRNO != "") nextfile; split(FILENAME, p, "/"); pid = p[3] }
        {
            split($3, d, ":")
            if (d[1] == major && !($3 in isLive)) print pid, "mount", $3, $5
        }' /proc/[0-9]*/mountinfo 2>/dev/null || true)
}

print_holders() {
    local pid kind dev src target comm
    printf '%-8s %-16s %-6s %s\n' PID COMMAND HOLDS PATH
    while read -r pid kind dev src; do
        [ -d "/proc/$pid" ] || continue
        comm="$(cat "/proc/$pid/comm" 2>/dev/null || echo '?')"
        case "$kind" in
            file | cwd | root) target="$(readlink "$src" 2>/dev/null || echo "$src")" ;;
            *) target="$src" ;;
        esac
        printf '%-8s %-16s %-6s %s (dev %s)\n' "$pid" "$comm" "$kind" "$target" "$dev"
    done <<<"$1"
}

# Wait until none of the given PIDs is alive, or the timeout (in tenths of a second) runs out
wait_gone() {
    local tenths="$1" pid alive
    shift
    while [ "$tenths" -gt 0 ]; do
        alive=0
        for pid in "$@"; do
            [ -d "/proc/$pid" ] && alive=1
        done
        [ "$alive" -eq 0 ] && return 0
        sleep 0.1
        tenths=$((tenths - 1))
    done
    return 1
}

# Check and remount every fstab entry that lives on an SD card and is not mounted
remount_cards() {
    local src target fstype dev mount_unit automount_unit rc
    while read -r src target fstype; do
        target="$(printf '%b' "$target")"
        case "$src" in
            *=*) dev="$(findfs "$src" 2>/dev/null || true)" ;;
            *) dev="$(readlink -f "$src")" ;;
        esac
        case "${dev##*/}" in
            mmcblk*) ;;
            *) continue ;;
        esac
        if [ ! -b "$dev" ]; then
            echo "$target: card not present ($src); reinsert it"
            continue
        fi
        if findmnt -n -S "$dev" >/dev/null 2>&1; then
            echo "$target: already mounted"
            continue
        fi

        mount_unit="$(systemd-escape -p --suffix=mount "$target")"
        automount_unit="$(systemd-escape -p --suffix=automount "$target")"

        # Keep the automount from mounting the card while fsck runs
        systemctl stop "$automount_unit" 2>/dev/null || true

        echo "$target: checking $dev ($fstype)..."
        rc=0
        fsck -p -t "$fstype" "$dev" || rc=$?
        if [ "$rc" -gt 1 ]; then
            echo "$target: fsck exit $rc; not remounting. Run 'fsck -t $fstype $dev' by hand." >&2
            continue
        fi

        systemctl reset-failed "$mount_unit" "$automount_unit" 2>/dev/null || true
        if [ "$(systemctl show -p LoadState --value "$automount_unit")" = "loaded" ]; then
            systemctl start "$automount_unit"
            ls "$target" >/dev/null 2>&1 || true
        else
            systemctl start "$mount_unit"
        fi

        if findmnt -n -S "$dev" >/dev/null 2>&1; then
            echo "$target: mounted"
        else
            echo "$target: mount failed; see 'journalctl -k -b | grep -i mmc'" >&2
        fi
    done < <(findmnt --fstab -n -r -o SOURCE,TARGET,FSTYPE)
}

holders="$(scan_holders | sort -u -k1,1n -k2,2 -k4,4)"
stale="$(stale_filesystems)"

if [ -z "$holders" ] && [ -z "$stale" ]; then
    echo "No stuck SD card filesystem."
    if [ "$RELEASE" -eq 1 ]; then
        remount_cards
    fi
    exit 0
fi

if [ -n "$stale" ]; then
    echo "Stuck SD card filesystem(s): $(echo "$stale" | tr '\n' ' ')"
fi
if [ -n "$holders" ]; then
    echo "Held by:"
    print_holders "$holders"
else
    echo "No process holds it; the kernel may still be releasing it. Rerun in a few seconds."
fi

if [ "$RELEASE" -eq 0 ]; then
    [ -n "$holders" ] && echo "Run 'sd-release --release' to close these processes and remount the card."
    exit 0
fi

mapfile -t pids < <(echo "$holders" | gawk -v self="$$" '$1 != 1 && $1 != self { print $1 }' | sort -un)

if [ "${#pids[@]}" -gt 0 ]; then
    if [ "$ASSUME_YES" -eq 0 ]; then
        read -r -p "Close ${#pids[@]} process(es) with SIGTERM (SIGKILL after 5s)? [y/N] " answer
        case "$answer" in
            y | Y | yes) ;;
            *)
                echo "Aborted."
                exit 1
                ;;
        esac
    fi
    kill -TERM "${pids[@]}" 2>/dev/null || true
    if ! wait_gone 50 "${pids[@]}"; then
        echo "Some processes ignored SIGTERM; sending SIGKILL."
        kill -KILL "${pids[@]}" 2>/dev/null || true
        wait_gone 20 "${pids[@]}" || true
    fi
fi

# The kernel finishes unmounting asynchronously once the last reference is dropped
tries=100
while [ -n "$(stale_filesystems)" ] && [ "$tries" -gt 0 ]; do
    sleep 0.1
    tries=$((tries - 1))
done

stale="$(stale_filesystems)"
if [ -n "$stale" ]; then
    echo "Still stuck: $(echo "$stale" | tr '\n' ' '). Run 'sd-release' to see what holds it." >&2
    exit 1
fi
echo "Old filesystem released."

remount_cards
