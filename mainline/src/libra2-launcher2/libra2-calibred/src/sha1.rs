//! SHA-1, for the one thing calibre uses it for.
//!
//! calibre's wireless device connection can be given a password. When it has
//! one it sends a `passwordChallenge` in `GET_INITIALIZATION_INFO` and expects
//! `sha1(password .. challenge)` back in `passwordHash`; a device that answers
//! wrongly gets a `DISPLAY_MESSAGE` with `messageKind` 1 and the connection is
//! refused (`driver.py`, and `CalibreWireless:getInitInfo` in the KOReader we
//! ship does exactly this).
//!
//! **SHA-1 IS NOT USED HERE FOR ANYTHING THAT HAS TO BE HARD TO FORGE**, and
//! it could not be: the challenge and the answer both cross a home network in
//! clear. It is the handshake calibre chose, and the alternative to computing
//! it is telling a reader with a password on their library that this device
//! cannot talk to it. Where this tree needs a digest of its own it uses
//! SHA-256 (`libra2-ui/src/sha256.rs`), and that has not changed.
//!
//! Written out for `libra2-ui/src/md5.rs`'s reason and held against FIPS 180-4's own two
//! test vectors plus the empty string.

/// The five registers, FIPS 180-4 section 5.3.1.
const INIT: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];

/// The digest of a whole message, as forty lower case hex digits.
pub fn hex(data: &[u8]) -> String {
    let d = digest(data);
    let mut out = String::with_capacity(40);
    for b in d {
        out.push(char::from_digit((b >> 4) as u32, 16).unwrap_or('0'));
        out.push(char::from_digit((b & 0x0f) as u32, 16).unwrap_or('0'));
    }
    out
}

/// The twenty bytes.
pub fn digest(data: &[u8]) -> [u8; 20] {
    let mut h = INIT;
    // The message, a 1 bit, zeros to 56 mod 64, then the length in BITS as
    // eight big endian bytes. Built whole: the longest thing this ever hashes
    // is a password and a challenge, which is a few dozen bytes.
    let mut padded = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bits.to_be_bytes());

    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5a82_7999u32),
                1 => (b ^ c ^ d, 0x6ed9_eba1),
                2 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// What calibre wants back when it sent a challenge.
///
/// `sha.sha1(password..challenge)` in KOReader's own client, which is
/// `driver.py`'s `hashlib.sha1((password + challenge).encode('UTF-8'))`. With
/// no challenge - a calibre with no password on it - the answer is the empty
/// string and NOT the digest of nothing, because calibre only compares the
/// field when it asked for one and an unexpected value in it would be a
/// difference for no reason.
pub fn password_hash(password: &str, challenge: &str) -> String {
    if challenge.is_empty() || password.is_empty() {
        return String::new();
    }
    hex(format!("{password}{challenge}").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIPS 180-4's own two, and the empty string.
    #[test]
    fn the_standards_own_test_vectors() {
        assert_eq!(hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    /// A block boundary and the length that needs a second block of padding.
    #[test]
    fn the_lengths_that_need_a_second_block() {
        assert_eq!(
            hex(&[b'a'; 55]),
            "c1c8bbdc22796e28c0e15163d20899b65621d65a"
        );
        assert_eq!(
            hex(&[b'a'; 56]),
            "c2db330f6083854c99d4b5bfb6e8f29f201be699"
        );
        assert_eq!(
            hex(&[b'a'; 64]),
            "0098ba824b5c16427bd7a1122a5a442a25ec644d"
        );
        assert_eq!(
            hex(&[b'a'; 1000]),
            "291e9a6c66994949b57ba5e650361e98fc36b1ba"
        );
    }

    #[test]
    fn a_challenge_is_answered_the_way_calibre_asks() {
        // sha1("hunter2" .. "abc")
        assert_eq!(password_hash("hunter2", "abc"), hex(b"hunter2abc"));
    }

    #[test]
    fn no_challenge_is_no_answer_rather_than_the_digest_of_nothing() {
        assert_eq!(password_hash("hunter2", ""), "");
        assert_eq!(password_hash("", "abc"), "");
        assert_eq!(password_hash("", ""), "");
    }
}
