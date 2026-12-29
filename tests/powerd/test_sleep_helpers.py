"""Run actual pm helpers against inert supply, clock, and deadline files."""
import os
from pathlib import Path
import re
import subprocess
import tempfile

repo = Path(__file__).resolve().parents[2]
source = (repo / 'br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/pm').read_text()
names = ['select_wifi_suspend_policy', 'read_first_line', 'is_uint', 'battery_dir', 'battery_capacity',
         'supply_online', 'external_power', 'load_poweroff_deadline', 'poweroff_due',
         'bluetooth_suspend', 'bluetooth_resume', 'finish_scheduled_poweroff', 'trim']
functions = '\n'.join(re.search(r'^' + n + r'\(\) \{.*?^\}', source, re.M | re.S).group() for n in names)
with tempfile.TemporaryDirectory() as d:
    root = Path(d)
    bat = root / 'supplies/bd71828_bat'
    ac = root / 'supplies/bd71828_ac'
    bat.mkdir(parents=True); ac.mkdir()
    (bat / 'type').write_text('Battery\n'); (bat / 'capacity').write_text('57\n')
    (ac / 'type').write_text('Mains\n'); (ac / 'online').write_text('0\n')
    (root / 'uptime').write_text('100.00 0.0\n')
    (root / 'pm.lock.deadline').write_text(f'{os.getpid()} 1900 30\n')
    (root / 'bluetooth/hci0').mkdir(parents=True)
    bt = root / 'bt-init'
    bt.write_text('#!/bin/sh\nprintf "%s\\n" "$1" >>"' + str(root / 'bt-trace') + '"\n')
    bt.chmod(0o755)
    prelude = functions + '\n' + f'''
TAB='\t'
POWER_SUPPLY_DIR='{root}/supplies'
BATTERY_DIR="$POWER_SUPPLY_DIR/battery"
POWER_SUPPLY_AC=ac
POWER_SUPPLY_USB=usb
PM_LOCK_FILE='{root}/pm.lock'
BOOT_CLOCK_FILE='{root}/uptime'
CFG_power_off_minutes=30
WAKE_IN=""
BT_RESTORE=0
BT_INIT='{root}/bt-init'
POWER_BLUETOOTH_CLASS='{root}/bluetooth'
run_quiet() {{ "$@"; }}
say() {{ :; }}
load_config() {{ :; }}
'''
    def run(code, expected):
        result = subprocess.run(['sh', '-c', prelude + code], text=True, capture_output=True, timeout=10)
        assert result.returncode == 0, result.stderr
        assert result.stdout.strip() == expected, (code, result.stdout, expected)
    run('battery_capacity', '57')
    run('load_poweroff_deadline; echo "$AUTO_DEADLINE $WAKE_IN"', '1900 1800')
    run('WAKE_IN=30; load_poweroff_deadline; echo "$AUTO_DEADLINE $WAKE_IN"', '1900 30')
    run('CFG_power_off_minutes=0; load_poweroff_deadline; echo "$AUTO_DEADLINE:$WAKE_IN"', '0:')
    run('CFG_power_off_minutes=15; load_poweroff_deadline; echo "$AUTO_DEADLINE:$WAKE_IN"', '0:')
    (ac / 'online').write_text('1\n')
    run('load_poweroff_deadline; echo "$AUTO_DEADLINE:$WAKE_IN"', '0:')
    (ac / 'online').write_text('0\n')
    run('load_poweroff_deadline; wake_reason=alarm; poweroff_due && echo off || echo awake', 'awake')
    (root / 'uptime').write_text('1900.00 0.0\n')
    run('load_poweroff_deadline; wake_reason=alarm; poweroff_due && echo off || echo awake', 'off')
    run('load_poweroff_deadline; wake_reason=power-button; poweroff_due && echo off || echo awake', 'awake')
    run('load_poweroff_deadline; wake_reason=alarm; load_config() { CFG_power_off_minutes=0; }; poweroff_due && echo off || echo awake', 'awake')
    run(f'load_poweroff_deadline; wake_reason=alarm; echo 1 >"{ac}/online"; poweroff_due && echo off || echo awake', 'awake')
    (ac / 'online').write_text('0\n')
    (root / 'pm.lock.deadline').write_text('999999999 1900 30\n')
    run('load_poweroff_deadline; echo "$AUTO_DEADLINE:$WAKE_IN"', '0:')
    (root / 'pm.lock.deadline').write_text(f'{os.getpid()} 1900 30\n')
    prelude += """
DRY=0
woke=1
WAKEUP_IRQ_FILE=/dev/null
POWER_RTC_WAKE_ALARM=/dev/null
irqs_before=""
irqs_after=""
POWEROFF_CMD=fake_off
wake_reason_of() { echo alarm; }
battery_sample() { :; }
log_event() { :; }
sysfs_write() { :; }
sync() { :; }
fake_off() { echo poweroff; }
"""
    run('load_poweroff_deadline; finish_scheduled_poweroff || echo restore', 'poweroff')
    run('load_poweroff_deadline; fake_off() { return 1; }; finish_scheduled_poweroff || echo restore', 'restore')
    run('load_poweroff_deadline; woke=0; finish_scheduled_poweroff || echo restore', 'restore')
    run('load_poweroff_deadline; DRY=1; finish_scheduled_poweroff || echo restore', 'restore')
    run('load_poweroff_deadline; wake_reason_of() { echo power-button; }; finish_scheduled_poweroff || echo restore', 'restore')
    run('bluetooth_suspend; bluetooth_resume; bluetooth_resume', '')
    assert (root / 'bt-trace').read_text() == 'stop\nstart\n'
    run('run_quiet() { return 1; }; say() { :; }; bluetooth_suspend || echo refused', 'refused')
    (root / 'bt-trace').unlink()
    (root / 'bluetooth/hci0').rmdir()
    run('bluetooth_suspend; bluetooth_resume', '')
    assert not (root / 'bt-trace').exists()
print('sleep helpers: passed')

# Unsupported RTL8723DS retention falls back for this cycle; other boards and
# the normal down path are unchanged. Execute the actual production helper.
with tempfile.TemporaryDirectory() as d:
    root = Path(d)
    (root / 'rtw88_8723ds').mkdir()
    for requested, present, expected in [('keep', True, 'down'), ('down', True, 'down'), ('keep', False, 'keep')]:
        mod = root if present else root / 'absent'
        code = functions + f'\nPOWER_MODULE_DIR="{mod}"\nCFG_wifi_on_suspend={requested}\nsay() {{ :; }}\nselect_wifi_suspend_policy\necho "$CFG_wifi_on_suspend"'
        result = subprocess.run(['sh', '-c', code], text=True, capture_output=True, check=True)
        assert result.stdout.strip() == expected
print('Wi-Fi retention fallback: 3 checks passed')
