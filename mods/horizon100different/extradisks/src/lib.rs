//! Extra Disks for Horizon: the 256k, 1024k, 4096k, 16384k, 65536k, 262144k and 1048576k item storages.
//!
//! Extra Disks (see `FINDINGS.md`) adds storage disks and blocks for Refined
//! Storage. This port carries the **256k**, **1024k**, **4096k**, **16384k**,
//! **65536k**, **262144k** and **1048576k** rungs: each has one block that holds
//! its capacity in items in up to 256 resources, and one disk that carries the
//! same storage in its item component. The capacity rule, the resource identity
//! and the saved encoding are [`runtime`]'s - a plain module with no `mod_api`
//! types, so `cargo test` exercises them on its own.
//!
//! The package is one flat `.hmod` carrying both halves: `assets/` and `data/`
//! declare the block, the disk item and the creative tab, and this file is the
//! code that makes them work. Upstream both halves are a Refined Storage network
//! node with a GUI; this port has no network and no menu, so the block is used by
//! right-click and the `/extradisks` commands, and the disk by
//! `/extradisks disk …`. Those gaps are listed in `notes.md` and are the honest
//! maximum at this pin.
pub mod codec;
pub mod commands;
pub mod disk;
pub mod fluid_block;
pub mod fluid_disk;
pub mod format;
pub mod runtime;
pub mod storage_block;
pub mod upgrade_recipe;

use mod_api::{
    self, BlockDropsEvent, ClientHost, ClientTickPreEvent, ComponentTypesEvent, FLUIDS, Flow,
    Hooks, HostSide, ITEM_FLUIDS, ITEMS, InteractionResult, LevelHost, LogicalSide,
    ModContainerViewersEvent, PayloadId, RegisterCommandsEvent, Registrar, RegistrationContext,
    RightClickBlockEvent, RunModCommandEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ServerHost,
};

use crate::storage_block::{StorageItemPart, StorageMenuPart};

