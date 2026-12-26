//! Derive client facts from admitted local images. Registry ordinals and
//! selector expansion remain owned by layouts, including on a cache rebuild.
use super::{layouts::Domains, runtime, semantic};
use crate::mod_content::ContentMod;
use horizon_mod_package::content::{Block, BlockShapes, StateValues};
use hzr_export_models::block_states::{
    Scan,
    behavior::{Behavior, Boxes, Neighbor, Row},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

#[path = "inheritance.rs"]
pub(super) mod inheritance;

pub(crate) const LIGHTS: &str = "nclr-fabric-lights.json";

pub fn item_lights(root: &std::path::Path) -> BTreeMap<String, Option<(u8, bool)>> {
    if !root.join(super::Catalog::FILE).is_file() {
        return BTreeMap::new();
    }
    let Ok(file) = std::fs::File::open(root.join(LIGHTS)) else {
        return BTreeMap::new();
    };
    let mut bytes = Vec::new();
    if file.take((4 << 20) + 1).read_to_end(&mut bytes).is_err() || bytes.len() > 4 << 20 {
        return BTreeMap::new();
    }
    serde_json::from_slice(&bytes).unwrap_or_default()
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Rule {
    pub sky: Option<bool>,
    pub damp: Option<u8>,
    pub conditional: Option<(Neighbor, Boxes)>,
}

pub(crate) struct Extra {
    pub occlusion: BlockShapes,
    pub support: BlockShapes,
    pub rules: StateValues<Rule>,
}

#[derive(Default)]
pub(super) struct Tables {
    pub extras: BTreeMap<String, Extra>,
    pub summaries: BTreeMap<String, Summary>,
    pub lights: BTreeMap<String, Option<(u8, bool)>>,
    pub recovered: BTreeMap<String, usize>,
    pub unsupported_lights: BTreeMap<String, usize>,
    defaults: BTreeMap<String, u8>,
    pub unresolved_items: BTreeSet<String>,
    pub conflicts: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Summary {
    pub states: usize,
    pub known: [usize; 6],
    pub dynamic: usize,
    pub limited: bool,
    pub candidate: Option<Candidate>,
}
pub(super) struct Candidate {
    pub key: String,
    pub source: String,
    pub gained: [usize; 6],
    pub sample: serde_json::Value,
}

fn known(row: &Row) -> [bool; 6] {
    [
        row.outline.is_some(),
        row.collision.is_some(),
        row.occlusion.is_some(),
        row.interaction.is_some(),
        row.light.is_some(),
        row.support.is_some(),
    ]
}

// Only eliminate an axis when all states along it are proven equivalent.
// Missing values are not evidence of equality.
pub(super) fn invariant(result: &Behavior, wire: &Domains, key: &str) -> bool {
    if result.incomplete
        || result.ambiguous
        || result.rows.len() != wire.values().map(Vec::len).product::<usize>()
    {
        return false;
    }
    let stride = wire
        .iter()
        .filter(|(k, _)| k.as_str() > key)
        .map(|(_, v)| v.len())
        .product::<usize>();
    result.rows.iter().enumerate().all(|(i, (_, row))| {
        let base = i - (i / stride % wire[key].len()) * stride;
        !known(row).contains(&false) && row == &result.rows[base].1
    })
}

pub(super) fn candidate(id: &str, base: &Behavior, other: &Behavior) -> Option<Candidate> {
    if base.incomplete
        || other.incomplete
        || base.rows.len() != other.rows.len()
        || base.defaults_known != other.defaults_known
        || base.defaults != other.defaults
        || base.occludes != other.occludes
    {
        return None;
    }
    let mut gained = [0; 6];
    let mut hash = Sha256::new();
    for ((state, a), (second, b)) in base.rows.iter().zip(&other.rows) {
        if state != second || a.collision.is_some() && a.conditional != b.conditional {
            return None;
        }
        macro_rules! preserves {
            ($($k:ident),*)=> {$(if a.$k.is_some() && a.$k!=b.$k {return None;})*};
        }
        preserves!(
            outline,
            collision,
            occlusion,
            interaction,
            light,
            support,
            skylight,
            dampening
        );
        for (i, (old, new)) in known(a).into_iter().zip(known(b)).enumerate() {
            gained[i] += usize::from(!old && new);
        }
        hash.update(format!("{state:?}{a:?}{b:?}"));
    }
    if gained == [0; 6] {
        return None;
    }
    let key = format!("{id}@{:x}#behavior", hash.finalize());
    Some(Candidate {
        key,
        source: other.source.clone(),
        sample: serde_json::json!({
            "registration":base.source,
            "examples":other.rows.iter().take(3).map(|(s,row)|serde_json::json!({
                "state":s,"collision":row.collision.as_ref().map(|b|b.iter().take(4).collect::<Vec<_>>()),
                "outline":row.outline.as_ref().map(|b|b.iter().take(4).collect::<Vec<_>>()),
                "light":row.light
            })).collect::<Vec<_>>()
        }),
        gained,
    })
}

fn select<T: PartialEq>(
    data: &Behavior,
    layout: &Domains,
    default: T,
    value: impl Fn(&Row) -> T,
) -> StateValues<T> {
    let mut spec = StateValues {
        property: String::new(),
        properties: layout.keys().cloned().collect(),
        values: BTreeMap::new(),
        default: Some(default),
    };
    let count = layout.values().map(Vec::len).product::<usize>();
    for (state, row) in &data.rows {
        let key = layout
            .keys()
            .map(|k| state[k].as_str())
            .collect::<Vec<_>>()
            .join(",");
        spec.values.entry(key).or_insert_with(|| value(row));
    }
    if !spec.values.is_empty()
        && spec.values.len() == count
        && spec
            .values
            .values()
            .all(|v| Some(v) == spec.values.values().next())
    {
        spec.default = spec.values.pop_first().map(|(_, v)| v);
        spec.values.clear();
        spec.properties.clear();
    }
    spec
}

fn cube() -> Boxes {
    vec![[0., 0., 0., 1., 1., 1.]]
}

impl Tables {
    pub(super) fn install(
        &mut self,
        b: &mut Block,
        wire: &Domains,
        layout: &Domains,
        declared: bool,
        base: Behavior,
        refined: Option<Behavior>,
        choices: &BTreeSet<String>,
    ) {
        let mut summary = Summary {
            states: wire.values().map(Vec::len).product(),
            limited: base.incomplete,
            candidate: refined.as_ref().and_then(|r| candidate(&b.id, &base, r)),
            ..Default::default()
        };
        for (_, row) in &base.rows {
            for (n, ok) in summary.known.iter_mut().zip(known(row)) {
                *n += usize::from(ok);
            }
            summary.dynamic += usize::from(row.conditional.is_some());
        }
        let apply = summary
            .candidate
            .as_ref()
            .is_some_and(|c| choices.contains(&c.key));
        self.summaries.insert(b.id.clone(), summary);
        let data = if apply { refined.unwrap_or(base) } else { base };
        let mut defaults = BTreeMap::new();
        for (key, values) in wire {
            let value = data
                .defaults
                .get(key)
                .map(String::as_str)
                .map(|v| match v {
                    "1" if values.iter().any(|v| v == "true") => "true",
                    "0" if values.iter().any(|v| v == "false") => "false",
                    _ => v,
                })
                .filter(|v| values.iter().any(|s| s.as_str() == *v));
            if let Some(v) = value.or_else(|| {
                if declared && data.defaults_known && !data.defaults.contains_key(key) {
                    values.first().map(String::as_str)
                } else {
                    None
                }
            }) {
                defaults.insert(key.clone(), v.to_owned());
                if layout.contains_key(key) {
                    b.default_state.insert(key.clone(), v.to_owned());
                }
            }
        }
        // Never use the brightest state as the luminance of an unplaced item.
        // An unresolved axis is harmless only if every possible completion
        // of the confirmed default properties has the same known emission.
        let default_light = if defaults.len() == wire.len() {
            data.rows
                .iter()
                .find(|(s, _)| s == &defaults)
                .and_then(|(_, r)| r.light)
        } else if !data.incomplete {
            let mut levels = data
                .rows
                .iter()
                .filter(|(s, _)| defaults.iter().all(|(k, v)| s.get(k) == Some(v)))
                .map(|(_, r)| r.light);
            levels
                .next()
                .flatten()
                .filter(|n| levels.all(|m| m == Some(*n)))
        } else {
            None
        };
        if let Some(n) = default_light {
            self.defaults.insert(b.id.clone(), n);
        }
        b.properties.light = default_light;
        b.state_light = Some(select(&data, layout, 0, |r| r.light.unwrap_or(0)));
        b.properties.occludes = Some(
            data.occludes == Some(true)
                && data
                    .rows
                    .iter()
                    .any(|(_, r)| r.occlusion.as_ref().is_some_and(|v| !v.is_empty())),
        );
        // Unknown collision stays solid for client prediction. Unknown
        // occlusion must never make a neighbouring face disappear. A proven
        // empty shape is distinct from an unavailable result on every channel.
        b.shapes = Some(BlockShapes(select(&data, layout, cube(), |r| {
            r.outline.clone().unwrap_or_else(cube)
        })));
        b.collision_shapes = Some(BlockShapes(select(&data, layout, cube(), |r| {
            r.collision.clone().unwrap_or_else(cube)
        })));
        b.interaction_shapes = data
            .rows
            .iter()
            .any(|(_, r)| r.interaction.as_ref().is_some_and(|v| !v.is_empty()))
            .then(|| {
                BlockShapes(select(&data, layout, vec![], |r| {
                    r.interaction.clone().unwrap_or_default()
                }))
            });
        self.extras.insert(
            b.id.clone(),
            Extra {
                support: BlockShapes(select(&data, layout, vec![], |r| {
                    r.support.clone().unwrap_or_default()
                })),
                occlusion: BlockShapes(select(&data, layout, vec![], |r| {
                    r.occlusion.clone().unwrap_or_default()
                })),
                rules: select(&data, layout, Rule::default(), |r| Rule {
                    sky: r.skylight,
                    damp: r.dampening,
                    conditional: r.conditional.clone(),
                }),
            },
        );
    }

    pub(super) fn items(&mut self, mods: &[ContentMod], bindings: &BTreeMap<String, String>) {
        let mut block_items = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for m in mods.iter().filter(|m| m.content.jar_assets_only) {
            block_items.extend(
                m.content
                    .blocks
                    .iter()
                    .filter(|b| b.item)
                    .map(|b| b.id.as_str()),
            );
            ids.extend(m.content.items.iter().map(|i| i.id.as_str()));
        }
        ids.extend(block_items.iter().copied());
        let mut declared = BTreeMap::<String, Option<(u8, bool)>>::new();
        let mut left = 2 * 1024 * 1024usize;
        for m in mods.iter().filter(|m| m.content.jar_assets_only) {
            for path in &m.content.files {
                if !path
                    .strip_prefix("assets/")
                    .and_then(|s| s.split_once('/'))
                    .is_some_and(|(_, s)| {
                        s.starts_with("dynamiclights/item/") && s.ends_with(".json")
                    })
                {
                    continue;
                }
                let parsed = (|| {
                    if left == 0 {
                        return None;
                    }
                    let bytes = m.content.file(path).ok()?;
                    let size = bytes.len().max(1);
                    let fits = size <= left;
                    left = left.saturating_sub(size);
                    if bytes.len() > 16384 || !fits {
                        return None;
                    }
                    let spec: Light = serde_json::from_slice(&bytes).ok()?;
                    let names = match spec.filter.items {
                        Items::One(id) => vec![id],
                        Items::Many(ids) => ids,
                    };
                    if names.is_empty() || names.len() > 128 {
                        return None;
                    }
                    let mut entries = vec![];
                    for name in names {
                        if name.starts_with('#') || !name.contains(':') {
                            return None;
                        }
                        if !ids.contains(name.as_str()) {
                            continue;
                        }
                        let n = match &spec.luminance {
                            Level::Number(n) if *n <= 15 => *n,
                            Level::Block { kind } if kind == "block_self" => {
                                *self.defaults.get(bindings.get(&name).unwrap_or(&name))?
                            }
                            _ => return None,
                        };
                        entries.push((name, (n, spec.water_sensitive)));
                    }
                    Some(entries)
                })();
                let Some(entries) = parsed else {
                    *self.unsupported_lights.entry(m.id.clone()).or_default() += 1;
                    continue;
                };
                for (id, value) in entries {
                    declared
                        .entry(id)
                        .and_modify(|prev| {
                            if *prev != Some(value) {
                                *prev = None;
                            }
                        })
                        .or_insert(Some(value));
                }
            }
        }
        for id in ids {
            let level = match declared.get(id) {
                Some(Some(value)) => Some(*value),
                Some(None) => {
                    self.conflicts.insert(id.to_owned());
                    None
                }
                None if block_items.contains(id) || bindings.contains_key(id) => {
                    let n = self
                        .defaults
                        .get(bindings.get(id).map_or(id, String::as_str));
                    if n.is_none() {
                        self.unresolved_items.insert(id.to_owned());
                    }
                    n.map(|n| (*n, false))
                }
                None => continue,
            };
            // An explicit null prevents the default local state of an
            // unresolved BlockItem from masquerading as its Java default.
            self.lights.insert(id.to_owned(), level);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Light {
    #[serde(rename = "match")]
    filter: Filter,
    luminance: Level,
    #[serde(default)]
    water_sensitive: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    items: Items,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Items {
    One(String),
    Many(Vec<String>),
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Level {
    Number(u8),
    Block {
        #[serde(rename = "type")]
        kind: String,
    },
}

// Missing historical images are supplemented only for static analysis.
// No class is added to the callback VM or written back into the HMOD.
pub(super) fn scan_jar(
    m: &ContentMod,
    owner: &str,
    scan: &mut Scan,
    left: &mut usize,
    originals: &mut runtime::Originals,
    supplement: &mut usize,
) -> usize {
    let mut part = Scan::default();
    let mut seen = BTreeSet::new();
    let read = runtime::visit_analysis(m, owner, left, None, |name, bytes| {
        if part.scan(owner, name, bytes).is_ok() {
            seen.insert(name.to_owned());
        }
        Ok(())
    });
    if read.is_err() {
        part = Scan::default();
        seen.clear();
    }
    let mut recovered = 0;
    if (read.is_err() || semantic::incomplete_import(m))
        && *supplement > 0
        && let Some(mut jar) = originals.open_matching(m)
    {
        for i in 0..jar.len() {
            if recovered >= 4096 || *supplement == 0 {
                break;
            }
            let Ok(file) = jar.by_index(i) else {
                continue;
            };
            let Some(name) = file
                .name()
                .ok()
                .and_then(|s| s.strip_suffix(".class").map(str::to_owned))
            else {
                continue;
            };
            let size = file.size() as usize;
            if name.starts_with("META-INF/")
                || name.starts_with("assets/")
                || name.starts_with("data/")
                || seen.contains(&name)
                || !runtime::binary_name(&name.replace('/', "."))
                || size == 0
                || size > (*supplement).min(256 * 1024)
            {
                continue;
            }
            *supplement -= size;
            let mut bytes = Vec::new();
            if file.take(size as u64 + 1).read_to_end(&mut bytes).ok() == Some(size)
                && part.scan(owner, &name, &bytes).is_ok()
            {
                recovered += 1;
            }
        }
    }
    scan.merge(part);
    recovered
}
