# InkHub 1.0.1 · Kobo Libra 2 E70K10B · USB RAM session

For the owner of the verified rev B unit only. No installation. Start charged
and keep the USB cable connected. No global session deadline. No automatic
sleep or battery cutoff managed by InkHub. Do not leave it unattended.

## Start on macOS

Use a fresh folder in ~/Documents/projects/inkhub-testing. Verify the archive
digest against the handoff before extracting. From the extracted directory run

```sh
umask 077
shasum -a 256 -c SHA256SUMS || exit 1
KEY=../libra2-b-checkpoint/owner
RECORD="$HOME/.inkhub/libra2-b.json"
sh prepare.sh "$KEY.pub" ui "$RECORD" && sh boot-ram.sh ui
```

Follow the five printed steps. Hold the upper page button while connecting USB
to the powered-off Kobo. Do not press Power. Only fastboot boot is used.
The screen may stay unchanged until start. Reuse the same key and signed record.
Keep ui.img private. Do not upload it, progress archives, network data or logs.

Look for InkHub USB Try and set IFACE to its current interface. Confirm that
192.168.2.2 routes to that interface before first contact. The client trusts
the first host key over the direct cable and pins it in session.hosts.

```sh
networksetup -listallhardwareports
IFACE=en20   # replace if different
sudo ifconfig "$IFACE" inet 192.168.2.1 netmask 255.255.255.0 up
route -n get 192.168.2.2 | grep interface
python3 -B session.py start "$KEY" "/path/to/book.epub"
```

Replace the example with one or more trusted DRM-free EPUBs or omit it.
Use under 48 MiB total. Add --resume progress-….tar on a subsequent boot with
the same book names. Startup sends the verified launcher and Reader over SSH.
If a transfer breaks, reconnect, restore the host address and repeat the same
start command. Keep session.hosts. For an already running session use check.
If startup reached hardware initialization and failed, use recover.

## One integrated acceptance session

- [ ] Skip setup. Check portrait orientation, touch navigation, page buttons,
      clock (UTC), open the book, read normally and return Home.
- [ ] Run `python3 -B session.py check "$KEY"`. Expect configured USB,
      four ro=1 lines, Launcher running, increasing frame count, fault=0
      and a supported charger state. Battery percentage is unavailable.
- [ ] WiFi settings support WPA2-Personal AES, printable ASCII passphrase and
      a private IPv4 LAN outside the USB subnet. Check the IP. Disconnect
      before enabling Bluetooth. No network secrets survive reboot.
- [ ] At low volume, enable Bluetooth, pair and connect an SBC headset.
      Listen for two test pulses. PCM submission alone does not confirm sound.
      Turn Bluetooth off. General media playback is not included.
- [ ] At Home with Reader closed and both radios off, optionally run
      `python3 -B session.py pause "$KEY"` then
      `python3 -B session.py resume "$KEY"`. Keep USB connected and avoid
      input while paused. CPU and USB remain awake. No deep suspend.
- [ ] Run check again. Stop on a fault. Frontlight is electrically disabled
      because a startup OVP event remains uncharacterized. Leave its UI alone.

After an accidental detach macOS can lose its manual IP. Reidentify IFACE,
repeat ifconfig, check routing and use check. Radios can shut down on detach.
A latched fault requires a clean return to Nickel.

## Finish

Close the book first. Save is optional and exports only Reader state.
Verify the private archive was saved before finishing. Everything else in RAM
is discarded. The USB interface may disappear as reboot begins.

```sh
python3 -B session.py save "$KEY"
python3 -B session.py finish "$KEY"
```

Finish requests radio and panel shutdown, checks readbacks and reboots.
Confirm Nickel. If normal startup or finish cannot complete, use
`python3 -B session.py recover "$KEY"` over the same authenticated link.
It requests shutdown and reboot without requiring a healthy UI.
If the temporary address remains, remove it only from the verified USB interface
with `sudo ifconfig "$IFACE" inet 192.168.2.1 -alias`.
On Linux use `ip -br link`, `sudo ip addr replace 192.168.2.1/24 dev "$IFACE"`,
`sudo ip link set "$IFACE" up`, `ip route get 192.168.2.2`, and finally
`sudo ip addr del 192.168.2.1/24 dev "$IFACE"`.
