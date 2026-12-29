#!/usr/bin/env python3
"""Source contracts for shared section headings, not a rendering substitute."""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1] / 'mainline/src/libra2-launcher2'
UI = ROOT / 'libra2-ui/ui'

class SectionHeadings(unittest.TestCase):
    def test_developer_page_head_is_anchored_above_its_controls(self):
        source = (UI / 'screens.slint').read_text()
        page = source.split('export component DeveloperScreen inherits Rectangle {')[1].split('export component ShareScreen')[0]
        head = page.split('PageHead {')[1].split('}')[0]
        self.assertIn('x: 0;', head)
        self.assertIn('y: 0;', head)
        self.assertIn('title: "Developer access (SSH)"', head)

    def test_shared_heading_is_bold_ink_on_paper(self):
        source = (UI / 'chrome.slint').read_text()
        band = source.split('export component Band inherits Rectangle {')[1].split('// --- rows')[0]
        self.assertIn('background: Theme.paper;', band)
        self.assertIn('font-family: Theme.face-sans-bold;', band)
        self.assertIn('color: Theme.ink;', band)
        self.assertNotIn('grey', band)

    def test_literal_band_labels_use_title_case(self):
        count = 0
        for filename in ['screens.slint', 'stats.slint']:
            source = (UI / filename).read_text()
            source = re.sub(r'//[^\n]*', '', source)
            for band in re.findall(r'\bBand\s*\{[^{}]*\}', source):
                for label in re.findall(r'"([A-Za-z ]+)"', band):
                    self.assertEqual(label, label.title())
                    count += 1
        self.assertGreater(count, 30)

    def test_reader_section_blocks_have_no_grey_fill(self):
        source = (UI / 'reader.slint').read_text()
        # Section headers have a 47px height followed directly by their Text.
        blocks = re.findall(r'height: 47px;([^{}]+Text \{[^{}]+)overflow: elide;', source)
        self.assertEqual(len(blocks), 6)
        for block in blocks:
            self.assertIn('background: Theme.paper;', block)
            self.assertIn('font-family: Theme.face-sans-bold;', block)
            self.assertNotIn('#d9d9d9', block)
        self.assertNotIn('text: "TYPEGENIUS"', source)

    def test_preview_column_headings_are_bold_on_paper(self):
        source = (UI / 'reader.slint').read_text()
        header = source.split('height: 46px;')[1].split('source: root.before-pane;')[0]
        self.assertIn('background: Theme.paper;', header)
        self.assertNotIn('#d9d9d9', header)
        for label in ['Before', 'After']:
            self.assertRegex(header, 'text: "' + label + '";\\s*font-family: Theme.face-sans-bold;')

    def test_interface_controls_do_not_use_stock_style_italic_serifs(self):
        for filename in ['chrome.slint', 'reader.slint', 'screens.slint']:
            source = (UI / filename).read_text()
            self.assertNotRegex(source, r'font-family:.*Theme\.face-serif')

    def test_dynamic_reading_headings_are_title_case(self):
        source = (ROOT / 'libra2-ui/src/settings.rs').read_text()
        labels = re.findall(r'pub const BAND_\w+: &str = "([^"]+)";', source)
        self.assertEqual(len(labels), 5)
        for label in labels:
            self.assertEqual(label, label.title())

if __name__ == '__main__':
    unittest.main()
