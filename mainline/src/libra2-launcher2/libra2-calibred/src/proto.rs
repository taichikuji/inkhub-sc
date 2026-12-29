//! calibre's wireless device protocol, as far as a device has to speak it.
//!
//! Round 30, part one. `docs/calibre.md` is the round.
//!
//! Everything in this file was read out of two implementations rather than
//! remembered:
//!
//! - `src/calibre/devices/smart_device_app/driver.py` in calibre itself, which
//!   is the other end of every message here;
//! - `plugins/calibre.koplugin/wireless.lua` in the KOReader we ship, which is
//!   a device speaking the same protocol on the same card, and which is
//!   therefore the answer to "what does calibre actually accept".
//!
//! # Which way round it goes, because it is the opposite of everything else
//!
//! calibre LISTENS and the device CONNECTS. calibre opens a TCP port (9090 by
//! default) and a UDP socket on five fixed ports; a device broadcasts anything
//! at those five, calibre answers with a line naming its TCP port, and the
//! device connects there. After that calibre drives: it sends a request and
//! the device answers, over and over, until one of them goes away.
//!
//! **So this device opens no listening socket at all.** That is worth saying
//! beside `docs/wifi-share.md`'s bind rule, which exists because the round 28
//! share DOES open a door and had to be careful which interface it opened it
//! on. There is no door here. What there is instead is a broadcast, and that
//! is sent from a socket bound to the Wi-Fi address for the same reason the
//! share binds one: the USB gadget link is up whenever the cable is plugged in
//! to charge, and a device shouting down a charging cable is not something
//! anybody asked for.
//!
//! # The framing
//!
//! A message on the wire is the LENGTH IN DECIMAL ASCII followed immediately
//! by a JSON array of exactly two elements: an opcode and an object.
//!
//! ```text
//! 34[6, {"willStream": true, "count": 12}]
//! ```
//!
//! and the length - 34 here - counts the JSON and not the digits. calibre's
//! own reader finds the `[`, reads the digits before it as the length and then
//! takes that many bytes from the `[` on (`_read_string_from_net`); KOReader's
//! does the same thing in Lua. This does too, and it does one thing neither of
//! them documents: **it refuses a length it cannot use** rather than trusting
//! a number that arrived over a network to be the size of an allocation.

use std::fmt;

/// The opcodes, and every one of them is calibre's.
///
/// `driver.py`'s `opcodes` dictionary, in its own order, read on 5 September
/// 2026 and identical to the table KOReader's plugin carries. Ten is missing
/// from the sequence in calibre's own source too: there is no opcode 10.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Ok,
    SetCalibreDeviceInfo,
    SetCalibreDeviceName,
    GetDeviceInformation,
    TotalSpace,
    FreeSpace,
    GetBookCount,
    SendBooklists,
    SendBook,
    GetInitializationInfo,
    BookDone,
    Noop,
    DeleteBook,
    GetBookFileSegment,
    GetBookMetadata,
    SendBookMetadata,
    DisplayMessage,
    CalibreBusy,
    SetLibraryInfo,
    Error,
}

impl Op {
    pub const ALL: [Op; 20] = [
        Op::Ok,
        Op::SetCalibreDeviceInfo,
        Op::SetCalibreDeviceName,
        Op::GetDeviceInformation,
        Op::TotalSpace,
        Op::FreeSpace,
        Op::GetBookCount,
        Op::SendBooklists,
        Op::SendBook,
        Op::GetInitializationInfo,
        Op::BookDone,
        Op::Noop,
        Op::DeleteBook,
        Op::GetBookFileSegment,
        Op::GetBookMetadata,
        Op::SendBookMetadata,
        Op::DisplayMessage,
        Op::CalibreBusy,
        Op::SetLibraryInfo,
        Op::Error,
    ];

    pub fn code(self) -> i64 {
        match self {
            Op::Ok => 0,
            Op::SetCalibreDeviceInfo => 1,
            Op::SetCalibreDeviceName => 2,
            Op::GetDeviceInformation => 3,
            Op::TotalSpace => 4,
            Op::FreeSpace => 5,
            Op::GetBookCount => 6,
            Op::SendBooklists => 7,
            Op::SendBook => 8,
            Op::GetInitializationInfo => 9,
            Op::BookDone => 11,
            Op::Noop => 12,
            Op::DeleteBook => 13,
            Op::GetBookFileSegment => 14,
            Op::GetBookMetadata => 15,
            Op::SendBookMetadata => 16,
            Op::DisplayMessage => 17,
            Op::CalibreBusy => 18,
            Op::SetLibraryInfo => 19,
            Op::Error => 20,
        }
    }

