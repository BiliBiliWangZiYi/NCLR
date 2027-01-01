//! The `PlayerOps` adapter: the pure surface's player handle,
//! implemented over the new API's hosts.
//!
//! Ported from the production crate's `HostPlayerOps` (hooks.rs).
//! The old adapter held the old `Host` trait object; this one holds
//! the side's host as a raw pointer for exactly the dynamic extent
//! of a receiver call (the same containment `player_api::with_ops`
//! itself uses), because a receiver's `&mut dyn ServerHost` cannot
//! be lent to the pure scope with a longer lifetime. Every method
//! resolves the player fresh from the host (`PlayersHost::player`),
//! as the production adapter resolved through its host calls.
//!
//! Recorded reshapes, none of computation:
//! - `give`/`give_stack`: the old host returned the leftover stack
//!   and the caller dropped it at the player's feet; the new
//!   `PlayerRef::give_stack` is `/give` itself — what does not fit
//!   is thrown from the player's eyes by the game. The leftover the
//!   pure surface sees is therefore 0 on success, the whole count on
//!   refusal, with the same world outcome.
//! - Attachments ride the player's persistent data compound, under
//!   `PlayerPersisted` → `pluto:attachments` → one string tag per
//!   attachment id (the JSON the pure surface stores). The old line
//!   kept them in the host's attachment store; the persistent-data
//!   compound is the new API's saved-with-the-player store, and the
//!   `PlayerPersisted` sub-compound is the part carried over a
//!   respawn, as the old attachments were.
//! - Cooldowns: the old native reach took the item id; the new
//!   host's cooldown calls take the cooldown *group*, whose default
//!   (and the `use_cooldown` component's usual value) is the item's
//!   own id, so the item id is passed as the group.
//! - `language` answers from the bridge's client-information cache
//!   (filled by the `client_information_updated` receiver), where
//!   the old host read the player's client information directly.

use crate::pure::player_api::{self, EffectInstance, FoodStatus, PlayerOps, StackData};

use super::{convert, keys, scope};

/// Which side's host the adapter holds, as fat-pointer words (a
/// `*mut dyn Host` cannot be coerced out of a receiver's shorter
/// borrow; the words cross and the pointer is rebuilt at each use —
/// the same containment as [`super::scope`]).
enum Side {
    Server([usize; 2]),
    Client([usize; 2]),
}

fn words_of<T: ?Sized>(ptr: *mut T) -> [usize; 2] {
    // SAFETY: a fat pointer is exactly two words (data, vtable).
    unsafe { std::mem::transmute_copy(&ptr) }
}

fn ptr_of<T: ?Sized>(words: [usize; 2]) -> *mut T {
    // SAFETY: the exact inverse of words_of.
    unsafe { std::mem::transmute_copy(&words) }
}

/// The player ops over the current receiver's host. Construct with
/// [`HostPlayerOps::server`] / [`HostPlayerOps::client`] inside a
/// receiver and install with `player_api::with_ops`.
pub struct HostPlayerOps {
    side: Side,
}

impl HostPlayerOps {
    /// Ops over a server receiver's host.
    pub fn server(host: &mut dyn mod_api::ServerHost) -> Self {
        HostPlayerOps { side: Side::Server(words_of(host)) }
    }

    /// Ops over a client receiver's host.
    pub fn client(host: &mut dyn mod_api::ClientHost) -> Self {
        HostPlayerOps { side: Side::Client(words_of(host)) }
    }

    fn server_mut(&mut self) -> Option<&mut dyn mod_api::ServerHost> {
        match &self.side {
            // SAFETY: the pointer was taken from a receiver's host
            // borrow and is only dereferenced while that receiver's
            // dispatch runs — the extent with_ops installs this
            // adapter for.
            Side::Server(words) => Some(unsafe { &mut *ptr_of::<dyn mod_api::ServerHost>(*words) }),
            Side::Client(_) => None,
        }
    }

    fn client_mut(&mut self) -> Option<&mut dyn mod_api::ClientHost> {
        match &self.side {
            Side::Client(words) => Some(unsafe { &mut *ptr_of::<dyn mod_api::ClientHost>(*words) }),
            Side::Server(_) => None,
        }
    }

    fn host(&mut self) -> Option<&dyn mod_api::Host> {
        match &self.side {
            Side::Server(words) => Some(unsafe { &*ptr_of::<dyn mod_api::ServerHost>(*words) }),
            Side::Client(words) => Some(unsafe { &*ptr_of::<dyn mod_api::ClientHost>(*words) }),
        }
    }

}

