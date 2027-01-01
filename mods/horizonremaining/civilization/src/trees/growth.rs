//! Preserve the feature vanilla chose (including bee and giant variants) in
//! the blocks themselves. Only a root ticks. No persistent timers or scans.
mod forest;
use super::Pos;
use mod_api::*;
use std::sync::Mutex;

pub const YOUNG: &str = "civilization:young_tree";
pub const SMALL: &str = "civilization:small_tree";
const FORMS: &[&str] = &[
    "oak",
    "fancy_oak",
    "oak_bees_005",
    "fancy_oak_bees_005",
    "birch",
    "birch_bees_005",
    "spruce",
    "mega_spruce",
    "mega_pine",
    "jungle_tree_no_vine",
    "mega_jungle_tree",
    "acacia",
    "cherry",
    "cherry_bees_005",
    "dark_oak",
    "pale_oak_bonemeal",
    "red_poplar",
    "orange_poplar",
    "yellow_poplar",
];
const YOUNG_PARTS: &[&str] = &["base", "crown"];
const SMALL_PARTS: &[&str] = &["base", "stem", "crown"];

pub fn tints(event: &mut RegisterBlockTintSourcesEvent<'_>) {
    event.sources.register(
        vec![
            VanillaTint::Foliage.into(),
            VanillaTint::Constant(0xff80_a755).into(),
            VanillaTint::Constant(0xff61_9961).into(),
        ],
        vec![YOUNG.into(), SMALL.into()],
    );
}

fn flags() -> BlockUpdateFlags {
    // Avoid dismantling the other segments halfway through a change of stage.
    BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE | BlockUpdateFlags::SUPPRESS_DROPS
}

fn up([x, y, z]: Pos, n: usize) -> Pos {
    [x, y + n as i32, z]
}
fn xyz(p: BlockPos) -> Pos {
    [p.x, p.y, p.z]
}
fn parts(id: &str) -> &'static [&'static str] {
    if id == YOUNG {
        YOUNG_PARTS
    } else {
        SMALL_PARTS
    }
}
// Half-width at the cut, in blocks. Keep in step with scripts/tree_models.py.
pub(super) fn radius(id: &str, part: &str) -> f64 {
    match (id, part) {
        (SMALL, "base") => 4. / 16.,
        (SMALL, "stem") => 3. / 16.,
        _ => 2. / 16.,
    }
}
fn property(values: &[&str]) -> BlockStateProperty {
    BlockStateProperty::Enum {
        values: values.iter().map(|s| s.to_string()).collect(),
    }
}
pub fn blocks(e: &mut BlocksEvent<'_>) {
    for id in [YOUNG, SMALL] {
        let young = id == YOUNG;
        let mut b = Block::new(id, "minecraft:oak_planks").with_item(false);
        b.properties = BlockProperties {
            hardness: Some(if young { 0.5 } else { 1.5 }),
            explosion_resistance: Some(if young { 0.5 } else { 1.5 }),
            occludes: Some(false),
            requires_tool: Some(false),
            replaceable: Some(false),
            push_reaction: Some(PushReaction::Popped),
            random_ticks: Some(RandomTicks::States {
                property: "part".into(),
                values: vec!["base".into()],
            }),
            ..Default::default()
        };
        b.state_properties
            .insert("part".into(), property(parts(id)));
        b.state_properties.insert("form".into(), property(FORMS));
        b.default_state.insert("part".into(), "base".into());
        b.default_state.insert("form".into(), "oak".into());
        let shapes = |outline| BlockShapes {
            properties: vec!["part".into()],
            values: parts(id)
                .iter()
                .map(|&part| {
                    let w = if outline && part == "crown" {
                        0.5
                    } else {
                        radius(id, part)
                    };
                    (
                        part.into(),
                        vec![[0.5 - w, 0., 0.5 - w, 0.5 + w, 1., 0.5 + w]],
                    )
                })
                .collect(),
            default: None,
        };
        b.shapes = Some(shapes(true));
        b.collision_shapes = Some(shapes(false));
        e.blocks.push(b);
    }
}

