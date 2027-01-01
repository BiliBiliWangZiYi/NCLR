//! Classic decoration for the fixed TerraForged Classic preset. The feature API
//! receives a seed and a feature config, but no per-level density-node settings.
use super::{Terrain, classic_source::feature_biome};
use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, DatapackField, DatapackFieldKind, DatapackValue,
    FeatureContext, FeatureError, FeatureType, HeightmapType, Identifier, Registrar, ServerHost,
    TagKey,
};
use std::sync::{Arc, Mutex, OnceLock};
use crate::kernel_sampler::KernelSampler;
use crate::{
    classic_pillars,
    marsh_sampler::{MarshSampler, Material as MarshMaterial},
    pillar_sampler::{Material, PillarSampler},
};

const TAGS: [&str; 5] = [
    "minecraft:grass_blocks",
    "minecraft:base_stone_overworld",
    "minecraft:dirt",
    "minecraft:sand",
    "minecraft:terracotta",
];

/// Only the tag names are process-wide. Membership comes from the placing world.
#[derive(Clone, Default)]
pub(super) struct Ground(Arc<OnceLock<[TagKey; TAGS.len()]>>);

impl Ground {
    pub(super) fn resolve(&self, host: &dyn ServerHost) {
        if self.0.get().is_some() {
            return;
        }
        let keys: Option<Vec<_>> = TAGS
            .iter()
            .map(|name| host.tags().key(&Identifier::parse(name).ok()?))
            .collect();
        if let Some(keys) = keys.and_then(|keys| keys.try_into().ok()) {
            let _ = self.0.set(keys);
        }
    }
}

fn failure(reason: impl std::fmt::Display) -> FeatureError {
    FeatureError::new(std::io::Error::other(reason.to_string()))
}

pub(super) fn register(registrar: &mut dyn Registrar, terrain: Arc<Terrain>, ground: Ground) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (registrar, terrain, ground);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    let blocks = [
        Material::Orange,
        Material::Terracotta,
        Material::Brown,
        Material::Yellow,
        Material::White,
        Material::LightGray,
        Material::Stone,
        Material::Dirt,
        Material::Grass,
    ]
    .map(|material| registrar.block_key(material.id()));
    registrar.register_feature_type(
        "classic_pillar",
        vec![DatapackField::required(
            "stone_forest",
            DatapackFieldKind::Bool,
        )],
        Pillars {
            terrain: terrain.clone(),
            ground,
            blocks,
            cached: Mutex::default(),
        },
    );
    let materials = [
        MarshMaterial::Clay,
        MarshMaterial::Gravel,
        MarshMaterial::Dirt,
    ]
    .map(|m| (m.id(), registrar.block_key(m.id())));
    let fields = MARSH_FIELDS.map(|name| {
        DatapackField::required(
            name,
            DatapackFieldKind::Object {
                fields: vec![DatapackField::required("id", DatapackFieldKind::Identifier)],
                max_len: 128,
            },
        )
    });
    registrar.register_feature_type(
        "swamp_surface",
        fields.into(),
        Marsh {
            terrain,
            sampler: MarshSampler::new().expect("fixed marsh graph"),
            materials,
        },
    );
    }
}

fn write(context: &mut dyn FeatureContext, pos: [i32; 3], block: BlockKey) -> bool {
    let state = context.state(block);
    context.set_block(
        pos,
        state,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    )
}

struct Pillars {
    terrain: Arc<Terrain>,
    ground: Ground,
    blocks: [BlockKey; 9],
    cached: Mutex<Option<(i32, Arc<PillarSampler>)>>,
}

impl Pillars {
    fn shape(&self, seed: i32) -> Result<Arc<PillarSampler>, FeatureError> {
        let mut cached = self
            .cached
            .lock()
            .map_err(|_| failure("pillar cache unavailable"))?;
        if let Some((owner, shape)) = &*cached
            && *owner == seed
        {
            return Ok(shape.clone());
        }
        let shape = Arc::new(PillarSampler::new(seed).map_err(failure)?);
        *cached = Some((seed, shape.clone()));
        Ok(shape)
    }
}

/// In quart units a ring is four blocks. Only the cardinal axes are sampled.
fn taper(kernel: &KernelSampler, seed: i64, [qx, qy, qz]: [i32; 3], biome: &str) -> f32 {
    for r in 1..=4 {
        for (x, z) in [(qx + r, qz), (qx - r, qz), (qx, qz + r), (qx, qz - r)] {
            if feature_biome(kernel, seed, [x, qy, z]) != biome {
                return r as f32 * 0.25;
            }
        }
    }
    1.0
}

