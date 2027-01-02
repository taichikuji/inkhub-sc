"""Check the exact pinned Try sources and exercise the compiled request filter."""
import hashlib
from pathlib import Path
import subprocess as sp
import sys
import tempfile

tree = Path(sys.argv[1])
lock = Path(__file__).resolve().parents[2]/'mainline/phase2/try-b/mmc-ro.sha256'
for line in lock.read_text().splitlines():
    digest, filename = line.split()
    assert hashlib.sha256((tree/filename).read_bytes()).hexdigest() == digest
block = (tree/'drivers/mmc/core/block.c').read_text()
assert block.index('md->read_only = true;') < block.index('set_disk_ro(md->disk, md->read_only')
for fn in ('mmc_blk_ioctl', 'force_ro_store', 'power_ro_lock_store'):
    assert block.split(' '+fn+'(', 1)[1].split('{', 1)[1].strip().startswith('return -EROFS;')
queue = (tree/'drivers/mmc/core/queue.c').read_text().split('static blk_status_t mmc_mq_queue_rq', 1)[1]
filter_body = queue[queue.index('if (req_op(req)'):queue.index('if (mmc_card_removed')]
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    (path/'filter.c').write_text('''
#include <assert.h>
#define BLK_STS_IOERR 1
#define REQ_OP_READ 0
#define req_op(req) (req)
static int blocked(unsigned req) {
''' + filter_body + '''
    return 0;
}
int main(void) {
    for (unsigned op=0; op<256; op++) assert(blocked(op)==(op!=REQ_OP_READ));
}
''')
    sp.run(['cc', '-Werror', '-Wall', 'filter.c', '-o', 'filter'], cwd=tmp, check=True)
    sp.run(['./filter'], cwd=tmp, check=True)
print('MMC request filter and raw command guards OK')
