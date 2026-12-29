use crate::game::Level;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Layout {pub w:usize,pub h:usize,pub x:usize,pub y:usize,pub cell:usize,pub cols:usize,pub rows:usize}
impl Layout {
    pub fn new(w:usize,h:usize,level:Level)->Self{let(cols,rows,_)=level.dims();let cell=((w-128)/cols).min((h-472)/rows);Self{w,h,x:(w-cell*cols)/2,y:400,cell,cols,rows}}
    pub fn rect(self)->(usize,usize,usize,usize){(self.x,self.y,self.cell*self.cols,self.cell*self.rows)}
    pub fn at(self,x:usize,y:usize)->Option<usize>{let(_,_,w,h)=self.rect();if x<self.x||x>=self.x+w||y<self.y||y>=self.y+h{None}else{Some((y-self.y)/self.cell*self.cols+(x-self.x)/self.cell)}}
}
#[cfg(test)]mod tests{use super::*;#[test]fn every_cell_and_boundary_each_way_up(){for(w,h)in[(1264,1680),(1680,1264)]{for level in[Level::Small,Level::Medium,Level::Large]{let l=Layout::new(w,h,level);assert!(l.y+l.cell*l.rows<=h-72);assert!(l.cell>=37);for i in 0..l.rows*l.cols{assert_eq!(l.at(l.x+(i%l.cols)*l.cell+l.cell/2,l.y+(i/l.cols)*l.cell+l.cell/2),Some(i))}assert_eq!(l.at(l.x-1,l.y),None);assert_eq!(l.at(l.x+l.cell*l.cols,l.y),None);}}}}
