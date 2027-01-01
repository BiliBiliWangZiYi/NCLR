//! `EnvironmentalStains.java`: blood on the dripstone, cactus or bush that hurt somebody.

use super::blocks::{Hit, World};
use super::geom::{Aabb, Dir};
use super::Surfaces;
use crate::kinds::java_round;
use crate::vec::{V3, v3};

/// Which block did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thorn {
    Stalagmite,
    Cactus,
    BerryBush,
}

impl Thorn {
    /// By the damage type's id.
    pub fn of(kind: &str) -> Option<Self> {
        match kind.strip_prefix("minecraft:").unwrap_or(kind) {
            "stalagmite" => Some(Self::Stalagmite),
            "cactus" => Some(Self::Cactus),
            "sweet_berry_bush" => Some(Self::BerryBush),
            _ => None,
        }
    }
}

impl Surfaces {
    /// `EnvironmentalStains.onDamage`, of one that bleeds liquid. `scale` is `surfaceAmount`.
    pub fn stain_thorn(&mut self, w: &dyn World, thorn: Thorn, feet: V3, bounds: Aabb, colour: i32, damage: f32, scale: f32) {
        if !self.s.enabled {
            return;
        }
        let amount = (damage / 12.0).min(1.0);
        let scale = self.s.resolution as f32 * self.s.resolution as f32 / 256.0 * scale;
        let low = V3(bounds.min).block();
        let high = V3(bounds.max).block();
        match thorn {
            Thorn::Stalagmite => {
                let top = (bounds.min[1] - 0.05).floor() as i32;
                let mut found = 0;
                for y in [top, top - 1] {
                    for x in low[0]..=high[0] {
                        for z in low[2]..=high[2] {
                            let state = w.state([x, y, z]);
                            if found < 4 && w.info(state).is("pointed_dripstone") {
                                self.coat_dripstone(w, [x, y, z], state, colour, amount);
                                found += 1;
                            }
                        }
                    }
                }
            }
            Thorn::Cactus => {
                let cell = |v: f64| v.floor() as i32;
                let middle = feet.plus(0.0, (bounds.max[1] - bounds.min[1]) * 0.5, 0.0);
                for x in cell(bounds.min[0] - 0.15)..=cell(bounds.max[0] + 0.15) {
                    for y in low[1]..=high[1] {
                        for z in cell(bounds.min[2] - 0.15)..=cell(bounds.max[2] + 0.15) {
                            if !w.info(w.state([x, y, z])).is("cactus") {
                                continue;
                            }
                            let corner = V3::of([x, y, z]);
                            let (dx, dz) = (middle.x() - corner.x() - 0.5, middle.z() - corner.z() - 0.5);
                            let face = match (dx.abs() > dz.abs(), dx > 0.0, dz > 0.0) {
                                (true, true, _) => Dir::East,
                                (true, false, _) => Dir::West,
                                (false, _, true) => Dir::South,
                                (false, _, false) => Dir::North,
                            };
                            let mut p = middle;
                            let axis = face.axis();
                            p.0[axis] = corner.0[axis] + if face.positive() { 15.0 / 16.0 } else { 1.0 / 16.0 };
                            p.0[1] = (middle.y() - 0.2).max(corner.y() + 0.1).min(corner.y() + 0.9);
                            let pixels = java_round((4.0 + amount * 10.0) * scale).max(2);
                            let down = Some(v3(0.0, -1.0, 0.0));
                            self.deposit(w, &Hit::new([x, y, z], face, p), colour, pixels, down, false);
                            return;
                        }
                    }
                }
            }
            Thorn::BerryBush => {
                let hit = self.shapes.trace(w, feet.plus(0.0, 0.2, 0.0), feet.plus(0.0, -1.0, 0.0));
                if let Some(hit) = hit {
                    let pixels = java_round((3.0 + amount * 6.0) * scale).max(2);
                    self.deposit(w, &hit, colour, pixels, None, false);
                }
            }
        }
    }
}
