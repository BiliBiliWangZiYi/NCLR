//! Derive client-only defaults from admitted Java packages. The server still
//! owns item effects, block changes, entity IDs, and all inventory mutations.
use crate::mod_content::ContentMod;
use horizon_mod_package::{
    content::{EntityType, FileReader},
    mod_list::JavaProfile,
};
use hzr_export_models::content::{Food, Scan, Traits, simple};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn food_components(f: &Food, c: &mut BTreeMap<String, Value>) {
    c.entry("minecraft:food".into()).or_insert_with(|| {
        json!({
            "nutrition":f.nutrition,"saturation":f.saturation,"can_always_eat":f.always
        })
    });
    let mut use_action = json!({"consume_seconds":if f.fast {0.8} else {1.6}});
    if f.drink {
        use_action["animation"] = json!("drink");
        use_action["sound"] = json!("minecraft:entity.generic.drink");
    }
    c.entry("minecraft:consumable".into()).or_insert(use_action);
    if f.bowl {
        c.entry("minecraft:use_remainder".into())
            .or_insert_with(|| json!({"id":"minecraft:bowl"}));
    }
}

fn read_json(reader: &mut FileReader<'_>, path: &str) -> Option<Value> {
    let data = reader.read(path).ok()?;
    if data.len() > 128 * 1024 {
        return None;
    }
    serde_json::from_slice(&data).ok()
}

fn legacy_egg(
    reader: &mut FileReader<'_>,
    ns: &str,
    path: &str,
    traits: &Traits,
) -> Option<[u32; 2]> {
    let item = read_json(reader, &format!("assets/{ns}/items/{path}.json"))?;
    let model = &item["model"];
    let key = model["model"].as_str()?;
    let template = |k: &str| {
        matches!(
            k,
            "minecraft:item/template_spawn_egg" | "item/template_spawn_egg"
        )
    };
    if !template(key) {
        let (owner, location) = key.split_once(':')?;
        if owner != ns || !super::registry::valid_part(location, true) {
            return None;
        }
        let parent = read_json(reader, &format!("assets/{ns}/models/{location}.json"))?;
        if !template(parent["parent"].as_str()?)
            || parent.get("textures").is_some()
            || parent.get("elements").is_some()
        {
            return None;
        }
    }
    let tint = |i: usize| {
        let t = &model["tints"][i];
        if !matches!(t["type"].as_str(), Some("minecraft:constant" | "constant")) {
            return None;
        }
        Some(t["value"].as_i64()? as u32 & 0xffffff)
    };
    Some([
        tint(0).or_else(|| traits.colors.get(path).map(|c| c[0]))?,
        tint(1).or_else(|| traits.colors.get(path).map(|c| c[1]))?,
    ])
}

// Newer clients no longer ship the old two-layer egg. Generate a small
// shaded sprite from the two original tints only for that removed parent.
fn egg_png(colors: [u32; 2]) -> Option<Vec<u8>> {
    let mut pixels = [0u8; 16 * 16 * 4];
    for (j, width) in [2, 3, 4, 4, 5, 5, 6, 6, 6, 6, 5, 5, 4, 3]
        .into_iter()
        .enumerate()
    {
        for x in 8 - width..8 + width {
            let y = j + 1;
            let border = x == 8 - width || x == 7 + width || y == 1 || y == 14;
            let spot = matches!(
                (x, y),
                (6..=7, 3..=4) | (10..=11, 6..=7) | (4..=6, 8..=9) | (5, 10) | (9..=10, 11..=12)
            );
            let light = if border {
                48
            } else if x + y > 18 {
                72
            } else if x + y < 12 {
                117
            } else {
                100
            };
            let color = colors[usize::from(spot)];
            let i = 4 * (y * 16 + x);
            for (k, shift) in [16, 8, 0].into_iter().enumerate() {
                pixels[i + k] = ((((color >> shift) & 255) * light / 100).min(255)) as u8;
            }
            pixels[i + 3] = 255;
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 16, 16);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    {
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&pixels).ok()?;
    }
    Some(bytes)
}

