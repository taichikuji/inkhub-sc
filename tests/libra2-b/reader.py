"""Verify the bundled private library client against synthetic progress files."""
import io
from pathlib import Path
import sys
import tarfile
import tempfile

sys.path.insert(0, str(Path(sys.argv[1]).resolve()))
from session import LIMIT, library


def refuse(books, resume):
    try:
        library(books, resume)
    except ValueError:
        return
    raise AssertionError('unsafe library accepted')


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    book = root/'Capítulo.epub'
    book.write_bytes(b'book')
    state = root/'progress.tar'
    for name in ['books/other', '/libra2-linux/reader/file', 'libra2-linux/reader/../power.conf',
                 'libra2-linux/reader/link', 'libra2-linux/reader/page']:
        with tarfile.open(state, 'w') as archive:
            item = tarfile.TarInfo(name)
            if name.endswith('link'):
                item.type = tarfile.SYMTYPE
                item.linkname = '/etc'
            else:
                item.size = 2
            archive.addfile(item, io.BytesIO(b'34'))
        if not name.endswith('page'):
            refuse([book], state)
    with tarfile.open(fileobj=io.BytesIO(library([book], state))) as archive:
        assert archive.getnames() == ['libra2-linux/reader/page', 'books/Capítulo.epub']
        assert archive.extractfile(archive.getnames()[0]).read() == b'34'
        assert all(m.isreg() and m.mode == 0o600 for m in archive)
    refuse([book, book], None)
    with book.open('wb') as stream:
        stream.truncate(LIMIT + 1)
    refuse([book], None)
print('Private book import, progress restore, path and size checks passed')
