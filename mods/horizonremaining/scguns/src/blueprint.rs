// The Antique Blueprint item: stores the chosen recipe inside the item. Also `stored_data`, the helper that reads the
// custom data of any item. Linked to: blueprint_screen, bench, guns.

use crate::bench;
use mod_api::*;

pub struct Blueprint;

#[mod_api::horizon_part]
impl ItemPart for Blueprint {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        // The screen opens on the client, only with the blueprint in the main hand (the recipe is stored there).
        if let HostSide::Client(host) = host {
            if !matches!(event.hand, Hand::Off) {
                // The page of the recipe the blueprint already holds (or the first).
                let set = active(&event.stack)
                    .and_then(|id| bench::defs().iter().position(|def| def.result == id));
                crate::blueprint_screen::open(host, set.unwrap_or(0), set);
            }
        }
        Some(InteractionResult::Consume)
    }
}

// The recipe stored in the item, if any: the result id (scguns:musket).
pub(crate) fn active(stack: &ItemStack) -> Option<String> {
    let nbt = stack.components()?.as_nbt();
    let Tag::Compound(data) = nbt.get(&"minecraft:custom_data".into())? else {
        return None;
    };
    let Tag::String(id) = data.get(&"recipe".into())? else {
        return None;
    };
    Some(String::from_utf16_lossy(&id.0))
}

// The item shown for an ingredient: a tag of planks shows as oak.
pub(crate) fn display_id(id: &str) -> &str {
    if id == "#minecraft:planks" {
        "minecraft:oak_planks"
    } else {
        id
    }
}

// Message from the Antique Blueprint screen: the player asks to store the recipe of page `page` in the blueprint
// held in the main hand. The server checks everything and does not trust what arrived.
pub fn received(page: i32, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|_| "sem jogador".to_string())?;
    let host = cx.server_host().map_err(|_| "sem servidor".to_string())?;
    if let Ok(page) = usize::try_from(page) {
        set_recipe(host, player, page);
    }
    Ok(())
}

fn set_recipe(host: &mut dyn ServerHost, player: PlayerRef, page: usize) {
    let Some(def) = bench::defs().get(page) else {
        return;
    };
    let Some(held) = (ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    })
    .stack(host) else {
        return;
    };
    let blueprint = Identifier::parse(crate::BLUEPRINT)
        .ok()
        .and_then(|id| host.item_key(&id));
    if blueprint != Some(held.item()) {
        return;
    }
    if save(host, player, &held, def.result) {
        // The librarian's lectern sound, played on the server at the player's position.
        if let (Some(level), Some(at)) = (player.level(host), player.entity().position(host)) {
            let _ = level.play_sound(
                host,
                "minecraft:entity.villager.work_librarian",
                at,
                SoundSource::Neutral,
                1.0,
                1.0,
            );
        }
    }
}

// Everything the item already keeps in custom_data (the old recipe, data from other mods...).
pub(crate) fn stored_data(stack: &ItemStack) -> Compound {
    let Some(components) = stack.components() else {
        return Compound::new();
    };
    let nbt = components.as_nbt();
    match nbt.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    }
}

// Stores the chosen recipe in the main hand blueprint without erasing the rest of custom_data. Returns whether it did.
// Writes straight to the inventory slot (player.set_inventory_slot): taking and placing with ItemPlace does not
// work in Creative, where the game treats the hand as endless: the old blueprint stayed and a copy appeared.
fn save(host: &mut dyn ServerHost, player: PlayerRef, held: &ItemStack, result: &str) -> bool {
    let mut data = stored_data(held);
    data.insert("recipe".into(), Tag::String(result.into()));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut new = held.clone();
    if new.apply_components(&patch).is_err() {
        return false;
    }
    // The main hand is the selected hotbar slot (0 to 8).
    let Some(slot) = player.selected_slot(host) else {
        return false;
    };
    player
        .set_inventory_slot(host, slot as u32, Some(new))
        .is_ok()
}
