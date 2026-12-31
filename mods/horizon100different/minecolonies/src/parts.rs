//! The citizen as an `EntityPart`: the game calls it for `minecolonies:citizen` rows only, so the
//! job is one entity type's moment and not a global hook (the retired `.hnmod` used the global
//! `entity_tick_listened`/`entity_tick_post` pair for it).
use mod_api::{self, EntityPart, GeneralEntityTickEvent, ServerHost};

use crate::support;

/// The citizen's behaviour on its own entity type.
pub(crate) struct CitizenWorker;

#[mod_api::horizon_part]
impl EntityPart for CitizenWorker {
    /// The citizen's authoritative tick: one work step every `FARMER_DELAY_TICKS`, if it has a
    /// colony, a job and its building.
    fn general_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut GeneralEntityTickEvent<'_>,
    ) {
        support::on_citizen_tick(host, event.entity);
    }
}

/// The town hall's Part: a vanilla-family entity type (the citizen is a villager template)
/// hears no `general_entity_tick` at this pin — "vanilla families tick their own paths" — so
/// the colony's own block entity drives the citizens' job ticks. The hall ticks every tick and
/// steps its roster's citizens; each citizen still works only on its own every-40th tick.
pub(crate) struct TownHallWorker;

#[mod_api::horizon_part]
impl mod_api::BlockPart for TownHallWorker {}

#[mod_api::horizon_part]
impl mod_api::BlockEntityPart for TownHallWorker {
    fn block_entity_ticks(
        &self,
        _host: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = true;
    }

    fn block_entity_tick(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        support::on_hall_tick(host, event.pos);
    }
}

/// The Warehouse's window: its block's menu (the racks' 27 slots, named by the block's
/// container) laid out as the chest screen it is. The menu type is a content declaration and
/// the server's clicks run on the game's own menu engine; this Part is the client half, the
/// slots' positions.
pub(crate) struct WarehouseWindow;

#[mod_api::horizon_part]
impl mod_api::BlockPart for WarehouseWindow {}

#[mod_api::horizon_part]
impl mod_api::BlockEntityPart for WarehouseWindow {
    /// The storage screen: three rows of nine rack slots over the player's inventory.
    fn screen(
        &self,
        _host: &dyn mod_api::Host,
        event: &mut mod_api::ScreenEvent<'_>,
    ) -> Option<mod_api::Screen> {
        if event.block != crate::runtime::WAREHOUSE_HUT {
            return None;
        }
        let slots = (0..crate::runtime::WAREHOUSE_MENU_SLOTS)
            .map(|slot| {
                let x = 8.0 + 18.0 * (slot % 9) as f32;
                let y = 18.0 + 18.0 * (slot / 9) as f32;
                Some(mod_api::ScreenSlot {
                    position: [x, y],
                    no_item_icon: None,
                })
            })
            .collect();
        Some(mod_api::Screen {
            width: 176.0,
            height: 166.0,
            slots,
            inventory_y: 84.0,
            inventory_x: 8.0,
            ..mod_api::Screen::default()
        })
    }
}
