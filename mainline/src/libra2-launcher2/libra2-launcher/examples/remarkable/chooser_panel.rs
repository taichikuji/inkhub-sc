//! A selector owns a display directly, without binding the session socket.
use std::{io, path::Path, time::{Duration, Instant}};
use inkhub_platform_linux::{paper_pure, swtcon};
use libra2_ui::display::{PanelSink, Surface};

pub enum Panel {
    Vendor { display: paper_pure::Display, surface: Surface },
    Alternative(swtcon::Display),
}

impl Panel {
    pub fn open() -> io::Result<Self> {
        if libra2_ui::platform::rm2_uses_swtcon(std::env::var("INKHUB_RM2_DISPLAY").ok().as_deref())? {
            return swtcon::Display::open_under(Path::new("/"), None, None).map(Self::Alternative);
        }
        let surface = Surface::create(paper_pure::WIDTH, paper_pure::HEIGHT)?;
        // The display drops before the surface; the helper reads only copies
        // acknowledged before the selector changes these pixels.
        let display = unsafe {
            std::ptr::write_bytes(surface.ptr(), 0xff, surface.len());
            paper_pure::Display::open_over(surface.as_raw_fd(), surface.ptr(), surface.len())?
        };
        Ok(Self::Vendor { display, surface })
    }
    pub fn sink(&self) -> &dyn PanelSink {
        match self { Self::Vendor { display, .. } => display, Self::Alternative(display) => display }
    }
    pub fn surface(&self) -> (*mut u8, usize) {
        match self {
            Self::Vendor { surface, .. } => (surface.ptr(), surface.len()),
            Self::Alternative(display) => (display.surface_ptr(), display.surface_bytes()),
        }
    }
    pub fn quiesce(&self) -> io::Result<()> {
        match self {
            Self::Vendor { display, .. } => display.quiesce(),
            Self::Alternative(display) => display.quiesce(),
        }
    }
}

impl PanelSink for Panel {
    fn update(&self, rect: inkhub_platform_linux::mxcfb::MxcfbRect, waveform: u32, mode: u32) -> io::Result<u32> {
        self.sink().update(rect, waveform, mode)
    }
    fn wait_slice(&self, bound: Duration) -> io::Result<bool> {
        // The session polls its nonblocking vendor transport. The selector
        // has no event loop while drawing, so it must wait for DONE itself.
        let until = Instant::now() + bound;
        loop {
            if self.sink().wait_slice(until.saturating_duration_since(Instant::now()))? { return Ok(true); }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() { return Ok(false); }
            std::thread::sleep(left.min(Duration::from_millis(2)));
        }
    }
    fn is_quiesced(&self) -> bool { self.sink().is_quiesced() }
    fn hold(&self) { self.sink().hold(); }
    fn governor_counts(&self) -> (u32, u32) { self.sink().governor_counts() }
    fn relax(&self, now: Instant) -> bool { self.sink().relax(now) }
    fn read_surface(&self, out: &mut [u8]) { self.sink().read_surface(out); }
}