/// The inventory number for a carried slot number (pure
/// `set_stack` numbering → `PlayerRef::set_inventory_slot`
/// numbering: main 0..35 the same, feet/legs/chest/head 100..103 →
/// 36..39, offhand -106 → 40).
fn inventory_number(carried: i32) -> Option<u32> {
    match carried {
        0..=35 => Some(carried as u32),
        100 => Some(36),
        101 => Some(37),
        102 => Some(38),
        103 => Some(39),
        -106 => Some(40),
        _ => None,
    }
}

/// The attachments compound inside a player's persistent data,
/// created on write, only read on read.
fn attachments_of<'a>(data: &'a mut horizon_core::nbt::Compound, create: bool) -> Option<&'a mut horizon_core::nbt::Compound> {
    use horizon_core::nbt::{JavaString, Tag};
    let persisted = data
        .entry(JavaString::from("PlayerPersisted"))
        .or_insert_with(|| Tag::Compound(Default::default()));
    let Tag::Compound(persisted) = persisted else { return None };
    if !create && !persisted.contains_key(&JavaString::from("pluto:attachments")) {
        return None;
    }
    let attachments = persisted
        .entry(JavaString::from("pluto:attachments"))
        .or_insert_with(|| Tag::Compound(Default::default()));
    match attachments {
        Tag::Compound(compound) => Some(compound),
        _ => None,
    }
}

impl PlayerOps for HostPlayerOps {
    fn net_send_to_player(&mut self, player: u128, channel: &str, data: &[u8]) -> Result<(), String> {
        let Some(host) = self.server_mut() else {
            return Err("mod networking to a player is server-side".into());
        };
        let Some(target) = host.player(player) else {
            return Err("the player is not online".into());
        };
        crate::payloads::send_to_player(host, target, channel, data)
    }

    fn net_send_to_server(&mut self, channel: &str, data: &[u8]) -> Result<(), String> {
        let Some(host) = self.client_mut() else {
            return Err("mod networking to the server is client-side".into());
        };
        crate::payloads::send_to_server(host, channel, data)
    }

    fn tell(&mut self, player: u128, line: &str) -> bool {
        let Some(host) = self.server_mut() else { return false };
        let Some(target) = host.player(player) else { return false };
        target.tell(host, mod_api::Text::literal(line)).unwrap_or(false)
    }

    fn give(&mut self, player: u128, item: &str, count: u32) -> u32 {
        let data = StackData { item: item.to_string(), count, ..Default::default() };
        match self.give_stack(player, data) {
            None => 0,
            Some(left) => left.count,
        }
    }

    fn give_stack(&mut self, player: u128, stack: StackData) -> Option<StackData> {
        let Some(host) = self.server_mut() else { return Some(stack) };
        let Some(target) = host.player(player) else { return Some(stack) };
        let host_ref: &dyn mod_api::Host = host;
        let Some(native) = native_stack_of(host_ref, &stack) else { return Some(stack) };
        match target.give_stack(host, native) {
            Ok(()) => None,
            Err(_) => Some(stack),
        }
    }

    /// Production's `open_item_menu` (hooks.rs HostOps, pin
    /// 441f49d5): the pure side hands a menu name, a title and the
    /// item grid. This API's chest form carries no menu name and
    /// no extra-data channel — both are dropped, recorded as
    /// reshapes in BEHAVIOR2-REPORT.md — so what opens is a plain
    /// chest of ceil(items/9) rows (1..=6) under the title, its
    /// slots the given stacks (a count of 0 empties the slot, as
    /// production's conversion did).
    fn open_item_menu(
        &mut self,
        player: u128,
        _menu: &str,
        title: &str,
        items: Vec<Option<crate::pure::block_entity_api_v1::ItemSlot>>,
        _extra: Vec<u8>,
    ) -> Option<i32> {
        let host = self.server_mut()?;
        let rows = u8::try_from((items.len().div_ceil(9)).clamp(1, 6)).ok()?;
        let host_ref: &dyn mod_api::Host = host;
        let native: Vec<Option<mod_api::ItemStack>> = items
            .into_iter()
            .map(|slot| convert::native_stack(host_ref, slot))
            .collect();
        host.open_menu(
            player,
            rows,
            mod_api::Text::literal(title),
            native,
            mod_api::MenuReplace::CloseFirst,
        )
        .ok()
        .flatten()
    }

    fn attachment_get(&mut self, player: u128, id: &str) -> Option<String> {
        let host = self.host()?;
        let target = host.player(player)?;
        let mut data = target.persistent_data(host)?;
        let attachments = attachments_of(&mut data, false)?;
        match attachments.get(&horizon_core::nbt::JavaString::from(id)) {
            Some(horizon_core::nbt::Tag::String(value)) => Some(value.to_string_lossy()),
            _ => None,
        }
    }