    pub fn from_code(code: i64) -> Option<Op> {
        Op::ALL.iter().copied().find(|o| o.code() == code)
    }

    /// The name calibre gives it, for the log.
    pub fn name(self) -> &'static str {
        match self {
            Op::Ok => "OK",
            Op::SetCalibreDeviceInfo => "SET_CALIBRE_DEVICE_INFO",
            Op::SetCalibreDeviceName => "SET_CALIBRE_DEVICE_NAME",
            Op::GetDeviceInformation => "GET_DEVICE_INFORMATION",
            Op::TotalSpace => "TOTAL_SPACE",
            Op::FreeSpace => "FREE_SPACE",
            Op::GetBookCount => "GET_BOOK_COUNT",
            Op::SendBooklists => "SEND_BOOKLISTS",
            Op::SendBook => "SEND_BOOK",
            Op::GetInitializationInfo => "GET_INITIALIZATION_INFO",
            Op::BookDone => "BOOK_DONE",
            Op::Noop => "NOOP",
            Op::DeleteBook => "DELETE_BOOK",
            Op::GetBookFileSegment => "GET_BOOK_FILE_SEGMENT",
            Op::GetBookMetadata => "GET_BOOK_METADATA",
            Op::SendBookMetadata => "SEND_BOOK_METADATA",
            Op::DisplayMessage => "DISPLAY_MESSAGE",
            Op::CalibreBusy => "CALIBRE_BUSY",
            Op::SetLibraryInfo => "SET_LIBRARY_INFO",
            Op::Error => "ERROR",
        }
    }
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One message off the wire.
#[derive(Clone, PartialEq, Debug)]
pub struct Message {
    pub op: Op,
    pub arg: serde_json::Value,
}

/// The biggest single message this device will read.
///
/// A megabyte, and it is a bound on what a wrong or hostile server can make
/// this device allocate rather than a limit on anything calibre does: the
/// largest JSON in this protocol is one book's metadata, which is a few
/// kilobytes, and a whole book arrives as raw bytes AFTER a message rather
/// than inside one. A length past this is refused with a sentence rather than
/// reserved.
pub const MESSAGE_MAX: usize = 1024 * 1024;

/// The longest run of digits a length may be written in.
///
/// Seven, which is one more than [`MESSAGE_MAX`] needs. It exists so that a
/// stream of bytes that is not this protocol at all - somebody's browser, a
/// port scanner - is refused after eight bytes rather than buffered until the
/// device runs out of memory looking for a `[` that is never coming.
pub const LENGTH_DIGITS_MAX: usize = 7;

/// What went wrong reading a message.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Bad {
    /// The bytes before the `[` were not a number.
    Length(String),
    /// A number, but not one this device will act on.
    TooBig(usize),
    /// It parsed as JSON but it is not `[opcode, object]`.
    Shape(String),
    /// An opcode this build has never heard of.
    Opcode(i64),
}

impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Bad::Length(s) => write!(f, "{s:?} is not the length of a message"),
            Bad::TooBig(n) => {
                write!(f, "a message of {n} bytes is bigger than this device will read")
            }
            Bad::Shape(s) => write!(f, "a message that is not [opcode, arguments]: {s}"),
            Bad::Opcode(c) => write!(f, "opcode {c}, which this device does not know"),
        }
    }
}

/// Compose a message.
pub fn encode(op: Op, arg: &serde_json::Value) -> Vec<u8> {
    let body = serde_json::Value::Array(vec![serde_json::Value::from(op.code()), arg.clone()])
        .to_string();
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(body.len().to_string().as_bytes());
    out.extend_from_slice(body.as_bytes());
    out
}

/// What one attempt to take a message off the front of a buffer answered.
#[derive(Clone, PartialEq, Debug)]
pub enum Taken {
    /// One message, and the buffer has been shortened by exactly its bytes.
    One(Message),
    /// Nothing yet: what is there so far is the start of a message.
    More,
    /// This is not this protocol, and the caller closes the connection.
    Bad(Bad),
}

