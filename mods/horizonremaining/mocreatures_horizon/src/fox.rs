use mod_api::{
    BlockEntityDrawContext, EntityRenderState, EntityRenderer, Heightmap, Registrar, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType,
};

pub const RED: &str = "mocreatures_horizon:fox_red";
pub const SNOW: &str = "mocreatures_horizon:fox_snow";

pub fn is_fox(kind: &str) -> bool {
    matches!(kind, RED | SNOW)
}

pub fn register(registrar: &mut dyn Registrar) {
    for name in ["fox_red", "fox_snow"] {
        registrar.declare_entity_attributes(name, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), 8.0),
            ("minecraft:movement_speed".into(), 0.30),
            ("minecraft:attack_damage".into(), 3.0),
        ]).expect("fox attributes");
        registrar.declare_spawn_placement(name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("minecraft:animals_spawnable_on".into()),
            light: SpawnLight::Any,
            biome_tag: Some(format!("mocreatures_horizon:{name}_habitat").into()),
        }).expect("fox habitat");
    }
}

pub struct Fox {
    pub snowy: bool,
}

impl EntityRenderer for Fox {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let (fur, upper, pale, socks) = if self.snowy {
            (0xdadbdd, 0xececf1, 0xf7f8fb, 0xa59da7)
        } else {
            (0xbf531e, 0xd16c32, 0xeedcc5, 0x3d292a)
        };
        let stride = living.walk_animation_pos * 0.62;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        cube(draw, [-0.159, 0.257, -0.365], [0.159, 0.597, 0.238], fur);
        cube(draw, [-0.135, 0.518, -0.342], [0.135, 0.630, 0.201], upper);
        cube(draw, [-0.126, 0.246, -0.248], [0.126, 0.317, 0.263], pale);
        cube(draw, [-0.127, 0.298, 0.161], [0.127, 0.551, 0.300], pale);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.109;
            for (phase, z) in [(0.0, -0.255_f32), (std::f32::consts::PI, 0.164)] {
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], (stride + phase).sin() * side * living.walk_animation_speed * 40.0, [x, 0.294, z]);
                cube(draw, [x - 0.060, 0.128, z - 0.075], [x + 0.060, 0.344, z + 0.058], fur);
                cube(draw, [x - 0.045, 0.005, z - 0.041], [x + 0.045, 0.172, z + 0.078], socks);
                draw.pop();
            }
        }
        draw.push();
        let tail = [0.0, 0.444, -0.35];
        draw.rotate_about([0.0, 1.0, 0.0], stride.sin() * 16.0, tail);
        draw.rotate_about([1.0, 0.0, 0.0], -26.0, tail);
        cube(draw, [-0.099, 0.355, -0.806], [0.099, 0.528, -0.338], fur);
        cube(draw, [-0.114, 0.338, -0.907], [0.114, 0.537, -0.663], upper);
        cube(draw, [-0.083, 0.363, -0.995], [0.083, 0.513, -0.859], pale);
        draw.pop();
        draw.push();
        let neck = [0.0, 0.502, 0.222];
        draw.rotate_about([0.0, 1.0, 0.0], -(state.yaw - living.body_rot), neck);
        draw.rotate_about([1.0, 0.0, 0.0], state.pitch, neck);
        cube(draw, [-0.179, 0.408, 0.184], [0.179, 0.692, 0.462], upper);
        cube(draw, [-0.158, 0.403, 0.413], [0.158, 0.486, 0.491], pale);
        cube(draw, [-0.111, 0.444, 0.442], [0.111, 0.555, 0.550], fur);
        cube(draw, [-0.075, 0.447, 0.524], [0.075, 0.511, 0.603], pale);
        cube(draw, [-0.047, 0.487, 0.587], [0.047, 0.541, 0.620], 0x19181c);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.117;
            cube(draw, [x - 0.027, 0.551, 0.459], [x + 0.027, 0.577, 0.472], 0x201b1a);
            cube(draw, [x - 0.058, 0.651, 0.219], [x + 0.058, 0.796, 0.324], socks);
            cube(draw, [x - 0.036, 0.775, 0.235], [x + 0.036, 0.859, 0.309], socks);
            cube(draw, [x - 0.034, 0.670, 0.320], [x + 0.034, 0.775, 0.329], pale);
        }
        draw.pop();
        draw.pop();
        Ok(())
    }
}
