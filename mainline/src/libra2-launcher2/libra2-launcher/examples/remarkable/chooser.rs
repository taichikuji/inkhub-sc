//! What the boot chooser decides, with no panel and no node anywhere in it.
//!
//! The chooser is one frame and one tap: `remarkable-boot-touch` finds a
//! finger on the glass at power-on, execs `remarkable-boot-chooser` with the
//! node's path, the slot count it read and the path of `chooser.pgm`, and the
//! program that replaces it asks which system to start. Its answer is its
//! exit status, which is the probe's, which is what `select.sh` reads: 3 is
//! InkHub, 0 is stock and 2 is unavailable. It never answers 1, because 1 is
//! the probe's own "no contact" and is the boot that still runs the startup
//! preference and the boot counter.
//!
//! Everything in this module is a pure function over values. The tiles come
//! from the panel's size, the reading comes from records the caller hands it
//! one at a time, the draw takes a [`PanelSink`] and the bytes of a surface,
//! and the sequence takes its four steps as closures. So the whole of it runs
//! off a tablet, which is where it is tested.

use std::io;
use std::path::Path;
use std::time::Duration;

use libra2_ui::display::PanelSink;
use libra2_ui::mxcfb::{MxcfbRect, UPDATE_MODE_FULL, WAVEFORM_MODE_GC16};

/// The owner chose InkHub on the glass.
///
/// A fourth code beside the probe's three, and it has to be a fourth: exit 1
/// is "no contact", which is the boot that reads `preferences/startup` and
/// spends the counter, and neither of those may happen on a boot somebody
/// answered by hand.
pub const EXIT_INKHUB: i32 = 3;
/// Stock: the tile, the bound, the deadline, a refused draw, a read error and
/// a missing asset all leave with this, because they all mean the same thing.
/// It is the answer the finger hold gave before the chooser existed.
pub const EXIT_STOCK: i32 = 0;
/// Not a board this program knows. The probe's own 2, for the same reason.
pub const EXIT_UNAVAILABLE: i32 = 2;
/// Nobody answered: the probe's own 1, "no contact", so the boot reads
/// `preferences/startup` exactly as a boot nobody held does.
///
/// Added 23 September 2026. The reMarkable 2 came up on stock that morning
/// with nobody at the glass: its probe read one slot held at boot (a thumb on
/// the edge while the power key was pressed, or a contact the controller
/// reported that never lifted), the chooser drew, nobody touched it, and the
/// expiry answered stock. Justin's ruling the same day: the tablet wakes into
/// its default. So an expiry with no contact on the glass at all, whole or
/// unstarted, is no answer, and no answer is the ordinary boot.
pub const EXIT_UNANSWERED: i32 = 1;

/// How long the question stands, measured from the frame landing.
///
/// Fifteen seconds is a starting value and the bench may move it. What expiry
/// answers is `on_expiry`'s: stock when somebody touched the glass in the
/// question (the finger hold's old answer), and the startup preference when
/// nobody did, so an unattended tablet ends in its default.
pub const BOUND: Duration = Duration::from_secs(15);

/// The absolute deadline, measured from exec.
///
/// It bounds the open, the drive, the node open and the wait, and nothing
/// after them: 1.7 s for the open with its init clear (measured at 1,585 ms
/// on this board), 0.7 s for one GC16 full (55 phases), 15.0 s for the wait,
/// which is 17.4, and the 2.6 s left over is the margin the two measured
/// numbers may grow into. The quiesce is outside it because the crate gives a
/// caller no way to bound it: `Display::quiesce` takes no argument and uses
/// `FLUSH_TIMEOUT`, thirty seconds. `inkhub-select.service.rm2` budgets 90 s
/// for the whole start with that in it.
pub const DEADLINE: Duration = Duration::from_secs(20);

/// The gap tools/gen-splash.py sets between the parts of a composition, and
/// the cap height it sets a name at (its `GAP` and `CAP_HEIGHT`).
///
/// THESE TWO NUMBERS ARE THE HIT TEST. The band under the pair is a gap, the
/// sentence and a gap, and the split is the panel's own midline, which is
/// exactly what `chooser_layout()` in that generator lays the picture out
/// with. A drift between the two files is a tap that starts the other system,
/// so the numbers the generator prints (split 936, band 188 on this panel)
/// are asserted here as well.
const ASSET_GAP: usize = 72;
const ASSET_CAP_HEIGHT: usize = 44;

/// Which system a tile names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    /// The top half of the glass: InkHub.
    Top,
    /// The bottom half, down to the sentence: reMarkable, which is stock.
    Bottom,
}

/// What the chooser answers with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    InkHub,
    Stock,
    /// Nobody answered; the boot runs the startup preference.
    Unanswered,
}

/// What the question answers when its time runs out, from the reader's two
/// counts: a contact that started and lifted inside the question (`whole`)
/// and a lift of one that started before it (`unstarted`). Either means a
/// person was at the glass and did not pick, and that stays stock, the answer
/// a held finger has always had. Neither means nobody was there.
pub fn on_expiry(whole: u32, unstarted: u32) -> Choice {
    if whole == 0 && unstarted == 0 { Choice::Unanswered } else { Choice::Stock }
}

