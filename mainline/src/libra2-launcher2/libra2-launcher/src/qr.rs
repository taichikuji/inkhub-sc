//! A QR code, small enough to be read and large enough to be pointed at.
//!
//! # Why this is here and not a crate
//!
//! The rule for this repository is to use what exists rather than rebuild it,
//! and that rule was applied before this file was written. Nothing QR shaped
//! is vendored: `Cargo.lock` carries no encoder, and the launcher's whole
//! dependency list is Slint, libc, vt100 and serde_json, every one of them
//! there for a reason written down in `Cargo.toml`. Adding a crate to draw one
//! twenty-five by twenty-five grid of squares, on a build that passes
//! `--locked` and cross-compiles offline, buys less than it costs.
//!
//! So this is a QR encoder cut to exactly what the Connect over Wi-Fi page
//! needs and no further:
//!
//!   - **byte mode only.** The thing encoded is `http://192.168.1.34/`, which
//!     is ASCII with a colon and two slashes in it. Alphanumeric mode has no
//!     lower case, numeric mode has no letters, and kanji mode is not a
//!     question this device asks.
//!   - **versions 1 to 4**, which is 21 to 33 modules square and up to 62
//!     bytes of payload. The longest address this page can ever show is
//!     `http://255.255.255.255/`, twenty-three bytes, which is a version 2.
//!     The three versions either side of it are here so that the module is
//!     not a special case of one number.
//!   - **error correction level M**, about fifteen per cent recoverable. That
//!     is the level every phone camera is tuned against and it is what a code
//!     printed on e-ink at four hundred pixels square wants: L would be
//!     smaller and less forgiving of a partial refresh, Q and H would be
//!     denser for nothing.
//!
//! Anything longer than a version 4 at level M is refused with a sentence
//! rather than silently promoted to a bigger code, because the caller here has
//! one kind of string and a longer one would mean something has gone wrong
//! upstream.
//!
//! # What is implemented, in the order the standard does it
//!
//! ISO/IEC 18004: the bit stream (mode, count, data, terminator, pad), the
//! Reed-Solomon block over GF(256), the function patterns, the zig-zag
//! placement, the eight data masks scored by the four penalty rules, and the
//! BCH(15,5) format information written twice. There is no version
//! information block, because that is versions 7 and up.
//!
//! # How it is known to be right
//!
//! By comparison with an encoder written by somebody else. The tests at the
//! foot of this file hold the whole finished matrix - every module of it,
//! mask included - against reference codes produced by Nayuki's qrcodegen,
//! the reference implementation, for six strings across all four versions and
//! four different chosen masks. A mask is chosen by scoring, so a matrix that
//! agrees module for module is an agreement about the bit stream, the
//! Reed-Solomon, the function patterns, the placement, all four penalty rules
//! and the format bits at once. The Reed-Solomon step is also held against
//! the worked example in the standard's own annex, which is a known answer
//! that predates every implementation of it.

/// The four light modules that must surround a code for a camera to find it.
///
/// Part of the picture rather than something the page is asked to leave room
/// for: [`image`] paints them, so what the caller receives is a code that can
/// be put down anywhere.
pub const QUIET: usize = 4;

/// The largest payload this module will encode: version 4 at level M.
pub const MAX_BYTES: usize = 62;

/// A finished code: a square of dark and light modules.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Code {
    /// Modules a side, not counting the quiet zone. 21, 25, 29 or 33.
    size: usize,
    /// The version, 1 to 4. There is no accessor for this and none for the
    /// mask below: nothing outside this module has a use for either, and the
    /// tests that DO read them are in this module and read the fields. A pair
    /// of getters nobody calls is dead code that reads as an interface.
    version: usize,
    /// The mask the penalty rules chose, 0 to 7.
    mask: usize,
    /// Row major, `size * size` of them.
    modules: Vec<bool>,
}

impl Code {
    pub fn size(&self) -> usize {
        self.size
    }

    /// Is the module at row `r`, column `c` dark? Anything outside is light,
    /// which is what makes the quiet zone free.
    pub fn dark(&self, r: usize, c: usize) -> bool {
        if r >= self.size || c >= self.size {
            return false;
        }
        self.modules[r * self.size + c]
    }
}

// ------------------------------------------------------------------ the table
//
// Everything version dependent, for level M only. Four rows, and the standard
// is the authority for every number in them.
//
//   data      data codewords in the whole code
//   ec        error correction codewords PER BLOCK
//   blocks    how many blocks the data is cut into
//   align     the alignment pattern's centre, or 0 for a version 1
//
// A version 4 is the only one of the four that is two blocks, which is why it
// is in this table at all: it is the case that exercises the interleave.
struct Spec {
    data: usize,
    ec: usize,
    blocks: usize,
    align: usize,
}

