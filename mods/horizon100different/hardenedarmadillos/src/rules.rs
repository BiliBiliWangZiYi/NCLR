//! Pure domain rules for Hardened Armadillos (zero Horizon types; unit-tested in tests/logic).
//!
//! Clean-room reimplementation of the ATM10 Aeronautics mod `hardenedarmadillos-1.21.1-0.2.0`:
//! - `MixinArmadillo.customServerAiStep`: prevents periodic scute shedding by keeping `scuteTime`
//!   frozen at `48001` (mirrored on Horizon by emptying `minecraft:gameplay/armadillo_shed`).
//! - `MixinArmadillo.brushOffScute`: always returns `false` (mirrored on Horizon by attaching an
//!   `ItemPart` to `minecraft:brush` that denies the `brush_brush` item ability on both sides,
//!   blocking dispenser brushing of adult armadillos, and emptying `minecraft:brush/armadillo`).
//! - `IngredientModifier` (`data/hardenedarmadillos/loot_modifiers/armadillo_scute.json`):
//!   on `minecraft:entities/armadillo` death loot, with chance `1.0`, adds `1..=3`
//!   `minecraft:armadillo_scute` (`replace: false`).
//! - Clean-room tooltip replacement for the upstream JEI ingredient description (ARR_USE_JAR:
//!   no upstream lang text is copied).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "hardenedarmadillos";

/// Vanilla armadillo entity ID.
pub const ARMADILLO_ENTITY: &str = "minecraft:armadillo";

/// Vanilla armadillo scute item ID.
pub const ARMADILLO_SCUTE_ITEM: &str = "minecraft:armadillo_scute";

/// Vanilla brush item ID.
pub const BRUSH_ITEM: &str = "minecraft:brush";

/// Horizon `ItemPart::can_perform_action` ability name checked by `Armadillo.mobInteract`.
pub const BRUSH_ABILITY: &str = "brush_brush";

/// Loot table rolled by `Armadillo.customServerAiStep` when periodically shedding a scute.
pub const SHED_LOOT_TABLE: &str = "minecraft:gameplay/armadillo_shed";

/// Loot table rolled when brushing an armadillo (by player or dispenser).
pub const BRUSH_LOOT_TABLE: &str = "minecraft:brush/armadillo";

/// Loot table rolled when an armadillo is killed.
pub const DEATH_LOOT_TABLE: &str = "minecraft:entities/armadillo";

/// Probability that the bonus scute drop triggers on armadillo death (`armadillo_scute.json`).
pub const SCUTE_DROP_CHANCE: f32 = 1.0;

/// Minimum bonus scutes dropped on armadillo death (`IngredientModifier.doApply`: `nextInt(1, max + 1)`).
pub const SCUTE_DROP_MIN: i32 = 1;

/// Maximum bonus scutes dropped on armadillo death (`armadillo_scute.json`: `"max": 3`).
pub const SCUTE_DROP_MAX: i32 = 3;

/// Vanilla `LevelEvent.SOUND_DISPENSER_FAIL` returned when a dispenser refuses an action.
pub const DISPENSER_FAIL_EVENT: i32 = 1001;

/// Clean-room tooltip line shown on `minecraft:armadillo_scute`.
pub const SCUTE_TOOLTIP_TEXT: &str =
    "Hardened Armadillos: no shedding or brushing; drops 1-3 on kill.";

/// Component `#RRGGBB` tooltip color for the clean-room scute notice (warm amber/gold).
pub const SCUTE_TOOLTIP_HEX: &str = "#FFC864";

/// Sentinel line color telling Horizon's tooltip renderer to keep `TextStyle.color`.
pub const SCUTE_TOOLTIP_LINE_COLOR: u32 = u32::MAX;

/// Command usages registered by this mod.
pub const COMMAND_USAGES: &[&str] = &["hardenedarmadillos", "hardenedarmadillos info"];

/// Clean-room summary returned by `/hardenedarmadillos` and `/hardenedarmadillos info`.
pub const COMMAND_STATUS_MESSAGE: &str =
    "Hardened Armadillos active: armadillos do not shed scutes or drop them when brushed; killing an adult armadillo adds 1-3 armadillo scutes.";

/// Action to take on a loot table JSON document during server data load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootTableAction {
    /// Leave the loot table untouched.
    Keep,
    /// Clear all pools (preserving `type` and `random_sequence`).
    ClearPools,
    /// Append the bonus `1..=3` `minecraft:armadillo_scute` pool (without replacing existing pools).
    AppendArmadilloScutePool,
}

/// Checks whether a Horizon namespaced or path identifier uses only valid ASCII characters.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/'))
}

