//! The mineshaft's own numbers, palette and layout — pure Rust, no `mod_api` type, so
//! `cargo test` proves it without a game.
//!
//! Every constant here is read from the artefact, not invented:
//!
//! | Source | File | What it gives |
//! |---|---|---|
//! | jar / upstream `682a598` | `world/generator/pieces/{BigTunnel,SmallTunnel,SmallTunnelStairs,SideRoom,VerticalEntrance}.java` | piece boxes `9×8×24`, `5×5×8`, `5×9×5`, `10×5×5`, the 5×5 entrance shaft and its ladder/doorway |
//! | upstream `682a598` | `world/generator/BetterMineshaftGenerator.java` | chain rules (`chainLength > 3` stops the main corridor, roll `>= 10` or a young chain continues, `smallShaftPieceChainLength = 9`, `rand >= 80` places a stair) |
//! | upstream `682a598` | `module/ConfigModule.java` | `minY -55`, `maxY 30`, the spawn rates below |
//! | jar | `data/bettermineshafts/worldgen/structure/mineshaft_oak.json` | the oak palette, `replacementRate 0.6`, `legVariant edge`, `vineChance 0.1`, `gravelPileChance 0.1` |
//!
//! The notes record what is *not* here (minecarts, biome decorations).
//!
//! ## Upstream defect fixed here
//!
//! `BetterMineshaftStructure.findGenerationPoint` draws the start's height **twice**: once for the
//! `GenerationStub`'s position (`:42`) and again inside `generatePieces` for the piece
//! (`:62`), from the same `context.random()`. The stub's position and the entrance's floor are
//! therefore two different Y values for every mineshaft. [`assemble`] takes one floor and uses it
//! for both.

/// The mod id, which is also the resource namespace.
pub const MOD_ID: &str = "bettermineshafts";
/// The structure type registered in code (`register_structure_type("mineshaft", …)`).
pub const TYPE_ID: &str = "bettermineshafts:mineshaft";
/// The one structure this slice proves in the level: the oak variant, the jar's default.
pub const STRUCTURE_ID: &str = "bettermineshafts:mineshaft_oak";

/// `ConfigModule.minY` / `maxY`: the floor of a mineshaft is drawn from this range.
pub const CONFIG_MIN_Y: i32 = -55;
pub const CONFIG_MAX_Y: i32 = 30;

/// `ConfigModule.SpawnRates` (defaults; the mod's own config file is not data).
pub const LANTERN_SPAWN_RATE: f32 = 0.0067;
pub const TORCH_SPAWN_RATE: f32 = 0.02;
pub const WORKSTATION_SPAWN_RATE: f32 = 0.025;
/// `ConfigModule.SpawnRates.workstationDungeonSpawnRate` (default 0.25,
/// `ConfigModule.java:28`): a placed workstation room rolls this in
/// `SideRoom.addChildren:75` and, on the roll, spawns a side-room dungeon
/// four blocks below itself.
pub const WORKSTATION_DUNGEON_SPAWN_RATE: f32 = 0.25;
pub const SMALL_SHAFT_SPAWN_RATE: f32 = 0.07;
/// `BigTunnel.buildSmallShaftsLeft` (`BigTunnel.java:702`): the left sweep
/// enumerates `n = 0..(pieceLen - 1) - 4` for a 24-long segment (19 positions)
/// and anchors each branch at `min + n` along the corridor, five wide — so
/// its centred position in this port's frame is `n + 2`, i.e. 2..=20.
pub const SMALL_SHAFT_LEFT_FIRST_CENTRE: i32 = 2;
/// `BigTunnel.buildSmallShaftsRight` (`BigTunnel.java:744`): the right sweep
/// enumerates `n = 5..pieceLen` (also 19 positions) anchored at `n - 2`
/// centred, i.e. 3..=21 — the same 19-position sweep shifted one position
/// further along than the left's.
pub const SMALL_SHAFT_RIGHT_FIRST_CENTRE: i32 = 3;
/// Positions enumerated per side per corridor segment: left
/// `(24 - 1) - 4 = 19` (`BigTunnel.java:702`), right `24 - 5 = 19` (`:744`).
pub const SMALL_SHAFT_SWEEP_POSITIONS: i32 = 19;
/// The smallest advance after a hit: upstream adds `nextInt(7) + 5` inside
/// the hit branch (`BigTunnel.java:736,778`) and the loop step adds one
/// more, so the next candidate is 6..=12 positions on.
pub const SMALL_SHAFT_HIT_MIN_ADVANCE: i32 = 6;
/// The most branch runs one side of one segment can start: positions span
/// 19 values at a minimum spacing of [`SMALL_SHAFT_HIT_MIN_ADVANCE`], so
/// hits at relative 0, 6, 12, 18 — four per side, eight per segment. This
/// only sizes [`MAX_PIECES`]; collisions prune most of them in practice.
pub const MAX_BRANCH_RUNS_PER_SEGMENT: usize = 2
    * ((SMALL_SHAFT_SWEEP_POSITIONS + SMALL_SHAFT_HIT_MIN_ADVANCE - 1)
        / SMALL_SHAFT_HIT_MIN_ADVANCE) as usize;
pub const COBWEB_SPAWN_RATE: f32 = 0.15;
/// `ConfigModule.SpawnRates` minecart rates (`ConfigModule.java:31-34`), per
/// centre-line cell of the corridor/branch the cart stands on:
/// `generateChestCarts`/`generateTntCarts` in `BigTunnel`/`SmallTunnel` roll
/// once per local z at `LOCAL_X_END / 2, 1, z`.
pub const MAIN_SHAFT_CHEST_MINECART_SPAWN_RATE: f32 = 0.01;
pub const MAIN_SHAFT_TNT_MINECART_SPAWN_RATE: f32 = 0.0025;
pub const SMALL_SHAFT_CHEST_MINECART_SPAWN_RATE: f32 = 0.00125;
pub const SMALL_SHAFT_TNT_MINECART_SPAWN_RATE: f32 = 0.0025;
pub const SMALL_SHAFT_PIECE_CHAIN_LENGTH: i32 = 9;

/// The mod's own settings (`ConfigModule.java:4-36`, NeoForge ranges in
/// `ConfigSpawnRatesNeoForge.java` / `ConfigOresNeoForge.java` /
/// `BMConfigNeoForge.java`): every key upstream bakes from its config file,
/// threaded through [`LayoutRequest`] instead of compiled in. The file the
/// game loads is the pin's `<mod id>-server.toml` (`ConfigKind::Server`,
/// parsed in `support`); [`Config::parse`] is a tolerant TOML reader (flat
/// keys under `[ores]` / `[spawnRates]`, missing or malformed values keep
/// the jar default, out-of-range values clamp to the spec's `defineInRange`
/// bounds) and [`Config::format`] writes the default file back. One key has
/// no consumer yet: `disable_vanilla_mineshafts` is parsed and stored but
/// the pin has no vanilla-structure-disable hook, so it changes nothing
/// (recorded-not-threaded; see `notes.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub disable_vanilla_mineshafts: bool,
    pub min_y: i32,
    pub max_y: i32,
    pub ores_enabled: bool,
    /// Cobble, coal, iron, redstone, gold, lapis, emerald, diamond weights.
    pub ore_weights: [i32; 8],
    pub lantern_spawn_rate: f32,
    pub torch_spawn_rate: f32,
    pub workstation_spawn_rate: f32,
    pub workstation_dungeon_spawn_rate: f32,
    pub small_shaft_spawn_rate: f32,
    pub cobweb_spawn_rate: f32,
    pub small_shaft_chest_minecart_spawn_rate: f32,
    pub small_shaft_tnt_minecart_spawn_rate: f32,
    pub main_shaft_chest_minecart_spawn_rate: f32,
    pub main_shaft_tnt_minecart_spawn_rate: f32,
    pub zombie_villager_room_spawn_rate: i32,
    pub small_shaft_piece_chain_length: i32,
}

impl Config {
    /// Upstream's defaults (`ConfigModule.java:4-36`): the compiled-in rates
    /// every earlier slice used, so the default request reproduces them.
    pub const DEFAULT: Self = Self {
        disable_vanilla_mineshafts: true,
        min_y: CONFIG_MIN_Y,
        max_y: CONFIG_MAX_Y,
        ores_enabled: true,
        ore_weights: [50, 20, 9, 7, 7, 3, 3, 1],
        lantern_spawn_rate: LANTERN_SPAWN_RATE,
        torch_spawn_rate: TORCH_SPAWN_RATE,
        workstation_spawn_rate: WORKSTATION_SPAWN_RATE,
        workstation_dungeon_spawn_rate: WORKSTATION_DUNGEON_SPAWN_RATE,
        small_shaft_spawn_rate: SMALL_SHAFT_SPAWN_RATE,
        cobweb_spawn_rate: COBWEB_SPAWN_RATE,
        small_shaft_chest_minecart_spawn_rate: SMALL_SHAFT_CHEST_MINECART_SPAWN_RATE,
        small_shaft_tnt_minecart_spawn_rate: SMALL_SHAFT_TNT_MINECART_SPAWN_RATE,
        main_shaft_chest_minecart_spawn_rate: MAIN_SHAFT_CHEST_MINECART_SPAWN_RATE,
        main_shaft_tnt_minecart_spawn_rate: MAIN_SHAFT_TNT_MINECART_SPAWN_RATE,
        zombie_villager_room_spawn_rate: ZOMBIE_VILLAGER_ROOM_ROLL_MAX,
        small_shaft_piece_chain_length: SMALL_SHAFT_PIECE_CHAIN_LENGTH,
    };

    /// Parse a loaded config file's text over the defaults: sections
    /// `[ores]` / `[spawnRates]`, `key = value` lines, `#` comments.
    /// Rates clamp to `0..=1`, ore weights and the zombie percent to
    /// `0..=100`, the chain length to `0..=1000` (the spec's ranges);
    /// `minY`/`maxY` are `define`d upstream, so they are unclamped.
    pub fn parse(text: &str) -> Self {
        let mut config = Self::DEFAULT;
        let mut section = "";
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(inner) = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
            {
                section = inner.trim();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match (section, key) {
                ("", "disableVanillaMineshafts") => {
                    if let Some(parsed) = parse_bool(value) {
                        config.disable_vanilla_mineshafts = parsed;
                    }
                }
                ("", "minY") => {
                    if let Some(parsed) = parse_int(value) {
                        config.min_y = parsed;
                    }
                }
                ("", "maxY") => {
                    if let Some(parsed) = parse_int(value) {
                        config.max_y = parsed;
                    }
                }
                ("ores", "enabled") => {
                    if let Some(parsed) = parse_bool(value) {
                        config.ores_enabled = parsed;
                    }
                }
                ("ores", name) => {
                    if let Some(index) = [
                        "cobble", "coal", "iron", "redstone", "gold", "lapis", "emerald", "diamond",
                    ]
                    .iter()
                    .position(|&candidate| candidate == name)
                        && let Some(parsed) = parse_int(value)
                    {
                        config.ore_weights[index] = parsed.clamp(0, 100);
                    }
                }
                ("spawnRates", "lanternSpawnRate") => {
                    config.lantern_spawn_rate = parse_rate(value, config.lantern_spawn_rate);
                }
                ("spawnRates", "torchSpawnRate") => {
                    config.torch_spawn_rate = parse_rate(value, config.torch_spawn_rate);
                }
                ("spawnRates", "workstationSpawnRate") => {
                    config.workstation_spawn_rate =
                        parse_rate(value, config.workstation_spawn_rate);
                }
                ("spawnRates", "workstationDungeonSpawnRate") => {
                    config.workstation_dungeon_spawn_rate =
                        parse_rate(value, config.workstation_dungeon_spawn_rate);
                }
                ("spawnRates", "smallShaftSpawnRate") => {
                    config.small_shaft_spawn_rate =
                        parse_rate(value, config.small_shaft_spawn_rate);
                }
                ("spawnRates", "cobwebSpawnRate") => {
                    config.cobweb_spawn_rate = parse_rate(value, config.cobweb_spawn_rate);
                }
                ("spawnRates", "smallShaftChestMinecartSpawnRate") => {
                    config.small_shaft_chest_minecart_spawn_rate =
                        parse_rate(value, config.small_shaft_chest_minecart_spawn_rate);
                }
                ("spawnRates", "smallShaftTntMinecartSpawnRate") => {
                    config.small_shaft_tnt_minecart_spawn_rate =
                        parse_rate(value, config.small_shaft_tnt_minecart_spawn_rate);
                }
                ("spawnRates", "mainShaftChestMinecartSpawnRate") => {
                    config.main_shaft_chest_minecart_spawn_rate =
                        parse_rate(value, config.main_shaft_chest_minecart_spawn_rate);
                }
                ("spawnRates", "mainShaftTntMinecartSpawnRate") => {
                    config.main_shaft_tnt_minecart_spawn_rate =
                        parse_rate(value, config.main_shaft_tnt_minecart_spawn_rate);
                }
                ("spawnRates", "zombieVillagerRoomSpawnRate") => {
                    if let Some(parsed) = parse_int(value) {
                        config.zombie_villager_room_spawn_rate = parsed.clamp(0, 100);
                    }
                }
                ("spawnRates", "smallShaftPieceChainLength") => {
                    if let Some(parsed) = parse_int(value) {
                        config.small_shaft_piece_chain_length = parsed.clamp(0, 1000);
                    }
                }
                _ => {}
            }
        }
        config
    }

    /// The config file's text: every key at `config`'s values, parseable
    /// back by [`Config::parse`] to exactly `config`.
    pub fn format(&self) -> String {
        let weights = self.ore_weights;
        format!(
            "# YUNG's Better Mineshafts settings.\n\
             disableVanillaMineshafts = {}\n\
             minY = {}\n\
             maxY = {}\n\
             [ores]\n\
             enabled = {}\n\
             cobble = {}\n\
             coal = {}\n\
             iron = {}\n\
             redstone = {}\n\
             gold = {}\n\
             lapis = {}\n\
             emerald = {}\n\
             diamond = {}\n\
             [spawnRates]\n\
             lanternSpawnRate = {}\n\
             torchSpawnRate = {}\n\
             workstationSpawnRate = {}\n\
             workstationDungeonSpawnRate = {}\n\
             smallShaftSpawnRate = {}\n\
             cobwebSpawnRate = {}\n\
             smallShaftChestMinecartSpawnRate = {}\n\
             smallShaftTntMinecartSpawnRate = {}\n\
             mainShaftChestMinecartSpawnRate = {}\n\
             mainShaftTntMinecartSpawnRate = {}\n\
             zombieVillagerRoomSpawnRate = {}\n\
             smallShaftPieceChainLength = {}\n",
            self.disable_vanilla_mineshafts,
            self.min_y,
            self.max_y,
            self.ores_enabled,
            weights[0],
            weights[1],
            weights[2],
            weights[3],
            weights[4],
            weights[5],
            weights[6],
            weights[7],
            self.lantern_spawn_rate,
            self.torch_spawn_rate,
            self.workstation_spawn_rate,
            self.workstation_dungeon_spawn_rate,
            self.small_shaft_spawn_rate,
            self.cobweb_spawn_rate,
            self.small_shaft_chest_minecart_spawn_rate,
            self.small_shaft_tnt_minecart_spawn_rate,
            self.main_shaft_chest_minecart_spawn_rate,
            self.main_shaft_tnt_minecart_spawn_rate,
            self.zombie_villager_room_spawn_rate,
            self.small_shaft_piece_chain_length,
        )
    }

    /// One readout fragment naming the values in force, so `/bettermineshafts
    /// last` can be parsed against the file that was loaded.
    pub fn readout(&self) -> String {
        format!(
            "config minY={} maxY={} oresEnabled={} smallShaftSpawnRate={} workstationSpawnRate={} workstationDungeonSpawnRate={} lanternSpawnRate={} torchSpawnRate={} cobwebSpawnRate={} zombieVillagerRoomSpawnRate={} smallShaftPieceChainLength={} disableVanillaMineshafts={}",
            self.min_y,
            self.max_y,
            self.ores_enabled,
            self.small_shaft_spawn_rate,
            self.workstation_spawn_rate,
            self.workstation_dungeon_spawn_rate,
            self.lantern_spawn_rate,
            self.torch_spawn_rate,
            self.cobweb_spawn_rate,
            self.zombie_villager_room_spawn_rate,
            self.small_shaft_piece_chain_length,
            self.disable_vanilla_mineshafts,
        )
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().trim_matches('"') {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_int(value: &str) -> Option<i32> {
    value.trim().parse::<i32>().ok()
}

fn parse_rate(value: &str, fallback: f32) -> f32 {
    match value.trim().parse::<f32>() {
        Ok(parsed) if parsed.is_finite() => parsed.clamp(0.0, 1.0),
        _ => fallback,
    }
}

/// `BigTunnel.SECONDARY_AXIS_LEN`, `Y_AXIS_LEN`, `MAIN_AXIS_LEN` (secondary × height × length).
pub const CORRIDOR_DIMS: [i32; 3] = [9, 8, 24];
/// `SmallTunnel`'s bounds.
pub const BRANCH_DIMS: [i32; 3] = [5, 5, 8];
/// `SmallTunnelStairs`' bounds: 5 wide, 9 high (the passage it descends), 5 long.
pub const STAIRS_DIMS: [i32; 3] = [5, 9, 5];
/// `SmallTunnelTurn`'s bounds (`SECONDARY_AXIS_LEN`/`Y_AXIS_LEN`/`MAIN_AXIS_LEN`): a square
/// 5×5×5 piece that enters along its facing and leaves along the turned direction.
pub const TURN_DIMS: [i32; 3] = [5, 5, 5];
/// `LayeredIntersection4`'s bounds (`SECONDARY_AXIS_LEN`/`Y_AXIS_LEN`/`MAIN_AXIS_LEN`):
/// 7×9×7, placed three blocks below the incoming floor (`determineBoxPosition` takes
/// `y - 3`), so its three continuations spawn at its own `minY + 3`.
pub const INTERSECTION4_DIMS: [i32; 3] = [7, 9, 7];
/// `LayeredIntersection4.addChildren`: every continuation spawns at `minY + 3`.
pub const INTERSECTION_SIDE_RISE: i32 = 3;
/// `BetterMineshaftGenerator.java:63`: at or above this roll (and past the third
/// segment, before the end-of-chain guard) a segment is an `Intersection4`.
pub const INTERSECTION4_ROLL_MIN: i32 = 90;
/// `LayeredIntersection5`'s bounds (`SECONDARY_AXIS_LEN`/`Y_AXIS_LEN`/`MAIN_AXIS_LEN`):
/// 5×10×5, entered at its own floor (its `determineBoxPosition` takes `y`, no
/// dip), with a second floor five blocks up (`addChildren` spawns continuations
/// at `minY` and at `minY + 5`).
pub const INTERSECTION5_DIMS: [i32; 3] = [5, 10, 5];
/// `LayeredIntersection5.addChildren`: the upper continuations spawn at `minY + 5`.
pub const INTERSECTION5_UPPER_RISE: i32 = 5;
/// `BetterMineshaftGenerator.java:87`: after the turn branch, at or above this
/// roll (and past the third segment, before the end-of-chain guard) a segment
/// is an `Intersection5`.
pub const INTERSECTION5_ROLL_MIN: i32 = 60;
/// `OreDeposit`'s bounds (`SECONDARY_AXIS_LEN`/`Y_AXIS_LEN`/`MAIN_AXIS_LEN`
/// `OreDeposit.java:57-60`): 5 wide, 5 high, 4 long — the end-of-chain piece
/// that replaces a tunnel segment once the chain is spent.
pub const ORE_DEPOSIT_DIMS: [i32; 3] = [5, 5, 4];
/// `ZombieVillagerRoom`'s bounds (`ZombieVillagerRoom.java:26-29`): 7×5×7, the
/// other end-of-chain piece, wider than the tunnel it ends.
pub const ZOMBIE_ROOM_DIMS: [i32; 3] = [7, 5, 7];
/// `ConfigModule.SpawnRates.zombieVillagerRoomSpawnRate` (default 2,
/// `ConfigModule.java:35`): at the end of the chain the segment's existing
/// `nextInt(100)` roll below this value places a zombie-villager room instead
/// of an ore deposit (`BetterMineshaftGenerator.java:35-36`).
pub const ZOMBIE_VILLAGER_ROOM_ROLL_MAX: i32 = 2;
/// `BetterMineshaftGenerator.generateAndAddSmallTunnelPiece`: a `nextInt(100)` at or above this
/// places a stair instead of a straight segment.
pub const STAIRS_ROLL_MIN: i32 = 80;
/// The same roll table: at or above this (and below the stair roll) a segment with
/// `chainLength > 2` places a turn instead of a straight segment
/// (`BetterMineshaftGenerator.java:79-86`).
pub const TURN_ROLL_MIN: i32 = 70;
/// `SmallTunnelStairs.addChildren`: the run after a stair resumes four blocks higher (`minY + 4`).
pub const STAIRS_RISE: i32 = 4;
/// `SideRoom`'s bounds: 10 along the corridor, 5 deep, 5 high.
pub const ROOM_DIMS: [i32; 3] = [10, 5, 5];
/// `SideRoomDungeon`'s bounds (`SECONDARY_AXIS_LEN`/`Y_AXIS_LEN`/
/// `MAIN_AXIS_LEN`, `SideRoomDungeon.java:26-30`): 9×4×9, spawned by
/// `SideRoom.addChildren` at the room's `minY - 4`.
pub const SIDE_ROOM_DUNGEON_DIMS: [i32; 3] = [9, 4, 9];
/// `VerticalEntrance.SHAFT_LOCAL_XZ_START..=END` is 22..=26 in a 49-wide bounds: a 5×5 shaft.
pub const SHAFT_DIMS: [i32; 3] = [5, 5, 5];
/// `VerticalEntrance.determineDirection:335-336`: the surface ring is sampled in radii of
/// eight blocks, three radii out — distances 2..=25 from the shaft centre along each
/// cardinal ray (the first tier starts two blocks out, at the shaft's edge column).
pub const SURFACE_TUNNEL_RADIUS: i32 = 8;
/// `determineDirection:336` (`maxRadialDist`): three eight-block radii per ray.
pub const SURFACE_TUNNEL_MAX_RADIAL: usize = 3;
/// Sampled columns per ray: `SURFACE_TUNNEL_MAX_RADIAL × SURFACE_TUNNEL_RADIUS` (24).
pub const SURFACE_TUNNEL_RAY_STEPS: usize = 24;
/// `determineDirection:324`: "Require surface opening to be above sea level" — a shaft whose
/// lowest 5×5 surface is below 60 (or never resolved) gets no surface tunnel.
pub const SURFACE_TUNNEL_MIN_SURFACE: i32 = 60;
/// The ray order upstream checks (`Direction.values()` minus `UP`/`DOWN`:
/// `VerticalEntrance.java:340-341`), reached tier by tier, so within a tier north is
/// checked over its whole radius before south, west or east is looked at.
pub const SURFACE_TUNNEL_DIRECTIONS: [Facing; 4] =
    [Facing::North, Facing::South, Facing::West, Facing::East];
/// The surface tunnel's cross-section (`generateSurfaceTunnel:212`): five wide (the shaft's
/// width) and five high — a floor row and a three-high interior under a top row, from
/// `tunnelFloorAltitude` (`ceilingHeight - 4`, `determineDirection:352`) to `+4`. The
/// length along its facing is the choice's, so [`PieceSpec::dims`] reads it from the box.
pub const SURFACE_TUNNEL_WIDTH: i32 = 5;
pub const SURFACE_TUNNEL_HEIGHT: i32 = 5;
/// `BetterMineshaftGenerator.generateAndAddBigTunnelPiece`: `chainLength > 3` stops the corridor.
pub const MAX_CORRIDOR_DEPTH: i32 = 3;
/// The most pieces one start may emit. A start is meant to be a mine, not a level: the main
/// corridor is bounded by [`MAX_CORRIDOR_DEPTH`] upstream, and the branches are measured against
/// this budget so a single `/place` cannot walk an unbounded piece tree. The budget is the worst
/// legitimate assembly the loops below can emit — one entrance, the one surface tunnel out of
/// the shaft's top, four corridor segments (`depth` 0..=`MAX_CORRIDOR_DEPTH`), and per segment
/// up to [`MAX_BRANCH_RUNS_PER_SEGMENT`] branch runs of [`MAX_BRANCH_SEGMENTS`] segments each
/// (the per-position both-sides sweeps of slice 17), plus one room hanging off each segment
/// and one side-room dungeon below each such room —
/// so it bounds a `/place` without ever truncating a start upstream could generate.
pub const MAX_PIECES: usize =
    1 + 1 + 4 + 4 * MAX_BRANCH_RUNS_PER_SEGMENT * MAX_BRANCH_SEGMENTS + 4 + 4;
/// The straight run of a branch corridor, in segments: upstream's
/// `smallShaftPieceChainLength = 9` (`ConfigModule.java:36`), past which
/// `generateAndAddSmallTunnelPiece` places its end-of-chain piece instead of another tunnel
/// (`BetterMineshaftGenerator.java:35`). The ninth segment is that end-of-chain
/// piece (ore deposit or zombie-villager room), and the bound counts a run's
/// total segments — an intersection's continuations included — not just the
/// depth of one path through it.
pub const MAX_BRANCH_SEGMENTS: usize = SMALL_SHAFT_PIECE_CHAIN_LENGTH as usize;
/// The required biome entries of `has_structure/better_mineshaft_oak.json` (the other three are
/// optional Terralith/Vibrant Journeys/NeoForge entries).
pub const BIOME_ENTRIES: [&str; 4] = [
    "minecraft:plains",
    "minecraft:sunflower_plains",
    "minecraft:swamp",
    "minecraft:meadow",
];
/// The optional entries beside them, kept in the carried tag and counted by the readout.
pub const OPTIONAL_BIOME_ENTRIES: usize = 3;

/// The readout's probe: a fixed seed, chunk, floor and surface, so `/bettermineshafts status`
/// answers the same piece count on every run. It is a probe, not a claim about a real column.
pub const PROBE_SEED: i64 = 1_274;
pub const PROBE_CHUNK: [i32; 2] = [0, 0];
pub const PROBE_FLOOR_Y: i32 = 0;
pub const PROBE_SURFACE_Y: i32 = 48;

/// A random source in the subset the layout draws from, so the layout is testable without a game.
pub trait Roll {
    /// `nextInt(bound)`, 0 for a bound below 1.
    fn next_i32(&mut self, bound: i32) -> i32;
    /// `nextFloat`.
    fn next_f32(&mut self) -> f32;
    /// `nextBoolean`, as the turn constructor draws it (`SmallTunnelTurn.java:60`).
    fn next_bool(&mut self) -> bool {
        self.next_i32(2) == 0
    }
}

/// Vanilla's worldgen LCG (`LegacyRandomSource`/`WorldgenRandom`): the same seed and chunk give the
/// same assembly, which is what the readout and its tests rely on. In the game the layout draws
/// from the engine's `StructureRandom` instead; this type exists for the probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VanillaRandom {
    seed: i64,
}

impl VanillaRandom {
    pub fn new(seed: i64) -> Self {
        Self { seed }
    }

    /// `WorldgenRandom.setLargeFeatureSeed`.
    pub fn set_large_feature_seed(&mut self, world_seed: i64, chunk_x: i32, chunk_z: i32) {
        self.seed = world_seed
            ^ i64::from(chunk_x).wrapping_mul(3_418_731_287_142_i64)
            ^ i64::from(chunk_z).wrapping_mul(132_897_987_541_i64);
    }

    /// A whole horizontal facing from the same draw `Direction.Plane.HORIZONTAL` makes.
    pub fn facing(&mut self) -> Facing {
        Facing::from_roll(self.next_i32(4))
    }

    fn advance(&mut self) {
        self.seed = self
            .seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
    }

    fn next_bits(&mut self, bits: u32) -> i32 {
        self.advance();
        // Vanilla's `next(bits)` is `(int)(seed >>> (64 - bits))`: a LOGICAL shift, so the result is
        // never negative. A signed shift makes `nextInt(100)` negative (a corridor chain that stops
        // after two segments) and `nextFloat()` negative (a branch on most segments).
        ((self.seed as u64) >> (64 - bits)) as i32
    }
}

impl Roll for VanillaRandom {
    fn next_i32(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        let mut value = self.next_bits(31);
        let mut remainder = value % bound;
        // Vanilla's overflow guard, in Java's wrapping arithmetic.
        if value.wrapping_sub(remainder).wrapping_add(bound - 1) < 0 {
            while value.wrapping_sub(remainder).wrapping_add(bound - 1) < 0 {
                value = self.next_bits(31);
                remainder = value % bound;
            }
        }
        remainder
    }

    fn next_f32(&mut self) -> f32 {
        self.next_bits(24) as f32 / (1_i32 << 24) as f32
    }
}

/// A horizontal direction, in vanilla's `Direction.from2DDataValue` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    South,
    West,
    North,
    East,
}

impl Facing {
    pub fn from_roll(roll: i32) -> Self {
        match roll {
            1 => Self::West,
            2 => Self::North,
            3 => Self::East,
            _ => Self::South,
        }
    }