const SPECS: [Spec; 4] = [
    Spec { data: 16, ec: 10, blocks: 1, align: 0 },
    Spec { data: 28, ec: 16, blocks: 1, align: 18 },
    Spec { data: 44, ec: 26, blocks: 1, align: 22 },
    Spec { data: 64, ec: 18, blocks: 2, align: 26 },
];

fn spec(version: usize) -> &'static Spec {
    &SPECS[version - 1]
}

/// Modules a side for a version: 21, 25, 29, 33.
fn side(version: usize) -> usize {
    17 + 4 * version
}

/// The smallest version that will carry `len` bytes at level M.
///
/// Two codewords go on the front of every payload - four bits of mode and
/// eight bits of character count is twelve bits, which rounds to two whole
/// codewords once the terminator and the pad to a byte boundary are counted -
/// so the capacity of a version is its data codewords less two.
fn version_for(len: usize) -> Option<usize> {
    (1..=4).find(|v| spec(*v).data >= len + 2)
}

// ------------------------------------------------------------------- GF(256)
//
// The field the Reed-Solomon works in: bytes, with 0x11D as the primitive
// polynomial, which is the one the standard names. The two tables are built
// once per encode; that is 256 iterations of a shift and an exclusive or, and
// this runs when a settings page is opened.

struct Gf {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Gf {
    fn new() -> Gf {
        let mut gf = Gf { exp: [0; 512], log: [0; 256] };
        let mut x: u16 = 1;
        for i in 0..255 {
            gf.exp[i] = x as u8;
            gf.log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= 0x11D;
            }
        }
        // The second half is the first repeated, so a product of two logs can
        // be looked up without taking a remainder.
        for i in 255..512 {
            gf.exp[i] = gf.exp[i - 255];
        }
        gf
    }

    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            return 0;
        }
        self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
    }
}

/// The generator polynomial for `n` error correction codewords.
///
/// The product of (x - 2^0)(x - 2^1)...(x - 2^(n-1)) in this field, built up
/// one root at a time. Coefficients are highest power first, and the leading
/// one is always 1 and is carried.
fn generator(gf: &Gf, n: usize) -> Vec<u8> {
    let mut poly = vec![1u8];
    for i in 0..n {
        // Multiply by (x - 2^i), which in this field is (x + 2^i).
        let root = gf.exp[i];
        let mut next = vec![0u8; poly.len() + 1];
        for (j, c) in poly.iter().enumerate() {
            next[j] ^= *c;
            next[j + 1] ^= gf.mul(*c, root);
        }
        poly = next;
    }
    poly
}

/// The `n` error correction codewords for one block of data.
///
/// Polynomial long division of the data, shifted up by `n`, by the generator.
/// The remainder is the answer.
pub fn ec_codewords(data: &[u8], n: usize) -> Vec<u8> {
    let gf = Gf::new();
    let gen = generator(&gf, n);
    let mut rem = vec![0u8; data.len() + n];
    rem[..data.len()].copy_from_slice(data);
    for i in 0..data.len() {
        let factor = rem[i];
        if factor == 0 {
            continue;
        }
        for (j, g) in gen.iter().enumerate() {
            rem[i + j] ^= gf.mul(*g, factor);
        }
    }
    rem[data.len()..].to_vec()
}

// -------------------------------------------------------------- the bit stream

/// Bits, most significant first, the order the standard writes them in.
struct Bits {
    bits: Vec<bool>,
}

impl Bits {
    fn new() -> Bits {
        Bits { bits: Vec::new() }
    }

    fn push(&mut self, value: u32, width: usize) {
        for i in (0..width).rev() {
            self.bits.push((value >> i) & 1 == 1);
        }
    }

    fn len(&self) -> usize {
        self.bits.len()
    }
}

/// The data codewords for `text` at `version`, padded to that version's count.
fn codewords(text: &[u8], version: usize) -> Vec<u8> {
    let want = spec(version).data;
    let mut bits = Bits::new();
    // 0100 is byte mode. The character count is eight bits wide for every
    // version from 1 to 9, which is every version this module has.
    bits.push(0b0100, 4);
    bits.push(text.len() as u32, 8);
    for b in text {
        bits.push(*b as u32, 8);
    }
    // The terminator is up to four zero bits, and fewer when the code is
    // nearly full.
    let room = want * 8 - bits.len();
    bits.push(0, room.min(4));
    // Then to a whole codeword.
    let stray = bits.len() % 8;
    if stray != 0 {
        bits.push(0, 8 - stray);
    }

    let mut out = Vec::with_capacity(want);
    for chunk in bits.bits.chunks(8) {
        let mut byte = 0u8;
        for (i, bit) in chunk.iter().enumerate() {
            if *bit {
                byte |= 1 << (7 - i);
            }
        }
        out.push(byte);
    }
    // And the two pad codewords, alternating, until the version is full.
    let pad = [0xECu8, 0x11u8];
    let mut i = 0;
    while out.len() < want {
        out.push(pad[i % 2]);
        i += 1;
    }
    out
}

