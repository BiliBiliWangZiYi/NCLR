//! Upstream's `EnergyBlockItem` and the energy half of
//! `PowahBaseBlockEntity.storeToStack`/`onPlaced`, shared by every energy
//! block (cells, generators): the item keeps the block's energy when it is
//! broken, gives it back when placed, answers `ITEM_ENERGY` and shows the
//! block's energy lines (`PowahBaseEnergyBlock.appendHoverText`).

use std::sync::Mutex;

use mod_api::{BlockPart, ClientHost, EnergyHandler, ITEM_ENERGY, ItemKey, ServerHost, Tag, Text};

use crate::items::{self, ItemEnergy, Store};
use crate::machine::{self, Spec, can_extract, can_receive};
use crate::screen::{self, add_commas, num_format};

/// Every energy block's item key, block id and spec, filled at registration:
/// a drop's item is matched by key (the level host can't name an item).
/// Where a block entity keeps its tanks (the game's own `fluids` list).
pub(crate) const FLUIDS_KEY: &str = "fluids";

static BLOCKS: Mutex<Vec<(ItemKey, String, Spec)>> = Mutex::new(Vec::new());

/// Registers block `id`'s item as an energy block item. `generation` is a
/// generator's FE/t (`PowahBaseGeneratorBlock.additionalEnergyInfo`).
pub(crate) fn register(registrar: &mut dyn mod_api::Registrar, id: &str, spec: Spec, generation: Option<i64>) {
    register_with(registrar, id, spec, generation, None);
}

/// What a block does once its item placed it, after its energy went back.
/// Saved keys besides energy and fluids an item keeps (`writeStorable`): an
/// ender block's channel and owner.
const KEPT_KEYS: [&str; 2] = [crate::ender_net::CHANNEL_KEY, crate::ender_net::OWNER_KEY];

