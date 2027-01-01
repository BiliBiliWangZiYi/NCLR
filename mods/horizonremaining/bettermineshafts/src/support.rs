//! The glue: the structure type, its saved-piece loader, the config reader and the command.
//!
//! Every decision is [`crate::runtime`]'s; this file only hands values to the SDK and asks the
//! contexts it is given. The config reader is deliberately tolerant: the carried structure JSON's
//! `config` arrives as NBT (numbers may be int, long, float or double; ids are `id` in the 26.3
//! shape and `Name` in the 1.21.1 one), and a field the reader cannot see keeps the oak default
//! rather than failing the whole structure.

use std::sync::Arc;

use mod_api::{
    self, BlockMetadata, Command, Compound, Flow, FoundStructure, GenerationContext, HeightmapType,
    Registrar, RunModCommandEvent, ServerHost, StructureError, StructurePiece, StructureRandom,
    StructureType, Tag, Text,
};

use crate::pieces::{self, Piece};
use crate::runtime::{
    self, BlockRef, Config, DecorationChances, LayoutRequest, LegVariant, Palette, Randomizer,
    Roll, SurfaceRing, Weighted,
};

/// The mod id, which is also its resource namespace.
pub const MOD_ID: &str = runtime::MOD_ID;

/// The registered config's file name, relative to the game's `config/`
/// folder (or a world's `serverconfig/`, where that copy was read): the
/// pin's `<mod id>-server.toml` for this mod's `ConfigKind::Server` file.
pub const CONFIG_FILE: &str = "bettermineshafts-server.toml";

/// The settings in force: parsed from the loaded config by the
/// `config_loading`/`config_reloading` hooks in `lib.rs`, read at
/// generation time by `find_generation_point`. A static because the
/// registered structure type is a unit struct the game owns, not the
/// `Hooks` value; a `Mutex` because generation runs on worker threads.
static SETTINGS: std::sync::Mutex<Config> = std::sync::Mutex::new(Config::DEFAULT);

/// The settings in force right now.
pub fn current_config() -> Config {
    *SETTINGS.lock().expect("the settings slot is not poisoned")
}

/// Store the settings parsed from a loaded config file's text.
pub fn load_config(text: &str) {
    *SETTINGS.lock().expect("the settings slot is not poisoned") = Config::parse(text);
}

/// A server config unloaded (its world stopped): back to the jar defaults
/// until the next world's config loads.
pub fn unload_config() {
    *SETTINGS.lock().expect("the settings slot is not poisoned") = Config::DEFAULT;
}

/// The default text registered for the config file: `ConfigModule`'s keys
/// at the jar defaults.
pub fn config_default_text() -> String {
    Config::DEFAULT.format()
}

/// The type the jar's data-pack structures name: `"type": "bettermineshafts:mineshaft"`.
pub struct MineshaftType;

impl StructureType for MineshaftType {
    /// `BetterMineshaftStructure.findGenerationPoint` with `generatePieces`: one height draw (the
    /// upstream class draws it twice — see `runtime`'s note), then the entrance, the corridor chain
    /// and what hangs off it.
    fn find_generation_point(&self, ctx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = ctx.chunk();
        let chunk_xz = [chunk.x, chunk.z];
        let origin = runtime::chunk_origin(chunk_xz);
        let seed = ctx.seed();
        let (world_min_y, world_max_y) = (ctx.min_y(), ctx.max_y());

        // The settings in force: the world's server config, loaded before
        // this world opened (`config_loading`, `lib.rs`).
        let config = current_config();
        // Upstream's first draw, then the floor inside the config's range
        // (`minY..=maxY`, defaults `-55..=30`); an inverted range generates
        // nothing instead of drawing against a non-positive bound.
        ctx.random().next_double();
        let range = config.max_y - config.min_y + 1;
        if range <= 0 {
            return None;
        }
        let drawn = ctx.random().next_int_bound(range) + config.min_y;
        // The shaft's surface is the lowest sample over its 5×5
        // (`VerticalEntrance.determineDirection:304-321`), and the ring around it is
        // what the surface-tunnel choice reads — both from the generation heightmap,
        // the pin's `GenerationContext::base_height`
        // (`structure_type.rs:267`).
        let surface = shaft_surface_height(ctx, origin, world_max_y);
        let surface_ring = sample_surface_ring(ctx, origin);

        // The direction comes from the same chunk-seeded LCG upstream uses.
        let mut direction = runtime::VanillaRandom::new(0);
        direction.set_large_feature_seed(seed, chunk.x, chunk.z);
        let facing = direction.facing();

        let palette = palette_from(&ctx.config());
        let blocks = Arc::new(pieces::resolve(ctx.metadata(), &palette).ok()?);
        let request = LayoutRequest {
            chunk: chunk_xz,
            floor_y: drawn,
            surface_y: surface,
            surface_ring,
            facing,
            world_min_y,
            world_max_y,
            budget: runtime::MAX_PIECES,
            leg_variant: palette.leg_variant,
            config,
        };
        let assembly = {
            let mut random = EngineRoll(ctx.random());
            runtime::assemble(&mut random, &request)
        };
        if assembly.pieces.is_empty() {
            return None;
        }
        // What the readout's `last` answers, so a game run can find a rare piece (a stair) exactly.
        record_start(chunk_xz, &assembly);
        let placed: Vec<Arc<dyn StructurePiece>> = assembly
            .pieces
            .iter()
            .map(|spec| {
                Arc::new(Piece::new(
                    spec.clone(),
                    palette.clone(),
                    blocks.clone(),
                    config,
                )) as Arc<dyn StructurePiece>
            })
            .collect();
        Some(FoundStructure {
            position: assembly.start,
            pieces: placed,
        })
    }

