//! Thin helpers bridging pure rules and Horizon host traits.

use mod_api::*;

/// Find an `ItemKey` by canonical id string (e.g. `"reliquified_artifacts:mimi_dust"`).
pub fn find_item(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_keys().into_iter().find(|k| k.id(host) == id)
}

/// Return true if an entity type id is registered in the host.
pub fn has_entity_type(host: &dyn Host, id: &str) -> bool {
    host.entity_type_keys().into_iter().any(|k| k.id(host) == id)
}

/// Return the canonical block id string at `pos` in `level`, if loaded.
pub fn block_id(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let key = level.block(host, pos)?;
    Some(key.id(host))
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Give `count` of item `id` to `player` via the `ENTITY_ITEMS` capability.
/// Returns `true` if the item exists and at least one item was inserted.
pub fn give_item(host: &mut dyn ServerHost, player: u128, id: &str, count: u32) -> bool {
    let Some(key) = find_item(host, id) else { return false };
    let Some(stack) = ItemStack::new(key, count) else { return false };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return false };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else { return false };
    let resource = ItemResource::of(&stack);
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    inserted > 0
}

/// Play a sound at `at` in `level`.
pub fn play_sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    sound: &str,
    at: [f64; 3],
    source: SoundSource,
    volume: f32,
    pitch: f32,
) {
    let _ = level.play_sound(host, sound, at, source, volume, pitch);
}

/// Spawn a clean-room burst of purple-magenta dust particles at `at`.
pub fn spawn_mimi_particles(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dust_key: Option<ParticleKey>,
    at: [f64; 3],
    rgb: [u8; 3],
) {
    let Some(key) = dust_key else { return };
    let color = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
    let opts = ParticleOptions::dust(key, color, 1.0);
    let _ = level.send_particles(host, &opts, None, at, [0.3, 0.3, 0.3], 0.015, 50);
}

/// Summon `kind` at `at` in `dimension` with optional NBT.
pub fn summon(
    host: &mut dyn ServerHost,
    dimension: &str,
    kind: &str,
    at: [f64; 3],
    nbt: Compound,
) -> Option<u32> {
    host.summon(dimension, kind, at, nbt)
}

/// Player `ENTITY_ITEMS` slot index for the off-hand (main=0..36, armor=36..40, offhand=40).
const PLAYER_OFF_HAND_SLOT: usize = 40;

/// Consume 1 item matching `expected` from the player's active hand transactionally.
/// Used instead of `hurt_and_break` because `mimi_dust` is stackable and non-damageable.
pub fn consume_held_item(
    host: &mut dyn ServerHost,
    player: u128,
    hand: Hand,
    expected: &ItemResource,
) -> bool {
    let Some(p) = host.player(player) else { return false };
    let slot = match hand {
        Hand::Main => p.selected_slot(host),
        Hand::Off => Some(PLAYER_OFF_HAND_SLOT),
    };
    let Some(slot) = slot else { return false };
    let Some(items) = p.entity().capability(host, &ENTITY_ITEMS, ()) else { return false };
    host.transaction(|host, tx| {
        if items.extract(host, tx, slot, expected, 1) > 0 {
            Ok::<(), ()>(())
        } else {
            Err(())
        }
    })
    .is_ok()
}

/// Return the world position of an entity id, if live.
pub fn entity_position(host: &dyn Host, entity_id: u32) -> Option<[f64; 3]> {
    host.entity(entity_id)?.position(host)
}

/// Apply upstream `MimiDustItem.useOn` attribute bonuses (`MAX_HEALTH` and `ATTACK_DAMAGE`,
/// `Operation.ADD_VALUE`, permanent) and heal the awakened mimic to its new max health.
pub fn apply_mimic_attributes(host: &mut dyn ServerHost, eid: u32, bonus: f32) -> bool {
    let Some(living) = host.entity(eid).and_then(|e| host.living(e)) else {
        return false;
    };
    let amount = f64::from(bonus);
    let mut applied_hp = false;
    if let Ok(id) = Identifier::parse(crate::rules::MIMIC_BONUS_HEALTH_MODIFIER) {
        applied_hp = living.add_attribute_modifier(
            host,
            "minecraft:max_health",
            AttributeModifier::new(id, amount, AttributeOperation::AddValue),
            ModifierLifetime::Permanent,
        );
    }
    if let Ok(id) = Identifier::parse(crate::rules::MIMIC_BONUS_ATTACK_MODIFIER) {
        let _ = living.add_attribute_modifier(
            host,
            "minecraft:attack_damage",
            AttributeModifier::new(id, amount, AttributeOperation::AddValue),
            ModifierLifetime::Permanent,
        );
    }
    let target_hp = living.max_health(host).unwrap_or(20.0 + if applied_hp { bonus } else { 0.0 });
    let final_hp = if applied_hp { target_hp } else { target_hp + bonus };
    living.set_health(host, final_hp)
}

/// Return the living handle for a player UUID.
#[allow(dead_code)]
pub fn living_player(host: &dyn ServerHost, player: u128) -> Option<LivingRef> {
    host.player(player).and_then(|p| host.living(p.entity()))
}

/// Convert a `Hand` to its corresponding `EquipmentSlot`.
#[allow(dead_code)]
pub fn hand_slot(hand: Hand) -> EquipmentSlot {
    match hand {
        Hand::Main => EquipmentSlot::MainHand,
        Hand::Off => EquipmentSlot::OffHand,
    }
}
