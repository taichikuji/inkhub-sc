//! The question a finger held on the glass at power-on now asks.
//!
//! Until round 2 the finger hold was a one-way door: it could take a tablet
//! from InkHub to stock and there was no gesture at all in the other
//! direction, so from a stock boot the only way back to InkHub was
//! `--select inkhub` over the cable. This program is what makes the Settings
//! row that restarts into stock honest, because it is what lets the page say
//! on the screen how the owner gets back.
//!
//! WHO STARTS IT. `tools/remarkable-boot-touch`, which `select.sh` runs above
//! the startup preference on every boot with a payload installed. On a
//! contact the probe prints its own line and **execs** this binary with three
//! things in argv and no descriptor: the touch node's path, the number of
//! slots that held a tracking id when it asked, and the path of
//! `chooser.pgm`. The exec replaces the process, so this program's exit
//! status is the probe's, and that status is the answer channel: 3 is InkHub,
//! 0 is stock, 2 is unavailable, and 1 is never returned because 1 is the
//! probe's own "no contact" and is the boot that still runs the preference
//! and the boot counter.
//!
//! WHAT IT WILL NOT DO. It writes nothing: not the counter, not the window,
//! not the session mark, not the run mark and not a preference either. Its
//! answer is its exit status and its one line to stderr. The six bytes an
//! InkHub answer earns in `preferences/startup` belong to select.sh, which
//! already owns `$root` and already syncs, so there is one writer of that
//! file on this board rather than two. The one exception is `--dump`, a
//! bench flag the unit never passes.
//!
//! IT IS NOT A SESSION AND MUST NOT LOOK LIKE ONE. `libra2_ui::fb::Framebuffer`
//! on this board creates a sealed memfd surface and BINDS the display owner's
//! socket at /run/inkhub-startup/display.sock, which is right for a session
//! and wrong for a selector: it would leave a socket behind in /run on a boot
//! whose next act is starting either xochitl or a session that binds that same
//! path itself. So this copies what the session's splash does and not the API
//! it does it through: the vendored crate directly, one GC16 full, one bounded
//! wait, and no server anywhere.
//!
//! THE GPL. It drives this panel, so on the reMarkable 2 it links the
//! vendored software TCON, which is GPL-3.0-or-later, and this binary is
//! GPL-3.0-or-later in effect exactly as `remarkable-session` is.
//! docs/platform-sdk.md says so by name.

#[path = "remarkable/chooser.rs"]
mod chooser;
#[path = "remarkable/stop.rs"]
mod stop;
#[path = "remarkable/touch.rs"]
mod touch;

use std::cell::Cell;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[path = "remarkable/chooser_panel.rs"]
mod chooser_panel;

/// `struct input_event` as this userspace sees it: two longs of timeval, then
/// type, code, value.
///
/// Written out here rather than borrowed from `inkhub-platform-linux`, whose
/// own copy is private and belongs to an `Input` that opens nodes by
/// capability and watches the power key. This program opens exactly the one
/// node the probe handed it and reads nothing else.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct InputEvent {
    tv_sec: libc::c_long,
    tv_usec: libc::c_long,
    kind: u16,
    code: u16,
    value: i32,
}

/// `struct input_absinfo`: value, minimum, maximum, fuzz, flat, resolution.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

fn eviocgabs(abs: u32) -> libc::c_ulong {
    // _IOR('E', 0x40 + abs, struct input_absinfo)
    (2 << 30)
        | ((b'E' as libc::c_ulong) << 8)
        | ((0x40 + abs) as libc::c_ulong)
        | ((std::mem::size_of::<AbsInfo>() as libc::c_ulong) << 16)
}

