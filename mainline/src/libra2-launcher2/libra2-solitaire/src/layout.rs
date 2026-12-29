use crate::game::{Board, Place};
#[derive(Clone, Copy, Debug)]
pub struct Layout { pub w:usize, pub h:usize, pub cw:usize, pub ch:usize, pub top:usize, pub table:usize, pub viewport:usize }
impl Layout {
    pub fn new(w:usize,h:usize)->Self {
        let cw=(w-128-6*16)/7;let ch=(cw*7/5).min(240);
        let table=410+ch+54;
        Self {w,h,cw,ch,top:410,table,viewport:h-table-88}
    }
    pub fn x(self,col:usize)->usize {64+col*(self.cw+16)}
    pub fn offset(self,b:&Board,col:usize,index:usize)->usize {
        index.min(b.hidden[col])*24+index.saturating_sub(b.hidden[col])*64
    }
    pub fn max_scroll(self,b:&Board)->usize {
        (0..7).map(|i|self.offset(b,i,b.columns[i].len().saturating_sub(1))+self.ch).max().unwrap_or(0).saturating_sub(self.viewport)
    }
    pub fn hit(self,b:&Board,scroll:usize,x:usize,y:usize)->Option<Place> {
        if x<64 || x>=self.w-64 {return None;}
        let col=(x-64)/(self.cw+16);if col>=7 || x-self.x(col)>=self.cw{return None;}
        if y>=self.top && y<self.top+self.ch {
            return match col {0=>Some(Place::Stock),1=>Some(Place::Waste),3..=6=>Some(Place::Foundation(col-3)),_=>None};
        }
        if y<self.table || y>=self.table+self.viewport{return None;}
        let yy=y-self.table+scroll;
        let pile=&b.columns[col];
        if pile.is_empty(){return (yy<self.ch).then_some(Place::Tableau(col,0));}
        for j in (0..pile.len()).rev(){let top=self.offset(b,col,j);if yy>=top && yy<top+self.ch{return Some(Place::Tableau(col,j));}}
        None
    }
}
#[cfg(test)] mod tests {
    use super::*; use crate::game::{Game,Card};
    #[test] fn cards_and_touch_targets_fit_both_orientations() {
        for(w,h)in[(1264,1680),(1680,1264)]{let l=Layout::new(w,h);let g=Game::new(4,1,0);assert!(l.x(6)+l.cw<=w-64);assert!(l.table+l.viewport<=h-88);
            for i in 0..7{let j=g.board.columns[i].len()-1;assert_eq!(l.hit(&g.board,0,l.x(i)+20,l.table+l.offset(&g.board,i,j)+20),Some(Place::Tableau(i,j)));}
            assert_eq!(l.hit(&g.board,0,l.x(0)+20,l.top+20),Some(Place::Stock));
            for i in 0..4{assert_eq!(l.hit(&g.board,0,l.x(i+3)+20,l.top+20),Some(Place::Foundation(i)));}
        }
    }
    #[test] fn tall_stacks_scroll_to_the_last_card_without_shrinking_bands() {
        for(w,h)in[(1264,1680),(1680,1264)] {let l=Layout::new(w,h);let mut g=Game::new(1,1,0);g.board.columns[6]=vec![Card(0);19];g.board.hidden[6]=6;
            let scroll=l.max_scroll(&g.board);assert!(scroll>0);assert_eq!(l.hit(&g.board,scroll,l.x(6)+20,l.table+l.viewport-20),Some(Place::Tableau(6,18)));
            assert_eq!(l.offset(&g.board,6,18)-l.offset(&g.board,6,17),64);
        }
    }
}
