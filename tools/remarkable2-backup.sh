#!/usr/bin/env bash
# Back up the reMarkable 2 user's data to the Max. The device is only read.
#
#   tools/remarkable2-backup.sh [--dry-run]
#
# One tar.gz is streamed from the device through this machine to the build
# box (ssh alias max) without landing on the laptop. It holds, relative to
# /home/root so that it unpacks straight over the live store:
#   .local/share/remarkable   xochitl's notebooks, documents, thumbnails
#   .config/remarkable        xochitl.conf, wifi_networks.conf, csl.conf
# Beside it go read-only copies of the panel waveform /var/lib/uboot/*.wbf
# and the identity files (/etc/os-release, /etc/version, uname -a, the
# device-tree model), and a manifest with sizes, counts and sha256 sums.
#
# On the Max it writes
#   ~/build/rm2-backup/<stamp>-rm2-home.tgz
#   ~/build/rm2-backup/<stamp>-rm2-device/  *.wbf os-release version uname model manifest.txt
# and verifies the archive there: tar tzf, an entry count against the
# device's own count taken before and after the stream, and sha256 sums.
#
# Rules this script keeps: nothing on the device is created or changed (it
# does not even make /home/root/inkhub-dev), xochitl keeps running, no
# service is touched, nothing reads /dev/mmcblk* and nothing under
# /var/lib/uboot beyond the waveform file. Partition images are deliberately
# not taken here. The store is live while it is read, so the archive is
# crash-consistent at best: take it while the tablet is idle, and the script
# fails if the file count changed while it streamed.
#
# Both tablets answer at 10.11.99.1, so the model is read first and anything
# but "reMarkable 2.0" is refused.
#
# Restore, by hand, never by this script. Check the model first, stop
# xochitl, unpack over /home/root, start it again; xochitl re-indexes on
# start. The archive paths are relative, so the cd is what places them:
#   ssh max 'cat ~/build/rm2-backup/<stamp>-rm2-home.tgz' \
#     | ssh -i ~/.ssh/libra2_ed25519 -o BatchMode=yes root@10.11.99.1 \
#         'systemctl stop xochitl && cd /home/root && tar xzf - && sync && systemctl start xochitl'
# To restore one notebook only, add its two ids as tar members:
#   ... 'cd /home/root && tar xzf - .local/share/remarkable/xochitl/<id>*'
# The waveform copy is a record for the display work, never written back.
set -euo pipefail
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${REMARKABLE_HOST:-root@10.11.99.1}"
max="${MAX_HOST:-max}"
dest="${RM2_BACKUP_DIR:-build/rm2-backup}"   # under \$HOME on the Max
dry=no; [[ "${1:-}" == "--dry-run" ]] && dry=yes
opts=(-i "$key" -o BatchMode=yes -o StrictHostKeyChecking=accept-new
      -o ConnectTimeout=10 -o ServerAliveInterval=10 -o ServerAliveCountMax=3)
say() { printf 'rm2-backup: %s\n' "$*"; }
dev() { ssh "${opts[@]}" "$host" "$@"; }
box() { ssh -o BatchMode=yes -o ConnectTimeout=10 "$max" "$@"; }

trees='.local/share/remarkable .config/remarkable'
count_device() {
    # entries and non-directories, in that order, as the tar listing counts them
    dev "cd /home/root && find $trees | wc -l && find $trees ! -type d | wc -l" | tr -d ' '
}

model=$(dev 'tr -d "\000" </proc/device-tree/model')
[[ "$model" == "reMarkable 2.0" ]] || { say "expected reMarkable 2.0 at $host, found: $model"; exit 2; }
version=$(dev 'cat /etc/version')
img=$(dev 'sed -n "s/^IMG_VERSION=//p" /etc/os-release' | tr -d '"')
say "$model, OS $img, /etc/version $version"

