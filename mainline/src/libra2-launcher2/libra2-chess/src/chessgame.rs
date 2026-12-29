//! The game as the reader plays it, and the game as it is kept (round 41b).
//!
//! # What is here that is not in `board.rs`
//!
//! `board.rs` knows the rules and nothing about a person. This knows the
//! things a person does: that a move is TWO TAPS, that the first tap has to be
//! taken back if the second one lands somewhere else, that undo means a move
//! each and not one ply, that a pawn on the eighth rank is a question, and
//! that a game left half played has to be there when the app is opened again.
//!
//! # Two taps, and the first one is a question
//!
//! The first tap picks a piece up and the second puts it down, which is the
//! only interaction a chess board on a touch panel can have that does not need
//! a drag. A drag is worse here than anywhere else on this device: the panel
//! answers in a quarter of a second, so a piece dragged across the board would
//! be a piece that arrives at the far side after the finger, and a reader who
//! let go early would put a rook on the wrong file.
//!
//! So: tap a piece and the squares it may go to are marked in ink; tap one of
//! them and it goes. Tap anything else and the pick-up is taken back, which
//! costs one update and is the whole of what "cancel" needs to be.
//!
//! # The saved game is the moves and not the board
//!
//! One file on the card, and what is in it is the move list. A board would be
//! shorter to write and it would be the wrong thing to keep: the ENGINE has to
//! be brought back to the same position too, and the only thing an xboard
//! engine takes is moves. So the file is what a game is made of, the resume is
//! the same replay in this app and in the engine, and a file that has been
//! damaged fails in one sentence rather than putting a board on the glass that
//! the engine does not agree with.

use crate::chessboard::{Colour, Move, Outcome, Position};
use crate::chessengine::Strength;
use crate::chesslayout::{Control, PLAYING, PROMOTING};

/// Which side the reader plays.
///
/// WHITE, AND IT IS NOT A SETTING. The reader moves first, which means the app
/// opens on a board where something is expected of them rather than on one
/// that is thinking; and White at the bottom is how every board a reader has
/// seen is set out, so the drawing has one answer too. A colour switch would
/// be a setting whose whole effect is that the app opens by waiting.
pub const PLAYER: Colour = Colour::White;

/// What the app is waiting for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The reader's move.
    Yours,
    /// A pawn has reached the last rank and the controls are the four pieces
    /// it may become.
    Promoting { from: u8, to: u8 },
    /// The engine has been asked and has not answered.
    Waiting,
}

/// What a tap turned out to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tap {
    Square(u8),
    Control(Control),
}

/// What the loop has to do about it.
///
/// THE GAME DECIDES AND THE LOOP ACTS, which is `libra2-launcher/src/lib.rs`'s own rule about
/// callbacks said again about a pipe: this module has no I/O in it at all, so
/// it can be walked by `cargo test` on any machine, and every line that goes
/// down the pipe is one of these four answers turned into words by
/// `libra2-chess/src/lib.rs`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// The tap changed the screen and nothing else.
    Nothing,
    /// Tell the engine this move was played, then ask it for one.
    Play(Move),
    /// Take this many plies back at the engine.
    TakeBack(u32),
    /// Start again.
    Restart,
    /// The strength changed.
    SetStrength(Strength),
}

/// A game, in progress.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    /// Every position this game has been in. `[0]` is the board a game starts
    /// on and the last is now, so undo is a `pop` and there is no "unmake".
    positions: Vec<Position>,
    /// The moves that got here, one shorter than `positions`.
    moves: Vec<Move>,
    /// Each of those as a person writes it, worked out when the move was made
    /// because it needs the position BEFORE it.
    notation: Vec<String>,
    pub strength: Strength,
    pub phase: Phase,
    /// The square a finger picked up, if one has.
    pub selected: Option<u8>,
}

impl Default for Game {
    fn default() -> Self {
        Game::new(Strength::Steady)
    }
}

