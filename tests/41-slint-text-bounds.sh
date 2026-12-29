#!/usr/bin/env bash
#
# Round 16b: no Text in the launcher's UI may be able to leave its box.
#
# Build 283, photographed on the dev unit: the Wi Fi card's "No networks found.
# Move closer to your router and try again." was set on one line and cut off by
# the panel at the card's right edge. The line was a CardLine, and CardLine
# carried no width and no wrap. Nothing in the source looked wrong, because a
# Text with neither is exactly what every other Text in that file looked like.
#
# So the rule is checked here rather than remembered. Every Text in ui/*.slint,
# and every element inheriting one, must carry either a `wrap:` or an
# `overflow:` - in its own body, or in the component it inherits from. The three
# kinds and what each gets are written at the head of ui/theme.slint:
#
#   a LABEL bounded by design      a width and overflow: elide
#   a RUNNING LINE                 a width and wrap: word-wrap, with the
#                                  container's height following the text
#   a VALUE that stays on one line a width and overflow: elide
#
# WHAT THIS DOES NOT CHECK, and why. It does not insist on a `width:` beside
# the wrap or the overflow, because a Text inside a VerticalLayout or a
# HorizontalLayout is bounded by the layout and has no width of its own to
# declare - and a lint reading text cannot tell one of those from a Text
# floating on a page. Where the width is the layout's, the .slint says so
# beside it.
#
# The pixel half of the proof is in the crate, not here: preview.rs walks every
# rendered frame with a card down and fails if anything at all is drawn in the
# two columns outside the card's right edge (`card_edge_clean`). This file is
# the cheap half, and it is the half that runs on a machine with no cargo.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

UI="${REPO}/mainline/src/libra2-launcher2/libra2-ui/ui"

heading "the UI sources are where this expects them"

assert_file "ui/app.slint is there" "${UI}/app.slint"
assert_file "ui/chrome.slint is there" "${UI}/chrome.slint"
assert_file "ui/screens.slint is there" "${UI}/screens.slint"
assert_file "ui/keyboard.slint is there" "${UI}/keyboard.slint"
assert_file "ui/theme.slint is there" "${UI}/theme.slint"

if ! command -v python3 >/dev/null 2>&1; then
	skip "no python3 here, so the walk below cannot run"
	finish
	exit $?
fi

heading "every Text is bounded, or is on the allow-list with a reason"

# The walker. It brace-matches each Text element rather than reading lines,
# because half of this UI writes three properties on one line and the other
# half writes one; and it resolves `component Foo inherits Text` so a call site
# that gets its wrap from CardLine is not asked to repeat it.
#
# THE ALLOW-LIST IS IN HERE, one entry per line, each carrying its reason. Every
# entry names a file and the text of the element's own `text:` binding, so an
# exemption follows the element when the file is edited around it rather than
# being pinned to a line number that rots. An entry that matches nothing is a
# failure too: a stale exemption is how a rule quietly stops applying.
# Written out and then run, rather than fed to python on a heredoc inside a
# command substitution: bash 3.2, which is what a Mac runs, mis-parses that
# shape and dies looking for the closing bracket.
walker="$(mktemp)"
cat >"${walker}" <<'PY'
import os
import re
import sys

ui = sys.argv[1]
files = sorted(f for f in os.listdir(ui) if f.endswith(".slint"))

