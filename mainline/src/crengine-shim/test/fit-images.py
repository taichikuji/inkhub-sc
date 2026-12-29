#!/usr/bin/env python3
"""Exercise the reader's real image-fit CLI. Usage: fit-images.py READER [JPEG].
Set LIBRA2_READER_FONTS and LIBRA2_READER_DATA for a native build.
Optional JPEG is the two-tone
160x80 fixture converted from the generated PNG (e.g. with macOS sips).
"""
import pathlib
import struct
import subprocess
import sys
import tempfile
import zlib


def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)


with tempfile.TemporaryDirectory(prefix='inkhub-fit-') as temporary:
    root = pathlib.Path(temporary)
    pixels = bytes([40] * 80 + [180] * 80) * 80
    header = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 160, 80, 8, 0, 0, 0, 0))
    compressed = zlib.compress(b''.join(b'\0' + pixels[y*160:(y+1)*160] for y in range(80)))
    (root / 'valid.png').write_bytes(header + chunk(b'IDAT', compressed) + chunk(b'IEND', b''))
    (root / 'valid.pgm').write_bytes(b'P5\n160 80\n255\n' + pixels)
    (root / 'unknown.png').write_bytes(b'not an image')
    (root / 'truncated.png').write_bytes(header + chunk(b'IDAT', compressed[:len(compressed)//2]))
    (root / 'truncated.pgm').write_bytes(b'P5\n160 80\n255\n' + pixels[:100])
    cases = [(root / name, valid) for name, valid in [
        ('valid.png', True), ('valid.pgm', True), ('unknown.png', False),
        ('truncated.png', False), ('truncated.pgm', False)]]
    if len(sys.argv) > 2:
        cases.append((pathlib.Path(sys.argv[2]), True))
    for source, valid in cases:
        output = root / 'fitted.pgm'
        output.unlink(missing_ok=True)
        result = subprocess.run([sys.argv[1], '--fit', str(source), str(output)], capture_output=True)
        assert (result.returncode == 0) == valid, (source.name, result.returncode, result.stderr.decode())
        if not valid:
            assert not output.exists(), source.name
            continue
        magic, dimensions, maximum, data = output.read_bytes().split(b'\n', 3)
        assert (magic, dimensions, maximum, len(data)) == (b'P5', b'1264 1680', b'255', 1264*1680)
        at = lambda x,y: data[y*1264+x]
        assert at(0,0) == at(1263,1679) == at(600,500) == at(600,1200) == 255
        assert abs(at(300,840)-40) <= 3 and abs(at(960,840)-180) <= 3, source.name
        assert at(300,523) == 255 and abs(at(300,524)-40) <= 3, 'aspect ratio/centering'
        print(source.name + ': fitted, centered, aspect ratio preserved')
    print('Image formats, corrupt-file rejection and fitted pixels passed')
