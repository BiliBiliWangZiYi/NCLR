//! Horizon port of Mob Grinding Utils (`mob_grinding_utils`).
//!
//! Pure domain rules, constants, math, and state machines live in `rules.rs`
//! (zero Horizon types, tested in `tests/logic/`).
//! Horizon 0342a42 host glue lives here and in `game.rs`.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    AbsorptionHopperState, BlockCoord, EntitySpawnerState, Facing, FanState, FluidTank, Rng,
    WorldState, XpMath, XpSolidifierState, XpTapState, ALL_BLOCKS, ALL_ITEMS, BOTTLE_XP_MB,
    CONVEYOR_SPEED, DIRT_TICK_INTERVAL, FAN_MAX_UPGRADES, HOPPER_TANK_CAPACITY_MB,
    JUMBO_TANK_CAPACITY_MB, MASHER_MAX_UPGRADES, MOD_ID, SAW_TICK_INTERVAL,
    SINK_TANK_CAPACITY_MB, SOLIDIFIER_TANK_CAPACITY_MB, SOLID_XP_BABY_VALUE, SPIKES_DAMAGE,
    TANK_CAPACITY_MB, XP_ORB_DEFAULT_MB,
};
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &[
    "mgu info",
    "mgu stats",
    "mgu xp <amount:integer>",
    "mgu tank <x:integer> <y:integer> <z:integer>",
    "mgu fill_tank <x:integer> <y:integer> <z:integer> <mb:integer>",
    "mgu behead <mob:id>",
];

#[derive(Default)]
struct ModState {
    world: Mutex<WorldState>,
    tick: Mutex<u64>,
    rng: Mutex<Option<Rng>>,
}

impl ModState {
    fn next_rng<R>(&self, f: impl FnOnce(&mut Rng) -> R) -> R {
        let mut guard = game::lock(&self.rng);
        let rng = guard.get_or_insert_with(|| Rng::new(0x4D47_555F_2604_0001));
        f(rng)
    }
}

/// Block part attached to Iron Spikes (`entity_inside` hurt + wither/dragon immune).
struct SpikesPart;

#[mod_api::horizon_part]
impl BlockPart for SpikesPart {
    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        event.effects.run_after(
            InsideEffect::Freeze,
            EntityWrite::Hurt {
                source: None,
                amount: SPIKES_DAMAGE,
            },
        );
    }

    fn can_entity_destroy(&self, _host: &dyn Host, _event: &mut CanEntityDestroyEvent) -> Option<bool> {
        Some(false)
    }
}

/// Block part attached to Entity Conveyor (`entity_inside` push + wither/dragon immune).
struct ConveyorPart;

#[mod_api::horizon_part]
impl BlockPart for ConveyorPart {
    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        let push = rules::conveyor_push_vector(Facing::North);
        debug_assert!((push[2] + CONVEYOR_SPEED).abs() < 1e-9);
        event.effects.run_after(InsideEffect::Freeze, EntityWrite::Push(push));
    }

    fn can_entity_destroy(&self, _host: &dyn Host, _event: &mut CanEntityDestroyEvent) -> Option<bool> {
        Some(false)
    }
}

/// Block part attached to Dreadful / Delightful Dirt (tracks coords for `server_tick` spawning).
struct DirtPart {
    state: Arc<ModState>,
    hostile: bool,
}

#[mod_api::horizon_part]
impl BlockPart for DirtPart {
    fn on_place(&self, _level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) -> Flow {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        game::lock(&self.state.world)
            .dirt_blocks
            .insert(key, self.hostile);
        Flow::Continue
    }

    fn remove_block(&self, _level: &dyn LevelHost, event: &mut RemoveBlockEvent) -> Option<BlockState> {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        game::lock(&self.state.world).dirt_blocks.remove(&key);
        None
    }

    fn random_tick(&self, _level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        game::lock(&self.state.world)
            .dirt_blocks
            .entry(key)
            .or_insert(self.hostile);
        Flow::Continue
    }

    fn can_entity_destroy(&self, _host: &dyn Host, _event: &mut CanEntityDestroyEvent) -> Option<bool> {
        Some(false)
    }
}

/// Block part for MGU machines & utilities (auto-registers/cleans state on place/remove).
struct MachinePart {
    state: Arc<ModState>,
    path: &'static str,
}

#[mod_api::horizon_part]
impl BlockPart for MachinePart {
    fn on_place(&self, _level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) -> Flow {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        game::lock(&self.state.world).register_placed_block(self.path, key);
        Flow::Continue
    }

    fn remove_block(&self, _level: &dyn LevelHost, event: &mut RemoveBlockEvent) -> Option<BlockState> {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        game::lock(&self.state.world).remove_placed_block(&key);
        None
    }

    fn can_entity_destroy(&self, _host: &dyn Host, _event: &mut CanEntityDestroyEvent) -> Option<bool> {
        Some(false)
    }
}

/// Block part making decorative MGU blocks wither/dragon immune.
struct ImmunePart;

#[mod_api::horizon_part]
impl BlockPart for ImmunePart {
    fn can_entity_destroy(&self, _host: &dyn Host, _event: &mut CanEntityDestroyEvent) -> Option<bool> {
        Some(false)
    }
}

/// Mob Grinding Utils Horizon mod entry point.
#[derive(Default)]
pub struct MobGrindingUtils {
    state: Arc<ModState>,
}

impl MobGrindingUtils {
    fn coord(dim: &str, pos: [i32; 3]) -> BlockCoord {
        (dim.to_owned(), pos)
    }

