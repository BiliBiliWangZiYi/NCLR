//! The four piece kinds, and the glue that writes them into the world.
//!
//! Each piece is the same `StructurePiece` the engine runs for a vanilla structure piece: it answers
//! its bounds, places its blocks into one chunk at a time (`post_process`), and saves its own fields
//! beside the engine's `BB`/`O`/`GD` (`add_additional_save_data`), which [`crate::support`]'s
//! `load_piece` reads back. The layout itself — which pieces, where, and how many — is
//! [`crate::runtime`]'s.
//!
//! The four kinds and what each writes (all from the upstream classes named in each function):
//!
//! | Kind | Box | Writes |
//! |---|---|---|
//! | `Entrance` | 5×(surface−floor−1)×5 | patched+randomized shaft walls, plank floor, carved 3×3 shaft, ladder, stone-brick doorway, four legs |
//! | `Corridor` | 9×8×24 | randomized walls, plank/randomized floor, vaulted carve, fence supports on the covered cells, corridor legs (`edge`/`inner`) with hanging support beams between them, rails, hanging lanterns, gravel piles, vines |
//! | `Branch` | 5×5×8 | the same at small scale, with supports, rails and wall torches off the support stations |
//! | `Stairs` | 5×9×5 | five descending slices, each with its floor and a rail that climbs the passage |
//! | `Turn` | 5×5×5 | the square mid-chain turn: entry and exit openings, deterministic entry/corner/exit rails |
//! | `Intersection4` | 7×9×7 | the layered crossing: a carved plus at two levels, walking sides, a dipping bottom rail run and a top side-to-side rail run |
//! | `Intersection5` | 5×10×5 | the two-floor crossing: a carved lower floor and an upper floor five up, leg-randomizer pillars, a ladder between the floors, and a rail run on each level |
//! | `Room` | 10×5×5 | brick floor/walls/ceiling patch, iron-bar columns, crafting table, the doorway into the corridor |
//! | `SideRoomDungeon` | 9×4×9 | brick-randomized shell, carved interior, downstairs ladder, `cave_spider` spawner block entity, loot chests and cobwebs |
//! | `OreDeposit` | 5×5×4 | a solid cobblestone lump with its ore denser in the centre (the saved `OreType`) |
//! | `ZombieVillagerRoom` | 7×5×7 | stone room: slab/stair ceiling layers, iron door, beds, a `zombie_villager` spawner block entity, loot barrel |
//! | `SurfaceTunnel` | 5×5×choice | the passage out of the shaft's top toward the drop-off the surface ring found: randomized shell, plank floor, carved interior, support stations, cobwebs, vines (no rails, as upstream) |
//!
//! What is deliberately absent is in `notes.md`: minecarts, chests/furnaces and the
//! biome-specific decorations (`addBiomeDecorations` needs a configured-feature registry and a
//! biome, neither of which a `PieceContext` exposes).

use std::sync::Arc;

use mod_api::{
    self, BlockMetadata, BlockState, BoundingBox, Compound, PieceContext, StructureError,
    StructurePiece, Tag,
};

use crate::runtime::{
    self, BlockRef, Box3, Config, Facing, LegVariant, MinecartKind, Opening, OreType, Palette,
    PieceKind, PieceSpec, Randomizer, TurnDirection, Weighted,
};

/// How far a leg reaches down before the port stops looking for ground.
pub const MAX_LEG_DEPTH: i32 = 6;

/// The blocks the port always names itself; the palette's own states come from the config.
const ALWAYS: [(&str, &[(&str, &str)]); 7] = [
    ("minecraft:air", &[]),
    ("minecraft:cobweb", &[]),
    ("minecraft:rail", &[]),
    ("minecraft:powered_rail", &[("powered", "true")]),
    ("minecraft:lantern", &[("hanging", "true")]),
    ("minecraft:iron_bars", &[]),
    ("minecraft:crafting_table", &[]),
];

/// One randomizer with its states resolved for this run.
#[derive(Debug)]
pub struct ResolvedRandomizer {
    default: BlockState,
    entries: Vec<(BlockState, f32)>,
}

impl ResolvedRandomizer {
    /// The state a `nextFloat` draw picks, by cumulative probability, else the default.
    pub fn pick(&self, roll: f32) -> BlockState {
        let mut cumulative = 0.0;
        for (state, probability) in &self.entries {
            cumulative += probability;
            if roll < cumulative {
                return *state;
            }
        }
        self.default
    }
}

/// A palette's states resolved against the running game's block metadata.
#[derive(Debug)]
pub struct Resolved {
    pub main: BlockState,
    pub support: BlockState,
    /// The support block after `generateLegsVariant1`'s adjustment (tall walls / connected
    /// fence / no `up`); the wedge block of variant-1 legs.
    pub support_wedge: BlockState,
    pub slab: BlockState,
    pub gravel: BlockState,
    pub stone_wall: BlockState,
    pub stone_slab: BlockState,
    pub trapdoor: BlockState,
    pub small_leg: BlockState,
    pub main_random: ResolvedRandomizer,
    pub floor_random: ResolvedRandomizer,
    pub brick_random: ResolvedRandomizer,
    pub leg_random: ResolvedRandomizer,
    pub air: BlockState,
    pub cobweb: BlockState,
    pub rail: BlockState,
    pub powered_rail: BlockState,
    pub lantern: BlockState,
    pub iron_bars: BlockState,
    pub crafting_table: BlockState,
    pub ladders: [BlockState; 4],
    pub vines: [BlockState; 4],
    /// The flat rails a stair's last step carries: `[north_south, east_west]`.
    pub flat_rails: [BlockState; 2],
    /// The ascending rail for each [`LADDER_FACINGS`] entry, rising toward that facing's opposite.
    pub ascending_rails: [BlockState; 4],
    /// The powered ascending rail for the same four directions.
    pub powered_ascending_rails: [BlockState; 4],
    /// The curved rails a turn's corner cell carries, in [`CURVED_SHAPES`] order.
    pub curved_rails: [BlockState; 4],
    /// The eight ore-deposit blocks, in [`OreType::value`] order (cobblestone first).
    pub ore_blocks: [BlockState; 8],
    /// The zombie-villager room's fixed vanilla blocks (upstream names
    /// `Blocks.*` directly there, never the palette).
    pub stone: BlockState,
    pub cobblestone: BlockState,
    pub stone_bricks: BlockState,
    pub fixed_stone_slab: BlockState,
    pub stone_slab_top: BlockState,
    pub cobblestone_slab: BlockState,
    pub cobblestone_wall: BlockState,
    pub spawner: BlockState,
    pub redstone_torch: BlockState,
    pub barrel_up: BlockState,
    /// The side-room dungeon's loot chest (upstream's `createChest` block).
    pub chest: BlockState,
    pub stone_button: BlockState,
    pub anvil: BlockState,
    pub smithing_table: BlockState,
    pub blast_furnace: BlockState,
    /// The workstation room's furnaces, in [`LADDER_FACINGS`] order.
    pub furnaces: [BlockState; 4],
    /// The branch wall torches, in [`LADDER_FACINGS`] order (the facing steps
    /// toward the passage centre; see `runtime::branch_torch_cells_for_piece`).
    pub wall_torches: [BlockState; 4],
    /// Top-half cobblestone stairs, in [`LADDER_FACINGS`] order.
    pub cobble_stairs_top: [BlockState; 4],
    /// Top-half inner-corner cobblestone stairs: shape (0 = inner_right,
    /// 1 = inner_left) times four plus the facing index.
    pub cobble_stairs_corners: [BlockState; 8],
    /// Iron-door halves, in [`LADDER_FACINGS`] order.
    pub iron_door_lower: [BlockState; 4],
    pub iron_door_upper: [BlockState; 4],
    /// Black-bed halves, in [`LADDER_FACINGS`] order.
    pub black_bed_foot: [BlockState; 4],
    pub black_bed_head: [BlockState; 4],
}

/// The four curved rail shapes, in the order `Resolved::curved_rails` holds them.
const CURVED_SHAPES: [&str; 4] = ["north_east", "north_west", "south_east", "south_west"];

/// The four ladder states, in [`Facing`] order.
const LADDER_FACINGS: [Facing; 4] = [Facing::South, Facing::West, Facing::North, Facing::East];

impl Resolved {
    pub fn ladder(&self, facing: Facing) -> BlockState {
        self.ladders[facing_index(facing)]
    }

    pub fn vine(&self, facing: Facing) -> BlockState {
        self.vines[facing_index(facing)]
    }

    /// The rail a stair step carries for a piece running into `facing`: the last step is flat along
    /// the run, every other step rises toward the piece's entrance.
    pub fn stair_rail(&self, facing: Facing, last_step: bool) -> BlockState {
        if last_step {
            if facing.axis() == 2 {
                self.flat_rails[0]
            } else {
                self.flat_rails[1]
            }
        } else {
            self.ascending_rails[facing_index(facing)]
        }
    }

    /// The powered rail the first step carries, in the same direction.
    pub fn powered_stair_rail(&self, facing: Facing) -> BlockState {
        self.powered_ascending_rails[facing_index(facing)]
    }

    /// The curved rail a turn's corner carries, joining its entry and exit arms.
    pub fn turn_corner_rail(&self, incoming: Facing, exit: Facing) -> BlockState {
        let shape = runtime::turn_corner_shape(incoming, exit);
        let index = CURVED_SHAPES
            .iter()
            .position(|candidate| *candidate == shape)
            .unwrap_or(0);
        self.curved_rails[index]
    }

    /// A top-half cobblestone stair facing `facing` (the zombie room's second layer).
    pub fn cobble_stair_top(&self, facing: Facing) -> BlockState {
        self.cobble_stairs_top[facing_index(facing)]
    }

    /// A top-half inner-corner cobblestone stair (`inner_right` when
    /// `inner_right`, else `inner_left`).
    pub fn cobble_stair_corner(&self, inner_right: bool, facing: Facing) -> BlockState {
        let shape = usize::from(!inner_right);
        self.cobble_stairs_corners[shape * 4 + facing_index(facing)]
    }

    /// An iron-door half facing `facing`.
    pub fn iron_door(&self, facing: Facing, upper: bool) -> BlockState {
        if upper {
            self.iron_door_upper[facing_index(facing)]
        } else {
            self.iron_door_lower[facing_index(facing)]
        }
    }

    /// A workstation-room furnace facing `facing`.
    pub fn furnace(&self, facing: Facing) -> BlockState {
        self.furnaces[facing_index(facing)]
    }

    /// A branch wall torch facing `facing` (toward the passage centre).
    pub fn wall_torch(&self, facing: Facing) -> BlockState {
        self.wall_torches[facing_index(facing)]
    }

    /// A black-bed half facing `facing` (`head` for the head half).
    pub fn black_bed(&self, facing: Facing, head: bool) -> BlockState {
        if head {
            self.black_bed_head[facing_index(facing)]
        } else {
            self.black_bed_foot[facing_index(facing)]
        }
    }

    /// The flat rail along a run facing `facing`.
    pub fn flat_rail(&self, facing: Facing) -> BlockState {
        if facing.axis() == 2 {
            self.flat_rails[0]
        } else {
            self.flat_rails[1]
        }
    }
}

fn facing_index(facing: Facing) -> usize {
    LADDER_FACINGS
        .iter()
        .position(|candidate| *candidate == facing)
        .unwrap_or(0)
}