/// The touch node: the probe's own descriptor, handed across the exec, or an
/// open by path when there is none (a bench run by hand).
///
/// THE DESCRIPTOR IS THE PROBE'S AND IT NEVER CLOSES IN BETWEEN, which is the
/// bench's correction of 18 September 2026. The first build opened the node
/// here, after the frame, and heard nothing for its whole fifteen seconds on
/// two runs where the owner chose a tile: this board's driver drops the
/// controller's power when the node's last client closes (`pt_mt_close` is
/// `pm_runtime_put`), the probe's exec was that close, and the open that
/// followed four seconds later woke the controller with the owner's finger
/// still tapping, which it took for its resting baseline. So the node stays
/// open from the probe's first look to this program's last, and the touch
/// rule is kept by DISCARDING instead: when the frame is on the glass the
/// queue is drained and thrown away, so nothing that landed before the tiles
/// were visible can answer them, and a finger still down at that moment
/// delivers only a lift with no start behind it, which the reader counts and
/// ignores.
struct Node {
    fd: OwnedFd,
    path: PathBuf,
}

impl Node {
    /// Take over the descriptor the probe left open across the exec. None
    /// when the number names nothing open, and the caller opens by path.
    fn adopt(raw: i32, path: &Path) -> Option<Self> {
        // SAFETY: a query on a descriptor number, which fails cleanly on a
        // number that is not open.
        let flags = unsafe { libc::fcntl(raw, libc::F_GETFD) };
        if raw < 3 || flags < 0 {
            return None;
        }
        // It crossed one exec by design and must not cross another.
        // SAFETY: the same descriptor, found open a line above.
        unsafe { libc::fcntl(raw, libc::F_SETFD, flags | libc::FD_CLOEXEC) };
        // SAFETY: this process inherited `raw` and nothing else owns it.
        Some(Self { fd: unsafe { OwnedFd::from_raw_fd(raw) }, path: path.to_path_buf() })
    }

    /// Throw away whatever is queued, and say how many records that was.
    fn discard(&self) -> io::Result<usize> {
        let mut thrown = 0;
        loop {
            let batch = self.drain()?;
            if batch.is_empty() {
                return Ok(thrown);
            }
            thrown += batch.len();
        }
    }

