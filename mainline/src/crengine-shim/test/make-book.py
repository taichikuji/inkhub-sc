#!/usr/bin/env python3
"""Assemble the headless test's EPUB. Called by make-book.sh, which says why.

Three things here are not decoration:

  * "mimetype" is the first entry and is STORED, not deflated. That is the
    EPUB container rule and crengine checks it.
  * the NCX nests: one navPoint for the volume, four chapter navPoints inside
    it. The shim's table of contents is a flat list with a depth on each entry,
    and a flat book would never exercise the depth.
  * the book carries a DESCRIPTION with markup in it and an NCX <pageList>,
    both added by reader round 8. The description is what the details sheet's
    Synopsis tab draws and it is markup because that is what publishers put in
    dc:description; the page list is the printed edition's own page boundaries,
    which is what stock's "Show Adobe EPUB page numbers" counts. Neither
    changes a rendered pixel, and both give the two new shim calls something
    real to answer.
  * --big writes the SAME book with each chapter's prose repeated, stored
    rather than deflated, and it exists for one number: crengine refuses to
    write a document cache file for a book under 30,000 bytes, and the
    ordinary book above is 16,816. It is a fixture for the cache and for
    nothing else, so it changes no page count anything else measures.
  * the book carries a cover image, generated here rather than checked in as a
    binary, and named in the OPF the EPUB 2 way: a <meta name="cover"> in the
    metadata pointing at a manifest item's id. That is the route
    epubfmt.cpp reads, and it is what fills DOC_PROP_COVER_FILE, which is
    where cre_cover_image finds it. With --no-cover neither the meta nor the
    item is written, and the same book proves the CRE_ERR_NO_COVER path.

The PNG is written by hand, with zlib and struct out of the standard library
and no Pillow, the same rule the rest of the fixtures keep: what the
repository carries is text, and every byte of the book is generated at build
time.
"""

import os
import struct
import sys
import zipfile
import zlib

CONTAINER = """<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"""

TITLE = "Pride and Prejudice"
AUTHOR = "Jane Austen"
LANGUAGE = "en-GB"
BOOK_ID = "libra2-crengine-shim-test-book"

# The blurb, WITH MARKUP IN IT, because that is what a real dc:description
# carries and because the reader strips it (src/reader/details.rs). Two
# paragraphs and one inline italic is enough to exercise a block tag, an
# inline tag and an entity in one field.
DESCRIPTION = (
    "<p><i>&quot;It is a truth universally acknowledged...&quot;</i></p>"
    "<p>Four chapters of it, and a cover, generated at build time.</p>"
)

# The printed edition's own page boundaries, as an NCX <pageList>. The labels
# are deliberately not all numbers: a front matter page is `iii` in a real
# book, and the shim hands a LABEL back rather than a number for exactly that
# reason. Each one points at a chapter heading's own id, which is an anchor the
# chapters already carry.
PAGE_LIST = [("i", 1), ("ii", 2), ("1", 3), ("2", 4)]

CHAPTERS = [
    (1, "Chapter I"),
    (2, "Chapter II"),
    (3, "Chapter III"),
    (4, "Chapter IV"),
]

# How many times --big repeats each chapter's prose. Four copies of 26,806
# bytes of Austen is 107 kilobytes of text, and STORED that is a book of about
# 113 kilobytes: comfortably over crengine's 30,000 byte cache floor with no
# arithmetic to keep in step. Stored rather than deflated because four copies
# of the same paragraphs deflate to very nearly one copy, so a compressed
# repeat would not make the file bigger at all.
BIG_REPEAT = 4

COVER_NAME = "cover.png"
COVER_ID = "cover-image"
# 2 by 3, which is the shape of nearly every real cover, and small enough that
# the reader's 1008 by 1520 plate is an enlargement in one axis and a
# letterbox in the other. Both halves of cre_cover_image's scaling rule are
# therefore exercised by the one file.
COVER_W = 600
COVER_H = 900


def cover_pixels():
    """The cover, as one bytearray per row, 8 bit greyscale, 0 black 255 white.

    Deliberately asymmetric and deliberately multi-toned: a mirrored or
    transposed draw would look wrong to a person, and the gradient band gives
    the headless test's grey-level count something real to report. Nothing
    here is random, so two builds produce the same bytes.
    """
    rows = [bytearray(b"\xff" * COVER_W) for _ in range(COVER_H)]

    def fill(x0, y0, x1, y1, value):
        for y in range(max(0, y0), min(COVER_H, y1)):
            row = rows[y]
            for x in range(max(0, x0), min(COVER_W, x1)):
                row[x] = value

    # A frame, 8 px wide, inset 24 px.
    fill(24, 24, COVER_W - 24, 32, 0x00)
    fill(24, COVER_H - 32, COVER_W - 24, COVER_H - 24, 0x00)
    fill(24, 24, 32, COVER_H - 24, 0x00)
    fill(COVER_W - 32, 24, COVER_W - 24, COVER_H - 24, 0x00)

    # A near black plate, centred left to right.
    fill(80, 120, 520, 300, 0x28)
    # A mid grey block, left aligned, so the picture has a handedness.
    fill(80, 340, 300, 420, 0x96)
    # A horizontal ramp: 0x20 at the left edge to 0xE8 at the right.
    for y in range(520, 640):
        row = rows[y]
        for x in range(40, COVER_W - 40):
            row[x] = 0x20 + (x * 0xC8) // COVER_W
    # And a solid bar near the foot.
    fill(80, 700, 520, 760, 0x00)
    return rows


def cover_png():
    """An 8 bit greyscale PNG of the above, through the one writer below.

    Round 43 gave that writer a second caller and a width and a height rather
    than the two constants it used to read, which is the only change here: one
    PNG encoder in this file, not two.
    """
    return grey_png(COVER_W, COVER_H, cover_pixels())


