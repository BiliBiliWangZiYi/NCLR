//! Slice 2: Paleolithic stone tools, fiber/cord, wooden-tool ban, and bare-hand log restriction.

use crate::lang::tr;
use crate::trees::growth::{SMALL, YOUNG};
use std::sync::OnceLock;

use mod_api::{
    BlockDropsEvent, BreakBlockEvent, Flow, Hand, Host, HostSide, Item, ItemDrop, ItemKey,
    ItemStack, ItemsEvent, LevelHost, LivingRef, PlayerHarvestCheckEvent, PrepareItemCraftEvent,
    Registrar, ServerHost, Tag,
};

pub const PLANT_FIBER_ID: &str = "civilization:plant_fiber";
pub const FIBER_CORD_ID: &str = "civilization:fiber_cord";

pub(crate) const DISABLED_WOODEN_TOOL_RECIPES: &[&str] = &[
    "wooden_pickaxe",
    "wooden_axe",
    "wooden_shovel",
    "wooden_hoe",
    "wooden_sword",
    "wooden_spear",
];

pub(crate) const FIBER_GRASS_BLOCKS: &[&str] = &[
    "minecraft:short_grass",
    "minecraft:tall_grass",
    "minecraft:fern",
    "minecraft:large_fern",
    "minecraft:bush",
    "minecraft:short_dry_grass",
    "minecraft:tall_dry_grass",
];

pub(crate) const FLAKE_IDS: &[&str] = &[
    "civilization:flint_flake",
    "civilization:obsidian_flake",
    "civilization:basalt_flake",
    "civilization:limestone_flake",
];

pub(crate) const KNIFE_IDS: &[&str] = &["civilization:flint_knife", "civilization:obsidian_knife"];

const KNOWN_AXE_IDS: &[&str] = &[
    "civilization:flint_crude_axe",
    "civilization:obsidian_crude_axe",
    "civilization:basalt_crude_axe",
    "minecraft:wooden_axe",
    "minecraft:copper_axe",
    "minecraft:stone_axe",
    "minecraft:iron_axe",
    "minecraft:golden_axe",
    "minecraft:diamond_axe",
    "minecraft:netherite_axe",
];

struct ToolKeys {
    air: ItemKey,
    fiber: ItemKey,
    stick: ItemKey,
    wood: ItemKey,
    flakes: Vec<ItemKey>,
    knives: Vec<ItemKey>,
    axes: Vec<ItemKey>,
}

static TOOL_KEYS: OnceLock<ToolKeys> = OnceLock::new();

#[derive(Clone, Copy)]
struct ToolSpec {
    id: &'static str,
    template: &'static str,
    max_damage: i32,
    /// Main-hand bonus before the shared Paleolithic damage multiplier.
    attack_damage: f64,
    attack_speed: f64,
    /// Optional `#minecraft:mineable/axe` mining speed.
    axe_speed: Option<f64>,
    /// Optional cutting speed on leaves/grass/cobweb.
    cutting_speed: Option<f64>,
}

pub(crate) fn weapon_damage(damage: f64) -> f64 {
    damage * 4.0 / 5.0
}

fn melee_bonus(spec: &ToolSpec) -> f64 {
    // Scale the whole hit, including the player's base point. An unsharpened
    // digging stick still deals bare-hand damage.
    (weapon_damage(1.0 + spec.attack_damage) - 1.0).max(0.0)
}

pub(crate) fn tool_durability(id: &str) -> u32 {
    TOOL_SPECS
        .iter()
        .find(|s| s.id == id)
        .expect("registered cutting tool")
        .max_damage as u32
}

