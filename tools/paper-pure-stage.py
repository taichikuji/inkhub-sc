#!/usr/bin/env python3
"""Assemble already-built shared artifacts. Never runs a build or touches a tablet."""
from pathlib import Path
import hashlib
import json
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'out/paper-pure'
DEST = '/home/root/inkhub-dev'


def stage():
    target = Path(tempfile.mkdtemp(prefix='payload-', dir=OUT))

    def copy(source, relative, executable=False):
        source = ROOT / source
        dest = target / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, dest)
        dest.chmod(0o755 if executable else 0o644)

    for name in ('remarkable-session paper-pure-bridge libra2-reader libra2-powerd libra2-orientd '
                 'remarkable-power-request libra2-2048 libra2-blocks libra2-calculator '
                 'libra2-calibred libra2-chess libra2-files libra2-fiveletters libra2-localsend '
                 'libra2-minesweeper libra2-notes libra2-pomodoro libra2-solitaire '
                 'libra2-stats libra2-sudoku').split():
        source = OUT / name
        with source.open('rb') as binary:
            elf = binary.read(20)
        if len(elf) != 20 or elf[:6] != b'\x7fELF\x02\x01' or elf[18:20] != b'\xb7\x00':
            raise ValueError(f'Not an aarch64 executable: {source}')
        copy(source, f'bin/{name}', True)
    pins = {
        'rclone': 'd7ecfc17726b34f95c5f7ea9470862c2aef53dce1bb0677b83142ca38503f489',
        'fastfetch': '08d953f0dbb504b2e8327f276e93661c68755e41efa99ce2fecaeea43916edfa',
        'dufs': '5753d125dedb51bc4194e491de7d9081d7a1914a62c1fb4390d68ae55620334b',
    }
    for name, digest in pins.items():
        source = OUT / 'tools' / name
        if hashlib.sha256(source.read_bytes()).hexdigest() != digest:
            raise ValueError(f'Unexpected {name} binary')
        copy(source, f'bin/{name}', True)
    curl_assets = OUT / 'curl-assets'
    subprocess.run(['shasum', '-a', '256', '-c', 'SHA256SUMS'], cwd=curl_assets, check=True)
    copy(curl_assets / 'curl', 'bin/curl', True)
    copy(curl_assets / 'LICENCE-curl', 'licences/LICENCE-curl')
    package_assets = OUT / 'package-assets'
    subprocess.run(['shasum', '-a', '256', '-c', 'SHA256SUMS'], cwd=package_assets, check=True)
    copy(package_assets / 'minisign', 'bin/minisign', True)
    copy(package_assets / 'package-worker', 'startup/package-worker', True)
    for name in ('minisign', 'libsodium'):
        copy(package_assets / f'LICENCE-{name}', f'licences/LICENCE-{name}')
    for name in ('primary', 'reserve'):
        copy(f'br2-external/configs/inkhub-keys/{name}.pub', f'package-keys/{name}.pub')
    for name in ('package-apply.sh', 'package-finish.sh'):
        copy(f'tools/remarkable-startup/{name}', f'startup/{name}', True)
    copy('tools/remarkable-weather.sh', 'bin/remarkable-weather', True)
    copy('tools/remarkable-weather-curl.sh', 'bin/remarkable-weather-curl', True)
    copy('br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-weather',
         'bin/libra2-weather', True)
    for name in ('session.sh stock-updates.sh power-policy.sh power-off.sh paper-pure-boot.sh '
                 'paper-pure-recover.sh paper-pure-autosleep.sh paper-pure-install.sh paper-pure-uninstall.sh '
                 'inkhub-power.service inkhub-paper-pure-boot.service').split():
        copy(f'tools/remarkable-startup/{name}', f'startup/{name}', name.endswith('.sh'))
    copy('tools/remarkable-startup/inkhub.service.pure', 'startup/inkhub.service')
    copy('tools/paper-pure-trial-power.conf', 'preferences/power.conf')
    for name in ('resolve', 'opds', 'sync', 'share', 'usb-share', 'calibre'):
        copy(f'tools/remarkable-{name}.sh', f'bin/remarkable-{name}', True)
    for name in ('opds', 'sync', 'share-wifi', 'calibre'):
        copy(f'mainline/rootfs/usr/sbin/libra2-{name}', f'bin/libra2-{name}', True)
    for name in ('opds', 'calibre', 'share', 'sync'):
        copy(f'tools/remarkable-{name}.conf', f'{name}.conf')
    for tree in ('fonts', 'engine-data', 'dictionary'):
        shutil.copytree(ROOT / 'out/remarkable-payload-assets' / tree, target / tree)
    shutil.copytree(OUT / 'app-assets', target / 'app-assets')
    shutil.copytree(ROOT / 'mainline/rootfs/usr/share/inkhub/share', target / 'share')
    copy('tools/remarkable-shell/inkhub.rc', 'share/inkhub-shell.rc')
    copy('out/remarkable-fastfetch-assets/logo.txt', 'share/fastfetch/logo.txt')
    config = (ROOT / 'tools/remarkable-fastfetch/config.jsonc').read_text().replace('@INKHUB_ROOT@', DEST)
    (target / 'share/fastfetch/config.jsonc').write_text(config)
    version = (ROOT / 'VERSION').read_text().strip()
    revision = subprocess.check_output(['git', 'rev-parse', '--short', 'HEAD'], cwd=ROOT, text=True).strip()
    (target / 'share/fastfetch/build.txt').write_text(
        f'INKHUB_OS="InkHub {version}"\nINKHUB_BUILD="{revision}-paper-pure-dev"\n')
    copy('out/remarkable-fastfetch-assets/LICENCE-fastfetch', 'licences/LICENCE-fastfetch')
    copy('out/remarkable-cloud-assets/LICENCE-rclone', 'licences/LICENCE-rclone')
    for licence in ('MIT', 'APACHE'):
        copy(f'out/paper-pure/tools/LICENCE-dufs-{licence}', f'licences/LICENCE-dufs-{licence}')
    copy('br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name', 'os-name')
    copy('out/remarkable-payload-assets/splash.pgm', 'splash.pgm')
    for directory in ('books', 'notes', 'data', 'cache', 'run', 'sleep', 'preferences/sync',
                      'user-fonts', 'user-dictionaries', 'app-manifests/reader', 'packages/staged',
                      'packages/installed', 'packages/backups', 'books/Updates'):
        (target / directory).mkdir(parents=True, exist_ok=True)
    (target / 'app-manifests/reader/app.conf').write_text('name=Reader\nexec=libra2-reader\nopens=epub\nsystem=yes\n')
    (target / 'app-manifests/reader/libra2-reader').symlink_to('../../bin/libra2-reader')
    subprocess.run(['python3', str(ROOT / 'tools/remarkable-koreader-assets.py'),
                    'aarch64', '--stage-into', str(target)], check=True)
    (target / 'build-epoch').write_text(f'{int(time.time())}\n')
    files = {str(path.relative_to(target)): hashlib.sha256(path.read_bytes()).hexdigest()
             for path in sorted(target.rglob('*')) if path.is_file() and not path.is_symlink()}
    (target / 'FILES.sha256').write_text(''.join(f'{digest}  {path}\n' for path, digest in files.items()))
    print(json.dumps({'payload': str(target), 'files': len(files)}))


if __name__ == '__main__':
    stage()
