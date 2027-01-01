//! Thin helpers bridging IntegratedTerminals rules and Horizon host traits.

use crate::rules;
use mod_api::*;

/// Custom NBT-backed data component wrapper (same pattern as Occultism).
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

/// Resolve the namespaced item ID for a stack.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Get the `LivingRef` handle for an online player.
pub fn living(host: &dyn Host, player: u128) -> Option<LivingRef> {
    let entity = host.player(player)?.entity();
    host.living(entity)
}

/// Read the integer network group ID stored on a portable terminal stack.
pub fn get_group_id(stack: &ItemStack) -> Option<i32> {
    match stack.get(&Nbt(rules::COMPONENT_GROUP_ID))? {
        Tag::Int(v) => Some(v),
        Tag::Short(v) => Some(i32::from(v)),
        Tag::Byte(v) => Some(i32::from(v)),
        Tag::Compound(c) => match c.get(&"id".into()) {
            Some(Tag::Int(v)) => Some(*v),
            _ => None,
        },
        _ => None,
    }
}

/// Store the integer network group ID on a portable terminal stack.
pub fn set_group_id(stack: &mut ItemStack, group_id: i32) {
    let _ = stack.set(&Nbt(rules::COMPONENT_GROUP_ID), Tag::Int(group_id));
}

/// Read whether a portable terminal stack has been ender-upgraded.
pub fn is_ender_upgraded(stack: &ItemStack) -> bool {
    match stack.get(&Nbt(rules::COMPONENT_ENDER_UPGRADED)) {
        Some(Tag::Byte(v)) => v != 0,
        Some(Tag::Int(v)) => v != 0,
        Some(Tag::Compound(c)) => matches!(c.get(&"value".into()), Some(Tag::Byte(v)) if *v != 0),
        _ => false,
    }
}

/// Mark a portable terminal stack as ender-upgraded.
pub fn set_ender_upgraded(stack: &mut ItemStack, upgraded: bool) {
    let _ = stack.set(
        &Nbt(rules::COMPONENT_ENDER_UPGRADED),
        Tag::Byte(i8::from(upgraded)),
    );
}

/// Consume 1 item from the player's hand unless the player is in creative mode.
pub fn shrink_hand(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: &ItemStack) {
    if host.player(player).and_then(|p| p.is_creative(host)) == Some(true) {
        return;
    }
    let Some(living) = living(host, player) else {
        return;
    };
    let left = stack.clone().shrink(1);
    let _ = living.set_hand_item(host, hand, left);
}

/// Play a sound at a block position for all nearby players.
pub fn play_block_sound(host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], sound: &str) {
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    if let Some(level) = host.level(dim) {
        let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0);
    }
}

/// Convert a block hit `Direction` into a valid `facing` property value for terminal blocks.
pub fn facing_from_direction(dir: Direction) -> &'static str {
    match dir {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// Dimension string for a `LevelDimension`.
pub fn dim_key(dim: LevelDimension) -> &'static str {
    match dim {
        LevelDimension::Overworld => "minecraft:overworld",
        LevelDimension::Nether => "minecraft:the_nether",
        LevelDimension::End => "minecraft:the_end",
        _ => "minecraft:overworld",
    }
}

/// Give `count` of `item_id` to a player's inventory via the entity items capability.
pub fn give_item(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> bool {
    let Ok(ident) = Identifier::parse(item_id) else {
        return false;
    };
    let Some(key) = host.item_key(&ident) else {
        return false;
    };
    let Some(stack) = ItemStack::new(key, count.clamp(1, 99)) else {
        return false;
    };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let resource = ItemResource::of(&stack);
    let wanted = stack.count();
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, wanted)))
        .unwrap_or(0);
    inserted > 0
}

/// Set a block state by id at `pos`.
#[allow(dead_code)]
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}
