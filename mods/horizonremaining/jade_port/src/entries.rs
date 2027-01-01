//! What the plugins register with `addConfig`, `tryAddConfig`, `markAsClientFeature`
//! and `setConfigCategoryOverride`.
use crate::accessor::id;
use crate::client;
use crate::config::{Entry, EntryKind, Id};
use crate::json::J;
use std::sync::RwLock;

pub const MOD_NAME: &[&str] = &["ON", "OFF", "SMALLER"];
pub const PET_ARMOR: &[&str] = &["OFF", "SHOW_ALL", "SHOW_DAMAGEABLE"];
pub const STYLE: &[&str] = &["PROGRESS_BAR", "ICON", "PLAIN_TEXT"];
pub const REGISTRY_NAME: &[&str] = &["ON", "OFF", "ADVANCED_TOOLTIPS"];

#[derive(Clone, Copy)]
enum D {
    On,
    Off,
    E(&'static [&'static str], &'static str),
    I(i32, i32, i32, bool),
}
use D::*;

/// Where an option is listed: its plugin, or the overrides of its primary key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Own,
    Core,
    Block,
    Entity,
    Both,
    Debug,
}
use Group::*;

pub struct Row {
    pub key: &'static str,
    default: D,
    /// The icon's item.
    pub icon: &'static str,
    pub client: bool,
    pub group: Group,
}

impl Row {
    /// The switch of another mod's provider.
    pub fn external(key: &'static str) -> Self {
        r(key, On, "", true, Own)
    }
}

const fn r(key: &'static str, default: D, icon: &'static str, client: bool, group: Group) -> Row {
    Row { key, default, icon, client, group }
}

static ROWS: &[Row] = &[
    r("jade:distance", Off, "spyglass", true, Own),
    r("jade:coordinates", Off, "compass", true, Own),
    r("jade:coordinates.rel", Off, "", true, Own),
    r("jade:mod_name", E(MOD_NAME, "ON"), "name_tag", true, Own),
    r("jade:mod_name.translated", On, "", false, Own),
    r("jade:object_name", On, "name_tag", true, Own),
    r("jade:block_face", Off, "compass", true, Own),
    r("jade:registry_name", E(REGISTRY_NAME, "OFF"), "name_tag", true, Debug),
    r("jade:registry_name.special", Off, "", true, Own),
    r("jade:block_properties", Off, "comparator", true, Debug),
    r("jade:block_states", Off, "debug_stick", true, Debug),
    r("jade:loot_table", Off, "chest", false, Debug),
    r("minecraft:item_storage", On, "chest", false, Core),
    r("minecraft:item_storage.detailed_amount", I(54, 0, 54, false), "", false, Own),
    r("minecraft:item_storage.normal_amount", I(9, 0, 54, false), "", false, Own),
    r("minecraft:item_storage.show_name_amount", I(5, 0, 9, true), "", false, Own),
    r("minecraft:item_storage.items_per_line", I(9, 3, 27, true), "", false, Own),
    r("minecraft:item_storage.sort", Off, "", false, Own),
    r("minecraft:fluid_storage", On, "water_bucket", false, Core),
    r("minecraft:fluid_storage.detailed", Off, "", false, Own),
    r("minecraft:fluid_storage.style", E(STYLE, "PROGRESS_BAR"), "", false, Own),
    r("minecraft:energy_storage", On, "redstone_block", false, Core),
    r("minecraft:energy_storage.detailed", Off, "", false, Own),
    r("minecraft:energy_storage.style", E(STYLE, "PROGRESS_BAR"), "", false, Own),
    r("minecraft:harvest_tool.effective_tool", On, "", true, Own),
    r("minecraft:harvest_tool.new_line", Off, "", true, Own),
    r("minecraft:harvest_tool.show_unbreakable", Off, "", true, Own),
    r("minecraft:harvest_tool.creative", Off, "", true, Own),
    r("minecraft:breaking_progress", On, "iron_pickaxe", true, Block),
    r("minecraft:entity_health", On, "golden_apple", false, Entity),
    r("minecraft:entity_armor", On, "iron_chestplate", true, Entity),
    r("minecraft:entity_armor.max_for_render", I(20, 0, 200, false), "", true, Own),
    r("minecraft:entity_health.max_for_render", I(40, 0, 200, false), "", true, Own),
    r("minecraft:entity_health.icons_per_line", I(10, 5, 40, false), "", true, Own),
    r("minecraft:entity_health.show_fractions", Off, "", true, Own),
    r("minecraft:pet_armor", E(PET_ARMOR, "SHOW_DAMAGEABLE"), "wolf_armor", false, Entity),
    r("minecraft:potion_effects.limit", I(7, 1, 99, false), "", false, Own),
    r("minecraft:brewing_stand", On, "brewing_stand", false, Block),
    r("minecraft:horse_stats", On, "saddle", true, Entity),
    r("minecraft:item_frame", On, "item_frame", true, Both),
    r("minecraft:potion_effects", On, "potion", false, Entity),
    r("minecraft:mob_growth", On, "wheat", false, Entity),
    r("minecraft:mob_breeding", On, "wheat", false, Entity),
    r("minecraft:tnt_stability", On, "tnt", true, Block),
    r("minecraft:beehive", On, "beehive", false, Block),
    r("minecraft:note_block", On, "note_block", true, Block),
    r("minecraft:armor_stand", On, "armor_stand", true, Both),
    r("minecraft:painting", On, "painting", true, Both),
    r("minecraft:next_entity_drop", On, "egg", false, Entity),
    r("minecraft:harvest_tool", On, "diamond_pickaxe", true, Block),
    r("minecraft:command_block", On, "command_block", false, Block),
    r("minecraft:enchantment_power", On, "enchanting_table", true, Block),
    r("minecraft:total_enchantment_power", On, "enchanting_table", true, Block),
    r("minecraft:player_head", On, "player_head", true, Block),
    r("minecraft:villager_profession", On, "emerald", true, Entity),
    r("minecraft:villager_restock", Off, "emerald", false, Entity),
    r("minecraft:item_tooltip", On, "paper", true, Entity),
    r("minecraft:furnace", On, "furnace", false, Block),
    r("minecraft:animal_owner", On, "lead", false, Entity),
    r("minecraft:redstone", On, "redstone", false, Block),
    r("minecraft:crop_progress", On, "wheat", true, Block),
    r("minecraft:jukebox", On, "jukebox", false, Block),
    r("minecraft:lectern", On, "lectern", false, Block),
    r("minecraft:mob_spawner", On, "spawner", true, Block),
    r("minecraft:shelf", On, "chiseled_bookshelf", false, Block),
    r("minecraft:zombie_villager", On, "rotten_flesh", false, Entity),
    r("minecraft:waxed", On, "honeycomb", true, Both),
    r("minecraft:sulfur_cube", On, "sulfur", true, Entity),
    r("jade_access:sign", On, "oak_sign", true, Own),
    r("jade_access:block", On, "book", true, Own),
    r("jade_access:entity", On, "book", true, Own),
    r("jade_access:npc_description", On, "name_tag", true, Own),
    r("jade_access:entity_variant", On, "blue_egg", true, Own),
    r("jade_access:held_item", On, "diamond_sword", true, Own),
];

