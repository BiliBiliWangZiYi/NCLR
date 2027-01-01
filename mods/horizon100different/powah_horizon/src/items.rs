//! Upstream's energy items: `BatteryItem` over `EnergyItem` (and
//! `EnergyItemHandler`), whose charge lives in the `powah:energy_stored`
//! component.
//!
//! Upstream's component is a long; every battery's default capacity fits an
//! int (Nitro: 2,000,000,000 FE), kept as one. A mod's own component is not
//! a registered type, so it never reaches the client: the charge is mirrored
//! in `minecraft:custom_data` (`powah_energy`), which the tooltip and the bar
//! read.
//!
//! A battery shows its charge (tooltip and bar), and sneak + use switches it
//! to charging the other energy items its holder carries (`powah:charging`,
//! glinting while on).

use mod_api::{
    ClientHost, Compound, ComponentId, EnergyHandler, HostSide, HostTransaction, ITEM_ENERGY, InteractionResult,
    ItemBarEvent, ItemPart, ItemPlace, ItemStack, Registrar, ServerHost, Tag, Text,
    TooltipEvent, Transaction, UseItemEvent,
};

use crate::screen::{add_commas, num_format, tr};
use crate::tier::{BATTERY_CAPACITY, NORMAL, TIERS};

pub(crate) const ENERGY_COMPONENT: &str = "powah:energy_stored";
/// `PowahComponents.CHARGING`.
const CHARGING_COMPONENT: &str = "powah:charging";
const GLINT_COMPONENT: &str = "minecraft:enchantment_glint_override";

fn energy_component() -> ComponentId {
    ComponentId::new(ENERGY_COMPONENT).expect("`powah:energy_stored` is a namespaced component id")
}

/// `BatteryItem.getEnergyCapacity()`; its transfer is the same number.
fn battery_capacity(tier: usize) -> u32 {
    BATTERY_CAPACITY.get(tier).clamp(0, i64::from(i32::MAX)) as u32
}

pub(crate) fn declare(registrar: &mut dyn Registrar) {
    for tier in 0..NORMAL {
        let id = format!("powah:battery_{}", TIERS[tier]);
        let capacity = battery_capacity(tier);
        registrar.item_capability(&ITEM_ENERGY, &id, move |_, place| {
            Some(Box::new(ItemEnergy {
                place: place.clone(),
                store: Store::Battery,
                capacity,
                max_insert: capacity,
                max_extract: capacity,
            }) as Box<dyn EnergyHandler>)
        });
        let key = registrar.item_key(&id);
        registrar.item_part(key, BatteryItem { tier });
    }
}

pub(crate) fn patch_of(stack: &ItemStack) -> Compound {
    stack.components().map_or_else(Compound::new, |c| c.as_nbt().clone())
}

pub(crate) const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The client's copy of the charge in `minecraft:custom_data`.
pub(crate) const MIRROR_KEY: &str = "powah_energy";

fn custom_data_component() -> ComponentId {
    ComponentId::new(CUSTOM_DATA).expect("`minecraft:custom_data` is a namespaced component id")
}

pub(crate) fn int_of(tag: Option<&Tag>) -> Option<i64> {
    match tag {
        Some(Tag::Int(v)) => Some(i64::from(*v).max(0)),
        Some(Tag::Long(v)) => Some((*v).max(0)),
        _ => None,
    }
}

/// `PowahComponents.STORED_BLOCK_ENTITY_STATE`: what an energy block's item
/// carries of its block entity (`writeStorable`), here its energy.
pub(crate) const STORED_STATE: &str = "powah:stored_block_entity_state";

fn stored_state_component() -> ComponentId {
    ComponentId::new(STORED_STATE).expect("`powah:stored_block_entity_state` is a namespaced component id")
}

/// The charge as the client sees it: the `custom_data` mirror, else the
/// component (a server-side stack).
pub(crate) fn stored(stack: &ItemStack) -> i64 {
    let patch = patch_of(stack);
    let mirror = match patch.get(&CUSTOM_DATA.into()) {
        Some(Tag::Compound(custom)) => int_of(custom.get(&MIRROR_KEY.into())),
        _ => None,
    };
    let state = match patch.get(&STORED_STATE.into()) {
        Some(Tag::Compound(state)) => int_of(state.get(&crate::machine::ENERGY_KEY.into())),
        _ => None,
    };
    mirror.or_else(|| int_of(patch.get(&ENERGY_COMPONENT.into()))).or(state).unwrap_or(0)
}

