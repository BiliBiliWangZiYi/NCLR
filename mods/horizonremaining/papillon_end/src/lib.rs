//! Papillon End Update: new lands, builders, bosses and relics for the End, and the Dawn beyond it.
use mod_api::{
    self, BlockAnimateTickEvent, ClientHost, Despawn, EnderEntityTeleportEvent, EntityInteractEvent, EntityJoinLevelEvent,
    EntityLeaveLevelEvent, EntityMobGriefingEvent, EntityShootBowEvent, Flow, Hooks, Host, HostSide, InteractionResult, LevelRandomHost,
    LevelTickPostEvent, LivingDamagePostEvent, LivingDropsEvent, LivingIncomingDamageEvent, LoopContext, MobDespawnEvent,
    PlayerChangedDimensionEvent, PlayerDestroyedBlockEvent, PlayerLoggedOutEvent, PlayerRespawnedEvent, PlayerTickPostEvent,
    ProjectileImpactEvent, RegisterEntityRenderersEvent, Registrar, RegistrationContext, RightClickBlockEvent, ServerHost,
    ServerStartedEvent, ServerStoppedEvent, SettingChangedEvent, SettingSpec,
};

pub mod blocks;
pub mod bosses;
pub mod client;
pub mod items;
pub mod mobs;
pub mod models;
pub mod players;
pub mod portal;
pub mod rage;
pub mod trades;
pub mod util;
pub mod world;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        util::register(registrar);
        items::register(registrar);
        blocks::register(registrar);
        players::register(registrar);
        mobs::register(registrar);
        world::register(registrar);
    }

    fn register_entity_renderers(&self, _: &RegistrationContext, event: &mut RegisterEntityRenderersEvent<'_>) {
        client::register(event.renderers);
    }
    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        bosses::sweep_bars(host);
    }
    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        mobs::server_stopped();
    }
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            mobs::tick(host, event.level);
        }
    }
    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        mobs::joined(host, event.entity, event.kind, event.dimension, event.pos, event.loaded_from_disk)
    }
    fn entity_leave_level(&self, host: &mut dyn ServerHost, event: &mut EntityLeaveLevelEvent<'_>) {
        mobs::left(host, event.entity);
        items::projectile_gone(event.entity);
    }
    fn living_incoming_damage(&self, _: &mut dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        mobs::incoming_damage(event.entity, event.kind, event.source, event.container)
    }
    fn living_damage_post(&self, _: &mut dyn LevelRandomHost, event: &mut LivingDamagePostEvent<'_>) {
        mobs::hurt(event.entity, event.source);
    }
    fn ender_entity_teleport(&self, _: &dyn LoopContext, event: &mut EnderEntityTeleportEvent<'_>) -> Flow {
        if mobs::may_teleport(event.kind) { Flow::Continue } else { Flow::Cancel }
    }
    fn mob_despawn(&self, _: &dyn Host, event: &mut MobDespawnEvent<'_>) {
        if mobs::stays(event.kind) {
            *event.result = Despawn::Deny;
        }
    }
    fn entity_mob_griefing(&self, host: &dyn Host, event: &mut EntityMobGriefingEvent) {
        // Their template tramples leaves and crops; the cities are not theirs to break.
        if event.entity.kind(host).is_some_and(|k| util::ours(&k.id(host)).is_some()) {
            event.can_grief = false;
        }
    }
    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => mobs::interact(host, event),
            HostSide::Client(_) => None,
        }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        if let HostSide::Server(host) = host {
            items::carried(host, event.player);
            portal::tick(host, event.player);
        }
    }
    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        items::forget_player(event.player);
        portal::forget_player(event.player);
    }
    fn player_changed_dimension(&self, host: &mut dyn ServerHost, event: &mut PlayerChangedDimensionEvent<'_>) {
        players::entered(host, event.player, event.to);
    }
    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        players::respawned(host, event.player);
    }
    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if event.kind == "minecraft:player"
            && let Some(entity) = host.entity(event.entity)
            && let (Some(level), Some(player)) = (entity.level(host), host.living(entity).and_then(|l| l.player(host)))
        {
            players::died(host, level, player.uuid(), event.drops);
        }
        Flow::Continue
    }
    fn player_destroyed_block(&self, host: &mut dyn ServerHost, event: &mut PlayerDestroyedBlockEvent) {
        items::hammer(host, event.pos, event.state);
    }
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if let HostSide::Server(host) = host
            && players::refuses_crystal(host, event.click)
        {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }
    fn entity_shoot_bow(&self, host: &mut dyn ServerHost, event: &mut EntityShootBowEvent<'_>) {
        items::bow_shot(host, event.player, event.projectile);
    }
    /// The game tells of impacts only to mods that ask each tick.
    fn hears_projectile_impacts(&self, _: &dyn Host, event: &mut mod_api::HearsProjectileImpactsEvent) {
        event.hears = true;
    }
    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        if let Some(victim) = event.entity {
            if event.kind == "papillon_end:crystal_shard" {
                return mobs::shard_hit(host, event.owner, victim);
            }
            items::arrow_hit(host, event.projectile, victim);
        }
        if event.kind == "papillon_end:void_pearl"
            && let Some(level) = host.level(event.dimension)
        {
            items::pearl_landed(host, level, event.projectile, event.at);
        }
        Flow::Continue
    }
    fn block_animate_tick(&self, host: &mut dyn ClientHost, event: &mut BlockAnimateTickEvent<'_>) {
        blocks::animate(host, event);
    }
}
