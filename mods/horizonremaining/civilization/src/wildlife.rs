//! Wild populations use the engine's mob pathfinding, damage and save format.
mod behavior;
pub(crate) use behavior::death;
pub(crate) mod hunt;
mod model;
mod refuge;
use mod_api::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Species {
    Wolf,
    Hyena,
    Cat,
    Bear,
    Croc,
    Boar,
    Ox,
    Sheep,
    Deer,
}
use Species::*;
struct Population {
    species: Species,
    id: &'static str,
    max_health: f32,
    range: &'static str,
    group: [u32; 3], // weight, smallest and largest pack
}
const POPULATIONS: &[Population] = &[
    Population {
        species: Wolf,
        id: "civilization:dire_wolf",
        max_health: 20.,
        range: "forest birch_forest dark_forest plains sunflower_plains taiga snowy_taiga old_growth_spruce_taiga old_growth_pine_taiga windswept_forest grove snowy_plains",
        group: [7, 3, 5],
    },
    Population {
        species: Hyena,
        id: "civilization:hyena",
        max_health: 18.,
        range: "savanna savanna_plateau windswept_savanna badlands eroded_badlands wooded_badlands plains desert",
        group: [6, 2, 4],
    },
    Population {
        species: Cat,
        id: "civilization:smilodon",
        max_health: 44.,
        range: "jungle bamboo_jungle sparse_jungle forest dark_forest savanna windswept_hills windswept_forest stony_peaks",
        group: [3, 1, 1],
    },
    Population {
        species: Bear,
        id: "civilization:brown_bear",
        max_health: 64.,
        range: "taiga snowy_taiga old_growth_pine_taiga old_growth_spruce_taiga forest dark_forest windswept_hills grove windswept_forest jagged_peaks dripstone_caves",
        group: [4, 1, 1],
    },
    Population {
        species: Croc,
        id: "civilization:crocodile",
        max_health: 28.,
        range: "swamp mangrove_swamp river jungle sparse_jungle savanna",
        group: [9, 1, 2],
    },
    Population {
        species: Boar,
        id: "civilization:wild_boar",
        max_health: 22.,
        range: "forest plains birch_forest flower_forest sunflower_plains dark_forest old_growth_birch_forest swamp mangrove_swamp jungle bamboo_jungle sparse_jungle",
        group: [14, 2, 4],
    },
    Population {
        species: Ox,
        id: "civilization:aurochs",
        max_health: 38.,
        range: "plains sunflower_plains savanna savanna_plateau windswept_savanna meadow windswept_hills wooded_badlands",
        group: [12, 2, 4],
    },
    Population {
        species: Sheep,
        id: "civilization:wild_sheep",
        max_health: 14.,
        range: "meadow windswept_hills windswept_gravelly_hills windswept_forest stony_peaks snowy_slopes savanna_plateau badlands eroded_badlands desert",
        group: [13, 2, 5],
    },
    Population {
        species: Deer,
        id: "civilization:deer",
        max_health: 16.,
        range: "forest birch_forest old_growth_birch_forest dark_forest flower_forest meadow cherry_grove plains sunflower_plains taiga old_growth_pine_taiga old_growth_spruce_taiga snowy_taiga grove snowy_plains pale_garden",
        group: [14, 2, 4],
    },
];
pub(crate) fn animal(id: &str) -> Option<Species> {
    POPULATIONS.iter().find(|p| p.id == id).map(|p| p.species)
}

