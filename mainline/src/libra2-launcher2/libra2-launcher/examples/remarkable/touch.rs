//! Where a finger lands, in the UI's own frame.
//!
//! The sensor's axes are not the panel's, and which way each one runs is
//! a fact about the board: the reMarkable 1 finger sensor is 767 by 1023
//! with both axes reversed, and the reMarkable 2 reports the panel's own
//! 1404 by 1872 with INPUT_PROP_DIRECT and, as far as the tree can tell,
//! no mirror at all. The session used to invert both axes as a literal,
//! which was the reMarkable 1 written into the code that maps every
//! reMarkable.
//!
//! The mirrors come from the profile now, through
//! `libra2_ui::platform::touch_mirror_x` and `touch_mirror_y`, which
//! keep the LIBRA2_TOUCH_MIRROR_X and LIBRA2_TOUCH_MIRROR_Y overrides
//! live: the corner tap at the bench can correct a wrong guess without a
//! rebuild, which is exactly what the reMarkable 2 needs from its first
//! session.

/// Which axes this board reverses, from the profile and the overrides.
pub fn mirrors() -> (bool, bool) {
    (libra2_ui::platform::touch_mirror_x(), libra2_ui::platform::touch_mirror_y())
}

/// One touch point in the UI's logical frame, before the UI scale.
///
/// `range` is the sensor's own `(x_min, x_max, y_min, y_max)`, `size`
/// the panel in logical pixels.
pub fn logical(x: i32, y: i32, range: (i32, i32, i32, i32), size: (usize, usize), mirrors: (bool, bool)) -> (f32, f32) {
    let (xmin, xmax, ymin, ymax) = range;
    let (width, height) = size;
    let along = |value: i32, min: i32, max: i32, mirror: bool| -> f32 {
        if max <= min { return 0.0; }
        let fraction = ((value - min) as f32 / (max - min) as f32).clamp(0.0, 1.0);
        if mirror { 1.0 - fraction } else { fraction }
    };
    (
        along(x, xmin, xmax, mirrors.0) * (width.saturating_sub(1)) as f32,
        along(y, ymin, ymax, mirrors.1) * (height.saturating_sub(1)) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const RM1: (i32, i32, i32, i32) = (0, 767, 0, 1023);
    const RM2: (i32, i32, i32, i32) = (0, 1403, 0, 1871);
    const PANEL: (usize, usize) = (1404, 1872);

    #[test]
    fn the_first_tablet_keeps_the_mapping_it_was_shipped_with() {
        // Both axes reversed, which is what the literal did: the
        // sensor's origin is the far corner of the glass.
        let m = (true, true);
        assert_eq!(logical(0, 0, RM1, PANEL, m), (1403.0, 1871.0));
        assert_eq!(logical(767, 1023, RM1, PANEL, m), (0.0, 0.0));
        let (x, y) = logical(383, 511, RM1, PANEL, m);
        assert!((x - 701.5).abs() < 1.5 && (y - 935.5).abs() < 1.5, "{x},{y}");
    }

    #[test]
    fn the_second_tablet_starts_with_no_mirror_and_the_corners_agree() {
        // pt_mt reports the panel's own frame, so a tap at the sensor
        // origin is the top left of the glass until the bench says
        // otherwise.
        let m = (false, false);
        assert_eq!(logical(0, 0, RM2, PANEL, m), (0.0, 0.0));
        assert_eq!(logical(1403, 1871, RM2, PANEL, m), (1403.0, 1871.0));
        assert_eq!(logical(701, 935, RM2, PANEL, m).0.round(), 701.0);
    }

    #[test]
    fn one_axis_at_a_time_and_a_sensor_with_no_range_at_all() {
        assert_eq!(logical(0, 0, RM2, PANEL, (true, false)), (1403.0, 0.0));
        assert_eq!(logical(0, 0, RM2, PANEL, (false, true)), (0.0, 1871.0));
        // A node that reported no axis range would otherwise divide by
        // zero; the session refuses such a node at startup, and this is
        // the second answer to it.
        assert_eq!(logical(5, 5, (0, 0, 0, 0), PANEL, (false, false)), (0.0, 0.0));
        // And a value outside the range is clamped rather than sent off
        // the glass.
        assert_eq!(logical(-50, 9000, RM2, PANEL, (false, false)), (0.0, 1871.0));
    }

    #[test]
    fn the_profile_and_the_overrides_are_what_decide() {
        // No override in this process, so the profile answers: the bench
        // is not a tablet, so both are false, and the two boards carry
        // what their glass showed (the reMarkable 2's y runs against the
        // panel: the corner taps of 16 September 2026).
        assert_eq!(mirrors(), (false, false));
        assert_eq!((libra2_ui::platform::REMARKABLE1.input.mirror_x,
                    libra2_ui::platform::REMARKABLE1.input.mirror_y), (true, true));
        assert_eq!((libra2_ui::platform::REMARKABLE2.input.mirror_x,
                    libra2_ui::platform::REMARKABLE2.input.mirror_y), (false, true));
    }
}
