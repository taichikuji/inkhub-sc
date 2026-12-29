//! One raw capture of a touch node, taken by a program that is nobody's
//! client but its own.
//!
//! WHY THIS EXISTS. The session opens the touch node, builds the UI, drops
//! the node and opens it again (`remarkable-session.rs`), and an evdev client
//! only ever sees what arrived after its own open. So every question about
//! the first taps of a boot - did the controller report them at all, did the
//! session have the node open when they landed, did the decoder make anything
//! of them - is a question the session's own log cannot answer, because the
//! session is one of the things under suspicion.
//!
//! This program answers the first half. It opens the node before the session
//! does anything at all and writes down every `input_event` record it sees,
//! stamped on the same CLOCK_MONOTONIC the session stamps its own lines with,
//! so the two can be laid beside each other. `tools/remarkable-touch-boot.py`
//! is what lays them.
//!
//! IT IS A CAPTURE AND NOT A GRAB. No EVIOCGRAB is taken, so the session sees
//! exactly what it would have seen with this program not running: the kernel
//! hands every opener its own copy of every event.
//!
//! THE BOUNDS ARE THE POINT. A diagnostic that ran for the life of the
//! session would be a second reader of the touch node for hours and a file
//! that grew without end on a tmpfs. It stops at 120 seconds or 64 KiB,
//! whichever comes first, which is long enough to hold a boot and the first
//! taps after it and short enough that nobody has to remember it is there.
//!
//! THE BYTE BOUND IS TESTED BEFORE A READ AND NOT AFTER A WRITE, so the file
//! may pass it by up to one batch: 64 records of at most about 21 bytes each,
//! which is 1.4 KiB, plus the closing comment line. That is deliberate rather
//! than missed. Cutting a batch in half would put a truncated record in the
//! file and `tools/remarkable-touch-boot.py` refuses a line that is not four
//! whole numbers, so the choice is a whole batch over the bound or a capture
//! the reader will not read.
//!
//!     remarkable-touch-capture /dev/input/event2 /run/inkhub-startup/touch-boot.txt
//!     remarkable-touch-capture NODE OUT [--seconds N] [--bytes N]

use std::io::Write;
use std::os::fd::AsRawFd;

/// How long a capture runs for, at most.
const SECONDS: u64 = 120;
/// How much it may write before it stops reading. The file itself may end up
/// one batch over this: see the module's own note on the byte bound.
const BYTES: u64 = 64 * 1024;

/// `struct input_event` as this 32-bit armhf userspace sees it: two longs of
/// timeval, then type, code, value. 16 bytes, and the same declaration
/// `inkhub-platform-linux`'s own decoder reads records with.
const EVENT_SIZE: usize = 2 * std::mem::size_of::<libc::c_long>() + 2 + 2 + 4;

/// The clock, from the crate rather than from a second copy of it here: the
/// whole use of this file is that its stamps and the session's are the same
/// clock read by two processes, and two spellings of that could drift apart.
/// Not the record's own `tv_sec`/`tv_usec`: those are CLOCK_REALTIME by
/// default on an evdev node, and this tablet has no battery-backed clock, so
/// a boot's realtime stamps are whatever the last shutdown left behind.
use inkhub_platform_linux::input::monotonic_ms;

fn fail(message: &str) -> ! {
    eprintln!("remarkable-touch-capture: {message}");
    std::process::exit(1);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut node = None;
    let mut out = None;
    let mut seconds = SECONDS;
    let mut bytes = BYTES;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seconds" => {
                seconds = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| fail("--seconds wants a whole number of seconds"))
            }
            "--bytes" => {
                bytes = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| fail("--bytes wants a whole number of bytes"))
            }
            _ if node.is_none() => node = Some(arg),
            _ if out.is_none() => out = Some(arg),
            other => fail(&format!("unexpected argument: {other}")),
        }
    }
    let (Some(node), Some(out)) = (node, out) else {
        fail("usage: remarkable-touch-capture NODE OUT [--seconds N] [--bytes N]")
    };

    // THE NODE FIRST AND THE FILE SECOND. A capture that could not open the
    // node has nothing to say, and a half-written file in /run that says
    // nothing is worse than no file: the tool that reads it would report a
    // boot with no touches rather than a capture that never ran.
    let device = match std::fs::File::open(&node) {
        Ok(f) => f,
        Err(error) => fail(&format!("{node}: {error}")),
    };
    let mut file = match std::fs::File::create(&out) {
        Ok(f) => f,
        Err(error) => fail(&format!("{out}: {error}")),
    };

    let started = monotonic_ms();
    let mut written: u64 = 0;
    let mut header = format!(
        "# remarkable-touch-capture {node}\n\
         # stamps are CLOCK_MONOTONIC milliseconds, the session's own clock\n\
         # opened at {started} ms, bound {seconds} s or {bytes} bytes\n\
         # ms type code value\n"
    );
    if file.write_all(header.as_bytes()).is_err() {
        fail("the capture file would not take its header");
    }
    written += header.len() as u64;
    header.clear();

    let deadline = started + seconds * 1000;
    let mut buffer = [0u8; EVENT_SIZE * 64];
    let mut line = String::new();
    loop {
        let now = monotonic_ms();
        if now >= deadline || written >= bytes {
            break;
        }
        let wait = (deadline - now).min(i32::MAX as u64) as i32;
        let mut fds = [libc::pollfd {
            fd: device.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        }];
        // SAFETY: one live descriptor, one pollfd, a bounded timeout.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 1, wait) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            fail(&format!("poll on {node}: {error}"));
        }
        if ready == 0 {
            break;
        }
        // SAFETY: reading into a local buffer from a descriptor we own.
        let got = unsafe {
            libc::read(
                device.as_raw_fd(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
            )
        };
        if got < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            fail(&format!("read from {node}: {error}"));
        }
        if got == 0 {
            break;
        }
        let stamp = monotonic_ms();
        line.clear();
        for record in buffer[..got as usize].chunks_exact(EVENT_SIZE) {
            // The two longs of timeval are stepped over: the stamp above is
            // the one this file is read on.
            let at = 2 * std::mem::size_of::<libc::c_long>();
            let type_ = u16::from_ne_bytes([record[at], record[at + 1]]);
            let code = u16::from_ne_bytes([record[at + 2], record[at + 3]]);
            let value = i32::from_ne_bytes([
                record[at + 4],
                record[at + 5],
                record[at + 6],
                record[at + 7],
            ]);
            line.push_str(&format!("{stamp} {type_} {code} {value}\n"));
        }
        // ONE WRITE PER BATCH AND A FLUSH INSIDE IT. This file is read after
        // a boot that may have ended in a reset, so what it holds has to be
        // on the tmpfs before the next poll rather than in a buffer that goes
        // with the process.
        if file.write_all(line.as_bytes()).is_err() {
            fail("the capture file would not take a batch");
        }
        written += line.len() as u64;
    }

    let ended = monotonic_ms();
    let _ = file.write_all(
        format!("# closed at {ended} ms, {written} bytes\n").as_bytes(),
    );
    println!(
        "remarkable-touch-capture: {node} -> {out}, {} ms, {written} bytes",
        ended - started
    );
}
