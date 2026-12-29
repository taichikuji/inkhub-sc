#!/usr/bin/env bash
# New apps must use the shared lifecycle. Explicit legacy exceptions shrink as
# Round 77 migrates them; adding an app never silently adds an exception.
set -eu
repo="${REPO:-$(cd "$(dirname "$0")/.." && pwd)}"
python3 - "$repo" <<'PY'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
exceptions = {
    'reader': 'existing reader residency and document restoration',
    'listen': 'existing verified audio-specific residency; migrate shared hooks later',
    'koreader': 'upstream runtime owns suspend',
    'cloud': 'hidden helper, no long-lived framebuffer',
}
errors = []
checked = 0
for manifest in sorted((root / 'mainline/apps').glob('*/app.conf')):
    name = manifest.parent.name
    if name in exceptions:
        print(f'legacy exception: {name}: {exceptions[name]}')
        continue
    values = dict(line.split('=', 1) for line in manifest.read_text().splitlines()
                  if '=' in line and not line.lstrip().startswith('#'))
    if values.get('resident', '').strip() != 'yes':
        errors.append(f'{name}: shared lifecycle requires resident=yes')
    source = root / f'mainline/src/libra2-launcher2/libra2-{name}/src/lib.rs'
    text = source.read_text() if source.exists() else ''
    for required in ('appsleep::Surface::open', '.checkpoint(', '.take_refresh(', '.wait(&inputs,', 'appsleep::resize_reused'):
        if required not in text:
            errors.append(f'{name}: missing shared lifecycle integration {required}; see docs/apps.md')
    if 'inputs.wait(' in text:
        errors.append(f'{name}: direct input wait bypasses the retained sleep signal')
    checked += 1
if errors:
    print('\n'.join(errors), file=sys.stderr)
    sys.exit(1)
print(f'{checked} apps enforce the shared lifecycle; new app manifests are covered automatically')
PY
