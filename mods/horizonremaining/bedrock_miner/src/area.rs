//! `AreaRestriction.kt`.
use crate::mc::{Pos, V3};
use crate::options::{AREA_ENABLED, AREAS};

/// `Area`: the corners in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub min: Pos,
    pub max: Pos,
}

impl Area {
    pub fn new(a: Pos, b: Pos) -> Self {
        Self { min: std::array::from_fn(|i| a[i].min(b[i])), max: std::array::from_fn(|i| a[i].max(b[i])) }
    }

    pub fn contains(&self, p: Pos) -> bool {
        (0..3).all(|i| (self.min[i]..=self.max[i]).contains(&p[i]))
    }

    pub fn distance_sqr(&self, p: V3) -> f64 {
        (0..3)
            .map(|i| {
                let (min, max) = (f64::from(self.min[i]), f64::from(self.max[i]) + 1.0);
                (min - p[i]).max(p[i] - max).max(0.0).powi(2)
            })
            .sum()
    }

    /// The blocks within `margin` of the area, x first as `BlockPos.betweenClosed` goes.
    pub fn blocks(&self, margin: i32) -> impl Iterator<Item = Pos> + use<> {
        let Self { min, max } = *self;
        let range = move |i: usize| min[i] - margin..=max[i] + margin;
        range(2).flat_map(move |z| range(1).flat_map(move |y| range(0).map(move |x| [x, y, z])))
    }
}

/// `x,y,z`, spaces allowed.
pub fn coordinates(text: &str) -> Option<Pos> {
    let parts: Vec<i32> = text.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// `x1,y1,z1;x2,y2,z2`.
pub fn parse(text: &str) -> Option<Area> {
    let (a, b) = text.split_once(';')?;
    Some(Area::new(coordinates(a)?, coordinates(b)?))
}

pub fn configured() -> Vec<Area> {
    AREAS.strings().iter().filter_map(|s| parse(s)).collect()
}

pub fn allowed(p: Pos) -> bool {
    !AREA_ENABLED.get() || configured().iter().any(|a| a.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_areas() {
        let a = parse("5, -63,10;1,-60,20").unwrap();
        assert_eq!(a, Area { min: [1, -63, 10], max: [5, -60, 20] });
        assert!(a.contains([5, -60, 20]) && !a.contains([6, -60, 20]));
        assert_eq!(parse("1,2;3,4,5"), None);
        assert_eq!(parse("1,2,3;4,5,6;7,8,9"), None);
        assert_eq!(a.distance_sqr([8.0, -61.0, 15.0]), 4.0);
        assert_eq!(a.blocks(0).count(), 5 * 4 * 11);
    }
}
