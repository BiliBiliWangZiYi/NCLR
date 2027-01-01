//! Pure domain rules for Macaw's Furniture (`mcwfurnitures`).
//!
//! Zero Horizon types — unit-tested standalone in `tests/logic`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "mcwfurnitures";

/// Vanilla container size of every Macaw's Furniture storage block (`StorageTileEntity`).
pub const STORAGE_SLOTS: usize = 27;

/// Hardness & blast resistance matching `BlockInit` (`strength(2.0f, 2.3f)`).
pub const FURNITURE_HARDNESS: f32 = 2.0;
pub const FURNITURE_RESISTANCE: f32 = 2.3;

/// Vanilla sound events used for opening/closing storage furniture blocks.
pub const SOUND_CABINET_OPEN: &str = "minecraft:block.barrel.open";
pub const SOUND_CABINET_CLOSE: &str = "minecraft:block.barrel.close";
pub const SOUND_DRAWER_OPEN: &str = "minecraft:block.chest.open";
pub const SOUND_DRAWER_CLOSE: &str = "minecraft:block.chest.close";

/// Vanilla particle emitted when turning on a `SinkCounter` faucet.
pub const SINK_PARTICLE: &str = "minecraft:falling_dripstone_water";
pub const SINK_PARTICLE_COUNT: i32 = 20;

/// All 10 wood species supported by Macaw's Furniture 3.4.1.
pub const WOODS: [&str; 10] = [
    "oak", "birch", "spruce", "jungle", "acacia", "dark_oak", "crimson", "warped", "mangrove",
    "cherry",
];

/// All 16 dye colors for couches and chaises.
pub const COLORS: [&str; 16] = [
    "white",
    "light_gray",
    "gray",
    "black",
    "brown",
    "red",
    "orange",
    "yellow",
    "lime",
    "green",
    "cyan",
    "light_blue",
    "blue",
    "purple",
    "magenta",
    "pink",
];

/// Standalone crafting items (no block).
pub const CRAFTING_ITEMS: [&str; 2] = ["cabinet_door", "cabinet_drawer"];

/// Horizontal cardinal direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    North,
    East,
    South,
    West,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    /// Serialized lowercase blockstate property name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Dir::North => "north",
            Dir::East => "east",
            Dir::South => "south",
            Dir::West => "west",
        }
    }

    /// Parse from blockstate property string.
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "north" => Some(Dir::North),
            "east" => Some(Dir::East),
            "south" => Some(Dir::South),
            "west" => Some(Dir::West),
            _ => None,
        }
    }

    /// Derive horizontal facing from player yaw (degrees, vanilla convention: 0=south, 90=west, 180=north, 270=east).
    pub fn from_yaw(yaw: f32) -> Self {
        let mut y = yaw % 360.0;
        if y < 0.0 {
            y += 360.0;
        }
        if !(45.0..315.0).contains(&y) {
            Dir::South
        } else if y < 135.0 {
            Dir::West
        } else if y < 225.0 {
            Dir::North
        } else {
            Dir::East
        }
    }

    /// Rotate 90 degrees clockwise (looking down from above).
    pub const fn clockwise(self) -> Self {
        match self {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            Dir::West => Dir::North,
        }
    }

    /// Opposite horizontal direction.
    pub const fn opposite(self) -> Self {
        match self {
            Dir::North => Dir::South,
            Dir::East => Dir::West,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
        }
    }

    /// Desk two-axis mapping (`Desk.getStateForPlacement`): N/S -> East, E/W -> North.
    pub const fn desk_axis(self) -> Self {
        match self {
            Dir::North | Dir::South => Dir::East,
            Dir::East | Dir::West => Dir::North,
        }
    }

    /// Unit (dx, dz) step matching vanilla `Direction.getStepX/Z`.
    pub const fn step_xz(self) -> (i32, i32) {
        match self {
            Dir::North => (0, -1),
            Dir::East => (1, 0),
            Dir::South => (0, 1),
            Dir::West => (-1, 0),
        }
    }
}