const TOOL_SPECS: &[ToolSpec] = &[
    ToolSpec {
        id: crate::forage::STICK,
        template: "minecraft:stick",
        max_damage: 24,
        attack_damage: 0.,
        attack_speed: -2.4,
        axe_speed: None,
        cutting_speed: None,
    },
    ToolSpec {
        id: crate::forage::HARD,
        template: "minecraft:stick",
        max_damage: 48,
        attack_damage: 2.,
        attack_speed: -2.4,
        axe_speed: None,
        cutting_speed: None,
    },
    // Bare flakes (usable directly without handle or cord).
    ToolSpec {
        id: "civilization:flint_flake",
        template: "minecraft:flint",
        max_damage: 16,
        attack_damage: 1.0,
        attack_speed: -1.8,
        axe_speed: None,
        cutting_speed: Some(2.0),
    },
    ToolSpec {
        id: "civilization:obsidian_flake",
        template: "minecraft:flint",
        max_damage: 10,
        attack_damage: 1.5,
        attack_speed: -1.6,
        axe_speed: None,
        cutting_speed: Some(2.4),
    },
    ToolSpec {
        id: "civilization:basalt_flake",
        template: "minecraft:flint",
        max_damage: 24,
        attack_damage: 1.0,
        attack_speed: -2.0,
        axe_speed: None,
        cutting_speed: Some(1.6),
    },
    ToolSpec {
        id: "civilization:limestone_flake",
        template: "minecraft:flint",
        max_damage: 8,
        attack_damage: 0.5,
        attack_speed: -2.0,
        axe_speed: None,
        cutting_speed: Some(1.4),
    },
    // Hafted knives (head + stick + fiber_cord).
    ToolSpec {
        id: "civilization:flint_knife",
        template: "minecraft:wooden_sword",
        max_damage: 36,
        attack_damage: 2.5,
        attack_speed: -2.0,
        axe_speed: None,
        cutting_speed: Some(3.0),
    },
    ToolSpec {
        id: "civilization:obsidian_knife",
        template: "minecraft:wooden_sword",
        max_damage: 24,
        attack_damage: 3.5,
        attack_speed: -1.9,
        axe_speed: None,
        cutting_speed: Some(3.5),
    },
    // Hafted spears (head + stick + fiber_cord).
    ToolSpec {
        id: crate::wildlife::hunt::HARPOON,
        template: "minecraft:wooden_sword",
        max_damage: 48,
        attack_damage: 3.0,
        attack_speed: -2.6,
        axe_speed: None,
        cutting_speed: None,
    },
    ToolSpec {
        id: "civilization:flint_spear",
        template: "minecraft:wooden_sword",
        max_damage: 40,
        attack_damage: 4.0,
        attack_speed: -2.6,
        axe_speed: None,
        cutting_speed: None,
    },
    ToolSpec {
        id: "civilization:obsidian_spear",
        template: "minecraft:wooden_sword",
        max_damage: 28,
        attack_damage: 5.0,
        attack_speed: -2.5,
        axe_speed: None,
        cutting_speed: None,
    },
    // Crude knapped axes cut small trees and process loose logs.
    ToolSpec {
        id: "civilization:flint_crude_axe",
        template: "minecraft:wooden_axe",
        max_damage: 32,
        attack_damage: 3.5,
        attack_speed: -3.2,
        axe_speed: Some(2.2),
        cutting_speed: None,
    },
    ToolSpec {
        id: "civilization:obsidian_crude_axe",
        template: "minecraft:wooden_axe",
        max_damage: 18,
        attack_damage: 4.0,
        attack_speed: -3.1,
        axe_speed: Some(2.5),
        cutting_speed: None,
    },
    ToolSpec {
        id: "civilization:basalt_crude_axe",
        template: "minecraft:wooden_axe",
        max_damage: 48,
        attack_damage: 3.5,
        attack_speed: -3.3,
        axe_speed: Some(2.0),
        cutting_speed: None,
    },
];

const SIMPLE_HEAD_IDS: &[&str] = &[
    "civilization:flint_blade",
    "civilization:obsidian_blade",
    "civilization:flint_spearhead",
    "civilization:obsidian_spearhead",
    "civilization:flint_axe_head",
    "civilization:obsidian_axe_head",
    "civilization:basalt_axe_head",
];

