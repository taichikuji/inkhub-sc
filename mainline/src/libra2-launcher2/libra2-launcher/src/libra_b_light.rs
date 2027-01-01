//! E70K10B RAM Try only. The driver accepts two percentages, never AW codes.
//! Keep one descriptor for the session so a launcher exit also cuts power.
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};

enum Session<W> {
    New,
    Ready(W, Option<[u8; 2]>),
    Stopped,
}

impl<W: Write> Session<W> {
    fn send(&mut self, total: f32, warmth: f32) -> io::Result<()> {
        let Self::Ready(device, last) = self else {
            return Ok(());
        };
        let result = if (0.0..=1.0).contains(&total) && (0.0..=1.0).contains(&warmth) {
            let pair = [
                (total * 100.0).round() as u8,
                (warmth * 100.0).round() as u8,
            ];
            // A drag and its release often resolve to the same percentages.
            // Never suppress an explicit power-off, even at the same warmth.
            if pair[0] != 0 && *last == Some(pair) {
                return Ok(());
            }
            // Each pair is one command. Never retry EINTR or a short transfer.
            match device.write(&pair) {
                Ok(2) => {
                    *last = Some(pair);
                    Ok(())
                }
                Ok(_) => Err(io::Error::other("short LM3630A command")),
                Err(e) => Err(e),
            }
        } else {
            Err(io::ErrorKind::InvalidInput.into())
        };
        if result.is_err() {
            *self = Self::Stopped; // close once, never reopen during this Try
        }
        result
    }
}

thread_local! {
    static LAMP: RefCell<Session<File>> = const { RefCell::new(Session::New) };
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
        let mut session = lamp.borrow_mut();
        if matches!(*session, Session::New) {
            *session = match OpenOptions::new().write(true).open("/dev/inkhub-light") {
                Ok(f) => Session::Ready(f, None),
                Err(_) => Session::Stopped,
            };
        }
        matches!(*session, Session::Ready(..))
    })
}

pub fn stopped() -> bool {
    LAMP.with(|lamp| matches!(*lamp.borrow(), Session::Stopped))
}

pub fn drive(total: f32, warmth: f32) -> io::Result<()> {
    LAMP.with(|lamp| lamp.borrow_mut().send(total, warmth))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake<'a>(&'a mut usize, i32);
    impl Write for Fake<'_> {
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            assert_eq!(bytes, [20, 0]);
            *self.0 += 1;
            if self.1 == 0 {
                Ok(1)
            } else {
                Err(io::Error::from_raw_os_error(self.1))
            }
        }
    }

    #[test]
    fn drag_release_and_reenable() {
        let mut bytes = Vec::new();
        let mut lamp = Session::Ready(&mut bytes, None);
        for (total, warmth) in [
            (0.2, 0.0),
            (0.201, 0.0),
            (0.2, 1.0),
            (0.5, 1.0),
            (0.5, 0.5),
            (0.5, 0.5),
            (0.0, 0.5),
            (0.5, 0.5),
        ] {
            lamp.send(total, warmth).unwrap();
        }
        assert_eq!(bytes, [20, 0, 20, 100, 50, 100, 50, 50, 0, 50, 50, 50]);
    }

    #[test]
    fn one_error_per_session() {
        for errno in [5, 108, 4, 0] {
            let mut count = 0;
            let mut lamp = Session::Ready(Fake(&mut count, errno), None);
            assert!(lamp.send(0.2, 0.0).is_err());
            assert!(matches!(lamp, Session::Stopped));
            for level in [0.2, 0.5, 0.0] {
                lamp.send(level, 1.0).unwrap();
            }
            assert_eq!(count, 1);
        }
    }
}