    fn open(path: &Path) -> io::Result<Self> {
        let c_path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
            .map_err(|_| io::Error::other("the node path has a nul in it"))?;
        // SAFETY: a plain open of a path this process owns.
        let raw = unsafe {
            libc::open(c_path.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC)
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a fresh descriptor this process owns.
        Ok(Self { fd: unsafe { OwnedFd::from_raw_fd(raw) }, path: path.to_path_buf() })
    }

    /// The kernel's own last value of one multitouch axis for every slot.
    ///
    /// EVIOCGMTSLOTS: the buffer's first word names the axis and the rest are
    /// one value per slot. None when the node reports no slot axis or refuses
    /// the ioctl, and the reader then starts with no coordinates, as it did.
    fn slot_axis(&self, code: u16) -> Option<Vec<i32>> {
        let mut slot = AbsInfo::default();
        // SAFETY: repr(C) and sized as the ioctl declares.
        let got = unsafe {
            libc::ioctl(self.fd.as_raw_fd(), eviocgabs(chooser::ABS_MT_SLOT as u32), &mut slot)
        };
        if got != 0 || slot.minimum != 0 || slot.maximum < 0 {
            return None;
        }
        let count = (slot.maximum as usize + 1).min(64);
        let mut buffer = vec![0i32; count + 1];
        buffer[0] = i32::from(code);
        // _IOC(_IOC_READ, 'E', 0x0a, len)
        let request = (2 as libc::c_ulong) << 30
            | ((b'E' as libc::c_ulong) << 8)
            | 0x0a
            | (((buffer.len() * 4) as libc::c_ulong) << 16);
        // SAFETY: a buffer of exactly the length the request declares.
        let got = unsafe { libc::ioctl(self.fd.as_raw_fd(), request, buffer.as_mut_ptr()) };
        (got >= 0).then(|| buffer[1..].to_vec())
    }

    /// The node's own axis range, which is what a sensor coordinate means.
    ///
    /// A node that reports no range at all cannot be mapped to the glass, and
    /// a chooser that guessed one would put a tap in the wrong tile and start
    /// the other system. So it is a refusal, which is stock.
    fn range(&self) -> io::Result<(i32, i32, i32, i32)> {
        let mut x = AbsInfo::default();
        let mut y = AbsInfo::default();
        // SAFETY: both are repr(C) and sized as the ioctl declares.
        unsafe {
            libc::ioctl(self.fd.as_raw_fd(), eviocgabs(chooser::ABS_MT_POSITION_X as u32), &mut x);
            libc::ioctl(self.fd.as_raw_fd(), eviocgabs(chooser::ABS_MT_POSITION_Y as u32), &mut y);
        }
        if x.maximum <= x.minimum || y.maximum <= y.minimum {
            return Err(io::Error::other(format!(
                "{} gave x {}..{} y {}..{}, which is no range at all",
                self.path.display(),
                x.minimum,
                x.maximum,
                y.minimum,
                y.maximum
            )));
        }
        Ok((x.minimum, x.maximum, y.minimum, y.maximum))
    }

    /// Wait up to `slice` for something to read. False when the slice ran out
    /// with nothing there.
    fn ready(&self, slice: Duration) -> io::Result<bool> {
        let mut pfd = libc::pollfd { fd: self.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ms = slice.as_millis().min(i32::MAX as u128) as i32;
        // SAFETY: one descriptor this process owns, for one poll.
        let ready = unsafe { libc::poll(&mut pfd, 1, ms) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            // A stop asked for while this waits: the loop above reads the
            // flag and leaves, which quiesces the panel on the way out.
            if error.kind() == io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(error);
        }
        Ok(ready > 0)
    }

    /// Whatever is waiting, as records, one per `input_event` the kernel
    /// wrote. Never blocks: the node is open non-blocking.
    fn drain(&self) -> io::Result<Vec<chooser::Record>> {
        let mut events = [InputEvent::default(); 32];
        let size = std::mem::size_of::<InputEvent>();
        // SAFETY: a read into a buffer of exactly this many bytes.
        let got = unsafe {
            libc::read(self.fd.as_raw_fd(), events.as_mut_ptr() as *mut libc::c_void,
                size * events.len())
        };
        if got < 0 {
            let error = io::Error::last_os_error();
            if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) {
                return Ok(Vec::new());
            }
            return Err(error);
        }
        let count = got as usize / size;
        Ok(events[..count]
            .iter()
            .map(|e| chooser::Record { kind: e.kind, code: e.code, value: e.value })
            .collect())
    }
}

struct Arguments {
    node: PathBuf,
    /// The probe's own EVIOCGMTSLOTS answer, for this program's line and for
    /// nothing else: it carries no coordinate, so it could not be placed in a
    /// tile even if the decision wanted it, and the decision never sees it.
    slots: String,
    asset: PathBuf,
    /// The probe's own descriptor on the node, left open across the exec so
    /// the controller never sleeps between the two programs. Absent on a
    /// bench run by hand, and the node is then opened by path.
    fd: Option<i32>,
    /// The bench flag: the composed frame as a PGM, written before it is
    /// driven, so the pixels an operator photographed can be held against the
    /// pixels this program meant. The unit never passes it and select.sh
    /// never passes it.
    dump: Option<PathBuf>,
}

fn parse(argv: &[String]) -> Option<Arguments> {
    let mut positional: Vec<&String> = Vec::new();
    let mut dump = None;
    let mut i = 0;
    while i < argv.len() {
        if argv[i] == "--dump" && i + 1 < argv.len() {
            dump = Some(PathBuf::from(&argv[i + 1]));
            i += 2;
            continue;
        }
        if argv[i].starts_with("--") {
            return None;
        }
        positional.push(&argv[i]);
        i += 1;
    }
    if positional.len() != 3 && positional.len() != 4 {
        return None;
    }
    let fd = match positional.get(3) {
        Some(text) => Some(text.parse::<i32>().ok().filter(|n| *n >= 3)?),
        None => None,
    };
    Some(Arguments {
        node: PathBuf::from(positional[0]),
        slots: positional[1].clone(),
        asset: PathBuf::from(positional[2]),
        fd,
        dump,
    })
}

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(arguments) = parse(&argv) else {
        eprintln!(
            "usage: remarkable-boot-chooser NODE SLOTS ASSET [FD] [--dump PATH]\n\
             remarkable-boot-touch execs this with the node it opened, the slot count it \
             read, the path of chooser.pgm and its own open descriptor on the node"
        );
        return chooser::EXIT_UNAVAILABLE;
    };