    /// One block along the facing.
    pub fn step(self) -> [i32; 3] {
        match self {
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::North => [0, 0, -1],
            Self::East => [1, 0, 0],
        }
    }

    /// One block to the right of the facing, the secondary axis a piece's width runs along.
    pub fn right(self) -> [i32; 3] {
        match self {
            Self::South | Self::North => [1, 0, 0],
            Self::East | Self::West => [0, 0, 1],
        }
    }

    /// Which of the two horizontal axes (0 for x, 2 for z) this direction runs along.
    pub fn axis(self) -> usize {
        match self {
            Self::South | Self::North => 2,
            Self::East | Self::West => 0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::South => "south",
            Self::West => "west",
            Self::North => "north",
            Self::East => "east",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "north" => Some(Self::North),
            "east" => Some(Self::East),
            _ => None,
        }
    }

    /// The opposite direction, the side of a wall a vine hangs from.
    pub fn opposite(self) -> Self {
        match self {
            Self::South => Self::North,
            Self::West => Self::East,
            Self::North => Self::South,
            Self::East => Self::West,
        }
    }
}

/// An inclusive integer bounds, the shape a piece's placement uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Box3 {
    pub min: [i32; 3],
    pub max: [i32; 3],
}

/// The largest span a saved piece box may have on one axis. A legitimate piece
/// is at most the corridor's 24; a corrupt or crafted world otherwise makes the
/// generator iterate an attacker-sized range.
pub const MAX_SAVED_SPAN: i32 = 64;
/// The largest height a saved *entrance* box may have: a shaft runs from its floor
/// to two below the surface, which in this level is up to 384 blocks — past
/// [`MAX_SAVED_SPAN`] on the Y axis alone. The cap stays far above any level the
/// game builds, so a crafted box still refuses; the entrance's other axes remain
/// bounded by [`MAX_SAVED_SPAN`].
pub const MAX_SAVED_ENTRANCE_HEIGHT: i32 = 512;

impl Box3 {
    pub fn new(min: [i32; 3], max: [i32; 3]) -> Self {
        Self { min, max }
    }

    pub fn span(&self) -> [i32; 3] {
        std::array::from_fn(|axis| self.max[axis] - self.min[axis] + 1)
    }

    /// The span computed without `i32` overflow, or `None` when an axis is
    /// inverted or does not fit.
    pub fn span_checked(&self) -> Option<[i32; 3]> {
        let mut spans = [0; 3];
        for (axis, span) in spans.iter_mut().enumerate() {
            let len = i64::from(self.max[axis]) - i64::from(self.min[axis]) + 1;
            if len < 1 {
                return None;
            }
            *span = i32::try_from(len).ok()?;
        }
        Some(spans)
    }

    /// Whether every axis is between 1 and [`MAX_SAVED_SPAN`] blocks long.
    pub fn is_plausible(&self) -> bool {
        self.span_checked()
            .is_some_and(|spans| spans.iter().all(|span| *span <= MAX_SAVED_SPAN))
    }

    pub fn is_inside(&self, position: [i32; 3]) -> bool {
        (0..3).all(|axis| position[axis] >= self.min[axis] && position[axis] <= self.max[axis])
    }

    pub fn intersects(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.max[axis] >= other.min[axis] && self.min[axis] <= other.max[axis])
    }
}

/// Which piece a spec places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    /// The vertical shaft, its ladder, doorway and legs.
    Entrance,
    /// The 9×8×24 main corridor.
    Corridor,
    /// The 5×5×8 branch corridor.
    Branch,
    /// The 5×9×5 stair that takes a branch four blocks lower.
    Stairs,
    /// The 5×5×5 mid-chain turn (`SmallTunnelTurn`).
    Turn,
    /// The 7×9×7 layered intersection (`LayeredIntersection4`).
    Intersection4,
    /// The 5×10×5 two-floor layered intersection (`LayeredIntersection5`).
    Intersection5,
    /// The 5×5×4 end-of-chain ore deposit (`OreDeposit`).
    OreDeposit,
    /// The 7×5×7 end-of-chain zombie-villager room (`ZombieVillagerRoom`).
    ZombieVillagerRoom,
    /// The 10×5×5 workstation room.
    Room,
    /// The 9×4×9 dungeon spawned below a workstation room (`SideRoomDungeon`).
    SideRoomDungeon,
    /// The terrain-driven surface tunnel out of the shaft's top (`VerticalEntrance`'s
    /// `generateSurfaceTunnel`): five wide, five high, as long as the drop-off the
    /// ring sampling found. Its writer lives in `pieces::write_surface_tunnel`.
    SurfaceTunnel,
}

impl PieceKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Entrance => "entrance",
            Self::Corridor => "corridor",
            Self::Branch => "branch",
            Self::Stairs => "stairs",
            Self::Turn => "turn",
            Self::Intersection4 => "intersection4",
            Self::Intersection5 => "intersection5",
            Self::OreDeposit => "ore_deposit",
            Self::ZombieVillagerRoom => "zombie_room",
            Self::Room => "room",
            Self::SideRoomDungeon => "side_room_dungeon",
            Self::SurfaceTunnel => "surface_tunnel",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "entrance" => Some(Self::Entrance),
            "corridor" => Some(Self::Corridor),
            "branch" => Some(Self::Branch),
            "stairs" => Some(Self::Stairs),
            "turn" => Some(Self::Turn),
            "intersection4" => Some(Self::Intersection4),
            "intersection5" => Some(Self::Intersection5),
            "ore_deposit" => Some(Self::OreDeposit),
            "zombie_room" => Some(Self::ZombieVillagerRoom),
            "room" => Some(Self::Room),
            "side_room_dungeon" => Some(Self::SideRoomDungeon),
            "surface_tunnel" => Some(Self::SurfaceTunnel),
            _ => None,
        }
    }
}

/// Which way a [`PieceKind::Turn`] leaves the run: upstream's `TurnDirection`
/// (`SmallTunnelTurn.java:26-40`, saved as `TurnDirection` 0/1 in the piece tag).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnDirection {
    /// Counter-clockwise from the incoming facing (`Direction.getCounterClockWise`).
    Left,
    /// Clockwise from the incoming facing (`Direction.getClockWise`).
    Right,
}

impl TurnDirection {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    /// The facing the run continues along after a turn entered along `incoming`.
    pub fn exit_facing(self, incoming: Facing) -> Facing {
        match self {
            Self::Left => left_of(incoming),
            Self::Right => right_of(incoming),
        }
    }
}

/// Which ore an [`PieceKind::OreDeposit`] is made of: upstream's `OreType`
/// (`OreDeposit.java:25-33`), saved as the int `OreType` (`:79`). The cumulative
/// thresholds are the config's weights (`ConfigModule.Ores`, defaults cobble 50,
/// coal 20, iron 9, redstone 7, gold 7, lapis 3, emerald 3, diamond 1) stacked
/// in enum order, so a `nextInt(100)` roll below a type's threshold selects it
/// (`OreDeposit.addChildren:95-103`); a roll past every threshold — impossible
/// for `nextInt(100)` with the defaults — leaves the cobble default (`:108-109`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OreType {
    Cobble,
    Coal,
    Iron,
    Redstone,
    Gold,
    Lapis,
    Emerald,
    Diamond,
}

impl OreType {
    pub const ALL: [Self; 8] = [
        Self::Cobble,
        Self::Coal,
        Self::Iron,
        Self::Redstone,
        Self::Gold,
        Self::Lapis,
        Self::Emerald,
        Self::Diamond,
    ];

    /// The saved int (`OreDeposit.java:26-33`'s first enum argument).
    pub fn value(self) -> i32 {
        match self {
            Self::Cobble => 0,
            Self::Coal => 1,
            Self::Iron => 2,
            Self::Redstone => 3,
            Self::Gold => 4,
            Self::Lapis => 5,
            Self::Emerald => 6,
            Self::Diamond => 7,
        }
    }

    pub fn from_value(value: i32) -> Option<Self> {
        Self::ALL.iter().copied().find(|ore| ore.value() == value)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cobble => "cobble",
            Self::Coal => "coal",
            Self::Iron => "iron",
            Self::Redstone => "redstone",
            Self::Gold => "gold",
            Self::Lapis => "lapis",
            Self::Emerald => "emerald",
            Self::Diamond => "diamond",
        }
    }

    /// The vanilla block the deposit is made of (`OreDeposit.java:26-33`).
    pub fn block_id(self) -> &'static str {
        match self {
            Self::Cobble => "minecraft:cobblestone",
            Self::Coal => "minecraft:coal_ore",
            Self::Iron => "minecraft:iron_ore",
            Self::Redstone => "minecraft:redstone_ore",
            Self::Gold => "minecraft:gold_ore",
            Self::Lapis => "minecraft:lapis_ore",
            Self::Emerald => "minecraft:emerald_ore",
            Self::Diamond => "minecraft:diamond_ore",
        }
    }

    /// The cumulative `nextInt(100)` threshold at or above which this type is
    /// possible at the jar defaults (`OreDeposit.java:26-33`: each threshold
    /// is the config weight plus the previous type's threshold).
    pub fn threshold(self) -> i32 {
        Self::thresholds(&Config::DEFAULT.ore_weights)[self.value() as usize]
    }

    /// The cumulative thresholds a weight table stacks to, in enum order.
    pub fn thresholds(weights: &[i32; 8]) -> [i32; 8] {
        let mut stacked = [0; 8];
        let mut total = 0;
        for (index, weight) in weights.iter().enumerate() {
            total += *weight;
            stacked[index] = total;
        }
        stacked
    }

    /// The ore a `nextInt(100)` roll selects: the first type whose cumulative
    /// threshold is above the roll, else the cobble default.
    pub fn from_roll(roll: i32) -> Self {
        Self::from_roll_with(roll, &Config::DEFAULT.ore_weights)
    }

    /// [`OreType::from_roll`] under a configured weight table.
    pub fn from_roll_with(roll: i32, weights: &[i32; 8]) -> Self {
        let stacked = Self::thresholds(weights);
        Self::ALL
            .iter()
            .copied()
            .find(|ore| roll < stacked[ore.value() as usize])
            .unwrap_or(Self::Cobble)
    }
}

/// The curved rail shape at a turn's corner cell: it joins the arm back toward
/// where the run entered (the opposite of the incoming facing) to the arm out
/// along the exit facing. Upstream hard-codes `SOUTH_WEST`/`SOUTH_EAST`
/// (`SmallTunnelTurn.java:142-154`), the right slope for only some facings; the
/// port derives the shape from the piece's own facings, as it does for stairs.
pub fn turn_corner_shape(incoming: Facing, exit: Facing) -> &'static str {
    let entry = incoming.opposite();
    match (entry, exit) {
        (Facing::North, Facing::East) | (Facing::East, Facing::North) => "north_east",
        (Facing::North, Facing::West) | (Facing::West, Facing::North) => "north_west",
        (Facing::South, Facing::East) | (Facing::East, Facing::South) => "south_east",
        (Facing::South, Facing::West) | (Facing::West, Facing::South) => "south_west",
        // Perpendicular arms are the only case a turn produces; anything else
        // keeps the flat rail along the incoming axis.
        _ if incoming.axis() == 2 => "north_south",
        _ => "east_west",
    }
}

/// An opening a corridor carves in its own side wall for an attached piece: `len` blocks of the
/// wall, `along` blocks into the corridor, on the `side` the piece hangs off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    pub along: i32,
    pub len: i32,
    pub side: Facing,
}

/// One piece of an assembly: what it places, where, and which way its local frame runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PieceSpec {
    pub kind: PieceKind,
    pub bounds: Box3,
    pub facing: Facing,
    /// The chain depth (`genDepth` upstream) the piece was added at.
    pub depth: i32,
    /// Corridors only: the wall openings for the branches and rooms hanging off this segment.
    pub openings: Vec<Opening>,
    /// Corridors only: which line the piece's legs stand on, from the config's `legVariant`.
    pub leg_variant: LegVariant,
    /// Turns only: which way the run leaves the piece. `None` on every other kind,
    /// and on a saved piece from before the turn kind existed (no `turn` field).
    pub turn: Option<TurnDirection>,
    /// Ore deposits only: which ore the deposit is made of, drawn by
    /// `OreDeposit.addChildren` after the piece is placed. `None` on every
    /// other kind; an ore-deposit tag saved without the field loads as
    /// [`OreType::Cobble`], upstream's `getInt` default (see `pieces`).
    pub ore: Option<OreType>,
    /// Rooms only: whether a side-room dungeon was spawned below this room
    /// (upstream's `hasDownstairs`, `SideRoom.java:35`, saved at `:58`).
    /// A dungeon below replaces the room's corner legs with the ladder and
    /// trapdoor down to it (`SideRoom.postProcess:119-120,148-156`). `false`
    /// on every other kind, and on a room tag saved before the dungeon kind
    /// existed (no `hasDownstairs` field).
    pub downstairs: bool,
    /// Entrances only: the direction the surface tunnel leaves the shaft by
    /// (upstream's `tunnelDir`, `VerticalEntrance.java:71`), so the entrance's own
    /// writer carves the opening in that wall at the tunnel's band. `None` when no
    /// tunnel was chosen — and on a saved entrance from before the tunnel kind
    /// existed (no `tunnel` field). The tunnel piece itself carries the length in
    /// its bounds; the entrance needs only the way out.
    pub tunnel: Option<Facing>,
}

impl PieceSpec {
    /// The world position of a local cell: secondary `side` along the right vector, `y` up from
    /// the floor, `along` from the piece's near face into its facing.
    pub fn local_to_world(&self, local: [i32; 3]) -> [i32; 3] {
        let secondary = self.facing.right();
        let secondary_axis = if secondary[0] != 0 { 0 } else { 2 };
        let main_axis = self.facing.axis();
        let along = match self.facing {
            Facing::South | Facing::East => self.bounds.min[main_axis] + local[2],
            Facing::North => self.bounds.max[main_axis] - local[2],
            Facing::West => self.bounds.max[main_axis] - local[2],
        };
        let mut world = [0; 3];
        world[secondary_axis] = self.bounds.min[secondary_axis] + local[0];
        world[1] = self.bounds.min[1] + local[1];
        world[main_axis] = along;
        world
    }

    /// The piece's bounds from its local frame's two extreme corners, for tests and readouts.
    pub fn corners(&self) -> (Box3, Box3) {
        let dims = self.dims();
        let first = self.local_to_world([0, 0, 0]);
        let last = self.local_to_world([dims[0] - 1, dims[1] - 1, dims[2] - 1]);
        (self.bounds, first_inclusive(first, last))
    }

    pub fn dims(&self) -> [i32; 3] {
        let [width, height, length] = match self.kind {
            PieceKind::Entrance => SHAFT_DIMS,
            PieceKind::Corridor => CORRIDOR_DIMS,
            PieceKind::Branch => BRANCH_DIMS,
            PieceKind::Stairs => STAIRS_DIMS,
            PieceKind::Turn => TURN_DIMS,
            PieceKind::Intersection4 => INTERSECTION4_DIMS,
            PieceKind::Intersection5 => INTERSECTION5_DIMS,
            PieceKind::OreDeposit => ORE_DEPOSIT_DIMS,
            PieceKind::ZombieVillagerRoom => ZOMBIE_ROOM_DIMS,
            PieceKind::Room => ROOM_DIMS,
            PieceKind::SideRoomDungeon => SIDE_ROOM_DUNGEON_DIMS,
            // The tunnel's length is the choice upstream made, read off its own box
            // along its facing axis (a saved tunnel keeps the length it was
            // generated with).
            PieceKind::SurfaceTunnel => [
                SURFACE_TUNNEL_WIDTH,
                SURFACE_TUNNEL_HEIGHT,
                self.bounds.span()[self.facing.axis()].max(1),
            ],
        };
        let height = if self.kind == PieceKind::Entrance {
            self.bounds.span()[1].max(height)
        } else {
            height
        };
        [width, height, length]
    }
}

fn first_inclusive(a: [i32; 3], b: [i32; 3]) -> Box3 {
    Box3::new(
        std::array::from_fn(|axis| a[axis].min(b[axis])),
        std::array::from_fn(|axis| a[axis].max(b[axis])),
    )
}

/// Why an assembly could not be built, or stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The build asked for fewer pieces than an entrance and one corridor need.
    Budget { needed: usize, budget: usize },
    /// The surface is too low over this column: a shaft shorter than four blocks cannot be climbed.
    Shaft { floor: i32, ceiling: i32 },
    /// The floor was clamped into the level's own height range.
    FloorClamped { asked: i32, clamped: i32 },
}

