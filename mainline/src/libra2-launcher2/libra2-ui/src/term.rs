//! The terminal: busybox ash on a PTY, a vt100 grid, and the bytes between.
//!
//! docs/terminal-survey.md is the survey this implements and
//! docs/plans/round-7-terminal.md is the brief. The three decisions that shape
//! every line below:
//!
//!   - **Emulation is `vt100`, not ours.** Bytes go in through `process`,
//!     cells come out through `screen().cell()`, and the scrollback is the
//!     crate's. The only thing this module adds to the emulator is the two
//!     answers `vt100` deliberately does not give - DSR and DA - which it
//!     hands us through `unhandled_csi`.
//!   - **There is no reader thread.** The launcher is `unsafe-single-threaded`
//!     Slint, so the PTY master joins the pollfd array in libra2-ui/src/input.rs and the
//!     main loop drains it. A channel and a thread would need a Slint event
//!     loop this binary does not run.
//!   - **The grid is diffed, not repainted.** Everything below the emulator is
//!     about producing the smallest honest set of rectangles for one frame,
//!     because on this panel a rectangle IS the refresh: nothing here issues an
//!     ioctl, and the driver picks DU for a two-level rect and GC16 otherwise
//!     (DEVIATIONS 235 and 238). Writing 18x36 pixels is how a keystroke echo
//!     stays cheap.
//!
//! The whole of this file except [`Session`] is pure: transcripts in, grids
//! and rectangles out, which is what lets `cargo test` on a build host prove
//! the emulation, the key mapping and the damage arithmetic with no device and
//! no shell.

use std::io::{Read, Write};
use std::os::unix::io::{AsRawFd, FromRawFd, RawFd};

/// Columns.
///
/// 68, and the number is derived rather than chosen: the panel is 1264 px
/// wide, the cell is 18 px (build.rs, measured off the face at 29 px), and 68
/// of them is 1224 with 20 px of bezel margin at each end. It lands on
/// docs/terminal-survey.md's own figure for KOReader's terminal on this panel,
/// which is the same face at about the same size, so the survey's number and
/// ours were arrived at the same way rather than one copying the other.
pub const COLS: u16 = 68;

/// Rows.
///
/// Derived, and now derived in code rather than in a comment: the grid runs
/// from below the page rule to the top of the keyboard band, and whole cells
/// of 36 px are all that fits in it. The keyboard is up for the whole life of
/// this page - a terminal you cannot type into is a picture of a terminal - so
/// this is the only height there is.
///
/// IT IS THE STRIP BAND, not the plain one. Round 7h put a terminal key strip
/// above the stock board (DEVIATIONS 260 and 268), the band grew by one row of
/// 120 px, and the grid is the only thing on this page that can give it back.
/// The number was 21 and is 17. That is the price of a Ctrl key, and it is
/// paid here in the open rather than by letting the board and the grid write
/// over each other: the cells are rasterised into the surface after Slint has
/// drawn, so an overlap would not look like an overlap, it would look like a
/// keyboard that had vanished.
pub const ROWS: u16 =
    ((crate::keyboard::STRIP_TOP as usize - crate::termdraw::GRID_TOP)
        / crate::termdraw::CELL_H) as u16;

/// Lines kept above the top of the screen, paged by a swipe.
///
/// Three hundred. Quill OS keeps 5000 and KOReader keeps whatever its text
/// widget holds; both run on devices with more memory to spare than this one,
/// and 300 lines at 68 columns is a little over half a megabyte of cells,
/// which is the most a 509 MB device should spend on scrollback it can page
/// through a screen at a time.
pub const SCROLLBACK: usize = 300;

/// How many rows a swipe pages by. One screen less two lines of overlap, which
/// is what every pager on this device does with a page turn.
pub const SCROLL_STEP: usize = ROWS as usize - 2;

/// Dirty rows in one frame at or above which the whole grid is redrawn as one
/// rectangle instead of several.
///
/// Two thirds of the screen. Below it, a handful of small rectangles is
/// cheaper than one big one and each of them is a two-level rect the driver
/// resolves as DU. Above it, the small rectangles are neither small nor few -
/// a scrolling burst dirties most of the screen every frame - and one whole
/// rectangle is both fewer writes and a single update instead of fourteen.
/// This is the "scroll-heavy burst" rule from the survey, expressed as the
/// only lever this launcher has: what gets written, since nothing here asks
/// for a waveform. See DEVIATIONS 258.
pub const FULL_REPAINT_ROWS: usize = (ROWS as usize * 2) / 3;

// ------------------------------------------------------------------ the grid

/// One cell, reduced to what a one-bit grid can show.
///
/// Colour is not in here and that is deliberate rather than unfinished: the
/// panel is driven with DU only while a rectangle is two-level, so a coloured
/// `ls` listing drawn in greys would cost a full GC16 on every line of it.
/// The colour sequences are parsed - the test at the bottom feeds a real
/// coloured listing through and reads the text back - and then dropped.
/// Inverse and underline survive because both are two-level and both carry
/// information a reader needs: `top` draws its header in reverse video and
/// nothing else on the screen tells you it is a header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: char,
    pub inverse: bool,
    pub underline: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Cell { ch: ' ', inverse: false, underline: false }
    }
}

/// One frame of the grid, as the rasteriser wants it.
///
/// THE CURSOR IS ALREADY IN HERE, as an inverted cell, and that is what makes
/// the damage arithmetic below a plain cell diff. The brief and the survey
/// both say the cursor is a static inverted cell and never blinks; making it
/// part of the snapshot means a cursor that moves is damage in exactly the
/// same way a character that changes is, with no second code path to keep in
/// step. The platform's own `cursor_flash_cycle` is already zero for the same
/// reason (main.rs), so nothing anywhere in this binary repaints on a timer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grid {
    pub cells: Vec<Cell>,
    pub cols: u16,
    pub rows: u16,
    /// Whether this frame was taken while the alternate screen was up. A
    /// change in it forces a whole-grid redraw: entering `top` or leaving
    /// `vi` replaces every cell, and pretending otherwise produces a screen
    /// assembled out of two different programs' rectangles.
    pub alt: bool,
    /// How far back the scrollback is paged, for the same reason.
    pub back: usize,
}

impl Grid {
    pub fn blank(rows: u16, cols: u16) -> Self {
        Grid {
            cells: vec![Cell::default(); rows as usize * cols as usize],
            cols,
            rows,
            alt: false,
            back: 0,
        }
    }

