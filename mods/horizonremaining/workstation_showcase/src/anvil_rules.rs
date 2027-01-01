//! Workstation Showcase — Easy Anvils bonus rules (native).
//!
//! Fairer anvil costs, free renames, `&` formatting codes and iron-block anvil
//! repair, ported from the archived `archive/easy-anvils` WASM mod
//! (`src/lib.rs`). Behaviour is modelled on Easy Anvils (Fuzs, 26.3.x,
//! MPL-2.0) as a reference; no upstream code or assets are copied.
//!
//! Enchantment facts (max level, anvil cost, supported items) are read at
//! runtime from the game's own registry through the client host API
//! (`enchantments()` / `enchantment_supports()`), snapshotted in process and
//! shared with the integrated server; the package ships no game data table.
//! Compatibility still comes from `enchantments_compatible`.
//!
//! This module holds the hook bodies as free functions; `src/lib.rs`'s
//! `impl Hooks for Mod` delegates to them. The anvil result is recomputed here
//! (the same cost model as upstream's `ModAnvilMenu.createAnvilResult`) so that:
//!
//! * the vanilla 40-level "Too Expensive!" cut-off no longer hides the result
//!   (`too_expensive_limit = -1`, unlimited by default);
//! * the prior-work penalty is the limited one (increase capped at
//!   `maximum_prior_work_penalty_increase`, 4 by default), and pure
//!   renames/repairs cost no prior-work penalty;
//! * renaming is free (`free_renames = "all_items"`); Horizon refuses to take a
//!   result with an XP cost of 0, so a free rename is priced at 1 level and the
//!   level is refunded in `anvil_craft_post` (needs at least one level at click
//!   time);
//! * `&` formatting codes in a renamed item become `§` codes in the custom name;
//! * damaged/chipped anvils are repaired one stage by right-clicking with an
//!   iron block (both sides cancel, server consumes one block).
//!
//! Anvil wear (the reduced break chance 0.05 and risk-free rename-only takes)
//! lives in `src/wear_config.rs` and the `lan_anvil_note` / `anvil_used_head` /
//! `wear_reset_on_server_stop` mixins; the two wear keys are parsed with
//! [`parse_wear_settings`].
//!
//! Configuration: `config/workstation_showcase-server.toml` (or the world's
//! `serverconfig/workstation_showcase-server.toml`), hot-reloaded. All rules
//! can be switched off with `anvil_rules_enabled = false` (default `true`).
//! Other keys mirror the archived Easy Anvils config; keys not listed are
//! ignored (so an Easy Magic / render section may share the same file).

use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const MOD_ID: &str = "workstation_showcase";
const LOG_FILE: &str = "anvil-log.txt";

const DEFAULT_CONFIG: &str = r#"# Workstation Showcase — Easy Anvils bonus settings (server config:
# config/workstation_showcase-server.toml; per world: <world>/serverconfig/workstation_showcase-server.toml)
# Costs are in enchantment levels. Unknown keys are ignored.

# Enable the Easy Anvils bonus rules (cost model, free renames, formatting
# codes, iron-block anvil repair). false = every anvil hook is a no-op (vanilla
# anvil behaviour); the file is still hot-reloaded so it can be toggled live.
anvil_rules_enabled = true

# How working an item multiple times affects future operations:
# "limited" = penalty grows but each increase is capped at the value below;
# "vanilla" = penalty doubles every time; "none" = no prior-work penalty.
prior_work_penalty = "limited"
# Largest increase of the prior-work penalty per anvil operation ("limited").
maximum_prior_work_penalty_increase = 4
# How renaming/repairing pays the prior-work penalty:
# "fixed" = ignore the penalty for renames/repairs (only new enchantments pay it);
# "limited" = cap the cost just below the too-expensive limit;
# "vanilla" = pay the penalty like any other operation.
rename_and_repair_costs = "fixed"
# Do not increase the prior-work penalty for rename/repair-only operations.
penalty_free_renames_and_repairs = true
# Do not increase the prior-work penalty when combining two enchanted books.
penalty_free_enchants_for_books = true
# Highest level cost an operation may have; operations above it are refused.
# -1 disables the limit (the default); 40 is vanilla's "Too Expensive!".
too_expensive_limit = -1
# Free renaming: "all_items", "name_tags_only" or "never".
free_renames = "all_items"
# Enchanted-book enchantment costs are halved (vanilla behaviour; true).
halved_book_costs = true
# Cost per valid repair material applied to a damaged item.
repair_with_material_unit_cost = 1
# Fraction of the full durability restored per repair material (vanilla 0.25).
repair_with_material_restored_durability = 0.25
# Cost for combining two items of the same kind when the first is not full.
repair_with_other_item_cost = 2
# Fraction of the full durability given as a bonus when combining two items (vanilla 0.12).
repair_with_other_item_bonus_durability = 0.12
# Allow repairing a damaged/chipped anvil with an iron block (one stage per block).
anvil_repairing = true
# Chance (0.0-1.0) that a survival anvil take wears the anvil a stage (or breaks
# a damaged one). Vanilla is 0.12; 0.0 never wears. `anvil_rules_enabled = false`
# keeps vanilla.
anvil_break_chance = 0.05
# A rename-only take (no right input) never wears the anvil. Renaming together
# with a repair or enchantment still wears it as usual.
risk_free_anvil_renaming = true
# `&` formatting codes in renamed items become `§` codes.
renaming_supports_formatting = true
# Write anvil operation lines to the mod's own data file (anvil-log.txt;
# default true). false skips every log read/write, including the per-keystroke
# update lines of the rename box.
log_anvil_operations = true

# Easy Magic: the re-roll button and the enchanting power around the table.
# Defaults match upstream Easy Magic and 0.3.0 behaviour. These keys are
# independent of `anvil_rules_enabled` (that switch only covers the anvil).
# Show the re-roll button and accept its button 4; false hides the button and
# makes the server refuse a re-roll without charging anything.
reroll_enchantments = true
# Lapis lazuli per re-roll (0-64); 0 needs no lapis.
reroll_catalyst_cost = 1
# Experience points per re-roll (minimum 0); 0 costs no experience.
reroll_experience_points_cost = 5
# Lenient bookshelves: a shelf two blocks out counts unless the block half way
# is a full block. false uses the vanilla bookshelf count instead.
lenient_bookshelves = true
# Chiseled bookshelf power: NONE (vanilla), FACING (towards the table) or ALL.
chiseled_bookshelf_enchanting_power = "FACING"
"#;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PriorWork {
    Limited,
    Vanilla,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RenameRepair {
    Fixed,
    Limited,
    Vanilla,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FreeRenames {
    Never,
    AllItems,
    NameTagsOnly,
}

/// `chiseled_bookshelf_enchanting_power`: whether chiseled bookshelves give
/// power, and whether they have to face the enchanting table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChiseledPower {
    None,
    Facing,
    All,
}

/// The five Easy Magic settings, as read by the injected client/server modules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EasyMagic {
    pub reroll_enchantments: bool,
    pub reroll_catalyst_cost: u32,
    pub reroll_experience_points_cost: i32,
    pub lenient_bookshelves: bool,
    pub chiseled_bookshelf_enchanting_power: ChiseledPower,
}

impl EasyMagic {
    /// The one re-roll affordability rule shared by the server and the client
    /// button: enabled, creative free, or the catalyst and experience points
    /// are covered. A zero cost never needs its ingredient/points.
    pub fn reroll_affordable(&self, creative: bool, lapis: u32, total_xp: i32) -> bool {
        self.reroll_enchantments
            && (creative
                || (lapis >= self.reroll_catalyst_cost
                    && total_xp >= self.reroll_experience_points_cost))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Settings {
    enabled: bool,
    prior_work_penalty: PriorWork,
    maximum_prior_work_penalty_increase: i32,
    rename_and_repair_costs: RenameRepair,
    penalty_free_renames_and_repairs: bool,
    penalty_free_enchants_for_books: bool,
    too_expensive_limit: i32,
    free_renames: FreeRenames,
    halved_book_costs: bool,
    repair_with_material_unit_cost: i32,
    repair_with_material_restored_durability: f64,
    repair_with_other_item_cost: i32,
    repair_with_other_item_bonus_durability: f64,
    anvil_repairing: bool,
    renaming_supports_formatting: bool,
    log_anvil_operations: bool,
    reroll_enchantments: bool,
    reroll_catalyst_cost: u32,
    reroll_experience_points_cost: i32,
    lenient_bookshelves: bool,
    chiseled_bookshelf_enchanting_power: ChiseledPower,
}

impl Settings {
    const DEFAULT: Self = Self {
        enabled: true,
        prior_work_penalty: PriorWork::Limited,
        maximum_prior_work_penalty_increase: 4,
        rename_and_repair_costs: RenameRepair::Fixed,
        penalty_free_renames_and_repairs: true,
        penalty_free_enchants_for_books: true,
        too_expensive_limit: -1,
        free_renames: FreeRenames::AllItems,
        halved_book_costs: true,
        repair_with_material_unit_cost: 1,
        repair_with_material_restored_durability: 0.25,
        repair_with_other_item_cost: 2,
        repair_with_other_item_bonus_durability: 0.12,
        anvil_repairing: true,
        renaming_supports_formatting: true,
        log_anvil_operations: true,
        reroll_enchantments: true,
        reroll_catalyst_cost: 1,
        reroll_experience_points_cost: 5,
        lenient_bookshelves: true,
        chiseled_bookshelf_enchanting_power: ChiseledPower::Facing,
    };
}

static CONFIG: Mutex<Settings> = Mutex::new(Settings::DEFAULT);

fn settings() -> Settings {
    CONFIG.lock().map(|c| *c).unwrap_or(Settings::DEFAULT)
}

/// The current Easy Magic settings (the loaded server config; defaults before
/// a world loads). The injected client and server modules read this each time
/// they draw the button, check a click, roll offers or count bookshelves, so a
/// hot reload takes effect on both sides of the integrated server at once.
pub fn easy_magic() -> EasyMagic {
    let cfg = settings();
    EasyMagic {
        reroll_enchantments: cfg.reroll_enchantments,
        reroll_catalyst_cost: cfg.reroll_catalyst_cost,
        reroll_experience_points_cost: cfg.reroll_experience_points_cost,
        lenient_bookshelves: cfg.lenient_bookshelves,
        chiseled_bookshelf_enchanting_power: cfg.chiseled_bookshelf_enchanting_power,
    }
}

/// Whether the client should send literal `§` codes from the anvil rename box
/// as `&` codes (the mod turns them back into `§` when it models the result):
/// only on the integrated server owner's client, with the rules and `&`
/// formatting enabled and the enchantment snapshot available. Elsewhere
/// (LAN guest, dedicated server, rules off) the rename packet is left exactly
/// as Horizon's vanilla path expects, so no `&` text can leak into an item.
pub fn preserve_section_names() -> bool {
    let cfg = settings();
    INTEGRATED_SERVER.load(Ordering::Relaxed)
        && cfg.enabled
        && cfg.renaming_supports_formatting
        && runtime_enchantments().is_some()
}

/// What an `anvil_update` priced at 1 level only because `model.cost == 0`
/// (a free rename) and therefore has to give that level back after the craft.
/// The ticket names the exact player, block, inputs and output, so a vanilla
/// rename on a LAN guest or dedicated server (where the bonus did not run)
/// can never be refunded and a later unrelated craft cannot consume it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FreeRenameTicket {
    player: u128,
    pos: [i32; 3],
    left: Option<String>,
    right: Option<String>,
    output: String,
}

/// Pending refunds, one per `(player, block)`: an integrated host and a
/// second player with an open anvil at the same time each keep their own
/// ticket instead of overwriting one another. Only the integrated server's
/// owner is eligible today, but keying by both costs nothing and stays
/// correct should that gate widen. The list is tiny (one entry per open
/// anvil whose last server-side result was a free rename).
static FREE_RENAME_TICKETS: Mutex<Vec<FreeRenameTicket>> = Mutex::new(Vec::new());

/// The level cost the menu sees and whether that level is a free-rename
/// refund due after the craft. Horizon refuses a result whose XP cost is 0,
/// so a 0-cost model is priced at 1; only an actual rename-only model (the
/// `free_rename` bit, i.e. no enchant/repair operation) is refunded.
fn price_free_rename(model_cost: i32, has_output: bool, free_rename: bool) -> (i32, bool) {
    if has_output && model_cost == 0 {
        (1, free_rename)
    } else {
        (model_cost, false)
    }
}

fn stack_snbt(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    host.item_to_snbt(stack)
}

fn option_stack_snbt(host: &dyn Host, stack: Option<&ItemStack>) -> Option<Option<String>> {
    match stack {
        None => Some(None),
        Some(stack) => stack_snbt(host, stack).map(Some),
    }
}

fn free_rename_ticket(
    host: &dyn Host,
    player: u128,
    pos: [i32; 3],
    left: Option<&ItemStack>,
    right: Option<&ItemStack>,
    output: &ItemStack,
) -> Option<FreeRenameTicket> {
    Some(FreeRenameTicket {
        player,
        pos,
        left: option_stack_snbt(host, left)?,
        right: option_stack_snbt(host, right)?,
        output: stack_snbt(host, output)?,
    })
}

fn record_free_rename(ticket: FreeRenameTicket) {
    if let Ok(mut tickets) = FREE_RENAME_TICKETS.lock() {
        tickets.retain(|t| (t.player, t.pos) != (ticket.player, ticket.pos));
        tickets.push(ticket);
    }
}

fn clear_free_rename_at(player: u128, pos: [i32; 3]) {
    if let Ok(mut tickets) = FREE_RENAME_TICKETS.lock() {
        tickets.retain(|t| (t.player, t.pos) != (player, pos));
    }
}

fn clear_free_rename() {
    if let Ok(mut tickets) = FREE_RENAME_TICKETS.lock() {
        tickets.clear();
    }
}

/// Claim the refund only when the ticket is exactly this craft and still
/// pending; a mismatch leaves the stored ticket alone (it will be replaced
/// by the next `anvil_update`).
fn take_matching_free_rename(ticket: &FreeRenameTicket) -> bool {
    let Ok(mut tickets) = FREE_RENAME_TICKETS.lock() else {
        return false;
    };
    let Some(index) = tickets.iter().position(|t| t == ticket) else {
        return false;
    };
    tickets.remove(index);
    true
}

fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    for (i, ch) in line.char_indices() {
        match ch {
            '"' => in_string = !in_string,
            '#' if !in_string => return &line[..i],
            _ => {}
        }
    }
    line
}

