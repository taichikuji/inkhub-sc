//! The game as the reader plays it, and how it is kept (round 41d).
//!
//! # What is here that is not in `board.rs`
//!
//! `board.rs` is the field, the seven shapes and the collision test. This is
//! everything around them: which piece comes next, the one that can be held
//! back, the score, the lines, the level, the PACE the level sets, the pause,
//! the high score that outlives the game it was set in, and a game on the card
//! that is there when the app is opened again.
//!
//! # The bag, and why it is a bag rather than a die
//!
//! Seven pieces are shuffled and dealt, then seven more. It is the standard
//! randomiser and the reason for it is the same one every falling-blocks game
//! gives: a fair die deals a run of five S pieces often enough to be the thing
//! that ends a game, and a run like that is not difficulty, it is the game
//! taking the round off the reader. A bag bounds the wait for any piece at
//! twelve.
//!
//! The shuffle is `libra2-ui/src/sudokugen.rs`'s xorshift, which this app takes
//! rather than writing a second one, and the generator's STATE goes on the
//! card with the field: a game resumed off the card carries on with the pieces
//! it was going to get rather than starting its luck again.
//!
//! # The pace is a table and the table is the brief's own
//!
//! 800 ms a row at level 1, quickening to 200 ms by level 10. Nine equal steps
//! of 66 and two thirds of a millisecond, rounded to the nearest millisecond,
//! which is [`LEVEL_MS`] written out so that a test can read every entry
//! rather than re-derive them. Above level 10 the pace STAYS at 200 ms: the
//! schedule the brief named ends there, and a game that kept accelerating past
//! the end of its own schedule would be inventing numbers nobody chose.
//!
//! # A pause is a state of the game and not a state of the app
//!
//! It is here, in the saved game, rather than in `libra2-blocks/src/lib.rs`, because
//! it survives being closed: a reader who is interrupted mid-game and comes
//! back to the app tomorrow gets the board they left, paused, and not a piece
//! two rows further down than they remember.

use crate::blocksboard::{Falling, Field, Locked, Piece};
use crate::sudokugen::Rng;

/// How long a row takes at levels 1 to 10, in milliseconds.
///
/// 800 down to 200 in nine equal steps, each 66 and two thirds of a
/// millisecond, rounded to the nearest millisecond. Written out rather than
/// computed so the table a reader plays against is the table a test reads.
pub const LEVEL_MS: [u32; 10] = [800, 733, 667, 600, 533, 467, 400, 333, 267, 200];

/// How many lines take the level up by one.
pub const LINES_PER_LEVEL: u32 = 10;

/// What one, two, three and four rows at once are worth, before the level
/// multiplies them.
///
/// The original arcade table, which is the one every player of this game has
/// in their fingers: four rows at once is worth four times what four rows one
/// at a time are, and that is the whole of the game's strategy.
pub const LINE_SCORE: [u32; 5] = [0, 40, 100, 300, 1200];

/// The pace at a level, in milliseconds a row.
pub fn pace_ms(level: u32) -> u32 {
    let at = level.max(1).min(LEVEL_MS.len() as u32) as usize - 1;
    LEVEL_MS[at]
}

/// The level a number of lines has reached. Level 1 is where a game starts.
pub fn level_for(lines: u32) -> u32 {
    1 + lines / LINES_PER_LEVEL
}

/// A game, in progress.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub field: Field,
    /// The piece on its way down. There is always one until the game is over.
    pub falling: Falling,
    /// The piece after it.
    pub next: Piece,
    /// The piece held back, if the reader has held one.
    pub hold: Option<Piece>,
    /// Whether the hold has already been used for THIS piece, which is the one
    /// rule that stops hold being an infinite undo.
    pub held: bool,
    pub score: u32,
    pub lines: u32,
    /// The best score this device has seen. It outlives a game, which is the
    /// whole of what "best" means.
    pub best: u32,
    pub paused: bool,
    pub over: bool,
    /// How many pieces have been locked. In here because a piece that fell and
    /// locked with nothing else changing still changed the field, and because
    /// it is what the sentence under the field counts.
    pub locks: u32,
    /// How many games this file has held. `libra2-blocks/src/blockspaint.rs` reads it to
    /// tell a new game from a move, which is the one thing on this screen that
    /// replaces the whole field at once.
    pub games: u32,
    rng: Rng,
    bag: Vec<Piece>,
}

