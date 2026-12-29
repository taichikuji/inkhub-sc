#!/bin/sh
# Push a freshly cross-compiled libra2-powerd, with S45libra2-power and
# layout.conf, straight onto the unit on the cable, no image, no OTA.
#
#   tools/bench-powerd.sh [--dry-run] [--no-build] [--restart] [--sampler]
#                         [--force-layout] [BINARY]
#
# BINARY defaults to out/powerd/libra2-powerd, which the build step writes.
#
# WHY. Round 85's gauge lives in two halves: the kernel's (patch 0045, pushed
# by tools/bench-kernel.sh and tools/bench-dtb.sh) and the userspace one,
# which is powerd copying charge_full to the card and gating the power off on
# the voltage, S45 putting the card's figure back at boot, and layout.conf
# naming gauge.state. The launcher, the reader, the apps and the kernel each
# had a bench push tool; powerd, a Buildroot C package, had none, so
# criterion 5, the gate in criterion 3 and gauge.state were unprovable
# without a release image (the critic's item 2). This is that tool.
#
# THE BUILD. The rootfs is static musl (br2-external/configs/
# kobo_libra2_defconfig: BR2_TOOLCHAIN_BUILDROOT_MUSL, BR2_STATIC_LIBS), and
# the device has no dynamic loader: a binary from Debian's
# arm-linux-gnueabihf glibc would not even exec, and a static glibc one would
# be a different libc from every other daemon's. So the compiler is
# Buildroot's own wrapper in the build volume on the Max,
# /build/buildroot/host/bin/arm-buildroot-linux-musleabihf-gcc, left there by
# the last ./build.sh rootfs, and the flags are asked of Buildroot (make
# printvars: TARGET_CFLAGS is -D_LARGEFILE_SOURCE -D_LARGEFILE64_SOURCE
# -D_FILE_OFFSET_BITS=64 -O2 -g0 -static as of round 85). The package's own
# Makefile is run with the same CC, CFLAGS and LDFLAGS the .mk passes, in a
# scratch directory, by scripts/in-container/build-powerd-bench.sh through
# tools/remote-build.sh, minutes not an hour, and the binary comes back to
# out/powerd/. Its version is the package's plus "+bench.<commit>", so
# "libra2-powerd -V" on the device tells this push from an image's binary.
# The binary is refused here unless "file" calls it ARM and statically
# linked, whatever it came from.
#
# THE PUSH. The root filesystem is ext4 read-write on this device, so the
# three files are plain writes: /usr/sbin/libra2-powerd,
# /etc/init.d/S45libra2-power and /etc/libra2-linux/layout.conf, each copied
# to DEST.new, checksummed, and moved into place in one shot (mv over a
# running executable is fine on ext4; the old inode lives until it exits).
# --sampler also puts tools/gauge-sampler.sh on the card at
# /mnt/onboard/libra2-linux/tools/, where section 12 of the round record
# wants it.
#
# BEFORE THE WRITE every destination that exists is copied to the card at
#   /mnt/onboard/libra2-linux/backup-powerd/<stamp>/
# beside a RESTORE note, and each copy is checksummed against a second read
# of the original. TO PUT THE OLD FILES BACK, on the device:
#   cp /mnt/onboard/libra2-linux/backup-powerd/<stamp>/libra2-powerd /usr/sbin/libra2-powerd
#   cp /mnt/onboard/libra2-linux/backup-powerd/<stamp>/S45libra2-power /etc/init.d/S45libra2-power
#   cp /mnt/onboard/libra2-linux/backup-powerd/<stamp>/layout.conf /etc/libra2-linux/layout.conf
#   chmod 755 /usr/sbin/libra2-powerd /etc/init.d/S45libra2-power; sync
#   /etc/init.d/S45libra2-power restart
# (the card is FAT and keeps no mode bits, hence the chmod).
#
# layout.conf is sourced by every init script on the device, not only S45,
# so a new one that DROPS a key an older script on the device reads would
# break that script at the next boot. The device's keys are compared with
# the new file's before anything is written and a dropped key refuses the
# push; --force-layout overrides that when the drop is intended.
#
# THE RESTART. Without --restart the daemon is restarted in place with
# /etc/init.d/S45libra2-power restart, which sources the new layout.conf and
# starts the new binary with -G; the device keeps its uptime and its ssh.
# With --restart the device reboots (sync; reboot) and this waits for it to
# come back, which is the form the round's step 0 wants because it is the
# boot that runs S45's gauge restore against a fresh kernel.
#
# VERIFIED AFTERWARDS, and each is a fail: the three files on the device
# checksum as the sources; /run/libra2-powerd.pid names a live process whose
# command line carries -G; the power log on the card has S45's "gauge:" line
# and "libra2-powerd started" after the restart. Printed for the record:
# "libra2-powerd -V", the ps line, and the kernel's own "gauge" lines.
#
# THE DRY RUN prints every path, size, checksum, the backup recipe and the
# remote commands, writes nothing and DOES NOT CONTACT THE DEVICE at all (the
# build still runs unless --no-build is given): the bench can be busy with
# another round while this is rehearsed. Bench only; a ship goes through
# tools/release.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${LIBRA2_HOST:-root@192.168.2.2}"
opts="-i $key -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10"
dry=no; build=yes; restart=no; sampler=no; force_layout=no
while [ $# -gt 0 ]; do
	case "$1" in
	--dry-run) dry=yes; shift ;;
	--no-build) build=no; shift ;;
	--restart) restart=yes; shift ;;
	--sampler) sampler=yes; shift ;;
	--force-layout) force_layout=yes; shift ;;
	--) shift; break ;;
	-*) printf 'bench-powerd: unknown option %s\n' "$1" >&2; exit 1 ;;
	*) break ;;
	esac