/// The one boolean syntax both `parse_config` and `parse_wear_settings` use:
/// exactly `true` or `false` (quotes already trimmed), anything else is
/// invalid and keeps the previous/default value.
fn parse_bool(unquoted: &str) -> Option<bool> {
    match unquoted {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_config(text: &str) -> Settings {
    let mut cfg = Settings::DEFAULT;
    for line in text.lines() {
        let line = strip_comment(line).trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        let unquoted = value.trim_matches('"');
        let bool_value = parse_bool(unquoted);
        match key {
            "anvil_rules_enabled" => {
                if let Some(v) = bool_value {
                    cfg.enabled = v;
                }
            }
            "prior_work_penalty" => match unquoted {
                "limited" => cfg.prior_work_penalty = PriorWork::Limited,
                "vanilla" => cfg.prior_work_penalty = PriorWork::Vanilla,
                "none" => cfg.prior_work_penalty = PriorWork::None,
                _ => {}
            },
            "maximum_prior_work_penalty_increase" => {
                if let Ok(v) = unquoted.parse::<i32>() {
                    cfg.maximum_prior_work_penalty_increase = v.max(1);
                }
            }
            "rename_and_repair_costs" => match unquoted {
                "fixed" => cfg.rename_and_repair_costs = RenameRepair::Fixed,
                "limited" => cfg.rename_and_repair_costs = RenameRepair::Limited,
                "vanilla" => cfg.rename_and_repair_costs = RenameRepair::Vanilla,
                _ => {}
            },
            "penalty_free_renames_and_repairs" => {
                if let Some(v) = bool_value {
                    cfg.penalty_free_renames_and_repairs = v;
                }
            }
            "penalty_free_enchants_for_books" => {
                if let Some(v) = bool_value {
                    cfg.penalty_free_enchants_for_books = v;
                }
            }
            "too_expensive_limit" => {
                if let Ok(v) = unquoted.parse::<i32>() {
                    cfg.too_expensive_limit = v;
                }
            }
            "free_renames" => match unquoted {
                "all_items" => cfg.free_renames = FreeRenames::AllItems,
                "name_tags_only" => cfg.free_renames = FreeRenames::NameTagsOnly,
                "never" => cfg.free_renames = FreeRenames::Never,
                _ => {}
            },
            "halved_book_costs" => {
                if let Some(v) = bool_value {
                    cfg.halved_book_costs = v;
                }
            }
            "repair_with_material_unit_cost" => {
                if let Ok(v) = unquoted.parse::<i32>() {
                    cfg.repair_with_material_unit_cost = v.max(0);
                }
            }
            "repair_with_material_restored_durability" => {
                if let Ok(v) = unquoted.parse::<f64>() {
                    cfg.repair_with_material_restored_durability = v.clamp(0.0, 1.0);
                }
            }
            "repair_with_other_item_cost" => {
                if let Ok(v) = unquoted.parse::<i32>() {
                    cfg.repair_with_other_item_cost = v.max(0);
                }
            }
            "repair_with_other_item_bonus_durability" => {
                if let Ok(v) = unquoted.parse::<f64>() {
                    cfg.repair_with_other_item_bonus_durability = v.clamp(0.0, 1.0);
                }
            }
            "anvil_repairing" => {
                if let Some(v) = bool_value {
                    cfg.anvil_repairing = v;
                }
            }
            "renaming_supports_formatting" => {
                if let Some(v) = bool_value {
                    cfg.renaming_supports_formatting = v;
                }
            }
            "log_anvil_operations" => {
                if let Some(v) = bool_value {
                    cfg.log_anvil_operations = v;
                }
            }
            "reroll_enchantments" => {
                if let Some(v) = bool_value {
                    cfg.reroll_enchantments = v;
                }
            }
            "reroll_catalyst_cost" => {
                if let Ok(v) = unquoted.parse::<i32>() {
                    cfg.reroll_catalyst_cost = v.clamp(0, 64) as u32;
                }
            }
            "reroll_experience_points_cost" => {
                if let Ok(v) = unquoted.parse::<i32>() {
                    cfg.reroll_experience_points_cost = v.max(0);
                }
            }
            "lenient_bookshelves" => {
                if let Some(v) = bool_value {
                    cfg.lenient_bookshelves = v;
                }
            }
            "chiseled_bookshelf_enchanting_power" => match unquoted {
                "NONE" => cfg.chiseled_bookshelf_enchanting_power = ChiseledPower::None,
                "FACING" => cfg.chiseled_bookshelf_enchanting_power = ChiseledPower::Facing,
                "ALL" => cfg.chiseled_bookshelf_enchanting_power = ChiseledPower::All,
                _ => {}
            },
            // anvil_break_chance / risk_free_anvil_renaming are read from the
            // server config by the wear override (`src/wear_config.rs`), not by
            // this cost model; leave the settings alone here.
            _ => {}
        }
    }
    cfg
}

/// Parse the anvil-wear keys from a server config text with the same line,
/// comment and boolean rules as [`parse_config`]: `#` only starts a comment
/// outside quotes; a boolean is exactly `true` or `false` (optionally quoted);
/// an invalid value keeps the previous/default value; a repeated key replaces
/// it; unknown keys are ignored. The return is
/// `(anvil_rules_enabled, anvil_break_chance, risk_free_anvil_renaming)`.
/// The `ws_config` support module calls this so the wear override and the mod
/// hooks can never disagree on a config value.
pub fn parse_wear_settings(text: &str) -> (bool, f32, bool) {
    let mut enabled = true;
    let mut chance = 0.05f32;
    let mut risk_free = true;
    for line in text.lines() {
        let line = strip_comment(line).trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let unquoted = value.trim_matches('"');
        let bool_value = parse_bool(unquoted);
        match key.trim() {
            "anvil_rules_enabled" => {
                if let Some(v) = bool_value {
                    enabled = v;
                }
            }
            "anvil_break_chance" => {
                if let Ok(v) = unquoted.parse::<f32>()
                    && v.is_finite()
                {
                    chance = v.clamp(0.0, 1.0);
                }
            }
            "risk_free_anvil_renaming" => {
                if let Some(v) = bool_value {
                    risk_free = v;
                }
            }
            _ => {}
        }
    }
    (enabled, chance, risk_free)
}

// ---------------------------------------------------------------- diagnostics

/// Appends one line to `horizon-mod-data/workstation_showcase/anvil-log.txt` in the game
/// directory. The log is the mod's own evidence trail; it is capped at 120 KiB.
fn log_line(host: &dyn ServerHost, message: &str) {
    if !settings().log_anvil_operations {
        return;
    }
    let Ok(path) = ConfigPath::new(LOG_FILE) else {
        return;
    };
    let files = host.data_files();
    let mut text = files
        .read(&path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    if text.len() > 120_000 {
        text.clear();
    }
    text.push_str(message);
    text.push('\n');
    let _ = files.write(&path, text.as_bytes());
}

/// The item's registry id. The guest's resolved-key table does not always hold
/// the engine's load-owned keys, so fall back to the stack's SNBT (`id`).
fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    if let Some(id) = mod_api::__private::item_key_id(stack.item()) {
        return id.to_string();
    }
    let Some(snbt) = host.item_to_snbt(stack) else {
        return String::new();
    };
    let Some(start) = snbt.find("id:\"") else {
        return String::new();
    };
    let rest = &snbt[start + 4..];
    rest[..rest.find('"').unwrap_or(0)].to_string()
}

fn describe(host: &dyn Host, stack: &ItemStack) -> String {
    format!(
        "{}x{}[dmg={},rc={},ench={:?},name={:?}]",
        item_id(host, stack),
        stack.count(),
        stack.damage(),
        repair_cost(stack),
        stack.enchantments(),
        custom_name_raw(stack),
    )
}

// ---------------------------------------------------------------- item helpers

fn patch_of(stack: &ItemStack) -> Compound {
    stack
        .components()
        .map(|c| c.as_nbt().clone())
        .unwrap_or_default()
}

fn patch_has(stack: &ItemStack, id: &str) -> bool {
    let Some(components) = stack.components() else {
        return false;
    };
    let patch = components.as_nbt();
    let removed = format!("!{id}");
    patch.get(&id.into()).is_some() && patch.get(&removed.as_str().into()).is_none()
}

fn patch_removed(stack: &ItemStack, id: &str) -> bool {
    let Some(components) = stack.components() else {
        return false;
    };
    let removed = format!("!{id}");
    components.as_nbt().get(&removed.as_str().into()).is_some()
}

fn tag_u32(tag: &Tag) -> Option<u32> {
    match tag {
        Tag::Byte(v) => u32::try_from(*v).ok(),
        Tag::Short(v) => u32::try_from(*v).ok(),
        Tag::Int(v) => u32::try_from(*v).ok(),
        Tag::Long(v) => u32::try_from(*v).ok(),
        Tag::Float(bits) => Some(f32::from_bits(*bits) as u32),
        Tag::Double(bits) => Some(f64::from_bits(*bits) as u32),
        _ => None,
    }
}

fn repair_cost(stack: &ItemStack) -> u32 {
    patch_of(stack)
        .get(&"minecraft:repair_cost".into())
        .and_then(tag_u32)
        .unwrap_or(0)
}

fn custom_name_raw(stack: &ItemStack) -> Option<String> {
    match patch_of(stack).get(&"minecraft:custom_name".into()) {
        Some(Tag::String(text)) => Some(text.to_string_lossy()),
        Some(other) => Some(format!("{other:?}")),
        None => None,
    }
}

fn has_custom_name(stack: &ItemStack) -> bool {
    patch_has(stack, "minecraft:custom_name")
}

fn can_store_enchantments(stack: &ItemStack, is_book_stack: bool) -> bool {
    if is_book_stack {
        !patch_removed(stack, "minecraft:stored_enchantments")
    } else {
        !patch_removed(stack, "minecraft:enchantments")
    }
}

fn has_stored_enchantments(host: &dyn Host, stack: &ItemStack) -> bool {
    item_id(host, stack) == "minecraft:enchanted_book"
        || !stack.stored_enchantments().is_empty()
        || patch_has(stack, "minecraft:stored_enchantments")
}

/// `ItemStack.isDamageableItem` after this stack's components.
fn damageable(host: &dyn Host, stack: &ItemStack) -> bool {
    ItemResource::of(stack).damageable(host)
}

fn max_damage(host: &dyn Host, stack: &ItemStack) -> u32 {
    let resource = ItemResource::of(stack);
    let id = match ComponentId::new("minecraft:max_damage") {
        Some(id) => id,
        None => return 0,
    };
    resource
        .value(host, &id)
        .as_ref()
        .and_then(tag_u32)
        .or_else(|| host.max_damage(stack.item()))
        .unwrap_or(0)
}

fn damage_value(stack: &ItemStack) -> u32 {
    stack.damage()
}

fn set_damage_value(stack: &mut ItemStack, damage: u32) {
    stack.set_damage(damage);
}

fn is_blank(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

fn free_rename_applies(cfg: &Settings, item: &str) -> bool {
    match cfg.free_renames {
        FreeRenames::Never => false,
        FreeRenames::AllItems => true,
        FreeRenames::NameTagsOnly => item == "minecraft:name_tag",
    }
}

fn free_rename_cost(cfg: &Settings, item: &str) -> i32 {
    if free_rename_applies(cfg, item) { 0 } else { 1 }
}

fn increased_repair_cost(cost: u32) -> u32 {
    ((u64::from(cost) * 2 + 1).min(i32::MAX as u64)) as u32
}

/// `PriorWorkPenalty` operator from Easy Anvils: LIMITED maps the item's
/// repair cost to its number of prior repairs and grows the penalty by at most
/// `maximum_prior_work_penalty_increase` per operation.
fn apply_prior_work_penalty(cfg: &Settings, repair_cost: u32) -> u32 {
    match cfg.prior_work_penalty {
        PriorWork::None => 0,
        PriorWork::Vanilla => repair_cost,
        PriorWork::Limited => {
            let mut value = repair_cost.saturating_add(1);
            let mut prior_repairs = 0u32;
            while value >= 2 {
                value /= 2;
                prior_repairs += 1;
            }
            let cap = cfg.maximum_prior_work_penalty_increase.max(1) as u32;
            let mut penalty = 0u32;
            for _ in 0..prior_repairs {
                penalty += (penalty + 1).min(cap);
            }
            penalty
        }
    }
}

fn set_level(levels: &mut Vec<(String, u32)>, id: &str, level: u32) {
    if let Some(entry) = levels.iter_mut().find(|(existing, _)| existing == id) {
        entry.1 = level;
    } else {
        levels.push((id.to_string(), level));
    }
}

fn crafting_enchantments(stack: &ItemStack, is_book_stack: bool) -> Vec<(String, u32)> {
    if is_book_stack {
        stack.stored_enchantments()
    } else {
        stack.enchantments()
    }
}

/// `&` formatting codes (`&0`-`&f`, `&k`-`&o`, `&r`) become `§` codes.
fn apply_formatting(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&'
            && let Some(&next) = chars.peek()
        {
            let lower = next.to_ascii_lowercase();
            if matches!(lower, '0'..='9' | 'a'..='f' | 'k'..='o' | 'r') {
                out.push('§');
                out.push(lower);
                chars.next();
                continue;
            }
        }
        out.push(ch);
    }
    out
}

/// Compare legacy names with their `§` code letters case-folded, so `§A` and
/// `§a` (the same colour) compare equal while visible characters keep their
/// case.
fn canonical_legacy_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars();
    while let Some(ch) = chars.next() {
        out.push(ch);
        if ch == '§' {
            match chars.next() {
                Some(code) => out.push(code.to_ascii_lowercase()),
                None => break,
            }
        }
    }
    out
}

fn clean_patch(patch: &mut Compound) {
    // Damage is carried in `ItemStack`'s own field; keep it out of the patch we
    // rebuild so `set_components` cannot see a conflicting damage entry.
    for key in ["minecraft:damage", "!minecraft:damage"] {
        patch.remove(&key.into());
    }
}

// ------------------------------------------------- runtime enchantment data
//
// `max_level`, `anvil_cost` and `supported_items` used to be a generated
// table in the package (`enchant_data.rs`). The package must not ship game
// data, so the same facts are read from the running game instead:
//
// * `Game::enchantments()` lists every registered enchantment with its
//   `max_level` and `anvil_cost`;
// * `Game::enchantment_supports(id, item)` answers
//   `Enchantment.isSupportedItem` for an item key.
//
// The host API only exposes these on the client (`ItemsClientHost`,
// `#[access(ClientSetup)]`), while the anvil hook runs on the server in
// single player and on LAN/dedicated servers. The mod therefore keeps two
// snapshots of the same registry facts:
//
// * the **client** snapshot (`RUNTIME_ENCHANTS`), built in `client_setup` /
//   `client_tick_pre` / `tags_updated`, which the client-side prediction
//   reads;
// * the **server** snapshot (`SERVER_ENCHANTS`), built from the server game's
//   own tables at the start of `station_changed` and `lan_station_created`
//   (the injected `refresh_server_facts` helper calls
//   [`refresh_server_enchantments`]), which the `HostSide::Server` anvil hook
//   reads.
//
// The server game's `item_enchantments()` / `items()` come from its
// `world_tables`; a singleplayer `/reload` replaces them, while the owner
// client keeps its login-time synced facts (Horizon does not resync
// data-driven enchantment definitions to the singleplayer client). Reading
// the server snapshot on the server side is what makes the anvil model follow
// `/reload`. `ItemKey` is a process-local registry slot, so the cached item
// keys mean the same thing on both sides.
//
// The anvil bonus itself still runs only for the singleplayer owner on the
// integrated server (`eligible` in `anvil_update`); the snapshots only change
// where the facts come from.

#[derive(Clone, Copy)]
struct EnchantFacts {
    max_level: u32,
    anvil_cost: u32,
}

struct RuntimeEnchantments {
    /// `(id, max_level, anvil_cost)` in registry order: a cheap identity for
    /// `client_tick_pre` to notice a registry change without rebuilding.
    signature: Vec<(String, u32, u32)>,
    /// Enchantment id -> the two cost-model facts, for `minecraft:` ids.
    facts: HashMap<String, EnchantFacts>,
    /// Enchantment id -> items `Enchantment.isSupportedItem` accepts.
    supported: HashMap<String, HashSet<ItemKey>>,
}

impl RuntimeEnchantments {
    fn def(&self, id: &str) -> Option<EnchantFacts> {
        self.facts.get(id).copied()
    }

    fn supports(&self, id: &str, item: ItemKey) -> bool {
        self.supported
            .get(id)
            .is_some_and(|items| items.contains(&item))
    }
}

static RUNTIME_ENCHANTS: Mutex<Option<Arc<RuntimeEnchantments>>> = Mutex::new(None);
/// Whether the client's server is the single player window's own
/// (`TagsUpdateCause::ClientPacketReceived { integrated_server }`).
static INTEGRATED_SERVER: AtomicBool = AtomicBool::new(false);
/// Whether the client received updated tags/data since the snapshot was built.
/// The `(id, max_level, anvil_cost)` signature cannot see a changed
/// `supported_items` set, so `tags_updated` marks the snapshot stale and the
/// next `client_tick_pre` rebuilds it even when the signature is unchanged.
static SNAPSHOT_DIRTY: AtomicBool = AtomicBool::new(false);

fn mark_snapshot_dirty() {
    SNAPSHOT_DIRTY.store(true, Ordering::Release);
}

fn take_snapshot_dirty() -> bool {
    SNAPSHOT_DIRTY.swap(false, Ordering::AcqRel)
}

fn runtime_enchantments() -> Option<Arc<RuntimeEnchantments>> {
    RUNTIME_ENCHANTS.lock().ok().and_then(|slot| slot.clone())
}

fn clear_runtime_enchantments() {
    if let Ok(mut slot) = RUNTIME_ENCHANTS.lock() {
        *slot = None;
    }
}

/// The server's own snapshot of the same facts: the integrated/dedicated
/// server game's `item_enchantments()` / `items()` (that game's `remote` is
/// `None`). Rebuilt from the server tables at the start of `station_changed`
/// and `lan_station_created`, before the anvil result is computed.
static SERVER_ENCHANTS: Mutex<Option<Arc<RuntimeEnchantments>>> = Mutex::new(None);
/// Whether a server data load happened since `SERVER_ENCHANTS` was built
/// (`TagsUpdateCause::ServerDataLoad`: world start or `/reload`). The
/// `(id, max_level, anvil_cost)` signature cannot see a changed
/// `supported_items` set, so the next server refresh rebuilds while stale.
static SERVER_SNAPSHOT_DIRTY: AtomicBool = AtomicBool::new(true);

fn mark_server_snapshot_dirty() {
    SERVER_SNAPSHOT_DIRTY.store(true, Ordering::Release);
}

fn server_enchantments() -> Option<Arc<RuntimeEnchantments>> {
    SERVER_ENCHANTS.lock().ok().and_then(|slot| slot.clone())
}

fn clear_server_enchantments() {
    if let Ok(mut slot) = SERVER_ENCHANTS.lock() {
        *slot = None;
    }
    mark_server_snapshot_dirty();
}

/// Whether the server snapshot is missing or stale for the registry `infos`
/// describes: a different `(id, max_level, anvil_cost)` signature, or a server
/// data load (`/reload`) since the last build. An empty signature is never
/// stale: a transient unreadable registry must not replace a good snapshot.
pub fn server_snapshot_stale(infos: &[EnchantmentInfo]) -> bool {
    let signature = runtime_signature(infos);
    !signature.is_empty() && server_snapshot_needs_rebuild(&signature)
}

fn server_snapshot_needs_rebuild(signature: &[(String, u32, u32)]) -> bool {
    SERVER_SNAPSHOT_DIRTY.load(Ordering::Acquire)
        || SERVER_ENCHANTS
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|table| table.signature != signature))
            .unwrap_or(true)
}