fn tag_f64(value: f64) -> Tag {
    Tag::Double(value.to_bits())
}

fn build_tool_component(spec: &ToolSpec) -> Option<Tag> {
    let mut rules = Vec::new();
    if let Some(speed) = spec.axe_speed {
        rules.push(Tag::compound([
            ("blocks", Tag::String("#minecraft:mineable/axe".into())),
            ("correct_for_drops", Tag::Byte(1)),
            ("speed", Tag::Float((speed as f32).to_bits())),
        ]));
    }
    if let Some(speed) = spec.cutting_speed {
        rules.push(Tag::compound([
            ("blocks", Tag::String("minecraft:cobweb".into())),
            ("correct_for_drops", Tag::Byte(1)),
            ("speed", Tag::Float(((speed * 2.0) as f32).to_bits())),
        ]));
        rules.push(Tag::compound([
            ("blocks", Tag::String("#minecraft:leaves".into())),
            ("correct_for_drops", Tag::Byte(1)),
            ("speed", Tag::Float((speed as f32).to_bits())),
        ]));
        rules.push(Tag::compound([
            ("blocks", Tag::String("#minecraft:sword_efficient".into())),
            ("correct_for_drops", Tag::Byte(1)),
            ("speed", Tag::Float((speed as f32).to_bits())),
        ]));
    }
    if matches!(spec.id, crate::forage::STICK | crate::forage::HARD) {
        let speed: f32 = if spec.id == crate::forage::HARD {
            6.0
        } else {
            5.0
        };
        for block in [
            "civilization:wild_yam_plant",
            "civilization:wild_taro_plant",
            "civilization:river_clam_bed",
            "civilization:cattail_stem",
        ] {
            rules.push(Tag::compound([
                ("blocks", Tag::String(block.into())),
                ("correct_for_drops", Tag::Byte(1)),
                ("speed", Tag::Float(speed.to_bits())),
            ]));
        }
    }
    if rules.is_empty() {
        return None;
    }
    Some(Tag::compound([
        ("rules", Tag::List(rules)),
        ("damage_per_block", Tag::Int(1)),
    ]))
}

fn build_attr_modifiers(spec: &ToolSpec) -> Tag {
    Tag::List(vec![
        Tag::compound([
            ("type", Tag::String("minecraft:attack_damage".into())),
            ("id", Tag::String("minecraft:base_attack_damage".into())),
            ("amount", tag_f64(melee_bonus(spec))),
            ("operation", Tag::String("add_value".into())),
            ("slot", Tag::String("mainhand".into())),
        ]),
        Tag::compound([
            ("type", Tag::String("minecraft:attack_speed".into())),
            ("id", Tag::String("minecraft:base_attack_speed".into())),
            ("amount", tag_f64(spec.attack_speed)),
            ("operation", Tag::String("add_value".into())),
            ("slot", Tag::String("mainhand".into())),
        ]),
    ])
}

#[test]
fn melee_balances_the_displayed_hit_including_base_damage() {
    let damage = |id: &str| {
        let spec = TOOL_SPECS.iter().find(|s| s.id == id).unwrap();
        1.0 + melee_bonus(spec)
    };
    assert_eq!(damage(crate::forage::STICK), 1.0);
    assert_eq!(damage(crate::forage::HARD), 2.4);
    for (name, expected) in [
        ("limestone_flake", 1.2),
        ("flint_flake", 1.6),
        ("basalt_flake", 1.6),
        ("obsidian_flake", 2.0),
        ("flint_knife", 2.8),
        ("obsidian_knife", 3.6),
        ("flint_crude_axe", 3.6),
        ("basalt_crude_axe", 3.6),
        ("obsidian_crude_axe", 4.0),
        ("bone_harpoon", 3.2),
        ("flint_spear", 4.0),
        ("obsidian_spear", 4.8),
    ] {
        assert_eq!(damage(&format!("civilization:{name}")), expected, "{name}");
    }
}

