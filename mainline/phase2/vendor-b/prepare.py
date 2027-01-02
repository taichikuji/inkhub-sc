"""Transform only a fresh, hash-checked Kobo GPL 4.1.15 build tree."""
from pathlib import Path
from shutil import copyfile

here = Path(__file__).resolve().parent
bl = Path('drivers/video/backlight')
mach = Path('arch/arm/mach-imx')


def edit(path, old, new):
    text = path.read_bytes()
    if text.count(old.encode()) != 1:
        raise ValueError(f'Unexpected source in {path}: {old}')
    path.write_bytes(text.replace(old.encode(), new.encode()))


def body(path, signature, code):
    text = path.read_bytes().decode('latin1')
    start = text.index('\n{', text.index(signature)) + 2
    end = text.index('\n}', start)
    path.write_bytes((text[:start] + '\n' + code + text[end:]).encode('latin1'))


for name in ('early.h', 'handoff.h'):
    copyfile(here / name, mach / name)
edit(mach / 'common.c', 'static int ntxfw_item_proc(', '#include "early.h"\nstatic int ntxfw_item_proc(')
edit(mach / 'mach-imx6sl.c', 'parent = imx_soc_device_init();', """extern int libra_b_handoff(void);

	if (libra_b_handoff())
		panic("RAM Try: missing or invalid NTX data");
	panic("RAM Try: physical storage identity not established");
	parent = imx_soc_device_init();""")
edit(mach / 'mach-imx6sl.c', 'ntx_parse_cmdline();', '/* No unchecked physical pointers. */')
block = Path('drivers/mmc/card/block.c')
edit(block, 'md->read_only = mmc_blk_readonly(card);', 'md->read_only = 1;')
for fn in ('static int mmc_blk_ioctl(', 'static ssize_t power_ro_lock_store(',
           'static ssize_t force_ro_store('):
    body(block, fn, '\treturn -EROFS;')
# Fetch runs with queue_lock held. Cover even REQ_DONTPREP. Pass NULL
# onward so the stock thread still drains any outstanding asynchronous read.
edit(Path('drivers/mmc/card/queue.c'), 'req = blk_fetch_request(q);\n\t\tmq->mqrq_cur->req = req;',
     """req = blk_fetch_request(q);
		while (req && (req->cmd_type != REQ_TYPE_FS || rq_data_dir(req) != READ ||
			    (req->cmd_flags & (REQ_DISCARD | REQ_SECURE | REQ_FLUSH)))) {
			__blk_end_request_all(req, -EROFS);
			req = blk_fetch_request(q);
		}
		mq->mqrq_cur->req = req;""")

for src in (here / 'guard.h', here.parent / 'try-b/light/io.h',
            here.parent / 'try-b/light/sequence.h'):
    copyfile(src, bl / src.name)
lm = bl / 'lm3630a_bl.c'
body(lm, 'static int lm3630a_probe(', '\treturn -EPERM; /* No qualified powered path yet. */')


def replace_section(start, stop, replacement):
    text = lm.read_bytes()
    first = text.index(start.encode())
    end = text.index(stop.encode(), first)
    lm.write_bytes(text[:first] + replacement.encode() + text[end:])


replace_section('static void _lm3630a_set_FL (', 'int lm3630a_get_FL_EX (', '#include "guard.h"\n')
body(lm, 'void lm3630a_set_FL_EX (int iChipIdx,', '\treturn; /* No raw bank writes. */')
replace_section('static int _fl_lm3630a_percentage (', 'int fl_lm3630a_percentage (', """
int fl_lm3630a_percentageEx(int index, int percent)
{
	return change_light(index, percent, false);
}
""")
replace_section('static int _fl_lm3630a_set_color (', 'int fl_lm3630a_set_color (', """
int fl_lm3630a_set_colorEx(int index, int row)
{
	return change_light(index, row, true);
}
""")
body(lm, 'static int lm3630a_update_status(',
     '\treturn fl_lm3630a_percentageEx(0, bl->props.brightness);')
body(lm, 'static ssize_t led_color_set(', r"""	int row, ret;
	if (kstrtoint(buf, 10, &row)) return -EINVAL;
	ret = fl_lm3630a_set_colorEx(0, row);
	if (ret) return ret;
	return count;""")
edit(bl / 'ntx_bl.c', 'fl_lm3630a_percentageEx (0,percent);',
     'iRet = fl_lm3630a_percentageEx (0,percent);')
edit(mach / 'imx_ntx_io.c', 'ntx_set_fl_percent(p);', 'return ntx_set_fl_percent(p);')

# GCC 14 and current GAS. Keep the assembler register assertions.
edit(Path('arch/arm/mm/proc-v7.S'), '".proc.info.init", #alloc', '".proc.info.init", "a"')
edit(Path('arch/arm/boot/compressed/head.S'), '".start", #alloc, #execinstr', '".start", "ax"')
edit(Path('arch/arm/include/asm/uaccess.h'), 'register const typeof(*(p)) __r2 asm("r2")',
     'register typeof(*(p)) __r2 asm("r2")')
edit(Path('arch/arm/boot/compressed/piggy.gzip.S'), '.piggydata,#alloc', '.piggydata,"a"')