/// The components a stack carrying `energy` in `store` gets: the store's own
/// and the client's mirror.
/// `state` is the item's stored block entity state so far (a block item's
/// other saved keys, its tank's `fluids`, stay).
pub(crate) fn energy_patch(store: Store, energy: i64, custom: Option<Compound>, state: Option<Compound>) -> Compound {
    let mut custom = custom.unwrap_or_default();
    custom.insert(MIRROR_KEY.into(), Tag::Int(energy.clamp(0, i64::from(i32::MAX)) as i32));
    let own = match store {
        Store::Battery => (ENERGY_COMPONENT, Tag::Int(energy.clamp(0, i64::from(i32::MAX)) as i32)),
        Store::Block => {
            let mut state = state.unwrap_or_default();
            state.insert(crate::machine::ENERGY_KEY.into(), Tag::Long(energy.max(0)));
            (STORED_STATE, Tag::Compound(state))
        }
    };
    Compound::from([(own.0.into(), own.1), (CUSTOM_DATA.into(), Tag::Compound(custom))])
}

/// Where an energy item keeps its charge.
#[derive(Clone, Copy)]
pub(crate) enum Store {
    /// `EnergyItem`: `powah:energy_stored`.
    Battery,
    /// `EnergyBlockItem`: the stored block entity state, so placing the block
    /// gives it back (`onPlaced`).
    Block,
}

/// `EnergyItemHandler`: the charge in the item's store, mirrored in
/// `custom_data`, moving at most `max_insert` in and `max_extract` out a call.
pub(crate) struct ItemEnergy {
    pub place: ItemPlace,
    pub store: Store,
    pub capacity: u32,
    pub max_insert: u32,
    pub max_extract: u32,
}

impl ItemEnergy {
    fn write(&self, host: &mut dyn ServerHost, tx: &Transaction, energy: u32) -> bool {
        let Some(held) = self.place.resource(host) else {
            return false;
        };
        let custom = match held.value(&*host, &custom_data_component()) {
            Some(Tag::Compound(custom)) => Some(custom),
            _ => None,
        };
        let state = match held.value(&*host, &stored_state_component()) {
            Some(Tag::Compound(state)) => Some(state),
            _ => None,
        };
        let patch = energy_patch(self.store, i64::from(energy), custom, state);
        let mut changed = Ok(held);
        for (key, value) in patch {
            let Some(id) = ComponentId::new(&key.to_string_lossy()) else {
                return false;
            };
            changed = changed.and_then(|r| r.with_component(&*host, &id, value));
        }
        match changed {
            Ok(changed) => self.place.exchange(host, tx, &changed, 1) == 1,
            Err(_) => false,
        }
    }
}

impl EnergyHandler for ItemEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let Some(held) = self.place.resource(host) else {
            return 0;
        };
        let value = match self.store {
            Store::Battery => int_of(held.value(&*host, &energy_component()).as_ref()),
            Store::Block => match held.value(&*host, &stored_state_component()) {
                Some(Tag::Compound(state)) => int_of(state.get(&crate::machine::ENERGY_KEY.into())),
                _ => None,
            },
        };
        value.map_or(0, |v| v.min(i64::from(self.capacity)) as u32)
    }

    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        self.capacity
    }

    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(self.max_insert).min(self.capacity.saturating_sub(held)) {
            0 => 0,
            went => {
                if self.write(host, tx, held + went) {
                    went
                } else {
                    0
                }
            }
        }
    }

    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(self.max_extract).min(held) {
            0 => 0,
            came => {
                if self.write(host, tx, held - came) {
                    came
                } else {
                    0
                }
            }
        }
    }
}

fn is_charging(stack: &ItemStack) -> bool {
    matches!(patch_of(stack).get(&CHARGING_COMPONENT.into()), Some(Tag::Byte(b)) if *b != 0)
}

fn is_battery(id: &str) -> bool {
    id.starts_with("powah:battery_")
}

/// Every slot `inventory_tick` numbers: the main inventory, the armour and
/// the off hand.
fn player_slots() -> impl Iterator<Item = i32> {
    (0..36).chain(100..=103).chain(std::iter::once(-106))
}

struct BatteryItem {
    tier: usize,
}

