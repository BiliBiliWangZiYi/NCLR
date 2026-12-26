//! Recover inherited behavior from the installed engine's own, identity-checked
//! tables. Java class identity comes from the protocol scanner. No block name
//! suffixes, raw state IDs or order of registration select a template.
use super::*;
use horizon_core::geometry::Axis;
use horizon_world::{
    collision::CachedCollisionRegistry,
    registry::{BlockRegistry, BlockStateId, BlockTableFile},
};
use hzr_export_models::block_states::{behavior::State, hooks::vanilla_instance_class};
use std::path::Path;

#[derive(Default)]
pub(in crate::fabric_items) struct Templates(BTreeMap<&'static str, Family>);
#[derive(Default)]
struct Family {
    keys: BTreeSet<String>,
    rows: BTreeMap<State, Row>,
    occludes: Option<bool>,
    invalid: bool,
}

#[derive(Deserialize)]
struct Facts {
    states: Vec<Fact>,
}
#[derive(Deserialize)]
struct Fact {
    id: usize,
    outline: Option<Boxes>,
    emission: u8,
    can_occlude: bool,
    skylight_down: bool,
    dampening: u8,
}

fn read(base: &Path, file: &str, limit: u64) -> Option<Vec<u8>> {
    let f = std::fs::File::open(base.join(file)).ok()?;
    let n = f.metadata().ok()?.len();
    if n > limit {
        return None;
    }
    let mut out = Vec::with_capacity(n as usize);
    f.take(n + 1).read_to_end(&mut out).ok()?;
    (out.len() == n as usize).then_some(out)
}
fn table<'a>(
    base: &Path,
    file: &str,
    reg: &'a BlockRegistry,
) -> Option<CachedCollisionRegistry<'a>> {
    let bytes = read(base, file, 32 << 20)?;
    let f = BlockTableFile::read(&bytes, reg).ok()?;
    CachedCollisionRegistry::from_table(f.table("inherited shape").ok()?).ok()
}
fn boxes(t: &Option<CachedCollisionRegistry<'_>>, id: BlockStateId) -> Option<Boxes> {
    let shape = t.as_ref()?.cached_shape(id).ok()??;
    let b = shape.boxes();
    if b.len() > 64 {
        return None;
    }
    Some(
        b.iter()
            .map(|a| {
                [
                    a.min(Axis::X),
                    a.min(Axis::Y),
                    a.min(Axis::Z),
                    a.max(Axis::X),
                    a.max(Axis::Y),
                    a.max(Axis::Z),
                ]
            })
            .collect(),
    )
}