impl Game {
    /// A new game at this strength.
    pub fn new(strength: Strength) -> Game {
        Game {
            positions: vec![Position::start()],
            moves: Vec::new(),
            notation: Vec::new(),
            strength,
            phase: Phase::Yours,
            selected: None,
        }
    }

    /// Where the board is now.
    pub fn position(&self) -> &Position {
        self.positions.last().expect("a game always has at least the starting position")
    }

    /// The moves played, as a person writes them.
    pub fn notation(&self) -> &[String] {
        &self.notation
    }

    /// The moves played, as the engine speaks them. This is what a resume
    /// sends down the pipe.
    pub fn coordinates(&self) -> Vec<String> {
        self.moves.iter().map(|m| m.coordinates()).collect()
    }

    /// How many plies have been played.
    pub fn plies(&self) -> usize {
        self.moves.len()
    }

    /// Where the game stands.
    pub fn outcome(&self) -> Outcome {
        self.position().outcome()
    }

    /// The last move played, so the board can mark where it came from and
    /// where it went. A reader who looked away needs to be told what moved,
    /// and on a two-level panel the only way to say it is to mark the two
    /// squares.
    pub fn last_move(&self) -> Option<Move> {
        self.moves.last().copied()
    }

    /// The squares a picked-up piece may go to.
    ///
    /// The SQUARES and not the moves, because four promotions land on one
    /// square and a board that marked it four times would be marking it once.
    pub fn targets(&self) -> Vec<u8> {
        let Some(from) = self.selected else { return Vec::new() };
        let mut squares: Vec<u8> =
            self.position().legal_moves_from(from).into_iter().map(|m| m.to).collect();
        squares.sort_unstable();
        squares.dedup();
        squares
    }

