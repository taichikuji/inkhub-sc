#!/usr/bin/env python3
"""Check collected Cargo source archives against release lockfiles.

Read-only: this checks source availability, not licence clearance or whether a
lockfile actually produced a particular binary. Never marks an export approved.
"""
import argparse
import hashlib
import json
from pathlib import Path
import tarfile
import tomllib
import urllib.request


def requirements(locks):
    required = {}
    git = []
    for lock in locks:
        for package in tomllib.loads(Path(lock).read_text())['package']:
            source = package.get('source', '')
            if source.startswith('git+'):
                git.append({'name': package['name'], 'source': source})
            elif source.startswith('registry+'):
                name = f"{package['name']}-{package['version']}.crate"
                checksum = package.get('checksum')
                if not checksum or (name in required and required[name] != checksum):
                    raise ValueError('Absent or conflicting lockfile checksum: ' + name)
                required[name] = checksum
    return required, git


def audit(cache, locks, supplement=None):
    required, git = requirements(locks)
    found = {}
    with tarfile.open(cache, 'r|gz') as archive:
        for member in archive:
            name = Path(member.name).name
            if member.isfile() and name in required:
                stream = archive.extractfile(member)
                digest = hashlib.file_digest(stream, 'sha256').hexdigest()
                if name in found and found[name] != digest:
                    raise ValueError('Conflicting cached source: ' + name)
                found[name] = digest
    if supplement:
        for name in required:
            path = Path(supplement) / name
            if path.is_file():
                with path.open('rb') as stream:
                    digest = hashlib.file_digest(stream, 'sha256').hexdigest()
                if name in found and found[name] != digest:
                    raise ValueError('Conflicting supplemental source: ' + name)
                found[name] = digest
    return {
        'registry_packages_required': len(required),
        'registry_packages_verified': sum(found.get(n) == h for n, h in required.items()),
        'missing': sorted(set(required) - set(found)),
        'mismatched': sorted(n for n in found if found[n] != required[n]),
        'git_sources_require_separate_review': git,
        'publication_approved': False,
    }


def collect_missing(cache, locks, supplement):
    """Fetch official crate archives; accept only the lockfile's exact digest."""
    required, _ = requirements(locks)
    packages = {f"{p['name']}-{p['version']}.crate": p['name']
                for lock in locks for p in tomllib.loads(Path(lock).read_text())['package']}
    result = audit(cache, locks, supplement)
    if result['mismatched']:
        raise ValueError('Existing sources failed checksum verification')
    Path(supplement).mkdir(parents=True, exist_ok=True)
    for name in result['missing']:
        # Cargo package names cannot contain path separators. The version may
        # contain + metadata; quote the filename before constructing the URL.
        from urllib.parse import quote
        package = packages[name]
        url = f'https://static.crates.io/crates/{quote(package, safe="")}/{quote(name, safe="")}'
        with urllib.request.urlopen(url, timeout=60) as response:
            data = response.read(100 * 1024 * 1024 + 1)
        if len(data) > 100 * 1024 * 1024 or hashlib.sha256(data).hexdigest() != required[name]:
            raise ValueError('Downloaded source failed verification: ' + name)
        with (Path(supplement) / name).open('xb') as stream:
            stream.write(data)
        print('Verified ' + name, flush=True)
    return audit(cache, locks, supplement)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cache', required=True, type=Path)
    parser.add_argument('--lock', required=True, action='append', type=Path)
    parser.add_argument('--supplement', type=Path)
    parser.add_argument('--collect-missing', action='store_true')
    args = parser.parse_args()
    if args.collect_missing and not args.supplement:
        parser.error('--collect-missing requires --supplement')
    result = (collect_missing(args.cache, args.lock, args.supplement)
              if args.collect_missing else audit(args.cache, args.lock, args.supplement))
    print(json.dumps(result, indent=2))
    raise SystemExit(1 if result['missing'] or result['mismatched'] else 0)
