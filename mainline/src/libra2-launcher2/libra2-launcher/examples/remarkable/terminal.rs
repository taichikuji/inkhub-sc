//! The Terminal page on a reMarkable.
//!
//! # Why this file exists at all
//!
//! The Terminal is a PAGE of the launcher and not an app it starts, and
//! `libra2-ui/src/apps.rs` says why: an app is handed the panel and the
//! launcher stops drawing, but a terminal needs the on-screen keyboard and
//! the keyboard is the launcher's, so an out-of-process terminal would need
//! its own keyboard, its own renderer and its own panel handling.
//!
//! On the Kobo that page is wired into `libra2-launcher/src/lib.rs`, which is
//! the Kobo launcher's own loop. This session is a different program driving
//! the same `MainWindow`: it wires its own callbacks, and the Terminal's five
//! were never among them. Its app catalogue is a list of BINARIES gated on
//! `bin/<name>` being a file (`applications.rs`), and the Terminal has no
//! binary, so no tile for it could ever appear there either. Nothing was
//! excluding it and no capability was missing: it was never wired.
//!
//! Two things had to be true before it could be. The first is the shell's
//! environment, which was three C literals of the Kobo's rootfs in
//! `term::Session::open` - `HOME=/root`, which is not where root lives on
//! either reMarkable - and is now `inkhub_platform::Shell`, a profile fact.
//! The second is the grid's geometry: `GRID_LEFT`, `GRID_TOP`, `term::COLS`
//! and `term::ROWS` are derived from the Kobo's 1264 px panel, and both
//! reMarkables are 1404 px with the shared UI scaled to fill.
//! `termdraw::fit` does that arithmetic against the panel in front of it and
//! gives the Kobo back exactly its own constants.
//!
//! # How a frame gets on the glass here
//!
//! The Kobo launcher blits the damaged cell rectangles and lets the driver
//! resolve the waveform. This session drives WHOLE-PANEL frames - that is the
//! bound on what a stray child can leave in a shared surface, and
//! `remarkable-session.rs`'s `draw` says so - so the grid is written into the
//! same surface Slint renders into, after it has rendered, and the one update
//! that goes out carries both. The damage arithmetic is still what decides
//! whether a frame goes out at all: a shell that says nothing costs nothing.

use libra2_launcher::{term, termdraw, MainWindow};
use slint::platform::software_renderer::Rgb565Pixel;
use slint::ComponentHandle;
use std::os::unix::io::RawFd;

/// The binary name the Terminal's row carries in the catalogue.
///
/// It is not a path and cannot be mistaken for one: `available()` in
/// `applications.rs` would look for `bin/page:terminal` and never find it,
/// so the prefix is what keeps a page out of the launch path by accident.
pub const BUILTIN: &str = "page:terminal";

/// The screen the launcher's own navigation calls this page.
pub const SCREEN: &str = "terminal";

/// Everything the page owns while it is open.
pub struct Terminal {
    session: Option<term::Session>,
    /// The frame currently on the panel. The next one is diffed against it.
    shown: term::Grid,
    /// The next pass owes the whole grid rather than the difference: the page
    /// has just opened, a shell has just started, or Slint has painted over
    /// it. Set generously; a wrong `true` costs one frame and a wrong `false`
    /// leaves the reader looking at a stale screen.
    full: bool,
    /// Where the back chevron goes, captured when the page was opened,
    /// because the Terminal is reachable from more than one screen and back
    /// means the one you came from.
    pub origin: String,
    fit: termdraw::Fit,
    /// Where this installation lives, which is half of the shell's own
    /// environment on a board that keeps its whole tree under one root: the
    /// PATH the shell starts with has this tree's `bin` first, and what is in
    /// that `bin` is told where the rest of the tree is. See
    /// `inkhub_platform::shell_env`, and round 6, where `fastfetch` was a
    /// command not found because none of this build was on any PATH.
    root: std::path::PathBuf,
}

