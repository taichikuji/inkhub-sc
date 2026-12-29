//! evdev, read in-process.
//!
//! Launcher v1 forked `libra2-input` once per event token and `fbink` once per
//! redraw, and round 6a named that as one of the costs standing between a
//! press and a pixel. Reading the nodes ourselves removes the fork from the
//! interaction path entirely.
//!
//! Devices are found by capability, never by event-node number - the same rule
//! the app contract states, because the numbering is not stable.
//!
//! # The event grammar, and why the decode is gated on SYN_REPORT
//!
//! evdev does not deliver a touch as one message. It delivers a burst of
//! partial facts - this slot, this tracking id, this X, this Y, this
//! BTN_TOUCH - and then EV_SYN/SYN_REPORT, which means "that was one sample of
//! the hardware, act on it". Acting on the parts instead of the whole is how
//! this file used to push a PointerMoved carrying a NEW x with the PREVIOUS y,
//! twice per finger sample, and then a third with the pair finally agreeing.
//! Everything below accumulates into `Touch` and emits at SYN_REPORT, so one
//! hardware sample is one event with one coherent coordinate pair.
//!
//! The decode has no ioctls and no file descriptors in it, which is what lets
//! the tests at the bottom replay synthetic streams byte for byte - the same
//! shape as `libra2-input parse` and tests/43-input-helper.sh.

use std::fs::File;
use std::io::Read;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

const SYN_REPORT: u16 = 0;
/// Protocol A's contact separator. Protocol B devices never send it.
const SYN_MT_REPORT: u16 = 2;
/// The kernel's own event buffer overran and threw events away.
const SYN_DROPPED: u16 = 3;

#[path = "input_pen.rs"]
mod pen;
#[path = "input_pen_pump.rs"]
mod pen_pump;

const KEY_PAGEUP: u16 = 193; // KEY_F23, the DTS keycode for the top key
const KEY_PAGEDOWN: u16 = 194; // KEY_F24
const BTN_TOUCH: u16 = 0x14a; // 330

// -------------------------------------------------------- page turners, round 34a
//
// THE TWO CONSTANTS ABOVE ARE NOT WHAT THEIR NAMES SAY, and a clip-on remote is
// where that stops being harmless. This device's own page keys are KEY_F23 and
// KEY_F24 (193 and 194), named for what they DO in the launcher's own grammar
// rather than for what evdev calls them; the real KEY_PAGEUP and KEY_PAGEDOWN
// are 104 and 109, and they are what a Bluetooth page turner sends. Both sets
// live here, and the turner set is spelled out with its own names so that
// nobody has to hold two meanings of one word in their head at once.
//
// SURVEYED, NOT INVENTED. This is KOReader's page-turner set, adopted whole
// (docs/plans/round-34-audio.md, the addendum of 7 September 2026): the volume
// pair, the four arrows, the real page keys, space and enter. Nothing else is
// read. The directions are KOReader's too, and they are the ones every remote
// on sale already assumes: up, left and volume up go back, down, right, volume
// down, space and enter go forward.
const KEY_ENTER: u16 = 28;
const KEY_SPACE: u16 = 57;
const KEY_KPENTER: u16 = 96;
const KEY_UP: u16 = 103;
/// The REAL evdev KEY_PAGEUP, which is not [`KEY_PAGEUP`] above.
const KEY_TURN_PAGEUP: u16 = 104;
const KEY_HOME: u16 = 102;
const KEY_LEFT: u16 = 105;
const KEY_RIGHT: u16 = 106;
const KEY_DOWN: u16 = 108;
/// The REAL evdev KEY_PAGEDOWN, which is not [`KEY_PAGEDOWN`] above.
const KEY_TURN_PAGEDOWN: u16 = 109;
const KEY_VOLUMEDOWN: u16 = 114;
const KEY_VOLUMEUP: u16 = 115;

/// Which way a page-turner key turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Back,
    Forward,
}

impl Turn {
    /// The word the log uses, so that a line about a remote reads as a
    /// sentence about pages rather than about key codes.
    fn word(self) -> &'static str {
        match self {
            Turn::Back => "back",
            Turn::Forward => "forward",
        }
    }
}

/// Every key a page turner may send, the way it turns, and its evdev name.
///
/// The name is carried so the log can say KEY_VOLUMEDOWN rather than 114: the
/// whole point of the once-per-device line is that somebody reading a log can
/// tell which button on the remote in their hand did what.
const TURNER_KEYS: &[(u16, Turn, &str)] = &[
    (KEY_ENTER, Turn::Forward, "KEY_ENTER"),
    (KEY_SPACE, Turn::Forward, "KEY_SPACE"),
    (KEY_KPENTER, Turn::Forward, "KEY_KPENTER"),
    (KEY_UP, Turn::Back, "KEY_UP"),
    (KEY_TURN_PAGEUP, Turn::Back, "KEY_PAGEUP"),
    (KEY_LEFT, Turn::Back, "KEY_LEFT"),
    (KEY_RIGHT, Turn::Forward, "KEY_RIGHT"),
    (KEY_DOWN, Turn::Forward, "KEY_DOWN"),
    (KEY_TURN_PAGEDOWN, Turn::Forward, "KEY_PAGEDOWN"),
    (KEY_VOLUMEDOWN, Turn::Forward, "KEY_VOLUMEDOWN"),
    (KEY_VOLUMEUP, Turn::Back, "KEY_VOLUMEUP"),
];

/// What a key code means to a page turner, or nothing at all.
fn turner(code: u16) -> Option<(Turn, &'static str)> {
    TURNER_KEYS.iter().find(|(c, _, _)| *c == code).map(|(_, t, n)| (*t, *n))
}

/// The PMIC's short push, on the `bd71828-pwrkey` node.
///
/// Nothing in the launcher reads it and nothing ever should: on the launcher's
/// own pages the short press belongs to `libra2-powerd` (docs/apps.md section
/// 4, the three-way split). It is here for the READER, which takes the
/// daemon's inhibitor hook and therefore owns the key for as long as it holds
/// it - which is the contract's own grant and KOReader's own arrangement.
const KEY_POWER: u16 = 116;
/// The PMIC's MID push, mainline patch 0031. It is a power off and it is
/// `S46libra2-powerkey`'s, which has watched the same node since boot. Read
/// here only so that it can be named in the log and ignored: an app that acted
/// on it would be racing init for a machine that is already going down.
const KEY_POWER2: u16 = 356;

const ABS_MT_SLOT: u16 = 0x2f; // 47
const ABS_MT_POSITION_X: u16 = 0x35; // 53
const ABS_MT_POSITION_Y: u16 = 0x36; // 54
const ABS_MT_TRACKING_ID: u16 = 0x39; // 57

/// `struct input_event` as this 32-bit armhf userspace sees it: two longs of
/// timeval, then type, code, value. 16 bytes.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct InputEvent {
    tv_sec: libc::c_long,
    tv_usec: libc::c_long,
    type_: u16,
    code: u16,
    value: i32,
}

const EVENT_SIZE: usize = std::mem::size_of::<InputEvent>();

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// long = held >= 800 ms, classified on release, as libra2-input does.
    PageUp { long: bool },
    PageDown { long: bool },
    /// Dedicated hardware Home button, emitted once on a completed press.
    Home,
    /// Finger down/up, in the touch device's own axis units. Raw on purpose:
    /// only the caller knows how the panel is turned.
    TouchDown { x: i32, y: i32 },
    TouchMove { x: i32, y: i32 },
    TouchUp { x: i32, y: i32 },
    /// TWO FINGERS, reader round 9: how far apart they are right now, in the
    /// touch device's own axis units, on every sample in which both are down.
    ///
    /// A SPAN AND NOT A GESTURE. This layer says what the hardware said and
    /// nothing more, which is the same rule `TouchMove` follows: whether a
    /// run of spans is a pinch, how much of one, and what it should do are all
    /// the caller's, because only the caller knows what is under the fingers.
    /// `libra2-reader/src/app.rs` turns the ratio between the first span of a gesture
    /// and the latest one into a step on the font-size control.
    ///
    /// Round 8 shipped `Pinch to adjust font size` as a row that persisted and
    /// did nothing, and said why: "it is one field in `input::Touch` and one
    /// more `Event` variant, and it is the first thing a round that is allowed
    /// to touch `libra2-ui/src/input.rs` should do" (`docs/reader/round-8-settings.md`
    /// section 8). This is that field and this is that variant.
    Pinch { span: i32 },
    /// The power key's short push, classified on release.
    ///
    /// Emitted ONLY by an [`Input`] opened with [`Watch::WithPower`], which is
    /// the reader and nothing else. See [`KEY_POWER`].
    Power,
    /// BOTH PAGE BUTTONS, HELD TOGETHER: take a picture of the glass.
    ///
    /// Round 20, and the whole of this layer's part in it. What a screenshot
    /// IS - the frame, the file, the flash - belongs to whichever app has the
    /// panel, because the app is the only thing that holds the frame; this
    /// says that the person holding the device asked for one.
    ///
    /// It is emitted WHILE THE BUTTONS ARE STILL DOWN, at the moment the hold
    /// is up, and the two presses that made it never arrive: see
    /// [`CHORD_HOLD_MS`] for the timing and [`Input::chord_at`] for the rule.
    Screenshot,
}

/// Media controls opt in through `Watch::WithMedia`; reader mappings stay intact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    Toggle,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
}

/// Raw Linux key transitions, preserving repeats and the originating device.
/// Reset clears held modifiers when a keyboard disconnects or loses events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyboardEvent {
    Key { device: String, code: u16, value: i32 },
    Reset { device: String },
}
fn media_key(code: u16) -> Option<MediaKey> {
    Some(match code {
        164 => MediaKey::Toggle,
        200 | 207 => MediaKey::Play,
        119 | 201 => MediaKey::Pause,
        128 | 166 => MediaKey::Stop,
        163 => MediaKey::Next,
        165 => MediaKey::Previous,
        115 => MediaKey::VolumeUp,
        114 => MediaKey::VolumeDown,
        113 => MediaKey::Mute,
        _ => return None,
    })
}
/// Which nodes an [`Input`] opens.
///
/// Two callers, two answers, and the difference is a contract rather than a
/// preference. The launcher takes `PagesAndTouch`: on its own pages the power
/// key is `libra2-powerd`'s and `S46libra2-powerkey`'s, and a launcher that
/// acted on it would be a third owner of a key that already has two. The
/// reader takes `WithPower`, because it holds the daemon's inhibitor hook
/// while it has the panel and the hook is exactly how an app says it has taken
/// responsibility for sleep (docs/apps.md section 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    PagesAndTouch,
    /// Text applications receive keyboard events separately, never as page turns.
    WithKeyboard,
    WithPower,
    /// Listen owns power and receives media buttons separately from page turns.
    WithMedia,
}

/// Which of the two things a driver can say to mean "a finger has landed".
///
/// A type-B multitouch driver that calls `input_mt_report_pointer_emulation`
/// sends BTN_TOUCH; one that does not sends only the tracking-id transition,
/// and a reader that waits for BTN_TOUCH on such a device sits silent forever
/// with nothing in the log to say why. So both are accepted, and which one
/// this device actually used is printed the first time it happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DownVia {
    BtnTouch,
    TrackingId,
}

impl DownVia {
    fn as_str(self) -> &'static str {
        match self {
            DownVia::BtnTouch => "BTN_TOUCH (EV_KEY code 330)",
            DownVia::TrackingId => "ABS_MT_TRACKING_ID (EV_ABS code 57)",
        }
    }
}

/// Said once, the first time a finger lands, so the next person reading a log
/// does not have to guess which protocol this panel speaks.
static LOGGED_DOWN_PATH: AtomicBool = AtomicBool::new(false);
/// Said once, if the kernel ever tells us it dropped events.
static LOGGED_DROP: AtomicBool = AtomicBool::new(false);
/// Said once, if a press arrives and no coordinate ever follows it.
static LOGGED_PRESS_WITHOUT_POSITION: AtomicBool = AtomicBool::new(false);

/// One touchscreen's decode. Accumulates a sample, emits at SYN_REPORT.
///
/// It follows exactly ONE contact - the first slot to take a tracking id, or
/// slot 0 on a device that never mentions slots. A second finger is watched
/// (so that lifting it does not end the first one's press) and otherwise
/// ignored: this launcher has no two-finger gesture, and silently letting the
/// second finger overwrite the first's coordinates, which is what the old
/// code did, is worse than ignoring it.
#[derive(Default)]
struct Touch {
    /// The slot ABS_MT_* events currently address. Protocol B. Stays 0 on a
    /// device that never sends ABS_MT_SLOT.
    slot: i32,
    /// Protocol B reports deltas, including across tracking-id changes. Keep
    /// observed axes per slot; an unknown axis must never become a guessed zero.
    protocol_b: bool,
    slot_axes: [(Option<i32>, Option<i32>); 32],
    /// The one contact we follow, by slot. None when no finger is tracked.
    tracked: Option<i32>,
    /// Coordinates of the tracked contact, restored from its slot on protocol B.
    x: Option<i32>,
    y: Option<i32>,
    /// A TouchDown has been emitted and not yet answered by a TouchUp.
    down: bool,

    // ---- state within the current sample, cleared at every SYN_REPORT ----
    /// A press signal seen but not yet acted on. Survives across samples
    /// while it waits for a coordinate.
    press: Option<DownVia>,
    /// How many samples that pending press has been waiting.
    press_waited: u32,
    release: bool,
    moved: bool,
    /// Protocol A: how many SYN_MT_REPORTs this sample has produced, i.e.
    /// which contact the ABS_MT_* values now describe.
    contact: u32,
    dropped: bool,

    /// THE SECOND CONTACT, reader round 9, and it is one field because that is
    /// all the job needs.
    ///
    /// Round 8 stated the position this replaces: a second finger was watched
    /// so that lifting it did not end the first one's press, and was otherwise
    /// ignored, "because the launcher has no two-finger gesture and letting
    /// the second finger overwrite the first's coordinates is worse than
    /// dropping it". Both halves of that stay true. The second contact still
    /// cannot touch `x`, `y`, `tracked` or `down`, so every event this file
    /// emitted before it existed is byte for byte the event it emits now; all
    /// it can do is add a `Pinch` beside them.
    second: Option<Second>,
}

/// The second finger, followed only far enough to measure the span.
#[derive(Default, Clone, Copy, Debug)]
struct Second {
    /// Protocol B's slot. Zero and meaningless on a protocol A device, which
    /// has no slots and separates its contacts with SYN_MT_REPORT instead.
    slot: i32,
    x: Option<i32>,
    y: Option<i32>,
    /// Reported in the sample now being assembled.
    ///
    /// It exists for protocol A and only for protocol A. A type-A driver
    /// re-reports every live contact in every sample, so a second finger that
    /// went unmentioned in a whole sample has been lifted and there is no
    /// other way to know; a type-B driver reports deltas and says so with an
    /// ABS_MT_TRACKING_ID of -1, so on B this flag is never consulted.
    seen: bool,
}

impl Touch {
    fn seed_slot_axes(&mut self, slot: i32, xs: &[i32], ys: &[i32]) {
        self.slot=slot;
        for (cached,(x,y)) in self.slot_axes.iter_mut().zip(xs.iter().zip(ys)) {
            *cached=(Some(*x),Some(*y));
        }
    }

    /// Protocol B reports only changed values, even after another process
    /// opens the node. Seed kernel slot coordinates without synthesising any
    /// active contact, so a first tap at the previous location is not lost.
    fn seed_from_device(&mut self, fd: std::os::fd::RawFd) {
        if !self.protocol_b { return; }
        let mut slots=AbsInfo::default();
        if unsafe { libc::ioctl(fd,eviocgabs(ABS_MT_SLOT as u32),&mut slots) }!=0 || slots.minimum!=0 {
            return;
        }
        let count=(slots.maximum as usize).saturating_add(1).min(self.slot_axes.len());
        if count==0 { return; }
        let mut xs=vec![0i32;count+1]; let mut ys=vec![0i32;count+1];
        xs[0]=ABS_MT_POSITION_X as i32; ys[0]=ABS_MT_POSITION_Y as i32;
        // EVIOCGMTSLOTS: first word names the axis, remaining words are slots.
        let request=(2u64<<30)|((b'E' as u64)<<8)|0x0a|((((count+1)*4) as u64)<<16);
        let xok=unsafe { libc::ioctl(fd,request as libc::c_ulong,xs.as_mut_ptr()) }==0;
        let yok=unsafe { libc::ioctl(fd,request as libc::c_ulong,ys.as_mut_ptr()) }==0;
        if xok && yok { self.seed_slot_axes(slots.value,&xs[1..],&ys[1..]); }
    }
    /// True when the ABS_MT_* values arriving now belong to the contact we
    /// follow: the first contact of a protocol-A sample, in the tracked slot
    /// (or any slot, while nothing is tracked yet).
    fn addressing_tracked(&self) -> bool {
        self.contact == 0 && self.tracked.map_or(true, |t| t == self.slot)
    }

    /// True when the ABS_MT_* values arriving now belong to a SECOND contact:
    /// the second contact of a protocol-A sample, or a protocol-B slot that is
    /// not the one being followed.
    fn addressing_second(&self) -> bool {
        if self.contact == 1 {
            return true;
        }
        self.contact == 0 && self.tracked.is_some_and(|t| t != self.slot)
    }

    /// Record one coordinate of the second contact, creating it on the first
    /// one that arrives.
    fn second_at(&mut self, x: Option<i32>, y: Option<i32>) {
        let slot = self.slot;
        let s = self.second.get_or_insert(Second { slot, ..Second::default() });
        s.slot = slot;
        s.seen = true;
        if x.is_some() {
            s.x = x;
        }
        if y.is_some() {
            s.y = y;
        }
    }

    /// A contact this node has not finished reporting: one that landed and
    /// has not lifted, or a press still waiting for its first coordinate.
    ///
    /// It is what [`Silence`] is gated on. Between two taps by a reader this
    /// is false, because the lift cleared both halves of it; through a
    /// blanking that swallowed the rest of a stroke it stays true, because
    /// the events that would have cleared it are the ones that never came.
    fn in_flight(&self) -> bool {
        self.down || self.press.is_some()
    }

    /// How far apart the two contacts are, or none when there are not two.
    ///
    /// Euclidean, in the device's own axis units, and rounded down. The axes
    /// on this panel are the framebuffer's own 1264 by 1680 (DEVIATIONS 5858),
    /// so a unit is a pixel here - but nothing in this file relies on that,
    /// because the caller compares one span with another and a ratio has no
    /// units at all.
    fn span(&self) -> Option<i32> {
        let (x1, y1) = (self.x?, self.y?);
        let s = self.second?;
        let (x2, y2) = (s.x?, s.y?);
        let dx = (x1 - x2) as f64;
        let dy = (y1 - y2) as f64;
        Some((dx * dx + dy * dy).sqrt() as i32)
    }

