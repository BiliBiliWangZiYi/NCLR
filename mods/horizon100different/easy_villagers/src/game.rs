//! Thin helpers bridging Easy Villagers rules and Horizon host traits.

use crate::rules::{
    self, AutoTraderState, BlockKind, BreederState, ConverterState, CropKind, FarmerState,
    IncubatorState, InventoryViewerState, IronFarmState, SimpleStack, TraderState, VillagerInfo,
    CHAMBER_NBT_KEY, VILLAGER_COMPONENT, VILLAGER_ITEM_ID,
};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry ID lookup tables.
struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
    blocks: HashMap<BlockKey, &'static str>,
}

static NAMES: OnceLock<Names> = OnceLock::new();

fn names(host: &dyn Host) -> &'static Names {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let item_keys = items.iter().map(|(k, n)| (*n, *k)).collect();
        let blocks = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        Names { items, item_keys, blocks }
    })
}

/// Item registry ID string (or `""` if unknown).
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    names(host).items.get(&stack.item()).copied().unwrap_or("")
}

/// Warm the cached registry name tables (called once we have `&dyn Host`).
pub fn warm_names(host: &dyn Host) {
    let _ = names(host);
}

/// Lookup an item key from the warmed cache (safe inside `&dyn LevelHost` callbacks).
pub fn known_item_key(id: &str) -> Option<ItemKey> {
    NAMES.get()?.item_keys.get(id).copied()
}

/// Lookup a block name from the warmed cache (safe inside `&dyn LevelHost` callbacks).
pub fn known_block_name(block: BlockKey) -> &'static str {
    NAMES.get().and_then(|n| n.blocks.get(&block).copied()).unwrap_or("")
}

/// Construct a plain `ItemStack` from the warmed cache.
pub fn known_make_stack(id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(known_item_key(id)?, count)
}

/// Build an `easy_villagers:villager` item from the warmed cache.
pub fn known_villager_stack(info: &VillagerInfo) -> Option<ItemStack> {
    let mut stack = known_make_stack(VILLAGER_ITEM_ID, 1)?;
    let _ = stack.set(&Nbt(VILLAGER_COMPONENT), jstr(&info.encode_compact()));
    let mut name = Compound::new();
    name.insert("text".into(), jstr(&info.label()));
    name.insert("italic".into(), Tag::Byte(0));
    let _ = stack.set(&Nbt("minecraft:custom_name"), Tag::Compound(name));
    Some(stack)
}

/// Lookup an item key by full ID.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

/// Block registry ID string (or `""` if unknown).
pub fn block_name(host: &dyn Host, block: BlockKey) -> &'static str {
    names(host).blocks.get(&block).copied().unwrap_or("")
}

/// Construct a plain `ItemStack`.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// Raw NBT component adapter for custom item components.
pub struct Nbt(pub &'static str);

impl Component for Nbt {
    type Value = Tag;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Give an item stack to a player via `ENTITY_ITEMS` transaction (falls back to dropping near the player).
pub fn give_or_drop(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> bool {
    let leftover = (|| {
        let entity = host.player(player).map(PlayerRef::entity)?;
        let items = entity.capability(host, &ENTITY_ITEMS, ())?;
        let resource = ItemResource::of(&stack);
        let count = stack.count();
        let went = host
            .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
            .unwrap_or(0);
        if went >= count {
            None
        } else {
            resource.to_stack(count - went)
        }
    })();
    if let Some(rem) = leftover {
        if let Some(pos) = host.player(player).and_then(|p| p.entity().position(host)) {
            let dim = host.dimension().to_string();
            return drop_item(host, &dim, pos, rem);
        }
        return false;
    }
    true
}

/// Summon a dropped item entity at `at`.
pub fn drop_item(host: &mut dyn ServerHost, dimension: &str, at: [f64; 3], stack: ItemStack) -> bool {
    if let Some(item_nbt) = stack.to_nbt(host) {
        let mut entity_nbt = Compound::new();
        entity_nbt.insert("Item".into(), Tag::Compound(item_nbt));
        entity_nbt.insert("PickupDelay".into(), Tag::Short(10));
        return host.summon(dimension, "minecraft:item", at, entity_nbt).is_some();
    }
    false
}

/// Check if a player is currently sneaking/crouching.
pub fn is_sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.entity().is_crouching(host))
        .unwrap_or(false)
}

/// Decrement one item from a player's hand if not in creative mode.
pub fn consume_one_from_hand(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: &ItemStack) {
    let Some(p) = host.player(player) else { return };
    if p.game_mode(host) == Some(GameMode::Creative) {
        return;
    }
    let Some(living) = host.living(p.entity()) else { return };
    if stack.count() <= 1 {
        let _ = living.set_hand_item(host, hand, None);
    } else {
        let mut next = stack.clone();
        let _ = next.set_count(stack.count() - 1);
        let _ = living.set_hand_item(host, hand, Some(next));
    }
}

/// Read NBT helpers.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

pub fn nbt_int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(*v as i32),
        Some(Tag::Byte(v)) => Some(*v as i32),
        _ => None,
    }
}

