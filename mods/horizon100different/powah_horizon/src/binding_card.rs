//! The Binding Card and the Dimensional Binding Card: upstream's
//! `BindingCardItem` and `PowahComponents.BOUND_PLAYER`.
//!
//! Used in the air, an unbound card binds to its user (`BoundPlayer`: their
//! UUID and name); a card bound to someone else refuses. Used on an enderman
//! or endermite, a plain card becomes a dimensional one, keeping its binding
//! (`dimensional_binding_card`, on by default). The Player Transmitter reads
//! the binding.
//!
//! The component doesn't reach the client (mods' own item components don't
//! sync), so the card also keeps a copy in `minecraft:custom_data`, which its
//! tooltip and its item model read.

use std::sync::OnceLock;

use mod_api::{
    ClientHost, Compound, HostSide, HostTransaction, InteractionResult, ItemKey, ItemPart, ItemPlace, ItemStack,
    Registrar, RemovalReason, ServerHost, Tag, Text, TooltipEvent, UseItemEvent,
};

use crate::items::{CUSTOM_DATA, patch_of};
use crate::screen::tr;

pub(crate) const CARD: &str = "powah:binding_card";
pub(crate) const CARD_DIM: &str = "powah:binding_card_dim";
/// `PowahComponents.BOUND_PLAYER`.
const BOUND_PLAYER: &str = "powah:bound_player";
/// The client's copy of the binding, in `minecraft:custom_data`.
const MIRROR_KEY: &str = "powah_bound_player";

static KEYS: OnceLock<(ItemKey, ItemKey)> = OnceLock::new();

pub(crate) fn declare(registrar: &mut dyn Registrar) {
    let card = registrar.item_key(CARD);
    let dim = registrar.item_key(CARD_DIM);
    let _ = KEYS.set((card, dim));
    registrar.item_part(card, BindingCard { multi_dim: false });
    registrar.item_part(dim, BindingCard { multi_dim: true });
}

/// The card's binding: (player UUID, name). Reads the component, else the copy.
pub(crate) fn bound(stack: &ItemStack) -> Option<(u128, String)> {
    let patch = patch_of(stack);
    let from = |tag: Option<&Tag>| -> Option<(u128, String)> {
        let Some(Tag::Compound(c)) = tag else { return None };
        let uuid = match c.get(&"gameProfileId".into()) {
            Some(Tag::IntArray(a)) if a.len() == 4 => a.iter().fold(0u128, |acc, v| (acc << 32) | u128::from(*v as u32)),
            _ => return None,
        };
        let name = match c.get(&"name".into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        Some((uuid, name))
    };
    from(patch.get(&BOUND_PLAYER.into())).or_else(|| match patch.get(&CUSTOM_DATA.into()) {
        Some(Tag::Compound(custom)) => from(custom.get(&MIRROR_KEY.into())),
        _ => None,
    })
}

/// Whether `stack` is a dimensional card (`isMultiDim`), or `None` for no card.
pub(crate) fn card_kind(stack: &ItemStack) -> Option<bool> {
    let (card, dim) = KEYS.get()?;
    let item = stack.item();
    if item == *card {
        Some(false)
    } else if item == *dim {
        Some(true)
    } else {
        None
    }
}

fn bound_tag(uuid: u128, name: &str) -> Tag {
    let ints = (0..4).rev().map(|i| (uuid >> (32 * i)) as u32 as i32).collect();
    Tag::Compound(Compound::from([
        ("gameProfileId".into(), Tag::IntArray(ints)),
        ("name".into(), Tag::String(name.into())),
    ]))
}

/// The component and its client copy set to `binding` in `patch`.
fn put_binding(patch: &mut Compound, binding: Tag) {
    patch.insert(BOUND_PLAYER.into(), binding.clone());
    let mut custom = match patch.get(&CUSTOM_DATA.into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert(MIRROR_KEY.into(), binding);
    patch.insert(CUSTOM_DATA.into(), Tag::Compound(custom));
}

struct BindingCard {
    multi_dim: bool,
}

#[mod_api::horizon_part]
impl ItemPart for BindingCard {
    /// `BindingCardItem.use`.
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = event.player;
        match bound(event.stack) {
            None => {
                let name = host.player(player).and_then(|p| p.name(&*host)).unwrap_or_default();
                let place = ItemPlace::PlayerHand { player, hand: event.hand };
                let _ = host.transaction(|host, tx| -> Result<(), ()> {
                    let ok = place.edit(host, tx, |stack| {
                        let mut patch = patch_of(stack);
                        put_binding(&mut patch, bound_tag(player, &name));
                        let _ = stack.set_components(patch);
                    });
                    if ok { Ok(()) } else { Err(()) }
                });
                Some(InteractionResult::Success)
            }
            Some((uuid, name)) if uuid != player => {
                if let Some(p) = host.player(player) {
                    let text = Text::literal("§4").append(Text::translate("chat.powah.no.binding", vec![Text::literal(name)]));
                    let _ = p.action_bar(host, text);
                }
                Some(InteractionResult::Fail)
            }
            Some(_) => None,
        }
    }

    /// `BindingCardItem.interactLivingEntity`: an enderman or endermite turns a
    /// plain card dimensional.
    fn item_interact_mob(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::ItemInteractMobEvent<'_>,
    ) -> Option<InteractionResult> {
        if self.multi_dim || !matches!(event.kind, "minecraft:enderman" | "minecraft:endermite") {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        convert(host, event);
        Some(InteractionResult::Success)
    }

    /// `BindingCardItem.appendHoverText`.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let line = match bound(event.stack) {
            None => format!("§8{}", tr(host, "info.powah.click.to.bind", "Right click to bind.")),
            Some((_, name)) => format!("§7{}", tr(host, "info.lollipop.owner", "Owner: %s").replacen("%s", &format!("§e{name}§7"), 1)),
        };
        event.lines.push((Text::literal(line), u32::MAX));
    }
}

fn convert(host: &mut dyn ServerHost, event: &mut mod_api::ItemInteractMobEvent<'_>) {
    let Some(player) = host.players().acting_player().map(|p| p.uuid()) else {
        return;
    };
    let Some((_, dim)) = KEYS.get().copied() else {
        return;
    };
    let mut card = ItemStack::of(dim);
    if let Some(binding) = patch_of(event.stack).get(&BOUND_PLAYER.into()).cloned() {
        let mut patch = Compound::new();
        put_binding(&mut patch, binding);
        let _ = card.apply_components(&patch);
    }
    let place = ItemPlace::PlayerHand { player, hand: event.hand };
    let swapped = host
        .transaction(|host, tx| -> Result<(), ()> {
            let ok = place.edit(host, tx, |stack| *stack = card.clone());
            if ok { Ok(()) } else { Err(()) }
        })
        .is_ok();
    if swapped && let Some(target) = host.entity(event.entity as u32) {
        let _ = target.play_sound(host, "minecraft:entity.enderman.death", 0.5, 1.0);
        let _ = target.remove(host, RemovalReason::Killed);
    }
}
