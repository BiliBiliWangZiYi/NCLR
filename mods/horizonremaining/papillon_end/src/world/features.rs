//! What decorates a chunk: the biomes' ground, giant chorus, crystal spikes and spires.
use super::biomes::{BASE, Column, GROUNDS, Seen, bedrock, glowing};
use super::sculptor::{DIRS, Dir, Noise};
use super::{Palette, palette};
use mod_api::feature::RandomSource;
use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, DatapackField, DatapackFieldKind, DatapackValue, FeatureContext, FeatureError, FeatureType,
    HeightmapType, Registrar,
};

pub fn register(registrar: &mut dyn Registrar) {
    #[cfg(target_arch = "wasm32")]
    let _ = registrar;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let block = |name| DatapackField::required(name, DatapackFieldKind::Identifier);
        let int = |name| DatapackField::required(name, DatapackFieldKind::Int { min: 1, max: 64 });
        let radius = DatapackField::required("radius", DatapackFieldKind::Float { min: 0.5, max: 6.0 });
        let palette = palette(registrar);
        registrar.register_feature_type("ground", vec![], Repaint { palette: palette.clone() });
        registrar.register_feature_type("giant_chorus", vec![], GiantChorus { palette: palette.clone() });
        registrar.register_feature_type("crystal_spike", vec![], CrystalSpike { palette: palette.clone() });
        let fields = vec![block("body"), block("alt"), block("tip"), int("min_height"), int("max_height"), radius];
        registrar.register_feature_type("spire", fields, Spire { palette });
    }
}

fn put(ctx: &mut dyn FeatureContext, at: [i32; 3], state: BlockState) {
    ctx.set_block(at, state, BlockUpdateFlags::CLIENTS);
}
/// The natural ground plants and spires grow from: never a structure's paving or roof.
const GROUND: [&str; 25] = [
    "minecraft:end_stone",
    "plum_stone",
    "moonstone",
    "void_slate",
    "end_sandstone",
    "weathered_end_stone",
    "amber_stone",
    "ember_stone",
    "star_ice",
    "star_snow",
    "amber_moss",
    "ember_ash",
    "smoldering_stone",
    "end_moss",
    "frosted_end_stone",
    "void_soil",
    "end_sand",
    "veiled_obsidian",
    "dawn_grass",
    "dawn_soil",
    "dawnstone",
    "sunstone",
    "minecraft:gravel",
    "minecraft:sand",
    "minecraft:clay",
];
fn grounded(ctx: &mut dyn FeatureContext, palette: &Palette, [x, y, z]: [i32; 3]) -> bool {
    ctx.block([x, y - 1, z]).is_some_and(|below| GROUND.iter().any(|name| ctx.state(palette[name]) == below))
}
fn empty(ctx: &mut dyn FeatureContext, at: [i32; 3]) -> bool {
    ctx.block(at).is_some_and(|state| ctx.is_air(state))
}
fn step([x, y, z]: [i32; 3], side: Dir) -> [i32; 3] {
    let (dx, dz) = side.step();
    [x + dx, y, z + dz]
}

