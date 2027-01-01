// `MobBloodLayer`, `ModelFacesOfMob` and `RenderLayerMixin`: the faces of a mob as it is drawn, and the blood on them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use horizon_client::gfx::{DYNAMIC_TRANSLUCENT_OVERLAY, encode_dynamic_texture_handle};
use horizon_client::mesher::Vertex;
use horizon_client::mobs::anim::{self, Poses};
use horizon_client::mobs::cem::{CemLayer, CemModels};
use horizon_client::mobs::model::Part;
use horizon_client::mobs::{Mob, Species, render};
use mod_simpleblood::mob::{Mobs, Seen};
use mod_simpleblood::mob::face::{Alpha, Face};
use mod_simpleblood::vec::V3;

use super::simpleblood_blood::{own, v};
use super::simpleblood_surface as surface;
use crate::game::Game;

#[derive(Default)]
struct Textures {
    generation: u64,
    by_name: HashMap<String, Option<Arc<Alpha>>>,
}

thread_local! {
    static TEXTURES: RefCell<Textures> = RefCell::default();
}

/// `MobTextures.of`
fn alpha_of(game: &Game<'_>, name: &str) -> Option<Arc<Alpha>> {
    TEXTURES.with_borrow_mut(|t| {
        let generation = game.pack.render.generation as u64;
        if t.generation != generation {
            t.by_name.clear();
            t.generation = generation;
        }
        if let Some(known) = t.by_name.get(name) {
            return known.clone();
        }
        let read = surface::picture(game, name)
            .and_then(|s| Alpha::read(s.w, s.h, |x, y| s.rgba[((y * s.w + x) * 4 + 3) as usize]))
            .map(Arc::new);
        t.by_name.insert(name.to_owned(), read.clone());
        read
    })
}

/// `GibletColours.bodyColour`: the middle colour of the texture a mob is drawn with.
pub(super) fn texture_colour(game: &Game<'_>, id: i32) -> Option<i32> {
    let m = game.mobs.iter().find(|m| m.id == id as u32)?;
    middle_colour(&surface::picture(game, &render::body(m).1)?.rgba)
}

pub(super) fn middle_colour(rgba: &[u8]) -> Option<i32> {
    let (mut sum, mut weight) = ([0u64; 3], 0u64);
    for px in rgba.chunks_exact(4).filter(|px| px[3] >= 16) {
        let a = u64::from(px[3]);
        (0..3).for_each(|i| sum[i] += u64::from(px[i]) * a);
        weight += a;
    }
    (weight > 0).then(|| sum.iter().fold(0, |out, c| out << 8 | (c / weight) as i32))
}

struct Walk<'a> {
    poses: &'a Poses,
    camera: V3,
    alpha: Option<Arc<Alpha>>,
    cubes: &'a mut i32,
    out: &'a mut Vec<Face>,
}

impl Walk<'_> {
    /// `walk`
    fn part(&mut self, part: &Part, base: glam::Mat4) {
        let p = self.poses.pose(part);
        if self.poses.is_hidden(part) || p[6..9] == [0.0; 3] {
            return;
        }
        let turn = glam::Quat::from_euler(glam::EulerRot::ZYX, p[5], p[4], p[3]);
        let m = base
            * glam::Mat4::from_translation(glam::Vec3::new(p[0], p[1], p[2]) / 16.0)
            * glam::Mat4::from_quat(turn)
            * glam::Mat4::from_scale(glam::Vec3::new(p[6], p[7], p[8]));
        if !self.poses.skips(part) {
            let normals = glam::Mat3::from_mat4(m).inverse().transpose();
            let sides = if part.polygons.len().is_multiple_of(6) { 6 } else { part.polygons.len().max(1) };
            for cube in part.polygons.chunks(sides) {
                *self.cubes += 1;
                for polygon in cube {
                    let at = |c: [f32; 5]| (m.transform_point3(glam::Vec3::new(c[0], c[1], c[2]) / 16.0)).to_array();
                    let n = (normals * glam::Vec3::from_array(polygon.normal)).normalize_or_zero();
                    let key = std::ptr::from_ref(polygon).addr();
                    let corners = polygon.vertices.map(at);
                    let n = V3(n.to_array().map(f64::from));
                    if let Some(mut f) = Face::new(key, *self.cubes, &polygon.vertices, corners, n, self.camera) {
                        f.alpha.clone_from(&self.alpha);
                        self.out.push(f);
                    }
                }
            }
        }
        for child in part.children.iter().filter(|c| c.name != "hat_rim") {
            self.part(child, m);
        }
    }
}

struct Posing<'a, 'g> {
    game: &'a Game<'g>,
    m: &'a Mob,
    partial: f32,
    state: anim::State,
    cem: Arc<CemModels>,
    base: glam::Mat4,
    camera: V3,
    cubes: i32,
}