impl Terminal {
    /// A page for a panel of this width, with the shared UI at this scale,
    /// for the tree at `root`.
    pub fn new(panel_w: usize, scale: f32, root: &std::path::Path) -> Terminal {
        let fit = termdraw::fit(panel_w, scale);
        Terminal {
            session: None,
            shown: term::Grid::blank(fit.rows, fit.cols),
            full: true,
            origin: "apps".into(),
            fit,
            root: root.to_path_buf(),
        }
    }

    pub fn fit(&self) -> termdraw::Fit {
        self.fit
    }

    pub fn running(&self) -> bool {
        self.session.is_some()
    }

    /// The PTY master, for the session's own poll array. A page with no shell
    /// contributes no descriptor.
    pub fn fd(&self) -> Option<RawFd> {
        self.session.as_ref().map(|s| s.fd())
    }

    /// Tell the scene where the grid is, in LOGICAL pixels.
    ///
    /// The rasteriser writes physical pixels and the FocusScope that takes the
    /// keys is placed in logical ones, so the one is divided by the scale to
    /// give the other. They must not be able to disagree about where the grid
    /// is, which is why both come from `fit` rather than from two sets of
    /// literals - the same rule the keyboard's own rectangles follow.
    pub fn publish(&self, ui: &MainWindow, scale: f32) {
        let (x, y, w, h) = self.fit.area();
        let logical = |v: usize| v as f32 / scale;
        ui.set_term_x(logical(x));
        ui.set_term_y(logical(y));
        ui.set_term_w(logical(w));
        ui.set_term_h(logical(h));
    }

    /// Start a shell, or say in the page why there is not one.
    pub fn start(&mut self, ui: &MainWindow) {
        self.shown = term::Grid::blank(self.fit.rows, self.fit.cols);
        self.full = true;
        let shell = libra2_ui::platform::shell();
        // THE WHOLE ENVIRONMENT, from the board and from this tree's root.
        // An unported board has no profile, and it gets the Kobo's three
        // variables: `shell_env` is what decides, not this file.
        let env = match libra2_ui::platform::current() {
            Some(profile) => libra2_ui::platform::shell_env(profile, &self.root),
            None => libra2_ui::platform::shell_vars(shell),
        };
        match term::Session::open_in(self.fit.rows, self.fit.cols, shell.program, &env) {
            Ok(s) => {
                println!(
                    "remarkable-session: terminal: {} at {}x{} cells, {} columns by {} rows, \
                     {}, {} lines of history",
                    shell.program,
                    termdraw::CELL_W,
                    termdraw::CELL_H,
                    self.fit.cols,
                    self.fit.rows,
                    env.join(" "),
                    term::SCROLLBACK
                );
                self.session = Some(s);
                ui.set_terminal_exited(false);
            }
            Err(e) => {
                // Loud, and visible on the page rather than only in the log.
                // The page's one line says the shell has closed, which is the
                // truth from the reader's side whether it ended or never
                // started, and a tap tries again.
                eprintln!("remarkable-session: terminal: no shell: {e}");
                self.session = None;
                ui.set_terminal_exited(true);
            }
        }
        ui.set_terminal_scrolled(false);
    }

    /// Take the shell down. Called when the page closes, by whatever route.
    pub fn stop(&mut self, ui: &MainWindow) {
        if let Some(s) = self.session.as_ref() {
            let (n, last) = s.unhandled();
            if n > 0 {
                println!(
                    "remarkable-session: terminal: {n} sequence(s) went unhandled, last {last}"
                );
            }
        }
        // Drop runs Session::close, which hangs up the shell and reaps it.
        self.session = None;
        self.full = true;
        ui.set_terminal_exited(false);
        ui.set_terminal_scrolled(false);
    }

    /// One key, as the scene delivered it.
    pub fn key(&mut self, text: &str, ctrl: bool) {
        let Some(s) = self.session.as_mut() else { return };
        let bytes = term::key_bytes(text, ctrl, s.app_cursor());
        s.send(&bytes);
    }

