//! Thin Horizon host glue bridging `rules` and `mod_api` traits.

use crate::rules::{self, CachedTarget, ChargerKind, ChargerState, RedstoneMode, nbt};
use mod_api::*;

/// Slot indices covering a player's main inventory (`0..36`), armor (`100..=103`), and offhand (`-106`).
pub fn player_inventory_slots() -> Vec<i32> {
    let mut slots = Vec::with_capacity(41);
    slots.extend(0..36);
    slots.extend(100..=103);
    slots.push(-106);
    slots
}

/// Convert a direction index (`0..=5`) into `Option<Direction>` (`-1` => `None`).
pub fn direction_from_index(idx: i8) -> Option<Direction> {
    match idx {
        0 => Some(Direction::Down),
        1 => Some(Direction::Up),
        2 => Some(Direction::North),
        3 => Some(Direction::South),
        4 => Some(Direction::West),
        5 => Some(Direction::East),
        _ => None,
    }
}

/// Capability lookup direction order matching upstream `CAPABILITY_DIRECTIONS` (`None` + all 6 faces).
pub const CAPABILITY_SIDES: [i8; 7] = [-1, 0, 1, 2, 3, 4, 5];

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Resolve the active `LevelRef` for `dimension` if loaded.
pub fn active_level(host: &dyn ServerHost, dimension: &str) -> Option<LevelRef> {
    let levels = host.levels().list_levels();
    levels
        .iter()
        .copied()
        .find(|lvl| lvl.dimension().id(host).as_deref() == Some(dimension))
        .or_else(|| levels.into_iter().next())
}

fn tag_int(compound: &Compound, key: &str) -> Option<i32> {
    match compound.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Long(v)) => i32::try_from(*v).ok(),
        _ => None,
    }
}

fn tag_bool(compound: &Compound, key: &str) -> Option<bool> {
    match compound.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        Some(Tag::Int(v)) => Some(*v != 0),
        _ => None,
    }
}

fn tag_int_array<'a>(compound: &'a Compound, key: &str) -> Option<&'a [i32]> {
    match compound.get(&key.into()) {
        Some(Tag::IntArray(v)) => Some(v.as_slice()),
        _ => None,
    }
}

/// Hydrate a pure `ChargerState` from a block entity's saved `Compound`.
pub fn read_state(kind: ChargerKind, data: &Compound) -> ChargerState {
    let mut state = ChargerState::new(kind);
    state.energy = tag_int(data, nbt::ENERGY)
        .unwrap_or(0)
        .clamp(0, state.config.capacity);
    state.highlight_area = tag_bool(data, nbt::HIGHLIGHT_AREA).unwrap_or(false);
    state.redstone_mode =
        RedstoneMode::from_index(tag_int(data, nbt::REDSTONE_MODE).unwrap_or(RedstoneMode::Disabled.index()));
    state.is_redstone_powered = tag_bool(data, nbt::IS_REDSTONE_POWERED).unwrap_or(false);
    if kind.can_charge_blocks() {
        state.cursor.x = tag_int(data, nbt::SEARCH_X).unwrap_or(0);
        state.cursor.y = tag_int(data, nbt::SEARCH_Y).unwrap_or(0);
        state.cursor.z = tag_int(data, nbt::SEARCH_Z).unwrap_or(0);
        if let Some(arr) = tag_int_array(data, nbt::CHARGEABLE_BLOCKS) {
            state.chargeable_blocks = CachedTarget::decode_all(arr);
        }
    }
    state
}

/// Persist a `ChargerState` back into a block entity's saved `Compound`.
pub fn write_state(state: &ChargerState, data: &mut Compound) {
    data.insert(nbt::ENERGY.into(), Tag::Int(state.energy));
    data.insert(
        nbt::HIGHLIGHT_AREA.into(),
        Tag::Byte(i8::from(state.highlight_area)),
    );
    data.insert(
        nbt::REDSTONE_MODE.into(),
        Tag::Int(state.redstone_mode.index()),
    );
    data.insert(
        nbt::IS_REDSTONE_POWERED.into(),
        Tag::Byte(i8::from(state.is_redstone_powered)),
    );
    if state.kind.can_charge_blocks() {
        data.insert(nbt::SEARCH_X.into(), Tag::Int(state.cursor.x));
        data.insert(nbt::SEARCH_Y.into(), Tag::Int(state.cursor.y));
        data.insert(nbt::SEARCH_Z.into(), Tag::Int(state.cursor.z));
        data.insert(
            nbt::CHARGEABLE_BLOCKS.into(),
            Tag::IntArray(CachedTarget::encode_all(&state.chargeable_blocks)),
        );
    }
}

/// Build the item-stack NBT compound to preserve when a charger is mined (matching `writeItemStackData`).
pub fn item_stack_data(state: &ChargerState) -> Option<Compound> {
    if !state.should_persist_item_data() {
        return None;
    }
    let mut out = Compound::new();
    out.insert(nbt::ENERGY.into(), Tag::Int(state.energy));
    out.insert(
        nbt::REDSTONE_MODE.into(),
        Tag::Int(state.redstone_mode.index()),
    );
    Some(out)
}

