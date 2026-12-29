//! The rules of chess, and nothing else (round 41b).
//!
//! # Why this is ours when the player is not
//!
//! `docs/apps.md`'s use-OSS rule asks for a survey before a line is written,
//! and for "something that plays chess" it comes back in one line: GNU Chess,
//! which this app talks to over a pipe and which
//! `mainline/gnuchess.lock` pins. What it does NOT come back with is a
//! library that tells a touch screen which squares a bishop may go to. An
//! engine is asked for a move and answers with four characters; it is not a
//! rules service, it has no interest in being one, and asking it "where can
//! this piece go" would be a round trip through a pipe for every tap.
//!
//! So the rules are here, in a module with no I/O in it at all, and the
//! crate's ordinary `cargo test` walks them. That is not a duplicate of the
//! engine: the engine picks a move and we say which moves exist. When the two
//! disagree the engine is right about the position and we are wrong about the
//! rules, which is exactly what the perft tests at the foot of this file are
//! for.
//!
//! # Perft, and why it is the whole proof
//!
//! A move generator is either exactly right or quietly wrong, and quietly
//! wrong is the normal case: castling through check, en passant that leaves
//! the king pinned along the fifth rank, a promotion that forgets the knight.
//! None of it shows up in a game a person plays, and all of it shows up in
//! perft, which is the count of leaf nodes at a fixed depth from a fixed
//! position. Those counts are published, they are the same for every correct
//! program that has ever been written, and a generator that matches them to
//! depth four has no room left to be wrong in.
//!
//! Five positions are walked here, and they are the five the chess programming
//! community settled on precisely because each one breaks a different naive
//! generator.
//!
//! # The board, and which way round it is
//!
//! Squares are 0 to 63, `rank * 8 + file`, so 0 is a1 and 63 is h8. That is
//! the numbering FEN, the engine's own coordinates and the drawing code all
//! agree on, and having one of them disagree is the kind of fault that shows
//! up as a knight on the wrong side of the board.

use std::fmt::Write as _;

/// Which side.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Colour {
    White,
    Black,
}

impl Colour {
    pub fn other(self) -> Colour {
        match self {
            Colour::White => Colour::Black,
            Colour::Black => Colour::White,
        }
    }

    /// The word this app puts on the glass. There is no abbreviation anywhere
    /// in this UI and there is not going to be one here.
    pub fn as_str(self) -> &'static str {
        match self {
            Colour::White => "White",
            Colour::Black => "Black",
        }
    }
}

/// What a piece is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Kind {
    /// The letter algebraic notation uses. The pawn has none, which is what
    /// makes `e4` a pawn move and `Ne4` a knight's.
    pub fn letter(self) -> &'static str {
        match self {
            Kind::Pawn => "",
            Kind::Knight => "N",
            Kind::Bishop => "B",
            Kind::Rook => "R",
            Kind::Queen => "Q",
            Kind::King => "K",
        }
    }

    /// The word, for the one place this app names a piece rather than drawing
    /// it: the sentence under the board when a pawn reaches the eighth rank.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Pawn => "Pawn",
            Kind::Knight => "Knight",
            Kind::Bishop => "Bishop",
            Kind::Rook => "Rook",
            Kind::Queen => "Queen",
            Kind::King => "King",
        }
    }

    /// The character the FEN of a position spells it with, in lower case.
    pub fn fen_char(self) -> char {
        match self {
            Kind::Pawn => 'p',
            Kind::Knight => 'n',
            Kind::Bishop => 'b',
            Kind::Rook => 'r',
            Kind::Queen => 'q',
            Kind::King => 'k',
        }
    }

    pub fn from_fen_char(c: char) -> Option<Kind> {
        Some(match c.to_ascii_lowercase() {
            'p' => Kind::Pawn,
            'n' => Kind::Knight,
            'b' => Kind::Bishop,
            'r' => Kind::Rook,
            'q' => Kind::Queen,
            'k' => Kind::King,
            _ => return None,
        })
    }
}

/// One piece on one square.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Piece {
    pub colour: Colour,
    pub kind: Kind,
}

impl Piece {
    /// The character in the Unicode chess block this piece is DRAWN with.
    ///
    /// U+2654 to U+265F, which is the one set of chess glyphs that is in a
    /// font rather than in a picture, and the reason
    /// `fonts/NotoSansSymbols2-Regular.ttf` is in this tree. The white pieces
    /// are the outlined half of the block and the black ones the filled half,
    /// which is exactly the two-level distinction an e-ink panel is good at.
    ///
    /// It is a `char` and not a string because `ui/chess.slint` draws one
    /// character per square, and a square holding two would be a square that
    /// had to lay text out.
    pub fn glyph(self) -> char {
        match (self.colour, self.kind) {
            (Colour::White, Kind::King) => '\u{2654}',
            (Colour::White, Kind::Queen) => '\u{2655}',
            (Colour::White, Kind::Rook) => '\u{2656}',
            (Colour::White, Kind::Bishop) => '\u{2657}',
            (Colour::White, Kind::Knight) => '\u{2658}',
            (Colour::White, Kind::Pawn) => '\u{2659}',
            (Colour::Black, Kind::King) => '\u{265a}',
            (Colour::Black, Kind::Queen) => '\u{265b}',
            (Colour::Black, Kind::Rook) => '\u{265c}',
            (Colour::Black, Kind::Bishop) => '\u{265d}',
            (Colour::Black, Kind::Knight) => '\u{265e}',
            (Colour::Black, Kind::Pawn) => '\u{265f}',
        }
    }

    /// The FEN character: upper case for White, lower for Black.
    pub fn fen_char(self) -> char {
        match self.colour {
            Colour::White => self.kind.fen_char().to_ascii_uppercase(),
            Colour::Black => self.kind.fen_char(),
        }
    }
}

/// Every character this app can ever be asked to draw on a square.
///
/// `ui/chess.slint` declares this string in a literal so the software renderer
/// bakes all twelve glyphs, and `libra2-chess/src/chesslayout.rs` holds the board to
/// drawing nothing outside it. Round 41a's rule said again: the Slint compiler
/// bakes only the characters it can SEE in this compilation unit, and anything
/// Rust hands the UI outside that set draws as a blank square with no warning
/// at build time and none at run time.
pub const PIECE_GLYPHS: &str = "\u{2654}\u{2655}\u{2656}\u{2657}\u{2658}\u{2659}\u{265a}\u{265b}\u{265c}\u{265d}\u{265e}\u{265f}";

