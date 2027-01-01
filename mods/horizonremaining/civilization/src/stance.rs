//! One server-side step into reach of a world-space animation. Never keep
//! teleporting a player who is walking away, or bypass a blocked approach.
use mod_api::*;

type Point = [f64; 3];
type Pos = [i32; 3];

#[derive(Clone, Copy)]
pub enum Task {
    Drill,
    Chop,
}

impl Task {
    fn aim(self, [x, y, z]: Pos) -> Point {
        [
            x as f64 + 0.5,
            y as f64
                + match self {
                    Self::Drill => 0.12,
                    Self::Chop => 0.5,
                },
            z as f64 + 0.5,
        ]
    }
    pub fn close(self, feet: Point, pos: Pos) -> bool {
        let [x, y, z] = self.aim(pos);
        let distance = (x - feet[0]).hypot(z - feet[2]);
        match self {
            Self::Drill => distance <= 1.001 && (y - feet[1] - 0.12).abs() <= 0.51,
            Self::Chop => distance <= 2.001 && (y - feet[1] - 1.35).abs() <= 1.25,
        }
    }

    pub fn start(self, h: &mut dyn ServerHost, p: PlayerRef, pos: Pos) -> bool {
        if self.approach(h, p, pos).is_some() {
            return true;
        }
        let _ = p.action_bar(h, crate::lang::tr("action.civilization.no_footing"));
        false
    }

    fn approach(self, h: &mut dyn ServerHost, p: PlayerRef, pos: Pos) -> Option<()> {
        let e = p.entity();
        let l = p.level(h)?;
        let from = e.position(h)?;
        if e.is_passenger(h)? || e.is_vehicle(h)? || !e.on_ground(h)? {
            return None;
        }
        if self.close(from, pos) {
            return Some(());
        }
        let eye = e.eye_position(h)?;
        let aim = self.aim(pos);
        let height = eye[1] - from[1];
        let [dx, dz] = [aim[0] - from[0], aim[2] - from[2]];
        let distance = dx.hypot(dz);
        if distance > 6. || distance < 0.01 {
            return None;
        }
        let border = l.world_border(h)?;
        let to = self.destination(from, pos, |a, b| {
            safe(h, l, e, border, a, b).unwrap_or(false)
        })?;
        let eyes = [to[0], to[1] + height, to[2]];
        let hit = l.clip(h, eyes, aim, ClipBlock::Outline, ClipFluid::None)?;
        if hit.miss || hit.block != pos || hit.world_border {
            return None;
        }
        let yaw = (-dx).atan2(dz).to_degrees() as f32;
        let pitch = (eyes[1] - aim[1])
            .atan2((aim[0] - to[0]).hypot(aim[2] - to[2]))
            .to_degrees() as f32;
        if !e.teleport_to(h, to, Some([yaw, pitch])) {
            return None;
        }
        let _ = e.set_velocity(h, [0.; 3]);
        Some(())
    }

    fn destination(
        self,
        from: Point,
        pos: Pos,
        mut clear: impl FnMut(Point, Point) -> bool,
    ) -> Option<Point> {
        let [x, _, z] = self.aim(pos);
        let (dx, dz) = (from[0] - x, from[2] - z);
        let distance = dx.hypot(dz);
        let radius = match self {
            Self::Drill => 1.,
            Self::Chop => 1.6,
        };
        if distance <= radius {
            return None;
        }
        let end = [
            x + dx * radius / distance,
            from[1],
            z + dz * radius / distance,
        ];
        if !self.close(end, pos) {
            return None;
        }
        let n = ((distance - radius) * 8.).ceil() as usize;
        let mut last = from;
        for i in 1..=n {
            let next = std::array::from_fn(|j| from[j] + (end[j] - from[j]) * i as f64 / n as f64);
            if !clear(last, next) {
                return None;
            }
            last = next;
        }
        Some(end)
    }
}

