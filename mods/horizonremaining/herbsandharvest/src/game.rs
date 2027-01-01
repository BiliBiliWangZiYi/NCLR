//! Thin helpers bridging pure rules and Horizon 26.4.1 host traits.

use crate::rules::{CauldronState, CheeseRecipeType, CheeseShelfState, CheeseStage, ChurnState, MilkType, SaltBasinState};
use mod_api::*;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Parse an `Identifier` from a string.
pub fn ident(s: &str) -> Option<Identifier> {
    Identifier::parse(s).ok()
}

/// Resolve a stack's item identifier (`ns:name`).
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Construct a plain `ItemStack` from a namespaced item id.
pub fn make_stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    let id = ident(item_id)?;
    let key = host.item_key(&id)?;
    ItemStack::new(key, count)
}

/// Read whether a player is in creative mode.
pub fn is_creative(host: &dyn Host, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.is_creative(host))
        .unwrap_or(false)
}

/// Give `stack` to `player`'s inventory; returns leftover stack if inventory is full.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let entity = host.player(player).map(PlayerRef::entity)?;
    let items = entity.capability(host, &ENTITY_ITEMS, ())?;
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count.saturating_sub(inserted))
}

/// Give `count` of `item_id` to `player`, dropping any overflow at `drop_pos` if possible.
pub fn give_or_drop(
    host: &mut dyn ServerHost,
    player: u128,
    item_id: &str,
    count: u32,
    drop_pos: [i32; 3],
) {
    let Some(stack) = make_stack(host, item_id, count) else { return };
    if let Some(leftover) = give(host, player, stack) {
        let _ = drop_item(host, drop_pos, &leftover);
    }
}

/// Spawn an item entity at block position `pos`.
pub fn drop_item(host: &mut dyn ServerHost, pos: [i32; 3], stack: &ItemStack) -> bool {
    let Some(item_nbt) = stack.to_nbt(host) else { return false };
    let mut nbt = Compound::new();
    nbt.insert("Item".into(), Tag::Compound(item_nbt));
    nbt.insert("PickupDelay".into(), Tag::Short(10));
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.6, f64::from(pos[2]) + 0.5];
    let dim = host.dimension().to_string();
    host.summon(&dim, "minecraft:item", at, nbt).is_some()
}

/// Set a block state by selector string at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state_str: &str) -> bool {
    let Some(state) = host.block_state_id(state_str) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Read the block id (`ns:name`) at `pos`.
pub fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = level.block_state(host, pos)?;
    let text = host.block_state_string(state)?;
    Some(text.split('[').next().unwrap_or(&text).to_string())
}

/// Check if the block below `pos` is a heat source for the Cheese Cauldron.
pub fn is_heated_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let below = [pos[0], pos[1] - 1, pos[2]];
    block_id_at(host, level, below)
        .map(|id| crate::catalog::is_heat_source(&id))
        .unwrap_or(false)
}

/// Play a sound event at block position `pos`.
pub fn play_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound_id: &str) {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let _ = level.play_sound(host, sound_id, at, SoundSource::Blocks, 1.0, 1.0);
}

/// Read the active level for `host`.
pub fn current_level(host: &dyn ServerHost) -> Option<LevelRef> {
    host.level(host.dimension())
}

/// Read saved NBT data of the block entity at `pos`.
pub fn read_be_nbt(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(BlockEntityRef, Compound)> {
    let be = host.block_entity(level, pos)?;
    let nbt = be.data(host)?;
    Some((be, nbt))
}

/// Replace saved NBT data of the block entity at `pos`.
pub fn write_be_nbt(host: &mut dyn ServerHost, be: BlockEntityRef, nbt: Compound) {
    let _ = be.replace_data(host, nbt);
}

/// Read a string NBT value.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read an integer NBT value.
pub fn nbt_int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read a boolean NBT value.
pub fn nbt_bool(nbt: &Compound, key: &str) -> bool {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => *v != 0,
        _ => false,
    }
}

/// Read a float NBT value (`Tag::Float` stores raw IEEE-754 `u32` bits in Horizon).
pub fn nbt_float(nbt: &Compound, key: &str) -> f32 {
    match nbt.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
        _ => 0.0,
    }
}

/// Load `CauldronState` from block entity NBT.
pub fn load_cauldron(nbt: &Compound) -> CauldronState {
    CauldronState {
        milk: nbt_str(nbt, "Milk").map(|s| MilkType::from_name(&s)).unwrap_or(MilkType::None),
        stage: nbt_str(nbt, "Stage").map(|s| CheeseStage::from_name(&s)).unwrap_or(CheeseStage::Empty),
        recipe: nbt_str(nbt, "Recipe")
            .map(|s| CheeseRecipeType::from_name(&s))
            .unwrap_or(CheeseRecipeType::None),
        heated: nbt_bool(nbt, "Heated"),
        has_rennet: nbt_bool(nbt, "HasRennet"),
        cook_time: nbt_int(nbt, "CookTime").unwrap_or(0),
    }
}

/// Save `CauldronState` into block entity NBT.
pub fn save_cauldron(nbt: &mut Compound, state: CauldronState) {
    nbt.insert("Milk".into(), Tag::String(state.milk.as_str().into()));
    nbt.insert("Stage".into(), Tag::String(state.stage.as_str().into()));
    nbt.insert("Recipe".into(), Tag::String(state.recipe.as_str().into()));
    nbt.insert("Heated".into(), Tag::Byte(i8::from(state.heated)));
    nbt.insert("HasRennet".into(), Tag::Byte(i8::from(state.has_rennet)));
    nbt.insert("CookTime".into(), Tag::Int(state.cook_time));
}

