//! `api/memory` and `impl/memory`: the memories of one bank, by key and position.
use crate::config::ct;
use crate::json::J;
use crate::metadata::{Metadata, NameRenderMode, StackMergeMode};
use crate::time::Instant;
use crate::util::{Pos, lit};
use crate::wii::criteria::SearchRequest;
use crate::wii::net::SearchResult;
use crate::{item, nbt};
use mod_api::*;
use std::collections::{BTreeMap, HashMap};

/// `CommonKeys`.
pub mod common_keys {
    pub const ENDER_CHEST_KEY: &str = "chesttracker:ender_chest";
    pub const OVERWORLD: &str = "minecraft:overworld";
    pub const THE_NETHER: &str = "minecraft:the_nether";
    pub const THE_END: &str = "minecraft:the_end";
    pub const SHARE_ENDER_CHEST: &str = "shareenderchest:contents";
}

pub use crate::gps::Coordinate;

const UNKNOWN_WORLD_TIMESTAMP: i64 = -437_821;
const UNKNOWN_LOADED_TIMESTAMP: i64 = -437_822;
/// `Types.wrapInFixer`'s key, and the version of files without it: 1.20.4.
const VERSION_KEY: &str = "MinecraftDataVersion";
const FALLBACK_VERSION: i32 = 3700;

#[derive(Clone, Debug, PartialEq)]
pub struct Memory {
    /// `fullItems`; `items()` are the ones that are not empty.
    pub full_items: Vec<Option<ItemStack>>,
    /// `savedName`.
    pub name: Option<Text>,
    pub other_positions: Vec<Pos>,
    pub container: Option<String>,
    pub loaded_timestamp: i64,
    pub world_timestamp: i64,
    pub real_timestamp: Instant,
    pub entity_id: Option<i32>,
    pub entity_uuid: Option<u128>,
}

impl Memory {
    pub fn new(full_items: Vec<Option<ItemStack>>) -> Self {
        Self {
            full_items,
            name: None,
            other_positions: Vec::new(),
            container: None,
            loaded_timestamp: UNKNOWN_LOADED_TIMESTAMP,
            world_timestamp: UNKNOWN_WORLD_TIMESTAMP,
            real_timestamp: Instant::EPOCH,
            entity_id: None,
            entity_uuid: None,
        }
    }
    pub fn items(&self) -> impl Iterator<Item = &ItemStack> {
        self.full_items.iter().flatten()
    }
    pub fn is_empty(&self) -> bool {
        self.items().next().is_none()
    }
    fn touch(&mut self, loaded: i64, world: i64) {
        self.loaded_timestamp = loaded;
        self.world_timestamp = world;
        self.real_timestamp = Instant::now();
    }
    /// `getCenterPosition`.
    pub fn center(&self, pos: Pos) -> [f64; 3] {
        let off = average_offset(pos, &self.other_positions);
        [f64::from(pos[0]) + 0.5 + off[0], f64::from(pos[1]) + off[1], f64::from(pos[2]) + 0.5 + off[2]]
    }

