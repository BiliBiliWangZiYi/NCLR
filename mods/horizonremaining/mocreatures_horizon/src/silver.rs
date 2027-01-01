use mod_api::{
    BlockEntityDrawContext, BlockToolModificationEvent, Host, EntityRenderState, EntityRenderer, GoalSpec, Heightmap, MobFilter,
    Registrar, ServerHost, ToolAbility, SpawnLight, SpawnPlacementRule, SpawnPlacementType,
};

pub const ID: &str = "mocreatures_horizon:silver_skeleton";

pub fn register(registrar: &mut dyn Registrar) {
    registrar.declare_entity_attributes("silver_skeleton", "minecraft:zombie", vec![
        ("minecraft:max_health".into(), 35.0),
        ("minecraft:armor".into(), 14.0),
        ("minecraft:attack_damage".into(), 7.0),
        ("minecraft:movement_speed".into(), 0.25),
        ("minecraft:follow_range".into(), 24.0),
        ("minecraft:spawn_reinforcements".into(), 0.0),
        ("minecraft:scale".into(), 2.125 / 1.95),
    ]).expect("silver skeleton attributes");
    registrar.declare_spawn_placement("silver_skeleton", SpawnPlacementRule {
        placement: SpawnPlacementType::OnGround,
        heightmap: Heightmap::MotionBlockingNoLeaves,
        spawnable_on: None,
        light: SpawnLight::Dark,
        biome_tag: Some("mocreatures_horizon:silver_skeleton_habitats".into()),
    }).expect("silver skeleton spawn placement");
}



pub const MATTOCK: &str = "mocreatures_horizon:ancient_silver_mattock";

pub fn modify_ground(host: &dyn Host, event: &mut BlockToolModificationEvent<'_>) {
    if event.tool.ability != ToolAbility::ShovelFlatten
        || !crate::scorpion_weapons::is_mattock(&event.stack.item().id(host))
        || event.tool.face == [0, -1, 0]
    {
        return;
    }
    let Some(player) = event.tool.player.and_then(|id| host.entity(id)) else { return };
    let Some(level) = player.level(host) else { return };
    let [x, y, z] = event.tool.pos;
    let Some(state) = level.block_state(host, event.tool.pos) else { return };
    let block = state.block().id(host);
    let sneaking = player.is_shift_key_down(host) == Some(true);
    let air = host.block_state_id("minecraft:air");
    if air.is_none() || level.block_state(host, [x, y + 1, z]) != air {
        return;
    }
    let after = match (sneaking, block.as_str()) {
        (false, "minecraft:farmland") | (true, "minecraft:dirt_path" | "minecraft:coarse_dirt") => "minecraft:dirt",
        (true, "minecraft:grass_block" | "minecraft:dirt") => "minecraft:farmland",
        (true, _) => {
            *event.final_state = None;
            return;
        }
        _ => return,
    };
    // Custom states still go through the normal tool transformation and wear path.
    *event.final_state = host.block_state_id(after);
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(mob) = host.entity(id).and_then(|entity| host.mob(entity)) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.7, follow_unseen: false });
    mob.add_goal(host, 8, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget {
        prey: MobFilter::Player, must_see: false, must_reach: false, interval: 10,
    });
    mob.add_target_goal(host, 3, &GoalSpec::NearestTarget {
        prey: MobFilter::Species(vec!["minecraft:iron_golem".into()]),
        must_see: true, must_reach: false, interval: 10,
    });
}

pub struct Skeleton;

impl EntityRenderer for Skeleton {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let bone = 0xc5c0ae;
        let silver = 0xabb6bf;
        let polished = 0xdfe8e8;
        let edge = 0x687c91;
        let dark = 0x2a3540;
        let stride = living.walk_animation_pos * 0.7;
        let sprint = living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        cube(draw, [-0.218, 0.916, -0.109], [0.218, 1.071, 0.117], edge);
        cube(draw, [-0.052, 0.991, -0.047], [0.052, 1.594, 0.062], bone);
        cube(draw, [-0.222, 1.316, -0.108], [0.222, 1.539, 0.149], silver);
        for rib in 0..3 {
            let y = 1.003 + rib as f32 * 0.1;
            cube(draw, [-0.150, y, 0.058], [0.150, y + 0.047, 0.137], bone);
        }
        cube(draw, [-0.127, 1.399, 0.145], [0.127, 1.442, 0.158], polished);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.127;
            let leg = [x, 0.965, 0.0];
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], stride.cos() * side * sprint * 45.0, leg);
            cube(draw, [x - 0.047, 0.067, -0.052], [x + 0.047, 0.941, 0.052], bone);
            cube(draw, [x - 0.067, 0.005, -0.053], [x + 0.067, 0.135, 0.145], edge);
            cube(draw, [x - 0.055, 0.430, 0.048], [x + 0.055, 0.581, 0.083], silver);
            draw.pop();
            let arm = side * 0.292;
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], 7.0 - stride.cos() * side * sprint * 51.0, [arm, 1.476, 0.0]);
            cube(draw, [arm - 0.047, 0.951, -0.042], [arm + 0.047, 1.477, 0.046], bone);
            cube(draw, [arm - 0.072, 1.348, -0.086], [arm + 0.072, 1.551, 0.075], silver);
            cube(draw, [arm - 0.059, 0.904, -0.061], [arm + 0.059, 1.08, 0.070], silver);
            cube(draw, [arm - 0.048, 0.930, 0.067], [arm + 0.048, 1.010, 0.085], polished);
            draw.pop();
        }
        draw.push();
        let neck = [0.0, 1.516, 0.0];
        draw.rotate_about([0.0, 1.0, 0.0], -(state.yaw - living.body_rot), neck);
        draw.rotate_about([1.0, 0.0, 0.0], state.pitch, neck);
        cube(draw, [-0.171, 1.572, -0.136], [0.171, 1.946, 0.163], bone);
        cube(draw, [-0.195, 1.827, -0.169], [0.195, 2.128, 0.138], silver);
        cube(draw, [-0.191, 1.900, 0.137], [0.191, 1.985, 0.171], polished);
        cube(draw, [-0.103, 1.574, 0.160], [0.103, 1.634, 0.180], dark);
        for x in [-0.077_f32, 0.077] {
            cube(draw, [x - 0.043, 1.724, 0.160], [x + 0.043, 1.790, 0.176], dark);
            cube(draw, [x - 0.020, 1.748, 0.173], [x + 0.020, 1.772, 0.181], 0xc9f2ef);
        }
        draw.pop();
        draw.pop();
        Ok(())
    }
}
