#!/usr/bin/env python3
"""Check the applied kernel source, not merely the presence of patch text.

Usage: python3 tests/power/test_imx6_preload.py PATH/TO/suspend-imx6.S
"""
import pathlib
import re
import sys
import unittest


def validate(source):
    entry = source.split("ENTRY(imx6_suspend)", 1)[1]
    # The first MAPSR access begins the DDR transition. Nothing requiring a
    # new page-table walk may first appear after it.
    before_ddr = entry.split("#MX6Q_MMDC_MAPSR", 1)[0]
    pattern = (
        r"ldr\s+r6,\s*\[r0,\s*#PM_INFO_MMDC_NUM_OFFSET\]\s*"
        r"cmp\s+r6,\s*#0x0\s*beq\s+gpr_tlb_ready\s*"
        r"ldr\s+r11,\s*\[r0,\s*#PM_INFO_MX6Q_GPR_V_OFFSET\]\s*"
        r"ldr\s+r6,\s*\[r11,\s*#0x8\]\s*gpr_tlb_ready:"
    )
    if not re.search(pattern, before_ddr):
        raise ValueError("missing guarded GPR translation preload before DDR")


SOURCE = pathlib.Path(sys.argv.pop(1)).read_text()


class PreloadTests(unittest.TestCase):
    def test_applied_source(self):
        validate(SOURCE)

    def test_loading_address_without_read_does_not_preload(self):
        with self.assertRaises(ValueError):
            validate(SOURCE.replace("ldr\tr6, [r11, #0x8]", "nop", 1))

    def test_other_boards_must_not_dereference_absent_mapping(self):
        with self.assertRaises(ValueError):
            validate(SOURCE.replace("beq\tgpr_tlb_ready", "nop", 1))

    def test_preload_after_ddr_is_too_late(self):
        with self.assertRaises(ValueError):
            validate(SOURCE.replace("ENTRY(imx6_suspend)",
                                    "ENTRY(imx6_suspend)\n#MX6Q_MMDC_MAPSR", 1))


if __name__ == "__main__":
    unittest.main()