    /// Feed one decoded event. Emits into `out` only at SYN_REPORT.
    fn feed(&mut self, type_: u16, code: u16, value: i32, out: &mut Vec<Event>) {
        match type_ {
            EV_ABS => match code {
                ABS_MT_SLOT => {
                    self.protocol_b = true;
                    self.slot = value;
                },
                ABS_MT_TRACKING_ID => {
                    if value >= 0 {
                        if self.tracked.is_none() {
                            self.tracked = Some(self.slot);
                            let axes = if self.protocol_b {
                                self.slot_axes.get(self.slot as usize).copied().unwrap_or_default()
                            } else { (None, None) };
                            (self.x, self.y) = axes;
                            self.press = Some(DownVia::TrackingId);
                            self.press_waited = 0;
                        } else if self.tracked != Some(self.slot) {
                            // A SECOND FINGER, on protocol B. It cannot touch
                            // the tracked contact's state; all it gets is a
                            // slot of its own to put coordinates in.
                            self.second = Some(Second {
                                slot: self.slot,
                                seen: true,
                                x: self.slot_axes.get(self.slot as usize).and_then(|p| p.0),
                                y: self.slot_axes.get(self.slot as usize).and_then(|p| p.1),
                            });
                        }
                    } else if self.tracked == Some(self.slot) {
                        self.release = true;
                    } else if self.second.is_some_and(|s| s.slot == self.slot) {
                        // The second finger came off. The first one is still
                        // down and its press is untouched, which is the
                        // behaviour round 8 described and this keeps.
                        self.second = None;
                    }
                }
                ABS_MT_POSITION_X => {
                    if self.protocol_b {
                        if let Some(axes) = self.slot_axes.get_mut(self.slot as usize) { axes.0 = Some(value); }
                    }
                    if self.addressing_tracked() && self.x != Some(value) {
                        self.x = Some(value);
                        self.moved = true;
                    } else if self.addressing_second() {
                        self.second_at(Some(value), None);
                    }
                }
                ABS_MT_POSITION_Y => {
                    if self.protocol_b {
                        if let Some(axes) = self.slot_axes.get_mut(self.slot as usize) { axes.1 = Some(value); }
                    }
                    if self.addressing_tracked() && self.y != Some(value) {
                        self.y = Some(value);
                        self.moved = true;
                    } else if self.addressing_second() {
                        self.second_at(None, Some(value));
                    }
                }
                _ => {}
            },
            EV_KEY if code == BTN_TOUCH => {
                // 2 is autorepeat, which a touchscreen never sends.
                if value == 1 {
                    if self.press.is_none() {
                        self.press = Some(DownVia::BtnTouch);
                        self.press_waited = 0;
                    }
                } else if value == 0 {
                    self.release = true;
                }
            }
            EV_SYN => match code {
                SYN_REPORT => self.sample(out),
                SYN_MT_REPORT => self.contact += 1,
                SYN_DROPPED => self.dropped = true,
                _ => {}
            },
            _ => {}
        }
    }

    /// One hardware sample is complete. At most one event comes out of it.
    fn sample(&mut self, out: &mut Vec<Event>) {
        let moved = std::mem::take(&mut self.moved);
        let release = std::mem::take(&mut self.release);
        // Read before it is cleared: a sample that carried any SYN_MT_REPORT
        // came off a protocol-A driver, which is the only protocol on which a
        // contact that went unmentioned has been lifted.
        let protocol_a = self.contact > 0;
        self.contact = 0;
        // The second contact's own bookkeeping, and it is the whole of what
        // protocol A needs: a finger nobody mentioned in this sample is a
        // finger that is not there any more.
        if let Some(s) = self.second.as_mut() {
            let seen = std::mem::take(&mut s.seen);
            if protocol_a && !seen {
                self.second = None;
            }
        }

        if std::mem::take(&mut self.dropped) {
            // The kernel's own buffer overran, so some part of this contact
            // is missing and every coordinate we hold might be stale. Let the
            // finger go rather than report a position we cannot vouch for, or
            // sit wedged in a press that never ends.
            if !LOGGED_DROP.swap(true, Ordering::Relaxed) {
                say!(
                    "libra2-launcher2: touch: the kernel reported SYN_DROPPED - its event \
                     buffer overran and events were thrown away. Releasing the current \
                     touch and resyncing. Said once."
                );
            }
            let was = (self.down, self.x, self.y);
            // The second contact goes with everything else, because the whole
            // point of a resync is that nothing held is trustworthy.
            let protocol_b = self.protocol_b;
            *self = Touch { protocol_b, ..Touch::default() };
            if let (true, Some(x), Some(y)) = was {
                out.push(Event::TouchUp { x, y });
            }
            return;
        }

        if !self.down {
            // Nothing is on the glass, so a release is only the other half of
            // a press we never accepted. Forget the whole contact; never
            // leave a pending press behind to fire under the next finger.
            if release {
                self.press = None;
                self.tracked = None;
                self.x = None;
                self.y = None;
                self.second = None;
                return;
            }
            let Some(via) = self.press else { return };
            let (Some(x), Some(y)) = (self.x, self.y) else {
                // A press with no coordinate yet. This is the fault that put
                // the very first tap of a session at raw (0,0): wait for the
                // hardware to say where, and complain if it never does.
                self.press_waited += 1;
                if self.press_waited == 8 && !LOGGED_PRESS_WITHOUT_POSITION.swap(true, Ordering::Relaxed)
                {
                    say!(
                        "libra2-launcher2: touch: {} said a finger landed but \
                         {} samples have gone by with no ABS_MT_POSITION_X/Y for it. \
                         Expected a coordinate in the same frame as the press. Holding \
                         the press rather than reporting a tap at 0,0. Said once.",
                        via.as_str(),
                        self.press_waited
                    );
                }
                return;
            };
            self.press = None;
            self.press_waited = 0;
            self.down = true;
            if !LOGGED_DOWN_PATH.swap(true, Ordering::Relaxed) {
                say!("libra2-launcher2: touch: fingers land via {}", via.as_str());
            }
            out.push(Event::TouchDown { x, y });
            return;
        }

        // A finger is down, so x and y are both known.
        let (Some(x), Some(y)) = (self.x, self.y) else { return };
        if release {
            self.down = false;
            self.press = None;
            self.tracked = None;
            self.x = None;
            self.y = None;
            self.second = None;
            out.push(Event::TouchUp { x, y });
            return;
        }
        if moved {
            out.push(Event::TouchMove { x, y });
        }
        // AND THE SPAN, BESIDE the move rather than instead of it.
        //
        // Both, because the two answer different questions and a caller that
        // wanted only one would have to reconstruct the other: the move is
        // where the tracked finger is, which is what a drag and a long press
        // are made of, and the span is how far apart two fingers are, which is
        // what a pinch is made of. A sample can be one, the other or both, and
        // the reader decides between them - it is the one that knows whether a
        // pinch is on at all (`pinch=` in reader.conf) and what is under the
        // fingers.
        if let Some(span) = self.span() {
            out.push(Event::Pinch { span });
        }
    }
}

/// `struct input_absinfo`: value, minimum, maximum, fuzz, flat, resolution.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

fn eviocgabs(abs: u32) -> libc::c_ulong {
    // _IOR('E', 0x40 + abs, struct input_absinfo)
    (2 << 30)
        | ((b'E' as libc::c_ulong) << 8)
        | ((0x40 + abs) as libc::c_ulong)
        | ((core::mem::size_of::<AbsInfo>() as libc::c_ulong) << 16)
}

fn eviocgbit(ev: u32, len: usize) -> libc::c_ulong {
    // _IOC(_IOC_READ, 'E', 0x20 + ev, len)
    (2 << 30) | ((b'E' as libc::c_ulong) << 8) | ((0x20 + ev) as libc::c_ulong) | ((len as libc::c_ulong) << 16)
}

fn eviocgname(len: usize) -> libc::c_ulong {
    // _IOC(_IOC_READ, 'E', 0x06, len)
    (2 << 30) | ((b'E' as libc::c_ulong) << 8) | 0x06 | ((len as libc::c_ulong) << 16)
}

/// Milliseconds on CLOCK_MONOTONIC, the one clock every record of a boot is
/// stamped against.
///
/// NOT THE WALL CLOCK, and the reason is the board. This tablet has no
/// battery-backed clock: a boot begins at whatever the last shutdown wrote,
/// and the clock jumps when the network answers, so two lines a minute apart
/// can be stamped an hour apart. CLOCK_MONOTONIC starts at the boot and only
/// goes forwards, which is what makes the boot capture
/// (`remarkable-touch-capture`) and the session's own journal lines
/// comparable at all: they are the same clock read by two processes.
///
/// It reads zero rather than refusing when the syscall fails, because a
/// diagnostic stamp is not a thing to end a session over, and a run of zeroes
/// in the record says plainly that the clock would not answer.
pub fn monotonic_ms() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes exactly the timespec it is given.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } != 0 {
        return 0;
    }
    ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
}

fn has_bit(bits: &[u8], bit: usize) -> bool {
    bits.get(bit / 8).is_some_and(|b| b & (1 << (bit % 8)) != 0)
}

/// What a node can do, so we can pick the right ones.
struct Caps {
    keys: [u8; 96],
    abs: [u8; 8],
}

fn caps(file: &File) -> Option<Caps> {
    let fd = file.as_raw_fd();
    let mut c = Caps { keys: [0; 96], abs: [0; 8] };
    // SAFETY: buffers are sized and passed with their own length.
    unsafe {
        libc::ioctl(fd, eviocgbit(EV_KEY as u32, c.keys.len()), c.keys.as_mut_ptr());
        libc::ioctl(fd, eviocgbit(EV_ABS as u32, c.abs.len()), c.abs.as_mut_ptr());
    }
    Some(c)
}

fn name_of(file: &File) -> String {
    let mut buf = [0u8; 128];
    // SAFETY: buffer is sized and passed with its own length.
    let n = unsafe { libc::ioctl(file.as_raw_fd(), eviocgname(buf.len()), buf.as_mut_ptr()) };
    if n <= 0 {
        return "unnamed".to_string();
    }
    let end = (n as usize).min(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim_end_matches('\0').trim().to_string()
}

// ------------------------------------------------- the touch node's silences
//
// THE FAULT THIS EXISTS FOR. On the reMarkable 2 the touch controller
// sometimes stops reporting for seconds at a time in the middle of use
// (docs/ports/remarkable-2.md, "The reader on the glass"): the finger is
// on the glass, the kernel node is open and healthy, and nothing at all
// comes off it. It is firmware noise blanking, below the driver, so
// there is nothing here to fix. What there is, is a reader who tapped
// and saw nothing happen and a journal that says nothing about it.
//
// So the node's own quiet is written down. One line, when the node
// speaks again, naming the silence and how long it lasted, so that a
// missed tap has an explanation beside it instead of being charged to
// the launcher, the display owner or the reader.
//
// AND ONLY WHEN THE NODE STOPPED MID-TOUCH. A journal line that fires on
// ordinary reading is worse than no line at all, so the quiet is charged
// only against a stroke the node never finished reporting. See the note
// above `Silence` for what the first version of this rule measured and
// why it could not tell the two apart.

/// How long a touch node may say nothing, with a touch still in flight,
/// before the quiet is worth a line.
///
/// Two seconds. A finger that rests between taps is not this fault and
/// must not fill the journal, and the blanking the record measured is
/// seconds rather than frames.
pub const SILENCE_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

// WHY THE GATE IS A TOUCH IN FLIGHT, AND NOT A RUN-UP (round 4 fix pass).
//
// Round 4 asked a different question: were the events BEFORE the quiet
// close together? A node mid-burst that stopped was the fault, a node
// that was idle anyway and stayed idle was a reader reading. It could
// not work, and it fired on ordinary reading.
//
// What this file counts are RAW `input_event` records. `poll` reads a
// batch and hands `feed` one record at a time, and one tap is never one
// record: ABS_MT_SLOT, ABS_MT_TRACKING_ID, ABS_MT_POSITION_X,
// ABS_MT_POSITION_Y, SYN_REPORT, then the lift and its own SYN_REPORT,
// all of them microseconds apart. So the gap between the last two
// records of ANY tap is a fraction of a millisecond, always inside any
// burst bound worth having, and every tap that followed more than two
// seconds of not touching passed the test. On a reader that is a line
// per page turn, in the session and in the reader both, each one saying
// a tap had been lost when none had.
//
// Counting SYN_REPORT boundaries instead does not fix it either: the gap
// between a tap's two samples is how long the finger was on the glass,
// which for a tap is a tenth of a second or less.
//
// What separates the two is whether the node went quiet WITH A TOUCH IN
// FLIGHT. A reader pausing between taps has lifted: `Touch` has emitted
// the TouchUp and holds neither a contact nor a pending press. A
// controller that blanked mid-stroke has not, because the events that
// would have ended the touch are the ones that never came. So the quiet
// is charged only when a contact was still on the glass as it began,
// which is the fault and is never a reader who is reading.

/// One touch node's quiet, measured against a clock that is passed in.
///
/// Pure, and deliberately so: the whole rule is two timestamps and the
/// node's contact state, and the tests at the foot of this file walk it
/// with an injected clock rather than by sleeping.
///
/// `armed` is what keeps this off every other board. The Kobo Libra 2 and
/// the reMarkable 1 have controllers that do not do this, and a line on
/// those boards would be noise in a journal that is read for other
/// reasons. It is armed from the profile, in `open_node`.
///
/// THE DISPLAY BEING AWAKE IS STRUCTURAL AND NOT A FLAG. Every session on
/// these boards drops its `Input` before it suspends and opens a fresh one
/// on the way back (`remarkable-session.rs`, the sleep branch), and so does
/// every hand-over to the reader or an app. A watcher therefore never
/// carries a timestamp from before a sleep, and the seconds a sleeping
/// panel spends silent can never be charged as one of these.
#[derive(Clone, Copy, Debug, Default)]
pub struct Silence {
    armed: bool,
    /// When this node last said anything at all.
    last: Option<std::time::Instant>,
}

impl Silence {
    /// A watcher that measures, for the board whose controller blanks.
    pub fn armed() -> Self {
        Silence { armed: true, last: None }
    }

    /// A watcher that measures nothing, for every other node and board.
    pub fn off() -> Self {
        Silence::default()
    }

    /// Note an event at `now`, and say how long the node had been quiet
    /// when the quiet before it was one worth a line.
    ///
    /// `in_flight` is this node's contact state as the quiet began: a touch
    /// that landed and never lifted, or a press still waiting for its first
    /// coordinate. See the note above for why it and not a run-up.
    ///
    /// AT MOST ONE LINE PER SILENCE, by construction: the answer is given
    /// on the event that ENDS the quiet, and that same call records the
    /// event, so the next one measures a gap of nothing. A SECOND blanking
    /// inside the same stroke is a second line, which is the point:
    /// repeated blanking is this fault at its worst and has to be
    /// countable rather than reported once and then swallowed.
    pub fn note(
        &mut self,
        now: std::time::Instant,
        in_flight: bool,
    ) -> Option<std::time::Duration> {
        let gap = self.last.map(|t| now.saturating_duration_since(t));
        self.last = Some(now);
        if !self.armed {
            return None;
        }
        // The first event this watcher ever sees has no gap behind it.
        let gap = gap?;
        if gap <= SILENCE_AFTER || !in_flight {
            return None;
        }
        Some(gap)
    }
}

/// One open node, with its own decode: two touchscreens would otherwise share
/// one finger between them.
struct Device {
    file: File,
    path: String,
    touch: bool,
    home: bool,
    home_down: bool,
    power_down: bool,
    pen: Option<pen::Pen>,
    pen_pump: Option<pen_pump::Pump>,
    pointer_owned: bool,
    /// This node carries the power key AND this process asked for it. Both
    /// halves: a launcher that opened the node by accident must still never
    /// act on what comes off it.
    power: bool,
    /// This node offers page-turner keys and is not the touchscreen. A remote
    /// is read by [`TURNER_KEYS`] and by nothing else, so the keys the device's
    /// own buttons use never reach it and cannot be shadowed by it.
    turner: bool,
    keyboard: bool,
    keyboard_dropped: bool,
    touch_state: Touch,
    /// This node's own quiet. Armed only on a touch node of the board whose
    /// controller blanks; see [`Silence`].
    silence: Silence,
    /// Logged once per device on a read error that is not "nothing waiting".
    read_error_logged: bool,
    /// Said once per device: the first key of this remote that turned a page,
    /// and which way. It is what a bench session greps for after plugging a
    /// turner in, and it is the only proof from outside the process that the
    /// mapping ran at all.
    turner_logged: bool,
    /// Said once per device: the first key of this remote that means nothing
    /// here. Once, because a remote with a media cluster on it can send a
    /// dozen of these a minute and a log full of them says less than one line.
    unknown_logged: bool,
}

impl Device {
    /// This node's own quiet, measured BEFORE the event now arriving is
    /// decoded, so the contact state it is gated on is the state the node
    /// went quiet in. Nothing on a node that is not a touchscreen.
    fn quiet_at(&mut self, now: std::time::Instant) -> Option<std::time::Duration> {
        if !self.touch {
            return None;
        }
        let in_flight = self.touch_state.in_flight();
        self.silence.note(now, in_flight)
    }
}

// ---------------------------------------------------------- the chord, round 20
//
// The two numbers behind [`Event::Screenshot`], here beside the page keys they
// are made of and beside round 9's second contact, for that round's reason:
// this file says what the hardware did, and the app decides what it meant.

/// How close together the two presses have to land to be one gesture.
///
/// A chord is both buttons pressed AT ONCE, and this is the whole difference
/// between that and a button added to a button already held. Both of those are
/// real things on this device: one page key held is the way out of a book and
/// the way to launch a focused tile (`long: true`, 800 ms), so a reader who is
/// holding one and reaches for the other half a second later is not asking for
/// a picture and must not get one.
///
/// 400 ms, which is loose enough for two thumbs that do not land in the same
/// millisecond and half of the long press that would otherwise be running.
pub const CHORD_JOIN_MS: u128 = 400;

/// How long both have to be held before the shot is taken.
///
/// ONE SECOND, and the brief's own word for why: holding two buttons for a
/// second is a deliberate act nobody performs by accident. It is measured from
/// the SECOND press, so the chord is a second of the two of them together
/// rather than a second of the first one plus whatever the other did.
pub const CHORD_HOLD_MS: u128 = 1_000;

/// Where the event nodes are, and what is watched for new ones.
const INPUT_DIR: &str = "/dev/input";

/// One inotify record's worth of news about [`INPUT_DIR`].
///
/// A type of its own so that the parse can be tested without a kernel: the
/// bytes are the kernel's `struct inotify_event`, and everything that can go
/// wrong with them - a truncated record, a name that is not an event node, a
/// mask that is neither of the two we asked for - goes wrong here.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NodeChange {
    /// A node was created, or its permissions changed after creation.
    Appeared(String),
    /// A node was removed.
    Gone(String),
}

