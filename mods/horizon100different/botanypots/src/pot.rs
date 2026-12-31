//! The botany pot's glue: its block entity Part, the block's container and click
//! Part, the menu and its readout, the growth tick, the harvest and the
//! `/botanypots info` readout.
//!
//! Every rule lives in [`crate::runtime`] (the retired `.hnmod`'s `runtime.rs`,
//! byte-identical); this file reads the game, calls it and writes the result
//! back. Its tests pin what it *declares* (two slots and the menu, no hopper
//! face), that the saved compound reads back, and the exact readout line.

use mod_api::{
    BlockClick, BlockEntityEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTickReply, BlockEntityTicksEvent, BlockEntityTypeKey, BlockPart, ClientHost,
    ComponentId, Compound, Direction, Host, HostTransaction, Identifier, InteractionResult,
    ItemKey, ItemPlace, ItemResource, ItemStack, LevelRef, LevelSide, ModContainer, RandomSource,
    Registrar, Screen, ScreenDrawEvent, ScreenEvent, ScreenSlot, ServerHost, Tag, UseItemOnEvent,
    UseWithoutItemEvent,
};

use crate::runtime::{
    BASIC_SLOT_COUNT, BONE_MEAL_COOLDOWN, BONE_MEAL_MAX, BONE_MEAL_MIN, Crop, Growth, Held,
    SEED_SLOT, SLOT_COUNT, SOIL_SLOT, STORAGE_FIRST, TOOL_SLOT, ToolDamage, bone_meal_step,
    crop_for_seed, harvest_table, is_hopper_pot, is_pot, is_waxed_pot, plan_insert,
    required_growth_ticks_with_tool, roll_count, soil_growth_modifier, storage_slots,
    tool_damage_step, tool_growth_modifier, tops_up_produce, total_yield,
};
use crate::runtime::{HeldUse, PotInteraction, pot_interaction};

/// The one basic pot this port registers.
pub(crate) const POT: &str = "botanypots:terracotta_botany_pot";

/// The hopper pot: the same pot with twelve storage slots, an auto-harvest and a
/// downward export.
pub(crate) const HOPPER_POT: &str = "botanypots:terracotta_hopper_botany_pot";

/// The waxed pot: the basic pot that never grows (`PotType.WAXED`).
pub(crate) const WAXED_POT: &str = "botanypots:terracotta_waxed_botany_pot";

/// The sixteen coloured terracotta pots' block paths in this mod's namespace,
/// in the jar's dye order. They are basic pots: the same block entity type, the
/// same two-slot container and menu, the same growth, bone meal and harvest.
const COLOURED_POT_PATHS: [&str; 16] = [
    "white_terracotta_botany_pot",
    "orange_terracotta_botany_pot",
    "magenta_terracotta_botany_pot",
    "light_blue_terracotta_botany_pot",
    "yellow_terracotta_botany_pot",
    "lime_terracotta_botany_pot",
    "pink_terracotta_botany_pot",
    "gray_terracotta_botany_pot",
    "light_gray_terracotta_botany_pot",
    "cyan_terracotta_botany_pot",
    "purple_terracotta_botany_pot",
    "blue_terracotta_botany_pot",
    "brown_terracotta_botany_pot",
    "green_terracotta_botany_pot",
    "red_terracotta_botany_pot",
    "black_terracotta_botany_pot",
];

