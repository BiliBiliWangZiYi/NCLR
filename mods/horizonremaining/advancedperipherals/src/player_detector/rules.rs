//! Where a player counts as detected, without the game.

/// A part of the detector's dimension.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Area {
    /// So far from its centre, any way.
    Range { centre: [f64; 3], range: f64 },
    /// From the lowest corner to the highest, which isn't in it.
    Box { low: [f64; 3], high: [f64; 3] },
}

impl Area {
    pub fn range(centre: [f64; 3], range: f64) -> Self {
        Self::Range { centre, range }
    }

    /// Between two corners, given in any order.
    pub fn corners(a: [f64; 3], b: [f64; 3]) -> Self {
        Self::Box { low: std::array::from_fn(|i| a[i].min(b[i])), high: std::array::from_fn(|i| a[i].max(b[i])) }
    }

    /// So wide, high and deep around its centre.
    pub fn cubic(centre: [f64; 3], size: [f64; 3]) -> Self {
        let half = size.map(|s| s.abs() / 2.0);
        Self::Box { low: std::array::from_fn(|i| centre[i] - half[i]), high: std::array::from_fn(|i| centre[i] + half[i]) }
    }

    pub fn has(&self, at: [f64; 3]) -> bool {
        match self {
            Self::Range { centre, range } => *range >= 0.0 && (0..3).map(|i| (at[i] - centre[i]).powi(2)).sum::<f64>() <= range * range,
            Self::Box { low, high } => (0..3).all(|i| (low[i]..high[i]).contains(&at[i])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_round() {
        let area = Area::range([0.5; 3], 5.0);
        assert!(area.has([5.5, 0.5, 0.5]));
        assert!(!area.has([5.0, 5.0, 0.5]));
        assert!(!Area::range([0.0; 3], -1.0).has([0.0; 3]));
    }

    #[test]
    fn corners_come_in_any_order_and_the_high_one_is_out() {
        let area = Area::corners([10.0, 0.0, 5.0], [0.0, 10.0, 0.0]);
        assert!(area.has([0.0, 0.0, 0.0]) && area.has([9.9, 9.9, 4.9]));
        assert!(!area.has([10.0, 5.0, 1.0]));
        assert!(!Area::corners([1.0; 3], [1.0; 3]).has([1.0; 3]), "the page says so");
    }

    #[test]
    fn a_cube_is_around_the_detector() {
        let area = Area::cubic([0.5; 3], [4.0, 2.0, 6.0]);
        assert!(area.has([-1.5, 1.4, 3.4]));
        assert!(!area.has([0.5, 1.5, 0.5]));
    }
}