/// One move, as this app moves and as the engine speaks.
///
/// FROM AND TO AND NOTHING ELSE, plus the piece a pawn becomes. Castling is a
/// king moving two squares and en passant is a pawn moving diagonally onto an
/// empty square: both are read off the position rather than flagged here, so
/// there is no flag for a caller to set wrongly and no second opinion about
/// what a move is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Move {
    pub from: u8,
    pub to: u8,
    pub promotion: Option<Kind>,
}

impl Move {
    pub fn plain(from: u8, to: u8) -> Move {
        Move { from, to, promotion: None }
    }

    /// The four or five characters the engine speaks: `e2e4`, `e7e8q`.
    ///
    /// This is long algebraic, which is what the xboard protocol's `usermove`
    /// and `move` both carry, so it is the one spelling that crosses the pipe
    /// in either direction.
    pub fn coordinates(self) -> String {
        let mut s = String::with_capacity(5);
        s.push_str(&square_name(self.from));
        s.push_str(&square_name(self.to));
        if let Some(k) = self.promotion {
            s.push(k.fen_char());
        }
        s
    }

    /// The other direction: what the engine said, read back.
    ///
    /// `None` for anything that is not four or five characters of coordinates,
    /// which is how a line of the engine's chatter is told from a move.
    pub fn from_coordinates(s: &str) -> Option<Move> {
        let b = s.as_bytes();
        if b.len() != 4 && b.len() != 5 {
            return None;
        }
        let from = square_from_name(&s[0..2])?;
        let to = square_from_name(&s[2..4])?;
        let promotion = if b.len() == 5 {
            let k = Kind::from_fen_char(s.as_bytes()[4] as char)?;
            // A pawn cannot become a pawn and cannot become a king, and an
            // engine that said so would be an engine we have misread.
            if k == Kind::Pawn || k == Kind::King {
                return None;
            }
            Some(k)
        } else {
            None
        };
        Some(Move { from, to, promotion })
    }
}

/// `0` is a1 and `63` is h8. The two directions, named once.
pub fn square_name(sq: u8) -> String {
    let file = (b'a' + (sq % 8)) as char;
    let rank = (b'1' + (sq / 8)) as char;
    let mut s = String::with_capacity(2);
    s.push(file);
    s.push(rank);
    s
}

pub fn square_from_name(s: &str) -> Option<u8> {
    let b = s.as_bytes();
    if b.len() != 2 {
        return None;
    }
    if !(b'a'..=b'h').contains(&b[0]) || !(b'1'..=b'8').contains(&b[1]) {
        return None;
    }
    Some((b[1] - b'1') * 8 + (b[0] - b'a'))
}

/// Castling rights, one bit each, in FEN's own order.
pub const WHITE_KING_SIDE: u8 = 1;
pub const WHITE_QUEEN_SIDE: u8 = 2;
pub const BLACK_KING_SIDE: u8 = 4;
pub const BLACK_QUEEN_SIDE: u8 = 8;

/// Where a game is, and how it got the right to castle.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Position {
    squares: [Option<Piece>; 64],
    pub turn: Colour,
    pub castling: u8,
    /// The square a pawn just skipped over, if one did.
    pub en_passant: Option<u8>,
    /// Plies since the last capture or pawn move, for the fifty-move rule.
    pub halfmove: u16,
    pub fullmove: u16,
}

/// How a game ended, or that it has not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Nobody is in check and there are moves.
    Playing,
    /// In check, and there are moves out of it.
    Check,
    /// In check with no move out of it. The side to move has lost.
    Checkmate,
    /// Not in check and no move at all.
    Stalemate,
    /// A hundred plies without a capture or a pawn move.
    DrawnByFifty,
    /// Neither side has enough left to mate with.
    DrawnByMaterial,
}

impl Outcome {
    /// Is the game over?
    pub fn is_over(self) -> bool {
        !matches!(self, Outcome::Playing | Outcome::Check)
    }
}

impl Default for Position {
    fn default() -> Self {
        Position::start()
    }
}

impl Position {
    /// The board a game starts on.
    pub fn start() -> Position {
        Position::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1")
            .expect("the starting position is a FEN this parser accepts")
    }

    /// What is on a square.
    pub fn at(&self, sq: u8) -> Option<Piece> {
        self.squares.get(sq as usize).copied().flatten()
    }

    /// Put a piece on a square, or take one off. Only the parser and `make`
    /// call it, which is what keeps a `Position` a thing that was reached by
    /// legal moves rather than a thing anybody may edit.
    fn put(&mut self, sq: u8, p: Option<Piece>) {
        self.squares[sq as usize] = p;
    }

    /// Read a position out of Forsyth-Edwards notation.
    ///
    /// FEN is the one text every chess program on earth agrees about, which is
    /// why the saved game on the card is one (`libra2-chess/src/chessgame.rs`) and why the
    /// perft positions below are typed in as FEN rather than built by hand.
    ///
    /// `Err` is one sentence naming what was wrong with it, because a saved
    /// game that will not load has to say why in the log rather than starting
    /// a new game over the top of it.
    pub fn from_fen(fen: &str) -> Result<Position, String> {
        let mut parts = fen.split_whitespace();
        let board = parts.next().ok_or_else(|| "a FEN with nothing in it".to_string())?;
        let turn = parts.next().unwrap_or("w");
        let castling = parts.next().unwrap_or("-");
        let ep = parts.next().unwrap_or("-");
        let half = parts.next().unwrap_or("0");
        let full = parts.next().unwrap_or("1");

        let mut squares: [Option<Piece>; 64] = [None; 64];
        let mut rank: i32 = 7;
        let mut file: i32 = 0;
        for c in board.chars() {
            match c {
                '/' => {
                    if file != 8 {
                        return Err(format!("rank {} of that FEN has {file} files, not 8", rank + 1));
                    }
                    rank -= 1;
                    file = 0;
                    if rank < 0 {
                        return Err("that FEN has more than 8 ranks in it".to_string());
                    }
                }
                '1'..='8' => file += c as i32 - '0' as i32,
                _ => {
                    let kind = Kind::from_fen_char(c)
                        .ok_or_else(|| format!("{c:?} is not a piece any FEN spells"))?;
                    if file > 7 || rank < 0 {
                        return Err("that FEN puts a piece off the board".to_string());
                    }
                    let colour =
                        if c.is_ascii_uppercase() { Colour::White } else { Colour::Black };
                    squares[(rank * 8 + file) as usize] = Some(Piece { colour, kind });
                    file += 1;
                }
            }
        }
        if rank != 0 || file != 8 {
            return Err("that FEN does not describe all 64 squares".to_string());
        }

        let turn = match turn {
            "w" => Colour::White,
            "b" => Colour::Black,
            other => return Err(format!("{other:?} is not a side to move")),
        };

        let mut rights = 0u8;
        if castling != "-" {
            for c in castling.chars() {
                match c {
                    'K' => rights |= WHITE_KING_SIDE,
                    'Q' => rights |= WHITE_QUEEN_SIDE,
                    'k' => rights |= BLACK_KING_SIDE,
                    'q' => rights |= BLACK_QUEEN_SIDE,
                    other => return Err(format!("{other:?} is not a castling right")),
                }
            }
        }

        let en_passant = if ep == "-" {
            None
        } else {
            Some(square_from_name(ep).ok_or_else(|| format!("{ep:?} is not a square"))?)
        };

        Ok(Position {
            squares,
            turn,
            castling: rights,
            en_passant,
            halfmove: half.parse().unwrap_or(0),
            fullmove: full.parse().unwrap_or(1).max(1),
        })
    }