/// The whole message: data blocks and error correction blocks, interleaved.
///
/// With one block there is nothing to interleave and this is the data followed
/// by its check bytes, which is versions 1 to 3. A version 4 at level M is two
/// blocks of equal length, so the codewords come out one from each block in
/// turn, the data first and then the correction.
fn message(text: &[u8], version: usize) -> Vec<u8> {
    let s = spec(version);
    let data = codewords(text, version);
    let per = data.len() / s.blocks;
    let blocks: Vec<&[u8]> = data.chunks(per).collect();
    let ecs: Vec<Vec<u8>> = blocks.iter().map(|b| ec_codewords(b, s.ec)).collect();

    let mut out = Vec::with_capacity(data.len() + s.ec * s.blocks);
    for i in 0..per {
        for b in &blocks {
            out.push(b[i]);
        }
    }
    for i in 0..s.ec {
        for e in &ecs {
            out.push(e[i]);
        }
    }
    out
}

// --------------------------------------------------------- the function patterns

/// A grid under construction: the modules, and which of them are spoken for.
struct Grid {
    n: usize,
    dark: Vec<bool>,
    /// A function pattern or a reserved area. These are never masked and never
    /// carry data.
    fixed: Vec<bool>,
}

impl Grid {
    fn new(n: usize) -> Grid {
        Grid { n, dark: vec![false; n * n], fixed: vec![false; n * n] }
    }

    fn set(&mut self, r: usize, c: usize, dark: bool) {
        self.dark[r * self.n + c] = dark;
    }

    fn reserve(&mut self, r: usize, c: usize, dark: bool) {
        self.dark[r * self.n + c] = dark;
        self.fixed[r * self.n + c] = true;
    }

    fn is_dark(&self, r: usize, c: usize) -> bool {
        self.dark[r * self.n + c]
    }

    fn is_fixed(&self, r: usize, c: usize) -> bool {
        self.fixed[r * self.n + c]
    }

    /// One finder pattern and the light separator around it, with the top left
    /// corner of the seven by seven at (`r`, `c`).
    fn finder(&mut self, r: isize, c: isize) {
        for dr in -1isize..=7 {
            for dc in -1isize..=7 {
                let (rr, cc) = (r + dr, c + dc);
                if rr < 0 || cc < 0 || rr >= self.n as isize || cc >= self.n as isize {
                    continue;
                }
                // The seven by seven is a ring, a gap and a three by three
                // core; everything outside it in this window is the separator,
                // which is light.
                let inside = (0..7).contains(&dr) && (0..7).contains(&dc);
                let ring = dr == 0 || dr == 6 || dc == 0 || dc == 6;
                let core = (2..=4).contains(&dr) && (2..=4).contains(&dc);
                self.reserve(rr as usize, cc as usize, inside && (ring || core));
            }
        }
    }

    /// The five by five alignment pattern centred at (`r`, `c`).
    fn alignment(&mut self, r: usize, c: usize) {
        for dr in -2isize..=2 {
            for dc in -2isize..=2 {
                let dark = dr.abs() == 2 || dc.abs() == 2 || (dr == 0 && dc == 0);
                self.reserve((r as isize + dr) as usize, (c as isize + dc) as usize, dark);
            }
        }
    }
}

/// Everything that is not data: finders, separators, timing, the alignment
/// pattern, the dark module and the two format information areas.
///
/// The format areas are reserved light here and written for real once the mask
/// has been chosen, because the format bits say which mask it was.
fn function_patterns(version: usize) -> Grid {
    let n = side(version);
    let mut g = Grid::new(n);

    g.finder(0, 0);
    g.finder(0, n as isize - 7);
    g.finder(n as isize - 7, 0);

    // The two timing lines, alternating from the finders inwards. Row 6 and
    // column 6, between the separators.
    for i in 8..n - 8 {
        let dark = i % 2 == 0;
        g.reserve(6, i, dark);
        g.reserve(i, 6, dark);
    }

    // One alignment pattern, at the far corner. The other three positions the
    // coordinate list would give for these versions all land on a finder, so
    // there is nothing to skip and nothing to decide.
    let a = spec(version).align;
    if a != 0 {
        g.alignment(a, a);
    }

    // The dark module. Always at (4 * version + 9, 8), which is eight rows up
    // from the bottom, and it is the one module in a QR code that is dark
    // whatever the content.
    g.reserve(4 * version + 9, 8, true);

    // The two format information areas, held light for now.
    for (r, c) in format_positions(n) {
        g.reserve(r, c, false);
    }

    g
}