    /// `StructurePieceType.load`: a saved piece is rebuilt from its own tag, never regenerated.
    fn load_piece(
        &self,
        metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let (spec, palette) = pieces::piece_from_tag(tag)?;
        let blocks = Arc::new(pieces::resolve(metadata, &palette)?);
        Ok(Arc::new(Piece::new(
            spec,
            palette,
            blocks,
            current_config(),
        )))
    }
}

/// The lowest surface over the shaft's 5×5 footprint, upstream's `minSurfaceHeight`
/// (`VerticalEntrance.determineDirection:304-321`): samples at or below 1 are void
/// columns (`SurfaceHelper`'s not-found return) and are ignored, so a footprint with
/// no real column keeps the sentinel `world_max_y - 1` the tunnel choice refuses.
fn shaft_surface_height(
    ctx: &mut dyn GenerationContext,
    centre: [i32; 3],
    world_max_y: i32,
) -> i32 {
    let mut lowest = world_max_y - 1;
    for dx in -2..=2 {
        for dz in -2..=2 {
            let height = ctx.base_height(
                centre[0] + dx,
                centre[2] + dz,
                HeightmapType::WorldSurfaceWg,
            );
            if height > 1 {
                lowest = lowest.min(height);
            }
        }
    }
    lowest
}

/// The surface ring the tunnel choice reads: for each cardinal direction, the
/// surface height at distances 2..=25 from the shaft centre
/// (`determineDirection:335-358` — three radii of eight, the first sample at the
/// shaft's edge column). Sampled from the generation heightmap; placed blocks do
/// not move it, exactly as upstream's `getSurfaceHeight` reads generated terrain.
fn sample_surface_ring(ctx: &mut dyn GenerationContext, centre: [i32; 3]) -> SurfaceRing {
    let mut rays = [[0; runtime::SURFACE_TUNNEL_RAY_STEPS]; 4];
    for (direction, facing) in runtime::SURFACE_TUNNEL_DIRECTIONS.iter().enumerate() {
        let step = facing.step();
        for (index, ray) in rays[direction].iter_mut().enumerate() {
            let distance = index as i32 + 2;
            *ray = ctx.base_height(
                centre[0] + step[0] * distance,
                centre[2] + step[2] * distance,
                HeightmapType::WorldSurfaceWg,
            );
        }
    }
    SurfaceRing { rays }
}

/// The game's piece random as the layout's [`Roll`].
struct EngineRoll<'a>(&'a mut dyn StructureRandom);

impl Roll for EngineRoll<'_> {
    fn next_i32(&mut self, bound: i32) -> i32 {
        self.0.next_int_bound(bound)
    }

    fn next_f32(&mut self) -> f32 {
        self.0.next_float()
    }
}

/// The block-key table the registrar filled at startup: every name this port can place.
static KEYS: std::sync::OnceLock<std::collections::BTreeMap<&'static str, mod_api::BlockKey>> =
    std::sync::OnceLock::new();

