use std::rc::Rc;
use slint::platform::software_renderer::{MinimalSoftwareWindow,Rgb565Pixel};
use libra2_ui::{fb,refresh,twotone};
pub fn draw(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut [Rgb565Pixel],
    lw: usize,
    lh: usize,
    zones: &twotone::Zones,
    reason: refresh::Reason,
) -> (usize, Option<u32>) {
    let policy = refresh::for_reason(reason);
    let marker = if policy.flashes() {
        window.request_redraw();
        window.draw_if_needed(|r| { r.render(frame,lw); });
        panel.paint(policy, |paint| { for ((x,y,w,h),mode) in zones.split((0,0,lw,lh)) {
                paint.rect_quantised(frame,lw,x,y,w,h,mode);
            } })
    } else {
        libra2_ui::typing::draw(window,panel,frame,lw,policy,zones,twotone::Ink::Normal)
    };
    (usize::from(marker.is_some()),marker)
}
