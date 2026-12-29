#!/usr/bin/env python3
"""Keep a previous read-only image only when its complete app tree matches."""
import hashlib
import pathlib
import shutil
import stat
import subprocess
import sys
import tempfile


def tree_digest(root):
    records = []
    for path in sorted(root.rglob('*')):
        relative = path.relative_to(root).as_posix()
        metadata = path.lstat()
        mode = metadata.st_mode
        if stat.S_ISLNK(mode):
            value = ('link', str(path.readlink()))
        elif stat.S_ISDIR(mode):
            value = ('dir',)
        elif stat.S_ISREG(mode):
            if relative == 'app-version':
                # Release identity is retained from the reused image. All
                # upstream/name/licence metadata still participates.
                data = b'\n'.join(line for line in path.read_bytes().splitlines()
                                  if not line.startswith((b'APP_STAMP=', b'APP_VERSION=')))
                digest = hashlib.sha256(data).hexdigest()
            else:
                with path.open('rb') as stream:
                    digest = hashlib.file_digest(stream, 'sha256').hexdigest()
            value = ('file', digest)
        else:
            raise ValueError('Unsupported app entry: ' + relative)
        records.append((relative, stat.S_IMODE(mode), metadata.st_uid, metadata.st_gid, value))
    return records


def reuse(root, image):
    if not image.is_file() or image.is_symlink():
        return False
    with tempfile.TemporaryDirectory(prefix='inkhub-app-compare-') as temporary:
        old = pathlib.Path(temporary)
        result = subprocess.run(['debugfs', '-R', f'rdump / {old}', str(image)],
                                capture_output=True, text=True)
        # debugfs can exit zero after an extraction error. Reject diagnostic
        # output beyond its normal version banner and compare the whole tree.
        errors = [line for line in result.stderr.splitlines()
                  if line and not line.startswith('debugfs ')]
        if result.returncode or errors or not (old / 'app-version').is_file():
            print('Previous image could not be compared: ' + result.stderr.strip(), file=sys.stderr)
            return False
        if not (root / 'lost+found').exists() and (old / 'lost+found').is_dir():
            (old / 'lost+found').rmdir()  # Only the empty ext4-created directory.
        if tree_digest(root) != tree_digest(old):
            return False
        shutil.copyfile(old / 'app-version', root / 'app-version')
        return True


if __name__ == '__main__':
    try:
        sys.exit(0 if reuse(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])) else 1)
    except (OSError, ValueError):
        sys.exit(1)  # Uncertainty rebuilds, never silently keeps an image.