/// Every block the port may place: the fixed set the piece writers name, plus every block id the
/// thirteen carried structure configs name (all palettes, so a variant's own palette resolves).
/// A test beside this table reads the carried files and fails if one names a block it lacks.
pub const REQUESTED_BLOCKS: [&str; 98] = [
    "minecraft:acacia_fence",
    "minecraft:acacia_planks",
    "minecraft:acacia_slab",
    "minecraft:acacia_trapdoor",
    "minecraft:air",
    "minecraft:anvil",
    "minecraft:barrel",
    "minecraft:black_bed",
    "minecraft:blast_furnace",
    "minecraft:blue_ice",
    "minecraft:brown_mushroom_block",
    "minecraft:brown_terracotta",
    "minecraft:cave_air",
    "minecraft:chest",
    "minecraft:chiseled_red_sandstone",
    "minecraft:chiseled_sandstone",
    "minecraft:chiseled_stone_bricks",
    "minecraft:coal_ore",
    "minecraft:cobblestone",
    "minecraft:cobblestone_slab",
    "minecraft:cobblestone_stairs",
    "minecraft:cobblestone_wall",
    "minecraft:cobweb",
    "minecraft:cracked_stone_bricks",
    "minecraft:crafting_table",
    "minecraft:cut_red_sandstone",
    "minecraft:cut_sandstone",
    "minecraft:dark_oak_fence",
    "minecraft:dark_oak_planks",
    "minecraft:dark_oak_slab",
    "minecraft:dark_oak_trapdoor",
    "minecraft:diamond_ore",
    "minecraft:emerald_ore",
    "minecraft:furnace",
    "minecraft:gold_ore",
    "minecraft:gravel",
    "minecraft:iron_bars",
    "minecraft:iron_door",
    "minecraft:iron_ore",
    "minecraft:jungle_fence",
    "minecraft:jungle_planks",
    "minecraft:jungle_slab",
    "minecraft:jungle_trapdoor",
    "minecraft:ladder",
    "minecraft:lantern",
    "minecraft:lapis_ore",
    "minecraft:moss_block",
    "minecraft:mossy_cobblestone",
    "minecraft:mossy_cobblestone_slab",
    "minecraft:mossy_cobblestone_wall",
    "minecraft:mossy_stone_bricks",
    "minecraft:mushroom_stem",
    "minecraft:mycelium",
    "minecraft:oak_fence",
    "minecraft:oak_log",
    "minecraft:oak_planks",
    "minecraft:oak_slab",
    "minecraft:oak_trapdoor",
    "minecraft:orange_terracotta",
    "minecraft:packed_ice",
    "minecraft:powered_rail",
    "minecraft:rail",
    "minecraft:red_mushroom_block",
    "minecraft:red_sand",
    "minecraft:red_sandstone",
    "minecraft:red_sandstone_slab",
    "minecraft:red_sandstone_wall",
    "minecraft:redstone_ore",
    "minecraft:redstone_torch",
    "minecraft:sand",
    "minecraft:sandstone",
    "minecraft:sandstone_slab",
    "minecraft:sandstone_wall",
    "minecraft:smithing_table",
    "minecraft:smooth_red_sandstone",
    "minecraft:smooth_sandstone",
    "minecraft:snow_block",
    "minecraft:spawner",
    "minecraft:spruce_fence",
    "minecraft:spruce_leaves",
    "minecraft:spruce_planks",
    "minecraft:spruce_slab",
    "minecraft:spruce_trapdoor",
    "minecraft:stone",
    "minecraft:stone_brick_slab",
    "minecraft:stone_brick_wall",
    "minecraft:stone_bricks",
    "minecraft:stone_button",
    "minecraft:stone_slab",
    "minecraft:stripped_acacia_log",
    "minecraft:stripped_dark_oak_log",
    "minecraft:stripped_jungle_log",
    "minecraft:stripped_oak_log",
    "minecraft:stripped_spruce_log",
    "minecraft:vine",
    "minecraft:wall_torch",
    "minecraft:white_terracotta",
    "minecraft:yellow_terracotta",
];

/// The key the registrar gave a requested name, for the pieces' writers.
pub fn key_for(name: &str) -> Option<mod_api::BlockKey> {
    KEYS.get()?.get(name).copied()
}

/// Register the type once, at startup: request the palette's block keys first, then the structure
/// type that will place them.
pub fn register(r: &mut dyn Registrar) {
    let mut keys = std::collections::BTreeMap::new();
    for name in REQUESTED_BLOCKS {
        keys.insert(name, r.block_key(name));
    }
    let _ = KEYS.set(keys);
    r.register_structure_type("mineshaft", MineshaftType);
}

/// How many starts the readout remembers. Worldgen keeps generating around a placement, so the
/// record is a bounded ring keyed by chunk: `/bettermineshafts last <x> <z>` answers for the chunk
/// the caller placed at, not for whatever generated last.
const LAST_STARTS_KEPT: usize = 256;

static LAST_STARTS: std::sync::Mutex<std::collections::VecDeque<([i32; 2], runtime::Assembly)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// Remember the assembly a start produced (called once per start, from the worldgen worker).
pub fn record_start(chunk: [i32; 2], assembly: &runtime::Assembly) {
    let mut starts = LAST_STARTS
        .lock()
        .expect("bettermineshafts: the last-start record's lock is poisoned");
    starts.push_back((chunk, assembly.clone()));
    while starts.len() > LAST_STARTS_KEPT {
        starts.pop_front();
    }
}

/// `/bettermineshafts last [chunkX chunkZ]`: a start's chunk, position, piece counts and every
/// stair's box — the newest one, or the one at the chunk asked for.
pub fn last_lines(chunk: Option<[i32; 2]>) -> Vec<String> {
    let starts = LAST_STARTS
        .lock()
        .expect("bettermineshafts: the last-start record's lock is poisoned");
    let found = match chunk {
        Some(chunk) => starts.iter().rev().find(|(at, _)| *at == chunk),
        None => starts.back(),
    };
    let Some((chunk, assembly)) = found else {
        return match chunk {
            Some(chunk) => vec![format!(
                "{}: no start recorded at chunk {},{}",
                runtime::MOD_ID,
                chunk[0],
                chunk[1]
            )],
            None => vec![format!("{}: no start generated yet", runtime::MOD_ID)],
        };
    };
    lines_for_start(chunk, assembly)
}