    pub fn at(&self, row: u16, col: u16) -> Cell {
        self.cells[row as usize * self.cols as usize + col as usize]
    }

    /// The visible text of one row, trailing blanks trimmed.
    ///
    /// For the tests and for libra2-preview/src/main.rs, which prints the grid it
    /// rendered so a shot can be read as text as well as looked at. The
    /// launcher itself walks cells and never needs a String, which is why this
    /// is allowed to look dead here.
    #[allow(dead_code)]
    pub fn line(&self, row: u16) -> String {
        let start = row as usize * self.cols as usize;
        let s: String =
            self.cells[start..start + self.cols as usize].iter().map(|c| c.ch).collect();
        s.trim_end().to_string()
    }
}

/// Read the emulator's screen into a frame.
pub fn snapshot(screen: &vt100::Screen) -> Grid {
    let (rows, cols) = screen.size();
    let mut g = Grid::blank(rows, cols);
    g.alt = screen.alternate_screen();
    g.back = screen.scrollback();
    for row in 0..rows {
        for col in 0..cols {
            let Some(c) = screen.cell(row, col) else { continue };
            // A wide character's continuation cell carries no contents of its
            // own; leaving it blank is what makes the cell after a CJK glyph
            // paper rather than a repeat of it.
            let ch = c.contents().chars().next().unwrap_or(' ');
            g.cells[row as usize * cols as usize + col as usize] =
                Cell { ch, inverse: c.inverse(), underline: c.underline() };
        }
    }
    // The cursor, drawn by inverting the cell it is on. Not while the reader
    // has paged back: the cursor belongs to the live screen and drawing it
    // over history would be a lie about where typing would go.
    if !screen.hide_cursor() && g.back == 0 {
        let (r, c) = screen.cursor_position();
        if r < rows && c < cols {
            let i = r as usize * cols as usize + c as usize;
            g.cells[i].inverse = !g.cells[i].inverse;
        }
    }
    g
}

// ----------------------------------------------------------------- the damage

/// A rectangle of CELLS that has to be redrawn. Half open: `row1` and `col1`
/// are one past the last row and column in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub row0: u16,
    pub col0: u16,
    pub row1: u16,
    pub col1: u16,
}

impl Rect {
    /// How many cells this rectangle covers. The unit the preview harness
    /// measures a keystroke's cost in, and unused by the launcher.
    #[allow(dead_code)]
    pub fn cells(&self) -> usize {
        (self.row1 - self.row0) as usize * (self.col1 - self.col0) as usize
    }
}

/// What changed between two frames, as the fewest rectangles that cover it.
///
/// The shape of the answer is chosen for the panel rather than for the
/// arithmetic. Each row contributes at most one span, from its first changed
/// column to its last, because a row with two changed words at either end
/// still costs one write of one run of memory and two rectangles would cost
/// two panel updates for the same ink. Runs of consecutive dirty rows are then
/// merged into one rectangle over the union of their spans, for the same
/// reason: a shell printing a paragraph dirties every row of it, and twelve
/// stacked rectangles is twelve updates where one does the job.
///
/// Above [`FULL_REPAINT_ROWS`] dirty rows the answer is one rectangle over the
/// whole grid, and so it is whenever the alternate screen or the scrollback
/// position has moved. Both of those replace every cell on the screen.
pub fn damage(old: &Grid, new: &Grid) -> Vec<Rect> {
    let whole = vec![Rect { row0: 0, col0: 0, row1: new.rows, col1: new.cols }];
    if old.rows != new.rows || old.cols != new.cols || old.alt != new.alt || old.back != new.back {
        return whole;
    }

    // One span per row, or none where the row is unchanged.
    let mut spans: Vec<Option<(u16, u16)>> = Vec::with_capacity(new.rows as usize);
    let mut dirty_rows = 0usize;
    for r in 0..new.rows {
        let base = r as usize * new.cols as usize;
        let mut first = None;
        let mut last = 0u16;
        for c in 0..new.cols {
            if old.cells[base + c as usize] != new.cells[base + c as usize] {
                if first.is_none() {
                    first = Some(c);
                }
                last = c;
            }
        }
        match first {
            Some(f) => {
                dirty_rows += 1;
                spans.push(Some((f, last + 1)));
            }
            None => spans.push(None),
        }
    }

    if dirty_rows == 0 {
        return Vec::new();
    }
    if dirty_rows >= FULL_REPAINT_ROWS {
        return whole;
    }

    let mut out = Vec::new();
    let mut run: Option<Rect> = None;
    for (r, span) in spans.iter().enumerate() {
        let r = r as u16;
        match (span, &mut run) {
            (Some((c0, c1)), Some(rect)) => {
                rect.row1 = r + 1;
                rect.col0 = rect.col0.min(*c0);
                rect.col1 = rect.col1.max(*c1);
            }
            (Some((c0, c1)), None) => {
                run = Some(Rect { row0: r, col0: *c0, row1: r + 1, col1: *c1 });
            }
            (None, slot @ Some(_)) => {
                out.push(slot.take().expect("just matched Some"));
            }
            (None, None) => {}
        }
    }
    if let Some(rect) = run {
        out.push(rect);
    }
    out
}

// ------------------------------------------------------------ keys, as bytes

/// Slint's own code points for the keys that are not text. Named rather than
/// written inline, because they are `slint::platform::Key`'s values and a
/// literal `'\u{f702}'` in a match arm is a number nobody can check.
mod key {
    pub const BACKSPACE: char = '\u{0008}';
    pub const TAB: char = '\u{0009}';
    pub const RETURN: char = '\u{000a}';
    pub const ESCAPE: char = '\u{001b}';
    pub const DELETE: char = '\u{007f}';
    pub const UP: char = '\u{f700}';
    pub const DOWN: char = '\u{f701}';
    pub const LEFT: char = '\u{f702}';
    pub const RIGHT: char = '\u{f703}';
    pub const HOME: char = '\u{f729}';
    pub const END: char = '\u{f72b}';
    pub const PAGE_UP: char = '\u{f72c}';
    pub const PAGE_DOWN: char = '\u{f72d}';
    /// Everything Slint gives a private-use code point rather than a
    /// character: the function keys, the media keys. None of them is a byte a
    /// shell wants, and sending the code point as UTF-8 would put three bytes
    /// of nonsense on the line.
    pub const PRIVATE_FIRST: char = '\u{f700}';
    pub const PRIVATE_LAST: char = '\u{f8ff}';