pub(crate) type AfterPlace = fn(&mut dyn ServerHost, &mod_api::OnBlockPlacedByEvent<'_>);

/// [`register`], with `after_place` run once the item placed the block.
pub(crate) fn register_with(
    registrar: &mut dyn mod_api::Registrar,
    id: &str,
    spec: Spec,
    generation: Option<i64>,
    after_place: Option<AfterPlace>,
) {
    // `EnergyBlockItem.getEnergyInfo`: what the block's transfer type allows.
    // The creative cell keeps no energy (`keepEnergy`), so its item has none.
    if !spec.creative {
        let capacity = spec.capacity.clamp(0, i64::from(u32::MAX)) as u32;
        let transfer = spec.transfer.clamp(0, i64::from(u32::MAX)) as u32;
        let max_insert = if can_receive(spec.transfer_type) { transfer } else { 0 };
        let max_extract = if can_extract(spec.transfer_type) { transfer } else { 0 };
        registrar.item_capability(&ITEM_ENERGY, id, move |_, place| {
            Some(Box::new(ItemEnergy { place: place.clone(), store: Store::Block, capacity, max_insert, max_extract })
                as Box<dyn EnergyHandler>)
        });
    }
    let item = registrar.item_key(id);
    if let Ok(mut blocks) = BLOCKS.lock() {
        blocks.push((item, id.to_owned(), spec));
    }
    registrar.item_part(item, EnergyBlockItem { spec, generation, after_place });
}

/// `PowahBaseBlock.playerDestroy` with `storeToStack`: a broken energy
/// block's item carries its energy. Its items drop as they are, as
/// upstream's (`keepInventory` is false).
pub(crate) fn block_drops(host: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) {
    let Some(state) = host.state_string(event.state) else {
        return;
    };
    let data = event.block_entity.and_then(|entity| host.block_entity_data(entity));
    let Some((item, patch)) = stored_patch(&state, data) else {
        return;
    };
    for drop in event.drops.iter_mut() {
        if drop.stack.item() == item {
            let _ = drop.stack.apply_components(&patch);
        }
    }
}

/// Whether `block` is an energy block (`PowahBaseEnergyBlock`).
pub(crate) fn is_energy_block(block: &str) -> bool {
    BLOCKS.lock().ok().is_some_and(|b| b.iter().any(|(_, id, _)| id == block))
}

/// `storeToStack(new ItemStack(block))` for the block in `state` (its state
/// string) with saved data `data`: its item, keeping the energy.
pub(crate) fn stored_stack(state: &str, data: Option<mod_api::Compound>) -> Option<mod_api::ItemStack> {
    let block = state.split('[').next().unwrap_or_default();
    let item = BLOCKS.lock().ok().and_then(|b| b.iter().find(|(_, id, _)| id == block).map(|(k, _, _)| *k))?;
    let mut stack = mod_api::ItemStack::of(item);
    if let Some((_, patch)) = stored_patch(state, data) {
        let _ = stack.apply_components(&patch);
    }
    Some(stack)
}

/// The item and the components `writeStorable` gives it.
fn stored_patch(state: &str, data: Option<mod_api::Compound>) -> Option<(ItemKey, mod_api::Compound)> {
    let block = state.split('[').next().unwrap_or_default();
    let (item, spec) =
        BLOCKS.lock().ok().and_then(|b| b.iter().find(|(_, id, _)| id == block).map(|(k, _, s)| (*k, *s)))?;
    if spec.creative {
        return None;
    }
    // A reactor part keeps nothing (`writeStorable` writes nothing for it),
    // and the core not its water (`keepFluid`).
    let reactor = crate::reactor::is_reactor(block);
    if reactor && !state.contains("core=true") {
        return None;
    }
    let data = data?;
    // `writeStorable`: the energy, and a tank's contents (`keepFluid`).
    let mut kept = mod_api::Compound::new();
    for key in std::iter::once(FLUIDS_KEY).filter(|_| !reactor).chain(KEPT_KEYS) {
        if let Some(value) = data.get(&key.into()) {
            kept.insert(key.into(), value.clone());
        }
    }
    let energy = machine::energy(&Tag::Compound(data), &spec);
    let state = (!kept.is_empty()).then_some(kept);
    Some((item, items::energy_patch(Store::Block, energy, None, state)))
}

struct EnergyBlockItem {
    spec: Spec,
    generation: Option<i64>,
    after_place: Option<AfterPlace>,
}

#[mod_api::horizon_part]
impl mod_api::ItemPart for EnergyBlockItem {
    /// `PowahBaseBlockEntity.onPlaced`: the stored energy goes back into the
    /// block.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        // `onPlaced` gives the energy back, then the block's own `onPlace`.
        self.restore(host, event);
        if let Some(after) = self.after_place {
            after(host, event);
        }
    }

    /// `PowahBaseEnergyBlock.appendHoverText`: stored, the transfer lines,
    /// then what a generator makes.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::TooltipEvent<'_>) {
        let s = &self.spec;
        let line = |label: &str, fallback: &str, value: String| {
            (Text::literal(format!("§7{}: §8{value}", screen::tr(host, label, fallback))), u32::MAX)
        };
        let per_tick =
            |v: i64| screen::tr(host, "info.lollipop.fe.pet.tick", "%s FE/t").replacen("%s", &num_format(v), 1);
        if s.capacity > 0 {
            let stored = screen::tr(host, "info.lollipop.fe.stored", "%s/%s FE")
                .replacen("%s", &add_commas(items::stored(event.stack)), 1)
                .replacen("%s", &num_format(s.capacity), 1);
            event.lines.push(line("info.lollipop.stored", "Stored", stored));
        }
        let ext = if can_extract(s.transfer_type) { s.transfer } else { 0 };
        let re = if can_receive(s.transfer_type) { s.transfer } else { 0 };
        if ext + re > 0 {
            if ext == re {
                event.lines.push(line("info.lollipop.max.io", "Max I/O", per_tick(ext)));
            } else {
                if ext > 0 {
                    event.lines.push(line("info.lollipop.max.extract", "Max Extract", per_tick(ext)));
                }
                if re > 0 {
                    event.lines.push(line("info.lollipop.max.receive", "Max Receive", per_tick(re)));
                }
            }
        }
        if let Some(generation) = self.generation {
            event.lines.push(line("info.lollipop.generates", "Generates", per_tick(generation)));
        }
    }
}

/// Places a block facing the player, horizontally (`Facing.HORIZONTAL` with
/// `isPlacerFacing`): the barrel template would otherwise face the clicked
/// face's way, up and down included.
pub(crate) struct HorizontalFacing;

#[mod_api::horizon_part]
impl BlockPart for HorizontalFacing {
    fn state_for_placement(
        &self,
        host: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let facing = match ((crate::compat::view(event.context).0 / 90.0).round() as i32).rem_euclid(4) {
            0 => "north",
            1 => "east",
            2 => "south",
            _ => "west",
        };
        host.state_with_property(event.state, "facing", facing).map(Some)
    }
}

impl EnergyBlockItem {
    /// `PowahBaseBlockEntity.onPlaced`: the stored energy goes back into the block.
    fn restore(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        if self.spec.creative {
            return;
        }
        let patch = items::patch_of(event.stack);
        let Some(Tag::Compound(state)) = patch.get(&items::STORED_STATE.into()) else {
            return;
        };
        let mut data = mod_api::Compound::new();
        if let Some(energy) = items::int_of(state.get(&machine::ENERGY_KEY.into())) {
            data.insert(machine::ENERGY_KEY.into(), Tag::Long(energy));
        }
        for key in std::iter::once(FLUIDS_KEY).chain(KEPT_KEYS) {
            if let Some(value) = state.get(&key.into()) {
                data.insert(key.into(), value.clone());
            }
        }
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if !data.is_empty()
            && let Some(entity) = host.block_entity(level, event.pos)
        {
            let _ = entity.merge_data(host, data);
        }
    }
}