/// Which of the 11 blockstate property signatures a furniture kind declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StateSchema {
    /// No properties (`stool_chair`, `chaise`).
    None,
    /// `facing={n,e,s,w}` (`chair`, `modern_chair`, `striped_chair`, `counter`, `drawer_counter`, `double_drawer_counter`, `double_kitchen_cabinet`, `glass_kitchen_cabinet`).
    Facing,
    /// `facing={n,e,s,w}, hinge={left,right}` (`cupboard_counter`, `kitchen_cabinet`).
    FacingHinge,
    /// `facing={n,e,s,w}, water={false,true}` (`kitchen_sink`).
    FacingWater,
    /// `facing={n,e,s,w}, connection={base,bottom,middle,top}` (`double_wardrobe`, `bookshelf`).
    Tall,
    /// `facing={n,e,s,w}, connection={base,bottom,middle,top}, hinge={left,right}` (`wardrobe`, `modern_wardrobe`, `bookshelf_cupboard`).
    TallHinge,
    /// `facing={n,e,s,w}, connection={left,middle,right,single}` (`drawer`, `double_drawer`, `bookshelf_drawer`, `lower_bookshelf_drawer`, `large_drawer`, `lower_triple_drawer`, `triple_drawer`).
    Wide,
    /// `facing={east,north}, connection={left,middle,right,single}` (`desk`, `covered_desk`, `modern_desk`).
    Desk,
    /// `connection={center,with_leg}` (`coffee_table`).
    CoffeeTable,
    /// `north,east,south,west={false,true}` (`table`, `end_table`, `glass_table`).
    Table4,
    /// `facing={n,e,s,w}, shape={left,left_corner,middle,right,right_corner,single}` (`couch`).
    Couch,
}

/// How `facing` is computed from the placing player's horizontal direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FacingRule {
    None,
    /// `FurnitureObject`: `player_dir.clockwise()`.
    Clockwise,
    /// `ModernChair` / `ClassicChair` / `StripedChair`: `player_dir.opposite()`.
    Opposite,
    /// `Counter`: `player_dir`.
    Same,
    /// `Desk`: `N/S -> East, E/W -> North`.
    DeskAxis,
}

/// Sound group played when opening/closing a storage furniture block (`StorageTileEntity$1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageSound {
    Cabinet,
    Drawer,
}

impl StorageSound {
    pub const fn open_sound(self) -> &'static str {
        match self {
            StorageSound::Cabinet => SOUND_CABINET_OPEN,
            StorageSound::Drawer => SOUND_DRAWER_OPEN,
        }
    }

    pub const fn close_sound(self) -> &'static str {
        match self {
            StorageSound::Cabinet => SOUND_CABINET_CLOSE,
            StorageSound::Drawer => SOUND_DRAWER_CLOSE,
        }
    }
}

/// Specification for one furniture kind (suffix).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FurnitureKind {
    pub suffix: &'static str,
    pub schema: StateSchema,
    pub facing_rule: FacingRule,
    pub storage: Option<StorageSound>,
    pub seat_height: Option<f64>,
    pub is_sink: bool,
    pub is_wool: bool,
}

