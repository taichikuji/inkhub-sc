"""Reuse the pinned, patched InkHub external-WB register setup verbatim except
for caller-managed clocks, masked interrupts and bounded reset waits."""
import hashlib
from pathlib import Path

src = Path('drivers/gpu/drm/mxc-epdc/epdc_hw.c').read_bytes()
if hashlib.sha256(src).hexdigest() != 'd786650772ce91587cd023f753ad9356994e52b2a2d7c2ae204ed18c37cd84df':
    raise SystemExit('unexpected EPDC implementation')
s = src.decode()
print(s[:s.index('#include')])
s = s[s.index('static void epdc_set_horizontal_timing'):s.index('void mxc_epdc_init_sequence')]
s = s.replace('void epdc_init_settings', 'static int epdc_init_settings')
s = s[:s.index('/* Enable clocks')] + """int ret;

    epdc_write(priv, EPDC_CTRL_SET, EPDC_CTRL_SFTRST);
    ret = read_poll_timeout(epdc_read, reg_val, reg_val & EPDC_CTRL_CLKGATE,
                            10, 100000, false, priv, EPDC_CTRL);
    if (ret)
        return ret;
    epdc_write(priv, EPDC_CTRL_CLEAR, EPDC_CTRL_SFTRST);
    epdc_write(priv, EPDC_CTRL_CLEAR, EPDC_CTRL_CLKGATE);
    ret = read_poll_timeout(epdc_read, reg_val,
                            !(reg_val & (EPDC_CTRL_SFTRST | EPDC_CTRL_CLKGATE)),
                            10, 100000, false, priv, EPDC_CTRL);
    if (ret)
        return ret;

    """ + s[s.index('/*\n\t * Round 3g POR'):]
s = s.replace('EPDC_IRQ_MASK, EPDC_IRQ_TCE_UNDERRUN_IRQ', 'EPDC_IRQ_MASK, 0')
print(s[:s.index('/* Disable clock')] + 'return 0;\n}')
