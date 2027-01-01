//! Ice and Fire for Horizon: the fire dragon, end to end.
//!
//! The rules — the flame set, the egg's steps, the choice of target and the flight
//! — live in [`runtime`], which knows nothing about the game. This file is the one
//! `impl Hooks` the launcher subscribes, and it declares the Parts whose
//! moments belong to one item or one block:
//!
//! * the dragon egg **item** ([`DragonEggItem`], one per carried colour): its placement is
//!   the moment the egg's incubation starts (`DragonEggEntity.java:134-160`);
//! * the dragon **skull item** ([`DragonSkullItem`]): using it on a block places the
//!   trophy entity carrying the skull's stage and age (`DragonSkullItem.useOn`);
//! * the dragon egg **block** ([`DragonEggBlock`]): its scheduled tick ages it one
//!   step per hundred ticks of flame and hatches it at the last age.
//!
//! The dragon itself is a mob of the carried content type (`iceandfire:fire_dragon`),
//! and a mob type keeps no per-tick Part at this API — a Part on a mob gets
//! `register_goals`/`register_behaviors`, whose contexts read the tick but cannot
//! move the mob. So its tick is the `entity_tick_pre` hook, scoped by `kind` to the
//! one type: see `notes.md` for the mapping and the measured reason.

pub mod glue;
pub mod model_data;
pub mod render;
pub mod runtime;

use mod_api::{
    self, BlockPart, EntityTickListenedEvent, EntityTickPreEvent, Flow, Hooks, ItemPart, Registrar,
    RegistrationContext, ServerHost,
};

/// The mod. It keeps no state of its own: the egg's chain lives in the level's
/// scheduled ticks and the hatch queue lives in [`glue`].
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Attach the two Parts, once, at startup. The egg's block and every egg colour's
    /// item are the carried content's own ids, so a key that the content does not
    /// register is refused at load rather than silently never firing.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let egg_block = r.block_key(glue::EGG_BLOCK);
        r.block_part(egg_block, DragonEggBlock);
        for id in glue::EGG_ITEMS {
            let egg_item = r.item_key(id);
            r.item_part(egg_item, DragonEggItem);
        }
        for (item, trophy) in [
            (runtime::DRAGON_SKULL, runtime::SKULL_ENTITY),
            (runtime::ICE_DRAGON_SKULL, runtime::ICE_SKULL_ENTITY),
        ] {
            let skull = r.item_key(item);
            r.item_part(skull, DragonSkullItem { trophy });
        }
    }

    /// The skull's item component is declared before content loads, so the
    /// stack codec carries its stage and age.
    fn component_types(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::ComponentTypesEvent<'_>,
    ) {
        glue::skull_component_types(event);
    }

    /// The skull item's default stage and age
    /// (`DragonSkullItem`'s constructor: `(4, 75)`).
    fn modify_default_components(
        &self,
        _context: &dyn mod_api::DataLoadContext,
        event: &mut mod_api::ModifyDefaultComponentsEvent<'_>,
    ) {
        glue::skull_defaults(event);
    }

    /// The game tells no entity's tick unless a mod says it wants them: without this
    /// `entity_tick_pre` never fires (its own doc says so on `entity_tick_listened`).
    fn entity_tick_listened(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityTickListenedEvent,
    ) {
        event.listened = true;
    }

    /// A fire dragon is about to tick: fly it at its target, then cancel its
    /// template's tick so the wandering trader's AI, gravity and trading never run.
    /// The port is the dragon's AI (see `notes.md`).
    fn entity_tick_pre(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityTickPreEvent<'_>,
    ) -> Flow {
        glue::dragon_tick(host, event)
    }

    /// A player right-clicks an entity: a live owned dragon is mounted
    /// (`DragonBaseEntity.java:1197-1207`); a dragon's corpse is harvested for its
    /// loot table (`:1290-1317`); every other click is left alone.
    fn entity_interact(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::EntityInteractEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        glue::entity_interact(host, event)
    }

    /// A player's key packet: a dragon they ride reads their keys
    /// (`DragonBaseEntity.travel:2080-2168`).
    fn player_input(&self, _host: &mut dyn ServerHost, event: &mut mod_api::PlayerInputEvent<'_>) {
        glue::player_input(event);
    }

    /// A player attacked an entity: a strike from a dragon's rider starts the
    /// fire charge's fuse (`DragonBaseEntity.travel:2376-2380`), and a strike on
    /// the skull trophy turns it back into its item (`DragonSkullEntity.hurtServer`).
    fn attack_entity(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::AttackEntityEvent<'_>,
    ) -> Flow {
        glue::rider_attack(host, event);
        glue::skull_attack(host, event)
    }

    /// Keep this port's flying projectiles for the impact answer: without a
    /// listener the tick keeps no copy to tell.
    fn hears_projectile_impacts(
        &self,
        _host: &dyn mod_api::Host,
        event: &mut mod_api::HearsProjectileImpactsEvent,
    ) {
        glue::hears_impacts(event);
    }

    /// A projectile hit something: this port's fire charge damages what it hit,
    /// burns the area around it (`DragonChargeEntity.onHit`) and is spent; another
    /// projectile is left alone.
    fn projectile_impact(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::ProjectileImpactEvent<'_>,
    ) -> Flow {
        glue::projectile_impact(host, event)
    }

    /// A dying dragon drops nothing: upstream harvests the body by hand instead
    /// (`DragonBaseEntity.java:2603,1290-1317`).
    fn living_drops(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut mod_api::LivingDropsEvent<'_>,
    ) -> Flow {
        glue::dragon_drops(event)
    }

    /// A level finished its tick: arm the eggs placed this tick (the level's own tick
    /// is where a block tick may be asked for) and summon the dragons whose eggs
    /// hatched.
    fn level_tick_post(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::LevelTickPostEvent,
    ) {
        let mod_api::HostSide::Server(host) = host else {
            return;
        };
        glue::level_tick(host, event.level);
    }

    /// The client's entity renderers: the fire dragon gets its own model
    /// (`render::FireDragonRenderer`) in place of its template's.
    fn register_entity_renderers(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterEntityRenderersEvent<'_>,
    ) {
        render::register(event);
    }
}