impl Posing<'_, '_> {
    /// Adds a model with a texture, posed as the game draws it.
    fn model(&mut self, key: &str, part: &Arc<Part>, custom: Option<&CemLayer>, texture: &str, out: &mut Vec<Face>) {
        let mut poses = Poses::pooled();
        poses.reset(part);
        anim::setup(self.m, &self.state, &mut poses, &self.game.res.mob_data().animations);
        if let Some(animation) = custom.and_then(|c| c.animation.as_ref()) {
            animation.run(self.m, &self.state, &mut poses);
        }
        render::fire_living_model_posed(self.m, self.partial, key, part, &mut poses);
        let texture = custom.and_then(|c| c.texture_for(texture)).unwrap_or(texture);
        let alpha = alpha_of(self.game, texture);
        Walk { poses: &poses, camera: self.camera, alpha, cubes: &mut self.cubes, out }.part(part, self.base);
    }

    fn body(&mut self, out: &mut Vec<Face>) {
        let (key, texture) = render::body(self.m);
        let cem = self.cem.clone();
        let name = if key == "main" { "player#main" } else { &key };
        let custom = if cem.is_empty() { None } else { cem.layer_of(name, self.m) };
        let part = custom.map(|c| &c.model).or_else(|| self.m.kind.layer(&key)).unwrap_or(&self.m.kind.model).clone();
        self.model(&key, &part, custom, &texture, out);
    }

    /// The layers `renderColoredCutoutModel` draws: wool, clothes, a drowned's outside, a cat's collar, a fish's pattern.
    fn layers(&mut self, out: &mut Vec<Face>) {
        let villager = matches!(self.m.species(), Species::Villager | Species::ZombieVillager);
        let coloured = |model: &str| {
            let (kind, layer) = model.split_once('#').unwrap_or((model, ""));
            match layer {
                "wool" | "wool_undercoat" | "pattern" | "collar" => true,
                "outer" => !kind.starts_with("slime"),
                _ => villager,
            }
        };
        let cem = self.cem.clone();
        for layer in render::layers(self.m, self.state.age, &render::WornArmor::default()) {
            if !coloured(&layer.model) {
                continue;
            }
            let custom = if cem.is_empty() { None } else { cem.layer_of(&layer.model, self.m) };
            let Some(part) = custom.map(|c| &c.model).or_else(|| self.m.kind.layer(&layer.model)).cloned() else { continue };
            self.model(&layer.model, &part, custom, &layer.texture, out);
        }
    }
}

/// Draws the blood on the bodies, and tells the wounds and the corpses where the bodies are.
pub(super) fn draw(
    game: &Game<'_>,
    mobs: &mut Mobs,
    seen: &dyn Fn(i32) -> Option<Seen>,
    camera: glam::DVec3,
    partial: f32,
    out: &mut Vec<Vertex>,
) {
    let eye = V3(camera.to_array());
    let texture = game.dynamic_textures.lookup(surface::CANVAS).map(|(handle, _)| handle);
    let me = game.player_model.as_ref().filter(|_| game.own_body_in_view()).and_then(|m| Some((own(game)?, m)));
    for (id, m) in game.drawn_mobs().map(|m| (m.id as i32, m)).chain(me) {
        if !mobs.watching(id) || m.is_invisible() {
            continue;
        }
        let Some(seen) = seen(id) else { continue };
        // `shouldRenderAtSqrDistance`
        let b = m.bounds();
        let size = ((b.max.x - b.min.x) + (b.max.y - b.min.y) + (b.max.z - b.min.z)) / 3.0;
        if v(m.position).distance_sqr(eye) > (64.0 * size.max(1.0)).powi(2) {
            continue;
        }
        let middle = glam::DVec3::new(m.position.x, (b.min.y + b.max.y) / 2.0, m.position.z) - camera;
        if game.view_frustum.as_ref().is_some_and(|f| !f.intersects_sphere(middle.as_vec3(), size as f32 * 2.0 + 0.5)) {
            continue;
        }
        let cem = game.res.mob_data().cem.read().unwrap_or_else(|e| e.into_inner()).clone();
        let mut posing = Posing {
            game,
            m,
            partial,
            state: anim::state(m, partial),
            cem,
            base: render::base_transform(m, partial, camera),
            camera: eye,
            cubes: 0,
        };
        let mut faces = Vec::new();
        posing.body(&mut faces);
        mobs.posed(id, &faces, &seen);
        if !mobs.has(id) {
            continue;
        }
        posing.layers(&mut faces);
        let quads = mobs.prepare(id, &faces, seen.pos);
        let Some(handle) = texture else { continue };
        let packed = game.mob_packed_light(m, f64::from(partial));
        for q in quads {
            let block = (packed >> 8 & 0xff).max(q.glow as u32 * 16);
            let [x, y, z] = q.n.0.map(|c| (c * 127.0).round() as i8);
            for (pos, uv) in q.p.into_iter().zip(q.uv) {
                out.push(Vertex {
                    normal: [x, y, z, 127],
                    pos,
                    uv,
                    layer: DYNAMIC_TRANSLUCENT_OVERLAY,
                    color: u32::MAX,
                    light: packed & 0xff | block << 8,
                    glint_uv: encode_dynamic_texture_handle(handle),
                });
            }
        }
    }
}