impl Choice {
    /// The exit status this answer leaves with.
    pub fn status(self) -> i32 {
        match self {
            Choice::InkHub => EXIT_INKHUB,
            Choice::Stock => EXIT_STOCK,
            Choice::Unanswered => EXIT_UNANSWERED,
        }
    }

    /// The word for the journal.
    pub fn word(self) -> &'static str {
        match self {
            Choice::InkHub => "InkHub",
            Choice::Stock => "reMarkable",
            Choice::Unanswered => "nobody, so the startup preference",
        }
    }
}

/// What ended the wait, for the one line the chooser prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// A lift inside a tile.
    Tap,
    /// Fifteen seconds from the frame, with nobody answering.
    Bound,
    /// Twenty seconds from exec, which the open and the drive also spend.
    Deadline,
    /// The node would not be read, which is stock and says so.
    ReadError,
    /// A stop was asked for while the question stood. The unit does not do
    /// this, but the bench runs this binary by hand and Ctrl-C there is the
    /// same request with the same panel held.
    Stopped,
}

impl Ended {
    pub fn word(self) -> &'static str {
        match self {
            Ended::Tap => "lift in tile",
            Ended::Bound => "bound",
            Ended::Deadline => "deadline",
            Ended::ReadError => "read error",
            Ended::Stopped => "stopped",
        }
    }
}

/// The two tiles, in the panel's own frame.
///
/// Full width and stacked rather than side by side, and that is not a taste:
/// the axis this board mirrors is y (`inkhub_platform::REMARKABLE2`,
/// `mirror_y: true`), which is the axis this hit test uses, so a mirror that
/// went wrong starts the other system, which is loud and recoverable by
/// another held finger, rather than landing a tap half a tile away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tiles {
    pub width: usize,
    pub height: usize,
    /// The panel's midline: above it is the top tile.
    pub split: usize,
    /// The strip at the foot that carries the sentence. Everything in it is
    /// outside both tiles, which is what makes "a lift outside both is no
    /// answer" a case that can happen at all.
    pub band: usize,
}

impl Tiles {
    pub fn for_panel(width: usize, height: usize) -> Self {
        Self { width, height, split: height / 2, band: 2 * ASSET_GAP + ASSET_CAP_HEIGHT }
    }

    /// Which tile a point in the panel's frame is in, or none.
    pub fn at(&self, x: f32, y: f32) -> Option<Tile> {
        if !(x >= 0.0 && x < self.width as f32) {
            return None;
        }
        if !(y >= 0.0) {
            return None;
        }
        let y = y as usize;
        if y < self.split {
            Some(Tile::Top)
        } else if y < self.height.saturating_sub(self.band) {
            Some(Tile::Bottom)
        } else {
            None
        }
    }
}

/// One record off the node, as the kernel hands it over: type, code, value.
///
/// The reader is driven one of these at a time and never a whole gesture,
/// because that is what the kernel does. Round 4 had to correct its own first
/// tests for exactly this (docs/ports/remarkable-2.md, "The touch node's
/// silences"): a decoder fed whole synthetic gestures passes tests the
/// hardware then fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

pub const EV_SYN: u16 = 0x00;
pub const EV_ABS: u16 = 0x03;
pub const SYN_REPORT: u16 = 0x00;
/// The kernel dropped records from this client's queue: whatever the reader
/// believed about the slots is no longer true.
pub const SYN_DROPPED: u16 = 0x03;
pub const ABS_MT_SLOT: u16 = 0x2f;
pub const ABS_MT_POSITION_X: u16 = 0x35;
pub const ABS_MT_POSITION_Y: u16 = 0x36;
pub const ABS_MT_TRACKING_ID: u16 = 0x39;

#[derive(Debug, Clone, Copy, Default)]
struct Slot {
    /// True once THIS process has seen the tracking id go non-negative.
    down: bool,
    /// The tile the down landed in, or none when it landed outside both.
    start: Option<Tile>,
    x: Option<i32>,
    y: Option<i32>,
    /// A -1 arrived for this slot and the packet has not ended yet.
    lifting: bool,
}

/// The touch reading, with the rule that makes the held finger structural.
///
/// ONLY A CONTACT THIS READER SAW GO DOWN MAY ANSWER, and a finger held from
/// power-on can never be one. Nothing checks for it: the chooser opens the
/// node after the frame is on the glass, evdev replays no contact state at
/// open, so a finger that landed before that open delivers no down at all.
/// What it does deliver when it comes off is one slot whose tracking id goes
/// to -1 with no start behind it, and the rule for that is one line: a lift
/// for a slot this reader never saw go down is discarded and counted. Reading
/// it the other way would be worse than useless, because a finger resting on
/// the top half through the boot would choose InkHub the instant it came off,
/// before its owner had read the question.
pub struct Reader {
    tiles: Tiles,
    range: (i32, i32, i32, i32),
    size: (usize, usize),
    mirrors: (bool, bool),
    slot: usize,
    slots: Vec<Slot>,
    /// A second contact arrived while one was down, so nothing in this
    /// gesture may answer. It clears when the glass is empty again.
    spoiled: bool,
    whole: u32,
    unstarted: u32,
}

impl Reader {
    /// `range` is the node's own axis range, `size` the panel, `mirrors` the
    /// two flags the profile and the LIBRA2_TOUCH_MIRROR_X/_Y overrides give.
    pub fn new(
        tiles: Tiles,
        range: (i32, i32, i32, i32),
        size: (usize, usize),
        mirrors: (bool, bool),
    ) -> Self {
        Self {
            tiles,
            range,
            size,
            mirrors,
            slot: 0,
            slots: Vec::new(),
            spoiled: false,
            whole: 0,
            unstarted: 0,
        }
    }

