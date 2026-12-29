#!/usr/bin/env bash
#
# Reader round 6: the dictionary payload. WordNet in, StarDict out, twice the
# same.
#
# The panel and the Rust lookup are the crate's and are tested there. This
# file is about the data underneath them, and it asks four things:
#
#   1. Is the source pinned the way every other reader source is, by SHA-256
#      over a release tarball from the project's own host?
#   2. Does the converter implement the format? Not "does it write files":
#      does the .ifo say what the spec says it must say, is the .idx sorted by
#      the spec's own comparison function, and do the offsets in it land on
#      the right bytes of the .dict when read back the StarDict way?
#   3. Is it deterministic? The same database in must give the same bytes out,
#      or two images built from one lock carry two different dictionaries.
#   4. Does it fail loud? A missing database, a damaged one, a headword too
#      long for the format: each of those is an exit code and a sentence, not
#      a dictionary with a hole in it.
#
# It runs entirely on tests/wordnet/, the hand written excerpt, so it needs no
# network and no 16 MB download. tests/wordnet/README.md says what is in it
# and why. The install rules and the licence notice are tests/42's.
#
# It is 89d and not 90 because test.sh sends [0-8]*.sh to stage 1 and 9*.sh to
# the privileged loop-device stage, and nothing here needs a loop device. It
# sits after 89c-reader.sh, which is the round it follows.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

TOOL="${REPO}/tools/wordnet-to-stardict.py"
FIXTURE="${REPO}/tests/wordnet"
LOCK="${REPO}/mainline/reader/sources.lock"
FETCH="${REPO}/mainline/reader/fetch.sh"
BUILDER="${REPO}/scripts/in-container/build-p1-image.sh"
DOC="${REPO}/docs/reader/round-6-dictionary.md"
# Round 54: the dictionaries a reader puts on the card, their three fixtures
# and the page that explains them.
CARD="${REPO}/mainline/src/libra2-launcher2/libra2-ui/fixtures/dict-card"
DOC54="${REPO}/docs/reader/round-54-dictionaries.md"
WORK=/tmp/libra2-dictionary-test

rm -rf "${WORK}"
mkdir -p "${WORK}"

# report_lines TEXT - turn a PASS/FAIL report from one of the python blocks
# below into this file's own assertions, one each.
#
# The blocks print a line per claim rather than exiting non-zero, so a run
# that finds four things wrong says all four. Anything else on stdout is a
# failure by itself: a python block that printed a traceback would otherwise
# be a silent green.
report_lines() {
	local text="$1"
	local line
	while IFS= read -r line; do
		[ -n "${line}" ] || continue
		case "${line}" in
		"PASS "*) pass "${line#PASS }" ;;
		"FAIL "*) fail "${line#FAIL }" ;;
		*) fail "the report printed something that is not a claim: ${line}" ;;
		esac
	done <<<"${text}"
}

# ---------------------------------------------------------------------------
heading "the converter exists, and carries nothing in with it"

assert_file "tools/wordnet-to-stardict.py exists" "${TOOL}"
if [ -x "${TOOL}" ]; then
	pass "and is executable"
else
	fail "tools/wordnet-to-stardict.py is not executable"
fi

if [ -f "${TOOL}" ]; then
	head_line="$(head -1 "${TOOL}")"
	assert_eq "its shebang is python3" "#!/usr/bin/env python3" "${head_line}"
	assert_ok "it compiles under this python" python3 -m py_compile "${TOOL}"

	# The round's rule, and it is not decoration: this runs inside the build
	# container at image build time, where pip has never been run and must
	# never need to be. Every import is checked against the interpreter's own
	# list of standard library modules, not against a list kept here, so a
	# helpful third-party import is a failing test rather than a broken image
	# build months later.
	strays=""
	found=0
	while IFS= read -r module; do
		found=$((found + 1))
		if python3 -c 'import sys; raise SystemExit(0 if sys.argv[1] in sys.stdlib_module_names else 1)' \
			"${module}"; then
			continue
		fi
		strays="${strays} ${module}"
	done < <(sed -n 's/^import \([a-zA-Z0-9_]*\).*/\1/p;s/^from \([a-zA-Z0-9_]*\) import.*/\1/p' "${TOOL}" | sort -u)
	if [ "${found}" -eq 0 ]; then
		fail "no import lines found at all, so nothing was checked"
	elif [ -z "${strays}" ]; then
		pass "all ${found} of its imports are standard library modules"
	else
		fail "it imports${strays}, which the build container does not promise"
	fi
fi

# ---------------------------------------------------------------------------
heading "the source is pinned where the engine's sources are"

