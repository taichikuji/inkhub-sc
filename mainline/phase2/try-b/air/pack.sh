# Sourced only by bundle.sh in its private working directory.
grep -qx CONFIG_OF_DYNAMIC=y "$kernel/.config"
grep -qx CONFIG_RTW88_8723DS=m "$kernel/.config"
grep -qx CONFIG_BT_HCIUART=m "$kernel/.config"
cp "$here/air.lock" "$here/../firmware.lock" "$out/"
cp /usr/share/common-licenses/{GPL-2,LGPL-2.1} "$out/notices/"
"${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc" ${CFLAGS:-} -Os -Wall -Werror -static-libgcc -s \
    "$here/air/bt-info.c" -o bt-info
if [ "$5" = integrated ]; then
    # launcher.sh already checked the complete upstream partition digest.
    # Send the passive NTX checker with the pinned payload, outside fastboot.
    mkdir -p reader/apps reader/usr/share/fonts reader/bin
    rustc --edition 2021 --target armv7-unknown-linux-gnueabihf \
        -C linker="${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc" \
        ${CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS:-} \
        --remap-path-prefix="$out=inkhub" -C panic=abort -C opt-level=s -C strip=symbols "$out/libra2-b-light.rs" -o reader/bin/light-reference
    debugfs -R 'rdump /apps/reader reader/apps' stock-release.ext4 2>reader.log
    debugfs -R 'rdump /usr/share/fonts/reader reader/usr/share/fonts' stock-release.ext4 2>>reader.log
    debugfs -R 'rdump /usr/share/crengine-ng reader/usr/share' stock-release.ext4 2>>reader.log
    (
        cd reader
        digest=$(find apps usr -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum)
        test "${digest%% *}" = 5d2b2fe88c92f80732e0f69d8616b2192c7785ef780bade16252811d4c3d9437
        mkdir -p usr/bin
        install -m 0755 ../launcher usr/bin/libra2-launcher2
        tar --sort=name --mtime=@0 --owner=0 --group=0 --mode='u+rwX,go+rX' -czf "$out/reader.tar.gz" \
            apps/reader usr/share/fonts/reader usr/share/crengine-ng bin/light-reference usr/bin/libra2-launcher2
    )
    sed -i 's/the launcher$/the launcher, Reader, fonts, styles/' "$out/notices/launcher.txt"
    (cd "$out"; sha256sum reader.tar.gz | sed 's@  reader@  /tmp/reader@') >reader.sha256
    sed -i '/^usr\/bin\/libra2-launcher2 file /d' extra
    cp "$here/session.py" "$here/SESSION.md" "$out/"
    cat >>extra <<SPEC
etc/reader.sha256 file mode=0400 src=reader.sha256
bin/reader-stage file mode=0700 src=$here/reader-stage
bin/library file mode=0755 src=$here/library
bin/radio-command file mode=0755 src=$here/radio-command
bin/radio-ui file mode=0755 src=$here/air/ui
bin/ui-wlan file mode=0400 src=$here/air/ui-wlan
bin/ui-lease file mode=0700 src=$here/air/ui-lease
bin/ui-wifi file mode=0755 src=$here/air/client
bin/ui-bt symlink target=ui-wifi
bin/wpa_passphrase file mode=0755 src=root/usr/bin/wpa_passphrase
SPEC
else
    cp "$here/air/connect.py" "$out/"
    sed -i 's@-c /bin/radio-command@-c /bin/air-command@' radio-init
    grep -q ' -c /bin/air-command$' radio-init
    printf 'etc\nlib\n' >>dirs
    echo 'lib/firmware dir mode=0700' >>extra
    echo "bin/air-command file mode=0755 src=$here/air/command" >>extra
fi
cat >>extra <<SPEC
bin/air-cycle file mode=0755 src=$here/air/cycle
bin/bt-info file mode=0755 src=bt-info
bin/air-wifi file mode=0755 src=$here/air/wifi
bin/lease file mode=0755 src=$here/air/lease
bin/wpa_supplicant file mode=0755 src=root/usr/sbin/wpa_supplicant
bin/wpa_cli file mode=0755 src=root/usr/sbin/wpa_cli
bin/debugfs file mode=0755 src=root/usr/sbin/debugfs
etc/bt.allow file mode=0400 src=bt.allow
etc/wifi.sha256 file mode=0400 src=wifi.sha256
lib/firmware/rtw88 dir mode=0700
lib/firmware/rtl_bt dir mode=0700
SPEC
for lib in libblkid.so.1 libuuid.so.1 libcom_err.so.2 libe2p.so.2 libext2fs.so.2 libss.so.2 libnl-3.so.200 libnl-genl-3.so.200 \
    libm.so.6 libnl-route-3.so.200 libpcsclite.so.1 libssl.so.3 libcrypto.so.3 libzstd.so.1 \
    libdbus-1.so.3 libsystemd.so.0 libcap.so.2 libreadline.so.8 libtinfo.so.6; do
    echo "lib/$lib file mode=0755 src=root/usr/lib/arm-linux-gnueabihf/$lib" >>extra
