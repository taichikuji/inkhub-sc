#!/usr/bin/env python3
"""Turn a snapshot taken with `od -v -b` back into files.

The other half of tools/remarkable-fastfetch-capture.sh's --facts-from. It is
a file of its own rather than a heredoc for one reason: the fetch it decodes is
the thing that went wrong first, and a decoder nothing can run on its own is a
decoder nobody can test.

WHY OCTAL AND NOT base64. The Kobo's own tools/fastfetch-capture.sh sends the
snapshot as base64; the reMarkable's busybox has no such applet - "base64:
command not found", read on the unit on 17 September 2026 - and `base64 ... 2>
/dev/null` in that script's shape swallows the refusal, so the first run of
this gate collected twenty-two EMPTY files and measured the container instead
of the tablet. `od -v -b` is in that busybox, keeps the NUL the device tree
model ends with, and cannot be confused with the #FILE markers.

A FILE THAT CAME BACK EMPTY IS A REFUSAL. That is exactly the shape the first
failure had, and a snapshot with a hole in it would put the container's own
numbers on a page that says they are the tablet's.

    tools/remarkable-fastfetch-facts.py DIR     # DIR holds facts.od
"""
import os
import sys


def decode(text):
    """(path, bytes) for every file in the snapshot, and the kernel release."""
    files = []
    release = None
    path = None
    data = bytearray()
    for line in text.splitlines():
        if line.startswith("#FILE "):
            if path is not None:
                files.append((path, bytes(data)))
            path, data = line[len("#FILE "):], bytearray()
        elif line.startswith("#UNAME "):
            if path is not None:
                files.append((path, bytes(data)))
            path, data = None, bytearray()
            release = line[len("#UNAME "):]
        elif path is not None:
            # `od -v -b`: an offset, then up to sixteen three-digit octal
            # bytes. The last line of a file is the offset on its own.
            for token in line.split()[1:]:
                data.append(int(token, 8))
    if path is not None:
        files.append((path, bytes(data)))
    return files, release


def write(dest, files, release):
    for path, data in files:
        out = os.path.join(dest, path.lstrip("/"))
        os.makedirs(os.path.dirname(out), exist_ok=True)
        with open(out, "wb") as f:
            f.write(data)
    if release is not None:
        with open(os.path.join(dest, "uname-release"), "w", encoding="ascii") as f:
            f.write(release + "\n")


def main(argv):
    if len(argv) != 1:
        raise SystemExit("usage: remarkable-fastfetch-facts.py DIR")
    dest = argv[0]
    with open(os.path.join(dest, "facts.od"), "r", encoding="ascii") as f:
        files, release = decode(f.read())
    write(dest, files, release)
    print("==> %d files" % len(files))
    empty = [path for path, data in files if not data]
    if empty:
        raise SystemExit("could not read: " + ", ".join(empty))
    if release is None:
        raise SystemExit("the snapshot carries no kernel release")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
