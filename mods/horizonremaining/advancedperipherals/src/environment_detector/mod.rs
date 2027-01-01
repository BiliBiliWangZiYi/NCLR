//! The environment detector: the sky, the place it's in, and who is around.

mod rules;

use std::sync::Arc;

use mod_api::{LightLayer, ServerHost};
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::args::Args;
use crate::shared::{Answer, answer, entity, refused, scan};

pub const BLOCK: &str = "advancedperipherals:environment_detector";

pub fn register() {
    register_peripheral(Arc::new(EnvironmentDetector));
}

struct EnvironmentDetector;

impl PeripheralType for EnvironmentDetector {
    fn kind(&self) -> &'static str {
        "environment_detector"
    }
    fn methods(&self) -> &'static [&'static str] {
        &[
            "getBiome", "getBlockLightLevel", "getDayLightLevel", "getSkyLightLevel", "getDimension", "getDimensionPaN", "getDimensionProvider", "getMoonId",
            "getMoonName", "getTime", "isDimension", "isMoon", "isRaining", "isSunny", "isThunder", "isSlimeChunk", "listDimensions", "scanEntities", "scanCost",
        ]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }
    fn upgrade(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let args = Args(args);
        match method {
            "scanEntities" => scan_entities(host, site, args.whole(0)?),
            "scanCost" => answer(scan::cost(args.whole(0)?)),
            _ => read(&*host, site, method, &args),
        }
    }
}

/// What only looks.
fn read(host: &dyn ServerHost, site: &Site<'_>, method: &str, args: &Args<'_>) -> Answer {
    let (level, id) = (site.level, site.dimension);
    // The detector itself lets no light in.
    let above = [site.pos[0], site.pos[1] + 1, site.pos[2]];
    let darkened = || level.get_sky_darken(host).unwrap_or(0);
    let raining = || level.is_raining(host).unwrap_or(false);
    let thunder = || level.is_thundering(host).unwrap_or(false);
    // ABI 1 exposes the level's day time but not the `visual/moon_phase`
    // environment attribute. Vanilla's moon cycle is one phase per 24,000 ticks.
    let moon = || level.day_time(host).unwrap_or(0).div_euclid(24_000).rem_euclid(8) as u32;
    match method {
        "getBiome" => answer(level.biome_at(host, site.pos)),
        "getBlockLightLevel" => answer(level.brightness(host, LightLayer::Block, above).unwrap_or(0)),
        "getSkyLightLevel" => answer(rules::sky_light(level.brightness(host, LightLayer::Sky, above).unwrap_or(0), darkened())),
        "getDayLightLevel" => answer(rules::day_light(darkened())),
        "getDimension" => answer(rules::dimension(id).1),
        "getDimensionProvider" => answer(rules::dimension(id).0),
        "getDimensionPaN" => answer(id),
        "isDimension" => answer(rules::is_dimension(id, &args.text(0)?)),
        "listDimensions" => answer(Value::list(host.levels().list_levels().into_iter().map(|l| Value::from(l.dimension_id())))),
        "getMoonId" => answer(moon()),
        "getMoonName" => answer(rules::moon_name(moon())),
        "isMoon" => answer(i64::from(moon()) == i64::from(args.whole(0)?)),
        "getTime" => answer(level.day_time(host)),
        "isRaining" => answer(raining()),
        "isThunder" => answer(thunder()),
        "isSunny" => answer(rules::sunny(level.day_time(host), raining(), thunder())),
        "isSlimeChunk" => {
            let chunk = level.chunk_ref(host, [site.pos[0] >> 4, site.pos[2] >> 4]);
            answer(chunk.and_then(|c| c.is_slime_chunk(host)).unwrap_or(false))
        }
        _ => Err(format!("No such method {method}")),
    }
}

fn scan_entities(host: &mut dyn ServerHost, site: &mut Site<'_>, radius: i32) -> Answer {
    if let Err(why) = scan::pay(site, "scanEntities", radius) {
        return refused(why);
    }
    let (from, far) = (site.pos.map(f64::from), f64::from(radius));
    let found = site.level.entities_in(&*host, from.map(|c| c - far), from.map(|c| c + 1.0 + far)).unwrap_or_default();
    answer(Value::list(found.into_iter().filter_map(|e| entity::describe(host, e, from)).collect::<Vec<_>>()))
}