assert_file "the reader's lock exists" "${LOCK}"
if [ -f "${LOCK}" ]; then
	wn_line="$(awk '$1 !~ /^#/ && $2 == "wordnet" { print }' "${LOCK}")"
	if [ -n "${wn_line}" ]; then
		pass "the lock pins wordnet"
	else
		fail "the lock has no wordnet record"
	fi
	assert_eq "as a tarball, not a git tree" "tar" "$(awk '{print $1}' <<<"${wn_line}")"
	assert_eq "at version 3.1" "3.1" "$(awk '{print $3}' <<<"${wn_line}")"
	wn_digest="$(awk '{print $4}' <<<"${wn_line}")"
	assert_eq "by the sha256 this round measured" \
		"3f7d8be8ef6ecc7167d39b10d66954ec734280b5bdcd57f7d9eafe429d11c22a" \
		"${wn_digest}"
	wn_url="$(awk '{print $5}' <<<"${wn_line}")"
	assert_eq "from Princeton's own host" \
		"https://wordnetcode.princeton.edu/wn3.1.dict.tar.gz" "${wn_url}"

	lock_text="$(cat "${LOCK}")"
	assert_contains "and the lock says a database is not a library" \
		"${lock_text}" "ONE RECORD IS NOT A LIBRARY"
	assert_contains "and why 3.1 and not the fork" "${lock_text}" \
		"Open English WordNet"
fi

if [ -f "${FETCH}" ]; then
	fetch_text="$(cat "${FETCH}")"
	assert_contains "fetch.sh counts nine tarballs now" "${fetch_text}" \
		"nine release"
	assert_contains "and says the ninth is the dictionary" "${fetch_text}" \
		"WordNet 3.1, the dictionary"
fi

# ---------------------------------------------------------------------------
heading "the collation is the specification's own function"

# The one thing in the converter that has to be exactly right. StarDict finds
# a word by binary search, so a word list sorted by any other rule is a
# dictionary that answers some words and not others, with nothing to say it is
# doing so. The spec gives the comparison as C:
#
#     a = g_ascii_strcasecmp(s1, s2);
#     if (a == 0) return strcmp(s1, s2); else return a;
#
# which is: fold A to Z, compare the bytes; on a tie, compare the unfolded
# bytes. The table below is the parts of that sentence, one pair each. The
# last two are the ones a locale-aware sort would get wrong: a non-ASCII byte
# is not a letter to this function, and it compares as its unsigned value.
TEXT_REPORT="$(python3 - "${TOOL}" <<'PY'
import importlib.util
import sys

spec = importlib.util.spec_from_file_location("w2s", sys.argv[1])
module = importlib.util.module_from_spec(spec)
try:
    spec.loader.exec_module(module)
except Exception as problem:
    print("FAIL the converter would not import as a module: %s" % problem)
    raise SystemExit(0)

cases = [
    (b"a", b"B", -1, "a sorts before B, because the fold happens first"),
    (b"B", b"a", 1, "and B after a"),
    (b"A", b"a", -1, "A sorts before a, because the tie breaks on the raw bytes"),
    (b"a", b"A", 1, "and a after A"),
    (b"Zebra", b"apple", 1, "Zebra sorts after apple, not before it"),
    (b"abc", b"abcd", -1, "a prefix sorts before the word it is a prefix of"),
    (b"abc", b"abc", 0, "a word equals itself"),
    (b"dog ear", b"dog's ear", -1, "space (0x20) sorts before apostrophe (0x27)"),
    (b"dog's ear", b"dog-eared", -1, "apostrophe (0x27) before hyphen (0x2d)"),
    (b"'twixt", b"8vo", -1, "apostrophe before a digit"),
    (b"8vo", b"allure", -1, "a digit before a letter"),
    (b"caf\xc3\xa9", b"cafe", 1, "a non-ASCII byte is not a letter, and 0xc3 is above 'e'"),
    (b"stra\xc3\x9fe", b"strasse", 1, "and no locale rule folds it to something else"),
]
for left, right, want, why in cases:
    got = module.stardict_strcmp(left, right)
    if got == want:
        print("PASS %s" % why)
    else:
        print("FAIL %s: stardict_strcmp gave %d, wanted %d" % (why, got, want))

# The sort key and the comparison must be the same rule, because the writer
# sorts with the key and every claim above is about the function.
words = [c[0] for c in cases] + [c[1] for c in cases]
by_key = sorted(set(words), key=module.sort_key)
ok = all(module.stardict_strcmp(by_key[i], by_key[i + 1]) < 0
         for i in range(len(by_key) - 1))
print("%s the sort key orders words exactly as the comparison does"
      % ("PASS" if ok else "FAIL"))
PY
)"
report_lines "${TEXT_REPORT}"

# ---------------------------------------------------------------------------
heading "the fixture is a WordNet database, not a lookalike"

for name in index.noun index.verb index.adj index.adv \
	data.noun data.verb data.adj data.adv; do
	assert_file "tests/wordnet/${name} exists" "${FIXTURE}/${name}"
done
assert_file "and a README saying what is in it" "${FIXTURE}/README.md"

TEXT_REPORT="$(python3 - "${FIXTURE}" <<'PY'
import os
import sys

root = sys.argv[1]
POS = {"noun": "n", "verb": "v", "adj": "a", "adv": "r"}

