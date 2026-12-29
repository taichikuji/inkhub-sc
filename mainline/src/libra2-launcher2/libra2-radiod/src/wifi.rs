//! Conservative awake-idle policy: application sockets and advertised services
//! veto shutdown. LAN broadcast traffic alone must not keep the radio awake.
use std::{collections::BTreeSet, ffi::CStr, fs, io, net::{IpAddr, Ipv4Addr, Ipv6Addr}};
use crate::{Snapshot, busy_at};
pub const CONFIG: &str = "/mnt/onboard/libra2-linux/wifi/idle-minutes";
const ACTIVITY: &str = "/run/libra2-wifi-activity";

fn addresses() -> io::Result<BTreeSet<IpAddr>> {
    let mut first = std::ptr::null_mut();
    // getifaddrs owns a linked list until freeifaddrs; every pointer is read
    // only while that allocation is alive. We retain copied IP values only.
    if unsafe { libc::getifaddrs(&mut first) } != 0 { return Err(io::Error::last_os_error()); }
    let mut result = BTreeSet::new();
    let mut at = first;
    unsafe {
        while !at.is_null() {
            let entry = &*at;
            if !entry.ifa_addr.is_null() && !entry.ifa_name.is_null()
                && CStr::from_ptr(entry.ifa_name).to_bytes() != b"wlan0" {
                match (*entry.ifa_addr).sa_family as i32 {
                    libc::AF_INET => {
                        let a = &*(entry.ifa_addr as *const libc::sockaddr_in);
                        result.insert(IpAddr::V4(Ipv4Addr::from(a.sin_addr.s_addr.to_ne_bytes())));
                    }
                    libc::AF_INET6 => {
                        let a = &*(entry.ifa_addr as *const libc::sockaddr_in6);
                        result.insert(IpAddr::V6(Ipv6Addr::from(a.sin6_addr.s6_addr)));
                    }
                    _ => {}
                }
            }
            at = entry.ifa_next;
        }
        libc::freeifaddrs(first);
    }
    Ok(result)
}
fn endpoint(text: &str) -> Option<(IpAddr, u16)> {
    let (addr, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let ip = match addr.len() {
        8 => IpAddr::V4(Ipv4Addr::from(u32::from_str_radix(addr,16).ok()?.to_ne_bytes())),
        32 => {
            let mut bytes=[0;16];
            for (i, word) in addr.as_bytes().chunks_exact(8).enumerate() {
                let value=u32::from_str_radix(std::str::from_utf8(word).ok()?,16).ok()?;
                bytes[i*4..i*4+4].copy_from_slice(&value.to_ne_bytes());
            }
            IpAddr::V6(Ipv6Addr::from(bytes))
        }
        _ => return None,
    };
    Some((ip, port))
}
fn table_busy(text: &str, tcp: bool, other: &BTreeSet<IpAddr>) -> Option<bool> {
    if !text.lines().next()?.contains("local_address") { return None; }
    for row in text.lines().skip(1).filter(|s| !s.trim().is_empty()) {
        let cols: Vec<_> = row.split_whitespace().collect();
        let (local, port) = endpoint(cols.get(1)?)?;
        let (remote, remote_port) = endpoint(cols.get(2)?)?;
        let state = *cols.get(3)?;
        if local.is_loopback() || other.contains(&local) { continue; }
        if tcp {
            // Listening SSH alone is not an active session. All other public
            // TCP listeners protect services waiting to receive files.
            if state == "0A" { if port != 22 { return Some(true); } }
            else if !matches!(state, "06" | "07") { return Some(true); }
        } else {
            // DHCP and mDNS are housekeeping, not a reader's network task.
            // A connected UDP socket (including DNS/NTP) always protects work.
            if !remote.is_unspecified() || remote_port != 0 || !matches!(port, 67 | 68 | 5353) {
                return Some(true);
            }
        }
    }
    Some(false)
}
pub fn snapshot() -> Option<Snapshot> {
    let iface = "/sys/class/net/wlan0";
    if !std::path::Path::new(iface).exists() { return Some(Snapshot::default()); }
    let index = fs::read_to_string(format!("{iface}/ifindex")).ok()?;
    let mut s = Snapshot { powered: true, protected: busy_at(ACTIVITY),
        connected: BTreeSet::from([index.trim().to_string()]) };
    // Do not race the centralized sleep lifecycle, or a suspended launcher.
    s.protected |= std::path::Path::new("/run/libra2-pm.lock").exists();
    for pidfile in ["/run/libra2-share-wifi.pid", "/run/libra2-calibre.pid"] {
        if let Ok(pid) = fs::read_to_string(pidfile) {
            s.protected |= pid.trim().parse::<u32>().ok().is_some_and(|p| std::path::Path::new(&format!("/proc/{p}")).exists());
        }
    }
    let other = addresses().ok()?;
    for (name,tcp,optional) in [("tcp",true,false),("udp",false,false),("raw",false,false),
        ("tcp6",true,true),("udp6",false,true),("raw6",false,true)] {
        match fs::read_to_string(format!("/proc/net/{name}")) {
            Ok(text) => s.protected |= table_busy(&text,tcp,&other)?,
            Err(e) if optional && e.kind() == io::ErrorKind::NotFound => {},
            Err(_) => return None,
        }
    }
    Some(s)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn row(local:&str, remote:&str, state:&str)->String {format!("sl local_address rem_address st\n0: {local} {remote} {state} rest\n")}
    #[test] fn usb_ssh_does_not_hold_wifi_but_wifi_ssh_does() {
        let usb=BTreeSet::from(["192.168.2.2".parse().unwrap()]);
        assert_eq!(table_busy(&row("0202A8C0:0016","0102A8C0:1234","01"),true,&usb),Some(false));
        assert_eq!(table_busy(&row("4604A8C0:0016","0104A8C0:1234","01"),true,&usb),Some(true));
    }
    #[test] fn servers_and_inflight_connections_are_protected() {
        for state in ["01","02","03","04","05","08","09"] {
            assert_eq!(table_busy(&row("4604A8C0:C123","0104A8C0:01BB",state),true,&BTreeSet::new()),Some(true));
        }
        assert_eq!(table_busy(&row("00000000:0016","00000000:0000","0A"),true,&BTreeSet::new()),Some(false));
        assert_eq!(table_busy(&row("00000000:D045","00000000:0000","0A"),true,&BTreeSet::new()),Some(true));
        assert_eq!(table_busy(&row("4604A8C0:C123","0104A8C0:01BB","06"),true,&BTreeSet::new()),Some(false));
    }
    #[test] fn udp_tasks_protect_but_discovery_noise_does_not() {
        for port in ["0043","0044","14E9"] {assert_eq!(table_busy(&row(&format!("00000000:{port}"),"00000000:0000","07"),false,&BTreeSet::new()),Some(false));}
        assert_eq!(table_busy(&row("00000000:C123","00000000:0000","07"),false,&BTreeSet::new()),Some(true));
    }
    #[test] fn invalid_data_fails_safe_and_ipv6_is_parsed() {
        assert_eq!(table_busy("header\nnot a socket",true,&BTreeSet::new()),None);
        assert_eq!(table_busy("",true,&BTreeSet::new()),None);
        assert_eq!(endpoint("00000000000000000000000001000000:0016"),Some(("::1".parse().unwrap(),22)));
        assert_eq!(table_busy(&row("00000000000000000000000000000000:0050","00000000000000000000000000000000:0000","0A"),true,&BTreeSet::new()),Some(true));
    }
}