# (file, the element's own text: binding, why it is exempt)
ALLOW = [
    ("app.slint", '"·"',
     "glyph coverage: visible:false, drawn nowhere, and there so the compiler "
     "embeds the character"),
    ("app.slint", '"•"',
     "glyph coverage: the same, for the bullet the serial is masked with"),
    ("stats.slint", "STATS-COVERAGE", "hidden runtime title and punctuation coverage"),
    ("listen.slint", "LISTEN-COVERAGE", "hidden runtime metadata coverage"),
    ("listen.slint", '"Listen"', "hidden coverage at the player's existing sizes"),
    ("listen.slint", '"Listen −"', "hidden player title and minus coverage"),
    ("localsend.slint", "LOCALSEND-COVERAGE", "hidden filename and peer-name coverage"),
    ("localsend.slint", '"LocalSend"', "hidden coverage at the app's existing sizes"),
    ("reader.slint", "root.wiki-probe", "invisible natural-width probe for Wikipedia wrapping"),
    ("app.slint", "KEYBOARD-SANS",
     "glyph coverage: every character the on-screen board can type, at the "
     "size a key is drawn, visible:false"),
    ("app.slint", "KEYBOARD-SERIF",
     "glyph coverage: the same set at the size the rename field is drawn"),
    ("chrome.slint", 'root.label + ":"',
     "DropChip's measure: visible:false, drawn nowhere, and there only to "
     "report the label's natural width to a sibling laid out before it"),
    ("chrome.slint", '"Ag"',
     "Para's measure: visible:false, one line of the face, subtracted from the "
     "42px pitch to get the layout's spacing"),
    ("calculator.slint", '"\u00d7\u00f7"',
     "glyph coverage: visible:false, drawn nowhere, and there so the compiler "
     "embeds the two marks the running expression is drawn with"),
    ("calculator.slint", '"\u00b1\u00d7\u00f7"',
     "glyph coverage: the same three at the size a key is drawn"),
    ("chess.slint", '"\u2654\u2655\u2656\u2657\u2658\u2659\u265a\u265b\u265c\u265d\u265e\u265f"',
     "glyph coverage: visible:false, drawn nowhere, and there so the compiler "
     "embeds the twelve characters of the Unicode chess block, declared twice "
     "because the baked set is per size as well as per face"),
    # ROUND 41c. The Notes app is the one screen on this device that draws
    # words a READER typed rather than words the image chose, so the same
    # declaration is made at every face and size those words reach the glass
    # at: the sans a key is drawn with, the serif the editor and the rename
    # field are drawn with, the list row's title and the line under it, and
    # the display serif of the editor's own top bar.
    ("notes.slint", "NOTES-SANS",
     "glyph coverage: every character the on-screen board can type, at the "
     "size a key is drawn, visible:false"),
    ("notes.slint", "NOTES-BODY",
     "glyph coverage: the same set at the size the editor and the rename "
     "field are drawn"),
    ("notes.slint", "NOTES-TITLE",
     "glyph coverage: the same set at the size a note's title is drawn in "
     "the list"),
    ("notes.slint", "NOTES-LINE",
     "glyph coverage: the same set at the size the line under a title is "
     "drawn"),
    ("notes.slint", "NOTES-HEAD",
     "glyph coverage: the same set in the display serif of the editor's own "
     "top bar"),
    # ROUND 41c-2. The Read view sets a reader's own words in three more faces
    # and sizes: the slope and the weight of the body serif, which is emphasis
    # inside a paragraph and a third level heading, and the display serif at
    # the second heading size.
    ("notes.slint", "NOTES-ITALIC",
     "glyph coverage: the same set in the slope of the body serif, which is "
     "what the Read view sets emphasis in"),
    ("notes.slint", "NOTES-BOLD",
     "glyph coverage: the same set in the weight of the body serif, which is "
     "a bold word and a third level heading"),
    ("notes.slint", "NOTES-SUB",
     "glyph coverage: the same set in the display serif at the Read view's "
     "second heading size"),
    # Typography declarations are invisible. Slint collects their characters
    # once per compilation root, then embeds them at every face and size.
    ("app.slint", '"\u2018\u2019\u201c\u201d\u2014\u2026"',
     "glyph coverage: visible:false, drawn nowhere, and there so the compiler "
     "embeds the quote pairs, em dash and ellipsis"),
    ("chrome.slint", "root.title",
     "ListHead's measure: visible:false, drawn nowhere, and there only to "
     "report the title's natural width so the head can tell whether the crumb "
     "fits beside it"),
    ("chrome.slint", "Theme.head-dot + root.crumb",
     "ListHead's other measure: the same, for the crumb"),
    ("keyboard.slint", "root.mask",
     "the password field's bullets: bounded by `inner`, which clips, and "
     "deliberately wider than it so the END of a long password stays in view"),
]