// Loading wolf NBT resets the untamed base to 8, clamping even a healthy bear.
// Permanent modifiers survive that reset. Install ours before lowering the base
// so the current health is never clamped during a fresh spawn.
pub fn restore_health_cap(h: &mut dyn ServerHost, e: &EntityJoinLevelEvent) {
    const HEALTH: &str = "minecraft:max_health";
    const WOLF_BASE: f32 = 8.;
    let Some(pop) = POPULATIONS.iter().find(|p| p.id == e.kind) else {
        return;
    };
    let Some(entity) = h.entity(e.entity) else {
        return;
    };
    let living = LivingRef::new(entity);
    let Some(max) = living.max_health(h) else {
        return;
    };
    if max != WOLF_BASE && (e.loaded_from_disk || max != pop.max_health) {
        return;
    }
    // Only migrate an old full 8/8 save. Keep wounds and explicit summon health.
    let capped = e.loaded_from_disk && max == WOLF_BASE && living.health(h) == Some(WOLF_BASE);
    let bonus = AttributeModifier::new(
        Identifier::parse("civilization:wild_health").unwrap(),
        f64::from(pop.max_health - WOLF_BASE),
        AttributeOperation::AddValue,
    );
    if !living.add_attribute_modifier(h, HEALTH, bonus, ModifierLifetime::Permanent) {
        return;
    }
    if max != WOLF_BASE {
        living.set_attribute_base(h, HEALTH, f64::from(WOLF_BASE));
    }
    if capped {
        living.set_health(h, pop.max_health);
    }
}

// Special spawners (patrols, village events, etc.) bypass biome lists.
const EXCLUDED: &str = "pig cow sheep mooshroom wolf camel_husk giant sulfur_cube happy_ghast sniffer strider villager wandering_trader trader_llama iron_golem zombie zombie_villager drowned husk skeleton stray bogged parched frostbite creeper spider cave_spider enderman witch slime phantom pillager vindicator evoker vex ravager illusioner endermite silverfish guardian elder_guardian warden creaking zombie_horse skeleton_horse zombie_nautilus blaze breeze ghast magma_cube hoglin piglin piglin_brute zoglin zombified_piglin wither_skeleton wither shulker ender_dragon allay snow_golem copper_golem";
fn natural(reason: SpawnReason) -> bool {
    !matches!(
        reason,
        SpawnReason::Command
            | SpawnReason::SpawnItemUse
            | SpawnReason::Dispenser
            | SpawnReason::Load
            | SpawnReason::DimensionTravel
            | SpawnReason::Bucket
            | SpawnReason::Breeding
    )
}
fn suppressed(kind: &str, reason: SpawnReason) -> bool {
    natural(reason)
        && kind
            .strip_prefix("minecraft:")
            .is_some_and(|id| EXCLUDED.split_whitespace().any(|name| name == id))
}
pub fn finalize(e: &mut FinalizeSpawnEvent) {
    if suppressed(e.kind, e.reason) {
        e.spawn_cancelled = true;
    }
}
fn shallows(h: &dyn Host, l: LevelRef, [x, y, z]: [i32; 3]) -> bool {
    let water = |y| {
        l.block_state(h, [x, y, z])
            .is_some_and(|s| s.block().id(h) == "minecraft:water")
    };
    water(y)
        && (!water(y - 1) || !water(y - 2))
        && l.block_state(h, [x, y + 1, z]).is_some_and(|s| {
            matches!(
                s.block().id(h).as_str(),
                "minecraft:water" | "minecraft:air"
            )
        })
}
// A terrestrial template rejects water during its final obstruction check.
// Accept the crocodile only in clear, unfrozen shallows at both checks.
pub fn position(h: &dyn Host, e: &mut MobSpawnPositionCheckEvent) {
    if suppressed(e.kind, e.reason) {
        *e.result = SpawnCheck::Fail;
    }
    if e.kind == "civilization:crocodile" && natural(e.reason) {
        *e.result = if shallows(h, e.level, e.pos.map(|x| x.floor() as i32)) {
            SpawnCheck::Succeed
        } else {
            SpawnCheck::Fail
        };
    }
}
pub fn placement(h: &dyn Host, e: &mut MobSpawnPlacementCheckEvent) {
    if suppressed(e.kind, e.reason) {
        *e.result = SpawnCheck::Fail;
    }
    if e.kind == "civilization:crocodile" && natural(e.reason) {
        let BlockPos { x, y, z } = e.pos;
        *e.result = if shallows(h, e.level, [x, y, z]) {
            SpawnCheck::Succeed
        } else {
            SpawnCheck::Fail
        };
    }
}
// The launcher runs this project natively. Horizon also checks a wasm
// build when packaging, where the SDK omits Registrar::entity_part.
fn attach<P: EntityPart>(r: &mut dyn Registrar, id: &str, part: P) {
    #[cfg(not(target_arch = "wasm32"))]
    r.entity_part(id, part);
    #[cfg(target_arch = "wasm32")]
    let _ = (r, id, part);
}