/// `struct inotify_event` up to the name: wd, mask, cookie, len. 16 bytes on
/// every architecture, because all four are fixed-width.
const INOTIFY_HEADER: usize = 16;

/// What [`Input::node_changed`] did about one [`NodeChange`].
///
/// It exists for the tests and for nobody else: the caller on the device
/// discards it. Four answers rather than a bool because the three ways nothing
/// happened are three different facts, and a test that could not tell "already
/// open" from "would not open" would pass on the bug where a node is opened
/// twice and every key press arrives in duplicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decided {
    /// This process already had that path open.
    AlreadyOpen,
    /// A path nothing had open: true when it was opened, false when the node
    /// offered nothing this reads or could not be opened at all.
    Opened(bool),
    /// A node that was open has gone and was dropped.
    Dropped,
    /// A removal for a path nothing had open.
    NotOurs,
}

/// Read one buffer of inotify records into the changes they announce.
///
/// Records that are neither a create, an attribute change nor a delete are
/// dropped, and so is anything not called `event*`: `/dev/input` also holds
/// `mice`, `mouse0` and the `by-path` directory, and none of them is a node
/// this reads. A truncated tail is dropped rather than guessed at.
fn read_changes(buf: &[u8]) -> Vec<NodeChange> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + INOTIFY_HEADER <= buf.len() {
        let mask = u32::from_ne_bytes([buf[at + 4], buf[at + 5], buf[at + 6], buf[at + 7]]);
        let len = u32::from_ne_bytes([
            buf[at + 12],
            buf[at + 13],
            buf[at + 14],
            buf[at + 15],
        ]) as usize;
        let start = at + INOTIFY_HEADER;
        let Some(end) = start.checked_add(len).filter(|e| *e <= buf.len()) else { break };
        // The kernel pads the name with NULs to the record's alignment, so
        // the string is whatever comes before the first one.
        let name_bytes = &buf[start..end];
        let name_end = name_bytes.iter().position(|b| *b == 0).unwrap_or(name_bytes.len());
        let name = String::from_utf8_lossy(&name_bytes[..name_end]).into_owned();
        at = end;
        if !name.starts_with("event") {
            continue;
        }
        let path = format!("{INPUT_DIR}/{name}");
        if mask & (libc::IN_CREATE | libc::IN_ATTRIB) != 0 {
            out.push(NodeChange::Appeared(path));
        } else if mask & libc::IN_DELETE != 0 {
            out.push(NodeChange::Gone(path));
        }
    }
    out
}

/// Is this node one of the board's own system keys?
///
/// `wants_home` is the board's Home-button capability. A board that has
/// one requires both keys on the node, which is what stops a USB
/// keyboard standing in for the case buttons; a board that has none
/// keeps the power key alone.
fn is_system_key(power: bool, home: bool, wants_home: bool) -> bool {
    power && (home || !wants_home)
}

/// The path of the node that reports touch, by capability and never by number.
///
/// THE SAME TEST [`open_node`] MAKES, and it is here so that a program which
/// is not this decoder can be told where the touchscreen is: the boot capture
/// (`remarkable-touch-capture`) opens the node itself, before the session has
/// opened anything, and it must be the node the session will later read or
/// the two records are of different hardware.
///
/// It opens each node to ask and closes it again, which is what
/// `open_watching` does a moment later; neither takes an EVIOCGRAB, so the
/// look costs nothing and changes nothing. `None` means no node under
/// /dev/input advertises ABS_MT_POSITION_X, which `open_watching` says out
/// loud on its own account.
pub fn touch_node_path() -> Option<String> {
    let mut paths: Vec<_> = std::fs::read_dir("/dev/input")
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("event"))
        })
        .collect();
    paths.sort();
    paths.into_iter().find(|path| {
        File::open(path)
            .ok()
            .and_then(|f| caps(&f))
            .is_some_and(|c| has_bit(&c.abs, ABS_MT_POSITION_X as usize))
    })
    .map(|path| path.display().to_string())
}

/// Open one event node and decide what it is, or leave it alone.
///
/// SPLIT OUT IN ROUND 34a, and it is the same code the startup walk always ran:
/// a node that appears while the launcher is up has to be judged by exactly the
/// rule the ones found at startup were judged by, and two copies of that rule
/// would be two answers to "is this the power key".
fn open_node(path: &str, watch: Watch) -> Option<Device> {
    let f = File::open(path).ok()?;
    let c = caps(&f)?;
    let keys = has_bit(&c.keys, KEY_PAGEUP as usize) || has_bit(&c.keys, KEY_PAGEDOWN as usize);
    let touch = has_bit(&c.abs, ABS_MT_POSITION_X as usize);
    let keyboard = watch == Watch::WithKeyboard && !touch
        && [30, 44, 28].iter().all(|code| has_bit(&c.keys, *code));
    let pen = if crate::platform::capabilities().pen
        && has_bit(&c.keys, 320) && has_bit(&c.abs, 0) && has_bit(&c.abs, 1) {
        let mut axes = [AbsInfo::default(); 2];
        for (axis, info) in axes.iter_mut().enumerate() {
            // SAFETY: info has the input_absinfo layout declared by this ioctl.
            let ok = unsafe { libc::ioctl(f.as_raw_fd(), eviocgabs(axis as u32), info) };
            if ok < 0 { return None; }
        }
        Some(pen::Pen::new(axes, crate::platform::current().map_or(
            crate::platform::PenTransform::NONE, |p| p.input.pen)))
    } else { None };
    let home = crate::platform::capabilities().home_button
        && name_of(&f) == "gpio-keys"
        && has_bit(&c.keys, KEY_HOME as usize);
    // BY CAPABILITY AND NEVER BY NODE NUMBER, which is the contract's
    // own rule and the reason this file has never named an eventN.
    let power = matches!(watch, Watch::WithPower | Watch::WithMedia)
        && has_bit(&c.keys, KEY_POWER as usize)
        // Not the touchscreen, whose BTN_TOUCH lives in the same
        // bitmap: a node that reports positions is not the power key
        // however many key bits it advertises.
        && !touch;
    // A PAGE TURNER, which is any node offering one of the keys in
    // [`TURNER_KEYS`] and not being the touchscreen. It is a wide test on
    // purpose: a clip-on remote enumerates as an ordinary HID keyboard and
    // there is nothing in its capabilities that says "remote". A keyboard
    // somebody pairs for typing therefore also turns pages, which is what
    // KOReader does and what a reader would expect from an arrow key.
    let turner = !touch
        && (TURNER_KEYS
            .iter()
            .any(|(code, _, _)| has_bit(&c.keys, *code as usize))
            || (watch == Watch::WithMedia
                && [164, 200, 207, 119, 201, 128, 166, 163, 165, 115, 114, 113]
                    .iter()
                    .any(|code| has_bit(&c.keys, *code))));
    if !keys && !touch && !power && !turner && !home && !keyboard && pen.is_none() {
        return None;
    }

    if touch {
        // What this panel actually speaks, said at startup, so nobody
        // has to reason about a dead touchscreen from symptoms.
        let btn = has_bit(&c.keys, BTN_TOUCH as usize);
        let track = has_bit(&c.abs, ABS_MT_TRACKING_ID as usize);
        let slot = has_bit(&c.abs, ABS_MT_SLOT as usize);
        say!(
            "libra2-launcher2: touch {} \"{}\": BTN_TOUCH {}, ABS_MT_TRACKING_ID {}, \
             ABS_MT_SLOT {} - protocol {}",
            path,
            name_of(&f),
            if btn { "yes" } else { "no" },
            if track { "yes" } else { "no" },
            if slot { "yes" } else { "no" },
            if slot { "B" } else { "A" },
        );
        if !btn && !track {
            say!(
                "libra2-launcher2: touch {path}: expected BTN_TOUCH (330) or \
                 ABS_MT_TRACKING_ID (57) so a press can be told from a hover; \
                 found neither. This node will report positions and never a tap."
            );
        }
    }
    if keys {
        say!("libra2-launcher2: page keys {} \"{}\"", path, name_of(&f));
    }
    if power {
        say!(
            "libra2-launcher2: power key {} \"{}\": this process holds the daemon's \
             inhibitor hook, so the short push is its own while it does",
            path,
            name_of(&f)
        );
    }
    if keyboard {
        say!("libra2-input: keyboard {} {:?}", path, name_of(&f));
    }
    if turner && !keys && !keyboard {
        // Not for a node that already carries this device's own page keys:
        // that one is the hardware, it has its own line above, and calling it
        // a page turner as well would be two names for one thing.
        say!(
            "libra2-launcher2: page turner {} \"{}\": read as a remote, on \
             KOReader's key set",
            path,
            name_of(&f)
        );
    }

    // SAFETY: setting O_NONBLOCK on a node we just opened.
    unsafe {
        let fd = f.as_raw_fd();
        let fl = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
    }
    let mut touch_state=Touch {
        protocol_b: has_bit(&c.abs, ABS_MT_SLOT as usize), ..Touch::default()
    };
    if touch { touch_state.seed_from_device(f.as_raw_fd()); }
    let pen_pump = if pen.is_some() { Some(pen_pump::Pump::open(f.try_clone().ok()?).ok()?) } else { None };
    Some(Device {
        file: f,
        path: path.to_string(),
        touch,
        home,
        home_down: false, power_down: false,
        pen,
        pen_pump,
        pointer_owned: false,
        power,
        turner,
        keyboard,
        keyboard_dropped: false,
        touch_state,
        // ARMED FROM THE PROFILE, and on a touch node only. The pen's own
        // node goes quiet whenever the pen is not near the glass, which is
        // most of the time and is not a fault.
        silence: if touch && matches!(crate::platform::current().map(|p| p.id),
            Some(crate::platform::DeviceId::Remarkable2)) { Silence::armed() } else { Silence::off() },
        read_error_logged: false,
        turner_logged: false,
        unknown_logged: false,
    })
}

/// The inotify watch on [`INPUT_DIR`], or nothing and a reason.
///
/// IN_ATTRIB is asked for beside IN_CREATE because devtmpfs creates the node
/// first and sets its mode afterwards: a create we lost the race with opens
/// nothing, and the mode change is the second chance. Opening a node that is
/// already open is refused by the caller, so a second announcement of the same
/// node costs nothing.
///
/// A system with no inotify at all is not fatal here and must not be: the
/// nodes present at startup are open either way, and what is lost is a remote
/// that arrives later. It is said out loud rather than passed over.
fn open_hotplug() -> Option<File> {
    // SAFETY: inotify_init1 takes flags and returns a descriptor or -1.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        say!(
            "libra2-launcher2: input: inotify_init1 failed: {}. A device that connects \
             from now on will not be read until this program is restarted.",
            std::io::Error::last_os_error()
        );
        return None;
    }
    // SAFETY: fd is ours and is not used through any other owner.
    let file = unsafe { <File as std::os::unix::io::FromRawFd>::from_raw_fd(fd) };
    let Ok(dir) = std::ffi::CString::new(INPUT_DIR) else { return None };
    // SAFETY: fd is open and dir is a NUL-terminated path that outlives the call.
    let wd = unsafe {
        libc::inotify_add_watch(fd, dir.as_ptr(), libc::IN_CREATE | libc::IN_ATTRIB | libc::IN_DELETE)
    };
    if wd < 0 {
        say!(
            "libra2-launcher2: input: cannot watch {INPUT_DIR}: {}. A device that connects \
             from now on will not be read until this program is restarted.",
            std::io::Error::last_os_error()
        );
        return None;
    }
    Some(file)
}

pub struct Input {
    pen_block_until: Option<std::time::Instant>,
    media: Vec<MediaKey>,
    keyboard_events: Vec<KeyboardEvent>,
    devices: Vec<Device>,
    /// Axis ranges read off the node itself rather than assumed. The tree says
    /// they match the fb's 1680x1264 (DEVIATIONS 5858), but a value read is
    /// worth more than a value remembered.
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
    /// When each page key went down, for the long-press classification and,
    /// since round 20, for the chord.
    up_at: Option<std::time::Instant>,
    down_at: Option<std::time::Instant>,
    /// THE SWALLOW, and it is one flag per key rather than one for the pair.
    ///
    /// Set on both when the chord fires, taken by that key's own release. Per
    /// key because the two are let go one at a time and each release has to
    /// know whether ITS press has already been spent: a shared flag cleared by
    /// the first release would let the second key turn a page on the way up.
    up_taken: bool,
    down_taken: bool,
    /// Which nodes this process is allowed to act on.
    ///
    /// KEPT since round 34a, and it is hotplug that makes it a field rather
    /// than an argument: a node that appears an hour after startup has to be
    /// judged by the same rule as the ones that were there at the beginning,
    /// and the only place that rule lives is [`Watch`].
    watch: Watch,
    /// The inotify watch on [`INPUT_DIR`], or `None` on a system where one
    /// could not be made.
    ///
    /// ROUND 34a, AND THE WHOLE OF WHY A PAGE TURNER WORKS. `/dev/input` was
    /// read once, at startup, so a remote that connected mid-session landed on
    /// an event node nobody had open: the kernel delivered its key presses to
    /// a device nothing was reading, and from the front of the glass the
    /// remote was simply dead. The descriptor joins the array [`Input::wait`]
    /// already builds, so a node appearing wakes the loop exactly as a finger
    /// does.
    hotplug: Option<File>,
    /// The first raw `input_event` record this Input ever read, and the
    /// CLOCK_MONOTONIC millisecond it was read at.
    ///
    /// ROUND 6, AND IT IS A DIAGNOSTIC AND NOTHING ELSE. An evdev client sees
    /// only what arrived after its own open, and this session opens the touch
    /// node twice (`remarkable-session.rs`), so the question the bench asked -
    /// where did the first two taps of a boot go - needs the moment this
    /// client's stream actually began carrying records, beside the moment the
    /// boot capture's did. It is taken once and never again: the cost is one
    /// `is_none` per record read.
    first_raw: Option<(u64, u16, u16, i32)>,
}

impl Input {
    pub fn take_keyboard_events(&mut self) -> Vec<KeyboardEvent> {
        std::mem::take(&mut self.keyboard_events)
    }

    pub fn keyboard_connected(&self) -> bool {
        self.devices.iter().any(|d| d.keyboard && !d.read_error_logged)
    }
    pub fn take_media_keys(&mut self) -> Vec<MediaKey> {
        std::mem::take(&mut self.media)
    }

    /// Open every node that offers page keys or touch, and nothing else.
    pub fn open() -> std::io::Result<Self> {
        Input::open_watching(Watch::PagesAndTouch)
    }

    /// An `Input` over a given set of nodes and nothing else.
    ///
    /// No inotify watch and no axis ranges: [`Input::open_watching`] builds the
    /// real one on top of this, and the tests at the foot of this file build
    /// the ones with no hardware behind them. It exists so that a field added
    /// here is added in one place rather than in five struct literals.
    fn over(devices: Vec<Device>, watch: Watch) -> Input {
        Input {
            pen_block_until: None,
            media: Vec::new(),
            keyboard_events: Vec::new(),
            devices,
            x_min: 0,
            x_max: 0,
            y_min: 0,
            y_max: 0,
            up_at: None,
            down_at: None,
            up_taken: false,
            down_taken: false,
            watch,
            hotplug: None,
            first_raw: None,
        }
    }

    /// The first raw record this Input read, if it has read one.
    ///
    /// `(monotonic ms, type, code, value)`. The session prints it once, so
    /// that a journal and a boot capture can be read against each other
    /// without either of them being trusted about the other.
    pub fn first_raw(&self) -> Option<(u64, u16, u16, i32)> {
        self.first_raw
    }

