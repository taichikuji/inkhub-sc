#!/usr/bin/env python3
"""Turn Princeton's WordNet database into a StarDict dictionary.

Reads the eight files a WordNet release calls its database, `index.noun`,
`index.verb`, `index.adj`, `index.adv` and the four `data.*` beside them,
and writes a StarDict trio plus the licence WordNet ships inside those same
files:

    <basename>.ifo    version 2.4.2, sametypesequence=m
    <basename>.idx    the sorted word list, one record per headword
    <basename>.dict   uncompressed, plain text senses
    LICENSE           WordNet's own terms, lifted out of the file headers

Run at image build time by scripts/in-container/build-p1-image.sh. Python 3
standard library only, no third party modules, and the same input gives the
same bytes out every time: nothing here reads a clock, a locale or an
environment variable, and every list is sorted before it is written.

The reasoning, the sizes and the collation decision are in
docs/reader/round-6-dictionary.md. The StarDict format is
https://github.com/huzheng001/stardict-3/blob/master/dict/doc/StarDictFileFormat
and WordNet's own file formats are its wndb(5) and wninput(5) man pages.

Usage:
  tools/wordnet-to-stardict.py --wordnet DIR --out DIR [--basename NAME]
                               [--bookname TEXT] [--quiet]
"""

import argparse
import os
import re
import struct
import sys

# WordNet's four parts of speech, in the order every entry prints them, and
# the word each one is called in the panel. The index files know 'a' for both
# ordinary adjectives and adjective satellites; the data files tell the two
# apart with 'a' and 's', and a reader has no use for the difference, so both
# print as "adjective".
POS_ORDER = ("n", "v", "a", "r")
POS_LABEL = {"n": "noun", "v": "verb", "a": "adjective", "r": "adverb"}
DATA_SS_TYPES = {"n": ("n",), "v": ("v",), "a": ("a", "s"), "r": ("r",)}

# Every WordNet database file opens with the same licence, one line per
# record, each line "  <n> <text>" with two trailing spaces. 3.1 has 29 of
# them. The count is read rather than assumed; this is only the ceiling that
# stops a malformed file being read to its end as a header.
LICENCE_MAX_LINES = 200
LICENCE_LINE = re.compile(r"^  (\d+) ?(.*?)\s*$")

# The StarDict spec: "The length of 'word_str' should be less than 256. In
# other words, (strlen(word) < 256)."
MAX_WORD_BYTES = 255


def die(message):
    """Stop, loudly, naming the file and the line that is wrong."""
    sys.stderr.write("wordnet-to-stardict: %s\n" % message)
    raise SystemExit(1)


# --------------------------------------------------------------------------
# The collation, which is the one thing in this script that has to be exactly
# right or StarDict's binary search walks past the word it is holding.
#
# The spec gives the comparison as source rather than as prose:
#
#     gint stardict_strcmp(const gchar *s1, const gchar *s2)
#     {
#         gint a = g_ascii_strcasecmp(s1, s2);
#         if (a == 0) return strcmp(s1, s2);
#         else return a;
#     }
#
# g_ascii_strcasecmp folds A to Z and nothing else, ignores the locale, and
# compares the folded bytes as unsigned char. strcmp compares the raw bytes,
# also as unsigned char. So the whole function is a two part key: fold the
# ASCII capitals, compare the bytes; on a tie, compare the unfolded bytes.
#
# sort_key returns that key as a tuple, and Python's bytes comparison IS C's
# strcmp for strings with no NUL in them: unsigned byte order, and a prefix
# sorts before the string it is a prefix of, which is what the C loop's
# final "*s1 - *s2" against the terminator does. Headwords with a NUL in them
# are refused before they ever reach here.
# --------------------------------------------------------------------------

_FOLD = bytes.maketrans(bytes(range(0x41, 0x5B)), bytes(range(0x61, 0x7B)))


def sort_key(word_bytes):
    """The StarDict sort key for one UTF-8 headword."""
    return (word_bytes.translate(_FOLD), word_bytes)


def stardict_strcmp(a, b):
    """The spec's own comparison, for tests and for reading aloud."""
    ka, kb = sort_key(a), sort_key(b)
    if ka < kb:
        return -1
    if ka > kb:
        return 1
    return 0


# --------------------------------------------------------------------------
# Reading WordNet
# --------------------------------------------------------------------------


