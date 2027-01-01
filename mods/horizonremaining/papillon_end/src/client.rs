//! Draws the creatures: their models are data (`models.rs`, written by `tools/models.py`), with the
//! simple motions in it; the bosses' gestures are here.
use crate::bosses::{CASTING, OPEN, SEGMENTS, Trail};
use crate::util::{V3, lock, sub};
use mod_api::{
    BlockEntityDrawContext, CubeListBuilder, EntityRenderState, EntityRenderer, EntityRenderers, LayerDefinition, MeshDefinition,
    ModelPart, PartPose, Pose, serde_json::Value,
};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Model {
    scale: f32,
    texture: [u32; 2],
    parts: Vec<Part>,
}
#[derive(Clone)]
struct Part {
    name: String,
    parent: Option<String>,
    at: [f32; 3],
    turn: [f32; 3],
    /// (channel, amount, speed, phase, drive)
    moves: Vec<(String, f32, f32, f32, String)>,
    look: bool,
    /// [u, v, x, y, z, width, height, depth], mirrored
    boxes: Vec<([f32; 8], bool)>,
}

fn numbers<const N: usize>(value: &Value) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    for (i, n) in out.iter_mut().enumerate() {
        *n = value.get(i)?.as_f64()? as f32;
    }
    Some(out)
}
fn read_part(part: &Value) -> Option<Part> {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let list = |key: &str| part[key].as_array().cloned().unwrap_or_default();
    let motion = |m: &Value| {
        let number = |i: usize| Some(m.get(i)?.as_f64()? as f32);
        Some((text(&m[0])?, number(1)?, number(2)?, number(3)?, text(&m[4])?))
    };
    Some(Part {
        name: text(&part["name"])?,
        parent: text(&part["parent"]),
        at: numbers(&part["at"])?,
        turn: numbers(&part["turn"])?,
        moves: list("move").iter().map(motion).collect::<Option<_>>()?,
        look: part["look"] == true,
        boxes: list("boxes").iter().map(|b| Some((numbers(b)?, b[8].as_bool()?))).collect::<Option<_>>()?,
    })
}
/// The models by name; `None` when the file is not as `tools/models.py` writes it.
fn read_models() -> Option<HashMap<String, Model>> {
    let file: Value = mod_api::serde_json::from_str(crate::models::MODELS).ok()?;
    let model = |(name, m): (&String, &Value)| {
        let [width, height] = numbers::<2>(&m["texture"])?.map(|n| n as u32);
        let parts = m["parts"].as_array()?.iter().map(read_part).collect::<Option<_>>()?;
        Some((name.clone(), Model { scale: m["scale"].as_f64()? as f32, texture: [width, height], parts }))
    };
    file.as_object()?.iter().map(model).collect()
}

fn build(model: &Model) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let mut ids = HashMap::new();
    for part in &model.parts {
        let mut cubes = CubeListBuilder::create();
        for &([u, v, x, y, z, w, h, d], mirrored) in &part.boxes {
            cubes = cubes.tex_offs(u as i32, v as i32).add_box_mirrored([x, y, z], [w, h, d], mirrored);
        }
        let parent = part.parent.as_ref().and_then(|p| ids.get(p).copied()).unwrap_or_else(|| mesh.root());
        let ([x, y, z], [a, b, c]) = (part.at, part.turn);
        ids.insert(
            part.name.clone(),
            mesh.add_or_replace_child(parent, &part.name, cubes, PartPose::offset_and_rotation(x, y, z, a, b, c)),
        );
    }
    LayerDefinition::create(mesh, model.texture[0], model.texture[1]).bake_root()
}

/// Which gestures a creature has besides its model's own motions.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    None,
    Dragon,
    Queen,
    Guardian,
    Worm,
}
/// What the client remembers of one creature between frames.
struct Memory {
    age: f32,
    pose: Pose,
    /// Age at which the pose began.
    since: f32,
    /// How far the queen's shell or the worm's jaws are open, 0 to 1.
    open: f32,
    trail: Trail,
}
struct Drawn {
    model: Model,
    sprite: String,
    act: Act,
    scale: f32,
    root: Mutex<ModelPart>,
    memory: Mutex<HashMap<u32, Memory>>,
}