/// One start's readout lines: the summary, every branch/stair box in chain order and every
/// corridor's leg line. Pure, so the shapes the game leg parses are pinned by a unit test.
fn lines_for_start(chunk: &[i32; 2], assembly: &runtime::Assembly) -> Vec<String> {
    let mut lines = vec![format!(
        "{}: last start chunk {},{} at [{}, {}, {}] -> {}",
        runtime::MOD_ID,
        chunk[0],
        chunk[1],
        assembly.start[0],
        assembly.start[1],
        assembly.start[2],
        assembly.summary(),
    )];
    // The settings this start was generated with, so a reader can parse the
    // configured effect (branch counts under a re-rated sweep) against the
    // file that was in force at generation time.
    lines.push(format!(
        "{}: {}",
        runtime::MOD_ID,
        assembly.config.readout()
    ));
    // Every branch-corridor piece, in assembly order beside the stairs it is chained with:
    // a run reads top to bottom, each box starting where the previous segment ended.
    for (index, piece) in assembly.pieces.iter().enumerate() {
        let word = match piece.kind {
            runtime::PieceKind::Stairs => "stair",
            runtime::PieceKind::Branch => "branch",
            runtime::PieceKind::Turn => "turn",
            runtime::PieceKind::Intersection4 => "intersection",
            runtime::PieceKind::Intersection5 => "intersection5",
            runtime::PieceKind::OreDeposit => "ore_deposit",
            runtime::PieceKind::ZombieVillagerRoom => "zombie_room",
            runtime::PieceKind::SideRoomDungeon => "dungeon",
            runtime::PieceKind::SurfaceTunnel => "tunnel",
            _ => continue,
        };
        let min = piece.bounds.min;
        let max = piece.bounds.max;
        // A turn line also names the way it leaves, so a reader can find the
        // post-turn segment's facing without re-deriving the turn table; an
        // ore line names its type, so a reader knows which ore id to scan for.
        let suffix = match piece.kind {
            runtime::PieceKind::OreDeposit => format!(
                " ore {}",
                piece.ore.unwrap_or(runtime::OreType::Cobble).name()
            ),
            _ => match piece.turn {
                Some(direction) => format!(
                    " turn {} exits {}",
                    direction.name(),
                    direction.exit_facing(piece.facing).name()
                ),
                None => String::new(),
            },
        };
        lines.push(format!(
            "{}: {word} {index} box [{}, {}, {}]..[{}, {}, {}] facing {}{suffix}",
            runtime::MOD_ID,
            min[0],
            min[1],
            min[2],
            max[0],
            max[1],
            max[2],
            piece.facing.name(),
        ));
    }
    // The corridor's leg columns: which of the two interior lines this start's palette built its
    // legs on. The in-game leg needs this to assert a leg cell without guessing where the corridor
    // ran, and a player gets the readout of the variant the config actually carried.
    for (index, piece) in assembly.pieces.iter().enumerate() {
        if piece.kind != runtime::PieceKind::Corridor {
            continue;
        }
        let min = piece.bounds.min;
        let max = piece.bounds.max;
        let (low, high) = leg_world_columns(piece);
        lines.push(format!(
            "{}: corridor {index} box [{}, {}, {}]..[{}, {}, {}] facing {} legs {} at [{}, {}]",
            runtime::MOD_ID,
            min[0],
            min[1],
            min[2],
            max[0],
            max[1],
            max[2],
            piece.facing.name(),
            piece.leg_variant.name(),
            low,
            high,
        ));
    }
    lines
}

/// The two world-space secondary-axis coordinates a corridor's legs occupy: the piece's local
/// columns mapped onto the axis the facing does not run along.
fn leg_world_columns(piece: &runtime::PieceSpec) -> (i32, i32) {
    let width = runtime::CORRIDOR_DIMS[0];
    let [first, second] = runtime::corridor_leg_columns(width, piece.leg_variant);
    let secondary_axis = if piece.facing.axis() == 0 { 2 } else { 0 };
    let base = piece.bounds.min[secondary_axis];
    (base + first, base + second)
}

/// The commands, each usage on its own.
pub fn declare_commands(commands: &mut Vec<Command>) {
    for usage in [
        "bettermineshafts",
        "bettermineshafts status",
        "bettermineshafts last",
        "bettermineshafts last [chunk_x:integer] [chunk_z:integer]",
    ] {
        commands.push(Command::new(usage));
    }
}

/// Answer `/bettermineshafts [status|last]` and take it; `Flow::Continue` for another mod's line.
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let path: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    let lines = match path.as_slice() {
        ["bettermineshafts"] | ["bettermineshafts", "status"] => {
            let mut lines = runtime::status_lines();
            lines.push(format!(
                "{}: {}",
                runtime::MOD_ID,
                current_config().readout()
            ));
            lines
        }
        ["bettermineshafts", "last"] => {
            let mut chunk = [0; 2];
            let mut given = 0;
            for argument in &event.command.arguments {
                if let mod_api::CommandArgumentValue::Integer(value) = &argument.value {
                    chunk[given] = *value;
                    given += 1;
                }
            }
            last_lines((given == 2).then_some(chunk))
        }
        _ => return Flow::Continue,
    };
    for line in lines {
        let _ = host.commands().feedback(Text::literal(line));
    }
    Flow::Cancel
}