    /// The MODIFIER keys, which Slint numbers 0x10 to 0x18 rather than putting
    /// in the private-use block: Shift, Control, Alt, AltGr, CapsLock and the
    /// right-hand Shift, Control and Meta (i-slint-common/key_codes.rs).
    ///
    /// They arrive here as key events of their own, and they have to, because
    /// that is how Slint is told a modifier is down: the keyboard's Ctrl
    /// dispatches a `Key::Control` press, then the keystroke, then the
    /// release, and Slint's own modifier state is what the terminal page then
    /// reads back out of the event. See keyboard::dispatch.
    ///
    /// So they reach this function, and every one of them puts NOTHING on the
    /// line. Without this arm, Control's own 0x11 would fall through to the
    /// control-code arm below with `ctrl` already true, find no mapping for
    /// itself, and be sent raw - which is XON, and would unwedge or wedge the
    /// far end for reasons nobody could trace back to a key press.
    pub const MODIFIER_FIRST: char = '\u{0010}';
    pub const MODIFIER_LAST: char = '\u{0018}';
}

/// What one Slint key event puts on the line.
///
/// `ctrl` is the event's own control modifier, taken from Slint rather than
/// inferred. Round 7 shipped this mapping with nothing on the device able to
/// set the flag, and said so in DEVIATIONS 260; round 7h's terminal key strip
/// sets it, by dispatching a real `Key::Control` press round the keystroke, so
/// nothing here had to change to make Ctrl-C work.
///
/// `app_cursor` is DECCKM, which the emulator tracks. `vi` and `less` turn it
/// on and then expect `ESC O A` where a plain shell expects `ESC [ A`; sending
/// the wrong one moves the cursor in some programs and prints `OA` in others.
pub fn key_bytes(text: &str, ctrl: bool, app_cursor: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for ch in text.chars() {
        let cursor = |c: u8| {
            if app_cursor {
                vec![0x1b, b'O', c]
            } else {
                vec![0x1b, b'[', c]
            }
        };
        let bytes: Vec<u8> = match ch {
            // 0x7f, not 0x08. busybox lineedit reads DEL as erase and treats
            // BS as the cursor-left it also is, so backspace on 0x08 walks the
            // caret backwards over a line it never shortens.
            key::BACKSPACE => vec![0x7f],
            // CR, not LF. The line discipline is in ICRNL, which is what turns
            // the return key into the newline the shell reads.
            key::RETURN => vec![0x0d],
            key::TAB => vec![0x09],
            key::ESCAPE => vec![0x1b],
            key::DELETE => vec![0x1b, b'[', b'3', b'~'],
            key::UP => cursor(b'A'),
            key::DOWN => cursor(b'B'),
            key::RIGHT => cursor(b'C'),
            key::LEFT => cursor(b'D'),
            key::HOME => vec![0x1b, b'[', b'H'],
            key::END => vec![0x1b, b'[', b'F'],
            key::PAGE_UP => vec![0x1b, b'[', b'5', b'~'],
            key::PAGE_DOWN => vec![0x1b, b'[', b'6', b'~'],
            c if (key::PRIVATE_FIRST..=key::PRIVATE_LAST).contains(&c) => Vec::new(),
            // The modifier keys themselves. Before the ctrl arm, deliberately:
            // Control's own code point arrives with `ctrl` already true.
            c if (key::MODIFIER_FIRST..=key::MODIFIER_LAST).contains(&c) => Vec::new(),
            c if ctrl => match ctrl_code(c) {
                Some(b) => vec![b],
                // Ctrl and a key with no control code - a digit, an accent -
                // is the key on its own, which is what every terminal does.
                None => c.to_string().into_bytes(),
            },
            // Any other control character arrives from nothing this device
            // has. Dropped rather than passed on: a stray 0x01 on the line
            // would be a Ctrl-A nobody pressed.
            c if (c as u32) < 0x20 => Vec::new(),
            c => c.to_string().into_bytes(),
        };
        out.extend_from_slice(&bytes);
    }
    out
}

/// The control code for a key held with Ctrl, or none.
///
/// The ASCII rule and nothing cleverer: Ctrl clears bits 6 and 7, so `a` and
/// `A` both give 0x01, and the six punctuation keys that carry the remaining
/// codes give what their upper-case form gives.
pub fn ctrl_code(c: char) -> Option<u8> {
    let u = c.to_ascii_uppercase();
    match u {
        'A'..='Z' => Some(u as u8 - b'@'),
        '@' => Some(0x00),
        '[' => Some(0x1b),
        '\\' => Some(0x1c),
        ']' => Some(0x1d),
        '^' => Some(0x1e),
        '_' => Some(0x1f),
        '?' => Some(0x7f),
        // Ctrl-Space is NUL on every terminal that has a Ctrl key.
        ' ' => Some(0x00),
        _ => None,
    }
}

// ------------------------------------------------- the answers vt100 will not

/// What the emulator has to say back to the program on the other end.
///
/// `vt100` answers no queries at all - docs/terminal-survey.md verified it -
/// and hands everything it does not implement to `unhandled_csi`. Two of those
/// need an answer or a program hangs waiting for one:
///
///   - **DSR, `CSI 6 n`.** busybox lineedit only asks when
///     FEATURE_EDITING_ASK_TERMINAL is compiled in, which our defconfig leaves
///     off, but `stty size` on a pipe and several curses programs ask
///     unconditionally and then block on the read.
///   - **DA, `CSI c`.** The identification a program uses to decide what it may
///     send. `ESC [ ? 1 ; 2 c` is "VT100 with the advanced video option",
///     which is what we are: a grid with reverse video and underline and no
///     colour it can show.
///
/// Everything else is counted and dropped. The count is not decoration: it is
/// the number that says whether the fallback in the brief - alacritty_terminal
/// - is ever needed, and it is printed when the page closes.
#[derive(Default)]
pub struct Answers {
    /// Bytes owed to the shell, drained by the loop and written to the master.
    pub pending: Vec<u8>,
    /// How many sequences went past unhandled, and the last one seen.
    pub unhandled: usize,
    pub last_unhandled: String,
}