# WordNet's format: the first field of a data line is that line's byte offset
# in the file it is in, and the index files name synsets by it. The fixture is
# checked in, so nothing recomputes those numbers at run time; this is what
# stops an edit that moves a line from quietly shipping a wrong fixture.
offsets = {}
for pos in POS:
    path = os.path.join(root, "data.%s" % pos)
    wrong = []
    count = 0
    at = 0
    seen = set()
    with open(path, "rb") as handle:
        for raw in handle:
            if not raw.startswith(b"  "):
                field = raw.split(b" ", 1)[0].decode("ascii")
                count += 1
                if field != "%08d" % at:
                    wrong.append("%s says %s at byte %d" % (path, field, at))
                seen.add(field)
            at += len(raw)
    offsets[pos] = seen
    if wrong:
        print("FAIL data.%s: %d synset offsets are not byte offsets: %s"
              % (pos, len(wrong), "; ".join(wrong[:3])))
    else:
        print("PASS data.%s: all %d synset offsets are the line's own byte offset"
              % (pos, count))

for pos, letter in sorted(POS.items()):
    path = os.path.join(root, "index.%s" % pos)
    dangling = []
    lemmas = []
    with open(path, "rb") as handle:
        for raw in handle:
            if raw.startswith(b"  "):
                continue
            fields = raw.decode("utf-8").split()
            lemmas.append(fields[0])
            if fields[1] != letter:
                dangling.append("%s is not a %s" % (fields[0], pos))
            synset_cnt = int(fields[2])
            p_cnt = int(fields[3])
            for offset in fields[4 + p_cnt + 2:]:
                if offset not in offsets[pos]:
                    dangling.append("%s points at %s" % (fields[0], offset))
            if len(fields[4 + p_cnt + 2:]) != synset_cnt:
                dangling.append("%s claims %d synsets" % (fields[0], synset_cnt))
    if dangling:
        print("FAIL index.%s: %s" % (pos, "; ".join(dangling[:3])))
    else:
        print("PASS index.%s: %d lemmas, every synset it names is in data.%s"
              % (pos, len(lemmas), pos))
    if lemmas == sorted(lemmas):
        print("PASS index.%s is in the ascending lemma order WordNet writes"
              % pos)
    else:
        print("FAIL index.%s is not in ascending lemma order" % pos)

# The licence header, which is what the converter lifts out. Same shape in all
# eight files, numbered from one, no gaps.
headers = {}
for pos in POS:
    for prefix in ("index", "data"):
        name = "%s.%s" % (prefix, pos)
        lines = []
        with open(os.path.join(root, name), "rb") as handle:
            for raw in handle:
                if not raw.startswith(b"  "):
                    break
                lines.append(raw.decode("utf-8").rstrip())
        headers[name] = lines
one = headers["data.noun"]
if all(lines == one for lines in headers.values()):
    print("PASS all eight files carry the same %d line licence header" % len(one))
else:
    print("FAIL the eight files do not carry the same licence header")
if [line.split()[0] for line in one] == [str(n) for n in range(1, len(one) + 1)]:
    print("PASS its lines are numbered 1 to %d with no gap" % len(one))
else:
    print("FAIL its lines are not numbered 1 upwards")
PY
)"
report_lines "${TEXT_REPORT}"

# ---------------------------------------------------------------------------
heading "the conversion, read back the way the specification says to"

conv_out="${WORK}/one"
conv_log="${WORK}/one.log"
if python3 "${TOOL}" --wordnet "${FIXTURE}" --out "${conv_out}" \
	--bookname "WordNet fixture" >"${conv_log}" 2>&1; then
	pass "the converter runs on the fixture"
else
	fail "the converter failed on the fixture: $(tail -3 "${conv_log}" | tr '\n' ' ')"
fi

for name in wordnet.ifo wordnet.idx wordnet.dict LICENSE; do
	assert_file "it wrote ${name}" "${conv_out}/${name}"
done

TEXT_REPORT="$(python3 - "${conv_out}" "${FIXTURE}" <<'PY'
import os
import struct
import sys

out, fixture = sys.argv[1], sys.argv[2]


def claim(ok, text):
    print("%s %s" % ("PASS" if ok else "FAIL", text))


# --- the .ifo -------------------------------------------------------------
ifo_bytes = open(os.path.join(out, "wordnet.ifo"), "rb").read()
claim(ifo_bytes.endswith(b"\n"), "the .ifo ends with a newline, as the spec requires")
ifo_lines = ifo_bytes.decode("utf-8").rstrip("\n").split("\n")
claim(ifo_lines[0] == "StarDict's dict ifo file",
      "its first line is the magic data and nothing else")
claim(ifo_lines[1] == "version=2.4.2",
      "its first key is version, and the version is 2.4.2")
fields = {}
for line in ifo_lines[1:]:
    key, _, value = line.partition("=")
    fields[key] = value
claim(fields.get("bookname") == "WordNet fixture",
      "bookname is the one it was given")