    fn execute_command(&self, host: &mut dyn ServerHost, command: &str) -> Option<String> {
        let dim = if command.starts_with("mgu tank ") || command.starts_with("mgu fill_tank ") {
            host.dimension().to_owned()
        } else {
            String::new()
        };
        let block_cap = if command.starts_with("mgu fill_tank ") {
            let parts: Vec<&str> = command.split_whitespace().collect();
            if let (Ok(x), Ok(y), Ok(z)) = (
                parts.get(2).unwrap_or(&"").parse::<i32>(),
                parts.get(3).unwrap_or(&"").parse::<i32>(),
                parts.get(4).unwrap_or(&"").parse::<i32>(),
            ) {
                host.level(&dim)
                    .and_then(|lvl| lvl.block(host, [x, y, z]))
                    .and_then(|b| Self::tank_capacity_for(game::block_id(host, b)))
            } else {
                None
            }
        } else {
            None
        };
        self.execute_command_in(&dim, command, block_cap)
    }

    fn execute_command_in(
        &self,
        dim: &str,
        command: &str,
        default_tank_cap: Option<u32>,
    ) -> Option<String> {
        let parts: Vec<&str> = command.split_whitespace().collect();
        if parts.first().copied() != Some("mgu") {
            return None;
        }
        match parts.get(1).copied() {
            Some("info") => Some(format!(
                "Mob Grinding Utils ({MOD_ID}): {} blocks, {} items, 1 fluid (fluid_xp), {} tracked machines",
                ALL_BLOCKS.len(),
                ALL_ITEMS.len(),
                game::lock(&self.state.world).total_machines()
            )),
            Some("stats") => {
                let w = game::lock(&self.state.world);
                Some(format!(
                    "MGU stats: tanks={} fans={} saws={} hoppers={} taps={} solidifiers={} spawners={} inhibitors={} mufflers={} dirt={} saw_kills={} inhibited={} muffled={}",
                    w.tanks.len(),
                    w.fans.len(),
                    w.saws.len(),
                    w.hoppers.len(),
                    w.taps.len(),
                    w.solidifiers.len(),
                    w.spawners.len(),
                    w.ender_inhibitors.len(),
                    w.wither_mufflers.len() + w.dragon_mufflers.len(),
                    w.dirt_blocks.len(),
                    w.saw_kills,
                    w.teleports_inhibited,
                    w.sounds_muffled
                ))
            }
            Some("xp") => {
                let amt: i64 = parts.get(2)?.parse().ok()?;
                if amt < 0 {
                    return Some("XP amount must be non-negative.".to_owned());
                }
                let xp = amt.min(i64::from(u32::MAX / 20)) as u32;
                let mb = XpMath::xp_to_mb(xp);
                let lvl = XpMath::level_for_xp(i64::from(xp));
                let babies = xp / SOLID_XP_BABY_VALUE;
                let bottles = mb / BOTTLE_XP_MB;
                Some(format!(
                    "{xp} XP = {mb} mB Fluid XP (lvl {lvl}, {babies} jelly babies, {bottles} XP bottles)"
                ))
            }
            Some("tank") => {
                let x: i32 = parts.get(2)?.parse().ok()?;
                let y: i32 = parts.get(3)?.parse().ok()?;
                let z: i32 = parts.get(4)?.parse().ok()?;
                let w = game::lock(&self.state.world);
                let key = (dim.to_owned(), [x, y, z]);
                match w.tanks.get(&key) {
                    Some(t) => Some(format!(
                        "Tank at ({x}, {y}, {z}): {}/{} mB ({}%, {} XP)",
                        t.amount_mb,
                        t.capacity_mb,
                        t.fill_pct(),
                        XpMath::mb_to_xp(t.amount_mb)
                    )),
                    None => Some(format!("No tracked MGU tank at ({x}, {y}, {z}).")),
                }
            }
            Some("fill_tank") => {
                let x: i32 = parts.get(2)?.parse().ok()?;
                let y: i32 = parts.get(3)?.parse().ok()?;
                let z: i32 = parts.get(4)?.parse().ok()?;
                let mb: u32 = parts.get(5)?.parse().ok()?;
                let cap = default_tank_cap.unwrap_or(TANK_CAPACITY_MB);
                let mut w = game::lock(&self.state.world);
                let key = (dim.to_owned(), [x, y, z]);
                let tank = w.tanks.entry(key).or_insert_with(|| FluidTank::new(cap));
                let added = tank.fill(mb);
                Some(format!(
                    "Filled tank at ({x}, {y}, {z}) with {added} mB -> {}/{} mB",
                    tank.amount_mb, tank.capacity_mb
                ))
            }
            Some("behead") => {
                let mob = parts.get(2).copied()?;
                match rules::beheading_drop(mob) {
                    Some(head) => Some(format!(
                        "Beheading {mob} -> {head} (10% per upgrade, up to {}%)",
                        MASHER_MAX_UPGRADES * 10
                    )),
                    None => Some(format!("No vanilla beheading recipe for {mob}.")),
                }
            }
            _ => None,
        }
    }

    fn tank_capacity_for(block_id: &str) -> Option<u32> {
        match block_id {
            "mob_grinding_utils:tank" => Some(TANK_CAPACITY_MB),
            "mob_grinding_utils:jumbo_tank" => Some(JUMBO_TANK_CAPACITY_MB),
            "mob_grinding_utils:tank_sink" => Some(SINK_TANK_CAPACITY_MB),
            _ => None,
        }
    }

    fn is_tracked_machine(path: &str) -> bool {
        matches!(
            path,
            "fan"
                | "saw"
                | "absorption_hopper"
                | "tank"
                | "tank_sink"
                | "jumbo_tank"
                | "xp_tap"
                | "wither_muffler"
                | "dragon_muffler"
                | "ender_inhibitor_on"
                | "ender_inhibitor_off"
                | "xpsolidifier"
                | "entity_spawner"
        )
    }

