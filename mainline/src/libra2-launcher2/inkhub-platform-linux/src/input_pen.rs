//! Pen taps in the finger sensor's coordinate space.
//!
//! The digitizer's axes are not the panel's: on both reMarkables it is
//! mounted a quarter turn round, and which way each axis then runs is a
//! fact about the board rather than about pens. That fact is
//! [`crate::platform::PenTransform`] in the profile now, not a literal
//! here: the reMarkable 2 carries the reMarkable 1 map marked
//! unverified, and the bench can correct one board without touching the
//! other. Keep the conversion in this one place so app rotation is
//! applied once.

use crate::platform::PenTransform;

use super::{AbsInfo, Event, EV_ABS, EV_KEY, EV_SYN, SYN_REPORT, SYN_DROPPED, BTN_TOUCH};

const TOOL_PEN: u16 = 320;
const TOOL_RUBBER: u16 = 321;

pub(super) struct Pen {
    axes: [AbsInfo; 2],
    transform: PenTransform,
    tip: bool,
    pub near: bool,
    rubber: bool,
    emitted: Option<(i32, i32)>,
    dropped: bool,
}

impl Pen {
    pub fn new(axes: [AbsInfo; 2], transform: PenTransform) -> Self {
        if !transform.verified {
            say!("libra2-launcher2: pen: this board's map is carried from another and has not \
                  been checked on its glass; a pen tap may land somewhere else");
        }
        Self { axes, transform, tip: false, near: false, rubber: false, emitted: None, dropped: false }
    }

    pub fn feed(&mut self, kind: u16, code: u16, value: i32, range: [i32; 4], out: &mut Vec<Event>) {
        if kind == EV_SYN && code == SYN_DROPPED {
            self.dropped = true;
            self.tip = false;
            self.near = false;
        }
        if self.dropped {
            // Resume only after a fresh tip release. Never invent a new press
            // from a partial report after an input queue overflow.
            if kind == EV_KEY && code == BTN_TOUCH && value == 0 {
                self.dropped = false;
            } else if !(kind == EV_SYN && code == SYN_REPORT) { return; }
        }
        match (kind, code) {
            (EV_ABS, 0 | 1) => self.axes[code as usize].value = value,
            (EV_KEY, TOOL_PEN) => {
                self.near = value != 0;
                if !self.near { self.tip = false; }
            }
            (EV_KEY, TOOL_RUBBER) => {
                self.rubber = value != 0;
                self.near = self.rubber;
                if self.rubber { self.tip = false; }
            }
            (EV_KEY, BTN_TOUCH) => self.tip = value != 0 && !self.rubber,
            (EV_SYN, SYN_REPORT) => {
                let point = self.point(range);
                match (self.emitted, self.tip && !self.dropped, point) {
                    (None, true, Some((x, y))) => {
                        self.emitted = Some((x, y));
                        out.push(Event::TouchDown { x, y });
                    }
                    (Some(old), true, Some((x, y))) if old != (x, y) => {
                        self.emitted = Some((x, y));
                        out.push(Event::TouchMove { x, y });
                    }
                    (Some((x, y)), false, _) => {
                        self.emitted = None;
                        out.push(Event::TouchUp { x, y });
                    }
                    _ => (),
                }
            }
            _ => (),
        }
    }