/// Where the fifteen format bits go, twice, in bit order.
///
/// The first copy wraps the top left finder; the second is split between the
/// column under the top left finder and the row beside the top right one. The
/// order is the standard's, least significant bit first, and the two copies
/// are returned as one list of thirty positions so that reserving them and
/// writing them cannot disagree.
fn format_positions(n: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(30);
    for i in 0..15 {
        out.push(match i {
            0..=5 => (i, 8),
            6 => (7, 8),
            7 => (8, 8),
            8 => (8, 7),
            _ => (8, 14 - i),
        });
    }
    for i in 0..15 {
        out.push(if i < 8 { (8, n - 1 - i) } else { (n - 15 + i, 8) });
    }
    out
}

/// The fifteen bit format value for level M and this mask.
///
/// Five data bits - two for the level, three for the mask - extended by a
/// BCH(15,5) remainder and then exclusive-ored with the standard's own
/// constant, which is what stops an all-zero format from reading as a valid
/// one.
fn format_bits(mask: usize) -> u32 {
    // 00 is level M in the format field. It is not the same numbering the rest
    // of the standard uses for levels, which is a trap worth naming: L is 01,
    // M is 00, Q is 11 and H is 10.
    let data = (0b00u32 << 3) | mask as u32;
    let mut rem = data << 10;
    for i in (0..5).rev() {
        if rem & (1 << (i + 10)) != 0 {
            rem ^= 0b10100110111 << i;
        }
    }
    ((data << 10) | rem) ^ 0b101010000010010
}

// ----------------------------------------------------------------- placement

/// Lay the message into the grid, up and down two columns at a time from the
/// bottom right corner, stepping over everything already spoken for.
fn place(g: &mut Grid, message: &[u8]) {
    let n = g.n;
    let mut bit = 0usize;
    let total = message.len() * 8;
    let mut next = |g: &mut Grid, r: usize, c: usize| {
        // Past the end of the message is a light module. Versions 2 and up
        // have seven remainder bits that belong to no codeword, and this is
        // where they come from.
        let dark = bit < total && (message[bit / 8] >> (7 - bit % 8)) & 1 == 1;
        g.set(r, c, dark);
        bit += 1;
    };

    let mut col = n as isize - 1;
    let mut upward = true;
    while col > 0 {
        // Column 6 is the vertical timing line. The whole pair of columns
        // shifts left by one when it is reached rather than being split.
        if col == 6 {
            col -= 1;
        }
        for i in 0..n {
            let r = if upward { n - 1 - i } else { i };
            for c in [col, col - 1] {
                let c = c as usize;
                if !g.is_fixed(r, c) {
                    next(g, r, c);
                }
            }
        }
        upward = !upward;
        col -= 2;
    }
}

/// Is this module flipped by mask `m`?
fn masked(m: usize, r: usize, c: usize) -> bool {
    let (i, j) = (r, c);
    match m {
        0 => (i + j) % 2 == 0,
        1 => i % 2 == 0,
        2 => j % 3 == 0,
        3 => (i + j) % 3 == 0,
        4 => (i / 2 + j / 3) % 2 == 0,
        5 => (i * j) % 2 + (i * j) % 3 == 0,
        6 => ((i * j) % 2 + (i * j) % 3) % 2 == 0,
        7 => ((i + j) % 2 + (i * j) % 3) % 2 == 0,
        _ => unreachable!("there are eight masks and this is mask {m}"),
    }
}

/// One line of the symbol, walked once for rules 1 and 3.
///
/// # Why the two rules share a walk
///
/// They are the same walk. Rule 1 counts how long each run of one colour is,
/// and rule 3 asks whether the runs either side of a light run make the
/// finder's own 1:1:3:1:1 shape. Reading a row twice to ask two questions
/// about its runs would be two chances to disagree about where a run ended.
///
/// # The border is light
///
/// The quiet zone is four light modules on every side, and a finder-like
/// pattern that sits against the edge of the symbol has that light area
/// whether or not the symbol carries it. So the run before the first module
/// and the run after the last are both extended by a whole symbol width,
/// which is more than the four the rule asks for.
///
/// # It can count twice
///
/// A core with four light modules before it AND four after it is counted
/// twice, once for each side, which is what "preceded or followed" comes to
/// when both are true. It is worth eighty because it is worth avoiding twice
/// as much: it looks like a finder from either direction.
///
/// Returns the rule 1 points and the rule 3 points for this line.
fn line_penalty(line: &[bool], size: usize) -> (usize, usize) {
    let mut n1 = 0usize;
    let mut n3 = 0usize;
    // The seven most recent run lengths, newest first. Light and dark
    // alternate, so `history[1]` being a dark run is what `count_finders`
    // rests on, and it is why that is only asked after a LIGHT run has gone
    // on.
    let mut history = [0usize; 7];
    let mut dark = false;
    let mut run = 0usize;

    for module in line.iter().copied() {
        if module == dark {
            run += 1;
            if run == 5 {
                n1 += 3;
            } else if run > 5 {
                n1 += 1;
            }
        } else {
            add_run(run, &mut history, size);
            if !dark {
                n3 += count_finders(&history) * 40;
            }
            dark = module;
            run = 1;
        }
    }
    // The end of the line, and the light border after it.
    if dark {
        add_run(run, &mut history, size);
        run = 0;
    }
    run += size;
    add_run(run, &mut history, size);
    n3 += count_finders(&history) * 40;
    (n1, n3)
}