    fn save(&self, h: &dyn Host) -> nbt::Compound {
        let mut c = nbt::Compound::new();
        let stack = |s: &Option<ItemStack>| {
            let Some(s) = s else { return nbt::Tag::Compound(nbt::Compound::new()) };
            let mut c = s.to_nbt(h).map_or_else(
                || {
                    // `SAFE_COMPONENT_PATCH_CODEC`: the item without its components.
                    let id = item::id(h, s);
                    log::warn!("Failed to encode item DataComponentPatch of {id}; falling back to empty patch for item");
                    let mut c = nbt::Compound::new();
                    c.put_str("id", id);
                    c
                },
                |c| item::compound_from_api(&c),
            );
            c.put_int("count", s.count() as i32);
            nbt::Tag::Compound(c)
        };
        c.put("items", nbt::Tag::list(self.full_items.iter().map(stack).collect()));
        if let Some(name) = self.name.as_ref().and_then(|n| h.text_to_nbt(n).ok()) {
            c.put("name", item::from_api(&plain_hovers(name)));
        }
        if !self.other_positions.is_empty() {
            c.put("otherPositions", nbt::Tag::list(self.other_positions.iter().map(|p| nbt::Tag::str(key_of(*p))).collect()));
        }
        if let Some(container) = &self.container {
            c.put_str("container", container.as_str());
        }
        if self.loaded_timestamp != UNKNOWN_LOADED_TIMESTAMP {
            c.put("loadedTimestamp", nbt::Tag::Long(self.loaded_timestamp));
        }
        if self.world_timestamp != UNKNOWN_WORLD_TIMESTAMP {
            c.put("worldTimestamp", nbt::Tag::Long(self.world_timestamp));
        }
        if self.real_timestamp != Instant::EPOCH {
            c.put_str("realTimestamp", self.real_timestamp.to_string());
        }
        if let Some(id) = self.entity_id {
            c.put_int("entityId", id);
        }
        if let Some(uuid) = self.entity_uuid {
            c.put_str("entityUuid", uuid_string(uuid));
        }
        c
    }

    fn load(h: &dyn Host, c: &nbt::Compound, version: i32) -> Option<Self> {
        let nbt::Tag::List(_, items) = c.get("items")? else { return None };
        let mut out = Self::new(Vec::with_capacity(items.len()));
        for stack in items {
            out.full_items.push(load_stack(h, stack.as_compound()?, version)?);
        }
        out.name = match c.get("name") {
            Some(name) => Some(load_name(h, item::to_api(name))?),
            None => None,
        };
        out.other_positions = c.strings("otherPositions").iter().map(|p| pos_of(p)).collect::<Option<_>>()?;
        out.container = c.get("container").and_then(nbt::Tag::as_str).map(str::to_owned);
        out.loaded_timestamp = c.long_or("loadedTimestamp", UNKNOWN_LOADED_TIMESTAMP);
        out.world_timestamp = c.long_or("worldTimestamp", UNKNOWN_WORLD_TIMESTAMP);
        if let Some(at) = c.get("realTimestamp") {
            out.real_timestamp = Instant::parse(at.as_str()?)?;
        }
        out.entity_id = c.get("entityId").and_then(nbt::Tag::as_i64).map(|v| v as i32);
        if let Some(uuid) = c.get("entityUuid") {
            out.entity_uuid = Some(u128::from_str_radix(&uuid.as_str()?.replace('-', ""), 16).ok()?);
        }
        Some(out)
    }
}

/// `ComponentSerialization.CODEC`. Horizon reads NBT texts through JSON, which has no int arrays:
/// the UUID of a hovered entity (`UUIDUtil.LENIENT_CODEC`) goes in as its string.
fn load_name(h: &dyn Host, mut name: mod_api::Tag) -> Option<mod_api::Text> {
    fn uuids(t: &mut mod_api::Tag) {
        match t {
            mod_api::Tag::Compound(c) => c.iter_mut().for_each(|(_, v)| uuids(v)),
            mod_api::Tag::List(l) => l.iter_mut().for_each(uuids),
            mod_api::Tag::IntArray(v) if v.len() == 4 => {
                let id = v.iter().fold(0u128, |id, part| id << 32 | u128::from(*part as u32));
                *t = mod_api::Tag::String(uuid_string(id).as_str().into());
            }
            _ => {}
        }
    }
    let read = |t: &mod_api::Tag| h.text_from_nbt(t).ok().flatten();
    if let Some(text) = read(&name) {
        return Some(text);
    }
    uuids(&mut name);
    read(&name)
}