/// All 31 wooden furniture kinds (x20 wood variants = 620 blocks).
pub const WOOD_KINDS: [FurnitureKind; 31] = [
    // Tall wardrobes & bookshelves (5 x 20 = 100)
    FurnitureKind { suffix: "wardrobe", schema: StateSchema::TallHinge, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "modern_wardrobe", schema: StateSchema::TallHinge, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "double_wardrobe", schema: StateSchema::Tall, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "bookshelf", schema: StateSchema::Tall, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "bookshelf_cupboard", schema: StateSchema::TallHinge, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    // Wide drawers (7 x 20 = 140)
    FurnitureKind { suffix: "drawer", schema: StateSchema::Wide, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "double_drawer", schema: StateSchema::Wide, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "bookshelf_drawer", schema: StateSchema::Wide, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "lower_bookshelf_drawer", schema: StateSchema::Wide, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "large_drawer", schema: StateSchema::Wide, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "lower_triple_drawer", schema: StateSchema::Wide, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "triple_drawer", schema: StateSchema::Wide, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    // Desks (3 x 20 = 60)
    FurnitureKind { suffix: "desk", schema: StateSchema::Desk, facing_rule: FacingRule::DeskAxis, storage: None, seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "covered_desk", schema: StateSchema::Desk, facing_rule: FacingRule::DeskAxis, storage: None, seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "modern_desk", schema: StateSchema::Desk, facing_rule: FacingRule::DeskAxis, storage: None, seat_height: None, is_sink: false, is_wool: false },
    // Tables (4 x 20 = 80)
    FurnitureKind { suffix: "table", schema: StateSchema::Table4, facing_rule: FacingRule::None, storage: None, seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "end_table", schema: StateSchema::Table4, facing_rule: FacingRule::None, storage: None, seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "coffee_table", schema: StateSchema::CoffeeTable, facing_rule: FacingRule::None, storage: None, seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "glass_table", schema: StateSchema::Table4, facing_rule: FacingRule::None, storage: None, seat_height: None, is_sink: false, is_wool: false },
    // Chairs (4 x 20 = 80)
    FurnitureKind { suffix: "chair", schema: StateSchema::Facing, facing_rule: FacingRule::Opposite, storage: None, seat_height: Some(0.4), is_sink: false, is_wool: false },
    FurnitureKind { suffix: "modern_chair", schema: StateSchema::Facing, facing_rule: FacingRule::Opposite, storage: None, seat_height: Some(0.4), is_sink: false, is_wool: false },
    FurnitureKind { suffix: "striped_chair", schema: StateSchema::Facing, facing_rule: FacingRule::Opposite, storage: None, seat_height: Some(0.4), is_sink: false, is_wool: false },
    FurnitureKind { suffix: "stool_chair", schema: StateSchema::None, facing_rule: FacingRule::None, storage: None, seat_height: Some(0.3), is_sink: false, is_wool: false },
    // Kitchen counters & cabinets (8 x 20 = 160)
    FurnitureKind { suffix: "counter", schema: StateSchema::Facing, facing_rule: FacingRule::Same, storage: None, seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "drawer_counter", schema: StateSchema::Facing, facing_rule: FacingRule::Same, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "double_drawer_counter", schema: StateSchema::Facing, facing_rule: FacingRule::Same, storage: Some(StorageSound::Drawer), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "cupboard_counter", schema: StateSchema::FacingHinge, facing_rule: FacingRule::Same, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "kitchen_cabinet", schema: StateSchema::FacingHinge, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "double_kitchen_cabinet", schema: StateSchema::Facing, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "glass_kitchen_cabinet", schema: StateSchema::Facing, facing_rule: FacingRule::Clockwise, storage: Some(StorageSound::Cabinet), seat_height: None, is_sink: false, is_wool: false },
    FurnitureKind { suffix: "kitchen_sink", schema: StateSchema::FacingWater, facing_rule: FacingRule::Same, storage: None, seat_height: None, is_sink: true, is_wool: false },
];

/// Wool couch kind (x16 colors = 16 blocks).
pub const COUCH_KIND: FurnitureKind = FurnitureKind {
    suffix: "couch",
    schema: StateSchema::Couch,
    facing_rule: FacingRule::Clockwise,
    storage: None,
    seat_height: Some(0.7),
    is_sink: false,
    is_wool: true,
};

/// Wool chaise kind (x16 colors = 16 blocks).
pub const CHAISE_KIND: FurnitureKind = FurnitureKind {
    suffix: "chaise",
    schema: StateSchema::None,
    facing_rule: FacingRule::None,
    storage: None,
    seat_height: Some(0.3),
    is_sink: false,
    is_wool: true,
};

/// One concrete block entry in the catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockSpec {
    /// Full namespaced id (`mcwfurnitures:<path>`).
    pub id: String,
    /// Vanilla template block (zero state properties, matching material/map color/flammability).
    pub template: String,
    /// Real vanilla block ID providing sounds.
    pub sounds: &'static str,
    /// Kind metadata.
    pub kind: FurnitureKind,
}

/// Generate the complete deterministic catalog of all 652 furniture blocks.
pub fn all_blocks() -> Vec<BlockSpec> {
    let mut out = Vec::with_capacity(652);
    for wood in WOODS {
        let template = format!("minecraft:{wood}_planks");
        for stripped in [false, true] {
            let prefix = if stripped { format!("stripped_{wood}") } else { wood.to_string() };
            for kind in WOOD_KINDS {
                out.push(BlockSpec {
                    id: format!("{MOD_ID}:{prefix}_{}", kind.suffix),
                    template: template.clone(),
                    sounds: "minecraft:oak_planks",
                    kind,
                });
            }
        }
    }
    for color in COLORS {
        let template = format!("minecraft:{color}_wool");
        for kind in [COUCH_KIND, CHAISE_KIND] {
            out.push(BlockSpec {
                id: format!("{MOD_ID}:{color}_{}", kind.suffix),
                template: template.clone(),
                sounds: "minecraft:white_wool",
                kind,
            });
        }
    }
    out
}

/// Look up a `FurnitureKind` from a full block ID (`mcwfurnitures:...`) or bare path.
pub fn kind_for_block_id(block_id: &str) -> Option<FurnitureKind> {
    let path = block_id.strip_prefix("mcwfurnitures:").unwrap_or(block_id);
    if path.ends_with("_couch") {
        let color = path.strip_suffix("_couch")?;
        return COLORS.contains(&color).then_some(COUCH_KIND);
    }
    if path.ends_with("_chaise") {
        let color = path.strip_suffix("_chaise")?;
        return COLORS.contains(&color).then_some(CHAISE_KIND);
    }
    let rest = path.strip_prefix("stripped_").unwrap_or(path);
    for wood in WOODS {
        if let Some(after) = rest.strip_prefix(wood).and_then(|s| s.strip_prefix('_')) {
            return WOOD_KINDS.iter().copied().find(|k| k.suffix == after);
        }
    }
    None
}

/// Compute `facing` when placing a block with `rule`.
pub fn placement_facing(rule: FacingRule, player_dir: Dir) -> Option<Dir> {
    match rule {
        FacingRule::None => None,
        FacingRule::Clockwise => Some(player_dir.clockwise()),
        FacingRule::Opposite => Some(player_dir.opposite()),
        FacingRule::Same => Some(player_dir),
        FacingRule::DeskAxis => Some(player_dir.desk_axis()),
    }
}

/// `TallFurniture.getConnectionStatus(same_above, same_below)`.
pub const fn tall_connection(same_above: bool, same_below: bool) -> &'static str {
    match (same_above, same_below) {
        (true, true) => "middle",
        (true, false) => "bottom",
        (false, true) => "top",
        (false, false) => "base",
    }
}

