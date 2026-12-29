#!/usr/bin/env bash
#
# make-book.sh - build the headless test's EPUB from the chapters in book/.
#
# The chapters are checked in as plain XHTML (book/chapter-*.xhtml, Jane
# Austen, "Pride and Prejudice", 1813, public domain; book/NOTICE.txt says
# where the transcription came from). Everything else an EPUB needs is
# generated here, so what the repository carries is text rather than a binary.
#
# The zip has to be built to the EPUB rule: "mimetype" first, STORED, no extra
# field, everything after it deflated. A reader that checks the magic at offset
# 30 will refuse the file otherwise, and crengine is one of them. There is no
# "zip" in the build image, and python3's zipfile writes the entries in the
# order it is given them, which is exactly the control this needs.
#
# The book carries a generated cover, named in the OPF the EPUB 2 way, which is
# what cre_cover_image reads. --no-cover writes the same book without one, and
# that is the fixture for the CRE_ERR_NO_COVER path.
#
# --links writes a DIFFERENT and much smaller book: three generated chapters
# carrying an internal link, an external link and four note references, one for
# each of the reader's own footnote rules. Reader round 12, and make-book.py
# says what is in each of them.
#
# --big writes the SAME four chapters with each chapter's prose repeated and
# stored rather than deflated, which makes the file about 109 kilobytes. It
# exists for one number: crengine writes no document cache file for a book
# under 30,000 bytes, and the ordinary book above is 16,816. Round 38's cache
# has nothing to prove itself on without it, and no page count anything else
# measures is taken from it.
#
# --pagetypes writes round 57's book: one chapter per kind of page - a section
# break, a block quote, a verse, lists, a table, note references, a drop cap, a
# figure with a caption and the six heading levels - so that the constructs the
# round is judged on are in a book the build makes rather than in one of
# Justin's, which this repository does not carry.
#
# Usage: ./make-book.sh [--no-cover] [--links] [--plates] [--opener] [--pagetypes] [--big] OUTPUT.epub
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

usage() {
	echo "usage: $(basename "$0") [--no-cover] [--links] [--plates] [--opener] [--pagetypes] [--big] OUTPUT.epub" >&2
}

mode_args=()
while [ $# -gt 0 ]; do
	case "$1" in
	-h | --help)
		sed -n '2,39p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	--no-cover)
		mode_args+=(--no-cover)
		shift
		;;
	--links)
		mode_args+=(--links)
		shift
		;;
	--plates)
		mode_args+=(--plates)
		shift
		;;
	--opener)
		mode_args+=(--opener)
		shift
		;;
	--pagetypes)
		mode_args+=(--pagetypes)
		shift
		;;
	--big)
		mode_args+=(--big)
		shift
		;;
	-*)
		echo "error: unknown argument: $1" >&2
		usage
		exit 1
		;;
	*) break ;;
	esac
done

[ $# -eq 1 ] || {
	usage
	exit 1
}
out="$1"

# The links book generates its own chapters, so the checked-in ones are only
# required for the book that is made out of them.
case " ${mode_args[*]-} " in
*" --links "* | *" --plates "* | *" --opener "* | *" --pagetypes "*) ;;
*)
	chapters=(1 2 3 4)
	for n in "${chapters[@]}"; do
		[ -f "${here}/book/chapter-${n}.xhtml" ] || {
			echo "error: missing ${here}/book/chapter-${n}.xhtml" >&2
			exit 1
		}
	done
	;;
esac

python3 "${here}/make-book.py" "${mode_args[@]+"${mode_args[@]}"}" "${here}/book" "${out}"
