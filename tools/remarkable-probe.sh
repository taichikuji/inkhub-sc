#!/usr/bin/env bash
# Read-only hardware inventory for a reMarkable port. Never deploys or flashes.
set -euo pipefail
host="${REMARKABLE_HOST:-root@10.11.99.1}"
options=(-o ConnectTimeout=5 -o ServerAliveInterval=5 -o ServerAliveCountMax=2)
if [[ -n "${REMARKABLE_SSH_SOCKET:-}" ]]; then
    options+=(-S "$REMARKABLE_SSH_SOCKET" -o BatchMode=yes)
fi
ssh "${options[@]}" "$host" 'sh -s' <<'REMOTE'
set -eu
model=$(tr -d '\000' </proc/device-tree/model)
case "$model" in
    'reMarkable 1.0') ;;
    *) echo "Expected reMarkable 1.0, found: $model" >&2; exit 2 ;;
esac
printf 'Model: %s\n' "$model"
uname -a
cat /etc/os-release
printf '\nCPU\n'
sed -n '/^model name/p; /^Processor/p; /^Features/p; /^Hardware/p' /proc/cpuinfo
printf '\nMemory and storage\n'
head -n 5 /proc/meminfo
cat /proc/partitions
df -h
printf '\nMounted filesystems\n'
cat /proc/mounts
printf '\nBoot selection\n'
cat /proc/cmdline
if command -v fw_printenv >/dev/null 2>&1; then
    fw_printenv active_partition fallback_partition upgrade_available bootcount bootlimit bootcmd || true
fi
printf '\nDisplay\n'
for f in /sys/class/graphics/fb*/name /sys/class/graphics/fb*/virtual_size /sys/class/graphics/fb*/bits_per_pixel /sys/class/graphics/fb*/stride; do
    [ ! -f "$f" ] || { printf '%s: ' "$f"; cat "$f"; }
done
printf '\nInput devices\n'
cat /proc/bus/input/devices
printf '\nPower supplies\n'
for f in /sys/class/power_supply/*/type /sys/class/power_supply/*/status /sys/class/power_supply/*/capacity; do
    [ ! -f "$f" ] || { printf '%s: ' "$f"; cat "$f"; }
done
printf '\nStock UI\n'
if command -v systemctl >/dev/null 2>&1; then
    systemctl show xochitl -p ActiveState -p FragmentPath -p ExecStart
fi
REMOTE