    /// Which controls are on the glass.
    pub fn controls(&self) -> &'static [Control] {
        match self.phase {
            Phase::Promoting { .. } => &PROMOTING,
            _ => &PLAYING,
        }
    }

    /// The one sentence under the board.
    ///
    /// IT IS A SENTENCE AND NOT A CODE, which is this whole UI's rule and is
    /// the brief's own requirement for this app: check and mate are said in
    /// words. A reader who does not play chess is told what happened, and a
    /// reader who does is not slowed down by it.
    pub fn message(&self) -> String {
        if let Phase::Promoting { .. } = self.phase {
            return "The pawn is through. What does it become?".to_string();
        }
        let turn = self.position().turn;
        match self.outcome() {
            Outcome::Checkmate => {
                format!("Checkmate. {} wins.", turn.other().as_str())
            }
            Outcome::Stalemate => "Stalemate. The game is drawn.".to_string(),
            // THE SENTENCES ARE SHORT ON PURPOSE. The message box is the
            // width of the board, which is 904 px on the landscape, and the
            // body serif at 40 px runs about 45 characters into that. A
            // sentence longer than that is elided on one surface and not on
            // the other, which is the fault the preview harness caught on the
            // first render of these two.
            Outcome::DrawnByFifty => "Fifty moves with nothing taken. A draw.".to_string(),
            Outcome::DrawnByMaterial => "Neither side can mate. A draw.".to_string(),
            Outcome::Check => {
                if self.phase == Phase::Waiting {
                    "Check. Thinking.".to_string()
                } else if turn == PLAYER {
                    "Check. Your move.".to_string()
                } else {
                    "Check.".to_string()
                }
            }
            Outcome::Playing => {
                if self.phase == Phase::Waiting {
                    "Thinking.".to_string()
                } else if turn == PLAYER {
                    "Your move.".to_string()
                } else {
                    format!("{} to move.", turn.as_str())
                }
            }
        }
    }

    /// Is there anything left to do on this board?
    pub fn is_over(&self) -> bool {
        self.outcome().is_over()
    }

    /// A tap, and what the loop owes the engine for it.
    pub fn tap(&mut self, tap: Tap) -> Ask {
        match tap {
            Tap::Control(c) => self.control(c),
            Tap::Square(sq) => self.square(sq),
        }
    }

    fn control(&mut self, c: Control) -> Ask {
        match c {
            Control::Promote(kind) => {
                let Phase::Promoting { from, to } = self.phase else {
                    // A promotion control while nothing is promoting cannot be
                    // reached from the glass, because the row is not drawn.
                    // It answers rather than panicking, because a harness can
                    // ask for it.
                    return Ask::Nothing;
                };
                self.phase = Phase::Yours;
                self.selected = None;
                let m = Move { from, to, promotion: Some(kind) };
                self.play(m)
            }
            Control::Undo => self.undo(),
            Control::Strength => {
                self.strength = self.strength.next();
                Ask::SetStrength(self.strength)
            }
            Control::NewGame => {
                let strength = self.strength;
                *self = Game::new(strength);
                Ask::Restart
            }
        }
    }

    fn square(&mut self, sq: u8) -> Ask {
        // NOTHING A TAP CAN DO WHILE THE ENGINE IS THINKING, and that is a
        // decision rather than a lock. A move accepted now would be a move
        // played into a position the engine is already searching, and the two
        // boards would part company for the rest of the game. The reader is
        // told the engine is thinking in the sentence under the board.
        if self.phase == Phase::Waiting || self.is_over() {
            return Ask::Nothing;
        }
        // A pawn standing on the eighth rank is a question, and the answer is
        // a control rather than a square.
        if let Phase::Promoting { .. } = self.phase {
            return Ask::Nothing;
        }

        let position = self.position().clone();
        if let Some(from) = self.selected {
            // The second tap. A legal target plays; anything else picks up
            // again or puts down.
            let moves: Vec<Move> =
                position.legal_moves_from(from).into_iter().filter(|m| m.to == sq).collect();
            if !moves.is_empty() {
                // FOUR MOVES ON ONE SQUARE IS A PROMOTION, and it is the one
                // place this app asks a question rather than acting.
                if moves.len() > 1 && moves.iter().all(|m| m.promotion.is_some()) {
                    self.phase = Phase::Promoting { from, to: sq };
                    self.selected = None;
                    return Ask::Nothing;
                }
                self.selected = None;
                return self.play(moves[0]);
            }
        }

        // The first tap, or a second that landed somewhere else. A piece of
        // the reader's own is picked up; anything else puts down whatever was
        // held.
        match position.at(sq) {
            Some(p) if p.colour == position.turn && position.turn == PLAYER => {
                self.selected = Some(sq);
            }
            _ => self.selected = None,
        }
        Ask::Nothing
    }

    /// Play a move on this board, whoever made it.
    fn play(&mut self, m: Move) -> Ask {
        let position = self.position().clone();
        if !position.is_legal(m) {
            return Ask::Nothing;
        }
        self.notation.push(position.describe(m));
        self.positions.push(position.make(m));
        self.moves.push(m);
        self.selected = None;
        self.phase = if self.is_over() { Phase::Yours } else { Phase::Waiting };
        if self.is_over() {
            Ask::Nothing
        } else {
            Ask::Play(m)
        }
    }

    /// The engine answered.
    ///
    /// `false` for a move that is not legal here, which is the one thing a
    /// program on the other end of a pipe can send that this app must not act
    /// on: two boards that have parted company are a game nobody can finish,
    /// and the honest answer is to say so in the log and leave the board where
    /// it was.
    pub fn engine_played(&mut self, m: Move) -> bool {
        let position = self.position().clone();
        if position.turn == PLAYER || !position.is_legal(m) {
            return false;
        }
        self.notation.push(position.describe(m));
        self.positions.push(position.make(m));
        self.moves.push(m);
        self.phase = Phase::Yours;
        self.selected = None;
        true
    }

    /// Take back a move each.
    ///
    /// TWO PLIES, because a reader's undo takes back what they did and what
    /// was done to them. One ply would hand back a board where it is the
    /// engine's move and nothing to do but wait for the same move again.
    ///
    /// A board with one ply on it takes that one back, because the reader has
    /// moved and the engine has not answered yet. A board with none does
    /// nothing at all, and the control is not greyed for it: nothing on this
    /// device is greyed, and a control that does nothing on an empty board is
    /// a control a reader presses once and never wonders about again.
    fn undo(&mut self) -> Ask {
        if self.phase == Phase::Waiting {
            // An undo while the engine is thinking would be an undo racing a
            // move. The reader is told the engine is thinking.
            return Ask::Nothing;
        }
        let plies = self.moves.len().min(2) as u32;
        if plies == 0 {
            return Ask::Nothing;
        }
        for _ in 0..plies {
            self.positions.pop();
            self.moves.pop();
            self.notation.pop();
        }
        self.selected = None;
        self.phase = Phase::Yours;
        Ask::TakeBack(plies)
    }

    // --- the card ------------------------------------------------------------

    /// The saved game, as it goes on the card.
    ///
    /// A flat `KEY=value` file, which is the shape every other file this
    /// system writes has: `home.conf`, `app.conf`, the release manifest. A
    /// reader who opens it in a text editor sees a chess game.
    pub fn to_save(&self) -> String {
        let mut s = String::with_capacity(64 + self.moves.len() * 6);
        s.push_str("# The Chess app's saved game (round 41b). One game, kept on the card.\n");
        s.push_str("# moves= is the whole of it: the board is replayed from them, and so is\n");
        s.push_str("# the engine, because moves are the only thing an xboard engine takes.\n");
        s.push_str("version=1\n");
        s.push_str(&format!("strength={}\n", self.strength.as_str()));
        s.push_str(&format!("moves={}\n", self.coordinates().join(" ")));
        s
    }

    /// And back again.
    ///
    /// `Err` is one sentence naming what was wrong, because a saved game that
    /// will not load must say so in the log rather than starting a new game
    /// silently over the top of somebody's position.
    ///
    /// A STRENGTH THAT IS NOT ONE OF THE THREE IS NOT AN ERROR: it falls back
    /// to the middle. A game is worth more than a setting, and a file written
    /// by a later version of this app that offered four strengths must still
    /// give a reader their board back.
    pub fn from_save(text: &str) -> Result<Game, String> {
        let value = |key: &str| -> Option<String> {
            text.lines().map(str::trim).find_map(|l| {
                l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().to_string())
            })
        };
        let version = value("version").unwrap_or_default();
        if version != "1" {
            return Err(format!(
                "the saved game says version={version:?} and this app writes version=1"
            ));
        }
        let strength = value("strength")
            .and_then(|s| Strength::from_str(&s))
            .unwrap_or(Strength::Steady);
        let mut game = Game::new(strength);
        let moves = value("moves").unwrap_or_default();
        for (i, word) in moves.split_whitespace().enumerate() {
            let m = Move::from_coordinates(word)
                .ok_or_else(|| format!("move {} of the saved game is {word:?}", i + 1))?;
            let position = game.position().clone();
            if !position.is_legal(m) {
                return Err(format!(
                    "move {} of the saved game is {word:?}, which is not legal in {}",
                    i + 1,
                    position.to_fen()
                ));
            }
            game.notation.push(position.describe(m));
            game.positions.push(position.make(m));
            game.moves.push(m);
        }
        // A game is resumed with the reader to move, whatever it was doing
        // when the app closed: the engine's process went with the app, and the
        // move it was thinking about was never played.
        game.phase = Phase::Yours;
        game.selected = None;
        Ok(game)
    }
}