    fn attachment_set(&mut self, player: u128, id: &str, json: &str) -> bool {
        let Some(host) = self.server_mut() else { return false };
        let Some(target) = host.player(player) else { return false };
        let host_ref: &dyn mod_api::Host = host;
        let mut data = target.persistent_data(host_ref).unwrap_or_default();
        let Some(attachments) = attachments_of(&mut data, true) else { return false };
        attachments.insert(
            horizon_core::nbt::JavaString::from(id),
            horizon_core::nbt::Tag::String(horizon_core::nbt::JavaString::from(json)),
        );
        target.set_persistent_data(host, data).is_ok()
    }

    fn count_item(&mut self, player: u128, item: &str) -> u32 {
        let Some(host) = self.host() else { return 0 };
        let Some(target) = host.player(player) else { return 0 };
        let Some(stacks) = target.inventory(host) else { return 0 };
        stacks
            .iter()
            .filter(|stack| keys::item_id(host, stack.item()) == item)
            .map(|stack| stack.count())
            .sum()
    }

    fn take_item(&mut self, player: u128, item: &str, count: u32) -> u32 {
        // Plan first (immutable host reads), then apply (mutable
        // host writes): the two phases cannot share one borrow.
        let plan: Vec<(u32, Option<mod_api::ItemStack>, u32)> = {
            let Some(host) = self.host() else { return 0 };
            let Some(target) = host.player(player) else { return 0 };
            let Some(slots) = target.inventory_slots(host) else { return 0 };
            let mut left = count;
            let mut plan = Vec::new();
            for (slot, stack) in slots {
                if left == 0 {
                    break;
                }
                if slot >= 36 || keys::item_id(host, stack.item()) != item {
                    continue;
                }
                let take = left.min(stack.count());
                let rest = stack.count() - take;
                let replacement = if rest == 0 {
                    None
                } else {
                    let mut shrunk = stack.clone();
                    let _ = shrunk.set_count(rest);
                    Some(shrunk)
                };
                plan.push((slot, replacement, take));
                left -= take;
            }
            plan
        };
        let Some(host) = self.server_mut() else { return 0 };
        let Some(target) = host.player(player) else { return 0 };
        let mut taken = 0;
        for (slot, replacement, take) in plan {
            if target.set_inventory_slot(host, slot, replacement).is_ok() {
                taken += take;
            }
        }
        taken
    }

    fn empty_slots(&mut self, player: u128) -> u32 {
        let Some(host) = self.host() else { return 0 };
        let Some(target) = host.player(player) else { return 0 };
        let Some(slots) = target.inventory_slots(host) else { return 0 };
        let filled = slots.iter().filter(|(slot, _)| *slot < 36).count() as u32;
        36u32.saturating_sub(filled)
    }

    fn language(&mut self, player: u128) -> Option<String> {
        super::lifecycle::player_language(player)
    }

    fn add_effect(&mut self, player: u128, effect: &EffectInstance) -> bool {
        let Some(host) = self.server_mut() else { return false };
        let Some(target) = host.player(player) else { return false };
        let host_ref: &dyn mod_api::Host = host;
        let Some(living) = host_ref.living(target.entity()) else { return false };
        let Some(key) = host_ref.effect_key(&effect.id) else { return false };
        let active = mod_api::ActiveEffect::new(
            key,
            effect.duration,
            i32::from(effect.amplifier),
            effect.ambient,
            effect.particles,
            effect.show_icon,
        );
        living.add_effect(host, &active)
    }

    fn remove_effect(&mut self, player: u128, id: &str) -> bool {
        let Some(host) = self.server_mut() else { return false };
        let Some(target) = host.player(player) else { return false };
        let host_ref: &dyn mod_api::Host = host;
        let Some(living) = host_ref.living(target.entity()) else { return false };
        let Some(key) = host_ref.effect_key(id) else { return false };
        living.remove_effect(host, key)
    }

    fn effects(&mut self, player: u128) -> Option<Vec<EffectInstance>> {
        let host = self.host()?;
        let target = host.player(player)?;
        let living = host.living(target.entity())?;
        let active = living.effects(host)?;
        Some(
            active
                .iter()
                .map(|effect| EffectInstance {
                    id: effect.id.id(host),
                    amplifier: effect.amplifier.clamp(0, 255) as u8,
                    duration: effect.duration,
                    ambient: effect.ambient,
                    particles: effect.visible,
                    show_icon: effect.show_icon,
                })
                .collect(),
        )
    }

    fn food(&mut self, player: u128) -> Option<FoodStatus> {
        let host = self.host()?;
        let target = host.player(player)?;
        let food = target.food(host)?;
        Some(FoodStatus { level: food.level, saturation: food.saturation, exhaustion: food.exhaustion })
    }