/// Resolve a palette against `metadata`; an unknown block or property is a typed error, never a
/// panic.
pub fn resolve(
    metadata: &dyn BlockMetadata,
    palette: &Palette,
) -> Result<Resolved, StructureError> {
    let state = |reference: &BlockRef| resolve_state(metadata, reference);
    let mut always = Vec::new();
    for (name, properties) in ALWAYS {
        always.push(state(&BlockRef::with(name, properties))?);
    }
    let mut ladders = Vec::new();
    let mut vines = Vec::new();
    let mut ascending_rails = Vec::new();
    let mut powered_ascending_rails = Vec::new();
    for facing in LADDER_FACINGS {
        ladders.push(state(&BlockRef::with(
            "minecraft:ladder",
            &[("facing", facing.name())],
        ))?);
        vines.push(state(&BlockRef::with(
            "minecraft:vine",
            &[(facing.name(), "true")],
        ))?);
        let shape = runtime::stair_rail_shape(facing, false);
        ascending_rails.push(state(&BlockRef::with(
            "minecraft:rail",
            &[("shape", shape)],
        ))?);
        powered_ascending_rails.push(state(&BlockRef::with(
            "minecraft:powered_rail",
            &[("powered", "true"), ("shape", shape)],
        ))?);
    }
    let flat_rails = [
        state(&BlockRef::with(
            "minecraft:rail",
            &[("shape", "north_south")],
        ))?,
        state(&BlockRef::with("minecraft:rail", &[("shape", "east_west")]))?,
    ];
    let mut curved_rails = Vec::new();
    for shape in CURVED_SHAPES {
        curved_rails.push(state(&BlockRef::with(
            "minecraft:rail",
            &[("shape", shape)],
        ))?);
    }
    // The end pieces' fixed blocks: ore types in `OreType::value` order, then
    // the zombie room's stairs/doors/beds in every facing they are placed with.
    let mut ore_blocks = Vec::new();
    for ore in OreType::ALL {
        ore_blocks.push(state(&BlockRef::new(ore.block_id()))?);
    }
    let mut furnaces = Vec::new();
    let mut wall_torches = Vec::new();
    let mut cobble_stairs_top = Vec::new();
    let mut iron_door_lower = Vec::new();
    let mut iron_door_upper = Vec::new();
    let mut black_bed_foot = Vec::new();
    let mut black_bed_head = Vec::new();
    for facing in LADDER_FACINGS {
        furnaces.push(state(&BlockRef::with(
            "minecraft:furnace",
            &[("facing", facing.name())],
        ))?);
        wall_torches.push(state(&BlockRef::with(
            "minecraft:wall_torch",
            &[("facing", facing.name())],
        ))?);
        cobble_stairs_top.push(state(&BlockRef::with(
            "minecraft:cobblestone_stairs",
            &[("facing", facing.name()), ("half", "top")],
        ))?);
        iron_door_lower.push(state(&BlockRef::with(
            "minecraft:iron_door",
            &[("facing", facing.name()), ("half", "lower")],
        ))?);
        iron_door_upper.push(state(&BlockRef::with(
            "minecraft:iron_door",
            &[("facing", facing.name()), ("half", "upper")],
        ))?);
        black_bed_foot.push(state(&BlockRef::with(
            "minecraft:black_bed",
            &[("facing", facing.name()), ("part", "foot")],
        ))?);
        black_bed_head.push(state(&BlockRef::with(
            "minecraft:black_bed",
            &[("facing", facing.name()), ("part", "head")],
        ))?);
    }
    let mut cobble_stairs_corners = Vec::new();
    for shape in ["inner_right", "inner_left"] {
        for facing in LADDER_FACINGS {
            cobble_stairs_corners.push(state(&BlockRef::with(
                "minecraft:cobblestone_stairs",
                &[("facing", facing.name()), ("half", "top"), ("shape", shape)],
            ))?);
        }
    }
    let [
        air,
        cobweb,
        rail,
        powered_rail,
        lantern,
        iron_bars,
        crafting_table,
    ] = <[BlockState; 7]>::try_from(always).map_err(|_| {
        StructureError("bettermineshafts: the fixed block table is the wrong length".into())
    })?;
    let support = state(&palette.blocks.support)?;
    let support_wedge = wedge_support(metadata, support);
    Ok(Resolved {
        main: state(&palette.blocks.main)?,
        support,
        support_wedge,
        slab: state(&palette.blocks.slab)?,
        gravel: state(&palette.blocks.gravel)?,
        stone_wall: state(&palette.blocks.stone_wall)?,
        stone_slab: state(&palette.blocks.stone_slab)?,
        trapdoor: state(&palette.blocks.trapdoor)?,
        small_leg: state(&palette.blocks.small_leg)?,
        main_random: resolve_randomizer(metadata, &palette.randomizers.main)?,
        floor_random: resolve_randomizer(metadata, &palette.randomizers.floor)?,
        brick_random: resolve_randomizer(metadata, &palette.randomizers.brick)?,
        leg_random: resolve_randomizer(metadata, &palette.randomizers.leg)?,
        air,
        cobweb,
        rail,
        powered_rail,
        lantern,
        iron_bars,
        crafting_table,
        ladders: <[BlockState; 4]>::try_from(ladders).map_err(|_| {
            StructureError("bettermineshafts: the ladder table is the wrong length".into())
        })?,
        vines: <[BlockState; 4]>::try_from(vines).map_err(|_| {
            StructureError("bettermineshafts: the vine table is the wrong length".into())
        })?,
        flat_rails,
        ascending_rails: <[BlockState; 4]>::try_from(ascending_rails).map_err(|_| {
            StructureError("bettermineshafts: the ascending rail table is the wrong length".into())
        })?,
        powered_ascending_rails: <[BlockState; 4]>::try_from(powered_ascending_rails).map_err(
            |_| {
                StructureError(
                    "bettermineshafts: the powered rail table is the wrong length".into(),
                )
            },
        )?,
        curved_rails: <[BlockState; 4]>::try_from(curved_rails).map_err(|_| {
            StructureError("bettermineshafts: the curved rail table is the wrong length".into())
        })?,
        ore_blocks: <[BlockState; 8]>::try_from(ore_blocks).map_err(|_| {
            StructureError("bettermineshafts: the ore block table is the wrong length".into())
        })?,
        stone: state(&BlockRef::new("minecraft:stone"))?,
        cobblestone: state(&BlockRef::new("minecraft:cobblestone"))?,
        stone_bricks: state(&BlockRef::new("minecraft:stone_bricks"))?,
        fixed_stone_slab: state(&BlockRef::new("minecraft:stone_slab"))?,
        stone_slab_top: state(&BlockRef::with("minecraft:stone_slab", &[("type", "top")]))?,
        cobblestone_slab: state(&BlockRef::new("minecraft:cobblestone_slab"))?,
        cobblestone_wall: state(&BlockRef::new("minecraft:cobblestone_wall"))?,
        spawner: state(&BlockRef::new("minecraft:spawner"))?,
        redstone_torch: state(&BlockRef::new("minecraft:redstone_torch"))?,
        barrel_up: state(&BlockRef::with("minecraft:barrel", &[("facing", "up")]))?,
        chest: state(&BlockRef::new("minecraft:chest"))?,
        stone_button: state(&BlockRef::new("minecraft:stone_button"))?,
        anvil: state(&BlockRef::new("minecraft:anvil"))?,
        smithing_table: state(&BlockRef::new("minecraft:smithing_table"))?,
        blast_furnace: state(&BlockRef::new("minecraft:blast_furnace"))?,
        furnaces: <[BlockState; 4]>::try_from(furnaces).map_err(|_| {
            StructureError("bettermineshafts: the furnace table is the wrong length".into())
        })?,
        wall_torches: <[BlockState; 4]>::try_from(wall_torches).map_err(|_| {
            StructureError("bettermineshafts: the wall-torch table is the wrong length".into())
        })?,
        cobble_stairs_top: <[BlockState; 4]>::try_from(cobble_stairs_top).map_err(|_| {
            StructureError("bettermineshafts: the stair table is the wrong length".into())
        })?,
        cobble_stairs_corners: <[BlockState; 8]>::try_from(cobble_stairs_corners).map_err(
            |_| {
                StructureError(
                    "bettermineshafts: the corner stair table is the wrong length".into(),
                )
            },
        )?,
        iron_door_lower: <[BlockState; 4]>::try_from(iron_door_lower).map_err(|_| {
            StructureError("bettermineshafts: the door table is the wrong length".into())
        })?,
        iron_door_upper: <[BlockState; 4]>::try_from(iron_door_upper).map_err(|_| {
            StructureError("bettermineshafts: the door table is the wrong length".into())
        })?,
        black_bed_foot: <[BlockState; 4]>::try_from(black_bed_foot).map_err(|_| {
            StructureError("bettermineshafts: the bed table is the wrong length".into())
        })?,
        black_bed_head: <[BlockState; 4]>::try_from(black_bed_head).map_err(|_| {
            StructureError("bettermineshafts: the bed table is the wrong length".into())
        })?,
    })
}

fn resolve_state(
    metadata: &dyn BlockMetadata,
    reference: &BlockRef,
) -> Result<BlockState, StructureError> {
    let block = crate::support::key_for(&reference.name).ok_or_else(|| {
        StructureError(format!(
            "bettermineshafts: the palette names block {}, which the mod did not request",
            reference.name
        ))
    })?;
    let constraints: Vec<mod_api::StateConstraint> = reference
        .properties
        .iter()
        .map(|(name, value)| mod_api::StateConstraint::new(name.as_str(), value.as_str()))
        .collect();
    BlockState::of(metadata, block, &constraints).map_err(|error| {
        StructureError(format!(
            "bettermineshafts: {} {:?} is not a state: {error:?}",
            reference.name, reference.properties
        ))
    })
}

/// `BigTunnel.generateLegsVariant1`'s support adjustment (`BigTunnel.java:264-272`): a wall
/// support grows tall north/south walls, a fence support connects north/south, and either
/// drops `up`. Properties the block does not have stay absent, as upstream's `contains`;
/// a refused adjustment keeps the unadjusted state rather than failing the piece.
fn wedge_support(metadata: &dyn BlockMetadata, support: BlockState) -> BlockState {
    let has = |name: &str| support.property(metadata, name).ok().flatten().is_some();
    let mut adjusted = support;
    if has("north_wall") && has("south_wall") {
        adjusted = adjusted
            .with(metadata, "north_wall", "tall")
            .unwrap_or(adjusted);
        adjusted = adjusted
            .with(metadata, "south_wall", "tall")
            .unwrap_or(adjusted);
    } else if has("north") && has("south") {
        adjusted = adjusted.with(metadata, "north", "true").unwrap_or(adjusted);
        adjusted = adjusted.with(metadata, "south", "true").unwrap_or(adjusted);
    }
    if has("up") {
        adjusted = adjusted.with(metadata, "up", "false").unwrap_or(adjusted);
    }
    adjusted
}

fn resolve_randomizer(
    metadata: &dyn BlockMetadata,
    randomizer: &Randomizer,
) -> Result<ResolvedRandomizer, StructureError> {
    let mut entries = Vec::new();
    for entry in &randomizer.entries {
        entries.push((resolve_state(metadata, &entry.state)?, entry.probability));
    }
    Ok(ResolvedRandomizer {
        default: resolve_state(metadata, &randomizer.default)?,
        entries,
    })
}

/// The abandoned-mineshaft loot table every container this mod rolls uses
/// (upstream's `BuiltInLootTables.ABANDONED_MINESHAFT`).
pub const MINESHAFT_LOOT_TABLE: &str = "minecraft:chests/abandoned_mineshaft";

/// A loot container's block-entity payload (`RandomizableContainer`):
/// `{id, LootTable, LootTableSeed}` — the shape the pin's own mineshaft and
/// the zombie-room barrel / dungeon chests already write.
pub fn loot_container_payload(id: &str, seed: i64) -> Compound {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(id.into()));
    nbt.insert("LootTable".into(), Tag::String(MINESHAFT_LOOT_TABLE.into()));
    nbt.insert("LootTableSeed".into(), Tag::Long(seed));
    nbt
}

/// A furnace block entity holding `coal` coal in slot 1 (`SideRoom.java:126-127`):
/// `{id: minecraft:furnace, Items: [{Slot: 1b, id: minecraft:coal, count}]}`,
/// the pin's `encode_items` shape. A zero roll is an empty slot list, exactly
/// upstream's `new ItemStack(Items.COAL, 0)`.
pub fn furnace_payload(coal: i32) -> Compound {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String("minecraft:furnace".into()));
    let items = if coal > 0 {
        let mut item = Compound::new();
        item.insert("Slot".into(), Tag::Byte(1));
        item.insert("id".into(), Tag::String("minecraft:coal".into()));
        item.insert("count".into(), Tag::Int(coal));
        vec![Tag::Compound(item)]
    } else {
        Vec::new()
    };
    nbt.insert("Items".into(), Tag::List(items));
    nbt
}

/// A minecart entity's saved NBT, in the pin's own vanilla-mineshaft shape
/// (`mineshaft.rs:602-640`): `spawn_nbt(id, pos, false, false)` with
/// `HasTicked: 1b` and `Fire: 0s` as the proto chunk saves a fresh cart,
/// `Pos` at the block centre half a block up, and — chest carts only — the
/// abandoned-mineshaft loot table and its seed.
pub fn minecart_payload(kind: MinecartKind, pos: [i32; 3], seed: i64) -> Compound {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(kind.id().into()));
    let centre = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    nbt.insert(
        "Pos".into(),
        Tag::List(centre.iter().map(|v| Tag::Double(v.to_bits())).collect()),
    );
    nbt.insert(
        "Rotation".into(),
        Tag::List(vec![Tag::Float(0f32.to_bits()), Tag::Float(0f32.to_bits())]),
    );
    nbt.insert("HasTicked".into(), Tag::Byte(1));
    nbt.insert("Fire".into(), Tag::Short(0));
    if kind == MinecartKind::Chest {
        nbt.insert("LootTable".into(), Tag::String(MINESHAFT_LOOT_TABLE.into()));
        nbt.insert("LootTableSeed".into(), Tag::Long(seed));
    }
    nbt
}

/// One piece of a mineshaft, ready to place.
#[derive(Debug)]
pub struct Piece {
    pub spec: PieceSpec,
    pub palette: Palette,
    pub blocks: Arc<Resolved>,
    /// The settings in force when this piece was generated (or loaded):
    /// the writer-side rates (lanterns, cobwebs, carts, torches) roll
    /// against it. Not part of the saved tag — a saved piece keeps its
    /// geometry; only its decoration rolls read the current settings.
    pub config: Config,
}

impl Piece {
    pub fn new(spec: PieceSpec, palette: Palette, blocks: Arc<Resolved>, config: Config) -> Self {
        Self {
            spec,
            palette,
            blocks,
            config,
        }
    }

    fn set(&self, ctx: &mut dyn PieceContext, local: [i32; 3], state: BlockState) {
        let _ = ctx.set_block(self.spec.local_to_world(local), state);
    }

    fn get(&self, ctx: &mut dyn PieceContext, local: [i32; 3]) -> Option<BlockState> {
        ctx.block(self.spec.local_to_world(local))
    }

    fn roll(&self, ctx: &mut dyn PieceContext) -> f32 {
        ctx.random().next_float()
    }

    fn pick(&self, ctx: &mut dyn PieceContext, randomizer: &ResolvedRandomizer) -> BlockState {
        let roll = ctx.random().next_float();
        randomizer.pick(roll)
    }

    /// Whether a local cell is inside the chunk this pass writes; outside cells are dropped by
    /// `set_block` anyway, so reading them first would only waste a noise-column read.
    fn visible(&self, ctx: &dyn PieceContext, local: [i32; 3]) -> bool {
        ctx.chunk_box().is_inside(self.spec.local_to_world(local))
    }

    fn is_air_mut(&self, ctx: &mut dyn PieceContext, local: [i32; 3]) -> bool {
        match self.get(ctx, local) {
            Some(state) => ctx.is_air(state),
            None => true,
        }
    }

    /// Write `state` only where the cell currently holds air.
    fn set_if_air(&self, ctx: &mut dyn PieceContext, local: [i32; 3], state: BlockState) {
        if !self.visible(ctx, local) {
            return;
        }
        if !self.is_air_mut(ctx, local) {
            return;
        }
        self.set(ctx, local, state);
    }

    /// Randomize the terrain a piece cuts through, and patch air with the main block: upstream's
    /// `chanceReplaceNonAir(replacementRate, …)` then `replaceAirOrChains(mainBlockState)`.
    fn patch_shell(&self, ctx: &mut dyn PieceContext, size: [i32; 3]) {
        for y in 0..size[1] {
            for x in 0..size[0] {
                for z in 0..size[2] {
                    let local = [x, y, z];
                    if !self.visible(ctx, local) {
                        continue;
                    }
                    match self.get(ctx, local) {
                        Some(state) if !ctx.is_air(state) => {
                            if self.roll(ctx) < self.palette.replacement_rate {
                                let picked = self.pick(ctx, &self.blocks.main_random);
                                self.set(ctx, local, picked);
                            }
                        }
                        _ => self.set(ctx, local, self.blocks.main),
                    }
                }
            }
        }
    }

    /// Randomize the terrain a piece cuts through without patching its air: upstream's
    /// `chanceReplaceNonAir` alone, from `from_y` to the box's top.
    fn randomize_non_air(&self, ctx: &mut dyn PieceContext, size: [i32; 3], from_y: i32) {
        for y in from_y..size[1] {
            for x in 0..size[0] {
                for z in 0..size[2] {
                    let local = [x, y, z];
                    if !self.visible(ctx, local) {
                        continue;
                    }
                    if let Some(state) = self.get(ctx, local)
                        && !ctx.is_air(state)
                        && self.roll(ctx) < self.palette.replacement_rate
                    {
                        let picked = self.pick(ctx, &self.blocks.main_random);
                        self.set(ctx, local, picked);
                    }
                }
            }
        }
    }

