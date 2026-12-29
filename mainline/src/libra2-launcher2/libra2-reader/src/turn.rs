//! Orientation changes preserve the reading position and present only the
//! settled page, with one full refresh. A half turn reuses the same layout;
//! a quarter turn swaps to a prepared layout or reflows the current document.
//!
//! Slow reflow leaves the old physical page visible until the new one is
//! ready. The earlier scaled interim page caused a visible zoom jump and an
//! extra refresh, so the production reader no longer uses that path.
//!
//! `Wanted` coalesces changes during reflow; `Order` checks that the position
//! is captured before resizing and restored before presenting. `Other` and
//! its memory/idle gates bound the optional second document layout.
//!
//! Historical letterbox and timing helpers remain available to the benchmark
//! harness. Their budgets do not authorize an intermediate screen update.

use crate::geom::Rect;

// ---------------------------------------------------------------------------
// the budget

/// The brief's target: something correct on the glass this many milliseconds
/// after the orientation daemon wrote the file, on any book.
///
/// It is measured from the DAEMON'S WRITE and not from the moment this reader
/// noticed, which is why [`POLL_MS`] is spent out of it below: a reader who
/// turns the device is waiting from the turn, and the poll is part of what
/// they wait.
pub const ANSWER_MS: u128 = 600;

/// How often the reader looks at the orientation file while it is following
/// the device.
///
/// **250 and not round 4's 500, and it is arithmetic rather than taste.** The
/// daemon publishes to a file and signals THE LAUNCHER, whose pid it knows
/// (`docs/plans/round-8d-orientation.md`); it does not know this reader's, so
/// a reader following the device has to look. The look is the whole of the
/// reader's own latency in front of the frame, and a 500 ms look leaves 100 ms
/// of [`ANSWER_MS`] for a frame that costs about 260 ms on this device: the
/// target could not be met at 500 whatever the frame did. At 250 the budget is
/// [`frame_budget_ms`] and the frame fits inside it.
///
/// What the extra look costs is two more wakes a second, each one `open`,
/// `read` and `close` on fifteen bytes of tmpfs, and it is paid only while Auto
/// rotate is the choice AND a daemon is publishing. A locked orientation goes
/// back to the reader's idle minute and pays nothing at all.
pub const POLL_MS: i32 = 250;

/// What is left of [`ANSWER_MS`] for the reader's own work once the poll has
/// had its share: the letterbox, the marks, the scene and the blit.
pub const fn frame_budget_ms() -> u128 {
    ANSWER_MS - POLL_MS as u128
}

// ---------------------------------------------------------------------------
// which kind of turn this is

/// What a turn costs, decided by the surface's shape and by nothing else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The surface is the shape it was: the half turn between the two
    /// portraits, or between the two landscapes. Every line breaks where it
    /// broke, so the page on the glass is the page, and all that changes is
    /// the mapping from the surface to the panel.
    Repaint,
    /// The surface is a different shape, so every line in the book breaks
    /// somewhere else. The engine has to lay the whole thing out again.
    Reflow,
}

/// Which kind of turn takes the reader from one surface to the other.
pub fn kind(was: (usize, usize), now: (usize, usize)) -> Kind {
    if was == now {
        Kind::Repaint
    } else {
        Kind::Reflow
    }
}

// ---------------------------------------------------------------------------
// the page as it stands, in the surface it did not expect

/// A page's own paper, which is what the padding round a letterboxed page is
/// drawn in. The engine's own white.
pub const PAPER: u8 = 255;

/// Where a page rendered at one size goes inside a surface of another.
///
/// The scale is uniform and never above 1: a page is shrunk to fit and is
/// never blown up, because enlarging it would claim detail the render does not
/// have. Everything outside the box is [`PAPER`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fit {
    /// The page this was measured for.
    pub sw: usize,
    pub sh: usize,
    /// Where the box starts in the new surface.
    pub x: usize,
    pub y: usize,
    /// And how big it is. `w / sw` is the scale, and so is `h / sh`.
    pub w: usize,
    pub h: usize,
}

impl Fit {
    /// True when the page goes in at its own size, which is every turn that
    /// does not change the shape.
    pub fn whole(&self) -> bool {
        (self.w, self.h) == (self.sw, self.sh)
    }
}

/// Fit a `sw` by `sh` page into a `dw` by `dh` surface, centred.
///
/// The scale is `min(dw/sw, dh/sh, 1)` as an exact ratio, so the box keeps the
/// page's own proportions and the words keep their shape.
pub fn fit(sw: usize, sh: usize, dw: usize, dh: usize) -> Fit {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return Fit { sw, sh, x: 0, y: 0, w: 0, h: 0 };
    }
    // Which of the two constrains it, compared without dividing: dw/sw <= dh/sh
    // exactly when dw*sh <= dh*sw.
    let (num, den) = if dw * sh <= dh * sw { (dw, sw) } else { (dh, sh) };
    // Never above 1. A page that already fits goes in whole.
    let (num, den) = if num >= den { (1, 1) } else { (num, den) };
    let w = (sw * num / den).clamp(1, dw);
    let h = (sh * num / den).clamp(1, dh);
    Fit { sw, sh, x: (dw - w) / 2, y: (dh - h) / 2, w, h }
}

/// Draw a page into a surface of another shape, at [`fit`]'s box, on paper.
///
/// Two passes, down the rows and then across the columns, each one averaging
/// every source pixel that lands in the destination pixel rather than picking
/// one of them. The result is snapped back to the body's own eight levels
/// (`grey::BODY`), because averaging antialiased text makes levels that are
/// not any of the eight and the page under the bars is drawn in eight.
///
/// `Err` when either buffer is not the size its dimensions say, which is a
/// programming fault rather than a state, and is said out loud rather than
/// drawn round.
pub fn letterbox(
    src: &[u8],
    sw: usize,
    sh: usize,
    f: &Fit,
    dst: &mut [u8],
    dw: usize,
    dh: usize,
) -> Result<(), String> {
    if src.len() != sw * sh {
        return Err(format!(
            "the held page is {sw} by {sh}, which is {} bytes, and {} arrived",
            sw * sh,
            src.len()
        ));
    }
    if dst.len() != dw * dh {
        return Err(format!(
            "the new surface is {dw} by {dh}, which is {} bytes, and {} arrived",
            dw * dh,
            dst.len()
        ));
    }
    if (f.sw, f.sh) != (sw, sh) {
        return Err(format!(
            "the fit was measured for a {} by {} page and a {sw} by {sh} one arrived",
            f.sw, f.sh
        ));
    }
    if f.x + f.w > dw || f.y + f.h > dh {
        return Err(format!(
            "the fit's box {}x{} at {},{} does not sit inside a {dw} by {dh} surface",
            f.w, f.h, f.x, f.y
        ));
    }
    dst.fill(PAPER);
    if f.w == 0 || f.h == 0 {
        return Ok(());
    }

    // The column spans, worked out once. Two divisions per destination pixel
    // is 1.2 million calls to __aeabi_uidiv on a core with no integer divide,
    // and the answer is the same for every row.
    let spans: Vec<(usize, usize)> = (0..f.w)
        .map(|col| {
            let x0 = col * sw / f.w;
            let x1 = (((col + 1) * sw) / f.w).max(x0 + 1).min(sw);
            (x0, x1)
        })
        .collect();

    // Pass one, down the rows, into a strip that is the destination's height
    // and the source's width.
    let mut strip = vec![0u8; f.h * sw];
    let mut acc = vec![0u32; sw];
    for row in 0..f.h {
        let y0 = row * sh / f.h;
        let y1 = (((row + 1) * sh) / f.h).max(y0 + 1).min(sh);
        let n = (y1 - y0) as u32;
        if n == 1 {
            strip[row * sw..(row + 1) * sw].copy_from_slice(&src[y0 * sw..(y0 + 1) * sw]);
            continue;
        }
        acc.iter_mut().for_each(|a| *a = 0);
        for y in y0..y1 {
            for (a, &p) in acc.iter_mut().zip(&src[y * sw..(y + 1) * sw]) {
                *a += p as u32;
            }
        }
        for (o, &a) in strip[row * sw..(row + 1) * sw].iter_mut().zip(acc.iter()) {
            *o = ((a + n / 2) / n) as u8;
        }
    }

    // Pass two, across the columns, into the box, in the body's own eight.
    for row in 0..f.h {
        let line = &strip[row * sw..(row + 1) * sw];
        let at = (f.y + row) * dw + f.x;
        let out = &mut dst[at..at + f.w];
        for (o, &(x0, x1)) in out.iter_mut().zip(spans.iter()) {
            let n = (x1 - x0) as u32;
            let sum: u32 = line[x0..x1].iter().map(|&p| p as u32).sum();
            *o = crate::grey::to_body(((sum + n / 2) / n) as u8);
        }
    }
    Ok(())
}

