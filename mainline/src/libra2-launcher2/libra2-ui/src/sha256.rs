//! SHA-256, for one job: naming the file a book's reading position is kept in.
//!
//! # Why a hash at all
//!
//! The position is stored per book and a book is named by its path, which can
//! be anything a FAT partition allows: spaces, slashes, dots, non-ASCII, and
//! up to a couple of hundred bytes of it. A file name made out of that path
//! would have to escape all of it, and an escape scheme is a thing to get
//! wrong. A digest is a fixed 64 hex characters whatever the path was, it
//! cannot collide by accident, and it cannot be tricked into naming a file
//! outside the state directory.
//!
//! # Why it is written out here
//!
//! Because the alternative is a dependency, and this crate's dependencies are
//! Slint, libc, vt100 and serde_json, every one of them there for something
//! the launcher could not do without. A digest is eighty lines of arithmetic
//! out of a published standard with test vectors in it, and the standard's own
//! vectors are in the tests below, so this is checkable in a way that "we
//! trust the crate" is not. It is also the only thing in the reader that a
//! reviewer can verify against a document rather than against this repository.
//!
//! FIPS 180-4, section 6.2. Message padding, the 64 round constants, the
//! six logical functions, and the compression loop over 512-bit blocks.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason: `libra2-reader/tests/reader-pure.rs` pulls it in on its
//! own, so the vectors below run in the crate's ordinary `cargo test`.

/// The first thirty-two bits of the fractional parts of the cube roots of the
/// first sixty-four primes. FIPS 180-4, section 4.2.2.
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// The first thirty-two bits of the fractional parts of the square roots of
/// the first eight primes. FIPS 180-4, section 5.3.3.
const H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// The digest of `data`, as thirty-two bytes.
pub fn digest(data: &[u8]) -> [u8; 32] {
    let mut h = H0;

    // The padded message: the data, a 0x80 byte, zeroes up to 56 bytes modulo
    // 64, and the length in BITS as a big-endian u64. Built whole rather than
    // streamed: the longest thing this ever hashes is a path.
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());

    let mut w = [0u32; 64];
    for block in msg.chunks_exact(64) {
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);

            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// The digest as sixty-four lower-case hex characters, which is what a file
/// name wants.
pub fn hex(data: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for byte in digest(data) {
        // Written out rather than through format!: this runs once per open and
        // the loop is clearer about producing exactly two characters a byte.
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        s.push(DIGITS[(byte >> 4) as usize] as char);
        s.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIPS 180-4's own two examples, plus the empty string, which is the one
    /// every implementation gets wrong when its padding is wrong.
    #[test]
    fn the_published_vectors() {
        assert_eq!(
            hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    /// A message exactly one byte short of needing a second block, one that
    /// needs one, and one that is exactly a block. This is where a padding
    /// bug lives and nowhere else.
    #[test]
    fn the_block_boundary_in_both_directions() {
        assert_eq!(
            hex(&[b'a'; 55]),
            "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318"
        );
        assert_eq!(
            hex(&[b'a'; 56]),
            "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"
        );
        assert_eq!(
            hex(&[b'a'; 64]),
            "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb"
        );
        // A million 'a's is the standard's third example. It is left out
        // deliberately: it would put a megabyte on the stack of a test that
        // proves nothing the three above do not.
    }

    /// The thing this is actually for: two book paths that differ by one
    /// character get two different file names, and the same path gets the
    /// same one every time.
    #[test]
    fn two_books_are_two_names_and_one_book_is_one_name() {
        let a = hex(b"/mnt/onboard/books/persuasion.epub");
        let b = hex(b"/mnt/onboard/books/persuasion.epuB");
        assert_ne!(a, b);
        assert_eq!(a, hex(b"/mnt/onboard/books/persuasion.epub"));
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    /// A path with everything awkward in it still names a file, which is the
    /// whole reason the name is a digest rather than the path.
    #[test]
    fn a_path_that_could_not_be_a_file_name_becomes_one() {
        let name = hex("/mnt/onboard/books/Émile Zola - L'Œuvre (1886)/../x.epub".as_bytes());
        assert_eq!(name.len(), 64);
        assert!(!name.contains('/'));
        assert!(!name.contains('.'));
    }
}