/// `ComponentSerialization.CODEC` writes a text without style as a string; Horizon does so except in
/// hover events.
fn plain_hovers(mut name: mod_api::Tag) -> mod_api::Tag {
    fn plain(t: &mut mod_api::Tag) {
        let mod_api::Tag::Compound(c) = t else { return };
        let mut entries = c.iter();
        if let (Some((key, mod_api::Tag::String(text))), None) = (entries.next(), entries.next()) {
            if *key == "text".into() {
                *t = mod_api::Tag::String(text.clone());
            }
        }
    }
    fn walk(t: &mut mod_api::Tag) {
        match t {
            mod_api::Tag::Compound(c) => {
                for (key, v) in c.iter_mut() {
                    walk(v);
                    if *key == "hover_event".into() {
                        let mod_api::Tag::Compound(event) = v else { continue };
                        event.iter_mut().filter(|(k, _)| **k == "name".into() || **k == "value".into()).for_each(|(_, v)| plain(v));
                    }
                }
            }
            mod_api::Tag::List(l) => l.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut name);
    name
}

/// `OPTIONAL_ITEMSTACK_UNCAPPED_SIZE`: `{}` is the empty stack, and components that cannot be read
/// are left out.
fn load_stack(h: &dyn Host, c: &nbt::Compound, version: i32) -> Option<Option<ItemStack>> {
    if c.0.is_empty() {
        return Some(None);
    }
    let mut c: Compound = item::compound_to_api(c);
    let current = h.server_data_version();
    if version < current {
        if let Ok(fixed) = h.data_fix(DataKind::ItemStack, c.clone(), version, current) {
            c = fixed;
        }
    }
    ItemStack::from_nbt(h, &c)
        .or_else(|| {
            c.remove(&"components".into());
            ItemStack::from_nbt(h, &c)
        })
        .map(Some)
}

/// `BLOCK_POS_STRING`.
pub fn key_of(p: Pos) -> String {
    format!("{},{},{}", p[0], p[1], p[2])
}
pub fn pos_of(s: &str) -> Option<Pos> {
    let parts: Vec<i32> = s.split(',').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}
fn uuid_string(v: u128) -> String {
    let s = format!("{v:032x}");
    format!("{}-{}-{}-{}-{}", &s[..8], &s[8..12], &s[12..16], &s[16..20], &s[20..])
}

/// `Misc.getAverageOffsetFrom`.
pub fn average_offset(origin: Pos, others: &[Pos]) -> [f64; 3] {
    let scale = f64::from(1.0 / (1 + others.len()) as f32);
    let mut out = [0.0; 3];
    for other in others {
        (0..3).for_each(|i| out[i] += f64::from(other[i] - origin[i]) * scale);
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ManualMode {
    Remember,
    #[default]
    Default,
    Block,
}

/// `OverrideInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Override {
    pub manual_mode: ManualMode,
    pub custom_name: Option<String>,
}

impl Override {
    pub fn should_keep(&self) -> bool {
        self.manual_mode != ManualMode::Default || self.custom_name.is_some()
    }
}

/// `MemoryKeyImpl`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Key {
    pub memories: BTreeMap<Pos, Memory>,
    pub overrides: BTreeMap<Pos, Override>,
    /// The other blocks of a memory, to its own position.
    connected: HashMap<Pos, Pos>,
}

/// What is left of an entity a memory was made of.
fn live_entity(h: &dyn ClientHost, id: i32, uuid: Option<u128>) -> Option<EntityRef> {
    let epoch = h.local_player()?.entity().epoch();
    let entity = EntityRef::new(epoch, id as u32);
    if entity.position(h).is_some() {
        return Some(entity);
    }
    let uuid = uuid?;
    let everywhere = h.client_session().client_level()?.entities_in(h, [-3e7; 3], [3e7; 3])?;
    everywhere.into_iter().find(|e| e.known_uuid(h) == Some(uuid))
}
fn block_position(h: &dyn Host, entity: EntityRef) -> Option<Pos> {
    entity.position(h).map(|p| p.map(|v| v.floor() as i32))
}
fn center_distance(pos: Pos, to: [f64; 3]) -> f64 {
    (0..3).map(|i| (f64::from(pos[i]) + 0.5 - to[i]).powi(2)).sum()
}

impl Key {
    pub fn is_empty(&self) -> bool {
        self.memories.is_empty() && self.overrides.is_empty()
    }
    /// `Memory.hasCustomName`.
    pub fn has_custom_name(&self, pos: Pos, memory: &Memory) -> bool {
        memory.name.is_some() || self.overrides.get(&pos).is_some_and(|o| o.custom_name.is_some())
    }
    pub fn root(&self, pos: Pos) -> Pos {
        self.connected.get(&pos).copied().unwrap_or(pos)
    }
    pub fn get(&self, pos: Pos) -> Option<&Memory> {
        self.memories.get(&self.root(pos))
    }
    pub fn remove(&mut self, pos: Pos) -> bool {
        let root = self.root(pos);
        let there = self.memories.remove(&root).is_some();
        self.connected.retain(|_, to| *to != root);
        self.overrides.remove(&pos);
        there
    }
    /// `Memory.renderName`.
    pub fn render_name(&self, h: &dyn Host, metadata: &Metadata, pos: Pos, memory: &Memory) -> Option<Text> {
        if let Some(name) = self.overrides.get(&pos).and_then(|o| o.custom_name.as_ref()) {
            return Some(lit(name.as_str()));
        }
        let filtered = metadata.compatibility.name_filter_mode.filter(h, memory.name.as_ref()?);
        let plain = crate::cx::string(&filtered);
        (!plain.trim().is_empty()).then_some(filtered)
    }
    /// `getRenderableMemories`: where a memory of an entity is now.
    pub fn renderable<'a>(&'a self, h: &dyn ClientHost) -> Vec<(Pos, Pos, &'a Memory)> {
        let place = |(pos, memory): (&Pos, &'a Memory)| match memory.entity_id {
            None => Some((*pos, *pos, memory)),
            Some(id) => Some((block_position(h, live_entity(h, id, None)?)?, *pos, memory)),
        };
        self.memories.iter().filter_map(place).collect()
    }

    fn add(&mut self, h: &dyn ClientHost, metadata: &Metadata, pos: Pos, mut memory: Memory) {
        let mode = self.overrides.get(&pos).map_or(ManualMode::Default, |o| o.manual_mode);
        let filtering = &metadata.filtering;
        let should_add = mode == ManualMode::Remember
            || mode == ManualMode::Default && !filtering.manual_mode
            || self.memories.contains_key(&pos);
        if !should_add {
            return;
        }
        if let Some(id) = memory.entity_id {
            // An entity that moved has one memory, at its newest place.
            if let Some(old) = self.memories.iter().find(|m| m.1.entity_id == Some(id)).map(|m| *m.0) {
                self.remove(old);
            }
        }
        let named = self.has_custom_name(pos, &memory);
        if filtering.only_remember_named && !named || memory.is_empty() && !(named && metadata.integrity.preserve_named) {
            self.remove(pos);
            return;
        }
        memory.touch(metadata.loaded_time, crate::util::game_time(h));
        let mut existing = None;
        for other in &memory.other_positions {
            if let Some(o) = self.overrides.get(other) {
                existing = Some(o.clone());
            }
            self.remove(*other);
        }
        if let Some(existing) = existing {
            self.overrides.insert(pos, existing);
        }
        for other in &memory.other_positions {
            self.connected.insert(*other, pos);
        }
        self.memories.insert(pos, memory);
    }

    /// `getCounts`.
    fn counts(
        &mut self,
        h: &dyn ClientHost,
        loaded: i64,
        predicate: &dyn Fn(Pos, &Memory) -> bool,
        mode: StackMergeMode,
        unpack: bool,
    ) -> Vec<ItemStack> {
        let entities = ct().storage.entity_memories;
        let mut lists: Vec<Vec<ItemStack>> = Vec::new();
        for (pos, memory) in &mut self.memories {
            let mut pos = *pos;
            if let Some(id) = memory.entity_id {
                let Some(entity) = live_entity(h, id, memory.entity_uuid).filter(|_| entities) else { continue };
                if entity.id() as i32 != id {
                    memory.touch(loaded, crate::util::game_time(h));
                }
                let Some(at) = block_position(h, entity) else { continue };
                pos = at;
            }
            if !predicate(pos, memory) {
                continue;
            }
            let mut list = Vec::new();
            for stack in memory.items() {
                list.push(stack.clone());
                if unpack {
                    list.extend(item::nested(h, stack));
                }
            }
            lists.push(list);
        }
        match mode {
            StackMergeMode::All => flatten(lists.into_iter().flatten()),
            StackMergeMode::WithinContainers => lists.into_iter().flat_map(flatten).collect(),
            StackMergeMode::Never => lists.into_iter().flatten().collect(),
        }
    }

    /// `doSearch`.
    fn search(&self, h: &dyn ClientHost, request: &SearchRequest, from: [f64; 3], metadata: &Metadata) -> Vec<SearchResult> {
        let range = i64::from(metadata.search.search_range.0);
        // `long` arithmetic: the infinite range squared still fits.
        let range = (range * range) as f64;
        let entities = ct().storage.entity_memories;
        let mut results = Vec::new();
        for (root, memory) in &self.memories {
            let mut pos = *root;
            let mut entity_id = None;
            if let Some(id) = memory.entity_id {
                let Some(entity) = live_entity(h, id, memory.entity_uuid).filter(|_| entities) else { continue };
                let Some(at) = block_position(h, entity) else { continue };
                pos = at;
                entity_id = Some(entity.id() as i32);
            }
            if center_distance(pos, from) > range || !memory.items().any(|s| request.check(h, s)) {
                continue;
            }
            let mut result = SearchResult::new(pos).with_others(&memory.other_positions);
            result.entity_id = entity_id;
            if metadata.compatibility.name_render_mode == NameRenderMode::Full {
                let [x, y, z] = average_offset(pos, &memory.other_positions);
                result.name = self.render_name(h, metadata, *root, memory);
                result.name_offset = Some([x, y + 1.0, z]);
            }
            results.push(result);
        }
        results
    }

    fn save(&self, h: &dyn Host) -> nbt::Compound {
        let mut memories = nbt::Compound::new();
        for (pos, memory) in &self.memories {
            memories.put(&key_of(*pos), nbt::Tag::Compound(memory.save(h)));
        }
        let mut overrides = nbt::Compound::new();
        for (pos, o) in &self.overrides {
            let mut c = nbt::Compound::new();
            match o.manual_mode {
                ManualMode::Remember => _ = c.put_str("manualMode", "REMEMBER"),
                ManualMode::Block => _ = c.put_str("manualMode", "BLOCK"),
                ManualMode::Default => {}
            }
            if let Some(name) = &o.custom_name {
                c.put_str("customName", name.as_str());
            }
            overrides.put(&key_of(*pos), nbt::Tag::Compound(c));
        }
        let mut c = nbt::Compound::new();
        c.put("memories", nbt::Tag::Compound(memories));
        c.put("overrides", nbt::Tag::Compound(overrides));
        c.put_int(VERSION_KEY, h.server_data_version());
        c
    }

    /// `Codecs.MAIN`: the current form, else the plain map of 2.3.3.
    fn load(h: &dyn Host, c: &nbt::Compound) -> Option<Self> {
        let version = c.int_or(VERSION_KEY, FALLBACK_VERSION);
        let mut out = Self::default();
        let (memories, overrides) = match c.get("memories") {
            Some(m) => (m.as_compound()?.clone(), c.get("overrides")?.as_compound()?.clone()),
            None => (c.clone(), nbt::Compound::new()),
        };
        for (pos, memory) in memories.0.iter().filter(|e| e.0 != VERSION_KEY) {
            let Some(memory) = memory.as_compound().and_then(|m| Memory::load(h, m, version)) else {
                log::error!("Unreadable memory at {pos}");
                return None;
            };
            let pos = pos_of(pos)?;
            for other in &memory.other_positions {
                out.connected.insert(*other, pos);
            }
            out.memories.insert(pos, memory);
        }
        for (pos, o) in &overrides.0 {
            let o = o.as_compound()?;
            let manual_mode = match o.get("manualMode").map(|m| m.as_str()) {
                None => ManualMode::Default,
                Some(Some("REMEMBER")) => ManualMode::Remember,
                Some(Some("DEFAULT")) => ManualMode::Default,
                Some(Some("BLOCK")) => ManualMode::Block,
                Some(_) => return None,
            };
            let custom_name = o.get("customName").and_then(nbt::Tag::as_str).map(str::to_owned);
            out.overrides.insert(pos_of(pos)?, Override { manual_mode, custom_name });
        }
        Some(out)
    }
}

