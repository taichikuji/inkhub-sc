# The WordNet fixture

Eight files in WordNet's own database format, small enough to read, written
by hand for `tests/89d-dictionary.sh`. `tools/wordnet-to-stardict.py` turns
them into a StarDict dictionary the same way it turns the real 16 MB release
into the one the image carries, and the test reads the result back the way
the StarDict specification says to.

**None of the glosses is WordNet's.** Every definition and every example
here was written for this test. The words are the ones a book is made of, so
that a failure reads like something rather than like a hash, and the licence
header at the top of each file is this fixture's own text in WordNet's
numbered-line shape, not Princeton's licence. The real licence rides with the
real database and is quoted in `NOTICE`.

## What is in it

36 headwords across 38 synsets, chosen to be every shape the converter has
to get right rather than to be a dictionary:

| Shape | Where |
| --- | --- |
| one word, all four parts of speech | `light` (noun, verb, adjective, adverb) |
| one word, two parts of speech | `dog ear`, `allure` |
| two senses of one word, in sense order | `page` (a side of a leaf, then a boy) |
| a multi-word lemma, underscores and all | `reading_lamp`, `dog_ear`, `dog's_ear` |
| a lemma that starts with an apostrophe | `'twixt` |
| a lemma that starts with a digit | `8vo` |
| a hyphen in a lemma | `dog-eared` |
| a definition with a semicolon in it | `book`, `light` the adjective |
| an example with a semicolon inside its quotes | `read` |
| a sense with no example at all | `spine`, `quietly` |
| an adjective satellite, `s` and not `a` | `dog-eared`, `foxed` |
| several words in one synset | `dog ear` and `dog's ear`, `8vo` and `octavo` |

The three that sort first, `'twixt`, `8vo`, `allure`, and the three that
crowd together, `dog ear`, `dog's ear`, `dog-eared`, are there for the sort
order: space, apostrophe and hyphen are 0x20, 0x27 and 0x2d, so those three
must come out in that order and no other.

## The rule an editor has to keep

The first field of a data line is the synset's **byte offset in that file**,
which is what WordNet's format says it is, and the index files point at
synsets by it. `tests/89d-dictionary.sh` checks every one. So a line added,
removed or made longer moves the offsets of everything under it, and the test
will say so by name rather than letting a wrong fixture quietly pass. Offsets
are eight digits wide, so correcting one never changes a line's length and
the arithmetic settles in one pass.