    /// Tell the reader where a slot last was, from the kernel's own table.
    ///
    /// PROTOCOL B SENDS AN AXIS ONLY WHEN IT CHANGES, and the kernel
    /// remembers each slot's last coordinates across contacts. The owner taps
    /// the middle of the glass to raise the question and then taps a tile
    /// above or below it: the Y moves and is sent, and the X very often does
    /// not and is not. A reader that began with no coordinates would hold a
    /// Y and no X, place the tap nowhere and answer nothing. So the chooser
    /// reads EVIOCGMTSLOTS for both axes before it judges anything and hands
    /// them in here; a slot never touched this boot reads 0,0 and is
    /// overwritten by its first contact, which sends both.
    pub fn seed(&mut self, slot: usize, x: i32, y: i32) {
        let entry = self.slot_mut(slot);
        entry.x = Some(x);
        entry.y = Some(y);
    }

    /// Whole contacts seen: a down and a lift, both after this reader's own
    /// open.
    pub fn whole(&self) -> u32 { self.whole }

    /// Lifts discarded for want of a down behind them, which on this board is
    /// what the finger held from power-on looks like when it comes off.
    pub fn unstarted(&self) -> u32 { self.unstarted }

    fn slot_mut(&mut self, index: usize) -> &mut Slot {
        if self.slots.len() <= index {
            self.slots.resize(index + 1, Slot::default());
        }
        &mut self.slots[index]
    }

    fn any_down(&self) -> bool { self.slots.iter().any(|s| s.down) }

    /// One record in, and an answer only when a whole contact ended inside a
    /// tile. Everything else, including a second finger, a drag between
    /// tiles, a tap outside both and a lift with no down behind it, is no
    /// answer yet and the wait carries on.
    pub fn record(&mut self, record: Record) -> Option<Choice> {
        match (record.kind, record.code) {
            (EV_ABS, ABS_MT_SLOT) => {
                if record.value >= 0 {
                    self.slot = record.value as usize;
                }
                None
            }
            (EV_ABS, ABS_MT_POSITION_X) => {
                let slot = self.slot;
                self.slot_mut(slot).x = Some(record.value);
                None
            }
            (EV_ABS, ABS_MT_POSITION_Y) => {
                let slot = self.slot;
                self.slot_mut(slot).y = Some(record.value);
                None
            }
            (EV_ABS, ABS_MT_TRACKING_ID) => {
                let slot = self.slot;
                if record.value >= 0 {
                    // A SECOND CONTACT SPOILS THE GESTURE, but the same slot
                    // going down again does not: that is one finger the
                    // controller has re-announced, which is what a lost lift
                    // followed by a second tap looks like, and it has to read
                    // as its own gesture rather than as a drag from the first.
                    let same_slot_again = self.slots.get(slot).is_some_and(|s| s.down);
                    if self.any_down() && !same_slot_again {
                        self.spoiled = true;
                    }
                    let entry = self.slot_mut(slot);
                    entry.down = true;
                    entry.lifting = false;
                    entry.start = None;
                } else {
                    self.slot_mut(slot).lifting = true;
                }
                None
            }
            (EV_SYN, SYN_DROPPED) => {
                // THE QUEUE OVERFLOWED, which an inherited descriptor can do
                // while the owner taps through a boot. What was DOWN is
                // forgotten, so it becomes a lift with no start behind it and
                // the next contact is judged on its own. WHERE each slot last
                // was is kept: protocol B sends an axis only when it changes,
                // so a tap in the column the last one was in carries no X at
                // all, and a reader that forgot the X could not place it.
                for slot in &mut self.slots {
                    slot.down = false;
                    slot.lifting = false;
                    slot.start = None;
                }
                self.spoiled = false;
                None
            }
            (EV_SYN, SYN_REPORT) => self.packet_ended(),
            _ => None,
        }
    }

    /// The end of a packet: a down that has its coordinates now knows which
    /// tile it started in, and a lift is judged.
    fn packet_ended(&mut self) -> Option<Choice> {
        let mut answer = None;
        for index in 0..self.slots.len() {
            let mut slot = self.slots[index];
            if slot.down && slot.start.is_none() {
                // Where this contact began, decided at the end of the packet
                // that carried its tracking id, because that is the packet
                // its coordinates came in. A down outside both tiles is
                // remembered as a start of none: its lift can then match no
                // tile, which is the same rule a drag between tiles meets.
                slot.start = self.tile_of(slot);
                self.slots[index].start = slot.start;
            }
            if !slot.lifting {
                continue;
            }
            // THE SLOT FORGETS THAT IT WAS DOWN AND KEEPS WHERE IT WAS. The
            // kernel keeps each slot's last coordinates across contacts and
            // sends an axis only when it changes, so the next tap in this
            // slot may carry a Y and no X (or neither); a slot wiped to
            // nothing here could not place it and the tap would answer
            // nothing, which is what the first build did.
            self.slots[index] = Slot { x: slot.x, y: slot.y, ..Slot::default() };
            if !slot.down {
                // THE HELD FINGER, COMING OFF. No down behind it, so it is
                // discarded and counted, and it is no answer wherever the
                // slot's last coordinate would have put it.
                self.unstarted += 1;
                continue;
            }
            self.whole += 1;
            let ended = self.tile_of(slot);
            if !self.spoiled && ended.is_some() && ended == slot.start {
                answer = Some(match ended {
                    Some(Tile::Top) => Choice::InkHub,
                    _ => Choice::Stock,
                });
            }
        }
        if !self.any_down() {
            self.spoiled = false;
        }
        answer
    }