pub fn register(r: &mut dyn Registrar) {
    let young = r.block_key(YOUNG);
    let small = r.block_key(SMALL);
    for block in [young, small] {
        r.block_part(block, Growing);
    }
    #[cfg(not(target_arch = "wasm32"))]
    r.register_feature_type(
        "civilization:sprout",
        vec![DatapackField::required(
            "tree",
            DatapackFieldKind::Identifier,
        )],
        Sprout(young),
    );
    forest::register(r, young, small);
}

fn redirect(block: &str, feature: Option<&str>) -> Option<String> {
    let sapling = block.strip_prefix("minecraft:")?.strip_suffix("_sapling")?;
    let form = feature?.strip_prefix("minecraft:")?;
    let species = match form {
        "oak" | "fancy_oak" | "oak_bees_005" | "fancy_oak_bees_005" => "oak",
        "birch" | "birch_bees_005" => "birch",
        "spruce" | "mega_pine" | "mega_spruce" => "spruce",
        "jungle_tree_no_vine" | "mega_jungle_tree" => "jungle",
        "cherry" | "cherry_bees_005" => "cherry",
        "pale_oak_bonemeal" => "pale_oak",
        "red_poplar" | "orange_poplar" | "yellow_poplar" => "poplar",
        "acacia" | "dark_oak" => form,
        _ => return None,
    };
    (species == sapling).then(|| format!("civilization:sprout_{form}"))
}

pub fn intercept(l: &dyn LevelHost, e: &mut BlockGrowFeatureEvent<'_>) {
    if let Some(state) = l.block_state(xyz(e.pos))
        && let Some(id) = l.state_block(state)
        && let Some(feature) = redirect(id, e.feature.as_deref())
    {
        *e.feature = Some(feature);
    }
}

struct Sprout(BlockKey);
impl FeatureType for Sprout {
    fn place(&self, c: &mut dyn FeatureContext, p: Pos) -> Result<bool, FeatureError> {
        // TreeGrower already picked the NW origin and removed the four seedlings
        // for a giant. A false result hands restoration back to TreeGrower.
        let Some(DatapackValue::Text(tree)) = c.config().get("tree") else {
            return Ok(false);
        };
        let Some(&form) = FORMS
            .iter()
            .find(|&&f| tree.strip_prefix("minecraft:") == Some(f))
        else {
            return Ok(false);
        };
        if !YOUNG_PARTS.iter().enumerate().all(|(i, _)| {
            let at = up(p, i);
            c.ensure_can_write(at) && c.block(at).is_some_and(|s| c.is_air(s))
        }) {
            return Ok(false);
        }
        let state = |part: &str| c.state_with(self.0, &[("form", form), ("part", part)]);
        let (base, crown) = (state("base"), state("crown"));
        let Some(old) = c.block(p) else {
            return Ok(false);
        };
        if !c.set_block(p, base, flags()) {
            return Ok(false);
        }
        if !c.set_block(up(p, 1), crown, flags()) {
            c.set_block(p, old, flags());
            return Ok(false);
        }
        Ok(true)
    }
}