/// `ItemStacks.flattenStacks`: equal stacks counted together.
pub fn flatten(stacks: impl IntoIterator<Item = ItemStack>) -> Vec<ItemStack> {
    let mut out: Vec<ItemStack> = Vec::new();
    let mut by_item: HashMap<mod_api::ItemKey, Vec<usize>> = HashMap::new();
    for stack in stacks {
        let same = by_item.entry(stack.item()).or_default();
        match same.iter().find(|i| out[**i].components() == stack.components()) {
            Some(&i) => {
                let count = out[i].count().saturating_add(stack.count());
                _ = out[i].set_count(count);
            }
            None => {
                same.push(out.len());
                out.push(stack);
            }
        }
    }
    out
}

/// `MemoryBankImpl`.
#[derive(Clone, Debug)]
pub struct Bank {
    pub id: String,
    pub metadata: Metadata,
    pub keys: BTreeMap<String, Key>,
}

impl Bank {
    pub fn new(id: &str, metadata: Metadata) -> Self {
        Self { id: id.to_owned(), metadata, keys: BTreeMap::new() }
    }
    pub fn add(&mut self, h: &dyn ClientHost, key: &str, pos: Pos, memory: Memory) {
        let k = self.keys.entry(key.to_owned()).or_default();
        k.add(h, &self.metadata, pos, memory);
        self.drop_empty(key);
    }
    pub fn remove(&mut self, key: &str, pos: Pos) {
        if let Some(k) = self.keys.get_mut(key) {
            k.remove(pos);
            self.drop_empty(key);
        }
    }
    fn drop_empty(&mut self, key: &str) {
        if self.keys.get(key).is_some_and(Key::is_empty) {
            self.keys.remove(key);
        }
    }
    pub fn counts(
        &mut self,
        h: &dyn ClientHost,
        key: &str,
        predicate: &dyn Fn(Pos, &Memory) -> bool,
        mode: StackMergeMode,
        unpack: bool,
    ) -> Vec<ItemStack> {
        let loaded = self.metadata.loaded_time;
        self.keys.get_mut(key).map_or_else(Vec::new, |k| k.counts(h, loaded, predicate, mode, unpack))
    }
    /// `doSearch`, from where the player is.
    pub fn search(&self, h: &dyn ClientHost, key: &str, request: &SearchRequest) -> Vec<SearchResult> {
        let from = h.local_player().and_then(|p| p.entity().position(h));
        match (self.keys.get(key), from) {
            (Some(k), Some(from)) => k.search(h, request, from, &self.metadata),
            _ => Vec::new(),
        }
    }
    pub fn set_manual_mode(&mut self, key: &str, pos: Pos, mode: ManualMode) {
        let there = self.keys.get(key).is_some_and(|k| k.overrides.contains_key(&pos));
        if mode == ManualMode::Default && !there {
            return;
        }
        let k = self.keys.entry(key.to_owned()).or_default();
        let o = k.overrides.entry(pos).or_default();
        o.manual_mode = mode;
        if !o.should_keep() {
            k.overrides.remove(&pos);
            self.drop_empty(key);
        }
    }
    pub fn set_name(&mut self, key: &str, pos: Pos, name: &str) {
        let name = name.trim();
        let there = self.keys.get(key).is_some_and(|k| k.overrides.contains_key(&pos));
        if name.is_empty() && !there {
            return;
        }
        let manual = self.metadata.filtering.manual_mode;
        let k = self.keys.entry(key.to_owned()).or_default();
        let o = k.overrides.entry(pos).or_default();
        o.custom_name = (!name.is_empty()).then(|| name.to_owned());
        if !name.is_empty() {
            if manual {
                o.manual_mode = ManualMode::Remember;
            } else if o.manual_mode == ManualMode::Block {
                o.manual_mode = ManualMode::Default;
            }
        }
        if !o.should_keep() {
            k.overrides.remove(&pos);
            self.drop_empty(key);
        }
    }