# The two long keyboard declarations, matched by their first characters rather
# than by 108 characters of accented Latin typed a second time in here.
# Each entry is the first characters of the declaration and the needles that
# have to be in the element's body. ROUND 41c-2 made the needles a LIST rather
# than one size: the Read view declares the same set at three more faces, two
# of them at `Theme.size-body`, so a face and a size together are what tell one
# declaration from another. An entry matched by the same element as an earlier
# one would be reported STALE, which is how this stays honest.
LONG = {"STATS-COVERAGE": ('"·–', ["visible: false"]),
        "LISTEN-COVERAGE": ('"¡¢', ["visible: false"]),
        "LOCALSEND-COVERAGE": ('"¡£', ["visible: false"]),
        "KEYBOARD-SANS": ('"£€', ["48px"]),
        "KEYBOARD-SERIF": ('"£€', ["Theme.size-body"]),
        "NOTES-SANS": ('"£€', ["48px"]),
        "NOTES-BODY": ('"£€', ["Theme.face-serif;", "Theme.size-body"]),
        "NOTES-ITALIC": ('"£€', ["Theme.face-serif-italic;", "Theme.size-body"]),
        "NOTES-BOLD": ('"£€', ["Theme.face-serif-bold;", "Theme.size-body"]),
        "NOTES-TITLE": ('"£€', ["Theme.lib-title-size"]),
        "NOTES-LINE": ('"£€', ["Theme.lib-author-size"]),
        "NOTES-SUB": ('"£€', ["Theme.size-sub"]),
        "NOTES-HEAD": ('"£€', ["Theme.size-head"])}

src = {f: open(os.path.join(ui, f), encoding="utf-8").read() for f in files}

# component Foo inherits Bar, across every file.
inherits = {}
for f in files:
    for m in re.finditer(
            r"component\s+([A-Za-z0-9_-]+)\s+inherits\s+([A-Za-z0-9_-]+)\s*\{", src[f]):
        inherits[m.group(1)] = (m.group(2), f, m.start())

def base(name):
    seen = set()
    while name in inherits and name not in seen:
        seen.add(name)
        name = inherits[name][0]
    return name

def body_of(text, at):
    """The braced body of the element whose opening brace is at or after `at`."""
    i = text.index("{", at)
    depth = 0
    j = i
    while j < len(text):
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                return text[i + 1:j]
        j += 1
    return text[i + 1:]

# Which component names ARE a Text, and whether each is bounded in its own body.
text_kinds = {n for n in inherits if base(n) == "Text"}
kind_bounded = {}
for n in text_kinds:
    _, f, at = inherits[n]
    b = body_of(src[f], at)
    kind_bounded[n] = ("wrap:" in b) or ("overflow:" in b)

opener = re.compile(r"(?<![A-Za-z0-9_-])([A-Za-z][A-Za-z0-9_-]*)\s*\{")
text_binding = re.compile(r"(?m)(?:^|;)\s*text:\s*(.+?);", re.S)

total = 0
per_file = {}
unbounded = []
used = set()

for f in files:
    text = src[f]
    n_here = 0
    for m in opener.finditer(text):
        name = m.group(1)
        if name != "Text" and name not in text_kinds:
            continue
        # `component Foo inherits Text {` is a declaration, not an element.
        if re.search(r"inherits\s+$", text[max(0, m.start() - 60):m.start()]):
            continue
        body = body_of(text, m.start())
        line = text[:m.start()].count("\n") + 1
        total += 1
        n_here += 1
        if ("wrap:" in body) or ("overflow:" in body):
            continue
        if name in text_kinds and kind_bounded.get(name):
            continue

        bind = text_binding.search(body)
        bound_text = " ".join(bind.group(1).split()) if bind else ""
        hit = None
        for i, (af, atext, _why) in enumerate(ALLOW):
            if af != f:
                continue
            if atext in LONG:
                head, needles = LONG[atext]
                if bound_text.startswith(head) and all(n in body for n in needles):
                    hit = i
                    break
            elif bound_text == atext:
                hit = i
                break
        if hit is None:
            unbounded.append((f, line, name, bound_text[:60]))
        else:
            used.add(hit)
    per_file[f] = n_here

print("TOTAL", total)
for f in files:
    print("FILE", f, per_file[f])
print("ALLOWED", len(used), len(ALLOW))
for i, (af, atext, why) in enumerate(ALLOW):
    print("ALLOW", "used" if i in used else "STALE", af, atext.replace("\n", " "), "-", why)
for f, line, name, t in unbounded:
    print("UNBOUND", f, line, name, t)
PY
report="$(python3 "${walker}" "${UI}")"
rm -f "${walker}"