def content_opf(with_cover):
    items = "\n".join(
        '    <item id="ch%d" href="chapter-%d.xhtml" media-type="application/xhtml+xml"/>'
        % (n, n)
        for n, _ in CHAPTERS
    )
    refs = "\n".join('    <itemref idref="ch%d"/>' % n for n, _ in CHAPTERS)
    cover_meta = ""
    cover_item = ""
    if with_cover:
        cover_meta = '\n    <meta name="cover" content="%s"/>' % COVER_ID
        cover_item = (
            '\n    <item id="%s" href="%s" media-type="image/png"/>'
            % (COVER_ID, COVER_NAME)
        )
    return """<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>%s</dc:title>
    <dc:creator>%s</dc:creator>
    <dc:language>%s</dc:language>
    <dc:identifier id="bookid">%s</dc:identifier>
    <dc:description>%s</dc:description>%s
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>%s
%s
  </manifest>
  <spine toc="ncx">
%s
  </spine>
</package>
""" % (
        TITLE,
        AUTHOR,
        LANGUAGE,
        BOOK_ID if with_cover else BOOK_ID + "-no-cover",
        DESCRIPTION.replace("<", "&lt;").replace(">", "&gt;"),
        cover_meta,
        cover_item,
        items,
        refs,
    )


def toc_ncx():
    inner = []
    order = 2
    for n, title in CHAPTERS:
        inner.append(
            """      <navPoint id="navch%d" playOrder="%d">
        <navLabel><text>%s</text></navLabel>
        <content src="chapter-%d.xhtml"/>
      </navPoint>"""
            % (n, order, title, n)
        )
        order += 1
    pages = []
    for index, (label, chapter) in enumerate(PAGE_LIST):
        pages.append(
            """    <pageTarget id="pt%d" playOrder="%d" type="normal" value="%d">
      <navLabel><text>%s</text></navLabel>
      <content src="chapter-%d.xhtml#ch%d"/>
    </pageTarget>"""
            % (index + 1, order + index, index + 1, label, chapter, chapter)
        )
    return """<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="%s"/>
    <meta name="dtb:depth" content="2"/>
  </head>
  <docTitle><text>%s</text></docTitle>
  <navMap>
    <navPoint id="navvol1" playOrder="1">
      <navLabel><text>Volume the First</text></navLabel>
      <content src="chapter-1.xhtml"/>
%s
    </navPoint>
  </navMap>
  <pageList>
%s
  </pageList>
</ncx>
""" % (BOOK_ID, TITLE, "\n".join(inner), "\n".join(pages))


# ---------------------------------------------------------------------------
# the links book (reader round 12)
#
# A second, small, hand-written book, whose whole job is to carry one of every
# kind of link a tap has to tell apart. It is generated here rather than
# checked in for make-book.py's own reason - the repository carries text and
# the build makes the bytes - and its chapters are ours rather than Austen's,
# because every sentence in them exists to be a fixture.
#
# THE FOUR NOTES ARE DELIBERATELY DIFFERENT FROM EACH OTHER, so that each of
# the reader's three footnote rules is proved by a note that satisfies only
# that one:
#
#   fn1  epub:type="noteref" on the link, <sup> inside it, and an
#        <aside epub:type="footnote"> target: all three rules at once, which
#        is what a modern EPUB 3 actually writes
#   fn2  a superscript link with NO epub:type and a plain <p> target: rule 3
#        alone, the superscript
#   fn3  a plain link, no superscript, whose target sits inside
#        <div class="footnotes">: rule 2 alone, the block above the target
#   fn4  epub:type="noteref" and no superscript, pointing at a plain <p>:
#        rule 1 alone, the attribute
#
# Each note opens with a word that appears nowhere else in the book, so a test
# can say which note it is holding without matching a whole sentence.

LINKS_TITLE = "Four Notes and Two Links"
LINKS_AUTHOR = "libra2-linux"
LINKS_ID = "libra2-crengine-shim-links-book"

LINKS_CHAPTER_1_HEAD = """<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"
      xml:lang="en-GB" lang="en-GB">
  <head>
    <title>The Links</title>
  </head>
  <body>
    <h2 id="ch1">The Links</h2>
    <p>A link inside this book goes to <a href="chapter-3.xhtml#target">the third
      chapter</a>, which is far enough away to be on another page.</p>
    <p>A link out of it goes to <a href="https://example.org/manual">the manual</a>,
      which this device has no browser to open.</p>
    <p>A modern note reference<a epub:type="noteref" href="#fn1"><sup>1</sup></a>
      carries the attribute, the superscript and a marked up target.</p>
    <p>An older one is only a superscript<a href="#fn2"><sup>2</sup></a> and nothing
      else at all.</p>
    <p>A third is a plain link to <a href="#fn3">a note in a block of them</a>, with
      no superscript and no attribute.</p>
    <p>And a fourth carries the attribute alone<a epub:type="noteref" href="#fn4">[4]</a>,
      with no superscript anywhere near it.</p>
"""

# The four notes, which sit at the END of the chapter with a page of prose
# between them and the links that name them.
#
# THE DISTANCE IS THE POINT. crengine-ng's own epub.css marks a note block
# `-cr-hint: footnote-inpage`, and with DOC_FLAG_ENABLE_FOOTNOTES set - which
# is its default - the engine draws such a block at the foot of every page
# that links to it. A fixture whose notes were on page one anyway could not
# tell that apart from the ordinary flow, and the headless test asks exactly
# that question.
LINKS_CHAPTER_1_NOTES = """    <aside epub:type="footnote" id="fn1">
      <p>Zanzibar. The first note, in an aside the way EPUB 3 asks for one.</p>
    </aside>
    <p id="fn2">Kilimanjaro. The second note, which is a paragraph and says so in no
      other way.</p>
    <div class="footnotes">
      <p id="fn3">Serengeti. The third note, in a block whose class is the only thing
        that says what it is.</p>
    </div>
    <p id="fn4">Ngorongoro. The fourth note, which only the link above it calls a
      note.</p>
  </body>
</html>
"""


def links_chapter_1():
    """The chapter with every link in it, and its notes a page away from them."""
    filler = "\n".join(
        "    <p>Line %d of the prose between the references and the notes they name, "
        "which is here to put a page between the two.</p>" % n
        for n in range(1, 16)
    )
    return LINKS_CHAPTER_1_HEAD + filler + "\n" + LINKS_CHAPTER_1_NOTES