    /// `DATA_CODEC`.
    pub fn save(&self, h: &dyn Host) -> nbt::Compound {
        nbt::Compound(self.keys.iter().map(|(id, k)| (id.clone(), nbt::Tag::Compound(k.save(h)))).collect())
    }
    pub fn load_keys(h: &dyn Host, c: &nbt::Compound) -> Result<BTreeMap<String, Key>, String> {
        let mut out = BTreeMap::new();
        for (id, k) in &c.0 {
            let k = k.as_compound().and_then(|k| Key::load(h, k)).ok_or_else(|| format!("Invalid memory key {id}"))?;
            out.insert(id.clone(), k);
        }
        Ok(out)
    }
}

/// `ItemStack.CODEC`'s fields as Java writes them.
pub fn in_codec_order(mut fields: Vec<(String, J)>) -> Vec<(String, J)> {
    fields.sort_by_key(|f| ["id", "count", "components"].iter().position(|k| *k == f.0));
    fields
}

/// A tag as JSON, its numbers without their kinds.
pub fn plain(t: &nbt::Tag) -> J {
    match t {
        nbt::Tag::String(s) => J::s(s.as_str()),
        nbt::Tag::List(_, l) => J::Arr(l.iter().map(plain).collect()),
        nbt::Tag::Compound(c) => J::Obj(c.0.iter().map(|(k, v)| (k.clone(), plain(v))).collect()),
        t => J::Num(t.as_i64().unwrap_or(0).to_string()),
    }
}