fn sprite(assets: &mut BTreeMap<String, Vec<u8>>, ns: &str, path: &str, colors: [u32; 2]) -> bool {
    let Some(png) = egg_png(colors) else {
        return false;
    };
    let model = format!("{ns}:item/nclr_derived/{path}");
    assets.insert(
        format!("assets/{ns}/textures/item/nclr_derived/{path}.png"),
        png,
    );
    assets.insert(
        format!("assets/{ns}/models/item/nclr_derived/{path}.json"),
        json!({"parent":"minecraft:item/generated","textures":{"layer0":model}})
            .to_string()
            .into_bytes(),
    );
    assets.insert(
        format!("assets/{ns}/items/{path}.json"),
        json!({"model":{"type":"minecraft:model","model":model}})
            .to_string()
            .into_bytes(),
    );
    true
}

fn surface_height(reader: &mut FileReader<'_>, ns: &str, path: &str) -> f32 {
    let model = read_json(reader, &format!("assets/{ns}/models/block/{path}.json"));
    model
        .as_ref()
        .and_then(|m| m["elements"].as_array())
        .and_then(|elements| {
            elements
                .iter()
                .filter_map(|e| e["to"][1].as_f64())
                .reduce(f64::max)
        })
        .filter(|h| (0.0..=16.0).contains(h))
        .map_or(1.0, |h| h as f32 / 16.)
}

fn stem(t: &Traits, key: &str) -> String {
    let name = t
        .model_owners
        .get(key)
        .map(String::as_str)
        .unwrap_or_else(|| key.split('.').next().unwrap_or_default());
    simple(name)
        .trim_end_matches("model")
        .trim_end_matches("entity")
        .to_owned()
}
fn textures(ns: &str, path: &str, files: &[String]) -> Vec<String> {
    let prefix = format!("assets/{ns}/textures/entity/");
    let mut options = vec![];
    for file in files {
        let Some(key) = file
            .strip_prefix(&prefix)
            .and_then(|k| k.strip_suffix(".png"))
        else {
            continue;
        };
        if key.len() > 180 || !super::registry::valid_part(key, true) {
            continue;
        }
        let base = key.rsplit('/').next().unwrap_or_default();
        let exact = base == path;
        if !exact && !key.starts_with(&format!("{path}/")) && !base.starts_with(&format!("{path}_"))
        {
            continue;
        }
        if [
            "_eyes",
            "_glow",
            "_glowing",
            "_overlay",
            "_template",
            "_saddle",
            "_armor",
            "/decor/",
            "/armor/",
            "/equipment/",
        ]
        .iter()
        .any(|s| key.contains(s))
        {
            continue;
        }
        options.push((
            !exact,
            !base.starts_with(path),
            key.contains("baby"),
            key.len(),
            key,
        ));
    }
    options.sort_unstable_by_key(|v| (v.0, v.1, v.2, !v.4.ends_with("_on"), v.3, v.4));
    options
        .into_iter()
        .take(12)
        .map(|(_, _, _, _, k)| format!("{ns}:entity/{k}"))
        .collect()
}

// Rotating textured quads have no baked parts. Preserve the mod sprite
// on two intersecting planes so it stays visible from different directions.
// Mark it partial: this does not reproduce render-time glow or camera facing.
fn sprite_layer([width, height]: [f32; 2]) -> Value {
    let r = width * 8.;
    let top = 24. - height * 16.;
    json!({"partial":true,"children":{"sprite":{"polygons":[
        [[-r,top,0,0,0],[r,top,0,1,0],[r,24,0,1,1],[-r,24,0,0,1]],
        [[0,top,-r,0,0],[0,top,r,1,0],[0,24,r,1,1],[0,24,-r,0,1]]
    ],"normals":[[0,0,1],[-1,0,0]]}}})
}

fn pose(node: &Value) -> [f32; 9] {
    let defaults = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let Some(values) = node["pose"].as_array() else {
        return defaults;
    };
    let mut out = defaults;
    for (i, value) in values.iter().take(9).enumerate() {
        if let Some(value) = value.as_f64().map(|value| value as f32)
            && value.is_finite()
        {
            out[i] = value;
        }
    }
    out
}

