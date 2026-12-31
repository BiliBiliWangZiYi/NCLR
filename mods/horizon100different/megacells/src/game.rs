//! Thin helpers bridging pure rules and Horizon host traits.

use crate::rules::{BulkCell, CellTier, StandardCell};
use mod_api::*;

/// NBT key inside `minecraft:custom_data` storing encoded BulkCell state.
pub const BULK_DATA_KEY: &str = "megacells_bulk";
/// NBT key inside `minecraft:custom_data` storing encoded StandardCell state.
pub const CELL_DATA_KEY: &str = "megacells_cell";
/// Vanilla component ID used for persisting mod cell data on stacks.
const CUSTOM_DATA_COMPONENT: &str = "minecraft:custom_data";

/// Minimal raw NBT component wrapper for `ItemStack::get`/`set`.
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

/// Extract a player UUID from a `CommandSource`, if run by a player.
pub fn source_player(source: &CommandSource) -> Option<u128> {
    match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    }
}

/// Send feedback to a command source (player or server console).
pub fn reply(host: &mut dyn ServerHost, source: &CommandSource, text: impl Into<String>) {
    let msg = text.into();
    if let Some(uuid) = source_player(source) {
        tell(host, uuid, msg);
    } else {
        let _ = host.commands().feedback(Text::literal(msg));
    }
}

/// Read the `minecraft:custom_data` compound on an `ItemStack`, if present.
pub fn custom_data(stack: &ItemStack) -> Option<Compound> {
    match stack.get(&Nbt(CUSTOM_DATA_COMPONENT))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// Write a string field inside `minecraft:custom_data` on an `ItemStack`.
pub fn set_custom_string(stack: &mut ItemStack, key: &str, value: String) {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key.into(), Tag::String(value.as_str().into()));
    let _ = stack.set(&Nbt(CUSTOM_DATA_COMPONENT), Tag::Compound(c));
}

/// Read a string field from `minecraft:custom_data` on an `ItemStack`.
pub fn get_custom_string(stack: &ItemStack, key: &str) -> Option<String> {
    match custom_data(stack)?.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Load a `BulkCell` state from an `ItemStack`, or return an empty default cell.
pub fn load_bulk_cell(stack: &ItemStack) -> BulkCell {
    get_custom_string(stack, BULK_DATA_KEY)
        .and_then(|raw| BulkCell::decode(&raw))
        .unwrap_or_default()
}

/// Save a `BulkCell` state back onto an `ItemStack`.
pub fn save_bulk_cell(stack: &mut ItemStack, cell: &BulkCell) {
    set_custom_string(stack, BULK_DATA_KEY, cell.encode());
}

/// Load a `StandardCell` state from an `ItemStack`, or return an empty cell for `tier`.
pub fn load_standard_cell(stack: &ItemStack, tier: CellTier, is_fluid: bool) -> StandardCell {
    get_custom_string(stack, CELL_DATA_KEY)
        .and_then(|raw| StandardCell::decode(&raw))
        .unwrap_or_else(|| {
            if is_fluid {
                StandardCell::new_fluid(tier)
            } else {
                StandardCell::new_item(tier)
            }
        })
}

/// Save a `StandardCell` state back onto an `ItemStack`.
pub fn save_standard_cell(stack: &mut ItemStack, cell: &StandardCell) {
    set_custom_string(stack, CELL_DATA_KEY, cell.encode());
}

/// Check whether a player is sneaking.
pub fn is_sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.entity().is_shift_key_down(host))
        == Some(true)
}

/// Get the stack currently held in `hand` by `player`.
pub fn hand_item(host: &dyn Host, player: u128, hand: Hand) -> Option<ItemStack> {
    let entity = host.player(player)?.entity();
    let living = host.living(entity)?;
    living.hand_item(host, hand)
}

/// Replace the stack currently held in `hand` by `player`.
pub fn set_hand_item(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: Option<ItemStack>) {
    let Some(entity) = host.player(player).map(|p| p.entity()) else {
        return;
    };
    let Some(living) = host.living(entity) else {
        return;
    };
    let _ = living.set_hand_item(host, hand, stack);
}

/// Look up an item's registered ID string.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Look up a block's registered ID string from a `BlockKey`.
pub fn block_id(host: &dyn Host, block: BlockKey) -> String {
    block.id(host)
}

/// Convert a `CommandInvocation` back into a whitespace-joined command line for `MegaCommand::parse`.
pub fn command_text(inv: &CommandInvocation) -> String {
    let mut parts: Vec<String> = inv.literals.clone();
    for arg in &inv.arguments {
        match &arg.value {
            CommandArgumentValue::String(s) => parts.push(s.clone()),
            CommandArgumentValue::Integer(i) => parts.push(i.to_string()),
            CommandArgumentValue::Long(l) => parts.push(l.to_string()),
            CommandArgumentValue::Number(n) => parts.push(n.to_string()),
            CommandArgumentValue::Boolean(b) => parts.push(b.to_string()),
            CommandArgumentValue::Id(id) => parts.push(id.to_string()),
            _ => {}
        }
    }
    parts.join(" ")
}
