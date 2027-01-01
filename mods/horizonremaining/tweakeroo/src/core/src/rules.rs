// Algorithms adapted from fi.dy.masa.tweakeroo.tweaks.PlacementTweaks and MiscTweaks.
// Copyright masa and Tweakeroo contributors. LGPL-3.0-or-later.

/// A side's axis is 0 (X), 1 (Y), 2 (Z); the side itself keeps positive/negative faces distinct.
pub fn position_allowed(
    pos: [i32; 3],
    first: [i32; 3],
    side: u8,
    first_side: u8,
    mode: Option<&str>,
    grid: Option<i32>,
    layer_height: i32,
) -> bool {
    let d = std::array::from_fn::<_, 3, _>(|i| i64::from(pos[i]) - i64::from(first[i]));
    if let Some(grid) = grid
        && (grid < 1 || d.iter().any(|n| n.rem_euclid(i64::from(grid)) != 0))
    {
        return false;
    }
    let a = (first_side / 2) as usize;
    if a > 2 {
        return false;
    }
    let b = (a + 1) % 3;
    let c = (a + 2) % 3;
    match mode {
        None => true,
        Some("face") => side == first_side,
        Some("column") => d[b] == 0 && d[c] == 0,
        Some("plane") => d[a] == 0,
        Some("line") => d[a] == 0 && (d[b] == 0 || d[c] == 0),
        Some("diagonal") => d[a] == 0 && d[b].abs() == d[c].abs(),
        Some("layer") => match layer_height.cmp(&0) {
            std::cmp::Ordering::Greater => d[1] >= 0 && d[1] < i64::from(layer_height),
            std::cmp::Ordering::Less => d[1] <= 0 && -d[1] < -i64::from(layer_height),
            _ => true,
        },
        _ => false,
    }
}

pub fn snap(angle: f64, step: f64, threshold: Option<f64>) -> f64 {
    if step <= 0. || !step.is_finite() || !angle.is_finite() {
        return angle;
    }
    // Java Math.round uses floor(x + 0.5), including negative ties.
    let target = (angle / step + 0.5).floor() * step;
    if threshold.is_none_or(|t| (target - angle).abs() <= t) {
        target
    } else {
        angle
    }
}

#[derive(Default)]
pub struct Periodic {
    ticks: u64,
    duration: u64,
    down: bool,
}
impl Periodic {
    pub fn click(&mut self, interval: u64) -> bool {
        self.ticks = self.ticks.saturating_add(1);
        if self.ticks >= interval {
            self.ticks = 0;
            true
        } else {
            false
        }
    }
    pub fn hold(&mut self, interval: u64, duration: u64) -> bool {
        if self.down {
            self.duration = self.duration.saturating_add(1);
            if self.duration >= duration {
                self.down = false;
                self.duration = 0;
            }
        } else if self.click(interval) {
            self.down = true;
            self.duration = 0;
        }
        self.down
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_is_relative_to_first_and_works_at_negative_coordinates() {
        assert!(position_allowed(
            [-5, 7, -2],
            [-2, 7, 1],
            2,
            2,
            None,
            Some(3),
            1
        ));
        assert!(!position_allowed(
            [-4, 7, -2],
            [-2, 7, 1],
            2,
            2,
            None,
            Some(3),
            1
        ));
    }
    #[test]
    fn plane_line_column_diagonal_and_face_match_reference() {
        let origin = [10, 20, 30];
        for (mode, pos, allowed) in [
            ("plane", [11, 20, 32], true),
            ("plane", [10, 21, 30], false),
            ("line", [11, 20, 30], true),
            ("line", [11, 20, 31], false),
            ("column", [10, 25, 30], true),
            ("column", [11, 25, 30], false),
            ("diagonal", [12, 20, 28], true),
            ("diagonal", [12, 20, 29], false),
        ] {
            assert_eq!(
                position_allowed(pos, origin, 2, 2, Some(mode), None, 1),
                allowed,
                "{mode}"
            );
        }
        assert!(!position_allowed(
            origin,
            origin,
            3,
            2,
            Some("face"),
            None,
            1
        ));
    }
    #[test]
    fn negative_layer_extends_downward() {
        assert!(position_allowed(
            [0, 8, 0],
            [0, 10, 0],
            2,
            2,
            Some("layer"),
            None,
            -3
        ));
        assert!(!position_allowed(
            [0, 7, 0],
            [0, 10, 0],
            2,
            2,
            Some("layer"),
            None,
            -3
        ));
        assert!(!position_allowed(
            [0, 11, 0],
            [0, 10, 0],
            2,
            2,
            Some("layer"),
            None,
            -3
        ));
    }
    #[test]
    fn snap_matches_java_negative_ties_and_threshold() {
        assert_eq!(snap(-22.5, 45., None), 0.);
        assert_eq!(snap(89., 45., Some(5.)), 90.);
        assert_eq!(snap(80., 45., Some(5.)), 80.);
        assert_eq!(snap(80., 0., None), 80.);
    }
    #[test]
    fn periodic_click_and_hold_match_tick_counters() {
        let mut p = Periodic::default();
        assert_eq!(
            (0..6).map(|_| p.click(3)).collect::<Vec<_>>(),
            [false, false, true, false, false, true]
        );
        p.reset();
        assert_eq!(
            (0..8).map(|_| p.hold(2, 2)).collect::<Vec<_>>(),
            [false, true, true, false, false, true, true, false]
        );
    }
}