    fn carve(&self, ctx: &mut dyn PieceContext, from: [i32; 3], to: [i32; 3]) {
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                for z in from[2]..=to[2] {
                    self.set(ctx, [x, y, z], self.blocks.air);
                }
            }
        }
    }

    fn fill(&self, ctx: &mut dyn PieceContext, from: [i32; 3], to: [i32; 3], state: BlockState) {
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                for z in from[2]..=to[2] {
                    self.set(ctx, [x, y, z], state);
                }
            }
        }
    }

    /// `chanceReplaceSolid`: on a `chance` roll, replace each solid cell.
    fn chance_replace_solid(
        &self,
        ctx: &mut dyn PieceContext,
        from: [i32; 3],
        to: [i32; 3],
        chance: f32,
        state: BlockState,
    ) {
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                for z in from[2]..=to[2] {
                    let local = [x, y, z];
                    if !self.visible(ctx, local) {
                        continue;
                    }
                    if self.roll(ctx) < chance
                        && self
                            .get(ctx, local)
                            .is_some_and(|current| ctx.solid_render(current))
                    {
                        self.set(ctx, local, state);
                    }
                }
            }
        }
    }

    /// `chanceReplaceNonAir`: on a `chance` roll, replace each non-air cell.
    fn chance_replace_non_air(
        &self,
        ctx: &mut dyn PieceContext,
        from: [i32; 3],
        to: [i32; 3],
        chance: f32,
        state: BlockState,
    ) {
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                for z in from[2]..=to[2] {
                    let local = [x, y, z];
                    if !self.visible(ctx, local) {
                        continue;
                    }
                    if self.roll(ctx) < chance
                        && self
                            .get(ctx, local)
                            .is_some_and(|current| !ctx.is_air(current))
                    {
                        self.set(ctx, local, state);
                    }
                }
            }
        }
    }

    /// `chanceReplaceAir`: on a `chance` roll, replace each air cell.
    fn chance_replace_air(
        &self,
        ctx: &mut dyn PieceContext,
        from: [i32; 3],
        to: [i32; 3],
        chance: f32,
        state: BlockState,
    ) {
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                for z in from[2]..=to[2] {
                    let local = [x, y, z];
                    if !self.visible(ctx, local) {
                        continue;
                    }
                    if self.roll(ctx) < chance && self.is_air_mut(ctx, local) {
                        self.set(ctx, local, state);
                    }
                }
            }
        }
    }

    /// `chanceFill`: on a `chance` roll, set each cell whatever it holds.
    fn chance_fill(
        &self,
        ctx: &mut dyn PieceContext,
        from: [i32; 3],
        to: [i32; 3],
        chance: f32,
        state: BlockState,
    ) {
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                for z in from[2]..=to[2] {
                    if self.roll(ctx) < chance {
                        self.set(ctx, [x, y, z], state);
                    }
                }
            }
        }
    }

    /// `BetterMineshaftPiece.generateLeg`: extend a post down while it is air, bounded.
    fn leg(&self, ctx: &mut dyn PieceContext, x: i32, z: i32) {
        let mut y = -1;
        for _ in 0..MAX_LEG_DEPTH {
            let local = [x, y, z];
            if !self.visible(ctx, local) {
                return;
            }
            if !self.is_air_mut(ctx, local) {
                return;
            }
            let picked = self.pick(ctx, &self.blocks.leg_random);
            self.set(ctx, local, picked);
            y -= 1;
        }
    }

    /// Whether the column under a variant-1 leg anchor reaches lava before solid ground
    /// (`BetterMineshaftPiece.generateLegOrChain:259-270`): scan down while the cells are
    /// air or water; lava fails the leg, anything else (or the scan limit, or a cell
    /// outside this chunk pass) succeeds it. Bounded by `MAX_LEG_DEPTH`, the leg writer's
    /// own reach. Upstream also scans the other replaceable decorations (glow lichen,
    /// seagrass, snow, …); the port's scan stops at the first other block, which can only
    /// succeed a leg upstream would have kept scanning — never fail one it would pass.
    fn lava_below(&self, ctx: &mut dyn PieceContext, x: i32, z: i32) -> bool {
        for depth in 1..=MAX_LEG_DEPTH {
            let Some(state) = self.get(ctx, [x, -depth, z]) else {
                return false;
            };
            if ctx.is_air(state) {
                continue;
            }
            match ctx.metadata().name(state.block()) {
                Ok("minecraft:lava") => return true,
                Ok("minecraft:water") => continue,
                _ => return false,
            }
        }
        false
    }

    /// `BigTunnel.generateLegsVariant1/2`: the corridor's two leg lines run the length of the
    /// segment on the columns the palette's `legVariant` names, each leg reaching down to the
    /// ground the way a wall's does, and the variant's braces hang BELOW the floor in their
    /// faithful shapes (`runtime::edge_leg_braces` / `runtime::inner_leg_braces`): variant 1
    /// trails adjusted-support wedges on each generated leg's own column (a lava column
    /// takes no wedge), variant 2 fills its station cells from the leg randomizer. The
    /// braces are still written unconditionally where visible (not air-only like upstream's
    /// `replaceAirOrChains`): embedded in the terrain below the floor they are invisible
    /// in solid ground, so overwriting it changes no visible block above the floor, and
    /// wherever the cells below are air the result is upstream's.
    fn corridor_legs(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        for x in runtime::corridor_leg_columns(w + 1, self.palette.leg_variant) {
            for z in 0..=d {
                // A leg under a wall face or a doorway is not part of the leg line.
                if !self.is_air_mut(ctx, [x, 1, z]) {
                    continue;
                }
                self.leg(ctx, x, z);
            }
        }
        match self.palette.leg_variant {
            LegVariant::Edge => {
                for (leg, cells) in runtime::edge_leg_braces(w + 1, d + 1) {
                    if self.lava_below(ctx, leg[0], leg[1]) {
                        continue;
                    }
                    for cell in cells {
                        if self.visible(ctx, cell) {
                            self.set(ctx, cell, self.blocks.support_wedge);
                        }
                    }
                }
            }
            LegVariant::Inner => {
                for cell in runtime::inner_leg_braces(w + 1, d + 1) {
                    if self.visible(ctx, cell) {
                        let picked = self.pick(ctx, &self.blocks.leg_random);
                        self.set(ctx, cell, picked);
                    }
                }
            }
        }
    }

    fn write_entrance(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = self.spec.dims();
        let (w, d) = (width - 1, depth - 1);
        self.patch_shell(ctx, [width, height, depth]);
        // Plank floor over the shaft's 3×3 interior; upstream's `replaceAirOrChains` floor.
        self.fill(ctx, [1, 0, 1], [w - 1, 0, d - 1], self.blocks.main);
        // Carve the climbable 3×3 core.
        self.carve(ctx, [1, 1, 1], [w - 1, height - 2, d - 1]);
        // Ladder on the back wall (`VerticalEntrance`: local 24 of 22..26), facing into the shaft.
        for y in 1..=(height - 5).max(1) {
            self.set(ctx, [2, y, 1], self.blocks.ladder(self.spec.facing));
        }
        // The doorway on the front wall: stone-brick frame, slab lintel, a two-high opening.
        self.fill(ctx, [1, 1, d], [w - 1, 2, d], self.blocks.stone_wall);
        self.set(ctx, [2, 3, d], self.blocks.stone_slab);
        self.carve(ctx, [2, 1, d], [2, 2, d]);
        // The surface tunnel's mouth: the shaft wall on the tunnel's side opens at
        // the tunnel's band (its floor is the shaft ceiling's fourth layer down,
        // `determineDirection:327,352`, so locally `height - 5`, interior
        // `height - 4 ..= height - 2`). Without this the tunnel piece starts one
        // block past a blank wall and leads nowhere.
        if let Some(dir) = self.spec.tunnel {
            let (lo, hi) = (height - 4, height - 2);
            if dir == self.spec.facing {
                self.carve(ctx, [1, lo, d], [w - 1, hi, d]);
            } else if dir == self.spec.facing.opposite() {
                self.carve(ctx, [1, lo, 0], [w - 1, hi, 0]);
            } else if dir == right_of(self.spec.facing) {
                self.carve(ctx, [w, lo, 1], [w, hi, d - 1]);
            } else {
                self.carve(ctx, [0, lo, 1], [0, hi, d - 1]);
            }
        }
        // One leg per corner, so the shaft does not float.
        for (x, z) in [(0, 0), (0, d), (w, 0), (w, d)] {
            self.leg(ctx, x, z);
        }
    }

    /// `VerticalEntrance.generateSurfaceTunnel:168-293`: the passage from the top of
    /// the shaft out to the drop-off the ring sampling found. Upstream's box is the
    /// entrance's own 49-wide bounds rotated by hand; the port's tunnel is its own
    /// piece (five wide, five high, `length` long, from
    /// [`runtime::surface_tunnel_box`]), so the writer runs in the ordinary local
    /// frame: randomized shell (`chanceReplaceNonAir` at the palette's replacement
    /// rate, upstream's hard-coded 0.6 for the oak config), a floor the way a
    /// branch's is, the three-high interior carved, then supports on a one-in-four
    /// roll at stations whose centre floor is solid (`:257-292`) — two support
    /// posts, a main-block beam, a quarter chance of support in the beam and
    /// cobwebs at the station — and vines on the walls. There are no rails in
    /// upstream's tunnel; none are written here either.
    fn write_surface_tunnel(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = self.spec.dims();
        let (w, d) = (width - 1, depth - 1);
        self.patch_shell(ctx, [width, height, depth]);
        for x in 1..w {
            for z in 0..=d {
                let state = if self.roll(ctx) < self.palette.replacement_rate {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, 0, z], state);
            }
        }
        for x in 1..w {
            for z in 0..=d {
                self.set_if_air(ctx, [x, 0, z], self.blocks.main);
            }
        }
        self.carve(ctx, [1, 1, 0], [w - 1, height - 2, d]);
        // Supports: `nextInt(4) == 0` at a station with a solid centre floor, then
        // the station is skipped three further blocks on (`:259-273`).
        let mut z = 0;
        while z <= d {
            let floor_solid = self
                .get(ctx, [2, 0, z])
                .is_some_and(|state| !ctx.is_air(state));
            if ctx.random().next_int_bound(4) == 0 && floor_solid {
                self.fill(ctx, [1, 1, z], [1, 2, z], self.blocks.support);
                self.fill(ctx, [w - 1, 1, z], [w - 1, 2, z], self.blocks.support);
                self.fill(ctx, [1, 3, z], [w - 1, 3, z], self.blocks.main);
                for x in 1..=w - 1 {
                    if self.roll(ctx) < 0.25 {
                        self.set(ctx, [x, 3, z], self.blocks.support);
                    }
                }
                self.cobwebs(ctx, [1, 3, z - 1], [w - 1, 3, z + 1]);
                z += 3;
            }
            z += 1;
        }
        // Vines on the side walls, inside the tunnel's own height.
        let chance = self.palette.decorations.vine;
        if chance > 0.0 {
            let right = right_of(self.spec.facing);
            for y in 1..=(height - 2) {
                for zz in 0..=d {
                    for (x, against) in [(1, right.opposite()), (w - 1, right)] {
                        if self.roll(ctx) >= chance {
                            continue;
                        }
                        let neighbour = self
                            .get(ctx, [if x == 1 { 0 } else { w }, y, zz])
                            .is_some_and(|state| !ctx.is_air(state));
                        if neighbour && self.is_air_mut(ctx, [x, y, zz]) {
                            self.set(ctx, [x, y, zz], self.blocks.vine(against));
                        }
                    }
                }
            }
        }
    }

    fn write_corridor(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::CORRIDOR_DIMS;
        let (w, d) = (width - 1, depth - 1);
        self.patch_shell(ctx, [width, height, depth]);
        // The floor's own randomizer (`chanceReplaceNonAir(floorRandomizer)`).
        for x in 1..w {
            for z in 0..=d {
                let state = if self.roll(ctx) < self.palette.replacement_rate {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, 0, z], state);
            }
        }
        // The vaulted carve: 7 wide to y 5, 5 wide at y 6, 3 wide at y 7.
        self.carve(ctx, [1, 1, 0], [w - 1, 5, d]);
        self.carve(ctx, [2, 6, 0], [w - 2, 6, d]);
        self.carve(ctx, [3, 7, 0], [w - 3, 7, d]);
        // Any air left in the floor is planked.
        for x in 1..w {
            for z in 0..=d {
                self.set_if_air(ctx, [x, 0, z], self.blocks.main);
            }
        }
        self.open_walls(ctx, w, d);
        self.corridor_supports(ctx, w, d);
        self.corridor_legs(ctx, w, d);
        self.rails(ctx, w / 2, d);
        self.minecarts(ctx, w / 2);
        self.lanterns(ctx, w, d);
        self.gravel(ctx, w, d);
        self.vines(ctx, w, d);
    }

    /// Carve the wall where a branch or a room hangs off this segment.
    fn open_walls(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        let right = right_of(self.spec.facing);
        for opening in &self.spec.openings {
            let step = opening.side.step();
            let on_right_axis = step[0] == right.step()[0] && step[2] == right.step()[2];
            let x = if on_right_axis { w } else { 0 };
            for along in opening.along..opening.along + opening.len {
                if along < 0 || along > d {
                    continue;
                }
                self.carve(ctx, [x, 1, along], [x, 2, along]);
                self.set_if_air(ctx, [x, 0, along], self.blocks.main);
            }
        }
    }

    fn corridor_supports(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        let seed = runtime::piece_seed(&self.spec.bounds);
        for (z, big) in runtime::corridor_supports(d + 1, seed) {
            if z + 2 > d {
                continue;
            }
            // Upstream only builds a support where the ceiling above is covered.
            let mut covered = 0;
            for x in 2..=w - 2 {
                if !self.is_air_mut(ctx, [x, 7, z]) {
                    covered += 1;
                }
            }
            if covered < 2 {
                continue;
            }
            if big {
                for x in 1..=2 {
                    for dz in 0..=2 {
                        if self.roll(ctx) < 0.6 {
                            self.set(ctx, [x, 1, z + dz], self.blocks.slab);
                            self.set(ctx, [w - x, 1, z + dz], self.blocks.slab);
                        }
                    }
                }
                for x in [1, w - 1] {
                    self.set(ctx, [x, 1, z + 1], self.blocks.main);
                    self.set(ctx, [x, 4, z + 1], self.blocks.main);
                    self.fill(ctx, [x, 2, z + 1], [x, 3, z + 1], self.blocks.support);
                }
                self.fill(ctx, [2, 5, z + 1], [w - 2, 5, z + 1], self.blocks.main);
                for x in 2..=w - 2 {
                    if self.roll(ctx) < 0.4 {
                        self.set(ctx, [x, 5, z + 1], self.blocks.support);
                    }
                }
                self.cobwebs(ctx, [1, 1, z], [w - 1, 4, z + 2]);
            } else {
                for x in [2, w - 2] {
                    self.set(ctx, [x, 1, z], self.blocks.main);
                    self.set(ctx, [x, 2, z], self.blocks.support);
                    self.set(ctx, [x, 3, z], self.blocks.main);
                }
                self.fill(ctx, [3, 4, z], [w - 3, 4, z], self.blocks.main);
                for x in 3..=w - 3 {
                    if self.roll(ctx) < 0.5 {
                        self.set(ctx, [x, 4, z], self.blocks.support);
                    }
                }
                for x in 2..=w - 2 {
                    if self.roll(ctx) < 0.4 {
                        self.set(ctx, [x, 3, z], self.blocks.support);
                    }
                }
                self.set(ctx, [3, 3, z], self.blocks.support);
                self.set(ctx, [w - 3, 3, z], self.blocks.support);
                self.cobwebs(ctx, [2, 3, z - 1], [w - 2, 4, z + 1]);
            }
        }
    }

    fn cobwebs(&self, ctx: &mut dyn PieceContext, from: [i32; 3], to: [i32; 3]) {
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                for z in from[2]..=to[2] {
                    if self.roll(ctx) < self.config.cobweb_spawn_rate {
                        self.set_if_air(ctx, [x, y, z], self.blocks.cobweb);
                    }
                }
            }
        }
    }

    /// `generateRails`: half the floor's centre line gets rail, then every twentieth (or every
    /// 26th) block along it turns a rail into a powered one. Two passes, as upstream does.
    fn rails(&self, ctx: &mut dyn PieceContext, x: i32, d: i32) {
        for z in 0..=d {
            let air = self.is_air_mut(ctx, [x, 1, z]);
            let floor_solid = self
                .get(ctx, [x, 0, z])
                .is_some_and(|state| !ctx.is_air(state));
            if air && floor_solid && self.roll(ctx) < 0.5 {
                self.set(ctx, [x, 1, z], self.blocks.rail);
            }
        }
        let mut since_powered = 0;
        for z in 0..=d {
            since_powered += 1;
            let rail_here = self
                .get(ctx, [x, 1, z])
                .is_some_and(|state| state == self.blocks.rail);
            if rail_here && (ctx.random().next_int_bound(20) == 0 || since_powered > 25) {
                self.set(ctx, [x, 1, z], self.blocks.powered_rail);
                since_powered = 0;
            }
        }
    }

    /// `generateChestCarts`/`generateTntCarts`: a cart on the centre rail
    /// line (`LOCAL_X_END / 2, 1, z`) where the precomputed
    /// [`runtime::minecart_cells_for_piece`] rule puts one and this pass
    /// actually wrote a rail under it. Upstream asks only that the cell
    /// below the cart is not air; the port also requires the rail its own
    /// `rails` pass wrote, so a cart never floats on a railless cell (the
    /// brief's rail-bearing rule). The entity is written only in the chunk
    /// pass that holds the cell.
    fn minecarts(&self, ctx: &mut dyn PieceContext, centre_x: i32) {
        for (z, kind) in runtime::minecart_cells_for_piece_with(&self.spec, &self.config) {
            let local = [centre_x, 1, z];
            if !self.visible(ctx, local) {
                continue;
            }
            let on_rail = self.get(ctx, local).is_some_and(|state| {
                state == self.blocks.rail || state == self.blocks.powered_rail
            });
            let floor_solid = self
                .get(ctx, [centre_x, 0, z])
                .is_some_and(|state| !ctx.is_air(state));
            if on_rail && floor_solid {
                let seed = if kind == MinecartKind::Chest {
                    ctx.random().next_long()
                } else {
                    0
                };
                let pos = self.spec.local_to_world(local);
                ctx.entity(minecart_payload(kind, pos, seed));
            }
        }
    }

    fn lanterns(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        let mut z = 0;
        while z <= d {
            let mut placed = false;
            for x in 3..=w - 3 {
                if self.roll(ctx) < self.config.lantern_spawn_rate {
                    let ceiling = self
                        .get(ctx, [x, 8, z])
                        .is_some_and(|state| !ctx.is_air(state));
                    if ceiling {
                        self.set_if_air(ctx, [x, 7, z], self.blocks.lantern);
                        placed = true;
                        break;
                    }
                }
            }
            // Upstream jumps twenty blocks after a lantern so they stay sparse.
            z += if placed { 21 } else { 1 };
        }
    }

    fn gravel(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        let seed = runtime::piece_seed(&self.spec.bounds);
        for (z, right) in runtime::gravel_piles(d + 1, self.palette.decorations.gravel_pile, seed) {
            if z + 2 > d {
                continue;
            }
            let wall = if right { w - 1 } else { 1 };
            let inner = if right { w - 2 } else { 2 };
            for dz in 0..=2 {
                for y in 1..=2 {
                    self.set_if_air(ctx, [wall, y, z + dz], self.blocks.gravel);
                }
            }
            self.set_if_air(ctx, [wall, 3, z + 1], self.blocks.gravel);
            self.set_if_air(ctx, [inner, 1, z + 1], self.blocks.gravel);
        }
    }

    /// `addVines` over the four walls: a vine in an air cell whose neighbour is solid.
    fn vines(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        let chance = self.palette.decorations.vine;
        if chance <= 0.0 {
            return;
        }
        let right = right_of(self.spec.facing);
        for y in 1..=5 {
            for z in 0..=d {
                for (x, against) in [(1, right.opposite()), (w - 1, right)] {
                    if self.roll(ctx) >= chance {
                        continue;
                    }
                    let neighbour = self
                        .get(ctx, [if x == 1 { 0 } else { w }, y, z])
                        .is_some_and(|state| !ctx.is_air(state));
                    if neighbour && self.is_air_mut(ctx, [x, y, z]) {
                        self.set(ctx, [x, y, z], self.blocks.vine(against));
                    }
                }
            }
        }
    }

    fn write_branch(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::BRANCH_DIMS;
        let (w, d) = (width - 1, depth - 1);
        self.patch_shell(ctx, [width, height, depth]);
        for x in 1..w {
            for z in 0..=d {
                let state = if self.roll(ctx) < self.palette.replacement_rate {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, 0, z], state);
            }
        }
        self.carve(ctx, [1, 1, 0], [w - 1, height - 2, d]);
        // The doorway into the corridor it hangs off.
        self.carve(ctx, [1, 1, 0], [w - 1, 2, 0]);
        for x in 1..w {
            for z in 0..=d {
                self.set_if_air(ctx, [x, 0, z], self.blocks.main);
            }
        }
        let seed = runtime::piece_seed(&self.spec.bounds);
        for z in runtime::branch_supports(d + 1, seed) {
            let mut covered = 0;
            for x in 1..=w - 1 {
                if !self.is_air_mut(ctx, [x, height - 1, z]) {
                    covered += 1;
                }
            }
            if covered < 2 {
                continue;
            }
            for x in [1, w - 1] {
                self.fill(ctx, [x, 1, z], [x, 2, z], self.blocks.support);
                self.set(ctx, [x, 3, z], self.blocks.main);
            }
            for x in 1..=w - 1 {
                if self.roll(ctx) < 0.25 {
                    self.set(ctx, [x, 3, z], self.blocks.support);
                }
            }
            self.cobwebs(ctx, [1, 3, z - 1], [w - 1, 3, z + 1]);
        }
        self.rails(ctx, w / 2, d);
        self.minecarts(ctx, w / 2);
        self.vines(ctx, w, d);
        self.branch_torches(ctx, w);
    }

    /// `SmallTunnel.generateTorches` (`SmallTunnel.java:203-225`): hang a wall
    /// torch on a side wall at the ruled cells (`runtime::branch_torch_cells_for_piece`
    /// — support stations already excluded there), only where the wall cell
    /// behind it is not air and the torch cell itself is air, upstream's
    /// `canPlace` (`:212`, `:219`). The facing steps toward the centre line.
    fn branch_torches(&self, ctx: &mut dyn PieceContext, w: i32) {
        for (cell, facing) in runtime::branch_torch_cells_for_piece_with(&self.spec, &self.config) {
            let wall = [if cell[0] == 1 { 0 } else { w }, cell[1], cell[2]];
            let wall_solid = self.get(ctx, wall).is_some_and(|state| !ctx.is_air(state));
            if wall_solid && self.is_air_mut(ctx, cell) {
                self.set(ctx, cell, self.blocks.wall_torch(facing));
            }
        }
    }

    /// `SmallTunnelStairs.postProcess`: five descending slices, each with its own floor and a rail.
    fn write_stairs(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::STAIRS_DIMS;
        let (w, d) = (width - 1, depth - 1);
        // Randomize what the stair cuts through above the floor (`chanceReplaceNonAir` over the
        // box), then the floor itself with the floor randomizer.
        self.randomize_non_air(ctx, [width, height, depth], 1);
        for x in 0..=w {
            for z in 0..=d {
                let state = if self.roll(ctx) < self.palette.replacement_rate {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, 0, z], state);
            }
        }
        for step in 0..depth {
            // The step's slice: three wide, four high, one block further along the run.
            self.carve(ctx, [1, step + 1, step], [w - 1, step + 4, step]);
            // Its floor: a half chance of the floor randomizer, then any air left is the main
            // block (`chanceReplaceNonAir(.5f, …)` then `replaceAirOrChains`).
            for x in 1..=w - 1 {
                let state = if self.roll(ctx) < 0.5 {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, step, step], state);
            }
            for x in 1..=w - 1 {
                self.set_if_air(ctx, [x, step, step], self.blocks.main);
            }
            // The rail on the step's centre line: powered on the first, flat on the last.
            if self.roll(ctx) < 0.5 {
                let state = if step == 0 {
                    self.blocks.powered_stair_rail(self.spec.facing)
                } else {
                    self.blocks.stair_rail(self.spec.facing, step == depth - 1)
                };
                self.set(ctx, [2, step + 1, step], state);
            }
        }
        self.stairs_vines(ctx, w, d);
    }

    /// `addVines` over the stair's own bounds (upstream passes the piece's full height).
    fn stairs_vines(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        let chance = self.palette.decorations.vine;
        if chance <= 0.0 {
            return;
        }
        let right = right_of(self.spec.facing);
        for y in 1..=runtime::STAIRS_DIMS[1] - 1 {
            for z in 1..=d - 1 {
                for (x, against) in [(1, right.opposite()), (w - 1, right)] {
                    if self.roll(ctx) >= chance {
                        continue;
                    }
                    let neighbour = self
                        .get(ctx, [if x == 1 { 0 } else { w }, y, z])
                        .is_some_and(|state| !ctx.is_air(state));
                    if neighbour && self.is_air_mut(ctx, [x, y, z]) {
                        self.set(ctx, [x, y, z], self.blocks.vine(against));
                    }
                }
            }
        }
    }

    /// `SmallTunnelTurn.postProcess`: a 5×5×5 square the run enters along its facing
    /// and leaves along the turned direction. The interior carves to local z=3 (the
    /// far wall stays), the exit wall on the turned side opens, and the rails are
    /// deterministic: flat along the entry, a curved corner joining the arms, flat
    /// along the exit (`:120-154`). The corner shape follows the piece's own
    /// facings (see `runtime::turn_corner_shape`'s upstream-defect note).
    fn write_turn(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::TURN_DIMS;
        let (w, d) = (width - 1, depth - 1);
        self.patch_shell(ctx, [width, height, depth]);
        for x in 1..w {
            for z in 0..=d {
                let state = if self.roll(ctx) < self.palette.replacement_rate {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, 0, z], state);
            }
        }
        // The carved interior: three wide, floor+1 .. floor+3 high, from the entry
        // face to one block short of the far wall.
        self.carve(ctx, [1, 1, 0], [w - 1, height - 2, d - 1]);
        for x in 1..w {
            for z in 0..=d {
                self.set_if_air(ctx, [x, 0, z], self.blocks.main);
            }
        }
        let Some(direction) = self.spec.turn else {
            return;
        };
        let exit = direction.exit_facing(self.spec.facing);
        // Local x runs along the facing's secondary axis, toward its positive step.
        let secondary_axis = if self.spec.facing.right()[0] != 0 {
            0
        } else {
            2
        };
        let exit_x = if exit.step()[secondary_axis] > 0 {
            w
        } else {
            0
        };
        // Open the exit wall at the same height as the interior, and floor it.
        self.carve(ctx, [exit_x, 1, 1], [exit_x, height - 2, d - 1]);
        for z in 1..=d - 1 {
            self.set_if_air(ctx, [exit_x, 0, z], self.blocks.main);
        }
        // Deterministic rails: entry flat, corner curved, exit flat.
        let centre = w / 2;
        self.set(ctx, [centre, 1, 0], self.blocks.flat_rail(self.spec.facing));
        self.set(ctx, [centre, 1, 1], self.blocks.flat_rail(self.spec.facing));
        self.set(
            ctx,
            [centre, 1, 2],
            self.blocks.turn_corner_rail(self.spec.facing, exit),
        );
        let exit_cells = if exit_x == 0 {
            [centre - 1, exit_x]
        } else {
            [centre + 1, exit_x]
        };
        for x in exit_cells {
            self.set(ctx, [x, 1, 2], self.blocks.flat_rail(exit));
        }
        self.turn_vines(ctx, w, d);
    }

    /// `LayeredIntersection4.postProcess` (`:115-171`): a 7×9×7 crossing the run
    /// enters three blocks above its floor. The carve is a plus in plan at two
    /// levels — a main-axis passage dipping to y=1 in the middle, and a
    /// side-to-side passage at y=3..6 — so the straight continuation leaves
    /// along the facing and one continuation leaves down each side, all at
    /// `minY + 3`. Rail shapes follow the piece's own facings (the stair/turn
    /// defect fix): upstream hard-codes `ASCENDING_SOUTH`/`EAST_WEST` for the
    /// bottom and top runs (`:148-166`) whatever the orientation.
    fn write_intersection4(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::INTERSECTION4_DIMS;
        let (w, d) = (width - 1, depth - 1);
        self.patch_shell(ctx, [width, height, depth]);
        for x in 0..=w {
            for z in 0..=d {
                let state = if self.roll(ctx) < self.palette.replacement_rate {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, 0, z], state);
            }
        }
        // The crossing's carve, upstream's four air fills (`:123-126`).
        self.carve(ctx, [2, 1, 2], [4, 1, 4]);
        self.carve(ctx, [2, 2, 1], [4, 2, 5]);
        self.carve(ctx, [2, 3, 0], [4, height - 3, d]);
        self.carve(ctx, [0, 3, 2], [w, height - 3, 4]);
        // The walking sides beside the dipping bottom run (`:129-136`).
        for (from, to) in [
            ([2, 2, 0], [2, 3, 1]),
            ([4, 2, 0], [4, 3, 1]),
            ([2, 2, 5], [2, 3, 6]),
            ([4, 2, 5], [4, 3, 6]),
        ] {
            self.fill(ctx, from, to, self.blocks.main);
        }
        // Solid block below each bottom rail (`:139-145`).
        for cell in [
            [3, 2, 0],
            [3, 1, 1],
            [3, 0, 2],
            [3, 0, 3],
            [3, 0, 4],
            [3, 1, 5],
            [3, 2, 6],
        ] {
            self.set(ctx, cell, self.blocks.main);
        }
        // The bottom rails (`:148-154`): descending toward the middle along the
        // facing, flat at the dip, then climbing out along it — shapes derived
        // from the facing, not upstream's fixed south/north.
        let facing = self.spec.facing;
        let bottom = [
            ([3, 3, 0], self.blocks.stair_rail(facing.opposite(), false)),
            ([3, 2, 1], self.blocks.stair_rail(facing.opposite(), false)),
            ([3, 1, 2], self.blocks.stair_rail(facing.opposite(), false)),
            ([3, 1, 3], self.blocks.flat_rail(facing)),
            ([3, 1, 4], self.blocks.stair_rail(facing, false)),
            ([3, 2, 5], self.blocks.stair_rail(facing, false)),
            ([3, 3, 6], self.blocks.stair_rail(facing, false)),
        ];
        for (cell, state) in bottom {
            if self.roll(ctx) < 0.5 {
                self.set(ctx, cell, state);
            }
        }
        // The top wood (`:157-159`), then the top rails along the secondary
        // axis (`:162-166`): rising from each side toward the middle on the
        // side-to-side passage.
        self.fill(ctx, [0, 3, 2], [1, 3, 4], self.blocks.main);
        self.fill(ctx, [2, 4, 2], [4, 4, 4], self.blocks.main);
        self.fill(ctx, [5, 3, 2], [w, 3, 4], self.blocks.main);
        let side = match facing.right() {
            [1, 0, 0] => Facing::East,
            [-1, 0, 0] => Facing::West,
            [0, 0, 1] => Facing::South,
            _ => Facing::North,
        };
        let top = [
            ([0, 4, 3], self.blocks.flat_rail(side)),
            ([1, 4, 3], self.blocks.stair_rail(side, false)),
            ([2, 5, 3], self.blocks.flat_rail(side)),
            ([3, 5, 3], self.blocks.flat_rail(side)),
            ([4, 5, 3], self.blocks.flat_rail(side)),
            ([5, 4, 3], self.blocks.stair_rail(side.opposite(), false)),
            ([6, 4, 3], self.blocks.flat_rail(side)),
        ];
        for (cell, state) in top {
            if self.roll(ctx) < 0.5 {
                self.set(ctx, cell, state);
            }
        }
        self.vines(ctx, w, d);
    }

    /// `LayeredIntersection5.postProcess` (`:106-147`): a 5×10×5 crossing with
    /// two floors — the run enters at the lower floor, and the upper floor sits
    /// five blocks up, reached by a ladder at local `[2, 1..5, 3]`
    /// (`:139-141`). The lower interior carves to local z=3 (the far wall
    /// stays at the lower level), the upper floor's underside is a main-block
    /// slab at y=5 with its interior opened, and four leg-randomizer pillars
    /// stand at the interior columns. Rail shapes follow the piece's own
    /// facings (the stair/turn/intersection4 defect fix): upstream hard-codes
    /// `NORTH_SOUTH`/`EAST_WEST` for the lower run (`:121-126`) and a
    /// `SOUTH`-facing ladder (`:140`) whatever the orientation. Biome
    /// decorations are dropped (the established gap).
    fn write_intersection5(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::INTERSECTION5_DIMS;
        let (w, d) = (width - 1, depth - 1);
        self.patch_shell(ctx, [width, height, depth]);
        for x in 0..=w {
            for z in 0..=d {
                let state = if self.roll(ctx) < self.palette.replacement_rate {
                    self.pick(ctx, &self.blocks.floor_random)
                } else {
                    self.blocks.main
                };
                self.set(ctx, [x, 0, z], state);
            }
        }
        // The air fills (`:114-115`): the lower interior to one short of the
        // far wall, and the far row at the upper level only.
        self.carve(ctx, [0, 1, 0], [w, height - 2, d - 1]);
        self.carve(ctx, [0, 5, d], [w, height - 2, d]);
        // First-floor bottom: any air left in the lower floor is the main block (`:118`).
        for x in 0..=w {
            for z in 0..=d - 1 {
                self.set_if_air(ctx, [x, 0, z], self.blocks.main);
            }
        }
        // First-floor rails (`:121-126`): a half chance each — flat along the
        // run on the centre line, then flat across it on the side row.
        let centre = w / 2;
        let side_facing = right_of(self.spec.facing);
        for (cell, state) in [
            ([centre, 1, 0], self.blocks.flat_rail(self.spec.facing)),
            ([centre, 1, 1], self.blocks.flat_rail(self.spec.facing)),
            ([0, 1, 2], self.blocks.flat_rail(side_facing)),
            ([1, 1, 2], self.blocks.flat_rail(side_facing)),
            ([w - 1, 1, 2], self.blocks.flat_rail(side_facing)),
            ([w, 1, 2], self.blocks.flat_rail(side_facing)),
        ] {
            if self.roll(ctx) < 0.5 {
                self.set(ctx, cell, state);
            }
        }
        // Second-floor bottom (`:129-131`): a main-block slab at y=5 (half
        // re-randomized), then its interior opened so the upper floor stands
        // five blocks above the lower.
        self.fill(ctx, [0, 5, 0], [w, 5, d], self.blocks.main);
        for x in 0..=w {
            for z in 0..=d {
                if self.roll(ctx) < 0.5 {
                    let picked = self.pick(ctx, &self.blocks.main_random);
                    self.set(ctx, [x, 5, z], picked);
                }
            }
        }
        self.carve(ctx, [1, 5, 1], [w - 1, 5, d - 1]);
        // Pillars (`:134-137`): the leg randomizer up the four interior
        // columns, from the lower floor to just under the top.
        for (x, z) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
            for y in 1..=height - 2 {
                let picked = self.pick(ctx, &self.blocks.leg_random);
                self.set(ctx, [x, y, z], picked);
            }
        }
        // Ladders (`:139-141`): the inter-floor ladder, against the far wall,
        // from the lower floor (y=1) up through the upper floor opening to
        // y=5. Its facing follows the piece's facing, as the entrance ladder
        // does, not upstream's hard-coded south.
        for y in 1..=5 {
            self.set(
                ctx,
                [centre, y, d - 1],
                self.blocks.ladder(self.spec.facing),
            );
        }
        self.vines(ctx, w, d);
        // `generatePillarsOrChains` (`:149-153`): legs down from the pillar
        // columns. The chain-up half is not replicated (as elsewhere).
        for (x, z) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
            self.leg(ctx, x, z);
        }
    }

    /// `addVines` bounded to the turn box's own interior rows and columns.
    fn turn_vines(&self, ctx: &mut dyn PieceContext, w: i32, d: i32) {
        let chance = self.palette.decorations.vine;
        if chance <= 0.0 {
            return;
        }
        let right = right_of(self.spec.facing);
        for y in 1..=runtime::TURN_DIMS[1] - 2 {
            for z in 1..=d - 1 {
                for (x, against) in [(1, right.opposite()), (w - 1, right)] {
                    if self.roll(ctx) >= chance {
                        continue;
                    }
                    let neighbour = self
                        .get(ctx, [if x == 1 { 0 } else { w }, y, z])
                        .is_some_and(|state| !ctx.is_air(state));
                    if neighbour && self.is_air_mut(ctx, [x, y, z]) {
                        self.set(ctx, [x, y, z], self.blocks.vine(against));
                    }
                }
            }
        }
    }

    /// `OreDeposit.postProcess` (`:112-123`): a solid 5×5×4 lump at the end of
    /// the run — 90% cobblestone over solid cells, then its ore denser in the
    /// centre (65% of the interior) than at the edges (15% everywhere). The
    /// ore type is the piece's saved `ore` (cobble when absent).
    fn write_ore_deposit(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::ORE_DEPOSIT_DIMS;
        let (w, h, d) = (width - 1, height - 1, depth - 1);
        let ore = self.blocks.ore_blocks[self.spec.ore.unwrap_or(OreType::Cobble).value() as usize];
        self.chance_replace_solid(ctx, [0, 0, 0], [w, h, d], 0.9, self.blocks.cobblestone);
        self.chance_replace_solid(ctx, [1, 1, 1], [w - 1, h - 1, d - 1], 0.65, ore);
        self.chance_replace_solid(ctx, [0, 0, 0], [w, h, d], 0.15, ore);
    }

    /// `ZombieVillagerRoom.postProcess` (`:64-169`): a 7×5×7 stone room at the
    /// end of the run — randomized stone walls, a slab course, an upside-down
    /// cobblestone-stair layer, a slab ceiling with a top-slab centre, a
    /// randomized stone floor, an iron door on the entry face, an iron-bar
    /// window, two black beds, a mob spawner at the centre set to
    /// `zombie_villager`, a loot barrel, and the corner furniture. Facings are
    /// derived from the piece's own facing (the stair/turn defect class):
    /// upstream writes local `SOUTH`/`NORTH`/… states whatever the piece's
    /// orientation (`:96-104`, `:126`, `:133-136`).
    fn write_zombie_room(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::ZOMBIE_ROOM_DIMS;
        let (w, _h, d) = (width - 1, height - 1, depth - 1);
        let facing = self.spec.facing;
        let back = facing.opposite();
        let local_right = facing_from_step(facing.right());
        let local_left = local_right.opposite();
        // Outermost walls (`:67-70`), then their cobble and stone-brick
        // randomization (`:73-81`).
        for (from, to) in [
            ([1, 0, 0], [w - 1, 2, 0]),
            ([0, 0, 1], [0, 2, d - 1]),
            ([w, 0, 1], [w, 2, d - 1]),
            ([1, 0, d], [w - 1, 2, d]),
        ] {
            self.fill(ctx, from, to, self.blocks.stone);
            self.chance_replace_non_air(ctx, from, to, 0.4, self.blocks.cobblestone);
            self.chance_replace_non_air(ctx, from, to, 0.1, self.blocks.stone_bricks);
        }
        // Slabs on top of the walls (`:84-92`), half re-laid in cobblestone.
        for (from, to) in [
            ([2, 3, 0], [w - 2, 3, 0]),
            ([0, 3, 2], [0, 3, d - 2]),
            ([w, 3, 2], [w, 3, d - 2]),
            ([2, 3, d], [w - 2, 3, d]),
        ] {
            self.fill(ctx, from, to, self.blocks.fixed_stone_slab);
            self.chance_fill(ctx, from, to, 0.5, self.blocks.cobblestone_slab);
        }
        // Second layer: upside-down cobblestone stairs (`:96-104`), facings
        // rotated with the piece (local south = its facing, local east = its
        // right-hand side).
        self.fill(
            ctx,
            [2, 3, 1],
            [w - 2, 3, 1],
            self.blocks.cobble_stair_top(facing),
        );
        self.fill(
            ctx,
            [1, 3, 2],
            [1, 3, d - 2],
            self.blocks.cobble_stair_top(local_left),
        );
        self.fill(
            ctx,
            [2, 3, d - 1],
            [w - 2, 3, d - 1],
            self.blocks.cobble_stair_top(back),
        );
        self.fill(
            ctx,
            [w - 1, 3, 2],
            [w - 1, 3, d - 2],
            self.blocks.cobble_stair_top(local_right),
        );
        for (cell, inner_right, corner_facing) in [
            ([1, 3, 1], true, facing),
            ([1, 3, d - 1], false, back),
            ([w - 1, 3, 1], false, facing),
            ([w - 1, 3, d - 1], true, back),
        ] {
            self.set(
                ctx,
                cell,
                self.blocks.cobble_stair_corner(inner_right, corner_facing),
            );
        }
        // Third ceiling layer (`:107-112`): bottom slabs, half cobblestone,
        // the centre opened and capped with a top slab.
        self.fill(
            ctx,
            [2, 4, 2],
            [w - 2, 4, d - 2],
            self.blocks.fixed_stone_slab,
        );
        self.chance_fill(
            ctx,
            [2, 4, 2],
            [w - 2, 4, d - 2],
            0.5,
            self.blocks.cobblestone_slab,
        );
        self.set(ctx, [3, 4, 3], self.blocks.air);
        self.set(ctx, [3, 4, 3], self.blocks.stone_slab_top);
        // Floor (`:115-118`), then the interior air (`:121-122`).
        self.fill(ctx, [1, 0, 1], [w - 1, 0, d - 1], self.blocks.stone);
        self.chance_fill(
            ctx,
            [1, 0, 1],
            [w - 1, 0, d - 1],
            0.4,
            self.blocks.cobblestone,
        );
        self.chance_fill(
            ctx,
            [1, 0, 1],
            [w - 1, 0, d - 1],
            0.1,
            self.blocks.stone_bricks,
        );
        self.carve(ctx, [1, 1, 1], [w - 1, 2, d - 1]);
        self.carve(ctx, [2, 3, 2], [w - 2, 3, d - 2]);
        // Door on the entry face (`:125-127`), facing back toward the tunnel.
        self.carve(ctx, [3, 1, 0], [3, 2, 0]);
        self.set(ctx, [3, 1, 0], self.blocks.iron_door(back, false));
        self.set(ctx, [3, 2, 0], self.blocks.iron_door(back, true));
        // Window (`:130`): iron bars in the far side wall.
        self.fill(ctx, [w, 2, 2], [w, 2, d - 2], self.blocks.iron_bars);
        // Beds (`:133-136`): foot toward the entry, head away from it.
        for x in [1, w - 1] {
            self.set(ctx, [x, 1, d - 2], self.blocks.black_bed(back, false));
            self.set(ctx, [x, 1, d - 1], self.blocks.black_bed(back, true));
        }
        // Mob spawner at the centre (`:138-144`): the block, plus its block
        // entity set to spawn zombie villagers. The payload is the pin's own
        // dungeon-spawner shape (`id`, `SpawnData.entity`, empty potentials).
        self.set(ctx, [3, 0, 3], self.blocks.spawner);
        if self.visible(ctx, [3, 0, 3]) {
            let mut entity = Compound::new();
            entity.insert("id".into(), Tag::String("minecraft:zombie_villager".into()));
            let mut spawn_data = Compound::new();
            spawn_data.insert("entity".into(), Tag::Compound(entity));
            let mut nbt = Compound::new();
            nbt.insert("id".into(), Tag::String("minecraft:mob_spawner".into()));
            nbt.insert("SpawnData".into(), Tag::Compound(spawn_data));
            nbt.insert("SpawnPotentials".into(), Tag::List(Vec::new()));
            ctx.block_entity(self.spec.local_to_world([3, 0, 3]), nbt);
        }
        // Corner wall with a redstone torch (`:147-148`).
        self.set(ctx, [1, 1, 1], self.blocks.cobblestone_wall);
        self.set(ctx, [1, 2, 1], self.blocks.redstone_torch);
        // Loot barrel (`:151`, facing up), rolled from the mineshaft chest table.
        self.set(ctx, [w - 1, 1, 1], self.blocks.barrel_up);
        if self.visible(ctx, [w - 1, 1, 1]) {
            let seed = ctx.random().next_long();
            ctx.block_entity(
                self.spec.local_to_world([w - 1, 1, 1]),
                loot_container_payload("minecraft:barrel", seed),
            );
        }
        // Button inside the door (`:154`), anvil (`:157`), and the decoration
        // block's three-way roll (`:160-165`).
        self.set(ctx, [2, 2, 1], self.blocks.stone_button);
        self.set(ctx, [w - 1, 1, 2], self.blocks.anvil);
        let decoration = if self.roll(ctx) < 0.33 {
            self.blocks.smithing_table
        } else if self.roll(ctx) < 0.67 {
            self.blocks.crafting_table
        } else {
            self.blocks.blast_furnace
        };
        self.set(ctx, [2, 1, d - 1], decoration);
        // Cobwebs in the ceiling layer (`:168`).
        self.chance_fill(ctx, [2, 3, 2], [w - 2, 3, d - 2], 0.3, self.blocks.cobweb);
    }

    /// `SideRoomDungeon.postProcess` (`:88-122`): a 9×4×9 brick-randomized
    /// shell with its interior carved out, corner legs, the ladder column up
    /// to the room's trapdoor, a `cave_spider` spawner at `[4,1,5]`, cobwebs
    /// around the chests and through the room, and one loot chest at the far
    /// wall plus a second on a half roll. The ladder facing follows the
    /// piece (upstream hard-codes `NORTH`, `:97`, whatever the orientation —
    /// the slice-3/9/10/11/12 defect class); biome decorations are dropped
    /// (the standing gap).
    fn write_side_room_dungeon(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::SIDE_ROOM_DUNGEON_DIMS;
        let (w, d) = (width - 1, depth - 1);
        for y in 0..height {
            for x in 0..width {
                for z in 0..depth {
                    let state = self.pick(ctx, &self.blocks.brick_random);
                    self.set(ctx, [x, y, z], state);
                }
            }
        }
        self.carve(ctx, [1, 1, 1], [w - 1, 2, d - 1]);
        for (x, z) in [(1, 1), (1, d - 1), (w - 1, 1), (w - 1, d - 1)] {
            self.leg(ctx, x, z);
        }
        self.fill(
            ctx,
            [4, 1, 1],
            [4, 3, 1],
            self.blocks.ladder(self.spec.facing),
        );
        // Spawner (`:100-106`), block plus entity payload in the pin's own
        // dungeon-spawner shape, as the zombie room writes its own.
        self.set(ctx, [4, 1, 5], self.blocks.spawner);
        if self.visible(ctx, [4, 1, 5]) {
            let mut entity = Compound::new();
            entity.insert("id".into(), Tag::String("minecraft:cave_spider".into()));
            let mut spawn_data = Compound::new();
            spawn_data.insert("entity".into(), Tag::Compound(entity));
            let mut nbt = Compound::new();
            nbt.insert("id".into(), Tag::String("minecraft:mob_spawner".into()));
            nbt.insert("SpawnData".into(), Tag::Compound(spawn_data));
            nbt.insert("SpawnPotentials".into(), Tag::List(Vec::new()));
            ctx.block_entity(self.spec.local_to_world([4, 1, 5]), nbt);
        }
        self.chance_replace_air(ctx, [3, 1, 4], [5, 2, 6], 0.9, self.blocks.cobweb);
        self.chance_replace_air(ctx, [1, 1, 1], [w - 1, 2, d], 0.1, self.blocks.cobweb);
        // Loot chests (`:114-118`): one at the far wall, a second on the
        // `nextInt(2) == 0` roll, each with the abandoned-mineshaft table.
        let mut chest_cells = vec![[1, 1, d - 1]];
        if ctx.random().next_int_bound(2) == 0 {
            chest_cells.push([w - 1, 1, d - 1]);
        }
        for cell in chest_cells {
            self.set(ctx, cell, self.blocks.chest);
            if self.visible(ctx, cell) {
                let seed = ctx.random().next_long();
                ctx.block_entity(
                    self.spec.local_to_world(cell),
                    loot_container_payload("minecraft:chest", seed),
                );
            }
        }
    }

    fn write_room(&self, ctx: &mut dyn PieceContext) {
        let [width, height, depth] = runtime::ROOM_DIMS;
        let (w, d) = (width - 1, depth - 1);
        // Brick floor over the whole footprint, then a brick wall round the room.
        for x in 0..width {
            for z in 0..depth {
                let state = self.pick(ctx, &self.blocks.brick_random);
                self.set(ctx, [x, 0, z], state);
            }
        }
        for y in 1..height {
            for x in 0..width {
                for z in 0..depth {
                    let edge = x == 0 || x == w || z == 0 || z == d;
                    if !edge {
                        continue;
                    }
                    let state = self.pick(ctx, &self.blocks.brick_random);
                    self.set(ctx, [x, y, z], state);
                }
            }
        }
        // Carve the room out, and its doorway on the side the corridor is.
        self.carve(ctx, [1, 1, 1], [w - 1, height - 2, d - 1]);
        self.carve(ctx, [4, 1, 0], [5, 2, 0]);
        // Patch the ceiling only where the terrain still has a block (upstream's `ceiling` pass).
        for x in 1..w {
            for z in 1..d {
                if !self.is_air_mut(ctx, [x, height - 1, z]) {
                    let state = self.pick(ctx, &self.blocks.brick_random);
                    self.set(ctx, [x, height - 1, z], state);
                }
            }
        }
        // Iron-bar columns under a covered ceiling, never adjacent (`generateIronBarSupports`).
        let mut previous_x = -2;
        for z in 2..=3 {
            for x in 2..=w - 2 {
                if x <= previous_x + 1 {
                    continue;
                }
                if self.is_air_mut(ctx, [x, height - 1, z]) {
                    continue;
                }
                if ctx.random().next_int_bound(5) != 0 {
                    continue;
                }
                self.fill(ctx, [x, 1, z], [x, 3, z], self.blocks.iron_bars);
                previous_x = x;
            }
        }
        // The two furnaces (`SideRoom.java:122-138`): each on a one-in-two
        // roll at local `[2,1,1]` then `[1,1,1]`, holding `nextInt(33)` coal
        // in slot 1. Upstream hard-codes the furnace facing `NORTH` whatever
        // the piece's facing (the slice-3/9/10/11/12 defect class); the port
        // faces them back toward the room's doorway, local north
        // (`facing.opposite()`), as the zombie room's door does.
        for cell in [[2, 1, 1], [1, 1, 1]] {
            if ctx.random().next_int_bound(2) == 0 {
                self.set(ctx, cell, self.blocks.furnace(self.spec.facing.opposite()));
                if self.visible(ctx, cell) {
                    let coal = ctx.random().next_int_bound(33);
                    ctx.block_entity(self.spec.local_to_world(cell), furnace_payload(coal));
                }
            }
        }
        // A crafting table, upstream's half-chance decoration.
        if self.roll(ctx) < 0.5 {
            self.set(ctx, [3, 1, 1], self.blocks.crafting_table);
        }
        // The loot barrel (`SideRoom.java:143-146`): one-in-four at the far
        // end of the same row, facing up, on the abandoned-mineshaft table.
        if ctx.random().next_int_bound(4) == 0 {
            let cell = [w - 1, 1, 1];
            self.set(ctx, cell, self.blocks.barrel_up);
            if self.visible(ctx, cell) {
                let seed = ctx.random().next_long();
                ctx.block_entity(
                    self.spec.local_to_world(cell),
                    loot_container_payload("minecraft:barrel", seed),
                );
            }
        }
        if self.spec.downstairs {
            // Entrance to the dungeon below (`SideRoom.postProcess:148-156`):
            // the ladder in the floor hole at local `[6,0,1]` and the room's
            // trapdoor over it. The ladder facing follows the piece (upstream
            // hard-codes `NORTH`); the trapdoor keeps the palette's block,
            // whose engine default facing is upstream's `NORTH` too.
            self.set(ctx, [6, 0, 1], self.blocks.ladder(self.spec.facing));
            self.set(ctx, [6, 1, 1], self.blocks.trapdoor);
        } else {
            // Legs under the corners, as upstream's `SideRoom.generateLegs`
            // does only when there is no dungeon below (`:119-120`).
            for (x, z) in [(1, 1), (1, d - 1), (w - 1, 1), (w - 1, d - 1)] {
                self.leg(ctx, x, z);
            }
        }
    }
}