/// A structure's palette from the NBT its definition carries: every field the config states
/// overrides [`Palette::oak_defaults`], and the rest stays oak.
pub fn palette_from(config: &Tag) -> Palette {
    let root = config.get("config").unwrap_or(config);
    let mut palette = Palette::oak_defaults();
    if let Some(rate) = number(root, "replacementRate") {
        palette.replacement_rate = rate;
    }
    if let Some(variant) = string(root, "legVariant").and_then(|name| LegVariant::from_name(&name))
    {
        palette.leg_variant = variant;
    }
    if let Some(decorations) = root.get("decorationChances") {
        palette.decorations = DecorationChances {
            vine: number(decorations, "vineChance").unwrap_or(palette.decorations.vine),
            snow: number(decorations, "snowChance").unwrap_or(palette.decorations.snow),
            cactus: number(decorations, "cactusChance").unwrap_or(palette.decorations.cactus),
            dead_bush: number(decorations, "deadBushChance")
                .unwrap_or(palette.decorations.dead_bush),
            mushroom: number(decorations, "mushroomChance").unwrap_or(palette.decorations.mushroom),
            gravel_pile: number(decorations, "gravelPileChance")
                .unwrap_or(palette.decorations.gravel_pile),
            lush: boolean(decorations, "lushDecorations").unwrap_or(palette.decorations.lush),
            dripstone: boolean(decorations, "dripstoneDecorations")
                .unwrap_or(palette.decorations.dripstone),
        };
    }
    if let Some(blocks) = root.get("blockStates") {
        let set = &mut palette.blocks;
        set.main = block(blocks, "mainBlockState").unwrap_or_else(|| set.main.clone());
        set.support = block(blocks, "supportBlockState").unwrap_or_else(|| set.support.clone());
        set.slab = block(blocks, "slabBlockState").unwrap_or_else(|| set.slab.clone());
        set.gravel = block(blocks, "gravelBlockState").unwrap_or_else(|| set.gravel.clone());
        set.stone_wall =
            block(blocks, "stoneWallBlockState").unwrap_or_else(|| set.stone_wall.clone());
        set.stone_slab =
            block(blocks, "stoneSlabBlockState").unwrap_or_else(|| set.stone_slab.clone());
        set.trapdoor = block(blocks, "trapdoorBlockState").unwrap_or_else(|| set.trapdoor.clone());
        set.small_leg =
            block(blocks, "smallLegBlockState").unwrap_or_else(|| set.small_leg.clone());
    }
    if let Some(randomizers) = root.get("blockStateRandomizers") {
        let set = &mut palette.randomizers;
        set.main = randomizer(randomizers, "mainRandomizer").unwrap_or_else(|| set.main.clone());
        set.floor = randomizer(randomizers, "floorRandomizer").unwrap_or_else(|| set.floor.clone());
        set.brick = randomizer(randomizers, "brickRandomizer").unwrap_or_else(|| set.brick.clone());
        set.leg = randomizer(randomizers, "legRandomizer").unwrap_or_else(|| set.leg.clone());
    }
    palette
}

fn string(parent: &Tag, key: &str) -> Option<String> {
    match parent.get(key) {
        Some(Tag::String(value)) => value.to_string().ok(),
        _ => None,
    }
}

fn number(parent: &Tag, key: &str) -> Option<f32> {
    match parent.get(key) {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits) as f32),
        Some(Tag::Int(value)) => Some(*value as f32),
        Some(Tag::Long(value)) => Some(*value as f32),
        _ => None,
    }
}

fn boolean(parent: &Tag, key: &str) -> Option<bool> {
    match parent.get(key) {
        Some(Tag::Byte(value)) => Some(*value != 0),
        _ => None,
    }
}

fn block(parent: &Tag, key: &str) -> Option<BlockRef> {
    block_ref(parent.get(key)?)
}

/// A block state's reference from the shape the carried JSON uses: `{"id": …, "properties": {…}}`,
/// with the 1.21.1 `Name`/`Properties` spelling accepted beside it.
fn block_ref(tag: &Tag) -> Option<BlockRef> {
    let name = string(tag, "id").or_else(|| string(tag, "Name"))?;
    let mut properties = Vec::new();
    if let Some(Tag::Compound(map)) = tag.get("properties").or_else(|| tag.get("Properties")) {
        for (key, value) in map {
            let Tag::String(value) = value else {
                continue;
            };
            let (Ok(key), Ok(value)) = (key.to_string(), value.to_string()) else {
                continue;
            };
            properties.push((key, value));
        }
    }
    Some(BlockRef { name, properties })
}

