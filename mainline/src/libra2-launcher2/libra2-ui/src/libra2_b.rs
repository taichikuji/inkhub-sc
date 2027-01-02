//! E70K10B frontlight calibration. Source: Kobo GPL drop, ntx_firmware.h,
//! ntx_firmware_parser.c and drivers/video/backlight/lm3630a_bl.c.
//! Parse a private head image once. No direct device access or register writes.

const ROW: usize = 844; // 32-bit NTX_FW_LM3630FL_dualcolor_percent_tab
const SLOT: usize = 1030 * 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bank {
    pub brightness: u8,
    /// None means disabled. Stock uses 255 to enable with a zero selector.
    pub current: Option<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Light {
    pub warm: Bank,
    pub cool: Bank,
}

impl Light {
    pub fn codes(self) -> (u8, u8) {
        (self.warm.brightness, self.cool.brightness)
    }
}

pub struct Calibration {
    // One row per stock colour, ordered from cold to warm.
    rows: Vec<[Light; 100]>,
    warm_first: bool,
}

fn bank(row: &[u8], header: &[u8], channel: usize, index: usize) -> Option<Bank> {
    let pos = 36 + channel * 200 + index;
    let current = [row[pos + 100], row[32 + channel], header[4 + channel]]
        .into_iter()
        .find(|&v| v != 0)?;
    // No implicit current defaults when the unit lacks its own calibration.
    let selector = match current {
        255 => 0,
        1..=31 => current,
        _ => return None,
    };
    Some(Bank {
        brightness: row[pos],
        current: Some(selector),
    })
}

impl Calibration {
    /// Input starts at byte zero of the system head. Never scan for a lucky
    /// match, and never accept the AW99703 catalogue (items 16 and 17).
    pub fn parse(head: &[u8]) -> Option<Self> {
        let hw = head.get(1024 * 512..1024 * 512 + 64)?;
        if !hw.starts_with(b"HW CONFIG ")
            || hw[15] < 45
            || [hw[16], hw[43], hw[57], hw[58], hw[60]] != [101, 10, 0, 1, 1]
        {
            return None;
        }
        let fw = head.get(SLOT..(1286 * 512))?;
        if !fw.starts_with(b"{NTXFW-->\0") {
            return None;
        }
        let mut items = &fw[52..];
        let (mut header, mut table) = (None, None);
        for _ in 0..u16::from_le_bytes([fw[46], fw[47]]) {
            let item = items.get(..56)?;
            if item[..12] != [255, 252, 92, 197, 92, 197, 207, 255, 120, 86, 52, 18] {
                return None;
            }
            let size = u32::from_le_bytes(item[16..20].try_into().ok()?) as usize;
            items = items.get(56..)?;
            let data = items.get(..size)?;
            match u16::from_le_bytes([item[12], item[13]]) {
                6 if header.is_none() && size == 16 => header = Some(data),
                7 if table.is_none() => table = Some(data),
                6 | 7 => return None,
                _ => {}
            }
            items = &items[size..];
        }
        let (hdr, data) = (header?, table?);
        let count = u32::from_le_bytes(hdr[..4].try_into().ok()?) as usize;
        if count < 3 || count.checked_mul(ROW)? != data.len() {
            return None;
        }
        let mut rows = Vec::with_capacity(count);
        for row in data.chunks_exact(ROW) {
            let mut values = [Light::default(); 100];
            for (p, light) in values.iter_mut().enumerate() {
                light.warm = bank(row, hdr, 0, p)?;
                light.cool = bank(row, hdr, 1, p)?;
            }
            rows.push(values);
        }
        // Infer direction from the measured extrema. The manually centred
        // samples must share a row, but need not be the exact middle row.
        let warm_first = rows[0][99].codes() == (246, 0);
        if warm_first {
            rows.reverse();
        }
        let cold = rows.first()?;
        let warm = rows.last()?;
        for (i, a, b) in [(19, 148, 149), (49, 194, 194), (99, 246, 246)] {
            if cold[i].codes() != (0, b) || warm[i].codes() != (a, 0) {
                return None;
            }
        }
        let table = Self { rows, warm_first };
        (table.centre_candidates() > 0).then_some(table)
    }

    /// Compare all stock points with the pinned driver’s fixed 0x1f
    /// selectors and its cutoff below code four. No raw calibration output.
    pub fn mainline_differences(&self) -> (usize, usize, usize) {
        let mut current = 0;
        let mut cutoff = 0;
        for light in self.rows.iter().flatten() {
            for bank in [light.warm, light.cool] {
                current += usize::from(bank.current != Some(31));
                cutoff += usize::from(bank.current.is_some() && bank.brightness < 4);
            }
        }
        (self.rows.len(), current, cutoff)
    }

    /// Number of catalogue rows consistent with BOTH visual centre samples.
    /// Do not treat either sample as a measurement of the slider position.
    pub fn centre_candidates(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r[49].codes() == (168, 169) && r[99].codes() == (220, 221))
            .count()
    }

    /// Vendor color is a raw row number, not a warmth percentage.
    pub fn raw_color(&self, warmth: u8) -> Option<usize> {
        if warmth > 100 {
            return None;
        }
        let max = self.rows.len() - 1;
        let row = (usize::from(warmth) * max + 50) / 100;
        Some(if self.warm_first { max - row } else { row })
    }

    /// Nearest discrete stock colour. No interpolation of current or codes.
    pub fn lookup(&self, percent: u8, warmth: u8) -> Option<Light> {
        if percent > 100 || warmth > 100 {
            return None;
        }
        if percent == 0 {
            return Some(Light::default());
        }
        let row = (usize::from(warmth) * (self.rows.len() - 1) + 50) / 100;
        Some(self.rows[row][usize::from(percent) - 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(reversed: bool) -> Vec<u8> {
        let mut head = vec![0; 1286 * 512];
        let hw = &mut head[1024 * 512..];
        hw[..16].copy_from_slice(b"HW CONFIG v3.0\0E");
        hw[16] = 101;
        hw[43] = 10;
        hw[58] = 1;
        hw[60] = 1;
        let fw = &mut head[SLOT..];
        fw[..10].copy_from_slice(b"{NTXFW-->\0");
        fw[46] = 2;
        let mut pos = 52;
        for (kind, size) in [(6u8, 16usize), (7, ROW * 5)] {
            fw[pos..pos + 12]
                .copy_from_slice(&[255, 252, 92, 197, 92, 197, 207, 255, 120, 86, 52, 18]);
            fw[pos + 12] = kind;
            fw[pos + 16..pos + 20].copy_from_slice(&(size as u32).to_le_bytes());
            pos += 56;
            if kind == 6 {
                fw[pos] = 5;
                fw[pos + 4] = 3;
                fw[pos + 5] = 6;
                pos += size;
            }
        }
        for (row, p, a, b) in [
            (0, 20, 0, 149),
            (4, 20, 148, 0),
            (0, 50, 0, 194),
            (4, 50, 194, 0),
            (0, 100, 0, 246),
            (4, 100, 246, 0),
            (3, 50, 168, 169),
            (3, 100, 220, 221),
        ] {
            let base = pos + (if reversed { 4 - row } else { row }) * ROW;
            fw[base + 35 + p] = a;
            fw[base + 235 + p] = b;
            fw[base + 135 + p] = 255;
            fw[base + 33] = 5;
        }
        head
    }

    #[test]
    fn both_directions_and_noncentral_neutral() {
        for reversed in [false, true] {
            let c = Calibration::parse(&fixture(reversed)).unwrap();
            assert_eq!(c.centre_candidates(), 1);
            for w in 0..=100 {
                let row = (usize::from(w) * 4 + 50) / 100;
                assert_eq!(c.raw_color(w), Some(if reversed { 4 - row } else { row }));
            }
            assert_eq!(c.raw_color(101), None);
            assert_eq!(c.mainline_differences(), (5, 1000, 990));
            assert_eq!(c.lookup(0, 50), Some(Light::default()));
            assert_eq!(c.lookup(20, 0).unwrap().codes(), (0, 149));
            assert_eq!(c.lookup(20, 100).unwrap().codes(), (148, 0));
            let neutral = c.lookup(50, 75).unwrap();
            assert_eq!(neutral.codes(), (168, 169));
            assert_eq!(neutral.warm.current, Some(0));
            assert_eq!(neutral.cool.current, Some(5));
            assert_eq!(c.lookup(100, 75).unwrap().codes(), (220, 221));
            assert!(c.lookup(101, 0).is_none());
        }
    }

    #[test]
    fn rejects_damage_foreign_unit_and_missing_current() {
        let head = fixture(false);
        for offset in [
            1024 * 512 + 60,
            SLOT,
            SLOT + 52,
            SLOT + 52 + 12,
            SLOT + 52 + 56 + 4,
            SLOT + 52 + 56 + 16 + 16,
            SLOT + 180 + 235 + 20,
        ] {
            let mut bad = head.clone();
            bad[offset] = 0;
            assert!(Calibration::parse(&bad).is_none(), "offset {offset}");
        }
        assert!(Calibration::parse(&head[..SLOT + 60]).is_none());
    }
}
