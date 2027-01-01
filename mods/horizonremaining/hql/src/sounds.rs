//! The sounds of SkyBlock, which the player may silence one by one: those worth a switch of their
//! own, by category, and any other once it was heard.

use crate::ui::World;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The categories, in the order of the settings.
pub const GROUPS: [&str; 9] = ["hql.sound.foraging", "hql.sound.mining", "hql.sound.farming", "hql.sound.fishing", "hql.sound.combat", "hql.sound.mobs", "hql.sound.animals", "hql.sound.interface", "hql.sound.ambient"];
/// Each switch: its key, its category, and the sounds it is for, by how their names start; with a
/// `*` first, by how they end. The first one that fits a sound is its own.
pub const SOUNDS: [(&str, usize, &[&str]); 111] = [
    ("snd_phantom", 0, &["entity.phantom."]),
    ("snd_fusion", 0, &[FUSION]),
    ("snd_tree", 0, &["entity.creaking.death"]),
    ("snd_creaking", 0, &["entity.creaking.", "block.creaking_heart.", "block.eyeblossom.", "block.resin"]),
    ("snd_logs", 0, &["block.wood.", "block.stem.", "block.cherry_wood.", "block.bamboo_wood.", "block.nether_wood."]),
    ("snd_leaves", 0, &["block.grass.", "block.azalea_leaves.", "block.cherry_leaves.", "block.flowering_azalea."]),
    ("snd_plants", 0, &["block.moss", "block.vine.", "block.cave_vines.", "block.weeping_vines.", "block.big_dripleaf.", "block.small_dripleaf.", "block.spore_blossom.", "block.hanging_roots.", "block.roots.", "block.mangrove_roots.", "block.muddy_mangrove_roots.", "block.pink_petals.", "block.azalea.", "block.lily_pad.", "block.wet_grass.", "block.growing_plant."]),
    ("snd_axe", 0, &["item.axe."]),
    ("snd_bees", 0, &["entity.bee.", "block.beehive.", "block.honey_block.", "item.honeycomb."]),
    ("snd_shulker", 0, &["entity.shulker.", "entity.shulker_bullet."]),
    ("snd_animals", 0, &["entity.turtle.", "entity.axolotl.", "entity.parrot.", "entity.frog.", "entity.tadpole.", "entity.fox."]),
    ("snd_stone", 1, &["block.stone.", "block.deepslate", "block.polished_deepslate.", "block.tuff", "block.polished_tuff.", "block.basalt.", "block.netherrack.", "block.calcite.", "block.nether_bricks."]),
    ("snd_glass", 1, &["block.glass.", "block.amethyst_block.", "block.amethyst_cluster.", "block.large_amethyst_bud.", "block.medium_amethyst_bud.", "block.small_amethyst_bud."]),
    ("snd_wool", 1, &["block.wool."]),
    ("snd_metal", 1, &["block.metal.", "block.copper", "block.netherite_block.", "block.chain.", "block.lantern."]),
    ("snd_ores", 1, &["block.nether_ore.", "block.nether_gold_ore.", "block.ancient_debris.", "block.gilded_blackstone.", "block.lodestone."]),
    ("snd_earth", 1, &["block.sand.", "block.gravel.", "block.suspicious_", "block.mud", "block.packed_mud.", "block.rooted_dirt.", "block.soul_"]),
    ("snd_snow", 1, &["block.snow.", "block.powder_snow."]),
    ("snd_drips", 1, &["block.dripstone_block.", "block.pointed_dripstone."]),
    ("snd_sculk", 1, &["block.sculk"]),
    ("snd_brush", 1, &["item.brush.", "block.decorated_pot."]),
    ("snd_anvil", 1, &["block.anvil."]),
    ("snd_vacuum", 2, &[VACUUM]),
    ("snd_crops", 2, &["block.crop.", "item.crop.", "block.nether_wart.", "item.nether_wart.", "block.sweet_berry_bush.", "block.stem_"]),
    ("snd_pumpkin", 2, &["block.pumpkin.", "block.cake."]),
    ("snd_cane", 2, &["block.bamboo.", "block.bamboo_sapling.", "block.scaffolding."]),
    ("snd_fungus", 2, &["block.fungus.", "block.nylium.", "block.nether_sprouts.", "block.wart_block.", "block.shroomlight.", "block.chorus_flower."]),
    ("snd_hoe", 2, &["item.hoe.", "item.shovel.", "item.shears.", "item.bone_meal."]),
    ("snd_compost", 2, &["block.composter."]),
    ("snd_farm", 2, &["entity.cow.", "entity.mooshroom.", "entity.pig.", "entity.baby_pig.", "entity.sheep.", "entity.chicken.", "entity.rabbit.", "entity.egg."]),
    ("snd_bobber", 3, &["entity.fishing_bobber."]),
    ("snd_splash", 3, &["entity.player.splash", "entity.generic.splash", "entity.player.swim", "entity.generic.swim", "*.splash"]),
    ("snd_water", 3, &["block.water.", "ambient.underwater.", "block.bubble_column.", "block.sponge.", "block.wet_sponge."]),
    ("snd_lava", 3, &["block.lava."]),
    ("snd_fish", 3, &["entity.fish.", "entity.cod.", "entity.salmon.", "entity.tropical_fish.", "entity.puffer_fish."]),
    ("snd_squid", 3, &["entity.squid.", "entity.glow_squid."]),
    ("snd_dolphin", 3, &["entity.dolphin."]),
    ("snd_nautilus", 3, &["entity.nautilus.", "entity.baby_nautilus.", "entity.zombie_nautilus.", "item.nautilus_"]),
    ("snd_guardian", 3, &["entity.guardian.", "entity.elder_guardian."]),
    ("snd_trident", 3, &["item.trident."]),
    ("snd_bucket", 3, &["item.bucket.", "item.bottle."]),
    ("snd_teleport", 4, &["entity.enderman.teleport", "entity.ender_pearl.", "item.chorus_fruit."]),
    ("snd_shield", 4, &["entity.zombie_villager.cure", "entity.zombie_villager.converted"]),
    ("snd_growl", 4, &["entity.ender_dragon.growl"]),
    ("snd_skulls", 4, &["entity.wither.shoot"]),
    ("snd_fireball", 4, &["entity.blaze.shoot", "entity.ghast.shoot", "item.firecharge.", "entity.dragon_fireball."]),
    ("snd_hits", 4, &["entity.player.attack.", "item.mace."]),
    ("snd_hurt", 4, &["entity.player.hurt", "entity.generic.hurt", "entity.player.death"]),
    ("snd_arrow", 4, &["entity.arrow.", "item.crossbow."]),
    ("snd_explosion", 4, &["entity.generic.explode", "entity.tnt.", "entity.creeper."]),
    ("snd_firework", 4, &["entity.firework_rocket."]),
    ("snd_thunder", 4, &["entity.lightning_bolt."]),
    ("snd_fangs", 4, &["entity.evoker_fangs.", "entity.evoker.prepare", "entity.evoker.cast"]),
    ("snd_potions", 4, &["entity.splash_potion.", "entity.lingering_potion.", "entity.generic.drink", "entity.experience_bottle."]),
    ("snd_eat", 4, &["entity.generic.eat", "entity.player.burp", "item.honey_bottle."]),
    ("snd_fire", 4, &["block.fire.", "entity.generic.burn", "entity.generic.extinguish_fire", "item.flintandsteel."]),
    ("snd_fall", 4, &["entity.generic.small_fall", "entity.generic.big_fall", "entity.player.small_fall", "entity.player.big_fall"]),
    ("snd_block", 4, &["item.shield.", "enchant.thorns."]),
    ("snd_totem", 4, &["item.totem."]),
    ("snd_broken", 4, &["entity.item.break"]),
    ("snd_armor", 4, &["item.armor.", "item.elytra."]),
    ("snd_enderman", 5, &["entity.enderman.", "entity.endermite.", "entity.ender_eye."]),
    ("snd_undead", 5, &["entity.zombie.", "entity.zombie_villager.", "entity.zombie_horse.", "entity.skeleton.", "entity.skeleton_horse.", "entity.husk.", "entity.drowned.", "entity.stray.", "entity.bogged.", "entity.parched."]),
    ("snd_spiders", 5, &["entity.spider.", "entity.cave_spider.", "entity.silverfish."]),
    ("snd_wolf", 5, &["entity.wolf.", "item.wolf_armor."]),
    ("snd_nether", 5, &["entity.blaze.", "entity.ghast.", "entity.ghastling.", "entity.happy_ghast.", "entity.magma_cube.", "entity.piglin", "entity.zombified_piglin.", "entity.hoglin.", "entity.zoglin.", "entity.strider."]),
    ("snd_slime", 5, &["entity.slime.", "block.slime_block.", "entity.sulfur_cube.", "entity.small_sulfur_cube."]),
    ("snd_golem", 5, &["entity.iron_golem.", "entity.snow_golem.", "entity.copper_golem"]),
    ("snd_dragon", 5, &["entity.ender_dragon."]),
    ("snd_wither", 5, &["entity.wither.", "entity.wither_skeleton."]),
    ("snd_warden", 5, &["entity.warden."]),
    ("snd_breeze", 5, &["entity.breeze."]),
    ("snd_witch", 5, &["entity.witch."]),
    ("snd_illager", 5, &["entity.evoker.", "entity.illusioner.", "entity.pillager.", "entity.vindicator.", "entity.ravager.", "entity.vex.", "event.raid."]),
    ("snd_bats", 5, &["entity.bat."]),
    ("snd_monsters", 5, &["entity.hostile."]),
    ("snd_cat", 6, &["entity.cat.", "entity.ocelot."]),
    ("snd_horse", 6, &["entity.horse.", "entity.baby_horse.", "entity.donkey.", "entity.mule."]),
    ("snd_camel", 6, &["entity.camel", "entity.llama."]),
    ("snd_panda", 6, &["entity.panda.", "entity.polar_bear."]),
    ("snd_goat", 6, &["entity.goat.", "item.goat_horn."]),
    ("snd_sniffer", 6, &["entity.sniffer.", "block.sniffer_egg."]),
    ("snd_armadillo", 6, &["entity.armadillo."]),
    ("snd_allay", 6, &["entity.allay."]),
    ("snd_click", 7, &["ui.button.click"]),
    ("snd_pling", 7, &["block.note_block.pling"]),
    ("snd_notes", 7, &["block.note_block."]),
    ("snd_orbs", 7, &["entity.experience_orb."]),
    ("snd_level", 7, &["entity.player.levelup"]),
    ("snd_pickup", 7, &["entity.item.pickup"]),
    ("snd_toast", 7, &["ui.toast."]),
    ("snd_pages", 7, &["item.book.", "ui.", "block.chiseled_bookshelf."]),
    ("snd_chest", 7, &["block.chest.", "block.ender_chest.", "block.barrel.", "block.shulker_box."]),
    ("snd_villager", 7, &["entity.villager.", "entity.wandering_trader."]),
    ("snd_enchant", 7, &["block.enchantment_table.", "block.grindstone.", "block.smithing_table.", "block.brewing_stand."]),
    ("snd_beacon", 7, &["block.beacon.", "block.conduit."]),
    ("snd_bell", 7, &["block.bell."]),
    ("snd_portal", 7, &["block.portal.", "block.end_portal", "block.end_gateway.", "block.respawn_anchor.", "particle.soul_escape"]),
    ("snd_bundle", 7, &["item.bundle.", "item.dye.", "item.ink_sac.", "item.glow_ink_sac.", "item.spyglass.", "item.lodestone_compass."]),
    ("snd_music", 8, &["music.", "music_disc."]),
    ("snd_caves", 8, &["ambient.cave"]),
    ("snd_winds", 8, &["ambient."]),
    ("snd_rain", 8, &["weather."]),
    ("snd_steps", 8, &["*.step"]),
    ("snd_furnace", 8, &["block.furnace.", "block.blastfurnace.", "block.smoker.", "block.campfire.", "block.candle."]),
    ("snd_doors", 8, &["block.wooden_door.", "block.wooden_trapdoor.", "block.iron_door.", "block.iron_trapdoor.", "block.fence_gate.", "*door.open", "*door.close", "*gate.open", "*gate.close"]),
    ("snd_buttons", 8, &["block.lever.", "*.click_on", "*.click_off", "block.tripwire."]),
    ("snd_pistons", 8, &["block.piston.", "block.dispenser.", "block.comparator.", "block.redstone_torch.", "block.crafter.", "block.trial_spawner."]),
    ("snd_frames", 8, &["entity.item_frame.", "entity.glow_item_frame.", "entity.painting.", "entity.armor_stand.", "entity.leash_knot."]),
    ("snd_boats", 8, &["entity.boat.", "entity.minecart."]),
    ("snd_blocks", 8, &["*.break", "*.place", "*.hit", "*.fall"]),
];
/// The Fusion Machine's fireworks: those of a player are far less loud.
const FUSION: &str = "entity.firework_rocket";
/// The vacuum's sound in the Garden, a Wither's anywhere else.
const VACUUM: &str = "entity.wither.shoot";
static FARMS: AtomicBool = AtomicBool::new(false);
pub fn farms(yes: bool) {
    FARMS.store(yes, Relaxed);
}
const LOUD: f32 = 10.0;
/// The file of the others that are silenced, and how many are kept in mind.
const FILE: &str = "sounds.txt";
const MOST: usize = 80;