claim(fields.get("sametypesequence") == "m",
      "sametypesequence is m, one plain text meaning per word")
claim("dicttype" not in fields,
      "and it does not claim dicttype=wordnet, which is a StarDict plugin format")

idx_path = os.path.join(out, "wordnet.idx")
idx_bytes = open(idx_path, "rb").read()
claim(fields.get("idxfilesize") == str(len(idx_bytes)),
      "idxfilesize is the .idx's real size, %d bytes" % len(idx_bytes))

# --- the .idx -------------------------------------------------------------
records = []
at = 0
broken = None
while at < len(idx_bytes):
    end = idx_bytes.find(b"\0", at)
    if end < 0 or end + 9 > len(idx_bytes):
        broken = "a record at byte %d runs off the end" % at
        break
    word = idx_bytes[at:end]
    offset, size = struct.unpack(">II", idx_bytes[end + 1:end + 9])
    records.append((word, offset, size))
    at = end + 9
claim(broken is None, "every .idx record is a word, an offset and a size%s"
      % ("" if broken is None else ": " + broken))
claim(fields.get("wordcount") == str(len(records)),
      "wordcount is the number of records in the .idx, %d" % len(records))
claim(len(records) == 36, "and the fixture's 36 headwords all made it")

fold = bytes.maketrans(bytes(range(0x41, 0x5B)), bytes(range(0x61, 0x7B)))
key = lambda word: (word.translate(fold), word)
out_of_order = [
    (records[i][0], records[i + 1][0])
    for i in range(len(records) - 1)
    if not key(records[i][0]) < key(records[i + 1][0])
]
claim(not out_of_order, "the word list is sorted by stardict_strcmp%s"
      % ("" if not out_of_order
         else ": %r comes before %r" % (out_of_order[0][0], out_of_order[0][1])))
claim([r[0] for r in records[:3]] == [b"'twixt", b"8vo", b"allure"],
      "which puts 'twixt, then 8vo, then allure at the front")
words = [r[0] for r in records]
try:
    first = words.index(b"dog ear")
    trio = words[first:first + 3] == [b"dog ear", b"dog's ear", b"dog-eared"]
except ValueError:
    trio = False
claim(trio, "and dog ear, dog's ear, dog-eared in that order and no other")
claim(all(len(word) < 256 for word, _, _ in records),
      "no headword reaches the 256 byte limit the spec sets")

dict_path = os.path.join(out, "wordnet.dict")
dict_bytes = open(dict_path, "rb").read()
claim(records[0][1] == 0, "the first entry starts at byte 0 of the .dict")
gaps = [i for i in range(len(records) - 1)
        if records[i][1] + records[i][2] != records[i + 1][1]]
claim(not gaps, "the entries tile the .dict with no gap and no overlap")
claim(records[-1][1] + records[-1][2] == len(dict_bytes),
      "and the last one ends exactly at the end of the file, %d bytes"
      % len(dict_bytes))
claim(all(size > 0 for _, _, size in records), "no entry is empty")
claim(b"\0" not in dict_bytes,
      "the .dict has no NUL in it: sametypesequence drops the terminator on "
      "the last field, and this dictionary has only that one")


# --- three known lookups, found the way a reader finds them ---------------
def look_up(needle):
    """Binary search the .idx by stardict_strcmp, as StarDict does."""
    want = key(needle)
    low, high = 0, len(records) - 1
    while low <= high:
        middle = (low + high) // 2
        here = key(records[middle][0])
        if here < want:
            low = middle + 1
        elif here > want:
            high = middle - 1
        else:
            _, offset, size = records[middle]
            return dict_bytes[offset:offset + size].decode("utf-8")
    return None


light = look_up(b"light")
claim(light is not None, "light is found")
if light is not None:
    blocks = light.split("\n\n")
    claim([b.split("\n")[0] for b in blocks] ==
          ["noun", "verb", "adjective", "adverb"],
          "and prints its four parts of speech in WordNet's own order")
    claim("  1. the visible radiation by which a page is read" in light,
          "its first noun sense is the gloss, numbered, with no markup")
    claim('     "there was just enough light to read by"' in light,
          "and the example under it, indented further")
    claim("  1. having plenty of light; easy to read in" in light,
          "a definition keeps the semicolons WordNet wrote inside it")

dog_ear = look_up(b"dog ear")
claim(dog_ear is not None, "dog ear is found, underscore turned into a space")
if dog_ear is not None:
    claim(dog_ear.startswith("noun\n  1. a corner of a page folded down"),
          "and reads as a noun first")
    claim("\n\nverb\n  1. fold down the corner of a page" in dog_ear,
          "then as a verb, one blank line between them")

read = look_up(b"read")
claim(read is not None, "read is found")
if read is not None:
    lines = read.split("\n")
    claim(lines[0] == "verb", "it is a verb here and nothing else")
    claim(lines[1] == "  1. take in the sense of written words",
          "its definition stops at the first example")
    claim(lines[2] == '     "she read the letter twice"', "the first example")
    claim(lines[3] == '     "read on; the next page explains it"',
          "and the second, whose own semicolon did not split it in two")
    claim(len(lines) == 4, "and there is nothing else in the entry")

