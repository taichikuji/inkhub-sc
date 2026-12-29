//! Use the stock suspend service, keeping all persistent state in the port tree.
use std::{io, path::{Path, PathBuf}, process::Command};
use libra2_ui::{face, fb::Framebuffer, input::{Event, Input, Watch}, mxcfb,
    platform::{self, DeviceProfile}, refresh::{Refresh, Region}, sysfs};
use slint::platform::software_renderer::Rgb565Pixel;

fn prepare(panel: &Framebuffer, root: &Path, word:face::Word) -> io::Result<()> {
    if !mxcfb::is_remarkable() { return Err(io::Error::other("Unexpected device")); }
    // Every foreground app uses this path. Sharing remains off after resume.
    //
    // A SHARE THAT WILL NOT STOP IS SAID AND NOT OBEYED. This used to be a
    // `?`, so one helper's refusal ended the sleep, the restart and the
    // power off before the face was drawn, and on 18 September 2026 a
    // helper that refused every call on the reMarkable 2 left the tablet
    // with no way to sleep, restart or power off from its own screens. The
    // shares are stopped so a transfer does not cross the suspend; one that
    // could not be stopped is a line in the journal, and the tablet still
    // does what the reader asked.
    if let Err(error)=super::sharing::stop(root) {
        eprintln!("remarkable-session: the shares would not stop ({error}); going on without them");
    }
    let battery = sysfs::find_battery(Path::new(sysfs::POWER_SUPPLY)).map(|(_,b)|b);
    let power = if matches!(word,face::Word::PoweredOff) { face::Power::Unknown } else {
        face::Power::from_battery(battery.as_ref().and_then(|b|b.display_capacity()),
            battery.as_ref().and_then(|b|b.status.as_deref()))
    };
    let preferences=libra2_ui::prefs::HomePrefs::parse(&std::fs::read_to_string(root.join("preferences/home.conf")).unwrap_or_default());
    let mut book = face::load(&root.join("data"), &root.join("cache"));
    if preferences.sleep_my_images {
        if let Some(path)=libra2_ui::sleepimages::prepare(&root.join("sleep"),true) {
            if let Some(cover)=std::fs::read(path).ok().and_then(|b|face::read_pgm(&b).ok()) {
                book.get_or_insert(face::Book {facts:face::Facts::default(),cover:None}).cover=Some(cover);
            }
        }
    }
    let facts = book.as_ref().map(|b|b.facts.clone()).unwrap_or_default();
    let grey = face::compose(&face::Card { word, power, facts: &facts,
        cover: book.as_ref().and_then(|b|b.cover.as_ref()), full_screen: preferences.covers_full_screen, without_text: preferences.sleep_without_text });
    let (width,height) = panel.logical_size();
    let grey = face::resample(&grey,width,height);
    let pixels: Vec<_> = (0..height).flat_map(|y| {
        let grey=&grey;
        (0..width).map(move |x| {
            let v=grey.at(x,y) as u16;
            Rgb565Pixel(((v>>3)<<11)|((v>>2)<<5)|(v>>3))
        })
    }).collect();
    let refresh=Refresh { waveform: mxcfb::WAVEFORM_MODE_GC16, mode: mxcfb::UPDATE_MODE_FULL, region: Region::WholePanel };
    let marker=panel.paint(refresh,|paint|paint.frame(&pixels,width))
        .ok_or_else(||io::Error::other("Could not draw sleep screen"))?;
    panel.wait_for_update(marker)?;
    Ok(())
}

/// Hand the panel back before the kernel suspends, on a board whose
/// timing controller is ours.
///
/// THE PANEL MUST NOT BE HELD ACROSS A SUSPEND. The generator and vsync
/// threads sit at SCHED_FIFO 49 and 98 and feed the LCDIF a frame every
/// 11.8 ms; the sy7636a rails follow FBIOBLANK and nothing else; and the
/// cores are at `performance` because the generator needs them there.
/// So the face goes down, its update completes, and then the software
/// TCON is quiesced: flushed, parked on the neutral slot, blanked, both
/// threads stopped, and the board's own governor put back. What the
/// kernel then suspends is a process holding nothing.
///
/// Every other board returns at once: their panel is the kernel's.
pub fn quiesce_panel(panel: &Framebuffer) -> io::Result<()> {
    #[cfg(feature = "paper-pure")]
    if let Some(pure) = panel.paper_pure() { return pure.quiesce(); }
    #[cfg(feature = "remarkable2")]
    if let Some(tcon) = panel.swtcon() {
        return tcon.quiesce();
    }
    let _ = panel;
    Ok(())
}