pub fn register(r: &mut dyn Registrar) {
    refuge::register(r);
    // Separate entries prevent a missing optional vanilla type from disabling all removals.
    for name in EXCLUDED.split_whitespace() {
        let _ = r.declare_biome_modifier(
            &format!("remove_{name}"),
            BiomeModifier {
                biomes: vec!["#minecraft:is_overworld".to_owned()],
                operation: BiomeModifierOperation::RemoveSpawns {
                    entity_types: vec![format!("minecraft:{name}")],
                },
            },
        );
    }
    for p in POPULATIONS {
        let path = p.id.split_once(':').unwrap().1;
        let [weight, min_count, max_count] = p.group;
        let water = p.species == Croc;
        r.declare_spawn_placement(
            path,
            SpawnPlacementRule {
                placement: if water {
                    SpawnPlacementType::InWater
                } else {
                    SpawnPlacementType::OnGround
                },
                heightmap: if water {
                    Heightmap::OceanFloor
                } else {
                    Heightmap::MotionBlockingNoLeaves
                },
                light: if matches!(p.species, Sheep | Deer | Boar | Ox) {
                    SpawnLight::Bright
                } else {
                    SpawnLight::Any
                },
                spawnable_on: None,
                biome_tag: None,
            },
        )
        .unwrap();
        r.declare_biome_modifier(
            &format!("spawn_{path}"),
            BiomeModifier {
                biomes: p
                    .range
                    .split_whitespace()
                    .map(|b| format!("minecraft:{b}"))
                    .collect(),
                operation: BiomeModifierOperation::AddSpawns {
                    spawners: vec![BiomeModifierSpawner {
                        entity: p.id.into(),
                        weight,
                        min_count,
                        max_count,
                    }],
                },
            },
        )
        .unwrap();
        attach(r, p.id, behavior::Wild(p.species));
    }
    for id in [
        "minecraft:chicken",
        "minecraft:rabbit",
        "minecraft:cod",
        "minecraft:salmon",
        "minecraft:tropical_fish",
        "minecraft:parrot",
        "minecraft:fox",
        "minecraft:frog",
        "minecraft:turtle",
        "minecraft:goat",
        "minecraft:squid",
    ] {
        attach(r, id, behavior::Wary);
    }
    hunt::register(r);
}
pub fn renderers(e: &mut RegisterEntityRenderersEvent) {
    for p in POPULATIONS {
        e.renderers
            .register(p.id.into(), std::sync::Arc::new(model::Animal(p.species)));
    }
    hunt::renderers(e);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn creation_is_distinct_from_loading_or_summoning() {
        for id in [
            "minecraft:cow",
            "minecraft:creeper",
            "minecraft:villager",
            "minecraft:wolf",
            "minecraft:iron_golem",
            "minecraft:witch",
        ] {
            for reason in [
                SpawnReason::Natural,
                SpawnReason::ChunkGeneration,
                SpawnReason::Structure,
                SpawnReason::Event,
            ] {
                assert!(suppressed(id, reason))
            }
            for reason in [
                SpawnReason::Command,
                SpawnReason::Load,
                SpawnReason::Breeding,
                SpawnReason::SpawnItemUse,
            ] {
                assert!(!suppressed(id, reason))
            }
        }
        for id in [
            "minecraft:chicken",
            "minecraft:polar_bear",
            "minecraft:salmon",
            "minecraft:bee",
            "other:pig",
            "civilization:dire_wolf",
        ] {
            assert!(!suppressed(id, SpawnReason::Natural))
        }
    }
}
