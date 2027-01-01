//! Thin Horizon host helpers bridging `rules.rs` and `horizon-mod-api`.

use crate::rules::{
    CompassData, CompassState, StructureEntry, COMP_COMPASS_STATE, COMP_DAMAGE,
    COMP_DISPLAY_COORDS, COMP_FOUND_X, COMP_FOUND_Z, COMP_IS_GROUP, COMP_PREV_POS, COMP_SAMPLES,
    COMP_SEARCH_RADIUS, COMP_STRUCTURE_ID, ITEM_ID,
};
use mod_api::*;

/// NBT-backed custom data component wrapper (same pattern as Occultism's `game::Nbt`).
pub struct NbtComp(pub &'static str);

impl Component for NbtComp {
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

/// Read an `i32` component from a stack.
pub fn get_int(stack: &ItemStack, key: &'static str) -> Option<i32> {
    match stack.get(&NbtComp(key))? {
        Tag::Int(v) => Some(v),
        Tag::Short(v) => Some(i32::from(v)),
        Tag::Byte(v) => Some(i32::from(v)),
        _ => None,
    }
}

/// Read a `bool` component from a stack.
pub fn get_bool(stack: &ItemStack, key: &'static str) -> Option<bool> {
    match stack.get(&NbtComp(key))? {
        Tag::Byte(v) => Some(v != 0),
        Tag::Int(v) => Some(v != 0),
        _ => None,
    }
}

/// Read a `String` component from a stack.
pub fn get_str(stack: &ItemStack, key: &'static str) -> Option<String> {
    match stack.get(&NbtComp(key))? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read all 10 Explorer's Compass data components into a pure [`CompassData`].
pub fn read_compass(stack: &ItemStack) -> CompassData {
    CompassData {
        structure_id: get_str(stack, COMP_STRUCTURE_ID).filter(|s| !s.is_empty()),
        state: CompassState::from_id(get_int(stack, COMP_COMPASS_STATE).unwrap_or(0)),
        found_x: get_int(stack, COMP_FOUND_X).unwrap_or(0),
        found_z: get_int(stack, COMP_FOUND_Z).unwrap_or(0),
        search_radius: get_int(stack, COMP_SEARCH_RADIUS).unwrap_or(-1),
        samples: get_int(stack, COMP_SAMPLES).unwrap_or(-1),
        display_coords: get_bool(stack, COMP_DISPLAY_COORDS).unwrap_or(true),
        is_group: get_bool(stack, COMP_IS_GROUP).unwrap_or(false),
        prev_pos: get_str(stack, COMP_PREV_POS)
            .map(|s| crate::rules::parse_prev_pos(&s))
            .unwrap_or_default(),
        damage: get_int(stack, COMP_DAMAGE).unwrap_or(0),
    }
}

/// Write all 10 Explorer's Compass data components onto `stack`.
pub fn write_compass(stack: &mut ItemStack, data: &CompassData) {
    let sid = data.structure_id.as_deref().unwrap_or("");
    let _ = stack.set(&NbtComp(COMP_STRUCTURE_ID), Tag::String(sid.into()));
    let _ = stack.set(&NbtComp(COMP_COMPASS_STATE), Tag::Int(data.state.id()));
    let _ = stack.set(&NbtComp(COMP_FOUND_X), Tag::Int(data.found_x));
    let _ = stack.set(&NbtComp(COMP_FOUND_Z), Tag::Int(data.found_z));
    let _ = stack.set(&NbtComp(COMP_SEARCH_RADIUS), Tag::Int(data.search_radius));
    let _ = stack.set(&NbtComp(COMP_SAMPLES), Tag::Int(data.samples));
    let _ = stack.set(
        &NbtComp(COMP_DISPLAY_COORDS),
        Tag::Byte(i8::from(data.display_coords)),
    );
    let _ = stack.set(&NbtComp(COMP_IS_GROUP), Tag::Byte(i8::from(data.is_group)));
    let prev = crate::rules::format_prev_pos(&data.prev_pos);
    let _ = stack.set(&NbtComp(COMP_PREV_POS), Tag::String(prev.as_str().into()));
    let _ = stack.set(&NbtComp(COMP_DAMAGE), Tag::Int(data.damage));
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Send an action bar line to a player.
pub fn action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(text.into()));
    }
}

/// Return the registry id string of an item stack.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Whether `stack` is an Explorer's Compass.
pub fn is_compass(host: &dyn Host, stack: &ItemStack) -> bool {
    item_id(host, stack) == ITEM_ID
}

/// Locate which inventory slot (main hand or offhand, slot 40) currently holds an Explorer's Compass.
pub fn find_held_compass(host: &dyn Host, player: PlayerRef) -> Option<(u32, ItemStack)> {
    let selected = player.selected_slot(host).unwrap_or(0) as u32;
    let slots = player.inventory_slots(host)?;
    // Prefer main hand
    if let Some((_, st)) = slots.iter().find(|(s, st)| *s == selected && is_compass(host, st)) {
        return Some((selected, st.clone()));
    }
    // Offhand slot in vanilla player inventory is 40
    if let Some((_, st)) = slots.iter().find(|(s, st)| *s == 40 && is_compass(host, st)) {
        return Some((40, st.clone()));
    }
    None
}

/// Locate a held Explorer's Compass on the client side using `local_equipment`
/// (`player_inventory_slots` is server-only and returns `None` on a client).
pub fn find_held_compass_client(host: &dyn ClientHost) -> Option<ItemStack> {
    let selected = host.local_selected_slot().unwrap_or(0) as usize;
    if let Some(Some(st)) = host.local_inventory().and_then(|inv| inv.get(selected).cloned())
        && is_compass(host, &st)
    {
        return Some(st);
    }
    if let Some(st) = host.local_offhand()
        && is_compass(host, &st)
    {
        return Some(st);
    }
    None
}

/// Built-in vanilla structure fallback when `level.datapack_entries` is empty or unavailable.
pub const VANILLA_STRUCTURES: [&str; 34] = [
    "minecraft:ancient_city",
    "minecraft:bastion_remnant",
    "minecraft:buried_treasure",
    "minecraft:desert_pyramid",
    "minecraft:end_city",
    "minecraft:fortress",
    "minecraft:igloo",
    "minecraft:jungle_pyramid",
    "minecraft:mansion",
    "minecraft:mineshaft",
    "minecraft:mineshaft_mesa",
    "minecraft:monument",
    "minecraft:nether_fossil",
    "minecraft:ocean_ruin_cold",
    "minecraft:ocean_ruin_warm",
    "minecraft:pillager_outpost",
    "minecraft:ruined_portal",
    "minecraft:ruined_portal_desert",
    "minecraft:ruined_portal_jungle",
    "minecraft:ruined_portal_mountain",
    "minecraft:ruined_portal_nether",
    "minecraft:ruined_portal_ocean",
    "minecraft:ruined_portal_swamp",
    "minecraft:shipwreck",
    "minecraft:shipwreck_beached",
    "minecraft:stronghold",
    "minecraft:swamp_hut",
    "minecraft:trail_ruins",
    "minecraft:trial_chambers",
    "minecraft:village_desert",
    "minecraft:village_plains",
    "minecraft:village_savanna",
    "minecraft:village_snowy",
    "minecraft:village_taiga",
];

/// Guess a structure's primary dimension from its id when cross-dimension placement metadata isn't exposed.
pub fn guess_dimension(id: &str) -> &'static str {
    match id {
        "minecraft:bastion_remnant"
        | "minecraft:fortress"
        | "minecraft:nether_fossil"
        | "minecraft:ruined_portal_nether" => "minecraft:the_nether",
        "minecraft:end_city" => "minecraft:the_end",
        _ => "minecraft:overworld",
    }
}