claim(look_up(b"dictionary") is None,
      "a word that is not in it comes back with nothing, not with a neighbour")
claim(look_up(b"LIGHT") is None,
      "and an exact search is exact: LIGHT is not light to stardict_strcmp")

# --- the licence, lifted from the database itself -------------------------
licence = open(os.path.join(out, "LICENSE"), "rb").read().decode("utf-8")
header = []
with open(os.path.join(fixture, "data.noun"), "rb") as handle:
    for raw in handle:
        if not raw.startswith(b"  "):
            break
        # "  <n> <text>", so drop the two leading spaces, then the number.
        text = raw.decode("utf-8").rstrip()[2:]
        header.append(text.partition(" ")[2])
claim(licence == "\n".join(header) + "\n",
      "the LICENSE is the database's own header, numbers and padding removed")
claim(licence.endswith("This text is what tests/89d asserts it copied.\n"),
      "and it is the header this fixture wrote, not one typed into the tool")
PY
)"
report_lines "${TEXT_REPORT}"

# ---------------------------------------------------------------------------
heading "the same database in, the same bytes out"

# Two runs into two directories. Not "run it twice and diff the second against
# the first", which a converter that wrote the same wrong thing twice would
# pass: the point is that nothing in it reads a clock, a locale, a hash seed
# or the order a directory happens to be listed in.
conv_two="${WORK}/two"
if PYTHONHASHSEED=random TZ=Pacific/Auckland LC_ALL=C.UTF-8 \
	python3 "${TOOL}" --wordnet "${FIXTURE}" --out "${conv_two}" \
	--bookname "WordNet fixture" --quiet >"${WORK}/two.log" 2>&1; then
	pass "a second run, with a different hash seed, timezone and locale, succeeds"
else
	fail "the second run failed: $(tail -3 "${WORK}/two.log" | tr '\n' ' ')"
fi
same=0
for name in wordnet.ifo wordnet.idx wordnet.dict LICENSE; do
	one_sum="$(sha256sum "${conv_out}/${name}" 2>/dev/null | cut -d' ' -f1)"
	two_sum="$(sha256sum "${conv_two}/${name}" 2>/dev/null | cut -d' ' -f1)"
	if [ -n "${one_sum}" ] && [ "${one_sum}" = "${two_sum}" ]; then
		same=$((same + 1))
	else
		fail "${name} differs between two runs of the same input"
	fi
done
[ "${same}" -eq 4 ] && pass "all four files are identical to the byte across both runs"

# ---------------------------------------------------------------------------
heading "it fails loud, which is the only other thing it may do"

assert_refuses "an empty directory is refused, not converted" \
	python3 "${TOOL}" --wordnet "${WORK}" --out "${WORK}/empty"
assert_refuses "and a directory that does not exist" \
	python3 "${TOOL}" --wordnet "${WORK}/nowhere" --out "${WORK}/nowhere-out"
assert_refuses "and --basename with a path in it" \
	python3 "${TOOL}" --wordnet "${FIXTURE}" --out "${WORK}/bad" \
	--basename "../escape"

# A damaged database: one index line pointing at a synset the data file does
# not have. Silence here would be a dictionary missing a word with nothing to
# say which, so it is an exit code.
damaged="${WORK}/damaged"
cp -a "${FIXTURE}" "${damaged}"
rm -f "${damaged}/README.md"
sed -i 's/^aloud r 1 1 \\ 1 1 00000520/aloud r 1 1 \\ 1 1 00009999/' \
	"${damaged}/index.adv"
assert_refuses "an index that points at a synset the data file has not got" \
	python3 "${TOOL}" --wordnet "${damaged}" --out "${WORK}/damaged-out"

damaged_msg="$(python3 "${TOOL}" --wordnet "${damaged}" \
	--out "${WORK}/damaged-out" 2>&1 || true)"
assert_contains "and says which word and which synset" "${damaged_msg}" \
	"00009999"

# Two different licence headers is the one thing that would make the LICENSE
# it writes a guess between them.
mixed="${WORK}/mixed"
cp -a "${FIXTURE}" "${mixed}"
rm -f "${mixed}/README.md"
sed -i '1s/.*/  1 A different licence entirely.  /' "${mixed}/data.adv"
assert_refuses "two different licence headers in one database" \
	python3 "${TOOL}" --wordnet "${mixed}" --out "${WORK}/mixed-out"

# ---------------------------------------------------------------------------
heading "the image build runs it, and says so when it cannot"