pub fn declare_items(event: &mut ItemsEvent<'_>) {
    // Fiber and cord.
    let mut fiber = Item::new(PLANT_FIBER_ID, "minecraft:wheat_seeds");
    fiber.max_stack_size = Some(64);
    event.items.push(fiber);

    let mut cord = Item::new(FIBER_CORD_ID, "minecraft:string");
    cord.max_stack_size = Some(64);
    event.items.push(cord);

    // Knapped heads that require hafting.
    for id in SIMPLE_HEAD_IDS {
        let mut head = Item::new(*id, "minecraft:flint");
        head.max_stack_size = Some(16);
        event.items.push(head);
    }

    // Usable flakes and assembled tools.
    for spec in TOOL_SPECS {
        let mut item = Item::new(spec.id, spec.template);
        item.max_stack_size = Some(1);
        item.components.push((
            "minecraft:max_damage".to_owned(),
            Some(Tag::Int(spec.max_damage)),
        ));
        item.components
            .push(("minecraft:damage".to_owned(), Some(Tag::Int(0))));
        item.components.push((
            "minecraft:attribute_modifiers".to_owned(),
            Some(build_attr_modifiers(spec)),
        ));
        // Strip wooden-tool furnace fuel so flint/obsidian tools don't burn like wood.
        item.components
            .push(("minecraft:cooking_fuel".to_owned(), None));
        if let Some(tool) = build_tool_component(spec) {
            item.components
                .push(("minecraft:tool".to_owned(), Some(tool)));
        }
        event.items.push(item);
    }
}

pub fn register(r: &mut dyn Registrar) {
    let air = r.item_key("minecraft:air");
    let fiber = r.item_key(PLANT_FIBER_ID);
    let stick = r.item_key("minecraft:stick");
    let _ = r.item_key(FIBER_CORD_ID);
    let flakes = FLAKE_IDS.iter().map(|id| r.item_key(id)).collect();
    let knives = KNIFE_IDS.iter().map(|id| r.item_key(id)).collect();
    let axes = KNOWN_AXE_IDS.iter().map(|id| r.item_key(id)).collect();
    let _ = TOOL_KEYS.set(ToolKeys {
        air,
        fiber,
        stick,
        wood: r.item_key("civilization:firewood"),
        flakes,
        knives,
        axes,
    });
}

pub fn on_prepare_item_craft(
    host: &mut dyn ServerHost,
    event: &mut PrepareItemCraftEvent<'_>,
) -> Option<ItemStack> {
    let bare = event.name.strip_prefix("minecraft:").unwrap_or(event.name);
    let cooking_station = matches!(bare, "campfire" | "soul_campfire" | "furnace" | "smoker");
    let torch = matches!(bare, "torch" | "soul_torch");
    let rod = bare == "fishing_rod";
    if !torch && !cooking_station && !rod && !DISABLED_WOODEN_TOOL_RECIPES.contains(&bare) {
        return None;
    }

    if let Some(player) = host.player(event.player)
        && !crate::knapping::is_player_knapping(player.uuid())
    {
        let _ = player.action_bar(
            host,
            tr(if torch {
                "action.civilization.craft_torch"
            } else if rod {
                "action.civilization.fish.vanilla"
            } else if cooking_station {
                "action.civilization.craft_hearth"
            } else {
                "action.civilization.wooden_tools"
            }),
        );
    }
    let keys = TOOL_KEYS.get()?;
    Some(ItemStack::of(keys.air))
}

fn is_valid_axe(host: &dyn Host, stack: Option<&ItemStack>) -> bool {
    let Some(stack) = stack else {
        return false;
    };
    let id = stack.item().id(host);
    id.ends_with("_crude_axe") || id.ends_with("_axe")
}

fn is_known_axe_key(key: ItemKey) -> bool {
    TOOL_KEYS.get().is_some_and(|keys| keys.axes.contains(&key))
}