/// And take it back after the return: the clock, the temperature read
/// again with the rails up, and both threads started.
///
/// `clear` is false: the glass is holding the sleep face, the change
/// tracking still describes it, and the session repaints with a GC16
/// full over the top, which drives every pixel of the panel and is the
/// scrub. An init clear here would flash the panel white first, for
/// nothing.
fn resume_panel(panel: &Framebuffer) -> io::Result<()> {
    #[cfg(feature = "paper-pure")]
    if let Some(pure) = panel.paper_pure() { return pure.resume(); }
    #[cfg(feature = "remarkable2")]
    if let Some(tcon) = panel.swtcon() {
        return tcon.resume(false);
    }
    let _ = panel;
    Ok(())
}

pub fn power_off(panel:&Framebuffer,root:&Path)->io::Result<()> {
    prepare(panel,root,face::Word::PoweredOff)?;
    quiesce_panel(panel)?;
    let status=Command::new("systemctl").args(["--no-block","poweroff"]).status()?;
    if !status.success() {return Err(io::Error::other("The system refused the shutdown request"));}
    Ok(())
}

/// The Restart control (18 September 2026): the same face and the same
/// quiesce as a power off, so the panel is parked with its rails off before
/// the kernel goes, and then a reboot rather than a shutdown. The selector
/// runs again on the way up and the tablet comes back to whatever is
/// selected, which is this session on a tablet that just ran it.
pub fn restart(panel:&Framebuffer,root:&Path)->io::Result<()> {
    prepare(panel,root,face::Word::Restarting)?;
    quiesce_panel(panel)?;
    let status=Command::new("systemctl").args(["--no-block","reboot"]).status()?;
    if !status.success() {return Err(io::Error::other("The system refused the restart request"));}
    Ok(())
}

/// The order a suspend keeps, and what it does when a step fails.
///
/// THE PANEL COMES BACK ON EVERY PATH OUT OF HERE, and it used not to.
/// `Runtime::quiesce` stops both threads and parks and blanks the panel
/// whether or not its flush succeeded, so an early return after that
/// point left the session running against a stopped runtime: the next
/// frame enqueued into a queue nothing drains, `flush` waited its full
/// 30 s timeout on a blanked panel, and only then did it become a panel
/// fault and hand the tablet back. Thirty seconds of dead glass on a
/// board whose only button is power.
///
/// Written as a sequence over closures so that rule can be tested off a
/// tablet: `resume` is called once, on every path, after the first
/// failure has been recorded and before it is returned.
fn suspend_sequence(
    quiesce: impl FnOnce() -> io::Result<()>,
    sleep: impl FnOnce() -> io::Result<bool>,
    release: impl FnOnce() -> io::Result<()>,
    resume: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    // Before the quiesce the panel is still running and there is nothing
    // to put back; after it, every way out goes through the resume.
    let outcome = (|| -> io::Result<()> {
        quiesce()?;
        let slept = sleep()?;
        release()?;
        if !slept { return Err(io::Error::other("The stock suspend service failed")); }
        Ok(())
    })();
    let resumed = resume();
    if let (Err(first), Err(second)) = (&outcome, &resumed) {
        eprintln!("remarkable-session: the panel would not come back either: {second} (after {first})");
    }
    outcome?;
    resumed
}

