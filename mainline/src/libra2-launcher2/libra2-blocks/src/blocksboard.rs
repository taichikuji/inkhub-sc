//! The field, the seven pieces and what a step does to them (round 41d).
//!
//! # The survey came first, and it came back saying "write the rules"
//!
//! `docs/apps.md`'s use-OSS rule asks for a survey before a line is written,
//! and this one has the same answer `libra2-2048/src/tilesboard.rs` gave for 2048 and for
//! the same reason. Every open falling-blocks engine worth reusing is a
//! program rather than a library: they own a window, a renderer, a sound
//! device and a main loop, and there is no C or Rust crate on crates.io that
//! is only the rules. What is genuinely shared knowledge here is the SHAPES
//! and the SPAWNS, which are the Super Rotation System's, published by the
//! Tetris Guideline and reproduced in every wiki; those are transcribed below
//! and each one is a test.
//!
//! # What a piece is
//!
//! Four cells in a square box, and the box is the whole of what makes rotation
//! simple: a quarter turn clockwise is `(r, c) -> (c, n - 1 - r)` inside a box
//! of side `n`, and nothing else has to be said about it. The I piece lives in
//! a four box, the O piece in a two box, and the other five in a three box,
//! which is the standard arrangement and is what makes the O piece rotate to
//! itself without a special case in the rotation.
//!
//! # The kick is ours, and it is deliberately small
//!
//! The Guideline's kick TABLE is five offsets per rotation per piece and its
//! whole purpose is to make T-spins and other competitive tricks work. This
//! app is a game on an e-ink reader, so what it does instead is the honest
//! minimum: try the turn where the piece stands, then one column left, then
//! one column right, and for the I piece two columns each way because it is
//! four long and a wall it is flat against is two columns from where it wants
//! to be. A turn that none of those makes room for does not happen.
//! [`Field::rotated`] is that rule and the tests at the foot hold it.
//!
//! # The field is TWO LEVELS and that is a waveform decision
//!
//! A cell is filled or it is not. There is no third state, no shading and no
//! colour, which is not a limitation this panel imposed but the thing that
//! lets `libra2-blocks/src/blocksview.rs` ask the driver for DU over the field on every
//! step: about 260 ms and no flash, against the 400 ms and a flash the
//! sixteen-level mode costs. `libra2-ui/src/twotone.rs` is the whole argument.

/// Ten columns.
pub const COLS: usize = 10;
/// Twenty rows.
pub const ROWS: usize = 20;
/// Two hundred cells.
pub const CELLS: usize = COLS * ROWS;

/// The seven pieces, in the order they are named everywhere this game is
/// written about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece {
    I,
    J,
    L,
    O,
    S,
    T,
    Z,
}

impl Piece {
    /// All seven, which is one bag.
    pub const ALL: [Piece; 7] =
        [Piece::I, Piece::J, Piece::L, Piece::O, Piece::S, Piece::T, Piece::Z];

    /// The letter this piece is called, which is also how it goes on the card.
    pub fn as_char(self) -> char {
        match self {
            Piece::I => 'I',
            Piece::J => 'J',
            Piece::L => 'L',
            Piece::O => 'O',
            Piece::S => 'S',
            Piece::T => 'T',
            Piece::Z => 'Z',
        }
    }

    /// And back again, for a game read off the card.
    pub fn from_char(c: char) -> Option<Piece> {
        Piece::ALL.into_iter().find(|p| p.as_char() == c)
    }

    /// The side of the square box this piece rotates inside.
    ///
    /// Four for the I, two for the O, three for the rest. The O's two box is
    /// what makes it rotate to itself with no special case: a two by two
    /// square turned a quarter turn inside a two box is the same two by two
    /// square.
    pub fn box_side(self) -> i32 {
        match self {
            Piece::I => 4,
            Piece::O => 2,
            _ => 3,
        }
    }