/// The coloured pots' full block ids, in the same order.
pub(crate) fn coloured_pots() -> impl Iterator<Item = String> {
    COLOURED_POT_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen glazed terracotta pots' block paths in this mod's namespace, in
/// the jar's dye order. They are basic pots like the coloured ones: the same
/// block entity type, the same two-slot container and menu, the same growth,
/// bone meal and harvest.
const GLAZED_POT_PATHS: [&str; 16] = [
    "white_glazed_terracotta_botany_pot",
    "orange_glazed_terracotta_botany_pot",
    "magenta_glazed_terracotta_botany_pot",
    "light_blue_glazed_terracotta_botany_pot",
    "yellow_glazed_terracotta_botany_pot",
    "lime_glazed_terracotta_botany_pot",
    "pink_glazed_terracotta_botany_pot",
    "gray_glazed_terracotta_botany_pot",
    "light_gray_glazed_terracotta_botany_pot",
    "cyan_glazed_terracotta_botany_pot",
    "purple_glazed_terracotta_botany_pot",
    "blue_glazed_terracotta_botany_pot",
    "brown_glazed_terracotta_botany_pot",
    "green_glazed_terracotta_botany_pot",
    "red_glazed_terracotta_botany_pot",
    "black_glazed_terracotta_botany_pot",
];

/// The glazed pots' full block ids, in the same order.
pub(crate) fn glazed_pots() -> impl Iterator<Item = String> {
    GLAZED_POT_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen concrete pots' block paths in this mod's namespace, in the jar's
/// dye order. They are basic pots like the coloured and glazed ones: the same
/// block entity type, the same two-slot container and menu, the same growth,
/// bone meal and harvest.
const CONCRETE_POT_PATHS: [&str; 16] = [
    "white_concrete_botany_pot",
    "orange_concrete_botany_pot",
    "magenta_concrete_botany_pot",
    "light_blue_concrete_botany_pot",
    "yellow_concrete_botany_pot",
    "lime_concrete_botany_pot",
    "pink_concrete_botany_pot",
    "gray_concrete_botany_pot",
    "light_gray_concrete_botany_pot",
    "cyan_concrete_botany_pot",
    "purple_concrete_botany_pot",
    "blue_concrete_botany_pot",
    "brown_concrete_botany_pot",
    "green_concrete_botany_pot",
    "red_concrete_botany_pot",
    "black_concrete_botany_pot",
];

/// The concrete pots' full block ids, in the same order.
pub(crate) fn concrete_pots() -> impl Iterator<Item = String> {
    CONCRETE_POT_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen glazed terracotta hopper pots' block paths in this mod's
/// namespace, in the jar's dye order. They are hopper pots like the terracotta
/// one: the same block entity type, the fifteen-slot container and menu, the
/// self-harvest into storage and the downward export.
const GLAZED_HOPPER_PATHS: [&str; 16] = [
    "white_glazed_terracotta_hopper_botany_pot",
    "orange_glazed_terracotta_hopper_botany_pot",
    "magenta_glazed_terracotta_hopper_botany_pot",
    "light_blue_glazed_terracotta_hopper_botany_pot",
    "yellow_glazed_terracotta_hopper_botany_pot",
    "lime_glazed_terracotta_hopper_botany_pot",
    "pink_glazed_terracotta_hopper_botany_pot",
    "gray_glazed_terracotta_hopper_botany_pot",
    "light_gray_glazed_terracotta_hopper_botany_pot",
    "cyan_glazed_terracotta_hopper_botany_pot",
    "purple_glazed_terracotta_hopper_botany_pot",
    "blue_glazed_terracotta_hopper_botany_pot",
    "brown_glazed_terracotta_hopper_botany_pot",
    "green_glazed_terracotta_hopper_botany_pot",
    "red_glazed_terracotta_hopper_botany_pot",
    "black_glazed_terracotta_hopper_botany_pot",
];

/// The glazed hopper pots' full block ids, in the same order.
pub(crate) fn glazed_hopper_pots() -> impl Iterator<Item = String> {
    GLAZED_HOPPER_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen concrete hopper pots' block paths in this mod's namespace, in
/// the jar's dye order. They are hopper pots like the glazed and terracotta
/// ones: the same block entity type, the fifteen-slot container and menu, the
/// self-harvest into storage and the downward export.
const CONCRETE_HOPPER_PATHS: [&str; 16] = [
    "white_concrete_hopper_botany_pot",
    "orange_concrete_hopper_botany_pot",
    "magenta_concrete_hopper_botany_pot",
    "light_blue_concrete_hopper_botany_pot",
    "yellow_concrete_hopper_botany_pot",
    "lime_concrete_hopper_botany_pot",
    "pink_concrete_hopper_botany_pot",
    "gray_concrete_hopper_botany_pot",
    "light_gray_concrete_hopper_botany_pot",
    "cyan_concrete_hopper_botany_pot",
    "purple_concrete_hopper_botany_pot",
    "blue_concrete_hopper_botany_pot",
    "brown_concrete_hopper_botany_pot",
    "green_concrete_hopper_botany_pot",
    "red_concrete_hopper_botany_pot",
    "black_concrete_hopper_botany_pot",
];

/// The concrete hopper pots' full block ids, in the same order.
pub(crate) fn concrete_hopper_pots() -> impl Iterator<Item = String> {
    CONCRETE_HOPPER_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen concrete waxed pots' block paths in this mod's namespace, in the
/// jar's dye order. They are waxed pots like the terracotta one: the same block
/// entity type, the same two-slot container and menu, and a tick that never
/// grows.
const CONCRETE_WAXED_PATHS: [&str; 16] = [
    "white_concrete_waxed_botany_pot",
    "orange_concrete_waxed_botany_pot",
    "magenta_concrete_waxed_botany_pot",
    "light_blue_concrete_waxed_botany_pot",
    "yellow_concrete_waxed_botany_pot",
    "lime_concrete_waxed_botany_pot",
    "pink_concrete_waxed_botany_pot",
    "gray_concrete_waxed_botany_pot",
    "light_gray_concrete_waxed_botany_pot",
    "cyan_concrete_waxed_botany_pot",
    "purple_concrete_waxed_botany_pot",
    "blue_concrete_waxed_botany_pot",
    "brown_concrete_waxed_botany_pot",
    "green_concrete_waxed_botany_pot",
    "red_concrete_waxed_botany_pot",
    "black_concrete_waxed_botany_pot",
];

/// The concrete waxed pots' full block ids, in the same order.
pub(crate) fn concrete_waxed_pots() -> impl Iterator<Item = String> {
    CONCRETE_WAXED_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen coloured terracotta hopper pots' block paths in this mod's
/// namespace, in the jar's dye order. They are hopper pots like the terracotta
/// one: the same block entity type, the fifteen-slot container and menu, the
/// self-harvest into storage and the downward export.
const COLOURED_HOPPER_PATHS: [&str; 16] = [
    "white_terracotta_hopper_botany_pot",
    "orange_terracotta_hopper_botany_pot",
    "magenta_terracotta_hopper_botany_pot",
    "light_blue_terracotta_hopper_botany_pot",
    "yellow_terracotta_hopper_botany_pot",
    "lime_terracotta_hopper_botany_pot",
    "pink_terracotta_hopper_botany_pot",
    "gray_terracotta_hopper_botany_pot",
    "light_gray_terracotta_hopper_botany_pot",
    "cyan_terracotta_hopper_botany_pot",
    "purple_terracotta_hopper_botany_pot",
    "blue_terracotta_hopper_botany_pot",
    "brown_terracotta_hopper_botany_pot",
    "green_terracotta_hopper_botany_pot",
    "red_terracotta_hopper_botany_pot",
    "black_terracotta_hopper_botany_pot",
];

/// The coloured hopper pots' full block ids, in the same order.
pub(crate) fn coloured_hopper_pots() -> impl Iterator<Item = String> {
    COLOURED_HOPPER_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen coloured terracotta waxed pots' block paths in this mod's
/// namespace, in the jar's dye order. They are waxed pots like the terracotta
/// one: the same block entity type, the same two-slot container and menu, and a
/// tick that never grows.
const COLOURED_WAXED_PATHS: [&str; 16] = [
    "white_terracotta_waxed_botany_pot",
    "orange_terracotta_waxed_botany_pot",
    "magenta_terracotta_waxed_botany_pot",
    "light_blue_terracotta_waxed_botany_pot",
    "yellow_terracotta_waxed_botany_pot",
    "lime_terracotta_waxed_botany_pot",
    "pink_terracotta_waxed_botany_pot",
    "gray_terracotta_waxed_botany_pot",
    "light_gray_terracotta_waxed_botany_pot",
    "cyan_terracotta_waxed_botany_pot",
    "purple_terracotta_waxed_botany_pot",
    "blue_terracotta_waxed_botany_pot",
    "brown_terracotta_waxed_botany_pot",
    "green_terracotta_waxed_botany_pot",
    "red_terracotta_waxed_botany_pot",
    "black_terracotta_waxed_botany_pot",
];

/// The coloured waxed pots' full block ids, in the same order.
pub(crate) fn coloured_waxed_pots() -> impl Iterator<Item = String> {
    COLOURED_WAXED_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The sixteen glazed terracotta waxed pots' block paths in this mod's
/// namespace, in the jar's dye order. They are waxed pots like the coloured
/// terracotta ones: the same block entity type, the same two-slot container and
/// menu, and a tick that never grows.
const GLAZED_WAXED_PATHS: [&str; 16] = [
    "white_glazed_terracotta_waxed_botany_pot",
    "orange_glazed_terracotta_waxed_botany_pot",
    "magenta_glazed_terracotta_waxed_botany_pot",
    "light_blue_glazed_terracotta_waxed_botany_pot",
    "yellow_glazed_terracotta_waxed_botany_pot",
    "lime_glazed_terracotta_waxed_botany_pot",
    "pink_glazed_terracotta_waxed_botany_pot",
    "gray_glazed_terracotta_waxed_botany_pot",
    "light_gray_glazed_terracotta_waxed_botany_pot",
    "cyan_glazed_terracotta_waxed_botany_pot",
    "purple_glazed_terracotta_waxed_botany_pot",
    "blue_glazed_terracotta_waxed_botany_pot",
    "brown_glazed_terracotta_waxed_botany_pot",
    "green_glazed_terracotta_waxed_botany_pot",
    "red_glazed_terracotta_waxed_botany_pot",
    "black_glazed_terracotta_waxed_botany_pot",
];

/// The glazed waxed pots' full block ids, in the same order.
pub(crate) fn glazed_waxed_pots() -> impl Iterator<Item = String> {
    GLAZED_WAXED_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The twelve brick basic pots' block paths in this mod's namespace, in the
/// jar's alphabetical material order. They are basic pots like the coloured,
/// glazed and concrete ones: the same block entity type, the same two-slot
/// container and menu, the same growth, bone meal and harvest.
const BRICK_PATHS: [&str; 12] = [
    "bricks_botany_pot",
    "deepslate_bricks_botany_pot",
    "end_stone_bricks_botany_pot",
    "mossy_stone_bricks_botany_pot",
    "mud_bricks_botany_pot",
    "nether_bricks_botany_pot",
    "polished_blackstone_bricks_botany_pot",
    "prismarine_bricks_botany_pot",
    "quartz_bricks_botany_pot",
    "red_nether_bricks_botany_pot",
    "stone_bricks_botany_pot",
    "tuff_bricks_botany_pot",
];

/// The brick pots' full block ids, in the same order.
pub(crate) fn brick_pots() -> impl Iterator<Item = String> {
    BRICK_PATHS.iter().map(|path| format!("botanypots:{path}"))
}

/// The twelve brick hopper pots' block paths in this mod's namespace, in the
/// jar's alphabetical material order. They are hopper pots like the terracotta
/// one: the same block entity type, the fifteen-slot container and menu, the
/// self-harvest into storage and the downward export.
const BRICK_HOPPER_PATHS: [&str; 12] = [
    "bricks_hopper_botany_pot",
    "deepslate_bricks_hopper_botany_pot",
    "end_stone_bricks_hopper_botany_pot",
    "mossy_stone_bricks_hopper_botany_pot",
    "mud_bricks_hopper_botany_pot",
    "nether_bricks_hopper_botany_pot",
    "polished_blackstone_bricks_hopper_botany_pot",
    "prismarine_bricks_hopper_botany_pot",
    "quartz_bricks_hopper_botany_pot",
    "red_nether_bricks_hopper_botany_pot",
    "stone_bricks_hopper_botany_pot",
    "tuff_bricks_hopper_botany_pot",
];

/// The brick hopper pots' full block ids, in the same order.
pub(crate) fn brick_hopper_pots() -> impl Iterator<Item = String> {
    BRICK_HOPPER_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The twelve brick waxed pots' block paths in this mod's namespace, in the
/// jar's alphabetical material order. They are waxed pots like the coloured,
/// glazed and concrete waxed ones: the same block entity type, the same
/// two-slot container and menu, a tick that never grows.
const BRICK_WAXED_PATHS: [&str; 12] = [
    "bricks_waxed_botany_pot",
    "deepslate_bricks_waxed_botany_pot",
    "end_stone_bricks_waxed_botany_pot",
    "mossy_stone_bricks_waxed_botany_pot",
    "mud_bricks_waxed_botany_pot",
    "nether_bricks_waxed_botany_pot",
    "polished_blackstone_bricks_waxed_botany_pot",
    "prismarine_bricks_waxed_botany_pot",
    "quartz_bricks_waxed_botany_pot",
    "red_nether_bricks_waxed_botany_pot",
    "stone_bricks_waxed_botany_pot",
    "tuff_bricks_waxed_botany_pot",
];

/// The brick waxed pots' full block ids, in the same order.
pub(crate) fn brick_waxed_pots() -> impl Iterator<Item = String> {
    BRICK_WAXED_PATHS
        .iter()
        .map(|path| format!("botanypots:{path}"))
}

/// The block entity type's path, in this mod's namespace. Upstream gives every
/// pot one type (`BotanyPotBlockEntity.TYPE`), and the block decides the mode.
const POT_TYPE: &str = "terracotta_botany_pot";

/// The basic pot's menu, as the content declares it
/// (`data/botanypots/horizon/menu/basic_pot_menu.json`).
pub(crate) const MENU: &str = "botanypots:basic_pot_menu";

/// The hopper pot's menu, as the content declares it.
pub(crate) const HOPPER_MENU: &str = "botanypots:hopper_pot_menu";

/// The block entity's saved keys.
const KEY_GROWTH: &str = "growth";
const KEY_SOIL: &str = "soil";
const KEY_SEED: &str = "seed";
const KEY_BONE_MEAL: &str = "bone_meal";

/// The fertilizer item this slice knows (`data/.../fertilizer/bone_meal.json`).
const BONE_MEAL: &str = "minecraft:bone_meal";

/// The operator level `/botanypots info` requires. The readout names a pot's soil,
/// seed and growth at coordinates the caller chooses, so it is a gamemaster tool
/// (level 2), as `/data` is — not a player command.
pub(crate) const INFO_LEVEL: u8 = 2;

/// The refusal a source below [`INFO_LEVEL`] gets. It names no pot and no block.
pub(crate) const INFO_DENIED: &str =
    "botanypots info: operator permission is required to inspect a pot's state";

/// The answer for a position that holds no botany pot. It names no block: the
/// readout must not become a way to read the world at arbitrary coordinates.
pub(crate) const NOT_A_POT: &str = "not a botany pot";

/// Whether a command source at `level` may read a pot: an operator only, wherever
/// the pot is. A player's own level is their op level, so a de-opped player is
/// refused even for a pot in front of them — the readout is a diagnostic, and the
/// menu already shows a pot's growth to the player who opens it.
pub(crate) fn info_permitted(level: u8) -> bool {
    level >= INFO_LEVEL
}

/// The vanilla stack limit, used only when the item registry answers nothing for
/// a drop (a loot table's item is always registered, so this is a fallback).
const DEFAULT_STACK_LIMIT: u32 = 64;

// ---------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------

/// The block entity type declared for both pots, built in `Hooks::register`.
///
/// Upstream gives every pot one type (`BotanyPotBlockEntity.TYPE`); the block's
/// `PotType` decides whether the tick auto-harvests, so one type with both
/// blocks is the faithful shape.
pub(crate) fn declare(registrar: &mut dyn Registrar) -> BlockEntityTypeKey {
    let mut blocks = vec![POT_TYPE, HOPPER_TYPE, WAXED_TYPE];
    blocks.extend(COLOURED_POT_PATHS);
    blocks.extend(GLAZED_POT_PATHS);
    blocks.extend(CONCRETE_POT_PATHS);
    blocks.extend(GLAZED_HOPPER_PATHS);
    blocks.extend(CONCRETE_HOPPER_PATHS);
    blocks.extend(CONCRETE_WAXED_PATHS);
    blocks.extend(COLOURED_HOPPER_PATHS);
    blocks.extend(COLOURED_WAXED_PATHS);
    blocks.extend(GLAZED_WAXED_PATHS);
    blocks.extend(BRICK_PATHS);
    blocks.extend(BRICK_HOPPER_PATHS);
    blocks.extend(BRICK_WAXED_PATHS);
    registrar
        .block_entity_type(POT_TYPE)
        .blocks(&blocks)
        .build()
}

/// The hopper block's path, in this mod's namespace.
const HOPPER_TYPE: &str = "terracotta_hopper_botany_pot";

/// The waxed block's path, in this mod's namespace.
const WAXED_TYPE: &str = "terracotta_waxed_botany_pot";

/// The basic pot's container: two slots nothing reaches — soil 0, seed 1 — and
/// the pot menu. Upstream refuses every hopper face (`canPlaceItemThroughFace` is
/// false), and only a hopper pot lets the bottom face reach its storage slots.
pub(crate) fn container() -> ModContainer {
    ModContainer {
        slots: BASIC_SLOT_COUNT,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(MENU.to_owned()),
        // The faces are fixed to the world: the barrel template's `facing` is
        // the model's, and no hopper face reaches the basic pot anyway.
        facing: None,
    }
}

/// The hopper pot's container: fifteen slots, the bottom face reaching the twelve
/// storage slots for extraction only (`getSlotsForFace(DOWN)` = `STORAGE_SLOTS`,
/// `canTakeItemThroughFace` true for a hopper pot's storage, `canPlaceItemThroughFace`
/// false everywhere), and its own menu.
pub(crate) fn hopper_container() -> ModContainer {
    let storage: Vec<usize> = storage_slots().collect();
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| Vec::new());
    faces[Direction::Down as usize] = storage.clone();
    ModContainer {
        slots: SLOT_COUNT,
        faces,
        inputs: Vec::new(),
        outputs: storage,
        menu: Some(HOPPER_MENU.to_owned()),
        // Only the bottom face is declared, so a turned block changes nothing;
        // fixed to the world keeps the declaration simple.
        facing: None,
    }
}

/// The basic pot's menu: upstream's 176 x 166 panel with the soil slot and the
/// seed slot, as `BotanyPotMenu` lays them out.
pub(crate) fn menu() -> Screen {
    Screen {
        width: 176.0,
        height: 166.0,
        slots: vec![Some(slot(80.0, 48.0)), Some(slot(80.0, 22.0))],
        inventory_y: 84.0,
        inventory_x: 8.0,
        own_labels: false,
        own_background: false,
        ..Screen::default()
    }
}

/// The hopper pot's menu: `BotanyPotMenu`'s hopper layout — soil at (44,48), seed
/// at (44,22), the harvest-tool slot at (18,35), and the twelve output slots as a
/// 4 x 3 grid from (80,17).
pub(crate) fn hopper_menu() -> Screen {
    let mut slots = vec![
        Some(slot(44.0, 48.0)),
        Some(slot(44.0, 22.0)),
        Some(slot(18.0, 35.0)),
    ];
    for y in HOPPER_ROWS {
        for x in HOPPER_COLUMNS {
            slots.push(Some(slot(x, y)));
        }
    }
    Screen {
        width: 176.0,
        height: 166.0,
        slots,
        inventory_y: 84.0,
        inventory_x: 8.0,
        own_labels: false,
        own_background: false,
        ..Screen::default()
    }
}

/// One menu slot: its top-left position, with no empty-slot icon.
fn slot(x: f32, y: f32) -> ScreenSlot {
    ScreenSlot {
        position: [x, y],
        no_item_icon: None,
    }
}

/// The hopper menu's four output columns, at `80 + column * 18`.
const HOPPER_COLUMNS: [f32; 4] = [80.0, 98.0, 116.0, 134.0];
/// The hopper menu's three output rows, at `17 + row * 18`.
const HOPPER_ROWS: [f32; 3] = [17.0, 35.0, 53.0];

/// The menu layout for the pot at `block`: the hopper panel for a hopper pot,
/// the two-slot panel for the basic pot (`screen` is told the block).
fn menu_for(block: &str) -> Screen {
    if is_hopper_pot(block) {
        hopper_menu()
    } else {
        menu()
    }
}

// ---------------------------------------------------------------------------
// The saved state
// ---------------------------------------------------------------------------

/// What the pot's block entity saves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Saved {
    pub(crate) growth: u32,
    pub(crate) bone_meal: u32,
    pub(crate) soil: Option<String>,
    pub(crate) seed: Option<String>,
}

/// The pot saved in a block entity's compound; a fresh one is empty.
pub(crate) fn read(saved: &Compound) -> Saved {
    Saved {
        growth: saved_u32(saved, KEY_GROWTH),
        bone_meal: saved_u32(saved, KEY_BONE_MEAL),
        soil: saved_string(saved, KEY_SOIL),
        seed: saved_string(saved, KEY_SEED),
    }
}

/// Write the pot back, under upstream's keys. An empty slot saves the empty
/// string, the shape 0.1.0 wrote.
pub(crate) fn write(saved: &mut Compound, state: &Saved) {
    saved.insert(KEY_GROWTH.into(), Tag::Int(int_of(state.growth)));
    saved.insert(KEY_BONE_MEAL.into(), Tag::Int(int_of(state.bone_meal)));
    for (key, value) in [(KEY_SOIL, &state.soil), (KEY_SEED, &state.seed)] {
        saved.insert(
            key.into(),
            Tag::String(value.as_deref().unwrap_or("").into()),
        );
    }
}

/// A saved counter, 0 when absent or of another type. An older save may hold a
/// float (`growthTime` was a float upstream), so read that too.
fn saved_u32(saved: &Compound, key: &str) -> u32 {
    match saved.get(&key.into()) {
        Some(Tag::Int(value)) => u32::try_from(*value).unwrap_or(0),
        Some(Tag::Float(bits)) => f32::from_bits(*bits).max(0.0) as u32,
        _ => 0,
    }
}

/// A saved item id; the empty string reads as nothing.
fn saved_string(saved: &Compound, key: &str) -> Option<String> {
    let Some(Tag::String(value)) = saved.get(&key.into()) else {
        return None;
    };
    let text = value.to_string_lossy();
    (!text.is_empty()).then_some(text)
}

/// A counter as the int the menu's 16-bit data slots take.
fn int_of(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

// ---------------------------------------------------------------------------
// Reading the pot
// ---------------------------------------------------------------------------

/// What a pot holds and what that means: its crop, the ticks it needs, whether it
/// grows and whether it is ready.
struct Reading {
    crop: Option<&'static Crop>,
    required: u32,
    grows: bool,
    ready: bool,
}

/// The crop in the seed slot and the soil's growth modifier, as the tick and the
/// readout both need them. `tool_modifier` is the harvest tool's contribution
/// (`Helpers.efficiencyModifier`); the basic pot has no tool slot, so it passes 0.
fn reading(
    host: &dyn Host,
    soil: Option<ItemKey>,
    seed: Option<ItemKey>,
    growth: u32,
    tool_modifier: f32,
    waxed: bool,
) -> Reading {
    let seed_id = seed.map(|key| key.id(host));
    let crop = seed_id.as_deref().and_then(crop_for_seed);
    let soil_modifier = soil.map_or(0.0, |key| soil_growth_modifier(&key.id(host)));
    let required = crop.map_or(0, |crop| {
        required_growth_ticks_with_tool(crop.grow_time, soil_modifier, tool_modifier)
    });
    let soil_ok = crop.is_some_and(|crop| {
        soil.is_some_and(|key| crop.soil.accepts(&|tag| item_in_tag(host, key, tag)))
    });
    // A waxed pot never grows (`PotType.WAXED` ticks no crop at all).
    let grows = !waxed && soil_ok && required > 0;
    Reading {
        crop,
        required,
        grows,
        ready: grows && Growth::from_ticks(growth).is_ready(required),
    }
}

/// The item key a container slot holds, if any.
fn slot_key(slot: Option<&Option<ItemStack>>) -> Option<ItemKey> {
    slot.and_then(Option::as_ref).map(ItemStack::item)
}

/// The item key the block entity's slot `slot` holds, if any.
fn entity_slot_key(host: &dyn Host, entity: &BlockEntityRef, slot: usize) -> Option<ItemKey> {
    let slot = u32::try_from(slot).ok()?;
    entity
        .item_slot(host, slot)
        .ok()
        .flatten()
        .map(|stack| stack.item())
}

/// The block entity's slot `slot` stack itself, if any (the tool slot needs the
/// stack, not only its item key, for its enchantments and damage).
fn entity_slot_stack(host: &dyn Host, entity: &BlockEntityRef, slot: usize) -> Option<ItemStack> {
    let slot = u32::try_from(slot).ok()?;
    entity.item_slot(host, slot).ok().flatten()
}

/// A tag's int value, for the level/damage components.
fn tag_int(tag: &Tag) -> i64 {
    match tag {
        Tag::Byte(value) => i64::from(*value),
        Tag::Short(value) => i64::from(*value),
        Tag::Int(value) => i64::from(*value),
        Tag::Long(value) => *value,
        _ => 0,
    }
}

/// The `minecraft:efficiency` level on `stack` (the one enchantment upstream's
/// `increase_pot_growth` tag names), from its `minecraft:enchantments` component.
fn efficiency_level(host: &dyn Host, stack: &ItemStack) -> u32 {
    let id = ComponentId::new("minecraft:enchantments").expect("a namespaced component id");
    let Some(Tag::Compound(levels)) = ItemResource::of(stack).value(host, &id) else {
        return 0;
    };
    let Tag::String(key) = Tag::String("minecraft:efficiency".into()) else {
        return 0;
    };
    levels
        .get(&key)
        .map_or(0, |tag| u32::try_from(tag_int(tag)).unwrap_or(0))
}

/// The growth modifier the tool stack contributes. The `botanypots:growth`
/// attribute part is `blocked(botanypots:growth attribute-modifier read on BE
/// slot stacks)` — upstream only its creative-tab test hoes carry it — so the
/// attribute term is 0 here; the Efficiency term is the landed subset.
fn tool_modifier_of(host: &dyn Host, tool: Option<&ItemStack>) -> f32 {
    tool.map_or(0.0, |stack| {
        tool_growth_modifier(efficiency_level(host, stack), 0.0)
    })
}

/// The stack's maximum damage, or 0 when it has none (undamageable).
fn max_damage_of(host: &dyn Host, stack: &ItemStack) -> u32 {
    let id = ComponentId::new("minecraft:max_damage").expect("a namespaced component id");
    ItemResource::of(stack)
        .value(host, &id)
        .map_or(0, |tag| u32::try_from(tag_int(&tag)).unwrap_or(0))
}

/// One harvest's damage to the tool in slot 2 (`hurtAndBreak(1)`): the stack is
/// rewritten with its new damage, or the slot empties when it breaks. The
/// `negate_harvest_damage` part is `blocked(botanypots:idle_hands enchantment
/// not registered)`, so no stack can negate yet and the default path applies.
/// Returns whether the slot changed.
fn damage_tool(host: &dyn Host, items: &mut [Option<ItemStack>]) -> bool {
    let Some(slot) = items.get_mut(TOOL_SLOT) else {
        return false;
    };
    let Some(stack) = slot.clone() else {
        return false;
    };
    match tool_damage_step(stack.damage(), max_damage_of(host, &stack)) {
        ToolDamage::Unchanged => false,
        ToolDamage::Broken => {
            *slot = None;
            true
        }
        ToolDamage::Damaged(next) => {
            let id = ComponentId::new("minecraft:damage").expect("a namespaced component id");
            let next_int = i32::try_from(next).unwrap_or(i32::MAX);
            let Some(new_stack) = ItemResource::of(&stack)
                .with_component(host, &id, Tag::Int(next_int))
                .ok()
                .and_then(|resource| resource.to_stack(1))
            else {
                return false;
            };
            *slot = Some(new_stack);
            true
        }
    }
}

/// Whether `item` is in the server's merged item tag `tag` (the soil tags are
/// carried content; unknown tags answer false, as the 0.1.0 helper did).
fn item_in_tag(host: &dyn Host, item: ItemKey, tag: &str) -> bool {
    let Ok(tag) = Identifier::parse(tag) else {
        return false;
    };
    let Some(key) = host.tags().key(&tag) else {
        return false;
    };
    host.tags().is_in_tag(item, key).unwrap_or(false)
}

/// The block id at `pos`, or the empty string when the level will not answer.
fn block_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block(host, pos)
        .map(|block| block.id(host))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Comparator output
// ---------------------------------------------------------------------------

/// The last comparator strength each pot published, keyed by level id and position.
///
/// The pin's `analog_output` hook is given a `&dyn LevelHost`, which cannot
/// resolve a block entity from a position (only a `Host` can, through
/// `block_entity(level, pos)`). The pot's own tick therefore mirrors its
/// strength here and the Part reads the mirror; a tick runs every game tick, so
/// the value is at most one tick old. A changed value is published with an
/// `OutputSignal` neighbour update, which is what makes a vanilla comparator
/// beside the pot re-read it (`Level.updateNeighbourForOutputSignal`).
type SignalCache = std::collections::HashMap<(String, [i32; 3]), i32>;

static SIGNALS: std::sync::LazyLock<std::sync::Mutex<SignalCache>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(SignalCache::new()));

fn lock_signals() -> std::sync::MutexGuard<'static, SignalCache> {
    SIGNALS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Drop the mirror when a world opens or closes: the positions belong to that world.
pub(crate) fn clear_signal_cache() {
    lock_signals().clear();
}

/// The strength a comparator reads at `pos` in `dimension`, 0 before the pot ticked.
fn signal_at(dimension: &str, pos: [i32; 3]) -> i32 {
    let strength = lock_signals()
        .get(&(dimension.to_owned(), pos))
        .copied()
        .unwrap_or(0);
    strength.clamp(0, 15)
}

/// Mirror a pot's strength; true when it changed (the previous value was different).
fn mirror_signal(dimension: &str, pos: [i32; 3], strength: i32) -> bool {
    let strength = strength.clamp(0, 15);
    lock_signals().insert((dimension.to_owned(), pos), strength) != Some(strength)
}

/// Mirror the pot's strength for its comparator, and wake the comparators beside
/// it when it changed (`updateComparatorLevel`'s neighbour update).
fn publish_signal(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], strength: i32) {
    let dimension = level.dimension().id(&*host).unwrap_or_default();
    if !mirror_signal(&dimension, pos, strength) {
        return;
    }
    if let Some(state) = level.block_state(&*host, pos) {
        let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::OutputSignal);
    }
}

// ---------------------------------------------------------------------------
// Parts
// ---------------------------------------------------------------------------

/// The pot's clicks: harvest (basic pot only), bone meal, or let the barrel
/// template open the menu.
pub(crate) struct PotClick;

#[mod_api::horizon_part]
impl BlockPart for PotClick {
    /// The pot's own `useItemOn`: a ready **basic** pot harvests, a pot holding no
    /// crop or on bone-meal cooldown falls through to the template's use (the
    /// menu), and bone meal in hand forces growth.
    ///
    /// Upstream harvests a click only on `PotType.BASIC`: a hopper pot harvests on
    /// its own tick, so a click there is fertiliser or the menu.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let pos = click.pos;
        let level = host.level(host.dimension())?;
        let block = block_at(&*host, level, pos);
        // A waxed pot's `useItemOn` is skipped wholesale upstream: no harvest,
        // no fertilizer — the template's use (the menu) is the whole answer.
        if is_waxed_pot(&block) {
            return None;
        }
        let entity = host.block_entity(level, pos)?;
        let saved = read(&entity.data(&*host)?);
        let soil = entity_slot_key(&*host, &entity, SOIL_SLOT);
        let seed = entity_slot_key(&*host, &entity, SEED_SLOT);
        let tool = entity_slot_stack(&*host, &entity, TOOL_SLOT);
        let tool_modifier = tool_modifier_of(&*host, tool.as_ref());
        let reading = reading(
            &*host,
            soil,
            seed,
            saved.growth,
            tool_modifier,
            is_waxed_pot(&block),
        );
        if reading.ready && !is_hopper_pot(&block) {
            harvest(host, pos, reading.crop?);
            return Some(InteractionResult::Success);
        }
        let held = click.stack?;
        let held_id = held.item().id(&*host);
        if held_id == BONE_MEAL {
            let amount = bone_meal_amount(host, level);
            let next = bone_meal_step(saved.growth, reading.required, amount)?;
            let applied = apply_bone_meal(host, level, click, next);
            return applied.then_some(InteractionResult::Success);
        }
        // A pot interaction comes after the fertilizer and before the menu
        // (`BotanyPotBlock.useItemOn`): the held item and the soil in slot 0 name
        // a carried recipe (hoe -> farmland, shovel -> path, buckets ->
        // stone/obsidian).
        let soil = entity_slot_stack(&*host, &entity, SOIL_SLOT)?;
        let soil_id = soil.item().id(&*host);
        let held_in_tag = |tag: &str| item_in_tag(&*host, held.item(), tag);
        let soil_in_tag = |tag: &str| item_in_tag(&*host, soil.item(), tag);
        let rule = pot_interaction(&held_id, &held_in_tag, &soil_id, &soil_in_tag)?;
        let applied = apply_interaction(host, level, click, &entity, rule);
        applied.then_some(InteractionResult::Success)
    }

    /// The empty-hand click: a ready **basic** pot harvests, everything else is the
    /// template's (`openMenu`).
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let level = host.level(host.dimension())?;
        let block = block_at(&*host, level, pos);
        // A waxed pot's `useItemOn` is skipped wholesale upstream: no harvest,
        // no fertilizer — the template's use (the menu) is the whole answer.
        if is_waxed_pot(&block) {
            return None;
        }
        let entity = host.block_entity(level, pos)?;
        let saved = read(&entity.data(&*host)?);
        let soil = entity_slot_key(&*host, &entity, SOIL_SLOT);
        let seed = entity_slot_key(&*host, &entity, SEED_SLOT);
        let tool = entity_slot_stack(&*host, &entity, TOOL_SLOT);
        let tool_modifier = tool_modifier_of(&*host, tool.as_ref());
        let reading = reading(
            &*host,
            soil,
            seed,
            saved.growth,
            tool_modifier,
            is_waxed_pot(&block),
        );
        if !reading.ready || is_hopper_pot(&block) {
            return None;
        }
        harvest(host, pos, reading.crop?);
        Some(InteractionResult::Success)
    }
}

/// The pot's comparator answer: `BlockBehaviour.hasAnalogOutputSignal` and
/// `getAnalogOutputSignal`, read from the strength its tick mirrored.
pub(crate) struct PotSignal;

#[mod_api::horizon_part]
impl BlockPart for PotSignal {
    /// Every botany pot answers a comparator (`BotanyPotBlock.hasAnalogOutputSignal`
    /// is the block entity's own `comparatorLevel`, a pot always has one).
    fn has_analog_output(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        if level.state_block(event.state).is_some_and(is_pot) {
            event.output = true;
        }
    }

    /// The mirrored strength: 15 at ready, `ceil(14 * growth / required)` otherwise
    /// (0 with no crop), as `BotanyPotBlock.getAnalogOutputSignal` returns
    /// `comparatorLevel`.
    fn analog_output(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        if level.state_block(event.state).is_some_and(is_pot) {
            event.output = signal_at(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
    }
}

/// The pot's block entity: its saved state, its tick, its menu and readout.
pub(crate) struct PotEntity;

#[mod_api::horizon_part]
impl BlockPart for PotEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for PotEntity {
    /// A fresh pot starts with an empty compound (`newBlockEntity`).
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `EntityBlock.getTicker`: the pot ticks. Never clear a value an earlier mod
    /// set.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: a changed soil or seed starts the crop over, the bone-meal
    /// cooldown counts down, the growth advances while the crop's soil tag accepts
    /// the pot's soil, and the menu's two data slots carry growth and required.
    ///
    /// A **hopper pot** also harvests itself the tick it becomes ready (no click),
    /// inserts the drops into its twelve storage slots, and pushes those slots into
    /// the container below (`BotanyPotBlockEntity.tickPot`).
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let level = host.level(host.dimension());
        let block = level.map_or_else(String::new, |level| block_at(&*host, level, pos));
        let hopper = is_hopper_pot(&block);
        let slot_count = if hopper { SLOT_COUNT } else { BASIC_SLOT_COUNT };
        let resized = event.entity.items.len() != slot_count;
        if resized {
            event.entity.items.resize(slot_count, None);
        }
        let before = read(&event.entity.nbt);
        let soil = slot_key(event.entity.items.first());
        let seed = slot_key(event.entity.items.get(SEED_SLOT));
        let soil_id = soil.map(|key| key.id(&*host));
        let seed_id = seed.map(|key| key.id(&*host));
        let mut state = before.clone();
        // A different soil or seed starts the crop over (`onSoilChanged`/`onSeedChanged`).
        if state.soil != soil_id || state.seed != seed_id {
            state.soil = soil_id;
            state.seed = seed_id;
            state.growth = 0;
            state.bone_meal = 0;
        }
        state.bone_meal = state.bone_meal.saturating_sub(1);
        let tool = event.entity.items.get(TOOL_SLOT).and_then(Option::as_ref);
        let tool_modifier = tool_modifier_of(&*host, tool);
        let waxed = is_waxed_pot(&block);
        if waxed {
            // A waxed pot's tick does nothing but hold its growth at nothing
            // (`BotanyPotBlockEntity.tickPot`'s waxed branch). Upstream pins
            // the counter at Float.MAX_VALUE for its fully-grown renderer,
            // which this port does not draw (the crop-renderer gap); the
            // soil/seed snapshot above still syncs so the readout names them.
            state.growth = 0;
            state.bone_meal = 0;
        }
        let reading = reading(&*host, soil, seed, state.growth, tool_modifier, waxed);
        if reading.grows {
            let mut growth = Growth::from_ticks(state.growth);
            growth.tick(reading.required);
            state.growth = growth.ticks();
        }
        let mut items_changed = false;
        // A hopper pot harvests itself once its growth reaches the required ticks.
        let ready = reading.grows && Growth::from_ticks(state.growth).is_ready(reading.required);
        if hopper
            && ready
            && let Some(crop) = reading.crop
        {
            let drops = roll_drops(host, pos, crop);
            items_changed |= insert_drops(host, &mut event.entity.items, drops, pos);
            items_changed |= damage_tool(&*host, &mut event.entity.items);
            state.growth = 0;
            state.bone_meal = 0;
        }
        // A hopper pot's storage slots are pushed into the block below every tick.
        if hopper && let Some(level) = level {
            items_changed |= export_below(host, level, pos, &mut event.entity.items);
        }
        // The comparator answer is mirrored for the block's `analog_output` part
        // (which cannot read the entity) and wakes the comparators beside it when
        // it changes. It is published even when nothing else changed.
        let signal_ready =
            reading.grows && Growth::from_ticks(state.growth).is_ready(reading.required);
        if let Some(level) = level {
            publish_signal(
                host,
                level,
                pos,
                crate::runtime::comparator_signal(state.growth, reading.required, signal_ready),
            );
        }
        let data = vec![int_of(state.growth), int_of(reading.required)];
        let data_changed = event.entity.data != data;
        let changed = resized || data_changed || items_changed || state != before;
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        write(&mut event.entity.nbt, &state);
        if data_changed {
            event.entity.data = data;
        }
    }

    /// The pot menu's layout, chosen by the block: the hopper panel for a hopper
    /// pot, the two-slot panel for the basic pot.
    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(menu_for(event.block))
    }

    /// The growth readout, from the menu's data slots `[growth, required]`
    /// (API 19's `native_screen_draw`).
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let growth = event.data.first().copied().unwrap_or(0);
        let required = event.data.get(1).copied().unwrap_or(0);
        let text = if required > 0 && growth >= required {
            "Ready".to_owned()
        } else if required > 0 {
            format!("{growth} / {required}")
        } else {
            "-".to_owned()
        };
        let [x, y] = event.origin;
        event
            .draw
            .text(&text, [x + 8.0, y + 58.0], 0xFF40_4040, false);
    }
}

// ---------------------------------------------------------------------------
// Bone meal and harvest
// ---------------------------------------------------------------------------

/// One bone meal's growth, drawn from the level's own random (`RangedGrowthAmount`:
/// `Mth.nextInt(level.random, min, max)`).
fn bone_meal_amount(host: &mut dyn ServerHost, level: LevelRef) -> u32 {
    let Ok(span) = i32::try_from(BONE_MEAL_MAX - BONE_MEAL_MIN + 1) else {
        return BONE_MEAL_MIN;
    };
    level
        .with_random(host, |random| random.next_int_bound(span).unwrap_or(0))
        .map_or(BONE_MEAL_MIN, |drawn| {
            BONE_MEAL_MIN + u32::try_from(drawn).unwrap_or(0)
        })
}

/// Apply one bone meal: the growth moves to `next` and the cooldown restarts,
/// and one meal leaves the clicking hand. Both writes are one transaction, so a
/// hand that gives nothing grows nothing. A creative player's hand keeps its meal
/// (`extract` gives without losing any, as `forInfiniteMaterials` does).
fn apply_bone_meal(
    host: &mut dyn ServerHost,
    level: LevelRef,
    click: &BlockClick<'_>,
    next: u32,
) -> bool {
    let Some(entity) = host.block_entity(level, click.pos) else {
        return false;
    };
    let Some(resource) = click.stack.map(ItemResource::of) else {
        return false;
    };
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let mut patch = Compound::new();
    patch.insert(KEY_GROWTH.into(), Tag::Int(int_of(next)));
    patch.insert(KEY_BONE_MEAL.into(), Tag::Int(int_of(BONE_MEAL_COOLDOWN)));
    host.transaction(|host, tx| {
        if place.extract(host, tx, &resource, 1) == 0 {
            return Err(());
        }
        entity.merge_data(host, patch).map_err(|_| ())?;
        Ok(())
    })
    .is_ok()
}

/// The single-item stack of an item id, if the item registry knows it.
fn item_stack(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let id = Identifier::parse(id).ok()?;
    host.item_key(&id).map(ItemStack::of)
}

/// Apply one pot interaction: the soil slot becomes the rule's new soil, the
/// held stack takes one durability (or leaves the hand), and the old soil's
/// crafting remainder and the rule's extra drops pop at the pot.
///
/// The pot and hand writes are one transaction, so a refused write changes
/// neither; the drops follow the commit, as `Block.popResource` does upstream.
fn apply_interaction(
    host: &mut dyn ServerHost,
    level: LevelRef,
    click: &BlockClick<'_>,
    entity: &BlockEntityRef,
    rule: &PotInteraction,
) -> bool {
    let Some(held) = click.stack else {
        return false;
    };
    let Some(soil) = entity_slot_stack(&*host, entity, SOIL_SLOT) else {
        return false;
    };
    let Some(new_soil) = item_stack(&*host, rule.new_soil) else {
        return false;
    };
    let hand = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let mut extra = Vec::new();
    for &id in rule.extra_drops {
        extra.extend(item_stack(&*host, id));
    }
    let done = host.transaction(|host, tx| {
        entity
            .set_item_slot(host, tx, SOIL_SLOT as u32, Some(new_soil.clone()))
            .map_err(|_| ())?;
        match rule.held_use {
            HeldUse::Damage => damage_hand(host, tx, click.player, &hand, held)?,
            HeldUse::Consume => {
                let resource = ItemResource::of(held);
                if hand.extract(host, tx, &resource, 1) != 1 {
                    return Err(());
                }
            }
            HeldUse::Keep => {}
        }
        Ok(())
    });
    if done.is_err() {
        return false;
    }
    if let Some(remainder) = host.item_crafting_remainder(&soil) {
        let _ = level.pop_resource(host, click.pos, remainder);
    }
    for drop in extra {
        let _ = level.pop_resource(host, click.pos, drop);
    }
    true
}

/// One pot interaction's wear on the held stack (`ItemStack.hurtAndBreak(1)`):
/// a creative hand takes none, an undamageable stack takes none, and a stack at
/// its durability leaves the hand. The write joins the caller's transaction.
fn damage_hand(
    host: &mut dyn ServerHost,
    tx: &mod_api::Transaction,
    player: u128,
    hand: &ItemPlace,
    stack: &ItemStack,
) -> Result<(), ()> {
    let player = host.player(player);
    let creative = player.and_then(|player| player.has_infinite_materials(&*host));
    if creative == Some(true) {
        return Ok(());
    }
    let max_damage = max_damage_of(&*host, stack);
    match tool_damage_step(stack.damage(), max_damage) {
        ToolDamage::Unchanged => Ok(()),
        ToolDamage::Broken => {
            let resource = ItemResource::of(stack);
            if hand.extract(host, tx, &resource, 1) == 1 {
                Ok(())
            } else {
                Err(())
            }
        }
        ToolDamage::Damaged(next) => {
            if hand.edit(host, tx, |stack| stack.set_damage(next)) {
                Ok(())
            } else {
                Err(())
            }
        }
    }
}

/// The stacks one harvest yields: the harvest table rolled once per yield roll,
/// plus, for a crop without a `drops` override, the crop block's own item when
/// the roll did not give it (`BlockStateDrops`).
///
/// Recorded gap: the SDK's `LevelRef::roll_loot` gives a loot context with the
/// origin, the tool and the entity but **no block state**, so a 26.3 table whose
/// pool is gated on `match_block {state: {age: "7"}}` (every vanilla crop's
/// produce) cannot see the mature state. For a crop without a `drops` override
/// the port therefore adds the crop block's own item once per roll unless the
/// roll already gave it, which is the produce the state condition would have
/// allowed; the table still supplies the seed pools, and the count of seeds is
/// the table's own roll. A crop that names its table (`BasicCrop.drops`) rolls
/// exactly that table: it is complete as written, so nothing is topped up.
fn roll_drops(host: &mut dyn ServerHost, pos: [i32; 3], crop: &'static Crop) -> Vec<ItemStack> {
    let Some(level) = host.level(host.dimension()) else {
        return Vec::new();
    };
    let roll = level
        .with_random(host, |random| random.next_float())
        .unwrap_or(0.0);
    let rolls = roll_count(total_yield(crop, 0.0, 0.0), roll);
    let table = harvest_table(crop);
    let produce = if tops_up_produce(crop) {
        produce_item(&*host, crop)
    } else {
        None
    };
    let origin = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]),
        f64::from(pos[2]) + 0.5,
    ];
    let mut drops = Vec::new();
    for _ in 0..rolls {
        let rolled = level
            .roll_loot(host, &table, origin, None, None)
            .ok()
            .flatten()
            .unwrap_or_default();
        let gave_produce =
            produce.is_some_and(|item| rolled.iter().any(|stack| stack.item() == item));
        drops.extend(rolled);
        if let Some(item) = produce.filter(|_| !gave_produce) {
            drops.push(ItemStack::of(item));
        }
    }
    drops
}