pub fn nbt_u64(nbt: &Compound, key: &str) -> Option<u64> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v as u64),
        Some(Tag::Int(v)) => Some(*v as u64),
        _ => None,
    }
}

pub fn nbt_bool(nbt: &Compound, key: &str) -> bool {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => *v != 0,
        _ => false,
    }
}

pub fn jstr(s: &str) -> Tag {
    Tag::String(s.into())
}

/// Build an `easy_villagers:villager` item carrying `info`.
pub fn villager_stack(host: &dyn Host, info: &VillagerInfo) -> Option<ItemStack> {
    let mut stack = make_stack(host, VILLAGER_ITEM_ID, 1)?;
    let _ = stack.set(&Nbt(VILLAGER_COMPONENT), jstr(&info.encode_compact()));
    let mut name = Compound::new();
    name.insert("text".into(), jstr(&info.label()));
    name.insert("italic".into(), Tag::Byte(0));
    let _ = stack.set(&Nbt("minecraft:custom_name"), Tag::Compound(name));
    Some(stack)
}

/// Read `VillagerInfo` from an `easy_villagers:villager` item (defaults to plains none adult).
pub fn read_villager_stack(stack: &ItemStack) -> VillagerInfo {
    if let Some(Tag::String(s)) = stack.get(&Nbt(VILLAGER_COMPONENT)) {
        if let Some(info) = VillagerInfo::decode_compact(&s.to_string_lossy()) {
            return info;
        }
    }
    VillagerInfo::default()
}

/// Extract `VillagerInfo` from a live `minecraft:villager` entity's NBT.
pub fn villager_info_from_entity_nbt(nbt: &Compound) -> VillagerInfo {
    let mut info = VillagerInfo::default();
    if let Some(Tag::Compound(vd)) = nbt.get(&"VillagerData".into()) {
        if let Some(p) = nbt_str(vd, "profession") {
            info.profession = rules::normalize_profession(&p);
        }
        if let Some(t) = nbt_str(vd, "type") {
            info.villager_type = t;
        }
        if let Some(lvl) = nbt_int(vd, "level") {
            info.level = lvl;
        }
    }
    if let Some(xp) = nbt_int(nbt, "Xp") {
        info.xp = xp;
    }
    if let Some(age) = nbt_int(nbt, "Age") {
        info.age = age;
    }
    if let Some(name) = nbt_str(nbt, "CustomName") {
        if !name.is_empty() {
            info.custom_name = Some(name);
        }
    }
    info
}

