"""The shared reMarkable Settings label names the product, not the port."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1] / "mainline/src/libra2-launcher2"


class AboutBrand(unittest.TestCase):
    def test_session_uses_product_name(self):
        source = (ROOT / "libra2-launcher/examples/remarkable-session.rs").read_text()
        self.assertIn('ui.set_os_name("InkHub".into());', source)
        self.assertNotIn('InkHub reMarkable development', source)

    def test_settings_and_about_use_same_name(self):
        source = (ROOT / "libra2-ui/ui/screens.slint").read_text()
        expression = '"About" + (root.os-name == "" ? "" : " " + root.os-name)'
        self.assertIn('label: ' + expression, source)
        self.assertIn('title: ' + expression, source)


if __name__ == "__main__":
    unittest.main()