/// Rebuilds the server-side snapshot from the server game's registries.
/// `supported` holds, for each `minecraft:` enchantment id, the items the
/// server's current `item_enchantments()` accepts (`Enchantment.isSupportedItem`);
/// non-`minecraft:` ids are ignored, as in the client snapshot. A no-op while
/// the signature is unchanged and no server data load was announced since the
/// last build (the injected helper checks [`server_snapshot_stale`] before
/// collecting the item cross-product).
pub fn refresh_server_enchantments(
    infos: &[EnchantmentInfo],
    supported: &[(String, Vec<ItemKey>)],
) {
    let signature = runtime_signature(infos);
    if signature.is_empty() || !server_snapshot_needs_rebuild(&signature) {
        return;
    }
    // Consume the data-load notice; if the snapshot cannot be stored, keep it
    // pending so the next refresh retries (as `client_tick_pre` does).
    let dirty = SERVER_SNAPSHOT_DIRTY.swap(false, Ordering::AcqRel);
    let mut facts = HashMap::with_capacity(signature.len());
    for info in infos {
        if !info.id.starts_with("minecraft:") {
            continue;
        }
        facts.insert(
            info.id.clone(),
            EnchantFacts {
                max_level: info.max_level,
                anvil_cost: info.anvil_cost,
            },
        );
    }
    let supported = supported
        .iter()
        .filter(|(id, _)| id.starts_with("minecraft:"))
        .map(|(id, items)| (id.clone(), items.iter().copied().collect()))
        .collect();
    let table = RuntimeEnchantments {
        signature,
        facts,
        supported,
    };
    match SERVER_ENCHANTS.lock() {
        Ok(mut slot) => *slot = Some(Arc::new(table)),
        Err(_) if dirty => mark_server_snapshot_dirty(),
        Err(_) => {}
    }
}

