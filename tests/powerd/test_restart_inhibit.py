"""Run the actual init helper: restarting powerd must not steal Reader's key."""
from pathlib import Path
import re
import subprocess
import tempfile

root = Path(__file__).resolve().parents[2]
source = (root / 'br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power').read_text()
helper = re.search(r'^clear_stale_inhibit\(\) \{.*?^\}', source, re.M | re.S).group()
with tempfile.TemporaryDirectory() as tmp:
    directory = Path(tmp)
    hook = directory / 'inhibit'
    proc = directory / 'proc'
    (proc / '123').mkdir(parents=True)
    for contents, kept in [('123\n', True), ('456\n', False), ('', True), ('manual\n', True), ('0\n', True)]:
        hook.write_text(contents)
        subprocess.run(['sh', '-ec', helper + '\nsay() { :; }; clear_stale_inhibit'],
                       env={'INHIBIT_FILE': str(hook), 'POWER_PROC_DIR': str(proc)}, check=True)
        assert hook.exists() == kept, contents
        if kept:
            assert hook.read_text() == contents
print('power service restart: five inhibitor cases passed')
