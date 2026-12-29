#!/usr/bin/env python3
"""mkcpio.py - write and list newc cpio archives, deterministically.

Why this exists rather than a dependency. The kernel's initramfs unpacker
reads exactly one format, the "new ASCII" (newc) cpio, and the payloads this
project builds have to carry root-owned files, 0600 keys and a /dev/console
character node without the build host ever running as root. `cpio -H newc`
takes its metadata from the filesystem, so it cannot do that; bsdtar's mtree
input can, but bsdtar is not in the build container (docker/Dockerfile). This
is a few hundred lines of the standard library that emit the one format the
target parses, from a spec file that states every mode and owner explicitly.

The field lesson this tool encodes, from docs/kernel-boot-experiments.md
section 16: THE KERNEL SILENTLY DROPS AN ENTRY WHOSE PARENT DIRECTORY IS NOT
IN THE ARCHIVE. The first ssh2 payload shipped /lib/firmware/... files with no
/lib/firmware directory entry and booted with no firmware at all. So `build`
refuses a spec whose parent directories it cannot account for, unless they are
declared as provided by a base archive.

Four subcommands:

    from-tar   convert a tar into a newc cpio, metadata preserved
    from-spec  build a newc cpio from a spec file (below)
    list       list a cpio, or a concatenation of gzipped cpio members
    cat        print one entry, taking the last of that name, as the kernel
               does when a later member overwrites an earlier one

The spec format, one entry per line, `#` comments and blank lines ignored:

    <path> <type> [key=value ...]

    type      file | dir | symlink | char
    keys      mode=0644   octal, no file type bits
              uid=0 gid=0
              src=PATH    file: the contents, read from the build host
              target=PATH symlink: what it points at
              major=5 minor=1   char: the device numbers

Everything is deterministic: mtime is 0, inode numbers are the entry order,
and nothing is read from the build host except the bytes named by `src=`.
"""

import argparse
import gzip
import io
import os
import stat
import struct
import sys
import tarfile
import zlib

MAGIC = b"070701"
TRAILER = "TRAILER!!!"

S_IFREG = 0o100000
S_IFDIR = 0o040000
S_IFLNK = 0o120000
S_IFCHR = 0o020000

TYPE_BITS = {
    "file": S_IFREG,
    "dir": S_IFDIR,
    "symlink": S_IFLNK,
    "char": S_IFCHR,
}


def die(msg):
    sys.stderr.write("mkcpio: error: %s\n" % msg)
    raise SystemExit(2)


def norm(name):
    """The name as the kernel unpacker wants it: relative, no ./ prefix.

    The unpacker runs with the root of the new filesystem as its working
    directory, so "bin/busybox" and "/bin/busybox" land in the same place, but
    a leading "./" survives into some readers' output and makes two archives
    that say the same thing look different. One spelling, everywhere.
    """
    while name.startswith("./"):
        name = name[2:]
    name = name.lstrip("/")
    while "//" in name:
        name = name.replace("//", "/")
    if name.endswith("/") and len(name) > 1:
        name = name.rstrip("/")
    return name


class Writer:
    def __init__(self, out):
        self.out = out
        self.ino = 0
        self.names = []

    def entry(self, name, mode, uid=0, gid=0, data=b"", rdev=(0, 0), nlink=None):
        name = norm(name)
        if name in ("", "."):
            # The archive's own root. Nothing to create, and an entry for it
            # would ask the unpacker to mkdir the working directory.
            return
        if name in self.names:
            die("duplicate entry in one archive: %s" % name)
        self.names.append(name)
        self.ino += 1
        if nlink is None:
            nlink = 2 if stat.S_ISDIR(mode) else 1
        raw = name.encode("utf-8") + b"\0"
        fields = [
            self.ino,
            mode,
            uid,
            gid,
            nlink,
            0,  # mtime, always zero: the archive is a function of its inputs
            len(data),
            0,  # devmajor
            0,  # devminor
            rdev[0],
            rdev[1],
            len(raw),
            0,  # check, unused by newc
        ]
        header = MAGIC + b"".join(b"%08X" % f for f in fields)
        self.out.write(header)
        self.out.write(raw)
        self.pad(len(header) + len(raw))
        if data:
            self.out.write(data)
            self.pad(len(data))

    def pad(self, count):
        rest = count % 4
        if rest:
            self.out.write(b"\0" * (4 - rest))

    def close(self):
        self.ino = 0
        raw = TRAILER.encode("ascii") + b"\0"
        fields = [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, len(raw), 0]
        header = MAGIC + b"".join(b"%08X" % f for f in fields)
        self.out.write(header)
        self.out.write(raw)
        self.pad(len(header) + len(raw))


