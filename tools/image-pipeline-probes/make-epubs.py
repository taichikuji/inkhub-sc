#!/usr/bin/env python3
"""Build authored SVG acceptance books outside the user's library (stdlib only)."""
import base64
from pathlib import Path
import sys
import xml.etree.ElementTree as ET
import zipfile
here = Path(__file__).resolve().parent
repo = here.parents[1]
out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
embedded = ET.parse(here / "fixtures/embedded.svg")
href = next(embedded.getroot().iter("{http://www.w3.org/2000/svg}image")).get("{http://www.w3.org/1999/xlink}href")
picture = base64.b64decode(href.split(",", 1)[1])
for name in ["clip", "mask", "css-text", "embedded", "relative"]:
    if name == "relative":
        svg = '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="400"><image href="../photos/picture.jpg" x="40" y="40" width="320" height="320"/></svg>'
    else:
        svg = (here / "fixtures" / (name + ".svg")).read_text()
    svg = svg.replace("Gelasio", "Noto Serif")
    with zipfile.ZipFile(out / (name + ".epub"), "w", compression=zipfile.ZIP_DEFLATED) as z:
        z.writestr("mimetype", "application/epub+zip", compress_type=zipfile.ZIP_STORED)
        z.writestr("META-INF/container.xml", '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
        z.writestr("EPUB/content.opf", '<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">svg-' + name + '</dc:identifier><dc:title>SVG ' + name + '</dc:title><dc:language>en</dc:language></metadata><manifest><item id="p" href="page.xhtml" media-type="application/xhtml+xml"/><item id="s" href="images/art.svg" media-type="image/svg+xml"/><item id="i" href="photos/picture.jpg" media-type="image/jpeg"/><item id="f" href="fonts/noto.ttf" media-type="application/vnd.ms-opentype"/></manifest><spine><itemref idref="p"/></spine></package>')
        z.writestr("EPUB/page.xhtml", '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>SVG</title></head><body><h2>' + name + '</h2><p>Before the illustration.</p><img src="images/art.svg" style="width:400px;height:400px"/><p>After the illustration.</p></body></html>')
        z.writestr("EPUB/images/art.svg", svg)
        z.writestr("EPUB/photos/picture.jpg", picture)
        z.write(repo / "mainline/src/libra2-launcher2/libra2-ui/fonts/NotoSerif-Regular.ttf", "EPUB/fonts/noto.ttf")