    /// Where a slot's last coordinates are on the glass, or none when it
    /// never reported a pair.
    fn tile_of(&self, slot: Slot) -> Option<Tile> {
        let (x, y) = (slot.x?, slot.y?);
        let (lx, ly) = crate::touch::logical(x, y, self.range, self.size, self.mirrors);
        self.tiles.at(lx, ly)
    }
}

/// The asset, read and held against this panel.
///
/// WHAT THE SESSION DOES WITH A MISSING SPLASH AND WHY THIS IS THE OPPOSITE.
/// The session writes one line and carries on, and it is right to: a tablet
/// that would not boot over a picture is worse than a tablet with no picture.
/// Here the picture IS the question, and a chooser that waits fifteen seconds
/// over a blank panel has asked its owner something he cannot see and then
/// answered it for him. So a missing, unreadable or wrong-sized file is one
/// line and stock, with the panel never opened at all, and the refusal an
/// owner should actually meet is `require_payload`'s, on the build host,
/// months before the glass.
pub fn asset_frame(asset: &Path, size: (usize, usize)) -> Result<libra2_ui::face::Grey, String> {
    let bytes = std::fs::read(asset)
        .map_err(|e| format!("{} could not be read: {e}", asset.display()))?;
    let grey = libra2_ui::face::read_pgm(&bytes).map_err(|e| format!("{}: {e}", asset.display()))?;
    if (grey.w, grey.h) != size {
        return Err(format!(
            "{} is {}x{} and this panel is {}x{}",
            asset.display(),
            grey.w,
            grey.h,
            size.0,
            size.1
        ));
    }
    Ok(grey)
}

/// The frame: the asset into the surface, one GC16 full over the whole panel,
/// one bounded wait, and nothing else ever.
///
/// It takes the sink AND the surface because [`PanelSink`] exposes no
/// writable surface at all, so a draw that took only the sink could not put a
/// pixel anywhere. That is also what lets this run against
/// `TestPanel::over(ptr, len)` over a buffer a test owns, with no crate and
/// no device underneath it.
///
/// ONE GC16 FULL AND NO SECOND DRIVE. A TCON that has just opened does not
/// know what the cells hold until a full waveform has run, and a tap is
/// answered by the panel blanking and the chosen system starting rather than
/// by a highlight, which is why the frame says so in its own words.
pub fn draw(
    sink: &dyn PanelSink,
    surface: &mut [u8],
    size: (usize, usize),
    asset: &Path,
    bound: Duration,
) -> Result<(), String> {
    let grey = asset_frame(asset, size)?;
    let wanted = size.0 * size.1 * 2;
    if surface.len() < wanted {
        return Err(format!(
            "the panel surface is {} bytes and this panel is {}x{} at two bytes a pixel, \
             which is {wanted}",
            surface.len(),
            size.0,
            size.1
        ));
    }
    // One u16 per pixel through the shared grey table, which is what the
    // surface carries: `read_surface`'s own words, two bytes per pixel, and
    // the same loop the session's splash runs.
    for (out, &p) in surface.chunks_exact_mut(2).zip(grey.px.iter()) {
        out.copy_from_slice(&libra2_ui::grey::TABLE[p as usize].to_ne_bytes());
    }
    let rect = MxcfbRect { top: 0, left: 0, width: size.0 as u32, height: size.1 as u32 };
    sink.update(rect, WAVEFORM_MODE_GC16, UPDATE_MODE_FULL)
        .map_err(|e| format!("the question would not go on the glass: {e}"))?;
    // BOUNDED BY THE CHOOSER AND NEVER BY THE CRATE. `Display::wait` takes no
    // timeout argument and uses FLUSH_TIMEOUT, thirty seconds; `wait_slice`
    // takes a bound, which is the one place the deadline is enforceable
    // against the merged crate.
    match sink.wait_slice(bound) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "the question did not reach the glass inside {} ms",
            bound.as_millis()
        )),
        Err(e) => Err(format!("the question did not reach the glass: {e}")),
    }
}

