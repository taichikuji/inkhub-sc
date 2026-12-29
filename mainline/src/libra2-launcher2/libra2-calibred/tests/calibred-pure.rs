//! The calibre daemon's pure functions, run by the crate's ordinary
//! `cargo test`.
//!
//! # Why this file exists at all
//!
//! `libra2-calibred/src/lib.rs` is `test = false` in Cargo.toml, for the reason
//! `hittest`, `preview` and the reader are: it pulls `libra2-ui/src/files.rs`,
//! `libra2-ui/src/store.rs` and their neighbours in by path, so cargo would
//! otherwise run those modules' own unit suites a second time inside it and
//! report them twice. One set of results, in one place.
//!
//! But the half of that daemon that can be wrong on a bench rather than on a
//! network still has to be tested, and it is the half that matters: the
//! framing of a message, the opcodes, what calibre's answer to a broadcast
//! means, what this device tells calibre it has, where a book calibre sends is
//! allowed to land, and the digest calibre's password handshake wants. None of
//! that needs a socket, and none of these modules opens one.
//!
//! `mainline/build-calibre.sh` runs this file on its own before it cross
//! builds anything, and `tests/96-calibre.sh` asserts that the arrangement is
//! still the arrangement.

// Pulled by path, one module each, exactly as the daemon pulls them.
// #[allow(dead_code)] because this target uses what it tests and not every
// function the binary calls.

// ROUND 37: THE STAMP ON THE FRONT OF EVERY LINE THIS PROGRAM WRITES.
//
// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it. `libra2-ui/src/log.rs` says what
// the stamp is and why it is CLOCK_MONOTONIC.
// The shared crate's macros, `say!` above all: `#[macro_use]` on the
// extern crate is what puts it in front of every module of this one,
// exactly as `#[macro_use] mod log;` did when there was one crate.
#![allow(unused_imports)]

#[macro_use]
extern crate libra2_ui;
use libra2_ui::log;

use libra2_ui::files;

use libra2_ui::bookmeta;

use libra2_ui::md5;

use libra2_ui::kosync;

use libra2_ui::sha256;

// The tail of the pure set, and it is here for one reason: `store.rs` is what
// says whether a book has been read, and a module is type-checked whole.
use libra2_ui::zones;

use libra2_ui::geom;

use libra2_ui::speed;

use libra2_ui::bands;

use libra2_ui::settings;

use libra2_ui::typography;

use libra2_ui::notes;

use libra2_ui::readerface as face;

use libra2_ui::conf;

use libra2_ui::store;

// And `hold`, which the daemon itself does not need and this file does:
// `store::tests` names the two residency handshake files to prove that the
// carry does NOT take them, and a test module is compiled here where it is
// not compiled into a binary.
use libra2_ui::hold;

// And the daemon's own three, which are what this file is for.
use libra2_calibred::proto;

use libra2_calibred::library;

use libra2_calibred::sha1;

/// One assertion of this file's own, about the arrangement rather than about
/// any of the modules: what this device tells calibre it can take and what My
/// Library counts as a book have to be the same list.
///
/// It is here rather than in either module because it is the only claim that
/// spans two of them, and because a test file that pulled in eighteen modules
/// and asserted nothing itself would be a file nobody reads.
///
/// The failure it prevents is the quiet one: calibre would happily send a
/// format this device accepted and then could not see, and the reader would
/// watch a book copy and never appear. `docs/opds.md` section 10 makes the
/// same argument for the other way books arrive.
#[test]
fn every_format_calibre_may_send_is_one_my_library_would_show() {
    // The list the daemon declares is `files::BOOK_EXTS` itself and not a copy
    // of it, which is what this asserts from the other side: an extension in
    // one and not the other cannot exist, because there is one list.
    for ext in files::BOOK_EXTS {
        let lpath = format!("A book.{ext}");
        assert!(library::safe_lpath(&lpath), "{lpath}");
        assert_eq!(library::extension_of(&lpath), ext);
        let entry = files::Entry {
            name: lpath.clone(),
            is_dir: false,
            size: 1,
            mtime: 0,
        };
        assert!(entry.is_book(), "{lpath} is not a book to My Library");
    }
    assert_eq!(files::BOOK_EXTS.len(), 8, "round 26's eight");
}

/// And the other half of the same claim: a message this device composes for
/// calibre is a message it could read back.
///
/// The protocol has no version negotiation and no way to ask, so the only
/// check available on this bench is that the two halves of the framing agree
/// about every opcode, including the ones only calibre sends.
#[test]
fn every_message_this_device_can_compose_is_one_it_can_read() {
    let book = library::Book {
        lpath: "Fiction/A.epub".to_string(),
        title: "A".to_string(),
        author: "Somebody".to_string(),
        uuid: library::uuid_for("Fiction/A.epub"),
        size: 5140,
        mtime: 1_757_030_400,
        ..library::Book::default()
    };
    for arg in [
        library::metadata_json(&book),
        library::id_json(&book, 0),
        serde_json::json!({}),
        serde_json::json!({ "free_space_on_device": 24_000_000_000u64 }),
    ] {
        for op in proto::Op::ALL {
            let mut wire = proto::encode(op, &arg);
            match proto::take(&mut wire) {
                proto::Taken::One(m) => {
                    assert_eq!(m.op, op);
                    assert_eq!(m.arg, arg);
                    assert!(wire.is_empty());
                }
                other => panic!("{op}: {other:?}"),
            }
        }
    }
}
