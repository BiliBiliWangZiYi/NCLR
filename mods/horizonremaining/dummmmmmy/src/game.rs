//! Thin helpers bridging `rules.rs` and Horizon host traits.

use crate::rules::{dispense_yaw, is_replaceable_block_id, offset_pos_vec, BossColor, DummySlot, DUMMY_ITEM_ID};
use mod_api::*;
use std::sync::OnceLock;

/// Registry keys requested during `Hooks::register`.
pub struct RegisteredKeys {
    pub particle_crit: ParticleKey,
    pub particle_damage_indicator: ParticleKey,
    pub particle_block: ParticleKey,
    pub effect_poison: EffectKey,
    pub effect_regeneration: EffectKey,
}

static KEYS: OnceLock<RegisteredKeys> = OnceLock::new();

/// Request particle and effect keys from Horizon's registrar.
pub fn request_keys(r: &mut dyn Registrar) {
    let _ = KEYS.set(RegisteredKeys {
        particle_crit: r.particle_key("minecraft:crit"),
        particle_damage_indicator: r.particle_key("minecraft:damage_indicator"),
        particle_block: r.particle_key("minecraft:block"),
        effect_poison: r.effect_key("minecraft:poison"),
        effect_regeneration: r.effect_key("minecraft:regeneration"),
    });
}

/// Access previously registered particle/effect keys, if `register` has run.
pub fn keys() -> Option<&'static RegisteredKeys> {
    KEYS.get()
}

/// Send a message back to whichever source executed a `/dummmmmmy` command.
pub fn reply(host: &mut dyn ServerHost, source: &CommandSource, text: impl Into<String>) {
    let msg = text.into();
    match source {
        CommandSource::Player { player, .. } => {
            let _ = player.tell(host, Text::literal(msg));
        }
        _ => {
            eprintln!("[dummmmmmy] {msg}");
        }
    }
}

/// Send an action-bar DPS/HPS readout to a player.
pub fn action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(text.into()));
    }
}

/// Convert a `DummySlot` to Horizon's `EquipmentSlot`.
pub fn to_equipment_slot(slot: DummySlot) -> EquipmentSlot {
    match slot {
        DummySlot::Head => EquipmentSlot::Head,
        DummySlot::Chest => EquipmentSlot::Chest,
        DummySlot::Legs => EquipmentSlot::Legs,
        DummySlot::Feet => EquipmentSlot::Feet,
        DummySlot::MainHand => EquipmentSlot::MainHand,
        DummySlot::OffHand => EquipmentSlot::OffHand,
    }
}

/// Convert a `BossColor` to Horizon's `BossBarColor`.
pub fn to_boss_bar_color(color: BossColor) -> BossBarColor {
    match color {
        BossColor::Pink => BossBarColor::Pink,
        BossColor::Blue => BossBarColor::Blue,
        BossColor::Red => BossBarColor::Red,
        BossColor::Green => BossBarColor::Green,
        BossColor::Yellow => BossBarColor::Yellow,
        BossColor::Purple => BossBarColor::Purple,
        BossColor::White => BossBarColor::White,
    }
}

/// Offset a block position by one step along a unit face vector.
pub fn offset_pos(pos: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    offset_pos_vec(pos, face)
}

/// Yaw rotation matching vanilla `Direction.toYRot()` for dispenser placement.
pub fn dispense_target_yaw(facing: Direction) -> f32 {
    let [dx, _dy, dz] = facing.normal();
    dispense_yaw(dx, dz)
}

/// Return true if a block id at `pos` is air / replaceable for dummy placement.
pub fn is_replaceable_block(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(block_key) = level.block(host, pos) else {
        return false;
    };
    is_replaceable_block_id(&block_key.id(host))
}