/// Decides what mutation (if any) to apply to a loot table during `loot_table_load`.
pub fn loot_table_action(table_id: &str) -> LootTableAction {
    match table_id {
        SHED_LOOT_TABLE | BRUSH_LOOT_TABLE => LootTableAction::ClearPools,
        DEATH_LOOT_TABLE => LootTableAction::AppendArmadilloScutePool,
        _ => LootTableAction::Keep,
    }
}

/// Whether `loot_drops` should suppress all dropped stacks for the given table ID.
///
/// Acts as defense-in-depth alongside emptying `minecraft:brush/armadillo` and
/// blocking player/dispenser brushing directly.
pub fn should_suppress_loot_drops(table_id: &str) -> bool {
    matches!(table_id, SHED_LOOT_TABLE | BRUSH_LOOT_TABLE)
}

/// Whether a player right-click entity interaction matches armadillo brushing.
pub fn should_block_brush_interaction(entity_kind: &str, held_item: Option<&str>) -> bool {
    entity_kind == ARMADILLO_ENTITY && held_item == Some(BRUSH_ITEM)
}

/// Evaluates `ItemPart::can_perform_action` for `minecraft:brush`.
///
/// Denies only `brush_brush` (checked by `Armadillo.mobInteract` on both server and client
/// prediction), leaving all other abilities and archaeology untouched.
pub fn can_perform_brush_action(ability: &str, default_allowed: bool) -> bool {
    if ability == BRUSH_ABILITY {
        false
    } else {
        default_allowed
    }
}

/// Whether a dispenser firing `item_id` should fail because an adult armadillo is directly in front.
pub fn should_block_dispenser_brush(item_id: &str, has_adult_armadillo_in_front: bool) -> bool {
    item_id == BRUSH_ITEM && has_adult_armadillo_in_front
}

/// Whether `item_id` should receive the clean-room Hardened Armadillos tooltip line.
pub fn should_add_scute_tooltip(item_id: &str) -> bool {
    item_id == ARMADILLO_SCUTE_ITEM
}

/// Exact unit AABB (`[min, max]`) for the block directly in front of a dispenser at `pos`.
pub fn target_block_aabb(pos: [i32; 3], facing_offset: [i32; 3]) -> ([f64; 3], [f64; 3]) {
    let x = (pos[0] + facing_offset[0]) as f64;
    let y = (pos[1] + facing_offset[1]) as f64;
    let z = (pos[2] + facing_offset[2]) as f64;
    ([x, y, z], [x + 1.0, y + 1.0, z + 1.0])
}

/// Pure mirror of upstream `IngredientModifier.doApply` roll semantics.
///
/// - `chance_roll` is a uniform float in `[0.0, 1.0)`.
/// - `count_roll` is a uniform float in `[0.0, 1.0)` mapped onto `SCUTE_DROP_MIN..=SCUTE_DROP_MAX`.
pub fn compute_bonus_scute_count(chance_roll: f32, count_roll: f32) -> u32 {
    if chance_roll > SCUTE_DROP_CHANCE {
        return 0;
    }
    let span = (SCUTE_DROP_MAX - SCUTE_DROP_MIN + 1) as f32;
    let clamped = count_roll.clamp(0.0, 0.999_999);
    let offset = (clamped * span) as i32;
    (SCUTE_DROP_MIN + offset).clamp(SCUTE_DROP_MIN, SCUTE_DROP_MAX) as u32
}

/// Vanilla loot pool JSON appended to `minecraft:entities/armadillo` (100% chance, uniform 1..=3 scutes).
pub fn armadillo_scute_pool_json() -> &'static str {
    r#"{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:armadillo_scute","functions":[{"function":"minecraft:set_count","count":{"type":"minecraft:uniform","min":1,"max":3}}]}]}"#
}

/// Dispatches `/hardenedarmadillos` and `/hardenedarmadillos info` from literal command words.
///
/// Returns `Some(message)` when the command belongs to this mod, or `None` otherwise.
pub fn command_response_words(words: &[&str]) -> Option<&'static str> {
    match words {
        [MOD_ID] | [MOD_ID, "info"] => Some(COMMAND_STATUS_MESSAGE),
        _ => None,
    }
}

/// Dispatches `/hardenedarmadillos` and `/hardenedarmadillos info` from a raw command string.
///
/// Returns `Some(message)` when the command belongs to this mod, or `None` otherwise.
pub fn command_response(command: &str) -> Option<&'static str> {
    let normalized = command.trim().strip_prefix('/').unwrap_or(command.trim());
    let words: Vec<&str> = normalized.split_whitespace().collect();
    command_response_words(&words)
}