/// Build entity NBT for spawning a `minecraft:villager` from `VillagerInfo`.
pub fn villager_entity_nbt(info: &VillagerInfo) -> Compound {
    let mut vd = Compound::new();
    vd.insert("profession".into(), jstr(&info.profession));
    vd.insert("type".into(), jstr(&info.villager_type));
    vd.insert("level".into(), Tag::Int(info.level));
    let mut nbt = Compound::new();
    nbt.insert("VillagerData".into(), Tag::Compound(vd));
    nbt.insert("Xp".into(), Tag::Int(info.xp));
    nbt.insert("Age".into(), Tag::Int(info.age));
    nbt
}

// ---- Chamber NBT Serialization ----

fn encode_stacks(stacks: &[SimpleStack]) -> String {
    stacks
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| format!("{}*{}", s.id, s.count))
        .collect::<Vec<_>>()
        .join(",")
}

fn decode_stacks(raw: &str) -> Vec<SimpleStack> {
    raw.split(',')
        .filter(|e| !e.is_empty())
        .filter_map(|e| {
            let (id, cnt) = e.split_once('*')?;
            let count: u32 = cnt.parse().ok()?;
            (count > 0).then(|| SimpleStack::new(id, count))
        })
        .collect()
}

fn encode_villagers(list: &[VillagerInfo]) -> String {
    list.iter()
        .map(|v| v.encode_compact())
        .collect::<Vec<_>>()
        .join("\n")
}

fn decode_villagers(raw: &str) -> Vec<VillagerInfo> {
    raw.lines()
        .filter(|l| !l.is_empty())
        .filter_map(VillagerInfo::decode_compact)
        .collect()
}

/// Unified runtime state for any of the 8 Easy Villagers chambers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChamberState {
    Trader(TraderState),
    AutoTrader(AutoTraderState),
    Farmer(FarmerState),
    Breeder(BreederState),
    Converter(ConverterState),
    IronFarm(IronFarmState),
    Incubator(IncubatorState),
    InventoryViewer(InventoryViewerState),
}

impl ChamberState {
    pub fn default_for(kind: BlockKind) -> Self {
        match kind {
            BlockKind::Trader => ChamberState::Trader(TraderState::default()),
            BlockKind::AutoTrader => ChamberState::AutoTrader(AutoTraderState::default()),
            BlockKind::Farmer => ChamberState::Farmer(FarmerState::default()),
            BlockKind::Breeder => ChamberState::Breeder(BreederState::default()),
            BlockKind::Converter => ChamberState::Converter(ConverterState::default()),
            BlockKind::IronFarm => ChamberState::IronFarm(IronFarmState::default()),
            BlockKind::Incubator => ChamberState::Incubator(IncubatorState::default()),
            BlockKind::InventoryViewer => ChamberState::InventoryViewer(InventoryViewerState::default()),
        }
    }

    pub fn kind(&self) -> BlockKind {
        match self {
            ChamberState::Trader(_) => BlockKind::Trader,
            ChamberState::AutoTrader(_) => BlockKind::AutoTrader,
            ChamberState::Farmer(_) => BlockKind::Farmer,
            ChamberState::Breeder(_) => BlockKind::Breeder,
            ChamberState::Converter(_) => BlockKind::Converter,
            ChamberState::IronFarm(_) => BlockKind::IronFarm,
            ChamberState::Incubator(_) => BlockKind::Incubator,
            ChamberState::InventoryViewer(_) => BlockKind::InventoryViewer,
        }
    }