/// Harvest a ready basic pot by a click: pop each stack at the pot and reset the
/// growth (`BotanyPotBlock::useItemOn`).
fn harvest(host: &mut dyn ServerHost, pos: [i32; 3], crop: &'static Crop) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    for stack in roll_drops(host, pos, crop) {
        let _ = level.pop_resource(host, pos, stack);
    }
    reset(host, level, pos);
}

/// Insert a hopper pot's harvest into its storage slots, and pop whatever does
/// not fit at the pot.
///
/// Upstream's `addItem` answers the remainder and the caller discards it, so a
/// full pot destroys the harvest; the port pops it instead (see `notes.md`,
/// "Upstream defects fixed"). Returns whether any slot changed.
fn insert_drops(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    drops: Vec<ItemStack>,
    pos: [i32; 3],
) -> bool {
    let mut changed = false;
    let mut overflow = Vec::new();
    for drop in drops {
        let max = host
            .max_stack_size(drop.item())
            .unwrap_or(DEFAULT_STACK_LIMIT);
        let held: Vec<Held> = storage_slots()
            .filter_map(|slot| items.get(slot))
            .map(|slot| match slot {
                None => Held::Empty,
                Some(stack) if stack.is_stackable_with(&drop) => Held::Merge {
                    count: stack.count(),
                },
                Some(_) => Held::Blocked,
            })
            .collect();
        let plan = plan_insert(&held, drop.count(), max);
        let mut rest = Some(drop);
        for (offset, count) in plan.into {
            let Some(stack) = rest.take() else {
                break;
            };
            let mut split = stack.split(count);
            rest = split.remainder.take();
            let Some(piece) = split.taken.take() else {
                break;
            };
            let slot = STORAGE_FIRST + offset;
            match items.get_mut(slot).and_then(Option::as_mut) {
                Some(existing) => {
                    let _ = existing.grow(piece.count());
                }
                None => {
                    if let Some(target) = items.get_mut(slot) {
                        *target = Some(piece);
                    }
                }
            }
            changed = true;
        }
        overflow.extend(rest);
    }
    if let Some(level) = host.level(host.dimension()) {
        for stack in overflow {
            let _ = level.pop_resource(host, pos, stack);
        }
    }
    changed
}

