//! The geo scanner: the blocks around it, and the ores of its chunk.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use mod_api::{BlockKey, BlockState, Identifier, LevelRef, ServerHost};
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::args::Args;
use crate::shared::{Answer, answer, block, refused, scan, table};

pub const BLOCK: &str = "advancedperipherals:geo_scanner";
const OPERATION: &str = "scanBlocks";

pub fn register() {
    register_peripheral(Arc::new(GeoScanner));
}

struct GeoScanner;

impl PeripheralType for GeoScanner {
    fn kind(&self) -> &'static str {
        "geo_scanner"
    }
    fn methods(&self) -> &'static [&'static str] {
        &["cost", "scan", "chunkAnalyze", "getFuelLevel", "getMaxFuelLevel"]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }
    fn upgrade(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let radius = || Args(args).whole(0);
        match method {
            "cost" => match scan::cost(radius()?) {
                Some(cost) => answer(cost),
                None => refused(format!("Radius can't be more than {}", scan::MAX_RADIUS)),
            },
            "scan" => {
                let radius = radius()?;
                match scan::pay(site, OPERATION, radius) {
                    Ok(()) => answer(blocks_around(&*host, site.level, site.pos, radius)),
                    Err(why) => refused(why),
                }
            }
            "chunkAnalyze" => match scan::pay(site, OPERATION, 0) {
                Ok(()) => answer(ores(&*host, site.level, site.pos)),
                Err(why) => refused(why),
            },
            "getFuelLevel" => answer(site.turtle.as_ref().map_or(0, |t| t.fuel)),
            _ => answer(site.turtle.as_ref().map_or(0, |t| t.fuel_limit)),
        }
    }
}

/// Each kind of block's name and tags, asked of the game once a scan, and sent once to the program. None for air.
#[derive(Default)]
struct Kinds(HashMap<BlockState, Option<(Value, Value)>>);

impl Kinds {
    fn of(&mut self, host: &dyn ServerHost, state: BlockState) -> Option<&(Value, Value)> {
        let look = || {
            let name = state.block().id(host);
            if ["minecraft:air", "minecraft:cave_air", "minecraft:void_air"].contains(&name.as_str()) {
                return None;
            }
            Some((Value::from(name), Value::Shared(Arc::new(block::tags(host, state)))))
        };
        self.0.entry(state).or_insert_with(look).as_ref()
    }
}

/// The blocks up to `radius` away on each axis, their places measured from the scanner.
fn blocks_around(host: &dyn ServerHost, level: LevelRef, centre: [i32; 3], radius: i32) -> Value {
    let mut kinds = Kinds::default();
    let mut found = Vec::new();
    for x in -radius..=radius {
        for y in -radius..=radius {
            for z in -radius..=radius {
                let state = level.block_state(host, [centre[0] + x, centre[1] + y, centre[2] + z]);
                if let Some((name, tags)) = state.and_then(|s| kinds.of(host, s)) {
                    found.push(table([("name", name.clone()), ("tags", tags.clone()), ("x", x.into()), ("y", y.into()), ("z", z.into())]));
                }
            }
        }
    }
    Value::list(found)
}

/// How many of each ore the chunk at `pos` has.
fn ores(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Value {
    let ore: HashSet<BlockKey> = Identifier::parse("c:ores").ok().and_then(|id| host.tags().key(&id)).and_then(|tag| host.tags().blocks(tag)).unwrap_or_default().into_iter().collect();
    let mut count: HashMap<BlockKey, u32> = HashMap::new();
    let Some(kind) = level.dimension_type(host) else { return Value::list([]) };
    let corner = [pos[0] & !15, pos[2] & !15];
    for y in kind.min_y..kind.min_y + kind.height {
        for n in 0..256 {
            let Some(state) = level.block_state(host, [corner[0] + n % 16, y, corner[1] + n / 16]) else { continue };
            if ore.contains(&state.block()) {
                *count.entry(state.block()).or_default() += 1;
            }
        }
    }
    Value::Table(count.into_iter().map(|(name, n)| (Value::str(name.id(host)), Value::from(n))).collect())
}
