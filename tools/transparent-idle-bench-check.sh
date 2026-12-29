#!/bin/sh
# transparent-idle-bench-check.sh - round 97's on-the-cable look, read only.
#
#   tools/transparent-idle-bench-check.sh
#
# Asks the unit on the cable what round 97 put there and prints the answers
# as they come: the kernel's word on the tilt wake and the page keys, the
# KX122's registers, the wake switches, the hook the reader holds, who holds
# the idle work lock, and what libra2-powerd last said about a transparent
# idle. It writes nothing on the device and moves no switch; it mounts
# debugfs if it is not mounted, which is how the regmap is read.
#
# On the cable a transparent idle is refused, so the line to look for is
# "transparent idle: holding off: external power or unknown cable state"
# with a book open, where before this round the hook or the work lease was
# the reason. The unplugged half is tools/transparent-idle-book-probe.sh.
set -eu
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${LIBRA2_HOST:-root@192.168.2.2}"
exec ssh -i "$key" -o BatchMode=yes -o StrictHostKeyChecking=no \
	-o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10 \
	"$host" sh -s <<'EOF'
section() { printf '\n== %s\n' "$*"; }
section "kernel"
uname -r
section "kernel log: the sensor, the keys, anything nobody cared about"
dmesg | grep -iE 'kx022a|0-001e|tilt|gpio-keys|nobody cared|Disabling IRQ' || echo "(nothing)"
section "the KX122's line"
grep -E 'kx022a|CPU0' /proc/interrupts
section "wake switches"
for f in /sys/bus/i2c/devices/0-001e/power/wakeup /sys/bus/i2c/devices/1-0010/power/wakeup \
	/sys/devices/platform/gpio-keys/power/wakeup /sys/power/state-extended; do
	printf '%s: %s\n' "$f" "$(cat "$f" 2>/dev/null || echo absent)"
done
section "KX122 registers (CNTL 18, INC1 1c, INC4 1f, TILT_ANGLE_LL 32, BUF_CNTL2 3b)"
[ -d /sys/kernel/debug/regmap ] || mount -t debugfs none /sys/kernel/debug 2>/dev/null || true
grep -E '^(18|1c|1f|32|3b):' /sys/kernel/debug/regmap/0-001e/registers 2>/dev/null || echo "(no regmap in debugfs)"
section "the nosuspend hook"
cat /run/libra2-nosuspend 2>/dev/null || echo "(none)"
section "the idle work lock: who holds it"
ino=$(ls -i /run/libra2-idle.work 2>/dev/null | awk '{print $1}')
if [ -n "$ino" ]; then
	grep ":$ino " /proc/locks | while read -r n kind adv mode pid rest; do
		printf '%s %s %s pid %s (%s)\n' "$kind" "$adv" "$mode" "$pid" "$(tr '\0' ' ' </proc/"$pid"/cmdline 2>/dev/null | cut -c1-60)"
	done
	grep -q ":$ino " /proc/locks || echo "(nobody holds it right now)"
else
	echo "(no lock file)"
fi
section "libra2-powerd"
libra2-powerd -V 2>/dev/null || true
grep -E 'transparent idle|stood down' /mnt/onboard/libra2-linux/log/power.log 2>/dev/null | tail -8
EOF
