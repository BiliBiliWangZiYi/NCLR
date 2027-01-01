use mod_api::{BlockEntityDrawContext, EntityRenderState, EntityRenderer, GoalSpec, MobFilter, ServerHost};

pub const VARIANTS: [(&str, u32, u32, u32); 3] = [
    ("mouse_beige", 0xa9936e, 0xc6b497, 0x92705e),
    ("mouse_brown", 0x674938, 0x927454, 0x80594e),
    ("mouse_white", 0xe2ddd0, 0xf1eadd, 0xbb8c88),
];

pub fn is_mouse(kind: &str) -> bool {
    kind.strip_prefix("mocreatures_horizon:")
        .is_some_and(|path| VARIANTS.iter().any(|(name, ..)| *name == path))
}

pub fn register_goals(host: &mut dyn ServerHost, id: u32) {
    let Some(mob) = host.entity(id).and_then(|entity| host.mob(entity)) else { return };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 1, &GoalSpec::AvoidEntity {
        what: MobFilter::Player, max_dist: 4.0, walk: 1.2, sprint: 1.2,
    });
    mob.add_goal(host, 2, &GoalSpec::Panic { speed: 1.4, water_range: None });
    mob.add_goal(host, 5, &GoalSpec::Stroll {
        speed: 1.0, interval: 80, water_avoiding: None, swim: false, flying: false,
    });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer {
        range: 6.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
}

pub struct Rodent {
    pub fur: u32,
    pub belly: u32,
    pub skin: u32,
    pub rat: bool,
}

impl EntityRenderer for Rodent {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()) };
        let step = (living.walk_animation_pos * 0.6662).cos() * living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        let template_height = if self.rat { super::sizes::ZOMBIE_HEIGHT } else { super::sizes::CAT_HEIGHT };
        draw.scale([super::sizes::model_scale(living.scale, living.age_scale, template_height, 0.30); 3]);
        if self.rat { draw.scale([0.85, 1.0, 1.15]); }

        if !super::color_box(draw, [-0.126, 0.053, -0.22], [0.126, 0.237, 0.17], self.fur) {
            draw.pop();
            return Err("Missing mouse fur sprite".into());
        }
        super::color_box(draw, [-0.088, 0.044, -0.162], [0.088, 0.1, 0.165], self.belly);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -step * 24.0, [0.0, 0.11, -0.22]);
        super::color_box(draw, [-0.016, 0.094, -0.61], [0.016, 0.127, -0.20], self.skin);
        draw.pop();
        for x in [-0.105_f32, 0.105] {
            for z in [-0.169_f32, 0.114] {
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], step * x.signum() * z.signum() * 35.0, [x, 0.06, z]);
                super::color_box(draw, [x - 0.036, 0.0, z - 0.045], [x + 0.036, 0.066, z + 0.07], self.skin);
                draw.pop();
            }
        }
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, [0.0, 0.166, 0.153]);
        super::color_box(draw, [-0.074, 0.082, 0.126], [0.074, 0.217, 0.312], self.fur);
        super::color_box(draw, [-0.029, 0.125, 0.311], [0.029, 0.158, 0.33], self.skin);
        for x in [-0.105_f32, 0.105] {
            super::color_box(draw, [x - 0.052, 0.195, 0.155], [x + 0.052, 0.30, 0.184], self.fur);
            super::color_box(draw, [x - 0.034, 0.218, 0.184], [x + 0.034, 0.28, 0.189], self.skin);
            super::color_box(draw, [x * 0.68 - 0.008, 0.16, 0.256], [x * 0.68 + 0.008, 0.189, 0.283], if self.rat { 0x5c211d } else { 0x23191a });
        }
        draw.pop();
        Ok(())
    }
}