/// Gives each biome its own rock and soil, once per chunk and before anything else is placed.
struct Repaint {
    palette: Palette,
}
impl FeatureType for Repaint {
    fn place(&self, ctx: &mut dyn FeatureContext, [ox, _, oz]: [i32; 3]) -> Result<bool, FeatureError> {
        let (Some(bottom), Some(seed)) = (ctx.min_y(), ctx.seed()) else {
            return Ok(false);
        };
        let (x0, z0, noise) = (ox & !15, oz & !15, Noise(seed));
        let water = ctx.state(self.palette["minecraft:water"]);
        // The chunk's quarts and one ring around it, so the borders between biomes are ragged.
        let mut quarts = [[None; 6]; 6];
        for (i, row) in quarts.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                let quart = [(x0 >> 2) + i as i32 - 1, 16, (z0 >> 2) + j as i32 - 1];
                *cell = (0..GROUNDS.len()).find(|&g| GROUNDS[g].biomes.iter().any(|id| ctx.noise_biome_is(quart, id) == Some(true)));
            }
        }
        if quarts.iter().flatten().all(Option::is_none) {
            return Ok(false);
        }
        for dx in 0..16 {
            for dz in 0..16 {
                let (x, z) = (x0 + dx, z0 + dz);
                let ragged = |v: i32, salt| ((v + 4 + noise.hash(x, salt, z) % 5 - 2) >> 2) as usize;
                let Some(ground) = quarts[ragged(dx, 1)][ragged(dz, 2)].map(|g| &GROUNDS[g]) else {
                    continue;
                };
                let glow = ground.floor == "ember_ash" && glowing(x, z, seed);
                let base = ctx.state(self.palette[BASE]);
                let Some(top) = ctx.height(HeightmapType::WorldSurfaceWg, x, z) else {
                    return Ok(false);
                };
                let mut column = Column::default();
                for y in (bottom..=top).rev() {
                    let Some(state) = ctx.block([x, y, z]) else {
                        return Ok(false);
                    };
                    let seen = if ctx.is_air(state) {
                        Seen::Air
                    } else if state == base {
                        Seen::Base
                    } else if state == water {
                        Seen::Fluid
                    } else {
                        Seen::Other
                    };
                    let block = column.next(seen, ground, glow);
                    let floor = bedrock(ground, y - bottom, noise.hash(x, y, z));
                    if let Some(block) = if floor { Some("minecraft:bedrock") } else { block } {
                        let state = ctx.state(self.palette[block]);
                        put(ctx, [x, y, z], state);
                    }
                }
            }
        }
        Ok(true)
    }
}

/// A tall stem with crooked branches, each ending in a glowing bloom.
struct GiantChorus {
    palette: Palette,
}
impl FeatureType for GiantChorus {
    fn place(&self, ctx: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        if !grounded(ctx, &self.palette, origin) || !empty(ctx, origin) {
            return Ok(false);
        }
        const RARE: [&str; 4] = ["azure_chorus_bloom", "golden_chorus_bloom", "crimson_chorus_bloom", "white_chorus_bloom"];
        let name = if ctx.random().next_boolean() { "chorus_bloom" } else { RARE[ctx.random().next_int_bound(4) as usize] };
        let bloom = ctx.state(self.palette[name]);
        let [x, y, z] = origin;
        let height = 8 + ctx.random().next_int_bound(10);
        for up in 0..height {
            self.log(ctx, [x, y + up, z], "y");
        }
        if height > 12 {
            for side in DIRS {
                let root = step(origin, side);
                for up in 0..1 + ctx.random().next_int_bound(3) {
                    self.log(ctx, [root[0], y + up, root[2]], "y");
                }
            }
        }
        for _ in 0..2 + ctx.random().next_int_bound(3) {
            let side = DIRS[ctx.random().next_int_bound(4) as usize];
            let mut at = [x, y + height / 3 + ctx.random().next_int_bound(height / 2), z];
            for _ in 0..2 + ctx.random().next_int_bound(3) {
                at = step(at, side);
                self.log(ctx, at, if side.along_x() { "x" } else { "z" });
            }
            for _ in 0..1 + ctx.random().next_int_bound(3) {
                at[1] += 1;
                self.log(ctx, at, "y");
            }
            at[1] += 1;
            self.bloom(ctx, at, 1, bloom);
        }
        self.bloom(ctx, [x, y + height, z], 2, bloom);
        Ok(true)
    }
}
impl GiantChorus {
    fn log(&self, ctx: &mut dyn FeatureContext, at: [i32; 3], axis: &str) {
        if self.free(ctx, at) {
            let state = ctx.state_with(self.palette["chorus_log"], &[("axis", axis)]);
            put(ctx, at, state);
        }
    }
    /// A rough ball of glowing blooms.
    fn bloom(&self, ctx: &mut dyn FeatureContext, [x, y, z]: [i32; 3], radius: i32, bloom: BlockState) {
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    let distance = f64::from(dx * dx + dy * dy + dz * dz).sqrt();
                    let r = f64::from(radius);
                    let at = [x + dx, y + dy, z + dz];
                    if distance <= r + 0.3 && (distance < r || ctx.random().next_float() < 0.6) && self.free(ctx, at) {
                        put(ctx, at, bloom);
                    }
                }
            }
        }
    }
    fn free(&self, ctx: &mut dyn FeatureContext, at: [i32; 3]) -> bool {
        let grass = ctx.state(self.palette["chorus_grass"]);
        ctx.block(at).is_some_and(|state| state == grass || ctx.is_air(state))
    }
}

