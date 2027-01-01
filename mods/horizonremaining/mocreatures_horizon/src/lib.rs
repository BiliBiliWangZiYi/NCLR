mod wyvern_lair;
mod wyvern;
mod wyvern_life;
mod pet_ghost;
mod animal_amulet;
mod wyvern_roam;
mod wyvern_staff;
mod horse_mob;
mod wild_horse;
mod equipment;
mod kitty;
mod ent;
mod stone_golem;
mod manticore;
mod night_wolf;
mod big_cat;
mod turtle;
mod carried_pet;
mod snake;
mod ogre;
mod mole;
mod bear;
mod bear_chest;
mod boar;
mod ostrich;
mod eggs;
mod elephant;
mod whip;
mod ride;
mod turkey;
mod deer;
mod sizes;
mod duck;
mod mouse;
mod rat;
mod climbing;
mod insects;
mod crawlers;
mod crab;
mod fish;
mod dolphin;
mod fish_eggs;
mod fish_net;
mod rays;
mod scorpion;
mod pet_scorpion;
mod bunny;
mod filch;
mod crocodile;
mod komodo;
mod raccoon;
mod fox;
mod woodland;
mod wraith;
mod goat;
mod silver;
mod silver_bow;
mod survival_armor;
mod scorpion_weapons;
mod villager_trades;
mod pet_scrolls;

