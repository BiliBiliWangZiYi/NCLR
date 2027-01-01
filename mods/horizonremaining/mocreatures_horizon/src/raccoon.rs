use mod_api::{BlockEntityDrawContext, EntityRenderState, EntityRenderer, Heightmap, Registrar, SpawnLight, SpawnPlacementRule, SpawnPlacementType};

pub const ID: &str = "mocreatures_horizon:raccoon";
const HEALTH: f32 = 8.0;
const ATTRIBUTES: &[(&str, f64)] = &[
    ("minecraft:max_health", HEALTH as f64),
    ("minecraft:movement_speed", 0.30),
    ("minecraft:attack_damage", 2.0),
    ("minecraft:scale", 0.525 / 0.85),
];

pub fn register(registrar: &mut dyn Registrar) {
    registrar.declare_entity_attributes("raccoon", "minecraft:wolf",
        ATTRIBUTES.iter().map(|&(key, value)| (key.into(), value)).collect())
        .expect("raccoon attributes");
    registrar.declare_spawn_placement("raccoon", SpawnPlacementRule {
        placement: SpawnPlacementType::OnGround,
        heightmap: Heightmap::MotionBlockingNoLeaves,
        spawnable_on: Some("minecraft:animals_spawnable_on".into()),
        light: SpawnLight::Any,
        biome_tag: Some("mocreatures_horizon:raccoon_habitat".into()),
    }).expect("raccoon habitat");
}

pub struct Raccoon;

impl EntityRenderer for Raccoon {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let gray = 0x82796d;
        let dark = 0x302e32;
        let silver = 0xbfb5a3;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        cube(draw, [-0.170, 0.139, -0.237], [0.170, 0.390, 0.180], gray);
        cube(draw, [-0.137, 0.138, -0.192], [0.137, 0.205, 0.192], 0xa4998a);
        let gait = living.walk_animation_pos * 0.6;
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.117;
            for (phase, z) in [(0.0, -0.150_f32), (std::f32::consts::PI, 0.124)] {
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], (gait + phase).sin() * side * living.walk_animation_speed * 35.0, [x, 0.20, z]);
                cube(draw, [x - 0.052, 0.025, z - 0.044], [x + 0.052, 0.218, z + 0.047], gray);
                cube(draw, [x - 0.054, 0.012, z - 0.057], [x + 0.054, 0.068, z + 0.074], dark);
                draw.pop();
            }
        }
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], gait.sin() * 12.0, [0.0, 0.25, -0.225]);
        draw.rotate_about([1.0, 0.0, 0.0], 13.0, [0.0, 0.25, -0.225]);
        for band in 0..8 {
            let z = -0.23 - band as f32 * 0.048;
            let width = 0.075 - band as f32 * 0.004;
            cube(draw, [-width, 0.251 - width, z - 0.048], [width, 0.251 + width, z],
                if band % 2 == 0 { silver } else { dark });
        }
        draw.pop();
        draw.push();
        let neck = [0.0, 0.32, 0.16];
        draw.rotate_about([0.0, 1.0, 0.0], -(state.yaw - living.body_rot), neck);
        draw.rotate_about([1.0, 0.0, 0.0], state.pitch, neck);
        cube(draw, [-0.144, 0.254, 0.133], [0.144, 0.466, 0.327], gray);
        cube(draw, [-0.105, 0.251, 0.319], [0.105, 0.338, 0.408], silver);
        cube(draw, [-0.039, 0.306, 0.397], [0.039, 0.352, 0.425], dark);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.092;
            cube(draw, [x - 0.049, 0.326, 0.317], [x + 0.049, 0.408, 0.339], dark);
            cube(draw, [x - 0.018, 0.363, 0.336], [x + 0.018, 0.390, 0.342], 0x0e0b0d);
            cube(draw, [x - 0.046, 0.407, 0.318], [x + 0.046, 0.428, 0.331], silver);
            cube(draw, [x - 0.037, 0.451, 0.165], [x + 0.037, 0.525, 0.234], gray);
            cube(draw, [x - 0.023, 0.470, 0.232], [x + 0.023, 0.511, 0.239], 0xc19d8f);
        }
        draw.pop();
        draw.pop();
        Ok(())
    }
}


