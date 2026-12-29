//! Resize artwork before distributing rounding error across the panel's 16 tones.
//! This operates on cover images only, never UI text or reading pages.
pub fn render(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    if sw == 0 || sh == 0 || w == 0 || h == 0 || src.len() != sw * sh { return Vec::new(); }
    let mut out = vec![0; w * h];
    let mut errors = vec![0.0f32; w + 2];
    let mut next = vec![0.0f32; w + 2];
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * sh as f32 / h as f32 - 0.5).clamp(0.0, (sh-1) as f32);
        let sy = fy as usize; let dy = fy - sy as f32;
        for i in 0..w {
            let x = if y % 2 == 0 { i } else { w - 1 - i };
            let fx = ((x as f32 + 0.5) * sw as f32 / w as f32 - 0.5).clamp(0.0, (sw-1) as f32);
            let sx = fx as usize; let dx = fx - sx as f32;
            let a = src[sy*sw+sx] as f32;
            let b = src[sy*sw+(sx+1).min(sw-1)] as f32;
            let c = src[(sy+1).min(sh-1)*sw+sx] as f32;
            let d = src[(sy+1).min(sh-1)*sw+(sx+1).min(sw-1)] as f32;
            let original = (a+(b-a)*dx)*(1.0-dy)+(c+(d-c)*dx)*dy;
            let v = (original + errors[x+1]).clamp(0.0,255.0);
            let q = (v / 17.0).round()*17.0;
            out[y*w+x] = q as u8;
            let e = v-q;
            let (forward,back) = if y%2==0 {(x+2,x)} else {(x,x+2)};
            errors[forward] += e*7.0/16.0;
            next[back] += e*3.0/16.0;
            next[x+1] += e*5.0/16.0;
            next[forward] += e/16.0;
        }
        std::mem::swap(&mut errors,&mut next); next.fill(0.0);
    }
    out
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn endpoints_and_native_tones_are_exact() {
        for v in (0..=255).step_by(17) { assert_eq!(render(&[v;16],4,4,8,8),vec![v;64]); }
    }
    #[test] fn gradients_use_native_levels_without_losing_mean_tone() {
        for v in 1..255u8 {
            let p=render(&[v;16],4,4,64,64);
            assert!(p.iter().all(|n|n%17==0));
            let mean=p.iter().map(|n|*n as f64).sum::<f64>()/p.len() as f64;
            assert!((mean-v as f64).abs()<1.0,"{v}: {mean}");
        }
    }
    #[test] fn asymmetric_source_retains_shape_and_edges() {
        assert_eq!(render(&[0,255,0,255],2,2,2,2),vec![0,255,0,255]);
        assert!(render(&[1],2,2,3,3).is_empty());
    }
}