    /// Page the scrollback. Positive goes back into history.
    pub fn scroll(&mut self, pages: i32, ui: &MainWindow) {
        let step = self.fit.scroll_step() as isize;
        let Some(s) = self.session.as_mut() else { return };
        s.scroll(pages as isize * step);
        ui.set_terminal_scrolled(s.screen().scrollback() > 0);
    }

    pub fn to_bottom(&mut self, ui: &MainWindow) {
        let Some(s) = self.session.as_mut() else { return };
        s.to_bottom();
        ui.set_terminal_scrolled(false);
    }

    /// Whatever the shell has said since the last pass, plus the answers the
    /// emulator owes it.
    ///
    /// A read of zero bytes or a reaped child is how a shell reports that it
    /// has gone; both are checked every pass because only one of them fires
    /// when a shell exits while sitting idle.
    pub fn poll(&mut self, ui: &MainWindow) {
        let Some(s) = self.session.as_mut() else { return };
        s.drain();
        s.poll_child();
        if s.exited {
            println!("remarkable-session: terminal: the shell exited");
            self.stop(ui);
            // stop() clears the flag because it is also the page-close path;
            // here the page stays up and says so.
            ui.set_terminal_exited(true);
        }
    }

    /// The next frame owes every cell: something has painted over the grid.
    pub fn owe_everything(&mut self) {
        self.full = true;
    }