fn safe(
    h: &dyn ServerHost,
    l: LevelRef,
    e: EntityRef,
    border: [f64; 4],
    a: Point,
    b: Point,
) -> Option<bool> {
    let y = b[1];
    let x0 = a[0].min(b[0]) - 0.3;
    let z0 = a[2].min(b[2]) - 0.3;
    let x1 = a[0].max(b[0]) + 0.3;
    let z1 = a[2].max(b[2]) + 0.3;
    if x0 < border[0]
        || z0 < border[1]
        || x1 > border[2]
        || z1 > border[3]
        || l.has_collisions(h, [x0, y + 0.0001, z0, x1, y + 1.8, z1])?
        || !l.has_collisions(
            h,
            [
                b[0] - 0.01,
                y - 0.03,
                b[2] - 0.01,
                b[0] + 0.01,
                y,
                b[2] + 0.01,
            ],
        )?
    {
        return Some(false);
    }
    for other in l.entities_in(h, [x0, y, z0], [x1, y + 1.8, z1])? {
        if other.id() != e.id() && other.is_alive(h)? && other.kind(h)?.id(h) != "minecraft:item" {
            return Some(false);
        }
    }
    for x in x0.floor() as i32..=x1.floor() as i32 {
        for z in z0.floor() as i32..=z1.floor() as i32 {
            for by in (y - 0.01).floor() as i32..=(y + 1.799).floor() as i32 {
                let cell = [x, by, z];
                let fluid = l.fluid_height(h, cell)? as f64;
                let id = l.block_state(h, cell)?.block().id(h);
                if matches!(
                    id.as_str(),
                    "minecraft:fire"
                        | "minecraft:soul_fire"
                        | "minecraft:magma_block"
                        | "minecraft:cactus"
                        | "minecraft:campfire"
                        | "minecraft:soul_campfire"
                        | "minecraft:powder_snow"
                        | "minecraft:sweet_berry_bush"
                        | "minecraft:wither_rose"
                        | "minecraft:nether_portal"
                        | "minecraft:end_portal"
                        | "minecraft:end_gateway"
                        | "minecraft:pointed_dripstone"
                ) || (fluid > 0. && by as f64 + fluid > y)
                {
                    return Some(false);
                }
            }
        }
    }
    Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Task::*;
    #[test]
    fn approach_keeps_direction_and_stops_in_reach() {
        let from = [3.5, 64., 4.5];
        for (task, pos, radius) in [(Drill, [0, 64, 0], 1.), (Chop, [0, 65, 0], 1.6)] {
            let end = task
                .destination(from, pos, |a, b| {
                    assert_eq!(b[1], 64.);
                    assert!((a[0] - b[0]).hypot(a[2] - b[2]) <= 0.1250001);
                    true
                })
                .unwrap();
            assert!((end[0] - 0.5 - radius * 0.6).abs() < 1e-8);
            assert!((end[2] - 0.5 - radius * 0.8).abs() < 1e-8);
            assert!(task.close(end, pos));
            assert!(!task.close(from, pos));
        }
    }

    #[test]
    fn no_jump_across_a_gap_or_up_to_a_high_target() {
        for task in [Chop, Drill] {
            let from = [0.5, 10., 4.5];
            assert_eq!(
                task.destination(from, [0, 10, 0], |_, b| b[2].floor() != 3.),
                None
            );
            assert_eq!(task.destination(from, [0, 13, 0], |_, _| true), None);
        }
    }

    #[test]
    fn reach_is_measured_to_the_centre_and_includes_the_edge() {
        let pos = [0, 5, 0];
        assert!(Chop.close([0.5, 5., 2.5], pos));
        assert!(!Chop.close([0.5, 5., 2.51], pos));
        assert!(Drill.close([0.5, 5., 1.5], pos));
        assert!(!Drill.close([0.5, 5., 1.51], pos));
        assert!(!Drill.close([0.5, 6., 1.5], pos));
    }
}