/// `TallFurnitureHinge.getHinge` / `CabinetHinge.getHinge`.
/// `local_x`, `local_z` are click offsets inside `[0.0, 1.0)`.
pub fn hinge_side(player_dir: Dir, local_x: f64, local_z: f64) -> &'static str {
    let (dx, dz) = player_dir.step_xz();
    if (dx < 0 && local_z < 0.5)
        || (dx > 0 && local_z > 0.5)
        || (dz < 0 && local_x > 0.5)
        || (dz > 0 && local_x < 0.5)
    {
        "right"
    } else {
        "left"
    }
}

/// `WideFurniture.getConnectionStatus(facing, n, e, s, w)`.
pub const fn wide_connection(facing: Dir, n: bool, e: bool, s: bool, w: bool) -> &'static str {
    match facing {
        Dir::North => match (n, e, s, w) {
            (true, false, true, false) => "middle",
            (false, false, true, false) => "right",
            (true, false, false, false) => "left",
            _ => "single",
        },
        Dir::South => match (n, e, s, w) {
            (true, false, true, false) => "middle",
            (false, false, true, false) => "left",
            (true, false, false, false) => "right",
            _ => "single",
        },
        Dir::East => match (n, e, s, w) {
            (false, true, false, true) => "middle",
            (false, true, false, false) => "left",
            (false, false, false, true) => "right",
            _ => "single",
        },
        Dir::West => match (n, e, s, w) {
            (false, true, false, true) => "middle",
            (false, true, false, false) => "right",
            (false, false, false, true) => "left",
            _ => "single",
        },
    }
}

/// `Desk.getConnectionStatus(facing, n, e, s, w)`.
pub const fn desk_connection(facing: Dir, n: bool, e: bool, s: bool, w: bool) -> &'static str {
    match facing {
        Dir::North => match (n, e, s, w) {
            (true, false, true, false) => "middle",
            (false, false, true, false) => "right",
            (true, false, false, false) => "left",
            _ => "single",
        },
        Dir::East => match (n, e, s, w) {
            (false, true, false, true) => "middle",
            (false, true, false, false) => "left",
            (false, false, false, true) => "right",
            _ => "single",
        },
        _ => "single",
    }
}

/// `Table.getConnectionStatus(n, e, s, w)` for coffee tables.
pub const fn coffee_table_connection(n: bool, e: bool, s: bool, w: bool) -> &'static str {
    if (n && s) || (e && w) {
        "center"
    } else {
        "with_leg"
    }
}

