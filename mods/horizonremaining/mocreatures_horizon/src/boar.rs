use mod_api::{
    BlockEntityDrawContext, EntityInteractEvent, EntityRenderState, EntityRenderer, GoalSpec,
    Host, HostSide, InteractionResult, LivingChangeTargetEvent, MobFilter, ServerHost,
};
use mod_api::prelude::*;

pub const ID: &str = "mocreatures_horizon:boar";

pub fn register_goals(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };

    mob.remove_goal(host, "panic");
    mob.remove_goal(host, "melee_attack");
    mob.remove_goal(host, "leap_at_target");
    mob.remove_goal(host, "breed");
    if let Some(inherited) = mob.target_goals(host) {
        for goal in inherited {
            mob.remove_target_goal(host, goal.id);
        }
    }
    mob.add_goal(host, 1, &GoalSpec::MeleeAttack { speed: 1.15, follow_unseen: false });
    mob.add_goal(host, 2, &GoalSpec::Panic { speed: 1.25, water_range: None });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget {
        prey: MobFilter::Species(vec!["minecraft:chicken".into(), "minecraft:rabbit".into()]),
        must_see: true,
        must_reach: true,
        interval: 80,
    });
}

pub fn restrict_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let entity = event.mob.entity();
    if event.new_target.is_none() || entity.kind(host).as_ref().map(|kind| kind.id(host)).as_deref() != Some(ID) {
        return;
    }
    let adult = host.living(entity).and_then(|living| living.baby(host)) == Some(false);
    let peaceful = entity.level(host).and_then(|level| level.difficulty(host)) == Some("peaceful");
    if !adult || peaceful {
        *event.new_target = None;
    }
}

pub fn handle_interact(host: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let stack = event.stack?;
    let item = match host {
        HostSide::Server(host) => stack.item().id(&*host),
        HostSide::Client(host) => stack.item().id(&*host),
    };
    matches!(
        item.as_str(),
        "minecraft:bone"
    ).then_some(InteractionResult::Consume)
}

pub struct Boar;

impl EntityRenderer for Boar {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()); };
        let fur = 0x624639;
        let dark = 0x352722;
        let muzzle = 0x825949;
        let ivory = 0xefe0b7;

        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([super::sizes::model_scale(
            living.scale, living.age_scale, super::sizes::WOLF_HEIGHT, 0.79,
        ); 3]);
        if living.is_upside_down {
            draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.36, 0.0]);
        } else if living.death_time > 0.0 {
            let angle = (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0;
            draw.rotate_about([0.0, 0.0, 1.0], angle, [0.0, 0.3, 0.0]);
        }

        if !super::color_box(draw, [-0.22, 0.27, -0.36], [0.22, 0.71, 0.29], fur) {
            draw.pop();
            return Err("Missing wild boar fur sprite".into());
        }
        super::color_box(draw, [-0.07, 0.65, -0.19], [0.07, 0.79, 0.27], dark);
        super::color_box(draw, [-0.048, 0.44, -0.45], [0.048, 0.60, -0.34], dark);

        for side in [-1.0, 1.0] {
            for end in [-1.0, 1.0] {
                let x = side * 0.143;
                let z = end * 0.239;
                let angle = (living.walk_animation_pos * 0.6662).cos()
                    * 42.0 * side * end * living.walk_animation_speed;
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], angle, [x, 0.32, z]);
                super::color_box(draw, [x - 0.063, 0.06, z - 0.066], [x + 0.063, 0.34, z + 0.066], fur);
                super::color_box(draw, [x - 0.067, 0.0, z - 0.068], [x + 0.067, 0.082, z + 0.088], dark);
                draw.pop();
            }
        }

        let pivot = [0.0, 0.54, 0.26];
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, pivot);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot, pivot);
        super::color_box(draw, [-0.166, 0.34, 0.22], [0.166, 0.67, 0.44], fur);
        super::color_box(draw, [-0.102, 0.348, 0.41], [0.102, 0.53, 0.615], muzzle);
        super::color_box(draw, [-0.105, 0.359, 0.59], [0.105, 0.51, 0.638], dark);
        for side in [-1.0, 1.0] {
            let x = side * 0.126;
            super::color_box(draw, [x - 0.047, 0.602, 0.248], [x + 0.047, 0.765, 0.333], fur);
            super::color_box(draw, [x - 0.031, 0.54, 0.426], [x + 0.031, 0.565, 0.455], dark);
            super::color_box(draw, [x - 0.029, 0.38, 0.532], [x + 0.029, 0.454, 0.579], ivory);
        }
        draw.pop();
        Ok(())
    }
}

