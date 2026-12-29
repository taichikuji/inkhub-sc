#!/usr/bin/env python3
"""Structural guards for the opt-in isolation experiment, not hardware proof."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
PATCH = (ROOT / 'mainline/patches/0048-imx6sll-opt-in-snvs-suspend-isolation.patch').read_text()


class Isolation(unittest.TestCase):
    def test_defaults_off_and_is_chip_scoped(self):
        self.assertIn('static bool sll_snvs_isolation;', PATCH)
        self.assertIn('!cpu_is_imx6sll() || !sll_snvs_isolation', PATCH)

    def test_uses_stock_sll_bit(self):
        self.assertIn('#define BM_IMX6SLL_DISCON_HIGH_SNVS BIT(12)', PATCH)

    def test_restores_original_state_even_if_switch_changes(self):
        self.assertIn('sll_snvs_before = val & BM_IMX6SLL_DISCON_HIGH_SNVS;', PATCH)
        self.assertIn('(sll_snvs_before ? REG_SET : REG_CLR)', PATCH)
        restore = PATCH.split('static void imx6sll_snvs_restore(void)', 1)[1].split('\n+}', 1)[0]
        self.assertIn('if (!sll_snvs_restore)', restore)
        self.assertNotIn('sll_snvs_isolation', restore)

    def test_only_pre_and_post_hooks(self):
        self.assertEqual(PATCH.count('+\timx6sll_snvs_prepare();'), 1)
        self.assertEqual(PATCH.count('+\timx6sll_snvs_restore();'), 1)


if __name__ == '__main__':
    unittest.main()
