//! Bounded, read-only recovery of 1.21.1 item settings, entity declarations
//! and item-on-block renderers. Input is the verified per-package class index.
use crate::{
    classfile::{self, ClassFile, Constant},
    components::instructions,
    LayerScan,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type Op = (u8, usize);
type Key = (String, String, String);
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Food {
    pub nutrition: u32,
    pub saturation: f32,
    pub always: bool,
    pub fast: bool,
    pub bowl: bool,
    pub drink: bool,
    pub max: u8,
    pub effects: bool,
}
#[derive(Default)]
pub struct Traits {
    pub foods: BTreeMap<String, Food>,
    pub colors: BTreeMap<String, [u32; 2]>,
    pub sizes: BTreeMap<String, [f32; 2]>,
    pub layers: BTreeMap<String, Value>,
    pub surfaces: BTreeSet<String>,
    /// Surface handlers that declare a Hand parameter but read the player's
    /// main-hand stack directly. They need a local hand-position bridge when
    /// an off-hand ingredient is being placed.
    pub surface_main_hand_only: BTreeSet<String>,
    pub tools: BTreeSet<String>,
    pub templates: BTreeMap<String, String>,
    pub sprites: BTreeSet<String>,
    pub creatures: BTreeSet<String>,
    pub model_owners: BTreeMap<String, String>,
}
#[derive(Default)]
pub struct Scan {
    layers: LayerScan,
    definitions: BTreeMap<Key, Food>,
    wrappers: BTreeMap<Key, (bool, u8)>,
    bindings: BTreeMap<String, Option<(Key, Option<Key>)>>,
    renderers: BTreeSet<String>,
    uses: BTreeSet<String>,
    main_hand_uses: BTreeSet<String>,
    drinks: BTreeSet<String>,
    parents: BTreeMap<String, String>,
    item_classes: BTreeMap<String, String>,
    out: Traits,
}
fn text(c: &ClassFile, (op, i): Op) -> Option<String> {
    if !matches!(op, 0x12 | 0x13) || !matches!(c.constants.get(i)?, Constant::String(_)) {
        return None;
    }
    classfile::string_constant(&c.constants, i).filter(|v| !v.is_empty() && v.len() <= 128)
}
fn int(c: &ClassFile, (op, i): Op) -> Option<i32> {
    match op {
        2..=8 => Some(i32::from(op) - 3),
        0x10 => Some(i as i8 as i32),
        0x11 => Some(i as i16 as i32),
        0x12 | 0x13 => match c.constants.get(i)? {
            Constant::Integer(n) => Some(*n),
            _ => None,
        },
        _ => None,
    }
}
fn float(c: &ClassFile, (op, i): Op) -> Option<f32> {
    match op {
        0xb..=0xd => Some((op - 0xb) as f32),
        0x12 | 0x13 => match c.constants.get(i)? {
            Constant::Float(n) => Some(*n),
            _ => None,
        },
        _ => None,
    }
}
fn target(c: &ClassFile, index: usize) -> Option<Key> {
    let Constant::InvokeDynamic { bootstrap, .. } = c.constants.get(index)? else {
        return None;
    };
    c.bootstraps
        .get(*bootstrap)?
        .arguments
        .iter()
        .find_map(|i| {
            let Constant::MethodHandle { reference } = c.constants.get(*i)? else {
                return None;
            };
            classfile::method_ref(&c.constants, *reference)
        })
}
fn property(c: &ClassFile, ops: &[Op]) -> Option<Food> {
    let mut food = Food {
        max: 64,
        ..Default::default()
    };
    let (mut n, mut s) = (None, None);
    for (i, &(op, k)) in ops.iter().enumerate() {
        if op != 0xb6 {
            continue;
        }
        let (ty, m, _) = classfile::method_ref(&c.constants, k)?;
        if ty != "net/minecraft/class_4174$class_4175" {
            continue;
        }
        match m.as_str() {
            "method_19238" => n = int(c, *ops.get(i.checked_sub(1)?)?),
            "method_19237" => s = float(c, *ops.get(i.checked_sub(1)?)?),
            "method_19240" => food.always = true,
            "method_19241" => food.fast = true,
            "method_19239" => food.effects = true,
            "method_19242" => {
                let n = n?;
                let s = s.unwrap_or(0.);
                if !(0..=1024).contains(&n) || !(0.0..=1024.).contains(&s) {
                    return None;
                }
                food.nutrition = n as u32;
                food.saturation = 2. * n as f32 * s;
                return Some(food);
            }
            _ => {}
        }
    }
    None
}
fn settings(c: &ClassFile, ops: &[Op]) -> Option<(bool, u8)> {
    let (mut attached, mut bowl, mut max) = (false, false, 64);
    for (i, &(op, k)) in ops.iter().enumerate() {
        if op != 0xb6 {
            continue;
        }
        let (owner, name, _) = classfile::method_ref(&c.constants, k)?;
        if owner != "net/minecraft/class_1792$class_1793" {
            continue;
        }
        let previous = ops.get(i.checked_sub(1)?)?;
        match name.as_str() {
            "method_19265" => attached = true,
            "method_7896" if previous.0 == 0xb2 => {
                bowl = classfile::field_ref(&c.constants, previous.1)
                    .is_some_and(|(o, n, _)| o == "net/minecraft/class_1802" && n == "field_8428")
            }
            "method_7889" => {
                if let Some(n @ 1..=99) = int(c, *previous) {
                    max = n as u8
                }
            }
            _ => {}
        }
    }
    attached.then_some((bowl, max))
}
fn binding(c: &ClassFile, ops: &[Op]) -> Option<(Key, Option<Key>)> {
    let mut found = None;
    for w in ops.windows(2) {
        if w[0].0 != 0xb2 || !matches!(w[1].0, 0xb6 | 0xb8) {
            continue;
        }
        let field = classfile::field_ref(&c.constants, w[0].1)?;
        if field.2 != "Lnet/minecraft/class_4174;" {
            continue;
        }
        let method = classfile::method_ref(&c.constants, w[1].1)?;
        if !method
            .2
            .starts_with("(Lnet/minecraft/class_4174;)Lnet/minecraft/class_1792$class_1793;")
        {
            continue;
        }
        let direct =
            method.0 == "net/minecraft/class_1792$class_1793" && method.1 == "method_19265";
        if found.is_some() {
            return None;
        }
        found = Some((field, (!direct).then_some(method)));
    }
    found
}
fn egg(c: &ClassFile, ops: &[Op]) -> Option<[u32; 2]> {
    for (i, &(op, k)) in ops.iter().enumerate() {
        if op != 0xb7 {
            continue;
        }
        let (_, name, d) = classfile::method_ref(&c.constants, k)?;
        if name != "<init>"
            || !d.starts_with("(Lnet/minecraft/class_1299;IILnet/minecraft/class_1792$class_1793;")
        {
            continue;
        }
        let mut values = vec![];
        for (j, &v) in ops[..i].iter().enumerate() {
            if v.0 == 0xbb
                && classfile::class_name(&c.constants, v.1) == "net/minecraft/class_1792$class_1793"
            {
                break;
            }
            if let Some(s) = text(c, v) {
                if s.len() == 6 && ops.get(j + 1).and_then(|x| int(c, *x)) == Some(16) {
                    if let Ok(n) = u32::from_str_radix(&s, 16) {
                        values.push(n);
                    }
                }
            } else if let Some(n) = int(c, v) {
                if n == 16 && j > 0 && text(c, ops[j - 1]).is_some() {
                    continue;
                }
                values.push(n as u32 & 0xffffff);
            }
        }
        if let [.., a, b] = values.as_slice() {
            return Some([*a, *b]);
        }
    }
    None
}
pub fn simple(s: &str) -> String {
    s.rsplit('/')
        .next()
        .unwrap_or(s)
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|b| char::from(b.to_ascii_lowercase()))
        .collect()
}
// For this exact instance signature, locals 1 and 6 are ItemStack and Hand.
// Switches and wide loads were already rejected by the instruction decoder.
fn ignores_stack_and_hand(ops: &[Op]) -> bool {
    !ops.iter()
        .any(|&(op, i)| op == 0x2b || (op == 0x19 && matches!(i, 1 | 6)))
}