/// One of the reader's own marks, carried onto the letterboxed page.
///
/// A wash is pixels OF the page (`libra2-reader/src/marks.rs`), so a page that has
/// been moved and scaled has to move and scale its marks with it or the wash
/// stands beside the words it was made for. The height and width round UP and
/// are never allowed to reach zero: three quarters of a one row rule is not no
/// rule.
pub fn moved(r: Rect, f: &Fit) -> Rect {
    if f.sw == 0 || f.sh == 0 || f.w == 0 || f.h == 0 {
        return Rect { x: f.x, y: f.y, w: 0, h: 0 };
    }
    // Clipped to the page FIRST, in the page's own coordinates, so a mark the
    // engine put half off the edge does not come back as a wide one.
    let sx = r.x.min(f.sw);
    let sy = r.y.min(f.sh);
    let sw = r.w.min(f.sw - sx);
    let sh = r.h.min(f.sh - sy);
    let x = sx * f.w / f.sw;
    let y = sy * f.h / f.sh;
    let w = if sw == 0 { 0 } else { (sw * f.w).div_ceil(f.sw).max(1).min(f.w - x) };
    let h = if sh == 0 { 0 } else { (sh * f.h).div_ceil(f.sh).max(1).min(f.h - y) };
    Rect { x: f.x + x, y: f.y + y, w, h }
}

// ---------------------------------------------------------------------------
// the order the turn happens in

/// One thing a turn does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// The position, read off the engine as an xpointer, before anything
    /// changes shape. Only a reflow takes one.
    Position,
    /// The panel turned: the rotation, the window, the frame, the surface and
    /// the page buffers.
    Panel,
    /// The frame the turn is answered with, on the glass.
    Frame,
    /// The engine laid the book out again for the new surface.
    Layout,
    /// The position put back, so the reflow left the reader where they were.
    Back,
    /// The real page, on the glass, in place of the one the turn answered with.
    Page,
    /// The device asked for another orientation before this turn had finished,
    /// so this turn stopped where it was and the next one is for where the
    /// device actually is (round 58b item 4).
    ///
    /// It is the LAST thing a turn does. Before the engine has been called it
    /// means the book is never laid out for an orientation the reader has
    /// already left; after the engine has been called it means the page of
    /// that orientation is not drawn, because a frame and a flash for a
    /// surface nobody is looking at is exactly the wait this round is about.
    Again,
}

impl Step {
    pub fn as_str(self) -> &'static str {
        match self {
            Step::Position => "position",
            Step::Panel => "panel",
            Step::Frame => "frame",
            Step::Layout => "layout",
            Step::Back => "back",
            Step::Page => "page",
            Step::Again => "again",
        }
    }
}

/// What one turn did, in the order it did it.
#[derive(Clone, Debug, Default)]
pub struct Order(Vec<Step>);

impl Order {
    pub fn new() -> Order {
        Order::default()
    }

    pub fn did(&mut self, step: Step) {
        self.0.push(step);
    }

    pub fn steps(&self) -> &[Step] {
        &self.0
    }

    /// Did this turn put an answering frame down before the relayout?
    ///
    /// Which is also what says whether the page that follows is a SECOND frame
    /// on this surface, and therefore whether it gets a page turn's own update
    /// or the rotation's.
    pub fn answered(&self) -> bool {
        self.0.contains(&Step::Frame)
    }

    /// The order as one phrase, for the line the reader writes.
    pub fn as_words(&self) -> String {
        self.0.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// The rule, and it is the whole reason this type exists.
    ///
    /// A turn that lays the book out again takes the position first, puts the
    /// frame down before the layout starts, puts the position back after the
    /// layout and only then draws the page. A turn that lays nothing out has
    /// no position to keep and must not touch one.
    ///
    /// `Ok`, or one sentence naming what went out of order, so a turn that has
    /// drifted says so in the log of the device it drifted on.
    pub fn kept_the_position(&self) -> Result<(), String> {
        let at = |s: Step| self.0.iter().position(|&x| x == s);
        let panel = at(Step::Panel).ok_or("the turn never turned the panel")?;
        // A turn given up for a later one is the one thing that can end a turn
        // early, and it can only ever be the last thing in it.
        let again = at(Step::Again);
        if let Some(i) = again {
            if i + 1 != self.0.len() {
                return Err("the turn went on after it had given itself up".to_string());
            }
        }
        let layout = match at(Step::Layout) {
            Some(i) => i,
            None if again.is_some() => {
                // Given up before the engine was called: nothing was laid out,
                // so nothing may have been put back and no page may have gone
                // down. The position taken and thrown away costs nothing.
                if at(Step::Back).is_some() || at(Step::Page).is_some() {
                    return Err("the turn gave up before the relayout and drew a page anyway"
                        .to_string());
                }
                return Ok(());
            }
            None => {
                if at(Step::Position).is_some() || at(Step::Back).is_some() {
                    return Err(
                        "the turn laid nothing out and moved the position anyway".to_string()
                    );
                }
                // A repaint still has to draw: it is the whole of what it does.
                at(Step::Frame).ok_or("the turn drew no frame")?;
                return Ok(());
            }
        };
        let position = at(Step::Position)
            .ok_or("the book was laid out again with no position taken first")?;
        let back = at(Step::Back)
            .ok_or("the book was laid out again and the position was never put back")?;
        // What ended the turn: the page, or the decision not to draw one
        // because the device has turned again since.
        let end = match again {
            Some(i) => i,
            None => at(Step::Page).ok_or("the relayout put no page on the glass")?,
        };
        if position > panel {
            return Err("the position was taken after the surface changed shape".to_string());
        }
        // ONLY WHEN THERE IS ONE. A turn whose relayout fits inside
        // `ANSWER_MS` draws once, and the frame it does not draw cannot be in
        // the wrong place (round 58b item 3).
        if let Some(frame) = at(Step::Frame) {
            if frame > layout {
                return Err("the relayout went in front of the frame the turn answers with"
                    .to_string());
            }
        }
        if back < layout {
            return Err("the position was put back before the relayout, which then moved it"
                .to_string());
        }
        if end < back {
            return Err("the page went down before the position was put back".to_string());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// how many draws a turn is worth (round 58b item 3)

/// What a page costs to put on the glass once the engine has laid it out: the
/// widen into an image, the scene, and the blit.
///
/// The reader's own log gives 218 to 281 ms for the second half of a page turn
/// on this device, and this is the TOP of that range on purpose. The number is
/// used to predict whether one draw will land inside [`ANSWER_MS`], and a
/// prediction made on the best case would answer with one frame and then miss
/// the budget, which is the one outcome worse than answering with two.
pub const PAGE_MS: u128 = 280;

/// How many frames a turn puts on the glass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Draws {
    /// Only the settled page is presented, regardless of reflow duration.
    Once,
    /// Historical benchmark outcome; production `draws` never returns this.
    Twice,
}

impl Draws {
    pub fn as_str(self) -> &'static str {
        match self {
            Draws::Once => "once",
            Draws::Twice => "twice",
        }
    }
}

/// What the decision is made of, so it can be taken with no engine anywhere
/// near it.
///
/// `waited_ms` is the milliseconds already gone since the ORIENTATION DAEMON
/// WROTE THE FILE, which is what [`ANSWER_MS`] is measured from and which the
/// reader knows exactly: the file's own mtime is read beside its value. It is
/// the real elapsed time rather than [`POLL_MS`], because a reader that has
/// already spent 240 ms of the budget has 240 ms less to spend, and the brief
/// asks for the decision to be measured rather than guessed.
///
/// `relayout_ms` is what this book's LAST relayout cost, out of its own
/// sidecar at open and updated by every relayout since. `None` is a book this
/// device has never turned, and it is the honest answer rather than a guess:
/// see [`draws`].
///
/// `other_layout_ready` is round 58c's, and it BEATS the arithmetic rather
/// than joining it: when the book is already laid out for the surface being
/// turned to, the turn is a position put back and one page rendered, so there
/// is no relayout for the two figures above to predict. See [`Other`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cost {
    pub waited_ms: u128,
    pub relayout_ms: Option<u128>,
    pub other_layout_ready: bool,
}

impl Cost {
    /// What the turn is predicted to cost from the daemon's write, when this
    /// book's relayout is known.
    pub fn predicted_ms(&self) -> Option<u128> {
        self.relayout_ms.map(|ms| self.waited_ms + ms + PAGE_MS)
    }
}

/// Present only the settled page, even when reflow is slow or unmeasured.
/// A scaled interim page causes a visible zoom jump and an unnecessary refresh.
/// Keep the cost argument for the orientation instrumentation and harness.
pub fn draws(_c: Cost) -> Draws {
    Draws::Once
}

/// WHY a turn draws what it draws, which is what the stamp line names.
///
/// Three answers and not two, because round 58c added a reason that is not
/// arithmetic at all: the book is already laid out for the surface being
/// turned to, so nothing is being predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Because {
    /// The other layout is ready, so the turn is a swap, a position and one
    /// render (round 58c). One draw, and no prediction is involved.
    TheOtherLayout,
    /// This book's own last relayout, plus what this turn has already spent,
    /// plus [`PAGE_MS`], is inside [`ANSWER_MS`].
    ItFits,
    /// It is not, or this device has never turned this book.
    ItDoesNot,
}

