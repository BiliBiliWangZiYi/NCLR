//! The radial menu's layout (`RadialMenu` in the original): the modes on a ring around the
//! screen's centre, picked by the pointer's angle; option and action buttons in columns at the
//! sides. Pure geometry in GUI pixels, drawn by the client with `host.fill` and `host.text`.

/// Inner and outer radius of the ring, in GUI pixels.
pub const INNER: f32 = 28.0;
pub const OUTER: f32 = 92.0;

/// The centre of the `i`-th of `n` sectors, at radius `r` from `c`; the first is at the top,
/// going clockwise.
pub fn sector_center(c: [f32; 2], i: usize, n: usize, r: f32) -> [f32; 2] {
    let a = sector_angle(i, n);
    [c[0] + r * a.sin(), c[1] - r * a.cos()]
}

/// The angle of the `i`-th sector's middle, clockwise from the top, in radians.
pub fn sector_angle(i: usize, n: usize) -> f32 {
    std::f32::consts::TAU * i as f32 / n.max(1) as f32
}

/// The sector under the pointer: by its angle, when it is beyond the inner radius (the middle
/// picks nothing) and no farther than `max_r`.
pub fn sector_at(c: [f32; 2], mouse: [f32; 2], n: usize, max_r: f32) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let (dx, dy) = (mouse[0] - c[0], mouse[1] - c[1]);
    let r = (dx * dx + dy * dy).sqrt();
    if r < INNER || r > max_r {
        return None;
    }
    // Clockwise from the top, shifted half a sector so each sector is centred on its angle.
    let a = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
    let step = std::f32::consts::TAU / n as f32;
    Some((((a + step / 2.0) / step) as usize) % n)
}

/// A button: its rectangle `[x, y, w, h]`.
pub fn column(x: f32, top: f32, w: f32, h: f32, gap: f32, count: usize) -> Vec<[f32; 4]> {
    (0..count).map(|i| [x, top + i as f32 * (h + gap), w, h]).collect()
}

pub fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sectors_by_angle() {
        let c = [100.0, 100.0];
        // Four sectors: top, right, bottom, left.
        assert_eq!(sector_at(c, [100.0, 40.0], 4, OUTER), Some(0));
        assert_eq!(sector_at(c, [160.0, 100.0], 4, OUTER), Some(1));
        assert_eq!(sector_at(c, [100.0, 160.0], 4, OUTER), Some(2));
        assert_eq!(sector_at(c, [40.0, 100.0], 4, OUTER), Some(3));
        // Just left of the top still the top.
        assert_eq!(sector_at(c, [95.0, 40.0], 4, OUTER), Some(0));
        // The middle and far away pick nothing.
        assert_eq!(sector_at(c, [101.0, 101.0], 4, OUTER), None);
        assert_eq!(sector_at(c, [100.0, 500.0], 4, OUTER), None);
        assert_eq!(sector_at(c, [100.0, 40.0], 0, OUTER), None);
    }

    #[test]
    fn centres_match_picks() {
        let c = [200.0, 120.0];
        for n in [3, 7, 12] {
            for i in 0..n {
                let p = sector_center(c, i, n, (INNER + OUTER) / 2.0);
                assert_eq!(sector_at(c, p, n, OUTER), Some(i), "n={n} i={i}");
            }
        }
    }

    #[test]
    fn buttons() {
        let col = column(10.0, 20.0, 80.0, 16.0, 2.0, 3);
        assert_eq!(col[2], [10.0, 56.0, 80.0, 16.0]);
        assert!(inside(col[0], [10.0, 20.0]) && !inside(col[0], [90.0, 20.0]));
    }
}
