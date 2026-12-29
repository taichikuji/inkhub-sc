#!/usr/bin/env python3
"""Write the record of what InkHub changed in a vendored crate.

    make-patch.py PRISTINE VENDORED OUT

One unified diff of the whole tree, in one order on every machine: paths
sorted, three lines of context, no timestamps, /dev/null for a file that
was added or removed. `patch -p1 -E` rebuilds VENDORED from PRISTINE with
it, which is what tools/remarkable2-vendor-check.sh checks on every run.

Text only, deliberately: a vendored crate that grows a binary is a thing
to look at rather than to record silently, so a file that is not UTF-8
stops this with a message.
"""
import difflib
import pathlib
import sys


def walk(root: pathlib.Path) -> dict:
    out = {}
    for path in sorted(root.rglob('*')):
        if not path.is_file() or path.is_symlink():
            continue
        rel = path.relative_to(root).as_posix()
        try:
            out[rel] = path.read_text(encoding='utf-8').splitlines(keepends=True)
        except UnicodeDecodeError:
            sys.exit(f'make-patch: {path} is not UTF-8 text; a vendored binary needs a decision, not a patch')
    return out


def main() -> int:
    pristine, vendored, out = (pathlib.Path(a) for a in sys.argv[1:4])
    a, b = walk(pristine), walk(vendored)
    chunks = []
    for rel in sorted(set(a) | set(b)):
        old, new = a.get(rel, []), b.get(rel, [])
        if old == new:
            continue
        from_file = f'a/{rel}' if rel in a else '/dev/null'
        to_file = f'b/{rel}' if rel in b else '/dev/null'
        diff = list(difflib.unified_diff(old, new, fromfile=from_file, tofile=to_file, n=3))
        # A file whose last line has no newline: keep the patch honest.
        for i, line in enumerate(diff):
            if not line.endswith('\n'):
                diff[i] = line + '\n\\ No newline at end of file\n'
        chunks.extend(diff)
    out.write_text(''.join(chunks), encoding='utf-8')
    print(f'make-patch: {len(chunks)} lines over {len(set(a) | set(b))} files')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