impl Because {
    pub fn as_str(self) -> &'static str {
        match self {
            Because::TheOtherLayout => "the other layout was ready",
            Because::ItFits => "the relayout fits the budget",
            Because::ItDoesNot => "the relayout does not fit the budget",
        }
    }
}

/// The decision behind [`draws`].
///
/// **A READY LAYOUT IS NOT WEIGHED AGAINST THE BUDGET**, and that is deliberate
/// rather than an omission. A turn that swaps to a document already laid out
/// for the new surface costs a page render, which is what [`PAGE_MS`] is; the
/// only thing that could push it past [`ANSWER_MS`] is time already spent
/// before this reader ever looked, and answering THAT with a letterboxed frame
/// would put a scaled copy of the page on the glass a fraction of a second
/// before the real one arrives. Two frames are worth having when the wait is
/// seconds; they are not worth having when it is a page turn.
pub fn why(c: Cost) -> Because {
    if c.other_layout_ready {
        return Because::TheOtherLayout;
    }
    match c.predicted_ms() {
        Some(ms) if ms <= ANSWER_MS => Because::ItFits,
        _ => Because::ItDoesNot,
    }
}

// ---------------------------------------------------------------------------
// the other layout of this book (round 58c)

/// How long the reader has to have been left alone before it spends the
/// seconds a second layout of the book costs.
///
/// **TEN, WHICH IS ROUND 52'S OWN NUMBER** for the launcher's warm queue: "the
/// queue stops the instant any input arrives and resumes after ten idle
/// seconds". The same rule and the same figure, because the same person is
/// being protected from the same thing. Opening a second document is a full
/// parse and a full layout, four seconds on the largest book on this card, and
/// crengine has no interruption point anywhere in either: once it is started
/// the reader answers nothing until it is done. Ten seconds of a device not
/// being touched is a reader reading the page, which on this device's own
/// measurement is twenty to sixty seconds a page.
pub const SECOND_LAYOUT_IDLE_MS: u128 = 10_000;

/// What the reader knows about the OTHER layout of the book it is showing.
///
/// # Why there is a second document at all
///
/// A quarter turn changes the page from 1264 by 1680 to 1680 by 1264 and every
/// line in the book breaks somewhere else, which the engine can only answer
/// with a full render: 2.4 seconds on a 3,589 page book before round 58c, on
/// every turn, both ways, for ever. The device has 370 MB free and a laid out
/// Regime Change is 38 MB of process, so the second layout is cheap to KEEP.
/// The reader opens a second document of the same file at the other page size
/// and holds it, and a turn becomes a swap, a position and one render.
///
/// # The five states, and why the middle two are not one
///
/// [`Other::Owed`] is a second document that exists and whose layout is not
/// current: it has just been opened, a setting has changed under it, or a turn
/// that could not swap left it laid out for the shape the front is now in.
/// [`Other::Ready`] is one a turn may swap to THIS INSTANT. Keeping them apart
/// is what stops the reader claiming a turn will be a page render and then
/// spending two and a half seconds in the engine, which is the one failure
/// this whole round exists to remove.
///
/// [`Other::Dropped`] is round 64b's, and it is the answer to a question round
/// 58c never had to ask: what a reader does with a second document that owes a
/// layout it may not pay. See [`ask`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Other {
    /// Nothing has been asked for yet. The reader opens one at idle.
    #[default]
    NotYet,
    /// A second document is open, meant for this surface, and owes a layout.
    Owed((usize, usize)),
    /// A second document is open and laid out for this surface, with the
    /// settings now in force. A turn to it is a swap.
    Ready((usize, usize)),
    /// This device has no room for one, or the engine would not give one.
    /// Asked once and then left alone: a reader whose device is full must not
    /// be asked the same question every idle second.
    Refused,
    /// There WAS one, it owed a layout, and the layout it owed is more than the
    /// reading loop may spend (round 64b). It has been given back, and the next
    /// parked wait builds another: a park sets this reader to [`Other::NotYet`]
    /// whatever it was, so the state lasts exactly as long as the reader stays
    /// in front of the book.
    ///
    /// It is a state of its own rather than [`Other::Refused`] because the two
    /// are answers to different questions. Refused is the device saying no and
    /// is asked once; this is the reader declining to spend seconds where a
    /// tap could arrive, and the next park will pay it gladly.
    Dropped,
}

impl Other {
    /// May a turn to this surface be a swap?
    pub fn ready_for(&self, surface: (usize, usize)) -> bool {
        matches!(*self, Other::Ready(s) if s == surface)
    }

    /// Is there a second document at all?
    pub fn open(&self) -> bool {
        matches!(*self, Other::Owed(_) | Other::Ready(_))
    }

    /// What the idle slot owes, if anything: the surface the second document
    /// has to be laid out for.
    pub fn work(&self) -> Option<(usize, usize)> {
        match *self {
            Other::Owed(s) => Some(s),
            _ => None,
        }
    }

    /// A setting changed, so whatever the second document is laid out for is
    /// no longer what the reader asked for.
    ///
    /// It is NOT thrown away: the document is the expensive half and the
    /// settings reach it at the same moment they reach the front. What it owes
    /// is one layout, and the idle slot pays it.
    pub fn went_stale(self) -> Other {
        match self {
            Other::Ready(s) => Other::Owed(s),
            other => other,
        }
    }

    /// The word for the log.
    pub fn as_str(&self) -> &'static str {
        match self {
            Other::NotYet => "not started",
            Other::Owed(_) => "open and owing a layout",
            Other::Ready(_) => "ready",
            Other::Refused => "refused",
            Other::Dropped => "given back until the next park",
        }
    }
}

/// Extra room budgeted for the optional second document, in KiB.
/// Round 72 measures this separately from the reader's shared fonts, UI and
/// page buffers. Direct before/after measurements were 16,800 KiB for The
/// Wealth of Nations and 8,936 KiB for Moby-Dick. A 24 MiB budget adds
/// 7,776 KiB headroom above the larger observation.
/// This is a budget, not an upper bound for every book. The caller checks
/// MemAvailable again after opening and drops the aside if the reserve was
/// crossed. See docs/plans/round-72-memory-line.md.
pub const SECOND_LAYOUT_KB: u64 = 24 * 1024;

/// Can the optional layout be built while leaving the app-start reserve?
/// Missing memory data fails closed. Subtraction avoids accepting an
/// overflowing sum of the reserve and the layout budget.
pub fn room_for_a_second_layout(available_kb: u64, floor_kb: u64) -> Result<(), String> {
    if available_kb == 0 {
        return Err("cannot measure available memory for a second layout".to_string());
    }
    if available_kb.checked_sub(floor_kb).is_some_and(|spare| spare >= SECOND_LAYOUT_KB) {
        Ok(())
    } else {
        Err(format!(
            "{available_kb} kB available is under the {floor_kb} kB residency reserve \
             plus the {SECOND_LAYOUT_KB} kB second-layout budget"
        ))
    }
}

// ---------------------------------------------------------------------------
// the tap that must not wait (round 64 item 2)

/// The longest anything on the tap path may block, in milliseconds.
///
/// **FIVE HUNDRED, AND IT IS THE ROUND'S OWN BOUND** rather than a figure
/// derived from something else. From the bench, 7 September 2026: "some taps
/// hang". They hang because crengine has no interruption point in a parse or
/// in a render, so once the reader's loop calls into the engine it looks at
/// nothing - not the touchscreen, not the keys, not the orientation - until
/// the engine comes back. Round 58c's idle slot calls into it for seconds.
///
/// It is a smaller number than [`ANSWER_MS`] on purpose. `ANSWER_MS` is how
/// long a reader may wait for the ANSWER to something they asked for, with a
/// frame on the way; this is how long the reader may take to NOTICE that they
/// asked at all, which is a different promise and a stricter one.
pub const TAP_BOUND_MS: u128 = 500;