/// `Couch.getCouchShape(facing, n, e, s, w)`.
pub const fn couch_shape(facing: Dir, n: bool, e: bool, s: bool, w: bool) -> &'static str {
    match facing {
        Dir::North => {
            if !n && !s {
                "single"
            } else if n && s {
                "middle"
            } else if !n && s && !e && !w {
                "left"
            } else if n && !s && !e && !w {
                "right"
            } else if n && !s && e {
                "left_corner"
            } else if !n && s && e {
                "right_corner"
            } else {
                "single"
            }
        }
        Dir::East => {
            if !e && !w {
                "single"
            } else if e && w {
                "middle"
            } else if !e && w && !n && !s {
                "left"
            } else if e && !w && !n && !s {
                "right"
            } else if e && !w && s {
                "left_corner"
            } else if !e && w && s {
                "right_corner"
            } else {
                "single"
            }
        }
        Dir::South => {
            if !n && !s {
                "single"
            } else if n && s {
                "middle"
            } else if n && !s && !e && !w {
                "left"
            } else if !n && s && !e && !w {
                "right"
            } else if !n && s && w {
                "left_corner"
            } else if n && !s && w {
                "right_corner"
            } else {
                "single"
            }
        }
        Dir::West => {
            if !e && !w {
                "single"
            } else if e && w {
                "middle"
            } else if e && !w && !n && !s {
                "left"
            } else if !e && w && !n && !s {
                "right"
            } else if !e && w && n {
                "left_corner"
            } else if e && !w && n {
                "right_corner"
            } else {
                "single"
            }
        }
    }
}

/// Outcome of right-clicking a `SinkCounter` (`kitchen_sink`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SinkAction {
    pub new_water: bool,
    pub sound: &'static str,
    pub consume_held: bool,
    pub give_item: Option<&'static str>,
    pub give_water_potion: bool,
    pub emit_particles: bool,
}

/// Exact `SinkCounter.useItemOn` decision table.
pub fn sink_interaction(has_water: bool, held_item_id: Option<&str>, is_creative: bool) -> SinkAction {
    match (held_item_id, has_water) {
        (Some("minecraft:water_bucket"), false) => SinkAction {
            new_water: true,
            sound: "minecraft:item.bucket.empty",
            consume_held: !is_creative,
            give_item: if is_creative { None } else { Some("minecraft:bucket") },
            give_water_potion: false,
            emit_particles: false,
        },
        (Some("minecraft:bucket"), true) => SinkAction {
            new_water: false,
            sound: "minecraft:item.bucket.fill",
            consume_held: !is_creative,
            give_item: if is_creative { None } else { Some("minecraft:water_bucket") },
            give_water_potion: false,
            emit_particles: false,
        },
        (Some("minecraft:glass_bottle"), true) => SinkAction {
            new_water: false,
            sound: "minecraft:item.bottle.fill",
            consume_held: !is_creative,
            give_item: None,
            give_water_potion: !is_creative,
            emit_particles: false,
        },
        _ => SinkAction {
            new_water: !has_water,
            sound: "minecraft:item.bucket.empty",
            consume_held: false,
            give_item: None,
            give_water_potion: false,
            emit_particles: !has_water,
        },
    }
}

/// Faucet spout particle position matching `SinkCounter.useItemOn` offsets.
pub fn sink_spout_pos(pos: [i32; 3], facing: Dir) -> [f64; 3] {
    let mut x = f64::from(pos[0]) + 0.5;
    let y = f64::from(pos[1]) + 1.0;
    let mut z = f64::from(pos[2]) + 0.5;
    match facing {
        Dir::North => z -= 0.1,
        Dir::South => z += 0.1,
        Dir::East => x += 0.1,
        Dir::West => x -= 0.1,
    }
    [x, y, z]
}

/// Seat entity Y coordinate for a block at `block_y`.
pub fn seat_entity_y(block_y: i32, seat_height: f64) -> f64 {
    f64::from(block_y) + seat_height
}

/// Slot GUI coordinates `(x, y)` for the 27-slot (3x9) furniture storage menu.
pub fn storage_slot_pos(index: usize) -> [f32; 2] {
    let col = (index % 9) as f32;
    let row = (index / 9) as f32;
    [8.0 + col * 18.0, 18.0 + row * 18.0]
}

/// Summary statistics for `/mcwfurnitures info`.
pub fn catalog_summary() -> (usize, usize, usize, usize, usize) {
    let blocks = all_blocks();
    let storage = blocks.iter().filter(|b| b.kind.storage.is_some()).count();
    let sittable = blocks.iter().filter(|b| b.kind.seat_height.is_some()).count();
    let sinks = blocks.iter().filter(|b| b.kind.is_sink).count();
    (blocks.len(), blocks.len() + CRAFTING_ITEMS.len(), storage, sittable, sinks)
}

/// Check if an identifier is valid lowercase namespaced/plain format.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}
