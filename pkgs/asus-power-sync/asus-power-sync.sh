#!/usr/bin/env bash
# asus-power-sync: Unified ASUS laptop power state coordinator
# Coordinates power-profiles-daemon (power-saver on battery, performance on AC),
# ASUS LCD panel overdrive (panel_od), and Realtek SD card reader/card runtime PM.
set -euo pipefail

check_ac() {
    # Check all mains and USB-C PD power supplies
    for psy in /sys/class/power_supply/{ADP*,AC*,ACAD*,ucsi-source-psy*}/online; do
        if [ -f "$psy" ] && [ "$(cat "$psy" 2>/dev/null || echo 0)" -eq 1 ]; then
            return 0
        fi
    done
    return 1
}

safe_write() {
    local val="$1"
    local file="$2"
    if [ ! -f "$file" ]; then
        return 0
    fi
    local current
    current="$(cat "$file" 2>/dev/null || echo "")"
    if [ "$current" = "$val" ]; then
        return 0
    fi
    if [ -w "$file" ]; then
        echo "$val" > "$file" 2>/dev/null || true
    fi
}

ASUS_WMI_DIR="/sys/devices/platform/asus-nb-wmi"
PANEL_OD="$ASUS_WMI_DIR/panel_od"
STATE_FILE="/run/asus-power-sync.state"

sync_power_profile() {
    local state="$1"
    if ! command -v powerprofilesctl >/dev/null 2>&1; then
        return 0
    fi
    local target
    case "$state" in
        battery) target="power-saver" ;;
        ac) target="performance" ;;
        *) return 0 ;;
    esac
    local current
    current="$(powerprofilesctl get 2>/dev/null || echo "")"
    if [ "$current" != "$target" ]; then
        powerprofilesctl set "$target" 2>/dev/null || true
    fi
}

apply_hardware_state() {
    local state="$1"
    case "$state" in
        battery)
            # Display: Disable panel overdrive on battery to conserve display power
            if [ -d "$ASUS_WMI_DIR" ]; then
                safe_write 0 "$PANEL_OD"
            fi

            # PCIe SD Card Reader: Enable runtime PM (auto) to permit D3hot and ASPM L1.2
            for ctrl in /sys/bus/pci/drivers/rtsx_pci/*/power/control; do
                safe_write "auto" "$ctrl"
            done

            # SD card: Allow power-off when idle (SD has no sleep state; each wake re-initialises the card)
            for ctrl in /sys/bus/mmc/devices/*/power/control; do
                safe_write "auto" "$ctrl"
            done
            ;;
        ac)
            # Display: Enable panel overdrive on AC for maximum pixel response time
            if [ -d "$ASUS_WMI_DIR" ]; then
                safe_write 1 "$PANEL_OD"
            fi

            # PCIe SD Card Reader: Disable runtime PM (on) to prevent resume timeout (-110)
            for ctrl in /sys/bus/pci/drivers/rtsx_pci/*/power/control; do
                safe_write "on" "$ctrl"
            done

            # SD card: Keep powered; idle power-off re-initialises the card on every wake and
            # fails under game I/O (-110/-84, card dropped, sync stall before suspend)
            for ctrl in /sys/bus/mmc/devices/*/power/control; do
                safe_write "on" "$ctrl"
            done
            ;;
    esac
}

record_state() {
    local state="$1"
    if [ -w "$(dirname "$STATE_FILE")" ]; then
        printf '%s\n' "$state" > "$STATE_FILE" 2>/dev/null || true
    fi
}

apply_state() {
    local state="$1"
    local force_profile="${2:-0}"

    apply_hardware_state "$state"

    local prev_state=""
    if [ -r "$STATE_FILE" ]; then
        prev_state="$(cat "$STATE_FILE" 2>/dev/null || echo "")"
    fi

    # Sync PPD profile on boot (no state file yet), real AC <-> battery transitions, or explicit calls.
    # Preserve manual user profile toggles across unrelated udev events (e.g. USB-C peripherals, MMC add).
    if [ "$force_profile" -eq 1 ] || [ "$state" != "$prev_state" ]; then
        sync_power_profile "$state"
        record_state "$state"
    fi
}

TARGET_STATE="${1:-auto}"

case "$TARGET_STATE" in
    auto)
        if check_ac; then
            apply_state "ac" 0
        else
            apply_state "battery" 0
        fi
        ;;
    battery|bat|discharge)
        apply_state "battery" 1
        ;;
    ac|plugged|performance)
        # Failsafe: Never force AC state if physically running on battery
        if ! check_ac; then
            apply_state "battery" 1
        else
            apply_state "ac" 1
        fi
        ;;
    status)
        echo "=== ASUS Hardware Power State ==="
        echo "AC Connected: $(check_ac && echo 'YES' || echo 'NO')"
        echo "Tracked Power State: $(cat "$STATE_FILE" 2>/dev/null || echo 'uninitialized')"
        if command -v powerprofilesctl >/dev/null 2>&1; then
            echo "Power Profile (PPD): $(powerprofilesctl get 2>/dev/null || echo 'unavailable')"
        fi
        if [ -d "$ASUS_WMI_DIR" ]; then
            echo "ASUS Panel Overdrive: $(cat "$PANEL_OD" 2>/dev/null || echo 'unsupported')"
            echo "ASUS Thermal Policy: $(cat "$ASUS_WMI_DIR/throttle_thermal_policy" 2>/dev/null || echo 'unsupported')"
        else
            echo "ASUS Platform: Not detected"
        fi
        echo "ACPI Platform Profile: $(cat /sys/firmware/acpi/platform_profile 2>/dev/null || echo 'unsupported')"
        echo "CPU EPP: $(cat /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference 2>/dev/null || echo 'unsupported')"
        for ctrl in /sys/bus/pci/drivers/rtsx_pci/*/power/control; do
            if [ -f "$ctrl" ]; then
                dev_dir="$(dirname "$(dirname "$ctrl")")"
                dev_name="$(basename "$dev_dir")"
                pstate="$(cat "$dev_dir/power_state" 2>/dev/null || echo 'unknown')"
                rstatus="$(cat "$dev_dir/power/runtime_status" 2>/dev/null || echo 'unknown')"
                ctrl_val="$(cat "$ctrl" 2>/dev/null || echo 'unknown')"
                echo "Realtek Reader ($dev_name): control=$ctrl_val, state=$pstate, runtime=$rstatus"
            fi
        done
        for ctrl in /sys/bus/mmc/devices/*/power/control; do
            if [ -f "$ctrl" ]; then
                dev_dir="$(dirname "$(dirname "$ctrl")")"
                echo "SD Card ($(basename "$dev_dir")): control=$(cat "$ctrl" 2>/dev/null || echo 'unknown'), runtime=$(cat "$dev_dir/power/runtime_status" 2>/dev/null || echo 'unknown')"
            fi
        done
        ;;
    *)
        echo "Usage: $0 [auto | ac | battery | status]"
        exit 1
        ;;
esac
