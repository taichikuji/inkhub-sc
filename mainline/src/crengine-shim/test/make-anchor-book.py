#!/usr/bin/env python3
"""A small EPUB for empty and hidden navigation-anchor regressions."""
import sys
import zipfile

entries = [("Start", "start"), ("Leading marker", "leading"),
           ("Leading reference", "leading-ref"), ("Trailing marker", "trailing"),
           ("Trailing reference", "trailing-ref"), ("Hidden section", "hidden"),
           ("Hidden empty section", "hidden-empty"), ("Last", "last")]
filler = "<p>" + "The story continues across the page. " * 100 + "</p>"
body = ('<h1 id="start">Start</h1>' +
        '<p><a href="#leading">Lead</a> <a href="#trailing">Trail</a> '
        '<a href="#hidden">Hidden</a> <a href="#hidden-empty">Empty</a></p>' + filler +
        '<p id="leading-ref"><span id="leading" class="marker"/>Leading reference</p>' + filler +
        '<p id="trailing-ref">Trailing reference<span id="trailing" class="marker"/></p>' +
        '<section class="hidden"><p id="hidden">Do not navigate here.</p>'
        '<p id="hidden-empty"/></section>' + filler + '<h1 id="last">Last</h1>')
with zipfile.ZipFile(sys.argv[1], "w", compression=zipfile.ZIP_DEFLATED) as z:
    z.writestr("mimetype", "application/epub+zip", compress_type=zipfile.ZIP_STORED)
    z.writestr("META-INF/container.xml", '''<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>''')
    z.writestr("book.opf", '''<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">inkhub-anchor-regression</dc:identifier><dc:title>Anchor regression</dc:title><dc:language>en</dc:language><meta property="dcterms:modified">2026-09-13T00:00:00Z</meta></metadata><manifest><item id="body" href="body.xhtml" media-type="application/xhtml+xml"/><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/></manifest><spine><itemref idref="body"/></spine></package>''')
    z.writestr("body.xhtml", '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Anchors</title><style>.marker,.hidden{display:none}p{display:block;margin:0 0 1em}</style></head><body>' + body + '</body></html>')
    links = ''.join(f'<li><a href="body.xhtml#{anchor}">{title}</a></li>' for title, anchor in entries)
    z.writestr("nav.xhtml", '<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc"><ol>' + links + '</ol></nav></body></html>')
