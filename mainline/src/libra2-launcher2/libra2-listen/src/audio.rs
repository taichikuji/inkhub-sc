//! Decode in a child process and relay bounded PCM to the system BlueALSA client.
//! Slint remains exclusively on its main thread. No shell interpolates a media path.
use crate::library::{locate, Book, Position};
use std::{
    io::{Read, Write},
    os::fd::{AsRawFd, RawFd},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, Debug, PartialEq)]
pub struct Sink {
    pub path: String,
    pub name: String,
    pub rate: u32,
    pub channels: u32,
}
pub fn preferred_sink(sinks: &[Sink], preferred: Option<&str>) -> Option<usize> {
    preferred
        .and_then(|p| sinks.iter().position(|s| s.path == p))
        .or_else(|| (sinks.len() == 1).then_some(0))
}
fn text_command(program: &str, args: &[&str]) -> Result<String, String> {
    let mut child = crate::library::child(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Bluetooth did not respond. Try reconnecting your audio device.".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Bluetooth audio is unavailable. Reconnect your speaker or headphones.".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into())
}
fn command(args: &[&str]) -> Result<String, String> {
    text_command("bluealsa-cli", args)
}
#[derive(Clone, Debug, PartialEq)]
pub struct OutputStatus {
    pub volume: Option<u32>,
    pub battery: Option<u32>,
}
pub fn percentage(text: &str) -> Option<u32> {
    let value = text.trim();
    let n = if let Some(hex) = value.split_whitespace().next()?.strip_prefix("0x") {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        value
            .split_whitespace()
            .next()?
            .trim_end_matches('%')
            .parse()
            .ok()?
    };
    (n <= 100).then_some(n)
}
pub fn parse_status(info: &str, device: &str) -> OutputStatus {
    let volume = info.lines().find_map(|line| {
        let raw = line
            .trim()
            .strip_prefix("Volume: L: ")?
            .split_whitespace()
            .next()?
            .parse::<u32>()
            .ok()?;
        (raw <= 127).then_some((raw * 100 + 63) / 127)
    });
    let battery = device.lines().find_map(|line| {
        line.trim()
            .strip_prefix("Battery Percentage:")
            .and_then(percentage)
    });
    OutputStatus { volume, battery }
}
pub fn status(sink: &Sink) -> Result<OutputStatus, String> {
    let info = command(&["info", &sink.path])?;
    let address = sink
        .path
        .split("/dev_")
        .nth(1)
        .and_then(|s| s.split('/').next())
        .ok_or("Unknown Bluetooth output")?
        .replace('_', ":");
    let device = text_command("bluetoothctl", &["info", &address]).unwrap_or_default();
    Ok(parse_status(&info, &device))
}
pub fn parse_info(path: &str, info: &str) -> Result<Sink, String> {
    fn value<'a>(info: &'a str, key: &str) -> Option<&'a str> {
        info.lines()
            .find_map(|l| l.trim().strip_prefix(key).map(str::trim))
    }
    let rate = value(info, "Sampling:")
        .or_else(|| value(info, "Rate:"))
        .and_then(|s| s.split_whitespace().next()?.parse().ok())
        .ok_or("Audio output has no sample rate")?;
    let channels = value(info, "Channels:")
        .and_then(|s| s.parse().ok())
        .ok_or("Audio output has no channel count")?;
    let format = value(info, "Format:").unwrap_or("");
    if !format.contains("S16_LE") || !matches!(channels, 1 | 2) || !(8000..=192000).contains(&rate)
    {
        return Err("This audio output does not offer supported 16-bit PCM".into());
    }
    let name = value(info, "Device name:")
        .or_else(|| value(info, "Name:"))
        .unwrap_or("Bluetooth audio")
        .to_string();
    Ok(Sink {
        path: path.into(),
        name,
        rate,
        channels,
    })
}
pub fn sinks() -> Result<Vec<Sink>, String> {
    let paths = command(&["list-pcms"])?;
    let mut found = vec![];
    for path in paths
        .lines()
        .map(str::trim)
        .filter(|s| s.starts_with("/org/bluealsa/") && s.ends_with("/a2dpsrc/sink"))
    {
        let mut sink = parse_info(path, &command(&["info", path])?)?;
        if let Some(address) = path
            .split("/dev_")
            .nth(1)
            .and_then(|s| s.split('/').next())
            .map(|s| s.replace('_', ":"))
        {
            if let Ok(text) = text_command("bluetoothctl", &["info", &address]) {
                if let Some(name) = text.lines().find_map(|l| l.trim().strip_prefix("Alias: ")) {
                    sink.name = name.to_string();
                }
            }
        }
        found.push(sink);
    }
    Ok(found)
}
fn a2dp_volume(percent: u32) -> u32 {
    (percent.min(100) * 127 + 50) / 100
}
pub fn volume(sink: &Sink, percent: u32) -> Result<(), String> {
    // BlueALSA 4.3.1 accepts transport units, not a percentage suffix.
    command(&["volume", &sink.path, &a2dp_volume(percent).to_string()]).map(|_| ())
}