done
bin="${1:-$here/out/powerd/libra2-powerd}"
[ $# -le 1 ] || { printf 'bench-powerd: one BINARY at most\n' >&2; exit 1; }
say() { printf 'bench-powerd: %s\n' "$*"; }

# The card's paths come from the very layout.conf being pushed, so the tool
# and the file cannot disagree about where the log and gauge.state live.
# shellcheck source=/dev/null
. "$here/layout.conf"
card="${LOG_MOUNTPOINT}/${LOG_SUBDIR}"
power_log="${card}/log/${POWER_LOG_NAME}"
gauge_state="${card}/${POWER_GAUGE_STATE_NAME}"
backup_root="${card}/backup-powerd"
s45_src="$here/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power"
layout_src="$here/layout.conf"
sampler_src="$here/tools/gauge-sampler.sh"

# --- the build --------------------------------------------------------------
if [ "$build" = yes ]; then
	suffix="+bench"
	if commit="$(cd "$here" && git rev-parse --short HEAD 2>/dev/null)"; then
		suffix="+bench.$commit"
		if ! (cd "$here" && git diff --quiet HEAD -- br2-external/package/libra2-powerd/src 2>/dev/null); then
			suffix="$suffix.dirty"
		fi
	fi
	say "building powerd on the Max with Buildroot's musl toolchain (version suffix $suffix)"
	"$here/tools/remote-build.sh" --host "${LIBRA2_BUILD_HOST:-max}" -- \
		bash -c "source lib/common.sh; source lib/docker.sh; in_container -- /repo/scripts/in-container/build-powerd-bench.sh '$suffix'"
fi

# --- the sources, checked before anything else -----------------------------
[ -s "$bin" ] || { say "no binary at $bin (run without --no-build, or name one)"; exit 1; }
[ -s "$s45_src" ] || { say "no $s45_src"; exit 1; }
[ -s "$layout_src" ] || { say "no $layout_src"; exit 1; }
[ "$sampler" = no ] || [ -s "$sampler_src" ] || { say "no $sampler_src"; exit 1; }

desc="$(file -b "$bin" 2>/dev/null || echo unknown)"
case "$desc" in
*ARM*"statically linked"*) ;;
*)
	say "$bin is not a statically linked ARM executable: $desc"
	say "the device has no dynamic loader and is not this machine; build it with this tool (no --no-build)"
	exit 1
	;;
esac