/// Where this board says whether the cable is in, or none where it
/// cannot say at all.
///
/// The supply's NAME is the profile's (`inkhub_platform::DeviceProfile`,
/// `charger_supply`): the Kobo publishes `bd71828_ac`, this tablet
/// publishes `max77818-charger`, and the reMarkable 1 publishes no
/// charger supply whatever. `root` is the filesystem root, so the tests
/// can stand a fake tree up.
///
/// THE reMarkable 1 READS ITS USB CONTROLLER INSTEAD (23 September 2026),
/// as libra2-powerd's `pd_remarkable_power` does: with no charger supply,
/// the gadget controller's state is the only witness to the cable, and an
/// attached state means it is in. Without it the rM1 would suspend on the
/// cable, which stock's does not.
fn charger_online_path(root: &Path, profile: Option<&DeviceProfile>) -> Option<PathBuf> {
    let profile = profile?;
    if profile.id == platform::DeviceId::Remarkable1 {
        return Some(root.join("sys/class/udc/ci_hdrc.0/state"));
    }
    let supply = profile.charger_supply?;
    Some(root.join(platform::POWER_SUPPLY_DIR.trim_start_matches('/'))
        .join(supply).join("online"))
}

/// Does the cable hold the kernel up at a sleep on this board?
///
/// STOCK ANSWERS PER BOARD, measured by hand on 23 September 2026. The
/// rM1 and the rM2 keep the kernel up on the cable with the sleep screen
/// showing and retry the suspend every minute until the cable comes out.
/// The Paper Pure does not: at its sleep screen, on the cable, xochitl
/// logged "Entering DeepSleep forever" and the kernel suspended, USB and
/// all, and only the power key or a cable going in woke it. So on the Pure
/// the cable is not consulted at a sleep and the kernel is asked, as stock
/// asks it.
fn cable_holds_the_kernel(profile: Option<&DeviceProfile>) -> bool {
    !matches!(profile.map(|p| p.id), Some(platform::DeviceId::RemarkablePaperPure))
}

/// Is the cable in? A supply's `online` reading exactly 1, or the rM1's
/// controller in one of the states powerd counts as attached, and nothing
/// else.
///
/// A board with no charger supply, a missing file and an unreadable one
/// all answer no, which is the answer that keeps the path this tablet
/// had before: the kernel is asked to suspend.
fn on_charger(path: Option<&Path>) -> bool {
    path.and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|value| matches!(value.trim(),
            "1" | "powered" | "default" | "addressed" | "configured" | "suspended"))
}

/// How often the cable is looked at again while the tablet waits on it.
///
/// NOT A TIMEOUT. The wait has none: it ends on the power key or on the
/// cable, and neither has a deadline. The power key arrives through
/// `Input::wait`, which returns the moment the node has something, so
/// this bound is only how long the cable can stay pulled before the wait
/// notices. A second on a quiesced panel with the board's own governor
/// back is nothing, and it is the same order as the launcher's other
/// idle polls.
const CHARGER_LOOK: i32 = 1_000;

/// One bounded look for the power key while the tablet waits.
///
/// The session drops its own `Input` before the sleep, so this opens a
/// fresh one on the first call and keeps it for the wait: a node opened
/// here sees the presses that happen here and not the release of the
/// press that started the sleep.
fn power_key_arrived(input: &mut Option<Input>) -> io::Result<bool> {
    let input = match input {
        Some(input) => input,
        none => none.insert(Input::open_watching(Watch::WithPower)?),
    };
    if input.poll().iter().any(|event| matches!(event, Event::Power)) {
        return Ok(true);
    }
    input.wait(&[], CHARGER_LOOK);
    Ok(input.poll().iter().any(|event| matches!(event, Event::Power)))
}