    /// The same, with the power key as well when the caller has earned it.
    ///
    /// See [`Watch`]. Opening the node is harmless whoever does it - neither
    /// this nor `libra2-powerd` nor `S46libra2-powerkey` takes an EVIOCGRAB,
    /// so the kernel hands each opener its own copy of every event - and what
    /// is being decided here is whether this process is ALLOWED TO ACT on one.
    pub fn open_watching(watch: Watch) -> std::io::Result<Self> {
        let mut devices = Vec::new();
        let entries = std::fs::read_dir("/dev/input")?;
        let mut paths: Vec<_> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("event"))
            })
            .collect();
        paths.sort();

        for p in paths {
            if let Some(d) = open_node(&p.display().to_string(), watch) {
                devices.push(d);
            }
        }

        if !devices.iter().any(|d| d.touch) {
            say!(
                "libra2-launcher2: no node under /dev/input advertises ABS_MT_POSITION_X \
                 (53). Expected one touchscreen; found none. The page keys are the only \
                 way in."
            );
        }

        let mut me = Input::over(devices, watch);
        me.hotplug = open_hotplug();
        me.read_abs_ranges();
        Ok(me)
    }

    /// Keep only built-in system keys while a child app owns touch and pen.
    /// These fixed device nodes do not require remote-device hotplug watches.
    ///
    /// WHICH KEYS DEPENDS ON THE BOARD, and on one fact of it: whether
    /// it has a Home button. The reMarkable 1 has gpio-keys carrying
    /// both Home and power on one node, and requiring both is what keeps
    /// a USB keyboard from standing in for the case buttons. The
    /// reMarkable 2 has one key on the whole device, the power button on
    /// the snvs node, and no gpio-keys at all: a board with no Home
    /// button therefore keeps the power key alone, by capability and
    /// never by node number.
    pub fn open_system_keys() -> std::io::Result<Self> {
        let mut input=Self::open_watching(Watch::WithPower)?;
        let wants_home = crate::platform::capabilities().home_button;
        input.devices.retain(|device|is_system_key(device.power, device.home, wants_home));
        input.hotplug=None;
        if input.devices.is_empty() {
            let missing = if wants_home { "No built-in Home/power keys" } else { "No built-in power key" };
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, missing));
        }
        Ok(input)
    }

    /// Keep only the touchscreen, for a caller that wants to know a
    /// finger has landed and nothing else.
    ///
    /// THE SESSION OPENS THIS BESIDE THE CHILD THAT OWNS THE PANEL, and
    /// that is allowed because nothing here takes an `EVIOCGRAB`: the
    /// kernel hands every opener of an evdev node its own copy of every
    /// event, so the reader still gets every finger it would have got
    /// and the session gets the same ones. What the session does with
    /// them is take the clock (`libra2-ui/src/display.rs`,
    /// `Server::hold_for_touch`) and nothing else: it draws nothing,
    /// dispatches nothing and answers nothing, so the child remains the
    /// only thing that decides what a tap means.
    ///
    /// No hotplug watch, for [`Input::open_system_keys`]'s reason: these
    /// are built-in nodes and a remote that appears has no business
    /// raising this board's clock.
    pub fn open_touch_only() -> std::io::Result<Self> {
        let mut input = Self::open_watching(Watch::PagesAndTouch)?;
        input.devices.retain(|device| device.touch);
        input.hotplug = None;
        if input.devices.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no node under /dev/input advertises a touchscreen",
            ));
        }
        Ok(input)
    }

    /// The descriptors this Input reads from, for a caller that runs its
    /// own `poll` rather than [`Input::wait`].
    ///
    /// The session's child loop already carries a descriptor set it
    /// builds itself - the signal pipe, the inotify watch, the power
    /// request and the display owner's sockets - so the touch node joins
    /// that set rather than the loop growing a second wait.
    pub fn poll_fds(&self) -> Vec<std::os::unix::io::RawFd> {
        self.devices
            .iter()
            .map(|d| d.pen_pump.as_ref().map_or_else(|| d.file.as_raw_fd(), |p| p.fd()))
            .collect()
    }

    /// [`Input::poll_fds`] with each descriptor marked as an input device or
    /// not, for [`Input::wait_marked`] and `wakelock::wait`: a device node is
    /// input, a pen pump's pipe is not (the pump holds the pen's lock itself).
    pub fn poll_fds_marked(&self) -> Vec<(std::os::unix::io::RawFd, crate::wakelock::Mark)> {
        self.devices
            .iter()
            .map(|d| match d.pen_pump.as_ref() {
                Some(p) => (p.fd(), crate::wakelock::Mark::Idle),
                None => (d.file.as_raw_fd(), crate::wakelock::Mark::Input),
            })
            .collect()
    }

    pub fn found(&self) -> usize {
        self.devices.len()
    }

    fn read_abs_ranges(&mut self) {
        for d in &self.devices {
            if !d.touch {
                continue;
            }
            let mut ax = AbsInfo::default();
            let mut ay = AbsInfo::default();
            // SAFETY: both are repr(C) and sized as the ioctl declares.
            unsafe {
                libc::ioctl(d.file.as_raw_fd(), eviocgabs(ABS_MT_POSITION_X as u32), &mut ax);
                libc::ioctl(d.file.as_raw_fd(), eviocgabs(ABS_MT_POSITION_Y as u32), &mut ay);
            }
            if ax.maximum > ax.minimum && ay.maximum > ay.minimum {
                self.x_min = ax.minimum;
                self.x_max = ax.maximum;
                self.y_min = ay.minimum;
                self.y_max = ay.maximum;
                return;
            }
            say!(
                "libra2-launcher2: touch {}: EVIOCGABS gave x {}..{} y {}..{}, which is no \
                 range at all. Expected the panel's own axis limits.",
                d.path, ax.minimum, ax.maximum, ay.minimum, ay.maximum
            );
        }
    }

    /// Drain whatever is waiting. Never blocks.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        let mut buf = [0u8; EVENT_SIZE * 32];

        // WHAT /dev/input LOOKS LIKE NOW, BEFORE WHAT IS ON IT. A node that
        // has just appeared is read in this same pass rather than in the next
        // one, and a node that has gone is dropped before anything tries to
        // read from it.
        self.hotplug_poll();

        for i in 0..self.devices.len() {
            if let Some(pump) = self.devices[i].pen_pump.as_mut() {
                let events = pump.drain();
                for (kind, code, value) in events { self.feed(i, kind, code, value, &mut out); }
                continue;
            }
            loop {
                let n = match self.devices[i].file.read(&mut buf) {
                    Ok(n) if n >= EVENT_SIZE => n,
                    Ok(_) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        // WouldBlock is the whole point of O_NONBLOCK and
                        // means "nothing waiting". Anything else is a node
                        // going away under us, and has to be said out loud.
                        if e.kind() != std::io::ErrorKind::WouldBlock
                            && !self.devices[i].read_error_logged
                        {
                            if self.devices[i].keyboard {
                                self.keyboard_events.push(KeyboardEvent::Reset { device: self.devices[i].path.clone() });
                            }
                            self.devices[i].read_error_logged = true;
                            say!(
                                "libra2-launcher2: input {}: read failed: {e}. Said once \
                                 for this node.",
                                self.devices[i].path
                            );
                        }
                        break;
                    }
                };
                for chunk in buf[..n].chunks_exact(EVENT_SIZE) {
                    // SAFETY: chunk is exactly one event's worth of bytes and
                    // InputEvent is repr(C) with no padding requirements above
                    // its alignment, which the buffer satisfies.
                    let ev: InputEvent =
                        unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const InputEvent) };
                    if self.first_raw.is_none() {
                        self.first_raw =
                            Some((monotonic_ms(), ev.type_, ev.code, ev.value));
                    }
                    self.feed(i, ev.type_, ev.code, ev.value, &mut out);
                }
                if n < buf.len() {
                    break;
                }
            }
        }
        // AND THE CHORD, which is the one event this file emits with no byte
        // behind it. Both buttons held is a hardware state that stops sending
        // events the moment the second one is down, so the second of holding
        // has to be noticed rather than received. `wait` below is what makes
        // sure this call happens while the buttons are still down instead of
        // whenever the next finger lands.
        // A disconnected keyboard fd can remain poll-readable with EIO.
        // Drop it after this drain rather than spinning until inotify catches up.
        self.devices.retain(|d| !d.keyboard || !d.read_error_logged);
        self.chord_at(std::time::Instant::now(), &mut out);
        out
    }

    /// Drain the inotify descriptor and act on what it says.
    ///
    /// Never blocks and never fails the caller. A read error that is not
    /// "nothing waiting" ends the watch: the descriptor is dropped and the
    /// reason is said out loud, because a watch that is silently returning
    /// errors is a page turner that silently does not work.
    fn hotplug_poll(&mut self) {
        let mut buf = [0u8; 4096];
        loop {
            let Some(f) = self.hotplug.as_mut() else { return };
            let n = match f.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return,
                Err(e) => {
                    self.hotplug = None;
                    say!(
                        "libra2-launcher2: input: the watch on {INPUT_DIR} failed: {e}. A \
                         device that connects from now on will not be read until this \
                         program is restarted."
                    );
                    return;
                }
            };
            for change in read_changes(&buf[..n]) {
                self.node_changed(change);
            }
            if n < buf.len() {
                return;
            }
        }
    }

    /// One node has appeared or gone. The whole of the bookkeeping.
    ///
    /// Opening a node already open is refused rather than doubled: IN_ATTRIB
    /// arrives after IN_CREATE for the same node, and a second `Device` on the
    /// same path would deliver every press twice.
    ///
    /// It returns what it decided so the tests can walk every arm on a machine
    /// with no `/dev/input` in it at all. [`Input::hotplug_poll`] throws the
    /// answer away, which is the point: nothing on the device branches on it.
    fn node_changed(&mut self, change: NodeChange) -> Decided {
        match change {
            NodeChange::Appeared(path) => {
                if self.devices.iter().any(|d| d.path == path) {
                    return Decided::AlreadyOpen;
                }
                let watch = self.watch;
                let Some(d) = open_node(&path, watch) else { return Decided::Opened(false) };
                let touch = d.touch;
                self.devices.push(d);
                if touch {
                    // A touchscreen arriving late brings its own axis range
                    // with it, and a scale read off the wrong node puts every
                    // tap in the wrong place.
                    self.read_abs_ranges();
                }
                Decided::Opened(true)
            }
            NodeChange::Gone(path) => {
                if self.devices.iter().any(|d| d.path == path && d.keyboard) {
                    self.keyboard_events.push(KeyboardEvent::Reset { device: path.clone() });
                }
                let before = self.devices.len();
                self.devices.retain(|d| d.path != path);
                if self.devices.len() == before {
                    return Decided::NotOurs;
                }
                say!("libra2-launcher2: input {path} has gone, and is no longer read");
                Decided::Dropped
            }
        }
    }

    /// The page keys here, the touch decode in `Touch`. Split out so poll()
    /// reads as what it is: bytes in, events out.
    fn feed(&mut self, dev: usize, type_: u16, code: u16, value: i32, out: &mut Vec<Event>) {
        self.feed_at(dev, type_, code, value, std::time::Instant::now(), out)
    }

    /// The same, with the clock passed in.
    ///
    /// The long press and the chord are both measured against it, and both are
    /// the kind of rule that is easy to get wrong by a hundred milliseconds and
    /// impossible to see going wrong on a device. `Inhibit` takes `now` for the
    /// same reason and the tests at the foot of this file walk both.
    fn feed_at(
        &mut self,
        dev: usize,
        type_: u16,
        code: u16,
        value: i32,
        now: std::time::Instant,
        out: &mut Vec<Event>,
    ) {
        if self.devices.get(dev).is_some_and(|d| d.keyboard) {
            let d = &mut self.devices[dev];
            if type_ == EV_SYN && code == SYN_DROPPED {
                d.keyboard_dropped = true;
                self.keyboard_events.push(KeyboardEvent::Reset { device: d.path.clone() });
            } else if d.keyboard_dropped {
                if type_ == EV_SYN && code == SYN_REPORT { d.keyboard_dropped = false; }
            } else if type_ == EV_KEY && (0..=2).contains(&value) {
                self.keyboard_events.push(KeyboardEvent::Key { device: d.path.clone(), code, value });
            }
            return;
        }
        // THE NODE'S OWN QUIET, BEFORE ANY OF THE DECODE. Timed on the raw
        // record, because a blanking that swallowed the rest of a stroke
        // produces no decoded event to hang a timestamp off; gated on the
        // contact state as it stood when the node stopped, because that is
        // the only thing that tells this fault from a reader who paused
        // between taps. See [`Silence`] and `Touch::in_flight`.
        if let Some(quiet) = self.devices.get_mut(dev).and_then(|d| d.quiet_at(now)) {
            say!(
                "libra2-launcher2: input {}: the touch node had a touch in flight and then \
                 said nothing for {} ms. The rest of that touch, its lift included, did not \
                 reach this process.",
                self.devices[dev].path,
                quiet.as_millis()
            );
        }
        if self.devices.get(dev).is_some_and(|d| d.touch || d.pen.is_some()) {
            let mut decoded = Vec::new();
            let range = [self.x_min, self.x_max, self.y_min, self.y_max];
            if let Some(pen) = self.devices[dev].pen.as_mut() {
                let was_near = pen.near;
                pen.feed(type_, code, value, range, &mut decoded);
                if was_near || pen.near {
                    // Nodes are drained separately. A palm report may still be
                    // queued when the pen's out-of-range report has been read.
                    self.pen_block_until = Some(now + std::time::Duration::from_millis(500));
                }
            } else {
                self.devices[dev].touch_state.feed(type_, code, value, &mut decoded);
            }
            for event in decoded {
                match event {
                    Event::TouchDown { .. } => {
                        let busy = self.devices.iter().any(|d| d.pointer_owned);
                        let pen_near = self.devices[dev].pen.is_none()
                            && (self.pen_block_until.is_some_and(|until| now < until)
                                || self.devices.iter().any(|d| d.pen.as_ref().is_some_and(|p| p.near)));
                        if !busy && !pen_near {
                            self.devices[dev].pointer_owned = true;
                            out.push(event);
                        }
                    }
                    Event::TouchUp { .. } => {
                        if std::mem::take(&mut self.devices[dev].pointer_owned) { out.push(event); }
                    }
                    _ if self.devices[dev].pointer_owned => out.push(event),
                    _ => (),
                }
            }
            return;
        }
        match (type_, code) {
            (EV_KEY, KEY_HOME) if self.devices[dev].home => {
                let down = &mut self.devices[dev].home_down;
                if value == 1 { *down = true; }
                if value == 0 && std::mem::take(down) { out.push(Event::Home); }
            }
            (EV_KEY, KEY_PAGEUP) => {
                if value == 1 {
                    self.up_at = Some(now);
                    self.up_taken = false;
                } else if value == 0 {
                    // THE CHORD IS ASKED FIRST. A release that arrives after
                    // the hold is up completes the chord rather than ending
                    // it: the poll that carries this byte may be the first one
                    // since the second was up, and a page must not turn under
                    // a picture that has been earned.
                    self.chord_at(now, out);
                    let held = self.up_at.take();
                    if std::mem::take(&mut self.up_taken) {
                        return;
                    }
                    let long = held
                        .is_some_and(|t| now.saturating_duration_since(t).as_millis() >= 800);
                    out.push(Event::PageUp { long });
                }
            }
            (EV_KEY, KEY_PAGEDOWN) => {
                if value == 1 {
                    self.down_at = Some(now);
                    self.down_taken = false;
                } else if value == 0 {
                    self.chord_at(now, out);
                    let held = self.down_at.take();
                    if std::mem::take(&mut self.down_taken) {
                        return;
                    }
                    let long = held
                        .is_some_and(|t| now.saturating_duration_since(t).as_millis() >= 800);
                    out.push(Event::PageDown { long });
                }
            }
            // THE POWER KEY, and only from a node this process asked for.
            //
            // Classified on the RELEASE, which is what makes it a press
            // somebody finished making rather than a button being held. The
            // PMIC does the classifying on this hardware (DEVIATIONS 382,
            // patch 0031): a short push arrives here as KEY_POWER and a mid
            // push arrives as KEY_POWER2 on the same node, so there is no hold
            // to measure and nothing here measures one.
            (EV_KEY, KEY_POWER) => {
                let device = &mut self.devices[dev];
                if value == 1 { device.power_down = true; }
                if value == 0 {
                    let pressed = std::mem::take(&mut device.power_down);
                    // reMarkable wakes on key-down, before fresh input is opened.
                    // Its unmatched wake release must not request another sleep.
                    // Kobo keeps its PMIC-classified release-only behaviour.
                    if device.power && (!device.home || pressed) { out.push(Event::Power); }
                }
            }
            // The mid push. It is a POWER OFF and it belongs to
            // S46libra2-powerkey, which has watched this node since boot and
            // does not need help. Named so that it is visibly ignored rather
            // than invisibly unhandled.
            (EV_KEY, KEY_POWER2) => {}
            // A PAGE TURNER, and only from a node that offers one of its keys.
            // Everything above wins over this: the device's own buttons, the
            // power key and the mid push are all decided before a remote gets
            // a look, so a remote can never shadow the hardware.
            (EV_KEY, code) if self.devices[dev].turner => {
                self.turner_key(dev, code, value, out)
            }
            _ => self.devices[dev].touch_state.feed(type_, code, value, out),
        }
    }

    /// One key off a page turner.
    ///
    /// ON THE PRESS, AND ONLY ON THE PRESS. The device's own buttons classify
    /// on the release because they have a long press to measure - one held key
    /// is the way out of a book and the way to launch a focused tile - and a
    /// clip-on remote has neither of those gestures. Value 2 is autorepeat, a
    /// button still held: it is dropped, because a held button that paged as
    /// fast as the kernel repeats would be a book flicking past on a panel
    /// that takes a third of a second to draw.
    ///
    /// WHAT COMES OUT IS [`Event::PageUp`] AND [`Event::PageDown`], which is
    /// the whole reason nothing else in this tree changes for page turners:
    /// the reader turns the page on those two and honours its own BUTTON
    /// CONTROLS row while it does, and the launcher moves its focus ring by
    /// them. A remote is this device's own buttons arriving from somewhere
    /// else, and that is exactly what it should be.
    ///
    /// `long` is always false. A turner has no long press in this round, so
    /// holding one of its buttons cannot leave a book by accident.
    fn turner_key(&mut self, dev: usize, code: u16, value: i32, out: &mut Vec<Event>) {
        if value != 1 {
            return;
        }
        if self.watch == Watch::WithMedia {
            if let Some(key) = media_key(code) {
                self.media.push(key);
                return;
            }
        }
        let Some((dir, name)) = turner(code) else {
            if !self.devices[dev].unknown_logged {
                self.devices[dev].unknown_logged = true;
                say!(
                    "libra2-launcher2: page turner {}: key code {} is not one this reads, \
                     and is ignored. KOReader's set is the volume pair, the arrows, page \
                     up and down, space and enter. Said once for this device.",
                    self.devices[dev].path,
                    code
                );
            }
            return;
        };
        if !self.devices[dev].turner_logged {
            self.devices[dev].turner_logged = true;
            say!(
                "libra2-launcher2: page turner {}: {} turns the page {}. Said once for \
                 this device.",
                self.devices[dev].path,
                name,
                dir.word()
            );
        }
        out.push(match dir {
            Turn::Back => Event::PageUp { long: false },
            Turn::Forward => Event::PageDown { long: false },
        });
    }

    /// Both page buttons, held together: the whole rule, in one place.
    ///
    /// Called at every release of a page key and once at the end of every
    /// [`Input::poll`], because a chord completes while nothing is arriving.
    /// It emits at most one [`Event::Screenshot`] per pair of presses: the two
    /// flags it sets are what the releases read, and they are cleared by the
    /// next press of that key rather than by the chord, so a button pressed
    /// again after a shot is an ordinary press again.
    ///
    /// THREE THINGS HAVE TO BE TRUE and each of them is a way the gesture is
    /// told from something else:
    ///
    /// 1. Both buttons are down. One is a page turn, whatever it is doing.
    /// 2. The second landed within [`CHORD_JOIN_MS`] of the first. Later than
    ///    that and the reader is holding one button and has pressed another,
    ///    which is two presses and possibly a long press.
    /// 3. [`CHORD_HOLD_MS`] has passed since the SECOND one landed.
    ///
    /// Nothing here forgets a press. A chord that never completes leaves
    /// `up_at` and `down_at` exactly as it found them, so both buttons are
    /// still on their way to being the ordinary presses they were.
    fn chord_at(&mut self, now: std::time::Instant, out: &mut Vec<Event>) {
        let Some(left) = self.chord_left(now) else { return };
        if left > 0 {
            return;
        }
        self.up_taken = true;
        self.down_taken = true;
        say!(
            "libra2-launcher2: both page buttons held for {} ms: a screenshot, and neither \
             press turns anything",
            CHORD_HOLD_MS
        );
        out.push(Event::Screenshot);
    }

    /// How many milliseconds are left before the chord fires, or None when
    /// there is no chord on its way.
    ///
    /// Zero means it is due now. Split out from [`Input::chord_at`] because
    /// [`Input::wait`] needs the same answer without emitting anything.
    fn chord_left(&self, now: std::time::Instant) -> Option<u128> {
        if self.up_taken || self.down_taken {
            return None;
        }
        let (up, down) = (self.up_at?, self.down_at?);
        let (first, second) = if up <= down { (up, down) } else { (down, up) };
        if second.saturating_duration_since(first).as_millis() > CHORD_JOIN_MS {
            return None;
        }
        Some(CHORD_HOLD_MS.saturating_sub(now.saturating_duration_since(second).as_millis()))
    }
}

