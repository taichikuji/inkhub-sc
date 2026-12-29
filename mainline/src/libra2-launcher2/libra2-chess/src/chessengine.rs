//! What is said down the pipe to GNU Chess, and what comes back (round 41b).
//!
//! # The engine is not ours and this file is the whole of the border
//!
//! `mainline/gnuchess.lock` carries the survey and the pin: the player is GNU
//! Chess 6.2.9, GPL-3.0-or-later, cross built by
//! `mainline/build-gnuchess.sh` and packed into `out/chess.img` beside our own
//! binary. It is a SEPARATE PROGRAM this app talks to over a pipe, not a
//! library linked into ours, which is why the two licences sit side by side in
//! the image and neither reaches into the other.
//!
//! # Why there is a trait here
//!
//! Everything in this file except the trait is a state machine over lines of
//! text, and a state machine over lines of text is a pure function. So the
//! pipe itself is one trait with three methods, `libra2-chess/src/chesspipe.rs` is the
//! implementation that has a process behind it, and the tests below drive the
//! whole protocol through a stub that answers out of a list. That is the
//! brief's own requirement and it is also the only way to test this at all: a
//! test that needed an armv7 binary would be a test that runs nowhere.
//!
//! # The one protocol decision, and it is FORCE ALL THE WAY THROUGH
//!
//! The xboard protocol has two modes. In force mode the engine records the
//! moves it is told and does nothing else; out of it, it answers every move
//! with one of its own. The obvious arrangement is to leave force mode after
//! the first `go` and let the engine play by itself from there.
//!
//! This does the other thing: `force` again after every move the engine makes,
//! so the engine is in force mode at every point where this app is not in the
//! middle of asking for a move. It costs one line per move and it buys the
//! thing that matters on a device with a quarter-second panel: there is never
//! a moment when the engine might send a move nobody asked for. Undo, a new
//! game, a resumed game off the card and a strength changed mid-game are all
//! just lines sent into a machine that is sitting still, and none of them has
//! to race a search.

use crate::chessboard::Move;

/// How hard the engine tries.
///
/// THREE AND NOT A SLIDER. A slider over twenty depths would be twenty
/// settings a reader has to understand to answer one question, which is
/// whether they want to win. Three is what every chess set on a shelf offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Strength {
    Gentle,
    Steady,
    Hard,
}

impl Strength {
    /// In the order the control cycles through them.
    pub const ALL: [Strength; 3] = [Strength::Gentle, Strength::Steady, Strength::Hard];

    /// The word on the control. A word rather than a number, because "3" is
    /// not an answer to "how hard should this be".
    pub fn as_str(self) -> &'static str {
        match self {
            Strength::Gentle => "Gentle",
            Strength::Steady => "Steady",
            Strength::Hard => "Hard",
        }
    }

    /// The word, back to the strength. Used by the saved game on the card,
    /// where an unknown word falls back to the middle rather than refusing to
    /// load a game over it.
    pub fn from_str(s: &str) -> Option<Strength> {
        Strength::ALL.into_iter().find(|st| st.as_str() == s)
    }

    /// The next one round, which is what the control does.
    pub fn next(self) -> Strength {
        match self {
            Strength::Gentle => Strength::Steady,
            Strength::Steady => Strength::Hard,
            Strength::Hard => Strength::Gentle,
        }
    }

    /// How deep the search may go, and how long it may take.
    ///
    /// BOTH, and the seconds are the one that actually bites. This is an
    /// 800 MHz single core with no floating point to spare and a panel that
    /// takes a quarter of a second to answer; a depth alone would be a
    /// strength whose cost nobody can predict on a position that happens to
    /// open up. The depth sets the character of the play and the clock keeps
    /// the reader from waiting, and whichever comes first ends the search.
    pub fn depth(self) -> u32 {
        match self {
            Strength::Gentle => 1,
            Strength::Steady => 3,
            Strength::Hard => 6,
        }
    }

    pub fn seconds(self) -> u32 {
        match self {
            Strength::Gentle => 1,
            Strength::Steady => 4,
            Strength::Hard => 12,
        }
    }
}

/// The pipe, as everything above it sees one.
///
/// Three methods and no more. `libra2-chess/src/chesspipe.rs` has a process behind it;
/// the tests in this file have a list.
pub trait Talker {
    /// One line to the engine. The newline is this method's to add, so
    /// nothing above it can forget one and hang the protocol.
    fn send(&mut self, line: &str) -> Result<(), String>;