    pub fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("kind".into(), jstr(self.kind().short_id()));
        match self {
            ChamberState::Trader(s) => write_trader(&mut c, s),
            ChamberState::AutoTrader(s) => {
                write_trader(&mut c, &s.trader);
                c.insert("trade_index".into(), Tag::Int(s.trade_index as i32));
                c.insert("input".into(), jstr(&encode_stacks(&s.input)));
                c.insert("output".into(), jstr(&encode_stacks(&s.output)));
            }
            ChamberState::Farmer(s) => {
                if let Some(v) = &s.villager {
                    c.insert("v1".into(), jstr(&v.encode_compact()));
                }
                if let Some(crop) = s.crop {
                    c.insert("crop".into(), jstr(crop.id()));
                }
                c.insert("crop_age".into(), Tag::Byte(s.crop_age as i8));
                c.insert("output".into(), jstr(&encode_stacks(&s.output)));
            }
            ChamberState::Breeder(s) => {
                if let Some(v) = &s.villager1 {
                    c.insert("v1".into(), jstr(&v.encode_compact()));
                }
                if let Some(v) = &s.villager2 {
                    c.insert("v2".into(), jstr(&v.encode_compact()));
                }
                c.insert("food".into(), jstr(&encode_stacks(&s.food)));
                c.insert("babies".into(), jstr(&encode_villagers(&s.output_babies)));
                c.insert("timer".into(), Tag::Long(s.timer as i64));
            }
            ChamberState::Converter(s) => {
                if let Some(v) = &s.villager {
                    c.insert("v1".into(), jstr(&v.encode_compact()));
                }
                if let Some(v) = &s.output {
                    c.insert("out_v".into(), jstr(&v.encode_compact()));
                }
                c.insert("gapple".into(), Tag::Byte(s.has_golden_apple as i8));
                c.insert("weakness".into(), Tag::Byte(s.has_weakness_potion as i8));
                c.insert("timer".into(), Tag::Long(s.timer as i64));
            }
            ChamberState::IronFarm(s) => {
                if let Some(v) = &s.villager {
                    c.insert("v1".into(), jstr(&v.encode_compact()));
                }
                c.insert("timer".into(), Tag::Long(s.timer as i64));
                c.insert("output".into(), jstr(&encode_stacks(&s.output)));
            }
            ChamberState::Incubator(s) => {
                c.insert("in_v".into(), jstr(&encode_villagers(&s.input)));
                if let Some(v) = &s.active {
                    c.insert("v1".into(), jstr(&v.encode_compact()));
                }
                c.insert("out_v".into(), jstr(&encode_villagers(&s.output)));
            }
            ChamberState::InventoryViewer(s) => {
                if let Some(v) = &s.villager {
                    c.insert("v1".into(), jstr(&v.encode_compact()));
                }
            }
        }
        c
    }

    pub fn from_nbt(kind: BlockKind, c: &Compound) -> Self {
        match kind {
            BlockKind::Trader => ChamberState::Trader(read_trader(c)),
            BlockKind::AutoTrader => ChamberState::AutoTrader(AutoTraderState {
                trader: read_trader(c),
                trade_index: nbt_int(c, "trade_index").unwrap_or(0).max(0) as usize,
                input: nbt_str(c, "input").map(|s| decode_stacks(&s)).unwrap_or_default(),
                output: nbt_str(c, "output").map(|s| decode_stacks(&s)).unwrap_or_default(),
            }),
            BlockKind::Farmer => {
                let crop = nbt_str(c, "crop").and_then(|id| match id.as_str() {
                    "wheat" => Some(CropKind::Wheat),
                    "carrot" => Some(CropKind::Carrot),
                    "potato" => Some(CropKind::Potato),
                    "beetroot" => Some(CropKind::Beetroot),
                    _ => None,
                });
                ChamberState::Farmer(FarmerState {
                    villager: nbt_str(c, "v1").and_then(|s| VillagerInfo::decode_compact(&s)),
                    crop,
                    crop_age: nbt_int(c, "crop_age").unwrap_or(0).clamp(0, 7) as u8,
                    output: nbt_str(c, "output").map(|s| decode_stacks(&s)).unwrap_or_default(),
                })
            }
            BlockKind::Breeder => ChamberState::Breeder(BreederState {
                villager1: nbt_str(c, "v1").and_then(|s| VillagerInfo::decode_compact(&s)),
                villager2: nbt_str(c, "v2").and_then(|s| VillagerInfo::decode_compact(&s)),
                food: nbt_str(c, "food").map(|s| decode_stacks(&s)).unwrap_or_default(),
                output_babies: nbt_str(c, "babies").map(|s| decode_villagers(&s)).unwrap_or_default(),
                timer: nbt_u64(c, "timer").unwrap_or(0),
            }),
            BlockKind::Converter => ChamberState::Converter(ConverterState {
                villager: nbt_str(c, "v1").and_then(|s| VillagerInfo::decode_compact(&s)),
                output: nbt_str(c, "out_v").and_then(|s| VillagerInfo::decode_compact(&s)),
                has_golden_apple: nbt_bool(c, "gapple"),
                has_weakness_potion: nbt_bool(c, "weakness"),
                timer: nbt_u64(c, "timer").unwrap_or(0),
            }),
            BlockKind::IronFarm => ChamberState::IronFarm(IronFarmState {
                villager: nbt_str(c, "v1").and_then(|s| VillagerInfo::decode_compact(&s)),
                timer: nbt_u64(c, "timer").unwrap_or(0),
                output: nbt_str(c, "output").map(|s| decode_stacks(&s)).unwrap_or_default(),
            }),
            BlockKind::Incubator => ChamberState::Incubator(IncubatorState {
                input: nbt_str(c, "in_v").map(|s| decode_villagers(&s)).unwrap_or_default(),
                active: nbt_str(c, "v1").and_then(|s| VillagerInfo::decode_compact(&s)),
                output: nbt_str(c, "out_v").map(|s| decode_villagers(&s)).unwrap_or_default(),
            }),
            BlockKind::InventoryViewer => ChamberState::InventoryViewer(InventoryViewerState {
                villager: nbt_str(c, "v1").and_then(|s| VillagerInfo::decode_compact(&s)),
                inventory: Default::default(),
                armor: Default::default(),
            }),
        }
    }

    /// Concise human-readable status summary.
    pub fn describe(&self, cfg: &rules::Config) -> String {
        match self {
            ChamberState::Trader(s) => format!(
                "Trader | villager={} workstation={} offers={}",
                s.villager.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                s.workstation.as_deref().unwrap_or("none"),
                s.offers.len()
            ),
            ChamberState::AutoTrader(s) => format!(
                "Auto Trader | villager={} workstation={} trade#{}/{} in={} out={}",
                s.trader.villager.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                s.trader.workstation.as_deref().unwrap_or("none"),
                if s.trader.offers.is_empty() { 0 } else { (s.trade_index % s.trader.offers.len()) + 1 },
                s.trader.offers.len(),
                s.input.iter().map(|i| i.count).sum::<u32>(),
                s.output.iter().map(|i| i.count).sum::<u32>()
            ),
            ChamberState::Farmer(s) => format!(
                "Farmer | villager={} crop={} age={} out={}",
                s.villager.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                s.crop.map(|c| c.id()).unwrap_or("none"),
                s.crop_age,
                s.output.iter().map(|i| i.count).sum::<u32>()
            ),
            ChamberState::Breeder(s) => format!(
                "Breeder | v1={} v2={} food={}pts babies={} timer={}/{}",
                s.villager1.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                s.villager2.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                rules::total_food_points(&s.food),
                s.output_babies.len(),
                s.timer,
                cfg.breeding_time
            ),
            ChamberState::Converter(s) => format!(
                "Converter | phase={} villager={} gapple={} weakness={} timer={}/{} out={}",
                s.phase(cfg).label(),
                s.villager.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                s.has_golden_apple,
                s.has_weakness_potion,
                s.timer,
                cfg.converter_finalize_time(),
                s.output.is_some()
            ),
            ChamberState::IronFarm(s) => format!(
                "Iron Farm | phase={} villager={} timer={}/{} out={}",
                s.phase(cfg).label(),
                s.villager.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                s.timer,
                cfg.iron_farm_kill_phase(),
                s.output.iter().map(|i| i.count).sum::<u32>()
            ),
            ChamberState::Incubator(s) => format!(
                "Incubator | active={} queue={} ready={}",
                s.active
                    .as_ref()
                    .map(|v| format!("{} (age {})", v.label(), v.age))
                    .unwrap_or_else(|| "none".into()),
                s.input.len(),
                s.output.len()
            ),
            ChamberState::InventoryViewer(s) => format!(
                "Inventory Viewer | villager={} slots={}/{} armor={}/{}",
                s.villager.as_ref().map(|v| v.label()).unwrap_or_else(|| "none".into()),
                s.used_slots(),
                rules::VILLAGER_INV_SLOTS,
                s.used_armor_slots(),
                rules::VILLAGER_ARMOR_SLOTS
            ),
        }
    }

    /// Collect all villagers held inside this chamber (for drops on break).
    pub fn drain_villagers(&mut self) -> Vec<VillagerInfo> {
        let mut out = Vec::new();
        match self {
            ChamberState::Trader(s) => out.extend(s.villager.take()),
            ChamberState::AutoTrader(s) => out.extend(s.trader.villager.take()),
            ChamberState::Farmer(s) => out.extend(s.villager.take()),
            ChamberState::Breeder(s) => {
                out.extend(s.villager1.take());
                out.extend(s.villager2.take());
                out.append(&mut s.output_babies);
            }
            ChamberState::Converter(s) => {
                out.extend(s.villager.take());
                out.extend(s.output.take());
            }
            ChamberState::IronFarm(s) => out.extend(s.villager.take()),
            ChamberState::Incubator(s) => {
                out.append(&mut s.input);
                out.extend(s.active.take());
                out.append(&mut s.output);
            }
            ChamberState::InventoryViewer(s) => out.extend(s.villager.take()),
        }
        out
    }

    /// Collect all simple item stacks stored inside this chamber (for drops on break).
    pub fn drain_items(&mut self) -> Vec<SimpleStack> {
        let mut out = Vec::new();
        match self {
            ChamberState::AutoTrader(s) => {
                out.append(&mut s.input);
                out.append(&mut s.output);
            }
            ChamberState::Farmer(s) => out.append(&mut s.output),
            ChamberState::Breeder(s) => out.append(&mut s.food),
            ChamberState::IronFarm(s) => out.append(&mut s.output),
            _ => {}
        }
        out
    }
}

