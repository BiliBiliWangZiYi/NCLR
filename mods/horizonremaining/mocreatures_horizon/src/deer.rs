use mod_api::{
    BlockEntityDrawContext, EntityPart, EntityRenderState, EntityRenderer, Goal, GoalContext,
    GoalFlags, GoalRegistrar, RandomSource,
};

const FLEE_RANGE_SQUARED: f64 = 36.0;

pub struct DeerGoals;

#[mod_api::horizon_part]
impl EntityPart for DeerGoals {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        goals.add_goal(0, FleePlayers::default());
    }
}

#[derive(Default)]
struct FleePlayers {
    destination: [f64; 3],
    next_scan: u8,
    ticks_left: u8,
}

impl Goal for FleePlayers {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }

    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        if self.next_scan > 0 {
            self.next_scan -= 1;
            return false;
        }

        self.next_scan = 10 + cx.random().next_int_bound(8).unwrap_or(0) as u8;
        let deer = cx.mob().entity();
        let host = cx.host();
        let Some(origin) = deer.position(host) else { return false; };
        let Some(level) = deer.level(host) else { return false; };
        let Some(players) = level.online_players(host) else { return false; };

        let mut nearest = FLEE_RANGE_SQUARED;
        for player in players {
            let Some(at) = player.entity().position(host) else { continue; };
            let dx = origin[0] - at[0];
            let dz = origin[2] - at[2];
            let y = origin[1] - at[1];
            let distance = dx * dx + dz * dz;
            let proximity = distance + y * y;
            if proximity < nearest && distance > 0.01 {
                nearest = proximity;
                let distance = distance.sqrt();
                self.destination = [
                    origin[0] + 9.0 * dx / distance,
                    origin[1],
                    origin[2] + 9.0 * dz / distance,
                ];
            }
        }
        nearest < FLEE_RANGE_SQUARED
    }

    fn start(&mut self, cx: &mut GoalContext<'_>) {
        self.ticks_left = if cx.move_to(self.destination, 1.20) { 22 } else { 0 };
    }

    fn tick(&mut self, _: &mut GoalContext<'_>) {
        self.ticks_left = self.ticks_left.saturating_sub(1);
    }

    fn can_continue(&mut self, _: &mut GoalContext<'_>) -> bool {
        self.ticks_left > 0
    }
}

pub struct Deer {
    pub antlers: bool,
}

impl EntityRenderer for Deer {
    fn submit(&self, e: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &e.living else { return Ok(()); };
        let fur = 0x8a5834;
        let pale = 0xc69b76;
        let dark = 0x352920;
        let horn = 0xa79164;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([super::sizes::model_scale(
            living.scale, living.age_scale, super::sizes::TRADER_HEIGHT, 1.52,
        ); 3]);

        if !super::color_box(draw, [-0.22, 0.58, -0.47], [0.22, 1.02, 0.47], fur) {
            draw.pop();
            return Err("Missing deer fur sprite".into());
        }
        super::color_box(draw, [-0.17, 0.57, -0.42], [0.17, 0.71, 0.40], pale);
        super::color_box(draw, [-0.08, 0.78, -0.58], [0.08, 0.93, -0.43], pale);

        for side in [-1.0, 1.0] {
            for end in [-1.0, 1.0] {
                let x = side * 0.15;
                let z = end * 0.34;
                let swing = (living.walk_animation_pos * 0.6662).cos()
                    * 40.0 * side * end * living.walk_animation_speed;
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], swing, [x, 0.69, z]);
                super::color_box(draw, [x - 0.046, 0.10, z - 0.061], [x + 0.046, 0.70, z + 0.061], fur);
                super::color_box(draw, [x - 0.047, 0.0, z - 0.060], [x + 0.047, 0.15, z + 0.080], dark);
                draw.pop();
            }
        }

        super::color_box(draw, [-0.13, 0.84, 0.28], [0.13, 1.27, 0.49], fur);
        let neck = [0.0, 1.19, 0.39];
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, neck);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot, neck);
        super::color_box(draw, [-0.132, 1.14, 0.30], [0.132, 1.43, 0.56], fur);
        super::color_box(draw, [-0.091, 1.12, 0.52], [0.091, 1.29, 0.71], pale);
        super::color_box(draw, [-0.086, 1.24, 0.68], [0.086, 1.30, 0.73], dark);
        super::color_box(draw, [-0.136, 1.32, 0.501], [0.136, 1.365, 0.537], dark);

        for side in [-1.0, 1.0] {
            let x = 0.155 * side;
            super::color_box(draw, [x - 0.066, 1.36, 0.269], [x + 0.066, 1.52, 0.362], fur);
            if self.antlers {
                let x = 0.104 * side;
                super::color_box(draw, [x - 0.029, 1.42, 0.377], [x + 0.029, 1.77, 0.442], horn);
                super::color_box(draw, [x - 0.028, 1.57, 0.24], [x + 0.028, 1.63, 0.42], horn);
                super::color_box(draw, [x - 0.028, 1.59, 0.24], [x + 0.028, 1.69, 0.29], horn);
            }
        }
        draw.pop();
        Ok(())
    }
}
