//! Passive extraction of fixed Java container screens. No class loading or
//! evaluation of arbitrary Java. Join declarations by field and class, never
//! by archive order or by the number of PNGs in a namespace.
use crate::classfile::{self, ClassFile, Constant};
use crate::components::instructions;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Op = (u8, usize);
type Field = (String, String);
const MENU: &str = "net/minecraft/world/inventory/AbstractContainerMenu";
const SCREEN: &str = "net/minecraft/client/gui/screens/inventory/AbstractContainerScreen";
const TYPE: &str = "Lnet/minecraft/world/inventory/MenuType;";
const PLAYER: &str = "Lnet/minecraft/world/entity/player/Inventory;";
const MAX_ENTRIES: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaticScreen {
    pub size: [u16; 2],
    pub inventory: [u16; 2],
    /// In addSlot order, independent of the backing container indices.
    pub slots: Vec<[u16; 2]>,
    pub texture: Option<String>,
    pub sheet: [u16; 2],
    pub hide_labels: bool,
}

impl StaticScreen {
    /// Empty slot lists are reserved for a proven non-inventory view.
    /// Passive screen assets are never allowed to claim this capability.
    pub fn selection() -> Self {
        Self {
            size: [230, 196], inventory: [0, 0], slots: vec![],
            texture: None, sheet: [256, 256], hide_labels: true,
        }
    }

    pub fn wire_len(&self) -> usize {
        if self.slots.is_empty() { 0 } else { self.slots.len() + 36 }
    }

    pub fn valid_geometry(&self) -> bool {
        let [w, h] = self.size;
        let [x, y] = self.inventory;
        let [tw, th] = self.sheet;
        if !(160..=512).contains(&w)
            || !(74..=512).contains(&h)
            || !(w..=4096).contains(&tw)
            || !(h..=4096).contains(&th)
            || x > w - 160
            || y > h - 74
            || self.slots.is_empty()
            || self.slots.len() > 256
        {
            return false;
        }
        let mut occupied = Vec::with_capacity(36 + self.slots.len());
        for row in [0, 18, 36, 58] {
            for col in 0..9 {
                occupied.push([x + 18 * col, y + row]);
            }
        }
        for &[sx, sy] in &self.slots {
            if sx > w - 16
                || sy > h - 16
                || occupied
                    .iter()
                    .any(|&[a, b]| sx.abs_diff(a) < 16 && sy.abs_diff(b) < 16)
            {
                return false;
            }
            occupied.push([sx, sy]);
        }
        true
    }
}

fn int(c: &ClassFile, (op, n): Op) -> Option<u16> {
    match op {
        0x03..=0x08 => Some((op - 3).into()),
        0x10 => u16::try_from(n as i8).ok(),
        0x11 => u16::try_from(n as i16).ok(),
        0x12 | 0x13 => match c.constants.get(n)? {
            Constant::Integer(i) => u16::try_from(*i).ok(),
            _ => None,
        },
        _ => None,
    }
}

fn literal(c: &ClassFile, (op, n): Op) -> Option<String> {
    if !matches!(op, 0x12 | 0x13) {
        return None;
    }
    classfile::string_constant(&c.constants, n)
}

fn menu_field(c: &ClassFile, (op, n): Op) -> Option<Field> {
    if !matches!(op, 0xb2 | 0xb3) {
        return None;
    }
    let (owner, name, kind) = classfile::field_ref(&c.constants, n)?;
    (kind == TYPE).then_some((owner, name))
}

fn method(c: &ClassFile, (op, n): Op) -> Option<(String, String, String)> {
    if !matches!(op, 0xb6..=0xb9) {
        return None;
    }
    classfile::method_ref(&c.constants, n)
}

fn local((op, n): Op) -> Option<usize> {
    match op {
        0x19 => Some(n),
        0x2a..=0x2d => Some((op - 0x2a).into()),
        _ => None,
    }
}

#[derive(PartialEq, Eq)]
struct Layout {
    field: Field,
    slots: Vec<[u16; 2]>,
    inventory: [u16; 2],
}

