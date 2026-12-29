//! Classic Klondike rules and a bounded, validated saved game. No UI dependencies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card(pub u8);
impl Card {
    pub fn rank(self) -> u8 { self.0 % 13 + 1 }
    pub fn suit(self) -> usize { (self.0 / 13) as usize }
    pub fn red(self) -> bool { matches!(self.suit(), 1 | 2) }
    pub fn label(self) -> String {
        match self.rank() { 1 => "A".into(), 11 => "J".into(), 12 => "Q".into(), 13 => "K".into(), n => n.to_string() }
    }
    pub fn glyph(self) -> &'static str { ["♠", "♡", "♢", "♣"][self.suit()] }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place { Stock, Waste, Foundation(usize), Tableau(usize, usize) }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub stock: Vec<Card>, pub waste: Vec<Card>, pub foundations: [Vec<Card>; 4],
    pub columns: [Vec<Card>; 7], pub hidden: [usize; 7], pub moves: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub board: Board, pub draw: usize, pub wins: u64, pub credited: bool,
    pub seed: u64, pub history: Vec<Board>,
}
impl Board {
    pub fn won(&self) -> bool { self.foundations.iter().all(|p| p.len() == 13) }
    pub fn card(&self, p: Place) -> Option<Card> {
        match p {
            Place::Waste => self.waste.last().copied(),
            Place::Foundation(i) => self.foundations.get(i)?.last().copied(),
            Place::Tableau(i, j) => if j >= *self.hidden.get(i)? { self.columns.get(i)?.get(j).copied() } else { None },
            Place::Stock => None,
        }
    }
    fn run(&self, p: Place) -> Option<Vec<Card>> {
        let first = self.card(p)?;
        match p {
            Place::Tableau(i,j) => {
                let run = self.columns[i][j..].to_vec();
                if run.windows(2).all(|w| stacks(w[1], w[0])) { Some(run) } else { None }
            }
            _ => Some(vec![first]),
        }
    }
    pub fn can_move(&self, from: Place, to: Place) -> bool {
        if from == to || self.won() { return false; }
        let Some(run) = self.run(from) else { return false; };
        match to {
            Place::Tableau(i, _) if i < 7 => {
                if matches!(from, Place::Tableau(j, _) if i == j) { return false; }
                self.columns[i].last().map(|c| stacks(run[0], *c)).unwrap_or(run[0].rank() == 13)
            }
            Place::Foundation(i) if i < 4 => run.len() == 1 && run[0].suit() == i
                && run[0].rank() as usize == self.foundations[i].len() + 1,
            _ => false,
        }
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        let mut seen = [false; 52];
        for pile in std::iter::once(&self.stock).chain(std::iter::once(&self.waste)).chain(self.foundations.iter()).chain(self.columns.iter()) {
            for c in pile { if c.0 >= 52 || seen[c.0 as usize] { return Err("duplicate or invalid card"); } seen[c.0 as usize] = true; }
        }
        if seen.contains(&false) { return Err("missing cards"); }
        for (i, pile) in self.foundations.iter().enumerate() {
            if pile.iter().enumerate().any(|(n,c)| c.suit() != i || c.rank() as usize != n+1) { return Err("invalid foundation"); }
        }
        for (i, pile) in self.columns.iter().enumerate() {
            let hidden = self.hidden[i];
            if hidden > i || (pile.is_empty() && hidden != 0) || (!pile.is_empty() && hidden >= pile.len()) { return Err("invalid hidden cards"); }
            if !pile[hidden..].windows(2).all(|w| stacks(w[1],w[0])) { return Err("invalid tableau"); }
        }
        Ok(())
    }
    fn encode(&self) -> String {
        let mut fields = vec![self.moves.to_string(), self.hidden.iter().map(usize::to_string).collect::<Vec<_>>().join(",")];
        for pile in std::iter::once(&self.stock).chain(std::iter::once(&self.waste)).chain(self.foundations.iter()).chain(self.columns.iter()) {
            fields.push(if pile.is_empty() { "-".into() } else { pile.iter().map(|c| c.0.to_string()).collect::<Vec<_>>().join(",") });
        }
        fields.join(" ")
    }
    fn decode(line: &str) -> Result<Self, &'static str> {
        let f: Vec<_> = line.split_whitespace().collect();
        if f.len() != 15 { return Err("invalid board fields"); }
        let moves = f[0].parse().map_err(|_| "invalid move count")?;
        let h: Vec<usize> = f[1].split(',').map(|s| s.parse().map_err(|_| "invalid hidden count")).collect::<Result<_,_>>()?;
        let hidden = h.try_into().map_err(|_| "invalid hidden count")?;
        let mut piles = Vec::new();
        for s in &f[2..] {
            let pile = if *s == "-" { vec![] } else { s.split(',').map(|n| n.parse::<u8>().map(Card).map_err(|_| "invalid card")).collect::<Result<Vec<_>,_>>()? };
            if pile.len() > 52 { return Err("oversized pile"); } piles.push(pile);
        }
        let b = Self { stock:piles[0].clone(), waste:piles[1].clone(), foundations:std::array::from_fn(|i| piles[i+2].clone()), columns:std::array::from_fn(|i| piles[i+6].clone()), hidden, moves };
        b.validate()?; Ok(b)
    }
}
fn stacks(moving: Card, onto: Card) -> bool { moving.red() != onto.red() && moving.rank() + 1 == onto.rank() }
impl Game {
    pub fn new(seed: u64, draw: usize, wins: u64) -> Self {
        let mut deck: Vec<_> = (0..52).map(Card).collect(); let mut rng = seed.max(1);
        for i in (1..52).rev() { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; deck.swap(i, (rng % (i as u64 + 1)) as usize); }
        let mut columns: [Vec<Card>;7] = Default::default();
        // Deal in rows, turning up only the final card in each column.
        for row in 0..7 { for col in row..7 { columns[col].push(deck.pop().unwrap()); } }
        Self { board:Board { stock:deck, waste:vec![], foundations:Default::default(), columns, hidden:[0,1,2,3,4,5,6], moves:0 }, draw:if draw == 3 {3} else {1}, wins, credited:false, seed, history:vec![] }
    }
    fn remember(&mut self) {
        if self.history.len() == 128 { self.history.remove(0); }
        self.history.push(self.board.clone()); self.board.moves = self.board.moves.saturating_add(1);
    }
    pub fn draw_stock(&mut self) -> bool {
        if self.board.won() || (self.board.stock.is_empty() && self.board.waste.is_empty()) { return false; }
        self.remember();
        if self.board.stock.is_empty() { while let Some(c) = self.board.waste.pop() { self.board.stock.push(c); } }
        else { for _ in 0..self.draw { if let Some(c) = self.board.stock.pop() { self.board.waste.push(c); } } }
        true
    }
    pub fn move_cards(&mut self, from: Place, to: Place) -> bool {
        if !self.board.can_move(from,to) { return false; }
        self.remember();
        let cards = match from {
            Place::Waste => vec![self.board.waste.pop().unwrap()],
            Place::Foundation(i) => vec![self.board.foundations[i].pop().unwrap()],
            Place::Tableau(i,j) => {
                let cards = self.board.columns[i].split_off(j);
                self.board.hidden[i] = self.board.hidden[i].min(self.board.columns[i].len().saturating_sub(1)); cards
            }
            Place::Stock => unreachable!(),
        };
        match to { Place::Foundation(i) => self.board.foundations[i].extend(cards), Place::Tableau(i,_) => self.board.columns[i].extend(cards), _ => unreachable!() }
        if self.board.won() && !self.credited { self.wins = self.wins.saturating_add(1); self.credited = true; }
        true
    }
    /// One deliberate tap moves one eligible top card. No speculative auto-play.
    pub fn auto_foundation(&mut self, suit: usize) -> bool {
        if suit >= 4 { return false; }
        let sources = std::iter::once(Place::Waste).chain((0..7).filter_map(|i| self.board.columns[i].len().checked_sub(1).map(|j| Place::Tableau(i,j)))).collect::<Vec<_>>();
        for from in sources { if self.move_cards(from,Place::Foundation(suit)) { return true; } } false
    }
    pub fn undo(&mut self) -> bool { if let Some(b) = self.history.pop() { self.board = b; true } else { false } }
    pub fn save(&self) -> String {
        let mut s = format!("solitaire 1 {} {} {} {} {}\n{}\n", self.draw, self.wins, u8::from(self.credited), self.seed, self.history.len(), self.board.encode());
        for b in &self.history { s.push_str(&b.encode()); s.push('\n'); } s
    }
    pub fn load(s: &str) -> Result<Self, &'static str> {
        if s.len() > 65536 { return Err("save too large"); }
        let mut lines = s.lines(); let f: Vec<_> = lines.next().ok_or("missing header")?.split_whitespace().collect();
        if f.len()!=7 || f[0]!="solitaire" || f[1]!="1" { return Err("unknown save version"); }
        let draw = f[2].parse().map_err(|_| "invalid draw")?; if draw != 1 && draw != 3 { return Err("invalid draw"); }
        let wins = f[3].parse().map_err(|_| "invalid wins")?;
        let credited = match f[4] { "0" => false, "1" => true, _ => return Err("invalid credit") };
        let seed = f[5].parse().map_err(|_| "invalid seed")?;
        let count: usize = f[6].parse().map_err(|_| "invalid undo count")?; if count > 128 { return Err("too much history"); }
        let board = Board::decode(lines.next().ok_or("missing board")?)?;
        if (board.won() && !credited) || (credited && wins == 0) { return Err("invalid win credit"); }
        let mut history = Vec::new();
        for _ in 0..count { history.push(Board::decode(lines.next().ok_or("missing undo")?)?); }
        if lines.next().is_some() { return Err("extra save data"); }
        Ok(Self {board,draw,wins,credited,seed,history})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn position(columns: [Vec<Card>;7], foundations:[Vec<Card>;4], waste:Vec<Card>) -> Game {
        let mut g = Game::new(1,1,0); g.board.columns=columns; g.board.hidden=[0;7];g.board.foundations=foundations;g.board.waste=waste;
        let used = g.board.columns.iter().chain(g.board.foundations.iter()).flatten().chain(g.board.waste.iter()).copied().collect::<Vec<_>>();
        g.board.stock=(0..52).map(Card).filter(|c|!used.contains(c)).collect();g
    }
    #[test] fn seeded_deals_are_complete_and_repeatable() {
        for seed in 0..1000 { let g=Game::new(seed,1,0);g.board.validate().unwrap();assert_eq!(g,Game::new(seed,1,0));assert_eq!(g.board.stock.len(),24);for i in 0..7 {assert_eq!(g.board.columns[i].len(),i+1);} }
        assert_ne!(Game::new(1,1,0).board,Game::new(2,1,0).board);
    }
    #[test] fn draw_three_recycles_in_the_original_order_and_undoes() {
        for draw in [1,3] {let mut g=Game::new(7,draw,0);let before=g.clone();let stock=g.board.stock.clone();g.draw_stock();assert_eq!(g.board.waste.len(),draw);assert_eq!(g.board.waste.last(),stock.get(24-draw));g.undo();assert_eq!(g,before);
            while !g.board.stock.is_empty(){g.draw_stock();}g.draw_stock();assert_eq!(g.board.stock,stock);assert!(g.board.waste.is_empty());}
    }
    #[test] fn tableau_legality_checks_every_rank_and_colour() {
        for a in 0..52 {for b in 0..52 {let a=Card(a);let b=Card(b);assert_eq!(stacks(a,b),a.red()!=b.red()&&a.rank()+1==b.rank());}}
        let mut cols:[Vec<Card>;7]=Default::default();cols[0]=vec![Card(12),Card(24),Card(10)];cols[1]=vec![Card(25)];
        let mut g=position(cols,Default::default(),vec![]);let before=g.clone();assert!(!g.move_cards(Place::Tableau(0,0),Place::Tableau(1,0)));assert_eq!(g,before);
        assert!(g.move_cards(Place::Tableau(0,0),Place::Tableau(2,0)));assert_eq!(g.board.columns[2].len(),3);g.undo();assert_eq!(g,before);
    }
    #[test] fn foundations_require_matching_suit_and_next_rank() {
        let mut g=position(Default::default(),Default::default(),vec![Card(0)]);
        assert!(!g.move_cards(Place::Waste,Place::Foundation(1)));assert!(g.auto_foundation(0));assert_eq!(g.board.foundations[0],vec![Card(0)]);
        assert!(!g.move_cards(Place::Foundation(0),Place::Tableau(0,0)));assert!(!g.auto_foundation(4));
    }
    #[test] fn flipping_and_undo_restore_hidden_card() {
        let mut cols:[Vec<Card>;7]=Default::default();cols[1]=vec![Card(8),Card(0)];let mut g=position(cols,Default::default(),vec![]);g.board.hidden[1]=1;g.board.validate().unwrap();let before=g.clone();
        assert!(!g.move_cards(Place::Tableau(1,0),Place::Tableau(3,0)));assert!(g.auto_foundation(0));assert_eq!(g.board.hidden[1],0);g.undo();assert_eq!(g,before);
    }
    #[test] fn win_is_counted_once_even_after_undo_and_reload() {
        let f=std::array::from_fn(|s| (0..if s==3{12}else{13}).map(|r|Card(s as u8*13+r)).collect());
        let mut g=position(Default::default(),f,vec![Card(51)]);assert!(!g.board.won());assert!(g.auto_foundation(3));assert!(g.board.won());assert_eq!(g.wins,1);assert!(!g.draw_stock());
        assert!(g.undo());g=Game::load(&g.save()).unwrap();assert!(g.auto_foundation(3));assert_eq!(g.wins,1);
    }
    #[test] fn saves_validate_cards_and_preserve_history() {
        let mut g=Game::new(42,3,9);for _ in 0..140{g.draw_stock();}assert_eq!(g.history.len(),128);assert_eq!(Game::load(&g.save()).unwrap(),g);
        for bad in [g.save().replacen("solitaire 1","solitaire 2",1),g.save()+"extra\n","x".repeat(65537)] {assert!(Game::load(&bad).is_err());}
        let mut bad=g.clone();bad.board.stock.push(Card(99));assert!(Game::load(&bad.save()).is_err());
        let mut bad=g.clone();bad.board.hidden[0]=8;assert!(Game::load(&bad.save()).is_err());
    }
    #[test] fn partial_last_draw_and_illegal_moves_do_not_change_state() {
        let mut g=Game::new(1,3,0);g.board.waste.extend(g.board.stock.drain(..22));let before=g.clone();assert!(!g.move_cards(Place::Stock,Place::Foundation(0)));assert_eq!(g,before);
        assert!(g.draw_stock());assert_eq!(g.board.waste.len(),24);assert!(g.board.stock.is_empty());g.board.validate().unwrap();
    }
}
