//! Focused text refreshes shared by applications. Keep artwork greys outside
//! declared text/keyboard zones and submit one frame for a complete input batch.
use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use crate::{fb::Framebuffer, refresh::Refresh, twotone::{Ink, Rect, Zones}};

pub fn changed_rows(frame: &[Rgb565Pixel], before: &[Rgb565Pixel], width: usize) -> Vec<Rect> {
    assert!(width > 0 && frame.len() == before.len() && frame.len() % width == 0);
    frame.chunks_exact(width).zip(before.chunks_exact(width)).enumerate()
        .filter_map(|(y,(row,old))| {
            let start = row.iter().zip(old).position(|(a,b)| a.0 != b.0)?;
            let end = row.iter().zip(old).rposition(|(a,b)| a.0 != b.0).unwrap() + 1;
            Some((start,y,end-start,1))
        }).collect()
}

pub fn paint_delta(panel: &Framebuffer, frame: &[Rgb565Pixel], before: &[Rgb565Pixel],
    width: usize, refresh: Refresh, zones: &Zones, ink: Ink) -> Option<u32> {
    panel.paint(refresh, |paint| {
        paint.complemented(ink);
        if refresh.flashes() {
            paint.frame(frame,width);
        } else {
            for row in changed_rows(frame,before,width) {
                for ((x,y,w,h),mode) in zones.split(row) {
                    paint.rect_quantised(frame,width,x,y,w,h,mode);
                }
            }
        }
    })
}

pub fn draw(window: &MinimalSoftwareWindow, panel: &Framebuffer,
    frame: &mut [Rgb565Pixel], width: usize, refresh: Refresh, zones: &Zones, ink: Ink) -> Option<u32> {
    let mut before = Vec::new();
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        before.extend_from_slice(frame);
        renderer.render(frame,width);
    });
    if before.is_empty() { return None; }
    paint_delta(panel,frame,&before,width,refresh,zones,ink)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_input_batch_uses_one_update_and_leaves_unchanged_artwork_intact() {
        use crate::{fb::Rotation, mxcfb, refresh::{self, Reason}, twotone::Quantise};
        let mut memory = vec![0u8; 10 * 10 * 2];
        // The backing storage outlives the panel.
        let panel = unsafe { Framebuffer::over_slice(10,10,16,Rotation::None,&mut memory) };
        let mut old = vec![Rgb565Pixel(0xffff); 100];
        old[55] = Rgb565Pixel(0x7bef);
        panel.paint(refresh::for_reason(Reason::ScreenChange), |p| p.frame(&old,10));
        panel.take_sent();
        let mut new = old.clone(); new[1] = Rgb565Pixel(0); new[98] = Rgb565Pixel(0);
        let mut zones = Zones::new(Quantise::Threshold);
        zones.add((0,0,10,1)); zones.add((0,9,10,1));
        paint_delta(&panel,&new,&old,10,refresh::for_reason(Reason::InPage),&zones,Ink::Normal);
        let sent = panel.take_sent();
        assert_eq!(sent.len(),1);
        assert_eq!(sent[0].waveform,mxcfb::WAVEFORM_MODE_DU);
        assert_eq!(u16::from_ne_bytes([memory[110],memory[111]]),0x7bef);
        paint_delta(&panel,&new,&new,10,refresh::for_reason(Reason::InPage),&zones,Ink::Normal);
        assert!(panel.take_sent().is_empty());
        // A changed grey outside those zones must keep a greyscale waveform.
        let mut grey = new.clone(); grey[55] = Rgb565Pixel(0x39e7);
        paint_delta(&panel,&grey,&new,10,refresh::for_reason(Reason::InPage),&zones,Ink::Normal);
        assert_eq!(panel.take_sent()[0].waveform,mxcfb::WAVEFORM_MODE_AUTO);
    }

    #[test]
    fn separate_text_and_key_changes_do_not_repaint_the_gap() {
        let old=vec![Rgb565Pixel(0xffff);40]; let mut new=old.clone();
        new[2]=Rgb565Pixel(0); new[4]=Rgb565Pixel(0); new[37]=Rgb565Pixel(0);
        assert_eq!(changed_rows(&new,&old,10),vec![(2,0,3,1),(7,3,1,1)]);
        assert!(changed_rows(&old,&old,10).is_empty());
    }
    #[test]
    fn erasing_a_character_is_damage_too() {
        let old=vec![Rgb565Pixel(0);4];let new=vec![Rgb565Pixel(0xffff);4];
        assert_eq!(changed_rows(&new,&old,2),vec![(0,0,2,1),(0,1,2,1)]);
    }
}