/// Push one run length onto the history, the oldest off the end.
///
/// The very first run pushed is extended by a whole symbol width, which is the
/// light border before the line starts. `history[0]` being zero is what says
/// nothing has been pushed yet: a run of length zero is never pushed
/// otherwise, because the border is added to it.
fn add_run(run: usize, history: &mut [usize; 7], size: usize) {
    let run = if history[0] == 0 { run + size } else { run };
    for i in (1..7).rev() {
        history[i] = history[i - 1];
    }
    history[0] = run;
}

/// How many finder-like patterns the last seven runs hold: 0, 1 or 2.
///
/// Only meaningful straight after a light run has gone on, which is the only
/// place it is called from. The five runs in the middle are the pattern -
/// dark, light, dark, light, dark in the ratio 1:1:3:1:1 - and the two on the
/// outside are the light areas the rule asks for.
fn count_finders(history: &[usize; 7]) -> usize {
    let n = history[1];
    let core = n > 0
        && history[2] == n
        && history[4] == n
        && history[5] == n
        && history[3] == n * 3;
    if !core {
        return 0;
    }
    usize::from(history[0] >= n * 4 && history[6] >= n)
        + usize::from(history[6] >= n * 4 && history[0] >= n)
}

/// The standard's four penalty rules, added up. Lower is better.
///
/// The whole symbol is scored, function patterns and format bits included:
/// they are part of what a decoder looks at, and the three finders alone are
/// most of rule 3's points in every code ever made.
fn penalty(g: &Grid) -> usize {
    let n = g.n;
    let mut score = 0usize;

    // Rules 1 and 3, once along every row and once down every column.
    let mut line = vec![false; n];
    for outer in 0..n {
        for horizontal in [true, false] {
            for (i, v) in line.iter_mut().enumerate() {
                *v = if horizontal { g.is_dark(outer, i) } else { g.is_dark(i, outer) };
            }
            let (n1, n3) = line_penalty(&line, n);
            score += n1 + n3;
        }
    }

    // Rule 2: every two by two block all of one colour, three points each.
    for r in 0..n - 1 {
        for c in 0..n - 1 {
            let v = g.is_dark(r, c);
            if v == g.is_dark(r, c + 1) && v == g.is_dark(r + 1, c) && v == g.is_dark(r + 1, c + 1)
            {
                score += 3;
            }
        }
    }

    // Rule 4: how far the proportion of dark modules is from half, in steps of
    // five per cent, ten points a step.
    //
    // The smallest k with (45 - 5k) per cent <= dark/total <= (55 + 5k) per
    // cent, which is what the rule's table means, done in whole numbers: no
    // percentage is rounded on the way, so nothing lands on the wrong side of
    // a step for want of a decimal place. A symbol is an odd number of modules
    // square, so the proportion is never exactly a half and k is never below
    // zero.
    let dark = g.dark.iter().filter(|d| **d).count();
    let total = n * n;
    let k = (dark * 20).abs_diff(total * 10).div_ceil(total) - 1;
    score += k * 10;

    score
}

/// Write the format bits for `mask` into both copies.
fn write_format(g: &mut Grid, mask: usize) {
    let value = format_bits(mask);
    let places = format_positions(g.n);
    for (i, (r, c)) in places.into_iter().enumerate() {
        let bit = i % 15;
        g.reserve(r, c, (value >> bit) & 1 == 1);
    }
}

/// Encode `text` as a QR code at level M.
///
/// Fails with a sentence when the text will not fit in a version 4, which for
/// this launcher means something has handed this module a string it was not
/// written for.
pub fn encode(text: &str) -> Result<Code, String> {
    let bytes = text.as_bytes();
    let version = version_for(bytes.len()).ok_or_else(|| {
        format!(
            "{} bytes will not fit in a version 4 QR code at level M, which holds {}",
            bytes.len(),
            MAX_BYTES
        )
    })?;
    let msg = message(bytes, version);

    let base = function_patterns(version);
    let mut laid = Grid { n: base.n, dark: base.dark.clone(), fixed: base.fixed.clone() };
    place(&mut laid, &msg);

    // Every mask is applied, scored and thrown away but the best. Eight
    // copies of a thirty-three square grid is nine kilobytes of bool and this
    // runs once when a page opens.
    let mut best: Option<(usize, usize, Grid)> = None;
    for m in 0..8 {
        let mut g = Grid { n: laid.n, dark: laid.dark.clone(), fixed: laid.fixed.clone() };
        for r in 0..g.n {
            for c in 0..g.n {
                if !g.is_fixed(r, c) && masked(m, r, c) {
                    let was = g.is_dark(r, c);
                    g.set(r, c, !was);
                }
            }
        }
        // THE FORMAT BITS GO IN BEFORE THE SCORE. They say which mask this
        // is, so every candidate carries its own fifteen, twice over; and
        // they are thirty modules of the symbol, which is enough to end a run
        // or to make one and so to change which mask wins.
        write_format(&mut g, m);
        let score = penalty(&g);
        // Strictly better, so a tie keeps the lower numbered mask, which is
        // what the standard says and what every other encoder does.
        if best.as_ref().is_none_or(|(b, _, _)| score < *b) {
            best = Some((score, m, g));
        }
    }
    let (_, mask, g) = best.expect("eight masks were scored");
    Ok(Code { size: g.n, version, mask, modules: g.dark })
}