fn tool_class(parents: &BTreeMap<String, String>, class: &str) -> bool {
    let mut current = class;
    for _ in 0..16 {
        // ToolItem, MiningToolItem, SwordItem and the built-in mining tools.
        if matches!(
            current.strip_prefix("net/minecraft/"),
            Some(
                "class_1831"
                    | "class_1766"
                    | "class_1829"
                    | "class_1743"
                    | "class_1810"
                    | "class_1794"
                    | "class_1821"
                    | "class_1820"
            )
        ) {
            return true;
        }
        let Some(parent) = parents.get(current) else {
            return false;
        };
        current = parent;
    }
    false
}

impl Scan {
    pub fn scan(&mut self, binary: &str, data: &[u8]) {
        if data.len() > 256 * 1024 || binary.len() > 512 {
            return;
        }
        let Ok(c) = classfile::parse_limited(data) else {
            return;
        };
        if c.name != binary {
            return;
        }
        let mut geometry = false;
        let mut draws = false;
        let mut entity = false;
        for constant in &c.constants {
            if let Constant::Utf8(s) = constant {
                geometry |= s.contains("net/minecraft/class_5607")
                    || s.contains("net/minecraft/class_5610")
                    || s.contains("model/geom/builders/");
                draws |= s == "net/minecraft/class_918";
                entity |= s == "net/minecraft/class_1299";
            }
        }
        if self.parents.len() < 8192 && c.super_name.len() <= 512 {
            self.parents.insert(binary.into(), c.super_name.clone());
        }
        let stem = simple(binary);
        if geometry {
            let _ = self.layers.push(binary, data);
        }
        // A vanilla model in a renderer signature, a constructed vanilla model
        // or the superclass of a mod model supplies a compatible UV layout.
        if stem.ends_with("renderer") || stem.ends_with("model") {
            let name = stem
                .trim_end_matches("renderer")
                .trim_end_matches("model")
                .trim_end_matches("entity");
            for (ty, template) in [
                ("net/minecraft/class_560", "cow"),
                ("net/minecraft/class_575", "evoker"),
                ("net/minecraft/class_611", "spider"),
            ] {
                if c.super_name == ty
                    || c.constants
                        .iter()
                        .any(|k| matches!(k,Constant::Utf8(v) if v==ty))
                {
                    self.out.templates.insert(name.into(), template.into());
                    // Asset IDs and renderer names can differ. A renderer
                    // constructor may reference the registered model layer.
                    if let Some(ops) = c
                        .method("<init>")
                        .and_then(|m| instructions(&m.code.as_ref()?.bytes))
                    {
                        let layers = ops
                            .iter()
                            .filter(|(op, _)| *op == 0xb2)
                            .filter_map(|(_, k)| classfile::field_ref(&c.constants, *k))
                            .filter(|(owner, _, d)| {
                                !owner.starts_with("net/minecraft/")
                                    && d == "Lnet/minecraft/class_5601;"
                            })
                            .map(|(_, field, _)| simple(&field))
                            .collect::<BTreeSet<_>>();
                        if layers.len() == 1 {
                            for layer in layers {
                                self.out.templates.insert(layer, template.into());
                            }
                        }
                    }
                }
            }
        }
        if draws && stem.ends_with("renderer") {
            self.renderers.insert(
                stem.trim_end_matches("renderer")
                    .trim_end_matches("blockentity")
                    .trim_end_matches("block")
                    .into(),
            );
        }
        for method in c.methods.iter().filter(|m| {
            m.name == "method_55765" && m.descriptor.ends_with("Lnet/minecraft/class_9062;")
        }) {
            let Some(ops) = method.code.as_ref().and_then(|v| instructions(&v.bytes)) else {
                continue;
            };
            let reads_main = ops.windows(2).any(|w| {
                w[0] == (0x19, 5)
                    && w[1].0 == 0xb6
                    && classfile::method_ref(&c.constants, w[1].1).is_some_and(|(owner, n, d)| {
                        owner == "net/minecraft/class_1657"
                            && n == "method_6047"
                            && d == "()Lnet/minecraft/class_1799;"
                    })
            });
            if reads_main {
                let name = stem.trim_end_matches("block").to_owned();
                self.uses.insert(name.clone());
                // Verify both the parameter slots and the two operation shapes.
                // A surface may consult the main hand and still honor the hand
                // passed by the caller. Never exchange hands on that evidence.
                let has_action = |descriptor: &str| {
                    ops.iter().any(|&(op, k)| {
                        matches!(op, 0xb6 | 0xb9)
                            && classfile::method_ref(&c.constants, k).is_some_and(|(o, _, d)| {
                                !o.starts_with("net/minecraft/") && d == descriptor
                            })
                    })
                };
                if method.access & 8 == 0
                    && method.descriptor
                        == concat!(
                            "(Lnet/minecraft/class_1799;Lnet/minecraft/class_2680;",
                            "Lnet/minecraft/class_1937;Lnet/minecraft/class_2338;",
                            "Lnet/minecraft/class_1657;Lnet/minecraft/class_1268;",
                            "Lnet/minecraft/class_3965;)Lnet/minecraft/class_9062;"
                        )
                    && ignores_stack_and_hand(&ops)
                    && has_action("(Lnet/minecraft/class_1799;)Z")
                    && has_action("(Lnet/minecraft/class_1799;Lnet/minecraft/class_1657;)Z")
                {
                    self.main_hand_uses.insert(name);
                }
            }
        }
        if entity
            && stem.ends_with("entity")
            && c.methods
                .iter()
                .any(|m| m.name == "<init>" && m.descriptor.contains("Lnet/minecraft/class_1299;"))
        {
            self.out
                .creatures
                .insert(stem.trim_end_matches("entity").into());
        }
        let mut bodies = BTreeMap::new();
        for m in &c.methods {
            let Some(ops) = m.code.as_ref().and_then(|v| instructions(&v.bytes)) else {
                continue;
            };
            if stem.ends_with("renderer")
                && c.super_name == "net/minecraft/class_897"
                && ops.len() <= 2048
            {
                let mut vertices = 0;
                let mut uv = 0;
                let mut rotate = false;
                for &(op, k) in &ops {
                    if !matches!(op, 0xb6 | 0xb9) {
                        continue;
                    }
                    if let Some((o, n, _)) = classfile::method_ref(&c.constants, k) {
                        match (o.as_str(), n.as_str()) {
                            ("net/minecraft/class_4588", "method_56824") => vertices += 1,
                            ("net/minecraft/class_4588", "method_22913") => uv += 1,
                            ("net/minecraft/class_4587", "method_22907") => rotate = true,
                            _ => {}
                        }
                    }
                }
                if rotate && vertices >= 4 && vertices % 4 == 0 && vertices == uv {
                    self.out.sprites.insert(
                        stem.trim_end_matches("renderer")
                            .trim_end_matches("entity")
                            .into(),
                    );
                }
            }
            if m.name == "method_7853"
                && ops.len() == 2
                && ops[0].0 == 0xb2
                && ops[1].0 == 0xb0
                && classfile::field_ref(&c.constants, ops[0].1)
                    .is_some_and(|(o, n, _)| o == "net/minecraft/class_1839" && n == "field_8946")
            {
                self.drinks.insert(binary.into());
            }
            if let Some(v) = settings(&c, &ops)
                .filter(|_| m.descriptor.starts_with("(Lnet/minecraft/class_4174;)"))
            {
                self.wrappers
                    .insert((binary.into(), m.name.clone(), m.descriptor.clone()), v);
            }
            if geometry && m.descriptor == "()Lnet/minecraft/class_5607;" {
                for &(op, i) in &ops {
                    if let Some((owner, _, _)) =
                        classfile::method_ref(&c.constants, i).filter(|(owner, _, desc)| {
                            op == 0xb8
                                && !owner.starts_with("net/minecraft/")
                                && desc.ends_with(")Lnet/minecraft/class_5607;")
                        })
                    {
                        self.out
                            .model_owners
                            .insert(format!("{}.{}", binary, m.name), owner);
                    }
                }
            }
            if m.name != "<clinit>" && ops.len() <= 160 && m.access & 8 != 0 {
                bodies.insert(
                    (binary.to_owned(), m.name.clone(), m.descriptor.clone()),
                    ops,
                );
            }
        }
        let Some(ops) = c
            .method("<clinit>")
            .and_then(|m| instructions(&m.code.as_ref()?.bytes))
        else {
            return;
        };
        let mut start = 0;
        for (i, &(op, k)) in ops.iter().enumerate() {
            if op != 0xb3 {
                continue;
            }
            let group = &ops[start.max(i.saturating_sub(160))..i];
            start = i + 1;
            let Some(field) = classfile::field_ref(&c.constants, k) else {
                continue;
            };
            if field.2 == "Lnet/minecraft/class_4174;" {
                if let Some(food) = property(&c, group) {
                    self.definitions.insert(field, food);
                }
                continue;
            }
            let field_path = field.1.to_ascii_lowercase();
            let mut path = field_path.clone();
            let mut body = group;
            for w in group.windows(2) {
                if let Some(name) = text(&c, w[0]) {
                    if let Some(target) = target(&c, w[1].1)
                        .filter(|_| w[1].0 == 0xba)
                        .and_then(|key| bodies.get(&key))
                    {
                        body = target.as_slice();
                        path = name;
                        break;
                    }
                    if w[1].0 == 0xbb || name.ends_with("_spawn_egg") {
                        path = name;
                    }
                }
            }
            if path.len() > 128 {
                continue;
            }
            if let Some(&(_, k)) = body.iter().find(|op| op.0 == 0xbb) {
                self.item_classes
                    .insert(path.clone(), classfile::class_name(&c.constants, k));
            }
            if let Some(pair) = binding(&c, body) {
                self.bindings
                    .entry(path.clone())
                    .and_modify(|a| {
                        if a.as_ref() != Some(&pair) {
                            *a = None
                        }
                    })
                    .or_insert(Some(pair));
            } else if let (Some(mut f), Some((b, n))) = (property(&c, body), settings(&c, body)) {
                f.bowl = b;
                f.max = n;
                self.out.foods.insert(path.clone(), f);
            }
            if let Some(rgb) = egg(&c, body) {
                self.out.colors.insert(path.clone(), rgb);
            }
            if field.2 == "Lnet/minecraft/class_1299;" || field.2.contains("Supplier") {
                for w in body.windows(3) {
                    if w[2].0 == 0xb6
                        && classfile::method_ref(&c.constants, w[2].1)
                            .is_some_and(|(_, m, d)| m == "method_17687" && d.starts_with("(FF)"))
                    {
                        let (Some(x), Some(y)) = (float(&c, w[0]), float(&c, w[1])) else {
                            continue;
                        };
                        if (0.01..=32.).contains(&x) && (0.01..=32.).contains(&y) {
                            self.out.sizes.insert(
                                simple(
                                    field_path
                                        .trim_end_matches("_entity_type")
                                        .trim_end_matches("_entity"),
                                ),
                                [x, y],
                            );
                        }
                    }
                }
            }
        }
    }
    pub fn finish(mut self) -> Traits {
        for (id, binding) in self.bindings {
            let Some((key, wrapper)) = binding else {
                continue;
            };
            let Some(mut food) = self.definitions.get(&key).cloned() else {
                continue;
            };
            if let Some(key) = wrapper {
                let Some(&(bowl, max)) = self.wrappers.get(&key) else {
                    continue;
                };
                food.bowl = bowl;
                food.max = max;
            }
            self.out.foods.insert(id, food);
        }
        for (id, class) in self.item_classes {
            if tool_class(&self.parents, &class) {
                self.out.tools.insert(id.clone());
            }
            if self.drinks.contains(&class) {
                if let Some(food) = self.out.foods.get_mut(&id) {
                    food.drink = true;
                }
            }
        }
        self.out.surfaces = self.uses.intersection(&self.renderers).cloned().collect();
        self.out.surface_main_hand_only = self
            .out
            .surfaces
            .intersection(&self.main_hand_uses)
            .cloned()
            .collect();
        if let Ok(rows) = self.layers.bake() {
            self.out.layers = rows
                .into_iter()
                .filter_map(|(key, row)| Some((key, row.ok()?)))
                .collect();
        }
        self.out
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    #[test]
    fn hand_or_stack_reads_disqualify_bridge() {
        let code = |bytes: &[u8]| ignores_stack_and_hand(&instructions(bytes).unwrap());
        assert!(code(&[0x19, 5, 0xb6, 0, 6, 0x3a, 9]));
        assert!(!code(&[0x19, 6]));
        assert!(!code(&[0x2b]));
        assert!(!code(&[0x19, 1]));
        assert!(instructions(&[0xc4, 0x19, 0, 6]).is_none());
    }
    #[test]
    fn tool_ancestry_is_bounded_and_independent_of_names() {
        let mut parents = BTreeMap::from([
            ("pack/A".into(), "pack/B".into()),
            ("pack/B".into(), "net/minecraft/class_1766".into()),
        ]);
        assert!(tool_class(&parents, "pack/A"));
        parents.insert("pack/B".into(), "pack/A".into());
        assert!(!tool_class(&parents, "pack/A"));
        assert!(!tool_class(&parents, "pack/FakeTool"));
    }
}