# macOS and Linux spell these differently; the bench host is either.
if command -v shasum >/dev/null 2>&1; then
	sum_of() { shasum -a 256 "$1" | cut -d' ' -f1; }
else
	sum_of() { sha256sum "$1" | cut -d' ' -f1; }
fi
if command -v md5 >/dev/null 2>&1; then
	md5_of() { md5 -q "$1"; }
else
	md5_of() { md5sum "$1" | cut -d' ' -f1; }
fi
size_of() { wc -c <"$1" | tr -d ' '; }

# name|source|destination|mode, one a line. The names are the backup's file
# names on the card, and the destinations are where the image puts them
# (br2-external/package/libra2-powerd/libra2-powerd.mk, the rootfs overlay,
# br2-external/board/kobo/libra2/post-build.sh).
plan="libra2-powerd|$bin|/usr/sbin/libra2-powerd|755
S45libra2-power|$s45_src|/etc/init.d/S45libra2-power|755
layout.conf|$layout_src|/etc/libra2-linux/layout.conf|644"
[ "$sampler" = no ] || plan="$plan
gauge-sampler.sh|$sampler_src|${card}/tools/gauge-sampler.sh|755"

stamp=$(date +%Y%m%d-%H%M)
backup="$backup_root/$stamp"

say "binary: $desc"
[ -s "$(dirname "$bin")/VERSION" ] && say "version: $(cat "$(dirname "$bin")/VERSION")"
printf '%s\n' "$plan" | while IFS='|' read -r name src dst mode; do
	say "$name: $(size_of "$src") B sha256 $(sum_of "$src") -> $dst (mode $mode)"
done
say "backup: every destination that exists, to $backup/ on the card, each copy checksummed against a second read"
say "restore: cp $backup/<name> <destination> for each, chmod 755 the two executables, sync, /etc/init.d/S45libra2-power restart"
if [ "$restart" = yes ]; then
	say "then: sync; reboot, and wait for the unit to answer again"
else
	say "then: /etc/init.d/S45libra2-power restart (no reboot; --restart reboots)"
fi
say "verify: the checksums on the device, /run/libra2-powerd.pid alive with -G $gauge_state on its command line, $power_log has S45's gauge: line and 'libra2-powerd started'"
if [ "$dry" = yes ]; then
	say "dry run, nothing written and the device not contacted"
	exit 0
fi

# --- the device as it is -----------------------------------------------------
# shellcheck disable=SC2086
ssh $opts "$host" true || { say "no unit answers at $host"; exit 1; }
# shellcheck disable=SC2086
state=$(ssh $opts "$host" 'grep BUILD_NUMBER /etc/libra2-linux-release 2>/dev/null || echo BUILD_NUMBER=unknown; uname -r; /usr/sbin/libra2-powerd -V 2>/dev/null || echo "libra2-powerd answers no -V"; p=$(cat /run/libra2-powerd.pid 2>/dev/null); if [ -n "$p" ] && [ -d "/proc/$p" ]; then echo "pid $p: $(tr "\0" " " </proc/$p/cmdline)"; else echo "pid none"; fi')
say "device: $(printf '%s\n' "$state" | sed -n 1p) kernel $(printf '%s\n' "$state" | sed -n 2p)"
say "device: $(printf '%s\n' "$state" | sed -n 3p)"
say "device: $(printf '%s\n' "$state" | sed -n 4p)"

# The keys the device's scripts can read today, against the file going on.
# shellcheck disable=SC2086
theirs=$(ssh $opts "$host" "sed -n 's/^\([A-Z][A-Z0-9_]*\)=.*/\1/p' /etc/libra2-linux/layout.conf 2>/dev/null | sort -u")
ours=$(sed -n 's/^\([A-Z][A-Z0-9_]*\)=.*/\1/p' "$layout_src" | sort -u)
dropped=""
for k in $theirs; do
	printf '%s\n' "$ours" | grep -qx "$k" || dropped="$dropped $k"
done
added=""
for k in $ours; do
	printf '%s\n' "$theirs" | grep -qx "$k" || added="$added $k"