fn bounds(node: &Value, parent: glam::Mat4, out: &mut Option<(f32, f32)>) {
    let p = pose(node);
    let current = parent
        * glam::Mat4::from_translation(glam::Vec3::new(p[0], p[1], p[2]) / 16.0)
        * glam::Mat4::from_quat(glam::Quat::from_euler(
            glam::EulerRot::ZYX,
            p[5],
            p[4],
            p[3],
        ))
        * glam::Mat4::from_scale(glam::Vec3::new(p[6], p[7], p[8]));
    if let Some(polygons) = node["polygons"].as_array() {
        for polygon in polygons {
            if let Some(points) = polygon.as_array() {
                for point in points {
                    let Some(values) = point.as_array() else {
                        continue;
                    };
                    let Some(x) = values.get(0).and_then(Value::as_f64) else {
                        continue;
                    };
                    let Some(y) = values.get(1).and_then(Value::as_f64) else {
                        continue;
                    };
                    let Some(z) = values.get(2).and_then(Value::as_f64) else {
                        continue;
                    };
                    let [x, y, z] = [x as f32, y as f32, z as f32];
                    let y = current.transform_point3(glam::Vec3::new(x, y, z) / 16.0).y * 16.0;
                    if !y.is_finite() {
                        continue;
                    }
                    out.get_or_insert((y, y));
                    if let Some((min, max)) = out {
                        *min = min.min(y);
                        *max = max.max(y);
                    }
                }
            }
        }
    }
    if let Some(children) = node["children"].as_object() {
        for child in children.values() {
            bounds(child, current, out);
        }
    }
}

fn repair_ground(root: &mut Value) -> bool {
    let mut out = None;
    bounds(root, glam::Mat4::IDENTITY, &mut out);
    let Some((min, max)) = out else {
        return false;
    };
    // ModelPart coordinates use 24 px as the feet plane in the client
    // renderer. Leave floating sprites and very small decorations alone.
    if max <= 24.35 || max > 32.0 || max - min < 8.0 {
        return false;
    }
    let correction = (24.0 - max).clamp(-8.0, 0.0);
    let Some(pose) = root["pose"].as_array_mut() else {
        return false;
    };
    while pose.len() < 9 {
        pose.push(json!(if pose.len() >= 6 { 1.0 } else { 0.0 }));
    }
    let Some(y) = pose[1].as_f64() else {
        return false;
    };
    let y = y as f32 + correction;
    if !y.is_finite() {
        return false;
    }
    pose[1] = json!(y);
    true
}

fn parts(node: &Value, names: &mut BTreeSet<String>) {
    if let Some(children) = node["children"].as_object() {
        for (key, child) in children {
            if key.len() <= 64 && names.len() < 64 {
                names.insert(key.clone());
            }
            parts(child, names);
        }
    }
}
fn motion(names: &BTreeSet<String>, style: usize) -> Option<Value> {
    if style == 3 {
        return Some(json!({"relative_to_rest":true,"parts":[]}));
    }
    let mut rows = vec![];
    for name in names {
        let s = simple(name);
        let limb = s.contains("leg") || s.contains("foot");
        let (axis, amp, freq) = if limb {
            ("x", 0.48, 0.66)
        } else if s.contains("wing") {
            ("z", 0.42, 0.6)
        } else if s.contains("tentacle") || s.starts_with("arm") || s.contains("tail") {
            ("y", 0.16, 0.14)
        } else {
            continue;
        };
        let reverse =
            s.contains("left") ^ s.contains("hind") ^ s.ends_with(['1', '3', '5', '7', '9']);
        let (amp, freq) = match style {
            1 if !limb => (0.25, 0.2),
            2 if !limb => (0.53, 1.2),
            _ => (amp, freq),
        };
        rows.push(json!({"name":name,"axis":axis,"amplitude":if reverse {-amp} else {amp},"frequency":freq,"use_walk":limb}));
    }
    Some(json!({"relative_to_rest":true,"parts":rows}))
}

type Choices = BTreeMap<String, usize>;
fn choose(
    choices: &Choices,
    offers: &mut BTreeMap<String, Value>,
    id: &str,
    kind: &str,
    options: Vec<Value>,
    context: Value,
) -> usize {
    if options.len() < 2 {
        return 0;
    }
    let key = format!("{id}#{kind}");
    let n = options.len();
    let input = json!({"kind":kind,"entity":id,"context":context,"candidates":options});
    if input.to_string().len() > 6000 {
        return 0;
    }
    offers.insert(key.clone(), input);
    choices.get(&key).copied().filter(|i| *i < n).unwrap_or(0)
}