/// A start's pieces for one chunk.
#[derive(Clone, Debug, PartialEq)]
pub struct Assembly {
    pub start: [i32; 3],
    pub pieces: Vec<PieceSpec>,
    /// True when the budget stopped the chain before it was finished.
    pub truncated: bool,
    pub refusal: Option<Refusal>,
    /// The settings this start was generated with (the request's config),
    /// snapshotted so the readout names the values in force at generation
    /// time even if the file is edited afterwards.
    pub config: Config,
}

impl Assembly {
    pub fn refused(refusal: Refusal) -> Self {
        Self {
            start: [0; 3],
            pieces: Vec::new(),
            truncated: false,
            refusal: Some(refusal),
            config: Config::DEFAULT,
        }
    }

    pub fn count(&self, kind: PieceKind) -> usize {
        self.pieces
            .iter()
            .filter(|piece| piece.kind == kind)
            .count()
    }

    pub fn total(&self) -> usize {
        self.pieces.len()
    }

    /// The carts this start's rail-bearing pieces carry, by
    /// [`minecart_cells_for_piece`] — the same precomputed rule the writers
    /// emit from, so the readout and the world agree on the count.
    pub fn minecart_count(&self) -> usize {
        self.pieces
            .iter()
            .map(|piece| minecart_cells_for_piece_with(piece, &self.config).len())
            .sum()
    }

    /// The wall torches this start's branch pieces carry, by
    /// [`branch_torch_cells_for_piece`] — the same precomputed rule the branch
    /// writer emits from, so the readout and the world agree on the count.
    pub fn torch_count(&self) -> usize {
        self.pieces
            .iter()
            .map(|piece| branch_torch_cells_for_piece_with(piece, &self.config).len())
            .sum()
    }

    /// The readout's one-line summary: `9 pieces (entrance 1, corridor 3, branch 3, stairs 1, turns 1, intersections 0, intersections5 0, room 2, ore deposits 0, zombie rooms 0, dungeons 0, tunnels 0, minecarts 0, torches 0)`.
    pub fn summary(&self) -> String {
        let mut text = format!(
            "{} pieces (entrance {}, corridor {}, branch {}, stairs {}, turns {}, intersections {}, intersections5 {}, room {}, ore deposits {}, zombie rooms {}, dungeons {}, tunnels {}, minecarts {}, torches {})",
            self.total(),
            self.count(PieceKind::Entrance),
            self.count(PieceKind::Corridor),
            self.count(PieceKind::Branch),
            self.count(PieceKind::Stairs),
            self.count(PieceKind::Turn),
            self.count(PieceKind::Intersection4),
            self.count(PieceKind::Intersection5),
            self.count(PieceKind::Room),
            self.count(PieceKind::OreDeposit),
            self.count(PieceKind::ZombieVillagerRoom),
            self.count(PieceKind::SideRoomDungeon),
            self.count(PieceKind::SurfaceTunnel),
            self.minecart_count(),
            self.torch_count(),
        );
        if self.truncated {
            text.push_str(", truncated by the budget");
        }
        if let Some(refusal) = self.refusal {
            text.push_str(&format!(", refused {refusal:?}"));
        }
        text
    }
}

/// What the layout needs to know about the chunk it starts in.
#[derive(Clone, Copy, Debug)]
pub struct LayoutRequest {
    pub chunk: [i32; 2],
    /// The floor the caller drew (`findGenerationPoint`), already in the level's height range.
    pub floor_y: i32,
    /// The first free height above the chunk's centre column.
    pub surface_y: i32,
    /// The surface ring around the shaft ([`SurfaceRing`]): the samples
    /// `determine_surface_tunnel` chooses the surface tunnel's direction and length
    /// from. `surface_y` is the ring's own 5×5 minimum, as upstream's ceiling is.
    pub surface_ring: SurfaceRing,
    pub facing: Facing,
    pub world_min_y: i32,
    pub world_max_y: i32,
    /// The most pieces this start may emit.
    pub budget: usize,
    /// The config's `legVariant`: which interior line a corridor's legs stand on.
    pub leg_variant: LegVariant,
    /// The mod settings in force (`ConfigModule`): every rate, the ore
    /// weights and the chain length this layout rolls against.
    pub config: Config,
}

impl LayoutRequest {
    pub fn probe() -> Self {
        Self {
            chunk: PROBE_CHUNK,
            floor_y: PROBE_FLOOR_Y,
            surface_y: PROBE_SURFACE_Y,
            surface_ring: SurfaceRing::flat(PROBE_SURFACE_Y),
            facing: Facing::South,
            world_min_y: -64,
            world_max_y: 320,
            budget: MAX_PIECES,
            leg_variant: LegVariant::Edge,
            config: Config::DEFAULT,
        }
    }
}

/// The chunk's start corner: upstream's `chunkPos.getBlockX(3)`, `getBlockZ(3)`.
pub fn chunk_origin(chunk: [i32; 2]) -> [i32; 3] {
    [chunk[0] * 16 + 3, 0, chunk[1] * 16 + 3]
}

/// The height a floor is clamped into: the level's own range, with room for the shaft's legs.
pub fn clamp_floor(floor_y: i32, world_min_y: i32, world_max_y: i32) -> i32 {
    let lowest = world_min_y + 6;
    let highest = world_max_y - 10;
    if highest < lowest {
        return lowest;
    }
    floor_y.clamp(lowest, highest)
}

/// The shaft's top: two blocks below the surface (`VerticalEntrance.determineDirection`'s
/// `ceilingHeight = minSurfaceHeight - 2`), never above the level's ceiling.
pub fn shaft_ceiling(surface_y: i32, world_max_y: i32) -> i32 {
    (surface_y - 2).min(world_max_y - 2)
}

/// A shaft must clear four blocks of climb, the ladder's length plus the doorway.
pub fn shaft_fits(floor_y: i32, ceiling_y: i32) -> bool {
    ceiling_y - floor_y >= 4
}

/// The surface heights sampled around a shaft for the surface-tunnel choice:
/// `rays[direction][step]` is the surface height at distance `step + 2` from the shaft
/// centre along that direction, in [`SURFACE_TUNNEL_DIRECTIONS`] order. The glue samples
/// these with `GenerationContext::base_height` (the pin's heightmap surface) and hands
/// them over; the layout only ever reads the ring, which is what makes the choice
/// testable with a stubbed ring and no game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceRing {
    pub rays: [[i32; SURFACE_TUNNEL_RAY_STEPS]; 4],
}

impl SurfaceRing {
    /// A ring whose every sample is `height` — flat terrain, which never drops to a
    /// tunnel floor, so no tunnel is chosen. This is the probe's and most tests' ring.
    pub fn flat(height: i32) -> Self {
        Self {
            rays: [[height; SURFACE_TUNNEL_RAY_STEPS]; 4],
        }
    }

    /// The sample `distance` blocks from the shaft centre along `facing` (distance 2 is
    /// the shaft's edge column, the first sample upstream reads).
    pub fn at(&self, facing: Facing, distance: i32) -> i32 {
        let direction = SURFACE_TUNNEL_DIRECTIONS
            .iter()
            .position(|candidate| *candidate == facing)
            .unwrap_or(0);
        let step = (distance - 2).clamp(0, SURFACE_TUNNEL_RAY_STEPS as i32 - 1) as usize;
        self.rays[direction][step]
    }
}

/// The surface tunnel's choice (`VerticalEntrance.determineDirection:300-361`): the
/// direction whose terrain first drops to the tunnel floor, and the length upstream
/// records for it (`tunnelLength`, the step index `i` at which the drop was found —
/// the tunnel's far face sits `length + 2` blocks from the shaft centre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TunnelChoice {
    pub facing: Facing,
    pub length: i32,
}

/// `VerticalEntrance.determineDirection` over a sampled ring: refuse when the shaft's
/// own surface is below [`SURFACE_TUNNEL_MIN_SURFACE`] or never resolved
/// (`surface_y == world_max_y - 1`, upstream's untouched sentinel `:324`), then walk
/// tier by tier — three radii of eight, directions in [`SURFACE_TUNNEL_DIRECTIONS`]
/// order — and take the first column whose surface is at or below the tunnel floor
/// (`ceilingHeight - 4`, `:327,349`) and above 1 (`:349`). `surface_y` is the lowest
/// sample over the shaft's 5×5, as upstream's `minSurfaceHeight` (`:304-321`).
pub fn determine_surface_tunnel(
    surface_y: i32,
    world_max_y: i32,
    ring: &SurfaceRing,
) -> Option<TunnelChoice> {
    if surface_y < SURFACE_TUNNEL_MIN_SURFACE || surface_y == world_max_y - 1 {
        return None;
    }
    let tunnel_floor = shaft_ceiling(surface_y, world_max_y) - 4;
    for tier in 0..SURFACE_TUNNEL_MAX_RADIAL {
        for (direction, facing) in SURFACE_TUNNEL_DIRECTIONS.iter().enumerate() {
            for step_in_tier in 0..SURFACE_TUNNEL_RADIUS {
                let index = tier * SURFACE_TUNNEL_RADIUS as usize + step_in_tier as usize;
                let surface = ring.rays[direction][index];
                if surface > 1 && surface <= tunnel_floor {
                    return Some(TunnelChoice {
                        facing: *facing,
                        length: index as i32,
                    });
                }
            }
        }
    }
    None
}

/// The bounds of the surface tunnel a choice carves: five wide on the shaft's centre
/// line, five high with its floor at `ceiling_y - 4` (the top four layers of the shaft,
/// `determineDirection:326-327,352`), starting one block past the shaft's wall — the
/// wall column itself belongs to the entrance, which carves the opening in it — and
/// running to `length + 2` blocks from the centre, the column where upstream found
/// the drop (`tunnelLength = i` at distance `i + 2`, `:353`).
pub fn surface_tunnel_box(start: [i32; 3], ceiling_y: i32, choice: TunnelChoice) -> Box3 {
    let step = choice.facing.step();
    let near = [
        start[0] + step[0] * 3,
        ceiling_y - 4,
        start[2] + step[2] * 3,
    ];
    piece_box(
        near,
        choice.facing,
        [SURFACE_TUNNEL_WIDTH, SURFACE_TUNNEL_HEIGHT, choice.length],
    )
}

/// The bounds a piece with `dims` (secondary × height × length) occupies when its near face is at
/// `near` and it runs into `facing`. The width is centred on the near point, as upstream's
/// entrance places its 9-wide corridor on the 5-wide shaft's centre.
pub fn piece_box(near: [i32; 3], facing: Facing, dims: [i32; 3]) -> Box3 {
    let [width, height, length] = dims;
    let mut min = near;
    let mut max = near;
    max[1] = near[1] + height - 1;
    let main_axis = facing.axis();
    match facing {
        Facing::South | Facing::East => {
            min[main_axis] = near[main_axis];
            max[main_axis] = near[main_axis] + length - 1;
        }
        Facing::North | Facing::West => {
            min[main_axis] = near[main_axis] - length + 1;
            max[main_axis] = near[main_axis];
        }
    }
    let secondary = facing.right();
    let secondary_axis = if secondary[0] != 0 { 0 } else { 2 };
    let half = (width - 1) / 2;
    min[secondary_axis] = near[secondary_axis] - half;
    max[secondary_axis] = near[secondary_axis] + (width - 1 - half);
    Box3::new(min, max)
}

/// The bounds of the dungeon a workstation room spawns below itself:
/// `SideRoom.addChildren:82-94` anchors it per facing (`minY - 4`, six along
/// the room from its near secondary edge) and
/// `SideRoomDungeon.determineBoxPosition:50-74` extends the 9×4×9 box from
/// that anchor — four either side on the secondary axis, nine along the main
/// axis away from the room's face on the corridor side. The room's downstairs
/// ladder at local `[6, 0, 1]` and the dungeon's at `[4, 1..3, 1]` align
/// under this geometry on every facing.
pub fn side_room_dungeon_box(room: &Box3, facing: Facing) -> Box3 {
    let y = room.min[1] - 4;
    match facing {
        Facing::North => Box3::new(
            [room.min[0] + 2, y, room.max[2] - 8],
            [room.min[0] + 10, y + 3, room.max[2]],
        ),
        Facing::South => Box3::new(
            [room.min[0] + 2, y, room.min[2]],
            [room.min[0] + 10, y + 3, room.min[2] + 8],
        ),
        Facing::West => Box3::new(
            [room.max[0] - 8, y, room.min[2] + 2],
            [room.max[0], y + 3, room.min[2] + 10],
        ),
        Facing::East => Box3::new(
            [room.min[0], y, room.min[2] + 2],
            [room.min[0] + 8, y + 3, room.min[2] + 10],
        ),
    }
}

/// The entrance's shaft bounds: 5×5 centred on the start corner, from the floor to `ceiling_y`.
pub fn entrance_box(start: [i32; 3], floor_y: i32, ceiling_y: i32) -> Box3 {
    let half = (SHAFT_DIMS[0] - 1) / 2;
    Box3::new(
        [start[0] - half, floor_y, start[2] - half],
        [start[0] + half, ceiling_y, start[2] + half],
    )
}

/// Build a start's pieces: the entrance, the corridor chain, straight branch corridors and the
/// workstation rooms. Deterministic for the random source it is given; bounded by `budget`.
pub fn assemble<R: Roll>(random: &mut R, request: &LayoutRequest) -> Assembly {
    let mut assembly = Assembly {
        start: [0; 3],
        pieces: Vec::new(),
        truncated: false,
        refusal: None,
        config: request.config,
    };
    let chain_length = request.config.small_shaft_piece_chain_length;
    let max_segments = chain_length.max(0) as usize;
    if request.budget < 2 {
        return Assembly::refused(Refusal::Budget {
            needed: 2,
            budget: request.budget,
        });
    }

    let origin = chunk_origin(request.chunk);
    let floor_y = clamp_floor(request.floor_y, request.world_min_y, request.world_max_y);
    if floor_y != request.floor_y {
        assembly.refusal = Some(Refusal::FloorClamped {
            asked: request.floor_y,
            clamped: floor_y,
        });
    }
    let ceiling_y = shaft_ceiling(request.surface_y, request.world_max_y);
    if !shaft_fits(floor_y, ceiling_y) {
        return Assembly {
            refusal: Some(Refusal::Shaft {
                floor: floor_y,
                ceiling: ceiling_y,
            }),
            ..assembly
        };
    }

    let start = [origin[0], floor_y, origin[2]];
    assembly.start = start;
    let entrance = PieceSpec {
        kind: PieceKind::Entrance,
        bounds: entrance_box(start, floor_y, ceiling_y),
        facing: request.facing,
        depth: -1,
        openings: Vec::new(),
        leg_variant: request.leg_variant,
        turn: None,
        ore: None,
        downstairs: false,
        tunnel: None,
    };
    // The budget was refused below 2 above and the assembly is empty, so the
    // entrance always lands at index 0.
    let entrance_index = push(&mut assembly, entrance, request.budget).unwrap_or(0);

    // The surface tunnel (`VerticalEntrance.determineDirection:300-361`): the ring
    // sampled around this shaft chooses a direction and a length — the first
    // column in tier order whose surface drops to the tunnel floor — and the
    // tunnel carves out of the shaft's top four layers toward it. Upstream decides
    // this in the entrance's `postProcess`, over a 49-wide bounds; the port samples
    // the ring at generation time (the glue's `base_height` reads) and emits the
    // tunnel as its own piece beside the entrance, which saves the facing and
    // carves the mouth. A choice at length 0 puts the drop-off on the shaft's own
    // edge column, where there is no block past the wall to carve, so it emits
    // nothing. Only a placed tunnel sets the entrance's `tunnel`, as upstream's
    // `hasTunnel` gates the carve (`:118-123`).
    if let Some(choice) = determine_surface_tunnel(
        request.surface_y,
        request.world_max_y,
        &request.surface_ring,
    ) && choice.length >= 1
    {
        let bounds = surface_tunnel_box(start, ceiling_y, choice);
        if bounds.min[1] >= request.world_min_y && bounds.max[1] < request.world_max_y {
            let tunnel = PieceSpec {
                kind: PieceKind::SurfaceTunnel,
                bounds,
                facing: choice.facing,
                depth: -1,
                openings: Vec::new(),
                leg_variant: request.leg_variant,
                turn: None,
                ore: None,
                downstairs: false,
                tunnel: None,
            };
            if push(&mut assembly, tunnel, request.budget).is_some()
                && let Some(entrance) = assembly.pieces.get_mut(entrance_index)
            {
                entrance.tunnel = Some(choice.facing);
            }
        }
    }

    // The corridor starts three blocks off the shaft's centre, as upstream places it, and runs in
    // the same direction; each segment's far face is the next segment's near face.
    let step = request.facing.step();
    let mut near = [start[0] + step[0] * 3, floor_y, start[2] + step[2] * 3];
    let mut depth = 0;
    loop {
        if depth > MAX_CORRIDOR_DEPTH {
            break;
        }
        let roll = random.next_i32(100);
        if !(roll >= 10 || depth < 2) {
            break;
        }
        let bounds = piece_box(near, request.facing, CORRIDOR_DIMS);
        let corridor = PieceSpec {
            kind: PieceKind::Corridor,
            bounds,
            facing: request.facing,
            depth,
            openings: Vec::new(),
            leg_variant: request.leg_variant,
            turn: None,
            ore: None,
            downstairs: false,
            tunnel: None,
        };
        let Some(corridor_index) = push(&mut assembly, corridor, request.budget) else {
            break;
        };

        // Branches hang off both side walls, rolled per position along the
        // segment (upstream `BigTunnel.buildSmallShaftsLeft/Right`,
        // `BigTunnel.java:699-782`, called left then right from
        // `BigTunnel.addChildren:153-154`): each sweep enumerates 19 centred
        // positions (`SMALL_SHAFT_SWEEP_POSITIONS`), one `nextFloat` against
        // [`SMALL_SHAFT_SPAWN_RATE`] per position, and a hit places its whole
        // run before the sweep's spacing draw advances it 6..=12 positions.
        // A hit is a run of at most [`SMALL_SHAFT_PIECE_CHAIN_LENGTH`]
        // segments in total (upstream places its end-of-chain piece there).
        // The run is a pending-segment worklist, not a linear chain: a
        // straight segment, a stair and a turn each enqueue the one segment
        // after them (a turn along its exit facing,
        // `SmallTunnelTurn.addChildren:87-101`; a stair four blocks higher),
        // while an intersection4 enqueues three — straight and both sides at
        // `minY + 3` (`LayeredIntersection4.addChildren:93-95`) — while an
        // intersection5 enqueues four, both sides at `minY` and both sides at
        // `minY + 5` (`LayeredIntersection5.addChildren:90-93`). The queue is
        // breadth-first, so an intersection's continuations are placed before
        // any deeper descendants, and `run_segments` bounds the run as a
        // whole: continuations count towards the 9. With no intersection
        // queued this is exactly the old linear loop — one pending segment
        // at a time, the same draws in the same order.
        for (side, first_centre) in [
            (left_of(request.facing), SMALL_SHAFT_LEFT_FIRST_CENTRE),
            (right_of(request.facing), SMALL_SHAFT_RIGHT_FIRST_CENTRE),
        ] {
            let mut centre = first_centre;
            while centre < first_centre + SMALL_SHAFT_SWEEP_POSITIONS {
                if random.next_f32() >= request.config.small_shaft_spawn_rate {
                    centre += 1;
                    continue;
                }
                let mut branch_near = offset_off_wall_at(&bounds, request.facing, side, centre);
                branch_near[1] = floor_y;
                let mut pending: std::collections::VecDeque<PendingSegment> =
                    std::collections::VecDeque::new();
                pending.push_back(PendingSegment {
                    near: branch_near,
                    facing: side,
                    chain: 0,
                    first: true,
                    reserved: false,
                });
                let mut run_segments = 0_usize;
                let mut reserved = 0_usize;
                while let Some(segment) = pending.pop_front() {
                    // The run's total is the configured chain length: an
                    // end-of-chain segment (`chain > length - 2`, upstream's
                    // guard at `BetterMineshaftGenerator.java:35`) still
                    // places its end piece even at a degenerate length of 0,
                    // where every first segment is already past the end.
                    let at_end = (segment.chain as i32) > chain_length - 2;
                    // The degenerate length-0 run: its bound is already spent
                    // before its first segment, which is nevertheless the
                    // end piece upstream returns for it.
                    let degenerate_end =
                        at_end && max_segments == 0 && run_segments + reserved == 0;
                    if segment.reserved {
                        reserved -= 1;
                    } else if !degenerate_end
                        && (run_segments + reserved >= max_segments
                            || segment.chain >= max_segments)
                    {
                        // A plain successor with no slot left in the run's total
                        // (the reserved continuations keep theirs) spawns nothing.
                        continue;
                    }
                    let chain = segment.chain;
                    // `generateAndAddSmallTunnelPiece`'s roll order
                    // (`BetterMineshaftGenerator.java:63-103`): an intersection4 at
                    // `>= 90` past the third segment and before the last two, then a
                    // stair at `>= 80`, then a turn at `>= 70` past the third segment,
                    // then an intersection5 at `>= 60` past the third segment and
                    // before the last two (`:87-94`), else a straight branch. An
                    // intersection additionally needs room for itself and its
                    // continuations inside the run's total bound — itself + 3 for
                    // intersection4, itself + 4 for intersection5; otherwise the
                    // roll falls through exactly as upstream's `else if` chain does
                    // when its guard fails. Upstream's turn has no last-segment
                    // guard of its own, but the segment at `chainLength > 9 - 2` is
                    // the end-of-chain piece, so a turn is always followed by at
                    // least that piece; the port's nine segments are all tunnel
                    // pieces, so a turn here also needs a successor segment inside
                    // the bound.
                    let roll = random.next_i32(100);
                    // End of chain (`BetterMineshaftGenerator.java:34-60`): the
                    // same roll decides — below the zombie-room rate a
                    // zombie-villager room, otherwise an ore deposit. The end
                    // piece is the run's ninth segment and spawns no successor.
                    // Reserved accounting is unchanged: a plain successor still
                    // needs its slot in the 9-total (checked above), and a
                    // reserved continuation keeps the slot it was promised.
                    let end_of_chain = (chain as i32) > chain_length - 2;
                    let zombie_room =
                        end_of_chain && roll < request.config.zombie_villager_room_spawn_rate;
                    // Ores disabled: upstream's end segment returns null
                    // (`BetterMineshaftGenerator.java:50`), placing nothing.
                    let ore_deposit = end_of_chain && !zombie_room && request.config.ores_enabled;
                    if end_of_chain && !zombie_room && !request.config.ores_enabled {
                        continue;
                    }
                    let intersection = roll >= INTERSECTION4_ROLL_MIN
                        && chain > 2
                        && (chain as i32) < chain_length - 2
                        && run_segments + reserved + 4 <= max_segments;
                    let stairs = !intersection && !end_of_chain && roll >= STAIRS_ROLL_MIN;
                    let turn = !intersection
                        && !stairs
                        && roll >= TURN_ROLL_MIN
                        && chain > 2
                        && chain + 1 < max_segments;
                    let intersection5 = !intersection
                        && !stairs
                        && !turn
                        && roll >= INTERSECTION5_ROLL_MIN
                        && chain > 2
                        && (chain as i32) < chain_length - 2
                        && run_segments + reserved + 5 <= max_segments;
                    let turn_direction = if turn {
                        Some(if random.next_bool() {
                            TurnDirection::Left
                        } else {
                            TurnDirection::Right
                        })
                    } else {
                        None
                    };
                    let dims = if zombie_room {
                        ZOMBIE_ROOM_DIMS
                    } else if ore_deposit {
                        ORE_DEPOSIT_DIMS
                    } else if intersection {
                        INTERSECTION4_DIMS
                    } else if intersection5 {
                        INTERSECTION5_DIMS
                    } else if stairs {
                        STAIRS_DIMS
                    } else if turn {
                        TURN_DIMS
                    } else {
                        BRANCH_DIMS
                    };
                    // An intersection4 sits three blocks below the floor it is entered
                    // at (`determineBoxPosition`: `y - 3`), so its continuations at
                    // `minY + 3` resume on the incoming floor. An intersection5 has
                    // no such dip (`LayeredIntersection5.determineBoxPosition:50`
                    // takes `y`): entered at its own floor, its lower continuations
                    // resume there and its upper ones one floor (five) above.
                    let mut near = segment.near;
                    if intersection {
                        near[1] -= INTERSECTION_SIDE_RISE;
                    }
                    let branch_box = piece_box(near, segment.facing, dims);
                    if segment.first {
                        let door =
                            attached_opening(&bounds, request.facing, &branch_box, side, 1, 3);
                        if let Some(corridor) = assembly.pieces.get_mut(corridor_index) {
                            corridor.openings.push(door);
                        }
                    }
                    let branch = PieceSpec {
                        kind: if zombie_room {
                            PieceKind::ZombieVillagerRoom
                        } else if ore_deposit {
                            PieceKind::OreDeposit
                        } else if intersection {
                            PieceKind::Intersection4
                        } else if intersection5 {
                            PieceKind::Intersection5
                        } else if stairs {
                            PieceKind::Stairs
                        } else if turn {
                            PieceKind::Turn
                        } else {
                            PieceKind::Branch
                        },
                        bounds: branch_box,
                        facing: segment.facing,
                        depth,
                        openings: Vec::new(),
                        leg_variant: request.leg_variant,
                        turn: turn_direction,
                        ore: None,
                        downstairs: false,
                        tunnel: None,
                    };
                    let Some(piece_index) = push(&mut assembly, branch, request.budget) else {
                        // A colliding or unfunded segment spawns nothing, as
                        // upstream's null box does; queued siblings still place.
                        continue;
                    };
                    run_segments += 1;
                    if ore_deposit {
                        // `OreDeposit.addChildren` (`:94-110`): after the piece is
                        // placed, one `nextInt(100)` roll selects the ore type by
                        // the cumulative thresholds, defaulting to cobble.
                        assembly.pieces[piece_index].ore = Some(OreType::from_roll_with(
                            random.next_i32(100),
                            &request.config.ore_weights,
                        ));
                    }
                    if zombie_room || ore_deposit {
                        // End of chain: an end piece spawns no successor
                        // (`ZombieVillagerRoom.addChildren` is empty;
                        // `OreDeposit.addChildren` only chooses its type above).
                    } else if intersection {
                        for (cont_near, cont_facing) in
                            intersection_continuations(&branch_box, segment.facing)
                        {
                            pending.push_back(PendingSegment {
                                near: cont_near,
                                facing: cont_facing,
                                chain: chain + 1,
                                first: false,
                                reserved: true,
                            });
                            reserved += 1;
                        }
                    } else if intersection5 {
                        for (cont_near, cont_facing) in
                            intersection5_continuations(&branch_box, segment.facing)
                        {
                            pending.push_back(PendingSegment {
                                near: cont_near,
                                facing: cont_facing,
                                chain: chain + 1,
                                first: false,
                                reserved: true,
                            });
                            reserved += 1;
                        }
                    } else if let Some(direction) = turn_direction {
                        let exit = direction.exit_facing(segment.facing);
                        pending.push_back(PendingSegment {
                            near: post_turn_near(&branch_box, exit, segment.near[1]),
                            facing: exit,
                            chain: chain + 1,
                            first: false,
                            reserved: false,
                        });
                    } else {
                        let next_floor = segment.near[1] + if stairs { STAIRS_RISE } else { 0 };
                        pending.push_back(PendingSegment {
                            near: exit_near(&branch_box, segment.facing, next_floor),
                            facing: segment.facing,
                            chain: chain + 1,
                            first: false,
                            reserved: false,
                        });
                    }
                    // Upstream's spacing draw (`BigTunnel.java:736,778`): after a
                    // hit — placed or collided, since the draw follows the whole
                    // `generateAndAddSmallTunnelPiece` call — the sweep jumps
                    // `nextInt(7) + 5` positions, then the loop step.
                    centre += random.next_i32(7) + 5 + 1;
                }
            }
        }

        // The workstation room hangs off the other side wall, three blocks in from the segment's
        // near face (`buildSideRooms*`: `n + 9` of a 24-long piece).
        if random.next_f32() < request.config.workstation_spawn_rate {
            let side = if random.next_i32(2) == 0 {
                left_of(request.facing)
            } else {
                right_of(request.facing)
            };
            let room_near = offset_off_wall_at(&bounds, request.facing, side, 9);
            let room_box = piece_box(room_near, side, ROOM_DIMS);
            let door = attached_opening(&bounds, request.facing, &room_box, side, 4, 2);
            if let Some(corridor) = assembly.pieces.get_mut(corridor_index) {
                corridor.openings.push(door);
            }
            let room = PieceSpec {
                kind: PieceKind::Room,
                bounds: room_box,
                facing: side,
                depth,
                openings: Vec::new(),
                leg_variant: request.leg_variant,
                turn: None,
                ore: None,
                downstairs: false,
                tunnel: None,
            };
            let room_index = push(&mut assembly, room, request.budget);
            // `SideRoom.addChildren:73-96`: a placed room rolls
            // `workstationDungeonSpawnRate` once, and on the roll spawns its
            // dungeon at `minY - 4` (`generateAndAddSideRoomDungeonPiece`);
            // only the placed dungeon sets `hasDownstairs` (`:96-98`), so a
            // colliding or unfunded dungeon leaves the room leg-only.
            if let Some(room_index) = room_index
                && random.next_f32() < request.config.workstation_dungeon_spawn_rate
            {
                let dungeon = PieceSpec {
                    kind: PieceKind::SideRoomDungeon,
                    bounds: side_room_dungeon_box(&room_box, side),
                    facing: side,
                    depth,
                    openings: Vec::new(),
                    leg_variant: request.leg_variant,
                    turn: None,
                    ore: None,
                    downstairs: false,
                    tunnel: None,
                };
                if push(&mut assembly, dungeon, request.budget).is_some()
                    && let Some(room) = assembly.pieces.get_mut(room_index)
                {
                    room.downstairs = true;
                }
            }
        }

        // The far face is the box's high coordinate on a positive run and its low one on a
        // negative run; the next segment starts one block beyond it.
        let main_axis = request.facing.axis();
        near = match request.facing {
            Facing::South | Facing::East => {
                let mut next = near;
                next[main_axis] = bounds.max[main_axis] + 1;
                next
            }
            Facing::North | Facing::West => {
                let mut next = near;
                next[main_axis] = bounds.min[main_axis] - 1;
                next
            }
        };
        depth += 1;
    }
    assembly
}