    /// Write the grid into the surface, and say whether anything changed.
    ///
    /// The whole grid, not the damaged rectangles, and that is this board's
    /// own answer rather than a shortcut: the session drives WHOLE-PANEL
    /// frames, so the rectangles would save writes and no panel time at all,
    /// and one arithmetic is easier to be right about than two. What the
    /// damage IS still used for is the question that matters here: whether a
    /// frame goes out at all.
    pub fn overlay(&mut self, pixels: &mut [Rgb565Pixel], stride: usize, dark: bool) -> bool {
        let Some(s) = self.session.as_ref() else { return false };
        let grid = s.snapshot();
        if !self.full && term::damage(&self.shown, &grid).is_empty() {
            return false;
        }
        // Every pixel of every cell is written, ground included, so there
        // is nothing to clear first and no way for a shorter character to
        // leave part of a longer one behind. `termdraw::draw` says so too.
        termdraw::draw_at(
            pixels,
            stride,
            &grid,
            self.fit.whole(),
            dark,
            (self.fit.left, self.fit.top),
        );
        self.shown = grid;
        self.full = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel both reMarkables have, and the scale the shared UI is drawn
    /// at on it.
    fn panel() -> (usize, f32) {
        (1404, 1404.0 / 1264.0)
    }

    #[test]
    fn the_page_fits_this_boards_panel_rather_than_the_kobos() {
        let (w, scale) = panel();
        let t = Terminal::new(w, scale, std::path::Path::new("/home/root/inkhub-dev"));
        let fit = t.fit();
        // More of both than the Kobo's grid, because the panel is bigger and
        // the cell is not: a scaled glyph would be a grey edge, which costs a
        // flashing waveform per character.
        assert!(fit.cols > term::COLS, "{} columns", fit.cols);
        assert!(fit.rows > term::ROWS, "{} rows", fit.rows);
        let (x, y, gw, gh) = fit.area();
        assert!(x + gw + x <= w, "the grid runs into the bezel: {x}+{gw}");
        assert_eq!(gw % termdraw::CELL_W, 0);
        assert_eq!(gh % termdraw::CELL_H, 0);
        assert!(y > 0);
    }

    #[test]
    fn the_page_opens_a_shell_on_a_pty_and_draws_what_comes_back() {
        // A REAL PTY on the build host, which is this board's fake one:
        // openpty, fork and execve are the same three calls here as on the
        // tablet, and what this proves is that the page's own arithmetic -
        // the grid size it asks for, the window size it sets, the drain, the
        // snapshot and the frame - hangs together around them. WHICH shell
        // and which environment is a profile fact, asserted next door in
        // inkhub-platform.
        let (w, scale) = panel();
        let mut t = Terminal::new(w, scale, std::path::Path::new("/home/root/inkhub-dev"));
        let fit = t.fit();
        let shell = libra2_ui::platform::Shell {
            program: "/bin/sh",
            home: "/",
            path: libra2_ui::platform::SHELL_PATH,
            term: "xterm",
        };
        let mut s = match term::Session::open_with(fit.rows, fit.cols, shell) {
            Ok(s) => s,
            Err(e) => {
                // A host with no /dev/ptmx is not a failure of this code, and
                // it says so rather than passing in silence.
                eprintln!("no PTY on this host, so the shell half is not proved here: {e}");
                return;
            }
        };
        // The grid the emulator was built at is the grid the page laid out.
        let blank = term::snapshot(s.screen());
        assert_eq!((blank.rows, blank.cols), (fit.rows, fit.cols));

        // Typed as the keyboard types it: every key goes through the same
        // term::key_bytes the page's own callback uses. The tty's own echo
        // brings it back, so this is the whole path - key, bytes, PTY, drain,
        // emulator, grid - with no shell output relied on.
        for text in ["i", "n", "k", "h", "u", "b"] {
            s.send(&term::key_bytes(text, false, s.app_cursor()));
        }
        let mut typed = false;
        for _ in 0..400 {
            s.drain();
            s.poll_child();
            let grid = term::snapshot(s.screen());
            typed = (0..grid.rows).any(|r| grid.line(r).contains("inkhub"));
            if typed {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(typed, "what was typed never reached the grid");

        // AND THE EXEC WORKED. A shell that could not be started writes one
        // line down the same PTY and leaves with 127, so both halves of that
        // are checked rather than the shell's own prompt, which differs
        // between busybox ash and bash.
        s.poll_child();
        assert!(!s.exited, "the child left immediately");
        let grid = term::snapshot(s.screen());
        for r in 0..grid.rows {
            assert!(
                !grid.line(r).contains("cannot start the shell"),
                "the exec failed: {:?}",
                grid.line(r)
            );
        }

        t.session = Some(s);
        assert!(t.running());
        assert!(t.fd().is_some());

        // And the frame it makes: the first overlay owes every cell, the
        // second owes nothing because nothing has been said since.
        let mut pixels = vec![Rgb565Pixel(0x1234); w * 1872];
        assert!(t.overlay(&mut pixels, w, false), "the first frame is owed in full");
        assert!(!t.overlay(&mut pixels, w, false), "and an idle shell costs no frame");
        t.owe_everything();
        assert!(t.overlay(&mut pixels, w, false), "something painted over it");
        // There is ink in the grid, and nothing outside it was touched.
        let (x, y, gw, gh) = fit.area();
        let ink = (0..gh).any(|dy| {
            (0..gw).any(|dx| pixels[(y + dy) * w + x + dx].0 == 0x0000)
        });
        assert!(ink, "the grid carries what was typed");
        assert_eq!(pixels[0].0, 0x1234, "the chrome above the grid is Slint's");
    }

    #[test]
    fn a_page_with_no_shell_writes_nothing_and_offers_no_descriptor() {
        let (w, scale) = panel();
        let mut t = Terminal::new(w, scale, std::path::Path::new("/home/root/inkhub-dev"));
        assert!(!t.running());
        assert_eq!(t.fd(), None);
        let mut pixels = vec![Rgb565Pixel(0x1234); w * 1872];
        assert!(!t.overlay(&mut pixels, w, false));
        assert_eq!(pixels[0].0, 0x1234);
        // And a key with no shell behind it is dropped rather than panicking.
        t.key("a", false);
    }

    #[test]
    fn the_builtin_row_can_never_be_looked_for_as_a_binary() {
        // `available()` in applications.rs joins bin/ with the row's binary
        // name; a page must not be able to name a file.
        assert!(BUILTIN.contains(':'));
        assert!(!BUILTIN.contains('/'));
        assert!(!std::path::Path::new("bin").join(BUILTIN).is_file());
    }
}