    /// The pen's position in the finger sensor's own range
    /// `[x_min, x_max, y_min, y_max]`, through the board's map.
    fn point(&self, r: [i32; 4]) -> Option<(i32, i32)> {
        let fraction = |a: AbsInfo| {
            let width = i64::from(a.maximum) - i64::from(a.minimum);
            (width > 0).then(|| ((i64::from(a.value) - i64::from(a.minimum)).clamp(0, width), width))
        };
        let (x, xspan) = fraction(self.axes[0])?;
        let (y, yspan) = fraction(self.axes[1])?;
        if r[1] <= r[0] || r[3] <= r[2] { return None; }
        let t = self.transform;
        // Which digitizer axis drives which panel axis: a quarter turn
        // is the swap, and the two flips are which way each one runs.
        let (along_x, span_x, along_y, span_y) = if t.swap_axes {
            (y, yspan, x, xspan)
        } else {
            (x, xspan, y, yspan)
        };
        let map = |value: i64, span: i64, lo: i32, hi: i32, invert: bool| -> i32 {
            let reach = i64::from(hi) - i64::from(lo);
            if invert {
                (i64::from(hi) - value * reach / span) as i32
            } else {
                (i64::from(lo) + value * reach / span) as i32
            }
        };
        Some((
            map(along_x, span_x, r[0], r[1], t.invert_x),
            map(along_y, span_y, r[2], r[3], t.invert_y),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pen() -> Pen {
        Pen::new([
            AbsInfo { maximum: 20967, ..AbsInfo::default() },
            AbsInfo { maximum: 15725, ..AbsInfo::default() },
        ], PenTransform::REMARKABLE)
    }
    const RANGE: [i32; 4] = [0, 767, 0, 1023];
    #[test]
    fn all_four_corners_match_the_finger_axes() {
        let mut p = pen();
        for (x, y, expected) in [(0, 0, (767, 0)), (20967, 0, (767, 1023)),
            (0, 15725, (0, 0)), (20967, 15725, (0, 1023))] {
            p.axes[0].value = x; p.axes[1].value = y;
            assert_eq!(p.point(RANGE), Some(expected));
        }
    }

    #[test]
    fn the_map_is_the_boards_and_the_panel_sized_axes_of_the_second_tablet_come_out_right() {
        // The reMarkable 2's map was proved with pen taps in two corners
        // on 17 September 2026: the top-left of the glass arrived as pen
        // X 20570 to 20738 and Y 102 to 224, the bottom-right as X 148
        // to 383 and Y 15496 to 15642. In the finger frame (which the
        // profile's mirror_y then turns the right way up, so its y max
        // is the top of the glass) the top-left is (0, 1871) and the
        // bottom-right (1403, 0): the pen's Y runs the panel's X forwards
        // and the pen's X runs the frame's Y forwards. The touch node
        // reports the panel's own frame, so the range is 1403 by 1871.
        let profile = crate::platform::REMARKABLE2;
        let mut p = Pen::new([
            AbsInfo { maximum: 20967, ..AbsInfo::default() },
            AbsInfo { maximum: 15725, ..AbsInfo::default() },
        ], profile.input.pen);
        const PANEL: [i32; 4] = [0, 1403, 0, 1871];
        for (x, y, expected) in [(20967, 0, (0, 1871)), (0, 15725, (1403, 0)),
            (0, 0, (0, 0)), (20967, 15725, (1403, 1871))] {
            p.axes[0].value = x; p.axes[1].value = y;
            assert_eq!(p.point(PANEL), Some(expected));
        }
    }

    #[test]
    fn a_board_with_no_turn_maps_the_axes_straight_through() {
        // The identity map, so that the swap and the two flips are each
        // doing something rather than cancelling out.
        let mut p = Pen::new([
            AbsInfo { maximum: 1000, ..AbsInfo::default() },
            AbsInfo { maximum: 2000, ..AbsInfo::default() },
        ], PenTransform::NONE);
        const RANGE2: [i32; 4] = [0, 100, 0, 200];
        for (x, y, expected) in [(0, 0, (0, 0)), (1000, 0, (100, 0)),
            (0, 2000, (0, 200)), (1000, 2000, (100, 200)), (500, 1000, (50, 100))] {
            p.axes[0].value = x; p.axes[1].value = y;
            assert_eq!(p.point(RANGE2), Some(expected), "{x},{y}");
        }
    }
    #[test]
    fn hover_is_silent_and_tip_releases_at_its_last_contact_position() {
        let mut p = pen(); let mut out = Vec::new();
        for (k, c, v) in [(EV_KEY, TOOL_PEN, 1), (EV_SYN, SYN_REPORT, 0)] {
            p.feed(k, c, v, RANGE, &mut out);
        }
        assert!(out.is_empty());
        for (k, c, v) in [(EV_KEY, BTN_TOUCH, 1), (EV_SYN, SYN_REPORT, 0),
            (EV_KEY, BTN_TOUCH, 0), (EV_ABS, 0, 20967), (EV_SYN, SYN_REPORT, 0)] {
            p.feed(k, c, v, RANGE, &mut out);
        }
        assert_eq!(out, vec![Event::TouchDown { x: 767, y: 0 }, Event::TouchUp { x: 767, y: 0 }]);
    }
    #[test]
    fn eraser_and_invalid_ranges_cannot_click_controls() {
        let mut p = pen(); let mut out = Vec::new();
        for (k, c, v) in [(EV_KEY, TOOL_RUBBER, 1), (EV_KEY, BTN_TOUCH, 1), (EV_SYN, SYN_REPORT, 0)] {
            p.feed(k, c, v, RANGE, &mut out);
        }
        assert!(out.is_empty());
        assert_eq!(p.point([0, 0, 0, 1023]), None);
    }
}
