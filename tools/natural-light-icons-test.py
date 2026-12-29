"""Pin the shared warmth endpoints without a firmware or harness build."""
from pathlib import Path
import unittest

UI = Path(__file__).resolve().parents[1] / "mainline/src/libra2-launcher2/libra2-ui/ui"


class NaturalLightIcons(unittest.TestCase):
    def test_every_warmth_surface_uses_the_moon_pair(self):
        for name in ("chrome.slint", "screens.slint", "reader.slint"):
            with self.subTest(surface=name):
                source = (UI / name).read_text()
                self.assertRegex(source, r"end-left: SliderEnd.moon-empty;\s+end-right: SliderEnd.moon-filled;\s+value: root.warmth;")
                self.assertNotRegex(source, r"SliderEnd\.moon\b(?!-)")

    def test_shared_button_selects_fill_without_changing_shape(self):
        source = (UI / "chrome.slint").read_text()
        self.assertIn("root.kind == SliderEnd.moon-empty || root.kind == SliderEnd.moon-filled: IcMoon", source)
        self.assertIn("filled: root.kind == SliderEnd.moon-filled;", source)

    def test_brightness_keeps_suns(self):
        for name in ("chrome.slint", "screens.slint", "reader.slint"):
            with self.subTest(surface=name):
                self.assertRegex((UI / name).read_text(), r"end-left: SliderEnd.sun-small;\s+end-right: SliderEnd.sun-large;")


if __name__ == "__main__":
    unittest.main()