impl Game {
    /// A new game: an empty field, a piece coming down and a piece behind it.
    pub fn new(seed: u64, best: u32) -> Game {
        let mut rng = Rng::new(seed);
        let mut bag = Vec::new();
        let first = draw(&mut rng, &mut bag);
        let next = draw(&mut rng, &mut bag);
        Game {
            field: Field::empty(),
            falling: first.spawn_at(),
            next,
            hold: None,
            held: false,
            score: 0,
            lines: 0,
            best,
            paused: false,
            over: false,
            locks: 0,
            games: 1,
            rng,
            bag,
        }
    }

    /// The level this game has reached.
    pub fn level(&self) -> u32 {
        level_for(self.lines)
    }

    /// How long the next row takes, in milliseconds.
    pub fn pace_ms(&self) -> u32 {
        pace_ms(self.level())
    }

    /// Is this game taking input at all?
    fn live(&self) -> bool {
        !self.over && !self.paused
    }

    /// One row of gravity.
    ///
    /// `false` is a step that changed nothing, which is a paused game and a
    /// game that is over. Everything else moves the piece down or locks it,
    /// and both of those are a change.
    pub fn step(&mut self) -> bool {
        if !self.live() {
            return false;
        }
        match self.field.dropped(&self.falling) {
            Some(down) => {
                self.falling = down;
                true
            }
            None => {
                self.settle();
                true
            }
        }
    }

    /// Across one column.
    pub fn shift(&mut self, dcol: i32) -> bool {
        if !self.live() {
            return false;
        }
        match self.field.moved(&self.falling, dcol) {
            Some(across) => {
                self.falling = across;
                true
            }
            None => false,
        }
    }

    /// A quarter turn clockwise, kicked off a wall if it has to be.
    pub fn rotate(&mut self) -> bool {
        self.rotate_direction(true)
    }

    pub fn rotate_direction(&mut self, clockwise: bool) -> bool {
        if !self.live() {
            return false;
        }
        match self.field.rotated_direction(&self.falling, clockwise) {
            Some(turned) => {
                self.falling = turned;
                true
            }
            None => false,
        }
    }

    /// One row down, asked for rather than owed.
    ///
    /// A SOFT DROP DOES NOT LOCK. A finger on the down control while a piece is
    /// already resting would otherwise lock it the instant it was touched, and
    /// the reader would lose the shuffle along the floor that is half of how
    /// this game is played. Gravity locks; the reader's own down does not.
    pub fn soft_drop(&mut self) -> bool {
        if !self.live() {
            return false;
        }
        match self.field.dropped(&self.falling) {
            Some(down) => {
                self.falling = down;
                true
            }
            None => false,
        }
    }

    /// All the way down, and locked.
    pub fn hard_drop(&mut self) -> bool {
        if !self.live() {
            return false;
        }
        self.falling = self.field.landing(&self.falling);
        self.settle();
        true
    }

    /// Put this piece aside and take the one that was already there.
    ///
    /// Once per piece, which is the rule everywhere this feature exists: a
    /// hold that could be used twice would be a way to shuffle the whole queue
    /// without ever placing anything.
    pub fn hold_piece(&mut self) -> bool {
        if !self.live() || self.held {
            return false;
        }
        let put_aside = self.falling.piece;
        let coming = match self.hold {
            Some(p) => p,
            None => self.take_next(),
        };
        self.hold = Some(put_aside);
        self.held = true;
        self.falling = coming.spawn_at();
        if !self.field.fits(&self.falling) {
            self.over = true;
        }
        true
    }

    /// Stop, or start again. `false` is an ask that changed nothing.
    pub fn set_paused(&mut self, paused: bool) -> bool {
        if self.over || self.paused == paused {
            return false;
        }
        self.paused = paused;
        true
    }

    /// Start again, keeping the best score, because the best score is the
    /// device's and not the game's.
    pub fn restart(&mut self, seed: u64) {
        let games = self.games;
        *self = Game::new(seed, self.best);
        self.games = games + 1;
    }