    /// And back again, so a game can be written to the card and read off it.
    pub fn to_fen(&self) -> String {
        let mut s = String::with_capacity(80);
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                match self.at(rank * 8 + file) {
                    Some(p) => {
                        if empty > 0 {
                            let _ = write!(s, "{empty}");
                            empty = 0;
                        }
                        s.push(p.fen_char());
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                let _ = write!(s, "{empty}");
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(match self.turn {
            Colour::White => 'w',
            Colour::Black => 'b',
        });
        s.push(' ');
        if self.castling == 0 {
            s.push('-');
        } else {
            for (bit, c) in [
                (WHITE_KING_SIDE, 'K'),
                (WHITE_QUEEN_SIDE, 'Q'),
                (BLACK_KING_SIDE, 'k'),
                (BLACK_QUEEN_SIDE, 'q'),
            ] {
                if self.castling & bit != 0 {
                    s.push(c);
                }
            }
        }
        s.push(' ');
        match self.en_passant {
            Some(sq) => s.push_str(&square_name(sq)),
            None => s.push('-'),
        }
        let _ = write!(s, " {} {}", self.halfmove, self.fullmove);
        s
    }

    /// Where the king of one colour is.
    ///
    /// `None` is a position with no king on it, which no legal game reaches
    /// and which a hand-written FEN can. Everything that asks answers "not in
    /// check" for it rather than panicking, because a saved game that had lost
    /// a king would take the app down on open.
    pub fn king_of(&self, c: Colour) -> Option<u8> {
        (0..64).find(|&sq| self.at(sq) == Some(Piece { colour: c, kind: Kind::King }))
    }

    /// Is this square attacked by that colour?
    ///
    /// Asked of the square rather than of the piece on it, because castling
    /// asks it of two squares the king is not standing on yet.
    pub fn attacked(&self, sq: u8, by: Colour) -> bool {
        let (file, rank) = (sq as i32 % 8, sq as i32 / 8);

        // Pawns, and they are the one attacker whose direction is not
        // symmetric: a white pawn on e4 attacks d5 and f5, so a square is
        // attacked by a white pawn if there is one BELOW it.
        let pawn_rank = match by {
            Colour::White => rank - 1,
            Colour::Black => rank + 1,
        };
        for df in [-1, 1] {
            let f = file + df;
            if (0..8).contains(&f) && (0..8).contains(&pawn_rank) {
                let at = (pawn_rank * 8 + f) as u8;
                if self.at(at) == Some(Piece { colour: by, kind: Kind::Pawn }) {
                    return true;
                }
            }
        }

        for (df, dr) in KNIGHT_STEPS {
            let (f, r) = (file + df, rank + dr);
            if (0..8).contains(&f) && (0..8).contains(&r) {
                let at = (r * 8 + f) as u8;
                if self.at(at) == Some(Piece { colour: by, kind: Kind::Knight }) {
                    return true;
                }
            }
        }

        for (df, dr) in KING_STEPS {
            let (f, r) = (file + df, rank + dr);
            if (0..8).contains(&f) && (0..8).contains(&r) {
                let at = (r * 8 + f) as u8;
                if self.at(at) == Some(Piece { colour: by, kind: Kind::King }) {
                    return true;
                }
            }
        }

        for (steps, kinds) in [
            (ROOK_STEPS, [Kind::Rook, Kind::Queen]),
            (BISHOP_STEPS, [Kind::Bishop, Kind::Queen]),
        ] {
            for (df, dr) in steps {
                let (mut f, mut r) = (file + df, rank + dr);
                while (0..8).contains(&f) && (0..8).contains(&r) {
                    let at = (r * 8 + f) as u8;
                    if let Some(p) = self.at(at) {
                        if p.colour == by && kinds.contains(&p.kind) {
                            return true;
                        }
                        break;
                    }
                    f += df;
                    r += dr;
                }
            }
        }
        false
    }

    /// Is the side of this colour in check?
    pub fn in_check(&self, c: Colour) -> bool {
        match self.king_of(c) {
            Some(sq) => self.attacked(sq, c.other()),
            None => false,
        }
    }

    /// Every move the side to move may actually play.
    ///
    /// LEGAL AND NOT PSEUDO-LEGAL. The generator below produces the moves the
    /// pieces can make and this filters out the ones that leave the mover's own
    /// king attacked, which is the definition of the word and the one thing a
    /// board a finger taps must get right: a square offered that loses the
    /// king next move is worse than no square at all.
    ///
    /// Making a whole position per candidate is the slow way of doing it, and
    /// it is the right way here. This runs when a finger lands on a piece,
    /// perhaps forty times a game, on a board of at most a few dozen moves;
    /// the fast way is a pin table that has to be right in six places instead
    /// of one.
    pub fn legal_moves(&self) -> Vec<Move> {
        let mut out = Vec::with_capacity(48);
        for m in self.pseudo_legal_moves() {
            let after = self.make(m);
            if !after.in_check(self.turn) {
                out.push(m);
            }
        }
        out
    }

    /// The moves for one piece, which is what a tap on it asks for.
    pub fn legal_moves_from(&self, from: u8) -> Vec<Move> {
        self.legal_moves().into_iter().filter(|m| m.from == from).collect()
    }

    /// Is this a move the side to move may play?
    pub fn is_legal(&self, m: Move) -> bool {
        self.legal_moves().contains(&m)
    }

    /// Every move the pieces can make, before the king is looked at.
    fn pseudo_legal_moves(&self) -> Vec<Move> {
        let mut out = Vec::with_capacity(64);
        for sq in 0..64u8 {
            let Some(p) = self.at(sq) else { continue };
            if p.colour != self.turn {
                continue;
            }
            let (file, rank) = (sq as i32 % 8, sq as i32 / 8);
            match p.kind {
                Kind::Pawn => self.pawn_moves(sq, file, rank, p.colour, &mut out),
                Kind::Knight => {
                    for (df, dr) in KNIGHT_STEPS {
                        self.step(sq, file + df, rank + dr, p.colour, &mut out);
                    }
                }
                Kind::King => {
                    for (df, dr) in KING_STEPS {
                        self.step(sq, file + df, rank + dr, p.colour, &mut out);
                    }
                    self.castles(sq, p.colour, &mut out);
                }
                Kind::Bishop => self.slide(sq, file, rank, p.colour, &BISHOP_STEPS, &mut out),
                Kind::Rook => self.slide(sq, file, rank, p.colour, &ROOK_STEPS, &mut out),
                Kind::Queen => {
                    self.slide(sq, file, rank, p.colour, &BISHOP_STEPS, &mut out);
                    self.slide(sq, file, rank, p.colour, &ROOK_STEPS, &mut out);
                }
            }
        }
        out
    }

    /// One step, taken if the square is on the board and not one of ours.
    fn step(&self, from: u8, f: i32, r: i32, mine: Colour, out: &mut Vec<Move>) {
        if !(0..8).contains(&f) || !(0..8).contains(&r) {
            return;
        }
        let to = (r * 8 + f) as u8;
        match self.at(to) {
            Some(p) if p.colour == mine => {}
            _ => out.push(Move::plain(from, to)),
        }
    }

    /// A run of steps until something stops it.
    fn slide(
        &self,
        from: u8,
        file: i32,
        rank: i32,
        mine: Colour,
        steps: &[(i32, i32)],
        out: &mut Vec<Move>,
    ) {
        for &(df, dr) in steps {
            let (mut f, mut r) = (file + df, rank + dr);
            while (0..8).contains(&f) && (0..8).contains(&r) {
                let to = (r * 8 + f) as u8;
                match self.at(to) {
                    Some(p) => {
                        if p.colour != mine {
                            out.push(Move::plain(from, to));
                        }
                        break;
                    }
                    None => out.push(Move::plain(from, to)),
                }
                f += df;
                r += dr;
            }
        }
    }

    /// Pawns: the one piece whose move and whose capture are different shapes.
    fn pawn_moves(&self, from: u8, file: i32, rank: i32, mine: Colour, out: &mut Vec<Move>) {
        let dir = match mine {
            Colour::White => 1,
            Colour::Black => -1,
        };
        let last = match mine {
            Colour::White => 7,
            Colour::Black => 0,
        };
        let home = match mine {
            Colour::White => 1,
            Colour::Black => 6,
        };

        let push = |to_rank: i32, out: &mut Vec<Move>, sq: u8| {
            if to_rank == last {
                // ALL FOUR, and the knight is not a joke: underpromotion to a
                // knight is the one that mates, and a board that only ever
                // offered a queen would be a board that cannot play chess.
                for k in [Kind::Queen, Kind::Rook, Kind::Bishop, Kind::Knight] {
                    out.push(Move { from, to: sq, promotion: Some(k) });
                }
            } else {
                out.push(Move::plain(from, sq));
            }
        };

        let one = rank + dir;
        if (0..8).contains(&one) {
            let sq = (one * 8 + file) as u8;
            if self.at(sq).is_none() {
                push(one, out, sq);
                let two = rank + 2 * dir;
                if rank == home && (0..8).contains(&two) {
                    let sq2 = (two * 8 + file) as u8;
                    if self.at(sq2).is_none() {
                        out.push(Move::plain(from, sq2));
                    }
                }
            }
            for df in [-1, 1] {
                let f = file + df;
                if !(0..8).contains(&f) {
                    continue;
                }
                let sq = (one * 8 + f) as u8;
                let takes = match self.at(sq) {
                    Some(p) => p.colour != mine,
                    // En passant: the square is empty and the position says a
                    // pawn skipped over it on the last move.
                    None => self.en_passant == Some(sq),
                };
                if takes {
                    push(one, out, sq);
                }
            }
        }
    }

    /// Castling, and every one of the four conditions is here.
    ///
    /// The right is still held, the squares between are empty, the king is not
    /// in check, and neither the square it crosses nor the one it lands on is
    /// attacked. The last is the one a naive generator forgets, and it is the
    /// reason position 2 of the perft set exists.
    fn castles(&self, from: u8, mine: Colour, out: &mut Vec<Move>) {
        let (home, king_side, queen_side) = match mine {
            Colour::White => (4u8, WHITE_KING_SIDE, WHITE_QUEEN_SIDE),
            Colour::Black => (60u8, BLACK_KING_SIDE, BLACK_QUEEN_SIDE),
        };
        if from != home {
            return;
        }
        let them = mine.other();
        if self.attacked(home, them) {
            return;
        }
        if self.castling & king_side != 0
            && self.at(home + 1).is_none()
            && self.at(home + 2).is_none()
            && !self.attacked(home + 1, them)
            && !self.attacked(home + 2, them)
        {
            out.push(Move::plain(home, home + 2));
        }
        if self.castling & queen_side != 0
            && self.at(home - 1).is_none()
            && self.at(home - 2).is_none()
            // b1 and b8 must be empty for the rook to pass, and need not be
            // safe: the king never stands on them.
            && self.at(home - 3).is_none()
            && !self.attacked(home - 1, them)
            && !self.attacked(home - 2, them)
        {
            out.push(Move::plain(home, home - 2));
        }
    }

    /// Play a move and hand back the position it reaches.
    ///
    /// A NEW POSITION RATHER THAN A MUTATION, which is what makes undo a
    /// `Vec::pop` in `libra2-chess/src/chessgame.rs` and the legality filter above one
    /// line. A `Position` is 72 bytes and a game is a few hundred of them.
    ///
    /// It does not ask whether the move is legal. `legal_moves` is the one
    /// place that decides, everything that plays a move takes it from there,
    /// and a `make` that checked would be a second opinion.
    pub fn make(&self, m: Move) -> Position {
        let mut next = self.clone();
        let piece = match self.at(m.from) {
            Some(p) => p,
            // Nothing to move. The position comes back untouched with the turn
            // unchanged, which is the state a caller can see rather than a
            // panic in a game somebody is playing.
            None => return next,
        };
        let captured = self.at(m.to);

        next.put(m.from, None);
        next.put(m.to, Some(match m.promotion {
            Some(k) => Piece { colour: piece.colour, kind: k },
            None => piece,
        }));

        // En passant: the pawn that is taken is not on the square the taker
        // lands on, which is the whole trick of it.
        let mut took_en_passant = false;
        if piece.kind == Kind::Pawn && Some(m.to) == self.en_passant && captured.is_none() {
            let taken = match piece.colour {
                Colour::White => m.to - 8,
                Colour::Black => m.to + 8,
            };
            next.put(taken, None);
            took_en_passant = true;
        }

        // Castling: the king has already moved two squares, so the rook goes
        // with it.
        if piece.kind == Kind::King {
            let d = m.to as i32 - m.from as i32;
            if d == 2 {
                let rook = self.at(m.from + 3);
                next.put(m.from + 3, None);
                next.put(m.from + 1, rook);
            } else if d == -2 {
                let rook = self.at(m.from - 4);
                next.put(m.from - 4, None);
                next.put(m.from - 1, rook);
            }
        }

        // The right to castle, given up by moving the king or a rook, and by
        // having a rook TAKEN on its own corner, which is the half a naive
        // implementation misses.
        for (sq, bit) in [
            (0u8, WHITE_QUEEN_SIDE),
            (7, WHITE_KING_SIDE),
            (56, BLACK_QUEEN_SIDE),
            (63, BLACK_KING_SIDE),
        ] {
            if m.from == sq || m.to == sq {
                next.castling &= !bit;
            }
        }
        if piece.kind == Kind::King {
            next.castling &= match piece.colour {
                Colour::White => !(WHITE_KING_SIDE | WHITE_QUEEN_SIDE),
                Colour::Black => !(BLACK_KING_SIDE | BLACK_QUEEN_SIDE),
            };
        }

        // The square a pawn skipped over, offered to the other side for one
        // move only.
        next.en_passant = None;
        if piece.kind == Kind::Pawn {
            let d = m.to as i32 - m.from as i32;
            if d == 16 {
                next.en_passant = Some(m.from + 8);
            } else if d == -16 {
                next.en_passant = Some(m.from - 8);
            }
        }

        if piece.kind == Kind::Pawn || captured.is_some() || took_en_passant {
            next.halfmove = 0;
        } else {
            next.halfmove = self.halfmove.saturating_add(1);
        }
        if self.turn == Colour::Black {
            next.fullmove = self.fullmove.saturating_add(1);
        }
        next.turn = self.turn.other();
        next
    }

    /// Where the game stands.
    pub fn outcome(&self) -> Outcome {
        let moves = self.legal_moves();
        let check = self.in_check(self.turn);
        if moves.is_empty() {
            return if check { Outcome::Checkmate } else { Outcome::Stalemate };
        }
        if self.halfmove >= 100 {
            return Outcome::DrawnByFifty;
        }
        if self.is_dead_material() {
            return Outcome::DrawnByMaterial;
        }
        if check {
            Outcome::Check
        } else {
            Outcome::Playing
        }
    }

    /// Neither side has anything left to mate with.
    ///
    /// The three FIDE positions that cannot be won by any sequence of legal
    /// moves: king against king, king and bishop against king, king and
    /// knight against king. Two knights against a bare king is NOT one of
    /// them, because it can be mated, only not forced, and a board that
    /// declared that game drawn would be taking a win off somebody.
    fn is_dead_material(&self) -> bool {
        let mut minor = 0;
        for sq in 0..64u8 {
            match self.at(sq) {
                None => {}
                Some(Piece { kind: Kind::King, .. }) => {}
                Some(Piece { kind: Kind::Bishop, .. }) | Some(Piece { kind: Kind::Knight, .. }) => {
                    minor += 1
                }
                Some(_) => return false,
            }
        }
        minor <= 1
    }

    /// The move as a person writes it: `e4`, `Nxf3`, `O-O`, `e8=Q+`, `Qh7#`.
    ///
    /// STANDARD ALGEBRAIC, and it is worth having rather than the four
    /// coordinates the pipe carries. The list beside the board is the one
    /// place this app tells a reader what happened, and `Nf3` is what a reader
    /// who plays chess reads without being taught anything.
    ///
    /// Disambiguation is by file first, then rank, then both, which is the
    /// rule the notation itself has: `Nbd2` when two knights can reach d2 from
    /// different files, `N1d2` when they are on one file, `Nb1d2` when neither
    /// alone is enough. That last case wants three queens and does happen.
    pub fn describe(&self, m: Move) -> String {
        let Some(piece) = self.at(m.from) else {
            return m.coordinates();
        };
        let after = self.make(m);

        let suffix = match after.outcome() {
            Outcome::Checkmate => "#",
            Outcome::Check => "+",
            _ => "",
        };

        if piece.kind == Kind::King {
            let d = m.to as i32 - m.from as i32;
            if d == 2 {
                return format!("O-O{suffix}");
            }
            if d == -2 {
                return format!("O-O-O{suffix}");
            }
        }

        let takes = self.at(m.to).is_some()
            || (piece.kind == Kind::Pawn && Some(m.to) == self.en_passant);

        let mut s = String::with_capacity(8);
        if piece.kind == Kind::Pawn {
            if takes {
                s.push(square_name(m.from).as_bytes()[0] as char);
                s.push('x');
            }
        } else {
            s.push_str(piece.kind.letter());
            // Everything else of this kind and colour that could also go
            // there. The move itself is excluded, so an empty list needs no
            // disambiguation at all.
            let rivals: Vec<Move> = self
                .legal_moves()
                .into_iter()
                .filter(|o| {
                    o.to == m.to
                        && o.from != m.from
                        && self.at(o.from).map(|p| p.kind) == Some(piece.kind)
                })
                .collect();
            if !rivals.is_empty() {
                let my_file = m.from % 8;
                let my_rank = m.from / 8;
                let file_is_enough = rivals.iter().all(|o| o.from % 8 != my_file);
                let rank_is_enough = rivals.iter().all(|o| o.from / 8 != my_rank);
                if file_is_enough {
                    s.push((b'a' + my_file) as char);
                } else if rank_is_enough {
                    s.push((b'1' + my_rank) as char);
                } else {
                    s.push_str(&square_name(m.from));
                }
            }
            if takes {
                s.push('x');
            }
        }
        s.push_str(&square_name(m.to));
        if let Some(k) = m.promotion {
            s.push('=');
            s.push_str(k.letter());
        }
        s.push_str(suffix);
        s
    }
}

const KNIGHT_STEPS: [(i32, i32); 8] =
    [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const KING_STEPS: [(i32, i32); 8] =
    [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];
const ROOK_STEPS: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];
const BISHOP_STEPS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, -1), (-1, 1)];