/// A dragon egg item of any carried colour: placing one starts the egg block's incubation.
struct DragonEggItem;

#[mod_api::horizon_part]
impl ItemPart for DragonEggItem {
    /// `BlockItemExtension.onBlockPlacedBy`: the egg block is written; record it so the
    /// level's next tick starts the chain (a hook's server host cannot schedule a block
    /// tick itself, and the placement is not the level's own tick).
    fn on_block_placed_by(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnBlockPlacedByEvent<'_>,
    ) {
        glue::egg_placed(host, event);
    }
}

/// A dragon skull item: using it on a block places the trophy entity
/// (`DragonSkullItem.useOn`). Each skull kind has its own trophy entity type,
/// because the pin has no synced entity data a renderer could read.
struct DragonSkullItem {
    /// The trophy entity type of the skull's kind.
    trophy: &'static str,
}

#[mod_api::horizon_part]
impl ItemPart for DragonSkullItem {
    fn use_on(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseOnEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        let mod_api::HostSide::Server(host) = host else {
            return None;
        };
        glue::skull_use_on(host, event, self.trophy)
    }
}

/// The incubated egg block: one scheduled tick per `EGG_SCHEDULE_DELAY`, one `age`
/// step per hundred ticks of flame.
struct DragonEggBlock;

#[mod_api::horizon_part]
impl BlockPart for DragonEggBlock {
    fn tick_block(
        &self,
        level: &mut dyn mod_api::LevelWriteHost,
        event: &mut mod_api::TickBlockEvent,
    ) -> Flow {
        glue::egg_tick(level, event)
    }
}