def read_licence(path):
    """Return the licence header of a WordNet database file, as clean lines.

    The header is WordNet's own, and its terms ask for it: permission is
    granted "provided that you agree to comply with the following copyright
    notice and statements, including the disclaimer, and that the same appear
    on ALL copies". So the shipped LICENSE is lifted from the database itself
    rather than typed out here, where it could drift.
    """
    lines = []
    expected = 1
    with open(path, "rb") as handle:
        for raw in handle:
            if not raw.startswith(b"  "):
                break
            text = raw.decode("utf-8").rstrip("\n").rstrip("\r")
            match = LICENCE_LINE.match(text)
            if match is None:
                die("%s: licence line %d is not '  <n> <text>': %r"
                    % (path, expected, text))
            number = int(match.group(1))
            if number != expected:
                die("%s: licence lines are numbered %d where %d was next"
                    % (path, number, expected))
            lines.append(match.group(2))
            expected += 1
            if expected > LICENCE_MAX_LINES:
                die("%s: more than %d licence lines, which is not a WordNet "
                    "database file" % (path, LICENCE_MAX_LINES))
    if not lines:
        die("%s: no licence header, which is not a WordNet database file"
            % path)
    return lines


def data_lines(path):
    """Yield the records of a WordNet database file, header skipped."""
    with open(path, "rb") as handle:
        for number, raw in enumerate(handle, start=1):
            if raw.startswith(b"  "):
                continue
            try:
                text = raw.decode("utf-8")
            except UnicodeDecodeError as problem:
                die("%s line %d is not UTF-8: %s" % (path, number, problem))
            text = text.rstrip("\n").rstrip("\r").rstrip()
            if not text:
                continue
            yield number, text


def read_index(path, pos):
    """Read one index.<pos> file.

    Each record is

        lemma  pos  synset_cnt  p_cnt  [ptr_symbol...]  sense_cnt
        tagsense_cnt  synset_offset [synset_offset...]

    and the offsets come in WordNet's own sense order, most frequent first,
    which is the order the senses print in. Returns a list of
    (lemma, [offset, ...]) in file order.
    """
    out = []
    for number, line in data_lines(path):
        fields = line.split()
        if len(fields) < 6:
            die("%s line %d has %d fields, expected at least 6: %r"
                % (path, number, len(fields), line))
        lemma = fields[0]
        if fields[1] != pos:
            die("%s line %d is part of speech %r, expected %r"
                % (path, number, fields[1], pos))
        try:
            synset_cnt = int(fields[2])
            p_cnt = int(fields[3])
        except ValueError:
            die("%s line %d: synset_cnt or p_cnt is not a number: %r"
                % (path, number, line))
        at = 4 + p_cnt
        if len(fields) < at + 2:
            die("%s line %d claims %d pointer symbols it does not have"
                % (path, number, p_cnt))
        offsets = fields[at + 2:]
        if len(offsets) != synset_cnt:
            die("%s line %d claims %d synsets and lists %d offsets"
                % (path, number, synset_cnt, len(offsets)))
        for offset in offsets:
            if not offset.isdigit():
                die("%s line %d: %r is not a synset offset"
                    % (path, number, offset))
        out.append((lemma, offsets))
    if not out:
        die("%s has no entries" % path)
    return out


def read_data(path, ss_types):
    """Read one data.<pos> file into {synset_offset: gloss}.

    A record is a synset, and everything before " | " is the pointers and
    the words in it, which a plain text sense does not need. The gloss is
    what is after.
    """
    out = {}
    for number, line in data_lines(path):
        head, separator, gloss = line.partition(" | ")
        if not separator:
            die("%s line %d has no ' | ' gloss separator" % (path, number))
        fields = head.split()
        if len(fields) < 3:
            die("%s line %d has %d fields before the gloss, expected at "
                "least 3" % (path, number, len(fields)))
        offset, ss_type = fields[0], fields[2]
        if not offset.isdigit():
            die("%s line %d: %r is not a synset offset" % (path, number, offset))
        if ss_type not in ss_types:
            die("%s line %d is synset type %r, expected one of %s"
                % (path, number, ss_type, " ".join(ss_types)))
        if offset in out:
            die("%s line %d: synset offset %s appears twice"
                % (path, number, offset))
        gloss = gloss.strip()
        if not gloss:
            die("%s line %d: synset %s has an empty gloss"
                % (path, number, offset))
        out[offset] = gloss
    if not out:
        die("%s has no synsets" % path)
    return out


