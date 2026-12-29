#!/usr/bin/env python3
"""Derive the Five letters word list from Princeton's WordNet database.

Reads `index.noun`, `index.verb`, `index.adj` and the three `data.*` beside
them, and writes one five-letter word per line, sorted, with a header saying
where the list came from and by what rules.

Run at image build time by scripts/in-container/build-p1-image.sh, which packs
the result into the Five letters app's own card image as `words.txt`. Python 3
standard library only, no third party modules, and the same input gives the
same bytes out every time: nothing here reads a clock, a locale or an
environment variable, and the list is sorted before it is written.

THE RULES, and each of them is a line of `derive` below.

  1. Five characters, every one of the twenty six lower-case ASCII letters.
     That one rule is what excludes the hyphens, the apostrophes, the digits
     and the collocations WordNet writes with underscores.
  2. A noun, a verb or an adjective. Adverbs are left out because five-letter
     adverbs are almost all inflections of adjectives that are in the list
     already, and a word game with `aptly` in it and not `apply` is a game
     that feels wrong.
  3. NOT A PROPER NOUN, and this is the rule that needs the data files rather
     than the index. WordNet's index files are entirely lower case, so
     `wales` and `crane` look alike in them; the data files keep the case a
     word is written with, so a lemma is a common word if at least one synset
     it belongs to spells it in lower case. `china` stays, because the ware a
     table is laid with is spelled in lower case in the same database that
     spells the country with a capital.

The file formats are WordNet's own wndb(5) and wninput(5) man pages, and
tools/wordnet-to-stardict.py beside this file reads the same files for the
reader's dictionary.

Usage:
  tools/wordnet-five-letters.py --wordnet DIR --out FILE [--quiet]
"""

import argparse
import os
import re
import sys

# The three parts of speech this list is made of, and the file suffix each
# one's pair of files carries.
POS_FILES = (("n", "noun"), ("v", "verb"), ("a", "adj"))

# A data file's synset types, per part of speech. Adjectives come in two, an
# ordinary one and a satellite, and a word game has no use for the difference.
DATA_SS_TYPES = {"n": ("n",), "v": ("v",), "a": ("a", "s")}

# How long a word in this list is.
LENGTH = 5

# A word in a data file may carry a syntactic marker, `hot(p)`, which is about
# where an adjective may stand and is not part of the word.
MARKER = re.compile(r"\(.\)$")

WORD = re.compile(r"^[a-z]{%d}$" % LENGTH)


def die(message):
    """Stop, loudly, naming the file and the line that is wrong."""
    sys.stderr.write("wordnet-five-letters: %s\n" % message)
    raise SystemExit(1)


def data_lines(path):
    """Yield (line number, text) for every record, past the licence header.

    A WordNet database file opens with its licence, one line per record, each
    beginning with two spaces. No record does, so the header is skipped by
    what it looks like rather than by a count.
    """
    try:
        handle = open(path, "r", encoding="utf-8", errors="replace")
    except OSError as problem:
        die("cannot read %s: %s" % (path, problem))
    with handle:
        for number, line in enumerate(handle, start=1):
            line = line.rstrip("\n")
            if not line or line.startswith(" "):
                continue
            yield number, line


