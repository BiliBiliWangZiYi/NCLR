use mod_api::{
    BlockEntityDrawContext, EntityRenderState, EntityRenderer, GameMode, GoalSpec, Heightmap,
    Registrar, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType,
};

#[derive(Clone, Copy)]
pub struct Crab { shell: u32, accent: u32 }

pub const TYPES: &[(&str, Crab)] = &[
    ("crab_blue", Crab { shell: 0x43667a, accent: 0x8faeb6 }),
    ("crab_green", Crab { shell: 0x647443, accent: 0x9caa6c }),
    ("crab_red", Crab { shell: 0xb54c3b, accent: 0xe88757 }),
    ("crab_russet", Crab { shell: 0x975c3c, accent: 0xbf8b51 }),
    ("crab_spotted", Crab { shell: 0xa77655, accent: 0x644032 }),
];

pub fn is_crab(kind: &str) -> bool {
    kind.strip_prefix("mocreatures_horizon:")
        .is_some_and(|path| TYPES.iter().any(|(name, _)| *name == path))
}

pub fn register(registrar: &mut dyn Registrar) {
    for &(id, _) in TYPES {
        registrar.declare_entity_attributes(id, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), 6.0),
            ("minecraft:armor".into(), 2.0),
            ("minecraft:movement_speed".into(), 0.30),
            ("minecraft:attack_damage".into(), 1.5),
            ("minecraft:scale".into(), 0.30 / 0.85),
        ]).expect("crab attributes");
        registrar.declare_spawn_placement(id, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("mocreatures_horizon:crab_spawnable_on".into()),
            light: SpawnLight::Any,
            biome_tag: Some("mocreatures_horizon:crab_habitats".into()),
        }).expect("crab spawn placement");
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return };
    let Some(mob) = host.mob(entity) else { return };
    super::sizes::restore_wolf_max_health(host, entity, 6.0);
    let _ = entity.set_air_supply(host, 300);
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 1, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: true });
    mob.add_goal(host, 4, &GoalSpec::Stroll {
        speed: 1.0, interval: 60, water_avoiding: None, swim: false, flying: false,
    });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer {
        range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    mob.add_goal(host, 7, &GoalSpec::RandomLookAround);
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
}

pub fn before_tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return };
    let Some(mob) = host.mob(entity) else { return };
    let Some(level) = entity.level(host) else { return };
    let Some(time) = level.game_time(host) else { return };

    if (time + i64::from(id)) % 8 == 0 && entity.is_in_water(host) == Some(true) {
        super::sizes::restore_wolf_max_health(host, entity, 6.0);
    let _ = entity.set_air_supply(host, 300);
    }
    super::climbing::before_tick(host, id);
    if (time + i64::from(id)) % 3 != 0 || level.difficulty(host) == Some("peaceful")
        || mob.target(host).is_some() || host.living(entity).and_then(|living| living.alive(host)) != Some(true) {
        return;
    }

    let Some(pos) = entity.position(host) else { return };
    for player in level.online_players(host).unwrap_or_default() {
        if !matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)) { continue; }
        let target = player.entity();
        let Some(at) = target.position(host) else { continue };
        let horizontal = (at[0] - pos[0]).hypot(at[2] - pos[2]);
        if horizontal > 0.66 || at[1] > pos[1] + 0.30 || at[1] < pos[1] - 1.7 { continue; }
        let _ = target.hurt(host, "minecraft:mob_attack", 1.5, Some(entity), Some(entity));
    }
}

impl EntityRenderer for Crab {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()) };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], 90.0 - living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        super::color_box(draw, [-0.132, 0.068, -0.107], [0.132, 0.207, 0.11], self.shell);
        super::color_box(draw, [-0.105, 0.074, -0.085], [0.105, 0.095, 0.124], self.accent);
        for side in [-1.0_f32, 1.0] {
            draw.push();
            draw.scale([side, 1.0, 1.0]);
            for (index, z) in [-0.092_f32, -0.042, 0.014, 0.069].into_iter().enumerate() {
                let lift = (living.walk_animation_pos * 0.63 + index as f32 * 1.35).cos() * living.walk_animation_speed * 23.0;
                draw.push();
                draw.rotate_about([0.0, 0.0, 1.0], lift * side, [0.121, 0.087, z]);
                super::color_box(draw, [0.108, 0.066, z - 0.015], [0.199, 0.095, z + 0.013], self.shell);
                super::color_box(draw, [0.177, 0.001, z - 0.016], [0.206, 0.076, z + 0.013], self.accent);
                draw.pop();
            }
            super::color_box(draw, [0.052, 0.176, 0.097], [0.073, 0.229, 0.129], self.accent);
            super::color_box(draw, [0.047, 0.214, 0.102], [0.077, 0.239, 0.138], 0x231d1b);
            super::color_box(draw, [0.103, 0.079, 0.074], [0.216, 0.113, 0.133], self.shell);
            super::color_box(draw, [0.149, 0.069, 0.117], [0.232, 0.149, 0.172], self.accent);
            super::color_box(draw, [0.146, 0.118, 0.163], [0.19, 0.156, 0.21], self.shell);
            super::color_box(draw, [0.176, 0.068, 0.163], [0.214, 0.099, 0.202], self.shell);
            draw.pop();
        }
        draw.pop();
        Ok(())
    }
}
