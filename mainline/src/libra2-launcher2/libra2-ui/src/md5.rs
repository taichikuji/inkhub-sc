//! MD5, and the one sampled digest KOReader identifies a book by.
//!
//! # Why this file exists at all
//!
//! Round 30 puts this device on KOReader's own sync server, and that protocol
//! is MD5 twice over:
//!
//! - the key a reader authenticates with is `md5(password)`, sent as the
//!   `x-auth-key` header and as the `password` field of a registration
//!   (`plugins/kosync.koplugin/main.lua`, `local userkey = md5(password)`);
//! - the key a BOOK is filed under is `util.partialMD5`, a digest of twelve
//!   sampled kilobytes rather than of the whole file
//!   (`frontend/util.lua`).
//!
//! Both have to be computed here byte for byte the way KOReader computes them,
//! because the two programs have to agree about who a reader is and about
//! which book they are reading. There is no negotiation in that protocol and no
//! way to ask: a document key that differs by one bit is a different book, and
//! the failure is silent - two readers each syncing happily with nobody.
//!
//! # Why it is written out rather than pinned
//!
//! `docs/apps.md`'s rule is to take what exists rather than rebuild it, and
//! `libra2-ui/src/sha256.rs` already made this argument for the other digest: a
//! hash is a published table of constants and a fixed loop, it is checked
//! against the standard's own vectors, and a crate for it would be a build
//! dependency, a lock entry and a supply chain for sixty lines of arithmetic
//! that cannot drift. RFC 1321 carries seven test vectors and its own
//! reference implementation; [`tests`] holds all seven.
//!
//! MD5 IS NOT USED HERE FOR ANYTHING THAT HAS TO BE HARD TO FORGE. It is a
//! name for a password and a name for a book, chosen by the protocol on the
//! other end of the wire, and the alternative is not a better hash - it is not
//! talking to that server. Where this tree needs a digest of its own it uses
//! SHA-256 (`libra2-ui/src/sha256.rs`), and that has not changed.

use std::path::Path;

/// The four registers, as RFC 1321 section 3.3 initialises them.
const INIT: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];

/// The per-round left rotations, RFC 1321 section 3.4.
const SHIFTS: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, //
    5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, //
    4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, //
    6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

/// `floor(abs(sin(i + 1)) * 2^32)`, the table RFC 1321 section 3.4 prints.
const K: [u32; 64] = [
    0xd76a_a478, 0xe8c7_b756, 0x2420_70db, 0xc1bd_ceee, 0xf57c_0faf, 0x4787_c62a, 0xa830_4613,
    0xfd46_9501, 0x6980_98d8, 0x8b44_f7af, 0xffff_5bb1, 0x895c_d7be, 0x6b90_1122, 0xfd98_7193,
    0xa679_438e, 0x49b4_0821, 0xf61e_2562, 0xc040_b340, 0x265e_5a51, 0xe9b6_c7aa, 0xd62f_105d,
    0x0244_1453, 0xd8a1_e681, 0xe7d3_fbc8, 0x21e1_cde6, 0xc337_07d6, 0xf4d5_0d87, 0x455a_14ed,
    0xa9e3_e905, 0xfcef_a3f8, 0x676f_02d9, 0x8d2a_4c8a, 0xfffa_3942, 0x8771_f681, 0x6d9d_6122,
    0xfde5_380c, 0xa4be_ea44, 0x4bde_cfa9, 0xf6bb_4b60, 0xbebf_bc70, 0x289b_7ec6, 0xeaa1_27fa,
    0xd4ef_3085, 0x0488_1d05, 0xd9d4_d039, 0xe6db_99e5, 0x1fa2_7cf8, 0xc4ac_5665, 0xf429_2244,
    0x432a_ff97, 0xab94_23a7, 0xfc93_a039, 0x655b_59c3, 0x8f0c_cc92, 0xffef_f47d, 0x8584_5dd1,
    0x6fa8_7e4f, 0xfe2c_e6e0, 0xa301_4314, 0x4e08_11a1, 0xf753_7e82, 0xbd3a_f235, 0x2ad7_d2bb,
    0xeb86_d391,
];

