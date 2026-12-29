#!/usr/bin/env python3
"""Build an isolated systemd test script; output is reviewed before device use."""
from pathlib import Path

base = Path(__file__).resolve().parent / 'remarkable-startup'
prefix = 'inkhub-startup-check'
root = '/run/inkhub-startup-check'
units = {
    'inkhub-select.service': f'{prefix}-select.service',
    'inkhub.service': f'{prefix}-app.service',
    'inkhub-stock-recovery.service': f'{prefix}-recovery.service',
    'xochitl.service': f'{prefix}-stock.service',
}
print('''#!/bin/sh
set -eu
root=/run/inkhub-startup-check
test ! -e "$root"
for unit in select app recovery stock; do
    test ! -e "/run/systemd/system/inkhub-startup-check-$unit.service"
done
mkdir -p "$root/bin" "$root/preferences"
cleanup() {
    systemctl stop inkhub-startup-check-app.service inkhub-startup-check-stock.service inkhub-startup-check-recovery.service inkhub-startup-check-select.service || true
    rm -f /run/systemd/system/inkhub-startup-check-select.service /run/systemd/system/inkhub-startup-check-app.service /run/systemd/system/inkhub-startup-check-stock.service /run/systemd/system/inkhub-startup-check-recovery.service
    systemctl daemon-reload
    systemctl reset-failed inkhub-startup-check-app.service inkhub-startup-check-select.service 2>/dev/null || true
    rm -rf "$root"
}
trap cleanup EXIT HUP INT TERM
''')
print(f"cat > \"$root/select.sh\" <<'SELECT'\n{(base / 'select.sh').read_text()}SELECT")
for source, dest in units.items():
    if source == 'xochitl.service':
        content = '[Unit]\nDescription=Harmless stock startup stand-in\n' + (base/'xochitl.conf').read_text().replace('[Unit]\n','')
        content += f'\n[Service]\nType=oneshot\nExecStart=/usr/bin/touch {root}/stock-started\nRemainAfterExit=yes\n'
    else:
        content = (base/source).read_text()
    for a,b in units.items():
        content = content.replace(a,b)
    content = content.replace('/home/root/inkhub-dev/startup/select.sh',root+'/select.sh')
    content = content.replace('/home/root/inkhub-dev',root)
    content = content.replace('/run/inkhub-startup/inkhub',root+'/state/inkhub')
    if source == 'inkhub-select.service':
        content = content.replace('[Service]', f'[Service]\nEnvironment=INKHUB_REMARKABLE_ROOT={root} INKHUB_STARTUP_STATE={root}/state')
    if source == 'inkhub.service':
        content = content.replace('ExecStartPre='+root+'/bin/remarkable-display-init', 'ExecStartPre=/bin/true')
        content = content.replace('ExecStart=/bin/sh '+root+'/startup/session.sh', 'ExecStart=/bin/sh '+root+'/app.sh')
    print(f"cat > /run/systemd/system/{dest} <<'UNIT'\n{content}UNIT")
print('''
for file in remarkable-session libra2-reader; do
    printf '#!/bin/sh\\nexit 0\\n' > "$root/bin/$file"
    chmod 700 "$root/bin/$file"
done
printf '123\\n' > "$root/build-epoch"
printf 'inkhub\\n' > "$root/preferences/startup"
printf '#!/bin/sh\\nexit 1\\n' > "$root/bin/remarkable-boot-key"
chmod 700 "$root/bin/remarkable-boot-key"
printf '#!/bin/sh\\nsleep 60\\n' > "$root/app.sh"
systemctl daemon-reload
systemctl start inkhub-startup-check-stock.service inkhub-startup-check-app.service
systemctl is-active --quiet inkhub-startup-check-app.service
test ! -e "$root/stock-started"
echo 'PASS: released left page button selects only InkHub'
systemctl stop inkhub-startup-check-app.service inkhub-startup-check-select.service
printf '#!/bin/sh\\nexit 0\\n' > "$root/bin/remarkable-boot-key"
systemctl start inkhub-startup-check-stock.service inkhub-startup-check-app.service
test -e "$root/stock-started"
! systemctl is-active --quiet inkhub-startup-check-app.service
echo 'PASS: held left page button selects only stock'
systemctl stop inkhub-startup-check-stock.service inkhub-startup-check-select.service
rm "$root/stock-started"
printf '#!/bin/sh\\nexit 1\\n' > "$root/bin/remarkable-boot-key"
printf '#!/bin/sh\\nexit 7\\n' > "$root/app.sh"
systemctl start inkhub-startup-check-app.service || true
for n in 1 2 3 4 5; do
    test ! -e "$root/stock-started" || break
    sleep 1
done
test -e "$root/stock-started"
test ! -e "$root/state/inkhub"
echo 'PASS: failed InkHub recovers stock'
systemctl stop inkhub-startup-check-stock.service inkhub-startup-check-select.service inkhub-startup-check-recovery.service
systemctl reset-failed inkhub-startup-check-app.service
rm "$root/stock-started"
printf '#!/bin/sh\\nsleep 60\\n' > "$root/bin/remarkable-boot-key"
systemctl start inkhub-startup-check-stock.service
test -e "$root/stock-started"
test ! -e "$root/state/inkhub"
echo 'PASS: stalled key probe times out and stock starts'
''')