fn runtime_signature(infos: &[EnchantmentInfo]) -> Vec<(String, u32, u32)> {
    infos
        .iter()
        .filter(|info| info.id.starts_with("minecraft:"))
        .map(|info| (info.id.clone(), info.max_level, info.anvil_cost))
        .collect()
}

/// Builds the snapshot from the client's registries. Only `minecraft:` named
/// enchantments are modelled: a modded or data-pack enchantment keeps the old
/// policy (the merge is left to vanilla, the hook keeps vanilla's result).
fn build_runtime_enchantments(
    host: &dyn ClientHost,
    infos: &[EnchantmentInfo],
) -> Option<RuntimeEnchantments> {
    let signature = runtime_signature(infos);
    if signature.is_empty() {
        return None;
    }
    let items: Vec<ItemKey> = host
        .item_ids()
        .iter()
        .filter_map(|id| host.item_key(id))
        .collect();
    let mut facts = HashMap::with_capacity(signature.len());
    let mut supported = HashMap::with_capacity(signature.len());
    for info in infos {
        if !info.id.starts_with("minecraft:") {
            continue;
        }
        facts.insert(
            info.id.clone(),
            EnchantFacts {
                max_level: info.max_level,
                anvil_cost: info.anvil_cost,
            },
        );
        let accepted: HashSet<ItemKey> = items
            .iter()
            .copied()
            .filter(|item| host.enchantment_supports(&info.id, *item))
            .collect();
        supported.insert(info.id.clone(), accepted);
    }
    Some(RuntimeEnchantments {
        signature,
        facts,
        supported,
    })
}

fn refresh_runtime_enchantments(host: &dyn ClientHost) {
    let infos = host.enchantments();
    // Keep an existing snapshot when the registry is not readable yet: a
    // transient empty read must not leave the anvil hooks without facts.
    if let Some(table) = build_runtime_enchantments(host, &infos)
        && let Ok(mut slot) = RUNTIME_ENCHANTS.lock()
    {
        *slot = Some(Arc::new(table));
    }
}

/// `client_setup`: the client has started and its enchantment and item
/// registries are readable. Snapshot them once so the first anvil interaction
/// on the integrated server already has the facts.
pub(crate) fn client_setup(host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
    refresh_runtime_enchantments(host);
}

/// `client_tick_pre`: rebuild when the enchantment registry changed (a data
/// pack reload, or joining a server with other enchantments), or when
/// `tags_updated` marked the snapshot stale (a `/reload` or server data sync
/// can change `supported_items` without changing the signature). One
/// `enchantments()` read and one atomic load per tick; the item cross-product
/// only on a change.
pub(crate) fn client_tick_pre(host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
    let infos = host.enchantments();
    let signature = runtime_signature(&infos);
    if signature.is_empty() {
        // An unreadable or empty registry after a tags notice (joining a
        // server without the enchantments the snapshot holds) must not leave
        // the previous server's facts answering; a transient empty read
        // without a notice keeps the existing snapshot, as at setup.
        if take_snapshot_dirty() {
            clear_runtime_enchantments();
        }
        return;
    }
    let dirty = take_snapshot_dirty();
    let unchanged = !dirty
        && RUNTIME_ENCHANTS
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|table| table.signature == signature))
            .unwrap_or(false);
    if !unchanged {
        let table = build_runtime_enchantments(host, &infos).map(Arc::new);
        if let Ok(mut slot) = RUNTIME_ENCHANTS.lock() {
            *slot = table;
        } else if dirty {
            // Keep the retry pending if the snapshot could not be replaced.
            mark_snapshot_dirty();
        }
    }
}

/// `tags_updated`: a client received its server's tags (login or an update in
/// play). Remember whether that server is the single player window's own.
/// The registry itself is not readable in this phase (a call is refused), so
/// the snapshot is marked stale here and rebuilt on the next `client_tick_pre`
/// (when its signature changes, or unconditionally while stale, which covers
/// a data pack changing only an enchantment's `supported_items`).
///
/// On the server the same notice means the server's own tables were (re)loaded
/// (world start, or `/reload` in play): mark the server snapshot stale so the
/// next `station_changed` / `lan_station_created` refresh rebuilds it from
/// them, even when the signature is unchanged.
pub(crate) fn tags_updated(host: HostSide<'_>, event: &mut TagsUpdatedEvent) {
    match host {
        HostSide::Server(_) => {
            if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
                mark_server_snapshot_dirty();
            }
        }
        HostSide::Client(_) => {
            mark_snapshot_dirty();
            if let TagsUpdateCause::ClientPacketReceived { integrated_server } = event.cause {
                INTEGRATED_SERVER.store(integrated_server, Ordering::Relaxed);
            }
        }
    };
}

/// `client_player_logging_out`: the client is leaving its world or server.
/// Drop per-connection state so nothing from the previous world can answer
/// for the next one: the integrated-server flag, the enchantment snapshot,
/// the pending stale marker and any free-rename refund ticket. The next
/// login's `tags_updated` and `client_tick_pre` rebuild the snapshot.
pub(crate) fn client_logged_out() {
    INTEGRATED_SERVER.store(false, Ordering::Relaxed);
    SNAPSHOT_DIRTY.store(false, Ordering::Release);
    clear_runtime_enchantments();
    clear_server_enchantments();
    clear_free_rename();
}

// ---------------------------------------------------------------- anvil model

/// The result of running Easy Anvils' cost model on the anvil inputs.
struct Model {
    output: Option<ItemStack>,
    /// Level cost; `0` with an output means a free rename, which Horizon
    /// cannot take, so the hook prices it at 1 and refunds it after the craft.
    cost: i32,
    material_cost: u32,
    only_renaming: bool,
    free_rename: bool,
    enchant_op: i32,
    repair_op: i32,
    rename_op: i32,
}

/// Recomputes the anvil result and cost like upstream's `ModAnvilMenu`:
/// vanilla's merge semantics (repair, combine, enchant, rename) with Easy
/// Anvils' cost rules. Returns `None` when vanilla would produce no result
/// (invalid repair, incompatible enchantments, no change).
fn compute_anvil(
    host: &dyn Host,
    cfg: &Settings,
    table: &RuntimeEnchantments,
    left: &ItemStack,
    right: Option<&ItemStack>,
    name: Option<&str>,
    creative: bool,
) -> Option<Model> {
    let left_id = item_id(host, left);
    let left_book = left_id == "minecraft:enchanted_book";
    if !can_store_enchantments(left, left_book) {
        return None;
    }
    // Only the enchantments in the runtime snapshot (the registry's vanilla
    // `minecraft:` entries) are modelled. With any other enchantment the merge
    // is left to vanilla (the hook keeps its result and cost), so a modded or
    // data-pack enchantment is never dropped by a reconstructed result.
    let left_known = crafting_enchantments(left, left_book)
        .iter()
        .all(|(id, _)| table.def(id).is_some());
    let right_known = right.is_none_or(|right| {
        crafting_enchantments(right, has_stored_enchantments(host, right))
            .iter()
            .all(|(id, _)| table.def(id).is_some())
    });
    if !left_known || !right_known {
        return None;
    }
    let mut output = left.clone();
    let mut ench = crafting_enchantments(left, left_book);
    let base_repair = repair_cost(left).saturating_add(right.map_or(0, repair_cost));
    let base = apply_prior_work_penalty(cfg, base_repair);
    let mut material_cost: u32 = 0;
    let mut enchant_op: i32 = 0;
    let mut repair_op: i32 = 0;
    let mut rename_op: i32 = 0;
    let mut is_book = false;

    if let Some(right) = right {
        is_book = has_stored_enchantments(host, right);
        let can_repair_damage = damageable(host, &output);
        let valid_material =
            can_repair_damage && ItemResource::of(left).repairable(host, &ItemResource::of(right));
        if valid_material {
            let max = max_damage(host, &output);
            let restored =
                ((f64::from(max)) * cfg.repair_with_material_restored_durability).floor() as u32;
            let restored = restored.max(1);
            let mut repair = damage_value(&output).min(restored);
            if repair == 0 {
                return None;
            }
            let mut count = 0u32;
            while repair > 0 && count < right.count() {
                let damage = damage_value(&output).saturating_sub(repair);
                set_damage_value(&mut output, damage);
                repair_op += cfg.repair_with_material_unit_cost;
                count += 1;
                repair = damage_value(&output).min(restored);
            }
            material_cost = count;
        } else {
            if !is_book && (output.item() != right.item() || !can_repair_damage) {
                return None;
            }
            if can_repair_damage && !is_book {
                let max = max_damage(host, &output);
                let remaining1 = max.saturating_sub(damage_value(left));
                let remaining2 = max.saturating_sub(damage_value(right));
                let bonus =
                    ((f64::from(max)) * cfg.repair_with_other_item_bonus_durability).floor() as u32;
                let remaining = remaining1.saturating_add(remaining2).saturating_add(bonus);
                let damage = max.saturating_sub(remaining);
                if damage < damage_value(&output) {
                    set_damage_value(&mut output, damage);
                    repair_op += cfg.repair_with_other_item_cost;
                }
            }
            let right_ench = crafting_enchantments(right, is_book);
            let mut any_compatible = false;
            let mut any_incompatible = false;
            for (id, right_level) in &right_ench {
                let current = ench
                    .iter()
                    .find(|(existing, _)| existing == id)
                    .map_or(0, |(_, level)| *level);
                let mut level = if current == *right_level {
                    right_level.saturating_add(1)
                } else {
                    (*right_level).max(current)
                };
                let Some(def) = table.def(id) else {
                    continue;
                };
                let mut compatible = creative || left_book || table.supports(id, left.item());
                for (other, _) in &ench {
                    if other != id && !host.enchantments_compatible(id, other) {
                        compatible = false;
                        enchant_op += 1;
                    }
                }
                if !compatible {
                    // Upstream: items whose only enchantments are incompatible
                    // can still be used as repair material.
                    if repair_op > 0 {
                        continue;
                    }
                    any_incompatible = true;
                } else {
                    any_compatible = true;
                    level = level.min(def.max_level);
                    set_level(&mut ench, id, level);
                    let mut fee = def.anvil_cost as i32;
                    if is_book && cfg.halved_book_costs {
                        fee = (fee / 2).max(1);
                    }
                    enchant_op += fee * level as i32;
                    if left.count() > 1 && !creative {
                        // Vanilla: a stack of more than one cannot be enchanted.
                        return None;
                    }
                }
            }
            if any_incompatible && !any_compatible {
                return None;
            }
        }
    }

    // Rename (same semantics as vanilla's createResult; the box text arrives
    // as the rename packet's string, empty for "no custom name").
    let mut new_custom: Option<Option<String>> = None;
    let mut has_renamed = false;
    match name {
        Some(text) if !is_blank(text) => {
            // The client sends "" while the box shows the default hover name, so
            // a non-empty text that differs from the item's current custom name
            // is a rename.
            let current = left.display_name_plain(host);
            if current.as_deref() != Some(text) {
                rename_op = free_rename_cost(cfg, &left_id);
                has_renamed = true;
                new_custom = Some(Some(text.to_string()));
            }
        }
        _ => {
            if has_custom_name(left) {
                rename_op = free_rename_cost(cfg, &left_id);
                has_renamed = true;
                new_custom = Some(None);
            }
        }
    }

    let all_ops = enchant_op + repair_op + rename_op;
    let mut cost: i32;
    if all_ops == 0 {
        cost = 0;
        if !has_renamed {
            return None;
        }
    } else {
        let raw = if enchant_op == 0 && cfg.rename_and_repair_costs == RenameRepair::Fixed {
            all_ops
        } else {
            base as i32 + all_ops
        };
        cost = raw.clamp(0, i32::MAX);
    }
    let only_renaming = has_renamed && all_ops == rename_op;
    let limit = cfg.too_expensive_limit;
    let no_limit = limit == -1;
    let max_cost = if no_limit { 40 } else { limit };
    if cost >= max_cost {
        if enchant_op == 0 && cfg.rename_and_repair_costs == RenameRepair::Limited {
            cost = (max_cost - 1).max(0);
        } else if !no_limit && !creative {
            return None;
        }
    }

    // Prior-work penalty on the output item.
    let mut output_repair = repair_cost(&output).max(right.map_or(0, repair_cost));
    if all_ops > 0 {
        let book_pair = enchant_op > 0 && is_book && left_book;
        let free_enchants = book_pair && cfg.penalty_free_enchants_for_books;
        if !free_enchants || !cfg.penalty_free_renames_and_repairs {
            output_repair = increased_repair_cost(output_repair);
        }
    }

    // Build the component patch once.
    let mut patch = patch_of(&output);
    clean_patch(&mut patch);
    let enchant_id = if left_book {
        "minecraft:stored_enchantments"
    } else {
        "minecraft:enchantments"
    };
    let original_ench = crafting_enchantments(left, left_book);
    if ench != original_ench {
        let mut compound = Compound::new();
        for (id, level) in &ench {
            compound.insert(id.as_str().into(), Tag::Int(*level as i32));
        }
        patch.insert(enchant_id.into(), Tag::Compound(compound));
    }
    if output_repair > 0 {
        patch.insert(
            "minecraft:repair_cost".into(),
            Tag::Int(output_repair as i32),
        );
    } else {
        patch.remove(&"minecraft:repair_cost".into());
        patch.remove(&"!minecraft:repair_cost".into());
    }
    if let Some(custom) = new_custom {
        match custom {
            Some(text) => {
                let text = if cfg.renaming_supports_formatting {
                    apply_formatting(&text)
                } else {
                    text
                };
                patch.insert(
                    "minecraft:custom_name".into(),
                    Tag::String(text.as_str().into()),
                );
            }
            None => {
                patch.remove(&"minecraft:custom_name".into());
                patch.remove(&"!minecraft:custom_name".into());
            }
        }
    }
    if output.set_components(patch).is_err() {
        return None;
    }

    Some(Model {
        output: Some(output),
        cost,
        material_cost,
        only_renaming,
        free_rename: all_ops == 0 && has_renamed,
        enchant_op,
        repair_op,
        rename_op,
    })
}