#[derive(Default)]
struct Derived {
    offers: BTreeMap<String, Value>,
    assets: BTreeMap<String, Vec<u8>>,
    entities: Vec<EntityType>,
    surfaces: BTreeMap<String, Value>,
    full: usize,
    partial: usize,
    shared: usize,
    placeholder: usize,
    ground_fixed: usize,
    eggs: usize,
}

impl Derived {
    fn entity(&mut self, ns: &str, path: &str, t: &Traits, files: &[String], choices: &Choices) {
        let id = format!("{ns}:{path}");
        let key = simple(path);
        let tex = textures(ns, path, files);
        let mut shapes = t
            .layers
            .keys()
            .filter(|k| stem(t, k) == key)
            .take(4)
            .map(String::as_str)
            .collect::<Vec<_>>();
        if shapes.is_empty() && t.sprites.contains(&key) && t.sizes.contains_key(&key) {
            shapes.push("sprite");
        }
        let size = t.sizes.get(&key);
        let inherited = t.templates.get(&key).map(String::as_str);
        let mut candidates = vec![];
        if !tex.is_empty() {
            for layer in &shapes {
                for texture in &tex {
                    candidates.push((Some(*layer), Some(texture.as_str()), "chicken"));
                }
            }
            if shapes.is_empty()
                && let Some(template) = inherited
            {
                for texture in &tex {
                    candidates.push((None, Some(texture.as_str()), template));
                }
            }
        }
        if candidates.is_empty() {
            let mut fallback = vec![
                "chicken", "cow", "pig", "bee", "bat", "spider", "evoker", "squid", "rabbit",
                "sheep",
            ];
            if let Some([w, h]) = size {
                let first = if *w < 0.4 {
                    "bee"
                } else if *h > 1.8 {
                    "evoker"
                } else if *w > 0.85 {
                    "cow"
                } else {
                    "chicken"
                };
                fallback.sort_by_key(|s| *s != first);
            }
            for template in fallback {
                candidates.push((None, None, template));
            }
        }
        candidates.truncate(20);
        let options = candidates
            .iter()
            .map(|(layer, texture, template)| {
                let geometry = layer
                    .map(|k| k.rsplit('/').next().unwrap_or_default())
                    .unwrap_or(template);
                json!({"geometry":geometry,"texture":texture,"placeholder":texture.is_none()})
            })
            .collect();
        let idx = choose(
            choices,
            &mut self.offers,
            &id,
            "appearance",
            options,
            json!({"size":size,"textures":tex,"default":0}),
        );
        let (layer, texture, template) = candidates[idx];
        let Ok(mut ty) = serde_json::from_value::<EntityType>(
            json!({"template":format!("minecraft:{template}")}),
        ) else {
            return;
        };
        ty.id = id.clone();
        if let Some([w, h]) = size {
            ty.width = Some(*w);
            ty.height = Some(*h);
        }
        ty.texture = texture.map(str::to_owned);
        if let Some(layer) = layer {
            let mut root = if layer == "sprite" {
                sprite_layer(t.sizes[&key])
            } else {
                t.layers[layer].clone()
            };
            // Some renderers toggle age groups imperatively. Until the
            // server supplies a verified age field, draw one group only.
            if let Some(children) = root.get_mut("children").and_then(Value::as_object_mut)
                && children.contains_key("adult")
            {
                children.remove("baby");
            }
            let partial = root
                .as_object_mut()
                .and_then(|m| m.remove("partial"))
                .is_some();
            if repair_ground(&mut root) {
                self.ground_fixed += 1;
            }
            // The motion offer is stable even if a separate appearance choice
            // changes the layer. Only actual part names can receive motion.
            let mut names = BTreeSet::new();
            for key in &shapes {
                if let Some(geometry) = t.layers.get(*key) {
                    parts(geometry, &mut names);
                }
            }
            if names.is_empty() {
                parts(&root, &mut names);
            }
            if motion(&names, 0).is_some() {
                let style = choose(
                    choices,
                    &mut self.offers,
                    &id,
                    "motion",
                    vec![
                        json!("natural"),
                        json!("gentle_sway"),
                        json!("rapid_flap"),
                        json!("still"),
                    ],
                    json!({"parts":names,"default":0}),
                );
                ty.animation = motion(&names, style);
            }
            let model = format!("{id}#main");
            let bytes = json!({(model.clone()):root}).to_string().into_bytes();
            self.assets.insert(
                format!("data/{ns}/horizon_entity_model/nclr/{path}.json"),
                bytes,
            );
            ty.model = Some(model);
            if partial {
                self.partial += 1;
            } else {
                self.full += 1;
            }
        } else if texture.is_some() {
            self.shared += 1;
        } else {
            self.placeholder += 1;
        }
        self.entities.push(ty);
    }
}