/// Without an axe, logs break slowly (vanilla wrong-tool speed: ~10s) and yield nothing.
pub fn on_player_harvest_check(mut host: HostSide<'_>, event: &mut PlayerHarvestCheckEvent) {
    match host.reborrow() {
        HostSide::Server(server) => {
            let Some(player) = server.players().acting_player() else {
                return;
            };
            if player.is_creative(server).unwrap_or(false) {
                return;
            }
            let Some(level) = player.level(server) else {
                return;
            };
            let Some(state) = level.block_state(server, event.pos) else {
                return;
            };
            if !server
                .block_in_tag(state.block(), "minecraft:logs")
                .unwrap_or(false)
            {
                return;
            }
            let held = LivingRef::new(player.entity()).hand_item(server, Hand::Main);
            if !is_valid_axe(server, held.as_ref()) {
                event.can_harvest = false;
            }
        }
        HostSide::Client(client) => {
            let Some(player) = client.local_player() else {
                return;
            };
            if player.is_creative(client).unwrap_or(false) {
                return;
            }
            let Some(level) = client.client_session().client_level() else {
                return;
            };
            let Some(state) = level.block_state(client, event.pos) else {
                return;
            };
            if !client
                .block_in_tag(state.block(), "minecraft:logs")
                .unwrap_or(false)
            {
                return;
            }
            let held = LivingRef::new(player.entity()).hand_item(client, Hand::Main);
            if !is_valid_axe(client, held.as_ref()) {
                event.can_harvest = false;
            }
        }
    }
}

/// Allow the log to actually break (never snap back); show one brief hint if not knapping.
pub fn on_break_block(host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
    let Some(player) = host.players().acting_player() else {
        return Flow::Continue;
    };
    if player.is_creative(host).unwrap_or(false) {
        return Flow::Continue;
    }
    if event.state.block().id(host) == SMALL {
        let held = LivingRef::new(player.entity()).hand_item(host, Hand::Main);
        if !held.is_some_and(|t| is_known_axe_key(t.item())) {
            let _ = player.action_bar(host, tr("action.civilization.small_tree"));
            return Flow::Cancel;
        }
        return Flow::Continue;
    }
    if !host
        .block_in_tag(event.state.block(), "minecraft:logs")
        .unwrap_or(false)
    {
        return Flow::Continue;
    }
    let held = LivingRef::new(player.entity()).hand_item(host, Hand::Main);
    if !is_valid_axe(host, held.as_ref()) && !crate::knapping::is_player_knapping(player.uuid()) {
        let _ = player.action_bar(host, tr("action.civilization.log_broken"));
    }
    Flow::Continue
}

