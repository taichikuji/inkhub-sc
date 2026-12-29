//! What a clean `systemctl stop` does to a session that owns the panel.
//!
//! On the Kobo and the reMarkable 1 the panel belongs to the kernel and a
//! killed session leaves nothing held. On the reMarkable 2 it leaves
//! everything held: the LCDIF is still scanning whatever slot the vsync
//! thread last panned to, the sy7636a rails follow this process's
//! FBIOBLANK and nothing else, and both cores are pinned at
//! `performance` because the generator needs them there.
//!
//! The default disposition of SIGTERM runs no destructor, so
//! `swtcon::Display`'s park-and-blank and `Governor`'s restore never
//! happened on a stop; and a stop is not a failure, so
//! `OnFailure=inkhub-stock-recovery.service` never saw it either. The
//! tablet was left with the rails up and both cores at 1.2 GHz until
//! somebody ran the neutral helper or rebooted.
//!
//! So SIGTERM is caught here. The handler does one thing, which is all a
//! signal handler may do: it sets a flag. The loops read it, leave, and
//! the ordinary end of the session quiesces the software TCON (flush,
//! park on the neutral slot, blank, both threads stopped) and puts the
//! governor back. `poll` returns EINTR while this handler is installed,
//! because it is installed without SA_RESTART, so a session waiting for
//! input notices within one iteration rather than one timeout.
//!
//! IT IS NOT THE BACKSTOP. SIGKILL, the OOM killer and a panic under
//! `panic = "abort"` still run nothing at all: `inkhub.service`'s
//! ExecStopPost runs `remarkable2-fb-neutral --governor ondemand` after
//! the main process is gone, whatever took it, and that is what holds.
//! This is the path that makes the ordinary stop clean and quiet.

use std::sync::atomic::{AtomicBool, Ordering};

static STOPPING: AtomicBool = AtomicBool::new(false);

extern "C" fn note(_: libc::c_int) {
    // The whole handler: one relaxed store, which is async-signal-safe.
    STOPPING.store(true, Ordering::SeqCst);
}

/// Catch SIGTERM and SIGINT for the life of the process.
///
/// SIGINT as well as SIGTERM because the bench starts sessions by hand
/// over ssh, and Ctrl-C there is the same request with the same panel
/// held.
pub fn install() -> std::io::Result<()> {
    for signal in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: a plain sigaction with a handler that only stores to a
        // static AtomicBool. No SA_RESTART, so a blocking poll returns
        // EINTR and the loop gets to look at the flag.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = note as *const () as usize;
            libc::sigemptyset(&mut action.sa_mask);
            action.sa_flags = 0;
            if libc::sigaction(signal, &action, std::ptr::null_mut()) != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

/// True once a stop has been asked for. Never goes back to false: a
/// session that has been told to stop is stopping.
pub fn requested() -> bool { STOPPING.load(Ordering::SeqCst) }

/// Put the process-wide flag back, for a test that set it.
///
/// It is sticky by design and nothing clears it in a session; a test
/// binary is one process, so the tests that set it or that need it clear
/// take [`lock`] first and put it back after.
#[doc(hidden)]
pub fn clear_for_test() { STOPPING.store(false, Ordering::SeqCst); }

/// Serialise the tests that read or write the stop flag.
#[doc(hidden)]
pub fn lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_signal_is_noticed_rather_than_ending_the_process() {
        let _guard = lock();
        clear_for_test();
        assert!(!requested(), "nothing has asked yet");
        install().unwrap();
        // With the handler installed this does not kill the test
        // process, which is the whole point: the loops get to leave
        // tidily and the destructors get to run.
        // SAFETY: raise against this process, with a handler installed.
        assert_eq!(unsafe { libc::raise(libc::SIGTERM) }, 0);
        assert!(requested(), "and the flag is up on the next look");
        // It does not go back down: a session that has been told to stop
        // is stopping. Only this test hook puts it back, and only so the
        // other tests in this binary do not inherit it.
        assert!(requested());
        clear_for_test();
    }
}