// ---------------------------------------------------------------- hook bodies
//
// `src/lib.rs` owns the single `#[mod_api::horizon_mod] impl Hooks for Mod`;
// each hook there delegates straight to the matching free function below.

pub(crate) fn register_configs(_: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
    event
        .configs
        .push(Config::new(MOD_ID, ConfigKind::Server, DEFAULT_CONFIG));
}

pub(crate) fn config_loading(_: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
    if event.config.mod_id != MOD_ID {
        return;
    }
    if let Ok(mut current) = CONFIG.lock() {
        *current = parse_config(&event.config.text);
    }
}

pub(crate) fn config_reloading(_: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
    if event.config.mod_id != MOD_ID {
        return;
    }
    if let Ok(mut current) = CONFIG.lock() {
        *current = parse_config(&event.config.text);
    }
}

/// `config_unloading`: the server dropped its configs when the world stopped.
/// The next world must start from the built-in defaults, not the previous
/// world's (or its `serverconfig/` override's) settings. The enchantment
/// snapshot and any pending free-rename ticket are per-world as well.
pub(crate) fn config_unloading(_: &mut dyn ServerHost, event: &mut ConfigUnloadingEvent<'_>) {
    if event.config.mod_id != MOD_ID {
        return;
    }
    if let Ok(mut current) = CONFIG.lock() {
        *current = Settings::DEFAULT;
    }
    clear_free_rename();
    clear_runtime_enchantments();
    clear_server_enchantments();
}

/// Recomputes the anvil result and cost on the server. `anvil_update` runs
/// after vanilla's `createResult`, so vanilla's result (which is empty when
/// its cost reaches 40) is replaced by our own model.
pub(crate) fn anvil_update(host: HostSide<'_>, event: &mut AnvilUpdateEvent<'_>) -> Flow {
    let (server, client): (Option<&mut dyn ServerHost>, Option<&mut dyn ClientHost>) = match host {
        HostSide::Server(host) => (Some(host), None),
        HostSide::Client(host) => (None, Some(host)),
    };
    let host_ref: &dyn Host = match (&server, &client) {
        (Some(host), _) => &**host,
        (None, Some(host)) => &**host,
        _ => return Flow::Continue,
    };
    let (player, pos) = (event.player, event.pos);
    // A fresh server-side computation replaces whatever a previous one left
    // pending for this player at this anvil; only the current result may issue
    // a refund ticket there. Other players' pending tickets stay.
    if server.is_some() {
        clear_free_rename_at(player, pos);
    }
    let cfg = settings();
    if !cfg.enabled {
        return Flow::Continue;
    }
    // The enchantment registry is reachable only through the client host
    // (`enchantments()` / `enchantment_supports()` are client-only). The
    // bonus therefore runs only where the client snapshot and the server
    // are the same process: the single player window's integrated server
    // and its owner's client. A dedicated server has no snapshot and
    // leaves vanilla in charge on both sides; the client applies the same
    // rule via `INTEGRATED_SERVER`, so prediction and server agree.
    let eligible = match (&server, &client) {
        (Some(_), _) => host_ref
            .player(event.player)
            .is_some_and(|player| player.is_singleplayer_owner(host_ref)),
        (None, Some(_)) => INTEGRATED_SERVER.load(Ordering::Relaxed),
        _ => false,
    };
    if !eligible {
        if let Some(server) = &server {
            log_line(
                *server,
                &format!(
                    "[anvil] pos={:?} left={} skipped: bonus is only for the singleplayer owner on the integrated server; vanilla stays",
                    event.pos,
                    describe(host_ref, &event.update.left),
                ),
            );
        }
        return Flow::Continue;
    }
    // The server's own registries are the source on the server side: a
    // singleplayer `/reload` replaces them, while the owner client keeps its
    // login-time facts. The client side (the integrated-owner prediction)
    // keeps the client snapshot built in `client_tick_pre`.
    let table = if server.is_some() {
        server_enchantments()
    } else {
        runtime_enchantments()
    };
    let Some(table) = table else {
        if let Some(server) = &server {
            log_line(
                *server,
                &format!(
                    "[anvil] pos={:?} left={} skipped: enchantment snapshot unavailable; vanilla stays",
                    event.pos,
                    describe(host_ref, &event.update.left),
                ),
            );
        }
        return Flow::Continue;
    };
    let update = &mut *event.update;
    let creative = host_ref
        .player(event.player)
        .and_then(|player| player.is_creative(host_ref))
        .unwrap_or(false);
    let model = compute_anvil(
        host_ref,
        &cfg,
        &table,
        &update.left,
        update.right.as_ref(),
        update.name.as_deref(),
        creative,
    );

    let summary = format!(
        "[anvil] pos={:?} creative={} runtime_enchants={} left={} right={} name={:?} vanilla_cost={} vanilla_out={} -> model={}",
        event.pos,
        creative,
        table.facts.len(),
        describe(host_ref, &update.left),
        update
            .right
            .as_ref()
            .map(|r| describe(host_ref, r))
            .unwrap_or_else(|| "-".into()),
        update.name,
        update.vanilla.xp_cost,
        update.vanilla.output.is_some(),
        match &model {
            Some(m) => format!(
                "out={} cost={} material={} ops(enchant={},repair={},rename={}) free_rename={} only_renaming={}",
                describe(host_ref, m.output.as_ref().unwrap()),
                m.cost,
                m.material_cost,
                m.enchant_op,
                m.repair_op,
                m.rename_op,
                m.free_rename,
                m.only_renaming,
            ),
            None => "none".into(),
        }
    );

    let Some(model) = model else {
        // A model can be skipped for an item whose enchantments are outside
        // the snapshot (vanilla merges it). The client sends valid `§x` codes
        // as `&x` on the integrated-owner path so Horizon's rename filter does
        // not strip them; restore that `§` name on the vanilla output so no
        // `&a` transport text leaks into the item. When the formatted text
        // only differs in format-code case, the item's own raw name wins.
        // (Known modelled items never reach this branch for that text: their
        // model writes the `§` name itself.)
        if cfg.renaming_supports_formatting
            && let Some(name) = update.name.as_deref()
            && !is_blank(name)
        {
            let formatted = apply_formatting(name);
            let restored = custom_name_raw(&update.left)
                .filter(|raw| canonical_legacy_name(raw) == canonical_legacy_name(&formatted))
                .unwrap_or(formatted);
            if restored != name
                && let Some(output) = update.output.as_ref()
            {
                let mut patched = output.clone();
                let mut patch = patch_of(&patched);
                patch.insert(
                    "minecraft:custom_name".into(),
                    Tag::String(restored.as_str().into()),
                );
                if patched.set_components(patch).is_ok() {
                    update.output = Some(patched);
                }
            }
        }
        if let Some(server) = &server {
            log_line(*server, &summary);
        }
        return Flow::Continue;
    };

    // Horizon's anvil menu refuses a result whose XP cost is 0 (and so does
    // `mayPickup`); price a free rename at 1 level and refund it after the
    // craft in `anvil_craft_post`.
    let (xp_cost, refund_free_rename) =
        price_free_rename(model.cost, model.output.is_some(), model.free_rename);
    update.output = model.output;
    update.xp_cost = xp_cost;
    update.material_cost = i32::try_from(model.material_cost).unwrap_or(i32::MAX);
    if server.is_some()
        && refund_free_rename
        && let Some(output) = update.output.as_ref()
        && let Some(ticket) = free_rename_ticket(
            host_ref,
            player,
            pos,
            Some(&update.left),
            update.right.as_ref(),
            output,
        )
    {
        record_free_rename(ticket);
    }
    if let Some(server) = &server {
        log_line(
            *server,
            &format!(
                "{summary} => applied out={} xp_cost={} material={} refund_free_rename={}",
                update.output.is_some(),
                update.xp_cost,
                update.material_cost,
                refund_free_rename,
            ),
        );
    }
    Flow::Continue
}

/// Refunds the 1 level charged for a free rename. `anvil_craft_post` runs
/// after the levels were taken and the inputs used up. Only the exact craft
/// `anvil_update` priced at 1 with `model.cost == 0` is refunded (the ticket
/// names the player, block, inputs and output), so a vanilla rename on a LAN
/// guest or dedicated server, a repair/enchant that happens to cost 1, or a
/// rename plus a zero-cost repair is never refunded.
pub(crate) fn anvil_craft_post(host: &mut dyn ServerHost, event: &mut AnvilCraftPostEvent<'_>) {
    let craft = event.craft;
    if craft.xp_cost != 1 {
        return;
    }
    let Some(current) = free_rename_ticket(
        &*host,
        event.player,
        event.pos,
        craft.left.as_ref(),
        craft.right.as_ref(),
        &craft.output,
    ) else {
        return;
    };
    if !take_matching_free_rename(&current) {
        return;
    }
    let Some(left) = craft.left.as_ref() else {
        return;
    };
    let Some(player) = host.player(event.player) else {
        return;
    };
    if player.is_creative(&*host).unwrap_or(false) {
        return;
    }
    if player.give_levels(host, 1) {
        log_line(
            host,
            &format!(
                "[craft] free rename refunded 1 level: pos={:?} left={} -> output={}",
                event.pos,
                describe(&*host, left),
                describe(&*host, &craft.output),
            ),
        );
    }
}