pub fn register(renderers: &mut dyn EntityRenderers) {
    // Built from this mod's own file: a mistake in it is caught by the test below.
    let mut models = read_models().unwrap_or_default();
    let shade = [("void_shade", "void_guardian", Act::Guardian, 1.2)];
    let dragons = ["aurora_dragon", "void_dragon", "obsidian_dragon"].map(|d| (d, "dragon", Act::Dragon, 1.0));
    let mut add = |kind: &str, model: Model, act: Act, scale: f32| {
        let root = Mutex::new(build(&model));
        let sprite = format!("papillon_end:entity/{kind}");
        let drawn = Drawn { model, sprite, act, scale, root, memory: Mutex::default() };
        renderers.register(format!("papillon_end:{kind}"), Arc::new(drawn));
    };
    for (kind, like, act, scale) in shade.into_iter().chain(dragons) {
        if let Some(model) = models.get(like) {
            add(kind, model.clone(), act, scale);
        }
    }
    models.remove("dragon");
    for (kind, model) in models {
        let (act, scale) = match kind.as_str() {
            "shulker_queen" => (Act::Queen, 1.0),
            "void_worm" => (Act::Worm, 1.0),
            "void_guardian" => (Act::Guardian, 1.7),
            _ => (Act::None, 1.0),
        };
        add(&kind, model, act, scale);
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Calls `f` on every part under `part`, back in its own pose first.
fn each(part: &mut ModelPart, f: &mut dyn FnMut(&str, &mut ModelPart)) {
    for (name, child) in part.children_mut() {
        child.reset_pose();
        f(name, child);
        each(child, f);
    }
}

impl EntityRenderer for Drawn {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()) };
        // The great fliers face where they go; a body of their template's would lag behind.
        let turned = if matches!(self.act, Act::None | Act::Guardian) { living.body_rot } else { entity.yaw };
        let scale = living.scale * self.model.scale * self.scale * if living.is_baby { 0.5 } else { 1.0 };
        let (age, walked, pace) = (entity.age, living.walk_animation_pos, living.walk_animation_speed.min(1.0));
        let (look_yaw, look_pitch) = (living.y_rot.to_radians(), living.x_rot.to_radians());

        let mut body = [[0.0f32; 5]; SEGMENTS];
        let (open, since) = {
            let mut memory = lock(&self.memory);
            if memory.len() > 256 {
                memory.retain(|_, m| (m.age - age).abs() < 1200.0);
            }
            let fresh = || Memory { age, pose: living.pose, since: age, open: 0.0, trail: Trail::default() };
            let m = memory.entry(entity.id).or_insert_with(fresh);
            if age < m.age {
                *m = fresh();
            }
            let target = f32::from(u8::from(living.pose == OPEN));
            m.open += (target - m.open).clamp(-0.12 * (age - m.age), 0.12 * (age - m.age));
            m.age = age;
            if m.pose != living.pose {
                (m.pose, m.since) = (living.pose, age);
            }
            if self.act == Act::Worm {
                // Entity transforms are unavailable in this WASM SDK; render a straight body.
                let _ = &mut body;
            }
            (m.open, age - m.since)
        };
        let gesture = |pose: Pose, length: f32| if living.pose == pose { (1.0 - since / length).max(0.0) } else { 0.0 };
        let (attack, cast) = (gesture(OPEN, 14.0), gesture(CASTING, 30.0));

        let mut root = lock(&self.root);
        each(&mut root, &mut |name, part| {
            if let Some(spec) = self.model.parts.iter().find(|p| p.name == name) {
                for (channel, amount, speed, phase, drive) in &spec.moves {
                    let by = match drive.as_str() {
                        "walk" => amount * (walked * speed + phase).sin() * pace,
                        "spin" => age * speed,
                        _ => amount * (age * speed + phase).sin(),
                    };
                    match channel.as_str() {
                        "x" => part.x += by,
                        "y" => part.y += by,
                        "xRot" => part.x_rot += by,
                        "yRot" => part.y_rot += by,
                        _ => part.z_rot += by,
                    }
                }
                if spec.look {
                    part.y_rot += look_yaw;
                    part.x_rot += look_pitch;
                }
            }
            match self.act {
                Act::None => {}
                Act::Dragon => dragon(name, part, age),
                Act::Queen => queen(name, part, age, open),
                Act::Guardian => guardian(name, part, age, (walked, pace), (attack, cast)),
                Act::Worm => worm(name, part, age, open, entity.pitch.to_radians(), &body),
            }
        });

        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -turned, [0.0; 3]);
        // The great ones sink and fade in smoke; the others fall on their side.
        if living.death_time > 0.0 && matches!(self.act, Act::None | Act::Guardian) {
            let fallen = ((living.death_time - 1.0).max(0.0) / 20.0 * 1.6).sqrt().min(1.0);
            draw.rotate_about([0.0, 0.0, 1.0], fallen * 90.0, [0.0; 3]);
        }
        draw.scale([scale, -scale, -scale]);
        draw.translate([0.0, -1.501, 0.0]);
        let known = draw.model_part(&root, &self.sprite, if living.has_red_overlay { 0xFF8080 } else { 0xFFFFFF });
        draw.pop();
        if known { Ok(()) } else { Err(format!("no {} sprite", self.sprite)) }
    }
}

