//! Circles on the ground for the reach of major IDs that ask others to stand near. Reaches and
//! colours as in Wynntils' range visualizer (LGPL-3.0).
use crate::gear::Gear;
use mod_api::{WorldDepth, WorldQuad};

const REACHES: [(&str, f64, u32); 4] =
    [("Taunt", 12.0, 0xFF_AA00), ("Saviour's Sacrifice", 8.0, 0xFF_FFFF), ("Altruism", 16.0, 0xFF_80C0), ("Guardian", 12.0, 0xFF_5555)];

pub type Ring = (f64, u32);

pub fn of(worn: &[&Gear]) -> Vec<Ring> {
    let has = |major: &str| worn.iter().any(|gear| gear.majors().split(',').any(|own| own == major));
    REACHES.iter().filter(|(major, ..)| has(major)).map(|(_, reach, colour)| (*reach, *colour)).collect()
}

/// How far off enemies must be, or may be, for two of the raid gambits.
pub fn of_gambits(chosen: &[&str]) -> Vec<Ring> {
    const RED: u32 = 0xFF_5555;
    let reach = |name: &&str| if *name == "Farsighted" { 3.0 } else { 12.0 };
    chosen.iter().map(|name| (reach(name), RED)).collect()
}

pub fn quads(feet: [f64; 3], rings: &[Ring]) -> Vec<WorldQuad> {
    const SIDES: usize = 96;
    const ALPHA: u32 = 0xA0 << 24;
    const HEIGHT: f64 = 0.12;
    const LIFT: f64 = 0.02;
    let mut out = Vec::with_capacity(rings.len() * SIDES * 2);
    for (level, (reach, colour)) in rings.iter().enumerate() {
        let at = |i: usize, up: f64| {
            let (sin, cos) = (i as f64 * std::f64::consts::TAU / SIDES as f64).sin_cos();
            [feet[0] + cos * reach, feet[1] + LIFT + HEIGHT * level as f64 + up, feet[2] + sin * reach]
        };
        for i in 0..SIDES {
            let side = [at(i, 0.0), at(i + 1, 0.0), at(i + 1, HEIGHT), at(i, HEIGHT)];
            let back = [side[3], side[2], side[1], side[0]];
            out.extend([side, back].map(|corners| WorldQuad::new(corners, ALPHA | colour, WorldDepth::Tested)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worn_gear_gives_its_rings() {
        let gear = |name: &str| crate::gear::all().iter().filter(|g| g.name == name).max_by_key(|g| g.majors() == name || g.majors() == "Taunt").unwrap();
        assert_eq!(of(&[gear("Guardian"), gear("Signal Flare")]), [(12.0, 0xFF_AA00), (12.0, 0xFF_5555)]);
        assert!(of(&[gear("Warp")]).is_empty());
        assert!(quads([0.0; 3], &[(8.0, 0)]).iter().all(|q| (q.corners[0][0].hypot(q.corners[0][2]) - 8.0).abs() < 1e-9));
    }
}