/// The facing whose step is `step` (the inverse of [`Facing::step`]).
fn facing_from_step(step: [i32; 3]) -> Facing {
    match step {
        [1, 0, 0] => Facing::East,
        [-1, 0, 0] => Facing::West,
        [0, 0, 1] => Facing::South,
        _ => Facing::North,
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

impl StructurePiece for Piece {
    fn bounding_box(&self) -> BoundingBox {
        BoundingBox::new(self.spec.bounds.min, self.spec.bounds.max)
    }

    fn post_process(&self, ctx: &mut dyn PieceContext) -> Result<(), StructureError> {
        match self.spec.kind {
            PieceKind::Entrance => self.write_entrance(ctx),
            PieceKind::Corridor => self.write_corridor(ctx),
            PieceKind::Branch => self.write_branch(ctx),
            PieceKind::Stairs => self.write_stairs(ctx),
            PieceKind::Turn => self.write_turn(ctx),
            PieceKind::Intersection4 => self.write_intersection4(ctx),
            PieceKind::Intersection5 => self.write_intersection5(ctx),
            PieceKind::OreDeposit => self.write_ore_deposit(ctx),
            PieceKind::ZombieVillagerRoom => self.write_zombie_room(ctx),
            PieceKind::Room => self.write_room(ctx),
            PieceKind::SideRoomDungeon => self.write_side_room_dungeon(ctx),
            PieceKind::SurfaceTunnel => self.write_surface_tunnel(ctx),
        }
        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        tag.insert("kind".into(), Tag::String(self.spec.kind.name().into()));
        tag.insert("facing".into(), Tag::String(self.spec.facing.name().into()));
        tag.insert("depth".into(), Tag::Int(self.spec.depth));
        // Turn pieces only: the direction the run leaves by. A piece saved before
        // the turn kind existed has no `turn` field and still loads (as `None`).
        if let Some(direction) = self.spec.turn {
            tag.insert("turn".into(), Tag::String(direction.name().into()));
        }
        // Ore deposits only: upstream's `OreType` int field (`OreDeposit.java:79`).
        // Additive: a tag saved before the ore kind existed has no `oreType` and
        // still loads (as cobble, upstream's `getInt` default of 0).
        if let Some(ore) = self.spec.ore {
            tag.insert("oreType".into(), Tag::Int(ore.value()));
        }
        // Rooms with a dungeon below only: upstream's `hasDownstairs` boolean
        // (`SideRoom.java:58`). Additive — a tag saved before the dungeon kind
        // existed has no field and loads as false.
        if self.spec.downstairs {
            tag.insert("hasDownstairs".into(), Tag::Byte(1));
        }
        // Entrances with a surface tunnel only: the direction the tunnel leaves by
        // (upstream's `tunnelDir`/`tunnelLen`/`floorAltitude`/`hasTunnel`,
        // `VerticalEntrance.java:69-72` — the port derives the band from the shaft's
        // own height and the length lives on the tunnel piece's bounds, so the
        // facing is the only field the entrance must save). Additive — a tag saved
        // before the tunnel existed has no field and loads as no tunnel.
        if let Some(dir) = self.spec.tunnel {
            tag.insert("tunnel".into(), Tag::String(dir.name().into()));
        }
        let openings: Vec<Tag> = self
            .spec
            .openings
            .iter()
            .map(|opening| {
                Tag::IntArray(vec![opening.along, opening.len, facing_code(opening.side)])
            })
            .collect();
        if !openings.is_empty() {
            tag.insert("openings".into(), Tag::List(openings));
        }
        tag.insert("palette".into(), encode_palette(&self.palette));
    }
}

fn facing_code(facing: Facing) -> i32 {
    match facing {
        Facing::South => 0,
        Facing::West => 1,
        Facing::North => 2,
        Facing::East => 3,
    }
}

fn facing_from_code(code: i32) -> Option<Facing> {
    match code {
        0 => Some(Facing::South),
        1 => Some(Facing::West),
        2 => Some(Facing::North),
        3 => Some(Facing::East),
        _ => None,
    }
}

/// Read a piece's own fields from its saved tag. The engine's `BB` gives the bounds.
pub fn piece_from_tag(tag: &Compound) -> Result<(PieceSpec, Palette), StructureError> {
    // The engine hands the piece's whole compound; `Tag::get` is the key lookup with UTF-16 keys.
    let root = Tag::Compound(tag.clone());
    let kind = match root.get("kind") {
        Some(Tag::String(name)) => name
            .to_string()
            .ok()
            .and_then(|name| PieceKind::from_name(&name)),
        _ => None,
    }
    .ok_or_else(|| StructureError("bettermineshafts: a saved piece has no kind".into()))?;
    let facing = match root.get("facing") {
        Some(Tag::String(name)) => name
            .to_string()
            .ok()
            .and_then(|name| Facing::from_name(&name)),
        _ => None,
    }
    .ok_or_else(|| StructureError("bettermineshafts: a saved piece has no facing".into()))?;
    // A saved depth only selects generation behaviour; clamp it like the box.
    let depth = match root.get("depth") {
        Some(Tag::Int(depth)) => (*depth).clamp(0, runtime::MAX_SAVED_SPAN),
        _ => 0,
    };
    let box_ = match root.get("BB") {
        Some(Tag::IntArray(values)) if values.len() == 6 => Box3::new(
            [values[0], values[1], values[2]],
            [values[3], values[4], values[5]],
        ),
        _ => {
            return Err(StructureError(
                "bettermineshafts: a saved piece has no BB".into(),
            ));
        }
    };
    // Reject a corrupt or crafted box before any generator loop uses it: an
    // inverted, overflowing or attacker-sized span would make `patch_shell`
    // iterate a range no world can hold (the review finding). The one legitimate
    // exception is the entrance's height: a shaft legitimately spans its floor to
    // the surface, past the 64 cap on Y alone (its other axes stay capped).
    let spans = box_
        .span_checked()
        .ok_or_else(|| StructureError("bettermineshafts: a saved piece box has no span".into()))?;
    let plausible = if kind == PieceKind::Entrance {
        spans[0] <= runtime::MAX_SAVED_SPAN
            && spans[2] <= runtime::MAX_SAVED_SPAN
            && spans[1] <= runtime::MAX_SAVED_ENTRANCE_HEIGHT
    } else {
        box_.is_plausible()
    };
    if !plausible {
        return Err(StructureError(
            "bettermineshafts: a saved piece box is outside the plausible span".into(),
        ));
    }
    let mut openings = Vec::new();
    if let Some(Tag::List(list)) = root.get("openings") {
        for entry in list {
            let Tag::IntArray(values) = entry else {
                return Err(StructureError(
                    "bettermineshafts: a saved opening is not an int array".into(),
                ));
            };
            if values.len() != 3 {
                return Err(StructureError(
                    "bettermineshafts: a saved opening is not [along, len, side]".into(),
                ));
            }
            let side = facing_from_code(values[2]).ok_or_else(|| {
                StructureError(format!(
                    "bettermineshafts: a saved opening names side {}",
                    values[2]
                ))
            })?;
            // Openings run along the piece's length (local z); clamp both ends
            // so `along..along + len` cannot overflow or run past the piece.
            let depth = spans[2];
            let along = values[0].clamp(0, depth.saturating_sub(1));
            let len = values[1].clamp(0, depth - along);
            if len == 0 {
                continue;
            }
            openings.push(Opening { along, len, side });
        }
    }
    // The turn direction is additive: a tag saved before the turn kind existed
    // has no `turn` field and loads as `None`; a present-but-unknown value is a
    // typed error, never a guess.
    let turn = match root.get("turn") {
        None => None,
        Some(Tag::String(name)) => Some(
            name.to_string()
                .ok()
                .and_then(|name| TurnDirection::from_name(&name))
                .ok_or_else(|| {
                    StructureError("bettermineshafts: a saved piece names an unknown turn".into())
                })?,
        ),
        Some(_) => {
            return Err(StructureError(
                "bettermineshafts: a saved turn is not a string".into(),
            ));
        }
    };
    // The ore type is additive like the turn direction: upstream reads it with
    // `compoundTag.getInt("OreType")` (`OreDeposit.java:68`), which is 0
    // (COBBLE) when absent, so an ore-deposit tag without the field loads as
    // cobble; a present-but-unknown value is a typed error, never a guess.
    let ore = match root.get("oreType") {
        None => {
            if kind == PieceKind::OreDeposit {
                Some(OreType::Cobble)
            } else {
                None
            }
        }
        Some(Tag::Int(value)) => Some(OreType::from_value(*value).ok_or_else(|| {
            StructureError(format!(
                "bettermineshafts: a saved piece names ore type {value}"
            ))
        })?),
        Some(_) => {
            return Err(StructureError(
                "bettermineshafts: a saved oreType is not an int".into(),
            ));
        }
    };
    // The room's downstairs flag is additive like the turn and ore fields:
    // upstream reads it with `getBoolean` (`SideRoom.java:47`), false when
    // absent, so a pre-dungeon room tag loads as no-downstairs; a
    // present-but-non-byte value is a typed error, never a guess.
    let downstairs = match root.get("hasDownstairs") {
        None => false,
        Some(Tag::Byte(value)) => *value != 0,
        Some(_) => {
            return Err(StructureError(
                "bettermineshafts: a saved hasDownstairs is not a byte".into(),
            ));
        }
    };
    // The entrance's tunnel direction is additive like the fields above: absent
    // loads as `None` (a pre-tunnel entrance), a present-but-unknown value is a
    // typed error, never a guess.
    let tunnel = match root.get("tunnel") {
        None => None,
        Some(Tag::String(name)) => Some(
            name.to_string()
                .ok()
                .and_then(|name| Facing::from_name(&name))
                .ok_or_else(|| {
                    StructureError("bettermineshafts: a saved piece names an unknown tunnel".into())
                })?,
        ),
        Some(_) => {
            return Err(StructureError(
                "bettermineshafts: a saved tunnel is not a string".into(),
            ));
        }
    };
    let palette = root
        .get("palette")
        .ok_or_else(|| StructureError("bettermineshafts: a saved piece has no palette".into()))
        .and_then(decode_palette)?;
    Ok((
        PieceSpec {
            kind,
            bounds: box_,
            facing,
            depth,
            openings,
            // A loaded piece takes its leg line from its own saved palette, so a save/load keeps
            // the column the config chose.
            leg_variant: palette.leg_variant,
            turn,
            ore,
            downstairs,
            tunnel,
        },
        palette,
    ))
}

fn encode_palette(palette: &Palette) -> Tag {
    let blocks = Tag::compound([
        ("main", encode_block(&palette.blocks.main)),
        ("support", encode_block(&palette.blocks.support)),
        ("slab", encode_block(&palette.blocks.slab)),
        ("gravel", encode_block(&palette.blocks.gravel)),
        ("stoneWall", encode_block(&palette.blocks.stone_wall)),
        ("stoneSlab", encode_block(&palette.blocks.stone_slab)),
        ("trapdoor", encode_block(&palette.blocks.trapdoor)),
        ("smallLeg", encode_block(&palette.blocks.small_leg)),
    ]);
    let decorations = palette.decorations;
    Tag::compound([
        (
            "replacementRate",
            Tag::Float(palette.replacement_rate.to_bits()),
        ),
        ("legVariant", Tag::String(palette.leg_variant.name().into())),
        (
            "decorations",
            Tag::compound([
                ("vine", Tag::Float(decorations.vine.to_bits())),
                ("snow", Tag::Float(decorations.snow.to_bits())),
                ("cactus", Tag::Float(decorations.cactus.to_bits())),
                ("deadBush", Tag::Float(decorations.dead_bush.to_bits())),
                ("mushroom", Tag::Float(decorations.mushroom.to_bits())),
                ("gravelPile", Tag::Float(decorations.gravel_pile.to_bits())),
                ("lush", Tag::Byte(i8::from(decorations.lush))),
                ("dripstone", Tag::Byte(i8::from(decorations.dripstone))),
            ]),
        ),
        ("blocks", blocks),
        (
            "randomizers",
            Tag::compound([
                ("main", encode_randomizer(&palette.randomizers.main)),
                ("floor", encode_randomizer(&palette.randomizers.floor)),
                ("brick", encode_randomizer(&palette.randomizers.brick)),
                ("leg", encode_randomizer(&palette.randomizers.leg)),
            ]),
        ),
    ])
}

fn encode_block(reference: &BlockRef) -> Tag {
    let properties: Vec<Tag> = reference
        .properties
        .iter()
        .map(|(name, value)| {
            Tag::compound([
                ("name", Tag::String(name.as_str().into())),
                ("value", Tag::String(value.as_str().into())),
            ])
        })
        .collect();
    Tag::compound([
        ("id", Tag::String(reference.name.as_str().into())),
        ("properties", Tag::List(properties)),
    ])
}

fn encode_randomizer(randomizer: &Randomizer) -> Tag {
    let entries: Vec<Tag> = randomizer
        .entries
        .iter()
        .map(|entry| {
            Tag::compound([
                ("state", encode_block(&entry.state)),
                ("probability", Tag::Float(entry.probability.to_bits())),
            ])
        })
        .collect();
    Tag::compound([
        ("default", encode_block(&randomizer.default)),
        ("entries", Tag::List(entries)),
    ])
}

/// Decode a saved palette strictly: a missing or malformed field is a typed error, never a default.
pub fn decode_palette(tag: &Tag) -> Result<Palette, StructureError> {
    let blocks = tag
        .get("blocks")
        .ok_or_else(|| StructureError("bettermineshafts: a palette has no blocks".into()))?;
    let randomizers = tag
        .get("randomizers")
        .ok_or_else(|| StructureError("bettermineshafts: a palette has no randomizers".into()))?;
    let decorations = tag
        .get("decorations")
        .ok_or_else(|| StructureError("bettermineshafts: a palette has no decorations".into()))?;
    let leg_variant = match tag.get("legVariant") {
        Some(Tag::String(name)) => name
            .to_string()
            .ok()
            .and_then(|name| LegVariant::from_name(&name))
            .ok_or_else(|| {
                StructureError("bettermineshafts: a saved legVariant is unknown".into())
            })?,
        _ => LegVariant::Edge,
    };
    Ok(Palette {
        replacement_rate: decode_f32(tag, "replacementRate").unwrap_or(0.6),
        leg_variant,
        decorations: runtime::DecorationChances {
            vine: decode_f32(decorations, "vine").unwrap_or(0.0),
            snow: decode_f32(decorations, "snow").unwrap_or(0.0),
            cactus: decode_f32(decorations, "cactus").unwrap_or(0.0),
            dead_bush: decode_f32(decorations, "deadBush").unwrap_or(0.0),
            mushroom: decode_f32(decorations, "mushroom").unwrap_or(0.0),
            gravel_pile: decode_f32(decorations, "gravelPile").unwrap_or(0.0),
            lush: decode_bool(decorations, "lush"),
            dripstone: decode_bool(decorations, "dripstone"),
        },
        blocks: runtime::BlockSet {
            main: decode_block(blocks, "main")?,
            support: decode_block(blocks, "support")?,
            slab: decode_block(blocks, "slab")?,
            gravel: decode_block(blocks, "gravel")?,
            stone_wall: decode_block(blocks, "stoneWall")?,
            stone_slab: decode_block(blocks, "stoneSlab")?,
            trapdoor: decode_block(blocks, "trapdoor")?,
            small_leg: decode_block(blocks, "smallLeg")?,
        },
        randomizers: runtime::RandomizerSet {
            main: decode_randomizer(randomizers, "main")?,
            floor: decode_randomizer(randomizers, "floor")?,
            brick: decode_randomizer(randomizers, "brick")?,
            leg: decode_randomizer(randomizers, "leg")?,
        },
    })
}

fn decode_block(parent: &Tag, key: &str) -> Result<BlockRef, StructureError> {
    let entry = parent
        .get(key)
        .ok_or_else(|| StructureError(format!("bettermineshafts: a palette has no block {key}")))?;
    let name = match entry.get("id") {
        Some(Tag::String(name)) => name
            .to_string()
            .map_err(|_| StructureError("bettermineshafts: a block name is not UTF-8".into()))?,
        _ => {
            return Err(StructureError(format!(
                "bettermineshafts: block {key} has no id"
            )));
        }
    };
    let mut properties = Vec::new();
    if let Some(Tag::List(list)) = entry.get("properties") {
        for property in list {
            let name = match property.get("name") {
                Some(Tag::String(value)) => value.to_string().map_err(|_| {
                    StructureError("bettermineshafts: a property name is not UTF-8".into())
                })?,
                _ => {
                    return Err(StructureError(
                        "bettermineshafts: a property has no name".into(),
                    ));
                }
            };
            let value = match property.get("value") {
                Some(Tag::String(value)) => value.to_string().map_err(|_| {
                    StructureError("bettermineshafts: a property value is not UTF-8".into())
                })?,
                _ => {
                    return Err(StructureError(
                        "bettermineshafts: a property has no value".into(),
                    ));
                }
            };
            properties.push((name, value));
        }
    }
    Ok(BlockRef { name, properties })
}

fn decode_randomizer(parent: &Tag, key: &str) -> Result<Randomizer, StructureError> {
    let entry = parent.get(key).ok_or_else(|| {
        StructureError(format!(
            "bettermineshafts: a palette has no randomizer {key}"
        ))
    })?;
    let default = decode_block(entry, "default")?;
    let mut entries = Vec::new();
    if let Some(Tag::List(list)) = entry.get("entries") {
        for weighted in list {
            let state = decode_block(weighted, "state")?;
            let probability = decode_f32(weighted, "probability").unwrap_or(0.0);
            entries.push(Weighted { state, probability });
        }
    }
    Ok(Randomizer { default, entries })
}

fn decode_f32(parent: &Tag, key: &str) -> Option<f32> {
    match parent.get(key) {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits) as f32),
        Some(Tag::Int(value)) => Some(*value as f32),
        Some(Tag::Long(value)) => Some(*value as f32),
        _ => None,
    }
}

