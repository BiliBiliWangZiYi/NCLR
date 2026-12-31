//! Christmas Village: a snowy Christmas village built once per world around
//! the world spawn, the first time a player comes within [`NEAR`] blocks of it
//! with every chunk it covers loaded. The blocks come from [`plan`], a pure
//! function of the ground's height; this file only reads the world, writes
//! the blocks with one `edit_blocks`, and keeps the world's flag
//! (`<world>/christmas_village/placed`, so the world's backups carry it).
mod plan;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use mod_api::{
    self, BlockEdit, BlockRun, Compound, ConfigPath, DimensionKey, Heightmap, Hooks,
    HostBlockStates, HostSide, LevelRef, LevelTickPostEvent, ServerHost, StatePredicate, Tag,
};

const OVERWORLD: &str = "minecraft:overworld";
/// How close to the spawn a player must be.
const NEAR: f64 = 96.0;
/// The columns read around the spawn: the snow's radius and the trees' leaves.
const READ: i32 = plan::RADIUS + 3;

#[derive(Default)]
struct ChristmasVillage {
    ticks: AtomicU32,
    failures: AtomicU32,
}

#[mod_api::horizon_mod]
impl Hooks for ChristmasVillage {
    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        // Once a second is plenty, and a world that refused the edit thrice is left alone.
        if event.level.dimension() != DimensionKey::OVERWORLD
            || !self
                .ticks
                .fetch_add(1, Ordering::Relaxed)
                .is_multiple_of(20)
            || self.failures.load(Ordering::Relaxed) >= 3
        {
            return;
        }
        // Keep the once-per-world flag in the save-scoped WASM data service:
        // a guest has no filesystem path, while these files travel with the world.
        let Ok(flag) = ConfigPath::new("placed") else {
            return;
        };
        if host.world_data_files().read(&flag).is_ok() {
            return;
        }
        match build(host, event.level) {
            Ok(true) => {
                let _ = host.world_data_files().write(&flag, b"placed\n");
            }
            Ok(false) => {}
            Err(error) => {
                self.failures.fetch_add(1, Ordering::Relaxed);
                log::warn!("Christmas Village could not be built: {error}");
            }
        }
    }
}

#[cfg(test)]
/// The world's flag: present once the village stands.
fn flag_path(world: &Path) -> PathBuf {
    world.join("christmas_village").join("placed")
}

#[cfg(test)]
/// Runs `place` unless the world's flag says the village was built; writes
/// the flag when `place` built it. True when it built it now.
fn place_once(world: &Path, place: impl FnOnce() -> bool) -> bool {
    let flag = flag_path(world);
    if flag.exists() {
        return false;
    }
    if !place() {
        return false;
    }
    if let Some(dir) = flag.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&flag, "placed\n");
    true
}

/// Builds the village when a player is near the spawn and its chunks are
/// loaded. False when it is not the time yet.
fn build(host: &mut dyn ServerHost, level: LevelRef) -> Result<bool, String> {
    let Some(spawn) = level.respawn_data(host) else {
        return Ok(false);
    };
    let [sx, sy, sz] = spawn.pos;
    let near = host.players().server_players().into_iter().any(|player| {
        player.level(host) == Some(level)
            && player
                .entity()
                .position(host)
                .is_some_and(|at| (at[0] - f64::from(sx)).hypot(at[2] - f64::from(sz)) < NEAR)
    });
    if !near {
        return Ok(false);
    }
    let loaded = ((sx - READ) >> 4..=(sx + READ) >> 4).all(|cx| {
        ((sz - READ) >> 4..=(sz + READ) >> 4)
            .all(|cz| level.is_loaded(host, [cx << 4, sy, cz << 4]))
    });
    if !loaded {
        return Ok(false);
    }
    let columns: Vec<(i32, i32)> = (sx - READ..=sx + READ)
        .flat_map(|x| (sz - READ..=sz + READ).map(move |z| (x, z)))
        .collect();
    let top = host.surface_heights(OVERWORLD, &columns, Heightmap::MotionBlockingNoLeaves)?;
    let floor = host.surface_heights(OVERWORLD, &columns, Heightmap::OceanFloor)?;
    // Heightmaps give the first free y: the ground is the block under it. A
    // column whose top is above its ocean floor is under water or lava.
    let mut ground = HashMap::with_capacity(columns.len());
    for ((column, top), floor) in columns.iter().zip(top).zip(floor) {
        let (Some(top), Some(floor)) = (top, floor) else {
            return Ok(false);
        };
        ground.insert(*column, (top - 1, top > floor));
    }
    let at_spawn = ground[&(sx, sz)].0;
    let height = |x: i32, z: i32| ground.get(&(x, z)).map_or(at_spawn, |g| g.0);
    let blocks = plan::village_blocks(height, (sx, sz));
    let wet = |x: i32, z: i32| ground.get(&(x, z)).is_some_and(|g| g.1);
    let edit = edit(host, &blocks, wet)?;
    host.edit_blocks(OVERWORLD, &edit)?;
    for (profession, [x, y, z]) in plan::villagers(height, (sx, sz)) {
        let at = [f64::from(x) + 0.5, f64::from(y) + 0.1, f64::from(z) + 0.5];
        let _ = host.summon(OVERWORLD, "minecraft:villager", at, villager(profession));
    }
    Ok(true)
}

/// A villager of the snow who already has a trade and never despawns.
fn villager(profession: &str) -> Compound {
    let mut data = Compound::new();
    data.insert("type".into(), Tag::String("minecraft:snow".into()));
    data.insert(
        "profession".into(),
        Tag::String(format!("minecraft:{profession}").as_str().into()),
    );
    data.insert("level".into(), Tag::Int(1));
    let mut nbt = Compound::new();
    nbt.insert("VillagerData".into(), Tag::Compound(data));
    nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
    nbt
}

/// One bulk edit for the blocks: soft ones only over air, and none of them
/// on water or lava.
fn edit(
    host: &dyn ServerHost,
    blocks: &[plan::Placed],
    wet: impl Fn(i32, i32) -> bool,
) -> Result<BlockEdit, String> {
    let mut edit = BlockEdit::default();
    let air = host
        .block_state_id("minecraft:air")
        .ok_or("no air block")?
        .block();
    let air = StatePredicate::block(&host.block_states(), air, &[])
        .map_err(|error| format!("{error:?}"))?;
    edit.filters.push(air);
    let mut ids: HashMap<&str, u32> = HashMap::new();
    for b in blocks {
        if b.soft && wet(b.pos[0], b.pos[2]) {
            continue;
        }
        let block = match ids.get(b.state) {
            Some(&id) => id,
            None => {
                let state = host
                    .block_state_id(b.state)
                    .ok_or_else(|| format!("unknown block {}", b.state))?;
                let id = edit.palette.len() as u32;
                edit.palette.push(state);
                ids.insert(b.state, id);
                id
            }
        };
        edit.runs.push(BlockRun {
            x: b.pos[0],
            z: b.pos[2],
            y: b.pos[1],
            height: 1,
            surface: None,
            block,
            only: b.soft.then_some(0),
        });
    }
    Ok(edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_village_is_built_once_per_world() {
        let world =
            std::env::temp_dir().join(format!("christmas_village_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&world);
        std::fs::create_dir_all(&world).unwrap();
        let mut built = 0;
        let mut try_build = || {
            place_once(&world, || {
                built += 1;
                true
            })
        };
        assert!(try_build());
        assert!(!try_build());
        assert_eq!(built, 1);
        std::fs::remove_dir_all(&world).unwrap();
    }
}