// --------------------------------------------------------------- on the glass

/// The code as a picture: ink squares on paper, at a whole number of pixels
/// each.
///
/// `scale` is how many device pixels one module is, and every module is
/// exactly that many, so nothing here is ever resampled: the picture is handed
/// to Slint at the size it will be drawn and the renderer blits it. That is
/// what a QR code on e-ink needs. A code scaled to a fractional module size
/// comes out with grey edges, and grey on this panel is a dither pattern,
/// which is the one thing a camera reading a code must not be shown.
///
/// The quiet zone is painted, so the returned picture can be put down on any
/// ground and still be a code.
pub fn image(code: &Code, scale: u32) -> slint::Image {
    let modules = code.size() + 2 * QUIET;
    let side = modules as u32 * scale;
    let mut buf = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(side, side);
    let w = side as usize;
    let px = buf.make_mut_slice();
    for p in px.iter_mut() {
        *p = slint::Rgb8Pixel { r: 255, g: 255, b: 255 };
    }
    for r in 0..code.size() {
        for c in 0..code.size() {
            if !code.dark(r, c) {
                continue;
            }
            let y0 = (r + QUIET) as u32 * scale;
            let x0 = (c + QUIET) as u32 * scale;
            for y in y0..y0 + scale {
                for x in x0..x0 + scale {
                    px[y as usize * w + x as usize] = slint::Rgb8Pixel { r: 0, g: 0, b: 0 };
                }
            }
        }
    }
    slint::Image::from_rgb8(buf)
}

