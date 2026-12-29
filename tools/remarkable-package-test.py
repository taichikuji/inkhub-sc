#!/usr/bin/env python3
"""Exercise a package worker using disposable keys and staging folders only.

WORKER and MINISIGN must run on this host. This never calls activate or changes
live trust. For ARM device checks, create fixtures with --fixtures-only on Mac,
then run --verify-fixtures on the device using the same folder.
"""
import argparse
import hashlib
import io
import json
import pathlib
import subprocess
import tarfile


def run(*args):
    return subprocess.run([str(a) for a in args], check=True, capture_output=True)


def fixtures(folder, minisign, platform='remarkable-1'):
    folder.mkdir(parents=True, exist_ok=False)
    run(minisign, '-G', '-W', '-p', folder/'test.pub', '-s', folder/'test.key')
    good = dict(schema=1, platform=platform, id='inkhub', kind='runtime',
                version='fixture', build=1, name='InkHub', description='Disposable test',
                files=[dict(path='bin/demo', size=3, mode=493,
                            sha256=hashlib.sha256(b'abc').hexdigest())])
    cases = []
    def write(name, manifest=None, payload=b'abc', extra=None, signature_bad=False, missing=False):
        raw = json.dumps(manifest or good, sort_keys=True).encode()
        metadata = folder/'manifest.json'
        signature = folder/'manifest.minisig'
        metadata.write_bytes(raw)
        run(minisign, '-Sm', metadata, '-s', folder/'test.key', '-x', signature)
        sig = signature.read_bytes()
        if signature_bad:
            raw += b' '
        with tarfile.open(folder/f'{name}.inkhub', 'w', format=tarfile.USTAR_FORMAT) as archive:
            for path, contents in [('manifest.json', raw), ('manifest.minisig', sig)] + ([] if missing else [('payload/bin/demo', payload)]):
                entry = tarfile.TarInfo(path)
                entry.size = len(contents)
                archive.addfile(entry, io.BytesIO(contents))
            if extra:
                entry = tarfile.TarInfo(extra[0])
                if extra[1] == 'link':
                    entry.type = tarfile.SYMTYPE
                    entry.linkname = '/etc/passwd'
                    archive.addfile(entry)
                else:
                    entry.size = 3
                    archive.addfile(entry, io.BytesIO(b'abc'))
        cases.append(dict(name=name, valid=name == 'valid'))
    write('valid')
    write('signature', signature_bad=True)
    write('checksum', payload=b'bad')
    write('size', payload=b'abcd')
    write('missing', missing=True)
    write('extra', extra=('payload/bin/unlisted', 'file'))
    write('duplicate', extra=('payload/bin/demo', 'file'))
    write('symlink', extra=('payload/bin/link', 'link'))
    write('traversal', extra=('payload/../../escaped', 'file'))
    wrong = dict(good, platform='kobo-libra2')
    write('platform', manifest=wrong)
    write('other-architecture', manifest=dict(good, platform=(
        'remarkable-1' if platform == 'remarkable-paper-pure' else 'remarkable-paper-pure')))
    badpath = dict(good, files=[dict(good['files'][0], path='../escaped')])
    write('manifest-path', manifest=badpath)
    raw = (folder/'valid.inkhub').read_bytes()
    (folder/'truncated.inkhub').write_bytes(raw[:2560])
    cases.append(dict(name='truncated', valid=False))
    (folder/'cases.json').write_text(json.dumps(cases))
    # No private key is needed by the device or verifier.
    (folder/'test.key').unlink()
    (folder/'manifest.json').unlink()
    (folder/'manifest.minisig').unlink()


def verify(folder, worker, minisign):
    cases = json.loads((folder/'cases.json').read_text())
    for case in cases:
        target = folder/('stage-' + case['name'])
        result = subprocess.run([str(worker), 'verify', str(folder/(case['name']+'.inkhub')),
                                 str(target), str(minisign), str(folder/'test.pub')], capture_output=True)
        assert (result.returncode == 0) == case['valid'], (case, result.stderr.decode())
        if case['valid']:
            assert (target/'payload/bin/demo').read_bytes() == b'abc'
        else:
            assert not target.exists(), case
        print(case['name'] + ': passed', flush=True)
    assert not (folder.parent/'escaped').exists()
    print(f'{len(cases)} package verification checks passed')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('folder', type=pathlib.Path)
    p.add_argument('--minisign', default='minisign')
    p.add_argument('--worker', default='inkhub-packages')
    p.add_argument('--fixtures-only', action='store_true')
    p.add_argument('--verify-fixtures', action='store_true')
    p.add_argument('--platform', choices=['remarkable-1', 'remarkable-paper-pure'], default='remarkable-1')
    args = p.parse_args()
    if not args.verify_fixtures:
        fixtures(args.folder, args.minisign, args.platform)
    if not args.fixtures_only:
        verify(args.folder, args.worker, args.minisign)