fn dragon(name: &str, part: &mut ModelPart, t: f32) {
    match name {
        "body" => part.y -= (t * 0.22).sin() * 1.5,
        "neck" => part.x_rot = 0.1 + (t * 0.1).sin() * 0.08,
        "neck2" => part.x_rot = 0.05 + (t * 0.1 - 0.5).sin() * 0.06,
        "head" => part.x_rot = -0.15,
        "jaw" => part.x_rot = 0.12 + (t * 0.15).sin().max(0.0) * 0.3,
        _ => {}
    }
}
fn queen(name: &str, part: &mut ModelPart, t: f32, open: f32) {
    let bob = (t * 0.08).sin();
    let index = name.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0u8);
    let i = f32::from(index);
    match name.trim_end_matches(|c: char| c.is_ascii_digit()) {
        "shell" => part.y += bob,
        "lid" => part.x_rot = -open * 1.15,
        // The face rises out of the shell.
        "core" => (part.y, part.y_rot) = (-6.0 - open * 9.0, (t * 0.05).sin() * 0.15),
        "tentacle" => {
            let (wave, outward) = (t * 0.09 + i * 1.7, 0.25 + open * 0.35);
            part.y += bob;
            part.x_rot = if index < 2 { outward } else { -outward } + wave.sin() * 0.25;
            part.z_rot = if index % 2 == 0 { -outward } else { outward } + wave.cos() * 0.2;
        }
        "shard" => {
            let angle = t * 0.04 + i * TAU / 3.0;
            part.set_pos(angle.cos() * 21.0, 8.0 + (t * 0.1 + i * 2.0).sin() * 2.5, angle.sin() * 21.0);
            part.set_rotation(0.0, FRAC_PI_2 - angle, 0.25);
        }
        _ => {}
    }
}
/// `attack` and `cast` start at 1 and fall to 0.
fn guardian(name: &str, part: &mut ModelPart, t: f32, (walked, pace): (f32, f32), (attack, cast): (f32, f32)) {
    let swing = (walked * 0.6662 + PI).cos() * 0.6 * pace;
    let raised = ((cast * 1.3).min(1.0) * FRAC_PI_2).sin();
    match name {
        "body" => part.y_rot = (attack * PI).sin() * -0.25,
        "halo" => part.z_rot = t * 0.02 + (1.0 - cast) * cast * 6.0,
        "cape" => part.x_rot = 0.08 + pace * 0.5 + (t * 0.06).sin() * 0.04,
        "left_arm" => {
            part.x_rot = mix(-swing, -2.7, raised);
            part.z_rot = mix(-0.08 - (t * 0.07).sin() * 0.04, -0.45, raised);
        }
        // Up over the head, then a heavy cut down.
        "right_arm" if attack > 0.0 => {
            part.x_rot = if attack > 0.55 { mix(-2.9, -0.35, (attack - 0.55) / 0.45) } else { mix(0.4, -2.9, attack / 0.55) };
            part.y_rot = (1.0 - attack) * 0.4;
        }
        "right_arm" => {
            part.x_rot = mix(-0.35 - swing * 0.5, -2.4, raised);
            part.z_rot = mix(0.08, 0.45, raised);
        }
        _ => {}
    }
}
fn worm(name: &str, part: &mut ModelPart, t: f32, open: f32, pitch: f32, body: &[[f32; 5]; SEGMENTS]) {
    let pinch = 0.25 + open * 0.45 + (t * 0.25).sin() * 0.05;
    match name {
        "head" => part.x_rot = pitch,
        "jaw" => part.x_rot = 0.05 + open * 0.7 + (t * 0.3).sin() * 0.03,
        "left_mandible" => part.y_rot = -pinch,
        "right_mandible" => part.y_rot = pinch,
        _ => {
            let Some(i) = name.strip_prefix("segment").and_then(|n| n.parse::<usize>().ok()) else { return };
            let Some(&[x, y, z, yaw, pitch]) = body.get(i) else { return };
            part.set_pos(x, y, z);
            part.set_rotation(pitch, yaw, (t * 0.2 - i as f32 * 0.6).sin() * 0.08);
        }
    }
}
/// Where the worm's joints are in its model's own space: x, y, z in texels, then yaw and pitch.
fn segments(joints: &[V3; SEGMENTS + 1], head: V3, yaw: f32, scale: f32) -> [[f32; 5]; SEGMENTS] {
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    // Undoes the turn by -yaw and the model's flip of y and z.
    let local = |v: V3| [v[0] * cos + v[2] * sin, -v[1], v[0] * sin - v[2] * cos].map(|c| c as f32);
    std::array::from_fn(|i| {
        let at = local(sub(joints[i], head)).map(|c| c / scale * 16.0);
        // A segment's box goes from its joint towards the next one, along +z.
        let [x, y, z] = local(sub(joints[i + 1], joints[i]));
        let length = (x * x + y * y + z * z).sqrt().max(1e-6);
        [at[0], at[1] + 16.0 * 1.501, at[2], x.atan2(z), -(y / length).asin()]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_creature_has_a_model_whose_parts_all_hang_together() {
        #[derive(Default)]
        struct Kinds(Vec<String>);
        impl EntityRenderers for Kinds {
            fn register(&mut self, kind: String, _: Arc<dyn EntityRenderer>) {
                self.0.push(kind);
            }
        }
        let mut kinds = Kinds::default();
        register(&mut kinds);
        for file in std::fs::read_dir("data/papillon_end/horizon/entity_type").expect("entity types") {
            let name = file.expect("file").path().file_stem().expect("name").to_string_lossy().into_owned();
            // Thrown items draw as their item.
            if !matches!(name.as_str(), "crystal_shard" | "void_pearl") {
                assert!(kinds.0.contains(&format!("papillon_end:{name}")), "{name} would show its template's look");
                assert!(std::path::Path::new(&format!("assets/papillon_end/textures/entity/{name}.png")).exists(), "{name} has no skin");
            }
        }
        for (name, model) in read_models().expect("models.rs") {
            assert_eq!(build(&model).part_count() as usize, model.parts.len() + 1, "{name}");
        }
    }

    #[test]
    fn a_worms_body_trails_behind_its_head_whichever_way_it_faces() {
        for yaw in [0.0f32, 90.0, 215.0] {
            let look = crate::util::look(yaw, 0.0);
            let head = [100.0, 50.0, -30.0];
            let joints = std::array::from_fn(|i| crate::util::sub(head, crate::util::scale(look, 1.0 + 1.5 * i as f64)));
            let body = segments(&joints, head, yaw, 2.0);
            // The model faces -z, so one block behind the head at scale 2 is 8 texels along +z.
            let [x, y, z, turn, pitch] = body[0];
            assert!(x.abs() < 1e-3 && (y - 24.016).abs() < 1e-3 && (z - 8.0).abs() < 1e-3, "{yaw}: {:?}", body[0]);
            assert!(turn.abs() < 1e-3 && pitch.abs() < 1e-3, "{yaw}: {:?}", body[0]);
        }
    }

    #[test]
    fn a_climbing_worms_segments_point_down() {
        let joints = std::array::from_fn(|i| [0.0, -1.5 * i as f64, 0.0]);
        // Turning a part's +z to the model's +y (down) takes a pitch of -90°.
        assert!((segments(&joints, [0.0; 3], 0.0, 2.0)[0][4] + FRAC_PI_2).abs() < 1e-3);
    }
}