fn write_trader(c: &mut Compound, s: &TraderState) {
    if let Some(v) = &s.villager {
        c.insert("v1".into(), jstr(&v.encode_compact()));
    }
    if let Some(ws) = &s.workstation {
        c.insert("ws".into(), jstr(ws));
    }
    c.insert("restock".into(), Tag::Long(s.restock_timer as i64));
    c.insert("next_restock".into(), Tag::Long(s.next_restock_at as i64));
}

fn read_trader(c: &Compound) -> TraderState {
    let mut t = TraderState {
        villager: nbt_str(c, "v1").and_then(|s| VillagerInfo::decode_compact(&s)),
        workstation: nbt_str(c, "ws"),
        offers: Vec::new(),
        restock_timer: nbt_u64(c, "restock").unwrap_or(0),
        next_restock_at: nbt_u64(c, "next_restock").unwrap_or(0),
    };
    t.refresh_offers();
    t
}

/// Read chamber state from a block entity NBT compound.
pub fn load_chamber_nbt(kind: BlockKind, nbt: &Compound) -> ChamberState {
    if let Some(Tag::Compound(sub)) = nbt.get(&CHAMBER_NBT_KEY.into()) {
        ChamberState::from_nbt(kind, sub)
    } else {
        ChamberState::default_for(kind)
    }
}

/// Write chamber state into a block entity NBT compound if changed. Returns `true` when updated.
pub fn save_chamber_nbt_if_changed(nbt: &mut Compound, state: &ChamberState) -> bool {
    let next = state.to_nbt();
    if matches!(nbt.get(&CHAMBER_NBT_KEY.into()), Some(Tag::Compound(existing)) if *existing == next) {
        return false;
    }
    nbt.insert(CHAMBER_NBT_KEY.into(), Tag::Compound(next));
    true
}