/// Take one message off the front of `buf`, leaving whatever follows it.
///
/// THE LENGTH IS CHECKED BEFORE ANYTHING IS RESERVED. calibre's own reader and
/// KOReader's both take the number on trust, which is fine between two
/// programs on a home network and is not fine as the only rule a device has:
/// this is a socket anything on the network can connect to the other end of.
pub fn take(buf: &mut Vec<u8>) -> Taken {
    let Some(open) = buf.iter().position(|b| *b == b'[') else {
        // No bracket yet. If what is there is already longer than a length can
        // be, this is not a message and never will be.
        if buf.len() > LENGTH_DIGITS_MAX {
            return Taken::Bad(Bad::Length(String::from_utf8_lossy(&buf[..8]).into_owned()));
        }
        return Taken::More;
    };
    let digits = String::from_utf8_lossy(&buf[..open]).into_owned();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Taken::Bad(Bad::Length(digits));
    }
    let Ok(len) = digits.parse::<usize>() else {
        return Taken::Bad(Bad::Length(digits));
    };
    if len > MESSAGE_MAX {
        return Taken::Bad(Bad::TooBig(len));
    }
    if buf.len() < open + len {
        return Taken::More;
    }
    let body = buf[open..open + len].to_vec();
    let message = match decode(&body) {
        Ok(m) => m,
        Err(bad) => return Taken::Bad(bad),
    };
    buf.drain(..open + len);
    Taken::One(message)
}

/// One JSON body, as `[opcode, arguments]`.
pub fn decode(body: &[u8]) -> Result<Message, Bad> {
    let text = String::from_utf8_lossy(body);
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| Bad::Shape(format!("{e}: {}", short(&text))))?;
    let Some(pair) = value.as_array() else {
        return Err(Bad::Shape(short(&text)));
    };
    if pair.len() != 2 {
        return Err(Bad::Shape(short(&text)));
    }
    let Some(code) = pair[0].as_i64() else {
        return Err(Bad::Shape(short(&text)));
    };
    let Some(op) = Op::from_code(code) else {
        return Err(Bad::Opcode(code));
    };
    if !pair[1].is_object() {
        return Err(Bad::Shape(short(&text)));
    }
    Ok(Message { op, arg: pair[1].clone() })
}

/// Enough of a bad message to recognise it in a log, and no more.
fn short(text: &str) -> String {
    let cut: String = text.chars().take(80).collect();
    if cut.len() < text.len() {
        format!("{cut}...")
    } else {
        cut
    }
}

// --------------------------------------------------------------- discovery

/// The five ports calibre listens for a broadcast on.
///
/// NOT OURS AND NOT NEGOTIABLE: calibre's own `BROADCAST_PORTS`, with the
/// comment above it that says so - "If you change the ports here, all clients
/// will also need to change." KOReader's plugin carries the same five.
pub const BROADCAST_PORTS: [u16; 5] = [54982, 48123, 39001, 44044, 59678];

/// What calibre answers a broadcast with, before the two numbers.
///
/// `driver.py`'s `ZEROCONF_CLIENT_STRING` and the line it builds:
///
/// ```text
/// calibre wireless device client (on HOSTNAME);<content server port>,<port>
/// ```
pub const HELLO_PREFIX: &str = "calibre wireless device client (on ";

/// Where the library is, out of that line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The machine's own host name, which is what the page says it is
    /// connected to.
    pub host: String,
    /// calibre's content server port, when it has one. Not used: this device
    /// browses a content server through Get books (round 29) and that is a
    /// catalogue address a reader types, not something to be guessed at.
    pub content_port: Option<u16>,
    /// The TCP port to connect to. This is the whole point of the exchange.
    pub port: u16,
}

/// Read calibre's answer.
///
/// `None` for anything else on the wire, which on a home network is other
/// programs' broadcasts arriving on a socket that is listening for one
/// particular sentence.
///
/// THE CONTENT SERVER PORT MAY BE EMPTY, and KOReader's own pattern would
/// refuse the line when it is. calibre builds that field from
/// `server_config().port` inside a `try`, and writes `''` when the import
/// fails - so a calibre whose content server is not configured answers
/// `...;,9090`. This reads that.
pub fn parse_hello(line: &str) -> Option<Found> {
    let line = line.trim_end_matches(['\0', '\n', '\r']);
    let rest = line.strip_prefix(HELLO_PREFIX)?;
    // The first `);` and not the first `)`, which is KOReader's own pattern:
    // `%(on (.-)%);` is non-greedy up to the bracket that a semicolon follows.
    // A host name with a bracket in it is unlikely and is not impossible, and
    // the two implementations must not disagree about where the name ends.
    let close = rest.find(");")?;
    let host = &rest[..close];
    let rest = &rest[close + 2..];
    let (content, port) = rest.rsplit_once(',')?;
    let port: u16 = port.trim().parse().ok()?;
    if port == 0 {
        return None;
    }
    let content_port = content.trim().parse::<u16>().ok().filter(|p| *p != 0);
    Some(Found { host: host.to_string(), content_port, port })
}