/// The largest book whose second layout the reader will open at idle, in
/// bytes.
///
/// # What was measured, and on what
///
/// Seven books off this device's own card, on the device, headless, at
/// `nice 19`, `performance` at 996 MHz: `--relayout BOOK 1 --two`, which
/// reports the second layout's own open. That open is a parse and a render and
/// it is the whole of what the idle slot spends.
///
/// | book | bytes | the second layout's open | microseconds a KiB |
/// |---|---:|---:|---:|
/// | The Odyssey | 445,168 | 1,503 ms | 3,457 |
/// | All That's Unseen | 754,669 | 3,685 ms | **5,000** |
/// | Dogs, Boys | 904,377 | 4,280 ms | 4,846 |
/// | All About Love | 997,677 | **934 ms** | 959 |
/// | Dungeon Crawler Carl | 1,154,770 | 3,195 ms | 2,833 |
/// | Educated | 1,969,155 | 4,227 ms | 2,198 |
/// | Salt | 5,191,838 | 2,904 ms | 573 |
///
/// # Two things that table says, and the second is the awkward one
///
/// **NOT ONE BOOK ON THIS CARD IS INSIDE [`TAP_BOUND_MS`].** The cheapest
/// second layout measured is 934 ms, which is nearly twice the bound, and the
/// smallest book on the card is 1,503 ms. So this threshold does not sort the
/// card into books that get a second layout and books that do not: on this
/// card it refuses all of them.
///
/// **AND THE BYTES ARE A POOR PREDICTOR**, which is why the threshold has to
/// be set from the WORST rate rather than the average one: a 755 KB book costs
/// 3,685 ms and a 5.2 MB book costs 2,904, because what the parse costs is the
/// book's markup and its embedded fonts rather than its bytes. 5,000
/// microseconds a KiB is the dearest rate in the table, and
/// [`TAP_BOUND_MS`] at that rate is 102,400 bytes, so **100,000** is that
/// rounded down to a figure a person can hold in their head. A book under it -
/// a short story, a manual, a Gutenberg pamphlet - still gets a second layout
/// and still turns in one frame.
///
/// `docs/reader/round-64-images-and-tap.md` has the whole reasoning and what
/// it costs on the glass.
pub const ASIDE_MAX_BOOK_BYTES: u64 = 100_000;

/// The dearest second layout measured, per KiB of book, in microseconds so
/// that it is an integer.
///
/// It is here rather than only in the table above so that the threshold and
/// the measurement it comes from are checked against each other by a test
/// rather than by a reader's arithmetic.
pub const ASIDE_WORST_US_PER_KIB: u64 = 5_000;

/// May the reader spend the idle slot opening a second layout of this book?
///
/// `Ok(())`, or one sentence for the log naming the figures. The caller asks
/// this BEFORE [`room_for_a_second_layout`], because this is the cheaper
/// question and it is the one that usually answers no.
///
/// # Why the reader must ask at all
///
/// Round 58c spends the idle slot on a parse and a render, and the reader
/// answers nothing while it does. Measured on this device, in Salt: a tap
/// during that window waited 2,884 ms. Nothing on the tap path may block for
/// more than [`TAP_BOUND_MS`], so the reader may only start work it has
/// grounds to believe will finish inside it, and the grounds are
/// [`ASIDE_MAX_BOOK_BYTES`].
pub fn aside_fits_the_tap_bound(book_bytes: u64) -> Result<(), String> {
    if book_bytes == 0 {
        return Err(
            "this book's size could not be read, and a book that cannot be measured is treated              as a book too big to lay out twice"
                .to_string(),
        );
    }
    if book_bytes <= ASIDE_MAX_BOOK_BYTES {
        return Ok(());
    }
    Err(format!(
        "{book_bytes} bytes is over the {ASIDE_MAX_BOOK_BYTES} a second layout may be opened          for at idle. Opening one is a parse and a render with no interruption point in          either, measured at 934 to 4,280 ms on the books on this card, and nothing on the          tap path may block for more than {TAP_BOUND_MS} ms"
    ))
}

// ---------------------------------------------------------------------------
// where the second layout is built (round 64b)

/// How long a PARKED reader has to have been left alone before it spends the
/// seconds a second layout costs.
///
/// [`SECOND_LAYOUT_IDLE_MS`] again, and deliberately the same figure: the
/// promise is the same one. The reader is behind the launcher's own screen, the
/// launcher owns the panel and the input, and the thing being waited for is a
/// person who is not about to tap the plate. Round 52's ten seconds says that
/// for the launcher's warm queue and round 58c says it for the reading loop;
/// this is the third place and it would be strange for it to be a different
/// number.
///
/// WHAT THE WAIT IS ACTUALLY FOR is not the tap bound, which cannot be broken
/// here at all: a parked reader is not looking at the touchscreen, the launcher
/// is, and a tap on the plate is the launcher's to hold exactly as it is while
/// round 38's pre-open parses the FRONT layout. It is for the RESUME. crengine
/// cannot be interrupted, so a wake signal that lands mid-parse is not seen
/// until the parse returns, and the reader who tapped waits the parse's tail.
/// Ten seconds of stillness before starting is what keeps the tap that follows
/// a pre-open out of that window, and it is checked again the instant the parse
/// comes back.
pub const PARKED_ASIDE_SETTLE_MS: u128 = SECOND_LAYOUT_IDLE_MS;

/// The two moments this reader can build the second layout, which make two
/// different promises and therefore obey two different rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moment {
    /// The reading loop's idle slot (round 58c). The reader owns the input, so
    /// every millisecond spent in the engine is a millisecond in which a tap is
    /// not seen: [`TAP_BOUND_MS`] applies and [`aside_fits_the_tap_bound`] is
    /// the gate.
    TheIdleSlot,
    /// The launcher owns the panel, but a tap can request this reader at any
    /// time. Uninterruptible work must respect the same bound as foreground work.
    TheParkedWait,
}

impl Moment {
    pub fn as_str(self) -> &'static str {
        match self {
            Moment::TheIdleSlot => "the idle slot",
            Moment::TheParkedWait => "the parked wait, with the reopen latency bound",
        }
    }

    /// Both foreground taps and requests to reopen need a bounded answer.
    pub fn asks_the_size(self) -> bool { true }

}

/// What the reader should do about the second layout, asked at one of the two
/// [`Moment`]s and answered with no engine anywhere near it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ask {
    /// Open a second document of this book and lay it out for this surface.
    Open((usize, usize)),
    /// Lay the one that is already open out again, for this surface.
    LayOutAgain((usize, usize)),
    /// Give the one that is open back. What it owes is more than this moment
    /// may spend, and an open second document that can never become
    /// [`Other::Ready`] is dead weight: a turn will not swap to it, and every
    /// turn that cannot swap owes it another layout. The next parked wait
    /// builds a fresh one.
    Drop(String),
    /// Do not start one, say so once, and leave it alone until a park.
    Refuse(String),
    /// Nothing to do here.
    Nothing,
}

/// Whether to build the second layout now, and which half of the work it is.
///
/// An uninterruptible second layout is allowed only for small documents, in
/// either state. Parked preparation used to bypass this gate and could delay a
/// reopen by 35 seconds on Renegades. Large documents keep their prepared current
/// orientation; the other orientation is laid out only when requested.
pub fn ask(state: Other, at: Moment, surface: (usize, usize), book_bytes: u64) -> Ask {
    match state {
        Other::Ready(_) | Other::Refused | Other::Dropped => Ask::Nothing,
        Other::NotYet => match (at.asks_the_size(), aside_fits_the_tap_bound(book_bytes)) {
            (true, Err(why)) => Ask::Refuse(why),
            _ => Ask::Open(surface),
        },
        Other::Owed(owed) => match (at.asks_the_size(), aside_fits_the_tap_bound(book_bytes)) {
            (true, Err(why)) => Ask::Drop(why),
            _ => Ask::LayOutAgain(owed),
        },
    }
}

// ---------------------------------------------------------------------------
// a turn that arrives during a relayout (round 58b item 4)

/// The orientation the device is asking for while the reader is busy laying
/// the book out for the last one.
///
/// # Why the reader needs one at all
///
/// The relayout runs on the reading thread (DEVIATIONS 495 deviation 1), so
/// for the seconds it takes, the reader looks at nothing: not the orientation
/// file, not the keys, not the glass. A reader who turns the device three
/// times in that window has published three orientations, and the file holds
/// the LAST of them, because the daemon writes one file rather than a queue.
///
/// So the rule is: look again at the two moments when looking is free, and act
/// on what is there rather than on what was there.
///
/// * BEFORE the engine is called, and after the frame that answers the turn is
///   on the glass. A turn that arrived in that window has not cost a relayout
///   yet, so three quick turns cost ONE relayout, to the orientation the
///   device ended up in.
/// * AFTER the relayout, before the page goes down. That page is a page of a
///   surface the reader has already turned away from, so it is not drawn at
///   all and the loop goes straight round again with no poll to wait for.
///
/// # Why it is generic
///
/// The reader's own `fb::Rotation` lives in the launcher's panel module, which
/// this module does not import and must not: everything here is in the pure
/// set and is tested with no framebuffer, no engine and no device. Any small
/// copyable value that says which way up the device is will do, and the
/// reader's is that rotation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Wanted<T> {
    at: Option<T>,
}

impl<T: Copy + PartialEq> Wanted<T> {
    pub fn new() -> Wanted<T> {
        Wanted { at: None }
    }

    /// The device asked for this orientation. THE LAST ONE WINS, which is the
    /// whole of the coalescing: three turns in a second are one answer,
    /// because a reader holding a device is asking to be where they have ended
    /// up and not to be shown everywhere they passed through.
    pub fn asked(&mut self, want: T) {
        self.at = Some(want);
    }

    /// What is still owed, without taking it.
    pub fn pending(&self) -> Option<T> {
        self.at
    }