/// One segment of a branch run waiting to be placed: its near point (secondary
/// centre, near face, floor), the facing it runs along, its depth in the run's
/// segment tree (`chainLength` upstream), and whether it is the run's first
/// segment (the one the corridor's doorway opens for). Memory only — a placed
/// segment's `PieceSpec` is all that is ever saved, so this adds no saved field.
struct PendingSegment {
    near: [i32; 3],
    facing: Facing,
    chain: usize,
    first: bool,
    /// An intersection's direct continuation: its slot in the run's 9-segment
    /// total is reserved when the intersection is placed, so breadth-first
    /// siblings placed ahead of it cannot spend the budget it needs.
    reserved: bool,
}

/// The near point of the segment leaving `bounds` along `exit`: one block past
/// the box's face on the exit axis, centred on the box along the other
/// horizontal axis, at `floor_y`. Every width the continuations use is odd
/// (5 or 7), so the centre is exact.
fn exit_near(bounds: &Box3, exit: Facing, floor_y: i32) -> [i32; 3] {
    let axis = exit.axis();
    let secondary = if axis == 0 { 2 } else { 0 };
    let mut near = [0, floor_y, 0];
    near[axis] = if exit.step()[axis] > 0 {
        bounds.max[axis] + 1
    } else {
        bounds.min[axis] - 1
    };
    near[secondary] = (bounds.min[secondary] + bounds.max[secondary]) / 2;
    near
}

/// An intersection's three continuations (`LayeredIntersection4.addChildren`):
/// straight along its facing and one down each side, every one starting one
/// block past the intersection box on its own axis and spawning at `minY + 3`
/// — the floor the intersection was entered at, three blocks above its own.
fn intersection_continuations(bounds: &Box3, facing: Facing) -> [([i32; 3], Facing); 3] {
    let floor_y = bounds.min[1] + INTERSECTION_SIDE_RISE;
    [
        (exit_near(bounds, facing, floor_y), facing),
        (
            exit_near(bounds, right_of(facing), floor_y),
            right_of(facing),
        ),
        (exit_near(bounds, left_of(facing), floor_y), left_of(facing)),
    ]
}

/// An intersection5's four continuations (`LayeredIntersection5.addChildren`):
/// down each side at its own floor and down each side again one floor (five
/// blocks) up — there is no straight continuation. Every one starts one block
/// past the intersection box on its own axis, as upstream's `maxX() + 1` /
/// `minX() - 1` (for north/south) do.
fn intersection5_continuations(bounds: &Box3, facing: Facing) -> [([i32; 3], Facing); 4] {
    let lower = bounds.min[1];
    let upper = bounds.min[1] + INTERSECTION5_UPPER_RISE;
    [
        (exit_near(bounds, right_of(facing), lower), right_of(facing)),
        (exit_near(bounds, left_of(facing), lower), left_of(facing)),
        (exit_near(bounds, right_of(facing), upper), right_of(facing)),
        (exit_near(bounds, left_of(facing), upper), left_of(facing)),
    ]
}

/// The near point of the segment after a turn: one block past the turn box's exit
/// face on the exit axis, centred on the turn box along the other horizontal axis
/// (the incoming axis), so a 5-wide successor aligns with the 5×5 turn box it
/// leaves. `SmallTunnelTurn.addChildren:88-101` places the next piece the same way.
fn post_turn_near(turn_box: &Box3, exit: Facing, floor_y: i32) -> [i32; 3] {
    let axis = exit.axis();
    let secondary = if axis == 0 { 2 } else { 0 };
    let mut near = [0, floor_y, 0];
    near[axis] = if exit.step()[axis] > 0 {
        turn_box.max[axis] + 1
    } else {
        turn_box.min[axis] - 1
    };
    near[secondary] = (turn_box.min[secondary] + turn_box.max[secondary]) / 2;
    near
}

/// Add a piece if the budget allows and it overlaps nothing; answer its index.
fn push(assembly: &mut Assembly, spec: PieceSpec, budget: usize) -> Option<usize> {
    if assembly.pieces.len() >= budget {
        assembly.truncated = true;
        return None;
    }
    if assembly
        .pieces
        .iter()
        .any(|existing| existing.bounds.intersects(&spec.bounds))
    {
        return None;
    }
    assembly.pieces.push(spec);
    Some(assembly.pieces.len() - 1)
}

/// The rail a stair step carries. Upstream draws a half chance per step and always sets
/// `ASCENDING_NORTH` (`SmallTunnelStairs.java:99-105`), which is the right slope for one facing of
/// four; the port's shape rises into the branch, the way its floor climbs, and the last step is
/// flat along the run.
pub fn stair_rail_shape(facing: Facing, last_step: bool) -> &'static str {
    if last_step {
        if facing.axis() == 2 {
            "north_south"
        } else {
            "east_west"
        }
    } else {
        match facing {
            Facing::North => "ascending_north",
            Facing::South => "ascending_south",
            Facing::East => "ascending_east",
            Facing::West => "ascending_west",
        }
    }
}

/// The opening a corridor carves so the piece hanging off its `side` wall can be entered. The
/// attached piece's secondary axis runs along the corridor's main axis; `offset`/`len` pick the
/// span of that axis its doorway covers.
fn attached_opening(
    corridor: &Box3,
    corridor_facing: Facing,
    attached: &Box3,
    side: Facing,
    offset: i32,
    len: i32,
) -> Opening {
    // The attached piece's secondary axis runs along the corridor's main axis.
    let along_axis = corridor_facing.axis();
    let first = attached.min[along_axis] + offset;
    Opening {
        along: corridor_along(corridor, corridor_facing, first),
        len,
        side,
    }
}

/// A world coordinate on a corridor's main axis, as the local index the corridor's writer uses.
fn corridor_along(corridor: &Box3, facing: Facing, world: i32) -> i32 {
    let axis = facing.axis();
    match facing {
        Facing::South | Facing::East => world - corridor.min[axis],
        Facing::North | Facing::West => corridor.max[axis] - world,
    }
}

fn right_of(facing: Facing) -> Facing {
    match facing {
        Facing::South => Facing::West,
        Facing::West => Facing::North,
        Facing::North => Facing::East,
        Facing::East => Facing::South,
    }
}

fn left_of(facing: Facing) -> Facing {
    right_of(facing).opposite()
}

fn offset_off_wall_at(bounds: &Box3, facing: Facing, side: Facing, along: i32) -> [i32; 3] {
    let main_axis = facing.axis();
    let along_position = match facing {
        Facing::South | Facing::East => bounds.min[main_axis] + along,
        Facing::North | Facing::West => bounds.max[main_axis] - along,
    };
    let side_step = side.step();
    let secondary_axis = if side_step[0] != 0 { 0 } else { 2 };
    let wall = if side_step[secondary_axis] > 0 {
        bounds.max[secondary_axis] + 1
    } else {
        bounds.min[secondary_axis] - 1
    };
    let mut near = [0, bounds.min[1], 0];
    near[main_axis] = along_position;
    near[secondary_axis] = wall;
    near
}

/// A stable seed for one piece's decorations, from its bounds: the same piece lays the same supports
/// after a save/load and in every chunk pass that touches it.
pub fn piece_seed(bounds: &Box3) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for value in bounds.min.into_iter().chain(bounds.max) {
        for byte in value.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// `BigTunnel.buildSupports`: a big support when `nextInt(8)` is 0 or after ten blocks without
/// one, a small support when it is 1, and either skips three blocks. `(z, big)`.
pub fn corridor_supports(length: i32, seed: u64) -> Vec<(i32, bool)> {
    let mut random = VanillaRandom::new(seed as i64);
    let mut supports = Vec::new();
    let mut counter = 0;
    let mut z = 0;
    while z <= length - 2 {
        counter += 1;
        let roll = random.next_i32(8);
        if roll == 0 || counter >= 10 {
            supports.push((z, true));
            counter = 0;
            z += 4;
        } else if roll == 1 {
            supports.push((z, false));
            counter = 0;
            z += 4;
        } else {
            z += 1;
        }
    }
    supports
}

/// `SmallTunnel.buildSupports`: a support when `nextInt(7)` is 0, then five blocks further.
pub fn branch_supports(length: i32, seed: u64) -> Vec<i32> {
    let mut random = VanillaRandom::new(seed as i64);
    let mut supports = Vec::new();
    let mut z = 0;
    while z < length {
        if random.next_i32(7) == 0 {
            supports.push(z);
            z += 6;
        } else {
            z += 1;
        }
    }
    supports
}

/// The two interior columns a corridor's legs stand on, per `BigTunnel.generateLegsVariant1/2`:
/// `edge` uses the cells beside the walls (`1` and `w-2`), `inner` the cells one step further in
/// (`2` and `w-3`). A 9-wide corridor therefore separates to `[1, 7]` and `[2, 6]`.
pub fn corridor_leg_columns(width: i32, variant: LegVariant) -> [i32; 2] {
    match variant {
        LegVariant::Edge => [1, width - 2],
        LegVariant::Inner => [2, width - 3],
    }
}

/// The wedge cells trailing each variant-1 (`edge`) leg, grouped by that leg.
///
/// Upstream splits the corridor legs on the palette's `legVariant`
/// (`BigTunnel.generateLegs`, `BigTunnel.java:253-260`): `EDGE` builds variant 1 — legs at
/// x=1 and `LOCAL_X_END-1` (7 on a 9-wide corridor) anchored at z=0, 11, 12 and
/// `LOCAL_Z_END` (23), and a leg that *generated* (no lava in the replaceable column below
/// it, `generateLegOrChain`) trails support-block wedges **on its own column** stepping
/// down-forward along z (`:281-338`): anchor 0 writes y−1 z1..5, y−2 z1..3, y−3 z1..2 and
/// y−4/−5 z1; anchor 11 steps back (y−1 z6..10, …); 12 steps forward again; 23 steps back.
/// The writer (`pieces::corridor_legs`) applies the successful-leg condition and the
/// support-block property adjustment; this rule is only the cells. Local `[x, y, z]` cells,
/// 12 per leg, always below the floor, clamped to the segment as upstream's
/// `getBlockAtFixed` nulls outside.
pub fn edge_leg_braces(width: i32, length: i32) -> Vec<([i32; 2], Vec<[i32; 3]>)> {
    // (y, dz_lo, dz_hi) rows of one wedge, stepping away from its anchor along z.
    const FORWARD: [(i32, i32, i32); 5] =
        [(-1, 1, 5), (-2, 1, 3), (-3, 1, 2), (-4, 1, 1), (-5, 1, 1)];
    const BACKWARD: [(i32, i32, i32); 5] = [
        (-1, -5, -1),
        (-2, -3, -1),
        (-3, -2, -1),
        (-4, -1, -1),
        (-5, -1, -1),
    ];
    let anchors = [
        (0, &FORWARD),
        (length / 2 - 1, &BACKWARD),
        (length / 2, &FORWARD),
        (length - 1, &BACKWARD),
    ];
    let mut legs = Vec::new();
    for x in corridor_leg_columns(width, LegVariant::Edge) {
        for (anchor, rows) in anchors {
            let mut cells = Vec::new();
            for &(y, lo, hi) in rows {
                for dz in lo..=hi {
                    let z = anchor + dz;
                    if (0..length).contains(&z) {
                        cells.push([x, y, z]);
                    }
                }
            }
            legs.push(([x, anchor], cells));
        }
    }
    legs
}

/// The brace cells of one variant-2 (`inner`) corridor segment, below its floor.
///
/// Upstream's variant 2 (`BigTunnel.generateLegsVariant2`, `BigTunnel.java:341-369`): legs
/// at x=2 and `LOCAL_X_END-2` (6) at stations z+1 for z = 0, 7, 14, 21, and at each such
/// station the **leg randomizer** fills (`:347-367`, the writer picks per cell): y−1 across
/// x1..7 over z..z+2; y−1 singles on the leg columns at z+3 and z+6; a y−1 rectangle
/// x3..5 over z+3..z+6; and y−2 singles on the leg columns at z and z+2 plus x1, 3, 5, 7 at
/// z+1. Local `[x, y, z]` cells, deduplicated and clamped to the segment as upstream's
/// `getBlockAtFixed` nulls outside (the z=21 station's z+3.. cells at 24+ fall away).
pub fn inner_leg_braces(width: i32, length: i32) -> Vec<[i32; 3]> {
    let [lo, hi] = corridor_leg_columns(width, LegVariant::Inner);
    let mut cells = Vec::new();
    let mut z = 0;
    while z < length {
        for x in (lo - 1)..=hi + 1 {
            for dz in 0..=2 {
                cells.push([x, -1, z + dz]);
            }
        }
        cells.push([lo, -1, z + 3]);
        cells.push([hi, -1, z + 3]);
        for x in (lo + 1)..=(hi - 1) {
            for dz in 3..=6 {
                cells.push([x, -1, z + dz]);
            }
        }
        cells.push([lo, -1, z + 6]);
        cells.push([hi, -1, z + 6]);
        for (x, dz) in [
            (lo, 0),
            (hi, 0),
            (lo, 2),
            (hi, 2),
            (lo - 1, 1),
            (hi + 1, 1),
            (lo + 1, 1),
            (hi - 1, 1),
        ] {
            cells.push([x, -2, z + dz]);
        }
        z += 7;
    }
    cells.retain(|c| c[0] >= 0 && c[0] < width && c[2] >= 0 && c[2] < length);
    cells.sort_unstable();
    cells.dedup();
    cells
}

/// The two cart kinds upstream's corridor/branch writers place
/// (`BigTunnel.java:404-424`, `SmallTunnel.java:131-139,193-200`): chest carts
/// carry the abandoned-mineshaft loot table; TNT carts carry nothing. There
/// is no furnace or plain cart anywhere in the jar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinecartKind {
    /// `MinecartChest` with `chests/abandoned_mineshaft` loot.
    Chest,
    /// `MinecartTNT`.
    Tnt,
}

impl MinecartKind {
    /// The entity id the pin's minecart loader reads (`CartKind::from_id`).
    pub fn id(self) -> &'static str {
        match self {
            Self::Chest => "minecraft:chest_minecart",
            Self::Tnt => "minecraft:tnt_minecart",
        }
    }

    /// The rider's word for the kind, as a log line would say it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Chest => "chest",
            Self::Tnt => "tnt",
        }
    }
}

/// The minecart cells of one rail-bearing run, as `(local z, kind)` pairs:
/// per centre-line cell one draw against the chest rate and, when it misses,
/// one against the TNT rate (upstream's two passes,
/// `generateChestCarts` then `generateTntCarts`, with the chest winning a
/// shared cell). Drawn from the piece's own seed, salted so the cart stream
/// does not replay the support/gravel stream of the same piece. Precomputed
/// like the supports, so the readout's count and every chunk pass agree.
pub fn minecart_cells(
    length: i32,
    chest_rate: f32,
    tnt_rate: f32,
    seed: u64,
) -> Vec<(i32, MinecartKind)> {
    let mut random = VanillaRandom::new((seed ^ 0x9e37_79b9_7f4a_7c15) as i64);
    let mut carts = Vec::new();
    for z in 0..length {
        if random.next_f32() < chest_rate {
            carts.push((z, MinecartKind::Chest));
        } else if random.next_f32() < tnt_rate {
            carts.push((z, MinecartKind::Tnt));
        }
    }
    carts
}