impl vt100::Callbacks for Answers {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        _i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let first = params.first().and_then(|p| p.first()).copied();
        match (i1, c) {
            // DSR. The report is one based, and the emulator's cursor is zero
            // based, which is the off-by-one every hand-rolled terminal ships
            // once.
            (None, 'n') if first == Some(6) => {
                let (row, col) = screen.cursor_position();
                self.pending
                    .extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            // DA, primary. `CSI c` and `CSI 0 c` are the same request.
            (None, 'c') if first.unwrap_or(0) == 0 => {
                self.pending.extend_from_slice(b"\x1b[?1;2c");
            }
            _ => {
                self.unhandled += 1;
                self.last_unhandled = format!("CSI {:?} {params:?} {c}", i1.map(char::from));
            }
        }
    }
}

// -------------------------------------------------------------- the shell

/// A shell on a pseudo-terminal, and the emulator reading it.
///
/// The PTY is `libc::openpty` plus fork and exec, with no crate in between,
/// because libc is already a dependency and the survey found every candidate
/// crate to be a wrapper around this call. devpts is mounted by our own init,
/// verified on the dev unit, so unlike KOReader's plugin there is nothing to
/// mount here.
pub struct Session {
    /// The master end. Non-blocking, and in the launcher's pollfd array.
    master: std::fs::File,
    child: libc::pid_t,
    parser: vt100::Parser<Answers>,
    /// True once the shell has gone: a read of zero bytes, or the child
    /// reaped. The page says so in one line and a tap starts another.
    pub exited: bool,
}

impl Session {
    /// Start this board's login shell on a fresh PTY sized to the grid.
    pub fn open(rows: u16, cols: u16) -> std::io::Result<Self> {
        Session::open_with(rows, cols, crate::platform::shell())
    }

    /// The same, with the shell and its environment named.
    ///
    /// THE ENVIRONMENT IS A PROFILE FACT AND WAS THREE C LITERALS. It had
    /// to become one: the Terminal is a page rather than a started app, so
    /// the process forked below inherits nothing and its whole world is
    /// what `execve` is handed. `HOME=/root` is the Kobo's rootfs; both
    /// reMarkables put root's home at `/home/root`, so a shell started
    /// there would begin in a directory that is not there.
    ///
    /// The strings are turned into C strings HERE, before the fork, for
    /// the reason the child's own comment gives: between fork and exec
    /// nothing may allocate.
    pub fn open_with(rows: u16, cols: u16, shell: crate::platform::Shell) -> std::io::Result<Self> {
        Session::open_in(rows, cols, shell.program, &crate::platform::shell_vars(shell))
    }