// A common ancestor does not imply identical settings. Keep a channel only
// when all vanilla implementations with that property tuple agree.
fn intersect(a: &mut Row, b: &Row) {
    macro_rules! same {($($k:ident),*)=>{$(if a.$k!=b.$k{a.$k=None;})*};}
    same!(
        collision,
        outline,
        support,
        occlusion,
        light,
        skylight,
        dampening,
        interaction
    );
}
fn supplement(a: &mut Row, b: &Row) {
    macro_rules! fill {($($k:ident),*)=>{$(if a.$k.is_none(){a.$k=b.$k.clone();})*};}
    fill!(
        outline,
        support,
        occlusion,
        light,
        skylight,
        dampening,
        interaction
    );
    if a.collision.is_none() && a.conditional.is_none() {
        a.collision = b.collision.clone();
    }
}
impl Templates {
    pub(in crate::fabric_items) fn load(base: &Path) -> Option<Self> {
        let (reg, _) =
            BlockRegistry::from_facts_json_bytes(&read(base, "facts.json", 32 << 20)?).ok()?;
        let gameplay = read(base, "gameplay-facts.json", 128 << 20)
            .and_then(|v| serde_json::from_slice::<Facts>(&v).ok())
            .filter(|v| {
                v.states.len() == reg.len() && v.states.iter().enumerate().all(|(i, s)| i == s.id)
            });
        let collision = table(base, "cached-collision.nbt", &reg);
        let occlusion = table(base, "occlusion.nbt", &reg);
        let support = table(base, "worldgen/blocks/cached-support.nbt", &reg);
        let mut out = Self::default();
        for n in 0..reg.len() {
            let id = BlockStateId(n as u32);
            let state = reg.state(id)?;
            let Some(class) = vanilla_instance_class(&state.name) else {
                continue;
            };
            let family = out.0.entry(class).or_default();
            let props: State = state
                .properties
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let spec = gameplay.as_ref().map(|g| &g.states[n]);
            let occludes = spec.map(|s| s.can_occlude);
            if family.rows.is_empty() {
                family.keys = props.keys().cloned().collect();
                family.occludes = occludes;
            } else {
                if family.occludes != occludes {
                    family.occludes = None;
                }
                if !family.keys.iter().eq(props.keys()) {
                    family.invalid = true;
                }
            }
            let row = Row {
                outline: spec
                    .and_then(|s| s.outline.clone())
                    .filter(|b| b.len() <= 64),
                light: spec.map(|s| s.emission).filter(|n| *n <= 15),
                skylight: spec.map(|s| s.skylight_down),
                dampening: spec.map(|s| s.dampening).filter(|n| *n <= 15),
                collision: boxes(&collision, id),
                support: boxes(&support, id),
                occlusion: boxes(&occlusion, id),
                ..Default::default()
            };
            family
                .rows
                .entry(props)
                .and_modify(|old| intersect(old, &row))
                .or_insert(row);
        }
        log::info!(
            "Fabric inherited shapes: {} families, collision={} support={} occlusion={} gameplay={}",
            out.0.len(),
            collision.is_some(),
            support.is_some(),
            occlusion.is_some(),
            gameplay.is_some()
        );
        Some(out)
    }
    pub(in crate::fabric_items) fn apply(
        &self,
        class: &str,
        wire: &Domains,
        data: &mut Behavior,
    ) -> bool {
        let Some(family) = self.0.get(class) else {
            return false;
        };
        if family.invalid || wire.len() > 12 {
            return false;
        }
        // If a newer runtime has additional axes, retain only the channels
        // that agree for every possible completion of the missing axes.
        let mut projected = BTreeMap::<State, Row>::new();
        let keys: BTreeSet<_> = family
            .keys
            .iter()
            .filter(|k| wire.contains_key(*k))
            .cloned()
            .collect();
        let source = if keys.len() == family.keys.len() {
            &family.rows
        } else {
            if keys.is_empty() {
                return false;
            }
            for (props, row) in &family.rows {
                let key = keys.iter().map(|k| (k.clone(), props[k].clone())).collect();
                projected
                    .entry(key)
                    .and_modify(|old| intersect(old, row))
                    .or_insert_with(|| row.clone());
            }
            &projected
        };
        let Some(count) = wire
            .values()
            .try_fold(1usize, |n, v| n.checked_mul(v.len()))
        else {
            return false;
        };
        if !(1..=4096).contains(&count) {
            return false;
        }
        let mut rows = Vec::with_capacity(count);
        let mut remaining = 65_536usize;
        for i in 0..count {
            let mut j = i;
            let mut state = State::new();
            for (key, values) in wire.iter().rev() {
                state.insert(key.clone(), values[j % values.len()].clone());
                j /= values.len();
            }
            let key: State = keys.iter().map(|k| (k.clone(), state[k].clone())).collect();
            let Some(row) = source.get(&key) else {
                return false;
            };
            let boxes = [&row.collision, &row.support, &row.outline, &row.occlusion]
                .into_iter()
                .flatten()
                .map(Vec::len)
                .sum::<usize>();
            let Some(next) = remaining.checked_sub(boxes) else {
                return false;
            };
            remaining = next;
            rows.push((state, row));
        }
        if data.rows.len() > count || !data.rows.iter().zip(&rows).all(|(a, b)| a.0 == b.0) {
            return false;
        }
        if data.source.is_empty() {
            data.source = class.to_owned();
        }
        if data.occludes.is_none() {
            data.occludes = family.occludes;
        }
        for (i, (state, row)) in rows.into_iter().enumerate() {
            if data.rows.len() == i {
                data.rows.push((state, Row::default()));
            }
            let dst = &mut data.rows[i].1;
            if data.occludes == Some(false) && dst.occlusion.is_none() {
                dst.occlusion = Some(vec![]);
            }
            supplement(dst, row);
        }
        true
    }
}