impl Input {
    /// Sleep until a node has something, or the timeout expires. This is what
    /// keeps an idle launcher off the CPU on a battery device - a poll loop at
    /// 50 Hz costs power for nothing on a screen that is not animating.
    ///
    /// `extra` is descriptors that are not input nodes.
    ///
    /// THIS IS HOW THE TERMINAL GETS ITS OUTPUT. The launcher is
    /// `unsafe-single-threaded` Slint: a thread reading the PTY would have no
    /// safe way to access the scene. The pen pump only queues raw events and
    /// signals this same loop; it never accesses Slint. The PTY master joins the
    /// array this call already builds, the shell's output wakes the loop
    /// exactly as a finger does, and the main loop drains it. When the
    /// terminal page is not open the slice is empty and this is the wait it
    /// always was.
    ///
    /// A descriptor is passed by number rather than by borrowing the session,
    /// because this module knows nothing about terminals and should not start.
    pub fn wait(&self, extra: &[std::os::unix::io::RawFd], timeout_ms: i32) {
        let marked: Vec<(std::os::unix::io::RawFd, crate::wakelock::Mark)> =
            extra.iter().map(|fd| (*fd, crate::wakelock::Mark::Idle)).collect();
        self.wait_marked(&marked, timeout_ms)
    }

    /// [`Input::wait`] with the caller's extra descriptors marked as input
    /// devices or not, so another Input's device nodes that ride along in the
    /// set (the session's touch node, in its key Input's wait) keep the
    /// device awake on a board running kernel autosleep.
    pub fn wait_marked(&self, extra: &[(std::os::unix::io::RawFd, crate::wakelock::Mark)], timeout_ms: i32) {
        // A CHORD ON ITS WAY CUTS THE WAIT (round 20). Both buttons down is a
        // state and not a stream: the last byte arrived when the second one
        // was pressed, so a loop that slept for its idle quarter second - or
        // for the reader's minute - would notice the shot when the reader's
        // next finger woke it, which is a flash minutes after the picture.
        // Clamping here rather than at the two call sites means neither loop
        // has to know the chord exists.
        let timeout_ms = match self.chord_left(std::time::Instant::now()) {
            // Saturating rather than clamped to the caller's value: a negative
            // timeout is poll()'s "wait for ever", and for ever is exactly
            // what must not happen with a chord half made.
            Some(left) => {
                let left = left.min(i32::MAX as u128) as i32;
                if timeout_ms < 0 {
                    left
                } else {
                    timeout_ms.min(left)
                }
            }
            None => timeout_ms,
        };
        if self.devices.is_empty() && extra.is_empty() && self.hotplug.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(timeout_ms.max(0) as u64));
            return;
        }
        // THE WATCH IS ONE MORE DESCRIPTOR, round 34a. A node appearing under
        // /dev/input wakes this exactly as a finger does, so a remote that
        // connects while the launcher sits on its idle quarter second is open
        // by the time its first key press arrives rather than whenever the
        // next unrelated thing happens.
        // THE DEVICES ARE MARKED AS INPUT, and on a board running kernel
        // autosleep (the Paper Pure) that is what keeps the device awake
        // from a finger landing until this loop has read it:
        // `wakelock::wait` puts EPOLLWAKEUP on them and takes this process's
        // timed wake lock when anything is ready. A pen device's descriptor
        // here is its pump's pipe, which cannot wake a sleeping device; the
        // pump thread holds the lock for the pen itself. Everywhere else this
        // is the plain poll it always was.
        let fds: Vec<(std::os::unix::io::RawFd, crate::wakelock::Mark)> = self
            .devices
            .iter()
            .map(|d| match d.pen_pump.as_ref() {
                Some(p) => (p.fd(), crate::wakelock::Mark::Idle),
                None => (d.file.as_raw_fd(), crate::wakelock::Mark::Input),
            })
            .chain(extra.iter().copied())
            .chain(self.hotplug.iter().map(|f| (f.as_raw_fd(), crate::wakelock::Mark::Idle)))
            .collect();
        crate::wakelock::wait(&fds, timeout_ms);
    }
}

// ------------------------------------------------------------ input inhibition

/// How long touch is refused after a destructive dialog appears.
///
/// KOReader's number, and the reasoning is theirs: 400 ms for the pixels to
/// actually be on the glass, and 400 ms for a person to see them and react.
/// On an LCD neither term exists, which is why this bug does not occur there.
pub const INHIBIT_MS: u64 = 800;

/// A window during which touch is thrown away.
///
/// THE BUG THIS EXISTS FOR is the classic e-ink data-loss bug and it is not
/// hypothetical: a tap opens a confirm dialog, the panel takes a few hundred
/// milliseconds to show it, and the SAME tap - or the reader's second tap,
/// aimed at what was on the glass a moment ago - lands on the button that was
/// drawn under their finger. On a device with no trash and no undo that
/// deletes a book nobody agreed to delete.
///
/// The events are dropped before they reach the scene rather than ignored
/// inside it, because a Slint TouchArea has no way to know how old the frame
/// under the finger is.
#[derive(Debug, Clone, Copy)]
pub struct Inhibit {
    until: Option<std::time::Instant>,
}

impl Default for Inhibit {
    fn default() -> Self {
        Inhibit { until: None }
    }
}

impl Inhibit {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start the window. Called when something appears that a stale tap must
    /// not be able to answer.
    pub fn arm(&mut self, now: std::time::Instant) {
        self.until = Some(now + std::time::Duration::from_millis(INHIBIT_MS));
    }

    /// Drop the window early, when the thing that armed it has gone.
    pub fn clear(&mut self) {
        self.until = None;
    }

    /// May this event through?
    pub fn accepts(&self, now: std::time::Instant) -> bool {
        match self.until {
            Some(t) => now >= t,
            None => true,
        }
    }
}

// --------------------------------------------------------------------- tests
//
// Synthetic evdev streams, packed exactly as the kernel packs them and read
// back through the same decode the device runs. This is the shape
// tests/43-input-helper.sh uses on the C helper, for the same reason: the
// decode is where the bugs live, and it needs no hardware to exercise.

#[cfg(test)]
mod tests {
    use super::*;

    /// One `struct input_event`, native layout. The timestamp is unused by
    /// this decode - the page keys classify off Instant, not off the event's
    /// clock - so it is left at zero.
    fn ev(type_: u16, code: u16, value: i32) -> Vec<u8> {
        let e = InputEvent { tv_sec: 0, tv_usec: 0, type_, code, value };
        // SAFETY: reading a repr(C) POD struct as its own bytes.
        unsafe {
            std::slice::from_raw_parts(&e as *const InputEvent as *const u8, EVENT_SIZE).to_vec()
        }
    }

    fn syn() -> Vec<u8> {
        ev(EV_SYN, SYN_REPORT, 0)
    }

    /// The terminal's half of the wait: a descriptor that is not an input node
    /// wakes the loop, and the loop does not stall when there is nothing on it.
    ///
    /// A pipe rather than a PTY, because what is being proved is that the
    /// extra descriptors reach the pollfd array at all - which is the one
    /// thing that would leave the terminal silent until the reader happened to
    /// touch the screen. `Input` here has no devices, which is also the
    /// harness's case, so this exercises the empty-devices path too.
    #[test]
    fn a_descriptor_that_is_not_an_input_node_still_wakes_the_wait() {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: pipe writes exactly two descriptors into the array.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let (read_end, write_end) = (fds[0], fds[1]);

        let input = Input::over(Vec::new(), Watch::PagesAndTouch);

        // Nothing on it: the wait spends its whole timeout.
        let start = std::time::Instant::now();
        input.wait(&[read_end], 60);
        assert!(start.elapsed().as_millis() >= 50, "an empty pipe must not wake it early");

        // A byte on it: the wait returns at once.
        let one = b"x";
        // SAFETY: writing one byte to a pipe we own.
        assert_eq!(unsafe { libc::write(write_end, one.as_ptr() as *const libc::c_void, 1) }, 1);
        let start = std::time::Instant::now();
        input.wait(&[read_end], 2_000);
        assert!(
            start.elapsed().as_millis() < 500,
            "a readable descriptor must wake the loop, not wait out the timeout"
        );

        // SAFETY: both are ours and are not used again.
        unsafe {
            libc::close(read_end);
            libc::close(write_end);
        }
    }

