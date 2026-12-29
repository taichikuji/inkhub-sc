#!/usr/bin/env python3
"""Authored twelve-image EPUB for bounded image-region and grey-level checks."""
from pathlib import Path
import struct
import sys
import zipfile
import zlib

out = Path(sys.argv[1])
out.parent.mkdir(parents=True, exist_ok=True)
def chunk(kind, body):
    return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
rows = b''.join(b'\0' + bytes((x * 255 // 39 for x in range(40))) for y in range(40))
png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 40, 40, 8, 0, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b'')
row = '<p>' + ' '.join('<img src="gradient.png" width="40" height="40"/>' for _ in range(4)) + '</p>'
with zipfile.ZipFile(out, 'w', compression=zipfile.ZIP_DEFLATED) as z:
    z.writestr('mimetype', 'application/epub+zip', compress_type=zipfile.ZIP_STORED)
    z.writestr('META-INF/container.xml', '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
    z.writestr('EPUB/content.opf', '<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">inkhub-contact-sheet-12</dc:identifier><dc:title>Twelve image contact sheet</dc:title><dc:language>en</dc:language></metadata><manifest><item id="page" href="page.xhtml" media-type="application/xhtml+xml"/><item id="image" href="gradient.png" media-type="image/png"/></manifest><spine><itemref idref="page"/></spine></package>')
    z.writestr('EPUB/page.xhtml', '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Twelve pictures</title></head><body>' + row * 3 + '<p>Twelve pictures. This caption must stay unchanged.</p></body></html>')
    z.writestr('EPUB/gradient.png', png)
print(out)
