#!/bin/sh
# Nickel/BusyBox. No bus scans, register pokes, mounts or uploads.
set -eu
umask 077
export LC_ALL=C
case "${1:-}" in
    --collect|--libra2|--sample|--private-tree) ;;
    *) echo "Preview: kernel, tree, driver bindings, rails, power, storage and light readings."
       echo "--collect NEW_DIR | --libra2 NEW_DIR (+ NTX identity) | --sample NEW_DIR cold|centre|warm"
       echo "--private-tree NEW_DIR: local binary DTB only if no known sensitive properties"
       exit ;;
esac
out=${2:?new output directory required}
case "$out" in /*) ;; *) exit 2 ;; esac
case "$1:${3:-}" in --sample:cold|--sample:centre|--sample:warm) ;;
    --sample:*) exit 2 ;; esac
mkdir "$out"
# PROBE_ROOT redirects all hardware reads to a test fixture.
root=${PROBE_ROOT:-}
sys=$root/sys
dt=$root/proc/device-tree
[ -d "$dt" ] || dt=$sys/firmware/devicetree/base
fdt=$sys/firmware/fdt
value() {
    if [ -r "$1" ]; then
        tr '\000\t\r\n' '    ' <"$1" | cut -c1-256
    else
        printf unavailable
    fi
}
attr() { printf '%s\t%s\n' "${1#"$root"/}" "$(value "$1")"; }
binding() {
    dest=$(readlink "$1/driver" 2>/dev/null || echo unavailable)
    printf '%s\t%s\n' "${1#"$root"/}" "${dest##*/}"
}
# Only hardware properties. In particular skip chosen, aliases, arbitrary
# strings, network addresses, NVMEM payloads and device identifiers.
tree() {
    cd "$dt"
    find . -type d | sort >"$out/nodes.txt"
    while IFS= read -r node; do
        case "$node" in ./chosen*|./aliases*|./__*|./reserved-memory*) continue ;; esac
        for property in "$node"/*; do
            case "${property##*/}" in
                compatible|status|reg|phandle|*-supply|regulator-name|regulator-*-microvolt|\
                regulator-always-on|regulator-boot-on|regulator-*-in-suspend|\
                interrupts|interrupt-parent|gpios|*-gpios|gpio_*|pwron|\
                linux,code|pinctrl-[0-9]|fsl,pins|clock-frequency|bus-width) ;;
                *) continue ;;
            esac
            [ -f "$property" ] && [ -r "$property" ] || continue
            printf '%s\t' "$property"
            od -An -v -tx1 "$property" | tr -d ' \n'
            printf '\n'
        done
    done <"$out/nodes.txt" >"$out/bindings.tsv"
}
light() {
    found=no
    for dev in "$sys"/class/backlight/*; do
        [ -d "$dev" ] || continue
        found=yes
        for field in brightness actual_brightness max_brightness color max_color; do
            attr "$dev/$field"
        done
    done
    [ "$found" = yes ] || printf 'backlight\tunavailable\n'
}
identity() {
    # Explicit model consent AND known SoC, controller and partition map.
    [ "$(value "$dt/model")" = "Freescale i.MX6SLL NTX Board " ] || return 1
    tr '\000' '\n' <"$dt/compatible" | grep -Fxq fsl,imx6sll || return 1
    disk=$sys/block/mmcblk0
    case "$(readlink -f "$disk")" in */2194000.usdhc/*|*/2194000.mmc/*) ;; *) return 1 ;; esac
    [ "$(cat "$disk/mmcblk0p1/start")" = 49152 ] || return 1
    [ "$(cat "$disk/mmcblk0p2/start")" = 573441 ] || return 1
    [ "$(cat "$disk/mmcblk0p3/start")" = 1359874 ] || return 1
    # Keep the header in memory. Report only five decimal bytes.
    set -- $(dd if="$root/dev/mmcblk0" bs=512 count=1 skip=1024 2>/dev/null | od -An -v -tu1)
    [ "$#" = 512 ] || return 1
    [ "$1 $2 $3 $4 $5 $6 $7 $8 $9 ${10} ${11} ${13}" = "72 87 32 67 79 78 70 73 71 32 118 46" ] || return 1
    for digit in "${12}" "${14}"; do
        [ "$digit" -ge 48 ] && [ "$digit" -le 57 ] || return 1
    done
    [ "${16}" -ge 45 ] && [ "${17}" = 101 ] || return 1
    printf 'ntx.pcb.cpu.rev.lvl.pmic\t%s %s %s %s %s\n' "${17}" "${44}" "${58}" "${59}" "${61}"
}
report() {
    printf 'schema\tinkhub.kobo/1\n'
    if [ "$1" = --sample ]; then
        printf 'ui.warmth\t%s\n' "$3"
        light
        return
    fi
    printf 'kernel\t%s\n' "$(uname -mrv)"
    attr "$dt/model"
    attr "$dt/compatible"
    if [ "$1" = --libra2 ]; then
        identity || printf 'ntx\tunavailable\n'
    fi
    if [ -r "$fdt" ]; then
        printf 'fdt.bytes\t%s\n' "$(wc -c <"$fdt")"
        if [ "$1" = --private-tree ]; then
            # Refuse even a private export if identifiers may be embedded.
            magic=$(od -An -tx1 -N4 "$fdt" | tr -d ' \n')
            [ "$magic" = d00dfeed ] || exit 1
            # Scan a single read in memory, never leave a rejected raw file.
            verdict=$(tr '\000' '\n' <"$fdt" | awk '
                tolower($0) ~ /serial-number|mac-address|bootargs|password|credential|ssid|rng-seed|kaslr-seed/ {bad=1}
                END {if (NR && !bad) print "ok"}')
            [ "$verdict" = ok ] || { echo "DTB withheld" >&2; exit 1; }
            cp "$fdt" "$out/private.dtb"
        fi
    else
        printf 'fdt\tunavailable\n'
        [ "$1" != --private-tree ] || exit 1
    fi
    if [ -d "$dt" ]; then
        (tree)
    else
        printf 'live-tree\tunavailable\n'
    fi
    for bus in platform i2c spi sdio usb; do
        found=no
        for dev in "$sys"/bus/"$bus"/devices/*; do
            [ -d "$dev" ] || continue
            found=yes
            binding "$dev"
        done
        [ "$found" = yes ] || printf '%s\tunavailable\n' "$bus"
    done
    for class in regulator power_supply rtc graphics input net; do
        case "$class" in
            regulator) fields='name state microvolts min_microvolts max_microvolts' ;;
            power_supply) fields='type status capacity voltage_now online temp' ;;
            rtc) fields=name ;;
            graphics) fields='name virtual_size bits_per_pixel' ;;
            input) fields='id/bustype id/vendor id/product' ;;
            net) fields='' ;;
        esac
        found=no
        for dev in "$sys"/class/"$class"/*; do
            [ -d "$dev" ] || continue
            # Some Bluetooth HID supplies encode the remote MAC in their name.
            case "${dev##*/}" in *:*|hid-*|*bluetooth*) continue ;; esac
            case "$class:${dev##*/}" in input:input*|net:wlan[0-9]) ;; input:*|net:*) continue ;; esac
            found=yes
            binding "$dev/device"
            for field in $fields; do attr "$dev/$field"; done
        done
        [ "$found" = yes ] || printf '%s\tunavailable\n' "$class"
    done
    for dev in "$sys"/block/mmcblk[0-9]; do
        [ -d "$dev" ] || { printf 'mmc\tunavailable\n'; continue; }
        attr "$dev/size"
        for part in "$dev"/mmcblk*p*; do
            [ -d "$part" ] || continue
            attr "$part/start"
            attr "$part/size"
        done
    done
    attr "$sys/power/state"
    light
}
report "$@" >"$out/report.tmp"
mv "$out/report.tmp" "$out/report.tsv"
echo "OK $out/report.tsv"
