//! E70K10B RAM Try only. The driver accepts two percentages, never AW codes.
//! Keep one descriptor for the session so a launcher exit also cuts power.
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};

thread_local! {
    static LAMP: RefCell<Option<File>> = const { RefCell::new(None) };
}

pub fn selected() -> bool {
    static TRY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRY.get_or_init(|| {
        std::env::var("INKHUB_LIBRA_B_LIGHT").as_deref() == Ok("1")
            && std::path::Path::new("/dev/inkhub-light").exists()
    })
}

pub fn bind() -> bool {
    LAMP.with(|lamp| {
        if lamp.borrow().is_none() {
            *lamp.borrow_mut() = OpenOptions::new()
                .write(true)
                .open("/dev/inkhub-light")
                .ok();
        }
        lamp.borrow().is_some()
    })
}

pub fn drive(total: f32, warmth: f32) -> io::Result<()> {
    if !(0.0..=1.0).contains(&total) || !(0.0..=1.0).contains(&warmth) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let level = [
        (total * 100.0).round() as u8,
        (warmth * 100.0).round() as u8,
    ];
    LAMP.with(|lamp| {
        lamp.borrow_mut()
            .as_mut()
            .ok_or(io::ErrorKind::NotConnected)?
            .write_all(&level)
    })
}
