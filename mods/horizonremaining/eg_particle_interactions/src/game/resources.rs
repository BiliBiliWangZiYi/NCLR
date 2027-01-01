// The mod's reload listeners: definitions, appearances, emitter rules, lists, overrides, override
// rules and texture palettes, read from the pack stack and replaced when the packs change.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};

use horizon_assets::resource_source::{ResourceSource, read_resource_stack};
use mod_eg_particle_interactions::data::{
    Appearance, Definition, Id, ListRef, ObjectList, Override, OverrideRule, Palette, PaletteType, RuleSet,
};
use mod_eg_particle_interactions::serde_json::Value;

const MAX: u64 = 4 << 20;
const ROOT: &str = "eg_particle_interactions";

/// `OPAQUE_PIXELS_THRESHOLD`
const ALPHA: u8 = 20;

#[derive(Default)]
pub(super) struct Lists {
    pub blocks: HashMap<Id, ObjectList>,
    pub fluids: HashMap<Id, ObjectList>,
    pub biomes: HashMap<Id, ObjectList>,
    pub entities: HashMap<Id, ObjectList>,
}

pub(super) struct Pack {
    pub source: ResourceSource,
    pub definitions: HashMap<Id, Arc<Definition>>,
    pub appearances: HashMap<Id, Arc<Appearance>>,
    pub rules: HashMap<Id, Arc<RuleSet>>,
    pub lists: Lists,
    pub overrides: HashMap<Id, Arc<Override>>,
    pub block_rules: Vec<OverrideRule>,
    pub fluid_rules: Vec<OverrideRule>,
    pub block_palettes: HashMap<Id, Palette>,
    pub fluid_palettes: HashMap<Id, Palette>,
    /// Pixels by (atlas, sprite), generated on first use.
    sprite_palettes: Mutex<HashMap<(String, String), Arc<Vec<u32>>>>,
    missing: Mutex<HashSet<String>>,
}

static PACK: RwLock<Option<Arc<Pack>>> = RwLock::new(None);

/// The loaded pack, reloaded first if the resource packs changed.
pub(super) fn ensure(source: &ResourceSource) -> Arc<Pack> {
    if let Some(pack) = PACK.read().unwrap_or_else(|e| e.into_inner()).as_ref()
        && pack.source.same_generation(source)
    {
        return pack.clone();
    }
    let pack = Arc::new(load(source));
    *PACK.write().unwrap_or_else(|e| e.into_inner()) = Some(pack.clone());
    pack
}