    // The same SIGTERM and SIGINT shape the session installs: the handler
    // sets a flag, the loop reads it and leaves, and the ordinary end of this
    // program quiesces the panel and puts the governor back. It is not the
    // backstop: inkhub-select.service's own ExecStopPost runs the neutral
    // helper after the main process is gone, whatever took it.
    if let Err(error) = stop::install() {
        eprintln!("remarkable-boot-chooser: the stop handler would not install: {error}");
    }

    // THE PROFILE, READ ONCE IN main AND HANDED DOWN AS VALUES. `current()`
    // is a OnceLock off /proc/device-tree/model with no override, so it
    // answers None in the container and nothing below main may ask it
    // anything. The mirrors go through the ACCESSORS rather than through
    // `current().input`, because the accessors carry the
    // LIBRA2_TOUCH_MIRROR_X/_Y overrides, which is the mechanism round 1's
    // bench used to fix a wrong mirror over the cable without a rebuild. On a
    // session a wrong mirror misplaces a tap; here it starts the other
    // system, so this is exactly the program that must keep the override.
    let Some(profile) = libra2_ui::platform::current() else {
        eprintln!("remarkable-boot-chooser: this board is not one this chooser knows, so stock");
        return chooser::EXIT_UNAVAILABLE;
    };
    let size = (profile.display.width as usize, profile.display.height as usize);
    let mirrors =
        (libra2_ui::platform::touch_mirror_x(), libra2_ui::platform::touch_mirror_y());
    let tiles = chooser::Tiles::for_panel(size.0, size.1);
    let started = Instant::now();
    let deadline_at = started + chooser::DEADLINE;

    // THE ASSET BEFORE THE PANEL, because its picture IS the question. A
    // chooser that opened the TCON, flashed the init clear and then found it
    // had nothing to ask would have taken a boot nobody meant to interrupt
    // and given it a white panel and fifteen seconds of silence. Read twice
    // on purpose: once here to decide whether to open the panel at all, and
    // once inside the draw, which is the function the tests hold to a sink.
    let frame = match chooser::asset_frame(&arguments.asset, size) {
        Ok(frame) => frame,
        Err(reason) => {
            eprintln!(
                "remarkable-boot-chooser: {reason}, so no question is drawn and this boot is \
                 stock. The build host is where a payload without it should have been refused."
            );
            return chooser::EXIT_STOCK;
        }
    };
    if let Some(path) = arguments.dump.as_ref() {
        match chooser::dump(path, &frame) {
            Ok(()) => println!("remarkable-boot-chooser: the composed frame is at {}", path.display()),
            Err(error) => eprintln!("remarkable-boot-chooser: {} was not written: {error}", path.display()),
        }
    }
    drop(frame);

    let frame_at: Cell<Option<Instant>> = Cell::new(None);
    let counts: Cell<(u32, u32)> = Cell::new((0, 0));
    let opened: Cell<bool> = Cell::new(false);
    let discarded: Cell<usize> = Cell::new(0);