    /// Take what is owed, given where the reader has got to.
    ///
    /// `None` when nothing was asked for, and ALSO when what was asked for is
    /// the shape the reader is already in: a device turned over and back while
    /// the engine was working has asked for nothing at all, and a reader that
    /// laid the book out again for it would be paying seconds for a turn that
    /// cancelled itself.
    pub fn take(&mut self, now: T) -> Option<T> {
        match self.at.take() {
            Some(want) if want != now => Some(want),
            _ => None,
        }
    }
}
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel as this device reports it, and the two surfaces it presents.
    const PORTRAIT: (usize, usize) = (1264, 1680);
    const LANDSCAPE: (usize, usize) = (1680, 1264);

    #[test]
    fn a_half_turn_is_a_repaint_and_a_quarter_turn_is_a_reflow() {
        // The half turn, both ways. This is the one the reader was paying two
        // and a half seconds for and cannot move a line.
        assert_eq!(kind(PORTRAIT, PORTRAIT), Kind::Repaint);
        assert_eq!(kind(LANDSCAPE, LANDSCAPE), Kind::Repaint);
        // And the quarter turn, both ways, which is a different pagination.
        assert_eq!(kind(PORTRAIT, LANDSCAPE), Kind::Reflow);
        assert_eq!(kind(LANDSCAPE, PORTRAIT), Kind::Reflow);
    }

    #[test]
    fn the_poll_leaves_a_budget_a_frame_can_be_drawn_in() {
        // The arithmetic the poll's own value comes out of. A page turn on
        // this device is about 260 ms to render and blit (the reader's own
        // log), and the turn's first frame is that work over again with a
        // letterbox in front of it, so a budget under 300 ms would be a target
        // that could not be met.
        assert_eq!(frame_budget_ms(), 350);
        assert!(frame_budget_ms() >= 300, "no frame fits in {} ms", frame_budget_ms());
        assert_eq!(ANSWER_MS, POLL_MS as u128 + frame_budget_ms());
    }

    #[test]
    fn a_page_fits_inside_the_surface_it_did_not_expect_and_keeps_its_shape() {
        // Portrait into landscape: 1264x1680 at three quarters is 951x1264,
        // which is as tall as the surface, with the paper on the two sides.
        let f = fit(1264, 1680, 1680, 1264);
        assert_eq!((f.w, f.h), (951, 1264));
        assert_eq!((f.x, f.y), ((1680 - 951) / 2, 0));
        assert!(!f.whole());
        // And landscape into portrait, which is the same scale the other way:
        // the paper is above and below and no word is cut off the side.
        let g = fit(1680, 1264, 1264, 1680);
        assert_eq!((g.w, g.h), (1264, 951));
        assert_eq!((g.x, g.y), (0, (1680 - 951) / 2));
        // THE PROPORTIONS ARE KEPT TO THE PIXEL THE FLOOR COSTS. `w/sw` and
        // `h/sh` are the same ratio and each is rounded down once, so the
        // cross product can differ by up to one source pixel and no more. It
        // is stated as a cross product rather than as a division so that the
        // claim is about the box and not about a rounding of a rounding.
        for f in [f, g] {
            assert!(
                (f.w * f.sh).abs_diff(f.h * f.sw) <= f.sw.max(f.sh),
                "{}x{} of a {}x{} page is not the same shape",
                f.w,
                f.h,
                f.sw,
                f.sh
            );
        }
    }

    #[test]
    fn a_page_that_already_fits_goes_in_whole_and_is_never_blown_up() {
        // The same shape: the half turn, and nothing moves.
        let f = fit(1264, 1680, 1264, 1680);
        assert_eq!((f.x, f.y, f.w, f.h), (0, 0, 1264, 1680));
        assert!(f.whole());
        // A surface bigger in both directions: still 1:1, centred, on paper.
        // A page blown up would claim detail the render does not have.
        let g = fit(600, 800, 1264, 1680);
        assert_eq!((g.w, g.h), (600, 800));
        assert_eq!((g.x, g.y), ((1264 - 600) / 2, (1680 - 800) / 2));
        assert!(g.whole());
    }

    #[test]
    fn nothing_at_all_is_a_box_of_nothing_rather_than_a_divide_by_zero() {
        for (sw, sh, dw, dh) in [(0, 8, 4, 4), (8, 0, 4, 4), (8, 8, 0, 4), (8, 8, 4, 0)] {
            let f = fit(sw, sh, dw, dh);
            assert_eq!((f.w, f.h), (0, 0), "{sw}x{sh} into {dw}x{dh}");
        }
    }

    #[test]
    fn the_page_lands_in_the_box_and_the_rest_is_paper() {
        // A four by four page of ink, into an eight by four surface: the box
        // is four wide and four tall in the middle, and the twelve columns
        // either side are paper.
        let src = vec![0u8; 16];
        let f = fit(4, 4, 8, 4);
        assert_eq!((f.x, f.y, f.w, f.h), (2, 0, 4, 4));
        let mut dst = vec![7u8; 32];
        letterbox(&src, 4, 4, &f, &mut dst, 8, 4).expect("the page goes in");
        for y in 0..4 {
            for x in 0..8 {
                let want = if (2..6).contains(&x) { 0 } else { PAPER };
                assert_eq!(dst[y * 8 + x], want, "at {x},{y}");
            }
        }
    }

    #[test]
    fn the_pixels_are_averaged_over_the_area_they_came_from() {
        // Four rows, alternating paper and ink, halved. A sampler would give
        // two rows of one or the other; an average gives the grey between
        // them, snapped to the body's own eight levels.
        let src = vec![
            255, 255, 0, 0, //
            255, 255, 0, 0, //
            0, 0, 255, 255, //
            0, 0, 255, 255,
        ];
        let f = fit(4, 4, 2, 2);
        assert_eq!((f.w, f.h), (2, 2));
        let mut dst = vec![0u8; 4];
        letterbox(&src, 4, 4, &f, &mut dst, 2, 2).expect("the page goes in");
        assert_eq!(dst, vec![255, 0, 0, 255]);

        // And a source whose halves do not agree averages to the middle: two
        // paper pixels and two ink ones is 127 or 128, and the nearest of the
        // eight is 128's own neighbour at 146 or 109.
        let mixed = vec![255, 0, 0, 255];
        let g = fit(2, 2, 1, 1);
        let mut one = vec![0u8; 1];
        letterbox(&mixed, 2, 2, &g, &mut one, 1, 1).expect("the page goes in");
        assert!(crate::grey::BODY.contains(&one[0]), "{} is not one of the eight", one[0]);
        assert!(one[0] > 90 && one[0] < 160, "{} is not the middle", one[0]);
    }

    #[test]
    fn every_pixel_of_a_letterboxed_page_is_one_of_the_bodys_eight() {
        // The page under the bars is drawn in eight levels (round 10, off
        // stock's own frames), and a page that has been through the averager
        // must be too, or the turn's first frame would be the one thing on the
        // glass in 256.
        let src: Vec<u8> = (0..(64 * 64)).map(|i| (i % 256) as u8).collect();
        let f = fit(64, 64, 47, 47);
        let mut dst = vec![0u8; 47 * 47];
        letterbox(&src, 64, 64, &f, &mut dst, 47, 47).expect("the page goes in");
        for (i, p) in dst.iter().enumerate() {
            assert!(crate::grey::BODY.contains(p), "pixel {i} is {p}");
        }
    }

    #[test]
    fn a_buffer_of_the_wrong_size_is_said_out_loud_rather_than_drawn_round() {
        let f = fit(4, 4, 8, 4);
        let mut dst = vec![0u8; 32];
        assert!(letterbox(&[0u8; 15], 4, 4, &f, &mut dst, 8, 4).is_err());
        assert!(letterbox(&[0u8; 16], 4, 4, &f, &mut vec![0u8; 31], 8, 4).is_err());
        // And a fit measured for another page, which would put the box in the
        // wrong place with no complaint at all.
        let other = fit(8, 8, 8, 4);
        assert!(letterbox(&[0u8; 16], 4, 4, &other, &mut dst, 8, 4).is_err());
    }

    #[test]
    fn a_mark_is_carried_onto_the_page_it_was_made_on() {
        let f = fit(1264, 1680, 1680, 1264);
        // A line of highlight across the middle of a portrait page.
        let r = Rect { x: 96, y: 800, w: 1072, h: 66 };
        let m = moved(r, &f);
        // It is inside the box, and the box is inside the surface.
        assert!(m.x >= f.x && m.y >= f.y);
        assert!(m.right() <= f.x + f.w, "{} past {}", m.right(), f.x + f.w);
        assert!(m.bottom() <= f.y + f.h);
        // And it is where the words are: three quarters of the way in, three
        // quarters of the way down, the same fraction as before.
        assert_eq!(m.x, f.x + 96 * f.w / f.sw);
        assert_eq!(m.y, f.y + 800 * f.h / f.sh);
        // A page that goes in whole leaves its marks exactly where they were.
        let whole = fit(1264, 1680, 1264, 1680);
        assert_eq!(moved(r, &whole), r);
    }

    #[test]
    fn a_mark_thinner_than_the_scale_is_still_a_mark() {
        // One row of a rule, scaled by three quarters, is not no rows.
        let f = fit(1264, 1680, 1680, 1264);
        let m = moved(Rect { x: 100, y: 100, w: 1, h: 1 }, &f);
        assert_eq!((m.w, m.h), (1, 1));
        // And a rectangle of nothing stays nothing rather than becoming one
        // pixel of wash nobody asked for.
        let n = moved(Rect { x: 100, y: 100, w: 0, h: 0 }, &f);
        assert_eq!((n.w, n.h), (0, 0));
    }

    #[test]
    fn a_reflow_takes_the_position_first_and_puts_it_back_after() {
        // The turn as the reader performs it.
        let mut o = Order::new();
        o.did(Step::Position);
        o.did(Step::Panel);
        o.did(Step::Frame);
        o.did(Step::Layout);
        o.did(Step::Back);
        o.did(Step::Page);
        assert_eq!(o.kept_the_position(), Ok(()));
        assert_eq!(o.as_words(), "position, panel, frame, layout, back, page");
    }

    #[test]
    fn a_repaint_keeps_no_position_because_nothing_moved() {
        let mut o = Order::new();
        o.did(Step::Panel);
        o.did(Step::Frame);
        assert_eq!(o.kept_the_position(), Ok(()));
        // Taking one anyway is a turn that has grown a reflow nobody meant.
        let mut wrong = Order::new();
        wrong.did(Step::Position);
        wrong.did(Step::Panel);
        wrong.did(Step::Frame);
        assert!(wrong.kept_the_position().is_err());
    }

    #[test]
    fn every_way_a_turn_can_lose_the_readers_place_is_named() {
        // The position taken after the surface changed shape: the xpointer
        // would be read out of a document that is already being resized.
        let mut late = Order::new();
        for s in [Step::Panel, Step::Position, Step::Frame, Step::Layout, Step::Back, Step::Page] {
            late.did(s);
        }
        assert!(late.kept_the_position().is_err());

        // The position never taken at all.
        let mut none = Order::new();
        for s in [Step::Panel, Step::Frame, Step::Layout, Step::Back, Step::Page] {
            none.did(s);
        }
        assert!(none.kept_the_position().is_err());

        // Taken, and never put back: the reflow leaves the reader wherever the
        // new pagination happens to land, which is what round 2 chose an
        // xpointer to avoid.
        let mut lost = Order::new();
        for s in [Step::Position, Step::Panel, Step::Frame, Step::Layout, Step::Page] {
            lost.did(s);
        }
        assert!(lost.kept_the_position().is_err());

        // Put back before the layout, so the layout moved it again.
        let mut early = Order::new();
        for s in [Step::Position, Step::Panel, Step::Frame, Step::Back, Step::Layout, Step::Page] {
            early.did(s);
        }
        assert!(early.kept_the_position().is_err());

        // The relayout in front of the frame, which is the whole regression
        // this round is about: two and a half seconds of the old page the old
        // way up before anything reaches the glass.
        let mut slow = Order::new();
        for s in [Step::Position, Step::Panel, Step::Layout, Step::Back, Step::Frame, Step::Page] {
            slow.did(s);
        }
        assert!(slow.kept_the_position().is_err());

        // And a turn that drew no page after the relayout, which would leave
        // the letterboxed page up for good.
        let mut stuck = Order::new();
        for s in [Step::Position, Step::Panel, Step::Frame, Step::Layout, Step::Back] {
            stuck.did(s);
        }
        assert!(stuck.kept_the_position().is_err());
    }
    #[test]
    fn an_unmeasured_book_presents_only_the_settled_page() {
        // Unknown duration must not re-enable the scaled intermediate page.
        assert_eq!(draws(Cost { waited_ms: 0, relayout_ms: None, other_layout_ready: false }), Draws::Once);
        assert_eq!(draws(Cost { waited_ms: 240, relayout_ms: None, other_layout_ready: false }), Draws::Once);
        assert_eq!(Cost { waited_ms: 0, relayout_ms: None, other_layout_ready: false }.predicted_ms(), None);
    }

    #[test]
    fn a_short_book_inside_the_budget_is_drawn_once() {
        // A novel whose relayout is a fifth of a second, seen 200 ms after the
        // daemon wrote the file: 200 + 200 + 280 is 680, which is over.
        assert_eq!(draws(Cost { waited_ms: 200, relayout_ms: Some(200), other_layout_ready: false }), Draws::Once);
        // The same book seen promptly: 60 + 200 + 280 is 540, inside 600.
        let c = Cost { waited_ms: 60, relayout_ms: Some(200), other_layout_ready: false };
        assert_eq!(c.predicted_ms(), Some(540));
        assert_eq!(draws(c), Draws::Once);
        // And exactly on the budget is inside it: the target is what the
        // reader promised, not a number to stay short of.
        let exact = Cost { waited_ms: 100, relayout_ms: Some(ANSWER_MS - 100 - PAGE_MS), other_layout_ready: false };
        assert_eq!(exact.predicted_ms(), Some(ANSWER_MS));
        assert_eq!(draws(exact), Draws::Once);
    }

    #[test]
    fn slow_reflow_still_presents_only_the_settled_page() {
        // Slow books also get one settled presentation, without a zoom jump.
        for relayout in [2385u128, 2430, 2546, 2636] {
            for waited in [0u128, 100, 250, 407] {
                assert_eq!(
                    draws(Cost { waited_ms: waited, relayout_ms: Some(relayout), other_layout_ready: false }),
                    Draws::Once,
                    "{relayout} ms of relayout {waited} ms in"
                );
            }
        }
    }

    #[test]
    fn the_page_the_prediction_allows_for_is_the_one_the_reader_measured() {
        // PAGE_MS is the top of the reader's own 218 to 281 ms range and not
        // the bottom of it, because a prediction made on the best case answers
        // with one frame and then misses the budget.
        assert!(PAGE_MS >= 281 - 1, "{PAGE_MS} is under what a page costs");
        assert!(PAGE_MS < ANSWER_MS - POLL_MS as u128 + 1);
        // And a relayout of nothing at all still leaves room for the frame,
        // which is what says the two constants agree.
        assert_eq!(draws(Cost { waited_ms: POLL_MS as u128, relayout_ms: Some(0), other_layout_ready: false }), Draws::Once);
    }

    #[test]
    fn three_quick_turns_are_one_answer() {
        // The device is turned three times while the engine is laying the book
        // out for the first of them. The last one wins.
        let mut wanted: Wanted<u8> = Wanted::new();
        wanted.asked(1);
        wanted.asked(2);
        wanted.asked(3);
        assert_eq!(wanted.pending(), Some(3));
        assert_eq!(wanted.take(0), Some(3));
        // And taking it clears it: a turn is owed once.
        assert_eq!(wanted.take(0), None);
    }

    #[test]
    fn a_turn_that_cancelled_itself_costs_nothing() {
        // Turned over and back while the engine was working: the device is
        // asking to be where it already is, and a relayout for that would be
        // seconds paid for nothing.
        let mut wanted: Wanted<u8> = Wanted::new();
        wanted.asked(1);
        wanted.asked(0);
        assert_eq!(wanted.take(0), None);
        // Nothing asked for at all is also nothing to do.
        let mut quiet: Wanted<u8> = Wanted::new();
        assert_eq!(quiet.take(0), None);
        assert_eq!(quiet.pending(), None);
    }

    #[test]
    fn a_turn_that_draws_once_keeps_the_position_with_no_frame_in_front() {
        // Round 58b item 3's order: no answering frame at all, because the
        // relayout lands inside the budget and the real page is the only thing
        // anybody sees.
        let mut o = Order::new();
        for s in [Step::Position, Step::Panel, Step::Layout, Step::Back, Step::Page] {
            o.did(s);
        }
        assert_eq!(o.kept_the_position(), Ok(()));
        assert!(!o.answered(), "a one draw turn answered with a frame");
        assert_eq!(o.as_words(), "position, panel, layout, back, page");
        // And the two draw turn says it answered, which is what decides
        // whether the page that follows is a second frame on this surface.
        let mut two = Order::new();
        for s in [Step::Position, Step::Panel, Step::Frame, Step::Layout, Step::Back, Step::Page] {
            two.did(s);
        }
        assert!(two.answered());
    }

    #[test]
    fn a_turn_given_up_for_a_later_one_is_in_order_at_both_of_its_moments() {
        // Before the engine was called: the book is laid out once, for where
        // the device ended up (round 58b item 4).
        let mut early = Order::new();
        for s in [Step::Position, Step::Panel, Step::Frame, Step::Again] {
            early.did(s);
        }
        assert_eq!(early.kept_the_position(), Ok(()));
        // The same on a turn that was going to draw once and so has no frame.
        let mut quiet = Order::new();
        for s in [Step::Position, Step::Panel, Step::Again] {
            quiet.did(s);
        }
        assert_eq!(quiet.kept_the_position(), Ok(()));
        // And after it: the book IS laid out and the position IS put back, and
        // only the page is skipped, because it is a page of a surface the
        // reader has already turned away from.
        let mut late = Order::new();
        for s in [Step::Position, Step::Panel, Step::Frame, Step::Layout, Step::Back, Step::Again]
        {
            late.did(s);
        }
        assert_eq!(late.kept_the_position(), Ok(()));
        assert_eq!(late.as_words(), "position, panel, frame, layout, back, again");
    }

    #[test]
    fn giving_up_is_the_last_thing_a_turn_can_do() {
        // A turn that gave up and then went on anyway is a turn whose two
        // halves are for different orientations.
        let mut on = Order::new();
        for s in [Step::Position, Step::Panel, Step::Again, Step::Layout] {
            on.did(s);
        }
        assert!(on.kept_the_position().is_err());
        // Given up before the relayout and yet a page went down: that page is
        // of a surface the engine was never told about.
        let mut drew = Order::new();
        for s in [Step::Position, Step::Panel, Step::Page, Step::Again] {
            drew.did(s);
        }
        assert!(drew.kept_the_position().is_err());
        // And the position put back with nothing laid out to put it back into.
        let mut back = Order::new();
        for s in [Step::Position, Step::Panel, Step::Back, Step::Again] {
            back.did(s);
        }
        assert!(back.kept_the_position().is_err());
    }

    // -----------------------------------------------------------------------
    // the other layout of this book (round 58c)

    #[test]
    fn a_ready_layout_answers_one_draw_whatever_the_book_cost_last_time() {
        // A prepared layout changes the cost, not the number of presentations.
        let slow = Cost { waited_ms: 300, relayout_ms: Some(2430), other_layout_ready: true };
        assert_eq!(draws(slow), Draws::Once);
        assert_eq!(why(slow), Because::TheOtherLayout);
        // Unknown reflow cost also leaves the presentation policy unchanged.
        let unknown = Cost { waited_ms: 0, relayout_ms: None, other_layout_ready: true };
        assert_eq!(draws(unknown), Draws::Once);
        assert_eq!(why(unknown), Because::TheOtherLayout);
        // A missing prepared layout must not restore the interim frame.
        let slow = Cost { other_layout_ready: false, ..slow };
        assert_eq!(draws(slow), Draws::Once);
        assert_eq!(why(slow), Because::ItDoesNot);
        let unknown = Cost { other_layout_ready: false, ..unknown };
        assert_eq!(draws(unknown), Draws::Once);
    }

    #[test]
    fn the_stamp_can_name_which_of_the_three_reasons_it_was() {
        assert_eq!(Because::TheOtherLayout.as_str(), "the other layout was ready");
        assert_eq!(
            why(Cost { waited_ms: 60, relayout_ms: Some(200), other_layout_ready: false }),
            Because::ItFits
        );
        assert_eq!(
            why(Cost { waited_ms: 60, relayout_ms: Some(2000), other_layout_ready: false }),
            Because::ItDoesNot
        );
        // Every timing outcome now presents exactly once.
        for (because, drawn) in [
            (Because::TheOtherLayout, Draws::Once),
            (Because::ItFits, Draws::Once),
            (Because::ItDoesNot, Draws::Once),
        ] {
            let c = match because {
                Because::TheOtherLayout => {
                    Cost { waited_ms: 0, relayout_ms: None, other_layout_ready: true }
                }
                Because::ItFits => {
                    Cost { waited_ms: 0, relayout_ms: Some(100), other_layout_ready: false }
                }
                Because::ItDoesNot => {
                    Cost { waited_ms: 0, relayout_ms: Some(2400), other_layout_ready: false }
                }
            };
            assert_eq!(why(c), because);
            assert_eq!(draws(c), drawn);
        }
    }

    #[test]
    fn a_second_document_is_only_ready_for_the_surface_it_was_laid_out_for() {
        assert!(!Other::NotYet.ready_for(LANDSCAPE));
        assert!(!Other::Refused.ready_for(LANDSCAPE));
        // Open and owing a layout is NOT ready, which is the distinction the
        // whole round turns on: a reader that swapped to this would promise a
        // page render and then spend two and a half seconds in the engine.
        assert!(!Other::Owed(LANDSCAPE).ready_for(LANDSCAPE));
        assert!(Other::Owed(LANDSCAPE).open());
        assert!(Other::Ready(LANDSCAPE).ready_for(LANDSCAPE));
        // And it is ready for ONE surface. A second document laid out for
        // landscape is no use to a turn into portrait.
        assert!(!Other::Ready(LANDSCAPE).ready_for(PORTRAIT));
    }

    #[test]
    fn only_a_reader_with_no_second_document_asks_for_one() {
        // The idle slot has two questions and this is the first: is there a
        // document at all?
        assert_eq!(Other::default(), Other::NotYet);
        assert!(!Other::NotYet.open());
        assert!(!Other::Refused.open());
        // The second is whether the one there is owes a layout.
        assert_eq!(Other::Owed(PORTRAIT).work(), Some(PORTRAIT));
        assert_eq!(Other::Ready(PORTRAIT).work(), None);
        assert_eq!(Other::NotYet.work(), None);
        // A device that said no is asked once and then left alone.
        assert_eq!(Other::Refused.work(), None);
        assert_eq!(Other::Refused.went_stale(), Other::Refused);
    }

    #[test]
    fn a_setting_change_costs_the_layout_and_not_the_document() {
        // The document is the expensive half: a parse and a layout, four
        // seconds on the largest book on this card. A slider moved in the Aa
        // panel leaves it open and owing one layout.
        assert_eq!(Other::Ready(LANDSCAPE).went_stale(), Other::Owed(LANDSCAPE));
        // And it is idempotent: three sliders moved in one pass owe one
        // layout between them.
        assert_eq!(Other::Owed(LANDSCAPE).went_stale(), Other::Owed(LANDSCAPE));
        // A reader who has never had one still has none.
        assert_eq!(Other::NotYet.went_stale(), Other::NotYet);
    }

    #[test]
    fn second_layout_preserves_the_reserve_at_the_boundary() {
        const FLOOR: u64 = 128 * 1024;
        assert_eq!(room_for_a_second_layout(FLOOR + SECOND_LAYOUT_KB, FLOOR), Ok(()));
        let e = room_for_a_second_layout(FLOOR + SECOND_LAYOUT_KB - 1, FLOOR).unwrap_err();
        assert!(e.contains("residency reserve"));
        assert!(room_for_a_second_layout(FLOOR - 1, FLOOR).is_err());
        assert!(room_for_a_second_layout(0, FLOOR).is_err());
        assert!(room_for_a_second_layout(u64::MAX, u64::MAX).is_err());
        // A reader's shared buffers no longer get charged a second time.
        assert_eq!(room_for_a_second_layout(FLOOR + SECOND_LAYOUT_KB + 1, FLOOR), Ok(()));
    }

    #[test]
    fn the_idle_wait_before_a_second_layout_is_round_52s_own_ten_seconds() {
        assert_eq!(SECOND_LAYOUT_IDLE_MS, 10_000);
        // Longer than the whole of a turn's own budget by a wide margin: this
        // is not a latency, it is a promise that nobody is holding the device.
        assert!(SECOND_LAYOUT_IDLE_MS > ANSWER_MS * 10);
    }

    // -----------------------------------------------------------------------
    // round 64 item 2: the tap that must not wait

    #[test]
    fn the_tap_bound_is_stricter_than_the_answer_a_reader_asked_for() {
        assert_eq!(TAP_BOUND_MS, 500);
        // Noticing must be quicker than answering, or the promise is the
        // wrong way round.
        assert!(TAP_BOUND_MS < ANSWER_MS, "{TAP_BOUND_MS} is not under {ANSWER_MS}");
        // And quicker than one page render, which is what the reader spends
        // on a turn it has already decided to make.
        assert!(TAP_BOUND_MS > POLL_MS as u128, "the poll itself would break the bound");
    }

    /// THE THRESHOLD IS THE MEASUREMENT, and this is where the two are held
    /// together: 500 ms at the dearest rate measured on the device is 102,459
    /// bytes, and the constant is that rounded down.
    #[test]
    fn the_threshold_is_the_bound_at_the_dearest_rate_measured() {
        let at_the_bound = TAP_BOUND_MS as u64 * 1000 * 1024 / ASIDE_WORST_US_PER_KIB;
        assert_eq!(at_the_bound, 102_400, "the arithmetic moved");
        assert!(ASIDE_MAX_BOOK_BYTES < at_the_bound, "the threshold is over the bound");
        assert_eq!(ASIDE_MAX_BOOK_BYTES, 100_000);
        // AND THE DEAREST RATE IS THE TABLE'S, computed from the two measured
        // figures rather than copied: All That's Unseen, 3,685 ms over
        // 754,669 bytes.
        let rate = 3_685u64 * 1000 * 1024 / 754_669;
        assert_eq!(rate, ASIDE_WORST_US_PER_KIB, "the dearest rate in the table moved");
    }

    /// EVERY BOOK ON THE CARD IS REFUSED, and the test says so with the
    /// figures rather than leaving it to the note. If a later round makes the
    /// second layout cheap, this is the test that will fail and say what
    /// changed.
    #[test]
    fn no_book_measured_on_this_card_gets_a_second_layout() {
        let card: [(&str, u64, u128); 7] = [
            ("The Odyssey", 445_168, 1_503),
            ("All That's Unseen", 754_669, 3_685),
            ("Dogs, Boys", 904_377, 4_280),
            ("All About Love", 997_677, 934),
            ("Dungeon Crawler Carl", 1_154_770, 3_195),
            ("Educated", 1_969_155, 4_227),
            ("Salt", 5_191_838, 2_904),
        ];
        let mut cheapest = u128::MAX;
        for (name, bytes, measured_ms) in card {
            assert!(measured_ms > TAP_BOUND_MS, "{name} was measured inside the bound");
            assert!(bytes > ASIDE_MAX_BOOK_BYTES, "{name} is under the threshold");
            let e = aside_fits_the_tap_bound(bytes).unwrap_err();
            assert!(e.contains(&bytes.to_string()), "{name}: {e}");
            assert!(e.contains("500"), "{name}: {e}");
            // And no book in the table is dearer than the rate the threshold
            // was set from, which is what makes it the WORST rate.
            let rate = measured_ms as u64 * 1000 * 1024 / bytes;
            assert!(rate <= ASIDE_WORST_US_PER_KIB, "{name} is {rate} microseconds a KiB");
            cheapest = cheapest.min(measured_ms);
        }
        // The headline of the round's second item: the cheapest second layout
        // on this card is 934 ms, which is nearly twice the bound.
        assert_eq!(cheapest, 934);
        assert!(cheapest > TAP_BOUND_MS);
    }

    // -----------------------------------------------------------------------
    // round 64b: where the second layout is built

    /// Salt, which is the book every figure in this round was measured on.
    const SALT_BYTES: u64 = 5_191_838;

    #[test]
    fn large_preparation_never_blocks_a_tap_or_reopen() {
        for moment in [Moment::TheIdleSlot, Moment::TheParkedWait] {
            for bytes in [SALT_BYTES, 32_900_000, 433_308_004] {
                assert!(matches!(ask(Other::NotYet, moment, LANDSCAPE, bytes), Ask::Refuse(_)));
                assert!(matches!(ask(Other::Owed(LANDSCAPE), moment, PORTRAIT, bytes), Ask::Drop(_)));
                assert_eq!(ask(Other::Ready(PORTRAIT), moment, LANDSCAPE, bytes), Ask::Nothing);
            }
            assert_eq!(ask(Other::NotYet, moment, LANDSCAPE, ASIDE_MAX_BOOK_BYTES), Ask::Open(LANDSCAPE));
            assert_eq!(ask(Other::Owed(LANDSCAPE), moment, PORTRAIT, ASIDE_MAX_BOOK_BYTES), Ask::LayOutAgain(LANDSCAPE));
        }
    }

    /// THE STATE A DROP LEAVES BEHIND, and the one thing it must not do: ask
    /// for the same work again on the next pass.
    #[test]
    fn a_dropped_second_layout_is_left_alone_until_a_park_puts_it_back_to_not_yet() {
        let dropped = Other::Dropped;
        assert!(!dropped.open(), "a dropped second layout is not open");
        assert!(!dropped.ready_for(PORTRAIT));
        assert!(!dropped.ready_for(LANDSCAPE));
        assert_eq!(dropped.work(), None);
        // A setting changing under it changes nothing: there is no document.
        assert_eq!(dropped.went_stale(), Other::Dropped);
        assert_eq!(dropped.as_str(), "given back until the next park");
        // NEITHER MOMENT ASKS FOR ANY WORK, which is what stops the idle slot
        // opening a second layout it has just given back ten seconds ago.
        for at in [Moment::TheIdleSlot, Moment::TheParkedWait] {
            assert_eq!(ask(dropped, at, PORTRAIT, SALT_BYTES), Ask::Nothing, "{}", at.as_str());
            assert_eq!(ask(Other::Refused, at, PORTRAIT, 1), Ask::Nothing);
            assert_eq!(ask(Other::Ready(PORTRAIT), at, PORTRAIT, 1), Ask::Nothing);
        }
        // And the park is what un-drops it: `v.other` goes back to NotYet with
        // the panel, whatever it was, which is the line in the reader's park
        // that round 58c already wrote.
        assert_eq!(
            ask(Other::NotYet, Moment::TheParkedWait, PORTRAIT, ASIDE_MAX_BOOK_BYTES),
            Ask::Open(PORTRAIT)
        );
    }

    /// The settle before a parked reader spends the parse, and what it is for.
    #[test]
    fn the_parked_settle_is_the_idle_slots_own_ten_seconds() {
        assert_eq!(PARKED_ASIDE_SETTLE_MS, SECOND_LAYOUT_IDLE_MS);
        assert_eq!(PARKED_ASIDE_SETTLE_MS, 10_000);
        // IT IS NOT A TAP BOUND AND MUST NOT BE READ AS ONE. Nothing here is
        // promising to answer a finger: the launcher owns the input while this
        // reader is parked. It is stillness before spending seconds that a
        // resume cannot interrupt, and it is exactly twenty times the bound.
        assert_eq!(PARKED_ASIDE_SETTLE_MS, TAP_BOUND_MS * 20);
    }

    #[test]
    fn a_book_under_the_threshold_still_gets_one_and_an_unmeasurable_one_does_not() {
        assert_eq!(aside_fits_the_tap_bound(1), Ok(()));
        assert_eq!(aside_fits_the_tap_bound(ASIDE_MAX_BOOK_BYTES), Ok(()));
        assert!(aside_fits_the_tap_bound(ASIDE_MAX_BOOK_BYTES + 1).is_err());
        // A BOOK WHOSE SIZE COULD NOT BE READ IS A BOOK TOO BIG, which is
        // room_for_a_second_layout's own rule about /proc/meminfo: the answer
        // to "I cannot measure it" must not be "carry on as though it were
        // fine".
        let e = aside_fits_the_tap_bound(0).unwrap_err();
        assert!(e.contains("could not be read"), "{e}");
    }
}