LINKS_CHAPTER_3 = """<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"
      xml:lang="en-GB" lang="en-GB">
  <head>
    <title>The Target</title>
  </head>
  <body>
    <h2 id="target">The Target</h2>
    <p>Timbuktu. This heading is what the first link on the first page names, and
      landing on it is how a test knows the jump happened.</p>
  </body>
</html>
"""


def links_chapter_2():
    """The filler between the links and their target, so the jump crosses pages.

    Twenty paragraphs of one repeated sentence: what matters about this chapter
    is its length, and prose here would only invite somebody to read it.
    """
    body = "\n".join(
        "    <p>Page %d of the road between the link and the place it names.</p>" % n
        for n in range(1, 21)
    )
    return """<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en-GB" lang="en-GB">
  <head>
    <title>The Road</title>
  </head>
  <body>
    <h2 id="ch2">The Road</h2>
%s
  </body>
</html>
""" % body


LINKS_CHAPTERS = [
    (1, "The Links", None),
    (2, "The Road", None),
    (3, "The Target", LINKS_CHAPTER_3),
]


def links_chapter_text(n):
    if n == 1:
        return links_chapter_1()
    if n == 2:
        return links_chapter_2()
    for number, _, text in LINKS_CHAPTERS:
        if number == n and text is not None:
            return text
    raise KeyError(n)


def links_opf():
    items = "\n".join(
        '    <item id="ch%d" href="chapter-%d.xhtml" media-type="application/xhtml+xml"/>'
        % (n, n)
        for n, _, _ in LINKS_CHAPTERS
    )
    refs = "\n".join('    <itemref idref="ch%d"/>' % n for n, _, _ in LINKS_CHAPTERS)
    return """<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>%s</dc:title>
    <dc:creator>%s</dc:creator>
    <dc:language>en-GB</dc:language>
    <dc:identifier id="bookid">%s</dc:identifier>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
%s
  </manifest>
  <spine toc="ncx">
%s
  </spine>
</package>
""" % (LINKS_TITLE, LINKS_AUTHOR, LINKS_ID, items, refs)


def links_ncx():
    points = "\n".join(
        """    <navPoint id="navch%d" playOrder="%d">
      <navLabel><text>%s</text></navLabel>
      <content src="chapter-%d.xhtml"/>
    </navPoint>"""
        % (n, i + 1, title, n)
        for i, (n, title, _) in enumerate(LINKS_CHAPTERS)
    )
    return """<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="%s"/>
    <meta name="dtb:depth" content="1"/>
  </head>
  <docTitle><text>%s</text></docTitle>
  <navMap>
%s
  </navMap>
</ncx>
""" % (LINKS_ID, LINKS_TITLE, points)


def write_links_book(out):
    """The links book, whole, into one EPUB with mimetype first and stored."""
    with zipfile.ZipFile(out, "w") as z:
        z.writestr(
            zipfile.ZipInfo("mimetype"),
            "application/epub+zip",
            compress_type=zipfile.ZIP_STORED,
        )
        z.writestr("META-INF/container.xml", CONTAINER, zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/content.opf", links_opf(), zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/toc.ncx", links_ncx(), zipfile.ZIP_DEFLATED)
        for n, _, _ in LINKS_CHAPTERS:
            z.writestr(
                "OEBPS/chapter-%d.xhtml" % n, links_chapter_text(n), zipfile.ZIP_DEFLATED
            )
    return os.path.getsize(out)


# --- round 43's fixture: pages that are one image, and pages that are not ----
#
# `cre_page_sole_image` answers about the page the view is on: is what is on it
# one picture and no words. A page like that is drawn by the reader into a box
# of its own, from the left text margin to the right and from row 221 to row
# 1465, which is where stock draws one (fb-120134). Every other page is the
# engine's own render, unchanged.
#
# FOUR CHAPTERS, one per answer, and a separate book for the links book's own
# reason: every page count in the headless test is measured against the Austen
# book above and a chapter added to it would move all of them.
#
# THE PLATE IS 0.665 WIDE FOR ITS HEIGHT, which is the aspect of the cover in
# stock's own capture: 828 by 1245. Two of the four chapters use it, so the
# drawn size can be asserted against stock's box.
PLATES_TITLE = "Four Plates"
PLATES_AUTHOR = "Nobody At All"
PLATES_ID = "libra2-crengine-shim-plates-book"
PLATE_NAME = "plate.png"
# 0.665, at a size the engine has to enlarge into the reader's own box in one
# axis and letterbox in the other, exactly as the cover fixture does.
PLATE_W = 532
PLATE_H = 800

# A SECOND, SMALL PICTURE, for the two chapters that must NOT qualify. The big
# plate is nearly a whole page tall, so a caption under it or a second copy of
# it beside it would paginate onto a page of its own and the page under test
# would be one image after all - which is the right answer to the wrong
# question. Two of these and a caption fit on one page with room to spare.
SMALL_NAME = "small.png"
SMALL_W = 240
SMALL_H = 160

PLATES_CHAPTERS = [
    (1, "One Plate"),
    (2, "A Plate Between Two Blank Lines"),
    (3, "A Plate And Its Caption"),
    (4, "Two Plates"),
    (5, "Words Only"),
]


def plate_pixels():
    """The plate, one bytearray per row, 8 bit greyscale, 0 black 255 white.

    Asymmetric on both axes, so a transposed or mirrored draw is visible, and
    with a black edge on all four sides, so the headless test can find the
    picture's own extents inside a white field without guessing a threshold.
    """
    rows = [bytearray(b"\xff" * PLATE_W) for _ in range(PLATE_H)]

    def fill(x0, y0, x1, y1, value):
        for y in range(max(0, y0), min(PLATE_H, y1)):
            row = rows[y]
            for x in range(max(0, x0), min(PLATE_W, x1)):
                row[x] = value

    # The edge, one pixel on every side: the extents the test measures.
    fill(0, 0, PLATE_W, 1, 0x00)
    fill(0, PLATE_H - 1, PLATE_W, PLATE_H, 0x00)
    fill(0, 0, 1, PLATE_H, 0x00)
    fill(PLATE_W - 1, 0, PLATE_W, PLATE_H, 0x00)
    # A block in the upper left quarter and a mid grey band low down, so the
    # picture has a handedness and more than two levels in it.
    fill(40, 60, 240, 300, 0x28)
    fill(40, 560, 480, 640, 0x96)
    return rows


