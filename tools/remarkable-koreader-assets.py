#!/usr/bin/env python3
"""Pinned upstream release + reviewed InkHub overlays. No build or device writes."""
import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = 'v2026.07.1'
RELEASES = {
    'armv7': ('remarkable', 'f3576f15956f4cdcb08df81ecd85236d68f63d2791209672aca12a7981668daa', 'armv7-unknown-linux-gnueabihf', b'\x01\x01', b'\x28\x00'),
    'aarch64': ('remarkable-aarch64', 'd1de77b7c6bad07875e12306481ca35d62470a6ceb414580aadf9eb79dba8cd7', 'aarch64-unknown-linux-gnu', b'\x02\x01', b'\xb7\x00'),
}


def replace(text, old, new, count=1):
    if text.count(old) != count:
        raise ValueError(f'Upstream patch context changed: {old[:100]!r}')
    return text.replace(old, new)


def patch(tree):
    device = tree / 'frontend/device/remarkable/device.lua'
    text = device.read_text()
    text = replace(text, 'local fb_module\n    if is_qtfb_native then',
                   'local fb_module\n    if os.getenv("INKHUB_KOREADER") == "1" then\n        fb_module = "ffi/framebuffer_inkhub"\n    elseif is_qtfb_native then')
    text = replace(text, 'if oxide_running or is_qtfb_shimmed or is_qtfb_native or is_blight_native then',
                   'if os.getenv("INKHUB_KOREADER") == "1" or oxide_running or is_qtfb_shimmed or is_qtfb_native or is_blight_native then', 2)
    text = replace(text, 'if release and release >= 6.2 and not has_csl then',
                   'if os.getenv("INKHUB_KOREADER") ~= "1" and release and release >= 6.2 and not has_csl then')
    text = replace(text, 'hall_file = (is_rmpp or is_rmppm or is_rmppure) and',
                   'hall_file = os.getenv("INKHUB_KOREADER") ~= "1" and (is_rmpp or is_rmppm or is_rmppure) and')
    # The stock fake-event helper forks a dbus-monitor process for system
    # sleep. InkHub supplies park/wake itself; keeping that helper duplicates
    # lifecycle ownership and can leave input.close waiting for it on exit.
    text = replace(text, '    self.input:open("fake_events")',
                   '    if os.getenv("INKHUB_KOREADER") ~= "1" then\n        self.input:open("fake_events")\n    end')
    text = replace(text, 'function Remarkable:isStartupScriptUpToDate()\n',
                   'function Remarkable:isStartupScriptUpToDate()\n    if os.getenv("INKHUB_KOREADER") == "1" then return true end\n')
    # This integration is always supervised. Upstream remains untouched outside
    # this private assembled tree; no global RM2FB/QTFB variables are forged.
    at = 'logger.info(string.format("Starting %s", rm_model))'
    policy = '''if os.getenv("INKHUB_KOREADER") == "1" then
    Remarkable.hasOTAUpdates = no
    Remarkable.canReboot = no
    Remarkable.canPowerOff = no
    Remarkable.canSuspend = no
    Remarkable.canStandby = no
    Remarkable.supportsScreensaver = no
    Remarkable.home_dir = assert(os.getenv("INKHUB_REMARKABLE_ROOT")) .. "/books"
    Remarkable.suspend = function() end
    Remarkable.resume = function() end
    Remarkable.powerOff = function() end
    Remarkable.reboot = function() end
    Remarkable.input_hall = nil
    RemarkablePaperPure.input_hall = nil
end
'''
    text = replace(text, at, policy + '\n' + at)
    text = replace(text, 'if is_qtfb_native or is_blight_native then return Remarkable2 end',
                   'if os.getenv("INKHUB_KOREADER") == "1" or is_qtfb_native or is_blight_native then return Remarkable2 end')
    text = replace(text, 'if is_qtfb_native or is_blight_native then return RemarkablePaperPure end',
                   'if os.getenv("INKHUB_KOREADER") == "1" or is_qtfb_native or is_blight_native then return RemarkablePaperPure end')
    device.write_text(text)
    reader = tree / 'reader.lua'
    text = reader.read_text()
    seed = '''if os.getenv("INKHUB_KOREADER") == "1" then
    for key,value in pairs({auto_save_settings_interval_minutes=2, avoid_flashing_ui=true, screensaver_type="disable", document_metadata_folder="dir"}) do
        if not G_reader_settings:has(key) then G_reader_settings:saveSetting(key,value) end
    end
end
'''
    text = replace(text, '-- Setup device\n', seed + '\n-- Setup device\n')
    text = replace(text, 'local UIManager = require("ui/uimanager")',
                   'local UIManager = require("ui/uimanager")\nif os.getenv("INKHUB_KOREADER") == "1" then require("inkhub").start(Device, UIManager) end')
    reader.write_text(text)
    exit_menu = tree / 'frontend/ui/elements/common_exit_menu_table.lua'
    text = replace(exit_menu.read_text(), 'text = _("Exit"),',
                   'text = os.getenv("LIBRA2_APP_BACK_LABEL") and ("Back to " .. os.getenv("LIBRA2_APP_BACK_LABEL")) or _("Exit"),', 2)
    exit_menu.write_text(text)
    for src, dest in [('framebuffer_inkhub.lua', 'ffi/framebuffer_inkhub.lua'), ('inkhub.lua', 'frontend/inkhub.lua')]:
        shutil.copyfile(ROOT / 'tools/remarkable-koreader' / src, tree / dest)
    shutil.copyfile(ROOT / 'tools/remarkable-koreader/README.md', tree / 'README-InkHub.md')
    # InkHub owns the launcher, system lifecycle, radio and update trust path.
    for name in ('koreader.sh', 'external.manifest.json', 'enable-wifi.sh', 'disable-wifi.sh', 'fbdepth'):
        (tree / name).unlink(missing_ok=True)


