//! The inventory manager: the inventory of the player whose memory card is in it.

mod card;
mod rules;
mod transfer;

use std::sync::Arc;

use mod_api::{
    BlockEntityPart, BlockPart, CanPlaceItemEvent, Host, InteractionResult, ItemStack, MenuContainer, MenuPart, MenuSlotRulesEvent, ModContainer, PlayerRef, Registrar, Screen, ScreenEvent, ServerHost, UseItemOnEvent, UseWithoutItemEvent,
};
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::args::Args;
use crate::shared::{Answer, answer, block, refused, stack};

pub const BLOCK: &str = "advancedperipherals:inventory_manager";
pub use card::ITEM as CARD;
use card::KEY as CARD_KEY;

pub fn register(r: &mut dyn Registrar) {
    register_peripheral(Arc::new(InventoryManager));
    card::register(r);
    let kind = r.block_entity_type("inventory_manager").blocks(&[BLOCK]).build();
    let _ = r.block_entity_part(&kind, Menu);
    r.menu_part(BLOCK, CardSlot);
    let block = r.block_key(BLOCK);
    r.block_part(block, Opens);
    let faces = std::array::from_fn(|_| vec![0]);
    r.block_container(&block, ModContainer { slots: 1, faces, inputs: vec![0], outputs: vec![0], menu: Some(BLOCK.into()), facing: None });
}

struct Opens;

fn open(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, click.pos)?;
    host.player(click.player)?.open_menu(host, entity).ok()?.then_some(InteractionResult::Success)
}

#[mod_api::horizon_part]
impl BlockPart for Opens {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        open(host, event.click)
    }
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        open(host, event.click)
    }
}

/// The menu's slot, for a player's clicks: the block entity's part answers the hoppers.
struct CardSlot;

#[mod_api::horizon_part]
impl MenuPart for CardSlot {
    fn menu_slot_rules(&self, _: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Main {
            event.may_place &= CARD_KEY.get() == Some(&event.stack.item());
        }
    }
}

struct Menu;

#[mod_api::horizon_part]
impl BlockPart for Menu {}

#[mod_api::horizon_part]
impl BlockEntityPart for Menu {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(CARD_KEY.get() == Some(&event.stack.item()))
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        (event.block == BLOCK).then(|| Screen { width: 176.0, height: 166.0, slots: vec![Some(mod_api::ScreenSlot { position: [80.0, 35.0], no_item_icon: None })], inventory_y: 84.0, inventory_x: 8.0, ..Default::default() })
    }
}

fn owner(host: &dyn ServerHost, site: &Site<'_>) -> Option<card::Owner> {
    let card = host.block_entity(site.level, site.pos)?.item_slot(host, 0).ok()??;
    (card.item().id(host) == CARD).then(|| card::owner(&card)).flatten()
}

struct InventoryManager;

impl PeripheralType for InventoryManager {
    fn kind(&self) -> &'static str {
        "inventory_manager"
    }
    fn methods(&self) -> &'static [&'static str] {
        &[
            "addItemToPlayer", "removeItemFromPlayer", "getItems", "getArmor", "getItemInHand", "getItemInOffHand", "getOwner", "isPlayerEquipped", "isWearing",
            "getFreeSlot", "isSpaceAvailable", "getEmptySpace",
        ]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let owner = owner(host, site);
        if method == "getOwner" {
            return answer(owner.map(|o| o.name));
        }
        let Some(player) = owner.and_then(|o| host.player(o.player)) else {
            return refused("The Inventory Manager doesn't have a memory card or it isn't bound to an online player");
        };
        let args = Args(args);
        match method {
            "addItemToPlayer" | "removeItemFromPlayer" => carry(host, site, player, method == "addItemToPlayer", &args),
            _ => look(&*host, player, method, &args),
        }
    }
}

fn carry(host: &mut dyn ServerHost, site: &Site<'_>, player: PlayerRef, to_player: bool, args: &Args<'_>) -> Answer {
    let direction = args.text(0)?;
    let filter = match rules::Filter::read(args.maybe(1, Args::table)?) {
        Ok(filter) => filter,
        Err(why) => return refused(why),
    };
    let stands = block::stands(host, site.level, site.pos).ok_or("The manager is gone")?;
    let towards = stands.towards(&direction).ok_or_else(|| format!("No direction {direction}"))?;
    let Some(container) = transfer::container(host, site.level, stands.beside(site.pos, towards), towards.opposite()) else {
        return refused("No container there");
    };
    let moved = if to_player { transfer::to_player(host, &container, player, &filter) } else { transfer::from_player(host, player, &container, &filter) };
    match moved {
        Ok(moved) => answer(moved),
        Err(why) => refused(why),
    }
}

/// What only looks.
fn look(host: &dyn ServerHost, player: PlayerRef, method: &str, args: &Args<'_>) -> Answer {
    let all: Vec<(u32, ItemStack)> = player.inventory_slots(host).ok_or("Player not found")?;
    let one = |slot: u32| all.iter().find(|(n, _)| *n == slot).map(|(n, s)| stack::describe(host, s, Some(rules::number(*n))));
    let some = |slots: std::ops::Range<u32>| Value::list(slots.filter_map(one));
    let empty = || (0..36).filter(|n| all.iter().all(|(slot, _)| slot != n));
    let empty_table = || Value::Table(Vec::new());
    match method {
        "getItems" => answer(some(0..36)),
        "getArmor" => answer(some(36..40)),
        "getItemInHand" => answer(player.selected_slot(host).and_then(|n| one(n as u32)).unwrap_or_else(empty_table)),
        "getItemInOffHand" => answer(one(40).unwrap_or_else(empty_table)),
        "isPlayerEquipped" => answer(all.iter().any(|(n, _)| (36..40).contains(n))),
        "isWearing" => {
            let slot = args.whole(0)?;
            answer((100..=103).contains(&slot) && rules::slot(slot).and_then(one).is_some())
        }
        "getFreeSlot" => answer(empty().next().map_or(-1, |n| n as i32)),
        "isSpaceAvailable" => answer(empty().next().is_some()),
        _ => answer(empty().count()),
    }
}