/// How many pixels a module may be if the whole code, quiet zone included, is
/// to sit inside a box `box_px` wide.
///
/// At least one, so a box too small for the code gives a small code rather
/// than a zero sized picture that Slint would refuse.
pub fn scale_for(code: &Code, box_px: u32) -> u32 {
    let modules = (code.size() + 2 * QUIET) as u32;
    (box_px / modules).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The six reference codes, produced by Nayuki's qrcodegen 1.8.0 with
    ///
    /// ```text
    ///     QrCode.encode_segments([QrSegment.make_bytes(text.encode())],
    ///                            QrCode.Ecc.MEDIUM, V, V, -1, False)
    /// ```
    ///
    /// and printed row by row, a 1 for a dark module. They are here as text
    /// rather than in a fixture file because they are the answer this module
    /// is checked against, and an answer that can be read beside the code it
    /// checks is an answer somebody will notice going stale.
    ///
    /// Between them they cover all four versions, both block layouts and four
    /// of the eight masks.
    ///
    /// WHY THAT IMPLEMENTATION. It is the reference one - the project every
    /// other encoder is checked against - and it was not the first tried.
    /// segno 1.6.6 was, and it disagreed: `write_padding_bits` pads with
    /// `8 - (length % 8)` bits, which is a whole spare codeword when the
    /// stream already ends on a codeword boundary, and in byte mode it always
    /// does (four bits of mode plus eight of count plus a four bit terminator
    /// is two whole codewords, whatever the payload). Its codes decode, so
    /// nothing is broken there; they are simply not the bytes the standard's
    /// section 7.4.10 asks for - "if the bit stream length is such that it
    /// does NOT end at a codeword boundary" - and so not an answer to check
    /// against. Finding that out is what the comparison was for.
    const REFERENCE: &[(&str, usize, usize, &str)] = &[
        (
            "AB",
            1,
            2,
            "111111100001101111111\
             100000100001001000001\
             101110101111101011101\
             101110101011101011101\
             101110101111101011101\
             100000101110101000001\
             111111101010101111111\
             000000001001100000000\
             101111100010101111100\
             001011000000100100100\
             001011101101010010010\
             110111000110000110110\
             101011110111010010100\
             000000001101111001000\
             111111100110101100010\
             100000101001111001001\
             101110101110100100100\
             101110101110100100100\
             101110101011010011100\
             100000100010000110100\
             111111101001010011110",
        ),
        (
            "http://192.168.1.34/",
            2,
            5,
            "1111111001001100101111111\
             1000001010101100001000001\
             1011101010001010101011101\
             1011101010011111101011101\
             1011101001100010001011101\
             1000001000001010101000001\
             1111111010101010101111111\
             0000000010000000000000000\
             1000001011111101111001110\
             0001110101000111110011110\
             0100001100101111001101011\
             1110110010111011100011001\
             1101011011000110111000001\
             1010110110101101000000010\
             1011111001100111010101011\
             1001110011001110100010101\
             1010101110101010111110100\
             0000000010000001100010100\
             1111111000101110101011001\
             1000001000010010100010001\
             1011101001110001111111111\
             1011101001001100001101011\
             1011101001100110010000101\
             1000001000101101101110001\
             1111111011011101101001001",
        ),
        (
            "http://255.255.255.255/",
            2,
            2,
            "1111111001110010001111111\
             1000001000110011101000001\
             1011101010000011101011101\
             1011101010000101101011101\
             1011101011010100001011101\
             1000001010001111001000001\
             1111111010101010101111111\
             0000000011110000000000000\
             1011111001011101101111100\
             1001110001111010010000010\
             1011111100100101011101011\
             0100000101110000111100001\
             0110011010011100001110111\
             1111010100100010000001010\
             1010011100111011110011011\
             1000100010110011100001001\
             1011011001010101111110100\
             0000000011101010100011100\
             1111111000000010101011111\
             1000001010001011100011010\
             1011101011101101111111111\
             1011101011000100001110111\
             1011101010111110010000101\
             1000001001010010101111001\
             1111111010011001000111111",
        ),
        (
            "http://10.0.0.1/",
            2,
            1,
            "1111111010110111001111111\
             1000001001111001001000001\
             1011101011111100001011101\
             1011101000100001001011101\
             1011101000001001101011101\
             1000001010111110101000001\
             1111111010101010101111111\
             0000000001011101100000000\
             1010001100111100100100101\
             1011010011010001001001011\
             0001111001001111000111101\
             1101110101010010001001000\
             1100111011000111011000001\
             0001000010000111011000011\
             1110111010110001111011101\
             0000110111000101100000000\
             1101111111111100111110010\
             0000000010001000100010101\
             1111111011001110101011001\
             1000001000011010100010000\
             1011101001000111111111011\
             1011101001000110000111110\
             1011101010110001110110011\
             1000001001100101111110000\
             1111111011011101110001001",
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            3,
            0,
            "11111110000011010101001111111\
             10000010110001010101001000001\
             10111010011100101010101011101\
             10111010011100101010101011101\
             10111010100111010101001011101\
             10000010001001010101001000001\
             11111110101010101010101111111\
             00000000001101010101000000000\
             10101010011101010101000010010\
             10000100100000101010101001101\
             00101010111110101010100010111\
             01000101110001010101010110010\
             10010010101101010101011101000\
             10100001101010101010101001101\
             00011011100110101010100010111\
             10100001101011010101010110010\
             00000111011100110101011101000\
             00101101100110001010101001101\
             10111011110001001010100010111\
             01010001111110010101010110010\
             10110110101110010101111111000\
             00000000111011001010100011101\
             11111110011110101011101010111\
             10000010001001110100100010010\
             10111010100010110100111111000\
             10111010011000101011000011111\
             10111010111011101010010110101\
             10000010011111010100111100010\
             11111110111010110101101001011",
        ),
        (
            "yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
            4,
            2,
            "111111100001011011011011001111111\
             100000100001011110101100001000001\
             101110101010110100000110101011101\
             101110101000001001011011001011101\
             101110101101010101011011001011101\
             100000101110100110101100001000001\
             111111101010101010101010101111111\
             000000001100001100000110100000000\
             101111100110011011011011001111100\
             110100000110101011011011011000011\
             010111110110000110101100001001110\
             010100010110001100000110110111110\
             100100111010000011011011010011001\
             111101001001101011011011011000011\
             110101101110010110101100001001110\
             001000000111100100000110110111110\
             100011111111110011011011010011001\
             111001000110001011011011011000011\
             100001110111000110101100001001110\
             000101000110001100000110110111110\
             111110111010110011011011010011001\
             101110010111001011011011011000011\
             101010100001110110101100001001110\
             100100001001001100000110110111100\
             100100100100110011011011111111011\
             000000001000100011011011100010011\
             111111100100000110101101101011110\
             100000101001101100000111100011110\
             101110101101010011011010111111001\
             101110101001101011011011110010011\
             101110101101000110101100011001100\
             100000100001111100000111001001100\
             111111101011000011011011110111010",
        ),
    ];

    /// Turn a reference string into rows of the right length.
    fn rows(flat: &str, n: usize) -> Vec<Vec<bool>> {
        let all: Vec<bool> = flat
            .chars()
            .filter(|c| *c == '0' || *c == '1')
            .map(|c| c == '1')
            .collect();
        assert_eq!(all.len(), n * n, "the reference is not {n} by {n}");
        all.chunks(n).map(|c| c.to_vec()).collect()
    }

    #[test]
    fn the_reed_solomon_is_the_standards_own_worked_example() {
        // ISO/IEC 18004 annex I: the sixteen data codewords for "01234567" in
        // a version 1 at level M, and the ten error correction codewords the
        // standard says they produce. A known answer that no implementation
        // of this can have influenced.
        let data: [u8; 16] = [
            0x10, 0x20, 0x0C, 0x56, 0x61, 0x80, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11,
            0xEC, 0x11,
        ];
        assert_eq!(
            ec_codewords(&data, 10),
            vec![165, 36, 212, 193, 237, 54, 199, 135, 44, 85]
        );
    }

    #[test]
    fn a_version_is_chosen_by_what_will_fit_and_nothing_bigger() {
        assert_eq!(version_for(1), Some(1));
        assert_eq!(version_for(14), Some(1));
        assert_eq!(version_for(15), Some(2));
        assert_eq!(version_for(26), Some(2));
        assert_eq!(version_for(27), Some(3));
        assert_eq!(version_for(42), Some(3));
        assert_eq!(version_for(43), Some(4));
        assert_eq!(version_for(MAX_BYTES), Some(4));
        assert_eq!(version_for(MAX_BYTES + 1), None);
    }

    #[test]
    fn every_address_this_page_can_show_is_a_version_2() {
        // The shortest and the longest an IPv4 address makes. The page never
        // asks for anything else, and the code it draws is the same size
        // whatever the router handed out, which is why the picture on the
        // glass does not change size between two devices.
        for text in ["http://10.0.0.1/", "http://255.255.255.255/"] {
            let code = encode(text).expect("an address fits");
            assert_eq!(code.version, 2, "{text}");
            assert_eq!(code.size(), 25, "{text}");
        }
    }

    #[test]
    fn a_string_too_long_for_a_version_4_is_refused_with_a_reason() {
        let long = "x".repeat(MAX_BYTES + 1);
        let e = encode(&long).expect_err("63 bytes do not fit");
        assert!(e.contains("63 bytes"), "{e}");
        assert!(e.contains("version 4"), "{e}");
    }

    #[test]
    fn the_finished_matrix_is_an_independent_encoders_matrix() {
        for (text, version, mask, flat) in REFERENCE {
            let code = encode(text).expect("the reference strings all fit");
            assert_eq!(code.version, *version, "{text}: version");
            assert_eq!(code.mask, *mask, "{text}: the mask the penalty rules chose");
            let want = rows(flat, code.size());
            for (r, row) in want.iter().enumerate() {
                for (c, dark) in row.iter().enumerate() {
                    assert_eq!(
                        code.dark(r, c),
                        *dark,
                        "{text}: module at row {r} column {c}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_three_finders_and_the_dark_module_are_where_they_belong() {
        let code = encode("http://192.168.1.34/").expect("it fits");
        let n = code.size();
        // The middle of each finder is dark and the separator beside it is
        // light, which is the cheapest statement that the corners are corners.
        for (r, c) in [(3, 3), (3, n - 4), (n - 4, 3)] {
            assert!(code.dark(r, c), "the core of the finder at {r},{c}");
        }
        assert!(!code.dark(7, 7), "the separator inside the top left corner");
        // The one module that is dark in every QR code ever made.
        assert!(code.dark(n - 8, 8), "the dark module");
    }

    #[test]
    fn outside_the_code_is_quiet() {
        let code = encode("AB").expect("it fits");
        let n = code.size();
        assert!(!code.dark(n, 0));
        assert!(!code.dark(0, n));
        assert!(!code.dark(n * 2, n * 2));
    }

    #[test]
    fn the_format_bits_are_the_standards_own_fifteen() {
        // Level M with mask 0 is 101010000010010, which is the constant the
        // exclusive or uses, because the five data bits and their remainder
        // are all zero. Mask 5 is the one the address above chose.
        assert_eq!(format_bits(0), 0b101010000010010);
        assert_eq!(format_bits(5), 0b100000011001110);
    }

    #[test]
    fn a_module_is_a_whole_number_of_pixels_and_the_quiet_zone_is_painted() {
        let code = encode("http://192.168.1.34/").expect("it fits");
        let scale = scale_for(&code, 396);
        // 25 modules and eight of quiet zone is 33, and 396 over 33 is 12
        // exactly, which is why the box on the page is 396.
        assert_eq!(scale, 12);
        let img = image(&code, scale);
        assert_eq!(img.size().width, 396);
        assert_eq!(img.size().height, 396);
    }

    #[test]
    fn a_box_too_small_for_the_code_still_gives_a_picture() {
        let code = encode("AB").expect("it fits");
        assert_eq!(scale_for(&code, 4), 1);
        assert_eq!(image(&code, 1).size().width, 29);
    }
}
