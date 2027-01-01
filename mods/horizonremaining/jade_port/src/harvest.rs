//! `addon.harvest`: the tool shown for a block, and the blocks shears are for.
use crate::accessor::*;
use crate::json::J;
use crate::names::tag_str;
use crate::render::{self, scaled};
use crate::text::*;
use crate::ui::{self, Node, NodeExt, Tooltip};
use mod_api::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

const TYPES: [(&str, &[&str], bool); 6] = [
    ("pickaxe", &TIERS, true),
    ("axe", &TIERS, true),
    ("shovel", &TIERS, true),
    ("hoe", &TIERS, true),
    ("sword", &["wooden"], true),
    ("shears", &[""], false),
];
const TIERS: [&str; 7] = ["wooden", "golden", "stone", "copper", "iron", "diamond", "netherite"];

thread_local! {
    static CACHE: RefCell<HashMap<BlockState, Vec<ItemStack>>> = RefCell::default();
    static SHEARABLE: RefCell<HashSet<String>> = RefCell::default();
}

pub fn invalidate() {
    CACHE.with_borrow_mut(HashMap::clear);
}

/// `setShearableBlocks`, with the blocks the server sent.
pub fn set_shearable(blocks: impl IntoIterator<Item = String>) {
    SHEARABLE.set(blocks.into_iter().collect());
    invalidate();
}

pub fn is_shearable(id: &str) -> bool {
    SHEARABLE.with_borrow(|s| s.contains(id))
}

/// Whether a `HolderSet` as saved holds the block.
fn holds(c: &Ctx<'_>, set: &Tag, block: BlockKey, name: &str) -> bool {
    match set {
        Tag::List(l) => l.iter().any(|t| holds(c, t, block, name)),
        _ => tag_str(set).is_some_and(|s| match s.strip_prefix('#') {
            Some(tag) => c.h.block_in_tag(block, tag) == Some(true),
            None => s == name || format!("minecraft:{s}") == name,
        }),
    }
}

/// `SimpleToolTier.isEffectiveTool`.
fn effective(c: &Ctx<'_>, item: ItemKey, state: BlockState) -> bool {
    let Some(tool) = c.h.item_default_component(item, "minecraft:tool") else { return false };
    let num = |t: Option<&Tag>| t.and_then(crate::vanilla::float);
    let (block, name) = (state.block(), state.block().id(c.h));
    let rules = match tool.get("rules") {
        Some(Tag::List(l)) => l.as_slice(),
        _ => &[],
    };
    let hits = |r: &Tag| r.get("blocks").is_some_and(|b| holds(c, b, block, &name));
    let drops = |r: &&Tag| r.get("correct_for_drops").is_some();
    if let Some(r) = rules.iter().filter(drops).find(|r| hits(r)) {
        return r.get("correct_for_drops").and_then(int) == Some(1);
    }
    let base = num(tool.get("default_mining_speed")).unwrap_or(1.0);
    let fast = rules.iter().filter(|r| r.get("speed").is_some()).find(|r| hits(r));
    num(fast.and_then(|r| r.get("speed"))).unwrap_or(base) > base
}

/// `HarvestToolProvider.getTool`.
fn tools(c: &Ctx<'_>, state: BlockState) -> Vec<ItemStack> {
    let info = c.h.block_states();
    let insta = info.requires_correct_tool(state) != Some(true) && info.destroy_speed(state) == Some(0.0);
    let id = state.block().id(c.h);
    let mut out = Vec::new();
    for (kind, tiers, skip_insta) in TYPES {
        if skip_insta && insta {
            continue;
        }
        let stacks = tiers.iter().filter_map(|t| {
            c.item(&if t.is_empty() { format!("minecraft:{kind}") } else { format!("minecraft:{t}_{kind}") })
        });
        let extra = kind == "shears" && is_shearable(&id);
        out.extend(stacks.into_iter().find(|s| extra || effective(c, s.item(), state)));
    }
    out
}