    /// The same again, with the WHOLE environment handed in.
    ///
    /// ROUND 6 OF THE reMARKABLE 2 PORT. A board that keeps its whole tree
    /// under one private root has more to say to a shell than three
    /// variables: the tree's own `bin` has to be on the PATH or nothing this
    /// build ships is reachable by the name a reader types, and the tree's
    /// root has to be nameable so that what is in that `bin` can find the
    /// rest of it. Which variables those are is a board fact and lives in
    /// `inkhub_platform::shell_env`; what is here is the fork and the exec.
    ///
    /// `env` is the environment ENTIRE - `KEY=VALUE` strings, nothing
    /// inherited and nothing added - because the Terminal is a page rather
    /// than a started app and the process forked below inherits nothing at
    /// all.
    ///
    /// The strings are turned into C strings HERE, before the fork, for the
    /// reason the child's own comment gives: between fork and exec nothing
    /// may allocate.
    pub fn open_in(rows: u16, cols: u16, program: &str, env: &[String]) -> std::io::Result<Self> {
        // A NUL inside any of these is a profile somebody edited wrongly,
        // and it is refused with a reason rather than truncated.
        let cstr = |s: String| {
            std::ffi::CString::new(s)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))
        };
        let program = cstr(program.to_string())?;
        // `-sh`: a leading hyphen is how a shell is told it is a LOGIN
        // shell, and it is argv[0] rather than a flag, so it is built from
        // the program's own basename rather than written out.
        let arg0 = cstr(format!(
            "-{}",
            std::path::Path::new(program.to_str().unwrap_or("sh"))
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("sh")
        ))?;
        let vars = env.iter().cloned().map(cstr).collect::<std::io::Result<Vec<_>>>()?;
        // The pointer array too, built BEFORE the fork: a Vec allocated in the
        // child between fork and exec is the one thing this path may not do.
        let mut envp: Vec<*const libc::c_char> = vars.iter().map(|v| v.as_ptr()).collect();
        envp.push(std::ptr::null());
        let mut master: libc::c_int = -1;
        let mut slave: libc::c_int = -1;
        let mut win = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            // The pixel size is what a full-screen program uses to work out
            // whether it can draw a sixel or a mouse position. Ours is honest:
            // the cell is 18x36 and the grid is that many of them.
            ws_xpixel: cols * crate::termdraw::CELL_W as u16,
            ws_ypixel: rows * crate::termdraw::CELL_H as u16,
        };
        // SAFETY: every pointer is to a live local, and openpty writes exactly
        // the two descriptors and the window size it is given.
        let rc = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut win,
            )
        };
        if rc != 0 {
            return Err(std::io::Error::last_os_error());
        }

        // SAFETY: fork in a single-threaded process. The child touches nothing
        // that allocates before it execs.
        let pid = unsafe { libc::fork() };
        if pid < 0 {
            let e = std::io::Error::last_os_error();
            // SAFETY: both are descriptors this function just made.
            unsafe {
                libc::close(master);
                libc::close(slave);
            }
            return Err(e);
        }
        if pid == 0 {
            // The child. Everything here is async-signal-safe or an exec.
            //
            // SAFETY: single-threaded child between fork and exec.
            unsafe {
                libc::setsid();
                libc::ioctl(slave, libc::TIOCSCTTY, 0);
                libc::dup2(slave, 0);
                libc::dup2(slave, 1);
                libc::dup2(slave, 2);
                if slave > 2 {
                    libc::close(slave);
                }
                libc::close(master);
                // THE ENVIRONMENT ENTIRE, from the profile and nothing else:
                // every one of them was made into a C string before the fork,
                // and the pointer array below was built before it too, so this
                // arm allocates nothing. TERM=xterm because that is what the
                // emulator above implements; neither busybox ash nor bash
                // needs a terminfo entry for it, both emit raw sequences and
                // read their width from TIOCGWINSZ, which openpty has already
                // set.
                let argv = [arg0.as_ptr(), std::ptr::null()];
                let envp = envp.as_ptr();
                libc::execve(program.as_ptr(), argv.as_ptr(), envp);
                // execve only returns on failure, and there is nothing left to
                // say it to: our stderr is the slave the parent is about to
                // read, so the message lands on the grid where the reader can
                // see it.
                let msg = b"cannot start the shell\r\n";
                libc::write(2, msg.as_ptr() as *const libc::c_void, msg.len());
                libc::_exit(127);
            }
        }

        // The parent.
        // SAFETY: the slave belongs to the child now.
        unsafe {
            libc::close(slave);
            let fl = libc::fcntl(master, libc::F_GETFL);
            libc::fcntl(master, libc::F_SETFL, fl | libc::O_NONBLOCK);
        }
        // SAFETY: master is a descriptor this function owns and hands over.
        let file = unsafe { std::fs::File::from_raw_fd(master) };

        Ok(Session {
            master: file,
            child: pid,
            parser: vt100::Parser::new_with_callbacks(rows, cols, SCROLLBACK, Answers::default()),
            exited: false,
        })
    }

    pub fn fd(&self) -> RawFd {
        self.master.as_raw_fd()
    }

    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Whether the program on the far end has asked for application cursor
    /// keys. The key mapping needs it and nothing else does.
    pub fn app_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }

    pub fn unhandled(&self) -> (usize, &str) {
        let cb = self.parser.callbacks();
        (cb.unhandled, cb.last_unhandled.as_str())
    }

    /// Send what a key produced.
    pub fn send(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || self.exited {
            return;
        }
        if let Err(e) = self.master.write_all(bytes) {
            // WouldBlock on a master whose child is not reading is a full
            // buffer, not a fault, and the bytes are lost rather than queued:
            // a queue here would replay a burst of typing at the shell minutes
            // later. Said out loud either way.
            say!("libra2-launcher2: terminal: {} bytes not sent: {e}", bytes.len());
        }
    }

    /// Drain whatever is waiting on the master into the emulator.
    ///
    /// Returns true if anything at all arrived, which is the loop's signal to
    /// take a new snapshot. Never blocks: the descriptor is non-blocking and
    /// the loop only gets here because poll said there was something.
    ///
    /// BOUNDED, and the bound is not tidiness. `yes` on the far end produces
    /// output faster than anything can consume it, so a drain that read until
    /// the descriptor was empty would never return and the launcher would
    /// stop answering the back chevron, and the Ctrl-C that would stop the
    /// program is a tap on that same unanswered glass. Reading a quarter of
    /// a megabyte and coming back leaves the rest for the next pass, which
    /// starts immediately because poll still reports the descriptor readable,
    /// and the loop services touch in between.
    pub fn drain(&mut self) -> bool {
        if self.exited {
            return false;
        }
        /// Reads per pass. 32 of 8 KiB is 256 KiB, which is far more than a
        /// 68 by 21 grid can show and far less than a runaway program can
        /// produce.
        const CHUNKS: usize = 32;
        let mut buf = [0u8; 8192];
        let mut got = false;
        for _ in 0..CHUNKS {
            match self.master.read(&mut buf) {
                Ok(0) => {
                    // The last slave descriptor closed: the shell is gone.
                    self.exited = true;
                    break;
                }
                Ok(n) => {
                    got = true;
                    self.parser.process(&buf[..n]);
                    if n < buf.len() {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    // EIO on a master is how Linux reports the same thing as a
                    // zero-length read when the child has gone.
                    say!("libra2-launcher2: terminal: read failed: {e}");
                    self.exited = true;
                    break;
                }
            }
        }
        // Anything the emulator owes the shell goes back down the same
        // descriptor, in the same pass, so a program waiting on a DSR answer
        // is never left waiting for a keystroke to unblock it.
        let owed = std::mem::take(&mut self.parser.callbacks_mut().pending);
        if !owed.is_empty() {
            self.send(&owed);
        }
        got
    }

    /// Reap the child if it has gone. Called every pass, cheap, and the only
    /// way `exited` becomes true while the shell is idle rather than talking.
    pub fn poll_child(&mut self) {
        if self.exited {
            return;
        }
        let mut status = 0;
        // SAFETY: waitpid with WNOHANG on our own child.
        let rc = unsafe { libc::waitpid(self.child, &mut status, libc::WNOHANG) };
        if rc == self.child {
            self.exited = true;
            return;
        }
        // AND ONLY ECHILD, not every negative answer. `stop::install` puts
        // SIGTERM and SIGINT on without SA_RESTART on purpose, so a signal
        // that lands inside this call returns -1 with EINTR and the shell is
        // still there: reporting it gone would close a live page under the
        // reader. ECHILD is the one that really means there is no such child
        // left to wait for.
        if rc < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD) {
            self.exited = true;
        }
    }

    /// Page the scrollback. Positive is backwards into history.
    ///
    /// The upper end clamps itself: `set_scrollback` takes the minimum of what
    /// is asked for and what history there is, so a swipe at the top of the
    /// buffer stops rather than wrapping.
    pub fn scroll(&mut self, by: isize) {
        let now = self.parser.screen().scrollback() as isize;
        let want = now.saturating_add(by).max(0) as usize;
        self.parser.screen_mut().set_scrollback(want);
    }

    /// Back to the live end, which is where typing goes.
    pub fn to_bottom(&mut self) {
        self.parser.screen_mut().set_scrollback(0);
    }

    pub fn snapshot(&self) -> Grid {
        snapshot(self.parser.screen())
    }

    /// Take the shell down and reap it. Called when the page closes, and in
    /// `Drop` so a launcher that leaves the page any other way cannot leak a
    /// process holding a PTY open.
    pub fn close(&mut self) {
        if self.child > 0 {
            // SAFETY: our own child. SIGHUP first because that is what a
            // closing terminal means and what a shell expects; KILL after,
            // because a shell that ignores it must not outlive its screen.
            unsafe {
                libc::kill(self.child, libc::SIGHUP);
                let mut status = 0;
                let mut left = 200;
                loop {
                    let rc = libc::waitpid(self.child, &mut status, libc::WNOHANG);
                    if rc != 0 {
                        break;
                    }
                    left -= 1;
                    if left == 0 {
                        libc::kill(self.child, libc::SIGKILL);
                        libc::waitpid(self.child, &mut status, 0);
                        break;
                    }
                    // A millisecond at a time, for at most a fifth of a
                    // second. This is a close, not a render, and it is the one
                    // place in this file that sleeps.
                    let ts =
                        libc::timespec { tv_sec: 0, tv_nsec: 1_000_000 };
                    libc::nanosleep(&ts, std::ptr::null_mut());
                }
            }
            self.child = -1;
        }
        self.exited = true;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

// ---------------------------------------------------------------- the tests

#[cfg(test)]
mod tests {
    use super::*;

    /// A parser with our answers on it, and no shell anywhere.
    fn parser(rows: u16, cols: u16) -> vt100::Parser<Answers> {
        vt100::Parser::new_with_callbacks(rows, cols, SCROLLBACK, Answers::default())
    }

    // --- bytes in, grid out ------------------------------------------------

    #[test]
    fn a_prompt_and_a_command_land_where_they_were_typed() {
        let mut p = parser(6, 20);
        p.process(b"~ # ls\r\n");
        let g = snapshot(p.screen());
        assert_eq!(g.line(0), "~ # ls");
        // The cursor is on row 1 column 0, and it is drawn by inverting that
        // cell rather than by anything blinking.
        assert!(g.at(1, 0).inverse, "the cursor is an inverted cell");
        assert_eq!(g.at(1, 0).ch, ' ');
        assert!(!g.at(0, 0).inverse);
    }

    #[test]
    fn a_coloured_listing_keeps_its_text_and_loses_its_colour() {
        // What busybox `ls` with FEATURE_LS_COLOR actually emits on a tty:
        // SGR before the name, SGR reset after it.
        let mut p = parser(6, 40);
        p.process(b"\x1b[1;34mFiction\x1b[0m  notes.txt\r\n");
        let g = snapshot(p.screen());
        assert_eq!(g.line(0), "Fiction  notes.txt");
        // Bold and blue are both gone: there is no colour in a Cell at all,
        // which is the decision, not an omission.
        assert!(!g.at(0, 0).inverse);
        assert!(!g.at(0, 0).underline);
    }

    #[test]
    fn a_top_frame_keeps_its_reverse_video_header() {
        // busybox `top` hard-codes exactly this: home, clear, then a reverse
        // video header row.
        let mut p = parser(5, 24);
        p.process(b"\x1b[H\x1b[J\x1b[7m  PID  PPID USER   \x1b[0m\r\nrunning\r\n");
        let g = snapshot(p.screen());
        assert_eq!(g.line(0), "  PID  PPID USER");
        // Every column the header actually wrote, blanks included: reverse
        // video is a property of the CELL, so the spaces between the words are
        // ink too and a header drawn only under the letters would be a row of
        // stripes.
        for c in 0..19u16 {
            assert!(g.at(0, c).inverse, "column {c} of the header is reverse video");
        }
        assert!(!g.at(0, 19).inverse, "and it stops where the sequence reset it");
        assert!(!g.at(1, 0).inverse, "the row under it is not");
        assert_eq!(g.line(1), "running");
    }

    #[test]
    fn underline_survives_because_it_is_two_level() {
        let mut p = parser(3, 12);
        p.process(b"\x1b[4mman\x1b[0m page");
        let g = snapshot(p.screen());
        assert!(g.at(0, 0).underline && g.at(0, 2).underline);
        assert!(!g.at(0, 4).underline);
    }

    #[test]
    fn the_alternate_screen_is_entered_and_left_and_the_first_screen_comes_back() {
        let mut p = parser(4, 10);
        p.process(b"before");
        let normal = snapshot(p.screen());
        assert!(!normal.alt);
        assert_eq!(normal.line(0), "before");

        p.process(b"\x1b[?1049h\x1b[H\x1b[Jinside");
        let alt = snapshot(p.screen());
        assert!(alt.alt, "the alternate screen is up");
        assert_eq!(alt.line(0), "inside");

        p.process(b"\x1b[?1049l");
        let back = snapshot(p.screen());
        assert!(!back.alt);
        assert_eq!(back.line(0), "before", "leaving restores what was under it");
    }

    #[test]
    fn clearing_the_screen_empties_every_row() {
        let mut p = parser(4, 8);
        p.process(b"one\r\ntwo\r\nthree\r\n");
        p.process(b"\x1b[2J\x1b[H");
        let g = snapshot(p.screen());
        for r in 0..4 {
            assert_eq!(g.line(r), "", "row {r} after a clear");
        }
    }

    #[test]
    fn scrolling_past_the_bottom_puts_lines_in_the_scrollback() {
        let mut p = parser(3, 8);
        for i in 0..8 {
            p.process(format!("line{i}\r\n").as_bytes());
        }
        let live = snapshot(p.screen());
        assert_eq!(live.line(0), "line6");
        assert_eq!(live.back, 0);

        p.screen_mut().set_scrollback(3);
        let back = snapshot(p.screen());
        assert_eq!(back.back, 3);
        assert_eq!(back.line(0), "line3");
        // And no cursor is drawn over history.
        assert!(back.cells.iter().all(|c| !c.inverse), "no cursor while paged back");
    }

    // --- the answers -------------------------------------------------------

    #[test]
    fn a_cursor_report_is_answered_in_one_based_coordinates() {
        let mut p = parser(24, 80);
        p.process(b"\x1b[5;9H"); // row 5, column 9, one based
        p.process(b"\x1b[6n");
        assert_eq!(p.callbacks().pending, b"\x1b[5;9R");
        assert_eq!(p.callbacks().unhandled, 0, "DSR is answered, not counted");
    }

    #[test]
    fn a_cursor_report_at_the_origin_is_1_1_not_0_0() {
        let mut p = parser(24, 80);
        p.process(b"\x1b[6n");
        assert_eq!(p.callbacks().pending, b"\x1b[1;1R");
    }

    #[test]
    fn device_attributes_answer_a_vt100_with_advanced_video() {
        let mut p = parser(24, 80);
        p.process(b"\x1b[c");
        assert_eq!(p.callbacks().pending, b"\x1b[?1;2c");
        // And the zero-parameter spelling is the same request.
        p.callbacks_mut().pending.clear();
        p.process(b"\x1b[0c");
        assert_eq!(p.callbacks().pending, b"\x1b[?1;2c");
    }

    #[test]
    fn anything_else_unhandled_is_counted_rather_than_answered() {
        let mut p = parser(24, 80);
        p.process(b"\x1b[>0c"); // secondary DA, which we do not claim to be
        assert!(p.callbacks().pending.is_empty());
        assert_eq!(p.callbacks().unhandled, 1);
        assert!(p.callbacks().last_unhandled.contains('c'));
    }

    // --- key events, as bytes ----------------------------------------------

    #[test]
    fn every_key_the_board_can_send_maps_to_the_bytes_a_shell_expects() {
        let cases: &[(&str, &[u8])] = &[
            ("a", b"a"),
            ("Z", b"Z"),
            (" ", b" "),
            ("\u{e9}", "\u{e9}".as_bytes()), // an accent, as UTF-8
            ("\u{20ac}", "\u{20ac}".as_bytes()),
            ("\u{0008}", b"\x7f"), // backspace is DEL
            ("\u{000a}", b"\r"),   // return is CR
            ("\u{0009}", b"\t"),
            ("\u{001b}", b"\x1b"),
            ("\u{007f}", b"\x1b[3~"), // the delete key, which is not backspace
            ("\u{f700}", b"\x1b[A"),
            ("\u{f701}", b"\x1b[B"),
            ("\u{f703}", b"\x1b[C"),
            ("\u{f702}", b"\x1b[D"),
            ("\u{f729}", b"\x1b[H"),
            ("\u{f72b}", b"\x1b[F"),
            ("\u{f72c}", b"\x1b[5~"),
            ("\u{f72d}", b"\x1b[6~"),
        ];
        for (text, want) in cases {
            assert_eq!(
                key_bytes(text, false, false),
                want.to_vec(),
                "the key {text:?} puts the wrong bytes on the line"
            );
        }
    }

    #[test]
    fn the_arrows_change_shape_when_a_program_asks_for_application_cursors() {
        assert_eq!(key_bytes("\u{f700}", false, true), b"\x1bOA".to_vec());
        assert_eq!(key_bytes("\u{f702}", false, true), b"\x1bOD".to_vec());
        // And the other sequences do not: DECCKM is about the arrows only.
        assert_eq!(key_bytes("\u{f72c}", false, true), b"\x1b[5~".to_vec());
    }

    #[test]
    fn ctrl_and_a_letter_is_the_control_code_in_either_case() {
        assert_eq!(key_bytes("c", true, false), vec![0x03]);
        assert_eq!(key_bytes("C", true, false), vec![0x03]);
        assert_eq!(key_bytes("d", true, false), vec![0x04]);
        assert_eq!(key_bytes("a", true, false), vec![0x01]);
        assert_eq!(key_bytes("z", true, false), vec![0x1a]);
        assert_eq!(key_bytes("[", true, false), vec![0x1b]);
        assert_eq!(key_bytes(" ", true, false), vec![0x00]);
        // A key with no control code is itself, which is what a terminal does.
        assert_eq!(key_bytes("5", true, false), b"5".to_vec());
    }

    #[test]
    fn function_keys_and_modifiers_put_nothing_on_the_line() {
        // F1 and F12. Sending either as UTF-8 would be three bytes of
        // private-use nonsense at the shell.
        assert!(key_bytes("\u{f704}", false, false).is_empty());
        assert!(key_bytes("\u{f70f}", false, false).is_empty());
        // And a stray control character nothing on this device produces.
        assert!(key_bytes("\u{0001}", false, false).is_empty());

        // EVERY MODIFIER CODE POINT, in both control states, because the one
        // that matters arrives with control already true: keyboard::dispatch
        // sends Key::Control's own 0x11 to set the modifier, and Slint sets
        // the flag before it delivers the event. Sent raw, 0x11 is XON.
        for code in 0x10u32..=0x18 {
            let c = char::from_u32(code).expect("an ASCII control character");
            let text = c.to_string();
            for ctrl in [false, true] {
                assert!(
                    key_bytes(&text, ctrl, false).is_empty(),
                    "the modifier U+{code:04X} put bytes on the line with ctrl {ctrl}"
                );
            }
        }
    }

    #[test]
    fn the_strip_s_own_keys_are_the_bytes_deviations_260_said_were_out_of_reach() {
        // Escape, Tab, up and down were mapped from the day this file was
        // written and nothing on the glass could reach them. The strip
        // reaches them; these are the bytes it produces, through the same
        // key codes keyboard::Kind::Escape and friends emit.
        use slint::platform::Key;
        let esc = char::from(Key::Escape).to_string();
        let tab = char::from(Key::Tab).to_string();
        let up = char::from(Key::UpArrow).to_string();
        let down = char::from(Key::DownArrow).to_string();
        assert_eq!(key_bytes(&esc, false, false), b"\x1b".to_vec());
        assert_eq!(key_bytes(&tab, false, false), b"\t".to_vec());
        assert_eq!(key_bytes(&up, false, false), b"\x1b[A".to_vec());
        assert_eq!(key_bytes(&down, false, false), b"\x1b[B".to_vec());

        // And the four characters the strip carries, which are ordinary text
        // and must stay ordinary text.
        assert_eq!(key_bytes("|/-~", false, false), b"|/-~".to_vec());
    }

    #[test]
    fn ctrl_c_from_the_strip_is_the_single_byte_that_interrupts() {
        // The one byte this whole round exists for. 0x03 is what the line
        // discipline turns into SIGINT for the foreground process group, and
        // it is one byte rather than a sequence: anything longer would arrive
        // as an escape sequence and be echoed instead of acted on.
        assert_eq!(key_bytes("c", true, false), vec![0x03]);
        // The other two a reader reaches for on a page they cannot leave.
        assert_eq!(key_bytes("d", true, false), vec![0x04]);
        assert_eq!(key_bytes("z", true, false), vec![0x1a]);
    }

    #[test]
    fn a_multi_character_event_sends_every_character() {
        // Slint delivers text, not scancodes, so a paste or a compose could in
        // principle arrive as more than one character in one event.
        assert_eq!(key_bytes("ls -l", false, false), b"ls -l".to_vec());
    }

    // --- the damage --------------------------------------------------------

    /// Two frames of the same size, with `edit` applied to the second.
    fn frames(rows: u16, cols: u16, edit: impl Fn(&mut Grid)) -> (Grid, Grid) {
        let a = Grid::blank(rows, cols);
        let mut b = a.clone();
        edit(&mut b);
        (a, b)
    }

    #[test]
    fn nothing_changed_is_no_rectangles_at_all() {
        let (a, b) = frames(21, 68, |_| {});
        assert!(damage(&a, &b).is_empty());
    }

    #[test]
    fn one_echoed_character_is_one_cell() {
        let (a, b) = frames(21, 68, |g| {
            g.cells[3 * 68 + 12].ch = 'x';
        });
        assert_eq!(damage(&a, &b), vec![Rect { row0: 3, col0: 12, row1: 4, col1: 13 }]);
        assert_eq!(damage(&a, &b)[0].cells(), 1);
    }

    #[test]
    fn a_character_and_the_cursor_after_it_are_one_span_not_two() {
        // What an echo actually looks like: the character appears and the
        // inverted cursor cell moves one to the right.
        let (a, b) = frames(21, 68, |g| {
            g.cells[0].ch = 'l';
            g.cells[1].inverse = true;
        });
        assert_eq!(damage(&a, &b), vec![Rect { row0: 0, col0: 0, row1: 1, col1: 2 }]);
    }

    #[test]
    fn two_ends_of_one_row_are_one_span_because_two_rects_cost_two_updates() {
        let (a, b) = frames(21, 68, |g| {
            g.cells[0].ch = 'a';
            g.cells[67].ch = 'z';
        });
        assert_eq!(damage(&a, &b), vec![Rect { row0: 0, col0: 0, row1: 1, col1: 68 }]);
    }

    #[test]
    fn consecutive_dirty_rows_merge_and_a_gap_splits_them() {
        let (a, b) = frames(21, 68, |g| {
            // rows 2 and 3 touching, then a clean row, then row 5
            g.cells[2 * 68 + 4].ch = 'a';
            g.cells[3 * 68 + 9].ch = 'b';
            g.cells[5 * 68 + 1].ch = 'c';
        });
        assert_eq!(
            damage(&a, &b),
            vec![
                Rect { row0: 2, col0: 4, row1: 4, col1: 10 },
                Rect { row0: 5, col0: 1, row1: 6, col1: 2 },
            ]
        );
    }

    #[test]
    fn a_scrolling_burst_becomes_one_rectangle_over_the_whole_grid() {
        // Every row moved up by one, which is what a screenful of output does
        // and what the survey calls a scroll-heavy burst.
        let (a, b) = frames(21, 68, |g| {
            for r in 0..21u16 {
                g.cells[r as usize * 68].ch = char::from(b'a' + r as u8);
            }
        });
        assert_eq!(damage(&a, &b), vec![Rect { row0: 0, col0: 0, row1: 21, col1: 68 }]);
    }

    #[test]
    fn the_threshold_is_where_it_says_it_is() {
        // One column of one character, on n rows running down from the top.
        let dirty = |n: u16| {
            frames(21, 68, move |g| {
                for r in 0..n {
                    g.cells[r as usize * 68 + 5].ch = 'x';
                }
            })
        };
        // One row under the threshold: the answer is the union of the spans,
        // which is one thin rectangle and NOT the whole grid.
        let (a, b) = dirty(FULL_REPAINT_ROWS as u16 - 1);
        assert_eq!(
            damage(&a, &b),
            vec![Rect { row0: 0, col0: 5, row1: FULL_REPAINT_ROWS as u16 - 1, col1: 6 }]
        );
        // At it: one rectangle over everything, because past this point the
        // small rectangles are neither small nor few.
        let (a, b) = dirty(FULL_REPAINT_ROWS as u16);
        assert_eq!(damage(&a, &b), vec![Rect { row0: 0, col0: 0, row1: 21, col1: 68 }]);
    }

    #[test]
    fn entering_or_leaving_the_alternate_screen_redraws_everything() {
        let (a, mut b) = frames(21, 68, |_| {});
        b.alt = true;
        assert_eq!(damage(&a, &b), vec![Rect { row0: 0, col0: 0, row1: 21, col1: 68 }]);
        // Even though not one cell differs, which is the whole point: `top`
        // clears to the same blanks and then draws over them.
        assert_eq!(a.cells, b.cells);
    }

    #[test]
    fn paging_the_scrollback_redraws_everything() {
        let (a, mut b) = frames(21, 68, |_| {});
        b.back = SCROLL_STEP;
        assert_eq!(damage(&a, &b), vec![Rect { row0: 0, col0: 0, row1: 21, col1: 68 }]);
    }

    #[test]
    fn a_real_transcript_produces_the_damage_a_real_echo_would() {
        // The whole path, end to end, with no shell: bytes into the emulator,
        // two snapshots out, rectangles between them.
        let mut p = parser(ROWS, COLS);
        p.process(b"~ # ");
        let before = snapshot(p.screen());
        p.process(b"l");
        let after = snapshot(p.screen());
        let rects = damage(&before, &after);
        // Column 4 gains the letter and column 5 gains the cursor.
        assert_eq!(rects, vec![Rect { row0: 0, col0: 4, row1: 1, col1: 6 }]);
        assert_eq!(after.line(0), "~ # l");
    }

    // --- the constants themselves -------------------------------------------

    #[test]
    fn the_grid_fits_the_page_it_is_drawn_on() {
        use crate::termdraw::{CELL_H, CELL_W, GRID_LEFT, GRID_TOP};
        assert_eq!(
            GRID_LEFT + COLS as usize * CELL_W + GRID_LEFT,
            crate::keyboard::PANEL_W as usize,
            "the grid plus its two margins is not the width of the panel"
        );
        // AGAINST THE STRIP BAND, not the plain one. The Terminal page always
        // has the key strip up, so the band it has to finish above starts a
        // row higher than every other page's. The cells are written into the
        // surface after Slint has drawn, so an overlap here would not show as
        // an overlap: it would show as a keyboard with terminal output on top
        // of it.
        assert!(
            GRID_TOP + ROWS as usize * CELL_H <= crate::keyboard::STRIP_TOP as usize,
            "the grid runs into the keyboard band"
        );
        // And it uses what is there: one more row would not fit.
        assert!(
            GRID_TOP + (ROWS as usize + 1) * CELL_H > crate::keyboard::STRIP_TOP as usize,
            "there is room for another row of the grid and it is not being used"
        );
    }
}