use mod_api::{
    BlockEntityDrawContext, CubeFace, EntityRenderState, EntityRenderer, Heightmap, Hooks,
    EntityJoinLevelEvent, EntityLeaveLevelEvent, EntityInvulnerabilityCheckEvent, Flow, Host, LevelRandomHost, LevelSide, LivingChangeTargetEvent, LivingDamagePostEvent, LivingDeathEvent, ServerHost,
    RegisterEntityRenderersEvent, Registrar, RegistrationContext, SpawnLight, SpawnPlacementRule,
    SpawnPlacementType, EntityInteractEvent, HostSide, InteractionResult, LevelTickPostEvent, PlayerInputEvent, EntityTickListenedEvent, EntityTickPreEvent, EntityTickPostEvent, FinalizeSpawnEvent, MobSpawnPlacementCheckEvent, MobSpawnPositionCheckEvent, PotentialSpawnsEvent,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const BIRDS: [(&str, u32, u32, u32); 6] = [
    ("bird_black", 0x343c46, 0x232832, 0xabb1b9),
    ("bird_blue", 0x417fce, 0x20518b, 0xe6edf4),
    ("bird_green", 0x71a74c, 0x3c712a, 0xc4db83),
    ("bird_red", 0xcf5149, 0x922f38, 0xe8ac85),
    ("bird_white", 0xe6edf4, 0xa7b4c6, 0xf7f9fa),
    ("bird_yellow", 0xe3bf4f, 0x9c7932, 0xf5e7a4),
];

#[derive(Default)]
struct MoCreatures {
    armor_set_effects_disabled: AtomicBool,
    weapon_effects_disabled: Arc<AtomicBool>,
    scorpion_pvp_swings: Mutex<std::collections::HashMap<i32, (i32, scorpion_weapons::Sting)>>,
    scorpion_pvp_hits: Mutex<Vec<(u32, scorpion_weapons::Sting)>>,
    pending_stings: Mutex<Vec<(u32, u32)>>,
    pending_filch_drops: Mutex<Vec<u32>>,
}

#[mod_api::horizon_mod]
impl Hooks for MoCreatures {
    fn register_configs(&self, _: HostSide<'_>, event: &mut mod_api::RegisterConfigsEvent<'_>) {
        event.configs.push(
            mod_api::Config::new(survival_armor::MOD_ID, mod_api::ConfigKind::Server, survival_armor::DEFAULT_CONFIG)
                .file(survival_armor::CONFIG_FILE),
        );
    }

    fn config_loading(&self, _: HostSide<'_>, event: &mut mod_api::ConfigLoadingEvent<'_>) {
        if let Some(disabled) = survival_armor::configured_disabled(event.config, "weapon_effects") {
            self.weapon_effects_disabled.store(disabled, Ordering::Relaxed);
        }
        if let Some(disabled) = survival_armor::configured_disabled(event.config, "armor_set_effects") {
            self.armor_set_effects_disabled.store(disabled, Ordering::Relaxed);
        }
    }

    fn config_reloading(&self, _: HostSide<'_>, event: &mut mod_api::ConfigReloadingEvent<'_>) {
        if let Some(disabled) = survival_armor::configured_disabled(event.config, "weapon_effects") {
            self.weapon_effects_disabled.store(disabled, Ordering::Relaxed);
        }
        if let Some(disabled) = survival_armor::configured_disabled(event.config, "armor_set_effects") {
            self.armor_set_effects_disabled.store(disabled, Ordering::Relaxed);
        }
    }

    fn player_tick_post(&self, host: HostSide<'_>, event: &mut mod_api::PlayerTickPostEvent) {
        if let HostSide::Server(host) = host
            && !self.armor_set_effects_disabled.load(Ordering::Relaxed)
        {
            survival_armor::refresh_bonus(host, event.player);
        }
    }


    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        sizes::register_attributes(registrar);
        whip::register(registrar);
        wild_horse::sprint_stars::register(registrar);
        insects::register(registrar);
        crawlers::register(registrar);
        crab::register(registrar);
        fish::register(registrar);
        scorpion::register(registrar);
        pet_scorpion::register(registrar);
        bunny::register(registrar);
        filch::register(registrar);
        crocodile::register(registrar);
        komodo::register(registrar);
        raccoon::register(registrar);
        fox::register(registrar);
        wraith::register(registrar);
        goat::register(registrar);
        silver::register(registrar);
        silver_bow::register(registrar);
        scorpion_weapons::register(registrar, self.weapon_effects_disabled.clone());
        turtle::register(registrar);
        big_cat::register(registrar);
        night_wolf::register(registrar);
        manticore::register(registrar);
        wyvern::register(registrar);
        wyvern_staff::register(registrar);
        animal_amulet::register(registrar);
        stone_golem::register(registrar);
        ent::register(registrar);
        kitty::register(registrar);
        horse_mob::register(registrar);
        wild_horse::register(registrar);
        snake::register(registrar);
        ogre::register(registrar);
        mole::register(registrar);
        bear::register(registrar);
        bear_chest::register(registrar);
        rat::register_hell_rat(registrar);
        fish_eggs::register(registrar);
        fish_net::register(registrar);
        registrar.declare_spawn_placement("duck", SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("minecraft:animals_spawnable_on".into()),
            light: SpawnLight::Bright,
            biome_tag: Some("mocreatures_horizon:duck_habitats".into()),
        }).expect("register duck placement");
        for (name, ..) in mouse::VARIANTS {
            registrar.declare_spawn_placement(name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: Some("mocreatures_horizon:mouse_spawnable_on".into()),
                light: SpawnLight::Bright,
                biome_tag: Some(format!("mocreatures_horizon:{name}_habitats").into()),
            }).expect("register mouse placement");
        }
        for (name, ..) in rat::VARIANTS {
            registrar.declare_spawn_placement(name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: None,
                light: SpawnLight::Dark,
                biome_tag: Some(format!("mocreatures_horizon:{name}_habitats").into()),
            }).expect("register rat placement");
        }
        let egg = registrar.item_key(eggs::EGG);
        registrar.item_part(egg, eggs::Egg);
        for name in ["deer_doe", "deer_stag"] {
            let kind = format!("mocreatures_horizon:{name}");
            #[cfg(not(target_arch = "wasm32"))]
            registrar.entity_part(&kind, deer::DeerGoals);
            registrar.declare_spawn_placement(name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: Some("minecraft:animals_spawnable_on".into()),
                light: SpawnLight::Bright,
                biome_tag: Some("mocreatures_horizon:deer_habitat".into()),
            }).expect("register deer placement");
        }
        for (name, habitat) in [
            ("boar", "mocreatures_horizon:boar_habitats"),
            ("bear_brown", "mocreatures_horizon:brown_bear_habitats"),
            ("bear_black", "mocreatures_horizon:black_bear_habitats"),
        ] {
            registrar.declare_spawn_placement(name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: Some("minecraft:animals_spawnable_on".into()),
                light: SpawnLight::Bright,
                biome_tag: Some(habitat.into()),
            }).expect("register ground animal placement");
        }
        registrar.declare_spawn_placement("turkey", SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("minecraft:animals_spawnable_on".into()),
            light: SpawnLight::Bright,
            biome_tag: Some(turkey::HABITAT.into()),
        }).expect("register turkey placement");
        for (name, _, _) in ostrich::VARIANTS {
            registrar.declare_spawn_placement(name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: Some("mocreatures_horizon:ostrich_spawnable_on".into()),
                light: SpawnLight::Bright,
                biome_tag: Some(ostrich::HABITAT.into()),
            }).expect("register ostrich placement");
        }
        for (name, _, _) in elephant::VARIANTS {
            registrar.declare_spawn_placement(name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: Some("mocreatures_horizon:elephant_spawnable_on".into()),
                light: SpawnLight::Bright,
                biome_tag: Some(format!("mocreatures_horizon:{name}_habitats").into()),
            }).expect("register elephant or mammoth placement");
        }
        for (name, _, _, _) in BIRDS {
            registrar.declare_spawn_placement(
                name,
                SpawnPlacementRule {
                    placement: SpawnPlacementType::OnGround,
                    heightmap: Heightmap::MotionBlockingNoLeaves,
                    spawnable_on: Some("minecraft:animals_spawnable_on".into()),
                    light: SpawnLight::Bright,
                    biome_tag: Some("mocreatures_horizon:bird_habitats".into()),
                },
            ).expect("register woodland bird placement");
        }
    }

    fn player_changed_dimension(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerChangedDimensionEvent<'_>) {
        wyvern_staff::changed(host, event);
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if scorpion::find(event.kind).is_some() { scorpion::join(host, event.entity); }
        if pet_scorpion::index(event.kind).is_some() { pet_scorpion::join(host, event.entity); }
        if bunny::variant(event.kind).is_some() { bunny::join(host, event.entity); }
        if filch::find(event.kind).is_some() { filch::join(host, event.entity, event.loaded_from_disk); }
        if event.kind == crocodile::ID { crocodile::join(host, event.entity); }
        if event.kind == komodo::ID { komodo::join(host, event.entity); }
        if event.kind == turtle::ID { turtle::join(host, event.entity); }
        if let Some(cat) = big_cat::kind(event.kind) { big_cat::join(host, event.entity, cat); }
        if let Some(breed) = wild_horse::kind(event.kind) { wild_horse::join(host, event.entity, breed); }
        if horse_mob::kind(event.kind).is_some() { horse_mob::join(host, event.entity); }
        if kitty::kitty(event.kind) { kitty::join(host,event.entity); }
        if ent::is_ent(event.kind) { ent::join(host,event.entity); }
        if stone_golem::is_golem(event.kind) { stone_golem::join(host,event.entity,event.kind==stone_golem::BIG); }
        if let Some(form) = wyvern::kind(event.kind) { wyvern::join(host, event.entity, form); }
        if let Some((_, pet)) = manticore::kind(event.kind) { manticore::join(host, event.entity, pet); }
        if let Some(wolf) = night_wolf::kind(event.kind) { night_wolf::join(host, event.entity, wolf, event.loaded_from_disk); }
        if let Some(snake) = snake::find(event.kind) { snake::join(host, event.entity, snake); }
        if ogre::kind(event.kind).is_some() { ogre::join(host, event.entity); }
        if event.kind == mole::ID { mole::join(host, event.entity); }
        if event.kind == raccoon::ID || fox::is_fox(event.kind) { woodland::join(host, event.entity, event.loaded_from_disk); }
        insects::join(host, event.entity, event.kind);
        crawlers::join(host, event.entity, event.kind);
        if event.kind == wraith::WRAITH && !event.loaded_from_disk
            && wraith::try_spawn_scratch(host, event.entity)
        {
            return Flow::Cancel;
        }
        if wraith::is_wraith(event.kind) { wraith::join(host, event.entity); }
        if goat::sex(event.kind).is_some() { goat::join(host, event.entity, event.loaded_from_disk); }
        if event.kind == silver::ID { silver::join(host, event.entity); }
        if bear::supported(event.kind) { bear::join(host, event.entity, event.kind, event.loaded_from_disk); }
        if mouse::is_mouse(event.kind) {
            mouse::register_goals(host, event.entity);
        } else if rat::is_rat(event.kind) || event.kind == rat::HELL_RAT {
            rat::register_goals(host, event.entity);
        } else if fish::is_fish(event.kind) {
            fish::join(host, event.entity, event.kind);
        } else if crab::is_crab(event.kind) {
            crab::join(host, event.entity);
        } else if event.kind == duck::ID {
            duck::register_goals(host, event.entity);
        } else if event.kind == boar::ID {
            boar::register_goals(host, event.entity);
        } else if ostrich::is_ostrich(event.kind) {
            ostrich::register_goals(host, event.entity);
        } else if elephant::is_elephant(event.kind) {
            elephant::join(host, event.entity, event.kind, event.loaded_from_disk);
        }
        Flow::Continue
    }

    fn entity_leave_level(&self, _host: &mut dyn ServerHost, event: &mut EntityLeaveLevelEvent<'_>) {
        if event.kind == turtle::ID { turtle::leave(event.entity); }
        if night_wolf::kind(event.kind).is_some() { night_wolf::leave(event.entity); }
        if event.kind == stone_golem::BIG { stone_golem::leave(event.entity); }
        if ent::is_ent(event.kind) { ent::leave(event.entity); }
        if event.kind == "minecraft:player" || kitty::kitty(event.kind) || event.kind == turtle::ID || bunny::variant(event.kind).is_some() || snake::find(event.kind).is_some() {
            carried_pet::leave(event.entity);
        }
    }

    fn living_change_target(
        &self,
        host: &dyn Host,
        event: &mut LivingChangeTargetEvent<'_>,
    ) -> Flow {
        scorpion::target(host, event);
        insects::restrict_target(host, event);
        rat::restrict_target(host, event);
        snake::restrict_target(host, event);
        ogre::restrict_target(host, event);
        boar::restrict_target(host, event);
        ostrich::restrict_target(host, event);
        elephant::restrict_target(host, event);
        Flow::Continue
    }

    fn play_sound(&self, _: &dyn mod_api::LoopContext, event: &mut mod_api::PlaySoundEvent<'_>) {
        if !event.starting { return; }
        let Some(sound) = event.sound.as_mut() else { return; };
        match sound.identifier.as_str() {
            "mocreatures_horizon:entity.elephant.ambient" => {
                // Mob::voice has no emitter here. Adult and calf pitches do
                // not overlap (0.8–1.2 and 1.3–1.7 on stock Horizon).
                if event.original.pitch >= 1.3 {
                    sound.identifier = "mocreatures_horizon:entity.elephant.ambient_baby".into();
                }
            }
            "mocreatures_horizon:entity.elephant.ambient_baby"
            | "mocreatures_horizon:entity.elephant.hurt"
            | "mocreatures_horizon:entity.elephant.death"
            | "mocreatures_horizon:entity.snake.ambient"
            | "mocreatures_horizon:entity.snake.hurt"
            | "mocreatures_horizon:entity.snake.death"
            | "mocreatures_horizon:entity.generic.armor_off"
            | "mocreatures_horizon:entity.generic.clang"
            | "mocreatures_horizon:entity.generic.eat"
            | "mocreatures_horizon:entity.generic.roping" => {}
            _ => return,
        }
        sound.source = mod_api::SoundSource::Neutral;
    }

    fn block_tool_modification(&self, host: &dyn Host, event: &mut mod_api::BlockToolModificationEvent<'_>) -> Flow {
        silver::modify_ground(host, event);
        Flow::Continue
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut mod_api::AttackEntityEvent<'_>) -> Flow {
        if event.kind == "minecraft:player"
            && !self.weapon_effects_disabled.load(Ordering::Relaxed)
            && let Ok(mut swings) = self.scorpion_pvp_swings.lock()
        {
            // A failed hit must not lend its weapon to a later attacker.
            swings.remove(&event.entity);
            if let Some(attacker) = host.players().acting_player()
                && let Some(living) = host.living(attacker.entity())
                && let Some(stack) = living.equipment(host, mod_api::EquipmentSlot::MainHand)
                && let Some(hit) = scorpion_weapons::sting(host, &stack)
            {
                swings.insert(event.entity, (attacker.entity().id() as i32, hit));
            }
        }

        Flow::Continue
    }

    fn living_incoming_damage(&self, level: &mut dyn LevelRandomHost, event: &mut mod_api::LivingIncomingDamageEvent<'_>) -> Flow {
        night_wolf::incoming(level,event);
        stone_golem::incoming(level,event);
        ent::incoming(level,event);
        turtle::damage(level, event)
    }

    fn living_damage_post(&self, _host: &mut dyn LevelRandomHost, event: &mut LivingDamagePostEvent<'_>) {
        if event.kind == "minecraft:player"
            && matches!(event.source.damage_type, "minecraft:player_attack" | "player_attack")
            && event.container.new_damage() > 0.0
            && let Ok(mut swings) = self.scorpion_pvp_swings.lock()
            && let Some((attacker, hit)) = swings.remove(&event.entity)
            && (event.source.causing == 0 || event.source.causing == attacker)
            && let Ok(mut hits) = self.scorpion_pvp_hits.lock()
        {
            hits.push((event.entity as u32, hit));
        }

        if let Some(hit) = scorpion::melee_hit(event) && let Ok(mut pending) = self.pending_stings.lock() {
            pending.push(hit);
        }
        if filch::find(event.kind).is_some() && event.container.new_damage() > 0.0
            && let Ok(id) = u32::try_from(event.entity) && let Ok(mut pending) = self.pending_filch_drops.lock() {
            pending.push(id);
        }
    }

    fn entity_invulnerability_check(&self, _host: LevelSide<'_>, event: &mut EntityInvulnerabilityCheckEvent<'_>) {
        horse_mob::invulnerability(event);
        wild_horse::invulnerability(event);
        turtle::invulnerability(event);
        night_wolf::invulnerability(event);
        manticore::invulnerability(event);
        stone_golem::invulnerability(event);
        snake::invulnerability(event);
        ogre::invulnerability(event);
        scorpion::invulnerability(event);
        bunny::invulnerability(event);
        rat::hell_rat_invulnerability(event);
        wraith::invulnerability(event);
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if stone_golem::begin_collapse(host,event) { return Flow::Cancel; }
        scorpion::death(host, event);
        horse_mob::death(host, event);
        wild_horse::death(host, event);
        wyvern_life::death(host, event);
        big_cat::death(host, event);
        if !event.cancelled && elephant::is_elephant(event.kind) && let Some(body) = host.entity(event.entity) {
            let _ = mod_api::HostTransaction::transaction(host, |host, _| {
                bear_chest::release_chest(host, body)?;
                elephant::release_gear(host, body)
            });
        }
        if !event.cancelled && (event.kind == komodo::ID || wyvern::kind(event.kind).is_some() || wild_horse::kind(event.kind).is_some() || bear::supported(event.kind) || big_cat::kind(event.kind).is_some() || manticore::is_pet(event.kind)) {
            ride::drop_saddle(host, event.entity);
        }
        if !event.cancelled && (wyvern::kind(event.kind).is_some() || wild_horse::kind(event.kind).is_some_and(wild_horse::Breed::bags) || bear::supported(event.kind) || big_cat::kind(event.kind).is_some() || manticore::is_pet(event.kind)) {
            bear_chest::death(host, event.entity);
        }
        if !event.cancelled && filch::find(event.kind).is_some() { filch::drop_cargo(host, event.entity); }
        Flow::Continue
    }

    fn entity_interact(
        &self,
        mut host: HostSide<'_>,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.kind == "minecraft:villager"
            && let HostSide::Server(server) = &mut host
            && let Some(villager) = server.entity(event.entity as u32)
        {
            villager_trades::populate(*server, villager);
        }

        if let Some(stack) = event.stack {
            let item = match &host {
                HostSide::Server(host) => stack.item().id(&**host),
                HostSide::Client(host) => stack.item().id(&**host),
            };
            if insects::rejects_template_item(event.kind, &item) || crawlers::rejects_template_item(event.kind, &item)
                || ((crab::is_crab(event.kind) || fish::is_fish(event.kind)) && matches!(item.as_str(), "minecraft:bone" | "minecraft:wolf_armor")) {
                return Some(InteractionResult::Consume);
            }
        }
        if mouse::is_mouse(event.kind) {
            return Some(InteractionResult::Consume);
        }
        if let Some(result) = pet_scrolls::interact(&mut host, event) { return Some(result); }
        if let Some(result) = animal_amulet::capture(&mut host, event) { return Some(result); }
        if let Some(result) = fish_net::capture(&mut host, event) {
            return Some(result);
        }
        if event.kind == komodo::ID { return komodo::interact(&mut host, event); }
        if event.kind == turtle::ID { return turtle::interact(&mut host, event); }
        if let Some(cat) = big_cat::kind(event.kind) { return big_cat::interact(&mut host, event, cat); }
        if let Some(breed) = wild_horse::kind(event.kind) { return wild_horse::interact(&mut host, event, breed); }
        if let Some(form) = wyvern::kind(event.kind) { return wyvern::interact(&mut host, event, form); }
        if manticore::is_pet(event.kind) { return manticore::interact(&mut host, event); }
        if kitty::kitty(event.kind) || kitty::furniture(event.kind).is_some() { return kitty::interact(&mut host,event); }
        if snake::find(event.kind).is_some() { return snake::interact(&mut host, event); }
        if event.kind == mole::ID && let Some(stack) = event.stack {
            let item = match &host {
                HostSide::Client(host) => stack.item().id(&**host),
                HostSide::Server(host) => stack.item().id(&**host),
            };
            if matches!(item.as_str(), "minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears") {
                return Some(InteractionResult::Consume);
            }
        }
        if event.kind == raccoon::ID || fox::is_fox(event.kind) { return woodland::interact(host, event, fox::is_fox(event.kind)); }
        if let Some(male) = goat::sex(event.kind) { return goat::interact(host, event, male); }
        if bear::supported(event.kind) {
            return bear_chest::interact(&mut host, event).or_else(|| bear::interact(&mut host, event, event.kind));
        }
        if filch::find(event.kind).is_some() || event.kind == crocodile::ID { return Some(InteractionResult::Consume); }
        if bunny::variant(event.kind).is_some() { return bunny::interact(host, event); }
        if pet_scorpion::index(event.kind).is_some() {
            return pet_scorpion::interact(&mut host, event);
        }
        if let Some(result) = dolphin::interact(&mut host, event) {
            return Some(result);
        }
        if let Some(result) = rays::mount(&mut host, event) {
            return Some(result);
        }
        if event.kind == fish_eggs::INCUBATING {
            return fish_eggs::retrieve(host, event);
        }
        if event.kind == duck::ID {
            return duck::interact(host, event);
        }
        if event.kind == boar::ID {
            return boar::handle_interact(host, event);
        }
        if event.kind == "mocreatures_horizon:ostrich_female" && event.stack.is_some_and(|stack| {
            match &host {
                HostSide::Server(side) => stack.item().id(&**side) == "minecraft:melon_seeds",
                HostSide::Client(side) => stack.item().id(&**side) == "minecraft:melon_seeds",
            }
        }) {
            return eggs::feed(host, event);
        }
        if ostrich::is_ostrich(event.kind) {
            if let Some(result) = ride::interact(&mut host, event) {
                return Some(result);
            }
            return ostrich::interact(host, event);
        }
        if elephant::is_elephant(event.kind) {
            return elephant::interact(host, event);
        }
        if event.kind == turkey::ID {
            return turkey::interact(host, event);
        }
        if matches!(event.kind, "mocreatures_horizon:deer_doe" | "mocreatures_horizon:deer_stag") {
            return Some(InteractionResult::Consume);
        }
        if !matches!(event.kind, "mocreatures_horizon:bear_brown" | "mocreatures_horizon:bear_black") {
            return None;
        }
        let using_bone = event.stack.is_some_and(|stack| {
            let item = match host {
                HostSide::Server(host) => stack.item().id(&*host),
                HostSide::Client(host) => stack.item().id(&*host),
            };
            item == "minecraft:bone"
        });
        using_bone.then_some(InteractionResult::Consume)
    }

    fn custom_click_action(&self, host: &mut dyn ServerHost, event: &mut mod_api::CustomClickActionEvent<'_>) -> Flow {
        pet_scrolls::submit(host, event)
    }

    fn potential_spawns(&self, host: &dyn Host, event: &mut PotentialSpawnsEvent<'_>) -> Flow {
        fish::potential_spawns(host, event);
        let multiplier = natural_spawn_multiplier();
        if multiplier != 1 {
            for entry in event.entries.iter_mut() {
                entry.weight = natural_spawn_weight(&entry.entity, entry.weight, multiplier);
            }
        }
        Flow::Continue
    }

    fn mob_spawn_placement_check(&self, host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
        wyvern::placement(host, event);
        horse_mob::placement(event);
        wild_horse::placement(host, event);
        fish::placement(host, event);
        night_wolf::placement(host, event);
        snake::placement(host, event);
        ogre::placement(host, event);
        scorpion::placement(host, event);
    }

    fn mob_spawn_position_check(&self, host: &dyn Host, event: &mut MobSpawnPositionCheckEvent<'_>) {
        fish::position_check(host, event);
    }

    fn mob_despawn(&self, host: &dyn Host, event: &mut mod_api::MobDespawnEvent<'_>) {
        fish::despawn(host, event);
    }

    fn block_grow_feature(&self, level: &mut dyn LevelRandomHost, event: &mut mod_api::BlockGrowFeatureEvent<'_>) -> Flow {
        wyvern_lair::grow_sapling(level, event);
        Flow::Continue
    }

    fn player_name_entity(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerNameEntityEvent<'_>) {
        fish::named(host, event.entity_id);
    }

    fn finalize_spawn(&self, _host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        fish::finalize(event);
        elephant::finalize(event);
        if rat::is_rat(event.kind) || event.kind == rat::HELL_RAT || event.kind == silver::ID
            || wraith::is_wraith(event.kind) || scorpion::find(event.kind).is_some() || ogre::kind(event.kind).is_some() || night_wolf::kind(event.kind).is_some() || manticore::kind(event.kind).is_some_and(|(_, pet)| !pet) || stone_golem::is_golem(event.kind) || ent::is_ent(event.kind) || horse_mob::kind(event.kind).is_some()
        {
            // Skip the zombie template's equipment, jockey and baby rolls.
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn entity_size(&self, host: &dyn Host, event: &mut mod_api::EntitySizeEvent<'_>) {
        kitty::size(host,event);
        if let Some(kind) = event.entity.kind(host) {
            let kind = kind.id(host);
            if let Some(breed) = wild_horse::kind(&kind) {
                wild_horse::size(host, event, breed);
            } else if let Some(form) = wyvern::kind(&kind) {
                wyvern::size(host, event, form);
            } else if ent::is_ent(&kind) {
                *event.size = [ent::WIDTH, ent::HEIGHT, ent::HEIGHT * 0.73];
            } else if horse_mob::kind(&kind).is_some() {
                *event.size = [horse_mob::WIDTH, horse_mob::HEIGHT, horse_mob::HEIGHT * 0.82];
            }
        }
    }

    fn entity_tick_listened(&self, _host: &mut dyn ServerHost, event: &mut EntityTickListenedEvent) {
        event.listened = true;
    }

    fn entity_tick_pre(&self, host: &mut dyn ServerHost, event: &mut EntityTickPreEvent<'_>) -> Flow {
        if let Some(ogre) = ogre::kind(event.kind) && ogre::tick(host, event.entity, ogre) { return Flow::Cancel; }
        if let Some(snake) = snake::find(event.kind) {
            if host.entity(event.entity).is_some_and(|entity| carried_pet::tick(host, entity)) {
                return Flow::Cancel;
            }
            snake::tick(host, event.entity, snake);
            climbing::before_tick(host, event.entity);
        }
        if event.kind == turtle::ID && turtle::tick(host, event.entity) { return Flow::Cancel; }
        if big_cat::kind(event.kind).is_some() { big_cat::tick(host, event.entity); }
        if elephant::is_elephant(event.kind) { elephant::tick(host, event.entity); }
        if kitty::kitty(event.kind) && let Some(body)=host.entity(event.entity) && kitty::tick(host,body) { return Flow::Cancel; }
        if let Some(breed) = wild_horse::kind(event.kind) { wild_horse::tick(host, event.entity, breed); }
        if let Some(horse) = horse_mob::kind(event.kind) { horse_mob::tick(host, horse, event.entity); }
        if ent::is_ent(event.kind) { ent::tick(host,event.entity,event.kind); }
        if stone_golem::is_golem(event.kind) { stone_golem::tick(host,event.entity,event.kind==stone_golem::BIG); }
        if wyvern::kind(event.kind).is_some() { wyvern::tick(host, event.entity); }
        if let Some((row, pet)) = manticore::kind(event.kind) { manticore::tick(host, event.entity, row, pet); }
        if let Some(wolf) = night_wolf::kind(event.kind) { night_wolf::tick(host, event.entity, wolf); }
        if event.kind == mole::ID && mole::tick(host, event.entity) { return Flow::Cancel; }
        if rat::is_rat(event.kind) || event.kind == silver::ID || scorpion::find(event.kind).is_some() {
            rat::before_tick(host, event.entity);
        }
        insects::before_tick(host, event.entity, event.kind);
        crawlers::before_tick(host, event.entity, event.kind);
        if crab::is_crab(event.kind) { crab::before_tick(host, event.entity); }
        fish::tick(host, event.entity, event.kind);
        if bunny::variant(event.kind).is_some() { bunny::tick(host, event.entity); }
        if filch::find(event.kind).is_some() { filch::tick(host, event.entity); }
        if event.kind == crocodile::ID { crocodile::tick(host, event.entity); }
        if event.kind == komodo::ID { komodo::tick(host, event.entity); }
        if event.kind == raccoon::ID || fox::is_fox(event.kind) { woodland::tick(host, event.entity, event.kind); }
        if event.kind == rat::HELL_RAT { rat::hell_rat_tick(host, event.entity); }
        if wraith::is_wraith(event.kind) { wraith::tick(host, event.entity, event.kind); }
        if let Some(male) = goat::sex(event.kind) { goat::tick(host, event.entity, male); }
        if bear::supported(event.kind) { bear::tick(host, event.entity, event.kind); }
        if scorpion::find(event.kind).is_some() { scorpion::tick(host, event.entity); }
        if mouse::is_mouse(event.kind) || rat::is_rat(event.kind) || scorpion::family(event.kind).is_some() {
            climbing::before_tick(host, event.entity);
        }
        Flow::Continue
    }

    fn entity_tick_post(&self, host: &mut dyn ServerHost, event: &mut EntityTickPostEvent<'_>) {
        if ostrich::is_ostrich(event.kind) && let Some(body) = host.entity(event.entity) {
            ostrich::keep_hidden(host, body);
        }
        if ogre::kind(event.kind) == Some(ogre::Ogre::Green) && let Some(entity) = host.entity(event.entity) {
            rat::extinguish_sun_ignition(host, entity);
        }
        if rat::is_rat(event.kind) || event.kind == silver::ID {
            rat::tick(host, event.entity);
        } else if scorpion::find(event.kind).is_some() && let Some(entity) = host.entity(event.entity) {
            rat::extinguish_sun_ignition(host, entity);
        }
    }

    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut mod_api::ExplosionDetonateEvent<'_>) {
        ogre::filter_smash(host, event);
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            if let Ok(mut swings) = self.scorpion_pvp_swings.lock() {
                swings.clear();
            }
            let player_hits = self.scorpion_pvp_hits.lock().map(|mut hits| std::mem::take(&mut *hits)).unwrap_or_default();
            for (target, hit) in player_hits {
                scorpion_weapons::apply(host, target, hit);
            }

            let hits = self.pending_stings.lock().map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default();
            for (source, target) in hits {
                scorpion::sting(host, source, target);
                komodo::venom(host, source, target);
                snake::bite(host, source, target);
                rat::burn_from_hell_rat_bite(host, source, target);
                night_wolf::burn(host, source, target);
                manticore::sting(host, source, target);
                wyvern::sting(host, source, target);
            }
            let carried = self.pending_filch_drops.lock().map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default();
            for id in carried { filch::drop_cargo(host, id); }
            fish_eggs::tick(host, event.level);
            stone_golem::finish_collapse(host,event.level);
            duck::tick(host, event.level);
            turtle::breed(host, event.level);
            big_cat::breed(host, event.level);
            goat::breed(host, event.level);
            bear_chest::refresh_menus(host);
            ogre::flush(host);
            bunny::breeding_tick(host, event.level);
            eggs::tick(host, event.level);
            ride::tick(host);
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        bear_chest::clicked(host, event);
    }

    fn menu_closed(&self, _: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
        bear_chest::closed(event);
    }

    fn player_input(&self, host: &mut dyn ServerHost, event: &mut PlayerInputEvent<'_>) {
        dolphin::input(host, event);
        pet_scorpion::input(host, event);
        carried_pet::input(host, event);
        rays::input(host, event);
        ride::input(host, event);
    }

    fn client_tick_post(&self, host: &mut dyn mod_api::ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        elephant::update_client(host);
        ostrich::update_client(host);
        snake::update_client(host);
    }

    fn render_living_post(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLivingPostEvent<'_>) {
        if elephant::is_elephant(event.entity.kind) { elephant::render_gear(event); }
        if filch::find(event.entity.kind).is_some() {
            filch::render_cargo(host, event);
        }
    }

    fn register_particle_providers(
        &self,
        _: &RegistrationContext,
        event: &mut mod_api::RegisterParticleProvidersEvent<'_>,
    ) {
        wild_horse::sprint_stars::register_providers(event.providers);
    }

    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {

        event.renderers.register("mocreatures_horizon:duck".into(), Arc::new(sizes::SizedRenderer::new(duck::Duck, "duck")));
        for &(name, insect) in insects::TYPES {
            event.renderers.register(format!("mocreatures_horizon:{name}").into(), Arc::new(insect));
        }
        for &(name, crawler) in crawlers::TYPES {
            event.renderers.register(format!("mocreatures_horizon:{name}").into(), Arc::new(crawler));
        }
        event.renderers.register(fish_eggs::INCUBATING.into(), Arc::new(fish_eggs::FishEggRenderer));
        event.renderers.register(pet_scorpion::EGG.into(), Arc::new(eggs::IncubatingEggRenderer));
        for (&pet, &profile) in pet_scorpion::PETS.iter().zip(scorpion::WILD) {
            event.renderers.register(format!("mocreatures_horizon:{pet}").into(), Arc::new(profile));
        }
        event.renderers.register(crocodile::ID.into(), Arc::new(crocodile::Crocodile));
        event.renderers.register(komodo::ID.into(), Arc::new(komodo::Komodo));
        event.renderers.register(turtle::ID.into(), Arc::new(turtle::Renderer));
        for breed in wild_horse::BREEDS {
            event.renderers.register(format!("mocreatures_horizon:{}", breed.path).into(), Arc::new(horse_mob::WildRenderer(breed)));
        }
        for horse in horse_mob::Horse::ALL {
            event.renderers.register(format!("mocreatures_horizon:{}", horse.path()).into(), Arc::new(horse_mob::Renderer(horse)));
        }
        for (coat,fur,patch) in kitty::COATS {
            event.renderers.register(format!("mocreatures_horizon:kitty_{coat}"), Arc::new(kitty::KittyRenderer(*fur,*patch)));
        }
        for (color,cushion) in kitty::BEDS {
            event.renderers.register(format!("mocreatures_horizon:placed_kitty_bed_{color}"),Arc::new(kitty::FurnitureRenderer(*cushion,false)));
        }
        event.renderers.register("mocreatures_horizon:placed_kitty_litter_box".into(),Arc::new(kitty::FurnitureRenderer(0xd3bc90,true)));
        event.renderers.register(ent::OAK.into(),Arc::new(ent::Renderer(false)));
        event.renderers.register(ent::BIRCH.into(),Arc::new(ent::Renderer(true)));
        event.renderers.register(stone_golem::BIG.into(), Arc::new(stone_golem::Renderer(true)));
        event.renderers.register(stone_golem::MINI.into(), Arc::new(stone_golem::Renderer(false)));
        event.renderers.register(wyvern::INCUBATING.into(), Arc::new(eggs::IncubatingEggRenderer));
        for form in wyvern::FORMS {
            event.renderers.register(format!("mocreatures_horizon:{}", form.name), Arc::new(wyvern::Renderer(form, false)));
            event.renderers.register(wyvern::ghost_id(form), Arc::new(wyvern::Renderer(form, true)));
        }
        event.renderers.register(manticore::INCUBATING.into(), Arc::new(eggs::IncubatingEggRenderer));
        for row in manticore::TYPES {
            event.renderers.register(format!("mocreatures_horizon:{}",row.wild).into(), Arc::new(manticore::Renderer(row,false)));
            event.renderers.register(format!("mocreatures_horizon:{}",row.pet).into(), Arc::new(manticore::Renderer(row,true)));
        }
        for wolf in night_wolf::WOLVES {
            event.renderers.register(format!("mocreatures_horizon:{}", wolf.name), Arc::new(night_wolf::Renderer(wolf)));
        }
        for cat in big_cat::CATS {
            event.renderers.register(format!("mocreatures_horizon:{}", cat.name).into(), Arc::new(big_cat::Renderer(cat, false)));
            event.renderers.register(big_cat::ghost_id(cat), Arc::new(big_cat::Renderer(cat, true)));
        }
        for variant in snake::VARIANTS {
            event.renderers.register(variant.id.into(), Arc::new(snake::Renderer::new(variant)));
        }
        event.renderers.register(snake::INCUBATING.into(), Arc::new(eggs::IncubatingEggRenderer));
        for variant in ogre::Ogre::ALL {
            event.renderers.register(variant.id().into(), Arc::new(ogre::Renderer(variant)));
        }
        event.renderers.register(mole::ID.into(), Arc::new(mole::Mole));
        event.renderers.register(raccoon::ID.into(), Arc::new(raccoon::Raccoon));
        event.renderers.register(fox::RED.into(), Arc::new(fox::Fox { snowy: false }));
        event.renderers.register(silver::ID.into(), Arc::new(silver::Skeleton));
        event.renderers.register(fox::SNOW.into(), Arc::new(fox::Fox { snowy: true }));
        for (name, male, fur) in goat::TYPES {
            event.renderers.register(format!("mocreatures_horizon:{name}").into(), Arc::new(goat::Goat { male, fur }));
        }
        event.renderers.register(wraith::WRAITH.into(), Arc::new(wraith::Wraith { flame: false, rare: false }));
        event.renderers.register(wraith::FLAME.into(), Arc::new(wraith::Wraith { flame: true, rare: false }));
        event.renderers.register(wraith::SCRATCH.into(), Arc::new(wraith::Wraith { flame: false, rare: true }));
        event.renderers.register(komodo::INCUBATING.into(), Arc::new(eggs::IncubatingEggRenderer));
        for &profile in filch::TYPES {
            event.renderers.register(format!("mocreatures_horizon:{}", profile.id).into(), Arc::new(profile));
        }
        for &profile in bunny::VARIANTS {
            event.renderers.register(format!("mocreatures_horizon:{}", profile.id).into(), Arc::new(profile));
        }
        for &profile in scorpion::WILD {
            event.renderers.register(format!("mocreatures_horizon:{}", profile.id).into(), Arc::new(profile));
        }
        for &(name, fish) in fish::TYPES {
            event.renderers.register(format!("mocreatures_horizon:{name}").into(), Arc::new(fish));
        }
        for &(name, crab) in crab::TYPES {
            event.renderers.register(format!("mocreatures_horizon:{name}").into(), Arc::new(crab));
        }
        for (name, fur, belly, skin) in mouse::VARIANTS {
            event.renderers.register(
                format!("mocreatures_horizon:{name}").into(),
                Arc::new(sizes::SizedRenderer::new(mouse::Rodent { fur, belly, skin, rat: false }, name)),
            );
        }
        event.renderers.register(rat::HELL_RAT.into(), Arc::new(sizes::SizedRenderer::new(
            mouse::Rodent { fur: 0x251f23, belly: 0x582521, skin: 0xaa3c24, rat: true },
            rat::HELL_RAT,
        )));
        for (name, fur, belly, skin) in rat::VARIANTS {
            event.renderers.register(
                format!("mocreatures_horizon:{name}").into(),
                Arc::new(sizes::SizedRenderer::new(mouse::Rodent { fur, belly, skin, rat: true }, name)),
            );
        }
        event.renderers.register(eggs::INCUBATING_EGG.into(), Arc::new(eggs::IncubatingEggRenderer));
        for (name, hide, shaggy) in elephant::VARIANTS {
            event.renderers.register(format!("mocreatures_horizon:{name}").into(), Arc::new(sizes::SizedRenderer::new(elephant::Elephant { hide, shaggy }, name)));
        }
        for (name, plumage, skin) in ostrich::VARIANTS {
            event.renderers.register(format!("mocreatures_horizon:{name}").into(), Arc::new(sizes::SizedRenderer::new(ostrich::Ostrich { plumage, skin }, name)));
        }
        event.renderers.register(boar::ID.into(), Arc::new(sizes::SizedRenderer::new(boar::Boar, boar::ID)));
        event.renderers.register(turkey::ID.into(), Arc::new(sizes::SizedRenderer::new(turkey::Turkey, turkey::ID)));
        event.renderers.register("mocreatures_horizon:deer_doe".into(), Arc::new(sizes::SizedRenderer::new(deer::Deer { antlers: false }, "deer_doe")));
        event.renderers.register("mocreatures_horizon:deer_stag".into(), Arc::new(sizes::SizedRenderer::new(deer::Deer { antlers: true }, "deer_stag")));
        event.renderers.register("mocreatures_horizon:bear_brown".into(), Arc::new(sizes::SizedRenderer::new(bear::Bear { coat: bear::Coat::Brown }, "bear_brown")));
        event.renderers.register("mocreatures_horizon:bear_black".into(), Arc::new(sizes::SizedRenderer::new(bear::Bear { coat: bear::Coat::Black }, "bear_black")));
        event.renderers.register(bear::PANDA.into(), Arc::new(bear::Bear { coat: bear::Coat::Panda }));
        event.renderers.register(bear::POLAR.into(), Arc::new(bear::Bear { coat: bear::Coat::Polar }));
        for (name, body, tail, chest) in BIRDS {
            event.renderers.register(
                format!("mocreatures_horizon:{name}").into(),
                Arc::new(sizes::SizedRenderer::new(Bird { body, tail, chest }, name)),
            );
        }
    }
}

