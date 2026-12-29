#!/usr/bin/env python3
"""Generate or check direct HTTPS transport for an existing signed runtime.

This does not sign, publish, install, or enable OTA on a device. The listing is
unsigned discovery metadata; the package worker verifies the signed manifest.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile
import unicodedata
import urllib.request
from urllib.parse import urlsplit

TARGETS = {'remarkable-1': 'remarkable-1', 'remarkable-2': 'remarkable-1',
           'remarkable-paper-pure': 'remarkable-paper-pure'}
MAX_PAYLOAD = 768 * 1024 * 1024
MAX_ARCHIVE = MAX_PAYLOAD + 32 * 1024 * 1024


def https_url(value):
    """Require a public-release URL compatible with ota.rs (no credentials)."""
    if (not isinstance(value, str) or not value.startswith('https://')
            or len(value) > 2048 or any(ord(c) <= 32 or ord(c) == 127 for c in value)
            or any(c in value for c in ('@', '\\', '#'))):
        raise ValueError('A direct HTTPS URL without credentials or fragment is required')
    parsed = urlsplit(value)
    if not parsed.hostname or parsed.port == 0:
        raise ValueError('Missing HTTPS host or invalid port')
    return value


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError('Duplicate JSON field: ' + key)
        result[key] = value
    return result


def integer(value, minimum, maximum):
    return type(value) is int and minimum <= value <= maximum


def manifest_files(raw, device):
    manifest = json.loads(raw, object_pairs_hook=unique_object)
    if (not isinstance(manifest, dict) or type(manifest.get('schema')) is not int
            or manifest['schema'] != 1 or manifest.get('platform') != TARGETS[device]
            or manifest.get('kind') != 'runtime' or manifest.get('id') != 'inkhub'):
        raise ValueError('Not a runtime package for the selected device')
    for name, limit in (('version', 40), ('name', 80), ('description', 300)):
        value = manifest.get(name)
        if (not isinstance(value, str) or not value or len(value.encode()) > limit
                or any(unicodedata.category(c) == 'Cc' for c in value)):
            raise ValueError('Invalid runtime text: ' + name)
    if not integer(manifest.get('build'), 1, 2**64 - 1):
        raise ValueError('Invalid runtime build')
    if manifest.get('category', 'Tools') not in ('Tools', 'Games', 'Reading'):
        raise ValueError('Invalid runtime category')
    entries = manifest.get('files')
    if not isinstance(entries, list) or not 1 <= len(entries) <= 8192:
        raise ValueError('Invalid payload list')
    files, total = {}, 0
    for entry in entries:
        if not isinstance(entry, dict):
            raise ValueError('Invalid payload entry')
        path = entry.get('path')
        if (not isinstance(path, str) or not 1 <= len(path) <= 240
                or any(not re.fullmatch(r'[A-Za-z0-9_.+-]+', p) or p in ('.', '..')
                       for p in path.split('/'))
                or not (path.startswith(('bin/', 'app-assets/', 'fonts/', 'engine-data/', 'dictionary/'))
                        or path in ('share.conf', 'sync.conf', 'calibre.conf', 'opds.conf', 'build-epoch'))
                or path in files):
            raise ValueError('Unsafe, unsupported or duplicate runtime path')
        if (not integer(entry.get('size'), 0, MAX_PAYLOAD)
                or type(entry.get('mode')) is not int or entry['mode'] not in (0o644, 0o755)
                or not isinstance(entry.get('sha256'), str)
                or not re.fullmatch('[0-9a-f]{64}', entry['sha256'])):
            raise ValueError('Invalid payload size, mode or checksum')
        total += entry['size']
        files[path] = entry
    if total > MAX_PAYLOAD:
        raise ValueError('Runtime payload is too large')
    for path in files:
        if any(str(parent) in files for parent in Path(path).parents):
            raise ValueError('Conflicting runtime paths')
    return manifest, files


def header(stream):
    """Read raw tar headers so PAX/GNU extensions cannot hide archive entries."""
    raw = stream.read(512)
    if len(raw) != 512:
        raise ValueError('Truncated runtime archive')
    if raw == bytes(512):
        size = 0
        while tail := stream.read(65536):
            size += len(tail)
            if any(tail):
                raise ValueError('Invalid runtime archive ending')
        if size < 512 or size % 512:
            raise ValueError('Invalid runtime archive ending')
        return None
    info = tarfile.TarInfo.frombuf(raw, 'utf-8', 'strict')
    if info.type not in (tarfile.REGTYPE, tarfile.AREGTYPE) or info.size < 0:
        raise ValueError('Only regular files are supported; no links or tar extensions')
    return info


def content(stream, size, collect=False):
    digest, pieces = hashlib.sha256(), []
    remaining = size
    while remaining:
        block = stream.read(min(65536, remaining))
        if not block:
            raise ValueError('Truncated runtime payload')
        remaining -= len(block)
        digest.update(block)
        if collect:
            pieces.append(block)
    padding = (-size) % 512
    if stream.read(padding) != bytes(padding):
        raise ValueError('Invalid runtime archive padding')
    return b''.join(pieces) if collect else digest.hexdigest()


def verify_package_manifest(package, public_key, device):
    """Return the original signed manifest bytes after checking the whole archive."""
    package = Path(package)
    if package.is_symlink() or not package.is_file() or not 0 < package.stat().st_size <= MAX_ARCHIVE:
        raise ValueError('Runtime must be a bounded regular archive')
    with package.open('rb') as stream:
        metadata = []
        for name, limit in (('manifest.json', 1024 * 1024), ('manifest.minisig', 4096)):
            info = header(stream)
            if info is None or info.name != name or not 0 < info.size <= limit:
                raise ValueError('Manifest and signature must be first, within worker limits')
            metadata.append(content(stream, info.size, collect=True))
        with tempfile.TemporaryDirectory(prefix='inkhub-ota-verify-') as temporary:
            root = Path(temporary)
            for name, raw in zip(('manifest.json', 'manifest.minisig'), metadata):
                (root / name).write_bytes(raw)
            subprocess.run(['minisign', '-Vm', str(root / 'manifest.json'), '-x',
                            str(root / 'manifest.minisig'), '-p', str(public_key)],
                           check=True, capture_output=True, stdin=subprocess.DEVNULL, timeout=30)
        manifest, files = manifest_files(metadata[0], device)
        seen = set()
        while (info := header(stream)) is not None:
            path = info.name.removeprefix('payload/')
            if not info.name.startswith('payload/') or path not in files or path in seen:
                raise ValueError('Unexpected or duplicate runtime archive member')
            entry = files[path]
            if info.size != entry['size'] or content(stream, info.size) != entry['sha256']:
                raise ValueError('Runtime payload size or checksum differs: ' + path)
            seen.add(path)
        if seen != set(files):
            raise ValueError('Runtime archive is missing payload files')
    return metadata[0]


def verify_package(package, public_key, device):
    return json.loads(verify_package_manifest(package, public_key, device))


def make_feed(package, public_key, device, package_url):
    https_url(package_url)
    manifest = verify_package(package, public_key, device)
    return dict(schema=1, platform=manifest['platform'], build=manifest['build'],
                version=manifest['version'], size=Path(package).stat().st_size, url=package_url)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise ValueError(f'OTA requires a direct HTTP 200 response, got redirect {code}')


def check_download(url, expected_size, expected_sha256):
    https_url(url)
    opener = urllib.request.build_opener(NoRedirect())
    request = urllib.request.Request(url, headers={'Accept-Encoding': 'identity'})
    with opener.open(request, timeout=30) as response:
        if response.status != 200:
            raise ValueError('OTA endpoint did not return HTTP 200')
        if response.headers.get('Content-Encoding', 'identity') != 'identity':
            raise ValueError('OTA endpoint must serve unchanged bytes')
        digest, size = hashlib.sha256(), 0
        while block := response.read(min(65536, expected_size - size + 1)):
            size += len(block)
            if size > expected_size:
                raise ValueError('Hosted OTA content exceeds expected size')
            digest.update(block)
        if size != expected_size or digest.hexdigest() != expected_sha256:
            raise ValueError('Hosted OTA content differs from the verified release')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('generate', 'check'))
    parser.add_argument('package', type=Path)
    parser.add_argument('feed', type=Path, help='New output for generate; existing listing for check')
    parser.add_argument('--public-key', required=True, type=Path)
    parser.add_argument('--device', required=True, choices=TARGETS)
    parser.add_argument('--package-url', help='Direct immutable HTTPS archive URL (generate)')
    parser.add_argument('--feed-url', help='Direct stable HTTPS listing URL (check)')
    args = parser.parse_args()
    if args.action == 'generate':
        if not args.package_url or args.feed_url:
            parser.error('generate requires --package-url and does not take --feed-url')
        feed = make_feed(args.package, args.public_key, args.device, args.package_url)
        with args.feed.open('x') as output:
            output.write(json.dumps(feed, sort_keys=True, indent=2) + '\n')
    else:
        if not args.feed_url or args.package_url:
            parser.error('check requires --feed-url and does not take --package-url')
        if not 0 < args.feed.stat().st_size <= 65536:
            raise ValueError('Listing exceeds device limits')
        raw = args.feed.read_bytes()
        feed = json.loads(raw, object_pairs_hook=unique_object)
        expected = make_feed(args.package, args.public_key, args.device, feed['url'])
        # Python equates True with 1 and 100.0 with 100; the device's JSON
        # schema and as_u64 checks do not. Compare JSON types as well as values.
        if json.dumps(feed, sort_keys=True) != json.dumps(expected, sort_keys=True):
            raise ValueError('Listing differs from the signed runtime')
        check_download(args.feed_url, len(raw), hashlib.sha256(raw).hexdigest())
        with args.package.open('rb') as stream:
            digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        check_download(feed['url'], feed['size'], digest)
    print(f"{args.action}: {args.device}, {feed['version']}, build {feed['build']}, {feed['size']} bytes")


if __name__ == '__main__':
    main()