    /// The four cells at spawn, as `(row, column)` inside the box.
    ///
    /// The Guideline's own spawn states, which are the ones every player has
    /// in their hands: the flat pieces lie along the box's second row and the
    /// S and Z sit the way their letters are drawn.
    fn spawn(self) -> [(i32, i32); 4] {
        match self {
            Piece::I => [(1, 0), (1, 1), (1, 2), (1, 3)],
            Piece::O => [(0, 0), (0, 1), (1, 0), (1, 1)],
            Piece::J => [(0, 0), (1, 0), (1, 1), (1, 2)],
            Piece::L => [(0, 2), (1, 0), (1, 1), (1, 2)],
            Piece::S => [(0, 1), (0, 2), (1, 0), (1, 1)],
            Piece::T => [(0, 1), (1, 0), (1, 1), (1, 2)],
            Piece::Z => [(0, 0), (0, 1), (1, 1), (1, 2)],
        }
    }

    /// The four cells after `turn` quarter turns clockwise, as `(row, column)`
    /// inside the box.
    ///
    /// ONE ROTATION FOR ALL SEVEN, and it is three characters of arithmetic:
    /// a quarter turn clockwise inside a box of side `n` takes `(r, c)` to
    /// `(c, n - 1 - r)`. Everything a table of rotated shapes would carry is
    /// derived from the spawn shape and this line, so there is no second place
    /// for a piece to be drawn wrongly.
    pub fn cells(self, turn: u8) -> [(i32, i32); 4] {
        let n = self.box_side();
        let mut cells = self.spawn();
        for _ in 0..(turn % 4) {
            for cell in cells.iter_mut() {
                let (r, c) = *cell;
                *cell = (c, n - 1 - r);
            }
        }
        cells
    }

    /// Where this piece comes in: the box's top left corner, in the field's
    /// own coordinates.
    ///
    /// Centred, and left of centre when the box does not divide the ten
    /// columns evenly, which is where every falling-blocks game puts it.
    pub fn spawn_at(self) -> Falling {
        Falling {
            piece: self,
            turn: 0,
            row: 0,
            col: (COLS as i32 - self.box_side()) / 2,
        }
    }
}

/// A piece, where it is and which way up.
///
/// `row` and `col` are the BOX's top left corner in field coordinates, and the
/// four cells are read out of [`Piece::cells`] relative to it. Keeping the box
/// rather than the four cells is what makes a rotation one field to change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Falling {
    pub piece: Piece,
    pub turn: u8,
    pub row: i32,
    pub col: i32,
}

impl Falling {
    /// The four cells this piece occupies, in the field's own coordinates.
    pub fn cells(&self) -> [(i32, i32); 4] {
        let mut cells = self.piece.cells(self.turn);
        for cell in cells.iter_mut() {
            *cell = (cell.0 + self.row, cell.1 + self.col);
        }
        cells
    }

    /// The same piece, moved.
    pub fn shifted(&self, drow: i32, dcol: i32) -> Falling {
        Falling { row: self.row + drow, col: self.col + dcol, ..*self }
    }

    /// The same piece, turned.
    pub fn turned(&self) -> Falling {
        Falling { turn: (self.turn + 1) % 4, ..*self }
    }
}

/// The field. `true` is a cell with something in it.
///
/// Cell `i` is row `i / COLS`, column `i % COLS`, counting from the top left,
/// which is the numbering `libra2-blocks/src/blockslayout.rs` draws and the numbering the
/// save file on the card is written in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Field {
    cells: [bool; CELLS],
}

impl Default for Field {
    fn default() -> Self {
        Field::empty()
    }
}

/// What locking a piece did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Locked {
    /// How many rows came out. Never more than four, because a piece is four
    /// cells and four cells cannot complete five rows.
    pub lines: usize,
    /// Whether the piece was locked with a cell above the field's top row,
    /// which is the one way this game ends.
    pub topped_out: bool,
}

impl Field {
    pub fn empty() -> Field {
        Field { cells: [false; CELLS] }
    }

    pub fn at(&self, row: i32, col: i32) -> bool {
        if row < 0 || col < 0 || row >= ROWS as i32 || col >= COLS as i32 {
            return false;
        }
        self.cells[row as usize * COLS + col as usize]
    }

