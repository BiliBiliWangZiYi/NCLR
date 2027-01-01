//! The soul's view of the game: `core::World` over Horizon's server API.
use mod_api::{
    ActiveEffect, EffectKey, EntityRef, GameMode, GameRuleValue, ItemStack, PlayerRef, ServerHost,
};

use crate::core::effects::{Effect, Effects, NEVER};
use crate::core::inventory::{Limits, Slots, Stack};
use crate::core::vitals::{Vitals, xp_level, xp_points};
use crate::core::{ENDER_SLOTS, ITEM_SLOTS, Id, Presence, World};

/// Ticks before a player may pick up what did not fit, as for a thrown item.
const PICKUP_DELAY: u32 = 40;

/// An item stack as the soul keeps it: the item, its count, wear and components, and nothing of
/// the per-stack identity dedicated servers can track, which only one body could hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Item(pub ItemStack);

impl Item {
    /// A stack to hand to the game.
    pub fn fresh(&self) -> Option<ItemStack> {
        let mut stack = ItemStack::new(self.0.item(), self.0.count())?;
        if let Some(patch) = self.0.components() {
            stack.set_components(patch.as_nbt().clone()).ok()?;
        }
        if let Some(damage) = self.0.damage_component() {
            stack.set_damage(damage);
        }
        stack.set_bundle_selected(self.0.bundle_selected());
        Some(stack)
    }
}

impl Stack for Item {
    fn count(&self) -> u32 {
        self.0.count()
    }
    fn with_count(&self, count: u32) -> Self {
        let mut stack = self.0.clone();
        // Refused only for zero, which the merge never asks for.
        let _ = stack.set_count(count);
        Self(stack)
    }
    fn same_item(&self, other: &Self) -> bool {
        self.0.same_item(&other.0)
    }
    fn stacks_with(&self, other: &Self) -> bool {
        self.0.is_stackable_with(&other.0)
    }
    fn damage(&self) -> u32 {
        self.0.damage()
    }
    fn with_damage(&self, damage: u32) -> Self {
        let mut stack = self.0.clone();
        stack.set_damage(damage);
        Self(stack)
    }
    fn same_but_damage(&self, other: &Self) -> bool {
        self.0.same_item(&other.0)
            && self.0.components().map(|c| c.as_nbt()) == other.0.components().map(|c| c.as_nbt())
    }
}

pub struct Game<'a> {
    pub host: &'a mut dyn ServerHost,
    pub hunger: Option<EffectKey>,
}

impl Game<'_> {
    fn player(&self, id: Id) -> Option<PlayerRef> {
        self.host.player(id)
    }
    pub fn entity(&self, id: Id) -> Option<EntityRef> {
        self.player(id).map(PlayerRef::entity)
    }
}

fn slots(listed: Vec<(u32, ItemStack)>, len: usize) -> Slots<Item> {
    let mut slots = vec![None; len];
    for (slot, stack) in listed {
        if let Some(place) = slots.get_mut(slot as usize) {
            *place = Some(Item(stack));
        }
    }
    slots
}

impl Limits<Item> for Game<'_> {
    fn max_stack(&self, stack: &Item) -> u32 {
        // A component may change the limit; a stack that already holds more proves it.
        self.host
            .max_stack_size(stack.0.item())
            .unwrap_or(64)
            .max(stack.count())
    }
    fn max_damage(&self, stack: &Item) -> u32 {
        match self.host.max_damage(stack.0.item()) {
            Some(max) if max > 0 => max,
            _ => u32::MAX,
        }
    }
}

