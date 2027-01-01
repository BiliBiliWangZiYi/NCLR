//! Thin helpers bridging `rules.rs` and Horizon host traits.

use crate::rules::{CompassData, CompassState, ITEM_ID, COMPONENT_ID};
use mod_api::*;

/// Custom NBT data component wrapper for `naturescompass:compass_data`.
pub struct CompassNbt;

impl Component for CompassNbt {
    type Value = Tag;
    fn id(&self) -> &str {
        COMPONENT_ID
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Check if an [`ItemStack`] is a Nature's Compass.
pub fn is_compass(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == ITEM_ID
}

/// Encode [`CompassData`] into an NBT [`Compound`].
pub fn encode_compass_data(data: &CompassData) -> Compound {
    let mut nbt = Compound::new();
    nbt.insert("state".into(), Tag::Int(data.state.id()));
    if let Some(ref b) = data.biome_id {
        nbt.insert("biome_id".into(), Tag::String(b.as_str().into()));
    }
    if let Some(ref d) = data.dimension {
        nbt.insert("dimension".into(), Tag::String(d.as_str().into()));
    }
    nbt.insert("found_x".into(), Tag::Int(data.found_x));
    nbt.insert("found_y".into(), Tag::Int(data.found_y));
    nbt.insert("found_z".into(), Tag::Int(data.found_z));
    nbt.insert("search_radius".into(), Tag::Int(data.search_radius));
    nbt.insert("samples".into(), Tag::Int(data.samples));
    nbt.insert("display_coords".into(), Tag::Byte(i8::from(data.display_coords)));
    nbt.insert("damage".into(), Tag::Int(data.damage));
    let mut prev = Vec::with_capacity(data.prev_pos.len());
    for &[x, z] in &data.prev_pos {
        let mut entry = Compound::new();
        entry.insert("x".into(), Tag::Int(x));
        entry.insert("z".into(), Tag::Int(z));
        prev.push(Tag::Compound(entry));
    }
    nbt.insert("prev_pos".into(), Tag::List(prev));
    nbt
}

/// Decode [`CompassData`] from an NBT [`Compound`].
pub fn decode_compass_data(nbt: &Compound) -> CompassData {
    let get_int = |k: &str| match nbt.get(&k.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    };
    let get_str = |k: &str| match nbt.get(&k.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    };
    let get_bool = |k: &str| match nbt.get(&k.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        _ => None,
    };
    let mut prev_pos = Vec::new();
    if let Some(Tag::List(list)) = nbt.get(&"prev_pos".into()) {
        for tag in list {
            if let Tag::Compound(c) = tag {
                let x = match c.get(&"x".into()) {
                    Some(Tag::Int(v)) => *v,
                    _ => continue,
                };
                let z = match c.get(&"z".into()) {
                    Some(Tag::Int(v)) => *v,
                    _ => continue,
                };
                prev_pos.push([x, z]);
            }
        }
    }
    CompassData {
        state: CompassState::from_id(get_int("state").unwrap_or(0)),
        biome_id: get_str("biome_id"),
        dimension: get_str("dimension"),
        found_x: get_int("found_x").unwrap_or(0),
        found_y: get_int("found_y").unwrap_or(64),
        found_z: get_int("found_z").unwrap_or(0),
        search_radius: get_int("search_radius").unwrap_or(-1),
        samples: get_int("samples").unwrap_or(-1),
        display_coords: get_bool("display_coords").unwrap_or(true),
        prev_pos,
        damage: get_int("damage").unwrap_or(0),
    }
}

/// Read [`CompassData`] from a stack's `naturescompass:compass_data` component.
pub fn read_compass_data(stack: &ItemStack) -> CompassData {
    match stack.get(&CompassNbt) {
        Some(Tag::Compound(c)) => decode_compass_data(&c),
        _ => CompassData::default(),
    }
}

/// Write [`CompassData`] into a stack's `naturescompass:compass_data` component.
pub fn write_compass_data(stack: &mut ItemStack, data: &CompassData) {
    let _ = stack.set(&CompassNbt, Tag::Compound(encode_compass_data(data)));
}

/// Locate a held Nature's Compass in `player`'s main hand or off hand (`ItemUtils.getHeldNatureCompass`).
pub fn find_held_compass(host: &dyn Host, player: PlayerRef) -> Option<(Hand, ItemStack)> {
    let living = host.living(player.entity())?;
    for hand in [Hand::Main, Hand::Off] {
        if let Some(stack) = living.hand_item(host, hand)
            && is_compass(host, &stack)
        {
            return Some((hand, stack));
        }
    }
    None
}

/// Save an updated Nature's Compass stack back into `player`'s `hand`.
pub fn set_held_compass(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: ItemStack) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    living
        .set_hand_item(host, hand, Some(stack))
        .unwrap_or(false)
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

/// True if `player` is currently sneaking (shift key held).
pub fn is_sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    player.entity().is_shift_key_down(host) == Some(true)
}

/// True if a block state string represents passable air.
fn is_air_state(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| host.block_state_string(s))
        .is_some_and(|s| {
            matches!(
                s.split('[').next().unwrap_or(&s),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        })
}

/// Find a safe standing Y coordinate at `(x, z)` near `fallback_y` when chunks are loaded.
/// Scans downward from the top of the build range; returns `fallback_y` if chunk isn't loaded.
pub fn safe_surface_y(host: &dyn Host, level: LevelRef, x: i32, z: i32, fallback_y: i32) -> i32 {
    if !level.is_loaded(host, [x, fallback_y, z]) {
        return fallback_y.clamp(-60, 256);
    }
    let (min_y, max_y) = level.height(host).unwrap_or((-64, 320));
    let start_y = max_y.saturating_sub(2).min(318);
    let end_y = min_y.saturating_add(1).max(-60);
    for y in (end_y..=start_y).rev() {
        let feet_air = is_air_state(host, level, [x, y, z]);
        let head_air = is_air_state(host, level, [x, y + 1, z]);
        let ground_solid = level.block_state(host, [x, y - 1, z]).is_some()
            && !is_air_state(host, level, [x, y - 1, z]);
        if feet_air && head_air && ground_solid {
            return y;
        }
    }
    fallback_y.clamp(end_y, start_y)
}

/// Extract a string/identifier/tag argument from a [`CommandInvocation`].
pub fn cmd_str(cmd: &CommandInvocation, name: &str) -> Option<String> {
    cmd.arguments.iter().find_map(|arg| {
        if arg.name == name {
            match &arg.value {
                CommandArgumentValue::String(s) => Some(s.clone()),
                CommandArgumentValue::Id(id) => Some(id.to_string()),
                CommandArgumentValue::ResourceOrTag { tag, id } => {
                    if *tag {
                        Some(format!("#{id}"))
                    } else {
                        Some(id.to_string())
                    }
                }
                _ => None,
            }
        } else {
            None
        }
    })
}