struct State {
    read: bool,
    /// The switches that are off.
    off: Vec<usize>,
    hushed: BTreeSet<&'static str>,
    /// Those heard since the game started, the last one first.
    heard: Vec<&'static str>,
}
static STATE: Mutex<State> = Mutex::new(State { read: false, off: Vec::new(), hushed: BTreeSet::new(), heard: Vec::new() });
/// Whether the player is on SkyBlock.
static LISTENS: AtomicBool = AtomicBool::new(false);
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}
/// A name kept for good: there are only so many sounds.
fn name(state: &State, id: &str) -> &'static str {
    let known = state.heard.iter().chain(&state.hushed).find(|n| **n == id);
    known.copied().unwrap_or_else(|| Box::leak(id.to_owned().into_boxed_str()))
}
/// The switch for the sound `id` played this loud.
pub fn switch(id: &str, volume: f32) -> Option<usize> {
    if id.starts_with(FUSION) && volume >= LOUD {
        return SOUNDS.iter().position(|s| s.2 == [FUSION]);
    }
    if id.starts_with(VACUUM) && FARMS.load(Relaxed) {
        return SOUNDS.iter().position(|s| s.2 == [VACUUM]);
    }
    let is = |rule: &&str| rule.strip_prefix('*').map_or_else(|| id.starts_with(*rule), |end| id.ends_with(end));
    SOUNDS.iter().position(|s| s.2 != [FUSION] && s.2 != [VACUUM] && s.2.iter().any(is))
}