impl World for Game<'_> {
    type Item = Item;
    type Effect = EffectKey;

    fn presence(&self, id: Id) -> Option<Presence> {
        let player = self.player(id)?;
        if player.is_spectator(self.host)? {
            return Some(Presence::Spectator);
        }
        let living = self.host.living(player.entity())?;
        if living.alive(self.host) == Some(false) {
            return Some(Presence::Dead);
        }
        let mortal = player.game_mode(self.host) != Some(GameMode::Creative);
        Some(Presence::Alive { mortal })
    }
    fn items(&self, id: Id) -> Option<Slots<Item>> {
        let listed = self.player(id)?.inventory_slots(self.host)?;
        Some(slots(listed, ITEM_SLOTS))
    }
    fn ender(&self, id: Id) -> Option<Slots<Item>> {
        let listed = self.player(id)?.ender_chest(self.host)?;
        Some(slots(listed, ENDER_SLOTS))
    }
    fn vitals(&self, id: Id) -> Option<Vitals> {
        let player = self.player(id)?;
        let living = self.host.living(player.entity())?;
        let food = player.food(self.host)?;
        let experience = player.experience(self.host)?;
        Some(Vitals {
            health: living.health(self.host)?,
            max_health: living.max_health(self.host)?,
            absorption: living.absorption(self.host)?,
            food: food.level,
            saturation: food.saturation,
            exhaustion: food.exhaustion,
            xp: xp_points(experience.level, experience.progress),
        })
    }
    fn effects(&self, id: Id) -> Option<Effects<EffectKey>> {
        let living = self.host.living(self.player(id)?.entity())?;
        let active = living.effects(self.host)?;
        let effect = |effect: ActiveEffect| {
            let ends = if effect.duration < 0 {
                NEVER
            } else {
                i64::from(effect.duration)
            };
            let kept = Effect {
                amplifier: effect.amplifier,
                ends,
                ambient: effect.ambient,
                visible: effect.visible,
                show_icon: effect.show_icon,
            };
            (effect.id, kept)
        };
        Some(active.into_iter().map(effect).collect())
    }
    fn is_hunger(&self, effect: &EffectKey) -> bool {
        self.hunger == Some(*effect)
    }

    fn set_item(&mut self, id: Id, slot: usize, item: Option<&Item>) -> bool {
        let Some(player) = self.player(id) else {
            return false;
        };
        match item {
            // In place when it is the same item, so a worn tool or armour makes no equip sound.
            Some(item) => item.fresh().is_some_and(|stack| {
                player
                    .update_inventory_slot(self.host, slot as u32, stack)
                    .is_ok()
            }),
            None => player
                .set_inventory_slot(self.host, slot as u32, None)
                .is_ok(),
        }
    }
    fn set_ender(&mut self, id: Id, slot: usize, item: Option<&Item>) -> bool {
        let Some(player) = self.player(id) else {
            return false;
        };
        player
            .set_ender_chest_slot(self.host, slot as u32, item.and_then(Item::fresh))
            .is_ok()
    }
    fn set_vitals(&mut self, id: Id, from: &Vitals, to: &Vitals) {
        let Some(player) = self.player(id) else {
            return;
        };
        let Some(living) = self.host.living(player.entity()) else {
            return;
        };
        if from.food != to.food {
            player.set_food_level(self.host, to.food);
        }
        if from.saturation != to.saturation {
            player.set_saturation(self.host, to.saturation);
        }
        if from.exhaustion != to.exhaustion {
            player.set_exhaustion(self.host, to.exhaustion);
        }
        if from.xp != to.xp {
            let (level, points) = xp_level(to.xp);
            player.set_experience_levels(self.host, level);
            player.set_experience_points(self.host, points);
        }
        if from.absorption != to.absorption {
            living.set_absorption(self.host, to.absorption);
        }
        if from.health != to.health && to.health > 0.0 {
            living.set_health(self.host, to.health);
        }
    }
    fn add_effect(&mut self, id: Id, key: &EffectKey, effect: Effect) {
        let Some(player) = self.player(id) else {
            return;
        };
        let Some(living) = self.host.living(player.entity()) else {
            return;
        };
        let duration = match effect.ends {
            NEVER => -1,
            left => left.min(i64::from(i32::MAX)) as i32,
        };
        let effect = ActiveEffect::new(
            *key,
            duration,
            effect.amplifier,
            effect.ambient,
            effect.visible,
            effect.show_icon,
        );
        living.add_effect(self.host, &effect);
    }
    fn remove_effect(&mut self, id: Id, key: &EffectKey) {
        let Some(player) = self.player(id) else {
            return;
        };
        if let Some(living) = self.host.living(player.entity()) {
            living.remove_effect(self.host, *key);
        }
    }
    fn drop_item(&mut self, id: Id, item: Item) {
        let Some(entity) = self.entity(id) else {
            return;
        };
        let (Some([x, y, z]), Some(level)) = (entity.position(self.host), entity.level(self.host))
        else {
            return;
        };
        if let Some(stack) = item.fresh() {
            let _ = level.spawn_item(self.host, x, y + 0.5, z, stack, PICKUP_DELAY);
        }
    }
    fn keep_inventory(&self) -> bool {
        matches!(
            self.host.game_rule("minecraft:keep_inventory"),
            Ok(GameRuleValue::Bool(true))
        )
    }
}