def read_index(path, pos):
    """Read one index.<pos> file into [(lemma, [synset offset, ...]), ...].

    A record is

        lemma  pos  synset_cnt  p_cnt  [ptr_symbol...]  sense_cnt
        tagsense_cnt  synset_offset [synset_offset...]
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
        out.append((lemma, offsets))
    if not out:
        die("%s has no entries" % path)
    return out


def read_data(path, ss_types):
    """Read one data.<pos> file into {synset offset: [word as written, ...]}.

    A record is a synset:

        synset_offset lex_filenum ss_type w_cnt word lex_id [word lex_id...]
        p_cnt [pointers...] | gloss

    Only the words are wanted, and only for their CASE: everything the gloss
    carries is the dictionary's business and not this list's.
    """
    out = {}
    for number, line in data_lines(path):
        head = line.partition(" | ")[0]
        fields = head.split()
        if len(fields) < 5:
            die("%s line %d has %d fields before the gloss, expected at least 5"
                % (path, number, len(fields)))
        offset, ss_type = fields[0], fields[2]
        if not offset.isdigit():
            die("%s line %d: %r is not a synset offset" % (path, number, offset))
        if ss_type not in ss_types:
            die("%s line %d is synset type %r, expected one of %s"
                % (path, number, ss_type, " ".join(ss_types)))
        try:
            w_cnt = int(fields[3], 16)
        except ValueError:
            die("%s line %d: w_cnt %r is not a hexadecimal number"
                % (path, number, fields[3]))
        words = []
        for i in range(w_cnt):
            at = 4 + 2 * i
            if at >= len(fields):
                die("%s line %d claims %d words and lists %d"
                    % (path, number, w_cnt, i))
            words.append(MARKER.sub("", fields[at]))
        if offset in out:
            die("%s line %d: synset offset %s appears twice"
                % (path, number, offset))
        out[offset] = words
    if not out:
        die("%s has no synsets" % path)
    return out


def derive(wordnet_dir, say):
    """Return the sorted list of words, and the counts behind it."""
    words = set()
    lemmas_seen = 0
    dropped_shape = 0
    dropped_proper = 0

    for pos, suffix in POS_FILES:
        index_path = os.path.join(wordnet_dir, "index.%s" % suffix)
        data_path = os.path.join(wordnet_dir, "data.%s" % suffix)
        index = read_index(index_path, pos)
        data = read_data(data_path, DATA_SS_TYPES[pos])
        kept = 0
        for lemma, offsets in index:
            lemmas_seen += 1
            # Rule 1: the shape.
            if not WORD.match(lemma):
                dropped_shape += 1
                continue
            # Rule 3: at least one synset spells it in lower case.
            common = False
            for offset in offsets:
                forms = data.get(offset)
                if forms is None:
                    die("%s names synset %s, which %s does not have"
                        % (index_path, offset, data_path))
                for form in forms:
                    if form.lower() == lemma and form == lemma:
                        common = True
                        break
                if common:
                    break
            if not common:
                dropped_proper += 1
                continue
            if lemma not in words:
                kept += 1
            words.add(lemma)
        say("%-9s %6d lemmas, %5d new five-letter words"
            % (suffix, len(index), kept))

    return sorted(words), lemmas_seen, dropped_shape, dropped_proper


def main(argv):
    parser = argparse.ArgumentParser(
        description="Derive the Five letters word list from WordNet.")
    parser.add_argument("--wordnet", required=True,
                        help="the WordNet database directory")
    parser.add_argument("--out", required=True, help="the file to write")
    parser.add_argument("--quiet", action="store_true",
                        help="say nothing on stdout")
    args = parser.parse_args(argv[1:])

    say = (lambda text: None) if args.quiet else (
        lambda text: sys.stdout.write("    %s\n" % text))

    words, lemmas, shape, proper = derive(args.wordnet, say)
    if not words:
        die("that database gave no five-letter words at all, which cannot be "
            "right: check %s" % args.wordnet)

    lines = [
        "# The Five letters word list (round 41d).",
        "#",
        "# Derived from Princeton's WordNet 3.1 database by",
        "# tools/wordnet-five-letters.py when this image was built. It is the",
        "# five-letter lemmas of the nouns, verbs and adjectives that WordNet's",
        "# own data files spell in lower case, which is what leaves the proper",
        "# nouns out; written with the twenty six letters and nothing else,",
        "# which is what leaves the hyphens, the apostrophes and the",
        "# collocations out.",
        "#",
        "# %d lemmas read, %d were not five lower-case letters, %d were proper"
        % (lemmas, shape, proper),
        "# nouns and nothing else.",
        "#",
        "# words=%d" % len(words),
    ]
    lines.extend(words)
    text = "\n".join(lines) + "\n"

    try:
        with open(args.out, "w", encoding="utf-8") as handle:
            handle.write(text)
    except OSError as problem:
        die("cannot write %s: %s" % (args.out, problem))

    if not args.quiet:
        sys.stdout.write("    %d words, %d bytes, in %s\n"
                         % (len(words), len(text), args.out))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
