// A support module in the mirror of the game's `network/remote/skins.rs`: the player models with
// their outer layer as cubes, in the game's own cache.
use horizon_client::mobs::skin_layers::{OUTER_PARTS, SIZE};
use horizon_client::mobs::{LIMBS, Part, Polygon};
use std::sync::Arc;

/// Past this many blocks a player's outer layer stays the game's flat one: the cubes are a few
/// thousand faces a player and can't be told apart that far.
const FAR: f64 = 32.0;

fn quad_of(polygon: &Polygon) -> ::skin_cubes::cubes::Quad {
    ::skin_cubes::cubes::Quad { normal: polygon.normal, corners: polygon.vertices }
}

/// Turns every outer layer under `part` into cubes. The half a limb bends off is a child of the
/// layer, and its faces go into the same grid; the filler of the bend stays as it was.
fn walk(part: &mut Part, skin: &[u8], changed: &mut bool) {
    if OUTER_PARTS.contains(&part.name.as_str()) {
        // Piece 0 is the part itself, piece `n` its child `n - 1`.
        let half = |child: &Part| LIMBS.iter().any(|l| l.half_overlay == child.name);
        let mut faces = Vec::new();
        let mut bounds = ::skin_cubes::cubes::Bounds::EMPTY;
        let pieces = std::iter::once((0, &*part)).chain(
            part.children.iter().enumerate().filter(|(_, c)| half(c)).map(|(n, c)| (n + 1, c)),
        );
        for (piece, of) in pieces {
            for polygon in &of.polygons {
                bounds.add(&polygon.vertices);
                faces.push((piece, quad_of(polygon)));
            }
        }
        if let Some(quads) = ::skin_cubes::cubes::cubes(&faces, &bounds, skin, SIZE) {
            *changed = true;
            part.polygons.clear();
            for child in part.children.iter_mut().filter(|c| half(c)) {
                child.polygons.clear();
            }
            for (piece, q) in quads {
                let polygon = Polygon { normal: q.normal, vertices: q.corners, cull_back: false };
                match piece {
                    0 => part.polygons.push(polygon),
                    n => part.children[n - 1].polygons.push(polygon),
                }
            }
        }
    }
    for child in &mut part.children {
        walk(child, skin, changed);
    }
}

fn build(base: &Part, skin: &[u8]) -> Option<Arc<Part>> {
    let mut model = base.clone();
    let mut changed = false;
    walk(&mut model, skin, &mut changed);
    changed.then(|| Arc::new(model))
}

/// The body model of a player wearing `skin`, or `None` while the skin's pixels are not in memory.
/// The mod being enabled is the switch: the game's own 3D layers option is not read.
pub fn body(
    game: &super::Game<'_>,
    kind: &Arc<horizon_client::mobs::MobType>,
    skin: &str,
    slim: bool,
) -> Option<Arc<Part>> {
    let key = (skin.to_owned(), slim);
    if let Some(model) = game.skin_3d.borrow_mut().get(&key) {
        return Some(model);
    }
    let model_key = if slim { "player_slim#main" } else { "main" };
    let base = kind.layer(model_key).cloned().unwrap_or_else(|| kind.model.clone());
    let image = game.skin_downloads.borrow().image(skin)?.to_vec();
    let model = build(&base, &image)?;
    game.skin_3d.borrow_mut().insert(key, model.clone());
    Some(model)
}

/// Whether this stack on the head is a player head, which stands in for the wearer's own hat.
fn a_head(stack: Option<&horizon_client::items::ItemStack>) -> bool {
    stack.is_some_and(|s| &*s.item == "minecraft:player_head")
}

fn bare(part: &mut Part) {
    if part.name == "hat" {
        part.polygons.clear();
        part.children.clear();
    }
    part.children.iter_mut().for_each(bare);
}

/// `mob`'s model without the outer layer of its head: from its cubes when it has them, else from
/// the game's flat model.
fn hatless(
    game: &super::Game<'_>,
    mob: &horizon_client::mobs::Mob,
    cubed: Option<&Arc<Part>>,
) -> Option<Arc<Part>> {
    let skin = mob.skin.as_ref()?;
    let key = (format!("skin_cubes_bare{}:{skin}", u8::from(cubed.is_some())), mob.slim);
    let cached = game.skin_3d.borrow_mut().get(&key);
    if cached.is_some() {
        return cached;
    }
    let model_key = if mob.slim { "player_slim#main" } else { "main" };
    let mut model = match cubed {
        Some(cubed) => (**cubed).clone(),
        None => (**mob.kind.layer(model_key).unwrap_or(&mob.kind.model)).clone(),
    };
    bare(&mut model);
    let model = Arc::new(model);
    game.skin_3d.borrow_mut().insert(key, model.clone());
    Some(model)
}

