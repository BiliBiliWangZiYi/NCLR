//! The memory card: whose inventory a manager may reach.

use std::sync::OnceLock;

use mod_api::{Compound, Hand, HostSide, InteractionResult, ItemKey, ItemPart, ItemStack, Registrar, Tag, UseItemEvent};

use crate::shared::custom;

pub const ITEM: &str = "advancedperipherals:memory_card";
/// The card, for the slot that takes nothing else.
pub static KEY: OnceLock<ItemKey> = OnceLock::new();
const OWNER: &str = "Owner";
const NAME: &str = "OwnerName";

pub struct Owner {
    pub player: u128,
    pub name: String,
}

pub fn owner(card: &ItemStack) -> Option<Owner> {
    let components = card.components()?.as_nbt();
    let text = |key: &str| match custom::get(components, key) {
        Some(Tag::String(text)) => Some(text.to_string_lossy()),
        _ => None,
    };
    Some(Owner { player: u128::from_str_radix(&text(OWNER)?, 16).ok()?, name: text(NAME)? })
}

pub fn register(r: &mut dyn Registrar) {
    let item = r.item_key(ITEM);
    let _ = KEY.set(item);
    r.item_part(item, Card);
}

struct Card;

#[mod_api::horizon_part]
impl ItemPart for Card {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let name = player.name(host)?;
        let lore = Compound::from([("text".into(), Tag::String(format!("Bound to {name}").as_str().into())), ("color".into(), Tag::String("gray".into())), ("italic".into(), Tag::Byte(0))]);
        let mut card = event.stack.clone();
        let mut components = card.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
        custom::set(&mut components, OWNER, Some(Tag::String(format!("{:x}", event.player).as_str().into())));
        custom::set(&mut components, NAME, Some(Tag::String(name.as_str().into())));
        components.insert("minecraft:lore".into(), Tag::List(vec![Tag::Compound(lore)]));
        card.set_components(components).ok()?;
        let slot = if event.hand == Hand::Main { player.selected_slot(host)? as u32 } else { 40 };
        player.set_inventory_slot(host, slot, Some(card)).ok()?;
        Some(InteractionResult::Success)
    }
}