    pub fn set(&mut self, row: i32, col: i32, on: bool) {
        if row < 0 || col < 0 || row >= ROWS as i32 || col >= COLS as i32 {
            return;
        }
        self.cells[row as usize * COLS + col as usize] = on;
    }

    pub fn filled(&self, i: usize) -> bool {
        self.cells[i]
    }

    pub fn cells(&self) -> &[bool; CELLS] {
        &self.cells
    }

    /// Is there room for this piece where it stands?
    ///
    /// A cell ABOVE the field is room, and that is deliberate: a piece spawns
    /// with its box straddling the top and has to be allowed to be there for
    /// the move that brings it in. A cell below the floor or outside the walls
    /// is not.
    pub fn fits(&self, f: &Falling) -> bool {
        f.cells().into_iter().all(|(r, c)| {
            c >= 0 && c < COLS as i32 && r < ROWS as i32 && (r < 0 || !self.at(r, c))
        })
    }

    /// The same piece one row lower, if there is room for it there.
    pub fn dropped(&self, f: &Falling) -> Option<Falling> {
        let down = f.shifted(1, 0);
        self.fits(&down).then_some(down)
    }

    /// The same piece one column across, if there is room for it there.
    pub fn moved(&self, f: &Falling, dcol: i32) -> Option<Falling> {
        let across = f.shifted(0, dcol);
        self.fits(&across).then_some(across)
    }

    /// The same piece turned a quarter turn clockwise, kicked off a wall if it
    /// has to be.
    ///
    /// THE KICK IS THE MODULE HEAD'S OWN RULE: where it stands, one column
    /// each way, and two columns each way for the I piece because it is four
    /// long. The offsets are tried in that order and the first that fits is
    /// the answer, so a piece against a wall turns away from the wall rather
    /// than refusing to turn.
    pub fn rotated(&self, f: &Falling) -> Option<Falling> {
        self.rotated_direction(f, true)
    }

    /// Test the destination directly, not three intervening clockwise moves.
    pub fn rotated_direction(&self, f: &Falling, clockwise: bool) -> Option<Falling> {
        let turned = if clockwise { f.turned() } else { f.turned().turned().turned() };
        let kicks: &[i32] = if f.piece == Piece::I {
            &[0, -1, 1, -2, 2]
        } else {
            &[0, -1, 1]
        };
        kicks
            .iter()
            .map(|&dcol| turned.shifted(0, dcol))
            .find(|candidate| self.fits(candidate))
    }

    /// Where this piece would come to rest if it fell all the way.
    ///
    /// The hard drop, and it is a loop rather than a height calculation
    /// because a piece is not a rectangle: an S sitting over a ledge rests on
    /// whichever of its four cells meets something first, and asking the
    /// collision test the same question the gravity asks is the only way to be
    /// sure the two agree.
    pub fn landing(&self, f: &Falling) -> Falling {
        let mut at = *f;
        while let Some(next) = self.dropped(&at) {
            at = next;
        }
        at
    }

    /// Put this piece into the field and take out whatever rows it completed.
    pub fn lock(&mut self, f: &Falling) -> Locked {
        let topped_out = f.cells().into_iter().any(|(r, _)| r < 0);
        for (r, c) in f.cells() {
            self.set(r, c, true);
        }
        Locked { lines: self.clear_lines(), topped_out }
    }

    /// Take out every full row and let what was above it fall.
    ///
    /// Written as a compaction rather than as a shuffle per row: the rows that
    /// survive are copied down from the bottom up, and what is left at the top
    /// is emptied. Four rows coming out at once is the same code as one.
    pub fn clear_lines(&mut self) -> usize {
        let mut write = ROWS as i32 - 1;
        for read in (0..ROWS as i32).rev() {
            let full = (0..COLS as i32).all(|c| self.at(read, c));
            if full {
                continue;
            }
            if read != write {
                for c in 0..COLS as i32 {
                    let v = self.at(read, c);
                    self.set(write, c, v);
                }
            }
            write -= 1;
        }
        let cleared = (write + 1) as usize;
        for row in 0..=write {
            for c in 0..COLS as i32 {
                self.set(row, c, false);
            }
        }
        cleared
    }