struct Growing;
#[mod_api::horizon_part]
impl BlockPart for Growing {
    fn update_shape(
        &self,
        l: &mut dyn LevelTicksHost,
        e: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let dy = e.neighbour_pos.y - e.pos.y;
        if dy == 0 {
            return None;
        }
        let id = l.state_block(e.state)?;
        let part = l.state_property(e.state, "part")?;
        let i = parts(id).iter().position(|&s| s == part)?;
        let valid = if dy < 0 && i == 0 {
            l.face_sturdy(xyz(e.neighbour_pos), BlockFace::Up, SupportType::Full)?
        } else {
            let expected = parts(id).get(i.checked_add_signed(dy as isize)?)?;
            l.state_block(e.neighbour) == Some(id)
                && l.state_property(e.neighbour, "part") == Some(*expected)
                && l.state_property(e.neighbour, "form") == l.state_property(e.state, "form")
        };
        if valid {
            None
        } else {
            l.block_state_id("minecraft:air")
        }
    }
    fn random_tick(&self, l: &mut dyn LevelWriteHost, e: &mut RandomTickEvent) -> Flow {
        let pos = xyz(e.pos);
        let young = l.state_block(e.state) == Some(YOUNG);
        if l.raw_brightness(up(pos, if young { 2 } else { 3 }), 0) >= 9
            && let Some(mut rng) = l.random()
        {
            let mask = if young { 15 } else { 31 };
            let grow = rng.next_int() & mask == 0;
            l.set_random(rng);
            if grow {
                request(l, e.dimension.key(), pos, e.state);
            }
        }
        Flow::Cancel
    }
    fn is_valid_bonemeal_target(
        &self,
        _: LevelSide,
        _: &mut IsValidBonemealTargetEvent,
    ) -> Option<bool> {
        Some(true)
    }
    fn is_bonemeal_success(&self, l: &mut dyn LevelRandomHost, e: &mut IsBonemealSuccessEvent) {
        if let Some(mut rng) = l.random() {
            e.success = rng.next_float() < 0.45;
            l.set_random(rng);
        }
    }
    fn perform_bonemeal(&self, l: &mut dyn LevelWriteHost, e: &mut PerformBonemealEvent) {
        request(l, e.dimension.key(), xyz(e.pos), e.state);
    }
}