// Keep a separate proposal for resource-only geometry. A render cuboid is
// evidence, not proof of a solid collision volume. The verifier accepts only
// a fingerprint of the exact local proposal and never model-supplied boxes.
use horizon_assets::{
    blockstate::{
        BlockStateFile, Variant, VariantSet,
        bind::{PropertyValues, SelectedModels},
    },
    model::{CuboidModel, RotationValue},
};
use horizon_mod_package::content::FileReader;

fn rotate(mut b: [f64; 6], turns: [u8; 3]) -> [f64; 6] {
    for (times, (x, y)) in turns.into_iter().zip([(1, 2), (2, 0), (0, 1)]) {
        for _ in 0..times % 4 {
            (b[x], b[y], b[x + 3], b[y + 3]) = (b[y], 1. - b[x + 3], b[y + 3], 1. - b[x]);
        }
    }
    b
}

fn model_boxes(reader: &mut FileReader<'_>, model: &str, left: &mut usize) -> Option<Boxes> {
    let mut key = model.to_owned();
    for _ in 0..12 {
        let (ns, path) = key.split_once(':').unwrap_or(("minecraft", &key));
        let data = reader
            .read(&format!("assets/{ns}/models/{path}.json"))
            .ok()?;
        *left = left.checked_sub(data.len().max(1))?;
        if data.len() > 128 << 10 {
            return None;
        }
        let def = CuboidModel::from_json(std::str::from_utf8(&data).ok()?).ok()?;
        if def.loader.is_some() || def.transform.is_some() {
            return None;
        }
        if let Some(elements) = def.elements {
            if !(1..=32).contains(&elements.len()) {
                return None;
            }
            return elements
                .into_iter()
                .map(|e| {
                    let e = e?;
                    // Some exporters emit an explicit zero rotation on every
                    // part. Nonzero element rotations still require a renderer.
                    let rotated = e.rotation.as_ref().is_some_and(|r| match &r.value {
                        RotationValue::SingleAxis { angle, .. } => *angle != 0.,
                        RotationValue::EulerXyz(angles) => *angles != [0.; 3],
                    });
                    if rotated || e.faces.is_empty() {
                        return None;
                    }
                    let mut b = [0.; 6];
                    for i in 0..3 {
                        b[i] = e.from[i] as f64 / 16.;
                        b[i + 3] = e.to[i] as f64 / 16.;
                        if !(0. <= b[i] && b[i] < b[i + 3] && b[i + 3] <= 1.) {
                            return None;
                        }
                    }
                    Some(b)
                })
                .collect();
        }
        key = def.parent?;
    }
    None
}