// Accept only straight-line constructors with direct Slot creation and a
// single standard player inventory appended at the end. Never flatten loops.
fn layout(c: &ClassFile, desc: &str, ops: &[Op]) -> Option<Layout> {
    let args = classfile::descriptor_types(desc);
    let player = args
        .iter()
        .take_while(|ty| ty.as_str() != PLAYER)
        .map(|ty| {
            if matches!(ty.as_str(), "J" | "D") {
                2
            } else {
                1
            }
        })
        .sum::<usize>()
        + 1;
    if !args.iter().any(|ty| ty == PLAYER) {
        return None;
    }
    let mut field = None;
    let mut slots = Vec::new();
    let mut inventory = None;
    for (i, &op) in ops.iter().enumerate() {
        if matches!(op.0, 0x99..=0xab | 0xc6..=0xc9) {
            return None;
        }
        if op.0 == 0xb2 {
            if let Some(key) = menu_field(c, op) {
                if field.replace(key).is_some() {
                    return None;
                }
            }
        }
        let Some((owner, name, signature)) = method(c, op) else {
            continue;
        };
        match name.as_str() {
            "addSlot" if owner == c.name || owner == MENU => {
                if inventory.is_some()
                    || slots.len() >= 256
                    || !signature.starts_with("(Lnet/minecraft/world/inventory/Slot;)")
                {
                    return None;
                }
                let (_, init, args) = method(c, *ops.get(i.checked_sub(1)?)?)?;
                if init != "<init>" || ops[i - 1].0 != 0xb7 {
                    return None;
                }
                let params = classfile::descriptor_types(&args);
                let count = params.len().checked_sub(1)?;
                let start = i.checked_sub(count + 1)?;
                // The container may be a parameter or this.container.
                // Subsequent parameters must each have one producer.
                let receiver = match ops.get(start)? {
                    (0xb4, index)
                        if start > 0
                            && local(ops[start - 1]) == Some(0)
                            && classfile::field_ref(&c.constants, *index).is_some_and(
                                |(owner, _, kind)| owner == c.name && kind != PLAYER,
                            ) =>
                    {
                        start - 1
                    }
                    &source if local(source).is_some_and(|idx| idx != player) => start,
                    _ => return None,
                };
                if receiver < 3
                    || ops[receiver - 1].0 != 0x59
                    || ops[receiver - 2].0 != 0xbb
                    || local(ops[receiver - 3]) != Some(0)
                    || count < 4
                    || params[0] != "Lnet/minecraft/world/Container;"
                    || params[1..4] != ["I", "I", "I"]
                    || int(c, ops[start + 1]).is_none()
                    || ops[start + 4..i - 1]
                        .iter()
                        .any(|&arg| local(arg).is_none() && int(c, arg).is_none())
                {
                    return None;
                }
                slots.push([int(c, ops[start + 2])?, int(c, ops[start + 3])?]);
            }
            "addStandardInventorySlots" if owner == c.name || owner == MENU => {
                if inventory.is_some()
                    || i < 4
                    || local(ops[i - 4]) != Some(0)
                    || local(ops[i - 3]) != Some(player)
                    || signature != "(Lnet/minecraft/world/Container;II)V"
                {
                    return None;
                }
                inventory = Some([int(c, ops[i - 2])?, int(c, ops[i - 1])?]);
            }
            _ => {}
        }
    }
    Some(Layout {
        field: field?,
        slots,
        inventory: inventory?,
    })
}

#[derive(PartialEq, Eq)]
struct Panel {
    size: [u16; 2],
    sheet: [u16; 2],
    texture: Option<String>,
    hide_labels: bool,
}

