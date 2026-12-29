//! Panel handover for readers and apps owned by the reMarkable session.
use std::{io::{self, Read}, os::{fd::{AsRawFd, FromRawFd, RawFd}, unix::{net::UnixStream, ffi::OsStrExt, process::CommandExt}}, path::Path,
    process::{Child, Command, ExitStatus}, time::{Duration, Instant}, sync::atomic::{AtomicI32, Ordering}};
use libra2_ui::{display, fb::Framebuffer, input::{Input, Event}, platform::DisplayBackend};
use libra2_launcher::MainWindow;


/// An intentional handover is distinct from an application failure.
#[derive(Debug)]
pub struct Outcome { status: ExitStatus, cancelled: bool }
impl Outcome {
    pub fn success(&self) -> bool { self.cancelled || self.status.success() }
    pub fn may_open_file(&self) -> bool { !self.cancelled && self.status.success() }
}
pub fn app_notice(result: &io::Result<Outcome>) -> &'static str {
    match result {
        Ok(outcome) if outcome.success() => "",
        Ok(outcome) if outcome.status.code()==Some(libra2_ui::apps::NOTHING_TO_OPEN) => libra2_ui::apps::NOTHING_TO_OPEN_NOTICE,
        Ok(_) => "This app stopped unexpectedly. Try opening it again.",
        Err(_) => "Could not open this app. Please try again.",
    }
}

/// My Library's own band, which is not the one every other screen draws.
pub const LIBRARY: &str = "library";

/// Where a sentence about a launch can actually be READ, given the screen the
/// launch is coming back to.
///
/// ROUND 6A, AND IT IS THE SIDE EFFECT OF DROPPING `set_screen("home")`.
/// `ui/app.slint` hands a launch band to three screens and to no others: Home
/// (`app.slint`, HomeScreen `notice:`) and My Apps (AppsScreen `notice:`) draw
/// `launch-notice`, and My Library (LibraryScreen `notice:`) draws
/// `library-notice`. Settings, the search and the Terminal draw neither. Round
/// 6 stopped sending every refusal Home, which is right - the reader is
/// looking at the screen they tapped from - but four sentences were still
/// being set on `launch-notice`, so a book that would not open said nothing at
/// all in My Library, which is where books are tapped.
///
/// So the destination decides the band, and a destination with no band at all
/// is the one case that still goes Home: that is the Kobo's round 22 argument
/// said the other way round, because a sentence on a screen that cannot draw
/// it is exactly the sentence nobody was looking at.
pub fn notice_screen(back: &str) -> &str {
    match back {
        "home" | "apps" | LIBRARY => back,
        _ => libra2_launcher::handover::HOME,
    }
}

/// Say one sentence about a launch, standing somewhere it can be read.
///
/// `back` is where the launch came from, which is `handover::origin`'s third
/// answer. An EMPTY line moves nothing: it is the band being cleared, and a
/// clear is wanted on whatever screen is showing. A real sentence stands on
/// [`notice_screen`]'s answer and is published on the property that screen
/// draws, with the other one cleared so one launch cannot leave two bands.
///
/// Answers the screen that is showing afterwards, because an app that asks for
/// a file has a second sentence to say on it.
pub fn say_notice(ui: &MainWindow, back: &str, line: &str) -> String {
    let seen = if line.is_empty() { back.to_string() } else { notice_screen(back).to_string() };
    if ui.get_screen() != seen.as_str() { ui.set_screen(seen.clone().into()); }
    if seen == LIBRARY {
        ui.set_library_notice(line.into());
        ui.set_launch_notice("".into());
    } else {
        ui.set_launch_notice(line.into());
        ui.set_library_notice("".into());
    }
    seen
}
/// End the child, keeping the display owner pumping while it goes.
///
/// THE TWO FIVES ARE THE SAME FIVE, and the margin is the pump. This
/// grace is five seconds and `inkhub.service.rm2`'s `TimeoutStopSec` is
/// also five, so a child that used most of its grace would race
/// systemd's kill of the cgroup. What keeps it nowhere near either is
/// that the grace loop answers the child's outstanding reply on its
/// first 20 ms tick, so a reader blocked on a frame saves and exits at
/// once instead of being escalated. A SIGKILL here is a PUMP failure and
/// not a grace that was too short.
fn cancel_child(child: &mut Child, display: &mut Option<&mut display::Server>)
    -> io::Result<Outcome> {
    let mut pump = || { if let Some(server) = display.as_deref_mut() { let _ = server.pump(); } };
    stop_child(child,Duration::from_secs(5),&mut pump).map(|status|Outcome {status,cancelled:true})
}

/// Take the clock because a finger has landed. Returns whether it did.
///
/// THE RAISE, MOVED FORWARD BY A FRAME. The governor goes to
/// `performance` inside `Display::update`, which is the moment a frame is
/// already rendered: the child's software half - the levels, the widen,
/// the composite and the blit, 220 to 370 ms of a page turn on this board
/// - has already run at whatever the board was at. A finger down is the
/// earliest honest signal that a frame is coming, so it is where the
/// clock is taken.
///
/// IT DRIVES NOTHING AND IT DECIDES NOTHING. The session opens the touch
/// node BESIDE the child (evdev gives every opener its own copy of every
/// event and nothing here takes an `EVIOCGRAB`), and the only thing it
/// does with a finger is this. The child still gets every event and is
/// still the only thing that decides what a tap means. No protocol
/// changes: `DISPLAY_PROTOCOL_VERSION` stays 1 and the child never hears
/// of the hold.
///
/// With no display owner - the reMarkable 1, where this same `run` is
/// reached with no server at all - there is nothing to raise and nothing
/// happens. The Kobo does not run this program.
pub fn hold_on_touch(events: &[Event], display: Option<&mut display::Server>) -> bool {
    if !events.iter().any(|e| matches!(e, Event::TouchDown { .. })) {
        return false;
    }
    match display {
        Some(server) => {
            server.hold_for_touch();
            true
        }
        None => false,
    }
}

/// The touch node, opened beside the child, or none with the reason said.
///
/// A failure here is SAID AND CARRIED ON FROM. This node drives nothing:
/// without it the clock is taken inside the drive exactly as it was
/// before this round, so refusing to open a book because a second
/// descriptor on the touchscreen could not be had would trade a
/// measurable frame for an unopenable one.
fn open_touch_beside_child() -> Option<Input> {
    match Input::open_touch_only() {
        Ok(input) => Some(input),
        Err(error) => {
            eprintln!("remarkable-session: the touch node would not open beside the child \
                       ({error}); the clock is taken inside the drive as it was before");
            None
        }
    }
}

/// The poll bound: the smaller of the two, with -1 read as infinite.
///
/// -1 means "as long as you like" on both sides, so it loses to every
/// other value rather than winning the min.
fn wait_bound(power_ms: i32, display_ms: i32) -> i32 {
    if power_ms < 0 { display_ms }
    else if display_ms < 0 { power_ms }
    else { power_ms.min(display_ms) }
}

/// The Home loop's own bound, folded with the display owner's.
///
/// `idle::wait_ms` is never -1 (its quiet cap is two seconds), so this
/// is the same rule as [`wait_bound`] said from the other side, and it
/// is here rather than in the root file because the rule is one rule.
pub fn poll_bound(idle_ms: i32, display_ms: i32) -> i32 {
    wait_bound(idle_ms, display_ms)
}

/// Name the display owner's socket to the child, and to nothing else.
///
/// THE ENVIRONMENT IS THE WHOLE DISCRIMINATOR between the owner path and
/// the client path (`libra2_ui::fb::Framebuffer::open_for`), so it is set
/// on the child's `Command` and never on the session's own environment:
/// if it ever leaked into this process the tablet would have no display
/// at all. The `is_some` gate matters because this is the SHARED
/// reMarkable session and its `run` is reached on the reMarkable 1 with
/// no server at all; naming a socket there would send that board's
/// reader down a client path with nothing behind it.
fn name_the_display(command: &mut Command, display: Option<&display::Server>) {
    if let Some(server) = display {
        command.env(display::SOCKET_VAR, server.path());
    }
}