done
# Use the installer's reviewed pair list, never the installer itself.
awk '/^BT_(FW|CONFIG)_KNOWN_GOOD="/ { allow=1; next }
     /^"/ { allow=0 }
     allow && length($1)==64 && $3 ~ /^rtl8723d_(fw|config)$/ { print $1,$2,$3 }' \
    "$repo/installer/harvest-bt-firmware.sh" >bt.allow
grep -q ' rtl8723d_fw$' bt.allow
grep -q ' rtl8723d_config$' bt.allow
while read -r sha name url; do
    src=$cache/${name##*/}
    [ -f "$src" ] || curl -fsSL "$url" -o "$src"
    echo "$sha  $src" | sha256sum -c -
    echo "lib/firmware/$name file mode=0400 src=$src" >>extra
    echo "$sha  /lib/firmware/$name" >>wifi.sha256
    if [[ $name == *.txt ]]; then cp "$src" "$out/notices/"; fi
done < <(grep '  rtw88/' "$out/firmware.lock")
grep -q '/rtw8723d_fw.bin$' wifi.sha256
grep -q '/LICENCE.rtlwifi_firmware.txt$' wifi.sha256
for obj in drivers/net/wireless/realtek/rtw88/rtw88_{core,sdio,8723x,8723d,8723ds} \
           lib/crc/crc-ccitt drivers/bluetooth/{btrtl,hci_uart} libra-air/libra_air; do
    "${CROSS_COMPILE:-arm-linux-gnueabihf-}strip" --strip-debug "$kernel/$obj.ko" -o "${obj##*/}.ko"
    echo "${obj##*/}.ko file mode=0400 src=${obj##*/}.ko" >>extra
done

# A local D-Bus and SBC-only A2DP source. No service activation or systemd.
cp "$here/audio.lock" "$out/"
for app in dbus-daemon bluetoothctl bluealsa bluealsa-cli; do
    echo "bin/$app file mode=0755 src=root/usr/bin/$app" >>extra
done
cat >>extra <<SPEC
bin/bluetoothd file mode=0755 src=root/usr/libexec/bluetooth/bluetoothd
bin/air-audio file mode=0755 src=$here/air/audio
etc/audio.conf file mode=0600 src=$here/air/audio.conf
etc/pulse.raw file mode=0400 src=pulse.raw
SPEC
# Two short low-amplitude 440 Hz test pulses, 44.1 kHz stereo S16_LE.
python3 - <<'PY'
import math, struct
with open('pulse.raw', 'wb') as out:
    for i in range(88200):
        j = i % 44100
        gain = max(0, min(1, (j-13230)/882, (30870-j)/882))
        sample = round(1024 * gain * math.sin(2*math.pi*440*i/44100))
        out.write(struct.pack('<hh', sample, sample))
PY
for lib in libasound.so.2 libfreeaptx.so.0 libbluetooth.so.3 \
    libgio-2.0.so.0 libglib-2.0.so.0 libatomic.so.1 libpcre2-8.so.0 libgobject-2.0.so.0 libffi.so.8 libgcc_s.so.1 libgmodule-2.0.so.0 \
    libmount.so.1 libselinux.so.1 liblc3.so.1 libldacBT_abr.so.2 libldacBT_enc.so.2 libmp3lame.so.0 libmpg123.so.0 libopus.so.0 \
    libsbc.so.1 libspandsp.so.2 libtiff.so.6 libwebp.so.7 libsharpyuv.so.0 liblzma.so.5 libLerc.so.4 \
    libstdc++.so.6 libjbig.so.0 libjpeg.so.62 libdeflate.so.0 libapparmor.so.1 libexpat.so.1 \
    libaudit.so.1 libcap-ng.so.0 libdw.so.1 libelf.so.1 libbz2.so.1.0 libudev.so.1; do
    echo "lib/$lib file mode=0755 src=root/usr/lib/arm-linux-gnueabihf/$lib" >>extra
done