/// Lock the page shape without flipping an already matching orientation.
/// reMarkable's framebuffer is portrait; Kobo's is landscape.
pub fn locked_rotation(choice: crate::conf::Rotate, now: crate::fb::Rotation,
                       native_portrait: bool) -> crate::fb::Rotation {
    use crate::fb::Rotation::*;
    let portrait = matches!(now, None | Cw180) == native_portrait;
    match choice {
        crate::conf::Rotate::Auto => now,
        crate::conf::Rotate::Portrait if portrait => now,
        crate::conf::Rotate::Landscape if !portrait => now,
        crate::conf::Rotate::Portrait => if native_portrait { None } else { Cw90 },
        crate::conf::Rotate::Landscape => if native_portrait { Cw90 } else { None },
    }
}

#[cfg(test)]
mod device_orientation_tests {
    use super::locked_rotation;
    use crate::{conf::Rotate, fb::Rotation::*};

    #[test]
    fn sensor_directions_follow_native_panel_geometry() {
        use libra2_ui::orient::Orientation::*;
        for (direction, kobo, portrait) in [
            (PortraitRight, Cw90, None), (PortraitLeft, Cw270, Cw180),
            (LandscapeButtonsDown, None, Cw270), (LandscapeButtonsUp, Cw180, Cw90),
        ] {
            assert_eq!(super::sensor_rotation(direction, false), kobo);
            assert_eq!(super::sensor_rotation(direction, true), portrait);
        }
    }

    #[test]
    fn locks_preserve_matching_shape_on_both_devices() {
        for native_portrait in [false, true] {
            for now in [None, Cw90, Cw180, Cw270] {
                assert_eq!(locked_rotation(Rotate::Auto, now, native_portrait), now);
                let portrait = matches!(now, None | Cw180) == native_portrait;
                let p = locked_rotation(Rotate::Portrait, now, native_portrait);
                let l = locked_rotation(Rotate::Landscape, now, native_portrait);
                assert_eq!(matches!(p, None | Cw180), native_portrait);
                assert_ne!(matches!(l, None | Cw180), native_portrait);
                if portrait { assert_eq!(p, now); } else { assert_eq!(l, now); }
            }
        }
    }
}

/// The same sensor directions, relative to the panel's native geometry.
pub fn sensor_rotation(o: libra2_ui::orient::Orientation, native_portrait: bool) -> crate::fb::Rotation {
    o.panel_rotation(native_portrait)
}