/// Spawn the child, and on the one board that needs it tie its life to
/// ours.
///
/// GATED ON THE BACKEND THE CALLER HANDS IN, not on a profile this
/// function reads: in the test container the profile is `None`, so a
/// gate that read it would be dead in both of the tests below. The gate
/// exists because this is the shared reMarkable session and an ungated
/// prctl would change child supervision on the reMarkable 1 as well.
/// That board's orphan case is real, and it belongs to the round that
/// can measure it on that tablet.
///
/// Note for a later refactor, because it would break child cleanup
/// silently: PDEATHSIG fires on the death of the spawning THREAD, and
/// this session carries the software TCON's two real-time threads. The
/// invariant is that the main thread is the only spawner and dies only
/// at process exit.
fn spawn(command: &mut Command, backend: DisplayBackend) -> io::Result<Child> {
    if matches!(backend, DisplayBackend::Remarkable2Swtcon | DisplayBackend::RemarkableVendorQt) {
        let parent = std::process::id();
        // SAFETY: the closure runs between fork and exec in the child
        // and calls two plain syscalls and nothing else.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(io::Error::last_os_error());
                }
                // The race the prctl alone leaves open: the parent may
                // already have died, in which case the signal will never
                // come and this child would outlive it holding the
                // panel's surface.
                if libc::getppid() as u32 != parent {
                    libc::raise(libc::SIGKILL);
                }
                Ok(())
            });
        }
    }
    command.spawn()
}

static SIGNAL_FD: AtomicI32 = AtomicI32::new(-1);
extern "C" fn notify(_: libc::c_int) {
    let fd=SIGNAL_FD.load(Ordering::Relaxed);
    if fd>=0 { unsafe {
        #[cfg(target_os="linux")]
        let saved_errno=*libc::__errno_location();
        libc::write(fd,b"x".as_ptr().cast(),1);
        #[cfg(target_os="linux")]
        { *libc::__errno_location()=saved_errno; }
    } }
}
struct Signals { read: UnixStream, _write: UnixStream, old: Vec<(i32,libc::sigaction)> }
impl Signals {
    fn open() -> io::Result<Self> {
        Self::watch(&[libc::SIGUSR1,libc::SIGCHLD])
    }
    fn watch(watched: &[i32]) -> io::Result<Self> {
        let (read,write)=UnixStream::pair()?;
        read.set_nonblocking(true)?; write.set_nonblocking(true)?;
        let mut me=Self { read, _write: write, old: Vec::new() };
        SIGNAL_FD.store(me._write.as_raw_fd(),Ordering::Relaxed);
        for &sig in watched {
            unsafe {
                let mut action: libc::sigaction=std::mem::zeroed();
                let mut old: libc::sigaction=std::mem::zeroed();
                action.sa_sigaction=notify as *const () as usize;
                libc::sigemptyset(&mut action.sa_mask);
                if libc::sigaction(sig,&action,&mut old)!=0 { return Err(io::Error::last_os_error()); }
                me.old.push((sig,old));
            }
        }
        Ok(me)
    }
    fn drain(&mut self) { let mut bytes=[0;64]; while self.read.read(&mut bytes).is_ok_and(|n|n>0) {} }
    /// THE EXTRA SET IS A Vec AND IS REBUILT EVERY PASS. It was a fixed
    /// `[RawFd; 3]`, and the display owner's set changes as clients
    /// connect and close, so it cannot be built once. The timeout is the
    /// smaller of the power request's and the display owner's, which is
    /// what makes the sliced wait, the screenshot bound and the
    /// governor's hold-over actually fire.
    fn wait(&self, watch: &std::fs::File, keys: Option<&Input>, touch: Option<&Input>,
        power: &super::power_requests::Requests, display: Option<&display::Server>) {
        use inkhub_platform_linux::wakelock::Mark;
        // The signal pipe and the file watch hold nothing; a power request
        // (a sleep to carry out) keeps the device awake to do it.
        let mut extra: Vec<(RawFd,Mark)> = vec![(self.read.as_raw_fd(),Mark::Idle),(watch.as_raw_fd(),Mark::Idle),(power.fd(),Mark::Work)];
        // AND THE TOUCH NODE, so the raise happens when the finger lands
        // rather than whenever the next unrelated thing wakes this loop. It
        // is marked as an input device: on the Paper Pure, which runs kernel
        // autosleep, that is what keeps the tablet awake from the finger
        // landing until this loop has it (inkhub_platform_linux::wakelock).
        if let Some(touch)=touch { extra.extend(touch.poll_fds_marked()); }
        let display_ms = match display {
            Some(server) => { extra.extend(server.fds().into_iter().map(|fd|(fd,Mark::Work))); server.wait_ms() }
            None => -1,
        };
        let timeout = wait_bound(power.wait_ms(),display_ms);
        if let Some(keys)=keys { keys.wait_marked(&extra,timeout); }
        else { inkhub_platform_linux::wakelock::wait(&extra,timeout); }
    }
}
impl Drop for Signals {
    fn drop(&mut self) {
        for (sig,old) in &self.old { unsafe { libc::sigaction(*sig,old,std::ptr::null_mut()); } }
        SIGNAL_FD.store(-1,Ordering::Relaxed);
    }
}
fn watch_directory(path: &Path) -> io::Result<std::fs::File> {
    let name=std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let fd=unsafe { libc::inotify_init1(libc::IN_NONBLOCK|libc::IN_CLOEXEC) };
    if fd<0 { return Err(io::Error::last_os_error()); }
    let file=unsafe { std::fs::File::from_raw_fd(fd) };
    if unsafe { libc::inotify_add_watch(fd,name.as_ptr(),libc::IN_CLOSE_WRITE|libc::IN_MOVED_TO) }<0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}
/// The reader, told where the book was opened from.
///
/// THE TWO VARIABLES THE KOBO PASSES, and the reader is not an exception to
/// them there: it is an installed app like any other on that board, so it is
/// handed `LIBRA2_OPEN_FROM` and `LIBRA2_APP_BACK_LABEL` with everything
/// else, and its top bar reads "Back to My Books" or "Back to Home" off the
/// first of them. This session handed it neither, so a book opened from My
/// Library offered a way back to somewhere it had not come from.
pub fn reader(root: &Path, book: &Path, from: &str, panel: &Framebuffer, power:&mut super::power_requests::Requests, unlock:&mut dyn FnMut(&mut super::power_requests::Requests)->io::Result<()>, display: Option<&mut display::Server>, backend: DisplayBackend) -> io::Result<Outcome> {
    if !super::booktree::native(book) {
        if !super::booktree::supported(book) {return Err(io::Error::other("This format has no installed reader"));}
        let binary=koreader_binary(root).ok_or_else(||io::Error::other("Install KOReader to open this format"))?;
        let mut command=app_command(root,binary,from)?;
        command.env("LIBRA2_OPEN",book);
        return run(root,command,None,panel,power,unlock,display,backend);
    }
    libra2_ui::relocation::recover(&root.join("data"))?;
    let mut command=Command::new(root.join("bin/libra2-reader"));
    command.env("INKHUB_REMARKABLE_SESSION","1").env("LIBRA2_OPEN",book);
    name_the_origin(&mut command,from);
    run(root,command,Some(book),panel,power,unlock,display,backend)
}
pub fn app(root: &Path, binary: &str, from: &str, panel: &Framebuffer, power:&mut super::power_requests::Requests, unlock:&mut dyn FnMut(&mut super::power_requests::Requests)->io::Result<()>, display: Option<&mut display::Server>, backend: DisplayBackend) -> io::Result<Outcome> {
    let command=app_command(root,binary,from)?;
    run(root,command,None,panel,power,unlock,display,backend)
}