    /// Whatever whole lines have arrived since the last ask, and never a
    /// partial one. It does not block: a loop that waited on the engine would
    /// be a loop that stops reading the panel's touch node, which is round
    /// 26b's own measured fault.
    fn receive(&mut self) -> Result<Vec<String>, String>;

    /// Is there still a process there?
    fn alive(&mut self) -> bool;
}

/// What a line from the engine turned out to mean.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Heard {
    /// `move e7e5`: the engine played.
    Played(Move),
    /// The engine will not take the move that was sent, with its own words.
    Refused(String),
    /// The engine says the game is over, with the result it named.
    Result(String),
    /// Anything else, kept for the log and nothing else.
    Chatter(String),
}

/// Read one line of the engine's output.
///
/// PURE, AND IT IS THE HALF THAT CAN BE WRONG. Everything this app believes
/// about what the engine did comes through this function, so it is the one
/// place worth a table of examples, and the table is at the foot of this file.
pub fn hear(line: &str) -> Heard {
    let t = line.trim();

    // TWO SPELLINGS OF "I PLAYED", AND THAT IS MEASURED RATHER THAN ASSUMED.
    //
    // The xboard protocol says an engine answers `go` with `move e7e5`, and
    // that is what the engine's own adapter emits. The `gnuchess` binary in
    // `--xboard` mode does NOT: it prints the move number line and then
    // `My move is : e7e5`, which is
    // `src/frontend/engine.cc:323` in the release this tree pins and which
    // `mainline/build-gnuchess.sh`'s bench probe put on the terminal before a
    // line of this parser was written. Both are read, because the protocol's
    // own spelling must keep working if the app is ever pointed at the
    // adapter, and the one the pinned binary actually sends must work today.
    //
    // THE MOVE NUMBER LINE IS DELIBERATELY NOT READ. `1. ... e7e5` carries
    // the same move as the line after it, and a parser that took both would
    // play the engine's move twice.
    for lead in ["move ", "My move is : ", "My move is: "] {
        if let Some(rest) = t.strip_prefix(lead) {
            if let Some(m) = Move::from_coordinates(rest.trim()) {
                return Heard::Played(m);
            }
            return Heard::Chatter(t.to_string());
        }
    }

    // The engine will not have the move that was sent. GNU Chess says
    // "Invalid move: e2e5" (`src/frontend/cmd.cc:909`); the protocol's own
    // word is "Illegal move", which other engines and the adapter use. Both
    // mean the same thing here, which is that this app offered something the
    // engine does not agree is a move.
    for lead in ["Illegal move", "Invalid move"] {
        if t.len() >= lead.len() && t[..lead.len()].eq_ignore_ascii_case(lead) {
            return Heard::Refused(t.to_string());
        }
    }
    if t.starts_with("Error ") {
        return Heard::Refused(t.to_string());
    }

    // The results, which an engine sends when it mates, is mated, or resigns.
    for result in ["1-0", "0-1", "1/2-1/2"] {
        if t.starts_with(result) {
            return Heard::Result(t.to_string());
        }
    }
    if t.starts_with("resign") {
        return Heard::Result("resign".to_string());
    }

    Heard::Chatter(t.to_string())
}

/// The engine, spoken to.
pub struct Engine<T: Talker> {
    pipe: T,
    /// Whether the engine is sitting in force mode, which it is at every
    /// point where this app is not waiting for a move. See the header.
    forced: bool,
    /// Whether a `go` is outstanding, which is the only state in which a
    /// `move` line is expected.
    thinking: bool,
    /// What it last said that was not a move, for the log.
    pub last_said: String,
}

impl<T: Talker> Engine<T> {
    /// Open the conversation.
    ///
    /// `xboard` and `protover 2` are the handshake every engine takes;
    /// `random` asks for a little variety, so that a reader who opens this
    /// twice does not play the same game twice, and an engine that does not
    /// have it answers with an error line this app throws away.
    pub fn open(pipe: T, strength: Strength) -> Result<Engine<T>, String> {
        let mut e = Engine { pipe, forced: false, thinking: false, last_said: String::new() };
        e.pipe.send("xboard")?;
        e.pipe.send("protover 2")?;
        e.pipe.send("random")?;
        e.new_game(strength)?;
        Ok(e)
    }

    /// Start again from the board a game starts on.
    pub fn new_game(&mut self, strength: Strength) -> Result<(), String> {
        self.pipe.send("new")?;
        self.thinking = false;
        self.forced = false;
        self.set_strength(strength)?;
        self.hold()?;
        Ok(())
    }