/// Extract persisted `(energy, redstone_mode)` from an item stack's `minecraft:custom_data` component.
pub fn read_item_custom_data(kind: ChargerKind, stack: &ItemStack) -> Option<(i32, RedstoneMode)> {
    let custom = match stack
        .components()?
        .as_nbt()
        .get(&"minecraft:custom_data".into())
    {
        Some(Tag::Compound(c)) => c,
        _ => return None,
    };
    let has_energy = custom.contains_key(&nbt::ENERGY.into());
    let has_mode = custom.contains_key(&nbt::REDSTONE_MODE.into());
    if !has_energy && !has_mode {
        return None;
    }
    let energy = tag_int(custom, nbt::ENERGY)
        .unwrap_or(0)
        .clamp(0, kind.default_capacity());
    let mode = RedstoneMode::from_index(
        tag_int(custom, nbt::REDSTONE_MODE).unwrap_or(RedstoneMode::Disabled.index()),
    );
    Some((energy, mode))
}

/// Whether client-visible charger fields changed and warrant a block-entity sync packet.
pub fn should_sync_to_client(before: &ChargerState, after: &ChargerState) -> bool {
    before.energy != after.energy
        || before.redstone_mode != after.redstone_mode
        || before.is_redstone_powered != after.is_redstone_powered
        || before.highlight_area != after.highlight_area
}

/// Build item hover tooltip lines matching upstream `ChargerBlock.appendItemInformation`.
pub fn format_item_tooltip(kind: ChargerKind, stack: &ItemStack) -> Vec<(Text, u32)> {
    let area = kind.default_area_size();
    let rate = rules::format_energy(kind.default_transfer_rate());
    let cap = rules::format_energy(kind.default_capacity());
    let (area_line, rate_line) = if kind.can_charge_blocks() {
        (
            format!("Charges blocks in a {area}x{area}x{area} area."),
            format!("Charging rate: {rate}/tick per block"),
        )
    } else {
        (
            format!("Charges players' items in a {area}x{area}x{area} area."),
            format!("Charging rate: {rate}/tick per player"),
        )
    };
    let mut lines = vec![
        (Text::literal(area_line), 0xFFFF55),
        (Text::literal(rate_line), 0xAAAAAA),
    ];
    if let Some((energy, mode)) = read_item_custom_data(kind, stack) {
        if energy > 0 {
            lines.push((
                Text::literal(format!(
                    "Energy stored: {} / {cap}",
                    rules::format_energy(energy)
                )),
                0xAAAAAA,
            ));
        }
        if mode != RedstoneMode::Disabled {
            lines.push((
                Text::literal(format!("Redstone mode: {}", mode.display_name())),
                0xAAAAAA,
            ));
        }
    }
    lines
}

/// Deterministic pseudo-random float in `[0.0, 1.0)` derived from world pos + tick.
pub fn det_unit(seed: u64) -> f32 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    ((x >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

/// Spawn a redstone dust particle above an actively transferring charger.
pub fn spawn_charge_particle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dust_key: Option<ParticleKey>,
    pos: [i32; 3],
    fill_pct: f32,
    tick_seed: u64,
) {
    let Some(key) = dust_key else { return };
    if det_unit(tick_seed) > fill_pct {
        return;
    }
    let at = rules::particle_position(
        pos,
        [
            det_unit(tick_seed.wrapping_mul(3).wrapping_add(1)),
            det_unit(tick_seed.wrapping_mul(5).wrapping_add(2)),
            det_unit(tick_seed.wrapping_mul(7).wrapping_add(3)),
        ],
    );
    let options = ParticleOptions::dust(key, [1.0, 0.0, 0.0], 1.0);
    let _ = level.send_particles(host, &options, None, at, [0.0, 0.0, 0.0], 0.0, 1);
}

/// Format a concise status readout for right-click inspection and `/wirelesschargers status`.
pub fn format_status(pos: [i32; 3], state: &ChargerState) -> String {
    let area = state.config.area_size();
    let target_label = if state.kind.can_charge_blocks() {
        "blocks"
    } else {
        "players"
    };
    let mut line = format!(
        "{} @ ({}, {}, {}): {} / {} | {} /tick ({target_label}) | Area: {area}x{area}x{area} | Redstone: {} ({})",
        state.kind.display_name(),
        pos[0],
        pos[1],
        pos[2],
        rules::format_energy(state.energy),
        rules::format_energy(state.config.capacity),
        rules::format_energy(state.config.transfer_rate),
        state.redstone_mode.display_name(),
        if state.can_operate() { "ACTIVE" } else { "PAUSED" },
    );
    if state.kind.can_charge_blocks() {
        line.push_str(&format!(" | Cached targets: {}", state.chargeable_blocks.len()));
    }
    if state.highlight_area {
        line.push_str(" | Highlight: ON");
    }
    line
}
