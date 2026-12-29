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
    let refresh = refresh::for_reason(reason);

    // The render happens OUTSIDE any paint scope, because nothing may reach
    // the panel until it is known which side of the field's boundary it is on.
    let mut touched: Vec<twotone::Rect> = Vec::new();
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        let region = renderer.render(frame, lw);
        for (origin, size) in region.iter() {
            // Clamped, not cast: a negative origin cast straight to usize is a
            // slice panic, and this binary aborts on panic.
            let x0 = origin.x.max(0) as usize;
            let y0 = origin.y.max(0) as usize;
            let x1 = (x0 + size.width.max(0) as usize).min(lw);
            let y1 = (y0 + size.height.max(0) as usize).min(lh);
            if x1 > x0 && y1 > y0 {
                touched.push((x0, y0, x1 - x0, y1 - y0));
            }
        }
    });

    if refresh.flashes() {
        // A flash drives every pixel of the panel, and every one of them had
        // better be the page that is up: the whole surface goes down rather
        // than the damage, exactly as the reader's own page change does.
        let marker = panel.paint(refresh, |p| {
            for ((x,y,w,h),mode) in zones.split((0,0,lw,lh)) { p.rect_quantised(frame,lw,x,y,w,h,mode); }
        });
        return (1, marker);
    }

    let mut inside: Vec<(twotone::Rect, twotone::Quantise)> = Vec::new();
    let mut outside: Vec<twotone::Rect> = Vec::new();
    for rect in &touched {
        for (piece, mode) in zones.split(*rect) {
            if mode == twotone::Quantise::Off {
                outside.push(piece);
            } else {
                inside.push((piece, mode));
            }
        }
    }

    let mut updates = 0;
    let mut marker = None;
    if !inside.is_empty() {
        let sent = panel.paint(refresh, |p| {
            for ((x, y, w, h), mode) in &inside {
                p.rect_quantised(frame, lw, *x, *y, *w, *h, *mode);
            }
        });
        if sent.is_some() {
            updates += 1;
            marker = sent;
        }
    }
    if !outside.is_empty() {
        let sent = panel.paint(refresh, |p| {
            for (x, y, w, h) in &outside {
                p.rect_quantised(frame, lw, *x, *y, *w, *h, twotone::Quantise::Off);
            }
        });
        if sent.is_some() {
            updates += 1;
            marker = sent;
        }
    }
    (updates, marker)
}