def split_gloss(gloss):
    """Split a WordNet gloss into its definition and its examples.

    A gloss is a definition, then any number of quoted examples, all
    separated by semicolons:

        a state of separation; "he lived in isolation"; "isolation of the
        infected patients"

    The semicolons that matter are the ones outside the quotes, because an
    example is free to hold one of its own. So the scan tracks the quotes,
    and a part that opens with a quote is an example. Everything before the
    first example is the definition, joined back with the semicolons it was
    written with.

    The examples keep WordNet's own quotation marks. They are how a reader
    tells a sentence about the word from the definition of it, and stripping
    them would also have to decide what to do with the attributions WordNet
    writes after the closing quote.
    """
    parts = []
    start = 0
    in_quotes = False
    for at, character in enumerate(gloss):
        if character == '"':
            in_quotes = not in_quotes
        elif character == ";" and not in_quotes:
            parts.append(gloss[start:at].strip())
            start = at + 1
    parts.append(gloss[start:].strip())
    parts = [part for part in parts if part]

    definition = []
    examples = []
    for part in parts:
        if part.startswith('"') or examples:
            examples.append(part)
        else:
            definition.append(part)
    return "; ".join(definition), examples


def render_entry(headword, senses_by_pos):
    """Render one headword's senses as the plain text the .dict carries.

    The shape, and it is fixed so a reader can lay it out without parsing
    anything back:

        noun
          1. <definition>
             "<example>"
          2. <definition>

        verb
          1. <definition>

    Parts of speech come in WordNet's own order, noun, verb, adjective,
    adverb, and only the ones this word has. Senses come in WordNet's sense
    order, which is the order its index file lists the synsets in, most
    frequently used first. No markup of any kind.
    """
    blocks = []
    for pos in POS_ORDER:
        senses = senses_by_pos.get(pos)
        if not senses:
            continue
        lines = [POS_LABEL[pos]]
        for at, gloss in enumerate(senses, start=1):
            definition, examples = split_gloss(gloss)
            if not definition:
                die("%s: sense %d of the %s is all example and no definition: "
                    "%r" % (headword, at, POS_LABEL[pos], gloss))
            lines.append("  %d. %s" % (at, definition))
            for example in examples:
                lines.append("     %s" % example)
        blocks.append("\n".join(lines))
    if not blocks:
        die("%s: no senses at all" % headword)
    return "\n\n".join(blocks)


def build(wordnet_dir, quiet):
    """Read the database and return the sorted (headword, text) pairs."""
    say = (lambda text: None) if quiet else (
        lambda text: sys.stdout.write("    %s\n" % text))

    needed = []
    for pos in POS_ORDER:
        suffix = {"n": "noun", "v": "verb", "a": "adj", "r": "adv"}[pos]
        needed.append(("index.%s" % suffix, "data.%s" % suffix, pos))

    missing = []
    for index_name, data_name, _ in needed:
        for name in (index_name, data_name):
            if not os.path.isfile(os.path.join(wordnet_dir, name)):
                missing.append(name)
    if missing:
        die("%s is not a WordNet database directory: it has no %s"
            % (wordnet_dir, ", ".join(missing)))

    # One licence, proved to be one licence. All eight files carry the same
    # header; if a release ever ships two different ones, the LICENSE this
    # writes would be a guess, so it stops instead.
    licence = None
    licence_from = None
    for index_name, data_name, _ in needed:
        for name in (index_name, data_name):
            path = os.path.join(wordnet_dir, name)
            lines = read_licence(path)
            if licence is None:
                licence, licence_from = lines, name
            elif lines != licence:
                die("%s and %s carry different licence headers" % (licence_from, name))
    say("licence header: %d lines, the same in all eight database files"
        % len(licence))

    # headword -> {pos: [gloss, ...]}. Insertion order is not relied on: the
    # whole list is sorted before anything is written.
    entries = {}
    for index_name, data_name, pos in needed:
        index = read_index(os.path.join(wordnet_dir, index_name), pos)
        data = read_data(os.path.join(wordnet_dir, data_name), DATA_SS_TYPES[pos])
        senses = 0
        for lemma, offsets in index:
            headword = lemma.replace("_", " ")
            glosses = []
            for offset in offsets:
                gloss = data.get(offset)
                if gloss is None:
                    die("%s: %r names synset %s, which %s does not have"
                        % (index_name, lemma, offset, data_name))
                glosses.append(gloss)
            by_pos = entries.setdefault(headword, {})
            if pos in by_pos:
                die("%s: %r appears twice in one index file" % (index_name, lemma))
            by_pos[pos] = glosses
            senses += len(glosses)
        say("%-11s %6d headwords, %6d senses, from %d synsets in %s"
            % (index_name, len(index), senses, len(data), data_name))

    pairs = []
    for headword, by_pos in entries.items():
        word_bytes = headword.encode("utf-8")
        if b"\0" in word_bytes or b"\n" in word_bytes:
            die("headword %r has a NUL or a newline in it" % headword)
        if len(word_bytes) > MAX_WORD_BYTES:
            die("headword %r is %d bytes; StarDict requires under %d"
                % (headword, len(word_bytes), MAX_WORD_BYTES + 1))
        pairs.append((word_bytes, render_entry(headword, by_pos).encode("utf-8")))

    pairs.sort(key=lambda pair: sort_key(pair[0]))
    for at in range(1, len(pairs)):
        if pairs[at][0] == pairs[at - 1][0]:
            die("headword %r was built twice" % pairs[at][0].decode("utf-8"))
    return pairs, licence