/// Push a hopper pot's storage slots into the block below, through its upward
/// face, as `inventoryInsert(level, below, Direction.UP, stack)` does. Nothing
/// happens without a container below. Returns whether any slot changed.
fn export_below(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    items: &mut [Option<ItemStack>],
) -> bool {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let mut moved = vec![0_u32; items.len()];
    let done = host
        .transaction(|host, tx| {
            let Some(storage) =
                level.capability(host, &mod_api::STORAGE, below, Some(Direction::Up))
            else {
                return Ok::<(), ()>(());
            };
            for slot in storage_slots() {
                let Some(stack) = items.get(slot).and_then(Option::as_ref) else {
                    continue;
                };
                let resource = ItemResource::of(stack);
                let count = storage.insert(host, tx, &resource, u64::from(stack.count()));
                moved[slot] = u32::try_from(count).unwrap_or(0);
            }
            Ok(())
        })
        .is_ok();
    if !done {
        return false;
    }
    let mut changed = false;
    for (slot, count) in moved.into_iter().enumerate() {
        if count == 0 {
            continue;
        }
        if let Some(target) = items.get_mut(slot) {
            *target = target.take().and_then(|stack| stack.shrink(count));
            changed = true;
        }
    }
    changed
}

/// The item a crop's mature break yields, as the compiled table names it.
///
/// Recorded gap: the SDK's `LevelRef::roll_loot` gives a loot context with the
/// origin, the tool and the entity but **no block state**, so a 26.3 table whose
/// pool is gated on `match_block {state: {age: "7"}}` (every vanilla crop's
/// produce) cannot see the mature state. `Block.asItem` is no help either: a crop
/// block has no placing item, and the SDK's `block_item` answers the *placing*
/// item (`minecraft:wheat_seeds` for `minecraft:wheat`, measured 2026-11-20).
/// The port therefore names the produce in [`crop_for_seed`]'s table and adds it
/// once per yield roll unless the table already gave it; the table still supplies
/// the seed pools, and the count of seeds is the table's own roll.
fn produce_item(host: &dyn Host, crop: &'static Crop) -> Option<ItemKey> {
    let id = Identifier::parse(crop.produce).ok()?;
    host.item_key(&id)
}

