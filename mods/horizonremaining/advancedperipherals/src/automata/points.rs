//! The End core's points: places it can go back to.

use mod_api::{Compound, ServerHost, Tag};
use mainframe::computers::addon::{Site, Value};

use super::rules::{MAX_POINTS, WARP, distance};
use super::work::{keep, kept, rate, work};
use super::Core;
use crate::shared::{nbt, table};

const POINTS: &str = "points";
const DIMENSION: &str = "dimension";

fn all(site: &mut Site<'_>) -> Compound {
    match kept(site, POINTS) {
        Some(Tag::Compound(all)) => all,
        _ => Compound::new(),
    }
}

/// A point's place, in this dimension.
fn place(site: &mut Site<'_>, name: &str) -> Result<[i32; 3], String> {
    let all = all(site);
    let Some(Tag::Compound(point)) = all.get(&name.into()) else { return Err(format!("There's no point {name}")) };
    let part = |key: &str| if let Some(Tag::Int(n)) = point.get(&key.into()) { Ok(*n) } else { Err("The point is broken") };
    if !matches!(point.get(&DIMENSION.into()), Some(Tag::String(d)) if d.to_string_lossy() == site.dimension) {
        return Err("The point is in another dimension".into());
    }
    Ok([part("x")?, part("y")?, part("z")?])
}

pub fn list(site: &mut Site<'_>) -> Value {
    nbt::compound(&all(site))
}

pub fn save(site: &mut Site<'_>, name: &str) -> Result<(), String> {
    let mut all = all(site);
    if all.len() >= MAX_POINTS && !all.contains_key(&name.into()) {
        return Err(format!("Can't have more than {MAX_POINTS} points"));
    }
    let here = table([("x", site.pos[0].into()), ("y", site.pos[1].into()), ("z", site.pos[2].into()), (DIMENSION, site.dimension.into())]);
    all.insert(name.into(), Tag::Compound(nbt::from_table(&here)?));
    keep(site, POINTS, Some(Tag::Compound(all)));
    Ok(())
}

pub fn delete(site: &mut Site<'_>, name: &str) -> Result<(), String> {
    let mut all = all(site);
    all.remove(&name.into()).ok_or_else(|| format!("There's no point {name}"))?;
    keep(site, POINTS, (!all.is_empty()).then_some(Tag::Compound(all)));
    Ok(())
}

pub fn far(site: &mut Site<'_>, name: &str) -> Result<u32, String> {
    Ok(distance(site.pos, place(site, name)?))
}

pub fn estimate(site: &mut Site<'_>, core: &Core, name: &str) -> Result<u32, String> {
    let rate = rate(site).min(core.max_rate);
    Ok(WARP.cost(far(site, name)?, rate))
}

pub fn warp(host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core, name: &str) -> Result<(), String> {
    let to = place(site, name)?;
    let blocks = distance(site.pos, to);
    if blocks == 0 {
        return Err("Already there".into());
    }
    work(host, site, core, WARP, blocks, |host, site| site.warp(host, to))
}
