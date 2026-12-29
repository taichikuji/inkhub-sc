//! Shared vendor epaper transport for RM2 and Paper Pure. Applications
//! continue to use the platform's existing shared-surface display protocol.
//! The helper uses the firmware's Qt panel engine, pinned there by hash.
use std::{cell::{Cell, RefCell}, io::{self, Read, Write}, os::{fd::{RawFd, AsRawFd},
    unix::net::UnixStream}, path::PathBuf, process::{Child, Command, Stdio},
    time::{Duration, Instant}};
use crate::mxcfb::MxcfbRect;

pub const WIDTH: usize = 1404;
pub const HEIGHT: usize = 1872;
pub const BYTES: usize = WIDTH * HEIGHT * 2;
const REPLY_BOUND: Duration = Duration::from_secs(15);

fn executable() -> io::Result<PathBuf> {
    let path = PathBuf::from(std::env::var_os("INKHUB_VENDOR_BRIDGE")
        .or_else(|| std::env::var_os("INKHUB_PAPER_PURE_BRIDGE"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "INKHUB_VENDOR_BRIDGE is unset"))?);
    if !path.is_absolute() { return Err(io::Error::new(io::ErrorKind::InvalidInput, "bridge path must be absolute")); }
    Ok(path)
}

fn command(path: &std::path::Path) -> Command {
    let mut command = Command::new(path);
    // Only Qt sees the alias. Static Slint apps retain fontconfig isolation.
    if let Some(path) = std::env::var_os("INKHUB_VENDOR_LIBRARY_PATH") {
        command.env("LD_LIBRARY_PATH", path);
    }
    command
}

/// Verify the model, vendor hash and dynamic linkage without opening a panel.
pub fn preflight() -> io::Result<String> {
    let path = executable()?;
    let status = command(&path).arg("--check").status()?;
    if !status.success() { return Err(io::Error::other(format!("vendor bridge preflight: {status}"))); }
    Ok(format!("{}: installed vendor library verified", path.display()))
}
struct Process { child: Child, control: UnixStream, completed: u32 }
pub struct Display {
    process: RefCell<Option<Process>>,
    executable: PathBuf,
    surface_fd: RawFd,
    pixels: *mut u8,
    marker: Cell<u32>,
}

fn line(stream: &mut UnixStream) -> io::Result<String> {
    let deadline = Instant::now() + REPLY_BOUND;
    let mut data = Vec::new();
    loop {
        let left = deadline.checked_duration_since(Instant::now())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "Paper Pure bridge reply timed out"))?;
        stream.set_read_timeout(Some(left))?;
        let mut byte = [0u8];
        stream.read_exact(&mut byte)?;
        if byte[0] == b'\n' { break; }
        if data.len() >= 64 { return Err(io::Error::new(io::ErrorKind::InvalidData, "oversized bridge reply")); }
        data.push(byte[0]);
    }
    String::from_utf8(data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

impl Display {
    /// # Safety
    /// The sealed RGB565 surface fd and mapping must remain live until this
    /// adapter and all of its helper processes have been dropped.
    pub unsafe fn open_over(surface_fd: RawFd, pixels: *mut u8, len: usize) -> io::Result<Self> {
        if len != BYTES || pixels.is_null() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Paper Pure surface geometry"));
        }
        let executable = executable()?;
        let display = Self { process: RefCell::new(None), executable, surface_fd,
            pixels, marker: Cell::new(0) };
        display.resume()?;
        Ok(display)
    }
    pub fn resume(&self) -> io::Result<()> {
        if self.process.borrow().is_some() { return Ok(()); }
        let (mut parent, child_socket) = UnixStream::pair()?;
        parent.set_write_timeout(Some(REPLY_BOUND))?;
        let source = format!("/proc/{}/fd/{}", std::process::id(), self.surface_fd);
        let mut command = command(&self.executable);
        command.arg(source)
            .stdin(Stdio::from(std::os::fd::OwnedFd::from(child_socket)))
            .stdout(Stdio::inherit()).stderr(Stdio::inherit());
        let mut child = command.spawn()?;
        match line(&mut parent) {
            Ok(reply) if reply == "READY 4" => {
                *self.process.borrow_mut() = Some(Process { child, control: parent, completed: 0 });
                Ok(())
            }
            reply => {
                let _ = parent.write_all(b"QUIT\n");
                let _ = stop_child(&mut child);
                Err(io::Error::new(io::ErrorKind::TimedOut, format!("Paper Pure bridge startup: {reply:?}")))
            }
        }
    }
    fn request(&self, kind: &str, marker: u32) -> io::Result<()> {
        let mut process = self.process.borrow_mut();
        let process = process.as_mut().ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "Paper Pure panel is parked"))?;
        let result = (|| {
            writeln!(process.control, "{kind} {marker}")?;
            loop {
                let reply = line(&mut process.control)?;
                if let Some(done) = completion(&reply)? {
                    process.completed = done;
                    continue;
                }
                if reply != format!("OK {marker}") {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "Paper Pure marker mismatch"));
                }
                break;
            }
            Ok(())
        })();
        result.map_err(|e| io::Error::new(io::ErrorKind::TimedOut, format!("Paper Pure bridge: {e}")))
    }
    pub fn update(&self, rect: MxcfbRect, waveform: u32, mode: u32) -> io::Result<u32> {
        if rect.width == 0 || rect.height == 0 || rect.left >= WIDTH as u32 || rect.top >= HEIGHT as u32
            || rect.width > WIDTH as u32 - rect.left || rect.height > HEIGHT as u32 - rect.top {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Paper Pure update outside surface"));
        }
        let marker = self.marker.get().wrapping_add(1).max(1);
        self.request(update_kind(waveform, mode), marker)?;
        self.marker.set(marker);
        Ok(marker)
    }
    /// Engine queue drain, not a physical glass-settling measurement. Parking
    /// additionally waits for the helper's complete vendor shutdown sequence.
    pub fn wait(&self, marker: u32) -> io::Result<()> {
        if marker == 0 || marker != self.marker.get() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown Paper Pure marker"));
        }
        self.request("SYNC", marker)
    }
    pub fn wait_slice(&self, _: Duration) -> io::Result<bool> {
        // UPDATE acknowledged the immutable copy. Probe unsolicited DONE
        // lines without ever blocking the shared owner on a panel drive.
        let mut process = self.process.borrow_mut();
        let process = process.as_mut().ok_or_else(|| io::Error::new(
            io::ErrorKind::NotConnected, "Paper Pure panel is parked"))?;
        if let Some(status) = process.child.try_wait()? {
            return Err(io::Error::other(format!("Paper Pure helper exited {status}")));
        }
        for _ in 0..8 {
            let mut bytes = [0u8; 66];
            let n = unsafe { libc::recv(process.control.as_raw_fd(), bytes.as_mut_ptr().cast(),
                bytes.len(), libc::MSG_PEEK | libc::MSG_DONTWAIT) };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::WouldBlock { break; }
                if e.kind() == io::ErrorKind::Interrupted { continue; }
                return Err(e);
            }
            if n == 0 { return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Paper Pure bridge closed")); }
            let data = &bytes[..n as usize];
            let Some(end) = data.iter().position(|&b| b == b'\n') else {
                if data.len() == bytes.len() { return Err(io::Error::other("oversized bridge completion")); }
                break;
            };
            let done = std::str::from_utf8(&data[..end]).ok().and_then(|s| completion(s).ok().flatten())
                .ok_or_else(|| io::Error::other("invalid bridge completion"))?;
            let mut consumed = vec![0; end + 1];
            process.control.read_exact(&mut consumed)?;
            process.completed = done;
        }
        Ok(self.marker.get() == 0 || process.completed == self.marker.get())
    }
    pub fn quiesce(&self) -> io::Result<()> {
        if let Some(mut process) = self.process.borrow_mut().take() {
            let _ = process.control.write_all(b"QUIT\n");
            stop_child(&mut process.child)?;
        }
        Ok(())
    }
    pub fn is_quiesced(&self) -> bool { self.process.borrow().is_none() }
    pub fn hold_now(&self) {}
    pub fn governor_counts(&self) -> (u32, u32) { (0, 0) }
    pub fn relax(&self, _: Instant) -> bool { false }
    pub fn read_surface(&self, out: &mut [u8]) {
        assert_eq!(out.len(), BYTES);
        // SAFETY: open_over's caller owns the mapping for our lifetime.
        out.copy_from_slice(unsafe { std::slice::from_raw_parts(self.pixels, BYTES) });
    }
}
fn stop_child(child: &mut Child) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() { Ok(()) } else { Err(io::Error::other(format!("Paper Pure helper exited {status}"))) };
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "Paper Pure panel shutdown timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
impl Drop for Display { fn drop(&mut self) { let _ = self.quiesce(); } }