/// A digest being built, so that a file can be fed in a piece at a time.
///
/// Kept rather than hidden behind a one-shot function because
/// [`partial_of_file`] genuinely needs it: KOReader's key is one digest over
/// twelve separate reads from twelve separate offsets, and building the
/// concatenation in memory first would be twelve kilobytes held for nothing.
#[derive(Clone, Debug)]
pub struct Md5 {
    state: [u32; 4],
    /// How many bytes have been fed in altogether. The length goes into the
    /// padding, so it is the whole message's and not this block's.
    len: u64,
    buf: [u8; 64],
    /// How much of `buf` is filled.
    have: usize,
}

impl Default for Md5 {
    fn default() -> Md5 {
        Md5 { state: INIT, len: 0, buf: [0u8; 64], have: 0 }
    }
}

impl Md5 {
    pub fn new() -> Md5 {
        Md5::default()
    }

    /// Feed in more of the message.
    pub fn update(&mut self, mut data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let want = 64 - self.have;
            let take = want.min(data.len());
            self.buf[self.have..self.have + take].copy_from_slice(&data[..take]);
            self.have += take;
            data = &data[take..];
            if self.have == 64 {
                let block = self.buf;
                self.block(&block);
                self.have = 0;
            }
        }
    }

    /// Pad, absorb the length, and give the sixteen bytes of the digest.
    pub fn finish(mut self) -> [u8; 16] {
        // RFC 1321 section 3.1: a 1 bit, then zeros to 56 mod 64, then the
        // length in BITS as eight little endian bytes.
        let bits = self.len.wrapping_mul(8);
        self.update(&[0x80]);
        // `update` moved `len`, which the padding must not be counted in; the
        // bit count was taken before it and is the one that goes in.
        while self.have != 56 {
            self.update(&[0x00]);
        }
        self.buf[56..64].copy_from_slice(&bits.to_le_bytes());
        let block = self.buf;
        self.block(&block);

        let mut out = [0u8; 16];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    /// One 64 byte block, RFC 1321 section 3.4.
    fn block(&mut self, block: &[u8; 64]) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            *word = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        let [mut a, mut b, mut c, mut d] = self.state;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(SHIFTS[i]));
            a = tmp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
    }
}

/// The sixteen bytes as thirty-two lower case hex digits.
///
/// Lower case, and it is not a style choice: KOReader's `ffi/sha2` says of its
/// own output "a string of lowercase hex digits", and the document key and the
/// auth key are compared as strings by the server.
pub fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from_digit((b >> 4) as u32, 16).unwrap_or('0'));
        out.push(char::from_digit((b & 0x0f) as u32, 16).unwrap_or('0'));
    }
    out
}

/// The digest of a whole message, in hex.
pub fn hex(data: &[u8]) -> String {
    let mut h = Md5::new();
    h.update(data);
    to_hex(&h.finish())
}

/// The offsets [`partial_of_file`] samples, in the order it samples them.
///
/// KOReader's loop is `for i = -1, 10 do file:seek("set", lshift(1024, 2*i))`,
/// and the first turn is the one that has to be read carefully: LuaJIT's
/// `bit.lshift` takes its shift count modulo 32, so `lshift(1024, -2)` is
/// `lshift(1024, 30)`, which is 2^40 truncated to 32 bits, which is **zero**.
/// So the first sample is the head of the file and the rest step up by two
/// bits at a time: 1 KiB, 4 KiB, 16 KiB and so on to 1 GiB.
///
/// The comment above KOReader's own function says why it is shaped like this:
/// the samples are dense at the head and sparse at the tail, so that KOReader
/// appending to a PDF when a reader highlights something does not usually
/// change the digest.
pub const PARTIAL_OFFSETS: [u64; 12] = [
    0,
    1024,
    4096,
    16_384,
    65_536,
    262_144,
    1_048_576,
    4_194_304,
    16_777_216,
    67_108_864,
    268_435_456,
    1_073_741_824,
];