/// Reset a harvested pot: growth and cooldown to 0, in one merge so the chunk is
/// marked changed and comparators hear it (`/data merge block`).
fn reset(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let mut patch = Compound::new();
    patch.insert(KEY_GROWTH.into(), Tag::Int(0));
    patch.insert(KEY_BONE_MEAL.into(), Tag::Int(0));
    let _ = entity.merge_data(host, patch);
}

// ---------------------------------------------------------------------------
// The `/botanypots info` readout
// ---------------------------------------------------------------------------

/// What `/botanypots info` prints about one pot.
pub(crate) struct Sight {
    pub(crate) block: String,
    pub(crate) growth: u32,
    pub(crate) required: u32,
    pub(crate) soil: Option<String>,
    pub(crate) seed: Option<String>,
    pub(crate) ready: bool,
}

impl Sight {
    /// The report line, exactly the 0.1.0 line the e2e asserts.
    pub(crate) fn line(&self) -> String {
        format!(
            "{}: growth={}/{} soil={} seed={} ready={}",
            self.block,
            self.growth,
            self.required,
            self.soil.as_deref().unwrap_or("none"),
            self.seed.as_deref().unwrap_or("none"),
            self.ready
        )
    }
}

/// The readout for one position: the pot's growth, required ticks, soil, seed and
/// readiness. A position holding anything else answers [`NOT_A_POT`], which names
/// no block, so the command cannot be used to read the world at chosen coordinates.
pub(crate) fn info_line(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let level = host.level(host.dimension());
    let block = level
        .and_then(|level| level.block(&*host, pos))
        .map(|block| block.id(&*host))
        .unwrap_or_else(|| "minecraft:air".to_owned());
    if !is_pot(&block) {
        return NOT_A_POT.to_owned();
    }
    let Some(level) = level else {
        return NOT_A_POT.to_owned();
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return NOT_A_POT.to_owned();
    };
    let Some(saved) = entity.data(&*host) else {
        return NOT_A_POT.to_owned();
    };
    let saved = read(&saved);
    let soil = entity_slot_key(&*host, &entity, SOIL_SLOT);
    let seed = entity_slot_key(&*host, &entity, SEED_SLOT);
    let tool = entity_slot_stack(&*host, &entity, TOOL_SLOT);
    let tool_modifier = tool_modifier_of(&*host, tool.as_ref());
    let reading = reading(
        &*host,
        soil,
        seed,
        saved.growth,
        tool_modifier,
        is_waxed_pot(&block),
    );
    Sight {
        block,
        growth: saved.growth,
        required: reading.required,
        soil: saved.soil,
        seed: saved.seed,
        ready: reading.ready,
    }
    .line()
}