fn completion(reply: &str) -> io::Result<Option<u32>> {
    let Some(value) = reply.strip_prefix("DONE ") else { return Ok(None) };
    value.parse::<u32>().ok().filter(|n| *n != 0).map(Some)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid completion marker"))
}

fn update_kind(waveform: u32, mode: u32) -> &'static str {
    if mode == crate::mxcfb::UPDATE_MODE_FULL { "FULL" }
    else if waveform == crate::mxcfb::WAVEFORM_MODE_DU { "FAST" }
    else { "UPDATE" }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_refresh_intent_survives_the_bridge_boundary() {
        assert_eq!(update_kind(crate::mxcfb::WAVEFORM_MODE_DU, crate::mxcfb::UPDATE_MODE_FULL), "FULL");
        assert_eq!(update_kind(crate::mxcfb::WAVEFORM_MODE_AUTO, crate::mxcfb::UPDATE_MODE_PARTIAL), "UPDATE");
    }
    #[test]
    fn only_explicit_two_level_partials_request_fast_mode() {
        assert_eq!(update_kind(crate::mxcfb::WAVEFORM_MODE_DU, crate::mxcfb::UPDATE_MODE_PARTIAL), "FAST");
        assert_eq!(update_kind(crate::mxcfb::WAVEFORM_MODE_GC16, crate::mxcfb::UPDATE_MODE_PARTIAL), "UPDATE");
    }
    #[test]
    fn copy_acknowledgements_are_not_completion_markers() {
        assert_eq!(completion("OK 42").unwrap(), None);
        assert_eq!(completion("DONE 42").unwrap(), Some(42));
        assert!(completion("DONE 0").is_err());
        assert!(completion("DONE 42 extra").is_err());
    }
    #[test]
    fn replies_are_bounded_and_require_a_complete_line() {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        b.write_all(b"OK 42\n").unwrap();
        assert_eq!(line(&mut a).unwrap(), "OK 42");
        b.write_all(&[b'x'; 66]).unwrap();
        assert_eq!(line(&mut a).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
    #[test]
    fn closed_bridge_is_not_a_successful_reply() {
        let (mut a, b) = UnixStream::pair().unwrap();
        drop(b);
        assert_eq!(line(&mut a).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }
    #[test]
    fn a_parked_panel_cannot_acknowledge_a_wait() {
        let display = Display { process: RefCell::new(None), executable: PathBuf::new(),
            surface_fd: -1, pixels: std::ptr::null_mut(), marker: Cell::new(0) };
        assert_eq!(display.wait_slice(Duration::ZERO).unwrap_err().kind(), io::ErrorKind::NotConnected);
    }
}