before=$(count_device)
entries_before=$(printf '%s\n' "$before" | sed -n 1p)
files_before=$(printf '%s\n' "$before" | sed -n 2p)
usage=$(dev "cd /home/root && du -sk $trees" | tr '\t' ' ')
notebooks=$(dev 'ls /home/root/.local/share/remarkable/xochitl 2>/dev/null | grep -c "\.metadata$" || true')
say "device: $entries_before entries, $files_before files, $notebooks notebook metadata files"
printf '%s\n' "$usage" | sed 's/^/rm2-backup:   /'
wbf=$(dev 'ls /var/lib/uboot/*.wbf')
say "waveform: $wbf"

stamp=$(date -u +%Y%m%dT%H%M%SZ)
tgz="$dest/$stamp-rm2-home.tgz"
side="$dest/$stamp-rm2-device"
if [[ $dry == yes ]]; then
    say "dry run: would write ~/$tgz and ~/$side/ on $max"
    exit 0
fi

box "mkdir -p ~/$side"
say "streaming the home store to $max:~/$tgz"
dev "cd /home/root && tar cf - $trees | gzip -c" | box "cat > ~/$tgz"

say "copying the waveform and the identity files"
dev 'cd /var/lib/uboot && tar cf - *.wbf' | box "cd ~/$side && tar xf -"
dev 'cat /etc/os-release' | box "cat > ~/$side/os-release"
dev 'cat /etc/version' | box "cat > ~/$side/version"
dev 'uname -a' | box "cat > ~/$side/uname"
dev 'tr -d "\000" </proc/device-tree/model; echo' | box "cat > ~/$side/model"
wbf_device_sum=$(dev 'sha256sum /var/lib/uboot/*.wbf' | cut -d' ' -f1)

after=$(count_device)
entries_after=$(printf '%s\n' "$after" | sed -n 1p)
files_after=$(printf '%s\n' "$after" | sed -n 2p)

say "verifying on $max"
listing=$(box "tar tzf ~/$tgz")
entries_tar=$(printf '%s\n' "$listing" | wc -l | tr -d ' ')
files_tar=$(printf '%s\n' "$listing" | grep -vc '/$' || true)
size=$(box "stat -f %z ~/$tgz")
sums=$(box "cd ~/$side && shasum -a 256 ../$stamp-rm2-home.tgz *.wbf os-release version uname model")
wbf_max_sum=$(printf '%s\n' "$sums" | grep '\.wbf$' | cut -d' ' -f1)

status=ok
[[ "$entries_tar" == "$entries_after" && "$files_tar" == "$files_after" ]] || status=mismatch
[[ "$entries_before" == "$entries_after" && "$files_before" == "$files_after" ]] || status=changed
[[ "$wbf_device_sum" == "$wbf_max_sum" ]] || status=wbf-mismatch

{
    printf 'reMarkable 2 backup %s\n' "$stamp"
    printf 'device %s, OS %s, /etc/version %s\n' "$model" "$img" "$version"
    printf 'archive %s: %s bytes, %s entries, %s files\n' "$stamp-rm2-home.tgz" "$size" "$entries_tar" "$files_tar"
    printf 'device count before: %s entries, %s files; after: %s entries, %s files\n' \
        "$entries_before" "$files_before" "$entries_after" "$files_after"
    printf 'notebook metadata files: %s\n' "$notebooks"
    printf 'device du -sk:\n%s\n' "$usage"
    printf 'waveform sha256 on the device: %s\n' "$wbf_device_sum"
    printf 'status: %s\n' "$status"
    printf 'sha256:\n%s\n' "$sums"
} | box "cat > ~/$side/manifest.txt"

box "cat ~/$side/manifest.txt" | sed 's/^/rm2-backup:   /'
case $status in
    ok) say "done: ~/$tgz and ~/$side/ on $max" ;;
    changed) say "the store changed while it streamed (counts differ before and after); run again while the tablet is idle"; exit 1 ;;
    mismatch) say "the archive count does not match the device count; do not trust this archive"; exit 1 ;;
    wbf-mismatch) say "the waveform copy does not match the device's sha256"; exit 1 ;;
esac