def write_dictionary(pairs, licence, out_dir, basename, bookname, quiet):
    """Write the .dict, the .idx, the .ifo and the LICENSE."""
    say = (lambda text: None) if quiet else (
        lambda text: sys.stdout.write("    %s\n" % text))
    os.makedirs(out_dir, exist_ok=True)

    dict_path = os.path.join(out_dir, "%s.dict" % basename)
    idx_path = os.path.join(out_dir, "%s.idx" % basename)
    ifo_path = os.path.join(out_dir, "%s.ifo" % basename)
    licence_path = os.path.join(out_dir, "LICENSE")

    # sametypesequence=m and one data entry per word, so the entry IS the
    # whole record: no type byte in front of it, and no terminating NUL after
    # it, because the spec drops both for the last field of a word. The size
    # in the .idx is what says where it ends.
    index = bytearray()
    offset = 0
    with open(dict_path, "wb") as handle:
        for word, text in pairs:
            handle.write(text)
            index += word
            index += b"\0"
            index += struct.pack(">II", offset, len(text))
            offset += len(text)
    dict_bytes = offset

    with open(idx_path, "wb") as handle:
        handle.write(index)

    # idxfilesize must be the size of the .idx as written, and wordcount the
    # number of records in it. Both are computed from what went to disk
    # rather than from what was intended to.
    idx_bytes = os.path.getsize(idx_path)
    if idx_bytes != len(index):
        die("%s is %d bytes on disk and %d in hand" % (idx_path, idx_bytes, len(index)))

    ifo = [
        "StarDict's dict ifo file",
        "version=2.4.2",
        "bookname=%s" % bookname,
        "wordcount=%d" % len(pairs),
        "idxfilesize=%d" % idx_bytes,
        "sametypesequence=m",
        "author=Princeton University",
        "website=https://wordnet.princeton.edu/",
    ]
    with open(ifo_path, "wb") as handle:
        handle.write(("\n".join(ifo) + "\n").encode("utf-8"))

    with open(licence_path, "wb") as handle:
        handle.write(("\n".join(licence) + "\n").encode("utf-8"))

    say("%-14s %10d bytes" % (os.path.basename(ifo_path), os.path.getsize(ifo_path)))
    say("%-14s %10d bytes, %d records" % (os.path.basename(idx_path), idx_bytes, len(pairs)))
    say("%-14s %10d bytes" % (os.path.basename(dict_path), dict_bytes))
    say("%-14s %10d bytes" % ("LICENSE", os.path.getsize(licence_path)))
    return {
        "wordcount": len(pairs),
        "ifo": os.path.getsize(ifo_path),
        "idx": idx_bytes,
        "dict": dict_bytes,
        "license": os.path.getsize(licence_path),
    }


def main(argv):
    parser = argparse.ArgumentParser(
        description="Convert a WordNet database into a StarDict dictionary.",
        allow_abbrev=False)
    parser.add_argument("--wordnet", required=True,
                        help="the unpacked WordNet database directory "
                             "(the one holding index.noun and data.noun)")
    parser.add_argument("--out", required=True,
                        help="where to write the .ifo, .idx, .dict and LICENSE")
    parser.add_argument("--basename", default="wordnet",
                        help="the name the three files share (default: wordnet)")
    parser.add_argument("--bookname", default="WordNet 3.1",
                        help="the bookname= the .ifo carries "
                             "(default: WordNet 3.1)")
    parser.add_argument("--quiet", action="store_true",
                        help="say nothing on the way through")
    args = parser.parse_args(argv)

    if not args.basename or "/" in args.basename:
        die("--basename must be a plain file name, got %r" % args.basename)

    pairs, licence = build(args.wordnet, args.quiet)
    sizes = write_dictionary(pairs, licence, args.out, args.basename,
                             args.bookname, args.quiet)
    if not args.quiet:
        sys.stdout.write(
            "    %d headwords, %d bytes of senses\n"
            % (sizes["wordcount"], sizes["dict"]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