/// Guess a structure's display category/group from its id.
pub fn guess_group(id: &str) -> &'static str {
    if id.contains("village") {
        "village"
    } else if id.contains("ruined_portal") {
        "ruined_portal"
    } else if id.contains("ocean_ruin") {
        "ocean_ruin"
    } else if id.contains("shipwreck") {
        "shipwreck"
    } else if id.contains("mineshaft") {
        "mineshaft"
    } else if id.contains("fortress") || id.contains("bastion") || id.contains("nether") {
        "nether"
    } else if id.contains("end_") {
        "end"
    } else {
        "surface"
    }
}

/// Build the allowed structure catalog for the given server level and config.
pub fn build_catalog(host: &dyn Host, level: LevelRef, cfg: &crate::rules::Config) -> Vec<StructureEntry> {
    let mut ids = level
        .datapack_entries(host, "worldgen/structure")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| VANILLA_STRUCTURES.iter().map(|s| (*s).to_string()).collect());
    ids.sort();
    ids.dedup();
    let current_dim = level
        .dimension()
        .id(host)
        .unwrap_or_else(|| "minecraft:overworld".to_string());
    ids.into_iter()
        .filter(|id| cfg.is_structure_allowed(id))
        .map(|id| {
            let dim = if id.starts_with("minecraft:") {
                guess_dimension(&id).to_string()
            } else {
                current_dim.clone()
            };
            let group = guess_group(&id).to_string();
            let xp_levels = cfg.xp_levels_for(&id);
            StructureEntry {
                id,
                group,
                dimension: dim,
                xp_levels,
            }
        })
        .collect()
}

/// Check if a block column at `(x, y, z)` is a safe spot to stand, matching `TeleportPacket.isValidTeleportPosition`:
/// non-free floor below, free/passable feet and head.
pub fn is_safe_teleport_y(host: &dyn Host, level: LevelRef, x: i32, y: i32, z: i32) -> bool {
    let is_free = |pos: [i32; 3]| -> Option<bool> {
        let blk = level.block(host, pos)?;
        Some(crate::rules::is_teleport_free_block(&blk.id(host)))
    };
    is_free([x, y - 1, z]) == Some(false)
        && is_free([x, y, z]) == Some(true)
        && is_free([x, y + 1, z]) == Some(true)
}