    /// Lock the piece where it stands and bring the next one in.
    fn settle(&mut self) {
        let Locked { lines, topped_out } = self.field.lock(&self.falling);
        self.locks += 1;
        if lines > 0 {
            // The level at the moment of the clear, which is the one every
            // arcade table means: the rows are worth what the game was worth
            // when they came out, not what it is worth afterwards.
            self.score += LINE_SCORE[lines.min(4)] * self.level();
            self.lines += lines as u32;
        }
        self.best = self.best.max(self.score);
        if topped_out {
            self.over = true;
            return;
        }
        let coming = self.take_next();
        self.falling = coming.spawn_at();
        self.held = false;
        if !self.field.fits(&self.falling) {
            self.over = true;
        }
    }

    /// The next piece, and the one after it drawn from the bag.
    fn take_next(&mut self) -> Piece {
        let coming = self.next;
        self.next = draw(&mut self.rng, &mut self.bag);
        coming
    }

    /// The one sentence under the field.
    pub fn message(&self) -> String {
        if self.over {
            return format!("No room left. {} in {} pieces.", self.score, self.locks);
        }
        if self.paused {
            return "Paused. Tap Resume.".to_string();
        }
        if self.locks == 0 {
            return "Turn with the bottom buttons.".to_string();
        }
        format!("{} pieces, {} ms a row.", self.locks, self.pace_ms())
    }

    // --- the card ------------------------------------------------------------

    /// The saved game, as it goes on the card.
    pub fn to_save(&self) -> String {
        let mut s = String::with_capacity(600);
        s.push_str("# The Blocks app's saved game (round 41d). One game, kept on the card.\n");
        s.push_str("# best= outlives the game it was set in, which is what a best score is.\n");
        s.push_str("# luck= is the bag's own generator state, so a resumed game carries on\n");
        s.push_str("# with the pieces it was going to get rather than starting its luck again,\n");
        s.push_str("# and bag= is what is left of the bag it was dealing from.\n");
        s.push_str("version=1\n");
        s.push_str(&format!("score={}\n", self.score));
        s.push_str(&format!("best={}\n", self.best));
        s.push_str(&format!("lines={}\n", self.lines));
        s.push_str(&format!("locks={}\n", self.locks));
        s.push_str(&format!("games={}\n", self.games));
        s.push_str(&format!("over={}\n", yesno(self.over)));
        // A GAME COMES BACK PAUSED WHATEVER IT WAS. See `from_save`.
        s.push_str(&format!("paused={}\n", yesno(self.paused)));
        s.push_str(&format!("held={}\n", yesno(self.held)));
        s.push_str(&format!("piece={}\n", self.falling.piece.as_char()));
        s.push_str(&format!("turn={}\n", self.falling.turn));
        s.push_str(&format!("row={}\n", self.falling.row));
        s.push_str(&format!("col={}\n", self.falling.col));
        s.push_str(&format!("next={}\n", self.next.as_char()));
        s.push_str(&format!(
            "hold={}\n",
            self.hold.map(|p| p.as_char().to_string()).unwrap_or_default()
        ));
        s.push_str(&format!(
            "bag={}\n",
            self.bag.iter().map(|p| p.as_char()).collect::<String>()
        ));
        s.push_str(&format!("luck={}\n", self.rng.state()));
        s.push_str(&format!("field={}\n", self.field.to_line()));
        s
    }