    fn add_food(&mut self, player: u128, nutrition: i32, saturation: f32) -> bool {
        let Some(before) = self.food(player) else { return false };
        let Some(after) = player_api::fed_food(before, nutrition, saturation) else { return false };
        let Some(host) = self.server_mut() else { return false };
        let Some(target) = host.player(player) else { return false };
        target.set_food_level(host, after.level)
            && target.set_saturation(host, after.saturation)
            && target.set_exhaustion(host, after.exhaustion)
    }

    fn stack(&mut self, player: u128, slot: i32) -> Option<StackData> {
        if !(0..36).contains(&slot) {
            return None;
        }
        let host = self.host()?;
        let target = host.player(player)?;
        let slots = target.inventory_slots(host)?;
        let (_, stack) = slots.iter().find(|(number, _)| *number == slot as u32)?;
        Some(convert::read_stack(host, stack))
    }

    fn update_stack(&mut self, player: u128, slot: i32, expected_item: &str, new: &StackData) -> bool {
        let Some(current) = self.stack(player, slot) else { return false };
        if current.item != expected_item {
            return false;
        }
        let Some(host) = self.server_mut() else { return false };
        let Some(target) = host.player(player) else { return false };
        let host_ref: &dyn mod_api::Host = host;
        let Some(native) = native_stack_of(host_ref, new) else { return false };
        target.set_inventory_slot(host, slot as u32, Some(native)).is_ok()
    }

    fn set_stack(&mut self, player: u128, slot: i32, stack: Option<&StackData>) -> bool {
        let Some(number) = inventory_number(slot) else { return false };
        let Some(host) = self.server_mut() else { return false };
        let Some(target) = host.player(player) else { return false };
        let host_ref: &dyn mod_api::Host = host;
        let native = match stack {
            None => None,
            Some(data) => match native_stack_of(host_ref, data) {
                Some(native) => Some(native),
                None => return false,
            },
        };
        target.set_inventory_slot(host, number, native).is_ok()
    }

    fn stack_named(&mut self, player: u128, slot: i32) -> Option<StackData> {
        let number = inventory_number(slot)?;
        let host = self.host()?;
        let target = host.player(player)?;
        let slots = target.inventory_slots(host)?;
        let (_, stack) = slots.iter().find(|(n, _)| *n == number)?;
        Some(convert::read_stack(host, stack))
    }

    fn selected_slot(&mut self, player: u128) -> Option<i32> {
        let host = self.host()?;
        let target = host.player(player)?;
        target.selected_slot(host).map(|slot| slot as i32)
    }

    fn is_item_on_cooldown(&mut self, player: u128, item: &str) -> bool {
        let Some(host) = self.host() else { return false };
        let Some(target) = host.player(player) else { return false };
        target.has_item_cooldown(host, item).unwrap_or(false)
    }

    fn start_item_cooldown(&mut self, player: u128, item: &str, ticks: i32) {
        let Some(host) = self.server_mut() else { return };
        let Some(target) = host.player(player) else { return };
        target.set_item_cooldown(host, item, ticks);
    }
}

/// A native stack for pure stack data, built through the slot
/// conversion so every modelled component rides along.
fn native_stack_of(host: &dyn mod_api::Host, data: &StackData) -> Option<mod_api::ItemStack> {
    let mut slot = crate::pure::block_entity_api_v1::ItemSlot::new(
        crate::pure::base::Identifier::parse(&data.item).ok()?,
        data.count,
    );
    slot.damage = data.damage;
    slot.max_damage = data.max_damage;
    slot.custom_data = data.custom_data.clone();
    slot.custom_model_data = data.custom_model_data.clone();
    slot.can_place_on = data.can_place_on.clone();
    slot.enchantments = Some(data.enchantments.clone());
    convert::native_stack(host, Some(slot))
}

/// Runs `f` with the server host scope and this adapter installed
/// as the pure surface's player ops — the shape every server
/// receiver that dispatches into player-aware pure code uses.
pub fn scoped_server<R>(host: &mut dyn mod_api::ServerHost, f: impl FnOnce() -> R) -> R {
    // The adapter keeps only the host's pointer words, so building
    // it first leaves `host` free for the scope install.
    let mut ops = HostPlayerOps::server(host);
    scope::with_server_host(host, || player_api::with_ops(&mut ops, f))
}

/// The client-side counterpart of [`scoped_server`].
pub fn scoped_client<R>(host: &mut dyn mod_api::ClientHost, f: impl FnOnce() -> R) -> R {
    let mut ops = HostPlayerOps::client(host);
    scope::with_client_host(host, || player_api::with_ops(&mut ops, f))
}