fn elements(c: &Ctx<'_>, b: &BlockAcc, new_line: bool) -> Vec<Node> {
    let needs = c.h.block_states().requires_correct_tool(b.state) == Some(true);
    if !needs && !c.on("minecraft:harvest_tool.effective_tool") {
        return Vec::new();
    }
    let known = CACHE.with_borrow(|m| m.get(&b.state).cloned());
    let found = known.unwrap_or_else(|| {
        let t = tools(c, b.state);
        CACHE.with_borrow_mut(|m| m.insert(b.state, t.clone()));
        t
    });
    if found.is_empty() {
        return Vec::new();
    }
    const Y: i32 = -3;
    let mut out = vec![ui::spacer(if new_line { -2 } else { 5 }, if new_line { 10 } else { 0 }).flex_grow(1000)];
    out.extend(found.into_iter().map(|s| ui::item(Some(s), 0.75, None).offset(-1, Y).size(10, 0).silent()));
    let can = c.h.local_player().and_then(|p| p.has_correct_tool_for_drops(c.h, b.state)) != Some(false);
    if needs || !can {
        let mark = if can { success(lit("\u{2714}")) } else { danger(lit("\u{2715}")) };
        out.push(scaled(render::text(mark), 0.75).size(0, 0).offset(-3, 6 + Y));
    }
    out
}

pub fn append(c: &Ctx<'_>, t: &mut Tooltip) {
    let (Some(b), Some(player)) = (c.a.block(), c.h.local_player()) else { return };
    let mode = player.game_mode(c.h);
    let free = matches!(mode, Some(GameMode::Creative | GameMode::Spectator));
    if free && !c.on("minecraft:harvest_tool.creative") {
        return;
    }
    // `blockActionRestricted`: without the tool for it, adventure mode breaks nothing.
    if mode == Some(GameMode::Adventure) && c.n.destroy_progress() <= 0.0 {
        return;
    }
    if c.n.destroy_progress() <= 0.0 {
        if c.a.rep.is_none() && c.on("minecraft:harvest_tool.show_unbreakable") {
            t.add(render::text(failure(tr("jade.harvest_tool.unbreakable", []))).silent());
        }
        return;
    }
    let new_line = c.on("minecraft:harvest_tool.new_line");
    let list: Vec<Node> = elements(c, b, new_line).into_iter().map(NodeExt::silent).collect();
    if list.is_empty() {
        return;
    }
    if new_line {
        t.add_line(list);
    } else {
        list.into_iter().for_each(|n| t.append_at(0, n));
    }
}

// ---- LootTableMineableCollector --------------------------------------------

struct Collector<'a> {
    host: &'a dyn Host,
    /// Conditions and tables by id.
    seen: HashMap<String, bool>,
}

fn full(id: &str) -> String {
    if id.contains(':') { id.into() } else { format!("minecraft:{id}") }
}