/// The chooser's body, as a sequence over its four steps.
///
/// THE QUIESCE IS ON EVERY PATH OUT, which is the whole reason this is
/// written over closures rather than inline: a tap, the bound expiring, the
/// absolute deadline expiring, a read error on the node and a draw that was
/// refused all end with the panel parked and blank and the governor put back,
/// and a test counts the calls. `quiesce` calls `Governor::restore`, which
/// removes `/run/inkhub-startup/governor-previous`, so a chooser that exited
/// without it would leave that record behind and both cores at performance
/// for the session or for xochitl to find.
///
/// AND IT IS CALLED ZERO TIMES ON EVERY `Err` OUT OF THE OPEN, which is one
/// row rather than three: `open_with_surface` runs `check_device` and
/// `real_time_is_available()?` BEFORE `governor.hold()`, so neither of those
/// has a governor to restore, and a `Swtcon::open_with` failure restores the
/// governor itself on its way out. There is no `Display` to quiesce on any of
/// them.
pub fn sequence<P>(
    open: impl FnOnce() -> Result<P, String>,
    draw: impl FnOnce(&P) -> Result<(), String>,
    read: impl FnOnce(&P) -> Result<(Choice, Ended), String>,
    quiesce: impl FnOnce(&P) -> Result<(), String>,
) -> (Choice, Ended, Vec<String>) {
    let mut said = Vec::new();
    let panel = match open() {
        Ok(panel) => panel,
        Err(reason) => {
            said.push(reason);
            return (Choice::Stock, Ended::ReadError, said);
        }
    };
    let outcome = draw(&panel).and_then(|()| read(&panel));
    let put_back = quiesce(&panel);
    let answer = match outcome {
        Ok((choice, ended)) => (choice, ended),
        Err(reason) => {
            said.push(reason);
            (Choice::Stock, Ended::ReadError)
        }
    };
    if let Err(reason) = put_back {
        said.push(reason);
    }
    (answer.0, answer.1, said)
}