/// The count of leaf nodes at a fixed depth, which is the whole proof.
///
/// Public because `libra2-hittest/src/main.rs` runs one of these against the same
/// generator the app taps, and because a number this important should be
/// reachable from outside the test module that checks it.
pub fn perft(p: &Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = p.legal_moves();
    if depth == 1 {
        return moves.len() as u64;
    }
    moves.iter().map(|&m| perft(&p.make(m), depth - 1)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The five positions the chess programming community settled on, with the
    /// published counts. Each breaks a different naive generator, which is why
    /// there are five and not one.
    ///
    /// 1. The start. Everything ordinary.
    /// 2. Kiwipete. Castling both ways for both sides, with squares attacked
    ///    across the king's path.
    /// 3. A rook endgame full of en passant, including the one where taking
    ///    en passant would expose the king along the rank.
    /// 4. Promotions under check, from both sides.
    /// 5. A position whose move counts catch a generator that has castling
    ///    rights wrong after a rook is captured on its corner.
    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    const KIWIPETE: &str =
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
    const ROOKS: &str = "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1";
    const PROMOTIONS: &str =
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1";
    const CORNERS: &str = "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8";

    fn at(fen: &str) -> Position {
        Position::from_fen(fen).expect(fen)
    }

    #[test]
    fn perft_from_the_start() {
        let p = Position::start();
        assert_eq!(perft(&p, 1), 20);
        assert_eq!(perft(&p, 2), 400);
        assert_eq!(perft(&p, 3), 8_902);
        assert_eq!(perft(&p, 4), 197_281);
    }

    #[test]
    fn perft_kiwipete_which_is_the_castling_position() {
        let p = at(KIWIPETE);
        assert_eq!(perft(&p, 1), 48);
        assert_eq!(perft(&p, 2), 2_039);
        assert_eq!(perft(&p, 3), 97_862);
    }

    #[test]
    fn perft_the_rook_endgame_which_is_the_en_passant_position() {
        let p = at(ROOKS);
        assert_eq!(perft(&p, 1), 14);
        assert_eq!(perft(&p, 2), 191);
        assert_eq!(perft(&p, 3), 2_812);
        assert_eq!(perft(&p, 4), 43_238);
    }

    #[test]
    fn perft_the_promotion_position() {
        let p = at(PROMOTIONS);
        assert_eq!(perft(&p, 1), 6);
        assert_eq!(perft(&p, 2), 264);
        assert_eq!(perft(&p, 3), 9_467);
    }

    #[test]
    fn perft_the_position_that_catches_a_rook_taken_on_its_corner() {
        let p = at(CORNERS);
        assert_eq!(perft(&p, 1), 44);
        assert_eq!(perft(&p, 2), 1_486);
        assert_eq!(perft(&p, 3), 62_379);
    }

    #[test]
    fn a_fen_survives_a_round_trip() {
        for fen in [START, KIWIPETE, ROOKS, PROMOTIONS, CORNERS] {
            assert_eq!(at(fen).to_fen(), fen, "{fen}");
        }
    }

    #[test]
    fn a_fen_that_is_not_one_is_refused_in_a_sentence() {
        for (bad, word) in [
            ("", "nothing in it"),
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP w KQkq - 0 1", "all 64 squares"),
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR x KQkq - 0 1", "side to move"),
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKZNR w KQkq - 0 1", "not a piece"),
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQxq - 0 1", "castling right"),
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq z9 0 1", "not a square"),
        ] {
            let e = Position::from_fen(bad).expect_err(bad);
            assert!(e.contains(word), "{bad:?} said {e:?}, wanted {word:?}");
        }
    }

    #[test]
    fn the_squares_are_numbered_the_way_every_reader_of_them_agrees() {
        assert_eq!(square_name(0), "a1");
        assert_eq!(square_name(7), "h1");
        assert_eq!(square_name(56), "a8");
        assert_eq!(square_name(63), "h8");
        for sq in 0..64u8 {
            assert_eq!(square_from_name(&square_name(sq)), Some(sq));
        }
        assert_eq!(square_from_name("i1"), None);
        assert_eq!(square_from_name("a9"), None);
        assert_eq!(square_from_name("a"), None);
    }

    #[test]
    fn a_move_survives_the_pipes_own_spelling() {
        for m in [
            Move::plain(12, 28),
            Move { from: 52, to: 60, promotion: Some(Kind::Queen) },
            Move { from: 52, to: 60, promotion: Some(Kind::Knight) },
        ] {
            assert_eq!(Move::from_coordinates(&m.coordinates()), Some(m), "{m:?}");
        }
        assert_eq!(Move::from_coordinates("e2e4"), Some(Move::plain(12, 28)));
        assert_eq!(Move::from_coordinates("Illegal"), None);
        assert_eq!(Move::from_coordinates("e2e"), None);
        // A pawn cannot become a pawn or a king, whatever the engine said.
        assert_eq!(Move::from_coordinates("e7e8p"), None);
        assert_eq!(Move::from_coordinates("e7e8k"), None);
    }

    #[test]
    fn castling_moves_the_rook_and_gives_up_the_right() {
        let p = at("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        let short = Move::plain(4, 6);
        assert!(p.is_legal(short));
        let after = p.make(short);
        assert_eq!(after.at(6), Some(Piece { colour: Colour::White, kind: Kind::King }));
        assert_eq!(after.at(5), Some(Piece { colour: Colour::White, kind: Kind::Rook }));
        assert_eq!(after.at(7), None);
        assert_eq!(after.castling & (WHITE_KING_SIDE | WHITE_QUEEN_SIDE), 0);
        assert_ne!(after.castling & (BLACK_KING_SIDE | BLACK_QUEEN_SIDE), 0);

        let long = Move::plain(4, 2);
        let after = p.make(long);
        assert_eq!(after.at(2), Some(Piece { colour: Colour::White, kind: Kind::King }));
        assert_eq!(after.at(3), Some(Piece { colour: Colour::White, kind: Kind::Rook }));
        assert_eq!(after.at(0), None);
    }

    #[test]
    fn a_king_may_not_castle_out_of_through_or_into_check() {
        // A rook on e8 has the king in check: no castling at all.
        let p = at("4r3/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        assert!(!p.is_legal(Move::plain(4, 6)));
        assert!(!p.is_legal(Move::plain(4, 2)));
        // A rook on f8 attacks the square it would cross going short.
        let p = at("5r2/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        assert!(!p.is_legal(Move::plain(4, 6)));
        assert!(p.is_legal(Move::plain(4, 2)));
        // A rook on g8 attacks the square it would land on.
        let p = at("6r1/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        assert!(!p.is_legal(Move::plain(4, 6)));
        // And b1 attacked stops nothing, because the king never stands there.
        let p = at("1r6/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        assert!(p.is_legal(Move::plain(4, 2)));
    }

    #[test]
    fn taking_a_rook_on_its_corner_takes_the_right_with_it() {
        let p = at("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        // Ra1xa8 takes the rook and the black queen-side right with it.
        let after = p.make(Move::plain(0, 56));
        assert_eq!(after.castling & BLACK_QUEEN_SIDE, 0);
        assert_ne!(after.castling & BLACK_KING_SIDE, 0);
        // And the mover gave up its own by moving its rook.
        assert_eq!(after.castling & WHITE_QUEEN_SIDE, 0);
    }

    #[test]
    fn en_passant_takes_a_pawn_that_is_not_on_the_square_it_lands_on() {
        let p = at("8/8/8/3pP3/8/8/8/4K2k w - d6 0 1");
        let take = Move::plain(36, 43);
        assert!(p.is_legal(take), "{:?}", p.legal_moves());
        let after = p.make(take);
        assert_eq!(after.at(43), Some(Piece { colour: Colour::White, kind: Kind::Pawn }));
        assert_eq!(after.at(35), None, "the pawn on d5 is the one that was taken");
        assert_eq!(after.halfmove, 0);
    }

    #[test]
    fn the_offer_of_en_passant_lasts_one_move() {
        let p = at("8/3p4/8/4P3/8/8/8/4K2k b - - 0 1");
        let after = p.make(Move::plain(51, 35));
        assert_eq!(after.en_passant, Some(43));
        // Any other move and the offer is gone.
        let then = after.make(Move::plain(4, 12));
        assert_eq!(then.en_passant, None);
    }

    #[test]
    fn a_pawn_on_the_last_rank_may_become_any_of_four() {
        let p = at("8/4P3/8/8/8/8/8/4K2k w - - 0 1");
        let mut becomes: Vec<Kind> =
            p.legal_moves().into_iter().filter_map(|m| m.promotion).collect();
        becomes.sort_by_key(|k| k.fen_char());
        becomes.dedup();
        assert_eq!(becomes.len(), 4);
        assert!(becomes.contains(&Kind::Knight), "underpromotion is a move");
        assert!(becomes.contains(&Kind::Queen));
    }

    #[test]
    fn a_move_that_leaves_the_king_in_check_is_not_offered() {
        // The bishop on a5 pins the knight on c3 to the king on e1.
        let p = at("4k3/8/8/b7/8/2N5/8/4K3 w - - 0 1");
        assert!(
            p.legal_moves_from(18).is_empty(),
            "a pinned knight has no moves: {:?}",
            p.legal_moves_from(18)
        );
    }

    #[test]
    fn checkmate_stalemate_and_a_game_still_going() {
        // Fool's mate.
        let mate = at("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3");
        assert_eq!(mate.outcome(), Outcome::Checkmate);
        assert!(mate.outcome().is_over());

        // The classic stalemate: black to move, no move, not in check.
        let still = at("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
        assert_eq!(still.outcome(), Outcome::Stalemate);

        let going = Position::start();
        assert_eq!(going.outcome(), Outcome::Playing);
        assert!(!going.outcome().is_over());

        // A check with four squares to walk out of, which is check and not
        // mate. The queen's line is h4-g3-f2-e1 and nothing else of hers
        // touches d1, d2, e2 or f1.
        let checked = at("4k3/8/8/8/7q/8/8/4K3 w - - 0 1");
        assert_eq!(checked.outcome(), Outcome::Check);
        assert!(!checked.outcome().is_over());
        assert_eq!(checked.legal_moves().len(), 4);
    }

    #[test]
    fn the_drawn_endings_are_the_ones_that_cannot_be_won() {
        assert_eq!(at("4k3/8/8/8/8/8/8/4K3 w - - 0 1").outcome(), Outcome::DrawnByMaterial);
        assert_eq!(at("4k3/8/8/8/8/8/8/4KB2 w - - 0 1").outcome(), Outcome::DrawnByMaterial);
        assert_eq!(at("4k3/8/8/8/8/8/8/4KN2 w - - 0 1").outcome(), Outcome::DrawnByMaterial);
        // Two knights CAN mate, only not by force, so it is not a draw here.
        assert_eq!(at("4k3/8/8/8/8/8/8/3NKN2 w - - 0 1").outcome(), Outcome::Playing);
        // A pawn is enough to win with.
        assert_eq!(at("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1").outcome(), Outcome::Playing);
    }

    #[test]
    fn a_hundred_plies_without_a_pawn_or_a_capture_is_a_draw() {
        let p = at("4k3/8/8/8/8/8/R7/4K3 w - - 99 60");
        assert_eq!(p.outcome(), Outcome::Playing, "99 is not yet 100");
        let after = p.make(Move::plain(8, 9));
        assert_eq!(after.halfmove, 100);
        assert_eq!(after.outcome(), Outcome::DrawnByFifty);
        // And a pawn move puts the counter back to nothing.
        let p = at("4k3/8/8/8/8/8/P7/4K3 w - - 99 60");
        assert_eq!(p.make(Move::plain(8, 16)).halfmove, 0);
    }

    #[test]
    fn a_move_is_written_the_way_a_reader_writes_one() {
        let p = Position::start();
        assert_eq!(p.describe(Move::plain(12, 28)), "e4");
        assert_eq!(p.describe(Move::plain(6, 21)), "Nf3");

        // A capture by a piece and by a pawn.
        let p = at("rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2");
        assert_eq!(p.describe(Move::plain(28, 35)), "exd5");
        let p = at("rnbqkb1r/pppppppp/5n2/8/8/5N2/PPPPPPPP/RNBQKB1R w KQkq - 4 3");
        assert_eq!(p.describe(Move::plain(21, 36)), "Ne5");

        // Castling, both ways.
        let p = at("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        assert_eq!(p.describe(Move::plain(4, 6)), "O-O");
        assert_eq!(p.describe(Move::plain(4, 2)), "O-O-O");

        // Promotion, with and without the check it gives.
        let p = at("8/4P3/8/8/8/8/8/4K2k w - - 0 1");
        assert_eq!(p.describe(Move { from: 52, to: 60, promotion: Some(Kind::Queen) }), "e8=Q");
        assert_eq!(p.describe(Move { from: 52, to: 60, promotion: Some(Kind::Knight) }), "e8=N");

        // Check and mate get their own marks. The king on g6 is what makes
        // Qh7 mate rather than a queen the king takes.
        let p = at("7k/5Q2/6K1/8/8/8/8/8 w - - 0 1");
        assert_eq!(p.describe(Move::plain(53, 55)), "Qh7#");
        let p = at("7k/8/8/8/8/8/8/Q5K1 w - - 0 1");
        assert_eq!(p.describe(Move::plain(0, 7)), "Qh1+");
    }

    #[test]
    fn two_pieces_that_could_both_go_there_are_told_apart() {
        // On two files, so the file tells them apart: knights on b1 and f3
        // both reach d2.
        let p = at("4k3/8/8/8/8/5N2/8/1N2K3 w - - 0 1");
        assert_eq!(p.describe(Move::plain(1, 11)), "Nbd2");
        assert_eq!(p.describe(Move::plain(21, 11)), "Nfd2");

        // On ONE file, so the rank has to: knights on a1 and a3 both reach c2.
        let p = at("4k3/8/8/8/8/N7/8/N3K3 w - - 0 1");
        assert_eq!(p.describe(Move::plain(0, 10)), "N1c2");
        assert_eq!(p.describe(Move::plain(16, 10)), "N3c2");

        // Three queens, where neither the file nor the rank is enough alone:
        // a1, a4 and d1 all reach d4, so a4 shares the mover's file and d1
        // shares its rank and the whole square has to be written. The black
        // king is on h1, off every line all three queens already hold.
        let p = at("8/8/8/8/Q7/8/8/Q2QK2k w - - 0 1");
        assert_eq!(p.describe(Move::plain(0, 27)), "Qa1d4");
        // And a lone piece needs nothing at all.
        let p = at("4k3/8/8/8/8/8/8/Q3K3 w - - 0 1");
        assert_eq!(p.describe(Move::plain(0, 7)), "Qh1");
    }

    #[test]
    fn the_glyphs_are_the_twelve_the_ui_bakes_and_no_others() {
        let mut seen = String::new();
        for colour in [Colour::White, Colour::Black] {
            for kind in
                [Kind::King, Kind::Queen, Kind::Rook, Kind::Bishop, Kind::Knight, Kind::Pawn]
            {
                let g = Piece { colour, kind }.glyph();
                assert!(
                    PIECE_GLYPHS.contains(g),
                    "{colour:?} {kind:?} draws {g:?}, which ui/chess.slint does not bake"
                );
                assert!(!seen.contains(g), "{g:?} is drawn by two different pieces");
                seen.push(g);
            }
        }
        assert_eq!(seen.chars().count(), 12);
        assert_eq!(PIECE_GLYPHS.chars().count(), 12);
    }

    #[test]
    fn a_position_with_no_king_on_it_does_not_take_the_app_down() {
        // Nothing legal reaches this and a hand-written FEN does. It must
        // answer rather than panic, because it arrives from a file on a card.
        let p = at("8/8/8/8/8/8/8/R7 w - - 0 1");
        assert_eq!(p.king_of(Colour::White), None);
        assert!(!p.in_check(Colour::White));
        assert!(!p.legal_moves().is_empty());
    }

    #[test]
    fn making_a_move_from_an_empty_square_changes_nothing() {
        let p = Position::start();
        let after = p.make(Move::plain(35, 36));
        assert_eq!(after, p);
    }

    #[test]
    fn the_full_move_number_climbs_after_black_and_never_after_white() {
        let p = Position::start();
        let after_white = p.make(Move::plain(12, 28));
        assert_eq!(after_white.fullmove, 1);
        let after_black = after_white.make(Move::plain(52, 36));
        assert_eq!(after_black.fullmove, 2);
    }

    #[test]
    fn every_legal_move_is_one_the_pieces_could_have_made() {
        // The property under the whole generator: legality is a filter over
        // the pieces' own moves and never adds one.
        for fen in [START, KIWIPETE, ROOKS, PROMOTIONS, CORNERS] {
            let p = at(fen);
            let pseudo = p.pseudo_legal_moves();
            for m in p.legal_moves() {
                assert!(pseudo.contains(&m), "{fen}: {m:?} is not a move any piece makes");
            }
        }
    }

    #[test]
    fn no_legal_move_leaves_the_mover_in_check() {
        for fen in [START, KIWIPETE, ROOKS, PROMOTIONS, CORNERS] {
            let p = at(fen);
            for m in p.legal_moves() {
                let after = p.make(m);
                assert!(
                    !after.in_check(p.turn),
                    "{fen}: {} leaves {:?} in check",
                    m.coordinates(),
                    p.turn
                );
            }
        }
    }
}