/// After the game has given every player its skin for the frame: takes the cubes off those too
/// far from the eye to see them, and the hat off those who wear a player head.
pub fn thin(game: &mut super::Game<'_>) {
    let eye = game.eye_position().unwrap_or_default();
    for i in 0..game.mobs.len() {
        let mob = &game.mobs[i];
        if &*mob.kind.id != "minecraft:player" && &*mob.kind.id != "minecraft:mannequin" {
            continue;
        }
        let at = [mob.position.x as f64, mob.position.y as f64, mob.position.z as f64];
        let far: f64 = (0..3).map(|k| (at[k] - eye[k] as f64).powi(2)).sum();
        let cubed = if far > FAR * FAR { None } else { mob.skin_3d.clone() };
        let model = if a_head(mob.extra.slot_stack(horizon_items::equipment::HEAD)) {
            hatless(game, mob, cubed.as_ref())
        } else {
            cubed
        };
        game.mobs[i].skin_3d = model;
    }
    if a_head(game.armor[0].as_ref())
        && let Some(mob) = game.player_model.as_ref()
    {
        let model = hatless(game, mob, mob.skin_3d.as_ref());
        if let Some(mob) = game.player_model.as_mut() {
            mob.skin_3d = model;
        }
    }
}

/// The first person arm with its sleeve as cubes, or `None` to keep the game's.
pub fn arm(
    game: &super::Game<'_>,
    arm: &Part,
    skin: &str,
    slim: bool,
    left: bool,
) -> Option<Arc<Part>> {
    let key = (format!("skin_cubes_arm{}:{skin}", u8::from(left)), slim);
    if let Some(model) = game.skin_3d.borrow_mut().get(&key) {
        return Some(model);
    }
    let image = game.skin_downloads.borrow().image(skin)?.to_vec();
    let model = build(arm, &image)?;
    game.skin_3d.borrow_mut().insert(key, model.clone());
    Some(model)
}

fn named<'a>(part: &'a Part, name: &str) -> Option<&'a Part> {
    if part.name == name {
        return Some(part);
    }
    part.children.iter().find_map(|c| named(c, name))
}

/// The hat of the head worn with `profile` as cubes, drawn over the game's flat one. It is the
/// player model's own hat: both heads are the same 8 texel box at the same pivot.
pub fn head(
    game: &super::Game<'_>,
    wearer: [f64; 3],
    profile: &serde_json::Value,
    pose: glam::Mat4,
    sink: &mut horizon_client::item_render::WorldSink<'_>,
) {
    use horizon_client::item_render::{Foil, ItemQuad, ItemSink, SpecialHost};
    let eye = game.eye_position().unwrap_or_default();
    let far: f64 = (0..3).map(|k| (wearer[k] - eye[k] as f64).powi(2)).sum();
    if far > FAR * FAR {
        return;
    }
    let Some(skin) = game.item_host().player_skin(profile) else {
        return;
    };
    let Some(r) = game.gui.atlas.sprites.get(&skin).copied() else {
        return;
    };
    let key = (format!("skin_cubes_head:{skin}"), false);
    let cached = game.skin_3d.borrow_mut().get(&key);
    let hat = match cached {
        Some(hat) => hat,
        None => {
            let Some(player) = game.player_model.as_ref() else {
                return;
            };
            let base = player.kind.layer("main").unwrap_or(&player.kind.model);
            let Some(flat) = named(base, "hat") else {
                return;
            };
            let Some(image) = game.skin_downloads.borrow().image(&skin).map(|i| i.to_vec()) else {
                return;
            };
            let Some(hat) = build(flat, &image) else {
                return;
            };
            game.skin_3d.borrow_mut().insert(key, hat.clone());
            hat
        }
    };
    for polygon in &hat.polygons {
        let v = polygon.vertices;
        sink.quad(ItemQuad {
            pos: v.map(|v| pose.transform_point3(glam::Vec3::new(v[0], v[1], v[2]) / 16.0)),
            uv: v.map(|v| [r.u0 + (r.u1 - r.u0) * v[3], r.v0 + (r.v1 - r.v0) * v[4]]),
            foil_uv: v.map(|v| [v[3], v[4]]),
            nested: false,
            gui_glint_uv: None,
            gui_blocks: false,
            normal: pose.transform_vector3(glam::Vec3::from(polygon.normal)).normalize_or_zero(),
            color: 0xFFFF_FFFF,
            foil: Foil::None,
            light_emission: 0,
            cull_back: false,
            translucent: false,
            oit: false,
            entity_sprite: Some([r.u0, r.v0]),
        });
    }
}