assert_file "build-p1-image.sh exists" "${BUILDER}"
if [ -f "${BUILDER}" ]; then
	builder_text="$(cat "${BUILDER}")"
	assert_contains "it converts at image build time" "${builder_text}" \
		"tools/wordnet-to-stardict.py"
	assert_contains "reading the database the fetch unpacked" "${builder_text}" \
		"/build/reader/src/wordnet"
	assert_contains "into /usr/share/dict/wordnet" "${builder_text}" \
		"usr/share/dict/wordnet"
	assert_contains "and skips loudly when there is no database" \
		"${builder_text}" "dictionary SKIPPED"
	assert_contains "naming the one action that fixes it" "${builder_text}" \
		"./mainline/reader/fetch.sh (network)"
	assert_contains "the licence is installed beside it" "${builder_text}" \
		"as its terms require"
fi

# ---------------------------------------------------------------------------
heading "round 54: the dictionaries a reader puts on the card"

# Round 6 converted one dictionary into the image. Round 54 opens every folder
# a reader drops under /mnt/onboard/dict as well, and the ones they drop are
# not ours: they were made by somebody else's converter, they carry a
# compressed body, and their headers say what the StarDict specification has
# no field for.
#
# So this section is the other half of the file's own question. The blocks
# above ask whether OUR converter implements the format; the blocks below ask
# whether the fixtures the reader is tested against really are the format,
# read by an implementation that shares no code with the reader's. A fixture
# that is wrong in the same way the reader is wrong proves nothing at all,
# which is the whole reason this is python here rather than another assertion
# in Rust.

assert_file "the card fixture's generator is checked in" "${CARD}/make.py"
if [ -f "${CARD}/make.py" ]; then
	card_head="$(head -1 "${CARD}/make.py")"
	assert_eq "its shebang is python3" "#!/usr/bin/env python3" "${card_head}"
	# Compiled WITHOUT py_compile, which writes a __pycache__ beside the file.
	# That directory would be a folder under fixtures/dict-card with no .ifo
	# in it, which is exactly the thing `dict::Shelf` says a sentence about,
	# and the round's own "said once" test counts sentences. A test that
	# changes what another test measures is not a test.
	assert_ok "it compiles under this python" \
		python3 -c 'import sys; compile(open(sys.argv[1]).read(), sys.argv[1], "exec")' \
		"${CARD}/make.py"
	card_tool="$(cat "${CARD}/make.py")"
	assert_contains "and it says why it is python and not Rust" "${card_tool}" \
		"deflate COMPRESSOR"
fi

for f in plain-two/bench-plain.ifo plain-two/bench-plain.idx plain-two/bench-plain.dict \
	zipped-two/bench-zipped.ifo zipped-two/bench-zipped.idx zipped-two/bench-zipped.dict.dz \
	broken/bench-broken.ifo broken/bench-broken.idx broken/bench-broken.dict; do
	assert_file "the card fixture has ${f}" "${CARD}/${f}"
done

# The one claim `file` alone can make: it is gzip, so every tool that reads
# gzip reads it, which is what "the same files KOReader takes" means.
if [ -f "${CARD}/zipped-two/bench-zipped.dict.dz" ] && command -v gzip >/dev/null 2>&1; then
	assert_ok "gzip itself decompresses the compressed body" \
		gzip -t "${CARD}/zipped-two/bench-zipped.dict.dz"
fi

CARD_REPORT="$(python3 - "${CARD}" <<'PY'
import os
import struct
import sys
import zlib

card = sys.argv[1]
MAGIC = "StarDict's dict ifo file"


def say(ok, why):
    print("%s %s" % ("PASS" if ok else "FAIL", why))


def read_ifo(path):
    text = open(path, "r", encoding="utf-8").read()
    lines = text.splitlines()
    keys = {}
    for line in lines[1:]:
        if "=" in line:
            k, v = line.split("=", 1)
            keys[k.strip()] = v.strip()
    return lines[0] if lines else "", keys


def read_idx(path):
    """The .idx as the specification defines it, big endian, NUL terminated."""
    raw = open(path, "rb").read()
    out = []
    at = 0
    while at < len(raw):
        end = raw.index(b"\0", at)
        word = raw[at:end]
        offset, size = struct.unpack(">II", raw[end + 1 : end + 9])
        out.append((word, offset, size))
        at = end + 9
    return out


def collate(word):
    """stardict_strcmp's own key: folded bytes, then the raw bytes."""
    return (bytes(c | 0x20 if 0x41 <= c <= 0x5A else c for c in word), word)


def dictzip_chunks(path):
    """The RA table, read independently of libra2-reader/src/dict.rs."""
    raw = open(path, "rb").read()
    if raw[0:2] != b"\x1f\x8b":
        raise ValueError("not gzip")
    if raw[2] != 8:
        raise ValueError("not deflate")
    if not raw[3] & 0x04:
        raise ValueError("no extra field, so not dictzip")
    xlen = struct.unpack("<H", raw[10:12])[0]
    extra = raw[12 : 12 + xlen]
    at = 0
    table = None
    while at + 4 <= len(extra):
        length = struct.unpack("<H", extra[at + 2 : at + 4])[0]
        if extra[at : at + 2] == b"RA":
            table = extra[at + 4 : at + 4 + length]
            break
        at += 4 + length
    if table is None:
        raise ValueError("no RA subfield")
    version, chunk_len, count = struct.unpack("<HHH", table[0:6])
    sizes = [struct.unpack("<H", table[6 + 2 * i : 8 + 2 * i])[0] for i in range(count)]
    return raw, 12 + xlen, version, chunk_len, sizes