    /// Run a byte stream through the decode, exactly as poll() does.
    fn decode(t: &mut Touch, stream: &[Vec<u8>]) -> Vec<Event> {
        let bytes: Vec<u8> = stream.concat();
        let mut out = Vec::new();
        for chunk in bytes.chunks_exact(EVENT_SIZE) {
            // SAFETY: one event's worth of bytes, read unaligned.
            let e: InputEvent =
                unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const InputEvent) };
            t.feed(e.type_, e.code, e.value, &mut out);
        }
        out
    }

    /// One complete protocol-B frame for the tracked contact.
    fn frame_b(slot: i32, id: i32, x: i32, y: i32, btn: Option<i32>) -> Vec<Vec<u8>> {
        let mut f = vec![
            ev(EV_ABS, ABS_MT_SLOT, slot),
            ev(EV_ABS, ABS_MT_TRACKING_ID, id),
            ev(EV_ABS, ABS_MT_POSITION_X, x),
            ev(EV_ABS, ABS_MT_POSITION_Y, y),
        ];
        if let Some(b) = btn {
            f.push(ev(EV_KEY, BTN_TOUCH, b));
        }
        f.push(syn());
        f
    }

    #[test]
    fn repeated_slot_taps_accept_unchanged_or_single_axis_coordinates() {
        let mut t = Touch::default();
        assert_eq!(decode(&mut t, &frame_b(0, 1, 800, 600, Some(1))),
            vec![Event::TouchDown { x: 800, y: 600 }]);
        for (id, axis, x, y) in [(2, None, 800, 600),
            (3, Some((ABS_MT_POSITION_X, 810)), 810, 600),
            (4, Some((ABS_MT_POSITION_Y, 620)), 810, 620)] {
            assert_eq!(decode(&mut t, &[ev(EV_ABS, ABS_MT_TRACKING_ID, -1),
                ev(EV_KEY, BTN_TOUCH, 0), syn()]).len(), 1);
            let mut events = vec![ev(EV_ABS, ABS_MT_TRACKING_ID, id)];
            if let Some((code, value)) = axis { events.push(ev(EV_ABS, code, value)); }
            events.extend([ev(EV_KEY, BTN_TOUCH, 1), syn()]);
            assert_eq!(decode(&mut t, &events), vec![Event::TouchDown { x, y }]);
        }
    }

    #[test]
    fn cached_axes_belong_to_their_slot_and_unknown_axes_stay_unknown() {
        let mut t = Touch::default();
        decode(&mut t, &frame_b(0, 1, 800, 600, None));
        decode(&mut t, &frame_b(1, 2, 200, 300, None));
        decode(&mut t, &[ev(EV_ABS, ABS_MT_TRACKING_ID, -1), syn(),
            ev(EV_ABS, ABS_MT_SLOT, 0), ev(EV_ABS, ABS_MT_TRACKING_ID, -1), syn()]);
        assert_eq!(decode(&mut t, &[ev(EV_ABS, ABS_MT_SLOT, 1),
            ev(EV_ABS, ABS_MT_TRACKING_ID, 3), syn()]),
            vec![Event::TouchDown { x: 200, y: 300 }]);
        decode(&mut t, &[ev(EV_ABS, ABS_MT_TRACKING_ID, -1), syn()]);
        assert!(decode(&mut t, &[ev(EV_ABS, ABS_MT_SLOT, 2),
            ev(EV_ABS, ABS_MT_TRACKING_ID, 4), ev(EV_ABS, ABS_MT_POSITION_X, 20), syn()]).is_empty());
        assert_eq!(decode(&mut t, &[ev(EV_ABS, ABS_MT_POSITION_Y, 30), syn()]),
            vec![Event::TouchDown { x: 20, y: 30 }]);
    }

    #[test]
    fn event_loss_invalidates_cached_slot_axes() {
        let mut t = Touch::default();
        decode(&mut t, &frame_b(0, 1, 800, 600, None));
        decode(&mut t, &[ev(EV_SYN, SYN_DROPPED, 0), syn()]);
        assert!(decode(&mut t, &[ev(EV_ABS, ABS_MT_TRACKING_ID, 2), syn()]).is_empty());
        assert_eq!(decode(&mut t, &[ev(EV_ABS, ABS_MT_POSITION_X, 10),
            ev(EV_ABS, ABS_MT_POSITION_Y, 20), syn()]),
            vec![Event::TouchDown { x: 10, y: 20 }]);
    }

    #[test]
    fn one_hardware_sample_is_one_event_with_a_coherent_pair() {
        // The fault: X and Y each pushed a TouchMove, so every finger sample
        // produced two, the first carrying the new X with the PREVIOUS Y.
        let mut t = Touch::default();
        assert_eq!(
            decode(&mut t, &frame_b(0, 7, 800, 600, Some(1))),
            vec![Event::TouchDown { x: 800, y: 600 }]
        );
        let moved = decode(
            &mut t,
            &[
                ev(EV_ABS, ABS_MT_POSITION_X, 810),
                ev(EV_ABS, ABS_MT_POSITION_Y, 640),
                syn(),
            ],
        );
        assert_eq!(
            moved,
            vec![Event::TouchMove { x: 810, y: 640 }],
            "one sample must be one event, and it must never pair a new x with an old y"
        );
    }

    #[test]
    fn a_press_with_no_coordinate_yet_is_not_a_tap_at_zero_zero() {
        // The fault: TouchDown fired on BTN_TOUCH with tx/ty still at their
        // initial 0, so the first tap of a session landed at raw (0,0).
        let mut t = Touch::default();
        assert_eq!(
            decode(&mut t, &[ev(EV_KEY, BTN_TOUCH, 1), syn()]),
            vec![],
            "a press with no position is not yet a tap"
        );
        assert_eq!(
            decode(
                &mut t,
                &[ev(EV_ABS, ABS_MT_POSITION_X, 45), ev(EV_ABS, ABS_MT_POSITION_Y, 55), syn()]
            ),
            vec![Event::TouchDown { x: 45, y: 55 }],
            "and it becomes one at the real coordinate, not at the origin"
        );
    }

    #[test]
    fn a_second_finger_never_moves_the_first() {
        // The fault: no slot handling at all, so slot 1's coordinates
        // overwrote slot 0's and the tracked finger teleported.
        let mut t = Touch::default();
        assert_eq!(
            decode(&mut t, &frame_b(0, 7, 100, 200, Some(1))),
            vec![Event::TouchDown { x: 100, y: 200 }]
        );
        // A second finger arrives in slot 1 and moves about.
        //
        // ROUND 9 CHANGED WHAT COMES OUT AND NOT WHAT IS TRUE. Before it, the
        // second contact produced nothing at all; now it produces a span
        // BESIDE whatever the tracked contact produced. Every assertion this
        // test was written for is unchanged: the tracked finger's coordinates
        // are its own, its press does not end when the other finger lifts, and
        // no TouchMove is invented for a finger that did not move.
        assert_eq!(
            decode(&mut t, &frame_b(1, 8, 1600, 1200, None)),
            vec![Event::Pinch { span: 1802 }],
            "the second contact must produce a span and no touch event of its own"
        );
        assert_eq!(
            decode(&mut t, &[ev(EV_ABS, ABS_MT_POSITION_X, 1610), syn()]),
            vec![Event::Pinch { span: 1811 }],
            "and must not drag the tracked finger with it"
        );
        // The first finger moves: back to slot 0, and it is still where it was.
        assert_eq!(
            decode(
                &mut t,
                &[ev(EV_ABS, ABS_MT_SLOT, 0), ev(EV_ABS, ABS_MT_POSITION_X, 105), syn()]
            ),
            vec![Event::TouchMove { x: 105, y: 200 }, Event::Pinch { span: 1806 }],
            "the tracked finger keeps its own y"
        );
        // The second finger lifts. The first is still down.
        assert_eq!(
            decode(
                &mut t,
                &[ev(EV_ABS, ABS_MT_SLOT, 1), ev(EV_ABS, ABS_MT_TRACKING_ID, -1), syn()]
            ),
            vec![],
            "lifting the second finger must not end the first one's press"
        );
        assert_eq!(
            decode(
                &mut t,
                &[
                    ev(EV_ABS, ABS_MT_SLOT, 0),
                    ev(EV_ABS, ABS_MT_TRACKING_ID, -1),
                    ev(EV_KEY, BTN_TOUCH, 0),
                    syn(),
                ]
            ),
            vec![Event::TouchUp { x: 105, y: 200 }]
        );
    }

    /// Reader round 9: the span, on both protocols, and the two ways it ends.
    #[test]
    fn two_fingers_report_the_distance_between_them_on_protocol_b() {
        let mut t = Touch::default();
        assert_eq!(
            decode(&mut t, &frame_b(0, 7, 300, 400, Some(1))),
            vec![Event::TouchDown { x: 300, y: 400 }]
        );
        // ONE FINGER IS NEVER A PINCH. This is the assertion that keeps a
        // page turn from becoming a font-size change.
        assert_eq!(
            decode(&mut t, &[ev(EV_ABS, ABS_MT_POSITION_X, 310), syn()]),
            vec![Event::TouchMove { x: 310, y: 400 }]
        );
        // A second finger at 900,1200 against the first at 310,400: a 590 by
        // 800 triangle, so the span is 994.
        let opened = decode(&mut t, &frame_b(1, 8, 900, 1200, None));
        assert_eq!(opened, vec![Event::Pinch { span: 994 }]);
        // The fingers close: the span falls, which is the gesture.
        let closing = decode(
            &mut t,
            &[ev(EV_ABS, ABS_MT_POSITION_X, 700), ev(EV_ABS, ABS_MT_POSITION_Y, 900), syn()],
        );
        assert_eq!(closing, vec![Event::Pinch { span: 634 }]);
        // The second finger lifts. No more spans, and the first is still down.
        assert_eq!(
            decode(
                &mut t,
                &[ev(EV_ABS, ABS_MT_SLOT, 1), ev(EV_ABS, ABS_MT_TRACKING_ID, -1), syn()]
            ),
            vec![]
        );
        assert_eq!(
            decode(
                &mut t,
                &[ev(EV_ABS, ABS_MT_SLOT, 0), ev(EV_ABS, ABS_MT_POSITION_Y, 410), syn()]
            ),
            vec![Event::TouchMove { x: 310, y: 410 }],
            "one finger again, so no span"
        );
    }

    /// The same on a driver with no slots, where a lifted finger is announced
    /// by not being mentioned.
    #[test]
    fn two_fingers_report_the_distance_between_them_on_protocol_a() {
        let mut t = Touch::default();
        // One contact: coordinates, one SYN_MT_REPORT, then the frame.
        let one = |x: i32, y: i32| {
            vec![
                ev(EV_KEY, BTN_TOUCH, 1),
                ev(EV_ABS, ABS_MT_POSITION_X, x),
                ev(EV_ABS, ABS_MT_POSITION_Y, y),
                ev(EV_SYN, SYN_MT_REPORT, 0),
                syn(),
            ]
        };
        assert_eq!(decode(&mut t, &one(300, 400)), vec![Event::TouchDown { x: 300, y: 400 }]);

        // Two contacts in one frame, separated by SYN_MT_REPORT.
        let two = |x1: i32, y1: i32, x2: i32, y2: i32| {
            vec![
                ev(EV_ABS, ABS_MT_POSITION_X, x1),
                ev(EV_ABS, ABS_MT_POSITION_Y, y1),
                ev(EV_SYN, SYN_MT_REPORT, 0),
                ev(EV_ABS, ABS_MT_POSITION_X, x2),
                ev(EV_ABS, ABS_MT_POSITION_Y, y2),
                ev(EV_SYN, SYN_MT_REPORT, 0),
                syn(),
            ]
        };
        assert_eq!(
            decode(&mut t, &two(300, 400, 900, 1200)),
            vec![Event::Pinch { span: 1000 }],
            "the first contact did not move, so the span is the only event"
        );
        // AND THE LIFT NOBODY ANNOUNCES. A protocol-A driver reports every
        // live contact in every frame, so one contact in this frame means the
        // second finger has gone - and a span from a finger that is not there
        // any more would go on changing the font size after the reader let go.
        assert_eq!(
            decode(&mut t, &one(300, 400)),
            vec![],
            "a contact that went unmentioned has been lifted"
        );
        assert_eq!(decode(&mut t, &two(300, 400, 600, 800)), vec![Event::Pinch { span: 500 }]);
    }

    /// A dropped event buffer takes the second contact with everything else.
    #[test]
    fn a_resync_forgets_the_second_finger_too() {
        let mut t = Touch::default();
        decode(&mut t, &frame_b(0, 7, 300, 400, Some(1)));
        assert_eq!(decode(&mut t, &frame_b(1, 8, 900, 1200, None)), vec![
            Event::Pinch { span: 1000 }
        ]);
        let after = decode(&mut t, &[ev(EV_SYN, SYN_DROPPED, 0), syn()]);
        assert_eq!(after, vec![Event::TouchUp { x: 300, y: 400 }]);
        // Nothing is held: a fresh finger is a fresh contact with no partner.
        assert_eq!(
            decode(&mut t, &frame_b(0, 9, 500, 500, Some(1))),
            vec![Event::TouchDown { x: 500, y: 500 }]
        );
    }

    /// The power key is the reader's and never the launcher's, and the mid
    /// push is nobody's but init's.
    #[test]
    fn the_power_key_is_only_acted_on_by_a_process_that_asked_for_it() {
        let node = |power: bool| Device {
            // /dev/null is a file this decode never reads from: feed() is
            // called directly, which is what poll() does with the bytes.
            file: File::open("/dev/null").expect("/dev/null"),
            path: "/dev/input/eventX".to_string(),
            touch: false,
            home: false,
            home_down: false, power_down: false,
            pen: None, pen_pump: None,
            pointer_owned: false,            power,
            turner: false,
            keyboard: false, keyboard_dropped: false,
            touch_state: Touch::default(),
            silence: Silence::off(),
            read_error_logged: false,
            turner_logged: false,
            unknown_logged: false,
        };
        let mut mine = Input::over(vec![node(true)], Watch::WithPower);
        let mut out = Vec::new();
        mine.feed(0, EV_KEY, KEY_POWER, 1, &mut out);
        assert_eq!(out, vec![], "a press is not a press until it is let go");
        mine.feed(0, EV_KEY, KEY_POWER, 2, &mut out);
        assert_eq!(out, vec![], "autorepeat is a button still held down");
        mine.feed(0, EV_KEY, KEY_POWER, 0, &mut out);
        assert_eq!(out, vec![Event::Power], "the release is the press");

        // THE MID PUSH IS A POWER OFF and it is S46libra2-powerkey's. An app
        // that acted on it would be racing init for a machine already going
        // down.
        out.clear();
        mine.feed(0, EV_KEY, KEY_POWER2, 1, &mut out);
        mine.feed(0, EV_KEY, KEY_POWER2, 0, &mut out);
        assert_eq!(out, vec![]);

        // The launcher's own Input never asks, so the same bytes say nothing.
        let mut theirs = Input::over(vec![node(false)], Watch::PagesAndTouch);
        out.clear();
        theirs.feed(0, EV_KEY, KEY_POWER, 1, &mut out);
        theirs.feed(0, EV_KEY, KEY_POWER, 0, &mut out);
        assert_eq!(
            out,
            vec![],
            "on the launcher's own pages the short press belongs to libra2-powerd"
        );
    }

    #[test]
    fn tracking_id_alone_drives_the_whole_contact() {
        // A type-B driver that skips input_mt_report_pointer_emulation sends
        // no BTN_TOUCH ever. Touch used to be entirely dead on such a device,
        // with nothing in the log to say why.
        let mut t = Touch::default();
        assert_eq!(
            decode(&mut t, &frame_b(0, 12, 400, 500, None)),
            vec![Event::TouchDown { x: 400, y: 500 }]
        );
        assert_eq!(
            decode(&mut t, &[ev(EV_ABS, ABS_MT_POSITION_Y, 520), syn()]),
            vec![Event::TouchMove { x: 400, y: 520 }]
        );
        assert_eq!(
            decode(&mut t, &[ev(EV_ABS, ABS_MT_TRACKING_ID, -1), syn()]),
            vec![Event::TouchUp { x: 400, y: 520 }]
        );
    }

    #[test]
    fn btn_touch_alone_drives_the_whole_contact() {
        // The other half: a driver with no slots and no tracking ids at all.
        let mut t = Touch::default();
        assert_eq!(
            decode(
                &mut t,
                &[
                    ev(EV_ABS, ABS_MT_POSITION_X, 855),
                    ev(EV_ABS, ABS_MT_POSITION_Y, 100),
                    ev(EV_KEY, BTN_TOUCH, 1),
                    syn(),
                ]
            ),
            vec![Event::TouchDown { x: 855, y: 100 }]
        );
        assert_eq!(
            decode(&mut t, &[ev(EV_KEY, BTN_TOUCH, 0), syn()]),
            vec![Event::TouchUp { x: 855, y: 100 }]
        );
    }

    #[test]
    fn a_sample_that_changes_nothing_is_not_an_event() {
        let mut t = Touch::default();
        decode(&mut t, &frame_b(0, 1, 300, 300, Some(1)));
        assert_eq!(
            decode(
                &mut t,
                &[ev(EV_ABS, ABS_MT_POSITION_X, 300), ev(EV_ABS, ABS_MT_POSITION_Y, 300), syn()]
            ),
            vec![],
            "a repeat of the same coordinate is not a move"
        );
        assert_eq!(decode(&mut t, &[syn()]), vec![], "an empty frame is not an event");
    }

    #[test]
    fn events_before_a_syn_report_stay_uncommitted() {
        // The gate itself: a half-arrived sample must produce nothing.
        let mut t = Touch::default();
        assert_eq!(
            decode(
                &mut t,
                &[
                    ev(EV_ABS, ABS_MT_SLOT, 0),
                    ev(EV_ABS, ABS_MT_TRACKING_ID, 3),
                    ev(EV_ABS, ABS_MT_POSITION_X, 700),
                ]
            ),
            vec![],
            "no SYN_REPORT, no event"
        );
        assert_eq!(
            decode(&mut t, &[ev(EV_ABS, ABS_MT_POSITION_Y, 800), syn()]),
            vec![Event::TouchDown { x: 700, y: 800 }]
        );
    }

    #[test]
    fn protocol_a_follows_only_the_first_contact() {
        // Protocol A separates contacts with SYN_MT_REPORT and never mentions
        // slots. Everything after the first separator is a second finger.
        let mut t = Touch::default();
        let got = decode(
            &mut t,
            &[
                ev(EV_ABS, ABS_MT_POSITION_X, 200),
                ev(EV_ABS, ABS_MT_POSITION_Y, 210),
                ev(EV_SYN, SYN_MT_REPORT, 0),
                ev(EV_ABS, ABS_MT_POSITION_X, 900),
                ev(EV_ABS, ABS_MT_POSITION_Y, 910),
                ev(EV_SYN, SYN_MT_REPORT, 0),
                ev(EV_KEY, BTN_TOUCH, 1),
                syn(),
            ],
        );
        assert_eq!(got, vec![Event::TouchDown { x: 200, y: 210 }]);
    }

    #[test]
    fn syn_dropped_releases_the_finger_instead_of_wedging_it() {
        let mut t = Touch::default();
        decode(&mut t, &frame_b(0, 4, 640, 480, Some(1)));
        assert_eq!(
            decode(&mut t, &[ev(EV_SYN, SYN_DROPPED, 0), syn()]),
            vec![Event::TouchUp { x: 640, y: 480 }],
            "a dropped batch must not leave a press that never ends"
        );
        // And the decode is clean afterwards: a fresh contact still works.
        assert_eq!(
            decode(&mut t, &frame_b(0, 5, 111, 222, Some(1))),
            vec![Event::TouchDown { x: 111, y: 222 }]
        );
    }

    #[test]
    fn a_release_with_no_press_leaves_nothing_armed() {
        // A stale BTN_TOUCH release, from a press some earlier process
        // consumed. It must not arm anything for the next finger.
        let mut t = Touch::default();
        assert_eq!(decode(&mut t, &[ev(EV_KEY, BTN_TOUCH, 0), syn()]), vec![]);
        assert_eq!(
            decode(&mut t, &frame_b(0, 9, 50, 60, Some(1))),
            vec![Event::TouchDown { x: 50, y: 60 }]
        );
    }

    #[test]
    fn a_full_tap_is_exactly_down_then_up() {
        // End to end, the frames a section-28 capture holds: down, a drag,
        // then the lift. Three events, no more.
        let mut t = Touch::default();
        let mut all = Vec::new();
        all.extend(decode(&mut t, &frame_b(0, 21, 45, 55, Some(1))));
        for step in 1..=3 {
            all.extend(decode(
                &mut t,
                &[
                    ev(EV_ABS, ABS_MT_POSITION_X, 45 + step * 10),
                    ev(EV_ABS, ABS_MT_POSITION_Y, 55 + step * 10),
                    syn(),
                ],
            ));
        }
        all.extend(decode(
            &mut t,
            &[ev(EV_ABS, ABS_MT_TRACKING_ID, -1), ev(EV_KEY, BTN_TOUCH, 0), syn()],
        ));
        assert_eq!(
            all,
            vec![
                Event::TouchDown { x: 45, y: 55 },
                Event::TouchMove { x: 55, y: 65 },
                Event::TouchMove { x: 65, y: 75 },
                Event::TouchMove { x: 75, y: 85 },
                Event::TouchUp { x: 75, y: 85 },
            ]
        );
    }
}

// ------------------------------------------------------- input-inhibition tests

#[cfg(test)]
mod inhibit_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn nothing_is_inhibited_until_something_arms_it() {
        let g = Inhibit::new();
        assert!(g.accepts(Instant::now()));
    }

    #[test]
    fn the_tap_that_opened_the_dialog_cannot_answer_it() {
        // The window is measured from the moment the dialog is raised, so a
        // tap arriving in the same handful of milliseconds - which is what a
        // double tap on a slow panel looks like - is thrown away.
        let t0 = Instant::now();
        let mut g = Inhibit::new();
        g.arm(t0);
        assert!(!g.accepts(t0));
        assert!(!g.accepts(t0 + Duration::from_millis(1)));
        // 400 ms is only the paint half; a person has not reacted yet.
        assert!(!g.accepts(t0 + Duration::from_millis(400)));
        assert!(!g.accepts(t0 + Duration::from_millis(799)));
    }

    #[test]
    fn and_the_screen_becomes_live_again_on_time() {
        let t0 = Instant::now();
        let mut g = Inhibit::new();
        g.arm(t0);
        assert!(g.accepts(t0 + Duration::from_millis(INHIBIT_MS)));
        assert!(g.accepts(t0 + Duration::from_secs(5)));
    }

    #[test]
    fn re_arming_extends_the_window_from_the_new_moment() {
        // A second dialog over the first must get its own full window, not
        // the remains of the previous one.
        let t0 = Instant::now();
        let mut g = Inhibit::new();
        g.arm(t0);
        g.arm(t0 + Duration::from_millis(700));
        assert!(!g.accepts(t0 + Duration::from_millis(1400)));
        assert!(g.accepts(t0 + Duration::from_millis(1500)));
    }

    #[test]
    fn clearing_it_lets_the_next_tap_straight_through() {
        // When the dialog is gone there is nothing left to mis-answer, and a
        // reader who dismissed it should not then find the screen dead.
        let t0 = Instant::now();
        let mut g = Inhibit::new();
        g.arm(t0);
        g.clear();
        assert!(g.accepts(t0));
    }
}

// ----------------------------------------------------- the chord, round 20
//
// The clock is passed in rather than slept through, so these walk the
// millisecond either side of every boundary. The one test that does sleep is
// the last, and it is the one that proves the event comes out of an ordinary
// poll with no byte behind it at all.

#[cfg(test)]
mod chord_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// An `Input` with no nodes open. The page keys and the chord are decided
    /// before `devices` is ever indexed, which is what lets the whole rule be
    /// exercised on a machine with no input at all.
    fn keys_only() -> Input {
        Input::over(Vec::new(), Watch::PagesAndTouch)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn both_buttons_held_for_a_second_are_a_screenshot_and_neither_is_a_press() {
        let t0 = Instant::now();
        let mut i = keys_only();
        let mut out = Vec::new();

        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, t0 + ms(50), &mut out);
        assert_eq!(out, vec![], "a press is not a press until it is let go");

        // The hold runs from the SECOND button, so it is up at t0 + 1050.
        i.chord_at(t0 + ms(1_049), &mut out);
        assert_eq!(out, vec![], "a millisecond short is short");
        i.chord_at(t0 + ms(1_050), &mut out);
        assert_eq!(out, vec![Event::Screenshot]);

        // Held on: one picture per pair of presses and not one a pass.
        out.clear();
        i.chord_at(t0 + ms(2_000), &mut out);
        assert_eq!(out, vec![]);

        // AND NEITHER PRESS ARRIVES. This is the half the reader sees: the
        // page must not turn under the picture, at either end of the release.
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 0, t0 + ms(2_100), &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 0, t0 + ms(2_200), &mut out);
        assert_eq!(out, vec![], "the two presses were spent on the screenshot");
    }

    #[test]
    fn a_release_after_the_hold_completes_the_chord_rather_than_ending_it() {
        // The poll that carries the release can be the first one since the
        // second was up, so the shot is earned by the time the byte arrives.
        let t0 = Instant::now();
        let mut i = keys_only();
        let mut out = Vec::new();
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, t0, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 0, t0 + ms(1_400), &mut out);
        assert_eq!(out, vec![Event::Screenshot]);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 0, t0 + ms(1_500), &mut out);
        assert_eq!(out, vec![Event::Screenshot], "and no page turn behind it");
    }

    #[test]
    fn a_button_let_go_before_the_second_is_up_is_the_press_it_always_was() {
        let t0 = Instant::now();
        let mut i = keys_only();
        let mut out = Vec::new();
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, t0 + ms(50), &mut out);
        // Let go at 400 ms, which is well inside the hold.
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 0, t0 + ms(400), &mut out);
        assert_eq!(out, vec![Event::PageUp { long: false }]);

        // And the one still down is still an ordinary press of its own, with
        // no chord left for it to be half of.
        out.clear();
        i.chord_at(t0 + ms(2_000), &mut out);
        assert_eq!(out, vec![], "one button is a page turn, however long it is held");
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 0, t0 + ms(600), &mut out);
        assert_eq!(out, vec![Event::PageDown { long: false }]);
    }

    #[test]
    fn a_second_button_pressed_after_the_window_is_two_presses() {
        // A reader holding one key and reaching for the other is not asking
        // for a picture. One key held IS a gesture on this device - the way
        // out of a book, and the way to launch a focused tile - so this is
        // the difference between the chord and something already in use.
        let t0 = Instant::now();
        let mut i = keys_only();
        let mut out = Vec::new();
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, t0 + ms(CHORD_JOIN_MS as u64 + 1), &mut out);
        i.chord_at(t0 + ms(5_000), &mut out);
        assert_eq!(out, vec![], "the two never joined, so there is nothing to fire");

        i.feed_at(0, EV_KEY, KEY_PAGEUP, 0, t0 + ms(5_100), &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 0, t0 + ms(5_200), &mut out);
        assert_eq!(
            out,
            vec![Event::PageUp { long: true }, Event::PageDown { long: true }],
            "two buttons held for five seconds are two long presses"
        );

        // The last millisecond of the window is inside it.
        let mut i = keys_only();
        let mut out = Vec::new();
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, t0, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0 + ms(CHORD_JOIN_MS as u64), &mut out);
        i.chord_at(t0 + ms(CHORD_JOIN_MS as u64 + CHORD_HOLD_MS as u64), &mut out);
        assert_eq!(out, vec![Event::Screenshot], "and either order is the same gesture");
    }

    #[test]
    fn a_button_pressed_again_after_a_shot_is_an_ordinary_press_again() {
        let t0 = Instant::now();
        let mut i = keys_only();
        let mut out = Vec::new();
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, t0, &mut out);
        i.chord_at(t0 + ms(1_000), &mut out);
        assert_eq!(out, vec![Event::Screenshot]);
        out.clear();

        // One let go and pressed again while the other stays down. Its press
        // is its own: the swallow belongs to the press that was spent.
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 0, t0 + ms(1_100), &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0 + ms(1_200), &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 0, t0 + ms(1_300), &mut out);
        assert_eq!(out, vec![Event::PageUp { long: false }]);
        // And the one that was there all along is still spent.
        out.clear();
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 0, t0 + ms(1_400), &mut out);
        assert_eq!(out, vec![]);
    }

    #[test]
    fn the_wait_is_cut_to_whatever_is_left_of_the_hold() {
        // Without this the shot happens when the reader's next finger wakes
        // the loop, which on the reader's idle wait is a flash a minute after
        // the picture.
        let t0 = Instant::now();
        let mut i = keys_only();
        let mut out = Vec::new();
        assert_eq!(i.chord_left(t0), None, "nothing is down");
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0, &mut out);
        assert_eq!(i.chord_left(t0), None, "one button is not a chord");
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, t0 + ms(100), &mut out);
        assert_eq!(i.chord_left(t0 + ms(100)), Some(CHORD_HOLD_MS));
        assert_eq!(i.chord_left(t0 + ms(600)), Some(500));
        assert_eq!(i.chord_left(t0 + ms(1_100)), Some(0), "due now");
        assert_eq!(i.chord_left(t0 + ms(9_000)), Some(0), "and not a negative sleep");

        // Once it has fired there is nothing left to wait for.
        i.chord_at(t0 + ms(1_100), &mut out);
        assert_eq!(out, vec![Event::Screenshot]);
        assert_eq!(i.chord_left(t0 + ms(1_100)), None);
    }

    /// The one test that sleeps, and the one that proves the route: both
    /// buttons go down, NOTHING else happens, and an ordinary `poll` of a
    /// device with no bytes on it produces the screenshot.
    #[test]
    fn the_chord_comes_out_of_an_ordinary_poll_with_no_byte_behind_it() {
        let mut i = keys_only();
        let mut out = Vec::new();
        let now = Instant::now();
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, now, &mut out);
        i.feed_at(0, EV_KEY, KEY_PAGEDOWN, 1, now, &mut out);
        assert_eq!(i.poll(), vec![], "not yet");
        // The wait would have been the caller's idle timeout; the chord cuts
        // it to what is left, and this stands in for that sleep.
        std::thread::sleep(Duration::from_millis(CHORD_HOLD_MS as u64 + 40));
        assert_eq!(i.poll(), vec![Event::Screenshot]);
        assert_eq!(i.poll(), vec![], "and once for the pair of presses");
    }
}