fn randomizer(parent: &Tag, key: &str) -> Option<Randomizer> {
    let entry = parent.get(key)?;
    let default = block_ref(entry.get("defaultBlockState")?)?;
    let mut entries = Vec::new();
    if let Some(Tag::List(list)) = entry.get("entries") {
        for weighted in list {
            let Some(state) = weighted.get("blockState").and_then(block_ref) else {
                continue;
            };
            entries.push(Weighted {
                state,
                probability: number(weighted, "probability").unwrap_or(0.0),
            });
        }
    }
    Some(Randomizer { default, entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(name: &str) -> Tag {
        Tag::compound([
            ("id", Tag::String(name.into())),
            (
                "properties",
                Tag::compound([("axis", Tag::String("y".into()))]),
            ),
        ])
    }

    fn randomizer_tag(default: &str, entry: &str, probability: f32) -> Tag {
        Tag::compound([
            ("defaultBlockState", state(default)),
            (
                "entries",
                Tag::List(vec![Tag::compound([
                    ("blockState", state(entry)),
                    // A JSON number may arrive as a double, an int or a float: all are read.
                    ("probability", Tag::Double((probability as f64).to_bits())),
                ])]),
            ),
        ])
    }

    fn desert_config() -> Tag {
        Tag::compound([
            (
                "config",
                Tag::compound([
                    ("replacementRate", Tag::Double(0.5_f64.to_bits())),
                    ("legVariant", Tag::String("inner".into())),
                    (
                        "blockStates",
                        Tag::compound([
                            ("mainBlockState", state("minecraft:sandstone")),
                            ("supportBlockState", state("minecraft:oak_fence")),
                        ]),
                    ),
                    (
                        "blockStateRandomizers",
                        Tag::compound([(
                            "mainRandomizer",
                            randomizer_tag(
                                "minecraft:sandstone",
                                "minecraft:chiseled_sandstone",
                                0.25,
                            ),
                        )]),
                    ),
                    (
                        "decorationChances",
                        Tag::compound([
                            ("cactusChance", Tag::Int(1)),
                            ("mushroomChance", Tag::Double(0.05_f64.to_bits())),
                            ("lushDecorations", Tag::Byte(1)),
                            ("vineChance", Tag::Float(0.0_f32.to_bits())),
                        ]),
                    ),
                ]),
            ),
            (
                "biomes",
                Tag::String("#bettermineshafts:has_structure/better_mineshaft_desert".into()),
            ),
        ])
    }

    #[test]
    fn the_config_overrides_the_oak_defaults_field_by_field() {
        let palette = palette_from(&desert_config());
        assert_eq!(palette.replacement_rate, 0.5);
        assert_eq!(palette.leg_variant, LegVariant::Inner);
        assert_eq!(palette.blocks.main.name, "minecraft:sandstone");
        assert_eq!(palette.blocks.main.property("axis"), Some("y"));
        assert_eq!(palette.blocks.support.name, "minecraft:oak_fence");
        // A field the config does not state keeps the oak value.
        assert_eq!(palette.blocks.gravel.name, "minecraft:gravel");
        assert_eq!(palette.decorations.cactus, 1.0);
        assert_eq!(palette.decorations.mushroom, 0.05);
        assert!(palette.decorations.lush);
        assert_eq!(palette.decorations.vine, 0.0);
        assert_eq!(palette.randomizers.main.entries.len(), 1);
        assert_eq!(
            palette.randomizers.main.entries[0].state.name,
            "minecraft:chiseled_sandstone"
        );
        assert_eq!(palette.randomizers.main.entries[0].probability, 0.25);
        assert_eq!(
            palette.randomizers.floor.default.name, "minecraft:oak_planks",
            "an unstated randomizer is the oak one"
        );
    }

    #[test]
    fn a_config_with_no_fields_is_the_oak_palette_and_the_root_is_accepted() {
        let bare = Tag::End;
        assert_eq!(palette_from(&bare), Palette::oak_defaults());
        // The config may arrive wrapped or bare; both read the same.
        let bare_config = desert_config()
            .get("config")
            .expect("the fixture nests its config")
            .clone();
        assert_eq!(palette_from(&bare_config), palette_from(&desert_config()));
    }

    #[test]
    fn the_readout_names_each_corridors_leg_line_from_its_own_config() {
        // The readout is what the in-game leg reads to find a leg cell without guessing where the
        // corridor ran, so it must name the variant the config carried, not a fixed default.
        let mut inner = runtime::Assembly::refused(runtime::Refusal::Budget {
            needed: 2,
            budget: 1,
        });
        inner.start = [3, -20, 3];
        inner.pieces = vec![runtime::PieceSpec {
            kind: runtime::PieceKind::Corridor,
            bounds: runtime::Box3::new([3, -20, 3], [11, -13, 26]),
            facing: runtime::Facing::South,
            depth: 0,
            openings: Vec::new(),
            leg_variant: LegVariant::Inner,
            turn: None,
            ore: None,
            downstairs: false,
            tunnel: None,
        }];
        let lines = lines_for_start(&[0, 0], &inner);
        let corridor = lines
            .iter()
            .find(|line| line.contains("corridor 0"))
            .expect("the readout names the corridor");
        assert!(corridor.contains("legs inner"), "{corridor}");
        // A south-running corridor's legs sit on the x axis: local 2 and 6 of a 9-wide box at x 3.
        assert!(corridor.contains("at [5, 9]"), "{corridor}");

        let mut edge = inner.clone();
        edge.pieces[0].leg_variant = LegVariant::Edge;
        let edge_line = lines_for_start(&[0, 0], &edge)
            .into_iter()
            .find(|line| line.contains("corridor 0"))
            .expect("the readout names the corridor");
        assert!(edge_line.contains("legs edge"), "{edge_line}");
        assert!(edge_line.contains("at [4, 10]"), "{edge_line}");
        assert_ne!(
            corridor, &edge_line,
            "the two variants must not print the same leg columns"
        );
    }

    #[test]
    fn the_readout_names_each_turn_and_the_way_it_leaves() {
        // The in-game leg parses this line to find a turn's box and the facing its
        // run continues along, so the line must name both, from the piece itself.
        let mut assembly = runtime::Assembly::refused(runtime::Refusal::Budget {
            needed: 2,
            budget: 1,
        });
        assembly.start = [3, -20, 3];
        assembly.pieces = vec![runtime::PieceSpec {
            kind: runtime::PieceKind::Turn,
            bounds: runtime::Box3::new([3, -20, 3], [7, -16, 7]),
            facing: runtime::Facing::South,
            depth: 0,
            openings: Vec::new(),
            leg_variant: LegVariant::Edge,
            turn: Some(runtime::TurnDirection::Left),
            ore: None,
            downstairs: false,
            tunnel: None,
        }];
        let lines = lines_for_start(&[0, 0], &assembly);
        let turn = lines
            .iter()
            .find(|line| line.contains(": turn 0"))
            .expect("the readout names the turn");
        assert!(
            turn.contains("box [3, -20, 3]..[7, -16, 7] facing south turn left exits east"),
            "{turn}"
        );
        assert_eq!(assembly.count(runtime::PieceKind::Turn), 1);
        assert!(
            assembly.summary().contains("turns 1"),
            "{}",
            assembly.summary()
        );
    }

    #[test]
    fn the_readout_names_each_intersection_and_its_facing() {
        // The in-game leg parses this line to find an intersection's box and
        // the facings its three continuations leave by, so it must name both.
        let mut assembly = runtime::Assembly::refused(runtime::Refusal::Budget {
            needed: 2,
            budget: 1,
        });
        assembly.start = [3, -20, 3];
        assembly.pieces = vec![runtime::PieceSpec {
            kind: runtime::PieceKind::Intersection4,
            bounds: runtime::Box3::new([3, -23, 3], [9, -15, 9]),
            facing: runtime::Facing::South,
            depth: 0,
            openings: Vec::new(),
            leg_variant: LegVariant::Edge,
            turn: None,
            ore: None,
            downstairs: false,
            tunnel: None,
        }];
        let lines = lines_for_start(&[0, 0], &assembly);
        let line = lines
            .iter()
            .find(|line| line.contains(": intersection 0"))
            .expect("the readout names the intersection");
        assert!(
            line.contains("box [3, -23, 3]..[9, -15, 9] facing south"),
            "{line}"
        );
        assert!(
            assembly.summary().contains("intersections 1"),
            "{}",
            assembly.summary()
        );
    }

    #[test]
    fn the_readout_names_each_intersection5_and_its_facing() {
        // The in-game leg parses this line to find an intersection5's box and
        // the facings its four continuations (both sides at minY and minY+5)
        // leave by, so it must name both, under its own word.
        let mut assembly = runtime::Assembly::refused(runtime::Refusal::Budget {
            needed: 2,
            budget: 1,
        });
        assembly.start = [3, -20, 3];
        assembly.pieces = vec![runtime::PieceSpec {
            kind: runtime::PieceKind::Intersection5,
            bounds: runtime::Box3::new([3, -20, 3], [7, -11, 7]),
            facing: runtime::Facing::East,
            depth: 0,
            openings: Vec::new(),
            leg_variant: LegVariant::Edge,
            turn: None,
            ore: None,
            downstairs: false,
            tunnel: None,
        }];
        let lines = lines_for_start(&[0, 0], &assembly);
        let line = lines
            .iter()
            .find(|line| line.contains(": intersection5 0"))
            .expect("the readout names the intersection5");
        assert!(
            line.contains("box [3, -20, 3]..[7, -11, 7] facing east"),
            "{line}"
        );
        assert!(
            assembly.summary().contains("intersections5 1"),
            "{}",
            assembly.summary()
        );
        assert!(
            assembly.summary().contains("intersections 0"),
            "the two intersection kinds are counted separately: {}",
            assembly.summary()
        );
    }

    #[test]
    fn the_readout_names_each_end_piece_and_the_ore_type() {
        // The in-game leg parses these lines to find an end piece's box: an ore
        // line names its type (the ore id to scan for), a zombie-room line
        // names its box (the spawner at its centre).
        let mut assembly = runtime::Assembly::refused(runtime::Refusal::Budget {
            needed: 2,
            budget: 1,
        });
        assembly.start = [3, -20, 3];
        assembly.pieces = vec![
            runtime::PieceSpec {
                kind: runtime::PieceKind::OreDeposit,
                bounds: runtime::Box3::new([3, -20, 3], [7, -16, 6]),
                facing: runtime::Facing::South,
                depth: 0,
                openings: Vec::new(),
                leg_variant: LegVariant::Edge,
                turn: None,
                ore: Some(runtime::OreType::Diamond),
                downstairs: false,
                tunnel: None,
            },
            runtime::PieceSpec {
                kind: runtime::PieceKind::ZombieVillagerRoom,
                bounds: runtime::Box3::new([3, -20, 7], [9, -16, 13]),
                facing: runtime::Facing::South,
                depth: 0,
                openings: Vec::new(),
                leg_variant: LegVariant::Edge,
                turn: None,
                ore: None,
                downstairs: false,
                tunnel: None,
            },
        ];
        let lines = lines_for_start(&[0, 0], &assembly);
        let ore = lines
            .iter()
            .find(|line| line.contains(": ore_deposit 0"))
            .expect("the readout names the ore deposit");
        assert!(
            ore.contains("box [3, -20, 3]..[7, -16, 6] facing south ore diamond"),
            "{ore}"
        );
        let zombie = lines
            .iter()
            .find(|line| line.contains(": zombie_room 1"))
            .expect("the readout names the zombie room");
        assert!(
            zombie.contains("box [3, -20, 7]..[9, -16, 13] facing south"),
            "{zombie}"
        );
        assert!(
            assembly.summary().contains("ore deposits 1"),
            "{}",
            assembly.summary()
        );
        assert!(
            assembly.summary().contains("zombie rooms 1"),
            "{}",
            assembly.summary()
        );
    }

    #[test]
    fn the_readout_names_each_side_room_dungeon() {
        // The in-game leg parses this line to find a dungeon's box (its
        // spawner and loot chests), so it must name the box and facing under
        // its own word, beside the room count in the summary.
        let mut assembly = runtime::Assembly::refused(runtime::Refusal::Budget {
            needed: 2,
            budget: 1,
        });
        assembly.start = [3, -20, 3];
        assembly.pieces = vec![runtime::PieceSpec {
            kind: runtime::PieceKind::SideRoomDungeon,
            bounds: runtime::Box3::new([5, -24, 3], [13, -21, 11]),
            facing: runtime::Facing::South,
            depth: 0,
            openings: Vec::new(),
            leg_variant: LegVariant::Edge,
            turn: None,
            ore: None,
            downstairs: false,
            tunnel: None,
        }];
        let lines = lines_for_start(&[0, 0], &assembly);
        let line = lines
            .iter()
            .find(|line| line.contains(": dungeon 0"))
            .expect("the readout names the dungeon");
        assert!(
            line.contains("box [5, -24, 3]..[13, -21, 11] facing south"),
            "{line}"
        );
        assert!(
            assembly.summary().contains("dungeons 1"),
            "{}",
            assembly.summary()
        );
    }

    #[test]
    fn the_readout_names_each_surface_tunnel() {
        // The in-game leg parses this line to find the tunnel's box (its floor and
        // supports), so it must name the box and facing under its own word, beside
        // the summary's tunnel count.
        let mut assembly = runtime::Assembly::refused(runtime::Refusal::Budget {
            needed: 2,
            budget: 1,
        });
        assembly.start = [3, -20, 3];
        assembly.pieces = vec![
            runtime::PieceSpec {
                kind: runtime::PieceKind::Entrance,
                bounds: runtime::Box3::new([1, -20, 1], [5, 62, 5]),
                facing: runtime::Facing::South,
                depth: -1,
                openings: Vec::new(),
                leg_variant: LegVariant::Edge,
                turn: None,
                ore: None,
                downstairs: false,
                tunnel: Some(runtime::Facing::East),
            },
            runtime::PieceSpec {
                kind: runtime::PieceKind::SurfaceTunnel,
                bounds: runtime::Box3::new([6, 58, 1], [14, 62, 5]),
                facing: runtime::Facing::East,
                depth: -1,
                openings: Vec::new(),
                leg_variant: LegVariant::Edge,
                turn: None,
                ore: None,
                downstairs: false,
                tunnel: None,
            },
        ];
        let lines = lines_for_start(&[0, 0], &assembly);
        let line = lines
            .iter()
            .find(|line| line.contains(": tunnel 1"))
            .expect("the readout names the surface tunnel");
        assert!(
            line.contains("box [6, 58, 1]..[14, 62, 5] facing east"),
            "{line}"
        );
        assert!(
            assembly.summary().contains("tunnels 1"),
            "{}",
            assembly.summary()
        );
    }

    #[test]
    fn the_121_and_263_spellings_of_a_block_state_both_read() {
        let legacy = Tag::compound([
            ("Name", Tag::String("minecraft:oak_log".into())),
            (
                "Properties",
                Tag::compound([("axis", Tag::String("x".into()))]),
            ),
        ]);
        let reference = block_ref(&legacy).expect("the legacy spelling reads");
        assert_eq!(reference.name, "minecraft:oak_log");
        assert_eq!(reference.property("axis"), Some("x"));
    }
}