total="$(printf '%s\n' "${report}" | sed -n 's/^TOTAL //p')"
if [ -z "${total}" ]; then
	fail "the walker produced nothing"
	printf '%s\n' "${report}" | sed 's/^/          /'
	finish
	exit $?
fi

# A count, so a walker that silently stopped finding elements is a failure
# rather than a green run over nothing. 146 at round 16b; the floor is what
# matters, not the exact number.
if [ "${total}" -ge 140 ]; then
	pass "the walk found ${total} Text elements across ui/*.slint"
else
	fail "the walk found only ${total} Text elements, which cannot be right"
fi

printf '%s\n' "${report}" | sed -n 's/^FILE /          /p'

unbound="$(printf '%s\n' "${report}" | grep -c '^UNBOUND ' || true)"
if [ "${unbound}" -eq 0 ]; then
	pass "every Text carries a wrap or an overflow, its own or its component's"
else
	fail "${unbound} Text element(s) can grow out of their box"
	printf '%s\n' "${report}" | sed -n 's/^UNBOUND /          /p'
fi

heading "the allow-list is exactly the elements that need it"

stale="$(printf '%s\n' "${report}" | grep -c '^ALLOW STALE ' || true)"
if [ "${stale}" -eq 0 ]; then
	pass "every allow-list entry still matches an element"
else
	fail "${stale} allow-list entry(ies) match nothing any more"
	printf '%s\n' "${report}" | sed -n 's/^ALLOW STALE /          stale: /p'
fi

printf '%s\n' "${report}" | sed -n 's/^ALLOW used /          /p'

heading "each title root declares the typographic characters supplied at runtime"

# The launcher and reader compile separate roots. A launcher literal cannot
# supply the reader's TOC, which lost the apostrophe in "Editor’s". Slint 1.17
# embeds the root's character set at every imported face and collected size;
# demanding eleven face-and-size declarations tested a mistaken assumption.
# Check the actual invisible declarations, not comments that mention a mark.
marks="$(mktemp)"
cat >"${marks}" <<'PYMARKS'
import re
import sys
from pathlib import Path

ui = Path(sys.argv[1])
want = set("\u2018\u2019\u201c\u201d\u2014\u2026")
failed = False
for name in ("app.slint", "reader.slint"):
    text = (ui / name).read_text(encoding="utf-8")
    text = re.sub(r"//[^\n]*|/\*.*?\*/", "", text, flags=re.S)
    coverage = re.search(r'property\s*<string>\s+coverage\s*:\s*"([^"\n]*)"\s*;', text)
    declared = set()
    for body in re.findall(r"\bText\s*\{([^{}]*)\}", text):
        if not re.search(r"\bvisible\s*:\s*false\s*;", body):
            continue
        literal = re.search(r'\btext\s*:\s*"([^"\n]*)"\s*;', body)
        if literal:
            declared.update(literal.group(1))
        elif coverage and re.search(r"\btext\s*:\s*root\.coverage\s*;", body):
            declared.update(coverage.group(1))
    missing = want - declared
    if missing:
        print(name + " missing: " + ", ".join(f"U+{ord(c):04X}" for c in sorted(missing)))
        failed = True
    else:
        print(name + ": quotes, em dash and ellipsis declared")
sys.exit(1 if failed else 0)
PYMARKS
if python3 "${marks}" "${UI}"; then
	pass "launcher titles and reader titles/TOC have their own typography coverage"
else
	fail "a separately compiled title root is missing typography coverage"
fi
rm -f "${marks}"

heading "the doctrine the .slint is written against is written down"

theme="$(cat "${UI}/theme.slint")"
assert_contains "theme.slint states the three kinds" "${theme}" \
	"text that cannot leave its box"
assert_contains "and names this test as the guard" "${theme}" \
	"tests/41-slint-text-bounds.sh"
assert_contains "and carries the label floor every row cap is derived from" \
	"${theme}" "row-label-min"

heading "the pixel half of the proof is still in the harness"

preview="$(cat "${REPO}/mainline/src/libra2-launcher2/libra2-preview/src/main.rs")"
assert_contains "preview.rs checks the columns outside a card's right edge" \
	"${preview}" "fn card_edge_clean"
assert_contains "and runs it on every shot with a card down" "${preview}" \
	"if !ui.get_open_card().is_empty()"

finish
