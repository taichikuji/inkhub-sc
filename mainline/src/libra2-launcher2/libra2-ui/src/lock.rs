//! A PIN lock (round 53, item 3): four digits, checked at boot and on every
//! wake from sleep, and never otherwise.
//!
//! What is kept is a salted double SHA-256 of the four digits, in the launcher's
//! own home.conf on the card, beside the switch. A four digit PIN has ten
//! thousand values and a hash of it is not a secret against anybody with the
//! card in a computer; the salt is there so two devices with the same PIN
//! keep different lines, and the point of the lock is the one stock makes:
//! a device left on a table is not an open book. The way in without the PIN
//! is the card itself, which is the owner's: a file named
//! [`UNLOCK_FILE`] under the launcher's directory clears the lock at the next
//! check and is deleted, and the sheet says so in its own words.
//!
//! EVERYTHING HERE IS ARITHMETIC ON STRINGS AND COUNTS, tested without a
//! panel: the hash, the attempt counter and its thirty second wait, and the
//! keys.

pub const KEY_ON: &str = "lock";
pub const KEY_SALT: &str = "lock-salt";
pub const KEY_HASH: &str = "lock-hash";

/// The file on the card that clears the lock, relative to the launcher's own
/// directory: `/mnt/onboard/libra2-linux/unlock`.
pub const UNLOCK_FILE: &str = "unlock";

/// How many digits a PIN is.
pub const DIGITS: usize = 4;

/// Wrong answers in a row before the sheet waits, and how long it waits.
pub const TRIES_BEFORE_WAIT: u32 = 5;
pub const WAIT_SECONDS: i64 = 30;

/// The sheet's own words.
pub const TRY_AGAIN: &str = "Try again";
pub const HOW_TO_CLEAR: &str =
    "Forgotten it? Put a file named unlock in the libra2-linux folder on the card from a computer.";

/// The lock as it is kept.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Lock {
    pub on: bool,
    /// Hex, sixteen characters.
    pub salt: String,
    /// Hex, sixty-four characters: `sha256(sha256(salt ":" pin))`.
    pub hash: String,
}

impl Lock {
    /// Take one `KEY=value` line if it is one of the three.
    pub fn apply_key(&mut self, key: &str, value: &str) -> bool {
        let value = value.trim();
        match key.trim() {
            KEY_ON => self.on = value == "on",
            KEY_SALT => self.salt = value.to_string(),
            KEY_HASH => self.hash = value.to_string(),
            _ => return false,
        }
        true
    }

    /// The three lines, with their own comment, for home.conf.
    pub fn render(&self) -> String {
        format!(
            "#\n\
             # lock is the PIN asked for at boot and on every wake from sleep: on\n\
             # or off. lock-salt and lock-hash are what the four digits are kept\n\
             # as; neither is the PIN. A file named unlock in this folder clears it.\n\
             {KEY_ON}={}\n\
             {KEY_SALT}={}\n\
             {KEY_HASH}={}\n",
            if self.on { "on" } else { "off" },
            self.salt,
            self.hash
        )
    }

    /// Whether a check is owed at all: the switch on and a hash to check
    /// against. A switch left on with nothing behind it is not a lock, and
    /// says so rather than locking the owner out of their own device.
    pub fn armed(&self) -> bool {
        self.on && self.hash.len() == 64 && !self.salt.is_empty()
    }

    /// Set a new PIN, with a salt the caller took from somewhere random.
    pub fn set(&mut self, pin: &str, salt: &str) -> Result<(), &'static str> {
        if !is_pin(pin) {
            return Err("a PIN is four digits");
        }
        if salt.is_empty() {
            return Err("no salt");
        }
        self.salt = salt.to_string();
        self.hash = digest(salt, pin);
        self.on = true;
        Ok(())
    }

    /// Is this the PIN?
    pub fn matches(&self, pin: &str) -> bool {
        is_pin(pin) && !self.salt.is_empty() && digest(&self.salt, pin) == self.hash
    }
}

/// Four digits and nothing else.
pub fn is_pin(pin: &str) -> bool {
    pin.len() == DIGITS && pin.bytes().all(|b| b.is_ascii_digit())
}

// hex() hashes its input before encoding it. Preserve this existing two-hash
// storage format so previously configured PINs continue to unlock.
fn digest(salt: &str, pin: &str) -> String {
    crate::sha256::hex(&crate::sha256::digest(format!("{salt}:{pin}").as_bytes()))
}

/// A salt out of whatever bytes the caller read from /dev/urandom, as hex.
pub fn salt_from(bytes: &[u8]) -> String {
    crate::sha256::hex(bytes).chars().take(16).collect()
}

/// What the sheet is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempts {
    /// Wrong answers in a row.
    pub wrong: u32,
    /// When the wait ends, seconds since the epoch, while one is running.
    pub wait_until: Option<i64>,
}