pub fn adapt(mods: &mut [ContentMod], profile: JavaProfile) {
    if profile != JavaProfile::V1_21_1 {
        return;
    }
    let choices = super::semantic::visual_choices(mods, profile);
    let mut seen = mods
        .iter()
        .flat_map(|m| m.content.entity_types.iter().map(|t| t.id.clone()))
        .collect::<BTreeSet<_>>();
    let mut left = super::runtime::TOTAL_LIMIT;
    let mut asset_budget = 32usize << 20;
    for m in mods.iter_mut().filter(|m| m.content.jar_assets_only) {
        if !(m.content.items.is_empty() && m.content.blocks.is_empty())
            || m.content
                .files
                .iter()
                .any(|p| p.contains("/textures/entity/"))
        {
            let meta = super::mod_protocol::read_import(m);
            let Some(ns) = meta.first().map(|v| v.id.as_str()).filter(|v| {
                !matches!(*v, "minecraft" | "horizon" | "c")
                    && super::registry::valid_part(v, false)
            }) else {
                continue;
            };
            let mut scan = Scan::default();
            let mut budget = left.min(12 << 20);
            let start = budget;
            let ok = super::runtime::visit_analysis(m, ns, &mut budget, None, |binary, bytes| {
                scan.scan(binary, bytes);
                Ok(())
            })
            .is_ok();
            left -= start - budget;
            let traits = if ok { scan.finish() } else { Traits::default() };
            let prefix = format!("{ns}:");
            let mut d = Derived::default();
            let mut names = BTreeSet::new();
            let mut food_count = 0;
            let mut tools = BTreeSet::new();
            let mut reader = match m.content.reader() {
                Ok(r) => r,
                Err(_) => continue,
            };
            for item in &m.content.items {
                let Some(path) = item.id.strip_prefix(&prefix) else {
                    continue;
                };
                if traits.tools.contains(path) {
                    tools.insert(item.id.clone());
                }
                if let Some(entity) = path
                    .strip_suffix("_spawn_egg")
                    .filter(|p| !p.is_empty() && p.len() < 128)
                {
                    if names.len() >= 256 {
                        continue;
                    }
                    names.insert(entity.to_owned());
                    if let Some(colors) = legacy_egg(&mut reader, ns, path, &traits)
                        && sprite(&mut d.assets, ns, path, colors)
                    {
                        d.eggs += 1;
                    }
                }
            }
            for block in &m.content.blocks {
                let Some(path) = block.id.strip_prefix(&prefix) else {
                    continue;
                };
                if traits.surfaces.contains(&simple(path)) {
                    d.surfaces.insert(
                        block.id.clone(),
                        json!({
                            "height": surface_height(&mut reader, ns, path),
                            "main_hand_only": traits.surface_main_hand_only.contains(&simple(path)),
                        }),
                    );
                }
            }
            drop(reader);
            // Model + registered dimensions also cover entities without eggs.
            let roots = traits
                .layers
                .keys()
                .map(|key| stem(&traits, key))
                .collect::<BTreeSet<_>>();
            for file in &m.content.files {
                let Some(path) = file
                    .strip_prefix(&format!("assets/{ns}/textures/entity/"))
                    .and_then(|v| v.split_once('/').map(|a| a.0))
                else {
                    continue;
                };
                if names.len() < 256
                    && super::registry::valid_part(path, false)
                    && roots.contains(&simple(path))
                    && traits.sizes.contains_key(&simple(path))
                {
                    names.insert(path.into());
                }
            }
            for name in names {
                if seen.insert(format!("{ns}:{name}")) {
                    d.entity(ns, &name, &traits, &m.content.files, &choices);
                }
            }
            let cost = d.assets.values().map(Vec::len).sum::<usize>();
            if cost > asset_budget {
                continue;
            }
            asset_budget -= cost;
            for item in &mut m.content.items {
                if let Some(food) = item
                    .id
                    .strip_prefix(&prefix)
                    .and_then(|path| traits.foods.get(path))
                {
                    item.max_stack_size = Some(food.max);
                    food_components(food, &mut item.components);
                    food_count += 1;
                }
            }
            for block in &mut m.content.blocks {
                if block.item
                    && let Some(food) = block
                        .id
                        .strip_prefix(&prefix)
                        .and_then(|path| traits.foods.get(path))
                {
                    food_components(food, &mut block.components);
                    food_count += 1;
                }
            }
            m.content.entity_types.extend(d.entities);
            m.content.fabric_assets = d.assets;
            m.content.fabric_evidence = json!({"foods":food_count,"tools":tools,"icons":d.eggs,"full":d.full,"partial":d.partial,
                "shared":d.shared,"placeholder":d.placeholder,"ground_fixed":d.ground_fixed,
                "surfaces":d.surfaces,"offers":d.offers,"scan_complete":ok});
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn food_uses_native_defaults_and_preserves_explicit_components() {
        let mut components = BTreeMap::new();
        let food = Food {
            nutrition: 5,
            saturation: 3.5,
            always: true,
            fast: true,
            bowl: true,
            max: 16,
            ..Food::default()
        };
        food_components(&food, &mut components);
        assert_eq!(components["minecraft:food"]["nutrition"], 5);
        assert_eq!(components["minecraft:food"]["saturation"], 3.5);
        assert_eq!(components["minecraft:food"]["can_always_eat"], true);
        let action = crate::items::parse_consumable(&components["minecraft:consumable"]).unwrap();
        assert_eq!(action.seconds, 0.8);
        assert_eq!(
            components["minecraft:use_remainder"]["id"],
            "minecraft:bowl"
        );
        let mut components = BTreeMap::from([("minecraft:food".into(), json!({"nutrition":4}))]);
        food_components(
            &Food {
                drink: true,
                ..food
            },
            &mut components,
        );
        assert_eq!(components["minecraft:food"]["nutrition"], 4);
        assert_eq!(components["minecraft:consumable"]["animation"], "drink");
    }

    #[test]
    fn only_legacy_parents_are_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let mut reader = FileReader::Dir(dir.path());
        std::fs::create_dir_all(dir.path().join("assets/example/items")).unwrap();
        std::fs::create_dir_all(dir.path().join("assets/example/models/item")).unwrap();
        let item = dir.path().join("assets/example/items/moth_spawn_egg.json");
        let model = dir
            .path()
            .join("assets/example/models/item/moth_spawn_egg.json");
        std::fs::write(
            item,
            json!({"model":{"type":"minecraft:model","model":"example:item/moth_spawn_egg"}})
                .to_string(),
        )
        .unwrap();
        let mut t = Traits::default();
        t.colors
            .insert("moth_spawn_egg".into(), [0xab40ff, 0x0405ff]);
        for (parent, expected) in [
            ("item/template_spawn_egg", true),
            ("minecraft:item/generated", false),
        ] {
            std::fs::write(&model, json!({"parent":parent}).to_string()).unwrap();
            assert_eq!(
                legacy_egg(&mut reader, "example", "moth_spawn_egg", &t).is_some(),
                expected
            );
        }
        let png = egg_png([0xff, 0]).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_ne!(png, egg_png([0xff0000, 0xff]).unwrap());
    }

    #[test]
    fn local_candidates_change_appearance_and_motion_without_crossing_namespaces() {
        let mut t = Traits::default();
        t.layers.insert(
            "example/MothModel.create".into(),
            json!({"children":{"wing":{}}}),
        );
        let files = [
            "assets/example/textures/entity/moth/moth.png",
            "assets/example/textures/entity/moth/moth_dark.png",
            "assets/example/textures/entity/moth/moth_eyes.png",
            "assets/other/textures/entity/moth.png",
        ]
        .map(str::to_owned);
        let render = |index| {
            let mut d = Derived::default();
            d.entity(
                "example",
                "moth",
                &t,
                &files,
                &BTreeMap::from([
                    ("example:moth#appearance".into(), index),
                    ("example:moth#motion".into(), if index == 1 { 3 } else { 0 }),
                ]),
            );
            d
        };
        let base = render(0);
        let other = render(1);
        assert_eq!(
            base.entities[0].texture.as_deref(),
            Some("example:entity/moth/moth")
        );
        assert_eq!(
            other.entities[0].texture.as_deref(),
            Some("example:entity/moth/moth_dark")
        );
        assert!(base.entities[0].animation.is_some() && other.entities[0].animation.is_some());
        assert_eq!(base.entities, render(2).entities);
        assert_eq!(base.offers, other.offers);
        assert_eq!(base.entities[0].id, other.entities[0].id);
    }

    #[test]
    #[ignore = "requires local converted fixture under NCLR_CAPTURE_HOME"]
    fn resolved_fabric_assets_and_item_defaults() {
        let profile = JavaProfile::V1_21_1;
        let home = std::path::PathBuf::from(std::env::var_os("NCLR_CAPTURE_HOME").unwrap());
        let mods = super::super::semantic::load_fixture(&profile.directory(&home), profile);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let resolved = crate::mod_content::resolved_resources(
            path,
            path.to_owned(),
            path,
            &mods,
            path.to_owned(),
        )
        .unwrap();
        let (mut food, mut icons, mut creatures, mut own, mut mixed) = (0, 0, 0, 0, 0);
        let mut ids = BTreeSet::new();
        for m in &mods {
            let e = &m.content.fabric_evidence;
            if let Some(surfaces) = e["surfaces"].as_object().filter(|m| !m.is_empty()) {
                eprintln!("SURFACES {} tools {}", e["surfaces"], e["tools"]);
                for id in surfaces.keys() {
                    assert!(m.content.blocks.iter().any(|b| b.id == *id));
                }
            }
            for item in &m.content.items {
                if let Some(v) = item.components.get("minecraft:food") {
                    assert!(v["nutrition"].is_number());
                    assert!(
                        crate::items::parse_consumable(&item.components["minecraft:consumable"])
                            .unwrap()
                            .seconds
                            > 0.
                    );
                    food += 1;
                }
            }
            for (key, bytes) in &m.content.fabric_assets {
                if key.starts_with("assets/") {
                    assert_eq!(resolved.source().read(key).unwrap(), *bytes);
                    if key.ends_with(".png") {
                        icons += 1;
                    }
                }
            }
            for t in &m.content.entity_types {
                assert!(ids.insert(t.id.clone()));
                let (ns, id) = t.id.split_once(':').unwrap();
                if let Some(model) = &t.model {
                    own += 1;
                    let key = format!("data/{ns}/horizon_entity_model/nclr/{id}.json");
                    let bytes = resolved.data_changes().read(&key).unwrap();
                    let row: Value = serde_json::from_slice(&bytes).unwrap();
                    assert!(row[model]["children"].is_object());
                    assert!(row[model].get("partial").is_none());
                }
                if let Some(texture) = &t.texture {
                    let (owner, key) = texture.split_once(':').unwrap();
                    assert_eq!(owner, ns);
                    assert!(
                        resolved
                            .source()
                            .contains(&format!("assets/{owner}/textures/{key}.png"))
                    );
                    mixed += 1;
                }
                creatures += 1;
            }
        }
        eprintln!(
            "DERIVED standalone_food={food} icons={icons} creatures={creatures} baked={own} original_textures={mixed}"
        );
        if let Ok(capture) = std::env::var("NCLR_CAPTURE") {
            let capture =
                std::fs::read_to_string(std::path::Path::new(&capture).join("mod-sync.tsv"))
                    .unwrap();
            let names = capture
                .lines()
                .filter_map(|s| {
                    s.strip_prefix("minecraft:entity_type\t")?
                        .split_once('\t')
                        .map(|x| x.1)
                })
                .collect::<BTreeSet<_>>();
            for id in &ids {
                assert!(
                    names.contains(id.as_str()),
                    "entity missing from recorded server registry: {id}"
                );
            }
            for i in mods.iter().flat_map(|m| &m.content.items) {
                if let Some(name) =
                    i.id.strip_suffix("_spawn_egg")
                        .filter(|n| names.contains(*n))
                {
                    assert!(ids.contains(name), "missing entity {name}");
                }
            }
        }
        assert!(food > 0 && icons > 0 && own > 0 && mixed > 0);
    }
}