def small_pixels():
    """The small picture: a black edge and one grey block, no more."""
    rows = [bytearray(b"\xff" * SMALL_W) for _ in range(SMALL_H)]
    for x in range(SMALL_W):
        rows[0][x] = 0x00
        rows[SMALL_H - 1][x] = 0x00
    for y in range(SMALL_H):
        rows[y][0] = 0x00
        rows[y][SMALL_W - 1] = 0x00
    for y in range(40, 110):
        for x in range(30, 150):
            rows[y][x] = 0x50
    return rows


def grey_png(width, height, rows):
    """An 8 bit greyscale PNG. No Pillow, no zlib guesswork."""

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = bytearray()
    for row in rows:
        raw.append(0)
        raw.extend(row)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


PLATE_IMG = '<img src="%s" alt=""/>' % PLATE_NAME


def sized_img(w, h):
    """The small picture with a width and a height on it, in the markup.

    THE NUMBERS ARE NOT THE PIXELS THEY LAND ON. crengine scales a length in
    px by the render DPI, which on this panel is about three, so chapter 4's
    two 60 by 40 pictures are about 186 by 124 each and fit side by side on one
    line of a 1076 px column with room to spare. Two at 200 by 300 did not:
    they came out about 620 wide each, wrapped onto two lines and then onto two
    pages, and each page was one image after all.
    """
    return '<img src="%s" alt="" style="width: %dpx; height: %dpx"/>' % (
        SMALL_NAME,
        w,
        h,
    )


def plates_chapter(n):
    """One chapter per answer the query can give.

    Chapter 1 is the case the round exists for and the one the drawn size is
    measured on: a body with nothing in it at all but one plate at 0.665.

    Chapter 2 is the same answer arrived at the awkward way: the plate with an
    EMPTY PARAGRAPH either side of it, and each of those is a NON-BREAKING
    SPACE rather than nothing. Publishers put one on both sides of a plate, and
    a query that read one as text would refuse every real cover page there is.

    Chapters 3, 4 and 5 are the three refusals: a plate with a caption under
    it, two plates on one page, and prose.

    THE SIZES ARE IN THE MARKUP FOR EVERY CHAPTER BUT THE FIRST, and chapter
    4's two are INSIDE ONE PARAGRAPH. crengine lays a block image out at the
    page's own width whatever its style says, so two block images never share
    a page and a blank line beside one is pushed off it; a style with a width
    and a height is what puts chapter 2's blank lines on the plate's own page,
    and putting chapter 4's two pictures inline in one paragraph is what puts
    them side by side on one line rather than on two pages.
    """
    if n == 1:
        body = PLATE_IMG
    elif n == 2:
        body = '<p>&#160;</p>\n    %s\n    <p>&#160;</p>' % sized_img(300, 450)
    elif n == 3:
        body = '%s\n    <p>Plate I. The road above the house.</p>' % sized_img(200, 300)
    elif n == 4:
        # BOTH INSIDE ONE PARAGRAPH, so they are inline content on one line
        # rather than two blocks. A block image is laid out at the page's own
        # width whatever its style says, and two of those never share a page.
        body = '<p>%s%s</p>' % (sized_img(60, 40), sized_img(60, 40))
    else:
        body = (
            "<p>No picture at all on this page, only these words, which is "
            "what nearly every page of nearly every book is.</p>"
        )
    return """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head><title>%s</title></head>
  <body>
    %s
  </body>
</html>
""" % (PLATES_CHAPTERS[n - 1][1], body)


def plates_opf():
    items = "\n".join(
        '    <item id="ch%d" href="chapter-%d.xhtml" media-type="application/xhtml+xml"/>'
        % (n, n)
        for n, _ in PLATES_CHAPTERS
    )
    refs = "\n".join('    <itemref idref="ch%d"/>' % n for n, _ in PLATES_CHAPTERS)
    return """<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>%s</dc:title>
    <dc:creator>%s</dc:creator>
    <dc:language>en-GB</dc:language>
    <dc:identifier id="bookid">%s</dc:identifier>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="plate" href="%s" media-type="image/png"/>
    <item id="small" href="%s" media-type="image/png"/>
%s
  </manifest>
  <spine toc="ncx">
%s
  </spine>
</package>
""" % (PLATES_TITLE, PLATES_AUTHOR, PLATES_ID, PLATE_NAME, SMALL_NAME, items, refs)


def plates_ncx():
    points = "\n".join(
        """    <navPoint id="navch%d" playOrder="%d">
      <navLabel><text>%s</text></navLabel>
      <content src="chapter-%d.xhtml"/>
    </navPoint>"""
        % (n, i + 1, title, n)
        for i, (n, title) in enumerate(PLATES_CHAPTERS)
    )
    return """<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="%s"/>
    <meta name="dtb:depth" content="1"/>
  </head>
  <docTitle><text>%s</text></docTitle>
  <navMap>
%s
  </navMap>
</ncx>
""" % (PLATES_ID, PLATES_TITLE, points)


