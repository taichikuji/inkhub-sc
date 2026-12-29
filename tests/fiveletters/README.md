# A WordNet-shaped fixture for the Five letters word list

`tools/wordnet-five-letters.py` derives the app's word list from Princeton's
WordNet database at image build time, and the database is a 16 MB download
that a test must not need. So this directory is a hand written excerpt in
WordNet's own file format, and not one line of it is WordNet's: every gloss
was written here, and every word in it is a word one of the tool's three rules
has to be right about.

`tests/89h-games.sh` runs the tool over this directory and asserts the list
that comes out is exactly:

    abbey brace china crane eerie erase vivid

and, said the other way round, what is NOT in it and why:

| word      | why it is left out                                       |
| --------- | -------------------------------------------------------- |
| `book`    | four letters                                              |
| `chapter` | seven letters                                             |
| `dog_ear` | a collocation, which WordNet writes with an underscore    |
| `x-ray`   | a hyphen                                                  |
| `hot`     | three letters                                             |
| `wales`   | a proper noun: the data file spells it `Wales`            |
| `welsh`   | a proper adjective: the data file spells it `Welsh`       |
| `aptly`   | an adverb, and the list is nouns, verbs and adjectives    |

`china` is the case the proper-noun rule exists for, and it is why the rule
reads the data files rather than the index: the index spells every lemma in
lower case, so `china` and `wales` look alike in it. The data file spells the
ware a table is laid with in lower case and the country with a capital, and
`china` is in the same synset as `China`, so a rule that dropped a lemma
whose synset held ANY capitalised form would drop the crockery with the
country.