/// Tell a child where it was opened from, in the Kobo's own two variables.
///
/// ONE RULE FOR BOTH BOARDS, and it lives in `libra2_launcher::handover`
/// rather than here: the words a child draws on its way out cannot be one
/// thing on the Kobo and another on a tablet running the same binaries.
/// `LIBRA2_APP_BACK_LABEL` was the literal "Home" in this file, on every
/// launch from every screen, which is why an app opened from My Apps offered
/// to go Home and then went there.
fn name_the_origin(command: &mut Command, from: &str) {
    let (open_from, back_label, _screen) = libra2_launcher::handover::origin(from);
    command.env("LIBRA2_OPEN_FROM", open_from)
        .env("LIBRA2_APP_BACK_LABEL", back_label);
}

/// Everything an app is told before it is started.
///
/// Separated from [`app`] so the environment can be checked off the
/// device: `run` opens an inotify watch and, for an app, `/dev/input`,
/// and neither of those is in the test container.
fn app_command(root: &Path, binary: &str, from: &str) -> io::Result<Command> {
    if root.join("packages/pending.json").exists() {return Err(io::Error::other("An interrupted installation needs recovery before opening apps"));}
    let ask=root.join("run/app-ask");
    match std::fs::remove_file(&ask) {Ok(())=>(),Err(e) if e.kind()==io::ErrorKind::NotFound=>(),Err(e)=>return Err(e)}
    let installed=binary.strip_prefix("app:");
    if installed.is_some_and(|id|id.is_empty()||id.len()>32||!id.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-')) {return Err(io::Error::other("Invalid app identity"));}
    let identity=if binary=="libra2-koreader" {"koreader"} else {installed.unwrap_or(binary)};
    let data=libra2_ui::platform::session::AppStorage::supervised_directory(&root.join("data/apps"), identity)?;
    std::fs::create_dir_all(&data)?;
    let mut command=Command::new(installed.map(|id|root.join("apps").join(id).join("bin/app")).unwrap_or_else(||root.join("bin").join(binary)));
    command.env("LIBRA2_DATA_DIR",data)
        .env("INKHUB_REMARKABLE_ROOT",root)
        .env("LIBRA2_APP_DIR",installed.map(|id|root.join("apps").join(id).join("assets")).unwrap_or_else(||root.join("app-assets").join(binary)))
        .env(libra2_ui::apps::ASK_VAR,ask);
    name_the_origin(&mut command,from);
    if binary=="libra2-files" {
        command.env("LIBRA2_FILES_ROOT",root.join("books"))
            .env("LIBRA2_FILES_APPS",root.join("app-manifests"))
            .env("LIBRA2_FILES_READER_DATA",root.join("data"));
    }
    if binary=="libra2-stats" {
        command.env("LIBRA2_STATS_READER_DATA",root.join("data"))
            .env("LIBRA2_STATS_READER_CACHE",root.join("cache"));
    }
    Ok(command)
}
pub fn take_file_request(root: &Path) -> io::Result<Option<std::path::PathBuf>> {
    let Some(path)=libra2_ui::apps::take_ask(&root.join("run/app-ask")) else {return Ok(None)};
    let books=root.join("books").canonicalize()?;
    let canonical=path.canonicalize()?;
    if !canonical.starts_with(&books) || !canonical.is_file() ||
        !super::booktree::supported(&canonical) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"Files can open supported books inside Books"));
    }
    Ok(Some(canonical))
}
fn koreader_binary(root:&Path)->Option<&'static str> {
    if root.join("apps/koreader/bin/app").is_file() && root.join("apps/koreader/assets/koreader/reader.lua").is_file() {
        Some("app:koreader")
    } else if root.join("bin/libra2-koreader").is_file() && root.join("app-assets/libra2-koreader/koreader/reader.lua").is_file() {
        Some("libra2-koreader")
    } else {None}
}
// Give apps time to save, but do not leave Home waiting forever for SIGTERM.
//
// THE GRACE LOOP PUMPS. A child blocked on a display reply when SIGTERM
// arrives cannot save and exit until it gets its answer, and nothing
// else in the session is running at this point, so without the pump it
// would sit there until the grace ran out and be escalated to SIGKILL.
// With it, the reply goes out on the first 20 ms tick.
fn stop_child(child: &mut Child, grace: Duration, pump: &mut dyn FnMut()) -> io::Result<ExitStatus> {
    if let Some(status)=child.try_wait()? { return Ok(status); }
    if unsafe { libc::kill(child.id() as i32,libc::SIGTERM) }!=0 {
        let error=io::Error::last_os_error();
        if error.raw_os_error()!=Some(libc::ESRCH) { return Err(error); }
    }
    let deadline=Instant::now()+grace;
    loop {
        pump();
        if let Some(status)=child.try_wait()? { return Ok(status); }
        if Instant::now()>=deadline { break; }
        std::thread::sleep(Duration::from_millis(20));
    }
    eprintln!("app did not exit after SIGTERM; stopping it before returning Home");
    child.kill()?;
    child.wait()
}
fn run(root: &Path, mut command: Command, book: Option<&Path>, panel: &Framebuffer, power:&mut super::power_requests::Requests, unlock:&mut dyn FnMut(&mut super::power_requests::Requests)->io::Result<()>, display: Option<&mut display::Server>, backend: DisplayBackend) -> io::Result<Outcome> {
    let mut display=display;
    let mut signals=Signals::open()?;
    let mut watch=watch_directory(&root.join("run"))?;
    let mut keys=if book.is_none() { Some(Input::open_system_keys()?) } else { None };
    // THE CLOCK WHEN THE FINGER LANDS, on the board that owns its own
    // timing. Opened for a reader and for an app alike, because both of
    // them render their frame before they ask for one; not opened at all
    // where there is no display owner, which is the reMarkable 1, whose
    // clock this round does not touch.
    let mut finger=if display.is_some() { open_touch_beside_child() } else { None };
    let release=root.join("run/child-panel");
    let request=root.join("run/child-open");
    let ready=root.join("run/child-ready");
    for path in [&release,&request,&ready] {
        match std::fs::remove_file(path) { Ok(())=>(),Err(e) if e.kind()==io::ErrorKind::NotFound=>(),Err(e)=>return Err(e) }
    }
    command.env("LIBRA2_PANEL_FILE",&release).env("LIBRA2_OPEN_FILE",&request)
        .env("LIBRA2_APP_READY_FILE",&ready);
    name_the_display(&mut command,display.as_deref());
    let mut child=spawn(&mut command,backend)?;
    let child_pid=child.id();
    let result=(|| { let mut sleep_requested=false; let mut external_sleep_sent=false; loop {
        // A SESSION THAT OWNS THE PANEL HAS TO HEAR A STOP, and this
        // loop heard nothing: a `systemctl stop` with a book or an app
        // in front was noticed by nothing until TimeoutStopSec turned
        // into SIGKILL.
        if super::stop::requested() { return cancel_child(&mut child,&mut display); }
        // AND THE FATAL PATH MUST NEVER DEPEND ON A CHILD. The sink call
        // is the session's, so the panel fault is set in THIS process
        // while this loop is blocked in signals.wait. Without this check
        // the exit 70 would wait on the child noticing its Fault reply
        // and leaving of its own accord, and an app blocked anywhere
        // other than its checkpoint would hold the tablet on a blanked
        // panel for as long as it liked.
        if libra2_ui::fb::panel_fault_seen() {
            eprintln!("remarkable-session: the panel failed while a child was in front; ending \
                       it rather than waiting for the child to notice");
            return cancel_child(&mut child,&mut display);
        }
        // Non-blocking, at the top of every pass. An Err is the panel
        // fault path and nothing else: a client's misbehaviour is a
        // refusal on the wire and not this loop's business.
        let pumped=match display.as_deref_mut() { Some(server)=>server.pump().map(|_|()), None=>Ok(()) };
        if let Err(error)=pumped {
            eprintln!("remarkable-session: the display owner faulted: {error}");
            return cancel_child(&mut child,&mut display);
        }
        match power.poll() {
            Some(super::power_requests::Action::Sleep) if !external_sleep_sent=>{sleep_requested=true;external_sleep_sent=true;},
            Some(super::power_requests::Action::Off)=>return cancel_child(&mut child,&mut display),
            None if external_sleep_sent=>return cancel_child(&mut child,&mut display),
            _=>(),
        }
        signals.drain();
        let mut events=[0u8;4096];
        while watch.read(&mut events).is_ok_and(|n|n>0) {}
        if let Some(status)=child.try_wait()? { return Ok(Outcome {status,cancelled:false}); }
        if let Some(keys)=&mut keys {
            for event in keys.poll() {
                match event {
                    Event::Home => {
                        return cancel_child(&mut child,&mut display);
                    },
                    Event::Power => sleep_requested=true,
                    _=>(),
                }
            }
        }
        // The finger, drained and thrown away except for the one thing
        // this loop does with it. See `hold_on_touch`.
        if let Some(finger)=&mut finger {
            let events=finger.poll();
            hold_on_touch(&events,display.as_deref_mut());
        }
        // An early power press waits for the app to install its handlers.
        if sleep_requested && ready.is_file() {
            unsafe { libc::kill(child.id() as i32,libc::SIGUSR1); }
            sleep_requested=false;
        }
        if let Ok(reason)=std::fs::read_to_string(&release) {
            std::fs::remove_file(&release)?;
            if reason.trim()=="sleep" {
                let slept=super::sleep::suspend(panel,root,power.wake_seconds(),power.scheduled());
                // A WAKE RE-STAMPS THE ADAPTER'S HOLD, and the server
                // hears of a hold from a granted Update and from here
                // and nowhere else. This loop is deliverable 5's whole
                // case: `power.wait_ms()` is -1 with a reader on a page,
                // so if the bound is not armed the relax has nothing to
                // wake it.
                if let Some(server)=display.as_deref_mut() { server.note_governor_hold(); }
                power.finish(slept.is_ok());external_sleep_sent=false;
                if slept.as_ref().is_ok_and(|hold|*hold) {
                    let mut wake_input=Input::open_watching(libra2_ui::input::Watch::WithPower)?;
                    if power.wait_for_off(&mut wake_input) {return cancel_child(&mut child,&mut display);}
                }
                if let Err(error)=&slept { eprintln!("child suspend failed: {error}"); }
                drop(keys.take());
                // The touch node goes with the keys and comes back with
                // them: a descriptor held across a suspend is a
                // descriptor on a node the resume may have re-probed.
                drop(finger.take());
                unlock(power)?;
                if display.is_some() { finger=open_touch_beside_child(); }
                if book.is_none() {keys=Some(Input::open_system_keys()?);}
                if let Some(book)=book {
                    let text=format!("open={}\nopen-from=home\nwake={}\n",book.display(),if slept.is_ok() { "deep" } else { "" });
                    let temp=request.with_extension("new");
                    if let Err(error)=std::fs::write(&temp,text).and_then(|_|std::fs::rename(&temp,&request)) {
                        eprintln!("could not publish wake context: {error}");
                    }
                }
                if keys.is_some() { keys=Some(Input::open_system_keys()?); }
                unsafe { libc::kill(child.id() as i32,libc::SIGUSR2); }
            } else {
                return cancel_child(&mut child,&mut display);
            }
        }
        signals.wait(&watch,keys.as_ref(),finger.as_ref(),power,display.as_deref());
    } })();
    // A hold the app left names a pid that is gone once it has been reaped.
    if result.is_ok() {
        let hook=libra2_ui::platform::session::LifecyclePaths::from_env().inhibit_file(&root.join("run"));
        if let Ok(true)=libra2_ui::platform::session::Inhibitor::release_if_held_by(&hook,child_pid) {
            eprintln!("removed the sleep hold pid {child_pid} left at {}",hook.display());
        }
    }
    if result.is_err() {
        // Never return panel ownership with a child still able to draw.
        let _=child.kill(); let _=child.wait();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;
    use std::cell::Cell;
    use libra2_ui::display::{PanelSink, Server, Surface, TestPanel};

    #[test]
    fn koreader_package_and_builtin_keep_one_settings_directory() {
        let root=temp("koreader-storage");
        for binary in ["libra2-koreader","app:koreader"] {
            let command=app_command(&root,binary,"library").unwrap();
            let value=command.get_envs().find(|(k,_)|*k=="LIBRA2_DATA_DIR").unwrap().1.unwrap();
            assert_eq!(value,root.join("data/apps/koreader").as_os_str());
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn koreader_requires_assets_and_an_installed_package_wins() {
        let root=temp("koreader-route");
        assert_eq!(koreader_binary(&root),None);
        for path in ["bin/libra2-koreader","app-assets/libra2-koreader/koreader/reader.lua"] {
            let file=root.join(path);std::fs::create_dir_all(file.parent().unwrap()).unwrap();std::fs::write(file,b"test").unwrap();
        }
        assert_eq!(koreader_binary(&root),Some("libra2-koreader"));
        for path in ["apps/koreader/bin/app","apps/koreader/assets/koreader/reader.lua"] {
            let file=root.join(path);std::fs::create_dir_all(file.parent().unwrap()).unwrap();std::fs::write(file,b"test").unwrap();
        }
        assert_eq!(koreader_binary(&root),Some("app:koreader"));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A small panel, so the tests move kilobytes rather than megabytes.
    const W: usize = 16;
    const H: usize = 8;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("inkhub-rm-session-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("run")).unwrap();
        std::fs::create_dir_all(dir.join("data")).unwrap();
        dir
    }

    struct Owner {
        server: Server,
        panel: Rc<TestPanel>,
        _surface: Surface,
    }

    fn owner(dir: &Path) -> Owner {
        let surface = Surface::create(W, H).expect("create the surface");
        // SAFETY: the surface is kept in the Owner, which outlives the panel.
        let panel = Rc::new(unsafe { TestPanel::over(surface.ptr(), surface.len()) });
        let sink: Rc<dyn PanelSink> = panel.clone();
        let server = Server::bind(&dir.join("run/display.sock"), sink, &surface, W, H)
            .expect("bind");
        Owner { server, panel, _surface: surface }
    }

    /// The panel the session hands to `run`: a heap stand-in, because
    /// `Framebuffer::open` asks a node for its geometry with two fbdev
    /// ioctls and there is no node on this bench.
    fn stand_in(mem: &mut [u8]) -> Framebuffer {
        // SAFETY: every caller keeps `mem` in a local that outlives it.
        unsafe { Framebuffer::over_slice(W, H, 16, libra2_ui::fb::Rotation::None, mem) }
    }

    /// One environment variable, one process: the tests that read or set
    /// it take this first.
    fn env_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The fake child, which is this test binary run again with a role.
    ///
    /// `stop_escalates_child_ignoring_term` spawns `sh`, and `sh` cannot
    /// speak the display protocol, so this pattern is written here
    /// rather than reused: the child has to attach, claim, send an
    /// Update and block on the reply.
    const ROLE: &str = "INKHUB_FAKE_CHILD";

    fn fake_child(role: &str, socket: Option<&Path>) -> Command {
        let mut command = Command::new(std::env::current_exe().expect("this test binary"));
        command.args(["--exact", "session::tests::the_fake_child", "--nocapture",
            "--test-threads=1"]);
        command.env(ROLE, role);
        if let Some(socket) = socket { command.env(display::SOCKET_VAR, socket); }
        command
    }

    /// Where the orphan test's grandchild writes its pid.
    const MARKER: &str = "INKHUB_FAKE_MARKER";

    /// Not a test of anything: the body the fake child runs when this
    /// binary is re-executed with a role. With no role set it returns at
    /// once, which is what it does in an ordinary test run.
    #[test]
    fn the_fake_child() {
        let Ok(role) = std::env::var(ROLE) else { return };
        // The two orphan roles need no socket: they exist to spawn a
        // grandchild through `spawn` and then die, so that PDEATHSIG has
        // a spawning thread to fire on.
        if let Some(backend) = match role.as_str() {
            "orphan" => Some(libra2_ui::platform::REMARKABLE2.display.backend),
            "orphan-rm1" => Some(libra2_ui::platform::REMARKABLE1.display.backend),
            _ => None,
        } {
            let marker = std::env::var(MARKER).expect("the orphan test names a marker file");
            let mut inner = Command::new("sh");
            inner.args(["-c", "exec sleep 30"]);
            let child = spawn(&mut inner, backend).expect("the grandchild started");
            // Record the known pid before the parent dies. Asking the child
            // to write it races the very PDEATHSIG this test is proving.
            std::fs::write(&marker,child.id().to_string()).unwrap();
            // Deliberately not reaped and deliberately not killed: this
            // process is about to die and leave it an orphan.
            std::mem::forget(child);
            std::process::exit(0);
        }
        let socket = std::env::var_os(display::SOCKET_VAR)
            .expect("the session names the socket to its child");
        let socket = std::path::PathBuf::from(socket);
        let (client, _surface) = libra2_ui::display::Client::connect(&socket, W, H)
            .expect("the fake child attached");
        let rect = libra2_ui::mxcfb::MxcfbRect { left: 1, top: 2, width: 3, height: 4 };
        match role.as_str() {
            "paint" => {
                let verdict = client.update(rect, libra2_ui::mxcfb::WAVEFORM_MODE_GC16,
                    libra2_ui::mxcfb::UPDATE_MODE_FULL, true).expect("the owner answered");
                assert!(matches!(verdict, libra2_ui::display::Verdict::Marker(_)), "{verdict:?}");
                std::process::exit(0);
            }
            "hold" => {
                let _ = client.update(rect, libra2_ui::mxcfb::WAVEFORM_MODE_GC16,
                    libra2_ui::mxcfb::UPDATE_MODE_FULL, true);
                std::thread::sleep(Duration::from_secs(120));
                std::process::exit(0);
            }
            "blocked" => {
                // A SIGTERM handler that only sets a flag, and a read
                // that is retried on EINTR: exactly the reader's shape,
                // which saves its place before it leaves. Without a
                // pump in the grace loop this child blocks to
                // SO_RCVTIMEO and is escalated to SIGKILL.
                static ASKED: std::sync::atomic::AtomicBool =
                    std::sync::atomic::AtomicBool::new(false);
                extern "C" fn note(_: libc::c_int) {
                    ASKED.store(true, Ordering::SeqCst);
                }
                // SAFETY: a plain sigaction whose handler is one store.
                unsafe {
                    let mut action: libc::sigaction = std::mem::zeroed();
                    action.sa_sigaction = note as *const () as usize;
                    libc::sigemptyset(&mut action.sa_mask);
                    action.sa_flags = 0;
                    assert_eq!(libc::sigaction(libc::SIGTERM, &action, std::ptr::null_mut()), 0);
                }
                // Attached, and waiting to be told to draw. The
                // handshake is split so the parent can stop pumping
                // before the Update goes out: with the parent still
                // pumping the reply would arrive before the SIGTERM and
                // this child would prove nothing.
                std::fs::write(socket.with_extension("ready"), b"ready").unwrap();
                let go = socket.with_extension("go");
                for _ in 0..3000 {
                    if go.is_file() { break }
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(go.is_file(), "the parent said to draw");
                let verdict = client.update(rect, libra2_ui::mxcfb::WAVEFORM_MODE_GC16,
                    libra2_ui::mxcfb::UPDATE_MODE_FULL, true);
                assert!(verdict.is_ok(), "the reply came back: {verdict:?}");
                std::process::exit(if ASKED.load(Ordering::SeqCst) { 0 } else { 3 });
            }
            other => panic!("no fake child role {other}"),
        }
    }
    #[test]
    fn app_failures_are_visible_but_intentional_exits_are_quiet() {
        use std::os::unix::process::ExitStatusExt;
        let outcome=|code,cancelled|Ok(Outcome {status:ExitStatus::from_raw(code),cancelled});
        assert_eq!(app_notice(&outcome(0,false)),"");
        assert!(outcome(0,false).unwrap().may_open_file());
        for raw in [0,libc::SIGTERM,libc::SIGKILL] {
            let result=outcome(raw,true);
            assert_eq!(app_notice(&result),"");
            assert!(!result.unwrap().may_open_file());
        }
        assert_eq!(app_notice(&outcome(2<<8,false)),libra2_ui::apps::NOTHING_TO_OPEN_NOTICE);
        for raw in [7<<8,libc::SIGSEGV,libc::SIGKILL] {
            let result=outcome(raw,false);
            assert!(!app_notice(&result).is_empty());
            assert!(!result.unwrap().may_open_file());
        }
        assert!(!app_notice(&Err(io::Error::from(io::ErrorKind::NotFound))).is_empty());
    }

    #[test]
    fn files_request_is_consumed_and_cannot_escape_books() {
        let root=std::env::temp_dir().join(format!("rm-file-request-{}",std::process::id()));
        std::fs::create_dir_all(root.join("books/sub")).unwrap();
        std::fs::create_dir(root.join("run")).unwrap();
        std::fs::write(root.join("books/sub/book.epub"),b"book").unwrap();
        std::fs::write(root.join("outside.epub"),b"outside").unwrap();
        let ask=root.join("run/app-ask");
        std::fs::write(&ask,format!("open={}\n",root.join("books/sub/book.epub").display())).unwrap();
        assert_eq!(take_file_request(&root).unwrap(),Some(root.join("books/sub/book.epub").canonicalize().unwrap()));
        assert!(!ask.exists());assert!(take_file_request(&root).unwrap().is_none());
        std::os::unix::fs::symlink(root.join("outside.epub"),root.join("books/link.epub")).unwrap();
        for path in ["outside.epub","books/link.epub","books/missing.epub"] {
            std::fs::write(&ask,format!("open={}\n",root.join(path).display())).unwrap();
            assert!(take_file_request(&root).is_err());assert!(!ask.exists());
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn stop_reaps_cooperative_child() {
        let mut child=Command::new("sh").args(["-c","exec sleep 30"]).spawn().unwrap();
        stop_child(&mut child,Duration::from_secs(1),&mut ||{}).unwrap();
        assert!(child.try_wait().unwrap().is_some());
    }
    #[test]
    fn stop_escalates_child_ignoring_term() {
        use std::io::BufRead;
        let mut child=Command::new("sh").args(["-c","trap '' TERM; echo ready; while :; do :; done"])
            .stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut line=String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line.trim(),"ready");
        let start=Instant::now();
        let status=stop_child(&mut child,Duration::from_millis(60),&mut ||{}).unwrap();
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(),Some(libc::SIGKILL));
        assert!(start.elapsed()<Duration::from_secs(2));
        assert!(child.try_wait().unwrap().is_some());
    }
    #[test]
    fn the_display_variables_are_set_on_the_child_and_never_on_us() {
        let _env = env_lock();
        let dir = temp("env");
        let owner = owner(&dir);
        let mut command = Command::new("true");
        name_the_display(&mut command, Some(&owner.server));
        let named: Vec<_> = command.get_envs()
            .filter(|(key, _)| *key == std::ffi::OsStr::new(display::SOCKET_VAR)).collect();
        assert_eq!(named.len(), 1, "the socket is named to the child");
        assert_eq!(named[0].1, Some(owner.server.path().as_os_str()));
        assert!(std::env::var_os(display::SOCKET_VAR).is_none(),
            "and never on us: if it leaked into the session's own environment the tablet would \
             have no display at all");

        // THE None ARM, and it is not decoration: this is the SHARED
        // reMarkable session and its run is reached on the reMarkable 1
        // with no server, where naming a socket would send that board's
        // reader down a client path with nothing behind it.
        let mut command = Command::new("true");
        name_the_display(&mut command, None);
        assert_eq!(command.get_envs()
            .filter(|(key, _)| *key == std::ffi::OsStr::new(display::SOCKET_VAR)).count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_app_command_names_the_way_out_and_it_is_the_screen_it_came_from() {
        // THE WAY OUT OF A CHILD ON THIS BOARD is the child's own onscreen
        // Back control, whose label the session sets. All thirteen apps read
        // it, and this board has no Home key to send the event the supervisor
        // half used to rely on, so it is the one thing that answer depends on
        // and it is checked rather than assumed.
        //
        // IT WAS THE LITERAL "Home" ON EVERY LAUNCH FROM EVERY SCREEN until
        // round 6, which is the bench's "exiting an app opened from My Apps
        // goes to Home always instead of My Apps where it was opened from".
        // The table is the Kobo's, through the one function both boards read.
        let dir = temp("back-label");
        std::fs::create_dir_all(dir.join("data/apps")).unwrap();
        for (from, open_from, label) in [
            ("home", "home", "Home"),
            ("library", "library", "My Library"),
            ("apps", "home", "My Apps"),
            ("settings", "home", "Settings"),
            ("search", "home", "My Apps"),
        ] {
            let command = app_command(&dir, "libra2-files", from).expect("the app command");
            let named = |key: &str| -> Vec<_> {
                command.get_envs()
                    .filter(|(k, _)| *k == std::ffi::OsStr::new(key))
                    .map(|(_, v)| v)
                    .collect()
            };
            assert_eq!(named("LIBRA2_APP_BACK_LABEL"),
                vec![Some(std::ffi::OsStr::new(label))], "from {from}");
            assert_eq!(named("LIBRA2_OPEN_FROM"),
                vec![Some(std::ffi::OsStr::new(open_from))], "from {from}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_launch_sentence_stands_on_a_screen_that_draws_one() {
        // THE TABLE IS `ui/app.slint`'S, and the test under this one holds it
        // to the file. Home and My Apps keep their own place because they draw
        // the band; My Library keeps its own place and gets the OTHER band;
        // everything else has no band at all, so a sentence said there goes
        // Home, where there is one.
        for (back, seen) in [
            ("home", "home"),
            ("apps", "apps"),
            ("library", "library"),
            ("settings", "home"),
            ("search", "home"),
            ("terminal", "home"),
            ("", "home"),
        ] {
            assert_eq!(notice_screen(back), seen, "from {back:?}");
        }
        // And `handover::back_to`'s three non-destinations are already Home
        // before this is asked, so the two rules cannot disagree.
        for from in ["", "handover", "power"] {
            let (_, _, back) = libra2_launcher::handover::origin(from);
            assert_eq!(notice_screen(&back), "home", "from {from:?}");
        }
    }

    #[test]
    fn the_two_notice_bands_are_the_ones_the_ui_really_draws() {
        // The whole of why `notice_screen` has the table it has. A screen
        // added to this UI with a `notice:` of its own, or one of these three
        // losing it, moves which sentences a reader can see, and nothing else
        // in this tree would say so.
        let app = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/app.slint"),
        )
        .expect("ui/app.slint");
        let mut launch = Vec::new();
        let mut library = Vec::new();
        let mut screen = String::new();
        for line in app.lines() {
            if let Some(rest) = line.split_once("if root.screen == \"") {
                screen = rest.1.split('"').next().unwrap_or_default().to_string();
            }
            let trimmed = line.trim();
            if trimmed == "notice: root.launch-notice;" { launch.push(screen.clone()); }
            if trimmed == "notice: root.library-notice;" { library.push(screen.clone()); }
        }
        assert_eq!(launch, ["home", "apps"], "who draws launch-notice");
        assert_eq!(library, ["library"], "who draws library-notice");
        for s in launch.iter().chain(library.iter()) {
            assert_eq!(notice_screen(s), s, "{s} draws a band and must keep its place");
        }
    }

    #[test]
    fn the_session_hands_a_child_exactly_what_the_kobo_hands_one() {
        // Not a second table: the same one, read out of
        // `libra2_launcher::handover` by the call this session makes. What is
        // being held here is that this file calls it at all, on both of the
        // two variables, rather than writing its own words.
        for from in ["home", "library", "apps", "settings", "search", "", "handover"] {
            let mut command = Command::new("true");
            name_the_origin(&mut command, from);
            let (open_from, label, _screen) = libra2_launcher::handover::origin(from);
            let got: Vec<_> = command.get_envs().collect();
            assert!(got.contains(&(std::ffi::OsStr::new("LIBRA2_OPEN_FROM"),
                Some(std::ffi::OsStr::new(open_from)))), "from {from:?}: {got:?}");
            assert!(got.contains(&(std::ffi::OsStr::new("LIBRA2_APP_BACK_LABEL"),
                Some(std::ffi::OsStr::new(label)))), "from {from:?}: {got:?}");
        }
    }

    #[test]
    fn the_wait_bound_is_the_smaller_of_the_two() {
        // A test of Signals::wait's timeout, which is why it is here and
        // not in the root file.
        let dir = temp("bound");
        let mut owner = owner(&dir);
        let clock = Rc::new(Cell::new(Instant::now()));
        owner.server.inject_clock(clock.clone());

        assert_eq!(owner.server.wait_ms(), -1, "nothing pending");
        assert_eq!(wait_bound(-1, owner.server.wait_ms()), -1, "both -1 gives -1");
        assert_eq!(wait_bound(500, owner.server.wait_ms()), 500,
            "the power request's bound with the server at -1");

        // A client Wait outstanding puts the server at 20.
        let stream = std::os::unix::net::UnixStream::connect(owner.server.path()).unwrap();
        owner.panel.push_wait(Ok(false));
        use std::io::Write;
        (&stream).write_all(&libra2_ui::display::Request::wait(1).encode()).unwrap();
        owner.server.pump().unwrap();
        assert_eq!(owner.server.wait_ms(), 20);
        assert_eq!(wait_bound(-1, owner.server.wait_ms()), 20,
            "power at -1 with the server pending 20 gives 20");
        assert_eq!(wait_bound(5, owner.server.wait_ms()), 5, "and the smaller of the two wins");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_wait_bound_falls_as_the_hold_over_runs_down() {
        // Here rather than in libra2-ui because this is the check that
        // display::TestPanel really is reachable from another crate and
        // not shut inside a #[cfg(test)] module.
        let dir = temp("hold-bound");
        let mut owner = owner(&dir);
        let clock = Rc::new(Cell::new(Instant::now()));
        owner.server.inject_clock(clock.clone());
        owner.server.note_governor_hold();
        let first = owner.server.wait_ms();
        assert_eq!(first, libra2_ui::display::GOVERNOR_HOLD_OVER.as_millis() as i32);
        clock.set(clock.get() + Duration::from_millis(500));
        let second = owner.server.wait_ms();
        assert!(second > 0 && second < first, "{first} then {second}");
        clock.set(clock.get() + libra2_ui::display::GOVERNOR_HOLD_OVER);
        owner.server.pump().unwrap();
        assert_eq!(owner.server.wait_ms(), -1, "and -1 once the relax has fired");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pump_past_the_hold_over_relaxes() {
        let dir = temp("hold-relax");
        let mut owner = owner(&dir);
        let clock = Rc::new(Cell::new(Instant::now()));
        owner.server.inject_clock(clock.clone());
        owner.server.note_governor_hold();
        owner.server.pump().unwrap();
        assert!(owner.panel.relaxes().is_empty(), "a pump before the bound does not relax");
        clock.set(clock.get() + libra2_ui::display::GOVERNOR_HOLD_OVER + Duration::from_millis(1));
        let progress = owner.server.pump().unwrap();
        assert_eq!(owner.panel.relaxes().len(), 1, "and one past it does");
        assert!(progress.relaxed, "and the sink said it put the clock back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The finger, not the frame. A tap is the earliest honest signal
    /// that a frame is coming, and the raise inside the drive is 220 to
    /// 370 ms of the child's own software too late.
    #[test]
    fn a_finger_down_raises_the_clock_and_a_second_inside_the_hold_over_does_not() {
        let dir = temp("touch-hold");
        let mut owner = owner(&dir);
        let clock = Rc::new(Cell::new(Instant::now()));
        owner.server.inject_clock(clock.clone());
        let down = [Event::TouchDown { x: 700, y: 900 }];

        assert!(hold_on_touch(&down, Some(&mut owner.server)));
        assert_eq!(owner.panel.governor(), (1, 0), "one raise");
        assert_eq!(owner.panel.holds(), 1);

        // A second finger a tenth of a second later: the sink is asked
        // again, because the session does not track the clock, and the
        // board takes one raise, because `Governor::hold` is idempotent.
        clock.set(clock.get() + Duration::from_millis(100));
        assert!(hold_on_touch(&down, Some(&mut owner.server)));
        assert_eq!(owner.panel.holds(), 2, "asked twice");
        assert_eq!(owner.panel.governor(), (1, 0), "and raised once");

        // The restore follows the hold-over, through the pump, exactly
        // as a raise taken inside a drive does.
        owner.server.pump().unwrap();
        assert!(owner.panel.relaxes().is_empty(), "a pump inside the hold-over does not relax");
        clock.set(clock.get() + libra2_ui::display::GOVERNOR_HOLD_OVER + Duration::from_millis(1));
        owner.server.pump().unwrap();
        assert_eq!(owner.panel.governor(), (1, 1), "one raise and one restore");
        assert_eq!(owner.server.wait_ms(), -1, "and nothing left pending");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The board with no display owner, which is this same `run` on the
    /// reMarkable 1. Nothing to raise, nothing raised.
    #[test]
    fn a_session_with_no_display_owner_raises_nothing_on_a_finger() {
        let down = [Event::TouchDown { x: 1, y: 1 }];
        assert!(!hold_on_touch(&down, None));

        // And only a landing counts: a finger sliding or lifting is not
        // a new frame coming, and the hold-over covers the gesture.
        let dir = temp("touch-other");
        let mut owner = owner(&dir);
        for event in [Event::TouchMove { x: 2, y: 2 }, Event::TouchUp { x: 2, y: 2 },
                      Event::Power, Event::Home] {
            assert!(!hold_on_touch(&[event], Some(&mut owner.server)), "{event:?}");
        }
        assert_eq!(owner.panel.holds(), 0);
        assert_eq!(owner.panel.governor(), (0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// THE THIRD DOOR THE BENCH FOUND. A frame the session draws itself
    /// - the Home repaint after a child exits, a Settings repaint, the
    /// splash, the PIN gate - reaches the adapter through the
    /// framebuffer's own tcon arm and raises the governor there. The
    /// server granted nothing, so nothing armed the relax, `wait_ms`
    /// dropped the governor term and the loop blocked in `poll(-1)`:
    /// on 17 September 2026 `scaling_governor` was still `performance`
    /// four minutes and fifteen seconds after the last frame at Home.
    #[test]
    fn a_draw_the_session_took_itself_is_relaxed_after_the_hold_over() {
        use libra2_ui::mxcfb::{MxcfbRect, UPDATE_MODE_FULL, WAVEFORM_MODE_GC16};
        let dir = temp("own-draw");
        let mut owner = owner(&dir);
        let clock = Rc::new(Cell::new(Instant::now()));
        owner.server.inject_clock(clock.clone());
        assert_eq!(owner.server.wait_ms(), -1, "nothing pending before the draw");

        // The session's own frame: straight at the sink, never through
        // the server, which is what `fb::Framebuffer`'s tcon arm does.
        let rect = MxcfbRect { left: 0, top: 0, width: W as u32, height: H as u32 };
        PanelSink::update(&*owner.panel, rect, WAVEFORM_MODE_GC16, UPDATE_MODE_FULL)
            .expect("the stand-in drove it");
        assert_eq!(owner.panel.governor(), (1, 0), "the draw took the clock");

        owner.server.pump().unwrap();
        let bound = owner.server.wait_ms();
        assert_eq!(bound, libra2_ui::display::GOVERNOR_HOLD_OVER.as_millis() as i32,
            "the pump armed the relax for a raise it never granted");

        clock.set(clock.get() + libra2_ui::display::GOVERNOR_HOLD_OVER + Duration::from_millis(1));
        owner.server.pump().unwrap();
        assert_eq!(owner.panel.governor(), (1, 1), "one raise and one restore");
        assert_eq!(owner.server.wait_ms(), -1, "and the clock is back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// And a relax that answered true while the clock is still ours
    /// leaves the bound armed rather than disarming the one thing that
    /// comes back for it.
    #[test]
    fn the_adapter_counts_and_not_the_relax_answer_decide_when_to_stop() {
        let dir = temp("own-draw-refused");
        let mut owner = owner(&dir);
        let clock = Rc::new(Cell::new(Instant::now()));
        owner.server.inject_clock(clock.clone());
        let down = [Event::TouchDown { x: 3, y: 3 }];
        assert!(hold_on_touch(&down, Some(&mut owner.server)));

        // The sysfs write did not go through: `Governor::relax` says
        // false and the clock is still at performance.
        owner.panel.set_relax(false);
        clock.set(clock.get() + libra2_ui::display::GOVERNOR_HOLD_OVER + Duration::from_millis(1));
        owner.server.pump().unwrap();
        assert_eq!(owner.panel.governor(), (1, 0), "still ours");
        assert!(owner.server.wait_ms() >= 0, "so the bound stays armed");

        owner.panel.set_relax(true);
        clock.set(clock.get() + libra2_ui::display::GOVERNOR_HOLD_OVER + Duration::from_millis(1));
        owner.server.pump().unwrap();
        assert_eq!(owner.panel.governor(), (1, 1));
        assert_eq!(owner.server.wait_ms(), -1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stop_with_a_child_in_front_cancels_it() {
        let _stop = super::super::stop::lock();
        super::super::stop::clear_for_test();
        let _env = env_lock();
        let dir = temp("stop");
        let mut owner = owner(&dir);
        let mut mem = vec![0u8; W * H * 2];
        let panel = stand_in(&mut mem);
        let mut power = super::super::power_requests::Requests::open(&dir).unwrap();
        let book = dir.join("book.epub");
        let mut command = Command::new("sh");
        command.args(["-c", "exec sleep 30"]);
        // The stop is already asked for, so the first pass of the loop
        // is the one that has to notice it.
        // SAFETY: raise against this process, with stop::install's
        // handler put in place by this call.
        super::super::stop::install().unwrap();
        assert_eq!(unsafe { libc::raise(libc::SIGTERM) }, 0);
        let started = Instant::now();
        let outcome = run(&dir, command, Some(&book), &panel, &mut power, &mut |_| Ok(()),
            Some(&mut owner.server), libra2_ui::platform::REMARKABLE2.display.backend).unwrap();
        assert!(outcome.success(), "a cancelled child is not a failure");
        assert!(started.elapsed() < Duration::from_secs(5),
            "the loop read the flag rather than waiting for TimeoutStopSec");
        super::super::stop::clear_for_test();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_panel_fault_with_a_child_in_front_cancels_it_without_asking_the_child() {
        let _stop = super::super::stop::lock();
        super::super::stop::clear_for_test();
        let _fault = libra2_ui::fb::panel_fault_lock();
        libra2_ui::fb::clear_panel_fault_for_test();
        let _env = env_lock();
        let dir = temp("fault");
        let mut owner = owner(&dir);
        let mut mem = vec![0u8; W * H * 2];
        let panel = stand_in(&mut mem);
        let mut power = super::super::power_requests::Requests::open(&dir).unwrap();
        let book = dir.join("book.epub");
        // A child that ignores SIGTERM and never reads its socket: the
        // round's fatal path must never depend on it.
        let mut command = Command::new("sh");
        command.args(["-c", "trap '' TERM; while :; do sleep 1; done"]);
        libra2_ui::fb::note_panel_fault_for_test();
        let started = Instant::now();
        let outcome = run(&dir, command, Some(&book), &panel, &mut power, &mut |_| Ok(()),
            Some(&mut owner.server), libra2_ui::platform::REMARKABLE2.display.backend).unwrap();
        assert!(outcome.success(), "the child was cancelled, which is not a failure");
        assert!(started.elapsed() < Duration::from_secs(9),
            "the loop left on its own flag rather than on the child's exit path");
        libra2_ui::fb::clear_panel_fault_for_test();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fake_child_paints_and_exits_clean() {
        let _env = env_lock();
        let dir = temp("paint");
        let mut owner = owner(&dir);
        let mut command = fake_child("paint", Some(owner.server.path()));
        let mut child = spawn(&mut command,
            libra2_ui::platform::REMARKABLE2.display.backend).unwrap();
        let status = loop {
            owner.server.pump().unwrap();
            if let Some(status) = child.try_wait().unwrap() { break status }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(status.success(), "the fake child painted and left: {status:?}");
        owner.server.pump().unwrap();
        assert_eq!(owner.panel.updates().len(), 1);
        let (rect, waveform, mode) = owner.panel.updates()[0];
        assert_eq!((rect.left, rect.top, rect.width, rect.height), (1, 2, 3, 4));
        assert_eq!(waveform, libra2_ui::mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(mode, libra2_ui::mxcfb::UPDATE_MODE_FULL);
        assert!(owner.server.claim_pid().is_none(), "the claim was released on exit");
        assert!(!libra2_ui::fb::panel_fault_seen(), "and no fault");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fake_child_killed_mid_claim_frees_it() {
        let _env = env_lock();
        let dir = temp("killed");
        let mut owner = owner(&dir);
        owner.panel.with_bytes_mut(|bytes| { bytes[0] = 0x1e; });
        let mut command = fake_child("hold", Some(owner.server.path()));
        let mut child = spawn(&mut command,
            libra2_ui::platform::REMARKABLE2.display.backend).unwrap();
        for _ in 0..600 {
            owner.server.pump().unwrap();
            if owner.server.claim_pid().is_some() { break }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(owner.server.claim_pid().is_some(), "the fake child claimed");
        child.kill().unwrap();
        child.wait().unwrap();
        for _ in 0..200 {
            owner.server.pump().unwrap();
            if owner.server.claim_pid().is_none() { break }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(owner.server.claim_pid().is_none(), "the kernel freed the claim with the socket");
        owner.panel.with_bytes(|bytes| assert_eq!(bytes[0], 0x1e, "the surface is intact"));
        // And a second child claims immediately.
        let mut command = fake_child("paint", Some(owner.server.path()));
        let mut second = spawn(&mut command,
            libra2_ui::platform::REMARKABLE2.display.backend).unwrap();
        let status = loop {
            owner.server.pump().unwrap();
            if let Some(status) = second.try_wait().unwrap() { break status }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(status.success(), "{status:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_child_blocked_on_a_reply_still_exits_on_sigterm() {
        // THE REGRESSION THE PUMP EXISTS TO PREVENT. The child sends an
        // Update and blocks on the reply, retrying the read on EINTR,
        // and only leaves once the reply arrives. With the grace loop
        // pumping it gets its answer on the first 20 ms tick and exits
        // cleanly; with a no-op pump it blocks to SO_RCVTIMEO and is
        // escalated to SIGKILL.
        use std::os::unix::process::ExitStatusExt;
        let _env = env_lock();
        let dir = temp("blocked");
        let mut owner = owner(&dir);
        let ready = owner.server.path().with_extension("ready");

        let mut command = fake_child("blocked", Some(owner.server.path()));
        let mut child = spawn(&mut command,
            libra2_ui::platform::REMARKABLE2.display.backend).unwrap();
        // The attach is answered here, because `Client::connect` blocks
        // on its reply and nothing else in this test is pumping.
        for _ in 0..1200 {
            owner.server.pump().unwrap();
            if ready.is_file() { break }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ready.is_file(), "the fake child attached");
        // From here nothing pumps: the child's Update goes out and sits
        // unanswered, which is the state a reader is in when a stop
        // arrives mid-frame.
        std::fs::write(owner.server.path().with_extension("go"), b"go").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let started = Instant::now();
        let status = {
            let server = &mut owner.server;
            let mut pump = || { let _ = server.pump(); };
            stop_child(&mut child, Duration::from_secs(5), &mut pump).unwrap()
        };
        assert_ne!(status.signal(), Some(libc::SIGKILL),
            "a SIGKILL here is a pump failure and not a grace that was too short");
        assert_eq!(status.code(), Some(0),
            "the reply came back inside the grace and the child saved and left");
        assert!(started.elapsed() < Duration::from_secs(2),
            "and nowhere near either five: {:?}", started.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Run the orphan role and answer what became of its grandchild.
    ///
    /// The intermediate is this test binary again: PDEATHSIG fires on
    /// the death of the spawning THREAD, so the grandchild has to be
    /// spawned by a process that then dies, and `sh` cannot call
    /// `spawn`.
    fn orphaned(role: &str, marker: &Path) -> bool {
        let mut command = fake_child(role, None);
        command.env(MARKER, marker);
        let status = command.spawn().expect("the intermediate started")
            .wait().expect("the intermediate exited");
        assert!(status.success(), "the intermediate: {status:?}");
        let mut pid = 0;
        for _ in 0..600 {
            if let Ok(text) = std::fs::read_to_string(marker) {
                if let Ok(parsed) = text.trim().parse::<i32>() { pid = parsed; break }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(pid > 0, "the grandchild wrote its pid");
        let alive = |pid: i32| unsafe { libc::kill(pid, 0) } == 0;
        let mut gone = false;
        for _ in 0..200 {
            if !alive(pid) { gone = true; break }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !gone { unsafe { libc::kill(pid, libc::SIGKILL); } }
        gone
    }

    #[test]
    fn pdeathsig_takes_an_orphan() {
        let _env = env_lock();
        let dir = temp("pdeathsig");
        assert!(orphaned("orphan", &dir.join("grandchild.pid")),
            "a child of a session that died holding this board's panel must not outlive it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pdeathsig_is_not_set_on_the_remarkable_1_profile() {
        // BOTH TESTS TAKE THE BACKEND AS AN ARGUMENT, because in the
        // container the profile is None: a gate that read the profile
        // inside `spawn` would answer "not Remarkable2Swtcon" in both
        // and the pair would prove nothing. The reMarkable 1's orphan
        // case is real, and it belongs to the round that can measure it
        // on that tablet.
        let _env = env_lock();
        let dir = temp("pdeathsig-rm1");
        assert!(!orphaned("orphan-rm1", &dir.join("grandchild.pid")),
            "that board's child supervision is unchanged by this round");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notification_before_wait_is_retained() {
        // Other tests reap children concurrently. Their SIGCHLD is a valid
        // new notification and must not race this explicit drain assertion.
        let mut signals=Signals::watch(&[libc::SIGUSR1]).unwrap();
        notify(libc::SIGUSR1);
        let mut poll=libc::pollfd { fd:signals.read.as_raw_fd(),events:libc::POLLIN,revents:0 };
        assert_eq!(unsafe { libc::poll(&mut poll,1,0) },1);
        signals.drain();
        assert_eq!(unsafe { libc::poll(&mut poll,1,0) },0);
    }
}