// ------------------------------------------------- page turners, round 34a
//
// The mapping and the hotplug bookkeeping, both of them here rather than on a
// device: what a key code means is a table, and what happens when a node
// appears or goes is four decisions, and neither needs a radio, a remote or a
// kernel to be walked. The end to end proof - a virtual HID device created
// over /dev/uhid, the real key sequence injected, the running launcher's log
// read back - is tests/53c-page-turner-uhid.sh, and it runs on the device
// because uhid is the one part of this that cannot be faked.

#[cfg(test)]
mod turner_tests {
    #[test]
    fn typing_preserves_repeats_and_never_turns_pages() {
        let mut d = remote(); d.keyboard = true;
        let mut i = Input::over(vec![d], Watch::WithKeyboard);
        let mut pages = vec![];
        for code in [30, KEY_SPACE, KEY_ENTER, KEY_HOME, KEY_LEFT] {
            for value in [1,2,0] { i.feed(0, EV_KEY, code, value, &mut pages); }
        }
        assert!(pages.is_empty());
        assert_eq!(i.take_keyboard_events().len(), 15);
        assert!(i.take_keyboard_events().is_empty());
    }
    #[test]
    fn keyboard_overflow_and_unplug_reset_modifiers() {
        let mut d = remote(); d.keyboard = true;
        let mut i = Input::over(vec![d], Watch::WithKeyboard);
        let mut pages=vec![];
        i.feed(0, EV_SYN, SYN_DROPPED, 0, &mut pages);
        i.feed(0, EV_KEY, 30, 1, &mut pages);
        i.feed(0, EV_SYN, SYN_REPORT, 0, &mut pages);
        i.feed(0, EV_KEY, 31, 1, &mut pages);
        assert!(matches!(i.take_keyboard_events().as_slice(), [KeyboardEvent::Reset { .. }, KeyboardEvent::Key { code:31, .. }]));
        assert!(i.keyboard_connected());
        i.node_changed(NodeChange::Gone("/dev/input/event9".into()));
        assert!(!i.keyboard_connected());
        assert!(matches!(i.take_keyboard_events().as_slice(), [KeyboardEvent::Reset { .. }]));
    }
    #[test]
    fn media_mode_keeps_volume_out_of_page_turns_and_ignores_releases() {
        let mut i = with_remote();
        i.watch = Watch::WithMedia;
        let mut out = vec![];
        for (code, expected) in [
            (164, MediaKey::Toggle),
            (207, MediaKey::Play),
            (119, MediaKey::Pause),
            (115, MediaKey::VolumeUp),
            (114, MediaKey::VolumeDown),
            (163, MediaKey::Next),
            (165, MediaKey::Previous),
        ] {
            for value in [1, 2, 0] {
                i.feed_at(0, EV_KEY, code, value, std::time::Instant::now(), &mut out);
            }
            assert_eq!(i.take_media_keys(), vec![expected]);
            assert!(out.is_empty());
        }
    }
    use super::*;

    /// A node that offers turner keys, with no bytes ever read from it.
    ///
    /// `/dev/null` for the same reason the power-key test uses it: `feed` is
    /// called directly, which is what `poll` does with the bytes, so the file
    /// is never read and only has to exist.
    fn remote() -> Device {
        Device {
            file: File::open("/dev/null").expect("/dev/null"),
            path: "/dev/input/event9".to_string(),
            touch: false,
            home: false,
            home_down: false, power_down: false,
            pen: None, pen_pump: None,
            pointer_owned: false,            power: false,
            turner: true,
            keyboard: false, keyboard_dropped: false,
            touch_state: Touch::default(),
            silence: Silence::off(),
            read_error_logged: false,
            turner_logged: false,
            unknown_logged: false,
        }
    }

    #[test]
    fn hardware_home_requires_a_complete_press_and_ignores_repeat() {
        let mut d = remote();
        d.home = true;
        let mut input = Input::over(vec![d], Watch::PagesAndTouch);
        let mut events = Vec::new();
        for value in [0, 1, 2, 2, 0, 0] {
            input.feed(0, EV_KEY, KEY_HOME, value, &mut events);
        }
        assert_eq!(events, vec![Event::Home]);
        input.devices[0].home = false;
        for value in [1, 0] { input.feed(0, EV_KEY, KEY_HOME, value, &mut events); }
        assert_eq!(events, vec![Event::Home], "an unrelated keyboard is unchanged");
    }

    #[test]
    fn remarkable_wake_release_does_not_request_another_sleep() {
        let mut device=remote();
        device.home=true; device.power=true;
        let mut input=Input::over(vec![device],Watch::WithPower);
        let mut events=Vec::new();
        for value in [0,2,0] {input.feed(0,EV_KEY,KEY_POWER,value,&mut events);}
        assert!(events.is_empty(),"a release inherited from wake is not a new press");
        for value in [1,2,0,0] {input.feed(0,EV_KEY,KEY_POWER,value,&mut events);}
        assert_eq!(events,vec![Event::Power]);
        input.devices[0].home=false;
        input.feed(0,EV_KEY,KEY_POWER,0,&mut events);
        assert_eq!(events,vec![Event::Power,Event::Power],"Kobo release semantics stay unchanged");
    }

    #[test]
    fn the_system_keys_a_session_keeps_follow_the_boards_own_buttons() {
        // The reMarkable 1: gpio-keys carries Home and power together,
        // and a node with only one of them is not the case buttons.
        assert!(is_system_key(true, true, true));
        assert!(!is_system_key(true, false, true), "a power-only node is not gpio-keys");
        assert!(!is_system_key(false, true, true));
        // The reMarkable 2: snvs-powerkey is the only key on the device,
        // so power alone is the whole of the system keys.
        assert!(is_system_key(true, false, false));
        assert!(is_system_key(true, true, false));
        assert!(!is_system_key(false, false, false), "and a node with no power key never is");
        // Which board asks for which.
        assert!(crate::platform::REMARKABLE1.capabilities.home_button);
        assert!(!crate::platform::REMARKABLE2.capabilities.home_button);
        assert!(!crate::platform::KOBO_LIBRA2.capabilities.home_button);
    }

    #[test]
    fn pen_proximity_suppresses_a_palm_until_its_contact_ends() {
        let mut finger = remote();
        finger.touch = true;
        finger.turner = false;
        let mut stylus = remote();
        stylus.turner = false;
        stylus.pen = Some(pen::Pen::new([
            AbsInfo { maximum: 20967, ..AbsInfo::default() },
            AbsInfo { maximum: 15725, ..AbsInfo::default() },
        ], crate::platform::PenTransform::REMARKABLE));
        let mut input = Input::over(vec![stylus, finger], Watch::PagesAndTouch);
        input.x_max = 767; input.y_max = 1023;
        let mut out = Vec::new();
        input.feed(0, EV_KEY, 320, 1, &mut out);
        for (k, c, v) in [(EV_KEY, BTN_TOUCH, 1), (EV_ABS, ABS_MT_POSITION_X, 200),
            (EV_ABS, ABS_MT_POSITION_Y, 300), (EV_SYN, SYN_REPORT, 0)] {
            input.feed(1, k, c, v, &mut out);
        }
        assert!(out.is_empty(), "a palm must not press while the pen is nearby");
        for (k, c, v) in [(EV_KEY, BTN_TOUCH, 1), (EV_SYN, SYN_REPORT, 0),
            (EV_KEY, BTN_TOUCH, 0), (EV_SYN, SYN_REPORT, 0), (EV_KEY, 320, 0)] {
            input.feed(0, k, c, v, &mut out);
        }
        assert_eq!(out, vec![Event::TouchDown { x: 767, y: 0 }, Event::TouchUp { x: 767, y: 0 }]);
        input.feed(1, EV_KEY, BTN_TOUCH, 0, &mut out);
        input.feed(1, EV_SYN, SYN_REPORT, 0, &mut out);
        assert_eq!(out.len(), 2, "the suppressed palm release must not click");
    }

    fn with_remote() -> Input {
        Input::over(vec![remote()], Watch::PagesAndTouch)
    }

    /// KOReader's set, held to exactly: the eleven codes and the way each of
    /// them turns.
    ///
    /// Written out here a second time on purpose. The table in the file is
    /// what the device runs and this is what the round adopted, so a code
    /// quietly added, dropped or turned round shows up as a difference
    /// between two lists rather than as a remote that does the wrong thing in
    /// somebody's hands.
    #[test]
    fn the_key_set_is_the_one_the_round_adopted() {
        let want: &[(u16, Turn)] = &[
            (28, Turn::Forward),  // KEY_ENTER
            (57, Turn::Forward),  // KEY_SPACE
            (96, Turn::Forward),  // KEY_KPENTER
            (103, Turn::Back),    // KEY_UP
            (104, Turn::Back),    // KEY_PAGEUP
            (105, Turn::Back),    // KEY_LEFT
            (106, Turn::Forward), // KEY_RIGHT
            (108, Turn::Forward), // KEY_DOWN
            (109, Turn::Forward), // KEY_PAGEDOWN
            (114, Turn::Forward), // KEY_VOLUMEDOWN
            (115, Turn::Back),    // KEY_VOLUMEUP
        ];
        for (code, dir) in want {
            assert_eq!(
                turner(*code).map(|(t, _)| t),
                Some(*dir),
                "key code {code} must turn the page {}",
                dir.word()
            );
        }
        assert_eq!(want.len(), TURNER_KEYS.len(), "the table has grown or shrunk");
    }

    /// The device's own two keys are NOT in the turner set, and that is the
    /// whole reason both sets can live in one file.
    ///
    /// 193 and 194 are KEY_F23 and KEY_F24, which is what this board's device
    /// tree gives its page buttons; 104 and 109 are what evdev calls page up
    /// and page down and what a remote actually sends. A table that had
    /// swallowed the first pair would have taken the hardware's long press
    /// away, which is the way out of a book.
    #[test]
    fn the_hardware_keys_are_not_turner_keys() {
        assert_eq!(turner(KEY_PAGEUP), None, "KEY_F23 is the board's own top key");
        assert_eq!(turner(KEY_PAGEDOWN), None, "KEY_F24 is the board's own bottom key");
        assert_eq!(turner(KEY_POWER), None);
        assert_eq!(turner(BTN_TOUCH), None);
        assert_eq!(turner(1), None, "KEY_ESC is not a page turn");
    }

    #[test]
    fn a_turner_press_turns_a_page_and_nothing_else_does() {
        let mut i = with_remote();
        let mut out = Vec::new();
        let now = std::time::Instant::now();

        i.feed_at(0, EV_KEY, KEY_TURN_PAGEDOWN, 1, now, &mut out);
        assert_eq!(out, vec![Event::PageDown { long: false }], "the press is the page turn");

        out.clear();
        i.feed_at(0, EV_KEY, KEY_TURN_PAGEDOWN, 0, now, &mut out);
        assert_eq!(out, vec![], "and the release is not a second one");

        // AUTOREPEAT IS A BUTTON STILL HELD. The panel takes a third of a
        // second to draw a page; a held button repeating at the kernel's rate
        // would be a book flicking past.
        out.clear();
        i.feed_at(0, EV_KEY, KEY_TURN_PAGEDOWN, 2, now, &mut out);
        assert_eq!(out, vec![]);
    }

    #[test]
    fn every_key_in_the_set_turns_the_page_the_way_the_table_says() {
        let now = std::time::Instant::now();
        for (code, dir, name) in TURNER_KEYS {
            let mut i = with_remote();
            let mut out = Vec::new();
            i.feed_at(0, EV_KEY, *code, 1, now, &mut out);
            let want = match dir {
                Turn::Back => Event::PageUp { long: false },
                Turn::Forward => Event::PageDown { long: false },
            };
            assert_eq!(out, vec![want], "{name} must turn the page {}", dir.word());
        }
    }

    /// Volume up goes back and volume down goes forward, which is the one
    /// pair a reader would notice getting backwards.
    #[test]
    fn the_volume_pair_reads_the_way_every_remote_assumes() {
        let now = std::time::Instant::now();
        let mut i = with_remote();
        let mut out = Vec::new();
        i.feed_at(0, EV_KEY, KEY_VOLUMEUP, 1, now, &mut out);
        i.feed_at(0, EV_KEY, KEY_VOLUMEDOWN, 1, now, &mut out);
        assert_eq!(
            out,
            vec![Event::PageUp { long: false }, Event::PageDown { long: false }]
        );
    }

    #[test]
    fn a_key_this_does_not_know_is_ignored_rather_than_guessed_at() {
        let mut i = with_remote();
        let mut out = Vec::new();
        let now = std::time::Instant::now();
        // KEY_PLAYPAUSE, which a media remote sends and this round does not
        // read. Round 34b's player may; this layer must not invent a meaning
        // for it in the meantime.
        i.feed_at(0, EV_KEY, 164, 1, now, &mut out);
        i.feed_at(0, EV_KEY, 164, 0, now, &mut out);
        assert_eq!(out, vec![]);
        assert!(i.devices[0].unknown_logged, "and it is said once, for this device");

        // The device is not spoiled by it: a key it does know still works.
        i.feed_at(0, EV_KEY, KEY_SPACE, 1, now, &mut out);
        assert_eq!(out, vec![Event::PageDown { long: false }]);
    }

    /// A node that carries this board's own page keys AND turner keys is the
    /// hardware first. Its long press has to survive, because holding a page
    /// button is the way out of a book.
    #[test]
    fn the_boards_own_keys_win_on_a_node_that_offers_both() {
        let mut d = remote();
        d.path = "/dev/input/event0".to_string();
        let mut i = Input::over(vec![d], Watch::PagesAndTouch);
        let mut out = Vec::new();
        let t0 = std::time::Instant::now();
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 1, t0, &mut out);
        assert_eq!(out, vec![], "the hardware key is classified on its release");
        i.feed_at(0, EV_KEY, KEY_PAGEUP, 0, t0 + std::time::Duration::from_millis(900), &mut out);
        assert_eq!(
            out,
            vec![Event::PageUp { long: true }],
            "and its long press is still a long press"
        );
    }

    /// The first key that maps is said once, and only once, so a bench
    /// session can grep for it and a media cluster cannot fill the log.
    #[test]
    fn the_first_mapped_key_is_named_once_per_device() {
        let mut i = with_remote();
        let mut out = Vec::new();
        let now = std::time::Instant::now();
        assert!(!i.devices[0].turner_logged);
        i.feed_at(0, EV_KEY, KEY_RIGHT, 1, now, &mut out);
        assert!(i.devices[0].turner_logged);
        i.feed_at(0, EV_KEY, KEY_LEFT, 1, now, &mut out);
        assert!(i.devices[0].turner_logged, "still once, not twice");
        assert_eq!(
            out,
            vec![Event::PageDown { long: false }, Event::PageUp { long: false }],
            "and the logging changes nothing about what comes out"
        );
    }

    /// A node nothing marked as a turner reads none of these keys. This is
    /// what keeps the power-key node and the touchscreen out of it.
    #[test]
    fn a_node_that_is_not_a_turner_says_nothing_to_a_turner_key() {
        let mut d = remote();
        d.turner = false;
        let mut i = Input::over(vec![d], Watch::PagesAndTouch);
        let mut out = Vec::new();
        let now = std::time::Instant::now();
        i.feed_at(0, EV_KEY, KEY_TURN_PAGEDOWN, 1, now, &mut out);
        assert_eq!(out, vec![]);
    }
}

#[cfg(test)]
mod hotplug_tests {
    use super::*;

    /// One `struct inotify_event`, packed as the kernel packs it: wd, mask,
    /// cookie, len, then the name NUL-padded to the record's alignment.
    fn record(mask: u32, name: &str) -> Vec<u8> {
        let mut name_bytes = name.as_bytes().to_vec();
        name_bytes.push(0);
        while name_bytes.len() % 16 != 0 {
            name_bytes.push(0);
        }
        let mut v = Vec::new();
        v.extend_from_slice(&1i32.to_ne_bytes());
        v.extend_from_slice(&mask.to_ne_bytes());
        v.extend_from_slice(&0u32.to_ne_bytes());
        v.extend_from_slice(&(name_bytes.len() as u32).to_ne_bytes());
        v.extend_from_slice(&name_bytes);
        v
    }