/// The mod has no session state: every storage's state is its own saved
/// compound or item component.
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the block entity type the storage block uses. Upstream the block
    /// is a `StorageBlock` with its own `BlockEntity`; here the type is held by
    /// the one block of this slice and starts with an empty saved compound,
    /// which is where the storage lives (`storage_block::SAVED_KEY`).
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The refusal is the game's to report at load; a mod cannot do anything
        // useful with a key it did not get, and the block then keeps no storage.
        // Every rung shares one block entity type, so a carried storage payload
        // (`extradisks:item_storage`) restores into any of them.
        let kind = r
            .block_entity_type("item_storage")
            .blocks(&[
                "256k_item_storage_block",
                "1024k_item_storage_block",
                "4096k_item_storage_block",
                "16384k_item_storage_block",
                "65536k_item_storage_block",
                "262144k_item_storage_block",
                "1048576k_item_storage_block",
                "infinite_item_storage_block",
            ])
            .build();
        // The block answers the game's item capability over the storage it
        // already has, so a hopper (or any other automation) can push in and
        // pull out. One provider for the whole type: the handler reads the
        // rung and the storage at the position it was asked about. It is asked
        // ahead of the game's own container (the menu's slots), which otherwise
        // takes every hopper's lookup once the menu is declared.
        r.block_entity_capability_before_game(&ITEMS, &kind, |_host, at| {
            Some(Box::new(storage_block::StorageItems::new(at)))
        });
        let mut items = Vec::new();
        for rung in storage_block::RUNGS {
            // The comparator output is a property of the block itself, so its
            // part is attached to the block: `analog_output` reads only the
            // state.
            let block_id = rung.block_id();
            let block = r.block_key(&block_id);
            r.block_part(block, storage_block::StorageBlockPart);
            // The block's menu: its two slots are the container's, and the
            // right-click opens it through the game's own use path.
            r.block_container(&block, storage_block::menu_container());
            // `block_drops` has no game host, so the item it writes to is
            // resolved here; the item part clamps a carried storage when the
            // block is placed.
            let item = r.item_key(&block_id);
            r.item_part(item, StorageItemPart);
            items.push((rung, item));
        }
        // The menu's slot policy: the insert slot refuses what the block
        // cannot take, and the take-all slot keeps its take.
        r.menu_part(storage_block::MENU, StorageMenuPart);
        // The menu's slots are moved through the storage by the block entity's
        // tick, and the menu's screen is the block's.
        if let Err(error) = r.block_entity_part(&kind, storage_block::StorageEntityPart) {
            // There is no `context` here; the refusal is raised at load by the
            // registrar itself, and the menu then has no tick or screen.
            let _ = error;
        }
        storage_block::remember_items(&items);
        // The fluid rung: its own block entity type (so a carried item payload
        // can never restore into a fluid block or the other way round), one
        // tank answered from the saved compound, and the disk's fluid handler.
        let kind = r
            .block_entity_type("fluid_storage")
            .blocks(&[
                "16384b_fluid_storage_block",
                "65536b_fluid_storage_block",
                "262144b_fluid_storage_block",
                "1048576b_fluid_storage_block",
                "infinite_fluid_storage_block",
            ])
            .build();
        r.block_entity_capability(&FLUIDS, &kind, |_host, at| {
            Some(Box::new(fluid_block::FluidTank::new(at)))
        });
        let mut fluid_items = Vec::new();
        for rung in fluid_block::RUNGS {
            let block_id = rung.block_id();
            let block = r.block_key(&block_id);
            r.block_part(block, storage_block::StorageBlockPart);
            // The block's menu: its two slots are the container's (the insert
            // bucket and the take slot), and the right-click opens it through
            // the game's own use path.
            r.block_container(&block, fluid_block::menu_container());
            let item = r.item_key(&block_id);
            r.item_part(item, fluid_block::FluidItemPart);
            fluid_items.push((rung, item));
            let disk_id = rung.disk_id();
            r.item_capability(&ITEM_FLUIDS, &disk_id, move |_host, place| {
                Some(Box::new(fluid_disk::FluidDiskHandler {
                    rung,
                    place: place.clone(),
                }))
            });
        }
        fluid_block::remember_items(&fluid_items);
        // The fluid menu's slot policy (the insert bucket exchanges with the
        // tank, the take slot keeps its take), and the tick that moves the
        // menu's slots through the tank while it is open.
        r.menu_part(fluid_block::MENU, fluid_block::FluidMenuPart);
        if let Err(error) = r.block_entity_part(&kind, fluid_block::FluidEntityPart) {
            let _ = error;
        }
        // The jar's own crafting kind: the storage-upgrade recipes. It is a
        // `minecraft:crafting` serializer, so the game's own crafting menu runs
        // it; the grid rule and the storage move are `runtime`'s.
        let upgrade = upgrade_recipe::UpgradeKind::resolve(r);
        r.register_crafting_recipe_serializer(upgrade_recipe::RECIPE_TYPE, upgrade);
        // The menu's search box: the filter a player types travels to the
        // server as a payload, where it becomes the open menu's.
        let _ = r
            .payload_handlers()
            .registrar("1")
            .play_to_server_typed::<String>(
                PayloadId(storage_block::SEARCH_PAYLOAD.to_owned()),
                storage_block::on_search_payload,
            );
    }

    /// Before content loads: register `extradisks:storage`, the component that
    /// carries a disk's contents in the item, and `extradisks:fluid_storage`
    /// for the fluid disks.
    fn component_types(&self, _cx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(disk::COMPONENT.to_owned());
        event.types.push(fluid_disk::COMPONENT.to_owned());
    }

    /// A bucket onto a fluid storage block exchanges its fluid. Every other
    /// block's click is left alone: an item storage block opens its menu.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        // The click is heard on the clicking client too; only the server may
        // move items, and only once.
        if event.click.side != LogicalSide::Server {
            return Flow::Continue;
        }
        if !fluid_block::on_right_click(host, event.click) {
            return Flow::Continue;
        }
        // Consume the click: the bucket exchange is the interaction, so neither
        // the block's nor the held item's default use runs after it.
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    /// A player opened or closed a storage block's menu: the port tracks it so
    /// the take-all slot is offered only while the menu is seen (the fluid
    /// block's take slot the same way).
    fn mod_container_viewers(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ModContainerViewersEvent<'_>,
    ) {
        storage_block::on_container_viewers(host, event);
        fluid_block::on_container_viewers(host, event);
    }

    /// The search box's client state follows the open menu: it is dropped when
    /// the menu closes, so a reopen starts empty.
    fn client_tick_pre(&self, host: &mut dyn ClientHost, event: &mut ClientTickPreEvent) {
        storage_block::on_client_tick(host, event);
    }

    /// A click on the search box focuses it and is consumed; a click elsewhere
    /// takes its focus away and is the game's.
    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        storage_block::on_mouse_pressed(host, event)
    }

    /// The focused search box edits with the keys it knows (backspace, delete,
    /// the arrows, home/end, Ctrl+A, Enter).
    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        storage_block::on_key_pressed(host, event)
    }

    /// The focused search box takes the typed characters: the filter.
    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        storage_block::on_char_typed(host, event)
    }

    /// A broken storage block's item carries its contents, so placing it puts
    /// them back (upstream's `ExtraStorageBlockLootFunction`).
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        storage_block::on_block_drops(level, event);
        fluid_block::on_block_drops(level, event);
        Flow::Continue
    }

    /// `/extradisks info|insert|extract` and `/extradisks disk …`.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        commands::register(event.commands);
    }

    /// The bodies of those commands; one that is not ours is left to the game.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if commands::run(host, event.command) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}
