#!/usr/bin/env python3
"""Hold the board opt-in and matched UART pin groups used by patch 0047."""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
DTS = (ROOT / 'mainline/dts/imx6sll-kobo-libra2.dts').read_text()
PATCH = (ROOT / 'mainline/patches/0047-serial-imx-optional-idle-pins.patch').read_text()


class UartIdle(unittest.TestCase):
    def test_vendor_pin_group(self):
        group = DTS.split('pinctrl_uart2_idle: uart2-idlegrp {', 1)[1].split('};', 1)[0]
        pins = re.findall(r'MX6SLL_PAD_(\w+)__GPIO2_IO(\d+)\s+(0x[0-9a-f]+)', group)
        self.assertEqual(pins, [('LCD_ENABLE', '16', '0x10059'),
                               ('LCD_HSYNC', '17', '0x10059'),
                               ('LCD_VSYNC', '18', '0x10059'),
                               ('LCD_RESET', '19', '0x10059')])

    def test_idle_and_sleep_are_board_opt_in(self):
        uart = DTS.split('&uart2 {', 1)[1].split('bluetooth {', 1)[0]
        self.assertIn('pinctrl-names = "default", "idle", "sleep";', uart)
        self.assertIn('pinctrl-1 = <&pinctrl_uart2_idle>;', uart)
        self.assertIn('pinctrl-2 = <&pinctrl_uart2_idle>;', uart)

    def test_driver_requires_idle_state_and_restores_after_resume(self):
        self.assertIn('pinctrl_lookup_state(p, PINCTRL_STATE_IDLE)', PATCH)
        self.assertIn('if (!IS_ERR(idle))', PATCH)
        self.assertIn('.pm\t\t= imx_uart_pin_pm', PATCH)
        self.assertEqual(PATCH.count('sport->port.state->pm_state'), 2)


if __name__ == '__main__':
    unittest.main()