    /// How hard it tries, from now on.
    ///
    /// Sent as two lines because it is two facts: `depth` is the depth and `st`
    /// is the clock. See [`Strength::depth`].
    pub fn set_strength(&mut self, strength: Strength) -> Result<(), String> {
        self.pipe.send(&format!("depth {}", strength.depth()))?;
        self.pipe.send(&format!("st {}", strength.seconds()))?;
        Ok(())
    }

    /// Put the engine in force mode, if it is not there already.
    ///
    /// Idempotent on purpose: everything below calls it without having to know
    /// where the engine was, and a second `force` down the pipe would be a
    /// line for nothing.
    pub fn hold(&mut self) -> Result<(), String> {
        if !self.forced {
            self.pipe.send("force")?;
            self.forced = true;
        }
        Ok(())
    }

    /// Tell it a move that has been played on this board.
    ///
    /// It does NOT ask for one back. `think` is the separate call, which is
    /// what lets a resumed game replay twenty moves into the engine without
    /// twenty searches happening on the way.
    pub fn played(&mut self, m: Move) -> Result<(), String> {
        self.hold()?;
        self.pipe.send(&format!("usermove {}", m.coordinates()))
    }

    /// Ask for a move.
    pub fn think(&mut self) -> Result<(), String> {
        self.pipe.send("go")?;
        self.forced = false;
        self.thinking = true;
        Ok(())
    }

    /// Take back plies, which is what the app's own undo is made of.
    ///
    /// TWO PLIES FOR ONE UNDO, because a reader's undo takes back what they
    /// did and what was done to them: undoing one ply would hand the reader a
    /// board where it is the engine's move and nothing to do but wait for the
    /// same move again.
    pub fn take_back(&mut self, plies: u32) -> Result<(), String> {
        self.hold()?;
        for _ in 0..plies {
            self.pipe.send("undo")?;
        }
        self.thinking = false;
        Ok(())
    }

    /// Is a search outstanding?
    pub fn is_thinking(&self) -> bool {
        self.thinking
    }

    /// Is the engine still there?
    pub fn alive(&mut self) -> bool {
        self.pipe.alive()
    }

    /// Say goodbye. Best effort: a pipe that has already gone is a pipe that
    /// cannot be told anything, and this app is on its way out anyway.
    pub fn close(&mut self) {
        let _ = self.pipe.send("quit");
    }

