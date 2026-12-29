//! Classic Minesweeper rules and a validated, versioned saved board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level { Small, Medium, Large }
impl Level {
    pub fn dims(self) -> (usize, usize, usize) { match self { Self::Small => (9,9,10), Self::Medium => (16,16,40), Self::Large => (30,16,99) } }
    pub fn index(self) -> i32 { match self {Self::Small=>0,Self::Medium=>1,Self::Large=>2} }
    pub fn from_index(i:i32)->Option<Self>{match i {0=>Some(Self::Small),1=>Some(Self::Medium),2=>Some(Self::Large),_=>None}}
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell { pub mine: bool, pub open: bool, pub flag: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Ready, Playing, Won, Lost }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game { pub level:Level, pub cells:Vec<Cell>, pub seconds:u64, seed:u64, placed:bool }
impl Game {
    pub fn new(level:Level,seed:u64)->Self{let(w,h,_)=level.dims();Self{level,cells:vec![Cell::default();w*h],seconds:0,seed,placed:false}}
    pub fn neighbours(&self,i:usize)->Vec<usize>{
        let(w,h,_)=self.level.dims(); if i>=w*h{return vec![]}
        let(x,y)=(i%w,i/w); let mut out=Vec::with_capacity(8);
        for yy in y.saturating_sub(1)..=(y+1).min(h-1){for xx in x.saturating_sub(1)..=(x+1).min(w-1){let n=yy*w+xx;if n!=i{out.push(n)}}} out
    }
    pub fn count(&self,i:usize)->usize{self.neighbours(i).iter().filter(|&&n|self.cells[n].mine).count()}
    pub fn state(&self)->State{
        if !self.placed {State::Ready}
        else if self.cells.iter().any(|c|c.open&&c.mine){State::Lost}
        else if self.cells.iter().all(|c|c.mine||c.open){State::Won}
        else {State::Playing}
    }
    pub fn left(&self)->i32{self.level.dims().2 as i32-self.cells.iter().filter(|c|c.flag).count() as i32}
    fn place(&mut self,first:usize){
        // Protect the opening square and its neighbours; no re-roll on later taps.
        let safe=self.neighbours(first);let mut choices:Vec<usize>=(0..self.cells.len()).filter(|&i|i!=first&&!safe.contains(&i)).collect();
        let mut rng=self.seed.max(1);
        for i in (1..choices.len()).rev(){rng^=rng<<13;rng^=rng>>7;rng^=rng<<17;choices.swap(i,(rng%(i as u64+1)) as usize)}
        for &i in choices.iter().take(self.level.dims().2){self.cells[i].mine=true} self.placed=true;
    }
    pub fn flag(&mut self,i:usize)->bool{
        if i>=self.cells.len()||self.cells[i].open||matches!(self.state(),State::Won|State::Lost){return false}
        self.cells[i].flag=!self.cells[i].flag;true
    }
    pub fn reveal(&mut self,i:usize)->bool{
        if i>=self.cells.len()||self.cells[i].flag||matches!(self.state(),State::Won|State::Lost){return false}
        if self.cells[i].open {return self.chord(i)}
        if !self.placed{self.place(i)}
        self.flood(vec![i]);true
    }
    fn flood(&mut self,mut todo:Vec<usize>){
        while let Some(i)=todo.pop(){
            if self.cells[i].open||self.cells[i].flag{continue}
            self.cells[i].open=true;
            if self.cells[i].mine {continue}
            if self.count(i)==0{todo.extend(self.neighbours(i))}
        }
    }
    fn chord(&mut self,i:usize)->bool{
        let ns=self.neighbours(i);let number=self.count(i);
        if number==0||ns.iter().filter(|&&n|self.cells[n].flag).count()!=number{return false}
        let todo:Vec<_>=ns.into_iter().filter(|&n|!self.cells[n].open&&!self.cells[n].flag).collect();
        if todo.is_empty(){return false}self.flood(todo);true
    }
    pub fn save(&self)->String{
        let cells:String=self.cells.iter().map(|c|char::from(b'0'+u8::from(c.mine)+2*u8::from(c.open)+4*u8::from(c.flag))).collect();
        format!("minesweeper 1\n{} {} {} {}\n{}\n",self.level.index(),self.seed,self.seconds,u8::from(self.placed),cells)
    }
    pub fn load(s:&str)->Result<Self,&'static str>{
        if s.len()>2048{return Err("save too long")}
        let mut lines=s.lines();if lines.next()!=Some("minesweeper 1"){return Err("save version")}
        let nums:Vec<_>=lines.next().ok_or("missing header")?.split_whitespace().collect();if nums.len()!=4{return Err("header")}
        let level=Level::from_index(nums[0].parse().map_err(|_|"level")?).ok_or("level")?;
        let mut g=Self::new(level,nums[1].parse().map_err(|_|"seed")?);g.seconds=nums[2].parse().map_err(|_|"time")?;
        g.placed=match nums[3]{"0"=>false,"1"=>true,_=>return Err("placement")};
        let data=lines.next().ok_or("cells")?;if data.len()!=g.cells.len()||lines.next().is_some(){return Err("cell count")}
        for (c,b) in g.cells.iter_mut().zip(data.bytes()) {if !(b'0'..=b'5').contains(&b){return Err("cell")};let n=b-b'0';*c=Cell{mine:n&1!=0,open:n&2!=0,flag:n&4!=0};}
        let mines=g.cells.iter().filter(|c|c.mine).count();
        if (g.placed&&mines!=level.dims().2)||(!g.placed&&(mines!=0||g.cells.iter().any(|c|c.open)||g.seconds!=0)){return Err("board")}
        Ok(g)
    }
}
#[cfg(test)] mod tests{
    use super::*;
    #[test]fn every_first_square_is_safe_and_mine_counts_are_exact(){for level in [Level::Small,Level::Medium,Level::Large]{for i in 0..level.dims().0*level.dims().1{let mut g=Game::new(level,i as u64);assert!(g.reveal(i));assert!(!g.cells[i].mine);assert_eq!(g.count(i),0);assert_eq!(g.cells.iter().filter(|c|c.mine).count(),level.dims().2);assert_ne!(g.state(),State::Lost)}}}
    #[test]fn flood_opens_connected_empty_squares_but_never_flags(){let mut g=Game::new(Level::Small,1);g.placed=true;g.cells[80].mine=true;g.flag(0);g.reveal(1);assert!(!g.cells[0].open);assert!(g.cells[70].open);assert!(!g.cells[80].open);assert_eq!(g.count(70),1);}
    #[test]fn satisfied_chord_reveals_and_wrong_flags_can_lose(){let mut g=Game::new(Level::Small,1);g.placed=true;g.cells[0].mine=true;g.cells[10].open=true;assert!(!g.reveal(10));g.flag(0);assert!(g.reveal(10));assert_eq!(g.state(),State::Won);let mut bad=Game::new(Level::Small,1);bad.placed=true;bad.cells[0].mine=true;bad.cells[10].open=true;bad.flag(1);bad.reveal(10);assert_eq!(bad.state(),State::Lost);}
    #[test]fn save_roundtrip_and_invalid_saves(){let mut g=Game::new(Level::Large,76);assert_eq!(Game::load(&g.save()).unwrap(),g);g.flag(2);g.reveal(200);g.seconds=123;assert_eq!(Game::load(&g.save()).unwrap(),g);for s in ["", "minesweeper 1\n9 0 0 0\n", "minesweeper 1\n0 0 0 0\n6"]{assert!(Game::load(s).is_err())}assert!(Game::load(&g.save().replace("minesweeper 1","minesweeper 2")).is_err());assert!(Game::load(&(g.save()+"extra\n")).is_err());}
    #[test]fn finished_boards_are_immutable_and_seed_replays(){let mut a=Game::new(Level::Medium,99);let mut b=a.clone();a.reveal(20);b.reveal(20);assert_eq!(a,b);let mine=a.cells.iter().position(|c|c.mine).unwrap();a.reveal(mine);let before=a.clone();assert!(!a.flag(0));assert!(!a.reveal(0));assert_eq!(a,before);}
    #[test]fn edge_neighbours_never_wrap(){let g=Game::new(Level::Small,0);assert_eq!(g.neighbours(0),vec![1,9,10]);assert_eq!(g.neighbours(8),vec![7,16,17]);assert!(g.neighbours(81).is_empty());}
    #[test]fn all_safe_cells_win_even_without_flags(){let mut g=Game::new(Level::Small,2);g.reveal(0);for i in 0..g.cells.len(){if !g.cells[i].mine{g.reveal(i);}}assert_eq!(g.state(),State::Won);}
}