/// The carts one piece carries: only the corridor and branch writers place
/// carts (upstream's `BigTunnel`/`SmallTunnel` are the only pieces with
/// `generateChestCarts`/`generateTntCarts`), at their shaft's rates. Every
/// other kind — entrance, stairs, turn, intersections, rooms, end pieces,
/// surface tunnel — carries none.
pub fn minecart_cells_for_piece(piece: &PieceSpec) -> Vec<(i32, MinecartKind)> {
    minecart_cells_for_piece_with(piece, &Config::DEFAULT)
}

/// [`minecart_cells_for_piece`] under the settings in force.
pub fn minecart_cells_for_piece_with(
    piece: &PieceSpec,
    config: &Config,
) -> Vec<(i32, MinecartKind)> {
    let (chest, tnt) = match piece.kind {
        PieceKind::Corridor => (
            config.main_shaft_chest_minecart_spawn_rate,
            config.main_shaft_tnt_minecart_spawn_rate,
        ),
        PieceKind::Branch => (
            config.small_shaft_chest_minecart_spawn_rate,
            config.small_shaft_tnt_minecart_spawn_rate,
        ),
        _ => return Vec::new(),
    };
    minecart_cells(piece.dims()[2], chest, tnt, piece_seed(&piece.bounds))
}

/// The wall-torch cells one branch piece carries, as `(local cell, world facing)` pairs:
/// `SmallTunnel.generateTorches` (`SmallTunnel.java:203-225`) — per local z, a support
/// station is skipped outright (no draw), else one draw against
/// [`TORCH_SPAWN_RATE`] hangs a `minecraft:wall_torch` at local `[1, 2, z]` on the low
/// half of the roll (`< rate / 2`) or `[width - 2, 2, z]` on the high half. The facing
/// steps toward the piece's centre line along its secondary axis: upstream hard-codes
/// `EAST`/`WEST` world facings (`:214`, `:221`) whatever the piece's facing — the same
/// defect class as the slice-3 stair and slice-9 turn rails — so a branch running
/// east or west would hang its torches along the passage instead of into it; the port
/// derives the facing from the piece's frame (`local_to_world` runs local +x along the
/// increasing secondary axis). Drawn from the piece's own seed, salted so the torch
/// stream does not replay the support stream, and precomputed like the supports so the
/// readout's count and every chunk pass agree. Only `Branch` pieces carry torches.
pub fn branch_torch_cells_for_piece(piece: &PieceSpec) -> Vec<([i32; 3], Facing)> {
    branch_torch_cells_for_piece_with(piece, &Config::DEFAULT)
}

/// [`branch_torch_cells_for_piece`] under the settings in force.
pub fn branch_torch_cells_for_piece_with(
    piece: &PieceSpec,
    config: &Config,
) -> Vec<([i32; 3], Facing)> {
    if piece.kind != PieceKind::Branch {
        return Vec::new();
    }
    let [width, _, length] = piece.dims();
    let seed = piece_seed(&piece.bounds);
    let supports = branch_supports(length, seed);
    let toward_centre_low = match piece.facing.right() {
        [1, 0, 0] => Facing::East,
        _ => Facing::South,
    };
    let mut random = VanillaRandom::new((seed ^ 0x746f_7263_685f_7c73) as i64);
    let mut torches = Vec::new();
    for z in 0..length {
        if supports.contains(&z) {
            continue;
        }
        let roll = random.next_f32();
        if roll < config.torch_spawn_rate / 2.0 {
            torches.push(([1, 2, z], toward_centre_low));
        } else if roll < config.torch_spawn_rate {
            torches.push(([width - 2, 2, z], toward_centre_low.opposite()));
        }
    }
    torches
}

/// `BigTunnel.buildGravelDeposits`: with `chance` over each z, a pile on the left when the draw is
/// below half the chance and on the right when it is below the whole one. `(z, right)`.
pub fn gravel_piles(length: i32, chance: f32, seed: u64) -> Vec<(i32, bool)> {
    let mut random = VanillaRandom::new(seed as i64);
    let mut piles = Vec::new();
    let mut z = 0;
    while z <= length - 2 {
        let roll = random.next_f32();
        if roll < chance / 2.0 {
            piles.push((z, false));
            z += 3;
        } else if roll < chance {
            piles.push((z, true));
            z += 3;
        } else {
            z += 1;
        }
    }
    piles
}

/// The deterministic readout's assembly: vanilla's LCG seeded on a fixed seed and chunk.
pub fn probe() -> Assembly {
    let mut random = VanillaRandom::new(0);
    random.set_large_feature_seed(PROBE_SEED, PROBE_CHUNK[0], PROBE_CHUNK[1]);
    let facing = random.facing();
    let mut request = LayoutRequest::probe();
    request.facing = facing;
    assemble(&mut random, &request)
}

/// The readout `/bettermineshafts status` prints: the structure, its biomes and the probe.
pub fn status_lines() -> Vec<String> {
    let assembly = probe();
    vec![
        format!("{MOD_ID}: structure {STRUCTURE_ID} (type {TYPE_ID}) — one of 13 carried variants",),
        format!(
            "{MOD_ID}: biomes {} required (+{OPTIONAL_BIOME_ENTRIES} optional): {}",
            BIOME_ENTRIES.len(),
            BIOME_ENTRIES.join(", "),
        ),
        format!(
            "{MOD_ID}: probe seed {PROBE_SEED} chunk {},{}, floor {PROBE_FLOOR_Y}, surface \
             {PROBE_SURFACE_Y} -> {}",
            PROBE_CHUNK[0],
            PROBE_CHUNK[1],
            assembly.summary(),
        ),
    ]
}

/// A block as the mod's own config names it: the canonical id and the properties it pins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockRef {
    pub name: String,
    pub properties: Vec<(String, String)>,
}

impl BlockRef {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            properties: Vec::new(),
        }
    }

    pub fn with(name: &str, properties: &[(&str, &str)]) -> Self {
        Self {
            name: name.to_owned(),
            properties: properties
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

/// One weighted alternative of a randomizer.
#[derive(Clone, Debug, PartialEq)]
pub struct Weighted {
    pub state: BlockRef,
    pub probability: f32,
}

/// YUNG's `BlockStateRandomizer`: a default state and the weighted states that may replace it.
#[derive(Clone, Debug, PartialEq)]
pub struct Randomizer {
    pub default: BlockRef,
    pub entries: Vec<Weighted>,
}

impl Randomizer {
    /// The state a `nextFloat` draw picks: the entries' cumulative probabilities, else the default.
    pub fn pick(&self, roll: f32) -> &BlockRef {
        let mut cumulative = 0.0;
        for entry in &self.entries {
            cumulative += entry.probability;
            if roll < cumulative {
                return &entry.state;
            }
        }
        &self.default
    }
}

/// Where the entrance's legs stand: on the corridor's edges or on its inner line. Upstream's
/// names are `edge` and `inner` (`BetterMineshaftConfiguration.LegVariant`), and the carried
/// configs use exactly those (`ice` and `mushroom` are `inner`); `center` is accepted as a legacy
/// alias because an earlier reading of the mod spelled it that way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegVariant {
    Edge,
    Inner,
}

impl LegVariant {
    pub fn name(self) -> &'static str {
        match self {
            Self::Edge => "edge",
            Self::Inner => "inner",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "edge" => Some(Self::Edge),
            "inner" | "center" => Some(Self::Inner),
            _ => None,
        }
    }
}

/// The biome-dependent decoration chances the config carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorationChances {
    pub vine: f32,
    pub snow: f32,
    pub cactus: f32,
    pub dead_bush: f32,
    pub mushroom: f32,
    pub gravel_pile: f32,
    pub lush: bool,
    pub dripstone: bool,
}

/// The eight named states a variant's palette is built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockSet {
    pub main: BlockRef,
    pub support: BlockRef,
    pub slab: BlockRef,
    pub gravel: BlockRef,
    pub stone_wall: BlockRef,
    pub stone_slab: BlockRef,
    pub trapdoor: BlockRef,
    pub small_leg: BlockRef,
}

/// The four randomizers.
#[derive(Clone, Debug, PartialEq)]
pub struct RandomizerSet {
    pub main: Randomizer,
    pub floor: Randomizer,
    pub brick: Randomizer,
    pub leg: Randomizer,
}

/// One structure variant's whole palette, as `mineshaft_<variant>.json`'s `config` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub replacement_rate: f32,
    pub leg_variant: LegVariant,
    pub decorations: DecorationChances,
    pub blocks: BlockSet,
    pub randomizers: RandomizerSet,
}

impl Palette {
    /// The oak variant, byte-for-byte the values in the carried
    /// `data/bettermineshafts/worldgen/structure/mineshaft_oak.json`. Used when a structure's
    /// config is missing or unreadable; the test beside it proves every name appears in that file.
    pub fn oak_defaults() -> Self {
        let planks = BlockRef::new("minecraft:oak_planks");
        Self {
            replacement_rate: 0.6,
            leg_variant: LegVariant::Edge,
            decorations: DecorationChances {
                vine: 0.1,
                snow: 0.0,
                cactus: 0.0,
                dead_bush: 0.0,
                mushroom: 0.0,
                gravel_pile: 0.1,
                lush: false,
                dripstone: false,
            },
            blocks: BlockSet {
                main: planks.clone(),
                support: BlockRef::new("minecraft:oak_fence"),
                slab: BlockRef::new("minecraft:oak_slab"),
                gravel: BlockRef::new("minecraft:gravel"),
                stone_wall: BlockRef::new("minecraft:stone_brick_wall"),
                stone_slab: BlockRef::new("minecraft:stone_brick_slab"),
                trapdoor: BlockRef::new("minecraft:oak_trapdoor"),
                small_leg: BlockRef::with("minecraft:stripped_oak_log", &[("axis", "y")]),
            },
            randomizers: RandomizerSet {
                main: Randomizer {
                    default: planks.clone(),
                    entries: vec![
                        Weighted {
                            state: BlockRef::new("minecraft:cobblestone"),
                            probability: 0.1,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:stone_bricks"),
                            probability: 0.1,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:mossy_stone_bricks"),
                            probability: 0.1,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:cracked_stone_bricks"),
                            probability: 0.1,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:cave_air"),
                            probability: 0.2,
                        },
                    ],
                },
                floor: Randomizer {
                    default: planks,
                    entries: vec![
                        Weighted {
                            state: BlockRef::new("minecraft:cobblestone"),
                            probability: 0.1,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:stone_bricks"),
                            probability: 0.1,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:mossy_stone_bricks"),
                            probability: 0.1,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:cracked_stone_bricks"),
                            probability: 0.1,
                        },
                    ],
                },
                brick: Randomizer {
                    default: BlockRef::new("minecraft:stone_bricks"),
                    entries: vec![
                        Weighted {
                            state: BlockRef::new("minecraft:stone_bricks"),
                            probability: 0.333,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:mossy_stone_bricks"),
                            probability: 0.333,
                        },
                        Weighted {
                            state: BlockRef::new("minecraft:cracked_stone_bricks"),
                            probability: 0.333,
                        },
                    ],
                },
                leg: Randomizer {
                    default: BlockRef::with("minecraft:stripped_oak_log", &[("axis", "y")]),
                    entries: Vec::new(),
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A deterministic source for the tests: splitmix64, so a test can name its seed.
    struct TestRandom(u64);

    impl TestRandom {
        fn new(seed: u64) -> Self {
            Self(seed)
        }

        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
    }

    impl Roll for TestRandom {
        fn next_i32(&mut self, bound: i32) -> i32 {
            if bound <= 0 {
                0
            } else {
                (self.next() % bound as u64) as i32
            }
        }

        fn next_f32(&mut self) -> f32 {
            (self.next() >> 40) as f32 / (1_u64 << 24) as f32
        }
    }

    /// A start built the way the game builds one: vanilla's LCG seeded on a world seed and chunk.
    fn assemble_with(seed: i64) -> Assembly {
        let mut random = VanillaRandom::new(0);
        random.set_large_feature_seed(seed, 0, 0);
        let facing = random.facing();
        let request = LayoutRequest {
            facing,
            ..request(facing)
        };
        assemble(&mut random, &request)
    }

    fn assemble_with_config(seed: i64, config: Config) -> Assembly {
        let mut random = VanillaRandom::new(0);
        random.set_large_feature_seed(seed, 0, 0);
        let facing = random.facing();
        let request = LayoutRequest {
            facing,
            config,
            ..request(facing)
        };
        assemble(&mut random, &request)
    }

    fn request(facing: Facing) -> LayoutRequest {
        LayoutRequest {
            chunk: [0, 0],
            floor_y: -20,
            surface_y: 64,
            surface_ring: SurfaceRing::flat(64),
            facing,
            world_min_y: -64,
            world_max_y: 320,
            budget: MAX_PIECES,
            leg_variant: LegVariant::Edge,
            config: Config::DEFAULT,
        }
    }

    #[test]
    fn a_normal_start_places_an_entrance_a_corridor_a_branch_and_a_room() {
        // Seed 135 places the entrance, corridor, branch, stairs and room
        // (seed 75 drew no room once slice 17's per-position branch sweeps
        // joined the layout; seed 320 drew no branch once the dungeon roll
        // joined it); the pinned summary is what the readout reports.
        let assembly = assemble_with(135);
        assert!(assembly.refusal.is_none());
        assert_eq!(assembly.count(PieceKind::Entrance), 1);
        assert_eq!(assembly.count(PieceKind::Corridor), 4);
        assert_eq!(assembly.count(PieceKind::Branch), 31);
        assert_eq!(assembly.count(PieceKind::Stairs), 6);
        assert_eq!(assembly.count(PieceKind::Room), 1);
        assert_eq!(assembly.count(PieceKind::SideRoomDungeon), 1);
        assert_eq!(
            assembly.summary(),
            "52 pieces (entrance 1, corridor 4, branch 31, stairs 6, turns 3, intersections 3, intersections5 0, room 1, ore deposits 2, zombie rooms 0, dungeons 1, tunnels 0, minecarts 2, torches 7)"
        );
        assert!(!assembly.truncated);
        assert!(assembly.total() <= MAX_PIECES);
        // The start is the chunk's block (3, floor, 3): upstream's `getBlockX(3)`.
        assert_eq!(assembly.start, [3, -20, 3]);
        // The corridor chain never exceeds upstream's `chainLength > 3` stop.
        let longest = assembly
            .pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Corridor)
            .map(|piece| piece.depth)
            .max()
            .unwrap_or(-1);
        assert!(longest <= MAX_CORRIDOR_DEPTH, "{longest}");
    }

    #[test]
    fn the_same_seed_gives_the_same_assembly_and_a_different_seed_does_not() {
        assert_eq!(assemble_with(0), assemble_with(0));
        assert_eq!(assemble_with(7), assemble_with(7));
        assert_ne!(assemble_with(0).pieces, assemble_with(7).pieces);
    }

    #[test]
    fn pieces_do_not_overlap_and_their_local_frames_agree_with_their_boxes() {
        for seed in [0, 1, 5, 18] {
            let assembly = assemble_with(seed);
            check_boxes(&assembly);
        }
    }

    fn check_boxes(assembly: &Assembly) {
        for (index, piece) in assembly.pieces.iter().enumerate() {
            for other in &assembly.pieces[index + 1..] {
                assert!(
                    !piece.bounds.intersects(&other.bounds),
                    "{} {:?} overlaps {} {:?}",
                    piece.kind.name(),
                    piece.bounds,
                    other.kind.name(),
                    other.bounds
                );
            }
            let (box_from_spec, corners) = piece.corners();
            assert_eq!(box_from_spec, piece.bounds);
            assert_eq!(
                corners,
                piece.bounds,
                "local frame of {}",
                piece.kind.name()
            );
        }
    }

    #[test]
    fn every_facing_builds_a_contiguous_corridor_chain() {
        // A negative run (west/north) reads its far face from the box's low coordinate; getting
        // that wrong makes the second segment overlap the first, so the chain stops after one.
        let mut facings = std::collections::BTreeSet::new();
        for seed in 0..40 {
            let assembly = assemble_with(seed);
            facings.insert(assembly.pieces[0].facing.name());
            let corridors: Vec<&PieceSpec> = assembly
                .pieces
                .iter()
                .filter(|piece| piece.kind == PieceKind::Corridor)
                .collect();
            assert!(
                corridors.len() >= 2,
                "seed {seed} built no chain: {}",
                assembly.summary()
            );
            for pair in corridors.windows(2) {
                let (previous, next) = (pair[0], pair[1]);
                let axis = previous.facing.axis();
                // The near face is the box's low coordinate on a positive run and its high one
                // on a negative run; the next segment starts one block beyond the previous far
                // face.
                match previous.facing {
                    Facing::South | Facing::East => assert_eq!(
                        next.bounds.min[axis],
                        previous.bounds.max[axis] + 1,
                        "seed {seed} breaks the chain"
                    ),
                    Facing::North | Facing::West => assert_eq!(
                        next.bounds.max[axis],
                        previous.bounds.min[axis] - 1,
                        "seed {seed} breaks the chain"
                    ),
                }
            }
        }
        assert_eq!(
            facings.len(),
            4,
            "the sample covers all four facings: {facings:?}"
        );
    }

    #[test]
    fn a_segment_continues_where_the_previous_one_ended() {
        let assembly = assemble_with(0);
        let corridors: Vec<&PieceSpec> = assembly
            .pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Corridor)
            .collect();
        for pair in corridors.windows(2) {
            let (previous, next) = (pair[0], pair[1]);
            let axis = previous.facing.axis();
            let expected = match previous.facing {
                Facing::South | Facing::East => previous.bounds.max[axis] + 1,
                Facing::North | Facing::West => previous.bounds.min[axis] - 1,
            };
            assert_eq!(
                next.bounds.min[axis]
                    .min(next.bounds.max[axis])
                    .max(next.bounds.min[axis]),
                next.bounds.min[axis]
            );
            assert!(
                next.bounds.min[axis] == expected || next.bounds.max[axis] == expected,
                "{:?} then {:?} along axis {axis}",
                previous.bounds,
                next.bounds
            );
            assert_eq!(next.bounds.min[1], previous.bounds.min[1]);
        }
    }

    #[test]
    fn the_entrance_shaft_is_five_wide_and_centred_on_the_start() {
        let assembly = assemble_with(0);
        let entrance = &assembly.pieces[0];
        assert_eq!(entrance.kind, PieceKind::Entrance);
        // The surface is 64, so the shaft's ceiling is 62 and its floor -20: 83 blocks.
        assert_eq!(entrance.bounds.span(), [5, 83, 5]);
        assert_eq!(entrance.bounds.min[0], assembly.start[0] - 2);
        assert_eq!(entrance.bounds.min[2], assembly.start[2] - 2);
        assert_eq!(entrance.bounds.max[1], shaft_ceiling(64, 320));
    }

    #[test]
    fn a_surface_above_the_world_ceiling_is_clamped_and_the_shaft_still_fits() {
        // The clamp case: the surface reports 400 in a 320-tall level.
        let request = LayoutRequest {
            floor_y: -55,
            surface_y: 400,
            ..request(Facing::North)
        };
        let assembly = assemble(&mut TestRandom::new(3), &request);
        assert!(assembly.refusal.is_none());
        let ceiling = shaft_ceiling(400, 320);
        assert_eq!(ceiling, 318);
        assert_eq!(assembly.pieces[0].bounds.max[1], 318);
        assert!(assembly.pieces[0].bounds.span()[1] <= 320 - (-64));
    }

    #[test]
    fn a_floor_under_the_world_floor_is_clamped_and_recorded() {
        let request = LayoutRequest {
            floor_y: -300,
            ..request(Facing::East)
        };
        let assembly = assemble(&mut TestRandom::new(5), &request);
        assert_eq!(
            assembly.refusal,
            Some(Refusal::FloorClamped {
                asked: -300,
                clamped: -58
            })
        );
        assert_eq!(assembly.start[1], -58);
    }

    #[test]
    fn a_surface_too_low_over_the_floor_refuses_the_start() {
        let request = LayoutRequest {
            floor_y: 10,
            surface_y: 12,
            ..request(Facing::South)
        };
        let assembly = assemble(&mut TestRandom::new(1), &request);
        assert_eq!(
            assembly.refusal,
            Some(Refusal::Shaft {
                floor: 10,
                ceiling: 10
            })
        );
        assert!(assembly.pieces.is_empty());
    }

    #[test]
    fn a_budget_below_two_refuses_the_start() {
        let request = LayoutRequest {
            budget: 1,
            ..request(Facing::South)
        };
        let assembly = assemble(&mut TestRandom::new(1), &request);
        assert_eq!(
            assembly.refusal,
            Some(Refusal::Budget {
                needed: 2,
                budget: 1
            })
        );
        assert!(assembly.pieces.is_empty());
        assert!(!assembly.truncated);
    }

    #[test]
    fn a_small_budget_stops_the_chain_and_says_so() {
        let funded_less = LayoutRequest {
            budget: 3,
            ..request(Facing::South)
        };
        // Seed 5 (re-pinned at slice 17): its corridor carries no further
        // opening after the budget bites, so the prefix equality below —
        // openings included — still holds exactly.
        let assembly = assemble(&mut TestRandom::new(5), &funded_less);
        assert_eq!(assembly.total(), 3);
        assert!(assembly.truncated, "{}", assembly.summary());
        // The unfunded assembly is a prefix of the funded one: the budget stops a chain, it does
        // not change the chain.
        let full = assemble(&mut TestRandom::new(5), &request(Facing::South));
        assert_eq!(assembly.pieces[..], full.pieces[..3]);
    }

    #[test]
    fn the_probe_is_deterministic_and_its_summary_is_what_the_readout_prints() {
        let first = probe();
        let again = probe();
        assert_eq!(first, again);
        assert!(first.refusal.is_none());
        assert_eq!(
            first.summary(),
            "59 pieces (entrance 1, corridor 4, branch 38, stairs 7, turns 3, intersections 2, intersections5 0, room 0, ore deposits 4, zombie rooms 0, dungeons 0, tunnels 0, minecarts 0, torches 6)"
        );
        let lines = status_lines();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains(STRUCTURE_ID));
        assert!(lines[0].contains(TYPE_ID));
        assert!(lines[1].contains("biomes 4 required (+3 optional)"));
        for biome in BIOME_ENTRIES {
            assert!(lines[1].contains(biome));
        }
        assert!(lines[2].contains(&first.summary()));
        assert!(
            lines[2].contains("stairs 7"),
            "the readout names the stair kind"
        );
        assert!(
            lines[2].contains("ore deposits 4"),
            "the readout names the ore-deposit kind"
        );
        assert!(
            lines[2].contains("branch 38"),
            "the readout names the branch kind"
        );
    }

    #[test]
    fn a_seed_sweep_finds_minecarts_only_on_rail_bearing_pieces() {
        // Slice 15: carts are written only by the corridor and branch writers,
        // on their centre rail line. A sweep over real assemblies must find
        // carts, every cart must belong to a corridor/branch piece, and no
        // other kind (entrance, stairs, turns, intersections, rooms, tunnels)
        // may carry one.
        let mut carts = 0usize;
        let mut chest = 0usize;
        let mut tnt = 0usize;
        for seed in 0..2000_i64 {
            let assembly = assemble_with(seed);
            for piece in &assembly.pieces {
                let cells = minecart_cells_for_piece(piece);
                match piece.kind {
                    PieceKind::Corridor | PieceKind::Branch => {
                        let length = piece.dims()[2];
                        for (z, kind) in &cells {
                            assert!(
                                *z >= 0 && *z < length,
                                "seed {seed}: cart at z {z} outside its piece (length {length})"
                            );
                            carts += 1;
                            match kind {
                                MinecartKind::Chest => chest += 1,
                                MinecartKind::Tnt => tnt += 1,
                            }
                        }
                        let mut zs: Vec<i32> = cells.iter().map(|(z, _)| *z).collect();
                        zs.sort_unstable();
                        zs.dedup();
                        assert_eq!(zs.len(), cells.len(), "seed {seed}: two carts on one cell");
                    }
                    _ => assert!(
                        cells.is_empty(),
                        "seed {seed}: a {:?} piece carries a minecart",
                        piece.kind
                    ),
                }
            }
        }
        assert!(
            carts >= 1,
            "no seed in 0..2000 placed a minecart (found {carts})"
        );
        assert!(
            chest >= 1,
            "no chest minecart in 0..2000 (chest {chest}, tnt {tnt})"
        );
        // Every cart's entity stays on the centre line the rails occupy.
        assert_eq!(MinecartKind::Chest.id(), "minecraft:chest_minecart");
        assert_eq!(MinecartKind::Tnt.id(), "minecraft:tnt_minecart");
    }

    #[test]
    fn a_seed_sweep_finds_branch_torches_only_off_support_stations_facing_the_centre() {
        // `SmallTunnel.generateTorches` (`SmallTunnel.java:203-225`): per local
        // z, a support station (`supports.contains(z)`) is skipped outright,
        // else one draw against `torchSpawnRate` (0.02, `ConfigModule.java:26`)
        // hangs a wall torch at local `[1, 2, z]` on the low half and
        // `[LOCAL_X_END - 1, 2, z]` on the high half. Upstream hard-codes
        // `EAST`/`WEST` world facings (`:214`, `:221`) whatever the piece's
        // facing — the slice-3/9 defect class — so the port derives the facing
        // toward the centre line from the piece's own frame: a low-side torch
        // faces along the increasing secondary axis, a high-side torch against
        // it. The sweep demands torches exist, both sides are drawn, every one
        // sits at y=2 against a side wall, never on a support station, and
        // every facing steps toward the piece's centre.
        let mut torches = 0usize;
        let mut low = 0usize;
        let mut high = 0usize;
        let mut facings: Vec<Facing> = Vec::new();
        for seed in 0..2000_i64 {
            let assembly = assemble_with(seed);
            for piece in &assembly.pieces {
                let cells = branch_torch_cells_for_piece(piece);
                if piece.kind != PieceKind::Branch {
                    assert!(
                        cells.is_empty(),
                        "seed {seed}: a {:?} piece carries a branch torch",
                        piece.kind
                    );
                    continue;
                }
                let [width, _, length] = piece.dims();
                let supports = branch_supports(length, piece_seed(&piece.bounds));
                let secondary_axis = 2 - piece.facing.axis();
                let centre2 = piece.bounds.min[secondary_axis] + piece.bounds.max[secondary_axis];
                for (cell, facing) in &cells {
                    assert_eq!(cell[1], 2, "seed {seed}: torch at {cell:?} is not at y=2");
                    assert!(
                        cell[0] == 1 || cell[0] == width - 2,
                        "seed {seed}: torch at {cell:?} is not against a side wall"
                    );
                    assert!(
                        !supports.contains(&cell[2]),
                        "seed {seed}: torch at {cell:?} sits on a support station"
                    );
                    assert_eq!(
                        facing.axis(),
                        secondary_axis,
                        "seed {seed}: torch at {cell:?} faces {facing:?}, not across the passage"
                    );
                    let world = piece.local_to_world(*cell);
                    let stepped = world[secondary_axis] + facing.step()[secondary_axis];
                    let before = (2 * world[secondary_axis] - centre2).abs();
                    let after = (2 * stepped - centre2).abs();
                    assert!(
                        after < before,
                        "seed {seed}: torch facing {facing:?} at {cell:?} does not step toward the centre"
                    );
                    if cell[0] == 1 {
                        low += 1;
                    } else {
                        high += 1;
                    }
                    if !facings.contains(facing) {
                        facings.push(*facing);
                    }
                    torches += 1;
                }
            }
        }
        assert!(
            torches >= 1,
            "no seed in 0..2000 placed a branch torch (found {torches})"
        );
        assert!(
            low >= 1 && high >= 1,
            "torches drawn on one side only (low {low}, high {high})"
        );
        assert_eq!(TORCH_SPAWN_RATE, 0.02);
    }

    #[test]
    fn the_minecart_rates_are_the_config_defaults() {
        // `ConfigModule.SpawnRates` (`:31-34`): per centre-line cell.
        assert_eq!(MAIN_SHAFT_CHEST_MINECART_SPAWN_RATE, 0.01);
        assert_eq!(MAIN_SHAFT_TNT_MINECART_SPAWN_RATE, 0.0025);
        assert_eq!(SMALL_SHAFT_CHEST_MINECART_SPAWN_RATE, 0.00125);
        assert_eq!(SMALL_SHAFT_TNT_MINECART_SPAWN_RATE, 0.0025);
        // Upstream places chest and TNT carts only: no furnace or plain cart.
        assert_eq!(MinecartKind::Chest.name(), "chest");
        assert_eq!(MinecartKind::Tnt.name(), "tnt");
    }

    #[test]
    fn the_config_parses_every_key_clamps_to_the_upstream_ranges_and_round_trips() {
        // Every `ConfigModule` key (`ConfigModule.java:4-36`) at a non-default
        // value, several of them outside the `defineInRange` ranges of the NeoForge
        // spec (`ConfigSpawnRatesNeoForge.java`, `ConfigOresNeoForge.java`).
        let text = "\
# YUNG's Better Mineshafts settings.
disableVanillaMineshafts = false
minY = -40
maxY = 12
[ores]
enabled = false
cobble = 140
coal = 20
iron = -3
redstone = 7
gold = 7
lapis = 3
emerald = 3
diamond = 1
[spawnRates]
lanternSpawnRate = 1.5
torchSpawnRate = -0.25
workstationSpawnRate = 0.5
workstationDungeonSpawnRate = 0.75
smallShaftSpawnRate = 0
cobwebSpawnRate = 0.3
smallShaftChestMinecartSpawnRate = 0.01
smallShaftTntMinecartSpawnRate = 0.02
mainShaftChestMinecartSpawnRate = 0.03
mainShaftTntMinecartSpawnRate = 0.04
zombieVillagerRoomSpawnRate = 250
smallShaftPieceChainLength = 5000
";
        let parsed = Config::parse(text);
        assert!(!parsed.disable_vanilla_mineshafts);
        assert_eq!(parsed.min_y, -40);
        assert_eq!(parsed.max_y, 12);
        assert!(!parsed.ores_enabled);
        // Ore weights clamp 0..=100 (`ConfigOresNeoForge`).
        assert_eq!(parsed.ore_weights, [100, 20, 0, 7, 7, 3, 3, 1]);
        // Spawn rates clamp 0..=1 (NeoForge `defineInRange`).
        assert_eq!(parsed.lantern_spawn_rate, 1.0);
        assert_eq!(parsed.torch_spawn_rate, 0.0);
        assert_eq!(parsed.workstation_spawn_rate, 0.5);
        assert_eq!(parsed.workstation_dungeon_spawn_rate, 0.75);
        assert_eq!(parsed.small_shaft_spawn_rate, 0.0);
        assert_eq!(parsed.cobweb_spawn_rate, 0.3);
        assert_eq!(parsed.small_shaft_chest_minecart_spawn_rate, 0.01);
        assert_eq!(parsed.small_shaft_tnt_minecart_spawn_rate, 0.02);
        assert_eq!(parsed.main_shaft_chest_minecart_spawn_rate, 0.03);
        assert_eq!(parsed.main_shaft_tnt_minecart_spawn_rate, 0.04);
        // Percent/int ranges: zombie 0..=100, chain length 0..=1000.
        assert_eq!(parsed.zombie_villager_room_spawn_rate, 100);
        assert_eq!(parsed.small_shaft_piece_chain_length, 1000);
        // Missing and malformed values keep the jar defaults; the written
        // default text parses back to exactly the defaults.
        assert_eq!(Config::parse(""), Config::DEFAULT);
        assert_eq!(
            Config::parse("smallShaftSpawnRate = soon\n"),
            Config::DEFAULT
        );
        assert_eq!(
            Config::parse(&Config::format(&Config::DEFAULT)),
            Config::DEFAULT
        );
        assert_eq!(
            Config::DEFAULT.small_shaft_spawn_rate,
            SMALL_SHAFT_SPAWN_RATE
        );
        assert_eq!(Config::DEFAULT.ore_weights, [50, 20, 9, 7, 7, 3, 3, 1]);
    }

    #[test]
    fn a_zero_small_shaft_rate_grows_no_branch_heads_and_one_heads_every_sweep() {
        let zero = Config {
            small_shaft_spawn_rate: 0.0,
            ..Config::DEFAULT
        };
        for seed in 0..50 {
            let assembly = assemble_with_config(seed, zero);
            assert!(assembly.count(PieceKind::Corridor) >= 1, "seed {seed}");
            for kind in [
                PieceKind::Branch,
                PieceKind::Stairs,
                PieceKind::Turn,
                PieceKind::Intersection4,
                PieceKind::Intersection5,
                PieceKind::OreDeposit,
                PieceKind::ZombieVillagerRoom,
            ] {
                assert_eq!(assembly.count(kind), 0, "seed {seed} grew a {kind:?}");
            }
        }
        let one = Config {
            small_shaft_spawn_rate: 1.0,
            ..Config::DEFAULT
        };
        for seed in 0..20 {
            let assembly = assemble_with_config(seed, one);
            // The first enumerated position of each side of each segment always
            // hits at rate 1, so every segment carries at least two run heads —
            // pieces the one-roll model could never pair on opposite walls.
            let heads: Vec<&PieceSpec> = assembly
                .pieces
                .iter()
                .filter(|piece| run_head_corridor(piece, &assembly).is_some())
                .collect();
            assert!(
                heads.len() >= 2 * assembly.count(PieceKind::Corridor),
                "seed {seed}: {} run heads for {} corridor segments",
                heads.len(),
                assembly.count(PieceKind::Corridor)
            );
            for corridor in assembly
                .pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind == PieceKind::Corridor)
            {
                let sides: Vec<Facing> = heads
                    .iter()
                    .filter(|head| run_head_corridor(head, &assembly) == Some(corridor.0))
                    .map(|head| head.facing)
                    .collect();
                assert!(
                    sides.contains(&left_of(corridor.1.facing))
                        && sides.contains(&right_of(corridor.1.facing)),
                    "seed {seed}: segment {} lacks a head on a side: {sides:?}",
                    corridor.0
                );
            }
        }
    }