/// The command body's argument reader: the block position `/botanypots` names.
pub(crate) fn block_pos(argument: Option<&mod_api::CommandArgumentValue>) -> Option<[i32; 3]> {
    match argument? {
        mod_api::CommandArgumentValue::BlockPos(pos) => Some(*pos),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pot_declares_two_slots_no_face_reaches_and_its_menu() {
        let container = container();
        assert_eq!(container.slots, BASIC_SLOT_COUNT, "soil and seed");
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| Vec::<usize>::new()),
            "upstream refuses every hopper face (`canPlaceItemThroughFace` is false)"
        );
        assert!(container.inputs.is_empty() && container.outputs.is_empty());
        assert_eq!(container.menu.as_deref(), Some(MENU));
        assert_eq!(container.facing, None, "the faces are fixed to the world");
    }

    #[test]
    fn the_hopper_pot_declares_fifteen_slots_and_exports_its_twelve_storage_ones() {
        let container = hopper_container();
        assert_eq!(container.slots, SLOT_COUNT);
        assert_eq!(
            container.faces[Direction::Down as usize],
            storage_slots().collect::<Vec<_>>(),
            "`getSlotsForFace(DOWN)` is STORAGE_SLOTS"
        );
        for face in 1..6 {
            assert!(
                container.faces[face].is_empty(),
                "only the bottom face reaches a hopper pot's slots"
            );
        }
        assert!(
            container.inputs.is_empty(),
            "`canPlaceItemThroughFace` is false, so no hopper fills a pot"
        );
        assert_eq!(
            container.outputs,
            storage_slots().collect::<Vec<_>>(),
            "`canTakeItemThroughFace` is true for a hopper pot's storage slots only"
        );
        assert_eq!(container.menu.as_deref(), Some(HOPPER_MENU));
        assert_eq!(container.facing, None, "only the bottom face is declared");
    }

    #[test]
    fn the_hopper_menu_is_upstream_s_fifteen_slot_panel() {
        let screen = hopper_menu();
        assert_eq!([screen.width, screen.height], [176.0, 166.0]);
        let mut want = vec![
            Some(slot(44.0, 48.0)),
            Some(slot(44.0, 22.0)),
            Some(slot(18.0, 35.0)),
        ];
        for y in HOPPER_ROWS {
            for x in HOPPER_COLUMNS {
                want.push(Some(slot(x, y)));
            }
        }
        assert_eq!(
            screen.slots, want,
            "BotanyPotMenu's hopper layout: soil, seed, tool, then the 4x3 output grid"
        );
        assert_eq!(screen.slots.len(), SLOT_COUNT);
        assert_eq!([screen.inventory_x, screen.inventory_y], [8.0, 84.0]);
        assert!(!screen.own_labels && !screen.own_background);
    }

    #[test]
    fn the_waxed_pot_is_the_terracotta_waxed_pot_on_the_basic_panel() {
        assert_eq!(WAXED_POT, "botanypots:terracotta_waxed_botany_pot");
        assert!(is_waxed_pot(WAXED_POT));
        assert_eq!(
            menu_for(WAXED_POT).slots,
            menu().slots,
            "a waxed pot opens the two-slot basic panel, like upstream's menu"
        );
    }

    #[test]
    fn sixteen_coloured_pots_are_basic_pots_on_the_shared_type() {
        let pots: Vec<String> = coloured_pots().collect();
        assert_eq!(pots.len(), 16, "one basic pot per dye colour");
        assert_eq!(pots[0], "botanypots:white_terracotta_botany_pot");
        assert_eq!(pots[15], "botanypots:black_terracotta_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn sixteen_glazed_pots_are_basic_pots_on_the_shared_type() {
        let pots: Vec<String> = glazed_pots().collect();
        assert_eq!(pots.len(), 16, "one basic pot per dye colour");
        assert_eq!(pots[0], "botanypots:white_glazed_terracotta_botany_pot");
        assert_eq!(pots[15], "botanypots:black_glazed_terracotta_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn sixteen_concrete_pots_are_basic_pots_on_the_shared_type() {
        let pots: Vec<String> = concrete_pots().collect();
        assert_eq!(pots.len(), 16, "one basic pot per dye colour");
        assert_eq!(pots[0], "botanypots:white_concrete_botany_pot");
        assert_eq!(pots[15], "botanypots:black_concrete_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn sixteen_glazed_hopper_pots_are_hopper_pots_on_the_shared_type() {
        let pots: Vec<String> = glazed_hopper_pots().collect();
        assert_eq!(pots.len(), 16, "one hopper pot per dye colour");
        assert_eq!(
            pots[0],
            "botanypots:white_glazed_terracotta_hopper_botany_pot"
        );
        assert_eq!(
            pots[15],
            "botanypots:black_glazed_terracotta_hopper_botany_pot"
        );
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(is_hopper_pot(pot), "{pot} is a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                hopper_menu().slots,
                "{pot} opens the fifteen-slot hopper panel"
            );
        }
    }

    #[test]
    fn sixteen_concrete_hopper_pots_are_hopper_pots_on_the_shared_type() {
        let pots: Vec<String> = concrete_hopper_pots().collect();
        assert_eq!(pots.len(), 16, "one hopper pot per dye colour");
        assert_eq!(pots[0], "botanypots:white_concrete_hopper_botany_pot");
        assert_eq!(pots[15], "botanypots:black_concrete_hopper_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(is_hopper_pot(pot), "{pot} is a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                hopper_menu().slots,
                "{pot} opens the fifteen-slot hopper panel"
            );
        }
    }

    #[test]
    fn sixteen_concrete_waxed_pots_are_waxed_pots_on_the_shared_type() {
        let pots: Vec<String> = concrete_waxed_pots().collect();
        assert_eq!(pots.len(), 16, "one waxed pot per dye colour");
        assert_eq!(pots[0], "botanypots:white_concrete_waxed_botany_pot");
        assert_eq!(pots[15], "botanypots:black_concrete_waxed_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(is_waxed_pot(pot), "{pot} is a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn sixteen_coloured_hopper_pots_are_hopper_pots_on_the_shared_type() {
        let pots: Vec<String> = coloured_hopper_pots().collect();
        assert_eq!(pots.len(), 16, "one hopper pot per dye colour");
        assert_eq!(pots[0], "botanypots:white_terracotta_hopper_botany_pot");
        assert_eq!(pots[15], "botanypots:black_terracotta_hopper_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(is_hopper_pot(pot), "{pot} is a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                hopper_menu().slots,
                "{pot} opens the fifteen-slot hopper panel"
            );
        }
    }

    #[test]
    fn sixteen_coloured_waxed_pots_are_waxed_pots_on_the_shared_type() {
        let pots: Vec<String> = coloured_waxed_pots().collect();
        assert_eq!(pots.len(), 16, "one waxed pot per dye colour");
        assert_eq!(pots[0], "botanypots:white_terracotta_waxed_botany_pot");
        assert_eq!(pots[15], "botanypots:black_terracotta_waxed_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(is_waxed_pot(pot), "{pot} is a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn sixteen_glazed_waxed_pots_are_waxed_pots_on_the_shared_type() {
        let pots: Vec<String> = glazed_waxed_pots().collect();
        assert_eq!(pots.len(), 16, "one waxed pot per dye colour");
        assert_eq!(
            pots[0],
            "botanypots:white_glazed_terracotta_waxed_botany_pot"
        );
        assert_eq!(
            pots[15],
            "botanypots:black_glazed_terracotta_waxed_botany_pot"
        );
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no colour repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(is_waxed_pot(pot), "{pot} is a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn twelve_brick_pots_are_basic_pots_on_the_shared_type() {
        let pots: Vec<String> = brick_pots().collect();
        assert_eq!(pots.len(), 12, "one basic pot per brick material");
        assert_eq!(pots[0], "botanypots:bricks_botany_pot");
        assert_eq!(pots[11], "botanypots:tuff_bricks_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no material repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn twelve_brick_hopper_pots_are_hopper_pots_on_the_shared_type() {
        let pots: Vec<String> = brick_hopper_pots().collect();
        assert_eq!(pots.len(), 12, "one hopper pot per brick material");
        assert_eq!(pots[0], "botanypots:bricks_hopper_botany_pot");
        assert_eq!(pots[11], "botanypots:tuff_bricks_hopper_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no material repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(is_hopper_pot(pot), "{pot} is a hopper pot");
            assert!(!is_waxed_pot(pot), "{pot} is not a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                hopper_menu().slots,
                "{pot} opens the fifteen-slot hopper panel"
            );
        }
    }

    #[test]
    fn twelve_brick_waxed_pots_are_waxed_pots_on_the_shared_type() {
        let pots: Vec<String> = brick_waxed_pots().collect();
        assert_eq!(pots.len(), 12, "one waxed pot per brick material");
        assert_eq!(pots[0], "botanypots:bricks_waxed_botany_pot");
        assert_eq!(pots[11], "botanypots:tuff_bricks_waxed_botany_pot");
        let mut unique = pots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), pots.len(), "no material repeats");
        for pot in &pots {
            assert!(is_pot(pot), "{pot} is a botany pot");
            assert!(!is_hopper_pot(pot), "{pot} is not a hopper pot");
            assert!(is_waxed_pot(pot), "{pot} is a waxed pot");
            assert_eq!(
                menu_for(pot).slots,
                menu().slots,
                "{pot} opens the two-slot basic panel"
            );
        }
    }

    #[test]
    fn the_menu_is_chosen_by_the_pot_block() {
        assert_eq!(menu_for(POT).slots.len(), BASIC_SLOT_COUNT);
        assert_eq!(menu_for(WAXED_POT).slots.len(), BASIC_SLOT_COUNT);
        assert_eq!(menu_for(HOPPER_POT).slots.len(), SLOT_COUNT);
        assert_eq!(
            menu_for(HOPPER_POT).slots,
            hopper_menu().slots,
            "the hopper pot opens the hopper panel"
        );
    }

    #[test]
    fn the_menu_is_upstream_s_two_slot_panel() {
        let screen = menu();
        assert_eq!([screen.width, screen.height], [176.0, 166.0]);
        assert_eq!(
            screen.slots,
            vec![Some(slot(80.0, 48.0)), Some(slot(80.0, 22.0))],
            "BotanyPotMenu's soil and seed slots"
        );
        assert_eq!([screen.inventory_x, screen.inventory_y], [8.0, 84.0]);
        assert!(!screen.own_labels && !screen.own_background);
    }

    #[test]
    fn a_fresh_compound_is_an_empty_pot() {
        assert_eq!(read(&Compound::new()), Saved::default());
    }

    #[test]
    fn the_saved_state_reads_back_from_the_compound_it_wrote() {
        let mut saved = Compound::new();
        let state = Saved {
            growth: 884,
            bone_meal: 17,
            soil: Some("minecraft:dirt".to_owned()),
            seed: Some("minecraft:wheat_seeds".to_owned()),
        };
        write(&mut saved, &state);
        assert_eq!(read(&saved), state);
        assert_eq!(saved.get(&KEY_GROWTH.into()), Some(&Tag::Int(884)));
        assert_eq!(saved.get(&KEY_BONE_MEAL.into()), Some(&Tag::Int(17)));
        assert_eq!(
            saved.get(&KEY_SOIL.into()),
            Some(&Tag::String("minecraft:dirt".into()))
        );
        // An emptied slot saves the empty string, which reads back as `None`.
        let mut emptied = state.clone();
        emptied.soil = None;
        write(&mut saved, &emptied);
        assert_eq!(read(&saved), emptied);
        assert_eq!(
            saved.get(&KEY_SOIL.into()),
            Some(&Tag::String("".into())),
            "the 0.1.0 shape: an empty string, not a removed key"
        );
    }

    #[test]
    fn the_info_line_is_the_one_the_e2e_asserts() {
        let empty = Sight {
            block: POT.to_owned(),
            growth: 0,
            required: 0,
            soil: None,
            seed: None,
            ready: false,
        };
        assert_eq!(
            empty.line(),
            "botanypots:terracotta_botany_pot: growth=0/0 soil=none seed=none ready=false"
        );
        let growing = Sight {
            block: POT.to_owned(),
            growth: 52,
            required: 1200,
            soil: Some("minecraft:dirt".to_owned()),
            seed: Some("minecraft:wheat_seeds".to_owned()),
            ready: false,
        };
        assert_eq!(
            growing.line(),
            "botanypots:terracotta_botany_pot: growth=52/1200 soil=minecraft:dirt \
             seed=minecraft:wheat_seeds ready=false"
        );
    }

    #[test]
    fn the_refusal_names_no_block() {
        // `/botanypots info` takes coordinates, so a non-pot answer must not echo
        // the block it found: that would turn the readout into a world probe.
        assert_eq!(NOT_A_POT, "not a botany pot");
        assert!(
            !NOT_A_POT.contains(':'),
            "the refusal must not carry a block id: {NOT_A_POT}"
        );
    }

    #[test]
    fn the_readout_needs_an_operator() {
        // A pot's soil, seed and growth at chosen coordinates is a gamemaster
        // readout, so a player without level 2 must be refused.
        assert!(!info_permitted(0), "a plain player");
        assert!(!info_permitted(1), "a moderator");
        assert!(info_permitted(INFO_LEVEL), "a gamemaster");
        assert!(info_permitted(4), "the console");
    }

    #[test]
    fn the_comparator_mirror_reads_back_and_reports_only_changes() {
        clear_signal_cache();
        let pos = [1, 2, 3];
        assert_eq!(
            signal_at("minecraft:overworld", pos),
            0,
            "nothing published yet"
        );
        assert!(
            mirror_signal("minecraft:overworld", pos, 7),
            "first publish changes"
        );
        assert_eq!(signal_at("minecraft:overworld", pos), 7);
        assert!(
            !mirror_signal("minecraft:overworld", pos, 7),
            "an equal value does not change, so an idle pot wakes nobody"
        );
        assert!(
            mirror_signal("minecraft:overworld", pos, 3),
            "a new value changes"
        );
        assert_eq!(signal_at("minecraft:overworld", pos), 3);
        assert_eq!(
            signal_at("minecraft:overworld", [1, 2, 4]),
            0,
            "keyed by position"
        );
        assert_eq!(signal_at("minecraft:the_end", pos), 0, "keyed by level");
        assert!(
            mirror_signal("minecraft:overworld", pos, 99),
            "out-of-range strengths are clamped, so this is a change from 3"
        );
        assert_eq!(signal_at("minecraft:overworld", pos), 15);
        clear_signal_cache();
        assert_eq!(
            signal_at("minecraft:overworld", pos),
            0,
            "cleared with the world"
        );
    }
}