/// BlueALSA flushes each notification line. Keep one sleeping subscriber instead
/// of repeatedly starting commands to discover a headphone button press.
pub struct VolumeMonitor {
    child: Option<Child>,
    output: Option<ChildStdout>,
    pending: Vec<u8>,
    retry: Instant,
}
impl VolumeMonitor {
    pub fn new() -> Self {
        Self {
            child: None,
            output: None,
            pending: Vec::new(),
            retry: Instant::now(),
        }
    }
    pub fn fd(&self) -> Option<RawFd> {
        self.output.as_ref().map(AsRawFd::as_raw_fd)
    }
    fn stop(&mut self) {
        self.output = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.pending.clear();
        self.retry = Instant::now() + Duration::from_secs(30);
    }
    pub fn poll(&mut self, path: Option<&str>) -> bool {
        if self.child.is_none() && Instant::now() >= self.retry {
            self.retry = Instant::now() + Duration::from_secs(30);
            if let Ok(mut child) = crate::library::child("bluealsa-cli")
                .args(["monitor", "--properties=Volume,SoftVolume"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                let output = child.stdout.take().unwrap();
                if nonblock(output.as_raw_fd()).is_ok() {
                    self.output = Some(output);
                    self.child = Some(child);
                } else {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
        let mut changed = false;
        // Bounded even if a faulty service floods the subscriber.
        for _ in 0..16 {
            let Some(output) = self.output.as_mut() else {
                break;
            };
            let mut bytes = [0; 4096];
            match output.read(&mut bytes) {
                Ok(0) => {
                    self.stop();
                    break;
                }
                Ok(n) => {
                    self.pending.extend_from_slice(&bytes[..n]);
                    while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
                        changed |= volume_notification(
                            &String::from_utf8_lossy(&self.pending[..end]),
                            path,
                        );
                        self.pending.drain(..=end);
                    }
                    if self.pending.len() > 8192 {
                        self.stop();
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.stop();
                    break;
                }
            }
        }
        changed
    }
}
impl Drop for VolumeMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}
fn volume_notification(line: &str, selected: Option<&str>) -> bool {
    let Some(selected) = selected else {
        return false;
    };
    let mut words = line.split_whitespace();
    match words.next() {
        Some("PropertyChanged") => {
            words.next() == Some(selected) && matches!(words.next(), Some("Volume" | "SoftVolume"))
        }
        Some("PCMAdded" | "PCMRemoved") => words.next() == Some(selected),
        Some("ServiceRunning" | "ServiceStopped") => true,
        _ => false,
    }
}
#[derive(Clone)]
pub enum Request {
    Play(u64, Book, Position, Sink),
    Pause,
    Timer(u32),
    Quit,
}
#[derive(Debug)]
pub enum Event {
    Playing,
    Position(f64),
    Paused,
    Finished,
    Error(String),
    TimerEnded,
}
pub struct Worker {
    pub tx: Sender<Request>,
    pub rx: Receiver<(u64, Event)>,
    join: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn new(tools: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        let (etx, erx) = mpsc::channel();
        let join = thread::spawn(move || work(tools, rx, etx));
        Self {
            tx,
            rx: erx,
            join: Some(join),
        }
    }
}
impl Worker {
    pub fn close(&mut self) {
        let _ = self.tx.send(Request::Pause);
        let _ = self.tx.send(Request::Quit);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.close();
    }
}
struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Session {
    decoder: ChildGuard,
    output: ChildGuard,
    read: ChildStdout,
    write: Option<ChildStdin>,
    book: Book,
    position: Position,
    sink: Sink,
    track: usize,
    buffer: [u8; 8192],
    used: usize,
    sent: usize,
    eof: bool,
    drain_started: Option<Instant>,
}
fn nonblock(fd: RawFd) -> Result<(), String> {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}
impl Session {
    fn new(
        tools: &std::path::Path,
        book: Book,
        position: Position,
        sink: Sink,
    ) -> Result<Self, String> {
        let (track, offset) = locate(&book, position.seconds);
        let mut decoder = ChildGuard(
            crate::library::child(tools.join("ffmpeg"))
                .args(["-nostdin", "-v", "error", "-ss"])
                .arg(format!("{offset:.4}"))
                .arg("-i")
                .arg(&book.tracks[track].path)
                .args(["-map", "0:a:0", "-vn", "-af"])
                .arg(format!("atempo={:.3}", position.speed.clamp(0.75, 2.)))
                .arg("-ac")
                .arg(sink.channels.to_string())
                .arg("-ar")
                .arg(sink.rate.to_string())
                .args(["-f", "s16le", "-c:a", "pcm_s16le", "pipe:1"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()
                .map_err(|e| format!("Cannot start audio decoder: {e}"))?,
        );
        let mut output = ChildGuard(
            crate::library::child("bluealsa-cli")
                .args(["open", &sink.path])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .map_err(|e| format!("Cannot open Bluetooth audio: {e}"))?,
        );
        let read = decoder.0.stdout.take().unwrap();
        let write = output.0.stdin.take().unwrap();
        nonblock(read.as_raw_fd())?;
        nonblock(write.as_raw_fd())?;
        Ok(Self {
            decoder,
            output,
            read,
            write: Some(write),
            book,
            position,
            sink,
            track,
            buffer: [0; 8192],
            used: 0,
            sent: 0,
            eof: false,
            drain_started: None,
        })
    }
    /// true means the track finished and BlueALSA drained its final frames.
    fn step(&mut self) -> Result<bool, String> {
        if let Some(status) = self.output.0.try_wait().map_err(|e| e.to_string())? {
            if self.eof && self.write.is_none() && status.success() {
                return Ok(true);
            }
            return Err(
                "Bluetooth audio disconnected. Reconnect your speaker, then press Play.".into(),
            );
        }
        if self.sent == self.used && !self.eof {
            match self.read.read(&mut self.buffer) {
                Ok(0) => {
                    self.eof = true;
                }
                Ok(n) => {
                    self.used = n;
                    self.sent = 0
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        if self.sent < self.used {
            match self
                .write
                .as_mut()
                .unwrap()
                .write(&self.buffer[self.sent..self.used])
            {
                Ok(0) => return Err("Bluetooth audio stopped accepting sound".into()),
                Ok(n) => {
                    self.sent += n;
                    self.position.seconds = (self.position.seconds
                        + n as f64 / (self.sink.rate * self.sink.channels * 2) as f64
                            * self.position.speed)
                        .min(
                            self.book.tracks[self.track].start
                                + self.book.tracks[self.track].duration,
                        );
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(format!("Bluetooth audio stopped: {e}")),
            }
        }
        if self.eof && self.sent == self.used && self.write.is_some() {
            if let Some(status) = self.decoder.0.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err("This audio file could not be decoded".into());
                }
            } else {
                return Ok(false);
            }
            self.write.take();
            self.drain_started = Some(Instant::now());
        }
        if self
            .drain_started
            .map(|at| at.elapsed() > Duration::from_secs(5))
            .unwrap_or(false)
        {
            return Err("Bluetooth audio did not finish its queued sound".into());
        }
        Ok(false)
    }
}
fn work(tools: PathBuf, requests: Receiver<Request>, events: Sender<(u64, Event)>) {
    let mut generation = 0;
    let mut session: Option<Session> = None;
    let mut deadline: Option<Instant> = None;
    let mut last = Instant::now();
    loop {
        let request = if session.is_some() {
            requests.recv_timeout(Duration::from_millis(10)).ok()
        } else if let Some(until) = deadline {
            match requests.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(r) => Some(r),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match requests.recv() {
                Ok(r) => Some(r),
                Err(_) => break,
            }
        };
        if let Some(request) = request {
            match request {
                Request::Quit => break,
                Request::Timer(minutes) => {
                    deadline = if minutes == 0 {
                        None
                    } else {
                        Some(Instant::now() + Duration::from_secs(minutes as u64 * 60))
                    }
                }
                Request::Pause => {
                    if let Some(s) = session.take() {
                        let _ = events.send((generation, Event::Position(s.position.seconds)));
                    }
                    let _ = events.send((generation, Event::Paused));
                }
                Request::Play(gen, book, pos, sink) => {
                    generation = gen;
                    session.take();
                    match Session::new(&tools, book, pos, sink) {
                        Ok(s) => {
                            session = Some(s);
                            let _ = events.send((generation, Event::Playing));
                        }
                        Err(e) => {
                            let _ = events.send((generation, Event::Error(e)));
                        }
                    }
                }
            }
        }
        if deadline.map(|t| Instant::now() >= t).unwrap_or(false) {
            deadline = None;
            if let Some(s) = session.take() {
                let _ = events.send((generation, Event::Position(s.position.seconds)));
            }
            let _ = events.send((generation, Event::TimerEnded));
        }
        if let Some(s) = session.as_mut() {
            match s.step() {
                Ok(true) => {
                    let s = session.take().unwrap();
                    let mut pos = s.position.clone();
                    let next = s.track + 1;
                    let book = s.book.clone();
                    let sink = s.sink.clone();
                    drop(s);
                    if next >= book.tracks.len() {
                        let _ = events.send((generation, Event::Position(book.duration)));
                        let _ = events.send((generation, Event::Finished));
                    } else {
                        pos.seconds = book.tracks[next].start;
                        match Session::new(&tools, book, pos, sink) {
                            Ok(s) => session = Some(s),
                            Err(e) => {
                                let _ = events.send((generation, Event::Error(e)));
                            }
                        }
                    }
                }
                Err(e) => {
                    let s = session.take().unwrap();
                    let _ = events.send((generation, Event::Position(s.position.seconds)));
                    let _ = events.send((generation, Event::Error(e)));
                }
                Ok(false) => {}
            }
        }
        if last.elapsed() >= Duration::from_secs(1) {
            last = Instant::now();
            if let Some(s) = &session {
                let _ = events.send((generation, Event::Position(s.position.seconds)));
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_selection_restores_preference_or_uses_the_only_connected_sink() {
        let sinks: Vec<_> = ["/one", "/two"]
            .into_iter()
            .map(|p| Sink {
                path: p.into(),
                name: p.into(),
                rate: 48000,
                channels: 2,
            })
            .collect();
        assert_eq!(preferred_sink(&[], Some("/one")), None);
        assert_eq!(preferred_sink(&sinks[..1], None), Some(0));
        assert_eq!(preferred_sink(&sinks[..1], Some("/gone")), Some(0));
        assert_eq!(preferred_sink(&sinks, Some("/two")), Some(1));
        assert_eq!(preferred_sink(&sinks, Some("/gone")), None);
        assert_eq!(preferred_sink(&sinks, None), None);
    }
    #[test]
    fn volume_notifications_only_refresh_the_selected_output() {
        assert!(volume_notification(
            "PropertyChanged /chosen Volume 0x4747",
            Some("/chosen")
        ));
        assert!(volume_notification("PCMAdded /chosen", Some("/chosen")));
        assert!(volume_notification(
            "ServiceRunning org.bluealsa",
            Some("/chosen")
        ));
        assert!(!volume_notification(
            "PropertyChanged /other Volume 0x4747",
            Some("/chosen")
        ));
        assert!(!volume_notification(
            "PropertyChanged /chosen Running true",
            Some("/chosen")
        ));
        assert!(!volume_notification(
            "PropertyChanged /chosen Volume 0x4747",
            None
        ));
        assert!(!volume_notification("PropertyChanged", Some("/chosen")));
    }
    #[test]
    fn volume_round_trips_the_a2dp_transport_scale() {
        assert_eq!(a2dp_volume(0), 0);
        assert_eq!(a2dp_volume(50), 64);
        assert_eq!(a2dp_volume(100), 127);
        assert_eq!(a2dp_volume(150), 127);
        for percent in 0..=100 {
            let status = parse_status(
                &format!(
                    "Volume: L: {} R: {}",
                    a2dp_volume(percent),
                    a2dp_volume(percent)
                ),
                "",
            );
            assert_eq!(status.volume, Some(percent));
        }
    }
    #[test]
    fn accessory_status_preserves_unknown_battery_and_scales_volume() {
        assert_eq!(
            parse_status("Volume: L: 64 R: 64", "Battery Percentage: 0x50 (80)"),
            OutputStatus {
                volume: Some(50),
                battery: Some(80)
            }
        );
        assert_eq!(
            parse_status("Volume: L: 127 R: 127", "Connected: yes").battery,
            None
        );
        assert_eq!(percentage("101"), None);
        assert_eq!(percentage("80%"), Some(80));
    }
    #[test]
    fn timer_expires_even_while_paused() {
        let mut worker = Worker::new(PathBuf::from("/unused"));
        worker.tx.send(Request::Timer(1)).unwrap();
        let (_, event) = worker.rx.recv_timeout(Duration::from_secs(65)).unwrap();
        assert!(matches!(event, Event::TimerEnded));
        worker.close();
    }
    #[test]
    fn pcm_is_read_not_assumed() {
        let sink = parse_info("/pcm", "Format: S16_LE\nChannels: 2\nSampling: 44100 Hz").unwrap();
        assert_eq!(sink.rate, 44100);
        assert_eq!(sink.channels, 2);
        assert!(parse_info("/pcm", "Format: FLOAT_LE\nChannels: 2\nSampling: 44100 Hz").is_err());
        assert!(parse_info("/pcm", "Format: S16_LE\nChannels: 7\nSampling: 44100 Hz").is_err());
    }
}
