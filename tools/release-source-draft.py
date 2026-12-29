#!/usr/bin/env python3
"""Assemble a PRIVATE review candidate from recorded build-input paths.

Not a publication command or approval. Development history, website/services,
unselected docs and outputs are absent. Recorded paths are rehashed so a reviewer
can see the precise current candidate; this does not prove build correspondence.
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re

spec = importlib.util.spec_from_file_location('exporter', Path(__file__).with_name('release-source-export.py'))
exporter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exporter)

EXCLUDED = {
    'tools/mockup-nickel.py': 'internal design comparison, not a build input',
    'tools/r2-keychain-store.py': 'hosted download-service credential administration',
}


def draft(root, recorded, directory, extras=()):
    version = (root / 'VERSION').read_text().strip()
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:[._+-][A-Za-z0-9._+-]+)?', version):
        raise ValueError('Invalid release version')
    directory.mkdir(exist_ok=False, parents=True)
    entries = []
    additions = [{'path': name, 'mode': 0o755 if (root / name).stat().st_mode & 0o111 else 0o644}
                 for name in extras]
    for old in recorded['files'] + additions:
        name = old['path']
        if name in EXCLUDED:
            continue
        exporter.safe_path(name)
        source = root / name
        if old.get('type') == 'symlink':
            if not source.is_symlink() or str(source.readlink()) != old['target']:
                raise ValueError('Recorded source link changed: ' + name)
            entries.append(old)
        else:
            data = source.read_bytes()
            entries.append({'path': name, 'sha256': hashlib.sha256(data).hexdigest(), 'mode': old['mode']})
    inventory = {'schema': 1, 'release': version, 'publication_approved': False,
                 'purpose': 'private-review-candidate', 'files': entries,
                 'excluded': EXCLUDED}
    (directory / 'inventory.json').write_text(json.dumps(inventory, indent=2) + '\n')
    result = exporter.export(root, inventory, directory / 'project-source-review.tar.gz')
    (directory / 'result.json').write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps(result))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--recorded', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--extra', action='append', default=[])
    args = parser.parse_args()
    draft(args.root.resolve(), json.loads(args.recorded.read_text()), args.output, args.extra)