/// What the sleep step is on this board, with the cable in and with it out.
///
/// NO DEEP SLEEP ON THE CHARGER. Round 1 proved the suspend on battery
/// (185 s, suspend_stats success 1, fail 0, the power button woke it) and
/// caught the other half on the cable: the tablet slept 8.5 s and woke
/// itself, and what moved inside the window was the max77818 charger
/// driver rewriting its MODE register on suspend and resume, on a
/// level-triggered PMIC line. Stock never deep-sleeps on the cable
/// either: three hours of a stock boot on the charger show no suspend
/// entry at all. So on the cable the kernel is not asked. The face is
/// already on the glass and the panel is already quiesced with the
/// board's own governor back, which is nearly all of the saving; the
/// session then waits.
///
/// THE WAIT ENDS TWO WAYS, AND THEY ARE NOT THE SAME ANSWER. The power
/// key is the reader changing their mind: the sleep is over and the
/// panel comes back. THE CABLE COMING OUT IS NOT. The reader asked for
/// sleep and is still asking for it; what stopped it was the cable, and
/// the cable has gone, so the kernel is asked for the suspend it was
/// refused a moment ago. A tablet unplugged and put in a bag has to go
/// to sleep, not wake up in it.
///
/// Round 7 gave this board automatic sleep and power off and it does not
/// change that rule: `install-power.sh` writes `suspend_on_power = no` on
/// both tablets, so neither timer fires on the cable at all and the only
/// sleep that can reach this branch is one a person asked for. A wake
/// here is awake until somebody comes back or the pack runs down, which
/// is why the branch ends the sleep rather than looping.
///
/// Written over closures for `suspend_sequence`'s own reason: the
/// branch, the wait and the refusal to start the service can all be
/// driven off a tablet.
fn sleep_step(
    on_charger: &dyn Fn() -> bool,
    wait: &mut dyn FnMut() -> io::Result<bool>,
    service: impl FnOnce() -> io::Result<bool>,
) -> io::Result<bool> {
    if !on_charger() {
        return service();
    }
    eprintln!("remarkable-session: the charger is online, so the kernel is not asked to suspend; \
               the sleep face stays on the glass until the power key or the cable");
    loop {
        // A STOP ENDS THE WAIT (23 September 2026). This wait has no end of
        // its own while the cable stays in, and the stop flag is only read
        // by the session's loop; on the rM1, whose unit allows five seconds,
        // a `systemctl stop` during a sleep on the cable ran out the clock,
        // was killed, and the kill started stock recovery. Answered like the
        // power key: the panel comes back and the loop leaves on the flag.
        if super::stop::requested() {
            eprintln!("remarkable-session: a stop arrived during the wait on the charger");
            return Ok(true);
        }
        if wait()? {
            eprintln!("remarkable-session: the power key ended the wait on the charger");
            return Ok(true);
        }
        if !on_charger() {
            eprintln!("remarkable-session: the cable came out, so the kernel is asked to suspend now");
            return service();
        }
    }
}

/// The daemon's published power-off deadline, and the cable's refusal of it.
///
/// A DEVICE ON EXTERNAL POWER NEVER SWITCHES ITSELF OFF. That is
/// libra2-powerd's rule and not a new one here: `pd_timer_hold` with
/// `for_power_off` holds the power off on the cable whatever
/// `suspend_on_power` says, and `pd_core_poweroff_in_seconds` answers
/// PD_UNKNOWN for the same reason, so the record this reads publishes a
/// deadline of 0 while the charger is online and `wake_seconds` already
/// returns None. This says the same thing on this side of the socket,
/// where the consequence lands.
///
/// WHY IT HAS TO BE SAID TWICE. On this board a sleep taken with the
/// cable in never reaches the kernel: `sleep_step` parks the panel and
/// waits. `reached_shutdown` measures the boot clock across the whole
/// sequence, so a parked wait of twenty minutes against a published
/// fifteen would come back "the deadline was reached" for time the
/// tablet spent awake, and the session would hold the glass in
/// `power_requests::wait_for_off` and switch the tablet off if the
/// daemon agreed. Round 2's record (DEVIATIONS 544) wrote that
/// consequence down and left it to the round that turned the timers on.
/// This is that round, and one poll of the daemon's between a cable
/// going in and the record being rewritten is all the window it needs.
///
/// WHAT IT COSTS, rather than discovered later: a sleep begun on the
/// cable takes no deadline even if the cable comes out during the wait
/// and the suspend that follows is a real one. Nothing re-reads the
/// record mid-sleep, so that tablet sleeps until a press. Refusing a
/// power off nobody measured is the cheaper of the two mistakes.
fn deadline_the_cable_allows(published:Option<u32>,on_charger:bool)->Option<u32> {
    if on_charger {None} else {published}
}