    fn node(path: &str) -> Device {
        Device {
            file: File::open("/dev/null").expect("/dev/null"),
            path: path.to_string(),
            touch: false,
            home: false,
            home_down: false, power_down: false,
            pen: None, pen_pump: None,
            pointer_owned: false,            power: false,
            turner: true,
            keyboard: false, keyboard_dropped: false,
            touch_state: Touch::default(),
            silence: Silence::off(),
            read_error_logged: false,
            turner_logged: false,
            unknown_logged: false,
        }
    }

    #[test]
    fn a_created_event_node_is_news() {
        assert_eq!(
            read_changes(&record(libc::IN_CREATE, "event7")),
            vec![NodeChange::Appeared("/dev/input/event7".to_string())]
        );
    }

    /// IN_ATTRIB is the second chance at a create: devtmpfs makes the node
    /// and sets its mode afterwards, and a create we lost the race with opens
    /// nothing at all.
    #[test]
    fn an_attribute_change_is_the_second_chance_at_a_create() {
        assert_eq!(
            read_changes(&record(libc::IN_ATTRIB, "event7")),
            vec![NodeChange::Appeared("/dev/input/event7".to_string())]
        );
    }

    #[test]
    fn a_removed_node_is_news_of_the_other_kind() {
        assert_eq!(
            read_changes(&record(libc::IN_DELETE, "event7")),
            vec![NodeChange::Gone("/dev/input/event7".to_string())]
        );
    }

    /// /dev/input holds more than event nodes, and none of the rest is one
    /// this reads.
    #[test]
    fn mice_and_by_path_are_not_event_nodes() {
        for name in ["mice", "mouse0", "by-path", "js0"] {
            assert_eq!(
                read_changes(&record(libc::IN_CREATE, name)),
                vec![],
                "{name} is not an event node"
            );
        }
    }

    #[test]
    fn several_records_in_one_read_are_all_read() {
        let mut buf = record(libc::IN_CREATE, "event7");
        buf.extend(record(libc::IN_CREATE, "mice"));
        buf.extend(record(libc::IN_DELETE, "event7"));
        buf.extend(record(libc::IN_CREATE, "event8"));
        assert_eq!(
            read_changes(&buf),
            vec![
                NodeChange::Appeared("/dev/input/event7".to_string()),
                NodeChange::Gone("/dev/input/event7".to_string()),
                NodeChange::Appeared("/dev/input/event8".to_string()),
            ]
        );
    }

    /// A short read cuts a record in half. What is whole is read and the rest
    /// is dropped: a name reconstructed out of a truncated record would be a
    /// path this process then tried to open.
    #[test]
    fn a_truncated_record_is_dropped_rather_than_guessed_at() {
        let mut buf = record(libc::IN_CREATE, "event7");
        let whole = buf.len();
        buf.extend(record(libc::IN_CREATE, "event8"));
        buf.truncate(whole + INOTIFY_HEADER + 3);
        assert_eq!(
            read_changes(&buf),
            vec![NodeChange::Appeared("/dev/input/event7".to_string())]
        );
        // And a header that is not even whole.
        assert_eq!(read_changes(&[0u8; 5]), vec![]);
        assert_eq!(read_changes(&[]), vec![]);
    }

    /// The bug this bookkeeping exists to avoid: IN_CREATE and IN_ATTRIB
    /// arrive for the same node, and a second Device on one path would
    /// deliver every press of that remote twice.
    #[test]
    fn a_node_already_open_is_not_opened_twice() {
        let mut i = Input::over(vec![node("/dev/input/event7")], Watch::PagesAndTouch);
        let again = NodeChange::Appeared("/dev/input/event7".to_string());
        assert_eq!(i.node_changed(again), Decided::AlreadyOpen);
        assert_eq!(i.devices.len(), 1, "one node, one reader");
    }

    #[test]
    fn a_node_that_goes_is_dropped_and_only_once() {
        let mut i = Input::over(
            vec![node("/dev/input/event7"), node("/dev/input/event8")],
            Watch::PagesAndTouch,
        );
        assert_eq!(
            i.node_changed(NodeChange::Gone("/dev/input/event7".to_string())),
            Decided::Dropped
        );
        assert_eq!(i.devices.len(), 1);
        assert_eq!(i.devices[0].path, "/dev/input/event8", "and the other one is untouched");
        // A remote switched off announces its node once; a second removal of
        // the same path is news about nothing.
        assert_eq!(
            i.node_changed(NodeChange::Gone("/dev/input/event7".to_string())),
            Decided::NotOurs
        );
        assert_eq!(i.devices.len(), 1);
    }

    /// A node that cannot be opened, or that offers nothing this reads, is
    /// not added and is not an error either. `/dev/input/event-nonesuch` does
    /// not exist on any machine, which is exactly the case.
    #[test]
    fn a_node_that_will_not_open_is_not_added() {
        let mut i = Input::over(Vec::new(), Watch::PagesAndTouch);
        assert_eq!(
            i.node_changed(NodeChange::Appeared("/dev/input/event-nonesuch".to_string())),
            Decided::Opened(false)
        );
        assert!(i.devices.is_empty());
    }

    /// The watch descriptor joins the poll set, which is what makes a remote
    /// that connects during an idle wait open before its first key press
    /// rather than at whatever wakes the loop next.
    ///
    /// Proven with a pipe standing in for the inotify descriptor, the same
    /// way the terminal's half of the wait is proven above: what is under
    /// test is that the descriptor reaches the pollfd array at all.
    #[test]
    fn the_watch_descriptor_wakes_the_wait() {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: pipe writes exactly two descriptors into the array.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let (read_end, write_end) = (fds[0], fds[1]);

        let mut input = Input::over(Vec::new(), Watch::PagesAndTouch);
        // SAFETY: read_end is ours and the File takes it over.
        input.hotplug = Some(unsafe { <File as std::os::unix::io::FromRawFd>::from_raw_fd(read_end) });

        let start = std::time::Instant::now();
        input.wait(&[], 60);
        assert!(start.elapsed().as_millis() >= 50, "an empty watch must not wake it early");

        let one = b"x";
        // SAFETY: writing one byte to a pipe we own.
        assert_eq!(unsafe { libc::write(write_end, one.as_ptr() as *const libc::c_void, 1) }, 1);
        let start = std::time::Instant::now();
        input.wait(&[], 2_000);
        assert!(
            start.elapsed().as_millis() < 500,
            "a node appearing must wake the loop, not wait out the timeout"
        );

        // SAFETY: the write end is ours and is not used again. The read end
        // belongs to the File in `input` and is closed with it.
        unsafe {
            libc::close(write_end);
        }
    }
}

#[cfg(test)]
mod reopen_touch_tests {
    use super::*;
    #[test]
    fn first_tap_after_handover_can_reuse_both_kernel_coordinates() {
        let mut touch=Touch { protocol_b:true,..Touch::default() };
        touch.seed_slot_axes(1,&[20,380],&[30,574]);
        let mut events=Vec::new();
        touch.feed(EV_SYN,SYN_REPORT,0,&mut events);
        assert!(events.is_empty(),"seeding must not create a contact already held at open");
        touch.feed(EV_ABS,ABS_MT_TRACKING_ID,17,&mut events);
        touch.feed(EV_SYN,SYN_REPORT,0,&mut events);
        assert_eq!(events,vec![Event::TouchDown { x:380,y:574 }]);
        events.clear();
        touch.feed(EV_ABS,ABS_MT_TRACKING_ID,-1,&mut events);
        touch.feed(EV_SYN,SYN_REPORT,0,&mut events);
        assert_eq!(events,vec![Event::TouchUp { x:380,y:574 }]);
    }
}

// ---------------------- the touch node's silences, round 4 and its fix pass
//
// The clock is injected rather than slept through, exactly as the chord's and
// the inhibit window's tests are: the rule is a duration and a sleep long
// enough to walk it honestly would put five seconds into every test run.
//
// AND THE EVENTS ARE THE EVENTS A NODE REALLY SENDS. Round 4's tests walked
// single synthetic records a multitouch node cannot produce, which is exactly
// why they passed while the rule fired on every page turn. The regression
// test below drives a whole protocol-B tap, record by record, in the order
// and with the contact state `feed_at` reads.
#[cfg(test)]
mod silence_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// One touch node with an armed watcher, as `open_node` builds it on the
    /// board whose controller blanks.
    fn touch_node() -> Device {
        Device {
            file: File::open("/dev/null").expect("/dev/null"),
            path: "/dev/input/event1".to_string(),
            touch: true,
            home: false,
            home_down: false,
            power_down: false,
            pen: None,
            pen_pump: None,
            pointer_owned: false,
            power: false,
            turner: false,
            keyboard: false, keyboard_dropped: false,
            touch_state: Touch { protocol_b: true, ..Touch::default() },
            silence: Silence::armed(),
            read_error_logged: false,
            turner_logged: false,
            unknown_logged: false,
        }
    }

    /// The records one finger landing at (x, y) puts on the wire, protocol B,
    /// in order. The lift is [`lift`].
    fn land(x: i32, y: i32) -> Vec<(u16, u16, i32)> {
        vec![
            (EV_ABS, ABS_MT_SLOT, 0),
            (EV_ABS, ABS_MT_TRACKING_ID, 77),
            (EV_ABS, ABS_MT_POSITION_X, x),
            (EV_ABS, ABS_MT_POSITION_Y, y),
            (EV_KEY, BTN_TOUCH, 1),
            (EV_SYN, SYN_REPORT, 0),
        ]
    }

    fn lift() -> Vec<(u16, u16, i32)> {
        vec![
            (EV_ABS, ABS_MT_TRACKING_ID, -1),
            (EV_KEY, BTN_TOUCH, 0),
            (EV_SYN, SYN_REPORT, 0),
        ]
    }

    /// Drive one record through the node exactly as `feed_at` does: the quiet
    /// first, on the contact state the node went quiet in, then the decode.
    fn record(d: &mut Device, now: Instant, ev: (u16, u16, i32)) -> Option<Duration> {
        let quiet = d.quiet_at(now);
        let mut out = Vec::new();
        d.touch_state.feed(ev.0, ev.1, ev.2, &mut out);
        quiet
    }

    /// Every record of one whole tap, a tenth of a millisecond apart as the
    /// controller sends them, and every line it produced.
    fn tap(d: &mut Device, at: Instant, x: i32, y: i32) -> Vec<Duration> {
        let mut said = Vec::new();
        for (i, ev) in land(x, y).into_iter().chain(lift()).enumerate() {
            if let Some(quiet) = record(d, at + Duration::from_micros(100 * i as u64), ev) {
                said.push(quiet);
            }
        }
        said
    }

    // ------------------------------------------------ the fault this catches

    #[test]
    fn a_reader_tapping_and_pausing_is_never_named() {
        // THE REGRESSION, and it is the whole reason this pass exists. Three
        // taps with long reading pauses between them: a page turn, a think,
        // a page turn. Under the run-up rule every tap after the first put a
        // line in the journal claiming a tap had been lost.
        let mut d = touch_node();
        let t0 = Instant::now();
        assert!(tap(&mut d, t0, 600, 900).is_empty(), "the first tap says nothing");
        assert!(
            tap(&mut d, t0 + Duration::from_secs(9), 600, 900).is_empty(),
            "nine seconds of reading between two taps is reading"
        );
        assert!(
            tap(&mut d, t0 + Duration::from_secs(70), 600, 900).is_empty(),
            "and so is a minute of it"
        );
    }

    #[test]
    fn a_whole_tap_leaves_nothing_in_flight() {
        // What the rule above is gated on, checked against the decode rather
        // than assumed: a finger that landed is in flight, and the lift ends
        // it. Nothing here is synthetic - these are the records the panel
        // sends.
        let mut d = touch_node();
        assert!(!d.touch_state.in_flight(), "an idle node holds no contact");
        let mut out = Vec::new();
        for ev in land(600, 900) {
            d.touch_state.feed(ev.0, ev.1, ev.2, &mut out);
        }
        assert!(d.touch_state.in_flight(), "a finger is on the glass");
        for ev in lift() {
            d.touch_state.feed(ev.0, ev.1, ev.2, &mut out);
        }
        assert!(!d.touch_state.in_flight(), "and the lift ended it");
    }

    #[test]
    fn a_blanking_in_the_middle_of_a_stroke_is_named_with_its_length() {
        // The fault itself: the finger lands, the controller stops for two
        // and a half seconds, and then the node speaks again.
        let mut d = touch_node();
        let t0 = Instant::now();
        let mut last = t0;
        for (i, ev) in land(600, 900).into_iter().enumerate() {
            last = t0 + Duration::from_micros(100 * i as u64);
            assert_eq!(record(&mut d, last, ev), None, "nothing is wrong yet");
        }
        let back = last + Duration::from_millis(2_500);
        assert_eq!(
            record(&mut d, back, (EV_ABS, ABS_MT_POSITION_X, 601)),
            Some(Duration::from_millis(2_500)),
            "the silence is named when the node speaks again, with its length"
        );
        // ONE LINE PER SILENCE. The records that follow are a live node.
        assert_eq!(record(&mut d, back + Duration::from_micros(100), (EV_ABS, ABS_MT_POSITION_Y, 901)), None);
        assert_eq!(record(&mut d, back + Duration::from_micros(200), (EV_SYN, SYN_REPORT, 0)), None);
    }

    #[test]
    fn a_second_blanking_in_the_same_stroke_is_named_too() {
        // Repeated blanking is this fault at its worst, so it has to be
        // countable. The run-up rule could not name the second one at all.
        let mut d = touch_node();
        let t0 = Instant::now();
        let mut last = t0;
        for (i, ev) in land(600, 900).into_iter().enumerate() {
            last = t0 + Duration::from_micros(100 * i as u64);
            record(&mut d, last, ev);
        }
        let first = last + Duration::from_millis(2_500);
        assert_eq!(
            record(&mut d, first, (EV_ABS, ABS_MT_POSITION_X, 601)),
            Some(Duration::from_millis(2_500))
        );
        let second = first + Duration::from_millis(3_100);
        assert_eq!(
            record(&mut d, second, (EV_ABS, ABS_MT_POSITION_X, 602)),
            Some(Duration::from_millis(3_100)),
            "the second blanking of the same stroke is its own line"
        );
    }

    #[test]
    fn a_press_still_waiting_for_a_coordinate_counts_as_in_flight() {
        // A blanking that hit at the very start of a touch, before the panel
        // said where. `Touch` holds the press across samples waiting for a
        // coordinate, and that held press is a stroke in flight.
        let mut d = touch_node();
        let t0 = Instant::now();
        let mut last = t0;
        let start = [(EV_ABS, ABS_MT_SLOT, 0), (EV_KEY, BTN_TOUCH, 1), (EV_SYN, SYN_REPORT, 0)];
        for (i, ev) in start.into_iter().enumerate() {
            last = t0 + Duration::from_micros(100 * i as u64);
            record(&mut d, last, ev);
        }
        assert!(d.touch_state.in_flight(), "a press with no coordinate is still a press");
        assert_eq!(
            record(&mut d, last + Duration::from_millis(2_400), (EV_ABS, ABS_MT_POSITION_X, 600)),
            Some(Duration::from_millis(2_400))
        );
    }

    // ------------------------------------------------------ the bounds

    #[test]
    fn a_gap_inside_the_bound_is_not_a_silence() {
        let t0 = Instant::now();
        let mut s = Silence::armed();
        s.note(t0, true);
        // Exactly two seconds is not MORE than two seconds.
        assert_eq!(s.note(t0 + SILENCE_AFTER, true), None);
        let mut s = Silence::armed();
        s.note(t0, true);
        assert_eq!(
            s.note(t0 + SILENCE_AFTER + Duration::from_millis(1), true),
            Some(SILENCE_AFTER + Duration::from_millis(1)),
            "one millisecond past the bound is past the bound"
        );
    }

    #[test]
    fn a_long_quiet_with_no_touch_in_flight_is_a_reader_reading() {
        // The same gap, the same watcher, and the only difference is whether
        // the node had a finger down when it went quiet.
        let t0 = Instant::now();
        let mut s = Silence::armed();
        s.note(t0, false);
        assert_eq!(s.note(t0 + Duration::from_secs(30), false), None);
        let mut s = Silence::armed();
        s.note(t0, true);
        assert_eq!(s.note(t0 + Duration::from_secs(30), true), Some(Duration::from_secs(30)));
    }

    #[test]
    fn an_unarmed_watcher_measures_nothing_at_all() {
        // Every board but the one whose controller blanks, and every node
        // that is not a touchscreen. The same transcript that names a
        // silence above says nothing here.
        let mut s = Silence::off();
        let t0 = Instant::now();
        assert_eq!(s.note(t0, true), None);
        assert_eq!(s.note(t0 + Duration::from_millis(20), true), None);
        assert_eq!(s.note(t0 + Duration::from_secs(5), true), None);
    }

    #[test]
    fn a_fresh_watcher_after_a_sleep_charges_nothing_for_the_sleep() {
        // The display being awake is structural: a session drops its Input
        // before it suspends and opens a fresh one after. This is what that
        // fresh one does with its first event, however long the tablet was
        // away and whatever the old one was holding.
        let t0 = Instant::now();
        let mut before = Silence::armed();
        before.note(t0, true);
        let mut after = Silence::armed();
        assert_eq!(after.note(t0 + Duration::from_secs(3_600), true), None);
    }

    #[test]
    fn a_node_that_is_not_a_touchscreen_is_never_measured() {
        // `open_node` arms a watcher only on a touch node and only on the
        // board whose controller blanks, and `quiet_at` refuses a node that
        // is not a touchscreen whatever its watcher says. A build host is no
        // board, so every Device the other tests build is off as well.
        let mut d = touch_node();
        d.touch = false;
        let t0 = Instant::now();
        assert_eq!(d.quiet_at(t0), None);
        assert_eq!(d.quiet_at(t0 + Duration::from_secs(5)), None);
    }
}

#[cfg(test)]
mod clock_tests {
    #[test]
    fn the_monotonic_clock_only_goes_forwards() {
        let first = super::monotonic_ms();
        let second = super::monotonic_ms();
        assert!(second >= first, "{first} then {second}");
        assert!(first > 0, "a board with no answer from CLOCK_MONOTONIC reads 0");
    }
}