done
say "layout.conf: the new file adds${added:- no keys}"
if [ -n "$dropped" ]; then
	if [ "$force_layout" = yes ]; then
		say "layout.conf: the new file DROPS$dropped; going on because of --force-layout"
	else
		say "layout.conf: the new file DROPS$dropped, which a script on this device may read; nothing written"
		say "check the image's scripts, then --force-layout if the drop is meant"
		exit 1
	fi
fi

# --- the backup ---------------------------------------------------------------
# Every destination that exists goes to the card; a copy that does not read
# back as the original stops the push before it starts. The note beside the
# copies is the restore recipe, for a session that has only the device.
files_for_remote=$(printf '%s\n' "$plan" | while IFS='|' read -r name src dst mode; do printf '%s:%s:%s ' "$name" "$dst" "$mode"; done)
# shellcheck disable=SC2086,SC2029
saved=$(ssh $opts "$host" "set -e; mkdir -p '$backup'; for e in $files_for_remote; do name=\${e%%:*}; rest=\${e#*:}; dst=\${rest%%:*}; mode=\${rest#*:}; [ -e \"\$dst\" ] || { echo \"absent \$name \$dst\"; continue; }; cp \"\$dst\" '$backup/'\$name; sync; a=\$(md5sum \"\$dst\" | cut -d' ' -f1); b=\$(md5sum '$backup/'\$name | cut -d' ' -f1); if [ \"\$a\" = \"\$b\" ]; then echo \"saved \$name \$dst \$a\"; else echo \"MISMATCH \$name \$dst \$a \$b\"; fi; echo \"cp '$backup/'\$name \$dst; chmod \$mode \$dst\" >>'$backup/RESTORE'; done; echo 'sync; /etc/init.d/S45libra2-power restart' >>'$backup/RESTORE'; sync")
printf '%s\n' "$saved" | while read -r line; do say "backup: $line"; done
if printf '%s\n' "$saved" | grep -q '^MISMATCH'; then
	say "a backup does not match a second read of its original; nothing written, stopping"
	exit 1
fi
say "backup written to $backup/ with its RESTORE note"

# --- the copy, beside each destination, checksummed -------------------------
printf '%s\n' "$plan" | while IFS='|' read -r name src dst mode; do
	say "copying $name ($(size_of "$src") B) to $dst.new"
	# shellcheck disable=SC2086,SC2029
	# ssh and scp read stdin, and stdin here is the plan this loop is
	# reading: the first push installed the daemon and swallowed the other
	# three entries (16 September 2026). /dev/null keeps them out of it.
	ssh $opts "$host" "mkdir -p '$(dirname "$dst")'" </dev/null
	# shellcheck disable=SC2086
	scp -O $opts -q "$src" "$host:$dst.new" </dev/null
	want="$(md5_of "$src")"
	# shellcheck disable=SC2086,SC2029
	got="$(ssh $opts "$host" "md5sum '$dst.new' | cut -d' ' -f1" </dev/null)"
	[ "$want" = "$got" ] || { say "checksum mismatch on $dst.new ($want vs $got); the old files are untouched"; exit 2; }
done

