#!/usr/bin/env python3
"""Build the three card-dictionary fixtures src/reader/dict.rs's tests read.

Round 54. The reader now opens every StarDict folder under /mnt/onboard/dict,
and two of the three things that can be in one cannot be made in Rust: a real
dictzip body needs a deflate COMPRESSOR, and this tree has only a decoder
(src/zip.rs, and src/png.rs writes stored blocks). So the compressed fixture is
made here, by python's own zlib, and checked in beside the plain one.

Run it from anywhere:

    python3 fixtures/dict-card/make.py

It writes three folders beside itself and prints what it wrote. It is
deterministic for one zlib, and the Rust tests do not assert its bytes: they
assert that the entries read back, which is the claim that matters and the one
a different zlib cannot break.

The three folders, and what each is for:

  plain-two   two entries, a plain .dict, and a bookname with the language pair
              in it - the derivation rule's third case.
  zipped-two  the same shape with a real .dict.dz, a 64 byte chunk length so
              that an entry spans chunks, and langfrom/langto in the header -
              the derivation rule's first case.
  broken      a .ifo with no magic line at all, which is the folder the shelf
              skips and says one sentence about.
"""

import os
import struct
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
MAGIC = "StarDict's dict ifo file"

# The dictzip chunk length. 64 bytes is far below the 58,315 dictzip itself
# uses and that is the point: every body below is longer than one chunk, so the
# reader is made to stitch two or three of them together for one entry, which
# is the case a realistic chunk length would never reach in a fixture.
CHUNK = 64


def collate_key(word):
    """StarDict's own order: ASCII case folded, then the raw bytes."""
    return (word.lower().encode("utf-8"), word.encode("utf-8"))


def build_idx_and_dict(entries):
    """The .idx and .dict bytes for a table of (headword, body)."""
    idx = bytearray()
    body = bytearray()
    for word, text in sorted(entries, key=lambda e: collate_key(e[0])):
        offset = len(body)
        raw = text.encode("utf-8")
        body.extend(raw)
        idx.extend(word.encode("utf-8"))
        idx.append(0)
        idx.extend(struct.pack(">I", offset))
        idx.extend(struct.pack(">I", len(raw)))
    return bytes(idx), bytes(body)


def build_ifo(name, idx_len, count, extra=""):
    return (
        f"{MAGIC}\n"
        "version=3.0.0\n"
        f"bookname={name}\n"
        "author=libra2-linux\n"
        "description=A card dictionary fixture, made by fixtures/dict-card/make.py.\n"
        f"wordcount={count}\n"
        f"idxfilesize={idx_len}\n"
        "idxoffsetbits=32\n"
        "sametypesequence=m\n" + extra
    ).encode("utf-8")


def build_dictzip(plain):
    """A real dictzip: gzip with the RA chunk table, a full flush per chunk."""
    chunks = [plain[i : i + CHUNK] for i in range(0, len(plain), CHUNK)]
    packed = []
    co = zlib.compressobj(9, zlib.DEFLATED, -zlib.MAX_WBITS)
    for chunk in chunks:
        out = co.compress(chunk) + co.flush(zlib.Z_FULL_FLUSH)
        packed.append(out)
    tail = co.flush(zlib.Z_FINISH)

    for i, one in enumerate(packed):
        if len(one) > 0xFFFF:
            raise SystemExit(f"chunk {i} packs to {len(one)} bytes, and the table holds 16 bits")

    table = struct.pack("<HHH", 1, CHUNK, len(packed))
    table += b"".join(struct.pack("<H", len(one)) for one in packed)
    extra = b"RA" + struct.pack("<H", len(table)) + table

    header = struct.pack(
        "<2sBBIBB",
        b"\x1f\x8b",  # gzip's own two bytes
        8,  # deflate, the only method gzip defines
        0x04,  # FEXTRA, which is what makes this dictzip
        0,  # no modification time, so the file is reproducible
        2,  # best compression
        3,  # unix
    )
    header += struct.pack("<H", len(extra)) + extra
    trailer = struct.pack("<II", zlib.crc32(plain) & 0xFFFFFFFF, len(plain) & 0xFFFFFFFF)
    return header + b"".join(packed) + tail + trailer


def write(folder, files):
    directory = os.path.join(HERE, folder)
    os.makedirs(directory, exist_ok=True)
    for name, data in files.items():
        path = os.path.join(directory, name)
        with open(path, "wb") as f:
            f.write(data)
        print(f"{folder}/{name}: {len(data)} bytes")


# --- plain-two ---------------------------------------------------------------
#
# Two entries, one part of speech and one numbered sense each, which is the
# shape src/reader/dict.rs's own parser was written against.
PLAIN = [
    (
        "hello",
        "interjection\n1. a greeting, said on meeting somebody or answering a telephone; "
        '"hello, is anybody there"',
    ),
    (
        "world",
        "noun\n1. the earth with everything on it, taken together\n"
        "2. a sphere of activity or interest\n"
        '   "she was well known in the world of letters"',
    ),
]

idx, body = build_idx_and_dict(PLAIN)
write(
    "plain-two",
    {
        "bench-plain.ifo": build_ifo("Bench English-German", len(idx), len(PLAIN)),
        "bench-plain.idx": idx,
        "bench-plain.dict": body,
    },
)

# --- zipped-two --------------------------------------------------------------
#
# The same shape with a real dictzip body and the language pair in the header
# rather than in the name. The bodies are long on purpose: at a 64 byte chunk
# length each of them spans several chunks, so reading one entry means
# stitching chunks together and slicing the answer out of the middle.
ZIPPED = [
    (
        "Haus",
        "Substantiv\n1. house, a building for people to live in, of any size and in any "
        "condition, from a cottage on a lane to a terrace in a city\n"
        '   "das Haus am Ende der Strasse"',
    ),
    (
        "Welt",
        "Substantiv\n1. world, the earth with everything on it, taken together, and by "
        "extension any sphere of activity somebody moves in\n"
        '   "die Welt der Buecher"\n'
        "2. everybody, the people at large",
    ),
]

idx, body = build_idx_and_dict(ZIPPED)
write(
    "zipped-two",
    {
        "bench-zipped.ifo": build_ifo(
            "Bench pocket dictionary",
            len(idx),
            len(ZIPPED),
            extra="langfrom=German\nlangto=English\n",
        ),
        "bench-zipped.idx": idx,
        "bench-zipped.dict.dz": build_dictzip(body),
    },
)
print(f"zipped-two: {len(body)} plain bytes in {(len(body) + CHUNK - 1) // CHUNK} chunks of {CHUNK}")

# --- broken ------------------------------------------------------------------
#
# A folder that looks like a dictionary and is not: the .ifo's first line is
# not the magic one, so the header cannot be trusted and nothing under it can
# be read. The .idx and .dict beside it are real, which is the point - the
# refusal has to come from the header rather than from a missing file.
idx, body = build_idx_and_dict([("alpha", "noun\n1. the first letter of the Greek alphabet")])
write(
    "broken",
    {
        "bench-broken.ifo": b"# this is not a StarDict header\nbookname=Bench broken\n",
        "bench-broken.idx": idx,
        "bench-broken.dict": body,
    },
)