def write_plates_book(out):
    """The plates book, whole, mimetype first and stored."""
    with zipfile.ZipFile(out, "w") as z:
        z.writestr(
            zipfile.ZipInfo("mimetype"),
            "application/epub+zip",
            compress_type=zipfile.ZIP_STORED,
        )
        z.writestr("META-INF/container.xml", CONTAINER, zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/content.opf", plates_opf(), zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/toc.ncx", plates_ncx(), zipfile.ZIP_DEFLATED)
        z.writestr(
            zipfile.ZipInfo("OEBPS/" + PLATE_NAME),
            grey_png(PLATE_W, PLATE_H, plate_pixels()),
            compress_type=zipfile.ZIP_STORED,
        )
        z.writestr(
            zipfile.ZipInfo("OEBPS/" + SMALL_NAME),
            grey_png(SMALL_W, SMALL_H, small_pixels()),
            compress_type=zipfile.ZIP_STORED,
        )
        for n, _ in PLATES_CHAPTERS:
            z.writestr(
                "OEBPS/chapter-%d.xhtml" % n, plates_chapter(n), zipfile.ZIP_DEFLATED
            )
    return os.path.getsize(out)


# --- round 44's fixture: the chapter opener, as the book sets it -------------
#
# `~/Downloads/kobostockui/reader2/png/fb-120330.png` is stock's own capture of
# chapter 1 of Regime Change, and the bench compared this reader against it:
# our numeral sat 59 rows higher, our first text line 146 rows higher, and the
# double rule under the numeral was not drawn at all. The book's own CSS, read
# off the file:
#
#     .h2c    { font-family: "BodoniModa-SemiB"; font-size: 2.2em;
#               margin-top: 10%; margin-bottom: 3em; text-align: center }
#     span.f2 { padding: .3em 1.3em; border-bottom: double 7px #bdbec0 }
#     .ot     { font-family: "Playfair"; text-indent: 0 }
#
# This is that, with two chapters rather than one: the second is the first with
# the border taken off its span, which is the other half of "a span with a
# border renders a box and one without does not". Neither names a font this
# image ships, so both fall back to the device face, which is the round's own
# ruling: the body face is the device's and the publisher's faces stay on
# headings. The measurement is taken at 65 px Gelasio, which is what the reader
# opens a book at.
#
# THE PROSE CARRIES NO DESCENDER AND NO COMMA. The measurement wanted is the
# first BASELINE, and what a headless test can find in a greymap is the last
# inked row of a line. With no g, j, p, q, y or comma in it those two are the
# same row.
OPENER_TITLE = "The Opener"
OPENER_AUTHOR = "Nobody At All"
OPENER_ID = "libra2-crengine-shim-opener-book"

OPENER_CSS = """.doc-pagebreak { display: block }
.h2c { font-family: "BodoniModa-SemiB"; font-size: 2.2em; margin-top: 10%;
       margin-bottom: 3em; text-align: center }
span.f2 { padding: .3em 1.3em; border-bottom: double 7px #bdbec0 }
span.f3 { padding: .3em 1.3em }
.h2d { font-family: "BodoniModa-SemiB"; font-size: 2.2em; margin-top: 0;
       margin-bottom: 3em; text-align: center }
.ot { font-family: "Playfair"; text-indent: 0 }
.h1 { font-size: 2em; margin-left: 2em; margin-right: 2em; margin-top: 15%;
      text-align: center }
span.f2a { padding-bottom: 1em; padding-left: 2.7em; padding-right: 2.7em;
           border-bottom: double 7px #bdbec0 }
span.heading_break { display: block; font-size: 1.7em; margin-top: 1.2em }
"""

OPENER_PROSE = (
    "It was a bitter cold winter and the road north from the town where he "
    "was born had been shut for a week. The men who worked the water mine "
    "went home at noon and the rest sat unwell in the hall of the old inn "
    "with the last of the coal about them."
)

# Three openers, and the third is a measurement rather than a case. It is
# chapter 2 with `margin-top: 0` on the heading, so the difference between the
# two numeral tops is what the engine did with `margin-top: 10%` and nothing
# else: a number rather than a reading of the specification.
#
# And a fourth, which is the OTHER page round 44b was sent back for: the part
# title of the same book, whose bordered span is far wider than the line it is
# given. Round 44 promoted it to an inline block, an inline block wraps its own
# text, and the engine broke the book's words in half - "Pa" on one line and
# "rt I" on the next. What CSS says, and what stock does, is that the span's
# 2.7em of padding on each side takes space ON the line, so "Part I" plus 5.4em
# does not fit the 556 px the h1 leaves and the line breaks at the SPACE.
#
# 556 px is this reader's own arithmetic and not a number carried over: the
# column is 1264 less the 96 and 92 of margin, which is 1076, and the h1's own
# 2em of margin on each side at 2em of 65 px takes 260 from each, leaving 556.
OPENER_CHAPTERS = [
    (1, "One", "f2", "h2c", "opener"),
    (2, "Two", "f3", "h2c", "opener"),
    (3, "Three", "f3", "h2d", "opener"),
    (4, "Part I", "f2a", "h1", "part"),
]


def opener_chapter(n, title, span_class, head_class):
    """One chapter opener: two empty page-break spans, the numeral, the prose.

    The two empty spans are the book's own and they are why they are here: the
    bench's page has them before the heading, and a margin that collapses
    across them or does not is part of the number this fixture exists to
    measure.
    """
    return """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head>
    <title>%s</title>
    <link rel="stylesheet" type="text/css" href="style.css"/>
  </head>
  <body>
    <span class="doc-pagebreak"></span>
    <span class="doc-pagebreak"></span>
    <h2 class="%s"><span class="%s">%d</span></h2>
    <p class="ot">%s</p>
    <p>%s</p>
  </body>
</html>
""" % (title, head_class, span_class, n, OPENER_PROSE, OPENER_PROSE)


def opener_part(n, title, span_class, head_class):
    """The part title page, exactly as the bench's book has it.

    Two spans in one h1: the first carries the rule, the second is a block and
    so starts its own line. Nothing follows it on the page, because the whole
    part title is one page and the round is judged on it being one.
    """
    return """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head>
    <title>%s</title>
    <link rel="stylesheet" type="text/css" href="style.css"/>
  </head>
  <body>
    <span class="doc-pagebreak"></span>
    <span class="doc-pagebreak"></span>
    <h1 class="%s"><span class="%s">Part I</span> <span class="heading_break">WHIRLWIND</span></h1>
  </body>
</html>
""" % (title, head_class, span_class)