/// `DATA_CODEC` over `JsonOps`: the NBT form, with stacks and names in their own JSON.
pub fn flatten_json(h: &dyn Host, keys: &BTreeMap<String, Key>) -> J {
    let stack = |s: &Option<ItemStack>| {
        let json = s.as_ref().and_then(|s| {
            let mut one = s.clone();
            one.set_count(1).ok()?;
            let J::Obj(mut o) = J::parse(&h.item_to_json(Some(&one)).ok()?).ok()? else { return None };
            o.retain(|e| e.0 != "count");
            o.push(("count".into(), J::int(s.count() as i32)));
            Some(J::Obj(in_codec_order(o)))
        });
        json.unwrap_or_else(|| J::Obj(Vec::new()))
    };
    let key = |k: &Key| {
        let saved = k.save(h);
        let memory = |(pos, m): (&Pos, &Memory)| {
            let mut bare = m.clone();
            bare.full_items.clear();
            bare.name = None;
            let J::Obj(mut o) = plain(&nbt::Tag::Compound(bare.save(h))) else { return (key_of(*pos), J::Null) };
            o[0].1 = J::Arr(m.full_items.iter().map(stack).collect());
            let name = m.name.as_ref().and_then(|n| h.text_to_nbt(n).ok().map(|t| plain(&item::from_api(&t))));
            if let Some(name) = name {
                o.insert(1, ("name".into(), name));
            }
            (key_of(*pos), J::Obj(o))
        };
        let memories = J::Obj(k.memories.iter().map(memory).collect());
        J::Obj(vec![
            ("memories".into(), memories),
            ("overrides".into(), saved.get("overrides").map_or(J::Null, plain)),
            (VERSION_KEY.into(), J::int(h.server_data_version())),
        ])
    };
    J::Obj(keys.iter().map(|(id, k)| (id.clone(), key(k))).collect())
}