fn decode_bool(parent: &Tag, key: &str) -> bool {
    matches!(parent.get(key), Some(Tag::Byte(value)) if *value != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{BlockSet, DecorationChances, RandomizerSet};

    fn sample_palette() -> Palette {
        let mut palette = Palette::oak_defaults();
        palette.replacement_rate = 0.4;
        palette.leg_variant = LegVariant::Inner;
        palette.decorations = DecorationChances {
            vine: 0.25,
            snow: 0.5,
            cactus: 0.75,
            dead_bush: 0.125,
            mushroom: 0.0625,
            gravel_pile: 0.2,
            lush: true,
            dripstone: false,
        };
        palette.blocks = BlockSet {
            main: BlockRef::with("minecraft:acacia_planks", &[("waterlogged", "false")]),
            support: BlockRef::new("minecraft:acacia_fence"),
            slab: BlockRef::new("minecraft:acacia_slab"),
            gravel: BlockRef::new("minecraft:gravel"),
            stone_wall: BlockRef::new("minecraft:cobblestone_wall"),
            stone_slab: BlockRef::new("minecraft:cobblestone_slab"),
            trapdoor: BlockRef::new("minecraft:acacia_trapdoor"),
            small_leg: BlockRef::with("minecraft:stripped_acacia_log", &[("axis", "y")]),
        };
        palette.randomizers = RandomizerSet {
            main: Randomizer {
                default: BlockRef::new("minecraft:acacia_planks"),
                entries: vec![
                    Weighted {
                        state: BlockRef::new("minecraft:cobblestone"),
                        probability: 0.15,
                    },
                    Weighted {
                        state: BlockRef::new("minecraft:sandstone"),
                        probability: 0.05,
                    },
                ],
            },
            floor: Randomizer {
                default: BlockRef::new("minecraft:sand"),
                entries: Vec::new(),
            },
            brick: Randomizer {
                default: BlockRef::new("minecraft:sandstone"),
                entries: Vec::new(),
            },
            leg: Randomizer {
                default: BlockRef::with("minecraft:stripped_acacia_log", &[("axis", "y")]),
                entries: Vec::new(),
            },
        };
        palette
    }

    #[test]
    fn a_palette_round_trips_through_its_saved_tag() {
        let palette = sample_palette();
        let tag = encode_palette(&palette);
        let decoded = decode_palette(&tag).expect("the encoded palette decodes");
        assert_eq!(decoded, palette);
        // Floats are saved as their bits, so the round trip is exact, not approximate.
        assert_eq!(decoded.replacement_rate, 0.4);
        assert_eq!(decoded.decorations.mushroom, 0.0625);
        assert!(decoded.decorations.lush && !decoded.decorations.dripstone);
        assert_eq!(decoded.blocks.main.property("waterlogged"), Some("false"));
    }

    #[test]
    fn a_saved_piece_box_outside_the_plausible_span_is_rejected() {
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("corridor".into()));
        tag.insert("facing".into(), Tag::String("north".into()));
        tag.insert("BB".into(), Tag::IntArray(vec![0, 0, 0, 1_000_000, 0, 0]));
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let error = piece_from_tag(&tag).expect_err("an attacker-sized box");
        assert!(error.to_string().contains("plausible"), "{error}");

        tag.insert("BB".into(), Tag::IntArray(vec![1, 0, 0, 0, 0, 0]));
        assert!(piece_from_tag(&tag).is_err(), "an inverted box");
    }

    #[test]
    fn a_saved_opening_is_clamped_to_the_piece() {
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("corridor".into()));
        tag.insert("facing".into(), Tag::String("west".into()));
        tag.insert("BB".into(), Tag::IntArray(vec![-8, -20, -24, 0, -13, 0]));
        tag.insert(
            "openings".into(),
            Tag::List(vec![
                Tag::IntArray(vec![i32::MAX, i32::MAX, 0]),
                Tag::IntArray(vec![-5, 3, 0]),
                Tag::IntArray(vec![20, 0, 0]),
            ]),
        );
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tag).expect("the piece decodes");
        let depth = spec.bounds.span_checked().expect("a valid box")[2];
        assert!(!spec.openings.is_empty());
        for opening in &spec.openings {
            assert!(opening.along >= 0 && opening.along < depth, "{opening:?}");
            assert!(opening.len > 0 && opening.along + opening.len <= depth);
        }
        assert_eq!(spec.openings.len(), 2, "an empty length is dropped");
    }

    #[test]
    fn a_saved_turn_reads_its_direction_back_and_an_old_save_without_one_still_loads() {
        // A turn piece saved at 0.2.6 carries `turn`; a piece saved before the turn
        // kind existed carries no such field and must still load (as `None`).
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("turn".into()));
        tag.insert("facing".into(), Tag::String("south".into()));
        tag.insert("turn".into(), Tag::String("left".into()));
        tag.insert("BB".into(), Tag::IntArray(vec![10, -20, 30, 14, -16, 34]));
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tag).expect("the turn piece decodes");
        assert_eq!(spec.kind, PieceKind::Turn);
        assert_eq!(spec.turn, Some(TurnDirection::Left));
        assert_eq!(
            spec.turn.map(|d| d.exit_facing(spec.facing)),
            Some(Facing::East)
        );

        // The old shape: no `turn` key at all.
        let mut old = Compound::new();
        old.insert("kind".into(), Tag::String("branch".into()));
        old.insert("facing".into(), Tag::String("south".into()));
        old.insert("BB".into(), Tag::IntArray(vec![10, -20, 30, 14, -16, 37]));
        old.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&old).expect("an old save still loads");
        assert_eq!(spec.turn, None);

        // A present but unknown direction is a typed error, not a default.
        tag.insert("turn".into(), Tag::String("backwards".into()));
        assert!(piece_from_tag(&tag).is_err(), "an unknown turn must refuse");
    }

    #[test]
    fn a_saved_intersection4_loads_from_the_old_tag_shape_with_no_new_fields() {
        // An intersection needs nothing beyond the fields every piece already
        // saved (kind/facing/depth/BB/palette): its box and facing determine
        // the 7x9x7 writer, so no new saved field is introduced and a tag in
        // the pre-intersection shape loads unchanged.
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("intersection4".into()));
        tag.insert("facing".into(), Tag::String("east".into()));
        tag.insert("depth".into(), Tag::Int(1));
        tag.insert("BB".into(), Tag::IntArray(vec![10, -23, 30, 16, -15, 36]));
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tag).expect("the intersection piece decodes");
        assert_eq!(spec.kind, PieceKind::Intersection4);
        assert_eq!(spec.facing, Facing::East);
        assert_eq!(spec.bounds.span(), runtime::INTERSECTION4_DIMS);
        assert_eq!(spec.turn, None);
    }

    #[test]
    fn a_saved_intersection5_loads_from_the_old_tag_shape_with_no_new_fields() {
        // An intersection5 needs nothing beyond the fields every piece already
        // saved (kind/facing/depth/BB/palette): its box and facing determine
        // the 5x10x5 two-floor writer, so no new saved field is introduced and
        // a tag in the pre-intersection5 shape loads unchanged.
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("intersection5".into()));
        tag.insert("facing".into(), Tag::String("north".into()));
        tag.insert("depth".into(), Tag::Int(1));
        tag.insert("BB".into(), Tag::IntArray(vec![10, -20, 30, 14, -11, 34]));
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tag).expect("the intersection5 piece decodes");
        assert_eq!(spec.kind, PieceKind::Intersection5);
        assert_eq!(spec.facing, Facing::North);
        assert_eq!(spec.bounds.span(), runtime::INTERSECTION5_DIMS);
        assert_eq!(spec.turn, None);
    }

    #[test]
    fn a_saved_ore_deposit_without_ore_type_loads_as_cobble() {
        // Upstream's `OreDeposit` saves an `OreType` int (`OreDeposit.java:79`)
        // and reads it with `compoundTag.getInt("OreType")` (`:68`), which is 0
        // (COBBLE) when the field is absent. The port's additive field must
        // therefore load a tag without it as the cobble default, never refuse.
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("ore_deposit".into()));
        tag.insert("facing".into(), Tag::String("south".into()));
        tag.insert("depth".into(), Tag::Int(1));
        tag.insert("BB".into(), Tag::IntArray(vec![10, -20, 30, 14, -16, 33]));
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tag).expect("the ore deposit piece decodes");
        assert_eq!(spec.kind.name(), "ore_deposit");
        assert_eq!(spec.bounds.span(), [5, 5, 4]);
        assert_eq!(
            spec.ore,
            Some(OreType::Cobble),
            "a missing OreType loads as cobble (upstream getInt default 0)"
        );

        // A saved ore type reads back by value, and an unknown one refuses.
        tag.insert("oreType".into(), Tag::Int(7));
        let (spec, _) = piece_from_tag(&tag).expect("the diamond deposit decodes");
        assert_eq!(spec.ore, Some(OreType::Diamond));
        tag.insert("oreType".into(), Tag::Int(99));
        assert!(
            piece_from_tag(&tag).is_err(),
            "an unknown ore type must refuse"
        );
        tag.insert("oreType".into(), Tag::String("diamond".into()));
        assert!(
            piece_from_tag(&tag).is_err(),
            "a non-int oreType must refuse"
        );

        // A pre-ore-kind tag (a branch, no oreType) still loads with no ore.
        let mut old = Compound::new();
        old.insert("kind".into(), Tag::String("branch".into()));
        old.insert("facing".into(), Tag::String("south".into()));
        old.insert("BB".into(), Tag::IntArray(vec![10, -20, 30, 14, -16, 37]));
        old.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&old).expect("an old save still loads");
        assert_eq!(spec.ore, None);
    }

    #[test]
    fn a_saved_side_room_dungeon_loads_from_the_old_tag_shape_with_no_new_fields() {
        // `SideRoomDungeon.addAdditionalSaveData` (`:45-48`) adds nothing to the
        // base piece tag, so a dungeon saves only the old keys (kind/facing/
        // depth/BB/palette/openings) and must load from that shape unchanged.
        // The room it hangs below does save one additive flag, upstream's
        // `hasDownstairs` boolean (`SideRoom.java:56-59`, read at `:47` with
        // `getBoolean`, false when absent): a room tag without it is an old
        // save and loads as no-downstairs.
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("side_room_dungeon".into()));
        tag.insert("facing".into(), Tag::String("east".into()));
        tag.insert("depth".into(), Tag::Int(1));
        tag.insert("BB".into(), Tag::IntArray(vec![10, -24, 30, 18, -21, 38]));
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tag).expect("the dungeon piece decodes");
        assert_eq!(spec.kind.name(), "side_room_dungeon");
        assert_eq!(spec.facing, Facing::East);
        assert_eq!(spec.bounds.span(), [9, 4, 9]);

        // An old room tag (no `hasDownstairs`) still loads.
        let mut room = Compound::new();
        room.insert("kind".into(), Tag::String("room".into()));
        room.insert("facing".into(), Tag::String("south".into()));
        room.insert("BB".into(), Tag::IntArray(vec![10, -20, 30, 19, -16, 34]));
        room.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&room).expect("an old room save still loads");
        assert_eq!(spec.kind.name(), "room");
        assert!(!spec.downstairs, "a missing hasDownstairs loads as false");

        // The saved flag reads back, and a non-byte value refuses typed.
        room.insert("hasDownstairs".into(), Tag::Byte(1));
        let (spec, _) = piece_from_tag(&room).expect("the downstairs room decodes");
        assert!(spec.downstairs, "hasDownstairs reads back true");
        room.insert("hasDownstairs".into(), Tag::String("yes".into()));
        assert!(
            piece_from_tag(&room).is_err(),
            "a non-byte hasDownstairs must refuse"
        );
    }

    #[test]
    fn a_saved_entrance_reads_its_tunnel_direction_back_and_an_old_save_without_one_still_loads() {
        // The entrance's `tunnel` field is additive like `turn`/`oreType`: an
        // entrance saved with a surface tunnel carries the facing it leaves by
        // (upstream's `tunnelDir`, `VerticalEntrance.java:71`); one saved before
        // the tunnel kind existed has no field and loads as no tunnel. The tunnel
        // piece itself saves no new fields — its length is its box.
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("entrance".into()));
        tag.insert("facing".into(), Tag::String("south".into()));
        tag.insert("tunnel".into(), Tag::String("east".into()));
        // A real shaft's box: floor -20 to ceiling 62 is 83 high, past the generic
        // 64 span cap — the loader must still accept the writer's own output.
        tag.insert("BB".into(), Tag::IntArray(vec![1, -20, 1, 5, 62, 5]));
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tag).expect("the entrance piece decodes");
        assert_eq!(spec.kind, PieceKind::Entrance);
        assert_eq!(spec.tunnel, Some(Facing::East));
        assert_eq!(spec.bounds.span(), [5, 83, 5]);

        // But an absurd entrance height still refuses typed.
        tag.insert("BB".into(), Tag::IntArray(vec![1, -20, 1, 5, 600, 5]));
        assert!(
            piece_from_tag(&tag).is_err(),
            "a 621-high entrance must refuse"
        );
        tag.insert("BB".into(), Tag::IntArray(vec![1, -20, 1, 5, 62, 5]));

        // The old shape: no `tunnel` key at all.
        let mut old = Compound::new();
        old.insert("kind".into(), Tag::String("entrance".into()));
        old.insert("facing".into(), Tag::String("south".into()));
        old.insert("BB".into(), Tag::IntArray(vec![1, -20, 1, 5, 62, 5]));
        old.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&old).expect("an old entrance save still loads");
        assert_eq!(spec.tunnel, None);

        // A surface-tunnel piece loads from the old keys alone (9 long here).
        let mut tunnel = Compound::new();
        tunnel.insert("kind".into(), Tag::String("surface_tunnel".into()));
        tunnel.insert("facing".into(), Tag::String("east".into()));
        tunnel.insert("BB".into(), Tag::IntArray(vec![6, 58, 1, 14, 62, 5]));
        tunnel.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, _) = piece_from_tag(&tunnel).expect("the tunnel piece decodes");
        assert_eq!(spec.kind, PieceKind::SurfaceTunnel);
        assert_eq!(spec.bounds.span(), [9, 5, 5]);
        assert_eq!(spec.tunnel, None);

        // A present but unknown direction is a typed error, not a default.
        tag.insert("tunnel".into(), Tag::String("up".into()));
        assert!(
            piece_from_tag(&tag).is_err(),
            "an unknown tunnel must refuse"
        );
        tag.insert("tunnel".into(), Tag::Int(3));
        assert!(
            piece_from_tag(&tag).is_err(),
            "a non-string tunnel must refuse"
        );
    }

    #[test]
    fn a_saved_piece_without_its_box_or_palette_is_a_typed_error_never_a_panic() {
        let empty = Compound::new();
        assert!(piece_from_tag(&empty).is_err());

        let mut no_box = Compound::new();
        no_box.insert("kind".into(), Tag::String("corridor".into()));
        no_box.insert("facing".into(), Tag::String("north".into()));
        no_box.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let error = piece_from_tag(&no_box).expect_err("no BB");
        assert!(error.to_string().contains("BB"), "{error}");

        let mut unknown = Compound::new();
        unknown.insert("kind".into(), Tag::String("staircase".into()));
        let error = piece_from_tag(&unknown).expect_err("unknown kind");
        assert!(error.to_string().contains("kind"), "{error}");
    }

    #[test]
    fn a_saved_piece_reads_its_kind_facing_box_and_openings_back() {
        let mut tag = Compound::new();
        tag.insert("kind".into(), Tag::String("corridor".into()));
        tag.insert("facing".into(), Tag::String("west".into()));
        tag.insert("depth".into(), Tag::Int(2));
        tag.insert("BB".into(), Tag::IntArray(vec![-8, -20, -24, 0, -13, 0]));
        tag.insert(
            "openings".into(),
            Tag::List(vec![Tag::IntArray(vec![4, 3, 0])]),
        );
        tag.insert("palette".into(), encode_palette(&Palette::oak_defaults()));
        let (spec, palette) = piece_from_tag(&tag).expect("the piece decodes");
        assert_eq!(spec.kind, PieceKind::Corridor);
        assert_eq!(spec.facing, Facing::West);
        assert_eq!(spec.depth, 2);
        assert_eq!(spec.bounds, Box3::new([-8, -20, -24], [0, -13, 0]));
        assert_eq!(
            spec.openings,
            vec![Opening {
                along: 4,
                len: 3,
                side: Facing::South
            }]
        );
        assert_eq!(palette, Palette::oak_defaults());
    }

    #[test]
    fn every_block_the_carried_configs_name_is_requested() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/bettermineshafts/worldgen/structure");
        let mut files = 0;
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&directory).expect("the carried structure directory") {
            let path = entry.expect("a directory entry").path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).expect("a carried structure file");
            for (index, _) in text.match_indices("\"id\": \"") {
                let rest = &text[index + 7..];
                let Some(end) = rest.find('"') else {
                    continue;
                };
                let name = &rest[..end];
                if !names.iter().any(|known| known == name) {
                    names.push(name.to_owned());
                }
            }
        }
        assert_eq!(files, 13, "the jar carries thirteen structure definitions");
        assert!(
            names.len() >= 60,
            "the configs name the variants' palettes: {}",
            names.len()
        );
        for name in names {
            assert!(
                crate::support::REQUESTED_BLOCKS.contains(&name.as_str()),
                "{name} is in a carried config but not requested at startup"
            );
        }
    }

    #[test]
    fn a_chest_minecart_payload_matches_the_pins_mineshaft_shape() {
        // The pin's own vanilla mineshaft (`mineshaft.rs:602-640`):
        // `spawn_nbt` with `HasTicked`/`Fire`, `Pos` at the block centre
        // half a block up, then the abandoned-mineshaft loot table + seed.
        let payload = Tag::Compound(minecart_payload(MinecartKind::Chest, [10, -20, 30], 4242));
        assert_eq!(
            payload.get("id"),
            Some(&Tag::String("minecraft:chest_minecart".into()))
        );
        assert_eq!(payload.get("HasTicked"), Some(&Tag::Byte(1)));
        assert_eq!(payload.get("Fire"), Some(&Tag::Short(0)));
        assert_eq!(
            payload.get("LootTable"),
            Some(&Tag::String("minecraft:chests/abandoned_mineshaft".into()))
        );
        assert_eq!(payload.get("LootTableSeed"), Some(&Tag::Long(4242)));
        let Some(Tag::List(pos)) = payload.get("Pos") else {
            panic!("a minecart payload carries Pos: {payload:?}");
        };
        let coords: Vec<f64> = pos
            .iter()
            .map(|tag| match tag {
                Tag::Double(bits) => f64::from_bits(*bits),
                other => panic!("Pos entries are doubles: {other:?}"),
            })
            .collect();
        assert_eq!(coords, vec![10.5, -19.5, 30.5]);
        // A TNT cart carries no loot table.
        let tnt = Tag::Compound(minecart_payload(MinecartKind::Tnt, [10, -20, 30], 4242));
        assert_eq!(
            tnt.get("id"),
            Some(&Tag::String("minecraft:tnt_minecart".into()))
        );
        assert!(
            tnt.get("LootTable").is_none(),
            "a TNT cart has no loot: {tnt:?}"
        );
    }

    #[test]
    fn a_furnace_payload_carries_its_coal_in_slot_one() {
        // `SideRoom.java:122-138`: slot 1 holds `nextInt(33)` coal; the saved
        // item shape is `{Slot, id, count}` (`encode_items` at the pin).
        let payload = Tag::Compound(furnace_payload(7));
        assert_eq!(
            payload.get("id"),
            Some(&Tag::String("minecraft:furnace".into()))
        );
        let Some(Tag::List(items)) = payload.get("Items") else {
            panic!("a loaded furnace carries Items: {payload:?}");
        };
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.get("Slot"), Some(&Tag::Byte(1)));
        assert_eq!(item.get("id"), Some(&Tag::String("minecraft:coal".into())));
        assert_eq!(item.get("count"), Some(&Tag::Int(7)));
        // A zero roll is an empty slot, exactly upstream's `ItemStack(COAL, 0)`.
        let empty = Tag::Compound(furnace_payload(0));
        assert_eq!(empty.get("Items"), Some(&Tag::List(Vec::new())));
    }

    #[test]
    fn a_loot_container_payload_carries_its_table_and_seed() {
        // The shared shape behind the zombie barrel, the dungeon chests and
        // the workstation room's barrel.
        let payload = Tag::Compound(loot_container_payload("minecraft:barrel", 99));
        assert_eq!(
            payload.get("id"),
            Some(&Tag::String("minecraft:barrel".into()))
        );
        assert_eq!(
            payload.get("LootTable"),
            Some(&Tag::String("minecraft:chests/abandoned_mineshaft".into()))
        );
        assert_eq!(payload.get("LootTableSeed"), Some(&Tag::Long(99)));
    }
}