def opener_opf():
    items = "\n".join(
        '    <item id="ch%d" href="chapter-%d.xhtml" media-type="application/xhtml+xml"/>'
        % (n, n)
        for n, _, _, _, _ in OPENER_CHAPTERS
    )
    refs = "\n".join('    <itemref idref="ch%d"/>' % n for n, _, _, _, _ in OPENER_CHAPTERS)
    return """<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>%s</dc:title>
    <dc:creator>%s</dc:creator>
    <dc:language>en-GB</dc:language>
    <dc:identifier id="bookid">%s</dc:identifier>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="css" href="style.css" media-type="text/css"/>
%s
  </manifest>
  <spine toc="ncx">
%s
  </spine>
</package>
""" % (OPENER_TITLE, OPENER_AUTHOR, OPENER_ID, items, refs)


def opener_ncx():
    points = "\n".join(
        """    <navPoint id="navch%d" playOrder="%d">
      <navLabel><text>%s</text></navLabel>
      <content src="chapter-%d.xhtml"/>
    </navPoint>"""
        % (n, i + 1, title, n)
        for i, (n, title, _, _, _) in enumerate(OPENER_CHAPTERS)
    )
    return """<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="%s"/>
    <meta name="dtb:depth" content="1"/>
  </head>
  <docTitle><text>%s</text></docTitle>
  <navMap>
%s
  </navMap>
</ncx>
""" % (OPENER_ID, OPENER_TITLE, points)