    let (choice, ended, said) = chooser::sequence(
        // 1. The open, which is the init clear and the governor hold
        //    together: `open_with_surface` runs `check_device` and
        //    `real_time_is_available()?` BEFORE `governor.hold()`, and a
        //    `Swtcon::open_with` failure restores the governor itself, so
        //    every way this can fail leaves nothing held and nothing to put
        //    back. It does not wait for fb0 or for a .wbf: a selector that
        //    waited on a device check would be a selector that delayed stock
        //    over a tablet that cannot draw at all.
        || {
            chooser_panel::Panel::open()
                .map_err(|e| format!("the panel would not open: {e}"))
        },
        // 2. The asset into the surface, one GC16 full over the whole panel,
        //    one wait bounded by this program's own deadline.
        |display| {
            // SAFETY: the surface lives as long as the Display, by
            // `surface_ptr`'s own contract.
            let surface = unsafe {
                let (ptr, len) = display.surface();
                std::slice::from_raw_parts_mut(ptr, len)
            };
            let left = deadline_at.saturating_duration_since(Instant::now());
            chooser::draw(display, surface, size, &arguments.asset, left)?;
            frame_at.set(Some(Instant::now()));
            Ok(())
        },
        // 3. The node, then the wait.
        |_display| {
            let node = match arguments.fd.and_then(|fd| Node::adopt(fd, &arguments.node)) {
                Some(node) => node,
                None => Node::open(&arguments.node)
                    .map_err(|e| format!("{} would not open: {e}", arguments.node.display()))?,
            };
            // EVERYTHING BEFORE THE TILES WERE ON THE GLASS IS THROWN AWAY,
            // so a tap that raised the question cannot also answer it.
            let thrown = node.discard().map_err(|e| {
                format!("{} would not be read: {e}", arguments.node.display())
            })?;
            discarded.set(thrown);
            let range = node.range().map_err(|e| e.to_string())?;
            let mut reader = chooser::Reader::new(tiles, range, size, mirrors);
            // WHERE EVERY SLOT LAST WAS, from the kernel, so a tile tap in the
            // column of the taps that raised the question can still be placed
            // (protocol B sends no X for it). See `Reader::seed`.
            if let (Some(xs), Some(ys)) = (
                node.slot_axis(chooser::ABS_MT_POSITION_X),
                node.slot_axis(chooser::ABS_MT_POSITION_Y),
            ) {
                for (slot, (x, y)) in xs.iter().zip(ys.iter()).enumerate() {
                    reader.seed(slot, *x, *y);
                }
            }
            opened.set(true);
            // THE BOUND STARTS AT THE FRAME and not at the first contact, so
            // an owner who lifts, sees nothing happen and taps again is
            // answered by the second tap.
            let bound_at = frame_at.get().unwrap_or_else(Instant::now) + chooser::BOUND;
            let answer = 'wait: loop {
                if stop::requested() {
                    break 'wait (chooser::Choice::Stock, chooser::Ended::Stopped);
                }
                let now = Instant::now();
                // Whichever runs out first, and the line says which it was.
                let (until, ended) = if deadline_at <= bound_at {
                    (deadline_at, chooser::Ended::Deadline)
                } else {
                    (bound_at, chooser::Ended::Bound)
                };
                if now >= until {
                    break 'wait (chooser::on_expiry(reader.whole(), reader.unstarted()), ended);
                }
                if node.ready(until.saturating_duration_since(now)).map_err(|e| {
                    format!("{} would not be waited on: {e}", arguments.node.display())
                })? {
                    for record in node.drain().map_err(|e| {
                        format!("{} would not be read: {e}", arguments.node.display())
                    })? {
                        if let Some(choice) = reader.record(record) {
                            counts.set((reader.whole(), reader.unstarted()));
                            break 'wait (choice, chooser::Ended::Tap);
                        }
                    }
                }
                counts.set((reader.whole(), reader.unstarted()));
            };
            counts.set((reader.whole(), reader.unstarted()));
            Ok(answer)
        },
        // 4. The park and the blank, on every path out, with the governor put
        //    back. It takes no bound and this program cannot give it one: the
        //    crate's own flush timeout is thirty seconds, which is why the
        //    unit budgets 90 s for the whole start.
        |display| display.quiesce().map_err(|e| format!("{e}")),
    );

    for line in said {
        eprintln!("remarkable-boot-chooser: {line}");
    }
    let (whole, unstarted) = counts.get();
    eprintln!(
        "remarkable-boot-chooser: node {} ({}, {} record(s) from before the frame thrown away, \
         probe read {} slot(s) held), mirrors x={} y={}, \
         tiles split {} band {}, {} whole contact(s), {} unstarted lift(s), ended: {}, \
         answered {} after {} ms",
        arguments.node.display(),
        if !opened.get() {
            "never opened"
        } else if arguments.fd.is_some() {
            "the probe's own descriptor"
        } else {
            "opened by path"
        },
        discarded.get(),
        arguments.slots,
        mirrors.0,
        mirrors.1,
        tiles.split,
        tiles.band,
        whole,
        unstarted,
        ended.word(),
        choice.word(),
        started.elapsed().as_millis()
    );
    choice.status()
}