impl Default for Attempts {
    fn default() -> Self {
        Attempts { wrong: 0, wait_until: None }
    }
}

/// What one answer did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The right PIN: the lock opens.
    Opened,
    /// The wrong one, and the sheet says [`TRY_AGAIN`].
    Wrong,
    /// Too many wrong: the sheet waits, and says for how long.
    Waiting(i64),
}

impl Attempts {
    /// Seconds still to wait at `now`, or nought.
    pub fn waiting(&self, now: i64) -> i64 {
        self.wait_until.map(|t| (t - now).max(0)).unwrap_or(0)
    }

    /// Judge one answer at `now`.
    pub fn answer(&mut self, lock: &Lock, pin: &str, now: i64) -> Answer {
        let left = self.waiting(now);
        if left > 0 {
            return Answer::Waiting(left);
        }
        self.wait_until = None;
        if lock.matches(pin) {
            self.wrong = 0;
            return Answer::Opened;
        }
        self.wrong += 1;
        if self.wrong >= TRIES_BEFORE_WAIT {
            self.wrong = 0;
            self.wait_until = Some(now + WAIT_SECONDS);
            return Answer::Waiting(WAIT_SECONDS);
        }
        Answer::Wrong
    }

    /// The line under the dots: nothing, [`TRY_AGAIN`], or the wait.
    pub fn line(&self, now: i64, wrong_just_now: bool) -> String {
        let left = self.waiting(now);
        if left > 0 {
            return format!("Wait {left} seconds");
        }
        if wrong_just_now {
            return TRY_AGAIN.to_string();
        }
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_is_kept_as_a_salted_hash_and_checked_against_it() {
        let mut l = Lock::default();
        assert!(!l.armed(), "nothing set is not a lock");
        assert_eq!(l.set("12ab", "abcd"), Err("a PIN is four digits"));
        assert_eq!(l.set("123", "abcd"), Err("a PIN is four digits"));
        assert_eq!(l.set("1234", ""), Err("no salt"));
        l.set("1234", "0123456789abcdef").unwrap();
        assert!(l.armed());
        assert!(l.on);
        assert_eq!(l.hash.len(), 64);
        assert!(!l.hash.contains("1234"), "the digits are not in the file");
        assert!(l.matches("1234"));
        assert!(!l.matches("1235"));
        assert!(!l.matches("01234"));
        // The same PIN with another salt is another line.
        let mut m = Lock::default();
        m.set("1234", "fedcba9876543210").unwrap();
        assert_ne!(m.hash, l.hash);
        assert!(m.matches("1234"));
        // Switched off, the hash stays, so switching on again asks nothing new.
        l.on = false;
        assert!(!l.armed());
        assert!(l.matches("1234"));
    }

    #[test]
    fn keys_round_trip() {
        let mut l = Lock::default();
        l.set("0000", "00ff00ff00ff00ff").unwrap();
        let text = l.render();
        let mut back = Lock::default();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                assert!(back.apply_key(k, v), "{k}");
            }
        }
        assert_eq!(back, l);
        assert!(!back.apply_key("natural-light", "on"), "not ours");
        assert_eq!(salt_from(&[0xab, 0xcd]).len(), 16);
    }

    #[test]
    fn five_wrong_in_a_row_wait_thirty_seconds() {
        let mut l = Lock::default();
        l.set("2468", "0123456789abcdef").unwrap();
        let mut a = Attempts::default();
        let t = 1_000_000;
        for i in 1..TRIES_BEFORE_WAIT {
            assert_eq!(a.answer(&l, "0000", t + i as i64), Answer::Wrong, "try {i}");
            assert_eq!(a.line(t + i as i64, true), TRY_AGAIN);
        }
        // The fifth wrong answer starts the wait.
        assert_eq!(a.answer(&l, "0000", t + 10), Answer::Waiting(WAIT_SECONDS));
        assert_eq!(a.line(t + 10, true), "Wait 30 seconds");
        assert_eq!(a.line(t + 25, false), "Wait 15 seconds");
        // Even the right PIN waits it out.
        assert_eq!(a.answer(&l, "2468", t + 20), Answer::Waiting(20));
        // And after it, the right PIN opens the lock and the count is clean.
        assert_eq!(a.answer(&l, "2468", t + 41), Answer::Opened);
        assert_eq!(a.wrong, 0);
        assert_eq!(a.line(t + 41, false), "");
        // A right answer between wrong ones clears the run.
        assert_eq!(a.answer(&l, "1111", t + 50), Answer::Wrong);
        assert_eq!(a.answer(&l, "2468", t + 51), Answer::Opened);
        assert_eq!(a.wrong, 0);
    }
}