# --- the two dictionaries that open -----------------------------------------
for folder, stem, body_name, pair in [
    ("plain-two", "bench-plain", "bench-plain.dict", None),
    ("zipped-two", "bench-zipped", "bench-zipped.dict.dz", ("German", "English")),
]:
    here = os.path.join(card, folder)
    first, keys = read_ifo(os.path.join(here, stem + ".ifo"))
    say(first == MAGIC, "%s: the .ifo's first line is the magic one" % folder)
    say(keys.get("sametypesequence") == "m",
        "%s: sametypesequence is m, which is the one this reader handles" % folder)
    say(keys.get("idxoffsetbits", "32") == "32", "%s: its offsets are 32 bit" % folder)

    idx_path = os.path.join(here, stem + ".idx")
    records = read_idx(idx_path)
    say(int(keys.get("wordcount", -1)) == len(records),
        "%s: the header's wordcount is what the index holds" % folder)
    say(int(keys.get("idxfilesize", -1)) == os.path.getsize(idx_path),
        "%s: and its idxfilesize is the index's own length" % folder)
    say(records == sorted(records, key=lambda r: collate(r[0])),
        "%s: the index is in the specification's own order" % folder)

    if body_name.endswith(".dz"):
        raw, data_at, version, chunk_len, sizes = dictzip_chunks(
            os.path.join(here, body_name))
        say(version == 1, "%s: the chunk table says version 1" % folder)
        say(chunk_len == 64,
            "%s: its chunks are 64 plain bytes, so an entry spans several" % folder)
        # Every byte of the file is accounted for: the header, the chunks, the
        # deflate stream's own final block, and gzip's 8 byte trailer. The
        # final block is the two bytes that belong to the file rather than to
        # any chunk, which is exactly what Bound::UpTo exists for.
        counted = data_at + sum(sizes) + 8
        say(0 < len(raw) - counted <= 8,
            "%s: the header, the %d chunks and the trailer account for the file "
            "bar the final block" % (folder, len(sizes)))
        # Inflate chunk by chunk, each on its own, which is the claim the RA
        # table makes and the one the reader depends on.
        body = b""
        at = data_at
        shorts = 0
        for i, size in enumerate(sizes):
            piece = zlib.decompressobj(-zlib.MAX_WBITS).decompress(raw[at : at + size])
            if len(piece) < chunk_len:
                shorts += 1
            body += piece
            at += size
        say(shorts == 1,
            "%s: exactly one chunk is short, and it is the last" % folder)
        say(len(body) % chunk_len != 0,
            "%s: the body is not a whole number of chunks, which is the case that matters"
            % folder)
        whole = zlib.decompress(raw, 16 + zlib.MAX_WBITS)
        say(body == whole,
            "%s: the chunks read one at a time are the file read whole" % folder)
    else:
        body = open(os.path.join(here, body_name), "rb").read()

    # The offsets land on the right bytes: contiguous from zero, covering the
    # body exactly, and every entry decoding as the UTF-8 sametypesequence=m
    # promises.
    at = 0
    ok = True
    for word, offset, size in records:
        ok = ok and offset == at
        at += size
        try:
            text = body[offset : offset + size].decode("utf-8")
        except UnicodeDecodeError:
            ok = False
            continue
        ok = ok and len(text) > 0 and not text.startswith("\n")
    say(ok, "%s: every offset lands on its own entry, in order, from byte zero" % folder)
    say(at == len(body), "%s: and the entries cover the body with nothing left over" % folder)

    if pair:
        say(keys.get("langfrom") == pair[0] and keys.get("langto") == pair[1],
            "%s: the header names its languages, which the format has no field for" % folder)
        words = [w for w, _, _ in records]
        say(all(w[0:1].isupper() for w in words),
            "%s: every headword is capitalised, which is why the lookup folds" % folder)
        say(b"welt" not in words and b"Welt" in words,
            "%s: the lowercase spelling is not in the index at all" % folder)

# --- and the one that does not ----------------------------------------------
here = os.path.join(card, "broken")
first, _ = read_ifo(os.path.join(here, "bench-broken.ifo"))
say(first != MAGIC, "broken: its .ifo carries no magic line, so the header cannot be trusted")
say(os.path.getsize(os.path.join(here, "bench-broken.idx")) > 0
    and os.path.getsize(os.path.join(here, "bench-broken.dict")) > 0,
    "broken: and the two files beside it are real, so the refusal is the header's")
PY
)"
report_lines "${CARD_REPORT}"

