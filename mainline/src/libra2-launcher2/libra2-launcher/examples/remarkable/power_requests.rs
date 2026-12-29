//! A private, acknowledged request path. Only the session may own the panel.
use std::{io, os::{fd::{AsRawFd, RawFd}, unix::net::{UnixDatagram, SocketAddr}}, path::{Path, PathBuf}, time::{Duration, Instant}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action { Sleep, Off }
struct Pending { action: Action, peer: SocketAddr, wake_seconds: Option<u32>, scheduled: bool, received: Instant }
pub struct Requests { socket: UnixDatagram, path: PathBuf, pending: Option<Pending> }
impl Requests {
    pub fn open(root: &Path) -> io::Result<Self> {
        let path=root.join("run/power.sock");
        if UnixDatagram::unbound()?.connect(&path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse,"Power request listener already active"));
        }
        match std::fs::remove_file(&path) {Ok(())=>(),Err(e) if e.kind()==io::ErrorKind::NotFound=>(),Err(e)=>return Err(e)}
        let socket=UnixDatagram::bind(&path)?;
        socket.set_nonblocking(true)?;
        Ok(Self {socket,path,pending:None})
    }
    pub fn wake_seconds(&self)->Option<u32> {self.pending.as_ref().and_then(|p|p.wake_seconds)}
    pub fn scheduled(&self)->bool {self.pending.as_ref().is_some_and(|p|p.scheduled)}
    /// Keep the panel parked while the policy resolves an alarm wake.
    pub fn wait_for_off(&mut self,input:&mut libra2_ui::input::Input)->bool {
        let start=Instant::now();
        loop {
            match self.poll() {
                Some(Action::Off)=>return true,
                Some(Action::Sleep)=>self.finish(false),
                None=>(),
            }
            if !input.poll().is_empty() || start.elapsed()>=Duration::from_secs(15) {return false;}
            let left=Duration::from_secs(15).saturating_sub(start.elapsed());
            input.wait(&[self.fd()],left.as_millis().min(1000) as i32);
        }
    }
    pub fn fd(&self)->RawFd {self.socket.as_raw_fd()}
    pub fn wait_ms(&self)->i32 {
        self.pending.as_ref().map(|p|Duration::from_secs(15).saturating_sub(p.received.elapsed()).as_millis().min(i32::MAX as u128) as i32).unwrap_or(-1)
    }
    fn reply(&self,peer:&SocketAddr,text:&[u8]) {
        if let Some(path)=peer.as_pathname() {let _=self.socket.send_to(text,path);}
    }
    pub fn poll(&mut self)->Option<Action> {
        if self.pending.as_ref().is_some_and(|p|p.received.elapsed()>Duration::from_secs(15)) {
            self.finish(false);
        }
        let mut bytes=[0;128];
        // Bound each pass even if a faulty client floods the socket.
        for _ in 0..16 {
            let (n,peer)=match self.socket.recv_from(&mut bytes) {Ok(v)=>v,Err(_)=>break};
            let scheduled=bytes[..n].starts_with(b"sleep-off ");
            let parsed=if scheduled { &bytes[b"sleep-off ".len()..n] } else { &bytes[..n] };
            let expanded=if scheduled {[b"sleep ".as_slice(),parsed].concat()} else {parsed.to_vec()};
            let (action,wake_seconds)=parse(&expanded);
            if self.pending.is_some() || action.is_none() || peer.as_pathname().is_none() {
                self.reply(&peer,b"error");
            } else {
                self.pending=Some(Pending {action:action.unwrap(),peer,wake_seconds,scheduled,received:Instant::now()});
            }
        }
        self.pending.as_ref().map(|p|p.action)
    }
    pub fn finish(&mut self,ok:bool) {
        if let Some(p)=self.pending.take() {self.reply(&p.peer,if ok {b"ok"} else {b"error"});}
    }
}
impl Drop for Requests {fn drop(&mut self) {self.finish(false);let _=std::fs::remove_file(&self.path);}}

fn parse(bytes:&[u8])->(Option<Action>,Option<u32>) {
    match bytes {
        b"sleep"=>(Some(Action::Sleep),None),
        b"off"=>(Some(Action::Off),None),
        _=> {
            let seconds=bytes.strip_prefix(b"sleep ").filter(|b|!b.is_empty() && b.iter().all(u8::is_ascii_digit))
                .and_then(|b|std::str::from_utf8(b).ok()).and_then(|s|s.parse::<u32>().ok())
                .filter(|n|(1..=86400).contains(n));
            if seconds.is_some() {(Some(Action::Sleep),seconds)} else {(None,None)}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wake_intervals_are_strict_and_bounded() {
        assert_eq!(parse(b"sleep 45"),(Some(Action::Sleep),Some(45)));
        for bad in [b"sleep 0".as_slice(),b"sleep 86401",b"sleep -1",b"sleep 45 junk",b"off 45",b"sleep 4294967296"] {
            assert_eq!(parse(bad),(None,None));
        }
    }
    #[test]
    fn acknowledged_requests_reject_bad_and_duplicate_commands() {
        let root=std::env::temp_dir().join(format!("inkhub-power-request-{}",std::process::id()));
        std::fs::create_dir_all(root.join("run")).unwrap();
        let mut server=Requests::open(&root).unwrap();
        assert!(Requests::open(&root).is_err());
        let client=UnixDatagram::bind(root.join("client")).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut bytes=[0;16];
        client.send_to(b"garbage",&server.path).unwrap();assert_eq!(server.poll(),None);
        let n=client.recv(&mut bytes).unwrap();assert_eq!(&bytes[..n],b"error");
        client.send_to(b"sleep",&server.path).unwrap();assert_eq!(server.poll(),Some(Action::Sleep));
        client.send_to(b"off",&server.path).unwrap();assert_eq!(server.poll(),Some(Action::Sleep));
        let n=client.recv(&mut bytes).unwrap();assert_eq!(&bytes[..n],b"error");
        server.finish(true);let n=client.recv(&mut bytes).unwrap();assert_eq!(&bytes[..n],b"ok");
        client.send_to(b"off",&server.path).unwrap();assert_eq!(server.poll(),Some(Action::Off));
        server.pending.as_mut().unwrap().received=Instant::now()-Duration::from_secs(16);
        assert_eq!(server.poll(),None);let n=client.recv(&mut bytes).unwrap();assert_eq!(&bytes[..n],b"error");
        client.send_to(b"sleep-off 45",&server.path).unwrap();
        assert_eq!(server.poll(),Some(Action::Sleep));
        assert!(server.scheduled());assert_eq!(server.wake_seconds(),Some(45));
        server.finish(true);let _=client.recv(&mut bytes).unwrap();
        client.send_to(b"sleep 45",&server.path).unwrap();
        assert_eq!(server.poll(),Some(Action::Sleep));assert!(!server.scheduled());
        server.finish(true);let _=client.recv(&mut bytes).unwrap();
        client.send_to(b"sleep-off 0",&server.path).unwrap();assert_eq!(server.poll(),None);
        let n=client.recv(&mut bytes).unwrap();assert_eq!(&bytes[..n],b"error");
        drop(server);drop(client);std::fs::remove_dir_all(root).unwrap();
    }
}