/// The composed frame, as a PGM, for the bench flag that writes one.
///
/// The screenshot chord cannot reach this program: it is both page buttons
/// held, this board has no page buttons, and at chooser time there is no
/// session to take a shot in. So the frame is looked at three ways, and this
/// is the third: the pixels the program meant, beside the photograph of the
/// pixels the glass showed.
pub fn dump(path: &Path, grey: &libra2_ui::face::Grey) -> io::Result<()> {
    let mut out = format!("P5\n{} {}\n255\n", grey.w, grey.h).into_bytes();
    out.extend_from_slice(&grey.px);
    std::fs::write(path, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use libra2_ui::display::TestPanel;
    use std::cell::Cell;

    const PANEL: (usize, usize) = (1404, 1872);
    const RANGE: (i32, i32, i32, i32) = (0, 1403, 0, 1871);
    /// This board's own, from the corner taps of 16 September 2026.
    const MIRRORS: (bool, bool) = (false, true);

    fn tiles() -> Tiles { Tiles::for_panel(PANEL.0, PANEL.1) }

    fn reader(mirrors: (bool, bool)) -> Reader { Reader::new(tiles(), RANGE, PANEL, mirrors) }

    fn abs(code: u16, value: i32) -> Record { Record { kind: EV_ABS, code, value } }
    fn syn() -> Record { Record { kind: EV_SYN, code: SYN_REPORT, value: 0 } }

    /// Feed a stream record by record and give back the first answer.
    fn play(reader: &mut Reader, records: &[Record]) -> Option<Choice> {
        let mut answer = None;
        for record in records {
            if let Some(choice) = reader.record(*record) {
                answer = answer.or(Some(choice));
            }
        }
        answer
    }

    /// A whole tap at a sensor coordinate, on one slot.
    fn tap(slot: i32, x: i32, y: i32) -> Vec<Record> {
        vec![
            abs(ABS_MT_SLOT, slot),
            abs(ABS_MT_TRACKING_ID, 100 + slot),
            abs(ABS_MT_POSITION_X, x),
            abs(ABS_MT_POSITION_Y, y),
            syn(),
            abs(ABS_MT_SLOT, slot),
            abs(ABS_MT_TRACKING_ID, -1),
            syn(),
        ]
    }

    /// The sensor y that lands at a given panel y, given mirror_y.
    fn sensor_y(panel_y: i32) -> i32 { 1871 - panel_y }

    #[test]
    fn a_dropped_queue_forgets_the_slots_and_the_next_tap_still_answers() {
        // The descriptor is the probe's since 18 September 2026, so its queue
        // can overflow while the owner taps through the boot. A finger down
        // when that happens must not spoil or answer anything, and the tap
        // after it is judged on its own.
        let mut reader = Reader::new(Tiles::for_panel(1404, 1872), (0, 1403, 0, 1871), (1404, 1872), (false, true));
        // The kernel's table, as the chooser seeds it: the owner's boot taps
        // were in the middle of the glass.
        reader.seed(0, 702, 936);
        assert_eq!(reader.record(abs(ABS_MT_TRACKING_ID, 7)), None);
        assert_eq!(reader.record(abs(ABS_MT_POSITION_X, 700)), None);
        assert_eq!(reader.record(abs(ABS_MT_POSITION_Y, 1700)), None);
        assert_eq!(reader.record(syn()), None);
        assert_eq!(reader.record(Record { kind: EV_SYN, code: SYN_DROPPED, value: 0 }), None);
        // The forgotten finger comes off: a lift with no start behind it.
        assert_eq!(reader.record(abs(ABS_MT_TRACKING_ID, -1)), None);
        assert_eq!(reader.record(syn()), None);
        assert_eq!((reader.whole(), reader.unstarted()), (0, 1));
        // And a whole tap in the top tile (sensor y runs against the panel
        // on this board, so a high sensor y is the top of the glass), in the
        // same column as the last contact, so it carries a Y and NO X.
        assert_eq!(reader.record(abs(ABS_MT_TRACKING_ID, 8)), None);
        assert_eq!(reader.record(abs(ABS_MT_POSITION_Y, 1500)), None);
        assert_eq!(reader.record(syn()), None);
        assert_eq!(reader.record(abs(ABS_MT_TRACKING_ID, -1)), None);
        assert_eq!(reader.record(syn()), Some(Choice::InkHub));
    }

    #[test]
    fn the_tiles_are_the_picture_the_generator_composes() {
        let t = tiles();
        // The two numbers tools/gen-splash.py prints for this panel: split
        // 936, band 188. A drift between them is a tap that starts the other
        // system, which is why both files carry the arithmetic.
        assert_eq!(t.split, 936);
        assert_eq!(t.band, 188);
        assert_eq!(t.at(700.0, 0.0), Some(Tile::Top));
        assert_eq!(t.at(700.0, 935.0), Some(Tile::Top));
        assert_eq!(t.at(700.0, 936.0), Some(Tile::Bottom));
        assert_eq!(t.at(700.0, 1683.0), Some(Tile::Bottom));
        // The band under the pair, which is the only place a tap answers
        // nothing at all.
        assert_eq!(t.at(700.0, 1684.0), None);
        assert_eq!(t.at(700.0, 1871.0), None);
        assert_eq!(t.at(-1.0, 100.0), None);
        assert_eq!(t.at(1404.0, 100.0), None);
    }

    #[test]
    fn a_lift_inside_a_tile_answers_and_the_axis_follows_the_glass() {
        // Top of the glass is InkHub. With mirror_y the sensor's y runs
        // against the panel, so the sensor value is the far end of its range.
        let mut r = reader(MIRRORS);
        assert_eq!(play(&mut r, &tap(0, 700, sensor_y(200))), Some(Choice::InkHub));
        assert_eq!((r.whole(), r.unstarted()), (1, 0));

        let mut r = reader(MIRRORS);
        assert_eq!(play(&mut r, &tap(0, 700, sensor_y(1400))), Some(Choice::Stock));

        // AND THE COUNTERFACTUAL, which is the assertion deliverable 7 makes
        // for the recogniser and the one that matters most here: with the
        // mirror off, the same records answer the other system. On a session
        // a wrong mirror misplaces a tap; here it starts the other system.
        let mut r = reader((false, false));
        assert_eq!(play(&mut r, &tap(0, 700, sensor_y(200))), Some(Choice::Stock));
    }

    #[test]
    fn a_lift_outside_both_tiles_is_no_answer() {
        let mut r = reader(MIRRORS);
        // In the band, under the pair, where the sentence is.
        assert_eq!(play(&mut r, &tap(0, 700, sensor_y(1800))), None);
        assert_eq!((r.whole(), r.unstarted()), (1, 0));
    }

    #[test]
    fn a_tap_that_crosses_the_split_is_no_answer() {
        let mut r = reader(MIRRORS);
        let records = vec![
            abs(ABS_MT_SLOT, 0),
            abs(ABS_MT_TRACKING_ID, 100),
            abs(ABS_MT_POSITION_X, 700),
            abs(ABS_MT_POSITION_Y, sensor_y(200)),
            syn(),
            abs(ABS_MT_POSITION_Y, sensor_y(1400)),
            syn(),
            abs(ABS_MT_TRACKING_ID, -1),
            syn(),
        ];
        assert_eq!(play(&mut r, &records), None);
        assert_eq!((r.whole(), r.unstarted()), (1, 0));
    }

    #[test]
    fn a_second_contact_mid_gesture_is_no_answer() {
        let mut r = reader(MIRRORS);
        let records = vec![
            abs(ABS_MT_SLOT, 0),
            abs(ABS_MT_TRACKING_ID, 100),
            abs(ABS_MT_POSITION_X, 700),
            abs(ABS_MT_POSITION_Y, sensor_y(200)),
            syn(),
            abs(ABS_MT_SLOT, 1),
            abs(ABS_MT_TRACKING_ID, 101),
            abs(ABS_MT_POSITION_X, 300),
            abs(ABS_MT_POSITION_Y, sensor_y(300)),
            syn(),
            abs(ABS_MT_SLOT, 0),
            abs(ABS_MT_TRACKING_ID, -1),
            syn(),
            abs(ABS_MT_SLOT, 1),
            abs(ABS_MT_TRACKING_ID, -1),
            syn(),
        ];
        assert_eq!(play(&mut r, &records), None);
        assert_eq!((r.whole(), r.unstarted()), (2, 0));
        // And the glass is empty again, so the next whole tap answers.
        assert_eq!(play(&mut r, &tap(0, 700, sensor_y(200))), Some(Choice::InkHub));
    }

    #[test]
    fn the_finger_held_from_power_on_answers_nothing_when_it_comes_off() {
        // What a descriptor opened after the contact landed actually sees:
        // the slot, a tracking id of -1, and a report. No down behind it.
        let mut r = reader(MIRRORS);
        let held = vec![abs(ABS_MT_SLOT, 0), abs(ABS_MT_TRACKING_ID, -1), syn()];
        assert_eq!(play(&mut r, &held), None);
        assert_eq!((r.whole(), r.unstarted()), (0, 1));
        // And wherever that slot's last coordinate would have put it: the
        // top half, which is the tile that would have started InkHub.
        let mut r = reader(MIRRORS);
        let held = vec![
            abs(ABS_MT_SLOT, 0),
            abs(ABS_MT_POSITION_X, 700),
            abs(ABS_MT_POSITION_Y, sensor_y(200)),
            abs(ABS_MT_TRACKING_ID, -1),
            syn(),
        ];
        assert_eq!(play(&mut r, &held), None);
        assert_eq!((r.whole(), r.unstarted()), (0, 1));
        // THEN THE GESTURE THE FRAME ASKS FOR: hold, lift, then tap. The
        // whole tap after the discarded lift answers normally, and the counts
        // in the line are one unstarted lift and one whole contact, in that
        // order.
        assert_eq!(play(&mut r, &tap(0, 700, sensor_y(200))), Some(Choice::InkHub));
        assert_eq!((r.whole(), r.unstarted()), (1, 1));
    }

    #[test]
    fn a_lost_lift_is_no_answer_and_the_second_tap_is_its_own_gesture() {
        let mut r = reader(MIRRORS);
        let dropped = vec![
            abs(ABS_MT_SLOT, 0),
            abs(ABS_MT_TRACKING_ID, 100),
            abs(ABS_MT_POSITION_X, 700),
            abs(ABS_MT_POSITION_Y, sensor_y(200)),
            syn(),
        ];
        assert_eq!(play(&mut r, &dropped), None, "a contact with no lift decides nothing");
        assert_eq!((r.whole(), r.unstarted()), (0, 0));
        // The controller re-announces the same slot, which is the second tap.
        // It must be read as its own gesture and never as a drag from the
        // first, so it answers where IT landed.
        assert_eq!(play(&mut r, &tap(0, 700, sensor_y(1400))), Some(Choice::Stock));
        assert_eq!((r.whole(), r.unstarted()), (1, 0));
    }

    #[test]
    fn the_slot_count_the_probe_read_never_reaches_the_decision() {
        // There is nothing to assert but the shape: `Reader::new` takes the
        // tiles, the range, the panel and the mirrors, and nothing else. The
        // probe's EVIOCGMTSLOTS answer carries no coordinate and could not be
        // placed in a tile if this wanted to, so it is printed in the line
        // and handed to nothing.
        let r = reader(MIRRORS);
        assert_eq!((r.whole(), r.unstarted()), (0, 0));
    }

    fn panel_over(buffer: &mut [u8]) -> TestPanel {
        // SAFETY: the buffer outlives the panel in every test below.
        unsafe { TestPanel::over(buffer.as_mut_ptr(), buffer.len()) }
    }

    fn asset_at(name: &str, w: usize, h: usize) -> std::path::PathBuf {
        let path = std::env::temp_dir()
            .join(format!("inkhub-chooser-{}-{name}.pgm", std::process::id()));
        let mut bytes = format!("P5\n{w} {h}\n255\n").into_bytes();
        bytes.extend(std::iter::repeat(255u8).take(w * h));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn the_frame_is_one_gc16_full_over_the_whole_panel_and_one_bounded_wait() {
        let small = (8usize, 4usize);
        let asset = asset_at("frame", small.0, small.1);
        let mut buffer = vec![0u8; small.0 * small.1 * 2];
        let panel = panel_over(&mut buffer);
        let mut surface = vec![0u8; small.0 * small.1 * 2];
        draw(&panel, &mut surface, small, &asset, Duration::from_millis(1234)).unwrap();
        let updates = panel.updates();
        assert_eq!(updates.len(), 1, "one drive and no second one");
        assert_eq!(updates[0].1, WAVEFORM_MODE_GC16);
        assert_eq!(updates[0].2, UPDATE_MODE_FULL);
        assert_eq!(
            (updates[0].0.top, updates[0].0.left, updates[0].0.width, updates[0].0.height),
            (0, 0, small.0 as u32, small.1 as u32)
        );
        let waits = panel.wait_slices();
        assert_eq!(waits.len(), 1, "one wait and no second one");
        assert_eq!(waits[0], Duration::from_millis(1234),
            "the bound is the chooser's own and never the crate's flush timeout");
        let _ = std::fs::remove_file(&asset);
    }

    #[test]
    fn a_refused_drive_is_stock_and_drives_nothing_twice() {
        let small = (8usize, 4usize);
        let asset = asset_at("refused", small.0, small.1);
        let mut buffer = vec![0u8; small.0 * small.1 * 2];
        let panel = panel_over(&mut buffer);
        panel.push_update_error(io::ErrorKind::TimedOut);
        let mut surface = vec![0u8; small.0 * small.1 * 2];
        let outcome = draw(&panel, &mut surface, small, &asset, BOUND);
        assert!(outcome.is_err());
        // `TestPanel` records the calls it ACCEPTS and not the one it was
        // told to refuse (display.rs, `update` returns before it pushes), so
        // a refusal leaves nothing in either list. What matters is the same
        // either way: nothing was driven a second time and nothing was
        // waited on, and the caller quiesces and answers stock.
        assert_eq!(panel.updates().len(), 0);
        assert_eq!(panel.wait_slices().len(), 0, "a refused drive is never waited on");
        let _ = std::fs::remove_file(&asset);
    }

    #[test]
    fn an_asset_that_is_missing_or_the_wrong_size_never_reaches_the_panel() {
        let small = (8usize, 4usize);
        let mut buffer = vec![0u8; small.0 * small.1 * 2];
        let panel = panel_over(&mut buffer);
        let mut surface = vec![0u8; small.0 * small.1 * 2];
        let absent = std::env::temp_dir().join("inkhub-chooser-no-such-asset.pgm");
        let _ = std::fs::remove_file(&absent);
        assert!(draw(&panel, &mut surface, small, &absent, BOUND).is_err());
        let wrong = asset_at("wrong-size", small.0 + 1, small.1);
        assert!(draw(&panel, &mut surface, small, &wrong, BOUND).is_err());
        assert_eq!(panel.updates().len(), 0, "nothing was driven on either path");
        assert_eq!(panel.wait_slices().len(), 0);
        let _ = std::fs::remove_file(&wrong);
    }

    /// The seam: how many times each step ran, which is what the rows below
    /// are actually about.
    #[derive(Default)]
    struct Counts {
        opened: Cell<u32>,
        drawn: Cell<u32>,
        read: Cell<u32>,
        quiesced: Cell<u32>,
    }

    #[test]
    fn every_way_out_of_a_question_leaves_the_panel_parked() {
        for (what, drew, answer) in [
            ("a tap", Ok(()), Ok((Choice::InkHub, Ended::Tap))),
            ("the bound", Ok(()), Ok((Choice::Stock, Ended::Bound))),
            ("the deadline", Ok(()), Ok((Choice::Stock, Ended::Deadline))),
            ("a read error", Ok(()), Err("the node would not be read".to_string())),
            ("a refused draw", Err("no".to_string()), Ok((Choice::Stock, Ended::Bound))),
        ] {
            let counts = Counts::default();
            let (choice, _ended, _said) = sequence(
                || { counts.opened.set(counts.opened.get() + 1); Ok(()) },
                |_| { counts.drawn.set(counts.drawn.get() + 1); drew.clone() },
                |_| { counts.read.set(counts.read.get() + 1); answer.clone() },
                |_| { counts.quiesced.set(counts.quiesced.get() + 1); Ok(()) },
            );
            assert_eq!(counts.quiesced.get(), 1, "{what}: quiesced exactly once");
            if what == "a tap" {
                assert_eq!(choice, Choice::InkHub, "{what}");
            } else {
                assert_eq!(choice, Choice::Stock, "{what}: everything else is stock");
            }
        }
    }

    #[test]
    fn an_open_that_refuses_has_nothing_to_quiesce() {
        // Every Err out of `open_under` is this one row: `check_device` and
        // `real_time_is_available()?` run before `governor.hold()`, and a
        // `Swtcon::open_with` failure restores the governor itself, so there
        // is no Display to quiesce and no clock to put back.
        let counts = Counts::default();
        let (choice, _ended, said) = sequence(
            || -> Result<(), String> { Err("the software TCON would not open".to_string()) },
            |_| { counts.drawn.set(counts.drawn.get() + 1); Ok(()) },
            |_| { counts.read.set(counts.read.get() + 1); Ok((Choice::InkHub, Ended::Tap)) },
            |_| { counts.quiesced.set(counts.quiesced.get() + 1); Ok(()) },
        );
        assert_eq!(choice, Choice::Stock);
        assert_eq!(counts.quiesced.get(), 0);
        assert_eq!(counts.drawn.get(), 0);
        assert_eq!(counts.read.get(), 0);
        assert!(said[0].contains("would not open"));
    }

    #[test]
    fn a_quiesce_that_fails_is_said_and_does_not_change_the_answer() {
        let (choice, ended, said) = sequence(
            || Ok(()),
            |_| Ok(()),
            |_| Ok((Choice::InkHub, Ended::Tap)),
            |_| Err("the panel would not quiesce cleanly".to_string()),
        );
        assert_eq!((choice, ended), (Choice::InkHub, Ended::Tap));
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("quiesce"));
    }

    #[test]
    fn the_answers_are_the_codes_select_sh_reads() {
        assert_eq!(Choice::InkHub.status(), 3);
        assert_eq!(Choice::Stock.status(), 0);
        assert_eq!(EXIT_UNAVAILABLE, 2);
        // And 1 is never one of them: it is the probe's own no contact, and
        // it is the boot that still runs the preference and the counter.
        assert_ne!(Choice::InkHub.status(), 1);
        assert_ne!(Choice::Stock.status(), 1);
        // Only nobody answering reads the preference, as a boot nobody held does.
        assert_eq!(Choice::Unanswered.status(), 1);
        assert_eq!(EXIT_UNANSWERED, 1);
    }

    #[test]
    fn the_deadline_holds_the_open_the_drive_and_the_wait() {
        // 1.7 + 0.7 + 15.0 is 17.4, and the margin is what is left of 20.
        assert_eq!(BOUND, Duration::from_secs(15));
        assert_eq!(DEADLINE, Duration::from_secs(20));
        assert!(DEADLINE > BOUND + Duration::from_millis(2400));
    }

    #[test]
    fn an_expiry_with_nobody_at_the_glass_is_no_answer() {
        // 23 September 2026: one slot held at boot, never lifted, no tap.
        assert_eq!(on_expiry(0, 0), Choice::Unanswered);
        // A finger that lifted, or a touch that picked no tile, is a person there.
        assert_eq!(on_expiry(0, 1), Choice::Stock);
        assert_eq!(on_expiry(1, 0), Choice::Stock);
        assert_eq!(on_expiry(2, 3), Choice::Stock);
    }
}