    /// How many rows have anything in them, counted from the floor up. The
    /// one number the message under the field says about the stack.
    pub fn height(&self) -> usize {
        for row in 0..ROWS as i32 {
            if (0..COLS as i32).any(|c| self.at(row, c)) {
                return ROWS - row as usize;
            }
        }
        0
    }

    /// The field as one line, for the card.
    pub fn to_line(&self) -> String {
        self.cells.iter().map(|&on| if on { '#' } else { '.' }).collect()
    }

    /// And back again. `Err` is one sentence.
    pub fn from_line(line: &str) -> Result<Field, String> {
        let line = line.trim();
        if line.chars().count() != CELLS {
            return Err(format!(
                "a field is {CELLS} cells and that line has {}",
                line.chars().count()
            ));
        }
        let mut field = Field::empty();
        for (i, c) in line.chars().enumerate() {
            match c {
                '#' => field.cells[i] = true,
                '.' => {}
                other => {
                    return Err(format!("a field is written with # and . and that line has {other:?}"))
                }
            }
        }
        Ok(field)
    }
}

/// Which way a swipe went, for the one gesture this game has.
///
/// ONE DIRECTION AND NOT FOUR, which is the difference from
/// `libra2-2048/src/tilesboard.rs::swipe_of`: the only swipe in this game is the drop,
/// and a finger going sideways on the field is a finger that meant to tap it.
/// So a swipe is down or it is nothing.
pub fn swipe_down(dx: i32, dy: i32, least: i32) -> bool {
    dy >= least && dy > dx.abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_seven_pieces_and_every_one_of_them_is_four_cells() {
        assert_eq!(Piece::ALL.len(), 7);
        for p in Piece::ALL {
            for turn in 0..4u8 {
                let cells = p.cells(turn);
                assert_eq!(cells.len(), 4, "{p:?} turn {turn}");
                let mut seen = cells.to_vec();
                seen.sort_unstable();
                seen.dedup();
                assert_eq!(seen.len(), 4, "{p:?} turn {turn} has a cell twice");
                for (r, c) in cells {
                    let n = p.box_side();
                    assert!(r >= 0 && r < n && c >= 0 && c < n, "{p:?} turn {turn} left its box");
                }
            }
        }
    }

    #[test]
    fn the_seven_are_seven_different_shapes() {
        // Normalised to the top left corner, so a piece is compared by its
        // shape rather than by where in the box it was drawn.
        let normal = |p: Piece| {
            let mut cells = p.spawn().to_vec();
            let r0 = cells.iter().map(|c| c.0).min().unwrap();
            let c0 = cells.iter().map(|c| c.1).min().unwrap();
            for cell in cells.iter_mut() {
                *cell = (cell.0 - r0, cell.1 - c0);
            }
            cells.sort_unstable();
            cells
        };
        let mut shapes: Vec<Vec<(i32, i32)>> = Piece::ALL.into_iter().map(normal).collect();
        shapes.sort();
        shapes.dedup();
        assert_eq!(shapes.len(), 7, "two of the seven pieces are the same shape");
    }

    #[test]
    fn four_quarter_turns_bring_every_piece_back_to_where_it_started() {
        for p in Piece::ALL {
            assert_eq!(p.cells(4), p.cells(0), "{p:?}");
            assert_eq!(p.cells(5), p.cells(1), "{p:?}");
        }
    }

    #[test]
    fn the_square_piece_turns_to_itself_with_no_special_case_for_it() {
        // The same four cells, which is what "turns to itself" means. The
        // ORDER they come back in is the rotation's own and is not a fact
        // about the piece: what a caller does with them is fill four cells.
        let sorted = |turn: u8| {
            let mut cells = Piece::O.cells(turn);
            cells.sort_unstable();
            cells
        };
        for turn in 0..4u8 {
            assert_eq!(sorted(turn), sorted(0), "turn {turn}");
        }
        assert_eq!(Piece::O.box_side(), 2, "which is the whole of why");
    }

    #[test]
    fn the_long_piece_lies_flat_and_stands_up() {
        let flat = Piece::I.cells(0);
        assert!(flat.iter().all(|&(r, _)| r == flat[0].0), "it lies along one row");
        let up = Piece::I.cells(1);
        assert!(up.iter().all(|&(_, c)| c == up[0].1), "and stands in one column");
    }

    #[test]
    fn a_piece_comes_in_at_the_top_and_near_the_middle() {
        for p in Piece::ALL {
            let f = p.spawn_at();
            assert_eq!(f.turn, 0);
            assert_eq!(f.row, 0);
            let cols: Vec<i32> = f.cells().into_iter().map(|(_, c)| c).collect();
            let left = *cols.iter().min().unwrap();
            let right = *cols.iter().max().unwrap();
            assert!(left >= 0 && right < COLS as i32, "{p:?} spawns off the field");
            // Left of centre when the box does not divide the ten evenly,
            // which is where every falling-blocks game puts it.
            assert!(left <= (COLS as i32) / 2, "{p:?} spawns right of the middle");
            assert!(right >= (COLS as i32) / 2 - 1, "{p:?} spawns left of the middle");
            assert!(Field::empty().fits(&f), "{p:?} does not fit an empty field");
        }
    }

    #[test]
    fn opposite_turns_restore_every_piece() {
        let field = Field::empty();
        for piece in Piece::ALL {
            let start = piece.spawn_at().shifted(4, 0);
            let left = field.rotated_direction(&start, false).unwrap();
            assert_eq!(field.rotated_direction(&left, true).unwrap(), start);
            let right = field.rotated_direction(&start, true).unwrap();
            assert_eq!(field.rotated_direction(&right, false).unwrap(), start);
        }
    }

    #[test]
    fn a_piece_cannot_go_through_a_wall_or_a_floor() {
        let field = Field::empty();
        let mut f = Piece::T.spawn_at();
        while let Some(left) = field.moved(&f, -1) {
            f = left;
        }
        assert!(f.cells().into_iter().all(|(_, c)| c >= 0));
        assert!(field.moved(&f, -1).is_none(), "it stopped at the wall");

        let mut f = Piece::T.spawn_at();
        while let Some(down) = field.dropped(&f) {
            f = down;
        }
        assert!(f.cells().into_iter().all(|(r, _)| r < ROWS as i32));
        assert!(field.dropped(&f).is_none(), "and at the floor");
    }

    #[test]
    fn a_piece_cannot_go_through_what_is_already_there() {
        let mut field = Field::empty();
        for c in 0..COLS as i32 {
            field.set(ROWS as i32 - 1, c, true);
        }
        let landed = field.landing(&Piece::O.spawn_at());
        assert_eq!(
            landed.cells().into_iter().map(|(r, _)| r).max(),
            Some(ROWS as i32 - 2),
            "it rests on the row that is there, not in it"
        );
    }

    #[test]
    fn a_piece_against_a_wall_is_kicked_off_it_rather_than_refused() {
        let field = Field::empty();
        // The long piece stood up hard against the left wall: turning it flat
        // wants a column that is not there, and one of the kicks provides it.
        let upright = Falling { piece: Piece::I, turn: 1, row: 0, col: -2 };
        assert!(field.fits(&upright), "the harness put it somewhere legal");
        let turned = field.rotated(&upright).expect("the wall kick");
        assert!(field.fits(&turned));
        assert!(turned.cells().into_iter().all(|(_, c)| c >= 0), "and it is on the field");
        assert_ne!(turned.col, upright.col, "which is what a kick is");
    }

    #[test]
    fn a_turn_nothing_makes_room_for_does_not_happen() {
        // The long piece lying flat in a one-row slot: nothing can stand it up.
        let mut field = Field::empty();
        for r in 0..ROWS as i32 {
            for c in 0..COLS as i32 {
                field.set(r, c, true);
            }
        }
        for c in 0..COLS as i32 {
            field.set(ROWS as i32 - 1, c, false);
        }
        let flat = Falling { piece: Piece::I, turn: 0, row: ROWS as i32 - 2, col: 3 };
        assert!(field.fits(&flat));
        assert!(field.rotated(&flat).is_none(), "there is one row and it needs four");
    }

    #[test]
    fn a_full_row_comes_out_and_what_was_above_it_falls() {
        let mut field = Field::empty();
        for c in 0..COLS as i32 {
            field.set(ROWS as i32 - 1, c, true);
        }
        field.set(ROWS as i32 - 2, 4, true);
        assert_eq!(field.clear_lines(), 1);
        assert!(!field.at(ROWS as i32 - 2, 4), "the cell above came down");
        assert!(field.at(ROWS as i32 - 1, 4), "onto the floor");
        assert_eq!(field.height(), 1);
    }

    #[test]
    fn four_rows_come_out_at_once_and_the_stack_lands_on_the_floor() {
        let mut field = Field::empty();
        for r in (ROWS as i32 - 4)..ROWS as i32 {
            for c in 0..COLS as i32 {
                field.set(r, c, true);
            }
        }
        field.set(ROWS as i32 - 5, 0, true);
        assert_eq!(field.clear_lines(), 4);
        assert!(field.at(ROWS as i32 - 1, 0));
        assert_eq!(field.height(), 1);
        assert_eq!(field.cells().iter().filter(|&&on| on).count(), 1);
    }

    #[test]
    fn a_row_with_a_hole_in_it_stays_where_it_is() {
        let mut field = Field::empty();
        for c in 0..COLS as i32 - 1 {
            field.set(ROWS as i32 - 1, c, true);
        }
        let before = field;
        assert_eq!(field.clear_lines(), 0);
        assert_eq!(field, before, "nothing moved and nothing came out");
    }

    #[test]
    fn locking_a_piece_puts_it_in_the_field_and_says_what_came_out() {
        let mut field = Field::empty();
        for c in 0..COLS as i32 {
            field.set(ROWS as i32 - 1, c, c < 6);
        }
        // The long piece, lying flat on the floor in the four columns that are
        // still empty.
        let flat = Falling { piece: Piece::I, turn: 0, row: ROWS as i32 - 2, col: 6 };
        assert!(field.fits(&flat));
        let locked = field.lock(&flat);
        assert_eq!(locked.lines, 1);
        assert!(!locked.topped_out);
        assert_eq!(field.height(), 0, "the row it completed was the only row");
    }

    #[test]
    fn a_piece_locked_with_a_cell_above_the_field_is_the_end_of_the_game() {
        let mut field = Field::empty();
        let over = Falling { piece: Piece::O, turn: 0, row: -1, col: 4 };
        let locked = field.lock(&over);
        assert!(locked.topped_out);
        assert_eq!(locked.lines, 0);
    }

    #[test]
    fn a_field_survives_a_round_trip_through_its_own_line() {
        let mut field = Field::empty();
        field.set(0, 0, true);
        field.set(ROWS as i32 - 1, COLS as i32 - 1, true);
        field.set(7, 3, true);
        let line = field.to_line();
        assert_eq!(line.len(), CELLS);
        assert_eq!(Field::from_line(&line).expect("our own line"), field);
    }

    #[test]
    fn a_field_line_that_has_been_damaged_says_what_is_wrong_with_it() {
        let e = Field::from_line("##").expect_err("two cells is not a field");
        assert!(e.contains("200 cells"), "{e}");
        let mut line = Field::empty().to_line();
        line.replace_range(0..1, "x");
        let e = Field::from_line(&line).expect_err("x is not a cell");
        assert!(e.contains("# and ."), "{e}");
    }

    #[test]
    fn a_swipe_is_down_or_it_is_nothing() {
        assert!(swipe_down(0, 60, 50));
        assert!(swipe_down(10, 60, 50), "a little sideways is still down");
        assert!(!swipe_down(0, 40, 50), "a finger that hardly moved is a tap");
        assert!(!swipe_down(0, -60, 50), "up is not down");
        assert!(!swipe_down(80, 60, 50), "and across is not down");
    }
}
