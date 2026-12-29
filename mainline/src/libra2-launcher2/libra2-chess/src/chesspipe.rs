//! The process at the other end of the pipe (round 41b).
//!
//! `libra2-chess/src/chessengine.rs` is the protocol and it is pure; this is the twenty
//! lines under it that have an operating system in them. It is declared by
//! `libra2-chess/src/lib.rs` and by the two harnesses and NOT by `libra2-launcher/src/lib.rs`, for
//! `libra2-calculator/src/calcview.rs`'s own reason turned round: everything here needs a
//! process, so a test of it would be a test that spawns an armv7 binary, and
//! that is a test that runs nowhere.
//!
//! # Non-blocking, and it is the whole of why this file exists
//!
//! A search at the Hard strength takes up to twelve seconds. A loop that read
//! the engine's pipe with an ordinary blocking read would stop reading
//! `/dev/input` for those twelve seconds, and round 26b measured what that
//! costs on this device: the kernel's evdev buffer overruns and the taps that
//! happened in the meantime are thrown away. So the read end is `O_NONBLOCK`,
//! the loop asks what has arrived and carries on, and the reader can leave the
//! app or turn the device while the engine is still thinking.

use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::process::{Child, Command, Stdio};

use crate::chessengine::Talker;

/// A running engine.
pub struct Pipe {
    child: Child,
    /// Whatever has come out of the engine and is not yet a whole line.
    tail: String,
    /// Set once the process has been reaped, so `alive` stops asking.
    finished: bool,
}

impl Pipe {
    /// Start the engine.
    ///
    /// `dir` is the app's own directory, which is where the engine is and
    /// where it is run from: GNU Chess reads `gnuchess.ini` and its opening
    /// book out of the prefix it was built with, which
    /// `mainline/build-gnuchess.sh` set to the mount point this app gets.
    ///
    /// `Err` is one sentence. There is no fallback and there must not be one:
    /// a chess app whose engine will not start has nothing to play against,
    /// and an app that quietly played itself would be worse than one that says
    /// so.
    pub fn open(exe: &std::path::Path, dir: &std::path::Path) -> Result<Pipe, String> {
        let child = Command::new(exe)
            .arg("--xboard")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // The engine's own complaints go to the log with everything else,
            // which is what the launcher does with our stderr.
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("{} would not start: {e}", exe.display()))?;

        let out = child.stdout.as_ref().ok_or_else(|| "the engine has no output".to_string())?;
        // SAFETY: the fd belongs to the child's stdout, which this struct owns
        // for as long as it lives.
        let fd = out.as_raw_fd();
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL, 0) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            return Err("the engine's pipe would not go non-blocking".to_string());
        }

        Ok(Pipe { child, tail: String::new(), finished: false })
    }

    /// Child identity stays owned by this Pipe until it is reaped.
    pub fn pid(&self) -> libc::pid_t { self.child.id() as libc::pid_t }

    /// Stop it, and wait for it, so no engine is left behind when the reader
    /// leaves. The launcher gets the panel back the moment this app exits and
    /// a search still running would be a core of an 800 MHz processor spent on
    /// a game nobody is looking at.
    pub fn close(&mut self) {
        if self.finished {
            return;
        }
        // Closing stdin is how an xboard engine is told the conversation is
        // over, and it is what `quit` does when the engine is not listening.
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.finished = true;
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.close();
    }
}

impl Talker for Pipe {
    fn send(&mut self, line: &str) -> Result<(), String> {
        let stdin = self
            .child
            .stdin
            .as_mut()
            .ok_or_else(|| "the engine's input has already been closed".to_string())?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
            .map_err(|e| format!("could not say {line:?} to the engine: {e}"))
    }

    fn receive(&mut self) -> Result<Vec<String>, String> {
        let Some(out) = self.child.stdout.as_mut() else {
            return Ok(Vec::new());
        };
        let mut buf = [0u8; 4096];
        loop {
            match out.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.tail.push_str(&String::from_utf8_lossy(&buf[..n])),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("could not read the engine: {e}")),
            }
        }
        // WHOLE LINES ONLY. A partial line left in the buffer is the normal
        // case on a non-blocking pipe, and handing half of "move e7e5" to the
        // parser would be a move thrown away.
        let mut lines = Vec::new();
        while let Some(at) = self.tail.find('\n') {
            let line: String = self.tail.drain(..=at).collect();
            let line = line.trim_end_matches(['\n', '\r']).to_string();
            if !line.is_empty() {
                lines.push(line);
            }
        }
        Ok(lines)
    }

    fn alive(&mut self) -> bool {
        if self.finished {
            return false;
        }
        match self.child.try_wait() {
            Ok(Some(_)) => {
                self.finished = true;
                false
            }
            Ok(None) => true,
            // A process we cannot ask about is one we treat as gone, which is
            // the safe direction: the app says the engine has stopped rather
            // than waiting for a move that is never coming.
            Err(_) => false,
        }
    }
}