fn panel(c: &ClassFile) -> Option<(String, Panel)> {
    let mut target = None;
    let mut size = [176, 166];
    let mut labels = [6, 73];
    let mut textures = BTreeMap::new();
    let mut background = None;
    let mut sheet = [256, 256];
    for m in &c.methods {
        if !matches!(
            m.name.as_str(),
            "<init>" | "<clinit>" | "init" | "extractBackground" | "renderBg"
        ) {
            continue;
        }
        let ops = instructions(&m.code.as_ref()?.bytes)?;
        if m.name == "<init>" {
            let first = m
                .descriptor
                .strip_prefix("(L")?
                .split_once(';')?
                .0
                .to_owned();
            if target
                .replace(first.clone())
                .is_some_and(|prev| prev != first)
            {
                return None;
            }
        }
        for (i, &op) in ops.iter().enumerate() {
            if op.0 == 0xb5 && i >= 1 {
                let (_, name, kind) = classfile::field_ref(&c.constants, op.1)?;
                if kind == "I" {
                    match name.as_str() {
                        "imageWidth" => size[0] = int(c, ops[i - 1])?,
                        "imageHeight" => size[1] = int(c, ops[i - 1])?,
                        "titleLabelY" => labels[0] = int(c, ops[i - 1]).unwrap_or(6),
                        "inventoryLabelY" => labels[1] = int(c, ops[i - 1]).unwrap_or(73),
                        _ => {}
                    }
                }
            }
            if op.0 == 0xb3 && i >= 2 && ops[i - 1].0 == 0xb8 {
                let (owner, field, _) = classfile::field_ref(&c.constants, op.1)?;
                if let Some(mut path) = literal(c, ops[i - 2]) {
                    if i >= 3
                        && method(c, ops[i - 1]).is_some_and(|(_, _, sig)| {
                            sig.starts_with("(Ljava/lang/String;Ljava/lang/String;)")
                        })
                    {
                        let Some(ns) = literal(c, ops[i - 3]) else {
                            continue;
                        };
                        path = format!("{ns}:{path}");
                    }
                    if path.ends_with(".png") && textures.len() < 32 {
                        textures.insert((owner, field), path);
                    }
                }
            }
            // A full-size background blit at (0,0) in the texture. Ignore
            // later conditional draws such as progress bars and status icons.
            if background.is_none()
                && matches!(m.name.as_str(), "extractBackground" | "renderBg")
                && method(c, op)
                    .is_some_and(|(_, name, desc)| name == "blit" && desc.ends_with(";IIFFIIII)V"))
                && i >= 11
            {
                let mut p = i - 2;
                let mut ok = true;
                for field in ["imageHeight", "imageWidth"] {
                    if p >= 2
                        && ops[p - 1].0 == 0xb4
                        && local(ops[p - 2]) == Some(0)
                        && classfile::field_ref(&c.constants, ops[p - 1].1)
                            .is_some_and(|(_, n, _)| n == field)
                    {
                        p -= 2;
                    } else if p > 0
                        && int(c, ops[p - 1]) == Some(size[usize::from(field == "imageHeight")])
                    {
                        p -= 1;
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok && p >= 5 && ops[p - 2].0 == 0x0b && ops[p - 1].0 == 0x0b {
                    if let Some((owner, name, _)) = ops[..p - 2]
                        .iter()
                        .rev()
                        .take(7)
                        .find(|op| op.0 == 0xb2)
                        .and_then(|op| classfile::field_ref(&c.constants, op.1))
                    {
                        if let (Some(w), Some(h)) = (int(c, ops[i - 2]), int(c, ops[i - 1])) {
                            sheet = [w, h];
                            background = Some((owner, name));
                        }
                    }
                }
            }
        }
    }
    let texture = background.and_then(|key| textures.remove(&key));
    Some((
        target?,
        Panel {
            size,
            sheet,
            texture,
            hide_labels: labels.iter().all(|&y| y >= size[1]),
        },
    ))
}

// Registry.register(BuiltInRegistries.MENU, id, new MenuType(...)).
// Require the registration result to be assigned to the exact static field.
fn registered_field(c: &ClassFile, ops: &[Op], i: usize) -> Option<(Field, String)> {
    let key = menu_field(c, ops[i])?;
    let call = i.checked_sub(1)?;
    let call = if ops[call].0 == 0xc0 {
        call.checked_sub(1)?
    } else {
        call
    };
    let (owner, name, _) = method(c, ops[call])?;
    if owner != "net/minecraft/core/Registry" || name != "register" {
        return None;
    }
    let region = &ops[call.saturating_sub(16)..call];
    let registry = region.iter().rposition(|&(op, n)| {
        op == 0xb2
            && classfile::field_ref(&c.constants, n).is_some_and(|(owner, field, _)| {
                owner == "net/minecraft/core/registries/BuiltInRegistries" && field == "MENU"
            })
    })?;
    let args = &region[registry + 1..];
    if args
        .iter()
        .any(|op| matches!(op.0, 0x99..=0xab | 0xb3 | 0xc6..=0xc9))
    {
        return None;
    }
    let first = literal(c, *args.first()?)?;
    let path = match args.get(1).and_then(|op| literal(c, *op)) {
        Some(path) => format!("{first}:{path}"),
        None => first,
    };
    Some((key, path))
}

#[derive(Default)]
pub struct ScreenScan {
    menus: BTreeMap<String, Option<Layout>>,
    panels: BTreeMap<String, Option<Panel>>,
    ids: BTreeMap<Field, Option<String>>,
    overflow: bool,
}

fn unique<K: Ord, V: Eq>(map: &mut BTreeMap<K, Option<V>>, key: K, value: V) {
    use std::collections::btree_map::Entry;
    match map.entry(key) {
        Entry::Vacant(e) => {
            e.insert(Some(value));
        }
        Entry::Occupied(mut e) => {
            if e.get().as_ref() != Some(&value) {
                e.insert(None);
            }
        }
    }
}

impl ScreenScan {
    pub fn scan(&mut self, bytes: &[u8]) {
        if self.overflow
            || bytes.len() > 256 * 1024
            || ![MENU, SCREEN, TYPE]
                .iter()
                .any(|s| bytes.windows(s.len()).any(|w| w == s.as_bytes()))
        {
            return;
        }
        let Ok(c) = classfile::parse_limited(bytes) else {
            return;
        };
        if c.super_name == SCREEN {
            if let Some((menu, p)) = panel(&c) {
                unique(&mut self.panels, menu, p);
            }
        } else {
            for m in &c.methods {
                let Some(ops) = m.code.as_ref().and_then(|b| instructions(&b.bytes)) else {
                    continue;
                };
                if c.super_name == MENU && m.name == "<init>" {
                    if let Some(l) = layout(&c, &m.descriptor, &ops) {
                        unique(&mut self.menus, c.name.clone(), l);
                    }
                }
                for (i, op) in ops.iter().enumerate() {
                    if op.0 == 0xb3 {
                        if let Some((key, path)) = registered_field(&c, &ops, i) {
                            unique(&mut self.ids, key, path);
                            if self.ids.len() > MAX_ENTRIES {
                                self.overflow = true;
                                return;
                            }
                        }
                    }
                }
                for chunk in ops.windows(4) {
                    // BiConsumer.accept(MENU, id("...")) in a common registry.
                    if let [(0xb2, f), path, (0xb8, _), (0xb9, _)] = chunk {
                        if let (Some(key), Some(path)) =
                            (menu_field(&c, (0xb2, *f)), literal(&c, *path))
                        {
                            if method(&c, chunk[3]).is_some_and(|(_, n, _)| n == "accept") {
                                unique(&mut self.ids, key, path);
                            }
                        }
                    }
                    // MENU = register("...", factory), including method references.
                    if let [path, (0xba, _), (0xb8, _), (0xb3, f)] = chunk {
                        if let (Some(key), Some(path)) =
                            (menu_field(&c, (0xb3, *f)), literal(&c, *path))
                        {
                            if method(&c, chunk[2]).is_some_and(|(_, n, _)| n == "register") {
                                unique(&mut self.ids, key, path);
                            }
                        }
                    }
                    if self.ids.len() > MAX_ENTRIES {
                        self.overflow = true;
                        return;
                    }
                }
            }
        }
        self.overflow |= self.menus.len() > MAX_ENTRIES || self.panels.len() > MAX_ENTRIES;
    }

    pub fn finish(mut self, namespace: &str) -> BTreeMap<String, StaticScreen> {
        let mut out = BTreeMap::new();
        if self.overflow {
            return BTreeMap::new();
        }
        for (class, layout) in self.menus {
            let (Some(l), Some(Some(p))) = (layout, self.panels.remove(&class)) else {
                continue;
            };
            let texture = p.texture.map(|path| {
                if path.contains(':') {
                    path
                } else {
                    format!("{namespace}:{path}")
                }
            });
            let path = match self.ids.get(&l.field) {
                Some(Some(path)) => path.clone(),
                Some(None) => continue,
                None => {
                    // For direct Registry.register calls, require independent
                    // corroboration by the referenced GUI resource.
                    let key = l.field.1.to_ascii_lowercase();
                    if !texture
                        .as_ref()
                        .is_some_and(|t| t.ends_with(&format!("/{key}.png")))
                    {
                        continue;
                    }
                    key
                }
            };
            let id = if path.contains(':') {
                path
            } else {
                format!("{namespace}:{path}")
            };
            let screen = StaticScreen {
                size: p.size,
                inventory: l.inventory,
                slots: l.slots,
                texture,
                sheet: p.sheet,
                hide_labels: p.hide_labels,
            };
            if screen.valid_geometry() {
                unique(&mut out, id, screen);
            }
        }
        out.into_iter()
            .filter_map(|(id, s)| Some((id, s?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn geometry_reserves_the_player_grid_and_checks_overlap() {
        let mut s = StaticScreen {
            size: [176, 166],
            inventory: [8, 84],
            slots: vec![[20, 20], [38, 20]],
            texture: None,
            sheet: [256; 2],
            hide_labels: false,
        };
        assert!(s.valid_geometry());
        for pos in [[21, 25], [8, 84], [152, 142], [u16::MAX, 1], [8, 151]] {
            s.slots[1] = pos;
            assert!(!s.valid_geometry());
        }
    }

    #[test]
    #[ignore = "requires a local Fabric JAR"]
    fn inspect_jar_screens() {
        use std::io::Read;
        let f = std::fs::File::open(std::env::var_os("NCLR_UI_JAR").unwrap()).unwrap();
        let mut jar = zip::ZipArchive::new(f).unwrap();
        let mut scan = ScreenScan::default();
        for i in (0..jar.len()).rev() {
            let entry = jar.by_index(i).unwrap();
            if entry.name().unwrap().ends_with(".class") {
                let mut bytes = Vec::new();
                entry.take(256 * 1024 + 1).read_to_end(&mut bytes).unwrap();
                scan.scan(&bytes);
            }
        }
        let screens = scan.finish(&std::env::var("NCLR_UI_NAMESPACE").unwrap());
        println!("{}", serde_json::to_string_pretty(&screens).unwrap());
        assert!(!screens.is_empty());
        assert!(screens.values().all(|s| s.texture.is_some()));
    }
}