impl BatteryItem {
    /// `switchCharging`.
    fn toggle(&self, host: &mut dyn ServerHost, player: u128, hand: mod_api::Hand) -> Option<InteractionResult> {
        let shifting = host.player(player)?.entity().is_shift_key_down(&*host) == Some(true);
        if !shifting {
            return None;
        }
        let place = ItemPlace::PlayerHand { player, hand };
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            let ok = place.edit(host, tx, |stack| {
                let mut patch = patch_of(stack);
                if is_charging(stack) {
                    patch.remove(&CHARGING_COMPONENT.into());
                    patch.remove(&GLINT_COMPONENT.into());
                } else {
                    patch.insert(CHARGING_COMPONENT.into(), Tag::Byte(1));
                    patch.insert(GLINT_COMPONENT.into(), Tag::Byte(1));
                }
                let _ = stack.set_components(patch);
            });
            if ok { Ok(()) } else { Err(()) }
        });
        Some(InteractionResult::Success)
    }

    /// `inventoryTick` while charging: up to the transfer rate into each other
    /// energy item the player carries (batteries left out), out of this one.
    fn charge_inventory(&self, host: &mut dyn ServerHost, own_slot: i32) {
        let Some(player) = host.players().acting_player().map(|p| p.uuid()) else {
            return;
        };
        let own = ItemPlace::PlayerSlot { player, slot: own_slot };
        let per_slot = battery_capacity(self.tier);
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            let Some(source) = own.capability(host, &ITEM_ENERGY) else {
                return Err(());
            };
            let available = source.amount(host);
            let mut charged: u32 = 0;
            for slot in player_slots().filter(|s| *s != own_slot) {
                let left = available.saturating_sub(charged);
                if left == 0 {
                    break;
                }
                let place = ItemPlace::PlayerSlot { player, slot };
                let Some(stack) = place.stack(host) else {
                    continue;
                };
                if is_battery(&stack.item().id(&*host)) {
                    continue;
                }
                let Some(target) = place.capability(host, &ITEM_ENERGY) else {
                    continue;
                };
                charged += target.insert(host, tx, per_slot.min(left));
            }
            if charged == 0 {
                return Err(());
            }
            source.extract(host, tx, charged);
            Ok(())
        });
    }
}

/// Rewrites the `custom_data` mirror where it disagrees with the component
/// (a battery charged before the mirror existed).
fn sync_mirror(host: &mut dyn ServerHost, stack: &ItemStack, slot: i32) {
    let patch = patch_of(stack);
    let Some(own) = int_of(patch.get(&ENERGY_COMPONENT.into())) else {
        return;
    };
    let mirror = match patch.get(&CUSTOM_DATA.into()) {
        Some(Tag::Compound(custom)) => int_of(custom.get(&MIRROR_KEY.into())),
        _ => None,
    };
    if mirror == Some(own) {
        return;
    }
    let Some(player) = host.players().acting_player().map(|p| p.uuid()) else {
        return;
    };
    let place = ItemPlace::PlayerSlot { player, slot };
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        let ok = place.edit(host, tx, |stack| {
            let mut patch = patch_of(stack);
            let mut custom = match patch.get(&CUSTOM_DATA.into()) {
                Some(Tag::Compound(custom)) => custom.clone(),
                _ => Compound::new(),
            };
            custom.insert(MIRROR_KEY.into(), Tag::Int(own.min(i64::from(i32::MAX)) as i32));
            patch.insert(CUSTOM_DATA.into(), Tag::Compound(custom));
            let _ = stack.set_components(patch);
        });
        if ok { Ok(()) } else { Err(()) }
    });
}

#[mod_api::horizon_part]
impl ItemPart for BatteryItem {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        self.toggle(host, event.player, event.hand)
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::InventoryTickEvent<'_>) {
        sync_mirror(host, event.stack, event.slot);
        if is_charging(event.stack) {
            self.charge_inventory(host, event.slot);
        }
    }

    /// `isBarVisible`/`getBarWidth`: shown until full.
    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let capacity = i64::from(battery_capacity(self.tier)).max(1);
        let energy = stored(event.stack);
        *event.bar = if energy < capacity {
            Some(((1 + 12 * energy / capacity).min(13) as i32, 0x00FF00))
        } else {
            None
        };
    }

    /// `EnergyItem.appendHoverText`.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let capacity = i64::from(battery_capacity(self.tier));
        event.lines.extend(energy_tooltip(host, stored(event.stack), capacity, capacity));
    }
}

/// The energy lines of an energy item's tooltip: stored and max I/O
/// (`EnergyItem` and `PowahBaseEnergyBlock.appendHoverText`).
pub(crate) fn energy_tooltip(host: &dyn ClientHost, energy: i64, capacity: i64, transfer: i64) -> Vec<(Text, u32)> {
    let stored_line = tr(host, "info.lollipop.fe.stored", "%s/%s FE")
        .replacen("%s", &add_commas(energy), 1)
        .replacen("%s", &num_format(capacity), 1);
    let rate_line = tr(host, "info.lollipop.fe.pet.tick", "%s FE/t").replacen("%s", &num_format(transfer), 1);
    let stored_label = tr(host, "info.lollipop.stored", "Stored");
    let io_label = tr(host, "info.lollipop.max.io", "Max I/O");
    vec![
        (Text::literal(format!("§7{stored_label}: §8{stored_line}")), u32::MAX),
        (Text::literal(format!("§7{io_label}: §8{rate_line}")), u32::MAX),
    ]
}