impl Collector<'_> {
    fn json(&self, dir: &str, id: &str) -> Option<J> {
        let id = full(id);
        let (ns, path) = id.split_once(':')?;
        let file = Identifier::parse(&format!("{ns}:{dir}/{path}.json")).ok()?;
        let bytes = self.host.resource(PackType::ServerData, &file)?;
        J::parse(std::str::from_utf8(&bytes).ok()?).ok()
    }
    fn by_id(&mut self, dir: &str, id: &str, f: fn(&mut Self, &J) -> bool) -> bool {
        let key = format!("{dir}/{id}");
        if let Some(v) = self.seen.get(&key) {
            return *v;
        }
        self.seen.insert(key.clone(), false);
        let v = self.json(dir, id).is_some_and(|j| f(self, &j));
        self.seen.insert(key, v);
        v
    }
    fn kind(j: &J) -> String {
        full(j.get("type").or_else(|| j.get("condition")).and_then(J::str).unwrap_or_default())
    }
    /// `CommonProxy.isCorrectConditions` for plain shears.
    fn condition(&mut self, j: &J) -> bool {
        if let Some(id) = j.str() {
            return self.by_id("predicate", id, Self::condition);
        }
        match Self::kind(j).as_str() {
            "minecraft:match_tool" => j.get("predicate").is_some_and(|p| self.shears(p)),
            "minecraft:any_of" => j.get("terms").and_then(J::arr).is_some_and(|l| l.iter().any(|t| self.condition(t))),
            _ => false,
        }
    }
    /// `ItemPredicate.test` of one plain pair of shears.
    fn shears(&self, p: &J) -> bool {
        let item = |s: &J| {
            s.str().is_some_and(|s| match s.strip_prefix('#') {
                Some(tag) => {
                    let list = self.json("tags/item", tag);
                    let values = list.as_ref().and_then(|l| l.get("values")).and_then(J::arr);
                    values.is_some_and(|v| v.iter().any(|v| v.str().map(full).as_deref() == Some("minecraft:shears")))
                }
                None => full(s) == "minecraft:shears",
            })
        };
        let items = p.get("items").is_none_or(|i| i.arr().map_or_else(|| item(i), |l| l.iter().any(item)));
        let empty = |k: &str| p.get(k).is_none_or(|v| v.obj().is_some_and(<[_]>::is_empty));
        items && empty("predicates") && empty("components")
    }
    fn table(&mut self, j: &J) -> bool {
        let pools = j.get("pools").and_then(J::arr).unwrap_or_default();
        pools.iter().any(|p| {
            let entries = p.get("entries").and_then(J::arr).unwrap_or_default();
            !entries.is_empty()
                && (p.get("condition").is_some_and(|c| self.condition(c)) || entries.iter().any(|e| self.entry(e)))
        })
    }
    fn entry(&mut self, j: &J) -> bool {
        match Self::entry_kind(j).as_str() {
            "minecraft:alternatives" => {
                j.get("children").and_then(J::arr).is_some_and(|l| l.iter().any(|e| self.entry(e)))
            }
            "minecraft:loot_table" => j.get("value").is_some_and(|v| match v.str() {
                Some(id) => self.by_id("loot_table", id, Self::table),
                None => self.table(v),
            }),
            _ => j.get("condition").is_some_and(|c| self.condition(c)),
        }
    }
    fn entry_kind(j: &J) -> String {
        full(j.get("type").and_then(J::str).unwrap_or_default())
    }
}

/// `LootTableMineableCollector.execute` for shears.
pub fn collect_shearable(host: &dyn Host) -> Vec<String> {
    let mut c = Collector { host, seen: HashMap::new() };
    let mut out = Vec::new();
    for file in host.list_resources(PackType::ServerData, "loot_table/blocks", ".json") {
        let Some(name) = file.path().strip_prefix("loot_table/blocks/").and_then(|p| p.strip_suffix(".json")) else {
            continue;
        };
        if c.by_id("loot_table", &format!("{}:blocks/{name}", file.namespace()), Collector::table) {
            out.push(format!("{}:{name}", file.namespace()));
        }
    }
    out.push("minecraft:tripwire".into());
    out
}

/// A JSON value as NBT, for texts kept in data files.
pub fn json_tag(j: &J) -> Tag {
    match j {
        J::Obj(o) => Tag::compound(o.iter().map(|(k, v)| (k.as_str(), json_tag(v)))),
        _ if j.arr().is_some() => Tag::List(j.arr().unwrap_or_default().iter().map(json_tag).collect()),
        _ if j.bool().is_some() => Tag::Byte(i8::from(j.bool() == Some(true))),
        _ if j.str().is_some() => Tag::String(j.str().unwrap_or_default().into()),
        _ => Tag::Int(j.i32().unwrap_or(0)),
    }
}

/// A painting variant's title and author.
pub fn painting(host: &dyn Host, id: &str) -> Option<Tag> {
    let j = Collector { host, seen: HashMap::new() }.json("painting_variant", id)?;
    Some(Tag::compound(["title", "author"].iter().filter_map(|k| Some((*k, json_tag(j.get(k)?))))))
}