impl FeatureType for Pillars {
    fn place(&self, ctx: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        let Some(DatapackValue::Bool(stone)) = ctx.config().get("stone_forest").cloned() else {
            return Err(failure("missing stone_forest flag"));
        };
        let sea = self.terrain.preset.world.properties.sea_level;
        let (Some(seed), Some(max)) = (ctx.seed(), ctx.max_y()) else {
            return Ok(false);
        };
        let tags = self
            .ground
            .0
            .get()
            .ok_or_else(|| failure("pillar block tags unavailable"))?;
        let biome = if stone {
            "reterraforged:stone_forest"
        } else {
            "reterraforged:bryce"
        };
        let kernel = self.terrain.sampler(seed);
        let shape = self.shape(seed as i32)?;
        let mut changed = false;
        for dz in 0..16 {
            'column: for dx in 0..16 {
                let (x, z) = ((origin[0] & !15) + dx, (origin[2] & !15) + dz);
                let Some(y) = ctx.height(HeightmapType::OceanFloor, x, z) else {
                    return Ok(changed);
                };
                let surface = y.saturating_sub(1);
                if surface <= sea || surface >= max {
                    continue;
                }
                let quart = [x >> 2, surface >> 2, z >> 2];
                if feature_biome(&kernel, seed, quart) != biome
                    || !tags
                        .iter()
                        .any(|&tag| ctx.block_in_tag([x, surface, z], tag) == Some(true))
                {
                    continue;
                }
                let edge = taper(&kernel, seed, quart, biome);
                let cell = kernel.sample(x, z).map_err(failure)?;
                let mask =
                    classic_pillars::mask(cell.biome_region_edge, cell.river_mask, cell.gradient)
                        * edge;
                let height = classic_pillars::added_height(shape.shape(x, z, stone), mask, stone);
                let top = surface.saturating_add(height).min(max);
                if top <= surface {
                    continue;
                }
                for dy in y..=top {
                    let Some(state) = ctx.block([x, dy, z]) else {
                        return Ok(changed);
                    };
                    if !ctx.is_air(state) {
                        continue 'column;
                    }
                }
                let palette = shape
                    .palette(PillarSampler::palette_index(cell.biome_region_id))
                    .ok_or_else(|| failure("unknown pillar palette"))?;
                let shift = if stone { 0 } else { shape.band_shift(x, z) };
                for dy in y..=top {
                    let material = if stone {
                        PillarSampler::stone_material(dy - surface, top - surface)
                    } else {
                        palette.at(dy - surface + shift, height).map_err(failure)?
                    };
                    changed |= write(ctx, [x, dy, z], self.blocks[material as usize]);
                }
            }
        }
        Ok(changed)
    }
}

const MARSH_FIELDS: [&str; 3] = ["clay_material", "gravel_material", "dirt_material"];

struct Marsh {
    terrain: Arc<Terrain>,
    sampler: MarshSampler,
    materials: [(&'static str, BlockKey); 3],
}

impl Marsh {
    fn material(&self, ctx: &dyn FeatureContext, field: &str) -> Result<BlockKey, FeatureError> {
        let Some(DatapackValue::Object(entry)) = ctx.config().get(field) else {
            return Err(failure(format!("missing {field}")));
        };
        let [(key, DatapackValue::Text(id))] = entry.as_slice() else {
            return Err(failure(format!("invalid {field}")));
        };
        self.materials
            .iter()
            .find(|(name, _)| key == "id" && *name == id)
            .map(|(_, block)| *block)
            .ok_or_else(|| failure(format!("unsupported marsh material {id}")))
    }
}

/// The vanilla 26.3 states containing fluid are these seven blocks or waterlogged.
fn wet(ctx: &dyn FeatureContext, state: BlockState) -> bool {
    matches!(
        ctx.metadata().name(state.block()),
        Ok("minecraft:water"
            | "minecraft:lava"
            | "minecraft:kelp"
            | "minecraft:kelp_plant"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:bubble_column")
    ) || matches!(
        state.property(ctx.metadata(), "waterlogged"),
        Ok(Some("true"))
    )
}

impl FeatureType for Marsh {
    fn place(&self, ctx: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        let water_y = self.terrain.preset.world.properties.sea_level - 1;
        let Some(seed) = ctx.seed() else {
            return Ok(false);
        };
        let kernel = self.terrain.sampler(seed);
        let [clay, gravel, dirt] = MARSH_FIELDS.map(|key| self.material(ctx, key));
        let (clay, gravel, dirt) = (clay?, gravel?, dirt?);
        let material = |x, y, z| match self.sampler.material(x, y, z, water_y) {
            MarshMaterial::Clay => clay,
            MarshMaterial::Gravel => gravel,
            MarshMaterial::Dirt => dirt,
        };
        let mut changed = false;
        for dx in 0..16 {
            for dz in 0..16 {
                let (x, z) = ((origin[0] & !15) + dx, (origin[2] & !15) + dz);
                let Some(surface) = ctx
                    .height(HeightmapType::WorldSurface, x, z)
                    .and_then(|y| y.checked_sub(1))
                else {
                    return Ok(changed);
                };
                let quart = [x >> 2, surface >> 2, z >> 2];
                if !matches!(
                    feature_biome(&kernel, seed, quart),
                    "minecraft:swamp" | "reterraforged:marshland"
                ) {
                    continue;
                }
                if self.sampler.biome_info(x, z) > 0.0 {
                    for y in (surface.saturating_sub(10)..=surface).rev() {
                        let pos = [x, y, z];
                        let Some(state) = ctx.block(pos) else {
                            return Ok(changed);
                        };
                        if ctx.is_air(state) {
                            continue;
                        }
                        if y == water_y && wet(ctx, state) {
                            changed |= write(ctx, pos, material(x, y, z));
                        }
                        break;
                    }
                }
                let Some(y) = ctx
                    .height(HeightmapType::OceanFloorWg, x, z)
                    .and_then(|y| y.checked_sub(1))
                else {
                    return Ok(changed);
                };
                if y <= water_y {
                    changed |= write(ctx, [x, y, z], material(x, y, z));
                }
            }
        }
        Ok(changed)
    }
}