struct Bird {
    body: u32,
    tail: u32,
    chest: u32,
}

fn color_box(draw: &mut dyn BlockEntityDrawContext, from: [f32; 3], to: [f32; 3], tint: u32) -> bool {
    let face = CubeFace::new("mocreatures_horizon:particle/feather").with_uv([0.0, 0.0, 16.0, 16.0]);
    draw.cube(from.map(|v| v * 16.0), to.map(|v| v * 16.0), [Some(face); 6], tint)
}

impl EntityRenderer for Bird {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()); };
        let blue = self.body;
        let dark_blue = self.tail;
        let white = self.chest;
        let black = 0x252c35;

        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        let scale = sizes::model_scale(living.scale, living.age_scale, sizes::PARROT_HEIGHT, 0.83);
        draw.scale([scale; 3]);
        if living.is_upside_down {
            draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.42, 0.0]);
        } else if living.death_time > 0.0 {
            let angle = (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0;
            draw.rotate_about([0.0, 0.0, 1.0], angle, [0.0, 0.29, 0.0]);
        }

        // The feet sit at 0, and the beak points south before the body turns.
        if !color_box(draw, [-0.14, 0.13, -0.19], [0.14, 0.54, 0.15], blue) {
            draw.pop();
            return Err("Missing woodland bird feather sprite".into());
        }
        color_box(draw, [-0.11, 0.17, 0.11], [0.11, 0.46, 0.20], white);
        color_box(draw, [-0.087, 0.14, -0.43], [0.087, 0.23, -0.17], dark_blue);
        for side in [-1.0, 1.0] {
            draw.push();
            draw.translate([side * 0.14, 0.0, 0.0]);
            color_box(draw, [-0.035, 0.22, -0.25], [0.035, 0.49, 0.065], dark_blue);
            color_box(draw, [-0.038, 0.27, -0.195], [0.038, 0.34, -0.12], white);
            draw.pop();

            draw.push();
            draw.translate([side * 0.068, 0.0, 0.0]);
            let stride = (living.walk_animation_pos * 0.6662).cos()
                * living.walk_animation_speed * side * 35.0;
            draw.rotate_about([1.0, 0.0, 0.0], stride, [0.0, 0.14, 0.04]);
            color_box(draw, [-0.019, 0.0, 0.02], [0.019, 0.15, 0.07], black);
            color_box(draw, [-0.032, 0.0, 0.05], [0.032, 0.025, 0.13], black);
            draw.pop();
        }

        let neck = [0.0, 0.49, 0.10];
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, neck);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot, neck);
        color_box(draw, [-0.108, 0.45, 0.00], [0.108, 0.71, 0.22], blue);
        color_box(draw, [-0.075, 0.69, 0.015], [0.075, 0.83, 0.12], dark_blue);
        color_box(draw, [-0.090, 0.47, 0.19], [0.090, 0.61, 0.232], white);
        color_box(draw, [-0.036, 0.54, 0.226], [0.036, 0.592, 0.340], black);
        color_box(draw, [-0.112, 0.60, 0.147], [0.112, 0.644, 0.191], black);
        draw.pop();
        Ok(())
    }
}













fn natural_spawn_weight(entity: &str, weight: u32, multiplier: u32) -> u32 {
    if entity.starts_with("mocreatures_horizon:") {
        weight.saturating_mul(multiplier)
    } else {
        weight
    }
}

fn natural_spawn_multiplier() -> u32 {
    static WEIGHT: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *WEIGHT.get_or_init(|| {
        std::env::var("MOCREATURES_NATURAL_SPAWN_WEIGHT_MULTIPLIER")
            .ok()
            .and_then(|value| value.parse().ok())
            .filter(|factor| (1..=4).contains(factor))
            .unwrap_or(1)
    })
}