/// What this device broadcasts.
///
/// calibre does not read it - `packet = self.driver.broadcast_socket.recvfrom(100)`
/// and the contents are never looked at - so what matters is only that it is
/// short and that it arrives. KOReader sends `hello`; this sends the same
/// word, because two devices from the same card should look alike on somebody's
/// packet capture.
pub const HELLO: &[u8] = b"hello";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opcodes_are_calibres_own() {
        // driver.py, `opcodes`, read on 5 September 2026.
        let want: [(Op, i64); 20] = [
            (Op::Ok, 0),
            (Op::SetCalibreDeviceInfo, 1),
            (Op::SetCalibreDeviceName, 2),
            (Op::GetDeviceInformation, 3),
            (Op::TotalSpace, 4),
            (Op::FreeSpace, 5),
            (Op::GetBookCount, 6),
            (Op::SendBooklists, 7),
            (Op::SendBook, 8),
            (Op::GetInitializationInfo, 9),
            (Op::BookDone, 11),
            (Op::Noop, 12),
            (Op::DeleteBook, 13),
            (Op::GetBookFileSegment, 14),
            (Op::GetBookMetadata, 15),
            (Op::SendBookMetadata, 16),
            (Op::DisplayMessage, 17),
            (Op::CalibreBusy, 18),
            (Op::SetLibraryInfo, 19),
            (Op::Error, 20),
        ];
        for (op, code) in want {
            assert_eq!(op.code(), code, "{op}");
            assert_eq!(Op::from_code(code), Some(op));
        }
        // Ten is not an opcode in calibre either.
        assert_eq!(Op::from_code(10), None);
        assert_eq!(Op::from_code(21), None);
        assert_eq!(Op::from_code(-1), None);
    }

    #[test]
    fn every_opcode_is_in_all_exactly_once() {
        let mut codes: Vec<i64> = Op::ALL.iter().map(|o| o.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), Op::ALL.len());
        let mut names: Vec<&str> = Op::ALL.iter().map(|o| o.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Op::ALL.len());
    }

    #[test]
    fn a_message_is_the_length_then_the_json() {
        let arg = serde_json::json!({ "count": 12 });
        let wire = encode(Op::GetBookCount, &arg);
        let text = String::from_utf8(wire).unwrap();
        assert_eq!(text, "16[6,{\"count\":12}]");
        // The number is the length of what follows it, from the bracket on.
        assert_eq!(&text[..2], "16");
        assert_eq!(text[2..].len(), 16);
    }

    fn round_trip(op: Op, arg: serde_json::Value) -> Message {
        let mut buf = encode(op, &arg);
        match take(&mut buf) {
            Taken::One(m) => {
                assert!(buf.is_empty(), "the whole message was taken");
                m
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_is_written_is_what_is_read() {
        for op in Op::ALL {
            let arg = serde_json::json!({ "op": op.name(), "n": 1 });
            let m = round_trip(op, arg.clone());
            assert_eq!(m.op, op);
            assert_eq!(m.arg, arg);
        }
    }

    #[test]
    fn a_message_arriving_a_byte_at_a_time_is_still_one_message() {
        let arg = serde_json::json!({ "willStream": true, "count": 3 });
        let whole = encode(Op::GetBookCount, &arg);
        let mut buf: Vec<u8> = Vec::new();
        for (i, byte) in whole.iter().enumerate() {
            buf.push(*byte);
            let last = i + 1 == whole.len();
            match take(&mut buf) {
                Taken::More if !last => {}
                Taken::One(m) if last => {
                    assert_eq!(m.op, Op::GetBookCount);
                    assert_eq!(m.arg, arg);
                }
                other => panic!("byte {i} of {}: {other:?}", whole.len()),
            }
        }
    }

    #[test]
    fn two_messages_in_one_read_are_two_messages() {
        let mut buf = encode(Op::Noop, &serde_json::json!({}));
        buf.extend(encode(Op::FreeSpace, &serde_json::json!({ "a": 1 })));
        // And a book's bytes behind them, which is what SEND_BOOK does.
        buf.extend_from_slice(b"PK\x03\x04raw book bytes");
        match take(&mut buf) {
            Taken::One(m) => assert_eq!(m.op, Op::Noop),
            other => panic!("{other:?}"),
        }
        match take(&mut buf) {
            Taken::One(m) => assert_eq!(m.op, Op::FreeSpace),
            other => panic!("{other:?}"),
        }
        assert_eq!(buf, b"PK\x03\x04raw book bytes");
    }

    #[test]
    fn a_length_that_is_not_a_number_is_refused() {
        let mut buf = b"nope[0,{}]".to_vec();
        assert!(matches!(take(&mut buf), Taken::Bad(Bad::Length(_))));
        let mut buf = b"[0,{}]".to_vec();
        assert!(matches!(take(&mut buf), Taken::Bad(Bad::Length(_))), "no length at all");
    }

    /// A stream that is not this protocol must be refused rather than
    /// buffered for ever while a bracket that is never coming is waited for.
    #[test]
    fn a_stream_with_no_bracket_in_it_is_refused_after_eight_bytes() {
        let mut buf = b"GET / HT".to_vec();
        assert!(matches!(take(&mut buf), Taken::Bad(Bad::Length(_))));
        // But seven digits and nothing else is still the start of a message.
        let mut buf = b"1234567".to_vec();
        assert_eq!(take(&mut buf), Taken::More);
    }

    #[test]
    fn a_length_bigger_than_this_device_will_read_is_refused_before_anything_is_reserved() {
        let mut buf = format!("{}[0,{{}}]", MESSAGE_MAX + 1).into_bytes();
        assert_eq!(take(&mut buf), Taken::Bad(Bad::TooBig(MESSAGE_MAX + 1)));
        // And the buffer is untouched, so nothing was consumed on the way.
        assert!(buf.starts_with(b"1048577["));
    }

    #[test]
    fn a_message_that_is_not_a_pair_is_refused() {
        for body in ["[]", "[0]", "[0,{},1]", "{\"a\":1}", "[0,1]", "[\"x\",{}]", "["] {
            let mut buf = format!("{}{}", body.len(), body).into_bytes();
            match take(&mut buf) {
                Taken::Bad(_) | Taken::More => {}
                other => panic!("{body:?} gave {other:?}"),
            }
        }
    }

    #[test]
    fn an_opcode_this_build_does_not_know_is_named_rather_than_ignored() {
        let body = "[10,{}]";
        let mut buf = format!("{}{}", body.len(), body).into_bytes();
        assert_eq!(take(&mut buf), Taken::Bad(Bad::Opcode(10)));
    }

    #[test]
    fn every_refusal_says_what_it_is_about() {
        for bad in [
            Bad::Length("nope".to_string()),
            Bad::TooBig(9_999_999),
            Bad::Shape("[]".to_string()),
            Bad::Opcode(10),
        ] {
            assert!(!bad.to_string().is_empty());
        }
    }

    #[test]
    fn calibres_answer_to_a_broadcast_is_read() {
        let f = parse_hello("calibre wireless device client (on max);8080,9090").unwrap();
        assert_eq!(f.host, "max");
        assert_eq!(f.content_port, Some(8080));
        assert_eq!(f.port, 9090);
    }

    /// calibre writes an empty content server port when its own import fails,
    /// which is a line KOReader's own pattern refuses.
    #[test]
    fn an_empty_content_server_port_is_still_an_answer() {
        let f = parse_hello("calibre wireless device client (on laptop);,9090").unwrap();
        assert_eq!(f.host, "laptop");
        assert_eq!(f.content_port, None);
        assert_eq!(f.port, 9090);
    }

    #[test]
    fn a_host_name_with_a_bracket_or_a_dot_in_it_survives() {
        let f = parse_hello("calibre wireless device client (on max (work));8080,9090").unwrap();
        assert_eq!(f.host, "max (work)");
        assert_eq!(f.port, 9090);
    }

    #[test]
    fn a_datagram_from_something_else_is_not_an_answer() {
        for line in [
            "",
            "hello",
            "calibre wireless device client (on max);8080",
            "calibre wireless device client (on max);8080,notaport",
            "calibre wireless device client (on max);8080,0",
            "calibre wireless device client on max;8080,9090",
            "\u{0}\u{0}\u{0}",
        ] {
            assert_eq!(parse_hello(line), None, "{line:?}");
        }
    }

    #[test]
    fn a_datagram_padded_with_nulls_is_still_read() {
        let f = parse_hello("calibre wireless device client (on max);8080,9090\0\0\0").unwrap();
        assert_eq!(f.port, 9090);
    }

    #[test]
    fn the_five_ports_are_calibres_own() {
        assert_eq!(BROADCAST_PORTS, [54982u16, 48123, 39001, 44044, 59678]);
    }
}