fn selection(v: &VariantSet, get: &mut impl FnMut(&Variant) -> Option<Boxes>) -> Option<Boxes> {
    match v {
        VariantSet::Single(v) => get(v),
        VariantSet::Weighted(list) => {
            let first = get(&list.first()?.0)?;
            for (variant, _) in &list[1..] {
                if get(variant)? != first {
                    return None;
                }
            }
            Some(first)
        }
    }
}
pub(in crate::fabric_items) fn propose(
    reader: &mut FileReader<'_>,
    id: &str,
    wire: &Domains,
    base: &mut Behavior,
    left: &mut usize,
) -> Option<Behavior> {
    if base.incomplete
        || *left == 0
        || base.rows.len() > 512
        || !base.rows.is_empty()
            && base
                .rows
                .iter()
                .all(|(_, r)| r.outline.is_some() && r.collision.is_some() && r.support.is_some())
    {
        return None;
    }
    let (ns, path) = id.split_once(':')?;
    let data = reader
        .read(&format!("assets/{ns}/blockstates/{path}.json"))
        .ok()?;
    *left = left.checked_sub(data.len().max(1))?;
    if data.len() > 128 << 10 {
        return None;
    }
    let BlockStateFile::Vanilla(def) =
        BlockStateFile::from_json(std::str::from_utf8(&data).ok()?).ok()?
    else {
        return None;
    };
    let schema = wire
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                PropertyValues::Named(v.iter().cloned().collect()),
            )
        })
        .collect();
    let count = wire
        .values()
        .try_fold(1usize, |n, v| n.checked_mul(v.len()))?;
    if !(1..=512).contains(&count) {
        return None;
    }
    let mut states = Vec::with_capacity(count);
    for i in 0..count {
        let mut j = i;
        let mut state = State::new();
        for (key, values) in wire.iter().rev() {
            state.insert(key.clone(), values[j % values.len()].clone());
            j /= values.len();
        }
        states.push(state);
    }
    let picks = def.bind(&schema, &states).ok()?;
    let mut cache = BTreeMap::<String, Boxes>::new();
    let mut steps = 16384usize;
    let mut get = |v: &Variant| {
        steps = steps.checked_sub(1)?;
        if !cache.contains_key(&v.model) {
            if cache.len() >= 128 {
                return None;
            }
            cache.insert(v.model.clone(), model_boxes(reader, &v.model, left)?);
        }
        Some(
            cache[&v.model]
                .iter()
                .map(|b| rotate(*b, v.rotations))
                .collect::<Boxes>(),
        )
    };
    let mut geometry = vec![];
    for pick in picks {
        let mut shape = vec![];
        match pick? {
            SelectedModels::Variant(i) => {
                shape = selection(&def.variants.as_ref()?.get(i)?.1, &mut get)?
            }
            SelectedModels::Multipart(parts) => {
                for i in parts {
                    shape.extend(selection(
                        &def.multipart.as_ref()?.get(i)?.variant,
                        &mut get,
                    )?);
                    if shape.len() > 32 {
                        return None;
                    }
                }
            }
        }
        if shape.is_empty() {
            return None;
        }
        geometry.push(shape);
    }
    if base.rows.is_empty() {
        base.rows = states.into_iter().map(|p| (p, Row::default())).collect();
    } else if base.rows.len() != count
        || !base
            .rows
            .iter()
            .zip(&states)
            .all(|((k, _), expected)| k == expected)
    {
        return None;
    }
    let mut result = base.clone();
    result.source = format!("model:{id}");
    for ((_, row), shape) in result.rows.iter_mut().zip(geometry) {
        row.outline.get_or_insert_with(|| shape.clone());
        if row.conditional.is_none() {
            row.collision.get_or_insert(shape);
            if row.support.is_none() {
                row.support = row.collision.clone();
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bound_models_remain_optional_and_preserve_confirmed_channels() {
        use crate::fabric_items::{convert_generic, tests::make_jar};
        use horizon_mod_package::{Content, Package, mod_list::JavaProfile};
        let jar = make_jar(&[
            ("fabric.mod.json", br#"{"id":"demo","version":"1"}"#),
            ("assets/demo/blockstates/panel.json", br#"{"variants":{"facing=north":{"model":"demo:block/panel"},"facing=east":{"model":"demo:block/panel","y":90}}}"#),
            ("assets/demo/models/block/panel.json", br##"{"elements":[{"from":[0,0,0],"to":[16,16,4],"rotation":{"angle":0,"axis":"y","origin":[8,8,8]},"faces":{"north":{"texture":"#side"}}}]}"##),
        ]);
        let (_, bytes) = convert_generic(&jar, JavaProfile::V1_21_1).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("demo.hmod");
        std::fs::write(&path, bytes).unwrap();
        let package = Package::read(&path).unwrap();
        let content = Content::read(&path, &package.manifest).unwrap();
        let mut reader = content.reader().unwrap();
        let domains = Domains::from([("facing".into(), vec!["north".into(), "east".into()])]);
        let mut base = Behavior::default();
        let mut budget = 16384;
        let suggestion =
            propose(&mut reader, "demo:panel", &domains, &mut base, &mut budget).unwrap();
        assert!(base.rows.iter().all(|(_, r)| r.collision.is_none()));
        assert_ne!(
            suggestion.rows[0].1.collision,
            suggestion.rows[1].1.collision
        );
        assert!(candidate("demo:panel", &base, &suggestion).is_some());
        base.rows[0].1.collision = Some(vec![]);
        let next = propose(&mut reader, "demo:panel", &domains, &mut base, &mut budget).unwrap();
        assert_eq!(next.rows[0].1.collision, Some(vec![]));
        assert_eq!(next.rows[0].1.support, Some(vec![]));
    }

    #[test]
    fn conflicting_channels_and_empty_shapes_are_distinct() {
        let mut r = Row {
            collision: Some(vec![]),
            light: Some(3),
            ..Default::default()
        };
        let other = Row {
            collision: Some(vec![]),
            light: Some(0),
            ..Default::default()
        };
        intersect(&mut r, &other);
        assert_eq!(r.light, None);
        supplement(
            &mut r,
            &Row {
                collision: Some(cube()),
                ..Default::default()
            },
        );
        assert_eq!(r.collision, Some(vec![]));
        let quarter = rotate([0., 0., 0., 1., 1., 0.25], [0, 1, 0]);
        assert_eq!(quarter, [0.75, 0., 0., 1., 1., 1.]);
    }
    #[test]
    fn added_runtime_axis_must_agree_before_projection() {
        let mut family = Family::default();
        family.keys.extend(["new".to_owned(), "axis".to_owned()]);
        for (v, light) in [("false", 2), ("true", 7)] {
            family.rows.insert(
                State::from([("axis".into(), "x".into()), ("new".into(), v.into())]),
                Row {
                    collision: Some(cube()),
                    light: Some(light),
                    ..Default::default()
                },
            );
        }
        let templates = Templates(BTreeMap::from([("base", family)]));
        let mut data = Behavior::default();
        assert!(templates.apply(
            "base",
            &Domains::from([("axis".into(), vec!["x".into()])]),
            &mut data
        ));
        assert_eq!(data.rows[0].1.collision, Some(cube()));
        assert_eq!(data.rows[0].1.light, None);
    }
    #[test]
    fn inherited_geometry_follows_values_not_state_numbers() {
        let mut f = Family::default();
        f.keys.insert("raised".into());
        for (value, y) in [("yes", 0.75), ("no", 0.25)] {
            let shape = vec![[0., 0., 0., 1., y, 1.]];
            f.rows.insert(
                State::from([("raised".into(), value.into())]),
                Row {
                    collision: Some(shape),
                    ..Default::default()
                },
            );
        }
        let templates = Templates(BTreeMap::from([("base", f)]));
        let mut b = Behavior::default();
        let mut wire = Domains::from([("raised".into(), vec!["no".into(), "yes".into()])]);
        assert!(!templates.apply("other", &wire, &mut b));
        assert!(templates.apply("base", &wire, &mut b));
        assert_eq!(b.rows[0].1.collision.as_ref().unwrap()[0][4], 0.25);
        assert_eq!(b.rows[1].1.collision.as_ref().unwrap()[0][4], 0.75);
        wire.get_mut("raised").unwrap().push("other".into());
        assert!(!templates.apply("base", &wire, &mut b));
    }
}