/// What the switches say, at each tick; `on` when the player is on SkyBlock.
pub fn follow(world: &dyn World, on: bool, wanted: &dyn Fn(&str) -> bool) {
    LISTENS.store(on, Relaxed);
    if !on {
        return;
    }
    let mut state = state();
    load(&mut state, world);
    state.off = (0..SOUNDS.len()).filter(|n| !wanted(SOUNDS[*n].0)).collect();
}
fn load(state: &mut State, world: &dyn World) {
    if !std::mem::replace(&mut state.read, true) && let Some(text) = world.load(FILE) {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let id = name(state, line);
            state.hushed.insert(id);
        }
    }
}
/// A sound is about to be played: whether it is to be kept from the player. `own`: it comes from the
/// game or a mod, and has no place in the world.
pub fn mutes(id: &str, volume: f32, own: bool) -> bool {
    if !LISTENS.load(Relaxed) {
        return false;
    }
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    let mut state = state();
    if !own {
        match state.heard.iter().position(|n| *n == id) {
            Some(0) => {}
            Some(at) => state.heard[..=at].rotate_right(1),
            None => {
                let id = name(&state, id);
                state.heard.insert(0, id);
                state.heard.truncate(MOST);
            }
        }
    }
    // The alerts of HQL are plings too.
    if own && id.starts_with("block.note_block.") {
        return false;
    }
    state.hushed.contains(id) || switch(id, volume).is_some_and(|n| state.off.contains(&n))
}
/// Those silenced one by one, then the others heard, the last ones first.
pub fn list(world: &dyn World) -> Vec<&'static str> {
    let mut state = state();
    load(&mut state, world);
    let others = state.heard.iter().copied().filter(|id| !state.hushed.contains(id));
    state.hushed.iter().copied().chain(others).collect()
}
pub fn hushed(id: &str) -> bool {
    state().hushed.contains(id)
}
/// Silences a sound, or lets it be heard again.
pub fn turn(world: &dyn World, id: &'static str) {
    let mut state = state();
    load(&mut state, world);
    if !state.hushed.remove(id) {
        state.hushed.insert(id);
    }
    world.keep(FILE, &state.hushed.iter().copied().collect::<Vec<_>>().join("\n"));
}