    /// And back again. `Err` is one sentence.
    ///
    /// A GAME COMES BACK PAUSED, always, and it is the one thing this does not
    /// take from the file. A reader who opens the app is looking at a screen
    /// they have not seen for a day; a piece that started falling the moment
    /// the field appeared would land somewhere nobody chose. So the file
    /// carries the pause for the record and this sets it, which is the same
    /// answer `libra2-blocks/src/lib.rs` gives when the device wakes under it.
    ///
    /// A BEST SCORE SURVIVES A FIELD THAT WILL NOT LOAD, which is why the
    /// caller is handed the error rather than this deciding: `libra2-blocks/src/lib.rs`
    /// reads `best=` out of the same file on its own and starts a new game with
    /// it, so a damaged field costs a game and never a record.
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
        let number = |key: &str| -> Result<i64, String> {
            value(key)
                .ok_or_else(|| format!("the saved game names no {key}"))?
                .parse()
                .map_err(|_| format!("the saved game's {key} is not a number"))
        };
        // The generator's state is a WHOLE u64 and half of them do not fit an
        // i64, so it is read as what it is rather than through `number`. A
        // saved game whose luck came back as a parse failure would be a game
        // that lost its board for a number nobody looks at.
        let luck = |key: &str| -> Result<u64, String> {
            value(key)
                .ok_or_else(|| format!("the saved game names no {key}"))?
                .parse()
                .map_err(|_| format!("the saved game's {key} is not a number"))
        };
        let piece_of = |key: &str| -> Result<Piece, String> {
            let text = value(key).ok_or_else(|| format!("the saved game names no {key}"))?;
            let c = text.chars().next().unwrap_or(' ');
            Piece::from_char(c)
                .ok_or_else(|| format!("the saved game's {key} is {text:?}, which is no piece"))
        };
        let field = Field::from_line(
            &value("field").ok_or_else(|| "the saved game names no field".to_string())?,
        )?;
        let turn = number("turn")?;
        if !(0..4).contains(&turn) {
            return Err(format!("the saved game's turn is {turn}, and there are four"));
        }
        let falling = Falling {
            piece: piece_of("piece")?,
            turn: turn as u8,
            row: number("row")? as i32,
            col: number("col")? as i32,
        };
        let hold = match value("hold").unwrap_or_default().chars().next() {
            None => None,
            Some(c) => Some(
                Piece::from_char(c)
                    .ok_or_else(|| format!("the saved game's hold is {c:?}, which is no piece"))?,
            ),
        };
        let mut bag = Vec::new();
        for c in value("bag").unwrap_or_default().chars() {
            bag.push(
                Piece::from_char(c)
                    .ok_or_else(|| format!("the saved game's bag holds {c:?}, which is no piece"))?,
            );
        }
        let score = number("score")? as u32;
        let best = number("best")? as u32;
        Ok(Game {
            field,
            falling,
            next: piece_of("next")?,
            hold,
            held: value("held").as_deref() == Some("yes"),
            score,
            lines: number("lines")? as u32,
            // The best is at least the score, whatever the file said: a file
            // edited into a game worth more than its own record is a file whose
            // record is simply out of date.
            best: best.max(score),
            paused: true,
            over: value("over").as_deref() == Some("yes"),
            locks: number("locks")? as u32,
            games: number("games")? as u32,
            rng: Rng::from_state(luck("luck")?),
            bag,
        })
    }

    /// The best score alone, out of a file whose field may not load.
    pub fn best_of(text: &str) -> Option<u32> {
        text.lines().map(str::trim).find_map(|l| {
            l.strip_prefix("best")?.strip_prefix('=')?.trim().parse::<u32>().ok()
        })
    }
}