    #[test]
    fn the_config_rates_gate_the_room_the_dungeon_the_end_pieces_and_the_writer_counts() {
        // Workstation rate 0: no rooms anywhere in the sweep.
        let no_rooms = Config {
            workstation_spawn_rate: 0.0,
            ..Config::DEFAULT
        };
        for seed in 0..100 {
            assert_eq!(
                assemble_with_config(seed, no_rooms).count(PieceKind::Room),
                0,
                "seed {seed}"
            );
        }
        // Dungeon rate 0: rooms still spawn (the leg is not vacuous) but none
        // carries a dungeon below it.
        let no_dungeons = Config {
            workstation_dungeon_spawn_rate: 0.0,
            ..Config::DEFAULT
        };
        let mut rooms = 0;
        for seed in 0..200 {
            let assembly = assemble_with_config(seed, no_dungeons);
            rooms += assembly.count(PieceKind::Room);
            assert_eq!(assembly.count(PieceKind::SideRoomDungeon), 0, "seed {seed}");
        }
        assert!(rooms >= 1, "the sweep placed no room at all");
        // Zombie rate 100: every end piece is a zombie room; rate 0: none is.
        let all_zombie = Config {
            zombie_villager_room_spawn_rate: 100,
            ..Config::DEFAULT
        };
        let mut zombies = 0;
        for seed in 0..200 {
            let assembly = assemble_with_config(seed, all_zombie);
            zombies += assembly.count(PieceKind::ZombieVillagerRoom);
            assert_eq!(assembly.count(PieceKind::OreDeposit), 0, "seed {seed}");
        }
        assert!(zombies >= 1, "no seed ended a run in a zombie room");
        let no_zombie = Config {
            zombie_villager_room_spawn_rate: 0,
            ..Config::DEFAULT
        };
        let mut ores = 0;
        for seed in 0..200 {
            let assembly = assemble_with_config(seed, no_zombie);
            ores += assembly.count(PieceKind::OreDeposit);
            assert_eq!(
                assembly.count(PieceKind::ZombieVillagerRoom),
                0,
                "seed {seed}"
            );
        }
        assert!(ores >= 1, "no seed ended a run in an ore deposit");
        // Ore deposits disabled: an end segment that is not a zombie room
        // places nothing (upstream returns null), so no ore deposit exists.
        let no_ores = Config {
            ores_enabled: false,
            ..Config::DEFAULT
        };
        for seed in 0..200 {
            assert_eq!(
                assemble_with_config(seed, no_ores).count(PieceKind::OreDeposit),
                0,
                "seed {seed}"
            );
        }
        // Ore weights drive the type roll: all-cobble and all-diamond tables.
        let all_cobble = Config {
            ore_weights: [100, 0, 0, 0, 0, 0, 0, 0],
            zombie_villager_room_spawn_rate: 0,
            ..Config::DEFAULT
        };
        let all_diamond = Config {
            ore_weights: [0, 0, 0, 0, 0, 0, 0, 100],
            zombie_villager_room_spawn_rate: 0,
            ..Config::DEFAULT
        };
        let (mut cobble, mut diamond) = (0, 0);
        for seed in 0..200 {
            for piece in assemble_with_config(seed, all_cobble).pieces {
                if piece.kind == PieceKind::OreDeposit {
                    assert_eq!(piece.ore, Some(OreType::Cobble), "seed {seed}");
                    cobble += 1;
                }
            }
            for piece in assemble_with_config(seed, all_diamond).pieces {
                if piece.kind == PieceKind::OreDeposit {
                    assert_eq!(piece.ore, Some(OreType::Diamond), "seed {seed}");
                    diamond += 1;
                }
            }
        }
        assert!(
            cobble >= 1 && diamond >= 1,
            "cobble {cobble}, diamond {diamond}"
        );
        // Writer-side rates: zero cart/torch rates count zero in the readout —
        // the same precomputed rules the writers emit from.
        let no_carts = Config {
            main_shaft_chest_minecart_spawn_rate: 0.0,
            main_shaft_tnt_minecart_spawn_rate: 0.0,
            small_shaft_chest_minecart_spawn_rate: 0.0,
            small_shaft_tnt_minecart_spawn_rate: 0.0,
            torch_spawn_rate: 0.0,
            ..Config::DEFAULT
        };
        for seed in 0..100 {
            let assembly = assemble_with_config(seed, no_carts);
            assert_eq!(assembly.minecart_count(), 0, "seed {seed}");
            assert_eq!(assembly.torch_count(), 0, "seed {seed}");
        }
        // The default config reproduces the unconfigured assembly byte-for-byte
        // (the pinned summaries elsewhere pin the numbers; this pins that the
        // threaded default is the old hard-coded path).
        for seed in [0, 75, 135, 320, 1274] {
            assert_eq!(
                assemble_with_config(seed, Config::DEFAULT).summary(),
                assemble_with(seed).summary(),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn the_chain_length_config_bounds_every_run_and_zero_ends_every_run_at_once() {
        let short = Config {
            small_shaft_piece_chain_length: 2,
            ..Config::DEFAULT
        };
        let mut end_pieces = 0;
        for seed in 0..200 {
            let assembly = assemble_with_config(seed, short);
            // Group run pieces by head (the slice-17 scoping, as in the
            // end-piece sweep): no run exceeds the configured total of 2.
            let mut run_total = 0;
            for piece in &assembly.pieces {
                if is_run_piece(piece) {
                    if run_head_corridor(piece, &assembly).is_some() {
                        run_total = 1;
                    } else {
                        run_total += 1;
                    }
                    assert!(
                        run_total <= 2,
                        "seed {seed}: run exceeds the configured chain length 2: {}",
                        assembly.summary()
                    );
                } else {
                    run_total = 0;
                }
            }
            end_pieces += assembly.count(PieceKind::OreDeposit)
                + assembly.count(PieceKind::ZombieVillagerRoom);
        }
        assert!(
            end_pieces >= 1,
            "no seed ended a 2-segment run in an end piece"
        );
        let zero_chain = Config {
            small_shaft_piece_chain_length: 0,
            zombie_villager_room_spawn_rate: 0,
            ..Config::DEFAULT
        };
        let mut deposits = 0;
        for seed in 0..100 {
            let assembly = assemble_with_config(seed, zero_chain);
            for kind in [
                PieceKind::Branch,
                PieceKind::Stairs,
                PieceKind::Turn,
                PieceKind::Intersection4,
                PieceKind::Intersection5,
            ] {
                assert_eq!(assembly.count(kind), 0, "seed {seed} grew a {kind:?}");
            }
            deposits += assembly.count(PieceKind::OreDeposit);
        }
        assert!(deposits >= 1, "no seed placed an immediate end piece");
    }

    #[test]
    fn the_biome_list_is_the_carried_tag_and_the_palette_is_the_carried_config() {
        let tag = include_str!(
            "../data/bettermineshafts/tags/worldgen/biome/has_structure/better_mineshaft_oak.json"
        );
        for biome in BIOME_ENTRIES {
            assert!(
                tag.contains(&format!("\"{biome}\"")),
                "{biome} missing from the tag"
            );
        }
        let optional = tag.matches("\"required\": false").count();
        assert_eq!(optional, OPTIONAL_BIOME_ENTRIES);

        let config = include_str!("../data/bettermineshafts/worldgen/structure/mineshaft_oak.json");
        let palette = Palette::oak_defaults();
        let mut names = vec![
            &palette.blocks.main.name,
            &palette.blocks.support.name,
            &palette.blocks.slab.name,
            &palette.blocks.gravel.name,
            &palette.blocks.stone_wall.name,
            &palette.blocks.stone_slab.name,
            &palette.blocks.trapdoor.name,
            &palette.blocks.small_leg.name,
        ];
        names.extend(
            palette
                .randomizers
                .main
                .entries
                .iter()
                .map(|w| &w.state.name),
        );
        names.extend(
            palette
                .randomizers
                .floor
                .entries
                .iter()
                .map(|w| &w.state.name),
        );
        names.extend(
            palette
                .randomizers
                .brick
                .entries
                .iter()
                .map(|w| &w.state.name),
        );
        for name in names {
            assert!(config.contains(name), "{name} is not in the carried config");
        }
        assert!(config.contains("\"replacementRate\": 0.6"));
        assert!(config.contains("\"legVariant\": \"edge\""));
        assert!(config.contains("\"vineChance\": 0.1"));
        assert!(config.contains("\"gravelPileChance\": 0.1"));
    }

    #[test]
    fn the_randomizer_picks_by_cumulative_probability_and_falls_back_to_its_default() {
        let randomizer = Palette::oak_defaults().randomizers.main;
        assert_eq!(randomizer.pick(0.05).name, "minecraft:cobblestone");
        assert_eq!(randomizer.pick(0.15).name, "minecraft:stone_bricks");
        assert_eq!(randomizer.pick(0.35).name, "minecraft:cracked_stone_bricks");
        assert_eq!(randomizer.pick(0.55).name, "minecraft:cave_air");
        // The entries sum to 0.6: everything above is the default state.
        assert_eq!(randomizer.pick(0.95).name, "minecraft:oak_planks");
    }

    #[test]
    fn vanilla_random_matches_the_lcg_arithmetic_it_documents() {
        let mut random = VanillaRandom::new(0);
        random.set_large_feature_seed(0, 0, 0);
        // The first advance from seed 0 is the LCG's increment, right-shifted by 33 bits.
        assert_eq!(
            random.next_i32(4),
            (1_442_695_040_888_963_407_i64 >> 33) as i32 % 4
        );
        let mut seeded = VanillaRandom::new(0);
        seeded.set_large_feature_seed(42, -3, 7);
        let expected = 42 ^ (-3_i64 * 3_418_731_287_142) ^ (7_i64 * 132_897_987_541);
        assert_eq!(seeded, VanillaRandom::new(expected));
    }

    #[test]
    fn decorations_are_stable_and_inside_their_piece() {
        let seed = piece_seed(&Box3::new([0, 0, 0], [8, 7, 23]));
        assert_eq!(seed, piece_seed(&Box3::new([0, 0, 0], [8, 7, 23])));
        let supports = corridor_supports(CORRIDOR_DIMS[2], seed);
        assert!(!supports.is_empty());
        assert_eq!(supports, corridor_supports(CORRIDOR_DIMS[2], seed));
        let mut previous = -4;
        for (z, _) in &supports {
            assert!(*z >= 0 && *z <= CORRIDOR_DIMS[2] - 2, "{z}");
            assert!(*z > previous, "{supports:?}");
            previous = *z;
        }
        let piles = gravel_piles(CORRIDOR_DIMS[2], 0.1, seed);
        for (z, right) in &piles {
            assert!(*z >= 0 && *z <= CORRIDOR_DIMS[2] - 2);
            let _ = right;
        }
        let branch = branch_supports(BRANCH_DIMS[2], seed);
        for z in &branch {
            assert!(*z < BRANCH_DIMS[2], "{z}");
        }
    }

    #[test]
    fn a_corridor_opens_its_wall_where_a_room_hangs_off_it() {
        // Seed 135 (re-pinned at slice 17; seed 320 draws no room there).
        let assembly = assemble_with(135);
        let room = assembly
            .pieces
            .iter()
            .find(|piece| piece.kind == PieceKind::Room)
            .expect("seed 135 places a room");
        let corridor = assembly
            .pieces
            .iter()
            .find(|piece| piece.kind == PieceKind::Corridor && !piece.openings.is_empty())
            .expect("a corridor carries the room's opening");
        let opening = corridor
            .openings
            .iter()
            .find(|opening| opening.side == room.facing)
            .expect("an opening on the room's side");
        assert_eq!(opening.side, room.facing);
        assert_eq!(opening.len, 2);
        let axis = corridor.facing.axis();
        let world = match corridor.facing {
            Facing::South | Facing::East => corridor.bounds.min[axis] + opening.along,
            Facing::North | Facing::West => corridor.bounds.max[axis] - opening.along,
        };
        // The room's doorway is its local x 4..=5, its secondary axis running along the corridor.
        assert_eq!(world, room.bounds.min[axis] + 4);
        // And the opening is inside the corridor's own length.
        assert!((0..CORRIDOR_DIMS[2] - 1).contains(&opening.along));
    }

    #[test]
    fn facings_round_trip_and_their_axes_are_right_handed() {
        for facing in [Facing::North, Facing::South, Facing::East, Facing::West] {
            assert_eq!(Facing::from_name(facing.name()), Some(facing));
            assert_eq!(facing.opposite().opposite(), facing);
            let step = facing.step();
            let right = facing.right();
            assert_eq!(step[1], 0);
            assert_eq!(right[1], 0);
            // The main axis and the secondary axis differ, and only one component is non-zero.
            assert_ne!(facing.axis(), if right[0] != 0 { 0 } else { 2 });
            assert_eq!(step.iter().filter(|value| **value != 0).count(), 1);
        }
        assert_eq!(Facing::from_roll(0), Facing::South);
        assert_eq!(Facing::from_roll(2), Facing::North);
    }

    #[test]
    fn the_corridor_legs_stand_on_the_variants_column_and_never_on_the_other() {
        // `BigTunnel.generateLegsVariant1/2` puts the corridor's legs on its edges or on its inner
        // line; `legVariant` in the carried config picks which. A 9-wide corridor's edges are 1 and
        // 7, its inner line 2 and 6 — the two pairs never share a column, so a scanned corridor can
        // tell the variants apart.
        let width = CORRIDOR_DIMS[0];
        let edge = corridor_leg_columns(width, LegVariant::Edge);
        let inner = corridor_leg_columns(width, LegVariant::Inner);
        for pair in [edge, inner] {
            assert_ne!(pair[0], pair[1], "{pair:?} is not two distinct columns");
            assert_eq!(
                pair[0] + pair[1],
                width - 1,
                "{pair:?} is not symmetric about the corridor's centre"
            );
            for x in pair {
                assert!(
                    x > 0 && x < width - 1,
                    "{x} is not inside the corridor's interior (walls at 0 and {})",
                    width - 1
                );
            }
        }
        assert_eq!(edge, [1, width - 2]);
        assert_eq!(inner, [2, width - 3]);
        assert!(
            !edge.iter().any(|x| inner.contains(x)),
            "the variants share a column: {edge:?} vs {inner:?}"
        );
    }

    #[test]
    fn edge_leg_wedges_trail_each_anchor_leg_on_its_own_column() {
        // `BigTunnel.generateLegsVariant1` (`BigTunnel.java:281-338`): legs at x=1 and x=7,
        // anchors z=0, 11, 12 and 23; each generated leg trails support-block wedges ON its
        // own column stepping along z (anchor 0: y-1 z1..5, y-2 z1..3, y-3 z1..2, y-4/-5 z1;
        // anchor 11 steps back; 12 steps forward; 23 steps back). The expected cells are
        // those literals, written out independently of the rule under test.
        let (width, length) = (CORRIDOR_DIMS[0], CORRIDOR_DIMS[2]);
        let legs = edge_leg_braces(width, length);
        assert_eq!(legs.len(), 8, "two leg columns x four anchors");
        let trails = [
            (
                0,
                [(-1, 1, 5), (-2, 1, 3), (-3, 1, 2), (-4, 1, 1), (-5, 1, 1)],
            ),
            (
                11,
                [
                    (-1, -5, -1),
                    (-2, -3, -1),
                    (-3, -2, -1),
                    (-4, -1, -1),
                    (-5, -1, -1),
                ],
            ),
        ];
        let mut expected: Vec<([i32; 2], Vec<[i32; 3]>)> = Vec::new();
        for x in [1, 7] {
            for &(anchor, rows) in &trails {
                let anchor = if anchor == 0 { anchor } else { length - 13 };
                let mut cells: Vec<[i32; 3]> = rows
                    .iter()
                    .flat_map(|&(y, lo, hi)| (lo..=hi).map(move |dz| [x, y, anchor + dz]))
                    .collect();
                cells.sort_unstable();
                expected.push(([x, anchor], cells));
            }
            for &(anchor, rows) in &trails {
                let anchor = if anchor == 0 { length / 2 } else { length - 1 };
                let mut cells: Vec<[i32; 3]> = rows
                    .iter()
                    .flat_map(|&(y, lo, hi)| (lo..=hi).map(move |dz| [x, y, anchor + dz]))
                    .collect();
                cells.sort_unstable();
                expected.push(([x, anchor], cells));
            }
        }
        let mut got = legs.clone();
        for (_, cells) in &mut got {
            cells.sort_unstable();
        }
        got.sort_by_key(|(leg, _)| *leg);
        expected.sort_by_key(|(leg, _)| *leg);
        assert_eq!(
            got, expected,
            "variant-1 wedges are not upstream's per-leg trails"
        );
        for (leg, cells) in &legs {
            assert_eq!(cells.len(), 12, "leg {leg:?}: one wedge is 5+3+2+1+1 cells");
            assert!(
                cells
                    .iter()
                    .all(|c| c[0] == leg[0] && c[1] < 0 && (0..length).contains(&c[2])),
                "leg {leg:?}: a wedge cell left its column or the floor: {cells:?}"
            );
        }
    }

    #[test]
    fn inner_leg_braces_match_generate_legsvariant2_cells() {
        // `BigTunnel.generateLegsVariant2` (`BigTunnel.java:341-369`): stations z=0, 7, 14, 21;
        // per station the leg-randomizer cells listed at :347-367. The expected set is written
        // from those lines directly, clamped to the segment as `getBlockAtFixed` nulls outside.
        let (width, length) = (CORRIDOR_DIMS[0], CORRIDOR_DIMS[2]);
        let mut expected: Vec<[i32; 3]> = Vec::new();
        for z in [0, 7, 14, 21] {
            for x in 1..=7 {
                for dz in 0..=2 {
                    expected.push([x, -1, z + dz]);
                }
            }
            expected.push([2, -1, z + 3]);
            expected.push([6, -1, z + 3]);
            for x in 3..=5 {
                for dz in 3..=6 {
                    expected.push([x, -1, z + dz]);
                }
            }
            expected.push([2, -1, z + 6]);
            expected.push([6, -1, z + 6]);
            for (x, y, dz) in [
                (2, -2, 0),
                (6, -2, 0),
                (2, -2, 2),
                (6, -2, 2),
                (1, -2, 1),
                (7, -2, 1),
                (3, -2, 1),
                (5, -2, 1),
            ] {
                expected.push([x, y, z + dz]);
            }
        }
        expected.retain(|c| c[2] < length);
        expected.sort_unstable();
        expected.dedup();
        let mut got = inner_leg_braces(width, length);
        got.sort_unstable();
        got.dedup();
        assert_eq!(
            got, expected,
            "variant-2 braces are not upstream's station cells"
        );
        assert!(
            got.iter().all(|c| c[1] < 0),
            "a variant-2 brace sits at or above the floor"
        );
    }

    /// Whether `piece` is a segment `previous` spawns: it runs along one of the
    /// facings `previous` exits by (its own facing, a turn's exit, or — for an
    /// intersection — straight or either side), starts one block past
    /// `previous`'s box on that axis, and sits at the exit floor (a stair's is
    /// +4, an intersection's continuations are at its `minY + 3`; an
    /// intersection piece itself sits three below the floor it is entered at).
    /// With the worklist a run is a tree, so successors are found by this
    /// geometry, not by adjacency in the piece list.
    fn is_successor_of(piece: &PieceSpec, previous: &PieceSpec) -> bool {
        let exits: Vec<(Facing, i32)> = if previous.kind == PieceKind::Intersection4 {
            let floor = previous.bounds.min[1] + INTERSECTION_SIDE_RISE;
            vec![
                (previous.facing, floor),
                (right_of(previous.facing), floor),
                (left_of(previous.facing), floor),
            ]
        } else if previous.kind == PieceKind::Intersection5 {
            let lower = previous.bounds.min[1];
            let upper = lower + INTERSECTION5_UPPER_RISE;
            vec![
                (right_of(previous.facing), lower),
                (left_of(previous.facing), lower),
                (right_of(previous.facing), upper),
                (left_of(previous.facing), upper),
            ]
        } else if let Some(direction) = previous.turn {
            vec![(
                direction.exit_facing(previous.facing),
                previous.bounds.min[1],
            )]
        } else {
            let rise = if previous.kind == PieceKind::Stairs {
                STAIRS_RISE
            } else {
                0
            };
            vec![(previous.facing, previous.bounds.min[1] + rise)]
        };
        let dip = if piece.kind == PieceKind::Intersection4 {
            INTERSECTION_SIDE_RISE
        } else {
            0
        };
        exits.iter().any(|(facing, exit_floor)| {
            if piece.facing != *facing || piece.bounds.min[1] != exit_floor - dip {
                return false;
            }
            let axis = facing.axis();
            match facing {
                Facing::South | Facing::East => {
                    piece.bounds.min[axis] == previous.bounds.max[axis] + 1
                }
                Facing::North | Facing::West => {
                    piece.bounds.max[axis] == previous.bounds.min[axis] - 1
                }
            }
        })
    }

    fn is_run_piece(piece: &PieceSpec) -> bool {
        matches!(
            piece.kind,
            PieceKind::Branch
                | PieceKind::Stairs
                | PieceKind::Turn
                | PieceKind::Intersection4
                | PieceKind::Intersection5
                | PieceKind::OreDeposit
                | PieceKind::ZombieVillagerRoom
        )
    }

    /// The corridor a run piece heads off, by geometry: the piece runs
    /// perpendicular to the corridor, its near face sits one block outside
    /// the corridor's side wall (`piece_box` centres the head on that wall
    /// point), and its span overlaps the corridor along its length. Only a
    /// run's first segment can satisfy this: every later segment starts one
    /// block past an earlier run piece, never one block past the corridor.
    /// Returns the corridor's index in `assembly.pieces`.
    fn run_head_corridor(piece: &PieceSpec, assembly: &Assembly) -> Option<usize> {
        if !is_run_piece(piece) {
            return None;
        }
        assembly
            .pieces
            .iter()
            .enumerate()
            .find_map(|(index, other)| {
                if other.kind != PieceKind::Corridor || piece.facing.axis() == other.facing.axis() {
                    return None;
                }
                let secondary = piece.facing.axis();
                let adjacent = if piece.facing.step()[secondary] > 0 {
                    piece.bounds.min[secondary] == other.bounds.max[secondary] + 1
                } else {
                    piece.bounds.max[secondary] == other.bounds.min[secondary] - 1
                };
                let along = other.facing.axis();
                let overlaps = piece.bounds.min[along] <= other.bounds.max[along]
                    && piece.bounds.max[along] >= other.bounds.min[along];
                (adjacent && overlaps).then_some(index)
            })
    }

    #[test]
    fn a_seed_sweep_finds_a_corridor_segment_straddled_by_branches_on_both_sides() {
        // Slice 17: upstream rolls a branch off BOTH sides of every corridor
        // segment, per position along it (`BigTunnel.buildSmallShaftsLeft/Right`,
        // `BigTunnel.java:699-782`: left centres 2..=20, right centres 3..=21 at
        // `smallShaftSpawnRate` 0.07). One straddled segment — heads on opposite
        // walls of the same corridor — needs two successful rolls for one
        // segment, which the port's one-roll-per-segment model cannot produce.
        // Every run between heads (each head starts a new run in assembly
        // order) must also stay within upstream's 9-segment total
        // (`smallShaftPieceChainLength`, `ConfigModule.java:36`).
        let mut straddled = 0usize;
        for seed in 0..2000_i64 {
            let assembly = assemble_with(seed);
            let mut sides_by_corridor: Vec<Vec<Facing>> = Vec::new();
            let mut run_total = 0usize;
            for piece in &assembly.pieces {
                if let Some(corridor) = run_head_corridor(piece, &assembly) {
                    if sides_by_corridor.len() <= corridor {
                        sides_by_corridor.resize_with(corridor + 1, Vec::new);
                    }
                    sides_by_corridor[corridor].push(piece.facing);
                    run_total = 1;
                } else if is_run_piece(piece) {
                    run_total += 1;
                } else {
                    run_total = 0;
                }
                assert!(
                    run_total <= MAX_BRANCH_SEGMENTS,
                    "seed {seed}: a run exceeds the 9-segment total: {}",
                    assembly.summary()
                );
            }
            if sides_by_corridor
                .iter()
                .any(|sides| sides.iter().any(|f| sides.contains(&f.opposite())))
            {
                straddled += 1;
            }
        }
        assert!(
            straddled > 0,
            "no seed in 0..2000 straddled one corridor segment with branches on both sides"
        );
    }

    #[test]
    fn branch_yield_over_a_seed_sweep_matches_the_per_position_rate() {
        // Slice 17 rate sanity, observable stated exactly: the fraction of
        // starts carrying at least one branch run (any run piece). Upstream
        // draws 19 left + 19 right positions per corridor segment at 0.07
        // (`BigTunnel.java:702,744`), so a segment with no branch needs 38
        // misses (0.93^38 ~= 6.4 %) and a start — two to four segments — with
        // no branch at all is a fraction of a percent. The port's old
        // one-roll-per-segment model put that figure near 75 % (one 0.07 roll
        // per segment, ~25 % of starts branched). The asserted floor of 90 %
        // leaves room for head collisions pruning a start's only run, and
        // still fails the old model by construction.
        let total = 2000_i64;
        let mut with_branch = 0usize;
        for seed in 0..total {
            let assembly = assemble_with(seed);
            if assembly.pieces.iter().any(is_run_piece) {
                with_branch += 1;
            }
        }
        assert!(
            with_branch * 10 >= 9 * total as usize,
            "only {with_branch}/{total} starts grew a branch run; upstream's \
             per-position both-sides roll branches almost every start"
        );
    }

    #[test]
    fn a_stair_piece_is_nine_high_and_the_run_continues_four_blocks_above_it() {
        // A branch segment may be a stair (`BetterMineshaftGenerator:71-78`): 5 wide, 9 high, 5
        // long, and the run resumes four blocks higher (`SmallTunnelStairs.addChildren` places the
        // next piece at `minY + 4`).
        let mut checked = 0;
        let mut continued = 0;
        for seed in 0..120 {
            let assembly = assemble_with(seed);
            for (index, piece) in assembly.pieces.iter().enumerate() {
                if piece.kind != PieceKind::Stairs {
                    continue;
                }
                checked += 1;
                assert_eq!(piece.bounds.span(), STAIRS_DIMS, "seed {seed}");
                // The segment this stair spawns sits four blocks above it; with
                // the worklist it is found by geometry, not list adjacency.
                if assembly.pieces[index + 1..]
                    .iter()
                    .any(|next| is_successor_of(next, piece))
                {
                    continued += 1;
                }
            }
        }
        assert!(checked > 0, "no seed in the sample placed a stair");
        assert!(
            continued > 0,
            "no stair in the sample was followed by a segment four blocks higher"
        );
    }

    #[test]
    fn every_branch_run_is_contiguous_and_its_stairs_step_up_four() {
        // The run's pieces are adjacent (one block past the far face) and only a stair moves it:
        // a segment after a stair must sit four blocks above the stair's floor. A turn stays
        // in the run: it runs along the incoming facing, and the segment after it continues
        // along the turned facing, still contiguous and at the same band.
        let mut stairs_seen = 0;
        for seed in 0..120 {
            let assembly = assemble_with(seed);
            // Every segment past a run's head was spawned by an earlier segment
            // of the same run: it must be a geometric successor of one of them
            // (contiguous on its heading axis, at the exit floor — a stair's
            // +4, an intersection's continuations at +3).
            let mut earlier: Vec<&PieceSpec> = Vec::new();
            for piece in &assembly.pieces {
                if !is_run_piece(piece) {
                    earlier.clear();
                    continue;
                }
                if piece.kind == PieceKind::Stairs {
                    stairs_seen += 1;
                }
                if run_head_corridor(piece, &assembly).is_some() {
                    // A head starts a new run (slice 17's sweeps start
                    // several off one segment); it has no predecessor.
                    earlier.clear();
                }
                if !earlier.is_empty() {
                    assert!(
                        earlier.iter().any(|prev| is_successor_of(piece, prev)),
                        "seed {seed}: segment {:?} {} is no earlier segment's successor",
                        piece.bounds,
                        piece.kind.name()
                    );
                }
                earlier.push(piece);
            }
        }
        assert!(stairs_seen > 0, "no seed in the sample placed a stair");
    }

    #[test]
    fn a_seed_sweep_finds_a_contiguous_branch_run_at_the_upstream_bound() {
        // Upstream's branch chain is bounded by `smallShaftPieceChainLength = 9`
        // (`ConfigModule.java:36`; the end-of-chain piece is placed once
        // `chainLength > 9 - 2`, `BetterMineshaftGenerator.java:35`), so a spawned
        // branch must be able to run at least seven contiguous segments. Only a
        // stair piece moves the run (+4); the run's pieces stay adjacent along
        // their facing axis. A cap of 3 fails this by construction.
        let mut best = 0;
        let mut best_seed = -1_i64;
        for seed in 0..200 {
            let assembly = assemble_with(seed);
            // The longest root-to-leaf path through a run's segment tree:
            // each segment's path length is one past its predecessor's.
            let mut earlier: Vec<(&PieceSpec, usize)> = Vec::new();
            for piece in &assembly.pieces {
                if !is_run_piece(piece) {
                    earlier.clear();
                    continue;
                }
                if run_head_corridor(piece, &assembly).is_some() {
                    // A head starts a new run (slice 17); its path is 1.
                    earlier.clear();
                }
                let path = 1 + earlier
                    .iter()
                    .filter(|(prev, _)| is_successor_of(piece, prev))
                    .map(|(_, len)| *len)
                    .max()
                    .unwrap_or(0);
                if path > best {
                    best = path;
                    best_seed = seed;
                }
                earlier.push((piece, path));
            }
            assert!(
                assembly.total() <= MAX_PIECES,
                "seed {seed}: {} exceeds the piece budget",
                assembly.summary()
            );
        }
        assert!(
            best >= 7,
            "no seed in 0..200 found a contiguous branch run of >= 7 segments \
             (best {best} at seed {best_seed}, cap {MAX_BRANCH_SEGMENTS})"
        );
        assert_eq!(
            MAX_BRANCH_SEGMENTS, SMALL_SHAFT_PIECE_CHAIN_LENGTH as usize,
            "the branch cap is upstream's smallShaftPieceChainLength"
        );
    }

    #[test]
    fn a_seed_sweep_finds_a_post_turn_segment_continuing_along_the_new_facing() {
        // `SmallTunnelTurn` mid-chain (`BetterMineshaftGenerator.java:79-86`:
        // `rand >= 70 && chainLength > 2` places a turn; `SmallTunnelTurn.addChildren:87`
        // continues the run along the turned direction). A turn is one segment of the
        // run: the segment after it must face the new direction, start one block past
        // the turn box on that axis, and sit at the same band (only a stair lifts a run).
        let mut found = 0;
        for seed in 0..200 {
            let assembly = assemble_with(seed);
            for (index, piece) in assembly.pieces.iter().enumerate() {
                if piece.kind != PieceKind::Turn {
                    continue;
                }
                // A turn whose successor collides (or the budget ends) ends the
                // run with no continuing segment, as upstream's null box does;
                // the sweep only demands that some seed shows a continuing
                // post-turn segment: along the exit facing, one block past the
                // turn box on that axis, at the turn's band.
                if assembly.pieces[index + 1..]
                    .iter()
                    .any(|next| is_successor_of(next, piece))
                {
                    found += 1;
                }
            }
        }
        assert!(
            found > 0,
            "no seed in 0..200 placed a turn followed by a continuing segment"
        );
    }

    #[test]
    fn a_seed_sweep_finds_an_intersection_whose_three_continuations_are_contiguous() {
        // `LayeredIntersection4` (`BetterMineshaftGenerator.java:63-70`, roll `>= 90`):
        // `addChildren` spawns three continuations — straight along its facing and one
        // down each side (`LayeredIntersection4.java:93-95` for north) — all at
        // `minY + 3`. Each continuation must start one block past the intersection box
        // on its own axis, and the run's total segment count, continuations included,
        // must stay within the 9-segment bound. The linear chain has no intersection
        // kind at all, so this fails by construction before the worklist exists.
        let reached = |piece: &PieceSpec, facing: Facing| match facing {
            Facing::South | Facing::East => piece.bounds.min[facing.axis()],
            Facing::North | Facing::West => piece.bounds.max[facing.axis()],
        };
        let past_far_face = |piece: &PieceSpec, facing: Facing| match facing {
            Facing::South | Facing::East => piece.bounds.max[facing.axis()] + 1,
            Facing::North | Facing::West => piece.bounds.min[facing.axis()] - 1,
        };
        let mut found = 0;
        for seed in 0..1000 {
            let assembly = assemble_with(seed);
            // The run's total segment count, counting every continuation, stays in bound.
            let mut run_total = 0;
            for piece in &assembly.pieces {
                if matches!(
                    piece.kind.name(),
                    "branch"
                        | "stairs"
                        | "turn"
                        | "intersection4"
                        | "intersection5"
                        | "ore_deposit"
                        | "zombie_room"
                ) {
                    if run_head_corridor(piece, &assembly).is_some() {
                        // A head starts a new run: slice 17's per-position
                        // sweeps can start several runs off one segment,
                        // each with its own 9-segment total.
                        run_total = 1;
                    } else {
                        run_total += 1;
                    }
                    assert!(
                        run_total <= MAX_BRANCH_SEGMENTS,
                        "seed {seed}: run exceeds the 9-segment bound: {}",
                        assembly.summary()
                    );
                } else {
                    run_total = 0;
                }
            }
            for (index, piece) in assembly.pieces.iter().enumerate() {
                if piece.kind.name() != "intersection4" {
                    continue;
                }
                assert_eq!(
                    piece.bounds.span(),
                    [7, 9, 7],
                    "seed {seed}: intersection must be 7x9x7"
                );
                let continuations = [piece.facing, right_of(piece.facing), left_of(piece.facing)];
                let mut matched = [false; 3];
                for next in &assembly.pieces[index + 1..] {
                    if !matches!(
                        next.kind.name(),
                        "branch"
                            | "stairs"
                            | "turn"
                            | "intersection4"
                            | "intersection5"
                            | "ore_deposit"
                            | "zombie_room"
                    ) {
                        continue;
                    }
                    for (slot, facing) in continuations.iter().enumerate() {
                        if next.facing == *facing
                            && next.bounds.min[1] == piece.bounds.min[1] + 3
                            && reached(next, *facing) == past_far_face(piece, *facing)
                        {
                            matched[slot] = true;
                        }
                    }
                }
                // A continuation whose box collides with a piece placed
                // earlier spawns nothing (upstream's null box), so the sweep
                // demands some seed where all three place, not every seed.
                if matched.iter().all(|flag| *flag) {
                    found += 1;
                }
            }
        }
        assert!(
            found > 0,
            "no seed in 0..1000 placed an intersection with three contiguous continuations"
        );
    }

    #[test]
    fn a_seed_sweep_finds_an_intersection5_whose_four_continuations_are_contiguous_at_both_bands() {
        // `LayeredIntersection5` (`BetterMineshaftGenerator.java:87-94`, roll `>= 60`
        // after the turn branch): `addChildren` spawns FOUR continuations — down
        // each side at `minY` and down each side again at `minY + 5`
        // (`LayeredIntersection5.java:90-93` for north/south), no straight one.
        // Each continuation must start one block past the intersection box on
        // its own axis, at its band, and the run's total segment count,
        // continuations included, must stay within the 9-segment bound with the
        // intersection's own slot plus its four continuations reserved (itself
        // + 4 <= 9). There is no intersection5 kind yet, so this fails by
        // construction before it is implemented.
        let reached = |piece: &PieceSpec, facing: Facing| match facing {
            Facing::South | Facing::East => piece.bounds.min[facing.axis()],
            Facing::North | Facing::West => piece.bounds.max[facing.axis()],
        };
        let past_far_face = |piece: &PieceSpec, facing: Facing| match facing {
            Facing::South | Facing::East => piece.bounds.max[facing.axis()] + 1,
            Facing::North | Facing::West => piece.bounds.min[facing.axis()] - 1,
        };
        let mut found = 0;
        for seed in 0..2000 {
            let assembly = assemble_with(seed);
            let mut run_total = 0;
            for piece in &assembly.pieces {
                if matches!(
                    piece.kind.name(),
                    "branch"
                        | "stairs"
                        | "turn"
                        | "intersection4"
                        | "intersection5"
                        | "ore_deposit"
                        | "zombie_room"
                ) {
                    if run_head_corridor(piece, &assembly).is_some() {
                        // A head starts a new run: slice 17's per-position
                        // sweeps can start several runs off one segment,
                        // each with its own 9-segment total.
                        run_total = 1;
                    } else {
                        run_total += 1;
                    }
                    assert!(
                        run_total <= MAX_BRANCH_SEGMENTS,
                        "seed {seed}: run exceeds the 9-segment bound: {}",
                        assembly.summary()
                    );
                } else {
                    run_total = 0;
                }
            }
            for (index, piece) in assembly.pieces.iter().enumerate() {
                if piece.kind.name() != "intersection5" {
                    continue;
                }
                assert_eq!(
                    piece.bounds.span(),
                    [5, 10, 5],
                    "seed {seed}: intersection5 must be 5x10x5"
                );
                let continuations = [
                    (right_of(piece.facing), piece.bounds.min[1]),
                    (left_of(piece.facing), piece.bounds.min[1]),
                    (right_of(piece.facing), piece.bounds.min[1] + 5),
                    (left_of(piece.facing), piece.bounds.min[1] + 5),
                ];
                let mut matched = [false; 4];
                for next in &assembly.pieces[index + 1..] {
                    if !matches!(
                        next.kind.name(),
                        "branch"
                            | "stairs"
                            | "turn"
                            | "intersection4"
                            | "intersection5"
                            | "ore_deposit"
                            | "zombie_room"
                    ) {
                        continue;
                    }
                    for (slot, (facing, floor)) in continuations.iter().enumerate() {
                        if next.facing == *facing
                            && next.bounds.min[1] == *floor
                            && reached(next, *facing) == past_far_face(piece, *facing)
                        {
                            matched[slot] = true;
                        }
                    }
                }
                if matched.iter().all(|flag| *flag) {
                    found += 1;
                }
            }
        }
        assert!(
            found > 0,
            "no seed in 0..2000 placed an intersection5 with four contiguous continuations at both bands"
        );
    }

    #[test]
    fn a_seed_sweep_finds_a_run_ending_in_an_end_piece_contiguous_at_its_band_within_the_nine_total()
     {
        // Upstream's end-of-chain pieces (`BetterMineshaftGenerator.java:34-60`):
        // once `chainLength > smallShaftPieceChainLength - 2`, the next small-tunnel
        // segment is a zombie-villager room on the `zombieVillagerRoomSpawnRate`
        // roll, else an ore deposit. That piece is the run's ninth and last
        // segment (`OreDeposit.java:57-60` 5x5x4, `ZombieVillagerRoom.java:26-29`
        // 7x5x7): it spawns no successor (`addChildren` is empty / ore-type only).
        // A completed end piece therefore starts one block past its predecessor's
        // far face at the predecessor's exit band (a stair's exit is +4), and no
        // later segment is its successor. Neither kind exists yet, so this fails
        // by construction before they are implemented.
        let is_run = |piece: &PieceSpec| {
            matches!(
                piece.kind.name(),
                "branch"
                    | "stairs"
                    | "turn"
                    | "intersection4"
                    | "intersection5"
                    | "ore_deposit"
                    | "zombie_room"
            )
        };
        let mut ore_found = 0;
        let mut zombie_found = 0;
        let mut complete = 0;
        for seed in 0..2000 {
            let assembly = assemble_with(seed);
            let mut run_total = 0;
            for piece in &assembly.pieces {
                if is_run(piece) {
                    if run_head_corridor(piece, &assembly).is_some() {
                        // A head starts a new run: slice 17's per-position
                        // sweeps can start several runs off one segment,
                        // each with its own 9-segment total.
                        run_total = 1;
                    } else {
                        run_total += 1;
                    }
                    assert!(
                        run_total <= MAX_BRANCH_SEGMENTS,
                        "seed {seed}: run exceeds the 9-segment bound: {}",
                        assembly.summary()
                    );
                } else {
                    run_total = 0;
                }
            }
            let mut earlier: Vec<&PieceSpec> = Vec::new();
            for (index, piece) in assembly.pieces.iter().enumerate() {
                let name = piece.kind.name();
                if !is_run(piece) {
                    earlier.clear();
                    continue;
                }
                if run_head_corridor(piece, &assembly).is_some() {
                    // A head starts a new run (slice 17); predecessors are
                    // searched within the piece's own run only.
                    earlier.clear();
                }
                if matches!(name, "ore_deposit" | "zombie_room") {
                    let want = if name == "ore_deposit" {
                        [5, 5, 4]
                    } else {
                        [7, 5, 7]
                    };
                    assert_eq!(piece.dims(), want, "seed {seed}: {name} dims");
                    let has_predecessor = earlier.iter().any(|prev| is_successor_of(piece, prev));
                    let has_successor = assembly.pieces[index + 1..]
                        .iter()
                        .filter(|next| is_run(next))
                        .any(|next| is_successor_of(next, piece));
                    if has_predecessor && !has_successor {
                        complete += 1;
                        if name == "ore_deposit" {
                            ore_found += 1;
                        } else {
                            zombie_found += 1;
                        }
                    }
                }
                earlier.push(piece);
            }
        }
        assert!(
            complete > 0 && ore_found > 0 && zombie_found > 0,
            "no seed in 0..2000 ended a run in an end piece contiguous at its band \
             within the 9-total (complete {complete}, ore {ore_found}, zombie {zombie_found})"
        );
    }

    #[test]
    fn a_seed_sweep_finds_a_side_room_dungeon_spawned_below_a_workstation_room() {
        // Upstream: a workstation room rolls `workstationDungeonSpawnRate`
        // (0.25) in `SideRoom.addChildren:73-96` and, on the roll, spawns a
        // 9x4x9 dungeon (`SideRoomDungeon.java:26-30`) four blocks below the
        // room (`minY - 4`) through `generateAndAddSideRoomDungeonPiece`
        // (`BetterMineshaftGenerator.java:122-134`); the room then carries
        // `hasDownstairs`. The dungeon box is upstream's anchor geometry:
        // north/south hang at `room.minX + 6` secondary with the 9-long main
        // axis running from the room's near face away; east/west mirror it.
        // No dungeon kind exists yet, so this fails by construction.
        let mut complete = 0;
        for seed in 0..5000 {
            let assembly = assemble_with(seed);
            for piece in &assembly.pieces {
                if piece.kind.name() != "side_room_dungeon" {
                    continue;
                }
                assert_eq!(piece.dims(), [9, 4, 9], "seed {seed}: dungeon dims");
                assert!(
                    piece.bounds.min[1] >= -64 && piece.bounds.max[1] < 320,
                    "seed {seed}: dungeon out of generation bounds {}",
                    assembly.summary()
                );
                let parent = assembly.pieces.iter().find(|room| {
                    room.kind.name() == "room" && {
                        let r = &room.bounds;
                        let want = match room.facing {
                            Facing::North => Box3::new(
                                [r.min[0] + 2, r.min[1] - 4, r.max[2] - 8],
                                [r.min[0] + 10, r.min[1] - 1, r.max[2]],
                            ),
                            Facing::South => Box3::new(
                                [r.min[0] + 2, r.min[1] - 4, r.min[2]],
                                [r.min[0] + 10, r.min[1] - 1, r.min[2] + 8],
                            ),
                            Facing::West => Box3::new(
                                [r.max[0] - 8, r.min[1] - 4, r.min[2] + 2],
                                [r.max[0], r.min[1] - 1, r.min[2] + 10],
                            ),
                            Facing::East => Box3::new(
                                [r.min[0], r.min[1] - 4, r.min[2] + 2],
                                [r.min[0] + 8, r.min[1] - 1, r.min[2] + 10],
                            ),
                        };
                        want == piece.bounds
                    }
                });
                let parent = parent.unwrap_or_else(|| {
                    panic!(
                        "seed {seed}: dungeon {:?} has no room four above it",
                        piece.bounds
                    )
                });
                assert_eq!(
                    side_room_dungeon_box(&parent.bounds, parent.facing),
                    piece.bounds,
                    "seed {seed}: dungeon box is the room's minY-4 geometry"
                );
                assert!(
                    parent.downstairs,
                    "seed {seed}: the room above a dungeon carries hasDownstairs"
                );
                complete += 1;
            }
        }
        assert!(
            complete > 0,
            "no seed in 0..5000 spawned a side-room dungeon below a workstation room \
             at minY-4 (found {complete})"
        );
    }

    #[test]
    fn the_turn_corner_rail_joins_the_entry_arm_to_the_exit_arm() {
        // All eight turn combinations: the corner shape names the entry arm (opposite
        // the incoming facing) and the exit arm. A shape copied from one facing would
        // fail the other seven.
        use Facing::{East, North, South, West};
        for (direction, incoming, exit, shape) in [
            (TurnDirection::Left, North, West, "south_west"),
            (TurnDirection::Right, North, East, "south_east"),
            (TurnDirection::Left, South, East, "north_east"),
            (TurnDirection::Right, South, West, "north_west"),
            (TurnDirection::Left, East, North, "north_west"),
            (TurnDirection::Right, East, South, "south_west"),
            (TurnDirection::Left, West, South, "south_east"),
            (TurnDirection::Right, West, North, "north_east"),
        ] {
            assert_eq!(direction.exit_facing(incoming), exit, "{direction:?}");
            assert_eq!(
                turn_corner_shape(incoming, exit),
                shape,
                "{incoming:?} -> {exit:?}"
            );
        }
        for direction in [TurnDirection::Left, TurnDirection::Right] {
            assert_eq!(TurnDirection::from_name(direction.name()), Some(direction));
        }
        assert_eq!(PieceKind::from_name("turn"), Some(PieceKind::Turn));
    }

    #[test]
    fn the_ore_type_roll_uses_the_cumulative_config_thresholds() {
        // `ConfigModule.Ores` defaults (cobble 50, coal 20, iron 9, redstone 7,
        // gold 7, lapis 3, emerald 3, diamond 1) stacked in `OreType` order
        // (`OreDeposit.java:26-33`): thresholds 50/70/79/86/93/96/99/100. A roll
        // at a threshold falls to the next type.
        for (roll, want) in [
            (0, OreType::Cobble),
            (49, OreType::Cobble),
            (50, OreType::Coal),
            (69, OreType::Coal),
            (70, OreType::Iron),
            (78, OreType::Iron),
            (79, OreType::Redstone),
            (85, OreType::Redstone),
            (86, OreType::Gold),
            (92, OreType::Gold),
            (93, OreType::Lapis),
            (95, OreType::Lapis),
            (96, OreType::Emerald),
            (98, OreType::Emerald),
            (99, OreType::Diamond),
            (100, OreType::Cobble),
        ] {
            assert_eq!(OreType::from_roll(roll), want, "roll {roll}");
        }
        for ore in OreType::ALL {
            assert_eq!(OreType::from_value(ore.value()), Some(ore), "{ore:?}");
        }
        assert_eq!(OreType::from_value(8), None);
        assert_eq!(OreType::from_value(-1), None);
        assert_eq!(OreType::Cobble.block_id(), "minecraft:cobblestone");
        assert_eq!(OreType::Diamond.block_id(), "minecraft:diamond_ore");
        assert_eq!(PieceKind::OreDeposit.name(), "ore_deposit");
        assert_eq!(PieceKind::ZombieVillagerRoom.name(), "zombie_room");
        assert_eq!(
            PieceKind::from_name("ore_deposit"),
            Some(PieceKind::OreDeposit)
        );
        assert_eq!(
            PieceKind::from_name("zombie_room"),
            Some(PieceKind::ZombieVillagerRoom)
        );
    }

    #[test]
    fn the_stair_rails_rise_into_the_branch_on_every_facing() {
        // The stair's floor climbs with the run (`SmallTunnelStairs.postProcess`: the floor at
        // local z is local y = z), so its rails must rise the same way. Upstream sets
        // ASCENDING_NORTH on every step (`:100-105`) whatever the piece's direction, which is the
        // right slope for one facing of four; the port's shape follows the piece, and the last
        // step is flat along the run.
        for facing in [Facing::South, Facing::West, Facing::North, Facing::East] {
            for _step in 0..STAIRS_DIMS[2] - 1 {
                assert_eq!(
                    stair_rail_shape(facing, false),
                    format!("ascending_{}", facing.name()),
                    "facing {}",
                    facing.name()
                );
            }
            let flat = if facing.axis() == 2 {
                "north_south"
            } else {
                "east_west"
            };
            assert_eq!(stair_rail_shape(facing, true), flat);
        }
        assert_ne!(
            stair_rail_shape(Facing::South, false),
            "ascending_north",
            "a south-running stair rises toward the south"
        );
    }

    #[test]
    fn vanilla_random_is_never_negative_and_stays_inside_its_bounds() {
        // Vanilla's `next(bits)` is `(int)(seed >>> (64 - bits))` — an UNSIGNED shift. A signed one
        // returns a negative value for every seed with the top bit set, which makes `nextInt(100)`
        // a negative roll (the corridor chain stops at two segments) and `nextFloat()` negative (a
        // branch on most segments). Both are wrong, and the readout is built on this source.
        let mut random = VanillaRandom::new(0);
        random.set_large_feature_seed(12_345, -7, 11);
        let mut rolls = [0_usize; 4];
        for _ in 0..400 {
            let value = random.next_i32(100);
            assert!((0..100).contains(&value), "nextInt(100) returned {value}");
            let roll = random.next_f32();
            assert!((0.0..1.0).contains(&roll), "nextFloat returned {roll}");
            rolls[random.next_i32(4) as usize] += 1;
        }
        assert!(
            rolls.iter().all(|count| *count > 40),
            "every facing is drawn: {rolls:?}"
        );
    }

    #[test]
    fn a_saved_box_span_is_checked_before_it_is_iterated() {
        assert_eq!(
            Box3::new([0, 0, 0], [8, 7, 23]).span_checked(),
            Some([9, 8, 24])
        );
        assert!(
            Box3::new([0, 0, 0], [8, 7, 23]).is_plausible(),
            "the corridor's own box"
        );
        assert_eq!(
            Box3::new([1, 0, 0], [0, 0, 0]).span_checked(),
            None,
            "an inverted axis"
        );
        assert_eq!(
            Box3::new([0, 0, 0], [i32::MAX, 0, 0]).span_checked(),
            None,
            "a span that does not fit an i32"
        );
        assert!(
            !Box3::new([0, 0, 0], [1_000_000, 0, 0]).is_plausible(),
            "an attacker-sized axis"
        );
    }

    /// A ring over flat 64 terrain with one column dropped to 40 at `distance` along
    /// `dir` — a cliff face the tunnel choice should find (the tunnel floor over a
    /// surface of 64 is `shaft_ceiling(64) - 4 = 58`, and 40 is well below it).
    fn ring_with_cliff(dir: Facing, distance: i32) -> SurfaceRing {
        let mut ring = SurfaceRing::flat(64);
        let direction = SURFACE_TUNNEL_DIRECTIONS
            .into_iter()
            .position(|candidate| candidate == dir)
            .expect("the direction is in the ring order");
        ring.rays[direction][(distance - 2) as usize] = 40;
        ring
    }

    #[test]
    fn a_seed_sweep_with_a_stubbed_ring_finds_a_tunnel_leaving_the_shaft_along_the_chosen_direction()
     {
        // The brief's assertion shape: sweep seeds over `assemble` with a stubbed
        // height ring (the cliff direction and distance cycle with the seed) and
        // demand a tunnel segment leaving the shaft along the chosen direction,
        // contiguous with the entrance box, in the shaft's top four layers.
        let mut found = 0_usize;
        for seed in 0..40_i64 {
            let dir = SURFACE_TUNNEL_DIRECTIONS[(seed as usize) % 4];
            let distance = 5 + (seed % 9) as i32;
            let mut random = VanillaRandom::new(0);
            random.set_large_feature_seed(seed, 0, 0);
            let facing = random.facing();
            let request = LayoutRequest {
                surface_ring: ring_with_cliff(dir, distance),
                facing,
                ..request(facing)
            };
            let assembly = assemble(&mut random, &request);
            let Some(tunnel) = assembly
                .pieces
                .iter()
                .find(|piece| piece.kind == PieceKind::SurfaceTunnel)
            else {
                continue;
            };
            found += 1;
            let entrance = &assembly.pieces[0];
            assert_eq!(entrance.kind, PieceKind::Entrance);
            assert_eq!(
                entrance.tunnel,
                Some(dir),
                "seed {seed}: the entrance must name the way out it carves"
            );
            assert_eq!(tunnel.facing, dir, "seed {seed}");
            let axis = dir.axis();
            let step = dir.step();
            // Contiguous with the entrance box: one block past its face along the
            // tunnel axis, centred on the shaft along the other axis.
            let (near_face, far_face) = if step[axis] > 0 {
                (tunnel.bounds.min[axis], tunnel.bounds.max[axis])
            } else {
                (tunnel.bounds.max[axis], tunnel.bounds.min[axis])
            };
            let entrance_face = if step[axis] > 0 {
                entrance.bounds.max[axis]
            } else {
                entrance.bounds.min[axis]
            };
            assert_eq!(
                near_face,
                entrance_face + step[axis],
                "seed {seed}: the tunnel starts one past the shaft wall"
            );
            assert_eq!(
                (far_face - assembly.start[axis]) * step[axis],
                distance,
                "seed {seed}: the tunnel ends at the sampled drop-off column"
            );
            let secondary = if axis == 0 { 2 } else { 0 };
            assert_eq!(
                tunnel.bounds.min[secondary], entrance.bounds.min[secondary],
                "seed {seed}: the tunnel is centred on the shaft"
            );
            assert_eq!(
                tunnel.bounds.max[secondary], entrance.bounds.max[secondary],
                "seed {seed}: the tunnel is the shaft's width"
            );
            // The tunnel floor is the shaft ceiling's fourth layer down
            // (`determineDirection:327,352`): surface 64 -> ceiling 62 -> floor 58.
            assert_eq!(tunnel.bounds.min[1], 58, "seed {seed}");
            assert_eq!(tunnel.bounds.max[1], 62, "seed {seed}");
            check_boxes(&assembly);
        }
        assert_eq!(
            found, 40,
            "no seed in 0..40 with a stubbed ring placed a surface tunnel leaving \
             the shaft along the chosen direction (found {found})"
        );
    }

    #[test]
    fn the_tunnel_choice_walks_tier_by_tier_in_upstream_direction_order() {
        // Tier beats direction order: a west cliff in the first radius is found
        // before a north cliff in the second, even though north is checked first
        // within a tier (`determineDirection:338-340`).
        let mut ring = ring_with_cliff(Facing::West, 5);
        let north = SURFACE_TUNNEL_DIRECTIONS
            .into_iter()
            .position(|candidate| candidate == Facing::North)
            .expect("north is in the ring order");
        ring.rays[north][10] = 40;
        assert_eq!(
            determine_surface_tunnel(64, 320, &ring),
            Some(TunnelChoice {
                facing: Facing::West,
                length: 3
            })
        );
        // Within a tier, direction order wins: north's whole radius is checked
        // before west's, so a north cliff at distance 9 beats a west cliff at 3.
        let mut ring = ring_with_cliff(Facing::West, 3);
        ring.rays[north][7] = 40;
        assert_eq!(
            determine_surface_tunnel(64, 320, &ring),
            Some(TunnelChoice {
                facing: Facing::North,
                length: 7
            })
        );
    }

    #[test]
    fn the_tunnel_choice_refuses_a_low_or_unresolved_surface_and_ignores_void_samples() {
        // Below the sea-level guard (`:324`) no tunnel is chosen, however deep the
        // neighbouring drop.
        let ring = ring_with_cliff(Facing::East, 6);
        assert_eq!(determine_surface_tunnel(59, 320, &ring), None);
        // The untouched sentinel (every shaft sample void) refuses too.
        assert_eq!(determine_surface_tunnel(319, 320, &ring), None);
        // Flat terrain never reaches the tunnel floor.
        assert_eq!(
            determine_surface_tunnel(64, 320, &SurfaceRing::flat(64)),
            None
        );
        // A void sample (1, `SurfaceHelper`'s not-found return) is not a drop-off,
        // and neither is a column one block above the tunnel floor (59 > 58).
        let north = SURFACE_TUNNEL_DIRECTIONS
            .into_iter()
            .position(|candidate| candidate == Facing::North)
            .expect("north is in the ring order");
        let mut ring = SurfaceRing::flat(64);
        ring.rays[north][1] = 1;
        ring.rays[north][3] = 59;
        ring.rays[north][4] = 58;
        assert_eq!(
            determine_surface_tunnel(64, 320, &ring),
            Some(TunnelChoice {
                facing: Facing::North,
                length: 4
            }),
            "the first real drop to the tunnel floor wins"
        );
    }
}