/// Return true if the block at `pos` is air (empty).
pub fn is_air_block(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(block_key) = level.block(host, pos) else {
        return false;
    };
    let id = block_key.id(host);
    matches!(
        id.as_str(),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// Build an NBT compound to summon a `dummmmmmy:target_dummy` entity.
pub fn build_dummy_nbt(yaw: f32, max_health: f32, custom_name: Option<&str>) -> Compound {
    let mut nbt = Compound::new();
    nbt.insert("NoAI".into(), Tag::Byte(1));
    nbt.insert("NoGravity".into(), Tag::Byte(1));
    nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
    nbt.insert("CanPickUpLoot".into(), Tag::Byte(0));
    nbt.insert(
        "Rotation".into(),
        Tag::List(vec![Tag::Float(yaw.to_bits()), Tag::Float(0.0f32.to_bits())]),
    );
    nbt.insert("Health".into(), Tag::Float(max_health.to_bits()));
    if let Some(name) = custom_name {
        nbt.insert("CustomName".into(), Tag::String(name.into()));
        nbt.insert("CustomNameVisible".into(), Tag::Byte(0));
    }
    nbt
}

/// Play a sound at a world position.
pub fn play_sound(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [f64; 3],
    sound: &str,
    source: SoundSource,
    volume: f32,
    pitch: f32,
) {
    if let Some(level) = host.level(dimension) {
        let _ = level.play_sound(host, sound, pos, source, volume, pitch);
    }
}

/// Build a `dummmmmmy:target_dummy` item stack, optionally carrying a custom name.
pub fn make_dummy_stack(host: &dyn Host, custom_name: Option<&str>) -> Option<ItemStack> {
    let item_key = dummy_item_key(host)?;
    let mut stack = ItemStack::new(item_key, 1)?;
    if let Some(name) = custom_name {
        let mut patch = Compound::new();
        patch.insert("minecraft:custom_name".into(), Tag::String(name.into()));
        let _ = stack.set_components(patch);
    }
    Some(stack)
}

/// Spawn a `dummmmmmy:target_dummy` item stack at `pos`.
pub fn drop_dummy_item(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [f64; 3],
    custom_name: Option<&str>,
) {
    let Some(level) = host.level(dimension) else {
        return;
    };
    let Some(stack) = make_dummy_stack(host, custom_name) else {
        return;
    };
    let _ = level.spawn_item(host, pos[0], pos[1] + 0.5, pos[2], stack, 10);
}

/// Create an item key for `dummmmmmy:target_dummy`.
pub fn dummy_item_key(host: &dyn Host) -> Option<ItemKey> {
    let id = Identifier::parse(DUMMY_ITEM_ID).ok()?;
    host.item_key(&id)
}

/// Read the item ID string of an `ItemStack`.
pub fn stack_item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Set a `minecraft:target` block's power at `pos` (0..=15) if the block there is a target block.
pub fn set_target_block_power(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    power: i32,
) {
    let Some(level) = host.level(dimension) else {
        return;
    };
    let Some(block_key) = level.block(host, pos) else {
        return;
    };
    if block_key.id(host) != "minecraft:target" {
        return;
    }
    let clamped = power.clamp(0, 15);
    let state_name = format!("minecraft:target[power={clamped}]");
    if let Some(state) = host.block_state_id(&state_name) {
        let _ = level.set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
    }
}

/// Spawn a small particle burst at `pos` when a dummy is hit or dismantled.
pub fn spawn_burst_particles(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [f64; 3],
    key: ParticleKey,
    count: i32,
    spread: [f64; 3],
    speed: f64,
    block_state_name: Option<&str>,
) {
    let Some(level) = host.level(dimension) else {
        return;
    };
    let opts = ParticleOptions::simple(key);
    let state = block_state_name.and_then(|s| host.block_state_id(s));
    let _ = level.send_particles(host, &opts, state, pos, spread, speed, count);
}

/// Deterministic boss bar id for a dummy entity id.
pub fn boss_bar_id(entity_id: u32) -> String {
    format!("dummmmmmy:boss_{entity_id}")
}

/// Update (or create/hide) the boss bar for a dummy.
pub fn sync_boss_bar(
    host: &mut dyn ServerHost,
    entity_id: u32,
    name: &str,
    color: BossColor,
    visible: bool,
    progress: f32,
    viewers: &[u128],
) {
    let id = boss_bar_id(entity_id);
    if !visible {
        if let Some(bar) = host.boss_bar(&id) {
            let _ = bar.set_visible(host, false);
            let _ = bar.remove(host);
        }
        return;
    }
    let bar = if let Some(existing) = host.boss_bar(&id) {
        existing
    } else {
        match host.create_boss_bar(&id, Text::literal(name.to_string())) {
            Ok(Some(created)) => created,
            _ => return,
        }
    };
    let _ = bar.set_name(host, Text::literal(name.to_string()));
    let _ = bar.set_color(host, to_boss_bar_color(color));
    let _ = bar.set_overlay(host, BossBarOverlay::Notched12);
    let _ = bar.set_max(host, 1000);
    let _ = bar.set_value(host, (progress.clamp(0.0, 1.0) * 1000.0).round() as i32);
    let _ = bar.set_visible(host, true);
    for &uuid in viewers {
        if let Some(player) = host.player(uuid) {
            let _ = bar.add_player(host, player);
        }
    }
}