fn yesno(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

/// One piece out of the bag, refilling and reshuffling it when it is empty.
fn draw(rng: &mut Rng, bag: &mut Vec<Piece>) -> Piece {
    if bag.is_empty() {
        let mut fresh = Piece::ALL;
        rng.shuffle(&mut fresh);
        bag.extend_from_slice(&fresh);
    }
    bag.pop().expect("a bag that was just refilled has seven pieces in it")
}

/// How much longer the wall clock may run than the monotonic clock before the
/// difference is a sleep rather than a scheduler.
///
/// FIVE SECONDS. Monotonic time does not run while this device is suspended
/// and wall time does, so the two only come apart for a suspend or for the
/// clock being set; five seconds is far longer than any pass of this loop and
/// far shorter than any sleep a reader would take.
pub const SLEEP_GAP_MS: u128 = 5_000;

/// Did the device sleep between two passes?
///
/// Both arguments are how much each clock advanced since the last pass. It is
/// a function rather than two lines in the loop so that the decision this app
/// pauses a game on is one `cargo test` can walk.
pub fn device_slept(wall_ms: u128, monotonic_ms: u128) -> bool {
    wall_ms > monotonic_ms.saturating_add(SLEEP_GAP_MS)
}

/// The file the saved game lives in, under the app's own directory on the card.
pub const SAVE_FILE: &str = "game.save";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocksboard::{COLS, ROWS};

    #[test]
    fn the_pace_is_the_brief_s_own_schedule_and_it_stops_where_the_schedule_stops() {
        assert_eq!(pace_ms(1), 800, "800 ms a row at level 1");
        assert_eq!(pace_ms(10), 200, "and 200 ms by level 10");
        assert_eq!(LEVEL_MS.len(), 10);
        // Nine equal steps: every gap is 66 or 67 ms, which is 600 over 9
        // rounded, and the table never goes back up.
        for pair in LEVEL_MS.windows(2) {
            let step = pair[0] - pair[1];
            assert!(step == 66 || step == 67, "a step of {step} ms is not one ninth of 600");
        }
        // ABOVE THE SCHEDULE IT HOLDS. A game that kept accelerating past the
        // end of its own table would be inventing numbers nobody chose.
        for level in [11, 20, 100, 10_000] {
            assert_eq!(pace_ms(level), 200, "level {level}");
        }
        // And a level of zero cannot be asked for, but is answered anyway.
        assert_eq!(pace_ms(0), 800);
    }

    #[test]
    fn a_wall_clock_that_ran_on_while_the_monotonic_one_did_not_is_a_sleep() {
        // An ordinary pass: both clocks moved by about the same amount.
        assert!(!device_slept(210, 200));
        assert!(!device_slept(0, 0));
        // The scheduler taking four seconds off us is not a sleep.
        assert!(!device_slept(4_000, 0));
        // Half an hour on the wall and nothing on the monotonic clock is.
        assert!(device_slept(1_800_000, 20));
        assert_eq!(SLEEP_GAP_MS, 5_000);
    }

    #[test]
    fn the_level_goes_up_every_ten_lines() {
        assert_eq!(level_for(0), 1);
        assert_eq!(level_for(9), 1);
        assert_eq!(level_for(10), 2);
        assert_eq!(level_for(89), 9);
        assert_eq!(level_for(90), 10);
        // NOTHING CAPS THE LEVEL, only the pace: a reader who clears nine
        // hundred rows is on level 91 and the field says so.
        assert_eq!(level_for(900), 91);
        assert_eq!(pace_ms(level_for(900)), 200);
    }

    #[test]
    fn a_new_game_is_an_empty_field_with_a_piece_coming_down() {
        for seed in [1u64, 2, 41, 20_260_906] {
            let g = Game::new(seed, 0);
            assert!(g.field.cells().iter().all(|&on| !on), "seed {seed}");
            assert!(g.field.fits(&g.falling));
            assert_eq!(g.score, 0);
            assert_eq!(g.lines, 0);
            assert_eq!(g.level(), 1);
            assert_eq!(g.pace_ms(), 800);
            assert!(!g.over);
            assert!(!g.paused);
            assert_eq!(g.hold, None);
            assert!(g.message().starts_with("Turn with"));
        }
    }

    #[test]
    fn a_step_takes_the_piece_down_one_row_until_it_cannot() {
        let mut g = Game::new(41, 0);
        let was = g.falling.row;
        assert!(g.step());
        assert_eq!(g.falling.row, was + 1);
        // All the way to the floor, then one more step locks it.
        let mut steps = 0;
        while g.locks == 0 && steps < 100 {
            g.step();
            steps += 1;
        }
        assert_eq!(g.locks, 1, "the piece locked");
        assert!(g.field.height() > 0, "and it is in the field");
    }

    #[test]
    fn a_paused_game_takes_nothing_at_all_and_says_so() {
        let mut g = Game::new(41, 0);
        assert!(g.set_paused(true));
        assert!(!g.set_paused(true), "asking twice changes nothing");
        let before = g.clone();
        assert!(!g.step());
        assert!(!g.shift(-1));
        assert!(!g.shift(1));
        assert!(!g.rotate());
        assert!(!g.soft_drop());
        assert!(!g.hard_drop());
        assert!(!g.hold_piece());
        assert_eq!(g, before, "not one field of it moved");
        assert!(g.message().starts_with("Paused."));
        assert!(g.set_paused(false));
        assert!(g.step());
    }

    #[test]
    fn a_hard_drop_lands_the_piece_and_locks_it_in_one_go() {
        let mut g = Game::new(41, 0);
        assert!(g.hard_drop());
        assert_eq!(g.locks, 1);
        assert!(g.field.height() > 0, "the piece is in the field");
        assert_eq!(g.field.cells().iter().filter(|&&on| on).count(), 4);
    }

    #[test]
    fn a_soft_drop_does_not_lock_and_gravity_does() {
        let mut g = Game::new(41, 0);
        let mut guard = 0;
        while g.soft_drop() && guard < 100 {
            guard += 1;
        }
        assert_eq!(g.locks, 0, "the reader's own down never locks a piece");
        assert!(g.step(), "and the next tick of gravity does");
        assert_eq!(g.locks, 1);
    }

    #[test]
    fn a_completed_row_scores_what_the_table_says_and_takes_the_level_up() {
        let mut g = Game::new(41, 0);
        // A floor with one four-wide gap in it, and the long piece flat over
        // the gap: a hard drop completes the row.
        for c in 0..COLS as i32 {
            g.field.set(ROWS as i32 - 1, c, !(3..7).contains(&c));
        }
        g.falling = Falling { piece: Piece::I, turn: 0, row: 0, col: 3 };
        assert!(g.hard_drop());
        assert_eq!(g.lines, 1);
        assert_eq!(g.score, LINE_SCORE[1], "one row at level 1, which is the table times one");
        assert_eq!(g.best, g.score, "the best follows the score up");
        assert_eq!(g.field.height(), 0, "and the row came out");
    }

    #[test]
    fn four_rows_at_once_are_worth_more_than_four_rows_one_at_a_time() {
        assert!(LINE_SCORE[4] > 4 * LINE_SCORE[1], "which is the whole of the strategy");
        assert_eq!(LINE_SCORE, [0, 40, 100, 300, 1200]);
    }

    #[test]
    fn the_hold_takes_one_piece_and_will_not_take_a_second_until_the_next_one() {
        let mut g = Game::new(41, 0);
        let first = g.falling.piece;
        let coming = g.next;
        assert!(g.hold_piece());
        assert_eq!(g.hold, Some(first));
        assert_eq!(g.falling.piece, coming, "the next piece came in early");
        assert!(!g.hold_piece(), "once per piece");
        // A lock frees it again.
        g.hard_drop();
        assert!(!g.held);
        let second = g.falling.piece;
        assert!(g.hold_piece());
        assert_eq!(g.hold, Some(second));
        assert_eq!(g.falling.piece, first, "and the held piece comes back");
    }

    #[test]
    fn a_game_with_no_room_left_is_over_and_says_so() {
        let mut g = Game::new(41, 0);
        // A field full to the top: the next piece has nowhere to spawn.
        for r in 2..ROWS as i32 {
            for c in 0..COLS as i32 {
                g.field.set(r, c, true);
            }
        }
        let mut guard = 0;
        while !g.over && guard < 200 {
            g.step();
            guard += 1;
        }
        assert!(g.over, "a field with no room ends the game");
        assert!(g.message().starts_with("No room left."));
        let before = g.clone();
        assert!(!g.step());
        assert!(!g.rotate());
        assert!(!g.hard_drop());
        assert_eq!(g, before, "an over game takes nothing more");
    }

    #[test]
    fn the_best_score_outlives_the_game_it_was_set_in() {
        let mut g = Game::new(41, 0);
        for c in 0..COLS as i32 {
            g.field.set(ROWS as i32 - 1, c, !(3..7).contains(&c));
        }
        g.falling = Falling { piece: Piece::I, turn: 0, row: 0, col: 3 };
        g.hard_drop();
        assert_eq!(g.best, 40);
        g.restart(9);
        assert_eq!(g.score, 0, "a new game scores nothing");
        assert_eq!(g.best, 40, "and the best is the device's, not the game's");
        assert_eq!(g.games, 2, "which is how the panel knows to clean the field");
        assert_eq!(g.lines, 0);
    }

    #[test]
    fn the_bag_deals_all_seven_before_it_deals_any_of_them_twice() {
        let mut rng = Rng::new(20_260_906);
        let mut bag = Vec::new();
        for round in 0..20 {
            let mut dealt: Vec<char> =
                (0..7).map(|_| draw(&mut rng, &mut bag).as_char()).collect();
            dealt.sort_unstable();
            dealt.dedup();
            assert_eq!(dealt.len(), 7, "bag {round} dealt a piece twice");
        }
    }

    #[test]
    fn a_game_written_to_the_card_comes_back_exactly_as_it_was() {
        let mut g = Game::new(20_260_906, 4096);
        for step in 0..60 {
            match step % 5 {
                0 => g.rotate(),
                1 => g.shift(-1),
                2 => g.shift(1),
                3 => g.step(),
                _ => g.hard_drop(),
            };
        }
        // A GAME COMES OFF THE CARD PAUSED, always, which is `from_save`'s own
        // rule and the one field a round trip is allowed to change.
        let mut want = g.clone();
        want.paused = true;
        let back = Game::from_save(&g.to_save()).expect("a game this app wrote");
        assert_eq!(back, want);
        // And the pieces it gets next are the pieces it was going to get,
        // which is what carrying the bag and its generator buys.
        let mut a = g.clone();
        let mut b = back;
        a.paused = false;
        b.paused = false;
        a.over = false;
        b.over = false;
        for _ in 0..8 {
            a.hard_drop();
            b.hard_drop();
        }
        assert_eq!(a.field, b.field);
        assert_eq!(a.next, b.next);
    }

    #[test]
    fn a_game_off_the_card_comes_back_paused_whatever_the_file_said() {
        let g = Game::new(7, 0);
        assert!(!g.paused);
        let back = Game::from_save(&g.to_save()).expect("it loads");
        assert!(back.paused, "a piece must not start falling into a screen nobody is watching");
    }

    #[test]
    fn a_saved_game_that_has_been_damaged_says_what_is_wrong_with_it() {
        let e = Game::from_save("").expect_err("nothing is not a saved game");
        assert!(e.contains("version"), "{e}");
        let e = Game::from_save("version=1\n").expect_err("no field");
        assert!(e.contains("no field"), "{e}");
        let good = Game::new(1, 0).to_save();
        let bent = good.replace("score=0", "score=x");
        let e = Game::from_save(&bent).expect_err("a score that is not a number");
        assert!(e.contains("not a number"), "{e}");
        let bent = good.replace("turn=0", "turn=9");
        let e = Game::from_save(&bent).expect_err("there are four turns");
        assert!(e.contains("there are four"), "{e}");
        let bent = good
            .lines()
            .map(|l| if l.starts_with("next=") { "next=Q" } else { l })
            .collect::<Vec<_>>()
            .join("\n");
        let e = Game::from_save(&bent).expect_err("Q is no piece");
        assert!(e.contains("no piece"), "{e}");
    }

    #[test]
    fn a_best_score_survives_a_field_that_will_not_load() {
        let text = "version=1\nbest=31337\nfield=nonsense\n";
        assert!(Game::from_save(text).is_err());
        assert_eq!(Game::best_of(text), Some(31337));
        assert_eq!(Game::best_of("nothing at all"), None);
    }

    #[test]
    fn a_long_game_never_leaves_the_field_in_a_state_the_rules_do_not_allow() {
        // The property under the module: however it is played, the falling
        // piece is always somewhere legal, the score never goes down, the best
        // is never under the score, and the level follows the lines.
        let mut g = Game::new(31, 0);
        let mut last = 0;
        for step in 0..4_000 {
            match step % 7 {
                0 => g.shift(-1),
                1 => g.rotate(),
                2 => g.shift(1),
                3 => g.soft_drop(),
                4 => g.step(),
                5 => g.hold_piece(),
                _ => g.step(),
            };
            if !g.over {
                assert!(g.field.fits(&g.falling), "the piece is off the field after {step} moves");
            }
            assert!(g.score >= last);
            assert!(g.best >= g.score);
            assert_eq!(g.level(), level_for(g.lines));
            last = g.score;
            if g.over {
                break;
            }
        }
        assert!(g.locks > 0, "4000 moves locked nothing at all");
    }
}