/// Load `ChurnState` from block entity NBT.
pub fn load_churn(nbt: &Compound) -> ChurnState {
    ChurnState {
        is_churning: nbt_bool(nbt, "isChurning"),
        churn_progress: nbt_float(nbt, "churnProgress"),
        animation_phase: nbt_float(nbt, "animationPhase"),
    }
}

/// Save `ChurnState` into block entity NBT.
pub fn save_churn(nbt: &mut Compound, state: ChurnState) {
    nbt.insert("isChurning".into(), Tag::Byte(i8::from(state.is_churning)));
    nbt.insert("churnProgress".into(), Tag::Float(state.churn_progress.to_bits()));
    nbt.insert("animationPhase".into(), Tag::Float(state.animation_phase.to_bits()));
}

/// Load `CheeseShelfState` from block entity NBT.
pub fn load_shelf(nbt: &Compound) -> CheeseShelfState {
    CheeseShelfState {
        input: [nbt_str(nbt, "Input0"), nbt_str(nbt, "Input1")],
        output: [nbt_str(nbt, "Output0"), nbt_str(nbt, "Output1")],
        progress: [nbt_int(nbt, "Progress0").unwrap_or(0), nbt_int(nbt, "Progress1").unwrap_or(0)],
    }
}

/// Save `CheeseShelfState` into block entity NBT.
pub fn save_shelf(nbt: &mut Compound, state: &CheeseShelfState) {
    const IN_KEYS: [&str; 2] = ["Input0", "Input1"];
    const OUT_KEYS: [&str; 2] = ["Output0", "Output1"];
    const PROG_KEYS: [&str; 2] = ["Progress0", "Progress1"];
    for i in 0..2 {
        match &state.input[i] {
            Some(v) => {
                nbt.insert(IN_KEYS[i].into(), Tag::String(v.as_str().into()));
            }
            None => {
                nbt.remove(&IN_KEYS[i].into());
            }
        }
        match &state.output[i] {
            Some(v) => {
                nbt.insert(OUT_KEYS[i].into(), Tag::String(v.as_str().into()));
            }
            None => {
                nbt.remove(&OUT_KEYS[i].into());
            }
        }
        nbt.insert(PROG_KEYS[i].into(), Tag::Int(state.progress[i]));
    }
}

/// Build the cheese cauldron blockstate selector matching `CauldronState`.
pub fn cauldron_state_str(state: CauldronState) -> String {
    format!(
        "herbsandharvest:cheese_cauldron[heated={},milk={},stage={}]",
        state.heated,
        state.milk.as_str(),
        state.stage.as_str()
    )
}

/// Build the cheese shelf blockstate selector matching `CheeseShelfState`.
pub fn shelf_state_str(state: &CheeseShelfState) -> String {
    let slot0 = state
        .input[0]
        .as_deref()
        .map(crate::rules::ShelfCheeseType::from_raw_item)
        .unwrap_or(crate::rules::ShelfCheeseType::Empty);
    let slot1 = state
        .input[1]
        .as_deref()
        .map(crate::rules::ShelfCheeseType::from_raw_item)
        .unwrap_or(crate::rules::ShelfCheeseType::Empty);
    format!(
        "herbsandharvest:cheese_shelf[processing={},slot_0={},slot_1={}]",
        state.is_processing(),
        slot0.as_str(),
        slot1.as_str()
    )
}

/// Parse a `SaltBasinState` from its block state string properties (`stage`, `drying`).
pub fn parse_salt_basin(host: &dyn Host, state: BlockState) -> SaltBasinState {
    parse_salt_basin_text(&host.block_state_string(state).unwrap_or_default())
}

pub fn parse_salt_basin_text(text: &str) -> SaltBasinState {
    let stage = text
        .split(['[', ',', ']'])
        .find_map(|p| p.trim().strip_prefix("stage="))
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(3)
        .min(3);
    let drying = text
        .split(['[', ',', ']'])
        .find_map(|p| p.trim().strip_prefix("drying="))
        .map(|v| v == "true")
        .unwrap_or(false);
    SaltBasinState { stage, drying }
}

/// Parse a `CheeseWheelType` and wedge count from blockstate properties.
pub fn parse_cheese_wheel(host: &dyn Host, state: BlockState) -> (crate::rules::CheeseWheelType, u8) {
    let text = host.block_state_string(state).unwrap_or_default();
    let kind = text
        .split(['[', ',', ']'])
        .find_map(|p| p.trim().strip_prefix("cheese="))
        .and_then(crate::rules::CheeseWheelType::from_name)
        .unwrap_or(crate::rules::CheeseWheelType::Cheddar);
    let wedges = text
        .split(['[', ',', ']'])
        .find_map(|p| p.trim().strip_prefix("wedges="))
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(4)
        .clamp(1, 4);
    (kind, wedges)
}

/// Shrink one item in the player's acting hand (unless in creative mode).
pub fn consume_one_in_hand(host: &mut dyn ServerHost, player: u128, hand: Hand, creative: bool) {
    if creative {
        return;
    }
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return };
    let Some(living) = host.living(entity) else { return };
    if let Some(mut stack) = living.hand_item(host, hand) {
        let next = if stack.count() > 1 {
            let _ = stack.set_count(stack.count() - 1);
            Some(stack)
        } else {
            None
        };
        let _ = living.set_hand_item(host, hand, next);
    }
}