# --- into place, in one shot -----------------------------------------------
moves=""
for e in $files_for_remote; do
	rest=${e#*:}; dst=${rest%%:*}; mode=${rest#*:}
	moves="$moves chmod $mode '$dst.new' && mv '$dst.new' '$dst' &&"
done
# shellcheck disable=SC2086,SC2029
ssh $opts "$host" "set -e; $moves sync; date >/run/libra2-bench-powerd"
say "installed"

# --- the restart -------------------------------------------------------------
if [ "$restart" = yes ]; then
	say "restarting the device"
	# shellcheck disable=SC2086
	ssh $opts "$host" 'sync; reboot' || true
	i=0
	# shellcheck disable=SC2086
	while ssh $opts -o ConnectTimeout=3 "$host" true 2>/dev/null && [ "$i" -lt 12 ]; do sleep 5; i=$((i + 1)); done
	i=0
	# shellcheck disable=SC2086
	until ssh $opts -o ConnectTimeout=5 "$host" true 2>/dev/null; do
		i=$((i + 1))
		[ "$i" -le 36 ] || { say "the unit has not answered for three minutes after the reboot; stopping (the files are on it, the backup is at $backup)"; exit 2; }
		sleep 5
	done
	say "the unit is back"
else
	say "restarting libra2-powerd through S45"
	# shellcheck disable=SC2086
	ssh $opts "$host" '/etc/init.d/S45libra2-power restart' | sed 's/^/bench-powerd:   /'
fi

# --- the verification --------------------------------------------------------
# S45 starts the daemon from a background scan that can wait for the input
# nodes (FIND_TRIES, ten seconds); the pidfile is polled for that long. The
# report is one ssh, in sections, parsed in this shell and not in a piped
# loop, so the verdict survives the parsing.
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
i=0
while :; do
	# shellcheck disable=SC2086
	pidline=$(ssh $opts "$host" 'p=$(cat /run/libra2-powerd.pid 2>/dev/null); if [ -n "$p" ] && [ -d "/proc/$p" ]; then echo "pid $p: $(tr "\0" " " </proc/$p/cmdline)"; else echo "pid none"; fi')
	case "$pidline" in "pid none") ;; *) break ;; esac
	i=$((i + 1))
	[ "$i" -le 8 ] || break
	sleep 3
done
# shellcheck disable=SC2086,SC2029
ssh $opts "$host" "/usr/sbin/libra2-powerd -V 2>&1; echo ---ps---; ps | grep '[l]ibra2-powerd' | head -n 3; echo ---sums---; for e in $files_for_remote; do rest=\${e#*:}; dst=\${rest%%:*}; echo \"\$(md5sum \"\$dst\" | cut -d' ' -f1) \$dst\"; done; echo ---log---; tail -n 60 '$power_log' 2>/dev/null | grep -E 'libra2-power: (gauge:|libra2-powerd started|libra2-powerd would not start|no input device)' | tail -n 3; echo ---dmesg---; dmesg 2>/dev/null | grep -i 'gauge' | tail -n 5" >"$work/report"
ok=yes
say "device: $pidline"
case "$pidline" in
"pid none") say "FAIL: no live libra2-powerd behind /run/libra2-powerd.pid"; ok=no ;;
*" -G $gauge_state"*) say "the daemon carries -G $gauge_state" ;;
*) say "FAIL: the daemon's command line has no -G $gauge_state (an old S45 or layout.conf is still in force)"; ok=no ;;
esac
say "device: $(sed -n 1p "$work/report")"
sed -n '/^---ps---$/,/^---sums---$/p' "$work/report" | grep -v '^---' | while read -r line; do say "ps: $line"; done
sed -n '/^---sums---$/,/^---log---$/p' "$work/report" | grep -v '^---' >"$work/sums"
while read -r got dst; do
	want=""
	while IFS='|' read -r name src d mode; do
		[ "$d" = "$dst" ] && want="$(md5_of "$src")"
	done <<EOP
$plan
EOP
	if [ "$got" = "$want" ]; then
		say "on the device: $dst is the source ($got)"
	else
		say "FAIL: $dst reads $got, the source is $want"; ok=no
	fi
done <"$work/sums"
loglines=$(sed -n '/^---log---$/,/^---dmesg---$/p' "$work/report" | grep -v '^---' || true)
if [ -n "$loglines" ]; then
	printf '%s\n' "$loglines" | while read -r line; do say "power.log: $line"; done
else
	say "FAIL: no S45 gauge: or 'libra2-powerd started' line in the last 60 lines of $power_log"
	ok=no
fi
case "$loglines" in
*"libra2-power: gauge:"*) ;;
*) say "FAIL: S45 said nothing about the gauge (is the pushed S45 the one with the GAUGE-RESTORE fence?)"; ok=no ;;
esac
sed -n '/^---dmesg---$/,$p' "$work/report" | grep -v '^---' | while read -r line; do say "dmesg: $line"; done
if [ "$ok" = yes ]; then
	say "done: the userspace half of the gauge is on the bench (backup $backup)"
else
	say "the push is on the device but a check failed; the backup is at $backup and the RESTORE note beside it puts the old files back"
	exit 2
fi