    fn tick_fan(&self, host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], level: LevelRef) {
        let block_facing = level
            .block_property(host, pos, "facing")
            .and_then(|s| Facing::from_name(&s));
        let fan = {
            let mut w = game::lock(&self.state.world);
            let entry = w
                .fans
                .entry(Self::coord(dim, pos))
                .or_insert_with(|| FanState::new(block_facing.unwrap_or(Facing::North)));
            if let Some(f) = block_facing {
                entry.facing = f;
            }
            entry.clone()
        };
        if !fan.active {
            return;
        }
        let aabb = fan.aabb(pos);
        let push = fan.push_vector();
        let Some(entities) = level.entities_in(host, aabb.min, aabb.max) else {
            return;
        };
        for entity in entities {
            let _ = entity.push(host, push);
        }
    }

    fn tick_saw(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        pos: [i32; 3],
        level: LevelRef,
        now: u64,
    ) {
        if !now.is_multiple_of(SAW_TICK_INTERVAL) {
            return;
        }
        let saw = {
            let mut w = game::lock(&self.state.world);
            w.saws.entry(Self::coord(dim, pos)).or_default().clone()
        };
        if !saw.active {
            return;
        }
        let min = [
            f64::from(pos[0]) - 0.0625,
            f64::from(pos[1]) - 0.0625,
            f64::from(pos[2]) - 0.0625,
        ];
        let max = [
            f64::from(pos[0]) + 1.0625,
            f64::from(pos[1]) + 1.0625,
            f64::from(pos[2]) + 1.0625,
        ];
        let Some(entities) = level.entities_in(host, min, max) else {
            return;
        };
        let burn_ticks = (saw.burn_seconds() * 20) as i32;
        let saw_coord = Self::coord(dim, pos);
        for entity in entities {
            let Some(kind_key) = entity.kind(host) else {
                continue;
            };
            let kind = kind_key.id(host);
            if kind.is_empty() || kind == "minecraft:item" || kind == "minecraft:experience_orb" {
                continue;
            }
            let dmg = saw.compute_damage(&kind);
            if burn_ticks > 0 {
                let _ = entity.set_remaining_fire_ticks(host, burn_ticks);
            }
            game::lock(&self.state.world)
                .recent_saw_hits
                .insert(entity.id(), saw_coord.clone());
            let _ = entity.hurt(host, "mob_grinding_utils:spikes", dmg, None, None);
        }
    }

    fn tick_hopper(&self, host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], level: LevelRef) {
        let radius = {
            let mut w = game::lock(&self.state.world);
            let h = w.hoppers.entry(Self::coord(dim, pos)).or_default();
            // Push buffered Fluid XP into any adjacent tracked MGU tank.
            if h.tank.amount_mb > 0 {
                let mut buffered = h.tank.amount_mb;
                for f in [
                    Facing::Down,
                    Facing::Up,
                    Facing::North,
                    Facing::South,
                    Facing::West,
                    Facing::East,
                ] {
                    let d = f.offset();
                    let npos = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
                    if let Some(tank) = w.tanks.get_mut(&Self::coord(dim, npos)) {
                        let moved = tank.fill(buffered);
                        buffered = buffered.saturating_sub(moved);
                        if buffered == 0 {
                            break;
                        }
                    }
                }
                if let Some(h_mut) = w.hoppers.get_mut(&Self::coord(dim, pos)) {
                    h_mut.tank.amount_mb = buffered;
                }
            }
            w.hoppers
                .get(&Self::coord(dim, pos))
                .map(AbsorptionHopperState::radius)
                .unwrap_or(rules::HOPPER_BASE_RADIUS)
        };
        let cx = f64::from(pos[0]) + 0.5;
        let cy = f64::from(pos[1]) + 0.5;
        let cz = f64::from(pos[2]) + 0.5;
        let min = [cx - radius, cy - radius, cz - radius];
        let max = [cx + radius, cy + radius, cz + radius];
        let Some(entities) = level.entities_in(host, min, max) else {
            return;
        };
        for entity in entities {
            let Some(kind_key) = entity.kind(host) else {
                continue;
            };
            if kind_key.id(host) != "minecraft:experience_orb" {
                continue;
            }
            let can_fit = game::lock(&self.state.world)
                .hoppers
                .get(&Self::coord(dim, pos))
                .is_some_and(|h| h.tank.space_mb() >= XP_ORB_DEFAULT_MB);
            if can_fit && entity.remove(host, RemovalReason::Discarded) {
                if let Some(h) = game::lock(&self.state.world).hoppers.get_mut(&Self::coord(dim, pos)) {
                    let _ = h.tank.fill(XP_ORB_DEFAULT_MB);
                }
            }
        }
    }

    fn tick_xp_tap(&self, host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], level: LevelRef) {
        let poured_xp = {
            let mut w = game::lock(&self.state.world);
            let tap = w.taps.entry(Self::coord(dim, pos)).or_default().clone();
            if !tap.active {
                return;
            }
            let mut poured = 0u32;
            for f in [
                Facing::North,
                Facing::South,
                Facing::West,
                Facing::East,
                Facing::Up,
            ] {
                let d = f.offset();
                let npos = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
                if let Some(tank) = w.tanks.get_mut(&Self::coord(dim, npos)) {
                    poured = tap.pour_tick(tank);
                    if poured > 0 {
                        break;
                    }
                }
            }
            poured
        };
        if poured_xp > 0 {
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.125, f64::from(pos[2]) + 0.5];
            let _ = level.spawn_mob(host, "minecraft:experience_orb", at, SpawnReason::Command);
        }
    }

    fn tick_solidifier(&self, host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], level: LevelRef) {
        let produced = {
            let mut w = game::lock(&self.state.world);
            w.solidifiers.entry(Self::coord(dim, pos)).or_default().tick()
        };
        if produced {
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.1, f64::from(pos[2]) + 0.5];
            game::drop_item(host, level, at, "mob_grinding_utils:solid_xp_baby", 1);
        }
    }

    fn tick_spawner(&self, host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], level: LevelRef) {
        let spawned = {
            let mut w = game::lock(&self.state.world);
            let spawner = w.spawners.entry(Self::coord(dim, pos)).or_default();
            spawner.tick().map(|e| (e, spawner.spawn_radius()))
        };
        if let Some((entity_id, (rx, _ry))) = spawned {
            let (ox, oz) = self.state.next_rng(|r| {
                let span = (rx * 2 + 1).max(1) as usize;
                let dx = r.next_index(span) as i32 - rx;
                let dz = r.next_index(span) as i32 - rx;
                (dx, dz)
            });
            let at = [
                f64::from(pos[0] + ox) + 0.5,
                f64::from(pos[1] + 1),
                f64::from(pos[2] + oz) + 0.5,
            ];
            let _ = game::spawn_mob(host, level, &entity_id, at);
        }
    }

    fn tick_dirt(&self, host: &mut dyn ServerHost, _dim: &str, pos: [i32; 3], hostile: bool, level: LevelRef) {
        let above = [pos[0], pos[1] + 1, pos[2]];
        let block_light = level.brightness(host, LightLayer::Block, above).unwrap_or(0).clamp(0, 15) as u8;
        let sky_light = level.brightness(host, LightLayer::Sky, above).unwrap_or(0).clamp(0, 15) as u8;
        let light = block_light.max(sky_light);
        let min = [
            f64::from(pos[0]) - 2.0,
            f64::from(pos[1]),
            f64::from(pos[2]) - 2.0,
        ];
        let max = [
            f64::from(pos[0]) + 3.0,
            f64::from(pos[1]) + 3.0,
            f64::from(pos[2]) + 3.0,
        ];
        let nearby = level
            .entities_in(host, min, max)
            .map(|list| list.len())
            .unwrap_or(0);
        let chosen = self.state.next_rng(|r| {
            if hostile {
                rules::dreadful_dirt_spawn(light, nearby, r)
            } else {
                rules::delightful_dirt_spawn(light, nearby, r)
            }
        });
        if let Some(mob_id) = chosen {
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1] + 1), f64::from(pos[2]) + 0.5];
            let _ = game::spawn_mob(host, level, mob_id, at);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_block_click(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        pos: [i32; 3],
        player: u128,
        held_id: &str,
        block_name: &str,
        level: LevelRef,
    ) -> bool {
        let drop_pos = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 1.0,
            f64::from(pos[2]) + 0.5,
        ];

        // Rotten / Golden Egg -> convert 5x5 patch into Dreadful / Delightful Dirt.
        if held_id == "mob_grinding_utils:rotten_egg"
            || held_id == "mob_grinding_utils:golden_egg"
        {
            let is_cursed = held_id.ends_with("rotten_egg");
            let target = if is_cursed {
                "mob_grinding_utils:dreadful_dirt"
            } else {
                "mob_grinding_utils:delightful_dirt"
            };
            let mut placed = 0u32;
            for [dx, dy, dz] in rules::egg_patch_offsets() {
                let np = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if game::set_block(host, level, np, target) {
                    game::lock(&self.state.world)
                        .dirt_blocks
                        .insert(Self::coord(dim, np), is_cursed);
                    placed += 1;
                }
            }
            if placed > 0 {
                game::consume_selected_item(host, level, player, held_id, None, drop_pos);
            }
            game::tell(host, player, format!("Converted {placed} blocks to {target}."));
            return true;
        }

        // Tanks: deposit XP bucket / jelly baby, fill glass bottle (200 mB), or inspect.
        if let Some(cap) = Self::tank_capacity_for(block_name) {
            let key = Self::coord(dim, pos);
            let mut consume: Option<(&str, Option<&str>)> = None;
            let mut give_bottle = false;
            let msg = {
                let mut w = game::lock(&self.state.world);
                let tank = w.tanks.entry(key).or_insert_with(|| FluidTank::new(cap));
                match held_id {
                    "mob_grinding_utils:fluid_xp_bucket" => {
                        let added = tank.fill(1_000);
                        if added > 0 {
                            consume = Some(("mob_grinding_utils:fluid_xp_bucket", Some("minecraft:bucket")));
                        }
                        format!("Added {added} mB Fluid XP -> {}/{} mB.", tank.amount_mb, tank.capacity_mb)
                    }
                    "mob_grinding_utils:solid_xp_baby" => {
                        let added = tank.fill(rules::SOLID_XP_BABY_FLUID_MB);
                        if added > 0 {
                            consume = Some(("mob_grinding_utils:solid_xp_baby", None));
                        }
                        format!("Dissolved Jelly Baby (+{added} mB) -> {}/{} mB.", tank.amount_mb, tank.capacity_mb)
                    }
                    "minecraft:glass_bottle" => {
                        if tank.fill_xp_bottle() {
                            consume = Some(("minecraft:glass_bottle", None));
                            give_bottle = true;
                            "Filled Experience Bottle (-200 mB Fluid XP).".to_owned()
                        } else {
                            format!("Need {BOTTLE_XP_MB} mB Fluid XP (have {} mB).", tank.amount_mb)
                        }
                    }
                    _ => format!(
                        "Fluid XP Tank: {}/{} mB ({}%, {} XP).",
                        tank.amount_mb,
                        tank.capacity_mb,
                        tank.fill_pct(),
                        XpMath::mb_to_xp(tank.amount_mb)
                    ),
                }
            };
            if let Some((exp, repl)) = consume {
                game::consume_selected_item(host, level, player, exp, repl, drop_pos);
            }
            if give_bottle {
                game::drop_item(host, level, drop_pos, "minecraft:experience_bottle", 1);
            }
            game::tell(host, player, msg);
            return true;
        }

        // Fan: install upgrade or toggle.
        if block_name == "mob_grinding_utils:fan" {
            let mut installed = false;
            let msg = {
                let mut w = game::lock(&self.state.world);
                let fan = w.fans.entry(Self::coord(dim, pos)).or_insert_with(|| FanState::new(Facing::North));
                if fan.add_upgrade(held_id) {
                    installed = true;
                    format!(
                        "Installed fan upgrade (width={}, height={}, speed={}, max={FAN_MAX_UPGRADES}).",
                        fan.width_upgrades, fan.height_upgrades, fan.speed_upgrades
                    )
                } else {
                    fan.active = !fan.active;
                    format!("Fan {}.", if fan.active { "enabled" } else { "disabled" })
                }
            };
            if installed {
                game::consume_selected_item(host, level, player, held_id, None, drop_pos);
            }
            game::tell(host, player, msg);
            return true;
        }

        // Saw: install upgrade or toggle.
        if block_name == "mob_grinding_utils:saw" {
            let mut installed = false;
            let msg = {
                let mut w = game::lock(&self.state.world);
                let saw = w.saws.entry(Self::coord(dim, pos)).or_default();
                if saw.add_upgrade(held_id) {
                    installed = true;
                    format!(
                        "Installed saw upgrade (sharp={} smite={} arth={} fire={} loot={} behead={}).",
                        saw.upgrades.sharpness,
                        saw.upgrades.smite,
                        saw.upgrades.arthropod,
                        saw.upgrades.fire,
                        saw.upgrades.looting,
                        saw.upgrades.beheading
                    )
                } else {
                    saw.active = !saw.active;
                    format!("Mob Masher {}.", if saw.active { "enabled" } else { "disabled" })
                }
            };
            if installed {
                game::consume_selected_item(host, level, player, held_id, None, drop_pos);
            }
            game::tell(host, player, msg);
            return true;
        }

        // Absorption Hopper: upgrade or report.
        if block_name == "mob_grinding_utils:absorption_hopper" {
            let mut installed = false;
            let msg = {
                let mut w = game::lock(&self.state.world);
                let h = w
                    .hoppers
                    .entry(Self::coord(dim, pos))
                    .or_insert_with(AbsorptionHopperState::default);
                if held_id == "mob_grinding_utils:absorption_upgrade" && h.add_upgrade() {
                    installed = true;
                    format!("Absorption Hopper radius upgraded to {:.1} blocks.", h.radius())
                } else {
                    format!(
                        "Absorption Hopper: radius={:.1}m tank={}/{} mB.",
                        h.radius(),
                        h.tank.amount_mb,
                        HOPPER_TANK_CAPACITY_MB
                    )
                }
            };
            if installed {
                game::consume_selected_item(host, level, player, held_id, None, drop_pos);
            }
            game::tell(host, player, msg);
            return true;
        }

        // XP Tap: toggle pouring.
        if block_name == "mob_grinding_utils:xp_tap" {
            let active = {
                let mut w = game::lock(&self.state.world);
                let tap = w.taps.entry(Self::coord(dim, pos)).or_insert_with(XpTapState::default);
                tap.active = !tap.active;
                tap.active
            };
            game::tell(host, player, format!("XP Tap {}.", if active { "opened" } else { "closed" }));
            return true;
        }

        // XP Solidifier: mould, speed upgrade, bucket deposit, or toggle.
        if block_name == "mob_grinding_utils:xpsolidifier" {
            let mut consume: Option<(&str, Option<&str>)> = None;
            let msg = {
                let mut w = game::lock(&self.state.world);
                let s = w
                    .solidifiers
                    .entry(Self::coord(dim, pos))
                    .or_insert_with(XpSolidifierState::default);
                if held_id == "mob_grinding_utils:solid_xp_mould_baby" {
                    s.has_baby_mould = true;
                    consume = Some(("mob_grinding_utils:solid_xp_mould_baby", None));
                    "Installed Jelly Baby Mould in XP Solidifier.".to_owned()
                } else if held_id == "mob_grinding_utils:xp_solidifier_upgrade" && s.add_upgrade() {
                    consume = Some(("mob_grinding_utils:xp_solidifier_upgrade", None));
                    format!("XP Solidifier speed upgraded ({}x).", s.speed_per_tick())
                } else if held_id == "mob_grinding_utils:fluid_xp_bucket" {
                    let added = s.tank.fill(1_000);
                    if added > 0 {
                        consume = Some(("mob_grinding_utils:fluid_xp_bucket", Some("minecraft:bucket")));
                    }
                    format!("Added {added} mB to XP Solidifier ({}/{} mB).", s.tank.amount_mb, SOLIDIFIER_TANK_CAPACITY_MB)
                } else {
                    s.active = !s.active;
                    format!(
                        "XP Solidifier {} (mould={}, tank={}/{} mB, speed={}x).",
                        if s.active { "enabled" } else { "disabled" },
                        s.has_baby_mould,
                        s.tank.amount_mb,
                        SOLIDIFIER_TANK_CAPACITY_MB,
                        s.speed_per_tick()
                    )
                }
            };
            if let Some((exp, repl)) = consume {
                game::consume_selected_item(host, level, player, exp, repl, drop_pos);
            }
            game::tell(host, player, msg);
            return true;
        }

        // Entity Spawner: swab binding, upgrade, or toggle.
        if block_name == "mob_grinding_utils:entity_spawner" {
            let mut consumed = false;
            let msg = {
                let mut w = game::lock(&self.state.world);
                let swab = w.swabbed_by_player.get(&player).cloned();
                let sp = w
                    .spawners
                    .entry(Self::coord(dim, pos))
                    .or_insert_with(EntitySpawnerState::default);
                if held_id == "mob_grinding_utils:mob_swab_used" {
                    if let Some(target) = swab {
                        sp.entity_id = Some(target.clone());
                        consumed = true;
                        format!("Bound Entity Spawner to {target}.")
                    } else {
                        "Swab a mob first with a Mob Swab.".to_owned()
                    }
                } else if sp.add_upgrade(held_id) {
                    consumed = true;
                    let (rx, ry) = sp.spawn_radius();
                    format!("Entity Spawner range upgraded (xz={rx}, y={ry}).")
                } else {
                    sp.active = !sp.active;
                    format!(
                        "Entity Spawner {} (entity={:?}).",
                        if sp.active { "enabled" } else { "disabled" },
                        sp.entity_id
                    )
                }
            };
            if consumed {
                game::consume_selected_item(host, level, player, held_id, None, drop_pos);
            }
            game::tell(host, player, msg);
            return true;
        }

        // Ender Inhibitor toggle.
        if block_name == "mob_grinding_utils:ender_inhibitor_on"
            || block_name == "mob_grinding_utils:ender_inhibitor_off"
        {
            let next_on = block_name.ends_with("_off");
            game::lock(&self.state.world).ender_inhibitors.insert(Self::coord(dim, pos), next_on);
            let next_block = if next_on {
                "mob_grinding_utils:ender_inhibitor_on"
            } else {
                "mob_grinding_utils:ender_inhibitor_off"
            };
            let _ = game::set_block(host, level, pos, next_block);
            game::tell(host, player, format!("Ender Inhibitor {}.", if next_on { "ON" } else { "OFF" }));
            return true;
        }

        // Wither / Dragon Muffler toggle.
        if block_name == "mob_grinding_utils:wither_muffler" {
            let active = {
                let mut w = game::lock(&self.state.world);
                let e = w.wither_mufflers.entry(Self::coord(dim, pos)).or_insert(true);
                *e = !*e;
                *e
            };
            game::tell(host, player, format!("Wither Muffler {}.", if active { "ON" } else { "OFF" }));
            return true;
        }
        if block_name == "mob_grinding_utils:dragon_muffler" {
            let active = {
                let mut w = game::lock(&self.state.world);
                let e = w.dragon_mufflers.entry(Self::coord(dim, pos)).or_insert(true);
                *e = !*e;
                *e
            };
            game::tell(host, player, format!("Dragon Muffler {}.", if active { "ON" } else { "OFF" }));
            return true;
        }

        false
    }
}