    /// Read whatever has arrived, and hand back what it meant.
    ///
    /// A MOVE ENDS THE SEARCH AND PUTS THE ENGINE BACK IN FORCE MODE, which is
    /// the header's whole arrangement in three lines. Everything after the
    /// move in the same batch of lines is still read, so a `1-0` that follows
    /// a mating move is not lost.
    pub fn listen(&mut self) -> Result<Vec<Heard>, String> {
        let lines = self.pipe.receive()?;
        let mut out = Vec::with_capacity(lines.len());
        for line in lines {
            let heard = hear(&line);
            match &heard {
                Heard::Played(_) => {
                    self.thinking = false;
                    // The engine left force mode when it answered `go`. Put it
                    // back, so nothing it does next is a surprise.
                    self.forced = false;
                    self.hold()?;
                }
                Heard::Refused(what) | Heard::Result(what) => {
                    self.last_said = what.clone();
                    self.thinking = false;
                }
                Heard::Chatter(what) => {
                    if !what.is_empty() {
                        self.last_said = what.clone();
                    }
                    continue;
                }
            }
            out.push(heard);
        }
        Ok(out)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::chessboard::{Kind, Position};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The engine, stubbed: it writes down what it was told and answers out
    /// of a list somebody put there.
    ///
    /// This is what the brief asks for in so many words, and it is also the
    /// only stub that proves anything: the protocol above is a state machine
    /// whose whole behaviour is which line it sends next, so a stub that
    /// records the lines IS the assertion.
    #[derive(Default)]
    pub struct Stub {
        pub said: Rc<RefCell<Vec<String>>>,
        pub queued: Rc<RefCell<Vec<String>>>,
        pub gone: bool,
    }

    impl Stub {
        pub fn new() -> Stub {
            Stub::default()
        }
        pub fn will_say(&mut self, lines: &[&str]) {
            self.queued.borrow_mut().extend(lines.iter().map(|s| s.to_string()));
        }
        pub fn heard(&self) -> Vec<String> {
            self.said.borrow().clone()
        }
    }

    impl Talker for Stub {
        fn send(&mut self, line: &str) -> Result<(), String> {
            if self.gone {
                return Err("the engine has gone".to_string());
            }
            self.said.borrow_mut().push(line.to_string());
            Ok(())
        }
        fn receive(&mut self) -> Result<Vec<String>, String> {
            Ok(self.queued.borrow_mut().drain(..).collect())
        }
        fn alive(&mut self) -> bool {
            !self.gone
        }
    }

    fn opened() -> Engine<Stub> {
        Engine::open(Stub::new(), Strength::Steady).expect("the stub takes every line")
    }

    #[test]
    fn the_handshake_is_the_one_every_engine_takes() {
        let e = opened();
        assert_eq!(
            e.pipe.heard(),
            vec!["xboard", "protover 2", "random", "new", "depth 3", "st 4", "force"]
        );
    }

    #[test]
    fn a_move_is_told_and_a_search_is_asked_for_separately() {
        let mut e = opened();
        e.pipe.said.borrow_mut().clear();
        e.played(Move::plain(12, 28)).unwrap();
        assert_eq!(e.pipe.heard(), vec!["usermove e2e4"], "telling is not asking");
        assert!(!e.is_thinking());
        e.think().unwrap();
        assert_eq!(e.pipe.heard(), vec!["usermove e2e4", "go"]);
        assert!(e.is_thinking());
    }

    #[test]
    fn the_engines_move_comes_back_and_the_engine_goes_back_into_force() {
        let mut e = opened();
        e.played(Move::plain(12, 28)).unwrap();
        e.think().unwrap();
        e.pipe.said.borrow_mut().clear();
        e.pipe.will_say(&["move e7e5"]);
        let heard = e.listen().unwrap();
        assert_eq!(heard, vec![Heard::Played(Move::plain(52, 36))]);
        assert!(!e.is_thinking());
        assert_eq!(e.pipe.heard(), vec!["force"], "the engine is held after every move");
    }

    #[test]
    fn a_promotion_crosses_the_pipe_in_both_directions() {
        let mut e = opened();
        e.pipe.said.borrow_mut().clear();
        let promote = Move { from: 52, to: 60, promotion: Some(Kind::Queen) };
        e.played(promote).unwrap();
        assert_eq!(e.pipe.heard(), vec!["usermove e7e8q"]);
        e.pipe.will_say(&["move a2a1n"]);
        assert_eq!(
            e.listen().unwrap(),
            vec![Heard::Played(Move { from: 8, to: 0, promotion: Some(Kind::Knight) })]
        );
    }

    #[test]
    fn one_undo_takes_back_two_plies() {
        let mut e = opened();
        e.played(Move::plain(12, 28)).unwrap();
        e.think().unwrap();
        e.pipe.will_say(&["move e7e5"]);
        e.listen().unwrap();
        e.pipe.said.borrow_mut().clear();
        e.take_back(2).unwrap();
        assert_eq!(e.pipe.heard(), vec!["undo", "undo"]);
        assert!(!e.is_thinking());
    }

    #[test]
    fn force_is_sent_once_and_not_on_every_call() {
        let mut e = opened();
        e.pipe.said.borrow_mut().clear();
        e.hold().unwrap();
        e.hold().unwrap();
        e.played(Move::plain(12, 28)).unwrap();
        assert_eq!(e.pipe.heard(), vec!["usermove e2e4"], "the engine was already held");
    }

    #[test]
    fn a_new_game_says_new_then_the_strength_then_force() {
        let mut e = opened();
        e.pipe.said.borrow_mut().clear();
        e.new_game(Strength::Hard).unwrap();
        assert_eq!(e.pipe.heard(), vec!["new", "depth 6", "st 12", "force"]);
    }

    #[test]
    fn a_refusal_is_read_as_a_refusal_and_kept_for_the_log() {
        let mut e = opened();
        e.pipe.will_say(&["Illegal move: e2e5"]);
        let heard = e.listen().unwrap();
        assert_eq!(heard.len(), 1);
        assert!(matches!(heard[0], Heard::Refused(_)));
        assert_eq!(e.last_said, "Illegal move: e2e5");
    }

    #[test]
    fn chatter_is_thrown_away_and_kept_for_the_log_at_the_same_time() {
        let mut e = opened();
        e.pipe.will_say(&[
            "feature done=0",
            "feature myname=\"GNU Chess 6.2.9\"",
            "# a comment",
            "move d2d4",
        ]);
        let heard = e.listen().unwrap();
        assert_eq!(heard, vec![Heard::Played(Move::plain(11, 27))], "only the move gets through");
        assert_eq!(e.last_said, "# a comment", "and the last line before it is in the log");
    }

    #[test]
    fn a_result_after_a_mating_move_is_not_lost() {
        let mut e = opened();
        e.pipe.will_say(&["move d8h4", "0-1 {Black mates}"]);
        let heard = e.listen().unwrap();
        assert_eq!(heard.len(), 2);
        assert!(matches!(heard[0], Heard::Played(_)));
        assert!(matches!(heard[1], Heard::Result(_)));
    }

    #[test]
    fn every_line_the_engine_can_send_is_read_as_one_of_four_things() {
        let table: [(&str, Heard); 13] = [
            ("move e2e4", Heard::Played(Move::plain(12, 28))),
            ("move e7e8q", Heard::Played(Move { from: 52, to: 60, promotion: Some(Kind::Queen) })),
            ("  move g1f3  ", Heard::Played(Move::plain(6, 21))),
            ("Illegal move: e2e5", Heard::Refused("Illegal move: e2e5".into())),
            (
                "illegal move (in force mode): e9e9",
                Heard::Refused("illegal move (in force mode): e9e9".into()),
            ),
            ("Error (unknown command): frobnicate", Heard::Refused(
                "Error (unknown command): frobnicate".into(),
            )),
            ("1-0 {White mates}", Heard::Result("1-0 {White mates}".into())),
            ("1/2-1/2 {Stalemate}", Heard::Result("1/2-1/2 {Stalemate}".into())),
            ("resign", Heard::Result("resign".into())),
            ("feature done=1", Heard::Chatter("feature done=1".into())),
            // What the pinned binary actually says, measured on the bench by
            // mainline/build-gnuchess.sh before this parser existed.
            ("My move is : g8f6", Heard::Played(Move::plain(62, 45))),
            ("Invalid move: e2e5", Heard::Refused("Invalid move: e2e5".into())),
            // And the line that carries the same move as the one above it,
            // which must NOT be read as a move or the engine plays twice.
            ("1. ... g8f6", Heard::Chatter("1. ... g8f6".into())),
        ];
        for (line, want) in table {
            assert_eq!(hear(line), want, "{line:?}");
        }
        // A `move` line that is not a move at all is chatter and never a
        // panic, because it arrives from another program.
        assert_eq!(hear("move nonsense"), Heard::Chatter("move nonsense".into()));
        assert_eq!(hear("move e9e9"), Heard::Chatter("move e9e9".into()));
    }

    #[test]
    fn a_pipe_that_has_gone_is_an_error_and_never_a_panic() {
        let mut e = opened();
        e.pipe.gone = true;
        assert!(e.played(Move::plain(12, 28)).is_err());
        assert!(!e.alive());
    }

    #[test]
    fn the_three_strengths_climb_and_cycle() {
        let mut depths: Vec<u32> = Strength::ALL.iter().map(|s| s.depth()).collect();
        assert_eq!(depths, vec![1, 3, 6]);
        depths.sort_unstable();
        assert_eq!(depths, vec![1, 3, 6], "they are already in order");
        let seconds: Vec<u32> = Strength::ALL.iter().map(|s| s.seconds()).collect();
        assert_eq!(seconds, vec![1, 4, 12]);
        // The control cycles, so three presses come back where they started.
        let mut s = Strength::Gentle;
        for _ in 0..3 {
            s = s.next();
        }
        assert_eq!(s, Strength::Gentle);
        for s in Strength::ALL {
            assert_eq!(Strength::from_str(s.as_str()), Some(s));
        }
        assert_eq!(Strength::from_str("Ferocious"), None);
    }

    #[test]
    fn a_whole_opening_goes_down_the_pipe_in_the_order_a_game_happens_in() {
        // The one end-to-end check: the app's own loop, driven over a stub,
        // and the transcript read back. A protocol that worked one call at a
        // time and not in sequence would pass every test above and fail here.
        let mut e = opened();
        e.pipe.said.borrow_mut().clear();
        let mut p = Position::start();

        for (mine, theirs) in [("e2e4", "e7e5"), ("g1f3", "b8c6")] {
            let m = Move::from_coordinates(mine).unwrap();
            assert!(p.is_legal(m), "{mine} is legal in {}", p.to_fen());
            p = p.make(m);
            e.played(m).unwrap();
            e.think().unwrap();
            e.pipe.will_say(&[
                &format!("{}. ... {theirs}", p.fullmove),
                &format!("My move is : {theirs}"),
            ]);
            let heard = e.listen().unwrap();
            let Heard::Played(reply) = heard[0] else { panic!("no move came back") };
            assert!(p.is_legal(reply), "the engine's {theirs} is legal here");
            p = p.make(reply);
        }
        assert_eq!(
            e.pipe.heard(),
            vec![
                "usermove e2e4",
                "go",
                "force",
                "usermove g1f3",
                "go",
                "force",
            ]
        );
        assert_eq!(
            p.to_fen(),
            "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3"
        );
    }
}