/// The files of `assets/<ns>/<dir>/**.json`, as (id, path), in order.
fn files(source: &ResourceSource, dir: &str) -> Vec<(Id, String)> {
    let mut out = Vec::new();
    for ns in source.namespaces("assets") {
        let prefix = format!("assets/{ns}/{dir}/");
        for path in source.list(&prefix) {
            if let Some(stem) = path.strip_prefix(&prefix).and_then(|p| p.strip_suffix(".json")) {
                out.push((format!("{ns}:{stem}"), path.clone()));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn parse_json(bytes: &[u8]) -> Result<Value, String> {
    mod_eg_particle_interactions::serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

/// One file per id, the top pack's.
fn single<T>(source: &ResourceSource, dir: &str, what: &str, parse: impl Fn(&Value) -> Result<T, String>) -> HashMap<Id, T> {
    let mut out = HashMap::new();
    for (id, path) in files(source, &format!("{ROOT}/{dir}")) {
        let Ok(bytes) = source.read(&path) else { continue };
        match parse_json(&bytes).and_then(|v| parse(&v)) {
            Ok(value) => {
                out.insert(id, value);
            }
            Err(e) => log::warn!("{what}: could not read {path}: {e}"),
        }
    }
    out
}

/// Every pack's file per id, combined from the bottom of the stack up.
fn stacked<T: Default>(source: &ResourceSource, dir: &str, what: &str, add: impl Fn(&mut T, &Value) -> Result<(), String>) -> Vec<(Id, T)> {
    let mut out = Vec::new();
    for (id, path) in files(source, &format!("{ROOT}/{dir}")) {
        let mut value = T::default();
        for bytes in read_resource_stack(&[source], &path, MAX) {
            if let Err(e) = parse_json(&bytes).and_then(|v| add(&mut value, &v)) {
                log::warn!("{what}: could not read {path}: {e}");
            }
        }
        out.push((id, value));
    }
    out
}

fn lists(source: &ResourceSource, kind: &str) -> HashMap<Id, ObjectList> {
    stacked(source, &format!("lists/{kind}"), "Lists", |list: &mut ObjectList, v| list.add_file(v, kind))
        .into_iter()
        .collect()
}

fn override_rules(source: &ResourceSource, dir: &str, fluid: bool) -> Vec<OverrideRule> {
    stacked(source, &format!("override_rules/{dir}"), "Override Rules", |rule: &mut OverrideRule, v| rule.add_file(v, fluid))
        .into_iter()
        .map(|(id, mut rule)| {
            rule.override_id = id;
            rule
        })
        .collect()
}

fn palettes(source: &ResourceSource, dir: &str, key: &str) -> HashMap<Id, Palette> {
    let mut out = HashMap::new();
    let mut found: Vec<(Id, Option<String>)> =
        files(source, &format!("{ROOT}/palettes/{dir}")).into_iter().map(|(id, path)| (id, Some(path))).collect();
    let builtin: &[(&str, &str)] = if dir == "blocks" { &mod_eg_particle_interactions::data::MINECRAFT_PALETTES } else { &[] };
    for (name, _) in builtin {
        let id = format!("minecraft:{name}");
        if !found.iter().any(|(other, _)| *other == id) {
            found.push((id, None));
        }
    }
    for (id, path) in found {
        // `combineFiles`: the last file's default, every file's rules.
        let mut combined: Option<Palette> = None;
        let own = builtin.iter().find(|(name, _)| id == format!("minecraft:{name}")).map(|(_, text)| text.as_bytes().to_vec());
        let packs = path.as_deref().map(|path| read_resource_stack(&[source], path, MAX)).unwrap_or_default();
        for bytes in own.into_iter().chain(packs.into_iter().map(|b| b.to_vec())) {
            match parse_json(&bytes).and_then(|v| Palette::parse(&v, key)) {
                Ok(file) => match &mut combined {
                    Some(c) => {
                        c.default = file.default;
                        c.rules.extend(file.rules);
                    }
                    None => combined = Some(file),
                },
                Err(e) => log::warn!("Palettes: could not read {id}: {e}"),
            }
        }
        if let Some(p) = combined {
            out.insert(id, p);
        }
    }
    out
}

fn load(source: &ResourceSource) -> Pack {
    Pack {
        source: source.clone(),
        definitions: single(source, "particles", "Particle Definitions", |v| Definition::parse(v).map(Arc::new)),
        appearances: single(source, "appearances", "Particle Appearances", |v| Appearance::parse(v).map(Arc::new)),
        rules: stacked(source, "emitter_rules", "Emitter Rules", |set: &mut RuleSet, v| set.add_file(v))
            .into_iter()
            .map(|(id, set)| (id, Arc::new(set)))
            .collect(),
        lists: Lists {
            blocks: lists(source, "blocks"),
            fluids: lists(source, "fluids"),
            biomes: lists(source, "biomes"),
            entities: lists(source, "entities"),
        },
        overrides: {
            let mut o: HashMap<Id, Arc<Override>> =
                single(source, "particle_overrides", "Particle Overrides", |v| Override::parse(v).map(Arc::new));
            // `FALLBACK_OVERRIDE_ID` is always the empty override.
            o.insert(format!("{ROOT}:internal/fallback"), Arc::new(Override::default()));
            o
        },
        block_rules: override_rules(source, "blocks", false),
        fluid_rules: override_rules(source, "fluids", true),
        block_palettes: palettes(source, "blocks", "block"),
        fluid_palettes: palettes(source, "fluids", "fluid"),
        sprite_palettes: Mutex::default(),
        missing: Mutex::default(),
    }
}

impl Pack {
    /// Warns once per load about an id that does not exist.
    pub fn missing(&self, what: &str, id: &str) {
        if self.missing.lock().unwrap_or_else(|e| e.into_inner()).insert(format!("{what} {id}")) {
            log::warn!("Unknown {what} '{id}'");
        }
    }

    pub fn appearance(&self, id: &str) -> Arc<Appearance> {
        match self.appearances.get(id) {
            Some(a) => a.clone(),
            None => {
                self.missing("particle appearance", id);
                Arc::new(Appearance::missing("missing_appearance"))
            }
        }
    }

    pub fn list<'a>(&'a self, lists: &'a HashMap<Id, ObjectList>, list: &'a ListRef) -> std::borrow::Cow<'a, ObjectList> {
        match list {
            ListRef::Id(id) => match lists.get(id) {
                Some(l) => std::borrow::Cow::Borrowed(l),
                None => {
                    self.missing("list", id);
                    std::borrow::Cow::Owned(ObjectList::default())
                }
            },
            ListRef::Inline(entries) => {
                std::borrow::Cow::Owned(ObjectList { entries: entries.clone(), states: Vec::new() })
            }
        }
    }

    /// `generatePalette` of a sprite's first frame: every pixel with alpha over 20, as ARGB.
    pub fn sprite_pixels(&self, atlas: &str, sprite: &str) -> Arc<Vec<u32>> {
        let key = (atlas.to_owned(), sprite.to_owned());
        if let Some(p) = self.sprite_palettes.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return p.clone();
        }
        let (ns, path) = sprite.split_once(':').unwrap_or(("minecraft", sprite));
        let file = match atlas {
            "eg_particle_interactions:particle_palettes" => {
                format!("assets/{ns}/textures/eg_particle_interactions/palettes/{path}.png")
            }
            "minecraft:particles" => format!("assets/{ns}/textures/particle/{path}.png"),
            _ => format!("assets/{ns}/textures/{path}.png"),
        };
        let pixels = Arc::new(self.source.read(&file).ok().and_then(|b| opaque_pixels(&b)).unwrap_or_default());
        self.sprite_palettes.lock().unwrap_or_else(|e| e.into_inner()).insert(key, pixels.clone());
        pixels
    }

    /// The pixels a palette type picks from.
    pub fn palette(&self, kind: &PaletteType) -> Arc<Vec<u32>> {
        match kind {
            PaletteType::Static(colours) => Arc::new(colours.clone()),
            PaletteType::Texture { texture, atlas } => self.sprite_pixels(atlas, texture),
        }
    }
}

fn opaque_pixels(bytes: &[u8]) -> Option<Vec<u32>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let (width, height) = (info.width as usize, info.height as usize);
    // A strip of animation frames: only the first, a square.
    let frame = if height > width && height % width == 0 { width } else { height };
    let channels = info.color_type.samples();
    let mut out = Vec::new();
    // `getPixel(x, y)`, x outside.
    for x in 0..width {
        for y in 0..frame {
            let p = &buffer[(y * width + x) * channels..][..channels];
            let [r, g, b, a] = match channels {
                2 => [p[0], p[0], p[0], p[1]],
                4 => [p[0], p[1], p[2], p[3]],
                _ => return None,
            };
            if a > ALPHA {
                out.push(u32::from_be_bytes([a, r, g, b]));
            }
        }
    }
    Some(out)
}