/// Right-clicking a damaged or chipped anvil with an iron block repairs it
/// one stage (damaged -> chipped -> anvil). The click is cancelled with
/// `Success` so neither the vanilla anvil menu nor block placement runs.
pub(crate) fn use_item_on_block(host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != UsePhase::Block {
        return Flow::Continue;
    }
    let cfg = settings();
    if !cfg.enabled || !cfg.anvil_repairing {
        return Flow::Continue;
    }
    let click = event.click;
    // The repair is part of the same integrated-server-owner rules as the
    // anvil cost model: a LAN guest and a dedicated server leave the click
    // vanilla, and a client predicts the cancel only on its own integrated
    // server (where the server's config and this process's are one).
    let eligible = match &host {
        HostSide::Server(host) => {
            let host_ref: &dyn Host = &**host;
            host_ref
                .player(click.player)
                .is_some_and(|player| player.is_singleplayer_owner(host_ref))
        }
        HostSide::Client(_) => INTEGRATED_SERVER.load(Ordering::Relaxed),
    };
    if !eligible {
        return Flow::Continue;
    }
    let Some(held) = click.stack else {
        return Flow::Continue;
    };
    let held_id = match &host {
        HostSide::Server(host) => item_id(&**host, held),
        HostSide::Client(host) => item_id(&**host, held),
    };
    if held_id != "minecraft:iron_block" {
        return Flow::Continue;
    }
    let pos = click.pos;
    let dim = click.dimension.key().id().to_string();
    let target_for = |host: &dyn Host| -> Option<String> {
        let level = host.level(&dim)?;
        let state = level.block_state(host, pos)?;
        let name = host.block_state_string(state)?;
        let block = repaired_block(&name)?;
        let facing = level
            .block_property(host, pos, "facing")
            .unwrap_or_else(|| "north".into());
        Some(format!("{block}[facing={facing}]"))
    };
    match host {
        HostSide::Client(host) => {
            // Predict the server's cancel/answer so the click does not
            // open the anvil menu or place the iron block.
            if target_for(&*host).is_some() {
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            } else {
                Flow::Continue
            }
        }
        HostSide::Server(host) => {
            let Some(target) = target_for(&*host) else {
                return Flow::Continue;
            };
            let Some(level) = host.level(&dim) else {
                return Flow::Continue;
            };
            let Some(target_state) = host.block_state_id(&target) else {
                log_line(host, &format!("[repair] could not resolve state {target}"));
                return Flow::Continue;
            };
            let place = ItemPlace::PlayerHand {
                player: click.player,
                hand: click.hand,
            };
            let resource = ItemResource::of(held);
            // Creative players repair the anvil without spending the block,
            // as Easy Anvils does.
            let creative = host
                .player(click.player)
                .and_then(|player| player.is_creative(&*host))
                .unwrap_or(false);
            let consumed: u32 = if creative {
                1
            } else {
                host.transaction(|host, tx| {
                    let taken = place.extract(host, tx, &resource, 1);
                    if taken == 1 { Ok(1) } else { Err(0) }
                })
                .unwrap_or(0)
            };
            if consumed != 1 {
                log_line(host, &format!("[repair] no iron block consumed at {pos:?}"));
                return Flow::Continue;
            }
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let written = level.set_block(host, pos, target_state, flags);
            let ok = matches!(written, Ok(true));
            log_line(
                host,
                &format!(
                    "[repair] pos={pos:?} -> {target} written={ok} consumed={consumed} creative={creative}"
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            if ok { Flow::Cancel } else { Flow::Continue }
        }
    }
}

/// The next anvil stage up for a damaged/chipped anvil state string, or `None`
/// when it is already an undamaged anvil (or not an anvil).
fn repaired_block(state: &str) -> Option<&'static str> {
    let block = state.split('[').next().unwrap_or(state);
    match block {
        "minecraft:damaged_anvil" => Some("minecraft:chipped_anvil"),
        "minecraft:chipped_anvil" => Some("minecraft:anvil"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes the tests that touch the process-wide snapshot state:
    /// `session_state_flags_ticket_and_logout_are_consistent` clears both
    /// snapshots through `client_logged_out` (and the server snapshot test
    /// must not observe that mid-run).
    static SESSION_STATE_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn default_config_parses_to_default_settings() {
        assert_eq!(parse_config(DEFAULT_CONFIG), Settings::DEFAULT);
    }

    #[test]
    fn config_overrides_every_key() {
        let cfg = parse_config(
            r#"
# full override, with inline comments and odd spacing
anvil_rules_enabled=false
prior_work_penalty = "vanilla"
maximum_prior_work_penalty_increase = 9
rename_and_repair_costs = "limited"
penalty_free_renames_and_repairs = false # inline comment
penalty_free_enchants_for_books = false
too_expensive_limit = 40
free_renames = "name_tags_only"
halved_book_costs = false
repair_with_material_unit_cost = 3
repair_with_material_restored_durability = 0.5
repair_with_other_item_cost = 4
repair_with_other_item_bonus_durability = 0.2
anvil_repairing = false
renaming_supports_formatting = false
log_anvil_operations = false
reroll_enchantments = false
reroll_catalyst_cost = 7
reroll_experience_points_cost = 9
lenient_bookshelves = false
chiseled_bookshelf_enchanting_power = "ALL"
"#,
        );
        assert!(!cfg.enabled);
        assert_eq!(cfg.prior_work_penalty, PriorWork::Vanilla);
        assert_eq!(cfg.maximum_prior_work_penalty_increase, 9);
        assert_eq!(cfg.rename_and_repair_costs, RenameRepair::Limited);
        assert!(!cfg.penalty_free_renames_and_repairs);
        assert!(!cfg.penalty_free_enchants_for_books);
        assert_eq!(cfg.too_expensive_limit, 40);
        assert_eq!(cfg.free_renames, FreeRenames::NameTagsOnly);
        assert!(!cfg.halved_book_costs);
        assert_eq!(cfg.repair_with_material_unit_cost, 3);
        assert_eq!(cfg.repair_with_material_restored_durability, 0.5);
        assert_eq!(cfg.repair_with_other_item_cost, 4);
        assert_eq!(cfg.repair_with_other_item_bonus_durability, 0.2);
        assert!(!cfg.anvil_repairing);
        assert!(!cfg.renaming_supports_formatting);
        assert!(!cfg.log_anvil_operations);
        assert!(!cfg.reroll_enchantments);
        assert_eq!(cfg.reroll_catalyst_cost, 7);
        assert_eq!(cfg.reroll_experience_points_cost, 9);
        assert!(!cfg.lenient_bookshelves);
        assert_eq!(cfg.chiseled_bookshelf_enchanting_power, ChiseledPower::All);
    }

    #[test]
    fn config_other_enum_variants() {
        let cfg = parse_config(
            r#"
prior_work_penalty = "none"
rename_and_repair_costs = "vanilla"
free_renames = "never"
"#,
        );
        assert_eq!(cfg.prior_work_penalty, PriorWork::None);
        assert_eq!(cfg.rename_and_repair_costs, RenameRepair::Vanilla);
        assert_eq!(cfg.free_renames, FreeRenames::Never);

        let cfg = parse_config(
            r#"
prior_work_penalty = "limited"
rename_and_repair_costs = "fixed"
free_renames = "all_items"
"#,
        );
        assert_eq!(cfg.prior_work_penalty, PriorWork::Limited);
        assert_eq!(cfg.rename_and_repair_costs, RenameRepair::Fixed);
        assert_eq!(cfg.free_renames, FreeRenames::AllItems);
    }

    #[test]
    fn config_invalid_values_keep_defaults_and_clamp() {
        let cfg = parse_config(
            r#"
anvil_rules_enabled = yes
prior_work_penalty = "bogus"
maximum_prior_work_penalty_increase = 0
rename_and_repair_costs = "bogus"
penalty_free_renames_and_repairs = 1
penalty_free_enchants_for_books = maybe
too_expensive_limit = tomorrow
free_renames = "bogus"
halved_book_costs = nope
repair_with_material_unit_cost = -5
repair_with_material_restored_durability = 2.0
repair_with_other_item_cost = -1
repair_with_other_item_bonus_durability = -0.5
anvil_repairing = 0
renaming_supports_formatting = off
log_anvil_operations = 0
reroll_enchantments = 0
reroll_catalyst_cost = 999
reroll_experience_points_cost = -5
lenient_bookshelves = nope
chiseled_bookshelf_enchanting_power = "BOGUS"
this key is not an assignment
"#,
        );
        assert!(cfg.enabled);
        assert_eq!(cfg.prior_work_penalty, PriorWork::Limited);
        assert_eq!(cfg.maximum_prior_work_penalty_increase, 1);
        assert_eq!(cfg.rename_and_repair_costs, RenameRepair::Fixed);
        assert!(cfg.penalty_free_renames_and_repairs);
        assert!(cfg.penalty_free_enchants_for_books);
        assert_eq!(cfg.too_expensive_limit, -1);
        assert_eq!(cfg.free_renames, FreeRenames::AllItems);
        assert!(cfg.halved_book_costs);
        assert_eq!(cfg.repair_with_material_unit_cost, 0);
        assert_eq!(cfg.repair_with_material_restored_durability, 1.0);
        assert_eq!(cfg.repair_with_other_item_cost, 0);
        assert_eq!(cfg.repair_with_other_item_bonus_durability, 0.0);
        assert!(cfg.anvil_repairing);
        assert!(cfg.renaming_supports_formatting);
        assert!(cfg.log_anvil_operations);
        assert!(cfg.reroll_enchantments);
        assert_eq!(cfg.reroll_catalyst_cost, 64);
        assert_eq!(cfg.reroll_experience_points_cost, 0);
        assert!(cfg.lenient_bookshelves);
        assert_eq!(
            cfg.chiseled_bookshelf_enchanting_power,
            ChiseledPower::Facing
        );
    }

    #[test]
    fn easy_magic_config_defaults_old_files_and_ranges() {
        // Empty/old 0.3.0 config files leave every Easy Magic key at its default.
        let old = parse_config("anvil_rules_enabled = true\nlog_anvil_operations = false\n");
        assert!(old.reroll_enchantments);
        assert_eq!(old.reroll_catalyst_cost, 1);
        assert_eq!(old.reroll_experience_points_cost, 5);
        assert!(old.lenient_bookshelves);
        assert_eq!(
            old.chiseled_bookshelf_enchanting_power,
            ChiseledPower::Facing
        );

        // Flat keys and an upstream-style `[section]` header both parse; unknown
        // keys are ignored; a repeated invalid value keeps the previous value.
        let cfg = parse_config(
            r#"
[rerolling]
reroll_enchantments = false
reroll_catalyst_cost = 0
reroll_catalyst_cost = nope
reroll_experience_points_cost = 10
reroll_experience_points_cost = -3
[enchanting_power]
lenient_bookshelves = false
chiseled_bookshelf_enchanting_power = "NONE"
some_unknown_key = 123
"#,
        );
        assert!(!cfg.reroll_enchantments);
        assert_eq!(cfg.reroll_catalyst_cost, 0);
        assert_eq!(cfg.reroll_experience_points_cost, 0);
        assert!(!cfg.lenient_bookshelves);
        assert_eq!(cfg.chiseled_bookshelf_enchanting_power, ChiseledPower::None);

        let all = parse_config(
            r#"
reroll_catalyst_cost = 64
reroll_experience_points_cost = 1
chiseled_bookshelf_enchanting_power = "ALL"
"#,
        );
        assert_eq!(all.reroll_catalyst_cost, 64);
        assert_eq!(all.reroll_experience_points_cost, 1);
        assert_eq!(all.chiseled_bookshelf_enchanting_power, ChiseledPower::All);
        // Values are the upstream uppercase enum names; a lowercase or other
        // spelling keeps the previous/default value.
        let bad_enum = parse_config("chiseled_bookshelf_enchanting_power = \"all\"\n");
        assert_eq!(
            bad_enum.chiseled_bookshelf_enchanting_power,
            ChiseledPower::Facing
        );
    }

    #[test]
    fn reroll_affordability_covers_zero_cost_and_disabled() {
        let mut em = EasyMagic {
            reroll_enchantments: true,
            reroll_catalyst_cost: 1,
            reroll_experience_points_cost: 5,
            lenient_bookshelves: true,
            chiseled_bookshelf_enchanting_power: ChiseledPower::Facing,
        };
        // Defaults: 1 lapis + 5 points, creative free.
        assert!(em.reroll_affordable(false, 1, 5));
        assert!(!em.reroll_affordable(false, 0, 5));
        assert!(!em.reroll_affordable(false, 1, 4));
        assert!(em.reroll_affordable(true, 0, 0));
        // Catalyst 0 still needs the experience points; XP 0 still needs lapis.
        em.reroll_catalyst_cost = 0;
        assert!(em.reroll_affordable(false, 0, 5));
        assert!(!em.reroll_affordable(false, 0, 4));
        em.reroll_catalyst_cost = 2;
        em.reroll_experience_points_cost = 0;
        assert!(em.reroll_affordable(false, 2, 0));
        assert!(!em.reroll_affordable(false, 1, 0));
        // Both zero is free for survival too.
        em.reroll_catalyst_cost = 0;
        assert!(em.reroll_affordable(false, 0, 0));
        // Disabled: never affordable, even for creative.
        em.reroll_enchantments = false;
        assert!(!em.reroll_affordable(false, 64, 1000));
        assert!(!em.reroll_affordable(true, 64, 1000));
    }

    #[test]
    fn wear_settings_share_the_config_parsers_rules() {
        assert_eq!(parse_wear_settings(""), (true, 0.05, true));
        // Invalid booleans keep the previous value (they are not `!= "false"`),
        // invalid/non-finite chances keep the previous one, a repeated key
        // replaces a valid earlier value, and `#` starts a comment.
        let (enabled, chance, risk_free) = parse_wear_settings(
            r#"
anvil_rules_enabled = false
anvil_rules_enabled = FALSE
anvil_break_chance = 0.5 # inline comment
anvil_break_chance = banana
anvil_break_chance = inf
anvil_break_chance = -2.0
anvil_break_chance = 0.75
risk_free_anvil_renaming = false
risk_free_anvil_renaming = maybe
"#,
        );
        assert!(!enabled);
        assert_eq!(chance, 0.75);
        assert!(!risk_free);

        let (enabled, chance, risk_free) = parse_wear_settings(
            r#"
anvil_rules_enabled = "false" # quoted still a boolean
anvil_break_chance = 2.5
risk_free_anvil_renaming = "true"
"#,
        );
        assert!(!enabled);
        assert_eq!(chance, 1.0);
        assert!(risk_free);
        // An invalid only at the first occurrence leaves the default.
        let (_, chance, _) = parse_wear_settings("anvil_break_chance = NaN");
        assert_eq!(chance, 0.05);
    }

    #[test]
    fn wear_keys_are_read_by_the_wear_override_not_the_cost_model() {
        // `anvil_break_chance` / `risk_free_anvil_renaming` are read from the
        // server config by `wear_config.rs`; the cost-model settings stay alone.
        let cfg = parse_config(
            r#"
anvil_break_chance = 0.12
risk_free_anvil_renaming = false
some_future_key = "value"
[section]
"#,
        );
        assert_eq!(cfg, Settings::DEFAULT);
    }

    #[test]
    fn strip_comment_respects_quoted_strings() {
        assert_eq!(strip_comment("  # whole line"), "  ");
        assert_eq!(
            strip_comment(r#"free_renames = "all_items" # note"#),
            r#"free_renames = "all_items" "#
        );
        assert_eq!(strip_comment(r#"x = "a#b""#), r#"x = "a#b""#);
        assert_eq!(strip_comment("plain = true"), "plain = true");
    }

    #[test]
    fn prior_work_penalty_none_and_vanilla() {
        let mut cfg = Settings::DEFAULT;
        cfg.prior_work_penalty = PriorWork::None;
        for cost in [0, 1, 3, 63, u32::MAX] {
            assert_eq!(apply_prior_work_penalty(&cfg, cost), 0);
        }
        cfg.prior_work_penalty = PriorWork::Vanilla;
        for cost in [0, 1, 3, 63, u32::MAX] {
            assert_eq!(apply_prior_work_penalty(&cfg, cost), cost);
        }
    }

    #[test]
    fn prior_work_penalty_limited_caps_each_increase() {
        let mut cfg = Settings::DEFAULT;
        assert_eq!(cfg.prior_work_penalty, PriorWork::Limited);
        // value = repair_cost + 1; prior repairs = floor(log2(value));
        // penalty grows 1, 2, 3, 4, then stays +4 per prior repair.
        for (cost, expected) in [
            (0, 0),
            (1, 1),
            (2, 1),
            (3, 3),
            (6, 3),
            (7, 7),
            (14, 7),
            (15, 11),
            (30, 11),
            (31, 15),
            (62, 15),
            (63, 19),
            (126, 19),
            (127, 23),
        ] {
            assert_eq!(
                apply_prior_work_penalty(&cfg, cost),
                expected,
                "repair_cost {cost}"
            );
        }
        // The per-step cap is configurable and clamped to at least 1.
        cfg.maximum_prior_work_penalty_increase = 2;
        assert_eq!(apply_prior_work_penalty(&cfg, 63), 11);
        cfg.maximum_prior_work_penalty_increase = 1;
        assert_eq!(apply_prior_work_penalty(&cfg, 63), 6);
        cfg.maximum_prior_work_penalty_increase = 0;
        assert_eq!(apply_prior_work_penalty(&cfg, 63), 6);
        cfg.maximum_prior_work_penalty_increase = 100;
        assert_eq!(apply_prior_work_penalty(&cfg, 63), 63);
    }

    #[test]
    fn free_rename_cost_honours_scope() {
        let mut cfg = Settings::DEFAULT;
        assert_eq!(free_rename_cost(&cfg, "minecraft:diamond_sword"), 0);
        assert_eq!(free_rename_cost(&cfg, "minecraft:name_tag"), 0);

        cfg.free_renames = FreeRenames::Never;
        assert_eq!(free_rename_cost(&cfg, "minecraft:diamond_sword"), 1);
        assert_eq!(free_rename_cost(&cfg, "minecraft:name_tag"), 1);

        cfg.free_renames = FreeRenames::NameTagsOnly;
        assert_eq!(free_rename_cost(&cfg, "minecraft:name_tag"), 0);
        assert_eq!(free_rename_cost(&cfg, "minecraft:diamond_sword"), 1);
        assert_eq!(free_rename_cost(&cfg, "minecraft:name_tag"), 0);
    }

    #[test]
    fn increased_repair_cost_doubles_plus_one_and_clamps() {
        assert_eq!(increased_repair_cost(0), 1);
        assert_eq!(increased_repair_cost(1), 3);
        assert_eq!(increased_repair_cost(2), 5);
        assert_eq!(increased_repair_cost(63), 127);
        assert_eq!(increased_repair_cost(127), 255);
        assert_eq!(
            increased_repair_cost(i32::MAX as u32),
            i32::MAX as u32,
            "must not exceed the int component's range"
        );
        assert_eq!(increased_repair_cost(u32::MAX), i32::MAX as u32);
    }

    #[test]
    fn apply_formatting_converts_valid_codes_only() {
        assert_eq!(apply_formatting("&aExcalibur"), "§aExcalibur");
        assert_eq!(apply_formatting("&l&oHi"), "§l§oHi");
        assert_eq!(apply_formatting("&A"), "§a");
        assert_eq!(
            apply_formatting("&0&1&2&3&4&5&6&7&8&9&a&b&c&d&e&f&k&l&m&n&o&r"),
            "§0§1§2§3§4§5§6§7§8§9§a§b§c§d§e§f§k§l§m§n§o§r"
        );
        assert_eq!(apply_formatting("&z&"), "&z&");
        assert_eq!(apply_formatting("&&a"), "&§a");
        assert_eq!(apply_formatting("plain"), "plain");
        assert_eq!(apply_formatting("中文&a测试"), "中文§a测试");
        assert_eq!(apply_formatting("§a already"), "§a already");
        assert_eq!(apply_formatting("&"), "&");
    }

    #[test]
    fn clean_patch_removes_only_damage_entries() {
        let mut patch = Compound::new();
        patch.insert("minecraft:damage".into(), Tag::Int(5));
        patch.insert("!minecraft:damage".into(), Tag::End);
        patch.insert("minecraft:repair_cost".into(), Tag::Int(63));
        patch.insert("minecraft:custom_name".into(), Tag::String("Sword".into()));
        clean_patch(&mut patch);
        assert!(!patch.contains_key(&"minecraft:damage".into()));
        assert!(!patch.contains_key(&"!minecraft:damage".into()));
        assert_eq!(
            patch.get(&"minecraft:repair_cost".into()),
            Some(&Tag::Int(63))
        );
        assert!(patch.contains_key(&"minecraft:custom_name".into()));
        assert_eq!(patch.len(), 2);

        let mut empty = Compound::new();
        clean_patch(&mut empty);
        assert!(empty.is_empty());
    }

    #[test]
    fn tag_u32_reads_integral_tags_and_rejects_others() {
        assert_eq!(tag_u32(&Tag::Byte(3)), Some(3));
        assert_eq!(tag_u32(&Tag::Short(300)), Some(300));
        assert_eq!(tag_u32(&Tag::Int(7)), Some(7));
        assert_eq!(tag_u32(&Tag::Long(12)), Some(12));
        assert_eq!(tag_u32(&Tag::Byte(-1)), None);
        assert_eq!(tag_u32(&Tag::Short(-1)), None);
        assert_eq!(tag_u32(&Tag::Int(-1)), None);
        assert_eq!(tag_u32(&Tag::Long(-1)), None);
        assert_eq!(tag_u32(&Tag::Float(3.0f32.to_bits())), Some(3));
        assert_eq!(tag_u32(&Tag::Double(4.0f64.to_bits())), Some(4));
        assert_eq!(tag_u32(&Tag::String("7".into())), None);
        assert_eq!(tag_u32(&Tag::End), None);
    }

    #[test]
    fn set_level_overwrites_existing_and_appends_new() {
        let mut levels = vec![("minecraft:sharpness".to_string(), 1)];
        set_level(&mut levels, "minecraft:sharpness", 3);
        assert_eq!(levels, vec![("minecraft:sharpness".to_string(), 3)]);
        set_level(&mut levels, "minecraft:unbreaking", 2);
        assert_eq!(
            levels,
            vec![
                ("minecraft:sharpness".to_string(), 3),
                ("minecraft:unbreaking".to_string(), 2),
            ]
        );
        // An existing level is kept in place, not duplicated.
        set_level(&mut levels, "minecraft:sharpness", 5);
        assert_eq!(
            levels,
            vec![
                ("minecraft:sharpness".to_string(), 5),
                ("minecraft:unbreaking".to_string(), 2),
            ]
        );
    }

    #[test]
    fn repaired_block_advances_one_stage() {
        assert_eq!(
            repaired_block("minecraft:damaged_anvil[facing=north]"),
            Some("minecraft:chipped_anvil")
        );
        assert_eq!(
            repaired_block("minecraft:chipped_anvil"),
            Some("minecraft:anvil")
        );
        assert_eq!(repaired_block("minecraft:anvil[facing=east]"), None);
        assert_eq!(repaired_block("minecraft:stone"), None);
    }

    #[test]
    fn is_blank_treats_whitespace_as_blank() {
        assert!(is_blank(""));
        assert!(is_blank("   "));
        assert!(is_blank("\t\n"));
        assert!(!is_blank(" &aName "));
    }

    #[test]
    fn runtime_signature_keeps_only_minecraft_ids_with_level_and_cost() {
        let infos = vec![
            EnchantmentInfo::new(
                "minecraft:sharpness".into(),
                5,
                10,
                1,
                false,
                Text::literal("Sharpness"),
            ),
            EnchantmentInfo::new(
                "othermod:sparkle".into(),
                3,
                2,
                4,
                false,
                Text::literal("Sparkle"),
            ),
            EnchantmentInfo::new(
                "minecraft:mending".into(),
                1,
                2,
                4,
                true,
                Text::literal("Mending"),
            ),
        ];
        assert_eq!(
            runtime_signature(&infos),
            vec![
                ("minecraft:sharpness".to_string(), 5, 1),
                ("minecraft:mending".to_string(), 1, 4),
            ]
        );
        assert!(runtime_signature(&[]).is_empty());
        assert!(
            runtime_signature(&[EnchantmentInfo::new(
                "othermod:sparkle".into(),
                3,
                2,
                4,
                false,
                Text::literal("Sparkle"),
            )])
            .is_empty()
        );
    }

    #[test]
    fn price_free_rename_only_refunds_a_rename_only_zero_cost() {
        assert_eq!(price_free_rename(0, true, true), (1, true));
        // A zero-cost model that is not a rename-only operation (an edge
        // config) is priced at 1 to be takeable, but is not refunded.
        assert_eq!(price_free_rename(0, true, false), (1, false));
        assert_eq!(price_free_rename(0, false, true), (0, false));
        assert_eq!(price_free_rename(1, true, true), (1, false));
        assert_eq!(price_free_rename(4, true, false), (4, false));
        assert_eq!(price_free_rename(-1, true, true), (-1, false));
    }

    fn sample_server_infos(sharpness_max: u32) -> Vec<EnchantmentInfo> {
        vec![
            EnchantmentInfo::new(
                "minecraft:sharpness".into(),
                sharpness_max,
                10,
                1,
                false,
                Text::literal("Sharpness"),
            ),
            EnchantmentInfo::new(
                "othermod:sparkle".into(),
                3,
                2,
                4,
                false,
                Text::literal("Sparkle"),
            ),
        ]
    }

    #[test]
    fn server_snapshot_builds_skips_rebuilds_and_keeps_a_good_snapshot() {
        // Serialized with the session-state test, which clears both snapshots
        // through `client_logged_out`; start clean.
        let _guard = SESSION_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_server_enchantments();
        let infos = sample_server_infos(5);
        // The injected server helper passes one accepted-item list per
        // `minecraft:` enchantment. A non-`minecraft:` id in either list is
        // ignored, as in the client snapshot. (`ItemKey` values cannot be
        // built without the game, so the accepted sets are empty here; the
        // anvil model's use of `supports` is covered by the runtime checks.)
        let supported = vec![
            ("minecraft:sharpness".to_string(), Vec::new()),
            ("minecraft:mending".to_string(), Vec::new()),
            ("othermod:sparkle".to_string(), Vec::new()),
        ];
        assert!(server_snapshot_stale(&infos));
        refresh_server_enchantments(&infos, &supported);
        let first = server_enchantments().expect("server snapshot built");
        assert_eq!(
            first.signature,
            vec![("minecraft:sharpness".to_string(), 5, 1)]
        );
        assert_eq!(first.facts.len(), 1);
        assert_eq!(first.facts["minecraft:sharpness"].max_level, 5);
        assert_eq!(first.facts["minecraft:sharpness"].anvil_cost, 1);
        assert!(!first.facts.contains_key("othermod:sparkle"));
        assert!(first.supported.contains_key("minecraft:sharpness"));
        assert!(first.supported.contains_key("minecraft:mending"));
        assert!(!first.supported.contains_key("othermod:sparkle"));

        // Same signature and no data load: not stale, and a refresh keeps the
        // existing snapshot instead of rebuilding it.
        assert!(!server_snapshot_stale(&infos));
        refresh_server_enchantments(&infos, &supported);
        assert!(Arc::ptr_eq(&first, &server_enchantments().unwrap()));

        // A changed signature ((id, max_level, anvil_cost)) rebuilds without a
        // data-load notice.
        let changed = sample_server_infos(4);
        assert!(server_snapshot_stale(&changed));
        refresh_server_enchantments(&changed, &supported);
        let rebuilt = server_enchantments().unwrap();
        assert!(!Arc::ptr_eq(&first, &rebuilt));
        assert_eq!(rebuilt.facts["minecraft:sharpness"].max_level, 4);

        // A data load (`ServerDataLoad`: world start or `/reload`) with the
        // same signature (a data pack changing only `supported_items`) marks
        // the snapshot stale, and the next refresh rebuilds it.
        refresh_server_enchantments(&changed, &supported);
        let before_load = server_enchantments().unwrap();
        assert!(!server_snapshot_stale(&changed));
        mark_server_snapshot_dirty();
        assert!(server_snapshot_stale(&changed));
        refresh_server_enchantments(&changed, &supported);
        let after_load = server_enchantments().unwrap();
        assert!(!Arc::ptr_eq(&before_load, &after_load));
        assert!(!server_snapshot_stale(&changed));

        // An unreadable/empty registry (or one with no `minecraft:`
        // enchantment) is never stale and never replaces a good snapshot.
        let othermod = [EnchantmentInfo::new(
            "othermod:sparkle".into(),
            3,
            2,
            4,
            false,
            Text::literal("Sparkle"),
        )];
        assert!(!server_snapshot_stale(&[]));
        assert!(!server_snapshot_stale(&othermod));
        refresh_server_enchantments(&[], &[]);
        refresh_server_enchantments(&othermod, &[]);
        assert!(Arc::ptr_eq(&after_load, &server_enchantments().unwrap()));

        // Clearing drops the snapshot and marks the next registry stale.
        clear_server_enchantments();
        assert!(server_enchantments().is_none());
        assert!(server_snapshot_stale(&changed));
    }

    fn sample_ticket() -> FreeRenameTicket {
        FreeRenameTicket {
            player: 7,
            pos: [1, 64, -3],
            left: Some(
                r#"{"id":"minecraft:diamond_sword","count":1}"#.to_string(),
            ),
            right: None,
            output: r#"{"id":"minecraft:diamond_sword","count":1,"components":{"minecraft:custom_name":"Blade"}}"#
                .to_string(),
        }
    }

    #[test]
    fn session_state_flags_ticket_and_logout_are_consistent() {
        // Serialized with the server snapshot test; only these two tests touch
        // the process-wide session state. Start clean.
        let _guard = SESSION_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_free_rename();
        let _ = take_snapshot_dirty();
        assert!(!take_snapshot_dirty());
        mark_snapshot_dirty();
        assert!(take_snapshot_dirty());
        assert!(!take_snapshot_dirty());
        mark_snapshot_dirty();
        mark_snapshot_dirty();
        assert!(take_snapshot_dirty());
        assert!(!take_snapshot_dirty());

        // A ticket is claimed once by the exact craft that matches it.
        let ticket = sample_ticket();
        record_free_rename(ticket.clone());
        assert!(take_matching_free_rename(&ticket));
        assert!(
            !take_matching_free_rename(&ticket),
            "a refund ticket is consumed once"
        );

        // Two players/positions keep independent tickets; clearing one
        // anvil's pending update or claiming one craft leaves the other.
        let mut other = sample_ticket();
        other.player = 8;
        other.pos = [2, 64, -3];
        record_free_rename(ticket.clone());
        record_free_rename(other.clone());
        assert!(take_matching_free_rename(&other));
        assert!(
            take_matching_free_rename(&ticket),
            "the other player's ticket survives"
        );
        record_free_rename(ticket.clone());
        record_free_rename(other.clone());
        clear_free_rename_at(ticket.player, ticket.pos);
        assert!(!take_matching_free_rename(&ticket));
        assert!(
            take_matching_free_rename(&other),
            "clearing one anvil leaves another player's ticket"
        );

        // Every field is part of the identity: a changed player, block,
        // input, addition or output is a different craft.
        for mutate in [
            (|t: &mut FreeRenameTicket| t.player = 8) as fn(&mut FreeRenameTicket),
            |t: &mut FreeRenameTicket| t.pos = [1, 64, -2],
            |t: &mut FreeRenameTicket| t.left = Some("other".into()),
            |t: &mut FreeRenameTicket| t.left = None,
            |t: &mut FreeRenameTicket| t.right = Some("book".into()),
            |t: &mut FreeRenameTicket| t.output = "other".into(),
        ] {
            record_free_rename(ticket.clone());
            let mut current = ticket.clone();
            mutate(&mut current);
            assert!(
                !take_matching_free_rename(&current),
                "a different craft must not claim the ticket"
            );
            // A mismatch leaves the pending ticket untouched for the craft
            // it really belongs to.
            assert!(take_matching_free_rename(&ticket));
        }

        // Leaving the world/server drops the session state, including a
        // snapshot and a ticket left by the previous world.
        let table = RuntimeEnchantments {
            signature: Vec::new(),
            facts: HashMap::new(),
            supported: HashMap::new(),
        };
        if let Ok(mut slot) = RUNTIME_ENCHANTS.lock() {
            *slot = Some(Arc::new(table));
        }
        // The server snapshot is per-world too: a data-load notice + a built
        // snapshot must both go away when the client leaves the world.
        let server_table = RuntimeEnchantments {
            signature: Vec::new(),
            facts: HashMap::new(),
            supported: HashMap::new(),
        };
        if let Ok(mut slot) = SERVER_ENCHANTS.lock() {
            *slot = Some(Arc::new(server_table));
        }
        SERVER_SNAPSHOT_DIRTY.store(false, Ordering::Release);
        INTEGRATED_SERVER.store(true, Ordering::Relaxed);
        mark_snapshot_dirty();
        record_free_rename(ticket.clone());
        client_logged_out();
        assert!(!INTEGRATED_SERVER.load(Ordering::Relaxed));
        assert!(!take_snapshot_dirty());
        assert!(runtime_enchantments().is_none());
        assert!(server_enchantments().is_none());
        assert!(SERVER_SNAPSHOT_DIRTY.load(Ordering::Acquire));
        assert!(!take_matching_free_rename(&ticket));
    }

    #[test]
    fn legacy_name_comparison_folds_only_format_codes() {
        assert_eq!(canonical_legacy_name("钻石剑Foo§a"), "钻石剑Foo§a");
        assert_eq!(canonical_legacy_name("钻石剑Foo§A"), "钻石剑Foo§a");
        assert_eq!(canonical_legacy_name("§l§OHello§R"), "§l§oHello§r");
        assert_eq!(canonical_legacy_name("Foo"), "Foo");
        assert_eq!(canonical_legacy_name("Foo§"), "Foo§");
        // `&` input becomes `§` before comparison, so a formatted re-place and
        // an `&`-typing rename compare against the item's own raw name.
        assert_eq!(
            canonical_legacy_name(&apply_formatting("&aFoo")),
            canonical_legacy_name("§aFoo")
        );
        assert_ne!(
            canonical_legacy_name(&apply_formatting("&aFoo")),
            canonical_legacy_name("Foo")
        );
        assert_ne!(canonical_legacy_name("Foo"), canonical_legacy_name("foo"));
    }
}
