//! Drain the fast pen digitizer while a synchronous e-ink refresh is running.
//! This thread never accesses Slint. Its bounded queue wakes the normal input loop.
use std::{fs::File, io::{self, Read, Write}, os::unix::{io::AsRawFd, net::UnixStream},
    sync::{Arc, Mutex}, thread::{self, JoinHandle}};
use super::{InputEvent, EVENT_SIZE, EV_SYN, SYN_DROPPED};

type Raw = (u16, u16, i32);
const LIMIT: usize = 8192;
pub(super) struct Pump {
    queue: Arc<Mutex<Vec<Raw>>>,
    wake: UnixStream,
    stop: UnixStream,
    worker: Option<JoinHandle<()>>,
}
impl Pump {
    pub fn open(mut source: File) -> io::Result<Self> {
        let (wake, mut notify) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        notify.set_nonblocking(true)?;
        let (stop, stopping) = UnixStream::pair()?;
        let queue = Arc::new(Mutex::new(Vec::new()));
        let pending = queue.clone();
        let worker = thread::Builder::new().name("pen-input".into()).spawn(move || {
            let mut bytes = [0; EVENT_SIZE * 64];
            loop {
                // The pen device is marked as input, so on a board running
                // kernel autosleep a stroke holds the device awake until this
                // thread has read it and taken the process's timed wake lock
                // (crate::wakelock). Both descriptors remain owned by this
                // thread until it exits.
                let ready = crate::wakelock::wait(
                    &[(source.as_raw_fd(), crate::wakelock::Mark::Input),
                      (stopping.as_raw_fd(), crate::wakelock::Mark::Idle)], -1);
                if ready.is_empty() { continue; }
                if ready.contains(&stopping.as_raw_fd()) { break; }
                match source.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut queue = pending.lock().unwrap();
                        let empty = queue.is_empty();
                        for chunk in bytes[..n].chunks_exact(EVENT_SIZE) {
                            // Linux evdev reads complete input_event records.
                            let ev = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const InputEvent) };
                            if queue.len() >= LIMIT {
                                queue.clear();
                                queue.push((EV_SYN, SYN_DROPPED, 0));
                            }
                            queue.push((ev.type_, ev.code, ev.value));
                        }
                        if empty { let _ = notify.write(&[1]); }
                    }
                    Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => (),
                    Err(_) => break,
                }
            }
        })?;
        Ok(Self { queue, wake, stop, worker: Some(worker) })
    }
    pub fn fd(&self) -> i32 { self.wake.as_raw_fd() }
    pub fn drain(&mut self) -> Vec<Raw> {
        let mut bytes = [0; 32];
        while self.wake.read(&mut bytes).is_ok_and(|n| n > 0) {}
        std::mem::take(&mut *self.queue.lock().unwrap())
    }
}
impl Drop for Pump {
    fn drop(&mut self) {
        let _ = self.stop.write(&[1]);
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::io::{FromRawFd, IntoRawFd}, time::{Duration, Instant}};
    fn pair() -> (Pump, UnixStream) {
        let (read, write) = UnixStream::pair().unwrap();
        read.set_nonblocking(true).unwrap();
        let file = unsafe { File::from_raw_fd(read.into_raw_fd()) };
        (Pump::open(file).unwrap(), write)
    }
    fn send(write: &mut UnixStream, events: &[Raw]) {
        let raw: Vec<_> = events.iter().map(|&(type_, code, value)| InputEvent {
            type_, code, value, ..InputEvent::default()
        }).collect();
        let bytes = unsafe { std::slice::from_raw_parts(raw.as_ptr() as *const u8, raw.len()*EVENT_SIZE) };
        write.write_all(bytes).unwrap();
    }
    fn await_count(pump: &Pump, minimum: usize) {
        let end = Instant::now()+Duration::from_secs(3);
        while pump.queue.lock().unwrap().len() < minimum {
            assert!(Instant::now()<end, "pen worker did not drain input");
            thread::sleep(Duration::from_millis(2));
        }
    }
    #[test]
    fn refresh_stall_preserves_both_quick_taps_among_hover_reports() {
        let (mut pump, mut write) = pair();
        let mut events = Vec::new();
        for _ in 0..2 {
            for x in 0..600 { events.extend([(3,0,x),(EV_SYN,0,0)]); }
            events.extend([(1,330,1),(EV_SYN,0,0),(1,330,0),(EV_SYN,0,0)]);
        }
        send(&mut write,&events);
        // The UI has not polled once. The worker must still drain the source.
        await_count(&pump,events.len());
        let mut fd = libc::pollfd {fd:pump.fd(),events:libc::POLLIN,revents:0};
        assert_eq!(unsafe {libc::poll(&mut fd,1,0)},1);
        assert_eq!(pump.drain(),events);
        assert_eq!(unsafe {libc::poll(&mut fd,1,0)},0);
        send(&mut write,&[(1,330,1),(EV_SYN,0,0)]);
        await_count(&pump,2);
        assert_eq!(pump.drain(),vec![(1,330,1),(EV_SYN,0,0)]);
    }
    #[test]
    fn overflow_is_bounded_and_explicit() {
        let (mut pump, mut write) = pair();
        send(&mut write,&vec![(3,0,42);LIMIT]);
        await_count(&pump,LIMIT);
        send(&mut write,&[(1,330,0),(EV_SYN,0,0)]);
        let end=Instant::now()+Duration::from_secs(3);
        while pump.queue.lock().unwrap().len()==LIMIT {
            assert!(Instant::now()<end);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(pump.drain(),vec![(EV_SYN,SYN_DROPPED,0),(1,330,0),(EV_SYN,0,0)]);
    }
    #[test]
    fn dropping_an_idle_pump_wakes_and_joins_its_thread() {
        let (pump,_write)=pair();
        let start=Instant::now();
        drop(pump);
        assert!(start.elapsed()<Duration::from_secs(1));
    }
}