pub fn suspend(panel:&Framebuffer,root:&Path,wake_seconds:Option<u32>,scheduled:bool)->io::Result<bool> {
    let _lock=super::sleep_lock::SleepLock::acquire(root)?;
    prepare(panel,root,face::Word::Sleeping)?;
    let cable=charger_online_path(Path::new("/"),platform::current())
        .filter(|_|cable_holds_the_kernel(platform::current()));
    let cable=move||on_charger(cable.as_deref());
    // ONE READING OF THE CABLE, used by both lines below: two would be a
    // sleep that took a deadline on one answer and spent it on the other.
    let on_cable=cable();
    let published=deadline_the_cable_allows(super::power_deadline::wake_seconds(root),on_cable);
    let wake_seconds=super::power_deadline::earliest(wake_seconds,published);
    // And the same rule over the scheduled sleep's own interval. The
    // daemon cannot send one on the cable - it arms no alarm there - but
    // the socket is open to anything that can write to it, and the rule
    // is the rule rather than a bet on who is calling.
    let shutdown_seconds=deadline_the_cable_allows(if scheduled {wake_seconds} else {published},on_cable);
    let started=super::power_deadline::boot_seconds().ok();
    let mut alarm=wake_seconds.map(super::wake_alarm::Alarm::arm).transpose()?;
    let mut keys=None;
    let mut retry_keys=None;
    suspend_sequence(
        ||quiesce_panel(panel),
        // On battery: starting this oneshot service blocks until its
        // systemd-sleep process has returned from the kernel.
        // `systemctl suspend` only queues a job. On the charger the
        // service is never started at all.
        ||sleep_step(&cable,&mut ||power_key_arrived(&mut keys),
            ||inkhub_platform_linux::suspend::stock_service(platform::current().map(|p|p.id),
                || { if cable() || super::stop::requested() { return Ok(true); } power_key_arrived(&mut retry_keys) })),
        ||{if let Some(alarm)=alarm.as_mut() {alarm.release()?;} Ok(())},
        // Back from the kernel, or back from the wait: the panel comes
        // back before anything asks it to draw, and the caller repaints
        // GC16 full over the face.
        ||resume_panel(panel),
    )?;
    Ok(reached_shutdown(started,super::power_deadline::boot_seconds().ok(),shutdown_seconds))
}
fn reached_shutdown(start:Option<u64>,end:Option<u64>,seconds:Option<u32>)->bool {
    match (start,end,seconds) {
        (Some(start),Some(end),Some(seconds)) if end>=start=>end-start>=u64::from(seconds),
        _=>false,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test] fn every_way_out_of_a_suspend_brings_the_panel_back() {
        let resumed=Cell::new(0);
        let count=||{resumed.set(resumed.get()+1);Ok(())};
        // The whole sequence, as it runs when nothing goes wrong.
        resumed.set(0);
        let result=suspend_sequence(||Ok(()),||Ok(true),||Ok(()),count);
        assert!(result.is_ok(),"{result:?}");
        assert_eq!(resumed.get(),1,"once, after the kernel returns");

        // A quiesce that failed. Both threads are stopped and the panel
        // is parked and blanked whatever the flush did, so the panel has
        // to be resumed and the suspend must not be started.
        resumed.set(0);
        let result=suspend_sequence(
            ||Err(io::Error::other("the flush timed out")),
            ||->io::Result<bool> {panic!("the suspend must not be started after a failed quiesce")},
            ||->io::Result<()> {panic!("and the alarm must not be released")},
            count);
        assert_eq!(result.unwrap_err().to_string(),"the flush timed out");
        assert_eq!(resumed.get(),1);

        // The suspend service that would not start at all.
        resumed.set(0);
        let result=suspend_sequence(||Ok(()),||Err(io::Error::other("no such service")),||Ok(()),count);
        assert_eq!(result.unwrap_err().to_string(),"no such service");
        assert_eq!(resumed.get(),1);

        // The suspend service that ran and failed.
        resumed.set(0);
        let result=suspend_sequence(||Ok(()),||Ok(false),||Ok(()),count);
        assert_eq!(result.unwrap_err().to_string(),"The stock suspend service failed");
        assert_eq!(resumed.get(),1);

        // The wake alarm that would not be released.
        resumed.set(0);
        let result=suspend_sequence(||Ok(()),||Ok(true),||Err(io::Error::other("rtc busy")),count);
        assert_eq!(result.unwrap_err().to_string(),"rtc busy");
        assert_eq!(resumed.get(),1);

        // And a resume that itself failed is the answer when nothing
        // else did, rather than a success with a dead panel.
        let result=suspend_sequence(||Ok(()),||Ok(true),||Ok(()),||Err(io::Error::other("the panel would not resume")));
        assert_eq!(result.unwrap_err().to_string(),"the panel would not resume");
    }

    /// OFF THE CHARGER THE PATH IS UNCHANGED: the stock suspend service
    /// is started, and what it answers is what the sequence sees.
    #[test] fn off_the_charger_the_kernel_is_still_asked_to_suspend() {
        let started=Cell::new(0);
        let service=||{started.set(started.get()+1);Ok(true)};
        let slept=sleep_step(&||false,
            &mut ||->io::Result<bool> {panic!("nothing waits off the charger")},service).unwrap();
        assert!(slept);
        assert_eq!(started.get(),1,"the service is started exactly once");

        // And a service that ran and failed is still a failed sleep.
        let slept=sleep_step(&||false,&mut ||->io::Result<bool> {panic!("nothing waits")},
            ||Ok(false)).unwrap();
        assert!(!slept);
        // A service that would not start at all comes back as its error.
        let error=sleep_step(&||false,&mut ||->io::Result<bool> {panic!("nothing waits")},
            ||Err(io::Error::other("no such service"))).unwrap_err();
        assert_eq!(error.to_string(),"no such service");
    }

    /// ON THE CHARGER THE SERVICE MUST NOT RUN WHILE THE CABLE IS IN,
    /// and the wait ends two ways that are not the same answer: the
    /// power key ends the sleep, and the cable coming out goes on to
    /// take the sleep the reader asked for.
    #[test] fn on_the_charger_the_key_ends_the_wait_and_the_cable_suspends() {
        let refuse=||->io::Result<bool> {panic!("systemd-suspend.service must not be started with the cable in")};

        // The power key, after three looks that found nothing. The
        // service is never reached.
        let looks=Cell::new(0);
        let mut wait=||{looks.set(looks.get()+1);Ok(looks.get()>=4)};
        let slept=sleep_step(&||true,&mut wait,refuse).unwrap();
        assert!(slept,"the wait is a sleep that happened");
        assert_eq!(looks.get(),4,"the wait has no timeout: it looks until something happens");

        // The cable, with the key never pressed. The charger reader is
        // read again on every pass; when it says the cable has gone, the
        // kernel IS asked, because that is the state the suspend was
        // refused for and the reader never withdrew the request.
        let passes=Cell::new(0);
        let cable=||{passes.set(passes.get()+1);passes.get()<5};
        let started=Cell::new(0);
        let slept=sleep_step(&cable,&mut ||Ok(false),
            ||{started.set(started.get()+1);Ok(true)}).unwrap();
        assert!(slept);
        assert_eq!(passes.get(),5,"the first read chose the branch and the rest ended it");
        assert_eq!(started.get(),1,"the cable went, so the suspend was taken");

        // And a suspend that failed once the cable was out is a failed
        // sleep, exactly as it is off the charger: no silent success.
        let passes=Cell::new(0);
        let cable=||{passes.set(passes.get()+1);passes.get()<2};
        assert!(!sleep_step(&cable,&mut ||Ok(false),||Ok(false)).unwrap());
        let passes=Cell::new(0);
        let cable=||{passes.set(passes.get()+1);passes.get()<2};
        let error=sleep_step(&cable,&mut ||Ok(false),||Err(io::Error::other("no such service")))
            .unwrap_err();
        assert_eq!(error.to_string(),"no such service");

        // A wait that fails is the answer, rather than a spin.
        let error=sleep_step(&||true,&mut ||Err(io::Error::other("no input node")),refuse)
            .unwrap_err();
        assert_eq!(error.to_string(),"no input node");
    }

    /// And the whole sequence around it: with the cable in the panel is
    /// quiesced, the alarm released and the panel resumed, exactly as on
    /// battery, with the service stand-in never called.
    #[test] fn the_charger_branch_keeps_every_path_out_of_a_suspend() {
        let resumed=Cell::new(0);
        let quiesced=Cell::new(0);
        let released=Cell::new(0);
        let result=suspend_sequence(
            ||{quiesced.set(quiesced.get()+1);Ok(())},
            ||sleep_step(&||true,&mut ||Ok(true),
                ||->io::Result<bool> {panic!("the service must not be started on the charger")}),
            ||{released.set(released.get()+1);Ok(())},
            ||{resumed.set(resumed.get()+1);Ok(())});
        assert!(result.is_ok(),"{result:?}");
        assert_eq!((quiesced.get(),released.get(),resumed.get()),(1,1,1));
    }

    /// Which file is read, per board, and the board that has none.
    #[test] fn the_cable_is_read_from_this_boards_own_supply() {
        use libra2_ui::platform::{KOBO_LIBRA2, REMARKABLE1, REMARKABLE2};
        let root=std::env::temp_dir().join(format!("inkhub-charger-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&root);
        let rm2=charger_online_path(&root,Some(&REMARKABLE2)).expect("this board has a supply");
        assert_eq!(rm2,root.join("sys/class/power_supply/max77818-charger/online"));
        let kobo=charger_online_path(&root,Some(&KOBO_LIBRA2)).expect("the Kobo has a supply");
        assert_eq!(kobo,root.join("sys/class/power_supply/bd71828_ac/online"));
        // No supply, so the rM1 reads its USB controller instead.
        let rm1=charger_online_path(&root,Some(&REMARKABLE1)).expect("the rM1 reads its controller");
        assert_eq!(rm1,root.join("sys/class/udc/ci_hdrc.0/state"));
        std::fs::create_dir_all(rm1.parent().unwrap()).unwrap();
        for (state,want) in [("configured\n",true),("suspended\n",true),("powered\n",true),
            ("not attached\n",false),("\n",false)] {
            std::fs::write(&rm1,state).unwrap();
            assert_eq!(on_charger(Some(&rm1)),want,"{state:?}");
        }
        assert!(cable_holds_the_kernel(Some(&REMARKABLE1)));
        assert!(cable_holds_the_kernel(Some(&REMARKABLE2)));
        assert!(!cable_holds_the_kernel(Some(&libra2_ui::platform::REMARKABLE_PAPER_PURE)),
            "stock's Paper Pure suspends at its sleep screen on the cable");
        assert_eq!(charger_online_path(&root,None),None);
        assert!(!on_charger(None));

        // Nothing there yet: the answer is no, and the kernel is asked.
        assert!(!on_charger(Some(&rm2)));
        std::fs::create_dir_all(rm2.parent().unwrap()).unwrap();
        for (value,want) in [("1\n",true),("0\n",false),("",false),(" 1 ",true),("yes",false)] {
            std::fs::write(&rm2,value).unwrap();
            assert_eq!(on_charger(Some(&rm2)),want,"{value:?}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test] fn only_completed_shutdown_deadlines_hold_the_panel() {
        assert!(!reached_shutdown(Some(100),Some(120),Some(60)));
        assert!(reached_shutdown(Some(100),Some(160),Some(60)));
        assert!(!reached_shutdown(Some(100),Some(160),None));
        assert!(!reached_shutdown(Some(100),Some(90),Some(60)));
        assert!(!reached_shutdown(None,Some(160),Some(60)));
    }

    /// THE CABLE REFUSES THE POWER-OFF DEADLINE AS WELL AS THE SUSPEND.
    ///
    /// A sleep taken on the charger parks the panel and waits rather than
    /// asking the kernel, and `reached_shutdown` measures the boot clock
    /// across the whole sequence. Without this, a fifteen-minute power-off
    /// timer and a twenty-minute wait on the cable would come back "the
    /// deadline was reached" for time the tablet spent awake, and the
    /// session would park the glass waiting for a power off the daemon
    /// holds on external power in any case.
    #[test] fn a_published_power_off_deadline_is_not_taken_on_the_cable() {
        assert_eq!(deadline_the_cable_allows(Some(900),true),None,
            "a deadline must not be taken while the charger is online");
        assert_eq!(deadline_the_cable_allows(Some(900),false),Some(900),
            "and off the cable it is taken exactly as the daemon published it");
        assert_eq!(deadline_the_cable_allows(None,false),None);
        assert_eq!(deadline_the_cable_allows(None,true),None);
        // What that costs the caller, held here rather than reasoned
        // about: a twenty-minute wait against a fifteen-minute deadline
        // reads as reached, and only the refusal above keeps it from
        // being spent.
        assert!(reached_shutdown(Some(0),Some(1200),Some(900)));
        assert!(!reached_shutdown(Some(0),Some(1200),deadline_the_cable_allows(Some(900),true)));
    }
}
