use mod_api::{
    BiomeSource, BlockGrowFeatureEvent, BlockKey, BlockPart, BlockState, BlockUpdateFlags, ChunkAccess,
    ChunkGenerator, Flow, LevelRandomHost, LevelWriteHost, RandomSource, RandomTickEvent,
    Registrar, VanillaStages,
};

pub const GENERATOR: &str = "mocreatures_horizon:wyvern_islands";
pub const BIOME_SOURCE: &str = "mocreatures_horizon:wyvern_island_biomes";
const DESERT: &str = "mocreatures_horizon:wyvern_desert_isles";

pub fn register(registrar: &mut dyn Registrar) {
    let generator = Islands {
        stone: registrar.block_key("mocreatures_horizon:wyvstone"),
        deep_stone: registrar.block_key("mocreatures_horizon:deep_wyvstone"),
        dirt: registrar.block_key("mocreatures_horizon:wyvdirt"),
        grass: registrar.block_key("mocreatures_horizon:wyvgrass"),
        sand: registrar.block_key("mocreatures_horizon:silver_sand"),
        sandstone: registrar.block_key("mocreatures_horizon:silver_sandstone"),
        tall_grass: registrar.block_key("mocreatures_horizon:tall_wyvgrass"),
        log: registrar.block_key("mocreatures_horizon:wyvwood_log"),
        nest: registrar.block_key("mocreatures_horizon:wyvern_nest_block"),
    };
    registrar.block_part(generator.grass, WyvernGrass);
    #[cfg(not(target_arch = "wasm32"))]
    {
        registrar.register_chunk_generator("wyvern_islands", generator);
        registrar.register_biome_source("wyvern_island_biomes", IslandBiomes);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = generator;
}

struct Islands {
    stone: BlockKey,
    deep_stone: BlockKey,
    dirt: BlockKey,
    grass: BlockKey,
    sand: BlockKey,
    sandstone: BlockKey,
    tall_grass: BlockKey,
    log: BlockKey,
    nest: BlockKey,
}

const CELL: i32 = 136;
const ENTRANCE_FLOOR: i32 = 72;

struct IslandBiomes;

impl BiomeSource for IslandBiomes {
    fn possible_biomes(&self) -> Vec<String> {
        vec![super::wyvern::LAIR.into(), DESERT.into()]
    }

    fn noise_biome(&self, [x, _, z]: [i32; 3], seed: i64) -> u16 {
        u16::from(desert_cell(i64::from(x) * 4, i64::from(z) * 4, seed as u64))
    }
}

fn desert_cell(x: i64, z: i64, seed: u64) -> bool {
    let cell = |coordinate: i64| {
        ((coordinate + i64::from(CELL / 2)).div_euclid(i64::from(CELL))) as i32
    };
    let [x, z] = [cell(x), cell(z)];
    (x != 0 || z != 0) && hash(x, z, seed ^ 0x714d_a1bc) % 3 == 0
}

impl ChunkGenerator for Islands {
    fn vanilla_stages(&self) -> VanillaStages {
        VanillaStages { features: true, ..VanillaStages::default() }
    }

    fn build_terrain(&self, chunk: &mut dyn ChunkAccess) {
        let stone = chunk.state(self.stone);
        let deep_stone = chunk.state(self.deep_stone);
        let dirt = chunk.state(self.dirt);
        let grass = chunk.state(self.grass);
        let sand = chunk.state(self.sand);
        let sandstone = chunk.state(self.sandstone);
        let tall_grass = chunk.state(self.tall_grass);
        let seed = chunk.seed() as u64;
        let origin = [chunk.pos().x * 16, chunk.pos().z * 16];
        let cell = origin.map(|coordinate| coordinate.div_euclid(CELL));
        let islands: Vec<_> = (-1..=2)
            .flat_map(|dx| (-1..=2).map(move |dz| island(cell[0] + dx, cell[1] + dz, seed)))
            .collect();

        let decoration = hash(chunk.pos().x, chunk.pos().z, seed ^ 0xa2d1_a7c4);
        let nest_at = [origin[0] + 5 + (decoration >> 8 & 3) as i32,
                       origin[1] + 5 + (decoration >> 10 & 3) as i32];
        let mut nest_base = None;
        for x in origin[0]..origin[0] + 16 {
            for z in origin[1]..origin[1] + 16 {
                let desert = desert_cell(i64::from(x), i64::from(z), seed);
                let relief = value_noise(x, z, 18, seed) * 4.2 + value_noise(x, z, 8, seed ^ 0x96dc) * 1.2;
                let edge = value_noise(x, z, 26, seed ^ 0x61b3) * 0.19;
                for &island in &islands {
                    let Some((bottom, top)) = island.column(x, z, relief, edge) else { continue; };
                    let deep_until = bottom + (top - bottom) / 4;
                    for y in bottom..top - 2 {
                        let state = if y < deep_until { deep_stone } else { stone };
                        chunk.set_block([x, y, z], state);
                    }
                    for y in (top - 2).max(bottom)..top {
                        chunk.set_block([x, y, z], if desert { sandstone } else { dirt });
                    }
                    chunk.set_block([x, top, z], if desert { sand } else { grass });
                    if !desert && x.abs().max(z.abs()) > 5 && hash(x, z, seed ^ 0xa7f3) % 21 == 0 {
                        chunk.set_block([x, top + 1, z], tall_grass);
                    }
                    if !desert && [x, z] == nest_at && x.abs().max(z.abs()) > 12 && decoration % 100 == 0 {
                        nest_base = Some(top + 1);
                    }
                }
            }
        }
        if let Some(base) = nest_base {
            let log = chunk.state(self.log);
            let nest = chunk.state(self.nest);
            build_nest(chunk, [nest_at[0], base, nest_at[1]], log, nest);
        }
    }
}

fn build_nest(chunk: &mut dyn ChunkAccess, [x, base, z]: [i32; 3], log: BlockState, nest: BlockState) {
    for y in base..base + 8 {
        chunk.set_block([x, y, z], log);
    }
    for layer in 0..=1 {
        let radius = 3 + layer;
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx * dx + dz * dz <= radius * radius {
                    chunk.set_block([x + dx, base + 8 + layer, z + dz], log);
                    chunk.set_block([x + dx, base + 9 + layer, z + dz], nest);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Island {
    center: [i32; 2],
    radius: f64,
    top: i32,
    main: bool,
}

impl Island {
    fn column(self, x: i32, z: i32, relief: f64, edge: f64) -> Option<(i32, i32)> {
        let dx = f64::from(x - self.center[0]);
        let dz = f64::from(z - self.center[1]);
        let radius = dx.hypot(dz * 1.12) / self.radius;
        let shape = 1.0 - radius + edge;
        if shape <= 0.0 { return None; }
        let taper = shape.sqrt().min(1.1);
        let top = if self.main && dx.abs().max(dz.abs()) <= 4.0 {
            ENTRANCE_FLOOR
        } else {
            (f64::from(self.top) + relief + 5.0 * taper - 3.5 * radius).round() as i32
        };
        Some((top - (3.0 + 21.0 * taper).round() as i32, top))
    }
}

fn island(x: i32, z: i32, seed: u64) -> Island {
    if x == 0 && z == 0 {
        return Island { center: [0, 0], radius: 59.0, top: 70, main: true };
    }
    let bits = hash(x, z, seed);
    Island {
        center: [x * CELL + ((bits & 31) as i32 - 15), z * CELL + (((bits >> 5) & 31) as i32 - 15)],
        radius: (24 + (bits >> 10) % 25) as f64,
        top: 57 + ((bits >> 20) % 34) as i32,
        main: false,
    }
}

fn hash(x: i32, z: i32, seed: u64) -> u64 {
    let mut word = seed
        ^ (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (z as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    word ^ (word >> 31)
}

fn value_noise(x: i32, z: i32, step: i32, seed: u64) -> f64 {
    let at = |x, z| ((hash(x, z, seed) >> 40) as f64) * (2.0 / 16777215.0) - 1.0;
    let smooth = |offset| {
        let t = f64::from(offset) / f64::from(step);
        t * t * (3.0 - 2.0 * t)
    };
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let cell_x = x.div_euclid(step);
    let cell_z = z.div_euclid(step);
    let u = smooth(x.rem_euclid(step));
    let v = smooth(z.rem_euclid(step));
    lerp(lerp(at(cell_x, cell_z), at(cell_x + 1, cell_z), u),
         lerp(at(cell_x, cell_z + 1), at(cell_x + 1, cell_z + 1), u), v)
}

struct WyvernGrass;

impl BlockPart for WyvernGrass {
    fn block_subscribed(&self) -> &'static [Option<mod_api::HookId>] {
        &[Some(mod_api::HookId::RandomTick)]
    }

    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let [x, y, z] = [event.pos.x, event.pos.y, event.pos.z];
        let Some(dirt) = level.block_state_id("mocreatures_horizon:wyvdirt") else {
            return Flow::Continue;
        };
        let Some(grass) = level.block_state_id("mocreatures_horizon:wyvgrass") else {
            return Flow::Continue;
        };
        let light = level.raw_brightness([x, y + 1, z], 0);
        let update = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
        if light < 4 {
            level.set_block([x, y, z], dirt, update);
        } else if light >= 9 {
            let Some(offsets) = level.with_random(|random| {
                std::array::from_fn::<_, 4, _>(|_| [
                    random.next_int_bound(3).unwrap_or(1) - 1,
                    random.next_int_bound(5).unwrap_or(3) - 3,
                    random.next_int_bound(3).unwrap_or(1) - 1,
                ])
            }) else {
                return Flow::Cancel;
            };
            for [dx, dy, dz] in offsets {
                let at = [x + dx, y + dy, z + dz];
                let above = [at[0], at[1] + 1, at[2]];
                if level.is_loaded(at)
                    && level.block_state(at) == Some(dirt)
                    && level.raw_brightness(above, 0) >= 4
                    && level.fluid_state(above).is_some_and(|fluid| fluid.is_empty())
                {
                    level.set_block(at, grass, update);
                }
            }
        }
        Flow::Cancel
    }
}

pub fn grow_sapling(level: &mut dyn LevelRandomHost, event: &mut BlockGrowFeatureEvent<'_>) {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if event.feature.as_deref() == Some("minecraft:dark_oak")
        && level.block_state(pos).and_then(|state| level.state_block(state))
            == Some("mocreatures_horizon:wyvwood_sapling")
    {
        *event.feature = Some(String::from("mocreatures_horizon:wyvwood_mega_tree"));
    }
}