#[mod_api::horizon_mod]
impl Hooks for MobGrindingUtils {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        for &path in ALL_BLOCKS {
            let full = format!("{MOD_ID}:{path}");
            let key = r.block_key(&full);
            match path {
                "spikes" => {
                    r.block_part(key, SpikesPart);
                }
                "entity_conveyor" => {
                    r.block_part(key, ConveyorPart);
                }
                "dreadful_dirt" => {
                    r.block_part(key, DirtPart { state: self.state.clone(), hostile: true });
                }
                "delightful_dirt" => {
                    r.block_part(key, DirtPart { state: self.state.clone(), hostile: false });
                }
                p if Self::is_tracked_machine(p) => {
                    r.block_part(key, MachinePart { state: self.state.clone(), path: p });
                }
                _ => {
                    r.block_part(key, ImmunePart);
                }
            }
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let mut tokens: Vec<String> = event.command.literals.clone();
        for arg in &event.command.arguments {
            let s = match &arg.value {
                CommandArgumentValue::Integer(n) => n.to_string(),
                CommandArgumentValue::Long(n) => n.to_string(),
                CommandArgumentValue::Id(id) => format!("{id}"),
                CommandArgumentValue::String(s) => s.clone(),
                _ => continue,
            };
            tokens.push(s);
        }
        let cmd_str = tokens.join(" ");
        match self.execute_command(host, &cmd_str) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            return;
        }
        let now = {
            let mut t = game::lock(&self.state.tick);
            *t = t.wrapping_add(1);
            *t
        };
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let dim = host.dimension().to_owned();
        let (fans, saws, hoppers, taps, solidifiers, spawners, dirt) = {
            let w = game::lock(&self.state.world);
            (
                w.fans.keys().filter(|(d, _)| d == &dim).map(|(_, p)| *p).collect::<Vec<_>>(),
                w.saws.keys().filter(|(d, _)| d == &dim).map(|(_, p)| *p).collect::<Vec<_>>(),
                w.hoppers.keys().filter(|(d, _)| d == &dim).map(|(_, p)| *p).collect::<Vec<_>>(),
                w.taps.keys().filter(|(d, _)| d == &dim).map(|(_, p)| *p).collect::<Vec<_>>(),
                w.solidifiers.keys().filter(|(d, _)| d == &dim).map(|(_, p)| *p).collect::<Vec<_>>(),
                w.spawners.keys().filter(|(d, _)| d == &dim).map(|(_, p)| *p).collect::<Vec<_>>(),
                if now.is_multiple_of(DIRT_TICK_INTERVAL) {
                    w.dirt_blocks
                        .iter()
                        .filter(|((d, _), _)| d == &dim)
                        .map(|((_, p), &h)| (*p, h))
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                },
            )
        };
        for pos in fans {
            self.tick_fan(host, &dim, pos, level);
        }
        for pos in saws {
            self.tick_saw(host, &dim, pos, level, now);
        }
        for pos in hoppers {
            self.tick_hopper(host, &dim, pos, level);
        }
        for pos in taps {
            self.tick_xp_tap(host, &dim, pos, level);
        }
        for pos in solidifiers {
            self.tick_solidifier(host, &dim, pos, level);
        }
        for pos in spawners {
            self.tick_spawner(host, &dim, pos, level);
        }
        for (pos, hostile) in dirt {
            self.tick_dirt(host, &dim, pos, hostile, level);
        }
    }

    fn ender_entity_teleport(
        &self,
        _context: &dyn LoopContext,
        event: &mut EnderEntityTeleportEvent<'_>,
    ) -> Flow {
        let inhibited = {
            let mut w = game::lock(&self.state.world);
            if w.is_ender_inhibited("minecraft:overworld", event.from)
                || w.is_ender_inhibited("minecraft:the_end", event.from)
                || w.is_ender_inhibited("minecraft:the_nether", event.from)
            {
                w.teleports_inhibited += 1;
                true
            } else {
                false
            }
        };
        if inhibited {
            event.cancelled = true;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_death_post(&self, _host: &mut dyn ServerHost, event: &mut LivingDeathPostEvent<'_>) {
        let mut w = game::lock(&self.state.world);
        let saw_hit = w.recent_saw_hits.contains_key(&event.entity);
        if saw_hit && event.damage_type == "mob_grinding_utils:spikes" {
            w.saw_kills += 1;
        }
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        let saw_opt = {
            let mut w = game::lock(&self.state.world);
            w.recent_saw_hits
                .remove(&event.entity)
                .and_then(|coord| w.saws.get(&coord).cloned())
        };
        if event.source.damage_type == "mob_grinding_utils:spikes" {
            if let Some(saw) = saw_opt {
                let head_opt = self
                    .state
                    .next_rng(|r| rules::roll_beheading(&saw, event.kind, r));
                if let Some(head) = head_opt {
                    if let Some(stack) = game::stack(host, head, 1) {
                        event.drops.push(ItemDrop::new(stack, [0.0, 0.0, 0.0], [0.0, 0.2, 0.0], 10));
                    }
                }
            }
        }
        Flow::Continue
    }

    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        let stack = event.stack?;
        let held = game::item_id(server, stack.item());
        if held == "mob_grinding_utils:mob_swab" {
            if !rules::is_swabbable(event.kind) {
                return Some(InteractionResult::Fail);
            }
            if let Some(player) = server.players().server_players().into_iter().next() {
                let pid = player.uuid();
                game::lock(&self.state.world)
                    .swabbed_by_player
                    .insert(pid, event.kind.to_owned());
                if let Some(level) = server.level(event.dimension) {
                    let pos = u32::try_from(event.entity)
                        .ok()
                        .and_then(|eid| server.entity(eid).and_then(|e| e.position(server)))
                        .unwrap_or([0.0, 64.0, 0.0]);
                    game::consume_selected_item(server, level, pid, held, None, pos);
                    let label = format!("Used Mob Swab ({})", event.kind);
                    game::give_or_drop_item(
                        server,
                        level,
                        player,
                        pos,
                        "mob_grinding_utils:mob_swab_used",
                        1,
                        Some(&label),
                    );
                }
                let _ = player.tell(server, Text::literal(format!("Swabbed {}.", event.kind)));
            }
            return Some(InteractionResult::Success);
        }
        if event.kind == "minecraft:chicken" {
            if let Some(level) = server.level(event.dimension) {
                let pos = u32::try_from(event.entity)
                    .ok()
                    .and_then(|eid| server.entity(eid).and_then(|e| e.position(server)))?;
                let drop = match held {
                    "mob_grinding_utils:gm_chicken_feed_cursed" => {
                        Some("mob_grinding_utils:rotten_egg")
                    }
                    "mob_grinding_utils:nutritious_chicken_feed" => {
                        Some("mob_grinding_utils:golden_egg")
                    }
                    "mob_grinding_utils:gm_chicken_feed" => server
                        .players()
                        .server_players()
                        .into_iter()
                        .next()
                        .and_then(|p| {
                            game::lock(&self.state.world)
                                .swabbed_by_player
                                .get(&p.uuid())
                                .cloned()
                        })
                        .and_then(|mob| rules::spawn_egg_for(&mob)),
                    _ => None,
                };
                if let Some(item_id) = drop {
                    if let Some(p) = server.players().server_players().into_iter().next() {
                        game::consume_selected_item(server, level, p.uuid(), held, None, pos);
                    }
                    game::drop_item(server, level, pos, item_id, 1);
                    return Some(InteractionResult::Success);
                }
            }
        }
        None
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let dim = server.dimension().to_owned();
        let Some(level) = server.level(&dim) else {
            return Flow::Continue;
        };
        let pos = event.click.pos;
        let held_id = event
            .click
            .stack
            .map(|s| game::item_id(server, s.item()))
            .unwrap_or("");
        let block_name = level
            .block(server, pos)
            .map(|b| game::block_id(server, b))
            .unwrap_or("");
        if self.handle_block_click(
            server,
            &dim,
            pos,
            event.click.player,
            held_id,
            block_name,
            level,
        ) {
            *event.cancellation_result = InteractionResult::Success;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(server) = host else {
            return;
        };
        if game::item_id(server, event.stack.item()) != "mob_grinding_utils:solid_xp_baby" {
            return;
        }
        let target_id = event.entity.and_then(|id| u32::try_from(id).ok());
        let player = server
            .players()
            .server_players()
            .into_iter()
            .find(|p| target_id.is_none_or(|eid| p.entity().id() == eid));
        if let Some(p) = player {
            let (_eaten, xp) = XpMath::solid_xp_total(event.stack.count(), false);
            let _ = game::give_xp(server, p.uuid(), xp);
        }
    }

    fn play_level_sound_at_position(
        &self,
        host: HostSide,
        event: &mut PlayLevelSoundAtPositionEvent<'_>,
    ) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let sound = format!("{}", event.sound);
        let dim = server.dimension();
        let muffled = {
            let mut w = game::lock(&self.state.world);
            if w.should_muffle_sound(dim, event.position, &sound) {
                w.sounds_muffled += 1;
                true
            } else {
                false
            }
        };
        if muffled {
            event.cancelled = true;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_commands_and_handles_mgu_queries_on_fake_host() {
        let mgu = MobGrindingUtils::default();
        let entries = vec![ModEntry::new("mob_grinding_utils_horizon", Box::new(MobGrindingUtils::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut ev = RegisterCommandsEvent { commands: &mut cmds };
            mgu.register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), COMMANDS.len());

            let info = mgu.execute_command(&mut host, "mgu info").unwrap();
            assert!(info.contains("20 blocks"));
            assert!(info.contains("26 items"));

            let stats = mgu.execute_command(&mut host, "mgu stats").unwrap();
            assert!(stats.contains("tanks=0"));
            assert!(stats.contains("dirt=0"));

            let xp = mgu.execute_command(&mut host, "mgu xp 500").unwrap();
            assert!(xp.contains("10000 mB"));
            assert!(xp.contains("10 jelly babies"));

            let fill = mgu
                .execute_command_in("minecraft:overworld", "mgu fill_tank 1 64 2 2000", None)
                .unwrap();
            assert!(fill.contains("2000/32000 mB"));

            let fill_jumbo = mgu
                .execute_command_in(
                    "minecraft:overworld",
                    "mgu fill_tank 5 64 5 50000",
                    Some(JUMBO_TANK_CAPACITY_MB),
                )
                .unwrap();
            assert!(fill_jumbo.contains("50000/1024000 mB"));

            let tank = mgu
                .execute_command_in("minecraft:overworld", "mgu tank 1 64 2", None)
                .unwrap();
            assert!(tank.contains("100 XP"));

            let behead = mgu
                .execute_command(&mut host, "mgu behead minecraft:wither_skeleton")
                .unwrap();
            assert!(behead.contains("minecraft:wither_skeleton_skull"));
        });
    }

    #[test]
    fn ender_inhibitor_and_muffler_state_integration() {
        let mgu = MobGrindingUtils::default();
        let mut w = game::lock(&mgu.state.world);
        w.ender_inhibitors.insert(("minecraft:overworld".to_owned(), [0, 64, 0]), true);
        assert!(w.is_ender_inhibited("minecraft:overworld", [3.0, 64.0, 4.0]));
        assert!(!w.is_ender_inhibited("minecraft:overworld", [20.0, 64.0, 0.0]));

        w.wither_mufflers.insert(("minecraft:overworld".to_owned(), [0, 64, 0]), true);
        assert!(w.should_muffle_sound(
            "minecraft:overworld",
            [5.0, 64.0, 0.0],
            "minecraft:entity.wither.spawn"
        ));
        assert!(!w.should_muffle_sound(
            "minecraft:overworld",
            [5.0, 64.0, 0.0],
            "minecraft:entity.cow.ambient"
        ));
    }

    #[test]
    fn living_death_post_counts_only_saw_kills() {
        let mgu = MobGrindingUtils::default();
        let mut host = FakeHost::new();
        {
            let mut w = game::lock(&mgu.state.world);
            w.register_placed_block("saw", ("minecraft:overworld".to_owned(), [10, 100, 10]));
            w.recent_saw_hits
                .insert(42, ("minecraft:overworld".to_owned(), [10, 100, 10]));
        }
        let mut non_saw = LivingDeathPostEvent {
            entity: 99,
            damage_type: "minecraft:fall",
            attacker: 0,
        };
        mgu.living_death_post(&mut host, &mut non_saw);
        assert_eq!(game::lock(&mgu.state.world).saw_kills, 0);

        let mut saw_death = LivingDeathPostEvent {
            entity: 42,
            damage_type: "mob_grinding_utils:spikes",
            attacker: 0,
        };
        mgu.living_death_post(&mut host, &mut saw_death);
        assert_eq!(game::lock(&mgu.state.world).saw_kills, 1);
    }

    #[test]
    fn machine_registration_and_removal_lifecycle() {
        let mgu = MobGrindingUtils::default();
        let c = ("minecraft:overworld".to_owned(), [0, 100, 0]);
        {
            let mut w = game::lock(&mgu.state.world);
            w.register_placed_block("jumbo_tank", c.clone());
            assert_eq!(w.tanks.get(&c).unwrap().capacity_mb, JUMBO_TANK_CAPACITY_MB);
            w.register_placed_block("dreadful_dirt", ("minecraft:overworld".to_owned(), [1, 100, 0]));
            assert_eq!(w.dirt_blocks.len(), 1);
            w.remove_placed_block(&c);
            assert!(w.tanks.is_empty());
        }
    }

    #[test]
    fn commands_use_typed_horizon_placeholders() {
        for usage in COMMANDS {
            assert!(!usage.contains("<name>"));
            assert!(!usage.contains(":int>"));
            assert!(!usage.contains("<mob>"));
        }
    }
}