# THE GENERATOR STILL MAKES WHAT IS CHECKED IN. Run into a directory of its
# own, because it writes beside itself and this must never touch the tree.
#
# The .ifo and the .idx are compared byte for byte. The .dict.dz is compared by
# what it DECOMPRESSES TO, and that is deliberate: the compressed bytes belong
# to whichever zlib made them, and the fixture's own head says the Rust tests
# assert what reads back rather than the bytes.
if [ -f "${CARD}/make.py" ]; then
	regen="${WORK}/dict-card"
	mkdir -p "${regen}"
	cp "${CARD}/make.py" "${regen}/make.py"
	if python3 "${regen}/make.py" >"${WORK}/regen.txt" 2>&1; then
		pass "the card fixture's generator runs"
		same=1
		for f in plain-two/bench-plain.ifo plain-two/bench-plain.idx \
			plain-two/bench-plain.dict zipped-two/bench-zipped.ifo \
			zipped-two/bench-zipped.idx broken/bench-broken.ifo \
			broken/bench-broken.idx broken/bench-broken.dict; do
			if ! cmp -s "${CARD}/${f}" "${regen}/${f}"; then
				fail "${f} is not what the generator writes today"
				same=0
			fi
		done
		[ "${same}" -eq 1 ] && pass "and every uncompressed fixture file is byte for byte what it wrote"
		if command -v gzip >/dev/null 2>&1; then
			a="$(gzip -dc "${CARD}/zipped-two/bench-zipped.dict.dz" | od -An -tx1 | tr -d ' \n')"
			b="$(gzip -dc "${regen}/zipped-two/bench-zipped.dict.dz" | od -An -tx1 | tr -d ' \n')"
			assert_eq "and the compressed body decompresses to the same bytes" "${a}" "${b}"
		fi
	else
		fail "the card fixture's generator would not run: $(tail -3 "${WORK}/regen.txt")"
	fi
fi

# The round's own page, and the one thing about it a reader has to be told:
# where to put a folder.
assert_file "docs/reader/round-54-dictionaries.md exists" "${DOC54}"
if [ -f "${DOC54}" ]; then
	doc54="$(cat "${DOC54}")"
	assert_contains "it names the folder on the card" "${doc54}" "/mnt/onboard/dict"
	assert_contains "and says a folder from KOReader works as it is" "${doc54}" "KOReader"
	assert_contains "and what a full flush buys" "${doc54}" "full flush"
	assert_contains "and that the format has no language field" "${doc54}" \
		"no language field"
	assert_contains "and the defect the round found in the lookup" "${doc54}" "fold_cmp"
	assert_contains "and that nothing has been on a device" "${doc54}" \
		"NOTHING HERE HAS BEEN ON A DEVICE"
fi

# ---------------------------------------------------------------------------
heading "the round has a page, and the tree has no em-dash in it"

assert_file "docs/reader/round-6-dictionary.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	doc="$(cat "${DOC}")"
	assert_contains "it gives the pinned sha256" "${doc}" \
		"3f7d8be8ef6ecc7167d39b10d66954ec734280b5bdcd57f7d9eafe429d11c22a"
	assert_contains "and the headword count off the real database" "${doc}" \
		"147,478"
	assert_contains "and the .dict size" "${doc}" "19,031,611"
	assert_contains "and names the collation it implemented" "${doc}" \
		"stardict_strcmp"
	assert_contains "and g_ascii_strcasecmp, which is the half that matters" \
		"${doc}" "g_ascii_strcasecmp"
	assert_contains "and the licence" "${doc}" "Princeton"
fi

# The product name lives in one shipped file and this round adds none. The
# dictionary is Princeton's and says so; nothing in it is branded.
name_file="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"
if [ -f "${name_file}" ]; then
	product="$(tr -d '\r\n' <"${name_file}")"
	branded=""
	for f in "${TOOL}" "${conv_out}/wordnet.ifo" "${conv_out}/LICENSE" \
		"${FIXTURE}/data.noun" "${FIXTURE}/index.noun"; do
		[ -f "${f}" ] || continue
		if LC_ALL=C grep -c -- "${product}" "${f}" >/dev/null 2>&1; then
			branded="${branded} ${f#"${REPO}"/}"
		fi
	done
	if [ -z "${branded}" ]; then
		pass "the product name is in none of the converter, the fixture or what it writes"
	else
		fail "the product name reached${branded}"
	fi
fi

style_files=("${TOOL}" "${LOCK}" "${FETCH}" "${DOC}" "${DOC54}" "$0" "${REPO}/NOTICE")
while IFS= read -r f; do
	style_files+=("${f}")
done < <(find "${FIXTURE}" "${CARD}" -type f 2>/dev/null)
strays=0
for f in "${style_files[@]}"; do
	[ -f "${f}" ] || continue
	if LC_ALL=C grep -c $'\xe2\x80\x94' "${f}" >/dev/null 2>&1; then
		fail "an em-dash reached ${f#"${REPO}"/}"
		strays=$((strays + 1))
	fi
done
if [ "${strays}" -eq 0 ]; then
	pass "no em-dash in any of the ${#style_files[@]} files this round touched"
fi

rm -rf "${WORK}"
finish