/// How much is read at each offset. KOReader's `size`, and it is its `step`
/// as well; both are 1024.
pub const PARTIAL_SAMPLE: usize = 1024;

/// KOReader's document key for a book: `util.partialMD5`.
///
/// Twelve reads of a kilobyte at [`PARTIAL_OFFSETS`], fed into one digest, and
/// **the loop stops at the first offset that is past the end of the file** -
/// which is `file:read` returning nil in Lua and a read of zero bytes here. An
/// offset inside the file with fewer than a kilobyte left contributes what is
/// there, exactly as Lua's `read(1024)` does.
///
/// `None` when the file cannot be opened at all, which is KOReader's answer
/// too (`if not file then return end`). A book with no key is a book that is
/// not synced, and that is reported by the caller rather than guessed at.
pub fn partial_of_file(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            say!(
                "libra2-linux: cannot read {} to name it for the sync server: {e}",
                path.display()
            );
            return None;
        }
    };
    let mut digest = Md5::new();
    let mut buf = vec![0u8; PARTIAL_SAMPLE];
    for offset in PARTIAL_OFFSETS {
        if file.seek(SeekFrom::Start(offset)).is_err() {
            break;
        }
        // read_exact is wrong here: a short tail is a sample, not a failure.
        let mut got = 0usize;
        while got < PARTIAL_SAMPLE {
            match file.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) => {
                    say!(
                        "libra2-linux: {} would not read at byte {offset}: {e}",
                        path.display()
                    );
                    return None;
                }
            }
        }
        if got == 0 {
            break;
        }
        digest.update(&buf[..got]);
    }
    Some(to_hex(&digest.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 1321 appendix A.5, all seven of them.
    #[test]
    fn the_standards_own_test_suite() {
        let cases: [(&str, &str); 7] = [
            ("", "d41d8cd98f00b204e9800998ecf8427e"),
            ("a", "0cc175b9c0f1b6a831c399e269772661"),
            ("abc", "900150983cd24fb0d6963f7d28e17f72"),
            ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            ("abcdefghijklmnopqrstuvwxyz", "c3fcd3d76192e4007dfb496cca67e13b"),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                "d174ab98d277d9f5a5611c2c9f419d9f",
            ),
            (
                "1234567890123456789012345678901234567890123456789012345678901234567890\
                 1234567890",
                "57edf4a22be3c955ac49da2e2107b67a",
            ),
        ];
        for (input, want) in cases {
            assert_eq!(hex(input.as_bytes()), want, "md5({input:?})");
        }
    }

    /// The block boundary is where a streaming digest goes wrong, so it is fed
    /// in every shape it can be fed in.
    #[test]
    fn a_message_split_anywhere_is_the_same_digest() {
        let message: Vec<u8> = (0u8..=255).cycle().take(1000).collect();
        let whole = hex(&message);
        for cut in [0, 1, 55, 56, 57, 63, 64, 65, 127, 128, 500, 999, 1000] {
            let mut h = Md5::new();
            h.update(&message[..cut]);
            h.update(&message[cut..]);
            assert_eq!(to_hex(&h.finish()), whole, "split at {cut}");
        }
    }

    /// Exactly 56 bytes is the length that needs a whole second block of
    /// padding, and 64 is the one that fills a block before it starts.
    #[test]
    fn the_lengths_that_need_a_second_block() {
        for n in [55usize, 56, 57, 63, 64, 65, 119, 120] {
            let message = vec![b'x'; n];
            // Against the same digest built one byte at a time, which pads
            // through a different path.
            let mut h = Md5::new();
            for b in &message {
                h.update(std::slice::from_ref(b));
            }
            assert_eq!(to_hex(&h.finish()), hex(&message), "{n} bytes");
        }
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-md5-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("scratch");
        p
    }

    /// The offsets are KOReader's, read out of its own loop.
    #[test]
    fn the_sampled_offsets_are_the_ones_koreader_seeks_to() {
        // lshift(1024, 2*i) for i = -1..10, with LuaJIT's shift count taken
        // modulo 32 - which is what makes the first one zero.
        let mut want = vec![0u64];
        for i in 0..11u32 {
            want.push(1024u64 << (2 * i));
        }
        assert_eq!(PARTIAL_OFFSETS.to_vec(), want);
        assert_eq!(PARTIAL_OFFSETS[0], 0, "the first sample is the head of the file");
        assert_eq!(*PARTIAL_OFFSETS.last().unwrap(), 1_073_741_824);
    }

    /// A file smaller than the second offset contributes one sample and stops.
    #[test]
    fn a_short_file_is_one_sample() {
        let dir = scratch("short");
        let path = dir.join("tiny");
        std::fs::write(&path, b"hello").unwrap();
        assert_eq!(partial_of_file(&path).unwrap(), hex(b"hello"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that reaches into the third sample contributes exactly the three
    /// slices and nothing between them.
    #[test]
    fn only_the_sampled_slices_go_in() {
        let dir = scratch("slices");
        let path = dir.join("book");
        let body: Vec<u8> = (0..6000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &body).unwrap();

        let mut want = Md5::new();
        want.update(&body[0..1024]);
        want.update(&body[1024..2048]);
        want.update(&body[4096..5120]);
        assert_eq!(partial_of_file(&path).unwrap(), to_hex(&want.finish()));

        // And the bytes between 2048 and 4096 really are not in it: changing
        // one of them must not change the answer.
        let before = partial_of_file(&path).unwrap();
        let mut changed = body.clone();
        changed[3000] ^= 0xff;
        std::fs::write(&path, &changed).unwrap();
        assert_eq!(partial_of_file(&path).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A missing file has no key, and that is an answer rather than a panic.
    #[test]
    fn a_book_that_is_not_there_has_no_key() {
        let dir = scratch("gone");
        assert_eq!(partial_of_file(&dir.join("nothing.epub")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// THE KEY FOR A REAL BOOK, AGAINST AN INDEPENDENT COMPUTATION.
    ///
    /// `fixtures/library/sample.epub` is 5,140 bytes, so KOReader samples it
    /// at 0, 1024 and 4096 and stops - 16,384 is past the end and its read
    /// returns nil. The expected digest below was computed on 5 September 2026
    /// by a second implementation of the same rule, over the same three slices
    /// of the same file:
    ///
    /// ```text
    /// python3 -c 'import hashlib;d=open("sample.epub","rb").read();
    ///   h=hashlib.md5()
    ///   [h.update(d[o:o+1024]) for o in (0,1024,4096)]
    ///   print(h.hexdigest())'
    /// 8c6e1c5eb3e0159034eea8c5b32daf2e
    /// ```
    ///
    /// So this test holds three things at once: the digest, the sampling, and
    /// the reading of KOReader's negative first shift. If any of them moved,
    /// this device and the KOReader beside it would file the same book under
    /// two different names and each would sync with nobody.
    #[test]
    fn a_real_books_key_matches_koreaders_own_rule() {
        let book = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/library/sample.epub");
        assert!(book.exists(), "the fixture book is missing: {}", book.display());
        assert_eq!(
            std::fs::metadata(&book).unwrap().len(),
            5140,
            "the fixture book changed size, so the recorded digest is about a different file"
        );
        assert_eq!(
            partial_of_file(&book).as_deref(),
            Some("8c6e1c5eb3e0159034eea8c5b32daf2e")
        );
    }
}