/// A leaning cone; `block` picks each block. Answers where its tip is.
fn cone(
    ctx: &mut dyn FeatureContext,
    [x, y, z]: [i32; 3],
    height: i32,
    radius: f32,
    lean: f32,
    root: i32,
    block: &dyn Fn(&mut dyn RandomSource) -> BlockState,
) -> [i32; 3] {
    let lean = [(ctx.random().next_float() - 0.5) * lean, (ctx.random().next_float() - 0.5) * lean];
    let middle = |up: i32| [x + (lean[0] * up as f32).round() as i32, y + up, z + (lean[1] * up as f32).round() as i32];
    for up in -root..height {
        let r = radius * (1.0 - up.max(0) as f32 / height as f32);
        let ([cx, cy, cz], reach) = (middle(up), r.ceil() as i32);
        for dx in -reach..=reach {
            for dz in -reach..=reach {
                if (dx * dx + dz * dz) as f32 <= r * r + 0.5 {
                    let state = block(ctx.random());
                    put(ctx, [cx + dx, cy, cz + dz], state);
                }
            }
        }
    }
    middle(height)
}

/// A leaning cone of aurorite bursting out of the ground, ringed by crystal buds.
struct CrystalSpike {
    palette: Palette,
}
impl FeatureType for CrystalSpike {
    fn place(&self, ctx: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        if !grounded(ctx, &self.palette, origin) {
            return Ok(false);
        }
        let height = 5 + ctx.random().next_int_bound(9);
        let radius = 1.2 + ctx.random().next_float() * 1.6;
        let body = ctx.state(self.palette["aurorite_block"]);
        let tip = cone(ctx, origin, height, radius, 0.5, 1, &|_| body);
        self.crystal(ctx, tip, "aurorite_cluster");
        for _ in 0..10 {
            let mut at = origin;
            at[0] += ctx.random().next_int_bound(9) - 4;
            at[2] += ctx.random().next_int_bound(9) - 4;
            for dy in (-2..=2).rev() {
                at[1] = origin[1] + dy;
                if empty(ctx, at) && grounded(ctx, &self.palette, at) {
                    const BUDS: [&str; 4] = ["small_aurorite_bud", "medium_aurorite_bud", "large_aurorite_bud", "aurorite_cluster"];
                    let bud = BUDS[ctx.random().next_int_bound(4) as usize];
                    self.crystal(ctx, at, bud);
                    break;
                }
            }
        }
        Ok(true)
    }
}
impl CrystalSpike {
    fn crystal(&self, ctx: &mut dyn FeatureContext, at: [i32; 3], block: &str) {
        if empty(ctx, at) {
            let state = ctx.state_with(self.palette[block], &[("facing", "up")]);
            put(ctx, at, state);
        }
    }
}

/// Frost spires, ember vents, sunstone needles: everything is in the feature's JSON.
struct Spire {
    palette: Palette,
}
impl FeatureType for Spire {
    fn place(&self, ctx: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        if !grounded(ctx, &self.palette, origin) {
            return Ok(false);
        }
        let config = ctx.config();
        let block = |name: &str| -> Option<BlockKey> {
            let Some(DatapackValue::Text(id)) = config.get(name) else { return None };
            self.palette.get(id.strip_prefix("papillon_end:").unwrap_or(id)).copied()
        };
        let int = |name: &str| if let Some(DatapackValue::Int(v)) = config.get(name) { *v as i32 } else { 1 };
        let (Some(body), Some(alt), Some(tip)) = (block("body"), block("alt"), block("tip")) else {
            return Ok(false);
        };
        let (min, max) = (int("min_height"), int("max_height"));
        let radius = if let Some(DatapackValue::Float(r)) = config.get("radius") { *r as f32 } else { 2.0 };
        let [body, alt, tip] = [body, alt, tip].map(|key| ctx.state(key));
        let height = min + ctx.random().next_int_bound((max - min + 1).max(1));
        let radius = radius * (0.75 + ctx.random().next_float() * 0.5);
        let top = cone(ctx, origin, height, radius, 0.4, 2, &|random| if random.next_int_bound(5) == 0 { alt } else { body });
        put(ctx, top, tip);
        Ok(true)
    }
}