def assemble(arch):
    product, digest, target, elfclass, machine = RELEASES[arch]
    cache = ROOT / 'out/downloads'
    cache.mkdir(parents=True, exist_ok=True)
    filename = f'koreader-{product}-{VERSION}.zip'
    archive = cache / filename
    if not archive.exists():
        temporary = archive.with_suffix('.download')
        subprocess.run(['curl', '--fail', '--location', '--retry', '3', '--output', str(temporary),
                        f'https://github.com/koreader/koreader/releases/download/{VERSION}/{filename}'], check=True)
        if hashlib.sha256(temporary.read_bytes()).hexdigest() != digest:
            raise ValueError('Downloaded KOReader checksum mismatch')
        temporary.rename(archive)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
        raise ValueError('Cached KOReader checksum mismatch')
    out = ROOT / 'out/koreader'
    out.mkdir(parents=True, exist_ok=True)
    stage = Path(tempfile.mkdtemp(prefix=f'{arch}-', dir=out))
    tree = stage / 'app-assets/libra2-koreader'
    tree.mkdir(parents=True)
    with zipfile.ZipFile(archive) as zipped:
        for info in zipped.infolist():
            path = Path(info.filename)
            if path.is_absolute() or '..' in path.parts or not path.parts or path.parts[0] != 'koreader':
                raise ValueError('Unsafe upstream archive path')
        zipped.extractall(tree)
        for info in zipped.infolist():
            path = tree / info.filename
            if path.is_file():
                path.chmod(0o755 if (info.external_attr >> 16) & 0o111 else 0o644)
    tree = tree / 'koreader'
    patch(tree)
    binding = ROOT / 'out/koreader' / target / 'libinkhub_koreader.so'
    shutil.copyfile(binding, tree / 'libs/libinkhub_koreader.so')
    for file in tree.rglob('*'):
        if file.is_file():
            with file.open('rb') as handle:
                header = handle.read(20)
            if header[:4] == b'\x7fELF' and (header[4:6] != elfclass or header[18:20] != machine):
                raise ValueError(f'Wrong architecture: {file}')
    (stage / 'bin').mkdir()
    shutil.copyfile(ROOT / 'tools/remarkable-koreader/koreader-launch.sh', stage / 'bin/libra2-koreader')
    (stage / 'bin/libra2-koreader').chmod(0o755)
    manifest = stage / 'app-manifests/koreader'
    manifest.mkdir(parents=True)
    shutil.copyfile(ROOT / 'tools/remarkable-koreader/app.conf', manifest / 'app.conf')
    (manifest / 'libra2-koreader').symlink_to('../../bin/libra2-koreader')
    (stage / 'UPSTREAM').write_text(f'{VERSION}\n{filename}\nsha256 {digest}\n')
    (stage / 'SHA256SUMS').write_text(''.join(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(stage)}\n'
                                            for p in sorted(stage.rglob('*')) if p.is_file() and not p.is_symlink()))
    (out / f'latest-{arch}').write_text(stage.name + '\n')
    print(stage)
    return stage


def stage_into(arch, destination, package=False):
    """Copy verified assembled artifacts; absence is optional for base installs."""
    pointer = ROOT / f'out/koreader/latest-{arch}'
    if not pointer.is_file():
        print(f'KOReader {arch}: not assembled, not staged')
        return False
    name = pointer.read_text().strip()
    if Path(name).name != name or not name.startswith(arch + '-'):
        raise ValueError('Invalid KOReader staging pointer')
    source = pointer.parent / name
    for line in (source / 'SHA256SUMS').read_text().splitlines():
        digest, rel = line.split('  ', 1)
        if Path(rel).is_absolute() or '..' in Path(rel).parts:
            raise ValueError('Invalid checksum path')
        if hashlib.sha256((source / rel).read_bytes()).hexdigest() != digest:
            raise ValueError(f'Changed staged KOReader file: {rel}')
    destination = Path(destination)
    if package:
        app = destination / 'apps/koreader'
        (app / 'bin').mkdir(parents=True, exist_ok=True)
        shutil.copy2(source / 'bin/libra2-koreader', app / 'bin/app')
        shutil.copytree(source / 'app-assets/libra2-koreader', app / 'assets', dirs_exist_ok=True)
        (app / 'app.conf').write_text((ROOT / 'tools/remarkable-koreader/app.conf').read_text().replace('exec=libra2-koreader','exec=bin/app'))
    else:
        for directory in ('bin', 'app-assets', 'app-manifests'):
            for item in (source / directory).rglob('*'):
                dest = destination / item.relative_to(source)
                if item.is_symlink():
                    link = item.readlink()
                    if link != Path('../../bin/libra2-koreader'):
                        raise ValueError('Unexpected KOReader executable link')
                    if dest.is_symlink() and dest.readlink() == link:
                        continue
                    if dest.exists() or dest.is_symlink():
                        raise ValueError(f'Refusing to replace unexpected manifest entry: {dest}')
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.symlink_to(link)
                elif item.is_file():
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(item, dest)
    return True


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('architecture', choices=RELEASES)
    parser.add_argument('--stage-into', type=Path)
    parser.add_argument('--package-tree', action='store_true')
    args = parser.parse_args()
    if args.stage_into:
        stage_into(args.architecture,args.stage_into,args.package_tree)
    else:
        assemble(args.architecture)