/// The plugins that `disabled_plugins.json` names.
static DISABLED: RwLock<Vec<Plugin>> = RwLock::new(Vec::new());
static DISABLED_OTHERS: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plugin {
    Core,
    Vanilla,
    Universal,
    Access,
    Debug,
}

impl Plugin {
    const ALL: [(Self, &str); 5] = [
        (Self::Core, "snownee.jade.addon.core.CorePlugin"),
        (Self::Vanilla, "snownee.jade.addon.vanilla.VanillaPlugin"),
        (Self::Universal, "snownee.jade.addon.universal.UniversalPlugin"),
        (Self::Access, "snownee.jade.addon.access.AccessibilityPlugin"),
        (Self::Debug, "snownee.jade.addon.debug.DebugPlugin"),
    ];
    /// The plugin that registers the option or provider.
    fn of(key: &str) -> Self {
        let path = key.split_once(':').map_or(key, |k| k.1);
        match path.split('.').next().unwrap_or(path) {
            _ if key.starts_with("jade_access:") => Self::Access,
            "item_storage" | "fluid_storage" | "energy_storage" | "progress" => Self::Universal,
            _ if key.starts_with("minecraft:") => Self::Vanilla,
            "registry_name" | "block_states" | "block_properties" | "loot_table" => Self::Debug,
            _ => Self::Core,
        }
    }
}

/// The part of `Jade.loadPlugins` that skips plugins.
pub fn load_disabled(dir: &std::path::Path) {
    let file = std::fs::read_to_string(dir.join("disabled_plugins.json")).ok().and_then(|s| J::parse(&s).ok());
    let names = file.as_ref().and_then(|j| j.get("values")).and_then(J::arr).unwrap_or_default();
    let mut off = Vec::new();
    for (plugin, class) in Plugin::ALL {
        if names.iter().any(|n| n.str() == Some(class)) {
            log::info!("Skipping disabled plugin: {class}");
            off.push(plugin);
        }
    }
    *DISABLED.write().unwrap_or_else(|e| e.into_inner()) = off;
    let mut off = Vec::new();
    for other in crate::api::all() {
        let class = other.plugin.class;
        if names.iter().any(|n| n.str() == Some(class)) {
            log::info!("Skipping disabled plugin: {class}");
            off.push(other.plugin.uid);
        }
    }
    *DISABLED_OTHERS.write().unwrap_or_else(|e| e.into_inner()) = off;
}

pub fn loaded(key: &str) -> bool {
    if crate::api::all().iter().any(|e| e.plugin.uid == key) {
        return !DISABLED_OTHERS.read().unwrap_or_else(|e| e.into_inner()).contains(&key);
    }
    !DISABLED.read().unwrap_or_else(|e| e.into_inner()).contains(&Plugin::of(key))
}

/// The options of the plugins that are loaded.
pub fn rows() -> impl Iterator<Item = &'static Row> {
    crate::api::all().into_iter().map(|e| &e.row).chain(ROWS).filter(|r| loaded(r.key))
}

pub fn entries() -> Vec<Entry> {
    let make = |r: &Row| {
        let (default, kind) = match r.default {
            On => (J::Bool(true), EntryKind::Bool),
            Off => (J::Bool(false), EntryKind::Bool),
            E(names, d) => (J::s(d), EntryKind::Enum(names)),
            I(d, min, max, slider) => (J::int(d), EntryKind::Int { min, max, slider }),
        };
        Entry { id: id(r.key), default, kind, synced: None }
    };
    rows().map(make).collect()
}

/// Every provider given to the priority store with its default priority: the tooltip
/// ones, the server data ones and the storage extensions.
pub fn priorities() -> Vec<(Id, i32)> {
    let extra = [
        ("minecraft:item_storage.default", 9999),
        ("minecraft:fluid_storage.default", 9999),
        ("minecraft:energy_storage.default", 9999),
        ("minecraft:campfire", 0),
    ];
    let mut out: Vec<(Id, i32)> = Vec::new();
    for (key, v) in client::all().map(|p| (p.uid, p.priority)).chain(extra.into_iter().filter(|r| loaded(r.0))) {
        let key = id(key);
        if !out.iter().any(|o| o.0 == key) {
            out.push((key, v));
        }
    }
    out
}