def write_opener_book(out):
    """The opener book, whole, mimetype first and stored."""
    with zipfile.ZipFile(out, "w") as z:
        z.writestr(
            zipfile.ZipInfo("mimetype"),
            "application/epub+zip",
            compress_type=zipfile.ZIP_STORED,
        )
        z.writestr("META-INF/container.xml", CONTAINER, zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/content.opf", opener_opf(), zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/toc.ncx", opener_ncx(), zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/style.css", OPENER_CSS, zipfile.ZIP_DEFLATED)
        for n, title, span_class, head_class, kind in OPENER_CHAPTERS:
            if kind == "part":
                body = opener_part(n, title, span_class, head_class)
            else:
                body = opener_chapter(n, title, span_class, head_class)
            z.writestr("OEBPS/chapter-%d.xhtml" % n, body, zipfile.ZIP_DEFLATED)
    return os.path.getsize(out)


# --- round 57's fixture: one page per kind of page ---------------------------
#
# `docs/plans/round-57-page-types-against-stock.md` asks for every kind of page
# against stock, and the books the round is judged on are Justin's own, which
# are not in this repository and never will be. So the constructs are here, one
# chapter each, in a book the build makes: a section break, a block quote, a
# verse, lists, a table, note references, a drop cap, a figure with a caption
# and the six heading levels.
#
# EVERY DECLARATION BELOW IS EITHER A REAL BOOK'S OR THE ENGINE'S OWN. The
# section break and the drop cap are Regime Change's, read off
# `styles/9781668067260.css`; the block quote, the bare rule, the lists, the
# table cells and the note markers are what `epub.css` in the engine's own data
# directory gives them, and are declared here only where the fixture needs a
# second, different case beside the default. Nothing here is invented
# typography: a fixture whose CSS nobody ships would measure this file rather
# than the engine.
#
# ONE CHAPTER PER PAGE, and that is what makes the numbers addressable: a
# DocFragment carries `page-break-before: always`, so chapter n opens page n
# with the cover off, and `tests/89c-reader.sh` renders each by its page number
# and measures the ink on it.
PAGETYPES_TITLE = "One Page Of Each"
PAGETYPES_AUTHOR = "Nobody At All"
PAGETYPES_ID = "libra2-crengine-shim-pagetypes-book"

# The prose every chapter is padded with. No descender and no comma in the
# first sentence, for the opener fixture's reason: the last inked row of a line
# with no descender in it is its baseline.
PAGETYPES_PROSE = "The mail went north at noon."

PAGETYPES_CSS = """.secbreak { border-left: 0; border-top: 0; border-right: 0;
  border-bottom: 1px solid; margin-top: 1em; margin-bottom: 1em;
  margin-left: 45%; margin-right: 45% }
.ast { text-align: center; text-indent: 0; margin-top: 1em; margin-bottom: 1em }
.ot { text-indent: 0 }
p.ot::first-letter { font-size: 2.8em; line-height: 0em; font-weight: normal }
.epigraph { margin-left: 3em; margin-right: 3em; font-size: 0.9em;
  font-style: italic; text-indent: 0 }
.poem { margin-left: 2em; margin-top: 1em; margin-bottom: 1em }
.verse { margin-left: 2em; text-indent: -2em; text-align: left;
  margin-top: 0; margin-bottom: 0 }
table.grid { border-collapse: collapse; margin-left: auto; margin-right: auto }
table.grid td, table.grid th { border: 1px solid; padding: 3px }
figure { margin-top: 1em; margin-bottom: 1em; text-align: center }
figcaption { font-size: 0.8em; text-align: center; text-indent: 0;
  margin-top: 0.4em }
"""

# The nine constructs, in the order the brief lists them, and the page each
# opens. The tenth and eleventh of the brief - the two bands and dark mode -
# are the reader's chrome and its own greymap, and neither needs a page of a
# book to be measured on.
PAGETYPES_CHAPTERS = [
    (1, "Section Breaks"),
    (2, "Block Quotes"),
    (3, "Verse"),
    (4, "Lists"),
    (5, "A Table"),
    (6, "Notes"),
    (7, "The Drop Cap"),
    (8, "A Figure"),
    (9, "Headings One To Three"),
    (10, "Headings Four To Six"),
]


def pagetypes_body(n):
    """The body of one page-type chapter."""
    if n == 1:
        # Three breaks: the book's own hairline rule, the engine's own bare
        # <hr>, and an asterism, which is type rather than a rule at all.
        return (
            '<p>%s</p>\n'
            '    <hr class="secbreak"/>\n'
            '    <p>%s</p>\n'
            '    <hr/>\n'
            '    <p>%s</p>\n'
            '    <p class="ast">* * *</p>\n'
            '    <p>%s</p>' % ((PAGETYPES_PROSE,) * 4)
        )
    if n == 2:
        return (
            '<p>%s</p>\n'
            '    <blockquote><p>%s</p></blockquote>\n'
            '    <p>%s</p>\n'
            '    <p class="epigraph">%s</p>' % ((PAGETYPES_PROSE,) * 4)
        )
    if n == 3:
        # Four verse lines, one of them long enough to wrap, so the hanging
        # indent has something to hang.
        lines = [
            "Sing to me of the man Muse the man of twists and turns",
            "driven time and again off course once he had plundered",
            "the hallowed heights of Troy and the many cities of men "
            "he saw and the minds he learned and the pains he suffered",
            "heartsick on the open sea",
        ]
        verses = "\n    ".join('<p class="verse">%s</p>' % line for line in lines)
        return '<p>%s</p>\n    <div class="poem">\n    %s\n    </div>' % (
            PAGETYPES_PROSE,
            verses,
        )
    if n == 4:
        return (
            "<ul><li>Salt</li><li>Iron</li></ul>\n"
            "    <ol><li>Salt</li><li>Iron</li></ol>\n"
            "    <ol><li>Salt<ul><li>Coarse</li><li>Fine</li></ul></li></ol>"
        )
    if n == 5:
        rows = "\n      ".join(
            "<tr><td>%s</td><td>%s</td><td>%s</td></tr>" % r
            for r in (
                ("Salt", "Iron", "Rope"),
                ("Coarse", "Bar", "Hemp"),
                ("Fine", "Pig", "Wire"),
            )
        )
        return (
            '<table class="grid">\n'
            "      <tr><th>One</th><th>Two</th><th>Three</th></tr>\n"
            "      %s\n"
            "    </table>" % rows
        )
    if n == 6:
        return (
            '<p>The mail went north at noon<sup><a epub:type="noteref" '
            'href="#n1" id="r1">1</a></sup> and the harbour road was ice.'
            '<sup><a epub:type="noteref" href="#n2" id="r2">2</a></sup></p>\n'
            "    <p>%s</p>\n"
            '    <aside epub:type="footnote" id="n1"><p>'
            '<a href="#r1">1</a> The mail is the post and not the armour.'
            "</p></aside>\n"
            '    <aside epub:type="footnote" id="n2"><p>'
            '<a href="#r2">2</a> The harbour road runs east.'
            "</p></aside>" % PAGETYPES_PROSE
        )
    if n == 7:
        return '<p class="ot">%s</p>\n    <p>%s</p>' % (
            PAGETYPES_PROSE,
            PAGETYPES_PROSE,
        )
    if n == 8:
        return (
            "<p>%s</p>\n"
            "    <figure><img src=\"%s\" alt=\"\"/>"
            "<figcaption>The harbour road in March.</figcaption></figure>\n"
            "    <p>%s</p>" % (PAGETYPES_PROSE, SMALL_NAME, PAGETYPES_PROSE)
        )
    if n in (9, 10):
        # THREE LEVELS PER PAGE AND NOT SIX. A heading plus one line of prose
        # under it is what makes the space before and after it measurable, and
        # six of those do not fit 1244 px: the arithmetic is in the round note.
        levels = range(1, 4) if n == 9 else range(4, 7)
        return "\n    ".join(
            "<h%d>Heading %d</h%d><p>%s</p>" % (i, i, i, PAGETYPES_PROSE)
            for i in levels
        )
    raise ValueError("no page-type chapter %d" % n)


def pagetypes_chapter(n, title):
    """One page-type chapter: its heading is its title and nothing else."""
    return """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
  <head>
    <title>%s</title>
    <link rel="stylesheet" type="text/css" href="style.css"/>
  </head>
  <body>
    %s
  </body>
</html>
""" % (title, pagetypes_body(n))


def pagetypes_opf():
    items = "\n".join(
        '    <item id="ch%d" href="chapter-%d.xhtml" media-type="application/xhtml+xml"/>'
        % (n, n)
        for n, _ in PAGETYPES_CHAPTERS
    )
    refs = "\n".join('    <itemref idref="ch%d"/>' % n for n, _ in PAGETYPES_CHAPTERS)
    return """<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>%s</dc:title>
    <dc:creator>%s</dc:creator>
    <dc:language>en-GB</dc:language>
    <dc:identifier id="bookid">%s</dc:identifier>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="css" href="style.css" media-type="text/css"/>
    <item id="small" href="%s" media-type="image/png"/>
%s
  </manifest>
  <spine toc="ncx">
%s
  </spine>
</package>
""" % (
        PAGETYPES_TITLE,
        PAGETYPES_AUTHOR,
        PAGETYPES_ID,
        SMALL_NAME,
        items,
        refs,
    )


def pagetypes_ncx():
    points = "\n".join(
        """    <navPoint id="navch%d" playOrder="%d">
      <navLabel><text>%s</text></navLabel>
      <content src="chapter-%d.xhtml"/>
    </navPoint>"""
        % (n, i + 1, title, n)
        for i, (n, title) in enumerate(PAGETYPES_CHAPTERS)
    )
    return """<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="%s"/>
    <meta name="dtb:depth" content="1"/>
  </head>
  <docTitle><text>%s</text></docTitle>
  <navMap>
%s
  </navMap>
</ncx>
""" % (PAGETYPES_ID, PAGETYPES_TITLE, points)


def write_pagetypes_book(out):
    """The page-types book, whole, mimetype first and stored."""
    with zipfile.ZipFile(out, "w") as z:
        z.writestr(
            zipfile.ZipInfo("mimetype"),
            "application/epub+zip",
            compress_type=zipfile.ZIP_STORED,
        )
        z.writestr("META-INF/container.xml", CONTAINER, zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/content.opf", pagetypes_opf(), zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/toc.ncx", pagetypes_ncx(), zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/style.css", PAGETYPES_CSS, zipfile.ZIP_DEFLATED)
        z.writestr(
            zipfile.ZipInfo("OEBPS/" + SMALL_NAME),
            grey_png(SMALL_W, SMALL_H, small_pixels()),
            compress_type=zipfile.ZIP_STORED,
        )
        for n, title in PAGETYPES_CHAPTERS:
            z.writestr(
                "OEBPS/chapter-%d.xhtml" % n,
                pagetypes_chapter(n, title),
                zipfile.ZIP_DEFLATED,
            )
    return os.path.getsize(out)


def big_chapter(text):
    """The same chapter with its prose repeated BIG_REPEAT times.

    The heading is NOT repeated: it carries the id the NCX and the page list
    point at, and two elements with one id is a book nobody would ship. So the
    split is at the end of the heading and everything after it is what repeats.
    """
    head, mark, rest = text.partition("<body>")
    if not mark:
        return text * BIG_REPEAT
    body, close, tail = rest.rpartition("</body>")
    at = body.find("</h2>")
    lead, prose = (body[: at + 5], body[at + 5 :]) if at >= 0 else ("", body)
    return head + mark + lead + prose * BIG_REPEAT + close + tail


def main():
    args = sys.argv[1:]
    with_cover = True
    links = False
    big = False
    if "--big" in args:
        big = True
        args = [a for a in args if a != "--big"]
    if "--no-cover" in args:
        with_cover = False
        args = [a for a in args if a != "--no-cover"]
    if "--links" in args:
        links = True
        args = [a for a in args if a != "--links"]
    plates = False
    if "--plates" in args:
        plates = True
        args = [a for a in args if a != "--plates"]
    opener = False
    if "--opener" in args:
        opener = True
        args = [a for a in args if a != "--opener"]
    pagetypes = False
    if "--pagetypes" in args:
        pagetypes = True
        args = [a for a in args if a != "--pagetypes"]
    if len(args) != 2:
        sys.stderr.write(
            "usage: make-book.py [--no-cover] [--links] [--plates] [--opener] "
            "[--pagetypes] BOOKDIR OUTPUT.epub\n"
        )
        return 2
    bookdir, out = args

    outdir = os.path.dirname(os.path.abspath(out))
    if outdir and not os.path.isdir(outdir):
        os.makedirs(outdir)

    # The links book carries none of Austen and none of the cover: it is three
    # generated chapters and nothing else, so it is written on its own and this
    # returns before the book above is assembled. BOOKDIR is still required and
    # still unread, so that one command line shape serves both books.
    # And round 44's, with round 44b's fourth page: three chapter openers
    # carrying the bench book's own CSS - the second with the border taken off
    # the numeral's span, the third with the heading's margin taken off - and
    # the part title, whose bordered span is wider than the line it is given.
    if opener:
        size = write_opener_book(out)
        print(
            "wrote %s, %d bytes, %d pages"
            % (out, size, len(OPENER_CHAPTERS))
        )
        return 0

    # And round 57's: one chapter per kind of page, so that the constructs the
    # round is judged on are in a book the build makes rather than in one of
    # Justin's, which this repository does not carry.
    if pagetypes:
        size = write_pagetypes_book(out)
        print(
            "wrote %s, %d bytes, %d chapters"
            % (out, size, len(PAGETYPES_CHAPTERS))
        )
        return 0

    # And round 43's, for the same reason and on the same shape of command
    # line: four chapters, one per answer `cre_page_sole_image` can give.
    if plates:
        size = write_plates_book(out)
        print(
            "wrote %s, %d bytes, %d chapters and one %dx%d plate"
            % (out, size, len(PLATES_CHAPTERS), PLATE_W, PLATE_H)
        )
        return 0

    if links:
        size = write_links_book(out)
        print(
            "wrote %s, %d bytes, %d chapters, two links and four notes"
            % (out, size, len(LINKS_CHAPTERS))
        )
        return 0

    with zipfile.ZipFile(out, "w") as z:
        # First, stored, no compression. This is the whole reason this is a
        # script and not a "zip -r".
        z.writestr(
            zipfile.ZipInfo("mimetype"),
            "application/epub+zip",
            compress_type=zipfile.ZIP_STORED,
        )
        z.writestr("META-INF/container.xml", CONTAINER, zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/content.opf", content_opf(with_cover), zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/toc.ncx", toc_ncx(), zipfile.ZIP_DEFLATED)
        if with_cover:
            # STORED: the PNG is already deflated inside itself, and deflating
            # it again would cost time to make it bigger.
            z.writestr(
                zipfile.ZipInfo("OEBPS/" + COVER_NAME),
                cover_png(),
                compress_type=zipfile.ZIP_STORED,
            )
        for n, _ in CHAPTERS:
            path = os.path.join(bookdir, "chapter-%d.xhtml" % n)
            with open(path, encoding="utf-8") as fh:
                text = fh.read()
            if big:
                z.writestr(
                    zipfile.ZipInfo("OEBPS/chapter-%d.xhtml" % n),
                    big_chapter(text),
                    compress_type=zipfile.ZIP_STORED,
                )
            else:
                z.writestr("OEBPS/chapter-%d.xhtml" % n, text, zipfile.ZIP_DEFLATED)

    size = os.path.getsize(out)
    with open(out, "rb") as fh:
        head = fh.read(60)
    if head[30:38] != b"mimetype" or head[38:58] != b"application/epub+zip":
        sys.stderr.write("error: the mimetype entry did not land first\n")
        return 1
    cover = "%dx%d cover" % (COVER_W, COVER_H) if with_cover else "no cover"
    print(
        "wrote %s, %d bytes, %d chapters%s, %s, %d page list entries"
        % (
            out,
            size,
            len(CHAPTERS),
            " repeated %d times" % BIG_REPEAT if big else "",
            cover,
            len(PAGE_LIST),
        )
    )
    if big and size <= 30000:
        sys.stderr.write(
            "error: %s is %d bytes, which is under the engine's 30,000 byte "
            "cache floor, so it cannot be the cache fixture\n" % (out, size)
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