/// The JSON file as the NBT one, which is what the codec's decoding accepts either way.
pub fn unflatten_json(h: &dyn Host, j: &J) -> Option<BTreeMap<String, Key>> {
    fn tag(j: &J) -> nbt::Tag {
        match j {
            J::Null => nbt::Tag::Compound(nbt::Compound::new()),
            J::Bool(v) => nbt::Tag::Byte((*v).into()),
            J::Num(n) => match (n.parse::<i64>(), n.parse::<f64>()) {
                (Ok(v), _) if i32::try_from(v).is_ok() => nbt::Tag::Int(v as i32),
                (Ok(v), _) => nbt::Tag::Long(v),
                (_, Ok(v)) => nbt::Tag::Double(v),
                _ => nbt::Tag::Int(0),
            },
            J::Str(s) => nbt::Tag::str(s.as_str()),
            J::Arr(a) => nbt::Tag::list(a.iter().map(tag).collect()),
            J::Obj(o) => nbt::Tag::Compound(nbt::Compound(o.iter().map(|(k, v)| (k.clone(), tag(v))).collect())),
        }
    }
    let nbt::Tag::Compound(c) = tag(j) else { return None };
    let mut keys = Bank::load_keys(h, &c).ok()?;
    // The game's own reader for the stacks of this version: it knows each component's kinds.
    for (id, key) in &mut keys {
        let saved = j.get(id)?;
        let version = saved.get(VERSION_KEY).and_then(J::i32).unwrap_or(FALLBACK_VERSION);
        if version < h.server_data_version() {
            continue;
        }
        for (pos, memory) in &mut key.memories {
            let Some(items) = saved.get("memories").and_then(|m| m.get(&key_of(*pos))?.get("items")?.arr()) else { continue };
            for (slot, item) in memory.full_items.iter_mut().zip(items) {
                let J::Obj(mut o) = item.clone() else { continue };
                o.retain(|e| e.0 != "count");
                if let (Some(old), Ok(Some(mut new))) = (slot.as_ref(), h.item_from_json(&J::Obj(o).compact())) {
                    _ = new.set_count(old.count());
                    *slot = Some(new);
                }
            }
        }
    }
    Some(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_and_ids_are_written_as_in_java() {
        assert_eq!(pos_of("-12,64,3"), Some([-12, 64, 3]));
        assert_eq!(pos_of("1,2"), None);
        assert_eq!(key_of([-12, 64, 3]), "-12,64,3");
        assert_eq!(uuid_string(0x1234_5678_9abc_def0_1234_5678_9abc_def0), "12345678-9abc-def0-1234-56789abcdef0");
    }

    #[test]
    fn a_double_chest_is_found_from_both_halves() {
        assert_eq!(average_offset([0, 0, 0], &[[1, 0, 0]]), [0.5, 0.0, 0.0]);
        let mut k = Key::default();
        k.memories.insert([0; 3], Memory::new(Vec::new()));
        k.connected.insert([1, 0, 0], [0; 3]);
        assert!(k.get([1, 0, 0]).is_some());
        assert!(k.remove([1, 0, 0]));
        assert!(k.is_empty() && k.connected.is_empty());
    }
}