/// The file the saved game lives in, under the app's own directory on the
/// card. One name, said here, so the wrapper and the binary cannot disagree.
pub const SAVE_FILE: &str = "game.save";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chessboard::square_from_name as sq;
    use crate::chessboard::Kind;

    fn at(name: &str) -> u8 {
        sq(name).expect(name)
    }

    #[test]
    fn a_new_game_is_the_board_a_game_starts_on_with_the_reader_to_move() {
        let g = Game::new(Strength::Steady);
        assert_eq!(g.position().to_fen(), Position::start().to_fen());
        assert_eq!(g.phase, Phase::Yours);
        assert_eq!(g.plies(), 0);
        assert_eq!(g.message(), "Your move.");
        assert!(!g.is_over());
        assert_eq!(g.controls(), &PLAYING);
    }

    #[test]
    fn two_taps_make_a_move_and_the_first_one_shows_where_it_can_go() {
        let mut g = Game::new(Strength::Steady);
        assert_eq!(g.tap(Tap::Square(at("e2"))), Ask::Nothing);
        assert_eq!(g.selected, Some(at("e2")));
        assert_eq!(g.targets(), vec![at("e3"), at("e4")]);

        let asked = g.tap(Tap::Square(at("e4")));
        assert_eq!(asked, Ask::Play(Move::plain(at("e2"), at("e4"))));
        assert_eq!(g.selected, None);
        assert_eq!(g.plies(), 1);
        assert_eq!(g.notation(), &["e4".to_string()]);
        assert_eq!(g.phase, Phase::Waiting);
        assert_eq!(g.message(), "Thinking.");
    }

    #[test]
    fn a_tap_on_nothing_puts_the_piece_back_down() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        assert_eq!(g.tap(Tap::Square(at("d5"))), Ask::Nothing);
        assert_eq!(g.selected, None);
        assert!(g.targets().is_empty());
        assert_eq!(g.plies(), 0);
    }

    #[test]
    fn a_tap_on_another_of_your_own_pieces_picks_that_one_up_instead() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("d2")));
        assert_eq!(g.selected, Some(at("d2")));
        assert_eq!(g.targets(), vec![at("d3"), at("d4")]);
    }

    #[test]
    fn a_piece_that_is_not_yours_cannot_be_picked_up() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e7")));
        assert_eq!(g.selected, None);
        // And a piece with nowhere to go is picked up and offers nothing,
        // which is honest: the reader can see for themselves.
        g.tap(Tap::Square(at("c1")));
        assert_eq!(g.selected, Some(at("c1")));
        assert!(g.targets().is_empty());
    }

    #[test]
    fn nothing_a_tap_can_do_while_the_engine_is_thinking() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        assert_eq!(g.phase, Phase::Waiting);
        assert_eq!(g.tap(Tap::Square(at("d2"))), Ask::Nothing);
        assert_eq!(g.selected, None, "no piece is picked up while the engine thinks");
        assert_eq!(g.plies(), 1);
        assert_eq!(g.tap(Tap::Control(Control::Undo)), Ask::Nothing);
    }

    #[test]
    fn the_engine_answers_and_the_board_comes_back_to_the_reader() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        assert!(g.engine_played(Move::plain(at("e7"), at("e5"))));
        assert_eq!(g.phase, Phase::Yours);
        assert_eq!(g.plies(), 2);
        assert_eq!(g.notation(), &["e4".to_string(), "e5".to_string()]);
        assert_eq!(g.message(), "Your move.");
    }

    #[test]
    fn a_move_the_engine_cannot_have_made_is_refused_and_the_board_stands() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        let before = g.position().to_fen();
        assert!(!g.engine_played(Move::plain(at("e7"), at("e4"))), "that is not a legal move");
        assert_eq!(g.position().to_fen(), before);
        assert_eq!(g.phase, Phase::Waiting, "the board is still waiting for a real one");
        // And a move while it is the reader's turn is refused too.
        let mut g = Game::new(Strength::Steady);
        assert!(!g.engine_played(Move::plain(at("e7"), at("e5"))));
    }

    #[test]
    fn undo_takes_back_a_move_each_and_asks_the_engine_for_the_same() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        g.engine_played(Move::plain(at("e7"), at("e5")));
        assert_eq!(g.tap(Tap::Control(Control::Undo)), Ask::TakeBack(2));
        assert_eq!(g.plies(), 0);
        assert_eq!(g.position().to_fen(), Position::start().to_fen());
        assert!(g.notation().is_empty());
    }

    #[test]
    fn undo_before_the_engine_has_answered_takes_back_the_one_ply() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        // The app is Waiting, so the loop has to hear the refusal first.
        g.phase = Phase::Yours;
        assert_eq!(g.tap(Tap::Control(Control::Undo)), Ask::TakeBack(1));
        assert_eq!(g.plies(), 0);
    }

    #[test]
    fn undo_on_an_empty_board_does_nothing_and_is_not_greyed_for_it() {
        let mut g = Game::new(Strength::Steady);
        assert_eq!(g.tap(Tap::Control(Control::Undo)), Ask::Nothing);
        assert_eq!(g.plies(), 0);
        // The control is still on the row, because nothing on this device is
        // greyed.
        assert!(g.controls().contains(&Control::Undo));
    }

    #[test]
    fn the_strength_control_cycles_and_says_so_to_the_engine() {
        let mut g = Game::new(Strength::Gentle);
        assert_eq!(g.tap(Tap::Control(Control::Strength)), Ask::SetStrength(Strength::Steady));
        assert_eq!(g.strength, Strength::Steady);
        assert_eq!(g.tap(Tap::Control(Control::Strength)), Ask::SetStrength(Strength::Hard));
        assert_eq!(g.tap(Tap::Control(Control::Strength)), Ask::SetStrength(Strength::Gentle));
    }

    #[test]
    fn a_new_game_keeps_the_strength_and_throws_the_board_away() {
        let mut g = Game::new(Strength::Hard);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        assert_eq!(g.tap(Tap::Control(Control::NewGame)), Ask::Restart);
        assert_eq!(g.plies(), 0);
        assert_eq!(g.strength, Strength::Hard, "the strength is a setting and not a position");
    }

    #[test]
    fn a_promoting_pawn_asks_a_question_and_the_controls_are_the_answer() {
        // A white pawn on b7, a black rook on a8 to take, and the eighth rank
        // otherwise clear.
        let mut g = Game::new(Strength::Steady);
        g.positions = vec![Position::from_fen("r3k3/1P6/8/8/8/8/8/4K3 w - - 0 1").unwrap()];

        g.tap(Tap::Square(at("b7")));
        assert!(g.targets().contains(&at("b8")));
        let asked = g.tap(Tap::Square(at("b8")));
        assert_eq!(asked, Ask::Nothing, "a promotion asks before it plays");
        assert_eq!(g.phase, Phase::Promoting { from: at("b7"), to: at("b8") });
        assert_eq!(g.controls(), &PROMOTING);
        assert_eq!(g.message(), "The pawn is through. What does it become?");
        // Nothing on the board answers the question.
        assert_eq!(g.tap(Tap::Square(at("e1"))), Ask::Nothing);
        assert_eq!(g.controls(), &PROMOTING);

        let asked = g.tap(Tap::Control(Control::Promote(Kind::Knight)));
        assert_eq!(
            asked,
            Ask::Play(Move { from: at("b7"), to: at("b8"), promotion: Some(Kind::Knight) })
        );
        assert_eq!(g.notation(), &["b8=N".to_string()]);
        assert_eq!(g.controls(), &PLAYING);
    }

    #[test]
    fn every_one_of_the_four_promotions_can_actually_be_chosen() {
        for (kind, written) in [
            (Kind::Queen, "b8=Q"),
            (Kind::Rook, "b8=R"),
            (Kind::Bishop, "b8=B"),
            (Kind::Knight, "b8=N"),
        ] {
            let mut g = Game::new(Strength::Steady);
            // The black king is on h1 and not on e8, so a queen or a rook
            // arriving on b8 gives no check and the four written moves differ
            // only in the piece the pawn became.
            g.positions = vec![Position::from_fen("8/1P6/8/8/8/8/8/K6k w - - 0 1").unwrap()];
            g.tap(Tap::Square(at("b7")));
            g.tap(Tap::Square(at("b8")));
            g.tap(Tap::Control(Control::Promote(kind)));
            assert_eq!(g.notation(), &[written.to_string()], "{kind:?}");
        }
    }

    #[test]
    fn check_and_mate_are_said_in_words() {
        // Scholar's mate, played out through the app's own taps and the
        // engine's own answers, so the sentence is the one a reader sees.
        let mut g = Game::new(Strength::Steady);
        let script: [(&str, &str); 3] =
            [("e2", "e4"), ("f1", "c4"), ("d1", "h5")];
        let replies = ["e7e5", "b8c6", "g8f6"];
        for (i, (from, to)) in script.iter().enumerate() {
            g.tap(Tap::Square(at(from)));
            g.tap(Tap::Square(at(to)));
            let reply = Move::from_coordinates(replies[i]).unwrap();
            assert!(g.engine_played(reply), "{}", replies[i]);
        }
        g.tap(Tap::Square(at("h5")));
        g.tap(Tap::Square(at("f7")));
        assert_eq!(g.outcome(), Outcome::Checkmate);
        assert_eq!(g.message(), "Checkmate. White wins.");
        assert!(g.is_over());
        assert_eq!(g.notation().last().map(String::as_str), Some("Qxf7#"));
        // And the board takes no more taps.
        assert_eq!(g.tap(Tap::Square(at("e1"))), Ask::Nothing);
        assert_eq!(g.selected, None);
    }

    #[test]
    fn a_check_that_is_not_mate_says_so_and_the_game_goes_on() {
        let mut g = Game::new(Strength::Steady);
        g.positions = vec![Position::from_fen("4k3/8/8/8/8/8/8/R3K3 w - - 0 1").unwrap()];
        g.tap(Tap::Square(at("a1")));
        g.tap(Tap::Square(at("a8")));
        assert_eq!(g.outcome(), Outcome::Check);
        assert!(!g.is_over());
        assert_eq!(g.message(), "Check. Thinking.");
    }

    #[test]
    fn the_drawn_endings_each_get_their_own_sentence() {
        let mut g = Game::new(Strength::Steady);
        g.positions = vec![Position::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap()];
        assert_eq!(g.message(), "Stalemate. The game is drawn.");

        g.positions = vec![Position::from_fen("4k3/8/8/8/8/8/8/4KB2 w - - 0 1").unwrap()];
        assert_eq!(g.message(), "Neither side can mate. A draw.");

        g.positions = vec![Position::from_fen("4k3/8/8/8/8/8/R7/4K3 w - - 100 60").unwrap()];
        assert_eq!(g.message(), "Fifty moves with nothing taken. A draw.");

        // AND EVERY ONE OF THEM FITS THE BOX IT IS DRAWN IN. The landscape's
        // message box is the width of the board, 904 px, and the body serif at
        // 40 px runs about 45 characters into that.
        for fen in [
            "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
            "4k3/8/8/8/8/8/8/4KB2 w - - 0 1",
            "4k3/8/8/8/8/8/R7/4K3 w - - 100 60",
            "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
        ] {
            let mut g = Game::new(Strength::Steady);
            g.positions = vec![Position::from_fen(fen).unwrap()];
            assert!(g.message().len() <= 45, "{fen}: {:?}", g.message());
        }
        let mut g = Game::new(Strength::Steady);
        g.phase = Phase::Promoting { from: 0, to: 8 };
        assert!(g.message().len() <= 45, "{:?}", g.message());
    }

    #[test]
    fn a_game_written_to_the_card_comes_back_exactly_as_it_was() {
        let mut g = Game::new(Strength::Hard);
        for (from, to, reply) in
            [("e2", "e4", "e7e5"), ("g1", "f3", "b8c6"), ("f1", "b5", "a7a6")]
        {
            g.tap(Tap::Square(at(from)));
            g.tap(Tap::Square(at(to)));
            g.engine_played(Move::from_coordinates(reply).unwrap());
        }
        let saved = g.to_save();
        let back = Game::from_save(&saved).expect("a game this app wrote");
        assert_eq!(back.position().to_fen(), g.position().to_fen());
        assert_eq!(back.notation(), g.notation());
        assert_eq!(back.coordinates(), g.coordinates());
        assert_eq!(back.strength, Strength::Hard);
        assert_eq!(back.phase, Phase::Yours);
        // And the moves are what goes down the pipe to bring the engine back
        // to the same board.
        assert_eq!(
            back.coordinates(),
            vec!["e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6"]
        );
    }

    #[test]
    fn an_empty_game_saves_and_loads_and_is_still_an_empty_game() {
        let g = Game::new(Strength::Gentle);
        let back = Game::from_save(&g.to_save()).expect("a game with no moves in it");
        assert_eq!(back.plies(), 0);
        assert_eq!(back.strength, Strength::Gentle);
    }

    #[test]
    fn a_saved_game_that_has_been_damaged_says_what_is_wrong_with_it() {
        let e = Game::from_save("").expect_err("nothing is not a saved game");
        assert!(e.contains("version"), "{e}");
        let e = Game::from_save("version=2\nmoves=\n").expect_err("a version we do not write");
        assert!(e.contains("version=1"), "{e}");
        let e = Game::from_save("version=1\nmoves=e2e4 zzzz\n").expect_err("not a move");
        assert!(e.contains("move 2"), "{e}");
        let e = Game::from_save("version=1\nmoves=e2e4 e2e4\n").expect_err("not legal there");
        assert!(e.contains("not legal"), "{e}");
    }

    #[test]
    fn a_strength_the_file_does_not_know_falls_back_rather_than_losing_the_game() {
        let g = Game::from_save("version=1\nstrength=Ferocious\nmoves=e2e4\n")
            .expect("a game is worth more than a setting");
        assert_eq!(g.strength, Strength::Steady);
        assert_eq!(g.plies(), 1);
    }

    #[test]
    fn the_last_move_is_known_so_the_board_can_mark_what_moved() {
        let mut g = Game::new(Strength::Steady);
        assert_eq!(g.last_move(), None);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        assert_eq!(g.last_move(), Some(Move::plain(at("e2"), at("e4"))));
    }

    #[test]
    fn castling_and_en_passant_are_reachable_by_two_taps_like_any_other_move() {
        // Castling: tap the king, tap two squares along.
        let mut g = Game::new(Strength::Steady);
        g.positions = vec![Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap()];
        g.tap(Tap::Square(at("e1")));
        assert!(g.targets().contains(&at("g1")), "{:?}", g.targets());
        assert_eq!(g.tap(Tap::Square(at("g1"))), Ask::Play(Move::plain(at("e1"), at("g1"))));
        assert_eq!(g.notation(), &["O-O".to_string()]);

        // En passant: tap the pawn, tap the empty square behind theirs.
        let mut g = Game::new(Strength::Steady);
        g.positions = vec![Position::from_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap()];
        g.tap(Tap::Square(at("e5")));
        assert!(g.targets().contains(&at("d6")));
        g.tap(Tap::Square(at("d6")));
        assert_eq!(g.notation(), &["exd6".to_string()]);
        assert_eq!(g.position().at(at("d5")), None, "the pawn taken is not on d6");
    }

    #[test]
    fn a_whole_game_of_taps_never_leaves_the_board_and_the_move_list_out_of_step() {
        // The property under the module: however the reader taps, the number
        // of positions is always one more than the number of moves and one
        // more than the number of written moves.
        let mut g = Game::new(Strength::Steady);
        let taps = [
            "e2", "e4", "e4", "d2", "d4", "a1", "b1", "c3", "e1", "g1", "f3",
        ];
        for t in taps {
            g.phase = Phase::Yours;
            g.tap(Tap::Square(at(t)));
            assert_eq!(g.positions.len(), g.moves.len() + 1);
            assert_eq!(g.notation.len(), g.moves.len());
        }
    }
}
