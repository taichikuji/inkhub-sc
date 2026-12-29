#!/usr/bin/env python3
"""Assemble a complete private acceptance kit from a clean staged payload.

This is a fresh-install archive, NOT the runtime-only package-worker format.
No device is contacted. Exact files, modes and safe links are signed in its
manifest; customer publication still requires fresh-install acceptance.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('audit', ROOT / 'tools/beta-payload-audit.py')
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)
spec = importlib.util.spec_from_file_location('ota_feed', ROOT / 'tools/remarkable-ota-feed.py')
ota = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ota)
MODELS = {'remarkable-1': 'reMarkable 1.0', 'remarkable-2': 'reMarkable 2.0',
          'remarkable-paper-pure': 'reMarkable Tatsu'}
TREES = {'bin', 'startup', 'app-assets', 'app-manifests', 'licences', 'package-keys',
         'fonts', 'engine-data', 'dictionary', 'share'}
FILES = {'opds.conf', 'calibre.conf', 'share.conf', 'sync.conf', 'os-name',
         'splash.pgm', 'chooser.pgm', 'build-epoch'}
RUNTIME_NAMES = ['remarkable-session', 'libra2-reader', 'libra2-calibred'] + [
    'libra2-' + name for name in audit.APPS]


def linked_within(path, root):
    return any(p.is_symlink() for p in (path, *path.parents) if p.is_relative_to(root))


def ota_inputs(url, package, public_key, device, version, build):
    """No default host: require the explicit platform endpoint and release trust."""
    ota.https_url(url)
    parsed = urlsplit(url)
    if parsed.path != f'/updates/{ota.TARGETS[device]}.json' or parsed.query:
        raise ValueError('OTA URL must use the selected platform endpoint without a query')
    if not ota.integer(build, 1, 2**64 - 1):
        raise ValueError('Invalid release build')
    trusted = ROOT / 'br2-external/configs/inkhub-keys'
    supplied = Path(public_key).read_bytes()
    if not any(supplied == (trusted / name).read_bytes() for name in ('primary.pub', 'reserve.pub')):
        raise ValueError('Runtime public key is not a release trust key')
    raw = ota.verify_package_manifest(package, public_key, device)
    manifest = json.loads(raw)
    if manifest['version'] != version or manifest['build'] != build:
        raise ValueError('Runtime version/build differs from the fresh release')
    required = {'bin/' + name for name in RUNTIME_NAMES}
    if not required.issubset({entry['path'] for entry in manifest['files']}):
        raise ValueError('Runtime manifest is missing fresh application binaries')
    return raw, manifest


def validate_source(source):
    """Validate only the distributable selection before copying or following links."""
    source = source.resolve(strict=True)
    for name in sorted(TREES | FILES):
        path = source / name
        if path.is_symlink():
            raise ValueError(f'Linked release source root: {name}')
        if name in TREES:
            if not path.is_dir():
                raise ValueError(f'Missing release source tree: {name}')
            if name == 'package-keys' and {p.name for p in path.iterdir()} != {'primary.pub', 'reserve.pub'}:
                raise ValueError('Package trust directory must contain only primary.pub and reserve.pub')
            for item in path.rglob('*'):
                relative = item.relative_to(source).as_posix()
                if any(ord(c) < 32 for c in relative):
                    raise ValueError(f'Control character in release source: {relative}')
                if item.is_symlink():
                    resolved = item.resolve()
                    if (Path(os.readlink(item)).is_absolute() or not resolved.is_relative_to(source)
                            or not resolved.is_file()):
                        raise ValueError(f'Unsafe release source link: {relative}')
                    target = resolved.relative_to(source)
                    if target.parts[0] not in TREES and target.as_posix() not in FILES:
                        raise ValueError(f'Release source link targets excluded data: {relative}')
                    # App manifests intentionally link across to bin/. Helpers
                    # that are overlaid must never redirect those writes.
                    if name in ('bin', 'startup', 'share', 'package-keys'):
                        raise ValueError(f'Linked release helper: {relative}')
                elif not (item.is_file() or item.is_dir()):
                    raise ValueError(f'Unsupported release source entry: {relative}')
        elif path.exists() and not path.is_file():
            raise ValueError(f'Invalid release source file: {name}')


def verify_runtime_baseline(payload, binaries, manifest):
    """Require every signed runtime byte and mode to describe this fresh kit."""
    for entry in manifest['files']:
        path = payload / entry['path']
        if (not path.is_file() or linked_within(path, payload)
                or path.stat().st_size != entry['size']
                or path.stat().st_mode & 0o7777 != entry['mode']
                or audit.digest(path) != entry['sha256']):
            raise ValueError(f'Runtime baseline differs from staged payload: {entry["path"]}')
    records = {entry['path']: entry for entry in manifest['files']}
    for name in RUNTIME_NAMES:
        path = binaries / name
        if path.is_symlink() or not path.is_file() or audit.digest(path) != records['bin/' + name]['sha256']:
            raise ValueError(f'Runtime baseline differs from fresh binaries: {name}')
    for name in ('primary.pub', 'reserve.pub'):
        key = payload / 'package-keys' / name
        if key.is_symlink() or key.read_bytes() != (ROOT / 'br2-external/configs/inkhub-keys' / name).read_bytes():
            raise ValueError(f'Staged package trust key differs: {name}')


def source_provenance(version):
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:[._+-][A-Za-z0-9._+-]+)?', version):
        raise ValueError('Invalid repository VERSION')
    commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    status = subprocess.check_output(
        ['git', 'status', '--porcelain=v1', '--untracked-files=all', '--ignore-submodules=none'],
        cwd=ROOT, text=True)
    dirty = bool(status)
    if dirty and re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', version):
        raise ValueError('Stable release requires a clean source repository, including untracked files')
    return dict(source_commit=commit, source_dirty=dirty)


def refresh_helpers(payload, device):
    """Refresh shipped scripts and helpers without inheriting stale build outputs."""
    refreshed = {}

    def record(source, dest):
        refreshed[dest.relative_to(payload).as_posix()] = dict(
            source=source.relative_to(ROOT).as_posix(), sha256=audit.digest(dest))

    startup = ROOT / 'tools/remarkable-startup'
    for dest in (payload / 'startup').iterdir():
        source = startup / dest.name
        if dest.name == 'inkhub.service' and device != 'remarkable-1':
            source = startup / ('inkhub.service.pure' if device == 'remarkable-paper-pure'
                                else 'inkhub.service.rm2')
        if dest.name == 'inkhub-stock-recovery.service' and device == 'remarkable-2':
            source = startup / 'inkhub-stock-recovery.service.rm2'
        if dest.is_file() and not dest.is_symlink() and source.is_file():
            mode = dest.stat().st_mode & 0o777
            shutil.copyfile(source, dest)
            dest.chmod(mode)
            record(source, dest)
    pure = device == 'remarkable-paper-pure'
    outputs = ROOT / 'out' / ('paper-pure' if pure else 'remarkable1')
    mapping = {outputs / name: 'bin/' + name for name in
               ('libra2-powerd', 'remarkable-power-request')}
    worker = outputs / ('package-assets/package-worker' if pure else 'package-worker')
    mapping[worker] = 'startup/package-worker'
    if pure:
        mapping[outputs / 'libra2-orientd'] = 'bin/libra2-orientd'
        mapping[outputs / 'paper-pure-bridge'] = 'bin/paper-pure-bridge'
    elif device == 'remarkable-1':
        for name in ('remarkable-boot-key', 'remarkable-display-init'):
            mapping[outputs / name] = 'bin/' + name
    else:
        for name in ('remarkable-boot-touch', 'remarkable2-fb-neutral'):
            mapping[ROOT / 'out/remarkable2' / name] = 'bin/' + name
        if (payload / 'bin/remarkable-vendor-bridge').exists():
            mapping[ROOT / 'out/remarkable2/remarkable-vendor-bridge'] = 'bin/remarkable-vendor-bridge'
        target = ROOT / 'mainline/src/libra2-launcher2/target/armv7-unknown-linux-gnueabihf/fast'
        for name, relative in (('remarkable-boot-chooser', 'examples/remarkable-boot-chooser'),
                               ('remarkable-touch-capture', 'remarkable-touch-capture')):
            if (payload / 'bin' / name).exists() or (payload / 'bin' / name).is_symlink():
                mapping[target / relative] = 'bin/' + name
    target = 'aarch64-unknown-linux-gnu' if pure else 'armv7-unknown-linux-gnueabihf'
    mapping[ROOT / 'out/koreader' / target / 'libinkhub_koreader.so'] = (
        'app-assets/libra2-koreader/koreader/libs/libinkhub_koreader.so')
    if (payload / 'bin/libra2-weather').exists():
        mapping[ROOT / 'br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-weather'] = 'bin/libra2-weather'
    for source, relative in mapping.items():
        if source.is_symlink() or not source.is_file() or not source.stat().st_size:
            raise ValueError(f'Missing current helper: {source}')
        dest = payload / relative
        if linked_within(dest, payload):
            raise ValueError(f'Linked helper destination: {relative}')
        shutil.copyfile(source, dest)
        dest.chmod(0o755)
        record(source, dest)
    # remarkable-payload-assets.sh copies this exact canonical licence to fonts/.
    source = ROOT / 'mainline/src/libra2-launcher2/libra2-ui/fonts/Noto-OFL.txt'
    dest = payload / 'fonts/Noto-OFL.txt'
    if source.is_symlink() or not source.is_file() or linked_within(dest, payload):
        raise ValueError('Missing canonical Noto licence or linked destination')
    shutil.copyfile(source, dest)
    dest.chmod(0o644)
    record(source, dest)
    return refreshed


def sign_kit(manifest_path, key, keychain):
    subprocess.run(['expect', str(ROOT / 'tools/minisign-keychain.exp'), keychain,
                    str(key), str(manifest_path), str(manifest_path) + '.minisig'], check=True)
    subprocess.run(['minisign', '-Vm', str(manifest_path), '-p',
                    str(ROOT / 'br2-external/configs/inkhub-keys/primary.pub')], check=True)


def verify_archive(archive, entries):
    """Compare every archived entry with the signed inventory, no extraction."""
    expected = {'payload/' + e['path']: e for e in entries}
    if len(expected) != len(entries):
        raise ValueError('Duplicate manifest entry')
    seen = set()
    with tarfile.open(archive, 'r:gz') as tar:
        for member in tar:
            entry = expected.get(member.name)
            if entry is None or member.name in seen:
                raise ValueError('Extra or duplicate archive entry')
            seen.add(member.name)
            if member.mode != entry['mode']:
                raise ValueError('Archive mode differs')
            kind = entry['type']
            if kind == 'directory':
                valid = member.isdir()
            elif kind == 'symlink':
                valid = member.issym() and member.linkname == entry['target']
            elif kind == 'file':
                valid = member.isfile() and member.size == entry['size']
                if valid:
                    stream = tar.extractfile(member)
                    valid = hashlib.file_digest(stream, 'sha256').hexdigest() == entry['sha256']
            else:
                valid = False
            if not valid:
                raise ValueError(f'Archive contents differ: {member.name}')
    if seen != set(expected):
        raise ValueError('Missing archive entry')


def inventory(root):
    entries = []
    for p in sorted(root.rglob('*')):
        rel = p.relative_to(root).as_posix()
        if any(ord(c) < 32 for c in rel):
            raise ValueError('Control character in payload path')
        mode = p.lstat().st_mode & 0o777
        entry = dict(path=rel, mode=mode)
        if p.is_symlink():
            link = os.readlink(p)
            if Path(link).is_absolute() or not p.resolve().is_relative_to(root.resolve()) or not p.resolve().is_file():
                raise ValueError(f'Unsafe payload link: {rel}')
            entry.update(type='symlink', target=link)
        elif p.is_dir():
            entry.update(type='directory')
        elif p.is_file():
            entry.update(type='file', size=p.stat().st_size, sha256=audit.digest(p))
        else:
            raise ValueError(f'Unsupported payload entry: {rel}')
        entries.append(entry)
    return entries


def assemble(source, binaries, output, device, build, key, keychain, *,
             ota_url, runtime_package, runtime_public_key):
    version = (ROOT / 'VERSION').read_text().strip()
    if output.exists():
        raise ValueError('Refusing to overwrite an existing candidate')
    provenance = source_provenance(version)
    runtime_raw, runtime = ota_inputs(ota_url, runtime_package, runtime_public_key, device, version, build)
    validate_source(source)
    output.mkdir(parents=True)
    payload = output / 'payload'
    payload.mkdir()
    for name in sorted(TREES):
        shutil.copytree(source / name, payload / name, symlinks=True)
    for name in sorted(FILES):
        if (source / name).is_file():
            shutil.copy2(source / name, payload / name)
    # Always overlay the exact new shared build, never inherit old applications.
    sums = dict((name.strip(), sha) for sha, name in
                (line.split(None, 1) for line in (binaries / 'SHA256SUMS').read_text().splitlines()))
    for name in RUNTIME_NAMES:
        if (binaries / name).is_symlink() or not (binaries / name).is_file():
            raise ValueError(f'Invalid fresh binary: {name}')
        if audit.digest(binaries / name) != sums.get(name):
            raise ValueError(f'Fresh build checksum mismatch: {name}')
        shutil.copy2(binaries / name, payload / 'bin' / name)
    if device == 'remarkable-1':
        for name in ('remarkable-boot-key', 'remarkable-display-init'):
            shutil.copy2(ROOT / 'out/remarkable1' / name, payload / 'bin' / name)
        for name in ('inkhub.service', 'inkhub-stock-recovery.service'):
            shutil.copy2(ROOT / 'tools/remarkable-startup' / name, payload / 'startup' / name)
    for name in ('stock-updates.sh', 'package-apply.sh', 'package-finish.sh', 'session.sh'):
        shutil.copy2(ROOT / 'tools/remarkable-startup' / name, payload / 'startup' / name)
    refreshed = refresh_helpers(payload, device)
    # Newer runtimes couple the display helper and launcher protocol. RM1 and
    # RM2 share a package, so retain its RM2 helper on both even though RM1
    # never starts it. Match the signed runtime rather than a cached helper.
    for entry in runtime['files']:
        name = entry['path'].removeprefix('bin/')
        if name not in ('paper-pure-bridge', 'remarkable-vendor-bridge'):
            continue
        source = binaries / name
        if source.is_symlink() or not source.is_file() or audit.digest(source) != entry['sha256']:
            raise ValueError(f'Display helper differs from signed runtime: {name}')
        shutil.copy2(source, payload / 'bin' / name)
        refreshed[entry['path']] = dict(source=str(source), sha256=entry['sha256'])
    # These are mandatory in a complete kit even though historical staging
    # treated KOReader and some helpers as optional.
    required = ['bin/libra2-koreader', 'app-assets/libra2-koreader/koreader/reader.lua',
                'startup/package-worker', 'bin/minisign', 'bin/libra2-powerd',
                'bin/remarkable-power-request', 'startup/stock-updates.sh']
    required += (['bin/paper-pure-bridge', 'bin/libra2-orientd', 'startup/paper-pure-install.sh']
                 if device == 'remarkable-paper-pure' else ['startup/install.sh', 'startup/install-power.sh'])
    for name in required:
        if not (payload / name).is_file() or not (payload / name).stat().st_size:
            raise ValueError(f'Incomplete release: {name}')
    report = audit.audit(payload, binaries, device)
    if not report['passed']:
        raise ValueError(json.dumps(report['errors']))
    for name in ('LICENSE', 'NOTICE'):
        if (ROOT / name).is_file():
            shutil.copy2(ROOT / name, payload / 'licences' / ('InkHub-' + name))
    for name in ('books/Updates', 'notes', 'data', 'cache', 'run', 'sleep',
                 'preferences/sync', 'user-fonts', 'user-dictionaries',
                 'packages/staged', 'packages/installed', 'packages/backups'):
        (payload / name).mkdir(parents=True, exist_ok=True)
    # Leave settings unset so the shared daemon and Settings UI use their
    # canonical defaults. An existing file also prevents install-power.sh
    # from installing its development-only "never" timer overrides.
    (payload / 'preferences/power.conf').write_text(
        '# InkHub power settings. Unset settings use the shared platform defaults.\n'
        '# Change sleep and power-off timers in Settings, Energy saving and privacy.\n')
    (payload / 'VERSION').write_text(version + '\n')
    (payload / 'share/fastfetch/build.txt').write_text(
        f'INKHUB_OS="InkHub {version}"\nINKHUB_BUILD="{build}"\n')
    verify_runtime_baseline(payload, binaries, runtime)
    # Generate these from explicit verified inputs, never from source settings
    # or an old installation's package records/backups. They are signed below.
    (payload / 'preferences/ota-url').write_text(ota_url + '\n')
    (payload / 'packages/installed/runtime-inkhub.json').write_bytes(runtime_raw)
    entries = inventory(payload)
    replaced = set(refreshed) | {'bin/' + name for name in RUNTIME_NAMES} | {
        'startup/stock-updates.sh', 'startup/package-apply.sh', 'startup/package-finish.sh',
        'startup/session.sh', 'share/fastfetch/build.txt', 'licences/InkHub-LICENSE', 'licences/InkHub-NOTICE'}
    report['refreshed_helpers'] = refreshed
    report['inherited_paths'] = [entry['path'] for entry in entries
                               if entry['type'] in ('file', 'symlink')
                               and entry['path'] not in replaced
                               and (entry['path'].split('/')[0] in TREES or entry['path'] in FILES)]
    # The stock-side installer can verify this before trusting startup files.
    (payload / 'FILES.sha256').write_text(''.join(
        f'{entry["sha256"]}  {entry["path"]}\n' for entry in entries if entry['type'] == 'file'))
    entries = inventory(payload)
    archive = output / f'inkhub-{version}-{device}.tar.gz'
    with tarfile.open(archive, 'w:gz') as tar:
        for entry in entries:
            tar.add(payload / entry['path'], arcname='payload/' + entry['path'], recursive=False)
    if source_provenance(version) != provenance or (ROOT / 'VERSION').read_text().strip() != version:
        raise ValueError('Source repository changed during release assembly')
    manifest = dict(schema=1, kind='fresh-install-kit', device=device, model=MODELS[device],
                    version=version, build=build, acceptance='pending', stock_firmware='3.28.0.172',
                    ota=dict(url=ota_url, platform=runtime['platform'],
                             runtime_manifest_sha256=hashlib.sha256(runtime_raw).hexdigest()),
                    **provenance, archive=archive.name, sha256=audit.digest(archive),
                    size=archive.stat().st_size, entries=entries)
    manifest_path = output / 'manifest.json'
    manifest_path.write_text(json.dumps(manifest, indent=2) + '\n')
    sign_kit(manifest_path, key, keychain)
    verify_archive(archive, entries)
    (output / 'audit.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(dict(device=device, archive=str(archive), files=len(entries), sha256=manifest['sha256'])))


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('device', choices=MODELS)
    p.add_argument('source', type=Path)
    p.add_argument('binaries', type=Path)
    p.add_argument('output', type=Path)
    p.add_argument('--build', type=int, required=True)
    p.add_argument('--key', type=Path, required=True)
    p.add_argument('--keychain-service', default='inkhub-release-primary', choices=['inkhub-release-primary'])
    p.add_argument('--ota-url', required=True, help='Explicit direct HTTPS platform feed URL')
    p.add_argument('--runtime-package', type=Path, required=True, help='Signed runtime for this exact release build')
    p.add_argument('--runtime-public-key', type=Path, required=True, help='Matching primary or reserve release public key')
    a = p.parse_args()
    assemble(a.source, a.binaries, a.output, a.device, a.build, a.key, a.keychain_service,
             ota_url=a.ota_url, runtime_package=a.runtime_package, runtime_public_key=a.runtime_public_key)