pub fn on_block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    // Strip all drops if a player broke a log without an axe.
    if event.breaker.is_some()
        && level
            .block_in_tag(event.state.block(), "minecraft:logs")
            .unwrap_or(false)
    {
        let used_axe = event.tool.is_some_and(|t| is_known_axe_key(t.item()));
        if !used_axe {
            event.drops.clear();
            event.experience = 0;
            return;
        }
    }

    let Some(keys) = TOOL_KEYS.get() else {
        return;
    };
    let block_name = level.state_block(event.state).unwrap_or_default();
    if matches!(block_name, YOUNG | SMALL) {
        // Only the segment cut by the player pays out. Support changes, including
        // the other segments disappearing, have no breaker and yield nothing.
        event.drops.clear();
        event.experience = 0;
        if event.breaker.is_some() {
            let count = if block_name == YOUNG {
                1
            } else if event.tool.is_some_and(|t| is_known_axe_key(t.item())) {
                2
            } else {
                return;
            };
            add_drop(event, keys.wood, count);
        }
        return;
    }
    let is_fiber_grass = FIBER_GRASS_BLOCKS.contains(&block_name);
    let is_leaves = level
        .block_in_tag(event.state.block(), "minecraft:leaves")
        .unwrap_or(false);

    let kind = if is_leaves && crate::trees::early_decay(level, event) {
        DropSource::Felling
    } else {
        event
            .tool
            .map(|tool| drop_source(keys, tool))
            .unwrap_or(DropSource::Other)
    };
    let cutting = !matches!(kind, DropSource::Other);
    if is_leaves && cutting {
        // A flake must not turn a vanilla stick roll into firewood.
        // Leave saplings, fruit and the rest of the loot table alone.
        event
            .drops
            .retain(|drop| !matches_leaf_wood(drop.stack.item(), keys));
    } else if is_leaves
        || matches!(
            block_name,
            "minecraft:dead_bush" | "minecraft:bamboo" | "minecraft:bamboo_sapling"
        )
    {
        for drop in event.drops.iter_mut() {
            if drop.stack.item() == keys.stick {
                drop.stack = ItemStack::new(keys.wood, drop.stack.count()).unwrap();
            }
        }
    }
    if !cutting || (!is_fiber_grass && !is_leaves) {
        return;
    }
    let (item, count) = if is_leaves {
        let count = roll_leaves([event.pos.x, event.pos.y, event.pos.z], kind);
        if count == 0 {
            return;
        }
        (keys.wood, count)
    } else {
        let base = if matches!(kind, DropSource::Knife) {
            2
        } else {
            1
        };
        (
            keys.fiber,
            base + (event.pos.x ^ event.pos.z).unsigned_abs() % 2,
        )
    };
    add_drop(event, item, count);
}

fn add_drop(event: &mut BlockDropsEvent<'_>, item: ItemKey, count: u32) {
    let drop_pos = [
        f64::from(event.pos.x) + 0.5,
        f64::from(event.pos.y) + 0.35,
        f64::from(event.pos.z) + 0.5,
    ];

    if let Some(stack) = ItemStack::new(item, count) {
        let mut drop = ItemDrop::new(stack, drop_pos, [0.0, 0.14, 0.0], 10);
        drop.thrower = event.breaker;
        event.drops.push(drop);
    }
}

fn matches_leaf_wood(key: ItemKey, keys: &ToolKeys) -> bool {
    key == keys.stick || key == keys.wood
}
fn roll_leaves(pos: [i32; 3], source: DropSource) -> u32 {
    use std::hash::{BuildHasher, RandomState};
    leaf_yield(RandomState::new().hash_one(pos), source)
}

// The animated canopy rolls Block.getDrops without firing a break event.
pub(crate) fn apply_canopy_drops(pos: [i32; 3], loot: &mut Vec<ItemStack>) {
    let Some(keys) = TOOL_KEYS.get() else { return };
    loot.retain(|stack| !matches_leaf_wood(stack.item(), keys));
    if roll_leaves(pos, DropSource::Felling) > 0 {
        loot.push(ItemStack::of(keys.wood));
    }
}

fn leaf_yield(roll: u64, source: DropSource) -> u32 {
    match source {
        DropSource::Knife => 1 + (roll & 1) as u32,
        DropSource::Felling => (roll & 1) as u32,
        DropSource::Flake | DropSource::Other => 0,
    }
}

#[test]
fn flakes_never_yield_leaf_wood_and_felling_is_distinct_from_pruning() {
    for roll in 0..256 {
        assert_eq!(leaf_yield(roll, DropSource::Flake), 0);
        assert_eq!(leaf_yield(roll, DropSource::Felling), (roll % 2) as u32);
        assert_eq!(leaf_yield(roll, DropSource::Knife), 1 + (roll % 2) as u32);
    }
}

enum DropSource {
    Flake,
    Knife,
    Felling,
    Other,
}

fn drop_source(keys: &ToolKeys, tool: &ItemStack) -> DropSource {
    let key = tool.item();
    if keys.knives.contains(&key) {
        return DropSource::Knife;
    }
    if keys.flakes.contains(&key) {
        return DropSource::Flake;
    }
    DropSource::Other
}
