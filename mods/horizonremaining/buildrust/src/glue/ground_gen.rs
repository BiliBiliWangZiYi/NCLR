//! The oil and the eternal springs of new chunks (`OilPopulate`, `SpringPopulate`), how oil looks, and the spring
//! block (`BlockSpring`).

use super::markers::array;
use bc::BlockPos as At;
use bc::oil::populate::{self, Biome, Kind, Place, Rolls, Terrain};
use bc::world::spring;
use mod_api::*;
use std::cell::RefCell;

const OIL: &str = "buildrust:oil";
const FLOWING_OIL: &str = "buildrust:flowing_oil";
const SPRING: &str = "buildrust:eternal_spring";
const WATER: &str = "minecraft:water";
const AIR: &str = "minecraft:air";

pub fn register(r: &mut dyn Registrar) {
    let blocks = Blocks {
        oil: r.block_key(OIL),
        spring: r.block_key(SPRING),
        water: r.block_key(WATER),
        air: r.block_key(AIR),
    };
    r.block_part(
        blocks.spring,
        SpringBlock {
            water: blocks.water,
        },
    );
    // WASM packages cannot register native worldgen feature types.
    #[cfg(not(target_arch = "wasm32"))]
    {
        r.register_feature_type("oil", Vec::new(), Oil(blocks));
        r.register_feature_type("eternal_spring", Vec::new(), Spring(blocks));
    }
}

pub fn fluid_models(models: &mut Vec<FluidModel>) {
    let mut oil = FluidModel::default();
    oil.fluid = OIL.to_string();
    oil.flowing = Some("buildrust:block/oil_flow".to_string());
    models.push(oil);
}

#[derive(Clone, Copy)]
struct Blocks {
    oil: BlockKey,
    spring: BlockKey,
    water: BlockKey,
    air: BlockKey,
}

/// The world around the chunk being made.
/// shortcut: a feature reaches one chunk to each side, so the pool of a large deposit (up to 39 blocks) stops 24 from
/// its middle; place it from a later tick if that shows.
struct Ground<'a>(RefCell<&'a mut dyn FeatureContext>);

impl Terrain for Ground<'_> {
    fn bottom(&self) -> i32 {
        self.0.borrow_mut().min_y().unwrap_or(-64)
    }

    fn kind_at(&self, pos: At) -> Kind {
        let mut world = self.0.borrow_mut();
        // Reading outside the region would end the feature.
        if !world.ensure_can_write(array(pos)) {
            return Kind::Other;
        }
        let Some(state) = world.block(array(pos)) else {
            return Kind::Other;
        };
        if world.is_air(state) {
            return Kind::Air;
        }
        kind(world.metadata().name(state.block()).unwrap_or_default())
    }

    fn biome_at(&self, x: i32, z: i32) -> Biome {
        let mut world = self.0.borrow_mut();
        let quart = [x >> 2, world.sea_level().unwrap_or(63) >> 2, z >> 2];
        match world.noise_biome_is(quart, "minecraft:desert") {
            Some(true) => Biome::Desert,
            _ => Biome::Other,
        }
    }
}

/// What the original's checks see in a block; the kinds of stone, dirt and sand it didn't know count as those it did.
fn kind(block: &str) -> Kind {
    match block {
        OIL => return Kind::OilStill,
        FLOWING_OIL => return Kind::OilMoving,
        _ => {}
    }
    let name = block.strip_prefix("minecraft:").unwrap_or(block);
    match name {
        "bedrock" => Kind::Bedrock,
        "sand" => Kind::Sand,
        "water" => Kind::Water,
        "grass_block" => Kind::Soft,
        "stone" | "deepslate" | "granite" | "diorite" | "andesite" | "tuff" | "dirt"
        | "coarse_dirt" | "podzol" | "gravel" => Kind::Bore,
        _ if name.ends_with("_log") || name.ends_with("_leaves") => Kind::Pass,
        _ => Kind::Other,
    }
}

struct Dice<'a, 'b>(&'a Ground<'b>);

impl Rolls for Dice<'_, '_> {
    fn next_int(&mut self, n: i32) -> i32 {
        self.0.0.borrow_mut().random().next_int_bound(n)
    }

    fn next_float(&mut self) -> f32 {
        self.0.0.borrow_mut().random().next_float()
    }

    fn next_double(&mut self) -> f64 {
        self.0.0.borrow_mut().random().next_double()
    }
}

/// Sets the blocks the rules decided on, in their order.
fn build(world: &mut dyn FeatureContext, blocks: Blocks, places: &[Place]) -> bool {
    for place in places {
        let block = match place.block {
            OIL => blocks.oil,
            SPRING => blocks.spring,
            WATER => blocks.water,
            _ => blocks.air,
        };
        let at = array(place.at);
        if world.ensure_can_write(at) {
            let state = world.state(block);
            world.set_block(at, state, update());
        }
    }
    !places.is_empty()
}

struct Oil(Blocks);

impl FeatureType for Oil {
    fn place(
        &self,
        world: &mut dyn FeatureContext,
        [x, _, z]: [i32; 3],
    ) -> Result<bool, FeatureError> {
        let ground = Ground(RefCell::new(&mut *world));
        // The middle of the chunk, not its corner: as far from every edge of the region.
        let places = populate::oil(&ground, &mut Dice(&ground), x + 8, z + 8);
        Ok(build(world, self.0, &places))
    }
}

struct Spring(Blocks);

impl FeatureType for Spring {
    fn place(
        &self,
        world: &mut dyn FeatureContext,
        [x, _, z]: [i32; 3],
    ) -> Result<bool, FeatureError> {
        let ground = Ground(RefCell::new(&mut *world));
        let places = spring::spring(&ground, &mut Dice(&ground), x, z);
        Ok(build(world, self.0, &places))
    }
}

fn update() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

struct SpringBlock {
    water: BlockKey,
}

impl SpringBlock {
    /// `BlockSpring.assertSpring`: air above it becomes water.
    fn flow(&self, level: &mut dyn LevelWriteHost, pos: BlockPos) {
        let above = [pos.x, pos.y + 1, pos.z];
        let Some(over) = level.block_state(above) else {
            return;
        };
        let empty = level.state_block(over).is_some_and(super::ground::is_air);
        if let (true, Some(water)) = (empty, level.block_state_default(self.water)) {
            level.set_block(above, water, update());
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for SpringBlock {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        self.flow(level, event.pos);
        Flow::Continue
    }

    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let _ = (level, event);
    }
}