def from_tar(args):
    if not os.path.exists(args.tar):
        die("no such archive: %s" % args.tar)
    buf = io.BytesIO()
    writer = Writer(buf)
    count = 0
    with tarfile.open(args.tar) as tar:
        for member in tar:
            perm = member.mode & 0o7777
            if member.isdir():
                writer.entry(member.name, S_IFDIR | perm, member.uid, member.gid)
            elif member.issym():
                target = member.linkname.encode("utf-8")
                writer.entry(
                    member.name, S_IFLNK | 0o777, member.uid, member.gid, target
                )
            elif member.isfile():
                handle = tar.extractfile(member)
                data = handle.read() if handle else b""
                writer.entry(member.name, S_IFREG | perm, member.uid, member.gid, data)
            else:
                die(
                    "%s: entry %s is of tar type %r, which this writer does not "
                    "translate. Add it deliberately or leave it out."
                    % (args.tar, member.name, member.type)
                )
            count += 1
    writer.close()
    emit(args.out, buf.getvalue())
    sys.stderr.write("mkcpio: %s, %d entries from %s\n" % (args.out, count, args.tar))
    return 0


def parse_spec(path):
    entries = []
    with open(path, "r", encoding="utf-8") as handle:
        for lineno, line in enumerate(handle, 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            words = line.split()
            if len(words) < 2:
                die("%s:%d: needs at least a path and a type" % (path, lineno))
            item = {"path": norm(words[0]), "type": words[1], "line": lineno}
            if item["type"] not in TYPE_BITS:
                die(
                    "%s:%d: unknown type %r (file, dir, symlink, char)"
                    % (path, lineno, item["type"])
                )
            for word in words[2:]:
                if "=" not in word:
                    die("%s:%d: %r is not key=value" % (path, lineno, word))
                key, value = word.split("=", 1)
                item[key] = value
            entries.append(item)
    return entries


def check_parents(entries, provided, spec_path):
    """Every path component must exist, here or in a base archive.

    docs/kernel-boot-experiments.md section 16: the unpacker drops an entry
    whose parent is missing, without a word. This is the check that turns that
    silence into a build failure.
    """
    have = set(provided)
    for item in entries:
        if item["type"] == "dir":
            have.add(item["path"])
    for item in entries:
        parts = item["path"].split("/")[:-1]
        walked = ""
        for part in parts:
            walked = part if not walked else walked + "/" + part
            if walked not in have:
                die(
                    "%s:%d: %s needs a directory entry for %s, which neither this "
                    "spec nor the base archive provides. The kernel would drop it "
                    "silently." % (spec_path, item["line"], item["path"], walked)
                )


def read_provided(path):
    if path is None:
        return []
    names = []
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if line:
                names.append(norm(line))
    return names


def from_spec(args):
    entries = parse_spec(args.spec)
    check_parents(entries, read_provided(args.provided), args.spec)
    buf = io.BytesIO()
    writer = Writer(buf)
    for item in entries:
        mode = int(item.get("mode", "0644"), 8)
        if mode & ~0o7777:
            die("%s:%d: mode %s has file type bits in it" % (args.spec, item["line"], item["mode"]))
        uid = int(item.get("uid", "0"))
        gid = int(item.get("gid", "0"))
        kind = item["type"]
        if kind == "file":
            src = item.get("src")
            if not src:
                die("%s:%d: a file entry needs src=" % (args.spec, item["line"]))
            if not os.path.isfile(src):
                die("%s:%d: no such source file: %s" % (args.spec, item["line"], src))
            with open(src, "rb") as handle:
                data = handle.read()
            writer.entry(item["path"], S_IFREG | mode, uid, gid, data)
        elif kind == "dir":
            writer.entry(item["path"], S_IFDIR | mode, uid, gid)
        elif kind == "symlink":
            target = item.get("target")
            if not target:
                die("%s:%d: a symlink entry needs target=" % (args.spec, item["line"]))
            writer.entry(
                item["path"], S_IFLNK | 0o777, uid, gid, target.encode("utf-8")
            )
        elif kind == "char":
            if "major" not in item or "minor" not in item:
                die("%s:%d: a char entry needs major= and minor=" % (args.spec, item["line"]))
            writer.entry(
                item["path"],
                S_IFCHR | mode,
                uid,
                gid,
                b"",
                (int(item["major"]), int(item["minor"])),
            )
    writer.close()
    emit(args.out, buf.getvalue())
    sys.stderr.write(
        "mkcpio: %s, %d entries from %s\n" % (args.out, len(entries), args.spec)
    )
    return 0


def gzip_member(data):
    """One gzip member, byte for byte the same on every machine.

    gzip.compress() writes the build host's operating system into byte 9 of the
    header, and CPython has changed what it puts there between versions: the
    same payload built in the container and on the Mac differed in exactly that
    byte, and therefore in the boot image's id field. The header is written out
    here instead, with mtime 0, no filename, and OS 3 (Unix) stated rather than
    detected. zlib's deflate output is deterministic for a given level.
    """
    header = b"\x1f\x8b\x08\x00" + b"\x00\x00\x00\x00" + b"\x02\x03"
    body = zlib.compress(data, 9)[2:-4]  # strip the zlib header and adler32
    trailer = struct.pack("<II", zlib.crc32(data) & 0xFFFFFFFF, len(data) & 0xFFFFFFFF)
    return header + body + trailer


def emit(path, data):
    if path.endswith(".gz"):
        data = gzip_member(data)
    with open(path, "wb") as handle:
        handle.write(data)


def load_cpio(path):
    with open(path, "rb") as handle:
        data = handle.read()
    if data[:2] == b"\x1f\x8b":
        # Concatenated gzip members are how the payload is assembled: the
        # kernel unpacks them in order and a later member wins. Python's
        # decompress reads every member, which is what a listing has to see.
        data = gzip.decompress(data)
    return data


def kind_of(mode):
    if stat.S_ISDIR(mode):
        return "dir"
    if stat.S_ISLNK(mode):
        return "symlink"
    if stat.S_ISCHR(mode):
        return "char"
    if stat.S_ISREG(mode):
        return "file"
    return "other"


def walk(data, archive):
    """Yield (name, mode, uid, gid, rdev, body) for every entry, in order."""
    pos = 0
    while pos < len(data):
        if data[pos : pos + 6] != MAGIC:
            if data[pos:].strip(b"\0") == b"":
                break
            die("%s: not a newc header at byte %d" % (archive, pos))
        fields = [int(data[pos + 6 + i * 8 : pos + 14 + i * 8], 16) for i in range(13)]
        mode, uid, gid = fields[1], fields[2], fields[3]
        filesize = fields[6]
        rdevmaj, rdevmin, namesize = fields[9], fields[10], fields[11]
        name = data[pos + 110 : pos + 110 + namesize - 1].decode("utf-8")
        head = pos + 110 + namesize
        head += (-head) % 4
        body = data[head : head + filesize]
        pos = head + filesize
        pos += (-pos) % 4
        if name == TRAILER:
            continue
        yield name, mode, uid, gid, (rdevmaj, rdevmin), body


def list_cpio(args):
    rows = []
    for name, mode, uid, gid, rdev, body in walk(
        load_cpio(args.archive), args.archive
    ):
        extra = ""
        if stat.S_ISLNK(mode):
            extra = " -> %s" % body.decode("utf-8")
        elif stat.S_ISCHR(mode):
            extra = " dev %d,%d" % (rdev[0], rdev[1])
        rows.append(
            "%-7s %06o %d:%d %9d %s%s"
            % (kind_of(mode), mode & 0o7777, uid, gid, len(body), name, extra)
        )
    if args.sorted:
        rows.sort(key=lambda row: row.split()[4])
    for row in rows:
        print(row)
    return 0


def cat_cpio(args):
    """The bytes the kernel would end up with at that path.

    A later member overwrites an earlier one, so the LAST entry with this name
    is the one that survives the unpacking. Reading anything else would be
    reading a file the payload does not actually have.
    """
    wanted = norm(args.path)
    found = None
    for name, mode, uid, gid, rdev, body in walk(
        load_cpio(args.archive), args.archive
    ):
        if name == wanted:
            found = body
    if found is None:
        die("%s: no entry %s" % (args.archive, wanted))
    sys.stdout.buffer.write(found)
    return 0


def main(argv):
    parser = argparse.ArgumentParser(description="write and list newc cpio archives")
    subs = parser.add_subparsers(dest="cmd", required=True)

    p_tar = subs.add_parser("from-tar", help="convert a tar into a newc cpio")
    p_tar.add_argument("tar")
    p_tar.add_argument("-o", "--out", required=True, help=".cpio, or .cpio.gz to gzip")
    p_tar.set_defaults(func=from_tar)

    p_spec = subs.add_parser("from-spec", help="build a newc cpio from a spec file")
    p_spec.add_argument("spec")
    p_spec.add_argument("-o", "--out", required=True)
    p_spec.add_argument(
        "--provided",
        default=None,
        help="a file of directory paths a base archive already provides",
    )
    p_spec.set_defaults(func=from_spec)

    p_list = subs.add_parser("list", help="list a cpio or gzipped cpio")
    p_list.add_argument("archive")
    p_list.add_argument("--sorted", action="store_true", help="sort by path")
    p_list.set_defaults(func=list_cpio)

    p_cat = subs.add_parser("cat", help="print one entry's contents")
    p_cat.add_argument("archive")
    p_cat.add_argument("path")
    p_cat.set_defaults(func=cat_cpio)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