// BlockPart callbacks run inside a level write. Only a server host in the
// matching dimension can call generate_tree. Recheck every segment then.
#[derive(PartialEq)]
struct Request {
    dimension: LevelKey,
    pos: Pos,
    stage: &'static str,
    form: &'static str,
}
static PENDING: Mutex<Vec<Request>> = Mutex::new(Vec::new());
fn request(l: &dyn LevelHost, dimension: LevelKey, mut pos: Pos, s: BlockState) {
    let Some(stage @ (YOUNG | SMALL)) = l.state_block(s) else {
        return;
    };
    let stage = if stage == YOUNG { YOUNG } else { SMALL };
    let Some(form) = l.state_property(s, "form") else {
        return;
    };
    let Some(part) = l.state_property(s, "part") else {
        return;
    };
    let Some(&form) = FORMS.iter().find(|&&f| f == form) else {
        return;
    };
    let Some(index) = parts(stage).iter().position(|&p| p == part) else {
        return;
    };
    pos[1] -= index as i32;
    let job = Request {
        dimension,
        pos,
        stage,
        form,
    };
    let mut list = PENDING.lock().unwrap();
    if !list.contains(&job) {
        list.push(job);
    }
}
pub fn reset() {
    PENDING.lock().unwrap().clear();
}
pub fn tick(h: &mut dyn ServerHost, l: LevelRef) {
    let mut list = PENDING.lock().unwrap();
    if list.is_empty() {
        return;
    }
    let Some(id) = l.dimension().id(h) else {
        return;
    };
    let jobs: Vec<_> = list
        .extract_if(.., |job| job.dimension.id() == id)
        .collect();
    drop(list);
    for job in jobs {
        let _ = job.advance(h, l);
    }
}
impl Request {
    fn advance(&self, h: &mut dyn ServerHost, l: LevelRef) -> Option<()> {
        let Self {
            pos, stage, form, ..
        } = *self;
        let state =
            |id: &str, part: &str| h.block_state_id(&format!("{id}[part={part},form={form}]"));
        let air = h.block_state_id("minecraft:air")?;
        let column = |id: &str| {
            let mut cells = [air; 3];
            for (i, &part) in parts(id).iter().enumerate() {
                cells[i] = state(id, part)?;
            }
            Some(cells)
        };
        let old = column(stage)?;
        let next = if stage == YOUNG {
            column(SMALL)?
        } else {
            [air; 3]
        };
        for (i, &s) in old.iter().enumerate() {
            if l.block_state(h, up(pos, i))? != s {
                return None;
            }
        }
        // Never start a tree across a chunk edge that isn't yet loaded.
        if stage == SMALL
            && [-8, 8].into_iter().any(|a| {
                [-8, 8]
                    .into_iter()
                    .any(|b| !l.is_loaded(h, [pos[0] + a, pos[1], pos[2] + b]))
            })
        {
            return None;
        }
        let mut changed = 0;
        for (i, &s) in next.iter().enumerate() {
            if l.set_block(h, up(pos, i), s, flags()) != Ok(true) {
                break;
            }
            changed += 1;
        }
        if changed == 3
            && (stage == YOUNG || l.generate_tree(h, pos, &format!("minecraft:{form}")) == Ok(true))
        {
            return Some(());
        }
        for i in 0..changed {
            if l.block_state(h, up(pos, i)) == Some(next[i]) {
                let _ = l.set_block(h, up(pos, i), old[i], flags());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{self, Value};
    use std::fs;

    fn read(path: String) -> Value {
        serde_json::from_slice(&fs::read(&path).unwrap_or_else(|_| panic!("missing {path}")))
            .unwrap()
    }

    #[test]
    fn vanilla_choice_survives_without_hijacking_unrelated_features() {
        assert_eq!(
            redirect("minecraft:spruce_sapling", Some("minecraft:mega_pine")).as_deref(),
            Some("civilization:sprout_mega_pine")
        );
        assert_eq!(
            redirect(
                "minecraft:oak_sapling",
                Some("minecraft:fancy_oak_bees_005")
            )
            .as_deref(),
            Some("civilization:sprout_fancy_oak_bees_005")
        );
        assert!(redirect("minecraft:dark_oak_sapling", None).is_none());
        assert!(redirect("minecraft:oak_sapling", Some("another:oak")).is_none());
        assert!(redirect("minecraft:birch_sapling", Some("minecraft:oak")).is_none());
        assert!(redirect("minecraft:oak_log", Some("minecraft:oak")).is_none());
        assert!(redirect("other:oak_sapling", Some("minecraft:oak")).is_none());
    }

    #[test]
    fn all_forms_have_configured_sprouts_and_resolvable_models() {
        let features = "data/civilization/worldgen/feature";
        let assets = "assets/civilization";
        let saplings = [
            "oak", "spruce", "birch", "acacia", "cherry", "jungle", "pale_oak", "dark_oak",
            "poplar",
        ];
        for &form in FORMS {
            let selected = format!("minecraft:{form}");
            let sprouts: Vec<_> = saplings
                .iter()
                .filter_map(|s| redirect(&format!("minecraft:{s}_sapling"), Some(&selected)))
                .collect();
            assert_eq!(sprouts, [format!("civilization:sprout_{form}")]);
            let entry = read(format!("{features}/sprout_{form}.json"));
            assert_eq!(entry["tree"], selected);
            assert_eq!(entry["type"], "civilization:sprout");
        }
        for id in [YOUNG, SMALL] {
            let name = id.strip_prefix("civilization:").unwrap();
            let states = read(format!("{assets}/blockstates/{name}.json"));
            let variants = states["variants"].as_object().unwrap();
            assert_eq!(variants.len(), FORMS.len() * parts(id).len());
            for form in FORMS {
                for part in parts(id) {
                    let v = &variants[&format!("form={form},part={part}")];
                    let entries = v
                        .as_array()
                        .map(Vec::as_slice)
                        .unwrap_or(std::slice::from_ref(v));
                    assert!(!entries.is_empty());
                    for entry in entries {
                        let model = |key: &Value| {
                            let path = key.as_str().unwrap().strip_prefix("civilization:").unwrap();
                            read(format!("{assets}/models/{path}.json"))
                        };
                        let child = model(&entry["model"]);
                        let parent = model(&child["parent"]);
                        assert_eq!(parent["parent"], "minecraft:block/block");
                        assert!(!parent["elements"].as_array().unwrap().is_empty());
                        assert!(child["textures"]["bark"].is_string());
                        if *part == "crown" {
                            assert!(child["textures"]["leaves"].is_string());
                        }
                    }
                }
            }
        }
    }
}
