//! Blocks with a behaviour: the altar, the plants, the goo and the stones that smoke.
use crate::util::*;
use mod_api::{
    self, BlockAnimateTickEvent, BlockKey, BlockPart, ClientHost, EntityInsideEvent, EntityWrite, InsideEffect, InteractionResult,
    LevelHost, LevelRandomHost, MayPlaceOnEvent, MayPlaceOnV2Event, RandomSource, Registrar, ServerHost, UseItemOnEvent,
    UseWithoutItemEvent, WorldgenHost,
};
use std::sync::OnceLock;

/// The plants, the tag of the ground they grow on, and whether they stack.
const PLANTS: [(&str, &str, bool); 8] = [
    ("chorus_grass", "chorus_grass_soil", false),
    ("void_mushroom", "void_mushroom_soil", false),
    ("shadow_reed", "shadow_reed_soil", true),
    ("frost_fern", "frost_fern_soil", false),
    ("amber_bloom", "amber_bloom_soil", false),
    ("cinder_grass", "cinder_grass_soil", false),
    ("dawn_grass", "dawn_plant_soil", false),
    ("dawn_tallgrass", "dawn_plant_soil", false),
];

struct Plant {
    soil: String,
    stacks_on: Option<BlockKey>,
}
#[mod_api::horizon_part]
impl BlockPart for Plant {
    fn may_place_on(&self, level: &dyn LevelHost, event: &mut MayPlaceOnEvent) -> Option<bool> {
        let ground = event.ground.block();
        Some(Some(ground) == self.stacks_on || level.block_in_tag(ground, &self.soil)?)
    }
    fn may_place_on_v2(&self, context: &dyn WorldgenHost, event: &mut MayPlaceOnV2Event) -> Option<bool> {
        let ground = event.ground.block();
        Some(Some(ground) == self.stacks_on || context.block_in_tag(ground, &self.soil)?)
    }
}

struct Goo;
#[mod_api::horizon_part]
impl BlockPart for Goo {
    fn entity_inside(&self, _: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        // The marsh's own creatures move freely in it.
        if event.kind != "papillon_end:void_creeper" {
            event.effects.run_after(InsideEffect::Freeze, EntityWrite::StuckIn([0.55, 0.4, 0.55]));
        }
    }
}

struct Altar;
impl Altar {
    fn hint(host: &mut dyn ServerHost, player: u128) {
        if let Some(player) = host.player(player) {
            say(host, player, "altar_hint", "dark_purple");
        }
    }
}
#[mod_api::horizon_part]
impl BlockPart for Altar {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let Some(key) = click.stack.filter(|s| is_item(host, s, "sanctuary_key")) else {
            return Some(InteractionResult::TryWithEmptyHand);
        };
        let level = player.level(host)?;
        let at = centre(click.pos);
        let near = level.entities_in(host, at.map(|v| v - 64.0), at.map(|v| v + 64.0)).unwrap_or_default();
        if near.iter().any(|e| e.is_alive(host) == Some(true) && e.kind(host).is_some_and(|k| k.id(host) == id("void_guardian"))) {
            say(host, player, "altar_busy", "red");
            return Some(InteractionResult::Success);
        }
        // The key is only spent once the Guardian is really there.
        if spawn(host, level, "void_guardian", add(at, [0.0, 2.0, 0.0])).is_none() {
            return Some(InteractionResult::Fail);
        }
        if player.has_infinite_materials(host) != Some(true)
            && let Some(living) = living_of(host, player)
        {
            let _ = living.set_hand_item(host, click.hand, key.clone().shrink(1));
        }
        level.strike_lightning(host, add(at, [0.0, 1.0, 0.0]), true);
        particles(host, level, "reverse_portal", add(at, [0.0, 2.0, 0.0]), 300, [2.0, 2.0, 2.0], 0.3);
        hostile_sound(host, level, "entity.wither.spawn", at, 3.0, 0.6);
        for near in players_near(host, level, at, 48.0) {
            say(host, near, "guardian_awakens", "dark_purple");
        }
        Some(InteractionResult::Success)
    }
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        Altar::hint(host, event.click.player);
        Some(InteractionResult::Success)
    }
}

/// The blocks that give off particles.
static SMOKING: OnceLock<[BlockKey; 4]> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    for (name, soil, stacks) in PLANTS {
        let key = registrar.block_key(&id(name));
        registrar.block_part(key, Plant { soil: id(soil), stacks_on: stacks.then_some(key) });
    }
    let [altar, goo, portal, stone] =
        ["builder_altar", "void_goo", "dawn_portal", "smoldering_stone"].map(|name| registrar.block_key(&id(name)));
    registrar.block_part(altar, Altar);
    registrar.block_part(goo, Goo);
    let _ = SMOKING.set([altar, goo, portal, stone]);
}

pub fn animate(host: &mut dyn ClientHost, event: &mut BlockAnimateTickEvent<'_>) {
    let Some([altar, goo, portal, stone]) = SMOKING.get() else { return };
    let block = event.state.block();
    let corner = event.pos.map(f64::from);
    let mut inside = |top: f64| [corner[0] + event.random.next_double(), corner[1] + top, corner[2] + event.random.next_double()];
    let above = inside(1.05);
    let chance = event.random.next_double();
    let mut add = |name: &str, at: V3, velocity: V3| {
        if let Some(options) = particle(name) {
            host.add_particle(&options, at, velocity);
        }
    };
    if block == *altar {
        add("portal", above, [0.0, 0.4, 0.0]);
    } else if block == *goo && chance < 0.1 {
        add("reverse_portal", above, [0.0, 0.03, 0.0]);
    } else if block == *portal {
        let at = [above[0], corner[1] + chance, above[2]];
        add(if chance < 0.5 { "end_rod" } else { "glow" }, at, [0.0, 0.02, 0.0]);
    } else if block == *stone {
        if chance < 0.12 {
            add("small_flame", above, [0.0, 0.01, 0.0]);
        } else if chance < 0.14 {
            add("lava", above, [0.0; 3]);
        }
    }
}
