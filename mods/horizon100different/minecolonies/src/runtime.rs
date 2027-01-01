// MineColonies slice 1: the colony rules — founding, radius, the citizen roster, the farmer
// job's step and the colony record's fields.
//
// Pure: no world, no game types, no I/O. `cargo test` exercises it without staging Horizon,
// and the same source is injected into the game as `crate::game::minecolonies`.
//
// Every constant carries the upstream place it was read from (`../../FINDINGS.md` has the
// table).

use std::collections::BTreeMap;
use std::fmt;

/// Blocks in a chunk; every colony distance is counted in chunks upstream.
pub const BLOCKS_PER_CHUNK: i32 = 16;
/// `ServerConfiguration.minColonyDistance` default 8 (`ServerConfiguration.java:165`).
pub const MIN_COLONY_DISTANCE_CHUNKS: i32 = 8;
/// `ServerConfiguration.initialColonySize` default 4 (`ServerConfiguration.java:166`).
pub const INITIAL_COLONY_SIZE_CHUNKS: i32 = 4;
/// `ServerConfiguration.maxColonySize` default 20 (`ServerConfiguration.java:164`).
pub const MAX_COLONY_SIZE_CHUNKS: i32 = 20;
/// The highest building level: upstream's buildings are levels 1-5 (`AbstractBuilding`).
pub const MAX_BUILDING_LEVEL: i32 = 5;
/// The rename field's `maxlength` (`windowtownhallnameentry.xml`).
pub const MAX_NAME_CHARS: usize = 25;
/// `EntityAIWorkFarmer.DEFAULT_DELAY`, at skill 0 (`EntityAIWorkFarmer.java:85`).
pub const FARMER_DELAY_TICKS: u64 = 40;
/// A worker harvests what it can reach without taking another step.
pub const FARMER_REACH: f64 = 2.5;
/// The farmer's stride per work tick, in blocks: a walk, not a teleport across the field.
pub const FARMER_STRIDE: f64 = 0.6;
/// Upstream's per-job delay has the farmer's shape, `max(1, 40 - skill / 2)`
/// (`EntityAIWorkFarmer.java:85,692`); this slice runs every job at skill 0, so a lumberjack
/// steps once per 40 ticks on its own phase, like the farmer.
pub const LUMBERJACK_DELAY_TICKS: u64 = 40;
/// The miner's work tick: the same 40 ticks at skill 0.
pub const MINER_DELAY_TICKS: u64 = 40;
/// The guard's work tick: the same 40 ticks at skill 0.
pub const GUARD_DELAY_TICKS: u64 = 40;
/// The cook's work tick: the same 40 ticks at skill 0.
pub const COOK_DELAY_TICKS: u64 = 40;
/// The sawmill's work tick: the same 40 ticks at skill 0.
pub const SAWMILL_DELAY_TICKS: u64 = 40;
/// The stonemason's work tick: the same 40 ticks at skill 0.
pub const STONEMASON_DELAY_TICKS: u64 = 40;
/// The builder's work tick: the same 40 ticks at skill 0.
pub const BUILDER_DELAY_TICKS: u64 = 40;
/// A builder acts on a hut it can reach without taking another step (the farmer's shape).
pub const BUILDER_REACH: f64 = 2.5;
/// The builder's stride per work tick, in blocks.
pub const BUILDER_STRIDE: f64 = 0.6;
/// How far around itself a builder looks for a hut to raise; the colony's own radius is
/// checked too.
pub const BUILDER_SEARCH: i32 = 16;
/// The courier's work tick: the same 40 ticks at skill 0 (`EntityAIWorkDeliveryman`).
pub const DELIVERYMAN_DELAY_TICKS: u64 = 40;
/// A courier hands an item over to a citizen it can reach without another step (the farmer's
/// shape).
pub const DELIVERY_REACH: f64 = 2.5;
/// The courier's stride per work tick, in blocks.
pub const DELIVERY_STRIDE: f64 = 0.6;
/// The wall blocks one ring takes: the hut's own block, one per build step.
pub const BUILD_STEPS: u32 = 8;
/// The ring's offsets from the hut block: its eight horizontal neighbours, in the order the
/// build steps fill them (clockwise from east). The ring is the port's own documented deviation
/// for the jar's `blueprints/**`, which are All Rights Reserved art and are never carried.
pub const BUILD_RING: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
/// A lumberjack acts on a log it can reach without taking another step (the farmer's shape).
pub const LUMBERJACK_REACH: f64 = 2.5;
/// The lumberjack's stride per work tick, in blocks.
pub const LUMBERJACK_STRIDE: f64 = 0.6;
/// How far around itself a lumberjack looks for a log; the colony's own radius is checked too.
pub const LUMBERJACK_SEARCH: i32 = 16;
/// How far above the first log a tree's cluster is followed.
pub const TREE_REACH_UP: i32 = 32;
/// How far below it the cluster is followed (a trunk may start in a hole).
pub const TREE_REACH_DOWN: i32 = 8;
/// A guard strikes a mob it can reach without taking another step (the farmer's shape).
pub const GUARD_REACH: f64 = 2.5;
/// The guard's stride per work tick, in blocks.
pub const GUARD_STRIDE: f64 = 0.6;
/// How far around itself a guard looks for a hostile mob; the colony's own radius is checked too.
pub const GUARD_SEARCH: i32 = 16;
/// How far above or below it a guard sees a mob: one beside it on the floor, not one on a roof.
pub const GUARD_HEIGHT: i32 = 2;
/// One iron-sword hit: vanilla's base attack damage (1) plus the iron sword's +5 modifier
/// (`minecraft:iron_sword`, 26.3's `items.json`).
pub const GUARD_DAMAGE: f32 = 6.0;
/// The most logs one cluster may hold, so a wall of logs cannot make one work tick scan a forest.
pub const MAX_TREE_LOGS: usize = 64;
/// The empty block.
pub const AIR: &str = "minecraft:air";
/// The one block a miner never breaks.
pub const BEDROCK: &str = "minecraft:bedrock";

/// The town hall block (`BlockHutTownHall.getHutName`, `blockhuttownhall`).
pub const TOWN_HALL: &str = "minecolonies:blockhuttownhall";
/// The farmer's hut block: a farmer works only where the colony has its building.
pub const FARMER_HUT: &str = "minecolonies:blockhutfarmer";
/// The lumberjack's hut block (`block.minecolonies.blockhutlumberjack`, which upstream's lang
/// labels *Forester's Hut*): the building a lumberjack's job needs.
pub const LUMBERJACK_HUT: &str = "minecolonies:blockhutlumberjack";
/// The mine block (`block.minecolonies.blockhutminer`, *Mine*): the building a miner's job needs.
pub const MINER_HUT: &str = "minecolonies:blockhutminer";
/// The guard tower (`block.minecolonies.blockhutguardtower`, *Guard Tower*): the building a
/// guard's job needs.
pub const GUARD_HUT: &str = "minecolonies:blockhutguardtower";
/// The dining hall (`block.minecolonies.blockhutcook`, upstream's *Dining Hall*): the building a
/// cook's job needs.
pub const COOK_HUT: &str = "minecolonies:blockhutcook";
/// The sawmill (`block.minecolonies.blockhutsawmill`): the building a sawmill's job needs.
///
/// Upstream has **no single crafter hut**: `AbstractJobCrafter` is the base class of the
/// sawmill, the stonemason, the blacksmith and the other crafting jobs, and there is no
/// `blockhutcrafter` block and no `crafter` job id in the jar. The sawmill is the first crafter
/// the game's own tutorial builds (*"Build the Sawmill to start your crafting experience"*), so
/// it is the family's representative here.
pub const SAWMILL_HUT: &str = "minecolonies:blockhutsawmill";
/// The stonemason's hut (`block.minecolonies.blockhutstonemason`, *Stonemason's Hut*): the
/// crafter family's second hut, whose own recipes are the two-input ones.
pub const STONEMASON_HUT: &str = "minecolonies:blockhutstonemason";
/// The Courier's Hut (`block.minecolonies.blockhutdeliveryman`, *Courier's Hut*): the building
/// the deliveryman job needs (`BuildingDeliveryman`, `JobDeliveryman` in the jar).
pub const DELIVERYMAN_HUT: &str = "minecolonies:blockhutdeliveryman";
/// The Warehouse (`block.minecolonies.blockhutwarehouse`, *Warehouse*): no job is assigned to
/// it, but the colony's couriers use it as a second store
/// (`com.minecolonies.coremod.info.warehouse.0`: *"There are no workers assigned to the
/// Warehouse, but Couriers use the Warehouse."*).
pub const WAREHOUSE_HUT: &str = "minecolonies:blockhutwarehouse";
/// The Warehouse's item slots: one rack row per level in spirit, but this port carries a fixed
/// store (three rows of nine), the same size as a request window.
pub const WAREHOUSE_SLOTS: usize = 27;
/// The Warehouse's own menu type, declared in `data/minecolonies/horizon/menu/warehouse.json`:
/// the window a player opens on the block (upstream's `WarehouseOptionsModuleWindow` over the
/// racks).
pub const WAREHOUSE_MENU_ID: &str = "minecolonies:warehouse";
/// The Warehouse menu's container slots: the racks' own count, so the window shows every slot
/// the courier can reach.
pub const WAREHOUSE_MENU_SLOTS: usize = WAREHOUSE_SLOTS;
/// Every hut this port carries: the block-entity registration, the marker's check and the break
/// handler all read this one list, so a new job's building is added in one place.
pub const HUTS: [&str; 9] = [
    FARMER_HUT,
    LUMBERJACK_HUT,
    MINER_HUT,
    GUARD_HUT,
    COOK_HUT,
    SAWMILL_HUT,
    STONEMASON_HUT,
    DELIVERYMAN_HUT,
    WAREHOUSE_HUT,
];
/// The lumberjack's trade tool: an axe (`com.minecolonies.coremod.tooltype.axe`), at the iron
/// tier the port's requests name. The lumberjack's hut recipe puts a *wooden* axe in the trade's
/// tool slot; a tool request names one item, and the port carries one tier.
pub const LUMBERJACK_TOOL: &str = "minecraft:iron_axe";
/// The miner's trade tool: a pickaxe (`com.minecolonies.coremod.tooltype.pickaxe`), the same
/// tier rule as the lumberjack's.
pub const MINER_TOOL: &str = "minecraft:iron_pickaxe";
/// The guard's trade tool: a sword (`com.minecolonies.coremod.tooltype.sword`), the same iron tier.
pub const GUARD_TOOL: &str = "minecraft:iron_sword";
/// The farmer's trade tool: the scythe this port carries. Upstream's request system asks for a
/// tool class; the port's farmer harvests with its own scythe, which is the item's first
/// behaviour.
pub const FARMER_TOOL: &str = "minecolonies:scythe";
/// The blade of the scythe's carried recipe (`data/minecolonies/recipe/scythe.json`: `I`).
pub const IRON_INGOT: &str = "minecraft:iron_ingot";
/// The shaft of the scythe's carried recipe (the same file: `S`).
pub const STICK: &str = "minecraft:stick";
/// A citizen's full saturation: 60 (`ICitizenData.MAX_SATURATION`). A new citizen starts full
/// (`CitizenData.java:526`) and the value saves with the citizen (`TAG_SATURATION`, `:1337`,
/// `:1460`).
pub const MAX_SATURATION: u8 = 60;
/// Saturation one work tick spends. Upstream spends 0.3 per 1200 idle ticks plus a per-action
/// cost (`CitizenConstants.SATURATION_DECREASE_AFTER = 1200`,
/// `AbstractEntityCitizen.decreaseSaturationForAction`); this slice spends one whole point on the
/// citizen's own work tick and states that as its rule (`notes.md`).
pub const SATURATION_STEP: u8 = 1;
/// A colony's full happiness: 10 (`HappinessConstants.MAX_HAPPINESS`). Upstream derives the
/// town hall's overall happiness as the average of its citizens' weighted modifier values
/// (`Colony.getOverallHappiness`, `CitizenHappinessHandler`); this slice keeps one colony mood,
/// moved by its citizens' hunger and meals, and reads it back from the saved record.
pub const MAX_HAPPINESS: u8 = 10;
/// The waves one colony raid runs. Upstream's raids are a series of waves of raiders that
/// attack a colony (`RaidManager`, the raid events under `core/colony/events/raid/`); this
/// slice runs three, the number the game's own raid bar counts on easy.
pub const RAID_WAVES: u32 = 3;
/// The raiders one wave brings. Upstream's raider entities are the mod's own types with their
/// own models, which are jar art this port may not carry, so a wave is a vanilla monster.
pub const RAID_WAVE_SIZE: u32 = 3;
/// How a colony without a raid reads in `colony info` and the raid command.
pub const NO_RAID: &str = "no raid";
/// The food a hungry citizen asks its colony for. Upstream's request names a food class with a
/// minimum nutrition (`api/colony/requestsystem/requestable/Food.java`,
/// `StandardRequests$FoodRequest`); a colony that carries one depth names one item, as the tool
/// request does.
pub const FOOD: &str = "minecraft:bread";
/// The name a pickup request's row carries: the colony's courier is the town hall itself
/// (upstream's deliveryman job is not carried), so no citizen is named.
pub const COURIER: &str = "Courier";
/// The request GUI's menu type, declared in `data/minecolonies/horizon/menu/requests.json`.
pub const REQUEST_MENU_ID: &str = "minecolonies:requests";
/// The menu's container slots: three rows of nine, room for every citizen's request
/// (`MAX_CITIZENS` is 16).
pub const REQUEST_MENU_SLOTS: usize = 27;
/// The window's title: the jar's own `com.minecolonies.coremod.gui.citizen.requesttitle`
/// ("Requests"), the citizen request window's title.
pub const REQUEST_MENU_TITLE: &str = "Requests";
/// The citizen's own request window's menu type, declared in
/// `data/minecolonies/horizon/menu/citizen_requests.json`: upstream's `RequestWindowCitizen`
/// is a window of its own, listing one citizen's requests rather than the colony's.
pub const CITIZEN_REQUEST_MENU_ID: &str = "minecolonies:citizen_requests";
/// The wheat one bake takes from the colony's store: three wheat make one bread, so the colony's
/// cook turns what it stores into what its citizens need.
pub const COOK_WHEAT: u32 = 3;
/// The log one sawmill craft takes from the colony's store.
pub const SAWMILL_LOGS: u32 = 1;
/// The planks one sawmill craft puts back: vanilla's one log to four planks, the recipe the
/// carpenter's sawmill exists to automate.
pub const SAWMILL_PLANKS: u32 = 4;
/// The log the sawmill works (the tree the lumberjack fells is oak).
pub const OAK_LOG: &str = "minecraft:oak_log";
/// The planks a sawmill craft makes.
pub const OAK_PLANKS: &str = "minecraft:oak_planks";
/// The cobblestone one sandstone takes: the stonemason's first input
/// (`data/minecolonies/crafterrecipes/stonemason/sandstone.json`).
pub const STONEMASON_COBBLESTONE: u32 = 1;
/// The sand one sandstone takes: the stonemason's second input.
pub const STONEMASON_SAND: u32 = 1;
/// The sandstone one stonemason craft makes.
pub const STONEMASON_SANDSTONE: u32 = 1;
/// The stonemason's first input, as the jar's recipe names it.
pub const COBBLESTONE: &str = "minecraft:cobblestone";
/// The stonemason's second input.
pub const SAND: &str = "minecraft:sand";
/// The stonemason's product.
pub const SANDSTONE: &str = "minecraft:sandstone";
/// The ender pearl the stonemason's end_stone recipe takes
/// (`data/minecolonies/crafterrecipes/stonemason/end_stone.json`).
pub const ENDER_PEARL: &str = "minecraft:ender_pearl";
/// The stonemason's end_stone product.
pub const END_STONE: &str = "minecraft:end_stone";
/// The prismarine shard the stonemason's prismarine and prismarine-bricks recipes take
/// (`data/minecolonies/crafterrecipes/stonemason/prismarine.json`, `prismarine_bricks.json`).
pub const PRISMARINE_SHARD: &str = "minecraft:prismarine_shard";
/// The stone bricks the stonemason's prismarine-bricks recipe takes.
pub const STONE_BRICKS: &str = "minecraft:stone_bricks";
/// The red sand the stonemason's red-sandstone recipe takes
/// (`data/minecolonies/crafterrecipes/stonemason/red_sandstone.json`).
pub const RED_SAND: &str = "minecraft:red_sand";
/// The stonemason's prismarine product.
pub const PRISMARINE: &str = "minecraft:prismarine";
/// The stonemason's prismarine-bricks product.
pub const PRISMARINE_BRICKS: &str = "minecraft:prismarine_bricks";
/// The stonemason's red-sandstone product.
pub const RED_SANDSTONE: &str = "minecraft:red_sandstone";
/// The citizen's content entity type.
pub const CITIZEN: &str = "minecolonies:citizen";
/// The crop the farmer works (`Blocks.WHEAT`).
pub const WHEAT: &str = "minecraft:wheat";
/// `CropBlock.isMaxAge` for wheat (`Age 7`).
pub const WHEAT_MAX_AGE: &str = "7";
/// The age a harvested wheat is left at: the farmer's replant.
pub const WHEAT_REPLANT_AGE: &str = "0";

/// A block position. The colony is horizontal, so `y` is carried but never compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Pos {
    /// A position.
    #[must_use]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{},{}", self.x, self.y, self.z)
    }
}

/// The player who founds a colony: their UUID (`Permissions.setOwner`) and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub id: String,
    pub name: String,
}

/// What the founding check knows about a colony that already exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TownHall {
    pub id: u32,
    pub name: String,
    pub owner: String,
    pub center: Pos,
}

/// The saved colony index: one row per founded colony, kept at level scope so a hall is
/// still known while its chunk is not loaded. The block-entity attachment query is a
/// residency view, and upstream keeps a per-world colony list that covers unloaded chunks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColonyIndex {
    rows: Vec<TownHall>,
}

impl ColonyIndex {
    /// The saved rows, in id order.
    #[must_use]
    pub fn rows(&self) -> &[TownHall] {
        &self.rows
    }

    /// Record `hall`, replacing the row with its id. Answers whether anything changed, so a
    /// counter bump does not rewrite the saved index.
    pub fn record(&mut self, hall: TownHall) -> bool {
        match self.rows.binary_search_by_key(&hall.id, |row| row.id) {
            Ok(at) if self.rows[at] == hall => false,
            Ok(at) => {
                self.rows[at] = hall;
                true
            }
            Err(at) => {
                self.rows.insert(at, hall);
                true
            }
        }
    }

    /// The saved rows with every live hall laid over its own row: a hall whose chunk loaded
    /// is read from the world (fresh name and centre), a hall whose chunk did not stays from
    /// the index. In id order.
    #[must_use]
    pub fn merged(&self, live: &[TownHall]) -> Vec<TownHall> {
        let mut merged = self.clone();
        for hall in live {
            merged.record(hall.clone());
        }
        merged.rows
    }
}

/// Why founding was refused. Each variant is one of the mod's own refusals.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// The action had no player behind it (no owner to give the colony).
    NoOwner,
    /// The name is empty once trimmed (`WindowTownHallNameEntry.java:47`).
    EmptyName,
    /// The name is longer than the rename field allows, or holds a control character.
    BadName,
    /// Too close to a colony: the mod refuses under 128 blocks (`ColonyManager.java:313-320`).
    TooClose { colony: String, distance: f64 },
    /// The player already owns a colony (`CreateColonyMessage.java:172-183`).
    AlreadyOwned { colony: String },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOwner => write!(f, "a colony needs a player to own it"),
            Self::EmptyName => write!(f, "a colony needs a name"),
            Self::BadName => write!(f, "a colony name is 1 to {MAX_NAME_CHARS} characters"),
            Self::TooClose { colony, distance } => write!(
                f,
                "too close to {colony}: {distance:.0} blocks, the closest a colony may stand is {MIN_COLONY_DISTANCE_CHUNKS} chunks"
            ),
            Self::AlreadyOwned { colony } => write!(f, "you already own {colony}"),
        }
    }
}

impl std::error::Error for Refusal {}

/// A colony about to be founded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Founding {
    pub id: u32,
    pub name: String,
    pub owner: Owner,
    pub center: Pos,
    pub size_chunks: i32,
}

/// Trims and checks a colony name: 1 to 25 characters, no control characters.
///
/// # Errors
/// `EmptyName` for nothing left after trimming, `BadName` for more than 25 characters or a
/// control character.
pub fn validate_name(raw: &str) -> Result<String, Refusal> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(Refusal::EmptyName);
    }
    if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(Refusal::BadName);
    }
    Ok(name.to_owned())
}

/// The name a new colony gets before it is renamed: upstream's `"%s's Colony"` pattern
/// (`manual_en_us.json:547`).
#[must_use]
pub fn default_name(owner: &str) -> String {
    format!("{owner}'s Colony")
}

/// The mod's closest a colony may stand, in blocks (`ColonyManager.java:313`).
#[must_use]
pub fn founding_distance_blocks() -> i32 {
    MIN_COLONY_DISTANCE_CHUNKS.max(INITIAL_COLONY_SIZE_CHUNKS) * BLOCKS_PER_CHUNK
}

/// The horizontal distance between two positions: the colony is a 2D claim.
#[must_use]
pub fn horizontal_distance(a: Pos, b: Pos) -> f64 {
    let dx = f64::from(a.x - b.x);
    let dz = f64::from(a.z - b.z);
    dx.hypot(dz)
}

/// The colony's radius in blocks: `size_chunks * 16` (`ChunkDataHelper.java:236-248`).
#[must_use]
pub fn radius_blocks(size_chunks: i32) -> i32 {
    size_chunks * BLOCKS_PER_CHUNK
}

/// Whether `pos` is inside the colony: a square of `radius_blocks`, any height.
#[must_use]
pub fn in_colony(center: Pos, size_chunks: i32, pos: Pos) -> bool {
    let radius = radius_blocks(size_chunks);
    (pos.x - center.x).abs() <= radius && (pos.z - center.z).abs() <= radius
}

/// `maxColonySize` clamps an asked-for size (`ServerConfiguration.java:164`).
#[must_use]
pub fn clamp_size(chunks: i32) -> i32 {
    chunks.clamp(1, MAX_COLONY_SIZE_CHUNKS)
}

/// The claim radius (in chunks) a building claims around itself at `level`: upstream's
/// `AbstractBuilding.getClaimRadius` is 1 at levels 1-3 and 2 at 4-5, the guard tower is 2 at
/// level 1 and 3 above it (`BuildingGuardTower.java:52`), and the town hall reads 1 at 1, 2 at 3,
/// 3 at 4 and 5 at 5 (`BuildingTownHall.java:182`; level 2 is the threshold between the recorded
/// 1 and 2, read as 1).
#[must_use]
pub fn claim_range_at(building: &str, level: i32) -> i32 {
    let level = level.clamp(1, MAX_BUILDING_LEVEL);
    if building == TOWN_HALL {
        match level {
            1 | 2 => 1,
            3 => 2,
            4 => 3,
            _ => 5,
        }
    } else if building == GUARD_HUT {
        // 2 at level 1, 3 from level 2 on: levels above 3 are not recorded in the brief and keep
        // the tower's level-2..3 read.
        if level == 1 { 2 } else { 3 }
    } else if level <= 3 {
        1
    } else {
        2
    }
}

/// One upgrade: the next level, never past [`MAX_BUILDING_LEVEL`].
#[must_use]
pub fn upgraded_level(level: i32) -> i32 {
    (level.clamp(1, MAX_BUILDING_LEVEL) + 1).min(MAX_BUILDING_LEVEL)
}

/// The level clause `/minecolonies job info` appends to the building readout: `, level 4`, or
/// nothing when the citizen has no job or its building is missing.
#[must_use]
pub fn level_suffix(level: Option<i32>) -> String {
    match level {
        Some(level) => format!(", level {}", level.clamp(1, MAX_BUILDING_LEVEL)),
        None => String::new(),
    }
}

/// The hut a player names on `/minecolonies building upgrade`: the block id, the id without its
/// namespace, the `blockhut`-prefixed name, the job's own name or the building's label word.
#[must_use]
pub fn hut_for(word: &str) -> Option<&'static str> {
    let name = word.strip_prefix("minecolonies:").unwrap_or(word);
    let name = name.strip_prefix("blockhut").unwrap_or(name);
    let building = match name {
        "farmer" => FARMER_HUT,
        "lumberjack" => LUMBERJACK_HUT,
        "miner" | "mine" => MINER_HUT,
        "guard" | "guardtower" => GUARD_HUT,
        "cook" | "dininghall" => COOK_HUT,
        "sawmill" | "carpenter" => SAWMILL_HUT,
        "stonemason" => STONEMASON_HUT,
        "deliveryman" | "courier" => DELIVERYMAN_HUT,
        "warehouse" => WAREHOUSE_HUT,
        _ => return None,
    };
    Some(building)
}

/// The menu a hut's block opens when a player uses it: the Warehouse's own storage window,
/// and none for the other huts (their block is the job's token; a colony is managed from its
/// hall, and the Warehouse is the one building a player manages directly).
#[must_use]
pub fn hut_menu(hut: &str) -> Option<&'static str> {
    (hut == WAREHOUSE_HUT).then_some(WAREHOUSE_MENU_ID)
}

/// The colony size (in chunks) after a hut's claim: `ChunkDataHelper.buildingClaimInRange`
/// claims every chunk of the hut's chunk ± `range`, skips a chunk farther than
/// `maxColonySize` chunks from the colony centre (squared chunk distance), and the colony's
/// square claim grows to cover the farthest claimed chunk. Clamped to the configured maximum.
#[must_use]
pub fn claimed_size(current: i32, center: Pos, hut: Pos, range: i32) -> i32 {
    let centre_x = center.x.div_euclid(BLOCKS_PER_CHUNK);
    let centre_z = center.z.div_euclid(BLOCKS_PER_CHUNK);
    let hut_x = hut.x.div_euclid(BLOCKS_PER_CHUNK);
    let hut_z = hut.z.div_euclid(BLOCKS_PER_CHUNK);
    let max = MAX_COLONY_SIZE_CHUNKS;
    let mut size = current;
    for x in hut_x - range..=hut_x + range {
        for z in hut_z - range..=hut_z + range {
            let (dx, dz) = (x - centre_x, z - centre_z);
            // `BlockPosUtil.chunkDistanceSquared` is squared Euclidean, and the skip compares it
            // with `maxColonySize * maxColonySize`: the claim is a circle of max radius.
            if dx * dx + dz * dz > max * max {
                continue;
            }
            size = size.max(dx.abs().max(dz.abs()));
        }
    }
    clamp_size(size)
}

/// The next free colony id: one past the highest.
#[must_use]
pub fn next_id(existing: &[TownHall]) -> u32 {
    existing.iter().map(|hall| hall.id).max().unwrap_or(0) + 1
}

/// The founding check, in upstream's order: the name, the owner, the distance
/// (`CreateColonyMessage.java:165`) and then one colony per owner (`:172`).
///
/// # Errors
/// The first `Refusal` that applies.
pub fn founding_refusal(
    name: &str,
    owner: Option<&Owner>,
    center: Pos,
    existing: &[TownHall],
) -> Result<Founding, Refusal> {
    let name = validate_name(name)?;
    let owner = owner.ok_or(Refusal::NoOwner)?;
    let range = f64::from(founding_distance_blocks());
    // `CreateColonyMessage.java:165`: the distance is checked before the owner.
    if let Some((closest, distance)) = existing
        .iter()
        .map(|hall| (hall, horizontal_distance(center, hall.center)))
        .filter(|(_, distance)| *distance < range)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
    {
        return Err(Refusal::TooClose {
            colony: closest.name.clone(),
            distance,
        });
    }
    // `CreateColonyMessage.java:172-183`: one colony per player.
    if let Some(mine) = existing.iter().find(|hall| hall.owner == owner.id) {
        return Err(Refusal::AlreadyOwned {
            colony: mine.name.clone(),
        });
    }
    Ok(Founding {
        id: next_id(existing),
        name,
        owner: owner.clone(),
        center,
        size_chunks: INITIAL_COLONY_SIZE_CHUNKS,
    })
}

/// A job a citizen can hold. Slice 1 implemented the farmer; slice 2 adds the two jobs the
/// gap list named next — a lumberjack that fells whole trees and a miner that sinks a shaft;
/// slice 8 adds the guard, the first job whose target is an entity; slice 9 the cook; slice 10
/// the sawmill, the first of upstream's crafter family; slice 18 the builder, the first job
/// whose work is a hut's own model. The rest are the mod's own jobs, listed as a gap in
/// `notes.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Unemployed,
    Farmer,
    Lumberjack,
    Miner,
    Guard,
    Cook,
    Sawmill,
    Stonemason,
    Builder,
    Deliveryman,
}

impl Job {
    /// The id the entity tag and the colony record store.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Unemployed => "unemployed",
            Self::Farmer => "farmer",
            Self::Lumberjack => "lumberjack",
            Self::Miner => "miner",
            Self::Guard => "guard",
            Self::Cook => "cook",
            Self::Sawmill => "sawmill",
            Self::Stonemason => "stonemason",
            Self::Builder => "builder",
            Self::Deliveryman => "deliveryman",
        }
    }

    /// The id back, or None for one this slice does not implement.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "unemployed" => Some(Self::Unemployed),
            "farmer" => Some(Self::Farmer),
            "lumberjack" => Some(Self::Lumberjack),
            "miner" => Some(Self::Miner),
            "guard" => Some(Self::Guard),
            "cook" => Some(Self::Cook),
            "sawmill" => Some(Self::Sawmill),
            "stonemason" => Some(Self::Stonemason),
            "builder" => Some(Self::Builder),
            "deliveryman" => Some(Self::Deliveryman),
            _ => None,
        }
    }

    /// The name a line of feedback uses. Upstream's lang labels the lumberjack "Forester"
    /// (`com.minecolonies.job.lumberjack`), which the port keeps for the job id, not the label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unemployed => "Unemployed",
            Self::Farmer => "Farmer",
            Self::Lumberjack => "Lumberjack",
            Self::Miner => "Miner",
            Self::Guard => "Guard",
            Self::Cook => "Cook",
            Self::Sawmill => "Carpenter",
            Self::Stonemason => "Stonemason",
            Self::Builder => "Builder",
            Self::Deliveryman => "Courier",
        }
    }

    /// The building the job needs, or `None` for a job this slice gives none. Upstream gives
    /// every job a building (`JobLumberjack`/`BuildingLumberjack`, `JobMiner`/`BuildingMiner`,
    /// `JobFarmer`/`BuildingFarmer`); this port carries all three hut blocks, so every working
    /// job answers one here and the rule is the same for each.
    ///
    /// The builder is the exception: upstream's Builder's Hut (`blockhutbuilder`) is not
    /// carried, and the builder raises the colony's *standing* huts, so its rule needs a hut in
    /// the colony but no particular one of its own.
    #[must_use]
    pub const fn building(self) -> Option<&'static str> {
        match self {
            Self::Farmer => Some(FARMER_HUT),
            Self::Lumberjack => Some(LUMBERJACK_HUT),
            Self::Miner => Some(MINER_HUT),
            Self::Guard => Some(GUARD_HUT),
            Self::Cook => Some(COOK_HUT),
            Self::Sawmill => Some(SAWMILL_HUT),
            Self::Stonemason => Some(STONEMASON_HUT),
            Self::Deliveryman => Some(DELIVERYMAN_HUT),
            Self::Unemployed | Self::Builder => None,
        }
    }

    /// The job's building as the feedback names it: "farmer's hut", "lumberjack's hut", "mine".
    #[must_use]
    pub const fn building_label(self) -> Option<&'static str> {
        match self {
            Self::Farmer => Some("farmer's hut"),
            Self::Lumberjack => Some("lumberjack's hut"),
            Self::Miner => Some("mine"),
            Self::Guard => Some("guard tower"),
            Self::Cook => Some("dining hall"),
            Self::Sawmill => Some("sawmill"),
            Self::Stonemason => Some("stonemason's hut"),
            Self::Deliveryman => Some("courier's hut"),
            Self::Unemployed | Self::Builder => None,
        }
    }

    /// The job's work delay in ticks, or `None` for a citizen that holds no job.
    #[must_use]
    pub const fn delay(self) -> Option<u64> {
        match self {
            Self::Unemployed => None,
            Self::Farmer => Some(FARMER_DELAY_TICKS),
            Self::Lumberjack => Some(LUMBERJACK_DELAY_TICKS),
            Self::Miner => Some(MINER_DELAY_TICKS),
            Self::Guard => Some(GUARD_DELAY_TICKS),
            Self::Cook => Some(COOK_DELAY_TICKS),
            Self::Sawmill => Some(SAWMILL_DELAY_TICKS),
            Self::Stonemason => Some(STONEMASON_DELAY_TICKS),
            Self::Builder => Some(BUILDER_DELAY_TICKS),
            Self::Deliveryman => Some(DELIVERYMAN_DELAY_TICKS),
        }
    }

    /// The tool the job's rule needs before it runs, or `None` for a citizen that holds no job.
    ///
    /// Upstream's request system asks for a tool *class* with a minimum level
    /// (`com.minecolonies.coremod.request.tool.pretype` / `.preminlevel`,
    /// `StandardRequests$ToolRequest`); a colony that carries one tier asks for one item, so the
    /// request names the item the readout prints.
    #[must_use]
    pub const fn tool(self) -> Option<Tool> {
        match self {
            Self::Unemployed => None,
            Self::Farmer => Some(Tool {
                job: Self::Farmer,
                item: FARMER_TOOL,
            }),
            Self::Lumberjack => Some(Tool {
                job: Self::Lumberjack,
                item: LUMBERJACK_TOOL,
            }),
            Self::Miner => Some(Tool {
                job: Self::Miner,
                item: MINER_TOOL,
            }),
            Self::Guard => Some(Tool {
                job: Self::Guard,
                item: GUARD_TOOL,
            }),
            Self::Cook | Self::Sawmill | Self::Stonemason | Self::Builder | Self::Deliveryman => {
                None
            }
        }
    }

    /// The food a working citizen eats: the sibling of [`Job::tool`], and the second family of
    /// upstream's request system. A hungry citizen stops working and the colony must feed it
    /// (`CitizenAI.shouldEat`, `StandardRequests$FoodRequest`); every working job eats the same
    /// meal, so the request answers one [`Food`].
    #[must_use]
    pub const fn food(self) -> Option<Food> {
        match self {
            Self::Unemployed => None,
            Self::Farmer | Self::Lumberjack | Self::Miner => Some(Food { item: FOOD }),
            Self::Guard => Some(Food { item: FOOD }),
            Self::Cook => Some(Food { item: FOOD }),
            Self::Sawmill => Some(Food { item: FOOD }),
            Self::Stonemason => Some(Food { item: FOOD }),
            Self::Builder => Some(Food { item: FOOD }),
            Self::Deliveryman => Some(Food { item: FOOD }),
        }
    }
}

impl fmt::Display for Job {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// How `/minecolonies job info` reports a job's building: "lumberjack's hut present",
/// "mine missing", or "no building" for the unemployed citizen this slice gives none.
#[must_use]
pub fn building_status(job: Job, present: bool) -> String {
    match (job.building_label(), present) {
        (Some(label), true) => format!("{label} present"),
        (Some(label), false) => format!("{label} missing"),
        (None, _) => "no building".to_owned(),
    }
}

/// Whether `id` is one of the hut blocks this port carries (a job's building).
#[must_use]
pub fn is_hut(id: &str) -> bool {
    HUTS.contains(&id)
}

/// The job whose building is `building`, if this port carries it.
#[must_use]
pub fn job_of_building(building: &str) -> Option<Job> {
    [
        Job::Farmer,
        Job::Lumberjack,
        Job::Miner,
        Job::Guard,
        Job::Cook,
        Job::Sawmill,
        Job::Stonemason,
        Job::Deliveryman,
    ]
    .into_iter()
    .find(|job| job.building() == Some(building))
}

/// The size-change line upstream sends its colony's managers when a hut claims land: its own
/// translation (`com.minecolonies.coremod.colonysizechange`,
/// "All land within %d chunks of %s has been claimed.") with the claim's range and the
/// building's name.
#[must_use]
pub fn size_change_line(range: i32, building: &str) -> String {
    format!("All land within {range} chunks of {building} has been claimed.")
}

/// The position of the next wall block: the ring's slot for `progress`, or None when the ring
/// is complete.
#[must_use]
pub fn ring_pos(hut: Pos, progress: u32) -> Option<Pos> {
    BUILD_RING
        .get(progress as usize)
        .map(|(dx, dz)| Pos::new(hut.x + dx, hut.y, hut.z + dz))
}

/// One build step: the progress after placing one wall block, and the level the completed ring
/// raises. The eighth block finishes the ring and raises the level; a finished ring stays at
/// [`BUILD_STEPS`] until `/minecolonies building upgrade` clears it for the next one.
#[must_use]
pub fn build_step(progress: u32, level: i32) -> (u32, i32) {
    if progress >= BUILD_STEPS {
        return (BUILD_STEPS, level);
    }
    let progress = progress + 1;
    if progress == BUILD_STEPS {
        (progress, upgraded_level(level))
    } else {
        (progress, level)
    }
}

/// How `/minecolonies job info` reports the builder's ring: "0/8 built, level 1",
/// "4/8 built, level 1", "8/8 built, level 2".
#[must_use]
pub fn builder_status(progress: u32, level: i32) -> String {
    format!(
        "{}/{BUILD_STEPS} built, level {}",
        progress.min(BUILD_STEPS),
        level.clamp(1, MAX_BUILDING_LEVEL)
    )
}

/// The builder's step: walk toward the hut while it is farther than `reach`, build it
/// otherwise. None when there is no hut.
#[must_use]
pub fn builder_step(citizen: [f64; 3], hut: Option<Pos>, reach: f64) -> Option<Step> {
    let hut = hut?;
    let dx = f64::from(hut.x) + 0.5 - citizen[0];
    let dz = f64::from(hut.z) + 0.5 - citizen[2];
    if dx.hypot(dz) <= reach {
        return Some(Step::Build(hut));
    }
    Some(Step::Walk(step_toward(citizen, hut, BUILDER_STRIDE)))
}

/// A job's tool: the item a worker must hold before the job's rule runs, and the job that asks
/// for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    /// The job whose rule needs the tool.
    pub job: Job,
    /// The item the job needs.
    pub item: &'static str,
}

/// The food a working citizen eats: the sibling of [`Tool`], the second family of the colony's
/// request system. At zero saturation the worker stops and the colony records the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Food {
    /// The item the citizen needs when its saturation runs out.
    pub item: &'static str,
}

/// What a citizen asked its colony for: the request families this port carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// The job's trade tool ([`Tool`]).
    Tool,
    /// Food, when the citizen's saturation reaches zero ([`Food`]).
    Food,
    /// A dropped item inside the colony, collected into its chest ([`Dropped`]).
    Pickup,
    /// A tool the colony has no copy of but can make from what its store holds
    /// (`StandardRequests$AbstractCraftingRequest`): a crafter resolves it.
    Crafting,
    /// A need the worker's own store search cannot serve: the colony's courier carries
    /// the item from its store to the citizen (`StandardRequests$DeliveryRequest`,
    /// resolved by the deliveryman).
    Delivery,
}

impl Need {
    /// The saved spelling of the kind, the request row's `Kind` field.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Food => "food",
            Self::Pickup => "pickup",
            Self::Crafting => "crafting",
            Self::Delivery => "delivery",
        }
    }

    /// The kind back from its saved spelling.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "tool" => Some(Self::Tool),
            "food" => Some(Self::Food),
            "pickup" => Some(Self::Pickup),
            "crafting" => Some(Self::Crafting),
            "delivery" => Some(Self::Delivery),
            _ => None,
        }
    }
}

/// One recipe a colony crafter can run for a citizen's crafting request: the item it makes, how
/// many, and the ingredients it takes from the colony's store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CraftRecipe {
    /// The item the recipe makes.
    pub output: &'static str,
    /// How many of it one craft gives.
    pub count: u32,
    /// The ingredients, one entry per item with how many one craft takes.
    pub inputs: &'static [(&'static str, u32)],
}

/// The recipes the colony's crafters know for requested items: the port carries the scythe's
/// own recipe (`data/minecolonies/recipe/scythe.json`: two iron ingots and two sticks in the
/// blade-split shape). Upstream's crafters learn their recipes from their buildings; this port
/// carries the one recipe that makes a requested trade tool.
pub const CRAFTING_RECIPES: &[CraftRecipe] = &[CraftRecipe {
    output: FARMER_TOOL,
    count: 1,
    inputs: &[(IRON_INGOT, 2), (STICK, 2)],
}];

/// Every item the crafting recipes read from the colony's store: their ingredients and their
/// products (a product already in the store is delivered, not remade). The glue reads exactly
/// this list, so a recipe's ingredient it does not name is one the resolver can never see.
pub const CRAFTING_STORE_ITEMS: &[&str] = &[IRON_INGOT, STICK, FARMER_TOOL];

/// The recipe a request for `item` can be crafted from, if the colony knows one.
#[must_use]
pub fn crafting_recipe(item: &str) -> Option<&'static CraftRecipe> {
    CRAFTING_RECIPES.iter().find(|recipe| recipe.output == item)
}

/// How many of `item` the store (item id and count pairs) holds, `0` when it names none.
#[must_use]
pub fn store_amount(store: &[(&str, u32)], item: &str) -> u32 {
    let mut amount = 0u32;
    for (id, count) in store {
        if *id == item {
            amount = amount.saturating_add(*count);
        }
    }
    amount
}

/// Whether `store` holds every ingredient `recipe` takes.
#[must_use]
pub fn store_covers(recipe: &CraftRecipe, store: &[(&str, u32)]) -> bool {
    recipe.inputs.iter().all(|(id, count)| {
        let held = store_amount(store, id);
        held >= *count
    })
}

/// The crafting request a crafter resolves next: the first open crafting request whose item has
/// a recipe the store covers and whose product the store does not already hold. A delivery of a
/// craftable item counts too: the courier can only carry what exists, so the crafter makes it
/// first.
#[must_use]
pub fn crafting_plan(requests: &[Request], store: &[(&str, u32)]) -> Option<&'static CraftRecipe> {
    for request in requests {
        if !matches!(request.need, Need::Crafting | Need::Delivery) {
            continue;
        }
        let Some(recipe) = crafting_recipe(&request.item) else {
            continue;
        };
        if store_amount(store, recipe.output) == 0 && store_covers(recipe, store) {
            return Some(recipe);
        }
    }
    None
}

/// The kind a missing trade tool's request takes: a **crafting** request when the port carries
/// a recipe for the tool (the colony can make it), a **tool** request otherwise (it can only
/// come from outside).
#[must_use]
pub fn tool_request_kind(item: &str) -> Need {
    if crafting_recipe(item).is_some() {
        Need::Crafting
    } else {
        Need::Tool
    }
}

/// The kind a worker's request takes given whether its own store search found a chest: with
/// one in reach the request is the need itself (a tool, its crafting, or a meal); without one
/// nothing the worker can do will fetch it, so it is a **delivery** the colony's courier
/// resolves (`StandardRequests$DeliveryRequest`). A courier is the one worker that can never
/// serve itself - [`Colony::delivery_request`] skips its own row - so a courier's own need is
/// a delivery another courier carries.
#[must_use]
pub fn worker_request_kind(job: Job, need: Need, store_in_reach: bool) -> Need {
    if store_in_reach && job != Job::Deliveryman {
        need
    } else {
        Need::Delivery
    }
}

/// An open request: a citizen whose job needs a tool the colony has not given it (or can make
/// it), or whose saturation has run out and needs food.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The citizen's roster id (its entity uuid's text form).
    pub citizen: String,
    /// The name the readout prints.
    pub name: String,
    /// The job that asked, so the saved record says who and why.
    pub job: Job,
    /// Which family asked: a trade tool, food, a dropped item or a craftable tool.
    pub need: Need,
    /// The item the job or the hunger needs.
    pub item: String,
}

impl Request {
    /// The colony's pickup of one dropped item: asked by the courier (the town hall), not by a
    /// citizen, so its key is the item entity's id and its job is the one that asks for
    /// nothing. The readout prints it as `pickup <item>`.
    #[must_use]
    pub fn pickup(id: String, item: String) -> Self {
        Self {
            citizen: id,
            name: COURIER.to_owned(),
            job: Job::Unemployed,
            need: Need::Pickup,
            item,
        }
    }
}

/// A request its manager cancelled from the request GUI: the colony does not open it again
/// until the citizen's need changes (another kind or item) or it gets what it asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dismissed {
    /// The citizen whose request was cancelled.
    pub citizen: String,
    /// Which family it had asked for.
    pub need: Need,
    /// The item it had asked for.
    pub item: String,
}

/// One dropped item the colony's courier sees: the item entity's saved id text, the item it
/// holds and its pickup delay. Vanilla refuses a pickup while the delay is positive
/// (`ItemEntity.pickupDelay`), so the courier waits it out too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    /// The item entity's id, as text: the pickup request's key.
    pub id: String,
    /// The item the dropped stack holds.
    pub item: String,
    /// The item's pickup delay in ticks.
    pub delay: i32,
}

/// What one courier round decided over the colony's pickups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CourierRound {
    /// Item entities to take into the colony's chest now: their request has waited out its
    /// pickup delay.
    pub take: Vec<String>,
    /// Requests whose item entity is gone, settled this round.
    pub gone: Vec<String>,
    /// New pickup requests this round opened.
    pub opened: Vec<String>,
    /// Cancelled requests forgotten because their item entity is gone.
    pub pruned: usize,
}

impl CourierRound {
    /// Whether the round changed the saved record (a pickup taken does not: it is settled only
    /// once the item is in the chest).
    #[must_use]
    pub fn record_changed(&self) -> bool {
        !self.opened.is_empty() || !self.gone.is_empty() || self.pruned > 0
    }
}

/// Whether `job`'s rule cannot run with `held` in the citizen's hand (`None` for an empty hand).
/// A citizen without a job asks for nothing, so it is never missing a tool.
#[must_use]
pub fn tool_missing(job: Job, held: Option<&str>) -> bool {
    job.tool().is_some_and(|tool| held != Some(tool.item))
}

/// Whether the citizen is too hungry to work: saturation zero (`CitizenAI.shouldEat` /
/// `EntityCitizen.updateHealing` slow a citizen at `<= 0`). A starving citizen asks for food.
#[must_use]
pub fn is_hungry(saturation: u8) -> bool {
    saturation == 0
}

/// How `/minecolonies job info` reports the citizen's saturation: "saturation 60/60",
/// "saturation 0/60 (hungry)", "saturation 37/60".
#[must_use]
pub fn saturation_status(saturation: u8) -> String {
    if is_hungry(saturation) {
        format!("saturation {saturation}/{MAX_SATURATION} (hungry)")
    } else {
        format!("saturation {saturation}/{MAX_SATURATION}")
    }
}

/// How `/minecolonies colony info` reports the colony's happiness: "happiness 10/10",
/// "happiness 9/10". Upstream's town hall window prints "Overall Happiness: %d"
/// (`com.minecolonies.coremod.gui.townhall.currenthappiness`).
#[must_use]
pub fn happiness_status(happiness: u8) -> String {
    format!("happiness {happiness}/{MAX_HAPPINESS}")
}

/// A raid on the colony: the wave now out and the raiders it spawned (their entity ids).
///
/// Upstream's raid is a series of waves of raiders that attack a colony and are fought by its
/// guards (`RaidManager`, the raid events under `core/colony/events/raid/`); this slice
/// narrows it to three waves of three and saves it on the colony record, so a raid survives a
/// relaunch as the roster does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raid {
    /// The wave now out, 1 to [`RAID_WAVES`].
    pub wave: u32,
    /// The raiders of that wave, as entity UUID text: the ids whose fall clears the wave.
    pub raiders: Vec<String>,
}

impl Raid {
    /// The readout: "raid 1/3".
    #[must_use]
    pub fn status(&self) -> String {
        raid_status(self.wave)
    }
}

/// How a raid reads: "raid 1/3", clamped to the waves it has.
#[must_use]
pub fn raid_status(wave: u32) -> String {
    format!("raid {}/{}", wave.clamp(1, RAID_WAVES), RAID_WAVES)
}

/// The bake the store's wheat allows: three wheat make one bread, one bake per work tick.
/// Answers the bread one bake gives back, or None when the store has too little wheat.
#[must_use]
pub fn cook_bake(wheat: u32) -> Option<u32> {
    (wheat >= COOK_WHEAT).then_some(1)
}

/// How `/minecolonies job info` reports the colony's meals: "0 meals baked", "1 meals baked".
#[must_use]
pub fn meals_status(meals: u64) -> String {
    format!("{meals} meals baked")
}

/// The hungry citizen a cook serves next: the first open meal request, in record order, whose
/// citizen is still hungry on the roster. A cook hands out food (upstream's Waiter "serves food
/// to hungry citizens"), so a stale meal row of a citizen that was already fed is skipped: the
/// reconcile settles it, it is not eaten twice. A meal out of the citizen's own store reach is a
/// delivery request, and it is still a meal.
#[must_use]
pub fn hungry_request<'a>(requests: &'a [Request], citizens: &[Citizen]) -> Option<&'a Request> {
    requests.iter().find(|request| {
        request.item == FOOD
            && matches!(request.need, Need::Food | Need::Delivery)
            && citizens
                .iter()
                .any(|citizen| citizen.id == request.citizen && is_hungry(citizen.saturation))
    })
}

/// The planks the store's log allows: one log makes four planks, one craft per work tick.
/// Answers the planks one craft gives back, or None when the store has no log.
#[must_use]
pub fn sawmill_craft(logs: u32) -> Option<u32> {
    (logs >= SAWMILL_LOGS).then_some(SAWMILL_PLANKS)
}

/// How `/minecolonies job info` reports the colony's crafted items: "0 items crafted",
/// "1 items crafted".
#[must_use]
pub fn crafted_status(crafted: u64) -> String {
    format!("{crafted} items crafted")
}

/// One stonemason recipe: what one craft takes from the store and what it gives back, both as an
/// id and a count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoneRecipe {
    /// The items one craft takes, and how many of each.
    pub inputs: &'static [(&'static str, u32)],
    /// The item one craft gives, and how many.
    pub output: (&'static str, u32),
}

/// The stonemason's recipes, in the order one work tick tries them: the jar's end_stone recipe
/// (eight sandstone and one ender pearl become eight end stone) first, then the sandstone pair
/// (one cobblestone and one sand become one sandstone), then the jar's remaining one-count
/// recipes: prismarine (one cobblestone and one prismarine shard), prismarine bricks (one stone
/// bricks and one shard) and red sandstone (one cobblestone and one red sand). Upstream walks the
/// recipes the player taught the building; this port carries a fixed table, so its order is the
/// port's rule and an earlier recipe wins when two could run.
pub const STONEMASON_RECIPES: &[StoneRecipe] = &[
    StoneRecipe {
        inputs: &[(SANDSTONE, 8), (ENDER_PEARL, 1)],
        output: (END_STONE, 8),
    },
    StoneRecipe {
        inputs: &[
            (COBBLESTONE, STONEMASON_COBBLESTONE),
            (SAND, STONEMASON_SAND),
        ],
        output: (SANDSTONE, STONEMASON_SANDSTONE),
    },
    StoneRecipe {
        inputs: &[(COBBLESTONE, 1), (PRISMARINE_SHARD, 1)],
        output: (PRISMARINE, 1),
    },
    StoneRecipe {
        inputs: &[(STONE_BRICKS, 1), (PRISMARINE_SHARD, 1)],
        output: (PRISMARINE_BRICKS, 1),
    },
    StoneRecipe {
        inputs: &[(COBBLESTONE, 1), (RED_SAND, 1)],
        output: (RED_SANDSTONE, 1),
    },
];

/// The stonemason's next recipe from what the store holds (`held`: an id and how many of it):
/// the first recipe every input of which the store holds enough of. None when no recipe can run.
#[must_use]
pub fn stonemason_recipe(held: &[(&str, u32)]) -> Option<&'static StoneRecipe> {
    STONEMASON_RECIPES.iter().find(|recipe| {
        recipe.inputs.iter().all(|(id, count)| {
            held.iter()
                .any(|(held_id, held_count)| held_id == id && held_count >= count)
        })
    })
}

/// How `/minecolonies job info` reports the citizen's hand: "holding minecraft:iron_axe",
/// "holding nothing", or the honest "holding X, not Y" for something that is not the job's tool.
/// An unemployed citizen has no trade tool to read.
#[must_use]
pub fn hand_status(job: Job, held: Option<&str>) -> String {
    let Some(tool) = job.tool() else {
        return "no tool".to_owned();
    };
    match held {
        Some(item) if item == tool.item => format!("holding {item}"),
        Some(item) => format!("holding {item}, not {}", tool.item),
        None => "holding nothing".to_owned(),
    }
}

/// What a courier does with the item it carried to a citizen: a tool is put in its hand, a
/// meal is eaten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryAction {
    /// Put the item in the citizen's main hand.
    Hand,
    /// The citizen eats it (its job's food).
    Eat,
}

/// What delivering `item` to a citizen of `job` does: the job's own meal is eaten, everything
/// else is handed over (a citizen with no job has no food rule, so it is handed the item).
#[must_use]
pub fn delivery_action(job: Job, item: &str) -> DeliveryAction {
    match job.food() {
        Some(food) if food.item == item => DeliveryAction::Eat,
        _ => DeliveryAction::Hand,
    }
}

/// A colony store a courier can take a delivery from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    /// The colony's chest: every worker's own store, and the courier's first source.
    Chest,
    /// The Warehouse (`blockhutwarehouse`), where the colony's excess supplies are kept.
    Warehouse,
}

/// The stores a courier tries for one delivery, in order: the colony's chest when one stands,
/// then the Warehouse when one does. Upstream's Warehouse is where couriers "gather needed
/// items" (`com.minecolonies.coremod.info.deliveryman.0`) and holds the colony's excess
/// supplies (`com.minecolonies.coremod.info.warehouse.0`), while the chest is the store every
/// other worker already uses, so it is asked first. An empty answer means the courier has
/// nowhere to look.
#[must_use]
pub fn delivery_stores(chest: bool, warehouse: bool) -> &'static [Store] {
    match (chest, warehouse) {
        (true, true) => &[Store::Chest, Store::Warehouse],
        (true, false) => &[Store::Chest],
        (false, true) => &[Store::Warehouse],
        (false, false) => &[],
    }
}

/// The colony's open tool requests, as `/minecolonies requests` prints them: "requests: none",
/// "1 request: Bo needs minecraft:iron_axe", or "2 requests: …; …".
#[must_use]
pub fn requests_line(requests: &[Request]) -> String {
    if requests.is_empty() {
        return "requests: none".to_owned();
    }
    let rows = requests
        .iter()
        .map(|request| match request.need {
            Need::Pickup => format!("pickup {}", request.item),
            Need::Tool | Need::Food | Need::Crafting => {
                format!("{} needs {}", request.name, request.item)
            }
            Need::Delivery => format!("{} needs {}", request.name, request.item),
        })
        .collect::<Vec<_>>()
        .join("; ");
    if requests.len() == 1 {
        format!("1 request: {rows}")
    } else {
        format!("{} requests: {rows}", requests.len())
    }
}

/// The request count as `/minecolonies colony info` prints it: "0 requests open", "1 request
/// open".
#[must_use]
pub fn requests_status(open: usize) -> String {
    if open == 1 {
        "1 request open".to_owned()
    } else {
        format!("{open} requests open")
    }
}

/// The request shown in the request GUI's slot `slot`: the colony's requests in record order,
/// one row each, capped at the menu's size.
#[must_use]
pub fn request_at_slot(requests: &[Request], slot: usize) -> Option<&Request> {
    if slot >= REQUEST_MENU_SLOTS {
        return None;
    }
    requests.get(slot)
}

/// The item each slot of the request GUI shows: the request's item, or none for an empty row.
#[must_use]
pub fn request_menu_items(requests: &[Request]) -> Vec<Option<&str>> {
    (0..REQUEST_MENU_SLOTS)
        .map(|slot| request_at_slot(requests, slot).map(|request| request.item.as_str()))
        .collect()
}

/// The requests a citizen's own window lists: that citizen's open requests, in record order.
/// The colony's window lists them all; this one is keyed by the citizen's roster id.
#[must_use]
pub fn citizen_requests(requests: &[Request], citizen: &str) -> Vec<Request> {
    requests
        .iter()
        .filter(|request| request.citizen == citizen)
        .cloned()
        .collect()
}

/// One citizen of the roster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citizen {
    pub id: String,
    pub name: String,
    pub job: Job,
    /// The citizen's saturation, 0 to [`MAX_SATURATION`]; a new citizen starts full. A roster
    /// saved before this field existed reads as full (the saved row's optional `Saturation`).
    pub saturation: u8,
}

/// The colony record, as the town hall block entity saves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colony {
    pub id: u32,
    pub name: String,
    pub owner: String,
    pub owner_name: String,
    pub center: Pos,
    pub size_chunks: i32,
    /// The game tick the colony was founded (`Level.getGameTime`).
    pub founded: i64,
    /// Crops the colony's workers have harvested.
    pub harvested: u64,
    /// Logs the colony's lumberjacks have felled.
    pub felled: u64,
    /// Blocks the colony's miners have dug.
    pub dug: u64,
    /// Hostile mobs the colony's guards have killed.
    pub killed: u64,
    /// Meals the colony's cooks have baked.
    pub meals: u64,
    /// Items the colony's crafters have made.
    pub crafted: u64,
    /// The colony's happiness, 0 to [`MAX_HAPPINESS`]. A record saved before this field existed
    /// reads full (its optional `Happiness`).
    pub happiness: u8,
    /// The raid now on the colony, if any. A record saved before raids existed reads none (its
    /// optional `RaidWave`/`RaidRaiders`).
    pub raid: Option<Raid>,
    /// The citizens' open tool requests: a job whose tool the colony has not given it yet.
    pub requests: Vec<Request>,
    /// The requests a manager cancelled from the request GUI, with the need each was
    /// cancelled for: a matching need is not opened again. A record saved before the GUI
    /// existed reads none (its optional `Dismissed`).
    pub dismissed: Vec<Dismissed>,
    pub citizens: Vec<Citizen>,
}

impl Colony {
    /// The colony the founding produced, with no citizens yet and nothing requested.
    #[must_use]
    pub fn founded(founding: Founding, now: i64) -> Self {
        Self {
            id: founding.id,
            name: founding.name,
            owner: founding.owner.id,
            owner_name: founding.owner.name,
            center: founding.center,
            size_chunks: founding.size_chunks,
            founded: now,
            harvested: 0,
            felled: 0,
            dug: 0,
            killed: 0,
            meals: 0,
            crafted: 0,
            happiness: MAX_HAPPINESS,
            raid: None,
            requests: Vec::new(),
            dismissed: Vec::new(),
            citizens: Vec::new(),
        }
    }

    /// The radius in blocks.
    #[must_use]
    pub fn radius(&self) -> i32 {
        radius_blocks(self.size_chunks)
    }

    /// Whether `pos` is inside the colony.
    #[must_use]
    pub fn contains(&self, pos: Pos) -> bool {
        in_colony(self.center, self.size_chunks, pos)
    }

    /// The citizen with `id`, if the roster has one.
    #[must_use]
    pub fn citizen(&self, id: &str) -> Option<&Citizen> {
        self.citizens.iter().find(|citizen| citizen.id == id)
    }

    /// Gives citizen `id` job `job`.
    ///
    /// # Errors
    /// `UnknownCitizen` when the roster has no such id.
    pub fn assign(&mut self, id: &str, job: Job) -> Result<(), RosterError> {
        match self.citizens.iter_mut().find(|citizen| citizen.id == id) {
            Some(citizen) => {
                citizen.job = job;
                Ok(())
            }
            None => Err(RosterError::UnknownCitizen(id.to_owned())),
        }
    }

    /// Adds a citizen.
    pub fn hire(&mut self, citizen: Citizen) {
        self.citizens.push(citizen);
    }

    /// The harvested count after one crop.
    pub fn harvest(&mut self) {
        self.harvested += 1;
    }

    /// Adds `count` logs to the colony's felled total.
    pub fn count_felled(&mut self, count: u64) {
        self.felled += count;
    }

    /// Adds `count` blocks to the colony's dug total.
    pub fn count_dug(&mut self, count: u64) {
        self.dug += count;
    }

    /// Adds `count` mobs to the colony's guard total.
    pub fn count_killed(&mut self, count: u64) {
        self.killed += count;
    }

    /// Adds `count` meals to the colony's cook total.
    pub fn count_meals(&mut self, count: u64) {
        self.meals += count;
    }

    /// Adds `count` items to the colony's crafter total.
    pub fn count_crafted(&mut self, count: u64) {
        self.crafted += count;
    }

    /// Records the citizen's open tool request, or refreshes it in place. Answers whether the
    /// record changed, so a caller that ticks every 40 ticks does not rewrite an unchanged
    /// record. A request the manager cancelled for the same need is not reopened; a different
    /// need supersedes the cancellation.
    pub fn request(&mut self, request: Request) -> bool {
        if self.is_dismissed(&request.citizen, request.need, &request.item) {
            return false;
        }
        let cleared = self.clear_dismissed(&request.citizen);
        let changed = match self
            .requests
            .iter_mut()
            .find(|open| open.citizen == request.citizen)
        {
            Some(open) if *open == request => false,
            Some(open) => {
                *open = request;
                true
            }
            None => {
                self.requests.push(request);
                true
            }
        };
        changed || cleared
    }

    /// Drops citizen `citizen`'s request: its tool arrived, or it stopped needing one. Answers
    /// whether a request was removed. A cancellation for it is forgotten too: the cause is gone.
    pub fn settle(&mut self, citizen: &str) -> bool {
        let before = self.requests.len();
        self.requests.retain(|open| open.citizen != citizen);
        let cleared = self.clear_dismissed(citizen);
        self.requests.len() != before || cleared
    }

    /// The citizen's open request, if the colony has one for it.
    #[must_use]
    pub fn open_request(&self, citizen: &str) -> Option<&Request> {
        self.requests.iter().find(|open| open.citizen == citizen)
    }

    /// The next delivery the colony's courier carries: the first open delivery request that
    /// is not the courier's own (`skip` is the courier's roster id), in record order.
    #[must_use]
    pub fn delivery_request(&self, skip: &str) -> Option<&Request> {
        self.requests
            .iter()
            .find(|open| open.need == Need::Delivery && open.citizen != skip)
    }

    /// Cancels citizen `citizen`'s open request from the request GUI and remembers it, so the
    /// next reconcile does not open it again. Answers whether a request was cancelled.
    pub fn dismiss(&mut self, citizen: &str) -> bool {
        let Some(request) = self.open_request(citizen).cloned() else {
            return false;
        };
        self.requests.retain(|open| open.citizen != citizen);
        self.dismissed.retain(|row| row.citizen != citizen);
        self.dismissed.push(Dismissed {
            citizen: citizen.to_owned(),
            need: request.need,
            item: request.item,
        });
        true
    }

    /// Whether citizen `citizen`'s request for `item` (`need`) was cancelled and is not
    /// reopened.
    #[must_use]
    pub fn is_dismissed(&self, citizen: &str, need: Need, item: &str) -> bool {
        self.dismissed.iter().any(|cancelled| {
            cancelled.citizen == citizen && cancelled.need == need && cancelled.item == item
        })
    }

    /// Forgets every cancellation of citizen `citizen`'s requests: its need changed, or it got
    /// what it asked for. Answers whether the record changed.
    pub fn clear_dismissed(&mut self, citizen: &str) -> bool {
        let before = self.dismissed.len();
        self.dismissed.retain(|row| row.citizen != citizen);
        self.dismissed.len() != before
    }

    /// One courier round over the dropped items the hall sees: a dropped item becomes a
    /// **pickup request** the first round it is seen, a request is **taken** on a later round
    /// once its pickup delay has run out, and one whose item is gone is settled. Answers what
    /// the round decided; the caller takes the items.
    pub fn courier_round(&mut self, seen: &[Dropped]) -> CourierRound {
        let mut round = CourierRound::default();
        // What the open pickup requests decide: one whose item is still on the ground and can
        // be picked up now is taken; one whose item is gone is settled.
        for request in &self.requests {
            if request.need != Need::Pickup {
                continue;
            }
            match seen.iter().find(|dropped| dropped.id == request.citizen) {
                Some(dropped) if dropped.delay <= 0 => round.take.push(dropped.id.clone()),
                Some(_) => {}
                None => round.gone.push(request.citizen.clone()),
            }
        }
        for id in &round.gone {
            self.settle(id);
        }
        // A dropped item no request names is a new pickup, unless the manager cancelled it.
        for dropped in seen {
            if self.requests.iter().any(|open| open.citizen == dropped.id) {
                continue;
            }
            if self.is_dismissed(&dropped.id, Need::Pickup, &dropped.item) {
                continue;
            }
            self.requests
                .push(Request::pickup(dropped.id.clone(), dropped.item.clone()));
            round.opened.push(dropped.id.clone());
        }
        // A cancellation whose item is gone is forgotten too (the cause is gone).
        let before = self.dismissed.len();
        self.dismissed
            .retain(|row| row.need != Need::Pickup || seen.iter().any(|d| d.id == row.citizen));
        round.pruned = before - self.dismissed.len();
        round
    }

    /// One work tick of citizen `id`: spends [`SATURATION_STEP`] of its saturation. Answers the
    /// value after the step, or `None` when the roster has no such citizen.
    pub fn spend_saturation(&mut self, id: &str) -> Option<u8> {
        let citizen = self.citizens.iter_mut().find(|citizen| citizen.id == id)?;
        citizen.saturation = citizen.saturation.saturating_sub(SATURATION_STEP);
        Some(citizen.saturation)
    }

    /// The happiness one work tick leaves: a citizen whose last saturation point goes costs the
    /// colony one point (its hunger complaint), and a fed citizen's work gives one back (up to
    /// [`MAX_HAPPINESS`]). Answers the citizen's saturation after the step, or `None` when the
    /// roster has no such citizen.
    ///
    /// Upstream keeps one happiness handler per citizen with a modifier per complaint
    /// (`CitizenHappinessHandler`); this slice keeps the one colony value those modifiers move,
    /// so a starving spell costs one point once, not one per tick.
    pub fn work_tick(&mut self, id: &str) -> Option<u8> {
        let before = self.citizen(id)?.saturation;
        let after = self.spend_saturation(id)?;
        if after > 0 {
            self.happiness = self.happiness.saturating_add(1).min(MAX_HAPPINESS);
        } else if before > 0 {
            self.happiness = self.happiness.saturating_sub(1);
        }
        Some(after)
    }

    /// A meal: the citizen is full again, and the colony's mood recovers one point (a fed
    /// citizen has no hunger complaint). Answers whether the record changed (an already-full
    /// citizen, or an absent one, changes nothing).
    pub fn feed(&mut self, id: &str) -> bool {
        match self.citizens.iter_mut().find(|citizen| citizen.id == id) {
            Some(citizen) if citizen.saturation < MAX_SATURATION => {
                citizen.saturation = MAX_SATURATION;
                self.happiness = self.happiness.saturating_add(1).min(MAX_HAPPINESS);
                true
            }
            _ => false,
        }
    }

    /// The courier's meal at the citizen: a hungry citizen eats it (its saturation is
    /// restored) and either way the citizen's request is settled. Answers whether the record
    /// changed; an absent citizen changes nothing and the meal stays in the store.
    pub fn deliver_meal(&mut self, id: &str) -> bool {
        let Some(saturation) = self.citizen(id).map(|citizen| citizen.saturation) else {
            return false;
        };
        let fed = if is_hungry(saturation) {
            self.feed(id)
        } else {
            false
        };
        let settled = self.settle(id);
        fed || settled
    }

    /// The raid now on the colony, if any.
    #[must_use]
    pub fn raid(&self) -> Option<&Raid> {
        self.raid.as_ref()
    }

    /// The raid readout: "raid 1/3" or "no raid".
    #[must_use]
    pub fn raid_line(&self) -> String {
        self.raid
            .as_ref()
            .map_or_else(|| NO_RAID.to_owned(), Raid::status)
    }

    /// Whether the raid's wave is the last one: the next fall ends the raid.
    #[must_use]
    pub fn raid_on_last_wave(&self) -> bool {
        self.raid
            .as_ref()
            .is_some_and(|raid| raid.wave >= RAID_WAVES)
    }

    /// Starts a raid on its first wave with that wave's raiders. False when one already runs:
    /// a colony has one raid at a time, as upstream's raid manager runs one event per colony.
    pub fn start_raid(&mut self, raiders: Vec<String>) -> bool {
        if self.raid.is_some() {
            return false;
        }
        self.raid = Some(Raid { wave: 1, raiders });
        true
    }

    /// Moves the raid to `wave` with its raiders. False when no raid runs.
    pub fn set_raid_wave(&mut self, wave: u32, raiders: Vec<String>) -> bool {
        let Some(raid) = self.raid.as_mut() else {
            return false;
        };
        raid.wave = wave.clamp(1, RAID_WAVES);
        raid.raiders = raiders;
        true
    }

    /// Ends the raid: its last raider fell. The colony's happiness drops one point, the morale
    /// a raid costs it. True when a raid ended.
    pub fn finish_raid(&mut self) -> bool {
        if self.raid.take().is_none() {
            return false;
        }
        self.happiness = self.happiness.saturating_sub(1);
        true
    }

    /// Abandons the raid: its raiders could not appear, so no wave was fought and no
    /// happiness is lost. True when a raid was abandoned.
    pub fn abandon_raid(&mut self) -> bool {
        self.raid.take().is_some()
    }
}

/// Why a roster change was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RosterError {
    UnknownCitizen(String),
}

/// The most citizens one colony's roster may hold in this slice. Upstream bounds
/// the population by housing (beds/huts), which this slice does not model, so the
/// cap is the bound that keeps a repeated `/minecolonies citizen hire` from growing
/// both the saved roster and the live mob count without limit. The server refuses a
/// hire at the cap (`hire_refusal`).
pub const MAX_CITIZENS: usize = 16;

/// Why a hire into `colony` is refused, or `None` when the roster has room.
#[must_use]
pub fn hire_refusal(colony: &Colony) -> Option<&'static str> {
    (colony.citizens.len() >= MAX_CITIZENS).then_some(
        "the colony's roster is full (16 citizens): this slice has no housing to grow it",
    )
}

/// Whether the player named by `actor` (a UUID as text) owns `colony`. Managing a
/// colony — rename, radius, hire, job assignment — is the owner's alone: a nearby
/// player without a colony is not delegated any permission by standing there.
#[must_use]
pub fn may_manage(colony: &Colony, actor: &str) -> bool {
    !actor.is_empty() && colony.owner == actor
}

impl fmt::Display for RosterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCitizen(id) => write!(f, "no citizen {id}"),
        }
    }
}

impl std::error::Error for RosterError {}

/// The entity tags that link a citizen to its colony and its job (API 386: tags are saved).
#[must_use]
pub fn colony_tag(colony_id: u32) -> String {
    format!("{COLONY_TAG_PREFIX}{colony_id}")
}

/// The tag prefix a citizen carries for its colony.
pub const COLONY_TAG_PREFIX: &str = "minecolonies.colony=";

/// The colony id in a citizen's tags.
#[must_use]
pub fn read_colony_tag(tags: &[String]) -> Option<u32> {
    tags.iter()
        .find_map(|tag| tag.strip_prefix(COLONY_TAG_PREFIX))
        .and_then(|id| id.parse().ok())
}

/// Whether this work tick belongs to the citizen: one work step every `delay` ticks, the
/// citizens spread across the interval by their entity id.
#[must_use]
pub fn should_work(game_time: i64, entity: u32, delay: u64) -> bool {
    if delay == 0 {
        return false;
    }
    let phase = i64::from(entity) % delay as i64;
    // `rem_euclid` keeps the phase right for a negative or wrapping game time.
    game_time.rem_euclid(delay as i64) == phase
}

/// What the farmer does on one work tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Walk toward the crop (the farmer), the log (the lumberjack), the mob (the guard).
    Walk([f64; 3]),
    /// Harvest the crop at the position.
    Harvest(Pos),
    /// Break the log at the position: the lumberjack's action.
    Fell(Pos),
    /// Strike the mob at the position: the guard's action.
    Attack(Pos),
    /// Place the next wall block of the hut's ring at the position: the builder's action.
    Build(Pos),
    /// Hand the carried item over to the citizen at the position: the courier's action.
    Deliver(Pos),
}

/// The farmer's step: walk toward the crop while it is farther than `reach`, harvest it
/// otherwise. None when there is nothing to work.
#[must_use]
pub fn farmer_step(citizen: [f64; 3], crop: Option<Pos>, reach: f64) -> Option<Step> {
    let crop = crop?;
    let dx = f64::from(crop.x) + 0.5 - citizen[0];
    let dz = f64::from(crop.z) + 0.5 - citizen[2];
    if dx.hypot(dz) <= reach {
        return Some(Step::Harvest(crop));
    }
    Some(Step::Walk(step_toward(citizen, crop, FARMER_STRIDE)))
}

/// One stride from `from` toward `to`, at most `stride` blocks horizontally, keeping `y`.
#[must_use]
pub fn step_toward(from: [f64; 3], to: Pos, stride: f64) -> [f64; 3] {
    // Aim at the crop block's middle: a block's position is its low corner.
    let dx = f64::from(to.x) + 0.5 - from[0];
    let dz = f64::from(to.z) + 0.5 - from[2];
    let distance = dx.hypot(dz);
    if distance <= stride {
        return [f64::from(to.x) + 0.5, from[1], f64::from(to.z) + 0.5];
    }
    [
        from[0] + dx / distance * stride,
        from[1],
        from[2] + dz / distance * stride,
    ]
}

/// The courier's step: walk toward the citizen that asked while it is farther than `reach`,
/// hand the item over otherwise. None when no delivery waits.
#[must_use]
pub fn delivery_step(citizen: [f64; 3], target: Option<Pos>, reach: f64) -> Option<Step> {
    let target = target?;
    let dx = f64::from(target.x) + 0.5 - citizen[0];
    let dz = f64::from(target.z) + 0.5 - citizen[2];
    if dx.hypot(dz) <= reach {
        return Some(Step::Deliver(target));
    }
    Some(Step::Walk(step_toward(citizen, target, DELIVERY_STRIDE)))
}

// ---------------------------------------------------------------------------
// The scythe: a player's harvest on use, and the wear the tool takes
// ---------------------------------------------------------------------------

/// How far a player reaches with an item: vanilla's block interaction range, 4.5 blocks
/// (`Player.blockInteractionRange`). A crop farther than this is not in front of the player.
pub const SCYTHE_REACH: f64 = 4.5;
/// The durability a scythe loses for one harvest: one point, as a vanilla tool loses one per use.
pub const SCYTHE_WEAR: i32 = 1;

/// The first block cell on the ray from `eye` along `view` within `reach`, where `stops` says a
/// cell stops the ray (a non-air block). `view` is a unit vector, so `reach` is in blocks.
///
/// A voxel walk, one cell boundary at a time, so no cell the ray crosses is skipped; a ray
/// through an edge may check both cells, which errs towards finding a block. The starting cell
/// is checked too (an eye inside a block sees it).
#[must_use]
pub fn ray_target(
    eye: [f64; 3],
    view: [f64; 3],
    reach: f64,
    stops: impl Fn(Pos) -> bool,
) -> Option<Pos> {
    let mut cell = [
        eye[0].floor() as i32,
        eye[1].floor() as i32,
        eye[2].floor() as i32,
    ];
    // Per axis: the step's sign, the ray length to the next boundary, and the length between
    // two boundaries (`1 / |view|`).
    let mut step = [0i32; 3];
    let mut t_max = [f64::INFINITY; 3];
    let mut t_delta = [f64::INFINITY; 3];
    for (axis, sight) in view.iter().enumerate() {
        if *sight == 0.0 {
            continue;
        }
        let forward = *sight > 0.0;
        step[axis] = if forward { 1 } else { -1 };
        t_delta[axis] = 1.0 / sight.abs();
        // The first cell boundary in the look's direction (the cell's low corner backwards).
        let boundary = f64::from(cell[axis] + if forward { 1 } else { 0 });
        t_max[axis] = (boundary - eye[axis]) / *sight;
    }
    loop {
        let pos = Pos::new(cell[0], cell[1], cell[2]);
        if stops(pos) {
            return Some(pos);
        }
        let next = t_max[0].min(t_max[1]).min(t_max[2]);
        if next > reach {
            return None;
        }
        // Every axis whose boundary is at `next` advances together, so a ray through a corner
        // steps into the diagonal cell instead of checking it only from one side.
        for axis in 0..3 {
            if t_max[axis] == next {
                cell[axis] += step[axis];
                t_max[axis] += t_delta[axis];
            }
        }
    }
}

/// What one scythe use does to the block in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScytheCut {
    /// The age the crop is left at: the harvest keeps the plant, replanted.
    pub replant: &'static str,
    /// The durability the scythe loses.
    pub wear: i32,
}

/// The scythe's use on `block`, whose `age` property is `age`: a mature wheat is cut and left
/// replanted, and the scythe wears. Anything else is left alone and wears nothing.
///
/// The port carries one crop, so wheat is the crop; a block tag would be the general form and
/// the SDK exposes no block-tag query (the lumberjack's `is_log` has the same reason).
#[must_use]
pub fn scythe_cut(block: &str, age: Option<&str>) -> Option<ScytheCut> {
    if block != WHEAT || age != Some(WHEAT_MAX_AGE) {
        return None;
    }
    Some(ScytheCut {
        replant: WHEAT_REPLANT_AGE,
        wear: SCYTHE_WEAR,
    })
}

// ---------------------------------------------------------------------------
// The lumberjack: a whole tree, felled from the top, replanted on its stump's soil
// ---------------------------------------------------------------------------

/// Whether `id` is a tree's trunk block: `minecraft:logs` is `*_log`, `*_wood`, `*_stem` and
/// `*_hyphae` at 26.3 (`block-tags.json`), and the SDK exposes no block-tag query, so the id is
/// the rule. Leaves are not logs and are never touched by a lumberjack.
#[must_use]
pub fn is_log(id: &str) -> bool {
    let path = id.split_once(':').map_or(id, |(_, path)| path);
    ["_log", "_wood", "_stem", "_hyphae"]
        .iter()
        .any(|suffix| path.ends_with(suffix))
}

/// The sapling that replants the tree `log` came from, or None for something that is not a trunk.
///
/// A stripped trunk replants its family (`stripped_oak_log` → `minecraft:oak_sapling`), and the
/// Nether's stems grow fungi (`crimson_stem` → `minecraft:crimson_fungus`), which is what
/// upstream's sapling map answers for them.
#[must_use]
pub fn sapling_for(log: &str) -> Option<String> {
    let (namespace, path) = log.split_once(':')?;
    let path = path.strip_prefix("stripped_").unwrap_or(path);
    let family = ["_log", "_wood", "_stem", "_hyphae"]
        .iter()
        .find_map(|suffix| path.strip_suffix(suffix))?;
    let sapling = match family {
        "crimson" | "warped" => format!("{namespace}:{family}_fungus"),
        _ => format!("{namespace}:{family}_sapling"),
    };
    Some(sapling)
}

/// Whether a sapling may be planted on `soil` (`SaplingBlock.canSurvive`'s ground, plus the
/// farmland a colony's own farm leaves behind).
#[must_use]
pub fn grows_a_sapling(soil: &str) -> bool {
    matches!(
        soil,
        "minecraft:dirt"
            | "minecraft:grass_block"
            | "minecraft:podzol"
            | "minecraft:coarse_dirt"
            | "minecraft:rooted_dirt"
            | "minecraft:moss_block"
            | "minecraft:farmland"
            | "minecraft:mud"
            | "minecraft:muddy_mangrove_roots"
    )
}

/// One tree: every log of the connected cluster, and the trunk they hang on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    /// The trunk block every log of the cluster is (`minecraft:oak_log`, …).
    pub log: String,
    /// The cluster, in the order a lumberjack fells it: the highest log first, so the trunk is
    /// never left floating above the one being cut.
    pub logs: Vec<Pos>,
}

impl Tree {
    /// The log to cut next: the highest one left.
    #[must_use]
    pub fn next(&self) -> Option<Pos> {
        self.logs.first().copied()
    }

    /// How many logs the tree still has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.logs.len()
    }

    /// Whether the tree has been felled.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.logs.is_empty()
    }

    /// The stump's log: the lowest one, whose soil the sapling goes back onto.
    #[must_use]
    pub fn stump(&self) -> Option<Pos> {
        self.logs
            .iter()
            .copied()
            .min_by_key(|pos| (pos.y, pos.x, pos.z))
    }
}

/// The tree `seed` belongs to: its connected logs of the same block, by six-neighbour steps,
/// bounded by [`MAX_TREE_LOGS`] and the `TREE_REACH_*` window so one work tick cannot scan a
/// forest.
#[must_use]
pub fn tree_at(seed: Pos, log: &str, block: impl Fn(Pos) -> Option<String>) -> Tree {
    // Six-neighbour steps: a trunk is a column, and a branch is joined to it face to face.
    const NEIGHBOURS: [(i32, i32, i32); 6] = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    let mut logs = vec![seed];
    let mut index = 0;
    'fill: while index < logs.len() {
        let at = logs[index];
        index += 1;
        for (dx, dy, dz) in NEIGHBOURS {
            let next = Pos::new(at.x + dx, at.y + dy, at.z + dz);
            if next.y > seed.y + TREE_REACH_UP || next.y < seed.y - TREE_REACH_DOWN {
                continue;
            }
            if logs.contains(&next) || block(next).as_deref() != Some(log) {
                continue;
            }
            logs.push(next);
            if logs.len() >= MAX_TREE_LOGS {
                break 'fill;
            }
        }
    }
    // Felled from the top down: the trunk is never left hanging over the log being cut.
    logs.sort_by(|a, b| b.y.cmp(&a.y).then(a.x.cmp(&b.x)).then(a.z.cmp(&b.z)));
    Tree {
        log: log.to_owned(),
        logs,
    }
}

/// The lumberjack's step: walk toward the next log while it is farther than `reach`, fell it
/// otherwise. None when there is no tree.
#[must_use]
pub fn lumberjack_step(citizen: [f64; 3], tree: Option<&Tree>, reach: f64) -> Option<Step> {
    let next = tree?.next()?;
    let dx = f64::from(next.x) + 0.5 - citizen[0];
    let dz = f64::from(next.z) + 0.5 - citizen[2];
    if dx.hypot(dz) <= reach {
        return Some(Step::Fell(next));
    }
    Some(Step::Walk(step_toward(citizen, next, LUMBERJACK_STRIDE)))
}

// ---------------------------------------------------------------------------
// The miner: a 1×1 shaft straight down, stopping at bedrock, liquid and the colony's edge
// ---------------------------------------------------------------------------

/// Whether a block is a fluid a miner must not open into.
#[must_use]
pub fn is_liquid(id: &str) -> bool {
    matches!(
        id,
        "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column"
    ) || id.ends_with("_water")
        || id.ends_with("_lava")
        || id.ends_with(":water")
        || id.ends_with(":lava")
}

/// Why a shaft stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MineStop {
    /// `minecraft:bedrock` is in the way: upstream never mines it.
    Bedrock,
    /// Water or lava is in the way: upstream will not open a shaft into it.
    Liquid,
    /// The miner stands outside the colony it works for.
    OutsideColony,
    /// Nothing is left to dig (the scan reached the floor).
    Nothing,
}

/// What a miner's work tick does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mining {
    /// The block to break: the first one under the shaft.
    Next(Pos),
    /// The shaft stops, with the reason.
    Stop(MineStop),
}

/// The miner's next block: the first block under `stand` that is not air, down to `floor`.
/// `block` answers what stands at a position (None for an unloaded one). The shaft is the one
/// column `stand` occupies, so it never leaves the colony's claim while `stand` is inside it.
#[must_use]
pub fn miner_next(
    stand: Pos,
    colony: &Colony,
    floor: i32,
    block: impl Fn(Pos) -> Option<String>,
) -> Mining {
    if !colony.contains(stand) {
        return Mining::Stop(MineStop::OutsideColony);
    }
    // One column, from the block under the miner down: the first block that is not air is the
    // shaft's next block, so a shaft that already has a hole in it is not dug twice.
    for y in (floor..stand.y).rev() {
        let pos = Pos::new(stand.x, y, stand.z);
        let Some(id) = block(pos) else {
            continue;
        };
        if id == AIR {
            continue;
        }
        if id == BEDROCK {
            return Mining::Stop(MineStop::Bedrock);
        }
        if is_liquid(&id) {
            return Mining::Stop(MineStop::Liquid);
        }
        return Mining::Next(pos);
    }
    Mining::Stop(MineStop::Nothing)
}

// ---------------------------------------------------------------------------
// The guard: a hostile mob inside the colony, struck while it can be reached
// ---------------------------------------------------------------------------

/// One mob a guard could see: where it stands and whether its type is hostile. The glue reads
/// the pin's own category (`EntityRef::classification`, `MobCategory::Monster`); the rule below
/// decides which one is the target, so the choice is unit-tested without a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MobSighting {
    pub pos: Pos,
    pub hostile: bool,
}

/// The guard's target: the nearest hostile mob inside the colony, within [`GUARD_SEARCH`]
/// horizontally and [`GUARD_HEIGHT`] vertically. None when nothing hostile is near.
#[must_use]
pub fn guard_target(guard: [f64; 3], mobs: &[MobSighting], colony: &Colony) -> Option<Pos> {
    let centre = Pos::new(
        guard[0].floor() as i32,
        guard[1].floor() as i32,
        guard[2].floor() as i32,
    );
    let distance = |pos: Pos| horizontal_distance(centre, pos);
    mobs.iter()
        .filter(|mob| {
            mob.hostile
                && colony.contains(mob.pos)
                && (mob.pos.y - centre.y).abs() <= GUARD_HEIGHT
                && distance(mob.pos) <= f64::from(GUARD_SEARCH)
        })
        .min_by(|a, b| distance(a.pos).total_cmp(&distance(b.pos)))
        .map(|mob| mob.pos)
}

/// The guard's step: walk toward the mob while it is farther than `reach`, strike it otherwise.
/// None when there is no mob.
#[must_use]
pub fn guard_step(citizen: [f64; 3], mob: Option<Pos>, reach: f64) -> Option<Step> {
    let mob = mob?;
    let dx = f64::from(mob.x) + 0.5 - citizen[0];
    let dz = f64::from(mob.z) + 0.5 - citizen[2];
    if dx.hypot(dz) <= reach {
        return Some(Step::Attack(mob));
    }
    Some(Step::Walk(step_toward(citizen, mob, GUARD_STRIDE)))
}

/// A saved value of the colony record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i32),
    Long(i64),
    Str(String),
    /// The roster, as it is written out: one row per citizen.
    Citizens(Vec<CitizenRow>),
    /// The open requests, as they are written out.
    Requests(Vec<RequestRow>),
    /// The cancelled requests, as they are written out.
    Dismissed(Vec<DismissedRow>),
}

/// One roster row as it saves: the saved job spelling and the saved saturation, not a parsed
/// citizen. `saturation` is `None` for a row written before the field existed, which reads as
/// full (upstream's value for a new citizen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitizenRow {
    pub id: String,
    pub name: String,
    pub job: String,
    pub saturation: Option<u8>,
}

/// One request row as it saves. `need` is `None` for a row written before the kind existed: a
/// 0.2.6 record's request was a tool request, so an absent kind reads as [`Need::Tool`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestRow {
    pub citizen: String,
    pub name: String,
    pub job: String,
    pub need: Option<Need>,
    pub item: String,
}

/// One cancelled-request row as it saves. `need` is `None` for a row written before the kind
/// existed, read as a tool request like [`RequestRow`]'s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DismissedRow {
    pub citizen: String,
    pub need: Option<Need>,
    pub item: String,
}

/// Why a saved record could not be read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    Missing(&'static str),
    Kind(&'static str),
    Job(String),
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(key) => write!(f, "the colony record has no {key}"),
            Self::Kind(key) => write!(f, "the colony record's {key} has the wrong kind"),
            Self::Job(job) => write!(f, "unknown job {job}"),
        }
    }
}

impl std::error::Error for RecordError {}

/// The record's saved fields: a stable key per value, in one order.
#[must_use]
pub fn colony_fields(colony: &Colony) -> Vec<(&'static str, Value)> {
    vec![
        (
            "Id",
            Value::Int(i32::try_from(colony.id).unwrap_or(i32::MAX)),
        ),
        ("Name", Value::Str(colony.name.clone())),
        ("Owner", Value::Str(colony.owner.clone())),
        ("OwnerName", Value::Str(colony.owner_name.clone())),
        ("Center", Value::Long(pack_pos(colony.center))),
        ("Size", Value::Int(colony.size_chunks)),
        ("Founded", Value::Long(colony.founded)),
        (
            "Harvested",
            Value::Long(i64::try_from(colony.harvested).unwrap_or(i64::MAX)),
        ),
        (
            "Felled",
            Value::Long(i64::try_from(colony.felled).unwrap_or(i64::MAX)),
        ),
        (
            "Dug",
            Value::Long(i64::try_from(colony.dug).unwrap_or(i64::MAX)),
        ),
        (
            "Killed",
            Value::Long(i64::try_from(colony.killed).unwrap_or(i64::MAX)),
        ),
        (
            "Meals",
            Value::Long(i64::try_from(colony.meals).unwrap_or(i64::MAX)),
        ),
        (
            "Crafted",
            Value::Long(i64::try_from(colony.crafted).unwrap_or(i64::MAX)),
        ),
        ("Happiness", Value::Int(i32::from(colony.happiness))),
        // The raid: its wave (0 = none) and its raiders' ids, so a raid survives a relaunch.
        (
            "RaidWave",
            Value::Int(
                colony
                    .raid
                    .as_ref()
                    .map_or(0, |raid| i32::try_from(raid.wave).unwrap_or(i32::MAX)),
            ),
        ),
        (
            "RaidRaiders",
            Value::Str(
                colony
                    .raid
                    .as_ref()
                    .map(|raid| raid.raiders.join(","))
                    .unwrap_or_default(),
            ),
        ),
        (
            "Citizens",
            Value::Citizens(
                colony
                    .citizens
                    .iter()
                    .map(|citizen| CitizenRow {
                        id: citizen.id.clone(),
                        name: citizen.name.clone(),
                        job: citizen.job.id().to_owned(),
                        saturation: Some(citizen.saturation),
                    })
                    .collect(),
            ),
        ),
        (
            "Requests",
            Value::Requests(
                colony
                    .requests
                    .iter()
                    .map(|request| RequestRow {
                        citizen: request.citizen.clone(),
                        name: request.name.clone(),
                        job: request.job.id().to_owned(),
                        need: Some(request.need),
                        item: request.item.clone(),
                    })
                    .collect(),
            ),
        ),
        (
            "Dismissed",
            Value::Dismissed(
                colony
                    .dismissed
                    .iter()
                    .map(|cancelled| DismissedRow {
                        citizen: cancelled.citizen.clone(),
                        need: Some(cancelled.need),
                        item: cancelled.item.clone(),
                    })
                    .collect(),
            ),
        ),
    ]
}
/// The record back from its saved fields (the inverse of [`colony_fields`]).
///
/// `Felled` and `Dug` are optional: a record a 0.2.1 colony saved has neither, and reading it
/// must not fail (the two counters then start at zero).
///
/// # Errors
/// `Missing` for a required key, `Kind` for a value of the wrong type, `Job` for a job id this
/// slice does not know.
pub fn colony_from_fields(fields: &[(&str, Value)]) -> Result<Colony, RecordError> {
    let map: BTreeMap<&str, &Value> = fields.iter().map(|(key, value)| (*key, value)).collect();
    let text = |key: &'static str| match map.get(key) {
        Some(Value::Str(text)) => Ok(text.clone()),
        Some(_) => Err(RecordError::Kind(key)),
        None => Err(RecordError::Missing(key)),
    };
    let int = |key: &'static str| match map.get(key) {
        Some(Value::Int(value)) => Ok(*value),
        Some(_) => Err(RecordError::Kind(key)),
        None => Err(RecordError::Missing(key)),
    };
    let long = |key: &'static str| match map.get(key) {
        Some(Value::Long(value)) => Ok(*value),
        Some(_) => Err(RecordError::Kind(key)),
        None => Err(RecordError::Missing(key)),
    };
    // A counter that a record saved before it existed does not carry: zero, not an error.
    let counter = |key: &'static str| match map.get(key) {
        Some(Value::Long(value)) => u64::try_from(*value).map_err(|_| RecordError::Kind(key)),
        Some(_) => Err(RecordError::Kind(key)),
        None => Ok(0),
    };
    let mut citizens = Vec::new();
    match map.get("Citizens") {
        Some(Value::Citizens(rows)) => {
            for row in rows {
                let job =
                    Job::from_id(&row.job).ok_or_else(|| RecordError::Job(row.job.clone()))?;
                citizens.push(Citizen {
                    id: row.id.clone(),
                    name: row.name.clone(),
                    job,
                    // A row saved before saturation existed reads as a new citizen's: full.
                    saturation: row.saturation.unwrap_or(MAX_SATURATION),
                });
            }
        }
        Some(_) => return Err(RecordError::Kind("Citizens")),
        None => return Err(RecordError::Missing("Citizens")),
    }
    let mut requests = Vec::new();
    match map.get("Requests") {
        Some(Value::Requests(rows)) => {
            for row in rows {
                let job =
                    Job::from_id(&row.job).ok_or_else(|| RecordError::Job(row.job.clone()))?;
                requests.push(Request {
                    citizen: row.citizen.clone(),
                    name: row.name.clone(),
                    job,
                    // A row saved before the kind existed was a tool request.
                    need: row.need.unwrap_or(Need::Tool),
                    item: row.item.clone(),
                });
            }
        }
        Some(_) => return Err(RecordError::Kind("Requests")),
        None => {}
    }
    // A cancellation is optional too: a record saved before the request GUI existed has none.
    let mut dismissed = Vec::new();
    match map.get("Dismissed") {
        Some(Value::Dismissed(rows)) => {
            for row in rows {
                dismissed.push(Dismissed {
                    citizen: row.citizen.clone(),
                    // A row saved before the kind existed was a tool request.
                    need: row.need.unwrap_or(Need::Tool),
                    item: row.item.clone(),
                });
            }
        }
        Some(_) => return Err(RecordError::Kind("Dismissed")),
        None => {}
    }
    // A raid a record saved before it existed does not carry: no raid (wave 0).
    let raid = match map.get("RaidWave") {
        Some(Value::Int(0)) | None => None,
        Some(Value::Int(wave)) => Some(Raid {
            wave: u32::try_from(*wave).map_err(|_| RecordError::Kind("RaidWave"))?,
            raiders: match map.get("RaidRaiders") {
                Some(Value::Str(ids)) => ids
                    .split(',')
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .collect(),
                Some(_) => return Err(RecordError::Kind("RaidRaiders")),
                None => Vec::new(),
            },
        }),
        Some(_) => return Err(RecordError::Kind("RaidWave")),
    };
    Ok(Colony {
        id: u32::try_from(int("Id")?).map_err(|_| RecordError::Kind("Id"))?,
        name: text("Name")?,
        owner: text("Owner")?,
        owner_name: text("OwnerName")?,
        center: unpack_pos(long("Center")?),
        size_chunks: int("Size")?,
        founded: long("Founded")?,
        harvested: u64::try_from(long("Harvested")?).map_err(|_| RecordError::Kind("Harvested"))?,
        felled: counter("Felled")?,
        dug: counter("Dug")?,
        killed: counter("Killed")?,
        meals: counter("Meals")?,
        crafted: counter("Crafted")?,
        // A record saved before happiness existed: a colony at its maximum, as a new one is.
        happiness: match map.get("Happiness") {
            Some(Value::Int(value)) => {
                u8::try_from(*value).map_err(|_| RecordError::Kind("Happiness"))?
            }
            Some(_) => return Err(RecordError::Kind("Happiness")),
            None => MAX_HAPPINESS,
        },
        raid,
        requests,
        dismissed,
        citizens,
    })
}

/// A position packed into one `long`, the colony record's `Center` field.
#[must_use]
pub fn pack_pos(pos: Pos) -> i64 {
    (i64::from(pos.x & 0xFF_FFFF) << 40)
        | (i64::from(pos.y & 0xFFF) << 28)
        | i64::from(pos.z & 0xFF_FFFF)
}

/// A position back from its packed `long`.
#[must_use]
pub fn unpack_pos(packed: i64) -> Pos {
    Pos::new(
        sign_extend(packed >> 40, 24),
        sign_extend(packed >> 28, 12),
        sign_extend(packed, 28),
    )
}

/// Sign-extends the low `bits` of `value` to an `i32`.
fn sign_extend(value: i64, bits: u32) -> i32 {
    let shift = 32 - bits;
    ((value << shift) as i32) >> shift
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner() -> Owner {
        Owner {
            id: "00000000-0000-0000-0000-000000000001".to_owned(),
            name: "Builder".to_owned(),
        }
    }

    fn centre() -> Pos {
        Pos::new(200, 101, 0)
    }

    fn existing(id: u32, name: &str, owner: &str, x: i32, z: i32) -> TownHall {
        TownHall {
            id,
            name: name.to_owned(),
            owner: owner.to_owned(),
            center: Pos::new(x, 101, z),
        }
    }

    // --- names -----------------------------------------------------------------------------

    #[test]
    fn a_name_is_trimmed_and_kept() {
        assert_eq!(validate_name("  Riverside "), Ok("Riverside".to_owned()));
    }

    #[test]
    fn an_empty_name_is_refused() {
        assert_eq!(validate_name("   "), Err(Refusal::EmptyName));
    }

    #[test]
    fn a_name_of_25_characters_fits_and_26_do_not() {
        let ok = "a".repeat(MAX_NAME_CHARS);
        assert_eq!(validate_name(&ok), Ok(ok));
        assert_eq!(
            validate_name(&"a".repeat(MAX_NAME_CHARS + 1)),
            Err(Refusal::BadName)
        );
    }

    #[test]
    fn a_name_with_a_control_character_is_refused() {
        assert_eq!(validate_name("two\nlines"), Err(Refusal::BadName));
    }

    #[test]
    fn the_default_name_is_the_owners_pattern() {
        assert_eq!(default_name("Builder"), "Builder's Colony");
    }

    // --- distance and radius ---------------------------------------------------------------

    #[test]
    fn the_founding_distance_is_eight_chunks() {
        assert_eq!(founding_distance_blocks(), 128);
    }

    #[test]
    fn the_distance_is_horizontal_only() {
        let a = Pos::new(0, 64, 0);
        let b = Pos::new(3, 640, 4);
        assert!((horizontal_distance(a, b) - 5.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_initial_radius_is_four_chunks() {
        assert_eq!(radius_blocks(INITIAL_COLONY_SIZE_CHUNKS), 64);
        assert_eq!(radius_blocks(0), 0);
    }

    #[test]
    fn the_colony_is_a_square_of_any_height() {
        let c = centre();
        assert!(in_colony(c, 4, Pos::new(264, 101, 0)));
        assert!(in_colony(c, 4, Pos::new(200, -60, 64)));
        assert!(!in_colony(c, 4, Pos::new(265, 101, 0)));
        assert!(!in_colony(c, 4, Pos::new(200, 101, -65)));
    }

    #[test]
    fn the_size_is_clamped_to_the_config() {
        assert_eq!(clamp_size(0), 1);
        assert_eq!(clamp_size(4), 4);
        assert_eq!(clamp_size(99), MAX_COLONY_SIZE_CHUNKS);
    }

    #[test]
    fn a_huts_claim_grows_the_colony_from_its_chunk() {
        // The town hall at chunk (125, 0): a hut four chunks east claims chunk 129 ± 1, whose
        // farthest chunk is 5, so the colony's square grows from 4 to 5 chunks (64 -> 80).
        let hall = Pos::new(2000, 101, 0);
        assert_eq!(claimed_size(4, hall, Pos::new(2064, 101, 0), 1), 5);
        assert_eq!(radius_blocks(5), 80);
    }

    #[test]
    fn a_hut_in_the_halls_own_chunk_changes_nothing() {
        let hall = Pos::new(2000, 101, 0);
        assert_eq!(claimed_size(4, hall, Pos::new(2003, 101, 3), 1), 4);
    }

    #[test]
    fn a_huts_claim_never_passes_the_maximum() {
        let hall = Pos::new(2000, 101, 0);
        // Twenty chunks out with a range of one would reach chunk 21, which the claim skips.
        assert_eq!(
            claimed_size(4, hall, Pos::new(2320, 101, 0), 1),
            MAX_COLONY_SIZE_CHUNKS
        );
        assert_eq!(radius_blocks(MAX_COLONY_SIZE_CHUNKS), 320);
        // Far past the maximum every chunk of the square is skipped, so nothing grows.
        assert_eq!(claimed_size(4, hall, Pos::new(2600, 101, 0), 1), 4);
    }

    #[test]
    fn the_guard_towers_claim_is_wider_than_the_other_huts() {
        assert_eq!(claim_range_at(GUARD_HUT, 1), 2);
        assert_eq!(claim_range_at(FARMER_HUT, 1), 1);
        // Nineteen chunks out with a range of two reaches chunk 21: capped at 20.
        let hall = Pos::new(2000, 101, 0);
        assert_eq!(
            claimed_size(
                19,
                hall,
                Pos::new(2304, 101, 0),
                claim_range_at(GUARD_HUT, 1)
            ),
            MAX_COLONY_SIZE_CHUNKS
        );
    }

    #[test]
    fn the_size_change_line_is_upstreams() {
        assert_eq!(
            size_change_line(1, "farmer's hut"),
            "All land within 1 chunks of farmer's hut has been claimed."
        );
    }

    #[test]
    fn a_buildings_claim_radius_follows_its_level() {
        // AbstractBuilding: 1 at levels 1-3, 2 at 4-5.
        let farmer: Vec<i32> = (1..=MAX_BUILDING_LEVEL)
            .map(|level| claim_range_at(FARMER_HUT, level))
            .collect();
        assert_eq!(farmer, vec![1, 1, 1, 2, 2]);
        // The guard tower overrides it: 2 at level 1, 3 above (BuildingGuardTower.java:52).
        let guard: Vec<i32> = (1..=MAX_BUILDING_LEVEL)
            .map(|level| claim_range_at(GUARD_HUT, level))
            .collect();
        assert_eq!(guard, vec![2, 3, 3, 3, 3]);
        // The town hall's own table (BuildingTownHall.java:182).
        let hall: Vec<i32> = (1..=MAX_BUILDING_LEVEL)
            .map(|level| claim_range_at(TOWN_HALL, level))
            .collect();
        assert_eq!(hall, vec![1, 1, 2, 3, 5]);
        // A level outside 1..=5 is clamped to the building's range.
        assert_eq!(claim_range_at(FARMER_HUT, 0), 1);
        assert_eq!(claim_range_at(FARMER_HUT, 9), 2);
    }

    #[test]
    fn a_level_crossing_the_breakpoint_widens_the_claim() {
        // The slice-15 scenario: a hut four chunks from the hall. Range 1 reaches chunk five,
        // range 2 chunk six (96 blocks).
        let hall = Pos::new(2000, 101, 0);
        let hut = Pos::new(2064, 101, 0);
        assert_eq!(claimed_size(5, hall, hut, claim_range_at(FARMER_HUT, 3)), 5);
        assert_eq!(claimed_size(5, hall, hut, claim_range_at(FARMER_HUT, 4)), 6);

        assert_eq!(radius_blocks(6), 96);
    }

    #[test]
    fn an_upgrade_stops_at_the_maximum_level() {
        assert_eq!(upgraded_level(1), 2);
        assert_eq!(upgraded_level(3), 4);
        assert_eq!(upgraded_level(MAX_BUILDING_LEVEL), MAX_BUILDING_LEVEL);
        // A level read from an old or damaged record is brought into range first.
        assert_eq!(upgraded_level(0), 2);
        assert_eq!(upgraded_level(9), MAX_BUILDING_LEVEL);
    }

    #[test]
    fn a_level_reads_as_its_job_info_suffix() {
        assert_eq!(level_suffix(Some(1)), ", level 1");
        assert_eq!(level_suffix(Some(4)), ", level 4");
        assert_eq!(level_suffix(Some(0)), ", level 1");
        assert_eq!(level_suffix(Some(9)), ", level 5");
        assert_eq!(level_suffix(None), "");
    }

    #[test]
    fn a_hut_resolves_from_the_names_a_player_types() {
        assert_eq!(hut_for("farmer"), Some(FARMER_HUT));
        assert_eq!(hut_for("blockhutfarmer"), Some(FARMER_HUT));
        assert_eq!(hut_for("minecolonies:blockhutfarmer"), Some(FARMER_HUT));
        assert_eq!(hut_for("mine"), Some(MINER_HUT));
        assert_eq!(hut_for("guardtower"), Some(GUARD_HUT));
        assert_eq!(hut_for("dininghall"), Some(COOK_HUT));
        assert_eq!(hut_for("minecolonies:blockhutsawmill"), Some(SAWMILL_HUT));
        assert_eq!(hut_for("no_such_building"), None);
    }

    #[test]
    fn a_building_names_its_job() {
        assert_eq!(job_of_building(FARMER_HUT), Some(Job::Farmer));
        assert_eq!(job_of_building(GUARD_HUT), Some(Job::Guard));
        assert_eq!(job_of_building("minecraft:dirt"), None);
    }

    // --- founding --------------------------------------------------------------------------

    #[test]
    fn a_founding_far_from_every_colony_succeeds() {
        let founded = founding_refusal(
            "Riverside",
            Some(&owner()),
            centre(),
            &[existing(1, "Old Town", "someone-else", 0, 0)],
        )
        .expect("the site is 200 blocks from the only colony");
        assert_eq!(founded.id, 2, "the next id follows the highest");
        assert_eq!(founded.name, "Riverside");
        assert_eq!(founded.center, centre());
        assert_eq!(founded.size_chunks, INITIAL_COLONY_SIZE_CHUNKS);
    }

    #[test]
    fn a_colony_without_an_owner_is_refused() {
        assert_eq!(
            founding_refusal("Riverside", None, centre(), &[]),
            Err(Refusal::NoOwner)
        );
    }

    #[test]
    fn a_colony_without_a_name_is_refused_before_the_distance() {
        assert_eq!(
            founding_refusal(
                "  ",
                Some(&owner()),
                centre(),
                &[existing(1, "Old", "x", 200, 0)]
            ),
            Err(Refusal::EmptyName)
        );
    }

    #[test]
    fn a_site_under_128_blocks_from_another_colony_is_refused() {
        let other = existing(7, "Old Town", "someone-else", 200 + 127, 0);
        match founding_refusal("Riverside", Some(&owner()), centre(), &[other]) {
            Err(Refusal::TooClose { colony, distance }) => {
                assert_eq!(colony, "Old Town");
                assert!((distance - 127.0).abs() < 0.001);
            }
            other => panic!("expected TooClose, got {other:?}"),
        }
    }

    #[test]
    fn a_site_exactly_128_blocks_away_is_allowed() {
        let other = existing(7, "Old Town", "someone-else", 200 + 128, 0);
        assert!(
            founding_refusal("Riverside", Some(&owner()), centre(), &[other]).is_ok(),
            "upstream refuses only under the range (ColonyManager.java:317)"
        );
    }

    #[test]
    fn a_hall_far_below_a_colony_is_still_too_close() {
        // Upstream measures 3D (`BlockPosUtil.getDistance`), so 120 blocks across and 200 down
        // reads as 233 blocks and is allowed; the colony claim is 2D, so the port refuses it.
        let other = TownHall {
            id: 7,
            name: "Old Town".to_owned(),
            owner: "someone-else".to_owned(),
            center: Pos::new(320, 301, 0),
        };
        let deep = Pos::new(200, 101, 0);
        assert!(
            matches!(
                founding_refusal("Riverside", Some(&owner()), deep, &[other]),
                Err(Refusal::TooClose { .. })
            ),
            "120 blocks horizontally is under the range whatever the height difference"
        );
    }

    #[test]
    fn the_owner_of_a_colony_cannot_found_another() {
        let mine = existing(3, "Riverside", &owner().id, 900, 900);
        match founding_refusal("Second", Some(&owner()), centre(), &[mine]) {
            Err(Refusal::AlreadyOwned { colony }) => assert_eq!(colony, "Riverside"),
            other => panic!("expected AlreadyOwned, got {other:?}"),
        }
    }

    #[test]
    fn the_distance_is_checked_before_the_owner() {
        let mine = existing(3, "Riverside", &owner().id, 210, 0);
        assert!(matches!(
            founding_refusal("Second", Some(&owner()), centre(), &[mine]),
            Err(Refusal::TooClose { .. })
        ));
    }

    // --- the saved colony index -------------------------------------------------------------

    fn saved(id: u32, name: &str, x: i32, z: i32) -> TownHall {
        existing(id, name, &owner().id, x, z)
    }

    #[test]
    fn a_hall_whose_chunk_is_not_loaded_is_still_known() {
        let mut index = ColonyIndex::default();
        assert!(index.record(saved(1, "Riverside", 200, 0)));
        // No live hall: the block entity's chunk is unloaded, the index is the witness.
        assert_eq!(index.merged(&[]), vec![saved(1, "Riverside", 200, 0)]);
    }

    #[test]
    fn a_live_hall_replaces_its_saved_row() {
        let mut index = ColonyIndex::default();
        index.record(saved(1, "Old name", 200, 0));
        let live = [saved(1, "Riverside", 210, 0)];
        assert_eq!(index.merged(&live), vec![saved(1, "Riverside", 210, 0)]);
    }

    #[test]
    fn recording_the_same_hall_twice_keeps_one_row_and_says_unchanged() {
        let mut index = ColonyIndex::default();
        assert!(index.record(saved(1, "Riverside", 200, 0)));
        assert!(!index.record(saved(1, "Riverside", 200, 0)));
        assert_eq!(index.rows(), &[saved(1, "Riverside", 200, 0)]);
    }

    #[test]
    fn a_hall_founded_before_the_index_is_added_by_the_merge() {
        let index = ColonyIndex::default();
        assert_eq!(
            index.merged(&[saved(2, "Old Town", 900, 900)]),
            vec![saved(2, "Old Town", 900, 900)]
        );
    }

    #[test]
    fn a_saved_hall_200_blocks_away_refuses_its_owner() {
        let mut index = ColonyIndex::default();
        index.record(saved(1, "Riverside", 200, 0));
        // The far site sees no hall in its loaded chunks; the index is the only witness.
        let known = index.merged(&[]);
        match founding_refusal("Second", Some(&owner()), Pos::new(400, 101, 0), &known) {
            Err(Refusal::AlreadyOwned { colony }) => assert_eq!(colony, "Riverside"),
            other => panic!("expected AlreadyOwned, got {other:?}"),
        }
    }

    // --- the record ------------------------------------------------------------------------

    fn colony() -> Colony {
        Colony {
            id: 4,
            name: "Riverside".to_owned(),
            owner: owner().id,
            owner_name: owner().name,
            center: centre(),
            size_chunks: 6,
            founded: 1234,
            harvested: 9,
            felled: 3,
            dug: 5,
            killed: 0,
            meals: 0,
            crafted: 2,
            happiness: MAX_HAPPINESS,
            raid: None,
            requests: Vec::new(),
            dismissed: Vec::new(),
            citizens: vec![
                Citizen {
                    id: "c-1".to_owned(),
                    name: "Ada".to_owned(),
                    job: Job::Farmer,
                    saturation: MAX_SATURATION,
                },
                Citizen {
                    id: "c-2".to_owned(),
                    name: "Bo".to_owned(),
                    job: Job::Unemployed,
                    saturation: MAX_SATURATION,
                },
            ],
        }
    }

    #[test]
    fn the_record_survives_a_round_trip() {
        let colony = colony();
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn the_fields_are_a_stable_set() {
        let keys: Vec<&str> = colony_fields(&colony())
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(
            keys,
            [
                "Id",
                "Name",
                "Owner",
                "OwnerName",
                "Center",
                "Size",
                "Founded",
                "Harvested",
                "Felled",
                "Dug",
                "Killed",
                "Meals",
                "Crafted",
                "Happiness",
                "RaidWave",
                "RaidRaiders",
                "Citizens",
                "Requests",
                "Dismissed"
            ]
        );
    }

    #[test]
    fn a_record_without_a_name_is_refused() {
        let mut fields = colony_fields(&colony());
        fields.retain(|(key, _)| *key != "Name");
        assert_eq!(
            colony_from_fields(&fields),
            Err(RecordError::Missing("Name"))
        );
    }

    #[test]
    fn a_record_with_a_field_of_the_wrong_kind_is_refused() {
        let mut fields = colony_fields(&colony());
        for (key, value) in &mut fields {
            if *key == "Id" {
                *value = Value::Str("four".to_owned());
            }
        }
        assert_eq!(colony_from_fields(&fields), Err(RecordError::Kind("Id")));
    }

    #[test]
    fn a_record_with_an_unknown_job_is_refused() {
        let mut fields = colony_fields(&colony());
        for (key, value) in &mut fields {
            if *key == "Citizens" {
                *value = Value::Citizens(vec![CitizenRow {
                    id: "c-1".to_owned(),
                    name: "Ada".to_owned(),
                    job: "crafter".to_owned(),
                    saturation: Some(MAX_SATURATION),
                }]);
            }
        }
        assert_eq!(
            colony_from_fields(&fields),
            Err(RecordError::Job("crafter".to_owned()))
        );
    }

    #[test]
    fn the_roster_is_written_as_job_ids() {
        let fields = colony_fields(&colony());
        let Some((_, Value::Citizens(citizens))) =
            fields.iter().find(|(key, _)| *key == "Citizens")
        else {
            panic!("the record has no citizen list");
        };
        assert_eq!(
            citizens[0],
            CitizenRow {
                id: "c-1".to_owned(),
                name: "Ada".to_owned(),
                job: "farmer".to_owned(),
                saturation: Some(MAX_SATURATION),
            }
        );
    }

    // --- jobs and citizens -----------------------------------------------------------------

    #[test]
    fn a_job_round_trips_through_its_id() {
        for job in [Job::Unemployed, Job::Farmer, Job::Guard, Job::Builder] {
            assert_eq!(Job::from_id(job.id()), Some(job));
        }
        assert_eq!(Job::from_id("crafter"), None);
    }

    #[test]
    fn the_farmer_is_labelled() {
        assert_eq!(Job::Farmer.to_string(), "Farmer");
    }

    #[test]
    fn hiring_adds_a_citizen_and_assigning_gives_it_the_job() {
        let mut colony = Colony::founded(
            founding_refusal("Riverside", Some(&owner()), centre(), &[]).expect("a free site"),
            7,
        );
        assert!(colony.citizens.is_empty());
        colony.hire(Citizen {
            id: "c-1".to_owned(),
            name: "Ada".to_owned(),
            job: Job::Unemployed,
            saturation: MAX_SATURATION,
        });
        assert_eq!(colony.citizen("c-1").map(|c| c.job), Some(Job::Unemployed));
        assert_eq!(colony.assign("c-1", Job::Farmer), Ok(()));
        assert_eq!(colony.citizen("c-1").map(|c| c.job), Some(Job::Farmer));
        assert_eq!(
            colony.assign("c-9", Job::Farmer),
            Err(RosterError::UnknownCitizen("c-9".to_owned()))
        );
    }

    #[test]
    fn a_hire_is_refused_once_the_roster_is_at_the_cap() {
        let mut colony = Colony::founded(
            founding_refusal("Riverside", Some(&owner()), centre(), &[]).expect("a free site"),
            7,
        );
        for index in 0..MAX_CITIZENS - 1 {
            colony.hire(Citizen {
                id: format!("c-{index}"),
                name: format!("Citizen {index}"),
                job: Job::Unemployed,
                saturation: MAX_SATURATION,
            });
        }
        assert_eq!(hire_refusal(&colony), None, "one slot short of the cap");
        colony.hire(Citizen {
            id: "c-last".to_owned(),
            name: "Last".to_owned(),
            job: Job::Unemployed,
            saturation: MAX_SATURATION,
        });
        assert!(
            hire_refusal(&colony).is_some(),
            "a full roster must refuse the next hire, not grow the mob count"
        );
    }

    #[test]
    fn only_the_owner_may_manage_a_colony() {
        let colony = Colony::founded(
            founding_refusal("Riverside", Some(&owner()), centre(), &[]).expect("a free site"),
            7,
        );
        assert!(may_manage(&colony, &owner().id));
        assert!(
            !may_manage(&colony, "00000000-0000-0000-0000-000000000002"),
            "a nearby stranger is not the owner"
        );
        assert!(!may_manage(&colony, ""), "an absent actor manages nothing");
    }

    #[test]
    fn a_founded_colony_starts_unworked() {
        let colony = Colony::founded(
            founding_refusal("Riverside", Some(&owner()), centre(), &[]).expect("a free site"),
            7,
        );
        assert_eq!(colony.founded, 7);
        assert_eq!(colony.harvested, 0);
        assert_eq!(colony.size_chunks, INITIAL_COLONY_SIZE_CHUNKS);
    }

    #[test]
    fn a_harvest_counts_once() {
        let mut colony = colony();
        colony.harvest();
        colony.harvest();
        assert_eq!(colony.harvested, 11);
    }

    // --- tags ------------------------------------------------------------------------------

    #[test]
    fn the_colony_tag_names_the_colony() {
        let tags = vec![colony_tag(12), "other".to_owned()];
        assert_eq!(read_colony_tag(&tags), Some(12));
    }

    #[test]
    fn a_citizen_without_a_colony_tag_reads_none() {
        assert_eq!(read_colony_tag(&[]), None);
        assert_eq!(read_colony_tag(&["minecolonies.colony=x".to_owned()]), None);
        assert_eq!(
            read_colony_tag(&["minecolonies.job=farmer".to_owned()]),
            None
        );
    }

    // --- the work tick ---------------------------------------------------------------------

    #[test]
    fn a_citizen_works_once_per_interval_phase() {
        assert!(should_work(40, 0, FARMER_DELAY_TICKS));
        assert!(should_work(41, 1, FARMER_DELAY_TICKS));
        assert!(!should_work(41, 0, FARMER_DELAY_TICKS));
        assert!(!should_work(40, 1, FARMER_DELAY_TICKS));
    }

    #[test]
    fn a_farmer_walks_toward_a_far_crop() {
        let crop = Pos::new(210, 101, 0);
        let step = farmer_step([200.0, 101.0, 0.0], Some(crop), FARMER_REACH);
        match step {
            Some(Step::Walk(to)) => {
                assert!(to[0] > 200.0 && to[0] <= 200.0 + FARMER_STRIDE);
                assert!((to[1] - 101.0).abs() < f64::EPSILON);
            }
            other => panic!("expected a walk, got {other:?}"),
        }
    }

    #[test]
    fn a_farmer_harvests_a_crop_within_reach() {
        let crop = Pos::new(201, 101, 1);
        assert_eq!(
            farmer_step([200.0, 101.0, 0.0], Some(crop), FARMER_REACH),
            Some(Step::Harvest(crop))
        );
    }

    #[test]
    fn a_farmer_with_no_crop_does_nothing() {
        assert_eq!(farmer_step([200.0, 101.0, 0.0], None, FARMER_REACH), None);
    }

    #[test]
    fn a_stride_is_bounded_and_keeps_the_height() {
        let to = step_toward([0.0, 64.0, 0.0], Pos::new(100, 70, 0), 0.6);
        assert!(to[0] > 0.0 && to[0] <= 0.6, "{to:?} is one stride east");
        assert!((to[1] - 64.0).abs() < f64::EPSILON);
        // Aiming at the block's middle stops there instead of overshooting it.
        let to = step_toward([0.0, 64.0, 0.0], Pos::new(0, 0, 0), 5.0);
        assert!(
            (to[0] - 0.5).abs() < 1e-9 && (to[2] - 0.5).abs() < 1e-9,
            "{to:?}"
        );
    }

    // --- the scythe --------------------------------------------------------------------------

    /// A ray's stopper: exactly the cells in the list.
    fn stops_at(blocks: &[(i32, i32, i32)]) -> impl Fn(Pos) -> bool {
        let blocks: Vec<Pos> = blocks
            .iter()
            .map(|(x, y, z)| Pos::new(*x, *y, *z))
            .collect();
        move |pos| blocks.contains(&pos)
    }

    #[test]
    fn a_ray_finds_the_block_it_points_at() {
        let stops = stops_at(&[(0, 2, 3)]);
        assert_eq!(
            ray_target([0.5, 2.5, 0.5], [0.0, 0.0, 1.0], SCYTHE_REACH, stops),
            Some(Pos::new(0, 2, 3))
        );
    }

    #[test]
    fn a_ray_stops_at_the_nearest_block() {
        let stops = stops_at(&[(0, 2, 2), (0, 2, 1)]);
        assert_eq!(
            ray_target([0.5, 2.5, 0.5], [0.0, 0.0, 1.0], SCYTHE_REACH, stops),
            Some(Pos::new(0, 2, 1))
        );
    }

    #[test]
    fn a_ray_does_not_reach_past_its_reach() {
        let stops = stops_at(&[(0, 2, 6)]);
        assert_eq!(
            ray_target([0.5, 2.5, 0.5], [0.0, 0.0, 1.0], SCYTHE_REACH, stops),
            None
        );
    }

    #[test]
    fn a_ray_checks_the_cell_its_eye_is_in() {
        let stops = stops_at(&[(0, 2, 0)]);
        assert_eq!(
            ray_target([0.5, 2.5, 0.5], [0.0, 0.0, 1.0], SCYTHE_REACH, stops),
            Some(Pos::new(0, 2, 0))
        );
    }

    #[test]
    fn a_ray_through_a_corner_still_checks_the_diagonal_cell() {
        // A 45-degree ray from a cell's middle crosses the cell edge exactly: the diagonal cell
        // is only touched at that edge, and a walk that skipped it would miss a crop there.
        let diagonal = std::f64::consts::FRAC_1_SQRT_2;
        let stops = stops_at(&[(1, 2, 1)]);
        assert_eq!(
            ray_target(
                [0.5, 2.5, 0.5],
                [diagonal, 0.0, diagonal],
                SCYTHE_REACH,
                stops
            ),
            Some(Pos::new(1, 2, 1))
        );
    }

    #[test]
    fn a_mature_crop_is_cut_and_the_scythe_wears() {
        assert_eq!(
            scythe_cut(WHEAT, Some(WHEAT_MAX_AGE)),
            Some(ScytheCut {
                replant: WHEAT_REPLANT_AGE,
                wear: SCYTHE_WEAR,
            })
        );
    }

    #[test]
    fn an_immature_crop_is_left_and_the_scythe_does_not_wear() {
        assert_eq!(scythe_cut(WHEAT, Some("3")), None);
        assert_eq!(scythe_cut(WHEAT, None), None);
    }

    #[test]
    fn the_scythe_cuts_crops_and_nothing_else() {
        assert_eq!(scythe_cut("minecraft:stone", Some(WHEAT_MAX_AGE)), None);
    }

    // --- the lumberjack ---------------------------------------------------------------------

    /// A world from a list of `(x, y, z, block id)`; an absent position reads as air.
    fn world(blocks: &[(i32, i32, i32, &'static str)]) -> impl Fn(Pos) -> Option<String> {
        let blocks: Vec<(Pos, &'static str)> = blocks
            .iter()
            .map(|(x, y, z, id)| (Pos::new(*x, *y, *z), *id))
            .collect();
        move |pos| {
            Some(
                blocks
                    .iter()
                    .find(|(at, _)| *at == pos)
                    .map_or(AIR, |(_, id)| *id)
                    .to_owned(),
            )
        }
    }

    #[test]
    fn a_log_is_recognised_by_its_id() {
        for id in [
            "minecraft:oak_log",
            "minecraft:birch_wood",
            "minecraft:warped_stem",
            "minecraft:crimson_hyphae",
            "minecraft:stripped_oak_log",
            "somemod:rubber_log",
        ] {
            assert!(is_log(id), "{id} is a trunk");
        }
        for id in [
            "minecraft:oak_leaves",
            "minecraft:dirt",
            "minecraft:oak_sapling",
            "minecraft:oak_planks",
            "minecraft:logical_crafting_table",
        ] {
            assert!(!is_log(id), "{id} is not a trunk");
        }
    }

    #[test]
    fn a_trunk_names_the_sapling_that_replants_it() {
        assert_eq!(
            sapling_for("minecraft:oak_log").as_deref(),
            Some("minecraft:oak_sapling")
        );
        assert_eq!(
            sapling_for("minecraft:stripped_birch_log").as_deref(),
            Some("minecraft:birch_sapling")
        );
        assert_eq!(
            sapling_for("minecraft:spruce_wood").as_deref(),
            Some("minecraft:spruce_sapling")
        );
        // The Nether's stems grow fungi, not saplings.
        assert_eq!(
            sapling_for("minecraft:crimson_stem").as_deref(),
            Some("minecraft:crimson_fungus")
        );
        assert_eq!(sapling_for("minecraft:oak_leaves"), None);
        assert_eq!(
            sapling_for("oak_log"),
            None,
            "an id without a namespace has no family"
        );
    }

    #[test]
    fn a_tree_is_its_connected_logs_and_nothing_else() {
        let tree = tree_at(
            Pos::new(0, 3, 0),
            "minecraft:oak_log",
            world(&[
                (0, 1, 0, "minecraft:dirt"),
                (0, 2, 0, "minecraft:oak_log"),
                (0, 3, 0, "minecraft:oak_log"),
                (0, 4, 0, "minecraft:oak_log"),
                (1, 4, 0, "minecraft:oak_log"),
                (0, 5, 0, "minecraft:oak_leaves"),
                (1, 4, 1, "minecraft:oak_leaves"),
                (2, 4, 0, "minecraft:birch_log"),
            ]),
        );
        assert_eq!(tree.len(), 4, "{:?}", tree.logs);
        assert!(
            tree.logs.contains(&Pos::new(1, 4, 0)),
            "the branch is part of the tree"
        );
        assert!(
            !tree.logs.contains(&Pos::new(2, 4, 0)),
            "another species is another tree"
        );
        assert!(
            !tree.logs.contains(&Pos::new(0, 5, 0)),
            "a leaf is not a log"
        );
        assert_eq!(tree.stump(), Some(Pos::new(0, 2, 0)));
    }

    #[test]
    fn a_tree_is_felled_from_the_top() {
        let tree = tree_at(
            Pos::new(0, 2, 0),
            "minecraft:oak_log",
            world(&[
                (0, 2, 0, "minecraft:oak_log"),
                (0, 3, 0, "minecraft:oak_log"),
                (0, 4, 0, "minecraft:oak_log"),
            ]),
        );
        assert_eq!(
            tree.next(),
            Some(Pos::new(0, 4, 0)),
            "the highest log goes first"
        );
    }

    #[test]
    fn a_huge_cluster_is_capped_so_one_step_terminates() {
        // A 10x10 plate of logs is 100 logs: one work tick must stop at the cap.
        let plate: Vec<(i32, i32, i32, &'static str)> = (0..10)
            .flat_map(|x| (0..10).map(move |z| (x, 0, z, "minecraft:oak_log")))
            .collect();
        let tree = tree_at(Pos::new(0, 0, 0), "minecraft:oak_log", world(&plate));
        assert_eq!(tree.len(), MAX_TREE_LOGS);
    }

    #[test]
    fn a_lumberjack_walks_to_a_far_tree_and_fells_a_near_one() {
        let tree = tree_at(
            Pos::new(200, 101, 0),
            "minecraft:oak_log",
            world(&[(200, 101, 0, "minecraft:oak_log")]),
        );
        match lumberjack_step([210.0, 101.0, 0.0], Some(&tree), LUMBERJACK_REACH) {
            Some(Step::Walk(to)) => {
                assert!(
                    to[0] < 210.0 && to[0] >= 210.0 - LUMBERJACK_STRIDE,
                    "{to:?}"
                );
            }
            other => panic!("expected a walk, got {other:?}"),
        }
        assert_eq!(
            lumberjack_step([201.5, 101.0, 0.5], Some(&tree), LUMBERJACK_REACH),
            Some(Step::Fell(Pos::new(200, 101, 0)))
        );
        assert_eq!(
            lumberjack_step([201.5, 101.0, 0.5], None, LUMBERJACK_REACH),
            None
        );
    }

    #[test]
    fn a_sapling_grows_on_soil_and_not_on_stone() {
        for soil in [
            "minecraft:dirt",
            "minecraft:grass_block",
            "minecraft:podzol",
            "minecraft:coarse_dirt",
            "minecraft:rooted_dirt",
            "minecraft:farmland",
            "minecraft:moss_block",
        ] {
            assert!(grows_a_sapling(soil), "{soil} grows a sapling");
        }
        for soil in ["minecraft:stone", "minecraft:sand", "minecraft:air"] {
            assert!(!grows_a_sapling(soil), "{soil} does not");
        }
    }

    // --- the miner ---------------------------------------------------------------------------

    fn mining_colony() -> Colony {
        Colony::founded(
            founding_refusal("Riverside", Some(&owner()), centre(), &[]).expect("a free site"),
            7,
        )
    }

    #[test]
    fn a_miner_digs_the_first_block_under_it() {
        let stand = Pos::new(200, 109, 0);
        let column = world(&[
            (200, 108, 0, "minecraft:stone"),
            (200, 102, 0, "minecraft:stone"),
        ]);
        assert_eq!(
            miner_next(stand, &mining_colony(), 100, column),
            Mining::Next(Pos::new(200, 108, 0)),
            "the shaft starts at the block under the miner"
        );
    }

    #[test]
    fn a_miner_skips_the_air_the_shaft_already_has() {
        let stand = Pos::new(200, 109, 0);
        // The top two blocks are already gone; the next stone is at 106.
        let column = world(&[
            (200, 107, 0, "minecraft:air"),
            (200, 106, 0, "minecraft:stone"),
            (200, 100, 0, "minecraft:bedrock"),
        ]);
        assert_eq!(
            miner_next(stand, &mining_colony(), 100, column),
            Mining::Next(Pos::new(200, 106, 0))
        );
    }

    #[test]
    fn a_miner_stops_at_bedrock() {
        let stand = Pos::new(200, 109, 0);
        let column = world(&[(200, 100, 0, "minecraft:bedrock")]);
        assert_eq!(
            miner_next(stand, &mining_colony(), 100, column),
            Mining::Stop(MineStop::Bedrock),
            "bedrock is never broken"
        );
    }

    #[test]
    fn a_miner_stops_at_water_and_at_lava() {
        let stand = Pos::new(200, 109, 0);
        for fluid in [
            "minecraft:water",
            "minecraft:lava",
            "minecraft:flowing_water",
        ] {
            let blocks = [(200, 105, 0, fluid)];
            let column = world(&blocks);
            assert_eq!(
                miner_next(stand, &mining_colony(), 100, column),
                Mining::Stop(MineStop::Liquid),
                "a shaft is not opened into {fluid}"
            );
        }
    }

    #[test]
    fn a_miner_outside_the_colony_does_not_dig() {
        let stand = Pos::new(300, 109, 300);
        let column = world(&[(300, 108, 300, "minecraft:stone")]);
        assert_eq!(
            miner_next(stand, &mining_colony(), 100, column),
            Mining::Stop(MineStop::OutsideColony)
        );
    }

    #[test]
    fn a_miner_stops_when_the_scan_reaches_the_floor() {
        let stand = Pos::new(200, 101, 0);
        assert_eq!(
            miner_next(stand, &mining_colony(), 100, world(&[])),
            Mining::Stop(MineStop::Nothing)
        );
    }

    // --- the two new jobs, and the colony's counters ------------------------------------------

    #[test]
    fn the_new_jobs_round_trip_through_their_ids() {
        for job in [Job::Lumberjack, Job::Miner] {
            assert_eq!(Job::from_id(job.id()), Some(job));
        }
        assert_eq!(Job::Unemployed.building(), None);
        assert_eq!(Job::Lumberjack.building(), Some(LUMBERJACK_HUT));
        assert_eq!(Job::Miner.building(), Some(MINER_HUT));
        assert_eq!(Job::Farmer.building(), Some(FARMER_HUT));
        assert_eq!(Job::Unemployed.delay(), None);
        assert_eq!(Job::Farmer.delay(), Some(FARMER_DELAY_TICKS));
        assert_eq!(Job::Lumberjack.delay(), Some(LUMBERJACK_DELAY_TICKS));
        assert_eq!(Job::Miner.delay(), Some(MINER_DELAY_TICKS));
        assert_eq!(
            Job::from_id("crafter"),
            None,
            "a job this slice does not implement"
        );
    }

    // --- slice 3: every job's own building ----------------------------------------------------

    #[test]
    fn every_working_job_names_the_building_its_rule_needs() {
        // Upstream gives each job a building; the port now carries all of them, so no
        // working job is assignable without one (the 0.2.4 deviation, closed).
        for job in [
            Job::Farmer,
            Job::Lumberjack,
            Job::Miner,
            Job::Guard,
            Job::Cook,
            Job::Sawmill,
            Job::Stonemason,
            Job::Deliveryman,
        ] {
            let building = job.building().expect("a working job needs its building");
            assert!(is_hut(building), "{building} is not one of the port's huts");
            assert!(
                job.building_label().is_some(),
                "{} has a building but no name for it",
                job.label()
            );
        }
        assert_eq!(Job::Unemployed.building(), None);
        assert_eq!(Job::Unemployed.building_label(), None);
        // The builder is the one working job with no hut of its own: upstream's Builder's Hut
        // is not carried, and it raises the colony's standing huts instead.
        assert_eq!(Job::Builder.building(), None);
        assert_eq!(Job::Builder.building_label(), None);
        // The courier has its own hut now: upstream's Courier's Hut (`blockhutdeliveryman`).
        assert_eq!(
            Job::Deliveryman.building(),
            Some("minecolonies:blockhutdeliveryman")
        );
        assert_eq!(Job::Deliveryman.building_label(), Some("courier's hut"));
        assert_eq!(Job::Farmer.building(), Some(FARMER_HUT));
        assert_eq!(Job::Lumberjack.building(), Some(LUMBERJACK_HUT));
        assert_eq!(Job::Miner.building(), Some(MINER_HUT));
        assert_eq!(Job::Guard.building(), Some(GUARD_HUT));
        assert_eq!(Job::Cook.building(), Some(COOK_HUT));
        assert_eq!(Job::Sawmill.building(), Some(SAWMILL_HUT));
        assert_eq!(Job::Stonemason.building(), Some(STONEMASON_HUT));
    }

    #[test]
    fn job_info_names_each_building_the_way_the_command_says_it() {
        assert_eq!(
            building_status(Job::Lumberjack, true),
            "lumberjack's hut present"
        );
        assert_eq!(
            building_status(Job::Lumberjack, false),
            "lumberjack's hut missing"
        );
        assert_eq!(building_status(Job::Farmer, true), "farmer's hut present");
        assert_eq!(building_status(Job::Farmer, false), "farmer's hut missing");
        assert_eq!(building_status(Job::Miner, true), "mine present");
        assert_eq!(building_status(Job::Miner, false), "mine missing");
        assert_eq!(building_status(Job::Guard, true), "guard tower present");
        assert_eq!(building_status(Job::Guard, false), "guard tower missing");
        assert_eq!(building_status(Job::Cook, true), "dining hall present");
        assert_eq!(building_status(Job::Cook, false), "dining hall missing");
        assert_eq!(building_status(Job::Sawmill, true), "sawmill present");
        assert_eq!(building_status(Job::Sawmill, false), "sawmill missing");
        assert_eq!(
            building_status(Job::Stonemason, true),
            "stonemason's hut present"
        );
        assert_eq!(
            building_status(Job::Stonemason, false),
            "stonemason's hut missing"
        );
        assert_eq!(
            building_status(Job::Deliveryman, true),
            "courier's hut present"
        );
        assert_eq!(
            building_status(Job::Deliveryman, false),
            "courier's hut missing"
        );
        assert_eq!(building_status(Job::Unemployed, true), "no building");
    }

    #[test]
    fn the_huts_are_the_nine_blocks_the_port_carries() {
        assert_eq!(HUTS.len(), 9);
        assert!(
            HUTS.contains(&"minecolonies:blockhutdeliveryman"),
            "the Courier's Hut is a hut the port carries"
        );
        assert!(
            HUTS.contains(&"minecolonies:blockhutwarehouse"),
            "the Warehouse is a hut the port carries"
        );
        for hut in HUTS {
            assert!(is_hut(hut), "{hut} is carried but not recognised");
        }
        for other in [
            TOWN_HALL,
            "minecolonies:blockhutbuilder",
            "minecraft:chest",
            "minecraft:oak_planks",
            "",
        ] {
            assert!(!is_hut(other), "{other} is not a hut");
        }
    }

    #[test]
    fn the_record_carries_the_two_job_counters() {
        let mut colony = Colony::founded(
            founding_refusal("Riverside", Some(&owner()), centre(), &[]).expect("a free site"),
            7,
        );
        colony.count_felled(4);
        colony.count_dug(8);
        assert_eq!(colony.felled, 4);
        assert_eq!(colony.dug, 8);
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn a_record_saved_before_the_counters_existed_reads_zero() {
        let mut fields = colony_fields(&colony());
        fields.retain(|(key, _)| *key != "Felled" && *key != "Dug");
        let read = colony_from_fields(&fields).expect("an older record still reads");
        assert_eq!((read.felled, read.dug), (0, 0));
    }

    // --- slice 4: the tool request -----------------------------------------------------------

    fn bo_request() -> Request {
        Request {
            citizen: "c-2".to_owned(),
            name: "Bo".to_owned(),
            job: Job::Lumberjack,
            need: Need::Tool,
            item: LUMBERJACK_TOOL.to_owned(),
        }
    }

    #[test]
    fn every_working_job_names_the_tool_its_rule_needs() {
        for (job, item) in [
            (Job::Farmer, FARMER_TOOL),
            (Job::Lumberjack, LUMBERJACK_TOOL),
            (Job::Miner, MINER_TOOL),
            (Job::Guard, GUARD_TOOL),
        ] {
            let tool = job.tool().expect("a working job needs its tool");
            assert_eq!(tool.job, job, "the tool names the job that asks for it");
            assert_eq!(tool.item, item);
            assert!(!tool.item.is_empty());
        }
        assert_eq!(Job::Unemployed.tool(), None);
        assert_eq!(
            Job::Lumberjack.tool(),
            Some(Tool {
                job: Job::Lumberjack,
                item: "minecraft:iron_axe",
            }),
            "the lumberjack's axe is the item the readout names"
        );
    }

    #[test]
    fn a_job_without_its_tool_does_not_work() {
        assert!(
            tool_missing(Job::Lumberjack, None),
            "an empty hand is not an axe"
        );
        assert!(tool_missing(Job::Lumberjack, Some("minecraft:stone_axe")));
        assert!(!tool_missing(Job::Lumberjack, Some(LUMBERJACK_TOOL)));
        assert!(!tool_missing(Job::Farmer, Some(FARMER_TOOL)));
        assert!(
            !tool_missing(Job::Unemployed, None),
            "a citizen with no job asks for no tool"
        );
    }

    #[test]
    fn job_info_reports_the_hand() {
        assert_eq!(
            hand_status(Job::Lumberjack, Some(LUMBERJACK_TOOL)),
            "holding minecraft:iron_axe"
        );
        assert_eq!(hand_status(Job::Lumberjack, None), "holding nothing");
        assert_eq!(
            hand_status(Job::Lumberjack, Some("minecraft:stick")),
            "holding minecraft:stick, not minecraft:iron_axe"
        );
        assert_eq!(
            hand_status(Job::Unemployed, Some("minecraft:stick")),
            "no tool"
        );
    }

    #[test]
    fn the_request_line_reads_the_way_the_command_says_it() {
        assert_eq!(requests_line(&[]), "requests: none");
        assert_eq!(
            requests_line(&[bo_request()]),
            "1 request: Bo needs minecraft:iron_axe"
        );
        let mut ada = bo_request();
        ada.citizen = "c-1".to_owned();
        ada.name = "Ada".to_owned();
        ada.job = Job::Farmer;
        ada.item = FARMER_TOOL.to_owned();
        assert_eq!(
            requests_line(&[ada, bo_request()]),
            "2 requests: Ada needs minecolonies:scythe; Bo needs minecraft:iron_axe"
        );
    }

    #[test]
    fn the_colony_counts_its_open_requests() {
        assert_eq!(requests_status(0), "0 requests open");
        assert_eq!(requests_status(1), "1 request open");
        assert_eq!(requests_status(2), "2 requests open");
    }

    #[test]
    fn a_request_is_recorded_once_and_settled() {
        let mut colony = colony();
        assert!(colony.request(bo_request()));
        assert!(
            !colony.request(bo_request()),
            "the same request twice changes nothing"
        );
        assert_eq!(colony.requests.len(), 1);
        assert_eq!(colony.open_request("c-2"), Some(&bo_request()));
        let mut renamed = bo_request();
        renamed.name = "Robert".to_owned();
        assert!(colony.request(renamed.clone()), "a changed row is written");
        assert_eq!(colony.open_request("c-2"), Some(&renamed));
        assert!(colony.settle("c-2"));
        assert!(colony.open_request("c-2").is_none());
        assert!(!colony.settle("c-2"), "settling nothing changes nothing");
    }

    #[test]
    fn the_record_carries_the_open_requests() {
        let mut colony = colony();
        colony.request(bo_request());
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn a_record_saved_before_requests_existed_reads_none() {
        let mut fields = colony_fields(&colony());
        fields.retain(|(key, _)| *key != "Requests");
        let read = colony_from_fields(&fields).expect("an older record still reads");
        assert!(read.requests.is_empty());
    }

    // --- slice 5: the food request -----------------------------------------------------------

    fn food_request() -> Request {
        Request {
            citizen: "c-2".to_owned(),
            name: "Bo".to_owned(),
            job: Job::Lumberjack,
            need: Need::Food,
            item: FOOD.to_owned(),
        }
    }

    #[test]
    fn every_working_job_names_the_food_its_citizen_needs() {
        for job in [
            Job::Farmer,
            Job::Lumberjack,
            Job::Miner,
            Job::Guard,
            Job::Cook,
            Job::Sawmill,
            Job::Stonemason,
            Job::Builder,
            Job::Deliveryman,
        ] {
            let food = job.food().expect("a working citizen eats");
            assert_eq!(food.item, FOOD, "{} eats the colony's meal", job.label());
        }
        assert_eq!(Job::Unemployed.food(), None);
        assert_eq!(
            Job::Lumberjack.food(),
            Some(Food {
                item: "minecraft:bread",
            }),
            "the food is the item the readout prints"
        );
    }

    #[test]
    fn a_work_tick_spends_one_point_of_the_citizens_saturation() {
        let mut colony = colony();
        assert_eq!(
            colony.citizen("c-2").map(|citizen| citizen.saturation),
            Some(MAX_SATURATION),
            "a citizen starts full"
        );
        assert_eq!(colony.spend_saturation("c-2"), Some(MAX_SATURATION - 1));
        assert_eq!(
            colony.citizen("c-2").map(|citizen| citizen.saturation),
            Some(MAX_SATURATION - 1)
        );
        assert_eq!(
            colony.spend_saturation("c-9"),
            None,
            "an absent citizen spends nothing"
        );
        for _ in 0..MAX_SATURATION {
            colony.spend_saturation("c-2");
        }
        assert_eq!(
            colony.citizen("c-2").map(|citizen| citizen.saturation),
            Some(0),
            "saturation never goes under zero"
        );
    }

    #[test]
    fn zero_saturation_is_hunger() {
        assert!(is_hungry(0));
        assert!(!is_hungry(1));
        assert!(!is_hungry(MAX_SATURATION));
    }

    #[test]
    fn a_hungry_citizen_asks_the_colony_for_food() {
        let mut colony = colony();
        for _ in 0..MAX_SATURATION {
            colony.spend_saturation("c-2");
        }
        let request = food_request();
        assert_eq!(request.need, Need::Food);
        assert_eq!(request.item, FOOD);
        assert!(colony.request(request));
        assert_eq!(
            requests_line(&colony.requests),
            "1 request: Bo needs minecraft:bread"
        );
    }

    #[test]
    fn a_meal_fills_the_citizen_and_leaves_the_request_to_settle() {
        let mut colony = colony();
        for _ in 0..MAX_SATURATION {
            colony.spend_saturation("c-2");
        }
        assert!(colony.feed("c-2"), "a hungry citizen eats the meal");
        assert_eq!(
            colony.citizen("c-2").map(|citizen| citizen.saturation),
            Some(MAX_SATURATION)
        );
        assert!(
            !colony.feed("c-2"),
            "an already-full citizen changes nothing"
        );
        assert!(!colony.feed("c-9"), "an absent citizen cannot be fed");
    }

    #[test]
    fn a_delivered_meal_feeds_a_hungry_citizen_and_settles_its_request() {
        let mut colony = colony();
        for _ in 0..MAX_SATURATION {
            colony.spend_saturation("c-2");
        }
        assert!(colony.request(food_request()));
        assert!(
            colony.deliver_meal("c-2"),
            "a hungry citizen eats the delivered meal"
        );
        assert_eq!(
            colony.citizen("c-2").map(|citizen| citizen.saturation),
            Some(MAX_SATURATION),
            "the meal restores the citizen"
        );
        assert!(
            colony.open_request("c-2").is_none(),
            "the meal settles the request"
        );
        // A citizen that is no longer hungry: its request is settled, the meal is not eaten.
        assert!(colony.request(food_request()));
        assert!(colony.deliver_meal("c-2"));
        assert_eq!(
            colony.citizen("c-2").map(|citizen| citizen.saturation),
            Some(MAX_SATURATION)
        );
        assert!(colony.open_request("c-2").is_none());
        assert!(
            !colony.deliver_meal("c-9"),
            "an absent citizen changes nothing"
        );
    }

    #[test]
    fn job_info_reads_the_saturation_the_way_the_command_says_it() {
        assert_eq!(saturation_status(MAX_SATURATION), "saturation 60/60");
        assert_eq!(saturation_status(0), "saturation 0/60 (hungry)");
        assert_eq!(saturation_status(37), "saturation 37/60");
    }

    #[test]
    fn a_new_colony_starts_happy() {
        let colony = Colony::founded(
            founding_refusal("Riverside", Some(&owner()), centre(), &[]).expect("a free site"),
            7,
        );
        assert_eq!(colony.happiness, MAX_HAPPINESS);
    }

    #[test]
    fn a_fed_work_tick_gives_one_point_back() {
        let mut colony = colony();
        colony.happiness = 8;
        assert_eq!(colony.work_tick("c-2"), Some(MAX_SATURATION - 1));
        assert_eq!(
            colony.happiness, 9,
            "a fed worker's tick recovers one point"
        );
        assert_eq!(
            colony.work_tick("c-9"),
            None,
            "an absent citizen moves nothing"
        );
        assert_eq!(colony.happiness, 9);
    }

    #[test]
    fn the_tick_that_starves_a_citizen_costs_one_happiness() {
        let mut colony = colony();
        for _ in 0..MAX_SATURATION - 1 {
            colony.work_tick("c-2");
        }
        assert_eq!(
            colony.happiness, MAX_HAPPINESS,
            "a fed citizen costs nothing"
        );
        assert_eq!(colony.work_tick("c-2"), Some(0));
        assert_eq!(colony.happiness, MAX_HAPPINESS - 1);
        // The hungry work ticks after it cost nothing more: one point per starving spell.
        for _ in 0..5 {
            assert_eq!(colony.work_tick("c-2"), Some(0));
        }
        assert_eq!(colony.happiness, MAX_HAPPINESS - 1);
    }

    #[test]
    fn a_meal_gives_the_lost_point_back() {
        let mut colony = colony();
        for _ in 0..MAX_SATURATION {
            colony.work_tick("c-2");
        }
        assert_eq!(colony.happiness, MAX_HAPPINESS - 1);
        assert!(colony.feed("c-2"), "a hungry citizen eats the meal");
        assert_eq!(colony.happiness, MAX_HAPPINESS);
    }

    #[test]
    fn happiness_stays_between_zero_and_ten() {
        let mut colony = colony();
        for _ in 0..20 {
            for _ in 0..MAX_SATURATION {
                colony.work_tick("c-2");
            }
            colony.feed("c-2");
        }
        assert_eq!(colony.happiness, MAX_HAPPINESS, "the recovery is capped");
        // One starving spell from the floor: the loss is clamped, never wrapped.
        colony.happiness = 0;
        let mut hungry = colony.clone();
        hungry.citizens[1].saturation = 1;
        assert_eq!(hungry.work_tick("c-2"), Some(0));
        assert_eq!(hungry.happiness, 0);
    }

    #[test]
    fn the_happiness_line_reads_the_way_the_command_says_it() {
        assert_eq!(happiness_status(MAX_HAPPINESS), "happiness 10/10");
        assert_eq!(happiness_status(9), "happiness 9/10");
        assert_eq!(happiness_status(0), "happiness 0/10");
    }

    #[test]
    fn the_record_carries_the_happiness() {
        let mut colony = colony();
        colony.happiness = 9;
        let fields = colony_fields(&colony);
        assert!(
            fields
                .iter()
                .any(|(key, value)| *key == "Happiness" && *value == Value::Int(9)),
            "the record writes the happiness"
        );
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn a_colony_saved_before_happiness_existed_reads_full() {
        let mut fields = colony_fields(&colony());
        fields.retain(|(key, _)| *key != "Happiness");
        let read = colony_from_fields(&fields).expect("a 0.2.14 colony still reads");
        assert_eq!(read.happiness, MAX_HAPPINESS);
    }

    #[test]
    fn a_raid_reads_its_wave_of_the_total() {
        assert_eq!(raid_status(1), "raid 1/3");
        assert_eq!(raid_status(2), "raid 2/3");
        assert_eq!(raid_status(RAID_WAVES), "raid 3/3");
        assert_eq!(
            raid_status(9),
            "raid 3/3",
            "the read is clamped to the waves"
        );
        let mut colony = colony();
        assert_eq!(colony.raid_line(), NO_RAID);
        assert!(colony.start_raid(vec!["r-1".to_owned()]));
        assert_eq!(colony.raid_line(), "raid 1/3");
    }

    #[test]
    fn a_colony_has_one_raid_at_a_time() {
        let mut colony = colony();
        assert!(colony.start_raid(vec!["r-1".to_owned()]));
        assert!(
            !colony.start_raid(vec!["r-2".to_owned()]),
            "a second raid is refused"
        );
        let raid = colony.raid().expect("the first raid still runs");
        assert_eq!(raid.wave, 1);
        assert_eq!(raid.raiders, vec!["r-1".to_owned()]);
    }

    #[test]
    fn the_last_wave_ends_the_raid_and_costs_one_happiness() {
        let mut colony = colony();
        assert!(colony.start_raid(vec!["r-1".to_owned()]));
        assert!(!colony.raid_on_last_wave());
        assert!(colony.set_raid_wave(2, vec!["r-2".to_owned()]));
        assert!(!colony.raid_on_last_wave());
        assert!(colony.set_raid_wave(3, vec!["r-3".to_owned()]));
        assert!(colony.raid_on_last_wave(), "wave 3 is the last");
        assert!(colony.finish_raid());
        assert_eq!(colony.raid_line(), NO_RAID);
        assert_eq!(colony.happiness, MAX_HAPPINESS - 1);
        assert!(!colony.finish_raid(), "a raid ends once");
        assert_eq!(
            colony.happiness,
            MAX_HAPPINESS - 1,
            "a second finish costs nothing"
        );
    }

    #[test]
    fn the_raid_stops_at_the_last_wave() {
        let mut colony = colony();
        assert!(!colony.set_raid_wave(2, Vec::new()), "no raid to move");
        colony.start_raid(Vec::new());
        assert!(colony.set_raid_wave(9, Vec::new()));
        assert_eq!(colony.raid_line(), "raid 3/3");
    }

    #[test]
    fn an_abandoned_raid_costs_no_happiness() {
        let mut colony = colony();
        colony.start_raid(Vec::new());
        assert!(colony.abandon_raid());
        assert_eq!(colony.raid_line(), NO_RAID);
        assert_eq!(colony.happiness, MAX_HAPPINESS);
        assert!(!colony.abandon_raid(), "a raid is abandoned once");
    }

    #[test]
    fn the_record_carries_the_raid() {
        let mut colony = colony();
        colony.start_raid(vec!["r-1".to_owned(), "r-2".to_owned()]);
        colony.set_raid_wave(2, vec!["r-3".to_owned()]);
        let fields = colony_fields(&colony);
        assert!(
            fields
                .iter()
                .any(|(key, value)| *key == "RaidWave" && *value == Value::Int(2)),
            "the record writes the raid's wave"
        );
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn a_colony_saved_before_raids_existed_reads_no_raid() {
        let mut fields = colony_fields(&colony());
        fields.retain(|(key, _)| *key != "RaidWave" && *key != "RaidRaiders");
        let read = colony_from_fields(&fields).expect("a 0.2.19 colony still reads");
        assert_eq!(read.raid_line(), NO_RAID);
    }

    #[test]
    fn the_record_carries_the_citizens_saturation() {
        let mut colony = colony();
        colony.spend_saturation("c-1");
        colony.spend_saturation("c-1");
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn a_roster_row_saved_before_saturation_existed_reads_full() {
        let mut fields = colony_fields(&colony());
        for (key, value) in &mut fields {
            if *key == "Citizens"
                && let Value::Citizens(rows) = value
            {
                for row in rows {
                    row.saturation = None;
                }
            }
        }
        let read = colony_from_fields(&fields).expect("a 0.2.6 roster still reads");
        assert!(
            read.citizens
                .iter()
                .all(|citizen| citizen.saturation == MAX_SATURATION),
            "an absent saturation is a new citizen's: full"
        );
    }

    #[test]
    fn the_record_carries_the_request_kind() {
        let mut colony = colony();
        colony.request(bo_request());
        let mut ada = food_request();
        ada.citizen = "c-1".to_owned();
        ada.name = "Ada".to_owned();
        ada.job = Job::Farmer;
        colony.request(ada);
        let fields = colony_fields(&colony);
        let read = colony_from_fields(&fields).expect("the record reads");
        assert_eq!(read, colony);
        assert_eq!(
            read.open_request("c-2").map(|request| request.need),
            Some(Need::Tool)
        );
        assert_eq!(
            read.open_request("c-1").map(|request| request.need),
            Some(Need::Food)
        );
    }

    #[test]
    fn a_request_row_saved_before_the_kind_existed_reads_a_tool() {
        let mut colony = colony();
        colony.request(bo_request());
        let mut fields = colony_fields(&colony);
        for (key, value) in &mut fields {
            if *key == "Requests"
                && let Value::Requests(rows) = value
            {
                for row in rows {
                    row.need = None;
                }
            }
        }
        let read = colony_from_fields(&fields).expect("a 0.2.6 record still reads");
        assert_eq!(
            read.open_request("c-2").map(|request| request.need),
            Some(Need::Tool),
            "0.2.6's only request family was the tool"
        );
    }

    // --- the request GUI ---------------------------------------------------------------------

    #[test]
    fn the_requests_menu_shows_one_request_per_row() {
        let requests = [bo_request(), food_request()];
        let items = request_menu_items(&requests);
        assert_eq!(items.len(), REQUEST_MENU_SLOTS);
        assert_eq!(items[0], Some(LUMBERJACK_TOOL));
        assert_eq!(items[1], Some(FOOD));
        assert!(items[2..].iter().all(Option::is_none));
        assert_eq!(request_at_slot(&requests, 1), Some(&requests[1]));
        assert_eq!(
            request_at_slot(&requests, REQUEST_MENU_SLOTS),
            None,
            "a slot past the menu is not a request"
        );
        assert_eq!(request_at_slot(&requests, usize::MAX), None);
        assert!(request_menu_items(&[]).iter().all(Option::is_none));
        assert_eq!(REQUEST_MENU_TITLE, "Requests", "the jar's own window title");
        assert_eq!(REQUEST_MENU_ID, "minecolonies:requests");
    }

    #[test]
    fn a_citizens_window_lists_only_that_citizens_requests() {
        let mut ada = bo_request();
        ada.citizen = "c-1".to_owned();
        ada.name = "Ada".to_owned();
        let requests = [bo_request(), ada.clone()];
        let bo = citizen_requests(&requests, "c-2");
        assert_eq!(bo, vec![bo_request()]);
        assert_eq!(citizen_requests(&requests, "c-1"), vec![ada]);
        assert!(
            citizen_requests(&requests, "c-9").is_empty(),
            "a citizen with no request has an empty window"
        );
        let items = request_menu_items(&bo);
        assert_eq!(items.len(), REQUEST_MENU_SLOTS);
        assert_eq!(items[0], Some(LUMBERJACK_TOOL));
        assert!(items[1..].iter().all(Option::is_none));
        assert_eq!(CITIZEN_REQUEST_MENU_ID, "minecolonies:citizen_requests");
        assert_ne!(
            CITIZEN_REQUEST_MENU_ID, REQUEST_MENU_ID,
            "the citizen's own window is its own menu"
        );
    }

    #[test]
    fn a_cancelled_request_is_not_reopened_until_the_need_changes() {
        let mut colony = colony();
        colony.request(bo_request());
        assert!(colony.dismiss("c-2"), "the open request is cancelled");
        assert!(!colony.dismiss("c-2"), "nothing is left to cancel");
        assert!(colony.requests.is_empty());
        assert!(colony.is_dismissed("c-2", Need::Tool, LUMBERJACK_TOOL));
        assert!(!colony.is_dismissed("c-2", Need::Food, FOOD));
        assert!(
            !colony.request(bo_request()),
            "the same need is not reopened"
        );
        assert!(colony.requests.is_empty());
        // A different need is a new request, and supersedes the old cancellation.
        let mut food = food_request();
        food.citizen = "c-2".to_owned();
        assert!(colony.request(food.clone()));
        assert!(!colony.is_dismissed("c-2", Need::Tool, LUMBERJACK_TOOL));
        assert_eq!(colony.open_request("c-2"), Some(&food));
        // Cancelling that one, then settling it (the meal arrived, or the job changed),
        // forgets the cancellation too.
        assert!(colony.dismiss("c-2"));
        assert!(colony.is_dismissed("c-2", Need::Food, FOOD));
        assert!(
            colony.settle("c-2"),
            "settling clears the saved cancellation"
        );
        assert!(!colony.is_dismissed("c-2", Need::Food, FOOD));
        assert!(colony.request(food));
    }

    #[test]
    fn a_cancelled_request_round_trips_through_the_record() {
        let mut colony = colony();
        colony.request(bo_request());
        colony.dismiss("c-2");
        let fields = colony_fields(&colony);
        let read = colony_from_fields(&fields).expect("the record reads");
        assert_eq!(read, colony, "the cancellation saves");
    }

    // --- slice 8: the guard ------------------------------------------------------------------

    fn sighting(x: i32, y: i32, z: i32, hostile: bool) -> MobSighting {
        MobSighting {
            pos: Pos::new(x, y, z),
            hostile,
        }
    }

    #[test]
    fn a_guard_round_trips_through_its_id() {
        assert_eq!(Job::from_id("guard"), Some(Job::Guard));
        assert_eq!(Job::Guard.id(), "guard");
        assert_eq!(Job::Guard.label(), "Guard");
    }

    #[test]
    fn a_guard_needs_its_tower_and_its_sword() {
        assert_eq!(Job::Guard.building(), Some(GUARD_HUT));
        assert_eq!(Job::Guard.building_label(), Some("guard tower"));
        assert_eq!(
            Job::Guard.tool(),
            Some(Tool {
                job: Job::Guard,
                item: GUARD_TOOL,
            })
        );
        assert_eq!(GUARD_TOOL, "minecraft:iron_sword");
    }

    #[test]
    fn a_guard_targets_the_nearest_hostile_mob() {
        let colony = colony();
        let mobs = [
            sighting(208, 101, 0, true),
            sighting(204, 101, 2, true),
            sighting(206, 101, 0, true),
        ];
        assert_eq!(
            guard_target([200.5, 101.0, 0.5], &mobs, &colony),
            Some(Pos::new(204, 101, 2)),
            "the nearest hostile mob, not the first listed"
        );
    }

    #[test]
    fn a_guard_ignores_a_friendly_mob() {
        let colony = colony();
        let mobs = [sighting(202, 101, 0, false)];
        assert_eq!(
            guard_target([200.5, 101.0, 0.5], &mobs, &colony),
            None,
            "a cow is not a guard's business"
        );
    }

    #[test]
    fn a_guard_ignores_a_mob_outside_the_colony() {
        let mut colony = colony();
        let mobs = [sighting(205, 101, 0, true)];
        colony.size_chunks = 0;
        assert_eq!(
            guard_target([200.5, 101.0, 0.5], &mobs, &colony),
            None,
            "five blocks away is inside the search but outside this colony"
        );
        colony.size_chunks = 6;
        assert_eq!(
            guard_target([200.5, 101.0, 0.5], &mobs, &colony),
            Some(Pos::new(205, 101, 0)),
            "the same mob is inside the colony's claim"
        );
    }

    #[test]
    fn a_guard_ignores_a_mob_beyond_its_search_or_its_height() {
        let colony = colony();
        let far = [sighting(217, 101, 0, true)];
        assert_eq!(
            guard_target([200.5, 101.0, 0.5], &far, &colony),
            None,
            "17 blocks is past the 16-block search"
        );
        let high = [sighting(202, 104, 0, true)];
        assert_eq!(
            guard_target([200.5, 101.0, 0.5], &high, &colony),
            None,
            "three blocks up is above the guard's window"
        );
        let above = [sighting(202, 103, 0, true)];
        assert_eq!(
            guard_target([200.5, 101.0, 0.5], &above, &colony),
            Some(Pos::new(202, 103, 0)),
            "two blocks up is still in it"
        );
    }

    #[test]
    fn a_guard_walks_to_a_far_mob_and_attacks_a_near_one() {
        let far = Some(Pos::new(210, 101, 0));
        match guard_step([200.0, 101.0, 0.0], far, GUARD_REACH) {
            Some(Step::Walk(to)) => {
                assert!(to[0] > 200.0 && to[0] <= 200.0 + GUARD_STRIDE, "{to:?}");
                assert!((to[1] - 101.0).abs() < f64::EPSILON);
            }
            other => panic!("expected a walk, got {other:?}"),
        }
        let near = Some(Pos::new(201, 101, 0));
        assert_eq!(
            guard_step([200.0, 101.0, 0.0], near, GUARD_REACH),
            Some(Step::Attack(Pos::new(201, 101, 0)))
        );
        assert_eq!(guard_step([200.0, 101.0, 0.0], None, GUARD_REACH), None);
    }

    #[test]
    fn the_record_counts_the_mobs_killed() {
        let mut colony = colony();
        assert_eq!(colony.killed, 0);
        colony.count_killed(1);
        colony.count_killed(1);
        assert_eq!(colony.killed, 2);
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    // --- slice 9: the cook --------------------------------------------------------------------

    #[test]
    fn a_cook_round_trips_through_its_id() {
        assert_eq!(Job::from_id("cook"), Some(Job::Cook));
        assert_eq!(Job::Cook.id(), "cook");
        assert_eq!(Job::Cook.label(), "Cook");
        assert_eq!(Job::Cook.building(), Some(COOK_HUT));
        assert_eq!(Job::Cook.building_label(), Some("dining hall"));
        assert_eq!(Job::Cook.delay(), Some(COOK_DELAY_TICKS));
        assert_eq!(
            Job::Cook.food().map(|food| food.item),
            Some(FOOD),
            "a cook eats the colony's meal like every worker"
        );
        assert_eq!(
            Job::Cook.tool(),
            None,
            "the dining hall's cook needs no hand tool in this slice"
        );
    }

    #[test]
    fn three_wheat_bake_one_bread() {
        assert_eq!(COOK_WHEAT, 3, "a bake takes three wheat");
        assert_eq!(cook_bake(0), None, "an empty store bakes nothing");
        assert_eq!(cook_bake(2), None, "two wheat are not a meal");
        assert_eq!(cook_bake(3), Some(1), "three wheat are one bread");
        assert_eq!(cook_bake(6), Some(1), "one bake at a time");
    }

    #[test]
    fn job_info_reads_the_meals_baked() {
        assert_eq!(meals_status(0), "0 meals baked");
        assert_eq!(meals_status(1), "1 meals baked");
        assert_eq!(meals_status(12), "12 meals baked");
    }

    #[test]
    fn the_record_counts_the_meals_baked() {
        let mut colony = colony();
        assert_eq!(colony.meals, 0);
        colony.count_meals(1);
        colony.count_meals(1);
        assert_eq!(colony.meals, 2);
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn a_record_saved_before_meals_existed_reads_zero() {
        let mut colony = colony();
        colony.count_meals(2);
        let mut fields = colony_fields(&colony);
        fields.retain(|(key, _)| *key != "Meals");
        let read = colony_from_fields(&fields).expect("an older record still reads");
        assert_eq!(read.meals, 0);
    }

    // --- slice 10: the sawmill (the crafter family) ------------------------------------------

    #[test]
    fn a_sawmill_round_trips_through_its_id() {
        assert_eq!(Job::from_id("sawmill"), Some(Job::Sawmill));
        assert_eq!(Job::Sawmill.id(), "sawmill");
        assert_eq!(
            Job::Sawmill.label(),
            "Carpenter",
            "upstream labels the sawmill's job Carpenter (com.minecolonies.job.sawmill)"
        );
        assert_eq!(Job::Sawmill.building(), Some(SAWMILL_HUT));
        assert_eq!(Job::Sawmill.building_label(), Some("sawmill"));
        assert_eq!(Job::Sawmill.delay(), Some(SAWMILL_DELAY_TICKS));
        assert_eq!(
            Job::Sawmill.food().map(|food| food.item),
            Some(FOOD),
            "a carpenter eats the colony's meal like every worker"
        );
        assert_eq!(
            Job::Sawmill.tool(),
            None,
            "a crafter works from the store and its recipes, not a hand tool"
        );
    }

    #[test]
    fn one_log_becomes_four_planks() {
        assert_eq!(SAWMILL_LOGS, 1, "a craft takes one log");
        assert_eq!(SAWMILL_PLANKS, 4, "and gives four planks");
        assert_eq!(sawmill_craft(0), None, "an empty store crafts nothing");
        assert_eq!(sawmill_craft(1), Some(4), "one log is four planks");
        assert_eq!(sawmill_craft(5), Some(4), "one craft at a time");
    }

    #[test]
    fn job_info_reads_the_items_crafted() {
        assert_eq!(crafted_status(0), "0 items crafted");
        assert_eq!(crafted_status(1), "1 items crafted");
        assert_eq!(crafted_status(12), "12 items crafted");
    }

    #[test]
    fn the_record_counts_the_items_crafted() {
        let mut colony = colony();
        colony.crafted = 0;
        colony.count_crafted(1);
        colony.count_crafted(1);
        assert_eq!(colony.crafted, 2);
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    #[test]
    fn a_record_saved_before_crafted_existed_reads_zero() {
        let mut colony = colony();
        colony.count_crafted(1);
        let mut fields = colony_fields(&colony);
        fields.retain(|(key, _)| *key != "Crafted");
        let read = colony_from_fields(&fields).expect("an older record still reads");
        assert_eq!(read.crafted, 0);
    }

    // --- slice 11: the stonemason (the crafter family's second hut) ---------------------------

    #[test]
    fn a_stonemason_round_trips_through_its_id() {
        assert_eq!(Job::from_id("stonemason"), Some(Job::Stonemason));
        assert_eq!(Job::Stonemason.id(), "stonemason");
        assert_eq!(Job::Stonemason.label(), "Stonemason");
        assert_eq!(Job::Stonemason.building(), Some(STONEMASON_HUT));
        assert_eq!(Job::Stonemason.building_label(), Some("stonemason's hut"));
        assert_eq!(Job::Stonemason.delay(), Some(STONEMASON_DELAY_TICKS));
        assert_eq!(
            Job::Stonemason.food().map(|food| food.item),
            Some(FOOD),
            "a stonemason eats the colony's meal like every worker"
        );
        assert_eq!(
            Job::Stonemason.tool(),
            None,
            "a crafter works from the store and its recipes, not a hand tool"
        );
    }

    #[test]
    fn one_cobblestone_and_one_sand_make_one_sandstone() {
        let pair = stonemason_recipe(&[(COBBLESTONE, 1), (SAND, 1)])
            .expect("one cobblestone and one sand are a sandstone");
        assert_eq!(
            pair.inputs,
            &[
                (COBBLESTONE, STONEMASON_COBBLESTONE),
                (SAND, STONEMASON_SAND)
            ],
            "a craft takes one cobblestone and one sand"
        );
        assert_eq!(
            pair.output,
            (SANDSTONE, STONEMASON_SANDSTONE),
            "and gives one sandstone"
        );
        assert_eq!(
            stonemason_recipe(&[(COBBLESTONE, 1)]),
            None,
            "cobblestone alone is not a sandstone"
        );
        assert_eq!(
            stonemason_recipe(&[(SAND, 1)]),
            None,
            "sand alone is not a sandstone"
        );
        assert_eq!(
            stonemason_recipe(&[(COBBLESTONE, 5), (SAND, 5)]).map(|recipe| recipe.output),
            Some((SANDSTONE, 1)),
            "one craft at a time"
        );
    }

    // --- slice 12: the stonemason's multi-count recipe -----------------------------------------

    #[test]
    fn the_stonemasons_end_stone_recipe_counts_both_sides() {
        // The jar's own `crafterrecipes/stonemason/end_stone.json`: eight sandstone and one
        // ender pearl become eight end stone -- a count greater than one on both sides.
        let end = stonemason_recipe(&[(SANDSTONE, 8), (ENDER_PEARL, 1)])
            .expect("eight sandstone and a pearl are the end_stone recipe");
        assert_eq!(end.inputs.len(), 2);
        assert_eq!(end.inputs[0], (SANDSTONE, 8), "eight sandstone");
        assert_eq!(end.inputs[1], (ENDER_PEARL, 1), "one ender pearl");
        assert_eq!(end.output, (END_STONE, 8), "eight end stone, not one");
        assert_eq!(
            stonemason_recipe(&[(SANDSTONE, 7), (ENDER_PEARL, 1)]),
            None,
            "seven sandstone is one short of the eight the recipe takes"
        );
        assert_eq!(
            stonemason_recipe(&[(SANDSTONE, 8)]),
            None,
            "no pearl, no end stone"
        );
        assert_eq!(
            stonemason_recipe(&[(ENDER_PEARL, 1)]),
            None,
            "no sandstone, no end stone"
        );
        assert_eq!(
            stonemason_recipe(&[(COBBLESTONE, 1), (SAND, 1)]).map(|recipe| recipe.output),
            Some((SANDSTONE, 1)),
            "the pair slice 11 proved still runs"
        );
        assert_eq!(
            stonemason_recipe(&[]),
            None,
            "an empty store crafts nothing"
        );
    }

    // --- slice 14: the stonemason's remaining jar recipes --------------------------------------

    #[test]
    fn the_stonemasons_remaining_recipes_are_the_jars_table() {
        // The jar's `crafterrecipes/stonemason/`: one cobblestone and one prismarine shard are
        // one prismarine; one stone bricks and one shard are one prismarine bricks; one
        // cobblestone and one red sand are one red sandstone. Every count is the jar's default
        // 1 (only end_stone declares one).
        let prismarine = stonemason_recipe(&[(COBBLESTONE, 1), (PRISMARINE_SHARD, 1)])
            .expect("one cobblestone and one prismarine shard are a prismarine");
        assert_eq!(
            prismarine.inputs,
            &[(COBBLESTONE, 1), (PRISMARINE_SHARD, 1)],
            "a prismarine takes one cobblestone and one shard"
        );
        assert_eq!(
            prismarine.output,
            (PRISMARINE, 1),
            "and gives one prismarine"
        );
        let bricks = stonemason_recipe(&[(STONE_BRICKS, 1), (PRISMARINE_SHARD, 1)])
            .expect("one stone bricks and one prismarine shard are prismarine bricks");
        assert_eq!(
            bricks.inputs,
            &[(STONE_BRICKS, 1), (PRISMARINE_SHARD, 1)],
            "prismarine bricks take one stone bricks and one shard"
        );
        assert_eq!(bricks.output, (PRISMARINE_BRICKS, 1));
        let red = stonemason_recipe(&[(COBBLESTONE, 1), (RED_SAND, 1)])
            .expect("one cobblestone and one red sand are a red sandstone");
        assert_eq!(
            red.inputs,
            &[(COBBLESTONE, 1), (RED_SAND, 1)],
            "a red sandstone takes one cobblestone and one red sand"
        );
        assert_eq!(red.output, (RED_SANDSTONE, 1));
        // One of a pair is not the pair: every new recipe needs both of its inputs.
        assert_eq!(
            stonemason_recipe(&[(PRISMARINE_SHARD, 1)]),
            None,
            "a shard alone is not a prismarine"
        );
        assert_eq!(
            stonemason_recipe(&[(STONE_BRICKS, 1)]),
            None,
            "stone bricks alone are not prismarine bricks"
        );
        assert_eq!(
            stonemason_recipe(&[(RED_SAND, 1)]),
            None,
            "red sand alone is not a red sandstone"
        );
        // The table's order decides when two recipes could run: prismarine (cobblestone and a
        // shard) is tried before red sandstone (cobblestone and red sand).
        assert_eq!(
            stonemason_recipe(&[(COBBLESTONE, 1), (PRISMARINE_SHARD, 1), (RED_SAND, 1)])
                .map(|recipe| recipe.output),
            Some((PRISMARINE, 1)),
            "the earlier recipe of the table runs first"
        );
    }

    // --- slice 18: the builder and the hut's build model ---------------------------------------

    fn build_hut() -> Pos {
        Pos::new(200, 101, 0)
    }

    #[test]
    fn the_builders_ring_is_eight_positions_around_the_hut() {
        // The ring is the hut's eight horizontal neighbours, each exactly once, and it is
        // complete after eight blocks: the builder's whole model of a level.
        let hut = build_hut();
        let ring: Vec<Pos> = (0..BUILD_STEPS)
            .filter_map(|progress| ring_pos(hut, progress))
            .collect();
        assert_eq!(ring.len(), BUILD_STEPS as usize);
        for (dx, dz) in BUILD_RING {
            let cell = Pos::new(hut.x + dx, hut.y, hut.z + dz);
            assert_eq!(
                ring.iter().filter(|pos| **pos == cell).count(),
                1,
                "the ring visits {cell} once"
            );
        }
        assert!(
            !ring.contains(&hut),
            "the hut block itself is not a wall block"
        );
        assert_eq!(
            ring_pos(hut, BUILD_STEPS),
            None,
            "a complete ring has no next position"
        );
    }

    #[test]
    fn the_eighth_wall_block_raises_the_hut_one_level() {
        let mut progress = 0;
        let mut level = 1;
        for step in 1..=BUILD_STEPS {
            (progress, level) = build_step(progress, level);
            assert_eq!(progress, step, "each wall block advances the ring");
            if step < BUILD_STEPS {
                assert_eq!(level, 1, "a half-built ring raises nothing");
            }
        }
        assert_eq!(
            (progress, level),
            (BUILD_STEPS, 2),
            "the eighth block raises the level"
        );
        // A finished ring stays finished: it does not wrap around and raise again.
        assert_eq!(build_step(BUILD_STEPS, 2), (BUILD_STEPS, 2));
        // The top level is the last one.
        assert_eq!(
            build_step(BUILD_STEPS - 1, MAX_BUILDING_LEVEL).1,
            MAX_BUILDING_LEVEL
        );
    }

    #[test]
    fn job_info_reads_the_build_progress() {
        assert_eq!(builder_status(0, 1), "0/8 built, level 1");
        assert_eq!(builder_status(4, 1), "4/8 built, level 1");
        assert_eq!(builder_status(8, 2), "8/8 built, level 2");
        // A damaged saved value reads inside the ring's range.
        assert_eq!(builder_status(9, 1), "8/8 built, level 1");
    }

    #[test]
    fn a_builder_walks_to_a_far_hut_and_builds_a_near_one() {
        let hut = Pos::new(210, 101, 0);
        match builder_step([200.0, 101.0, 0.0], Some(hut), BUILDER_REACH) {
            Some(Step::Walk(to)) => {
                assert!(to[0] > 200.0 && to[0] <= 200.0 + BUILDER_STRIDE, "{to:?}");
                assert!((to[1] - 101.0).abs() < f64::EPSILON);
            }
            other => panic!("expected a walk, got {other:?}"),
        }
        assert_eq!(
            builder_step([208.5, 101.0, 0.5], Some(hut), BUILDER_REACH),
            Some(Step::Build(hut)),
            "a hut within reach is built"
        );
        assert_eq!(
            builder_step([208.5, 101.0, 0.5], None, BUILDER_REACH),
            None,
            "a builder with no hut does nothing"
        );
    }

    // --- slice 15: the pickup family ---------------------------------------------------------

    fn dropped(id: &str, item: &str, delay: i32) -> Dropped {
        Dropped {
            id: id.to_owned(),
            item: item.to_owned(),
            delay,
        }
    }

    #[test]
    fn a_dropped_item_inside_the_colony_is_a_pickup_request() {
        let mut colony = colony();
        let round = colony.courier_round(&[dropped("item-1", "minecraft:iron_ingot", 0)]);
        assert_eq!(round.opened, vec!["item-1".to_owned()]);
        assert!(round.take.is_empty(), "the first round only requests it");
        assert_eq!(colony.requests.len(), 1);
        assert_eq!(colony.requests[0].need, Need::Pickup);
        assert_eq!(colony.requests[0].item, "minecraft:iron_ingot");
        assert_eq!(colony.requests[0].citizen, "item-1");
        assert_eq!(
            requests_line(&colony.requests),
            "1 request: pickup minecraft:iron_ingot"
        );
    }

    #[test]
    fn the_courier_takes_a_pickup_only_after_its_pickup_delay() {
        let mut colony = colony();
        let _ = colony.courier_round(&[dropped("item-1", "minecraft:iron_ingot", 20)]);
        let waiting = colony.courier_round(&[dropped("item-1", "minecraft:iron_ingot", 10)]);
        assert!(
            waiting.take.is_empty(),
            "an item still in its pickup delay is not taken"
        );
        assert_eq!(colony.requests.len(), 1, "the request stays open");
        let ready = colony.courier_round(&[dropped("item-1", "minecraft:iron_ingot", 0)]);
        assert_eq!(ready.take, vec!["item-1".to_owned()]);
        // The request clears only once the item is in the colony's chest: the caller settles it.
        assert_eq!(colony.requests.len(), 1);
    }

    #[test]
    fn a_pickup_whose_item_is_gone_is_settled() {
        let mut colony = colony();
        let _ = colony.courier_round(&[dropped("item-1", "minecraft:iron_ingot", 0)]);
        let round = colony.courier_round(&[]);
        assert_eq!(round.gone, vec!["item-1".to_owned()]);
        assert!(colony.requests.is_empty());
        assert_eq!(requests_line(&colony.requests), "requests: none");
    }

    #[test]
    fn two_dropped_stacks_are_two_pickup_requests() {
        let mut colony = colony();
        let round = colony.courier_round(&[
            dropped("item-1", "minecraft:iron_ingot", 0),
            dropped("item-2", "minecraft:gold_ingot", 0),
        ]);
        assert_eq!(round.opened.len(), 2);
        assert_eq!(
            requests_line(&colony.requests),
            "2 requests: pickup minecraft:iron_ingot; pickup minecraft:gold_ingot"
        );
    }

    #[test]
    fn a_cancelled_pickup_is_not_reopened_until_its_item_is_gone() {
        let mut colony = colony();
        let _ = colony.courier_round(&[dropped("item-1", "minecraft:iron_ingot", 0)]);
        assert!(colony.dismiss("item-1"));
        let again = colony.courier_round(&[dropped("item-1", "minecraft:iron_ingot", 0)]);
        assert!(
            again.opened.is_empty(),
            "a cancelled pickup stays cancelled"
        );
        assert!(colony.requests.is_empty());
        // Once the item is gone the cancellation is forgotten too.
        let gone = colony.courier_round(&[]);
        assert_eq!(gone.pruned, 1);
        assert!(colony.dismissed.is_empty());
    }

    // --- slice 22: the crafting request -------------------------------------------------------

    fn scythe_request() -> Request {
        Request {
            citizen: "c-2".to_owned(),
            name: "Bo".to_owned(),
            job: Job::Farmer,
            need: Need::Crafting,
            item: FARMER_TOOL.to_owned(),
        }
    }

    #[test]
    fn a_request_kind_round_trips_through_its_saved_spelling() {
        for need in [Need::Tool, Need::Food, Need::Pickup, Need::Crafting] {
            assert_eq!(Need::from_id(need.id()), Some(need), "{need:?}");
        }
        assert_eq!(Need::from_id("nonsense"), None);
    }

    #[test]
    fn a_tool_with_a_carried_recipe_is_asked_for_as_a_crafting_request() {
        assert_eq!(
            tool_request_kind(FARMER_TOOL),
            Need::Crafting,
            "the port carries the scythe's recipe, so the colony can make it"
        );
        assert_eq!(
            tool_request_kind(LUMBERJACK_TOOL),
            Need::Tool,
            "no carried recipe makes an axe: it can only come from outside"
        );
    }

    #[test]
    fn the_crafting_recipes_are_the_scythes_carried_recipe() {
        let recipe = crafting_recipe(FARMER_TOOL).expect("the scythe is craftable on request");
        assert_eq!(recipe.output, FARMER_TOOL);
        assert_eq!(recipe.count, 1, "one craft is one scythe");
        assert_eq!(
            recipe.inputs,
            &[(IRON_INGOT, 2), (STICK, 2)],
            "data/minecolonies/recipe/scythe.json: 'I I' over ' S ' over ' S '"
        );
        assert_eq!(crafting_recipe(LUMBERJACK_TOOL), None);
    }

    #[test]
    fn the_crafting_store_items_are_the_recipes_inputs_and_outputs() {
        // The store read is the resolver's whole view of the chest: an ingredient it does not
        // read is an ingredient the resolver can never see, and a product it does not read is
        // one it would remake while the citizen waits for delivery.
        let mut expected: Vec<&str> = Vec::new();
        for recipe in CRAFTING_RECIPES {
            for (id, _) in recipe.inputs {
                if !expected.contains(id) {
                    expected.push(*id);
                }
            }
            if !expected.contains(&recipe.output) {
                expected.push(recipe.output);
            }
        }
        assert_eq!(CRAFTING_STORE_ITEMS, expected.as_slice());
    }

    #[test]
    fn a_crafter_plans_the_requested_item_from_the_store() {
        let request = scythe_request();
        let full = [(IRON_INGOT, 2), (STICK, 2)];
        assert_eq!(store_amount(&full, IRON_INGOT), 2);
        assert_eq!(
            store_amount(&full, FARMER_TOOL),
            0,
            "the store names no scythe"
        );
        let recipe =
            crafting_plan(std::slice::from_ref(&request), &full).expect("the ingredients suffice");
        assert_eq!(recipe.output, FARMER_TOOL);
        assert_eq!(
            crafting_plan(
                std::slice::from_ref(&request),
                &[(IRON_INGOT, 1), (STICK, 2)]
            ),
            None,
            "one ingot short is no craft"
        );
        assert_eq!(
            crafting_plan(
                std::slice::from_ref(&request),
                &[(IRON_INGOT, 2), (STICK, 1)]
            ),
            None,
            "one stick short is no craft"
        );
        assert_eq!(
            crafting_plan(
                std::slice::from_ref(&request),
                &[(IRON_INGOT, 2), (STICK, 2), (FARMER_TOOL, 1)]
            ),
            None,
            "a scythe already in the store is delivered, not remade"
        );
        let mut tool = scythe_request();
        tool.need = Need::Tool;
        assert_eq!(
            crafting_plan(&[tool], &full),
            None,
            "only a crafting request is the crafter's to resolve"
        );
    }

    #[test]
    fn the_crafting_request_reads_like_the_tool_request() {
        assert_eq!(
            requests_line(&[scythe_request()]),
            "1 request: Bo needs minecolonies:scythe"
        );
        let mut colony = colony();
        colony.request(scythe_request());
        assert_eq!(
            colony.open_request("c-2").map(|request| request.need),
            Some(Need::Crafting)
        );
    }

    #[test]
    fn the_record_carries_a_crafting_request() {
        let mut colony = colony();
        colony.request(scythe_request());
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    // --- slice 23: the delivery family --------------------------------------------------------

    fn delivery_of(citizen: &str, name: &str, item: &str) -> Request {
        Request {
            citizen: citizen.to_owned(),
            name: name.to_owned(),
            job: Job::Farmer,
            need: Need::Delivery,
            item: item.to_owned(),
        }
    }

    #[test]
    fn the_deliveryman_is_a_job_with_a_couriers_hut_and_no_tool() {
        assert_eq!(Job::Deliveryman.id(), "deliveryman");
        // The jar's `com.minecolonies.job.deliveryman` is "Courier".
        assert_eq!(Job::Deliveryman.label(), "Courier");
        assert_eq!(
            Job::Deliveryman.building(),
            Some("minecolonies:blockhutdeliveryman"),
            "the Courier's Hut is the courier's building"
        );
        assert_eq!(Job::Deliveryman.building_label(), Some("courier's hut"));
        assert_eq!(Job::Deliveryman.delay(), Some(DELIVERYMAN_DELAY_TICKS));
        assert_eq!(
            Job::Deliveryman.tool(),
            None,
            "the courier carries items, it needs no trade tool"
        );
        assert_eq!(Job::Deliveryman.food(), Some(Food { item: FOOD }));
        assert_eq!(Job::from_id("deliveryman"), Some(Job::Deliveryman));
    }

    #[test]
    fn a_request_out_of_the_workers_store_reach_becomes_a_delivery() {
        assert_eq!(
            worker_request_kind(Job::Farmer, Need::Tool, true),
            Need::Tool
        );
        assert_eq!(
            worker_request_kind(Job::Farmer, Need::Crafting, true),
            Need::Crafting
        );
        assert_eq!(
            worker_request_kind(Job::Farmer, Need::Food, true),
            Need::Food
        );
        assert_eq!(
            worker_request_kind(Job::Farmer, Need::Crafting, false),
            Need::Delivery,
            "a worker that cannot reach its store needs a courier"
        );
        assert_eq!(
            worker_request_kind(Job::Farmer, Need::Food, false),
            Need::Delivery
        );
        assert_eq!(
            worker_request_kind(Job::Farmer, Need::Tool, false),
            Need::Delivery
        );
    }

    #[test]
    fn a_couriers_own_request_is_a_delivery_another_courier_carries() {
        assert_eq!(
            worker_request_kind(Job::Deliveryman, Need::Food, true),
            Need::Delivery,
            "a courier never serves its own hunger, even with its store in reach"
        );
        assert_eq!(
            worker_request_kind(Job::Deliveryman, Need::Food, false),
            Need::Delivery
        );
        assert_eq!(
            worker_request_kind(Job::Deliveryman, Need::Tool, true),
            Need::Delivery,
            "any need of a courier is another courier's delivery"
        );
    }

    #[test]
    fn a_delivery_request_round_trips_through_its_saved_spelling() {
        assert_eq!(Need::Delivery.id(), "delivery");
        assert_eq!(Need::from_id("delivery"), Some(Need::Delivery));
    }

    #[test]
    fn the_delivery_request_reads_like_the_other_citizen_requests() {
        assert_eq!(
            requests_line(&[delivery_of("c-2", "Bo", FARMER_TOOL)]),
            "1 request: Bo needs minecolonies:scythe"
        );
    }

    #[test]
    fn the_deliveryman_walks_to_the_requester_and_hands_over_at_reach() {
        let target = Pos::new(220, 101, 0);
        match delivery_step([200.5, 101.0, 0.5], Some(target), DELIVERY_REACH) {
            Some(Step::Walk(to)) => {
                assert!(
                    to[0] > 200.5,
                    "the courier walks toward the requester: {to:?}"
                );
                assert!(
                    (to[0] - 200.5).hypot(to[2] - 0.5) <= DELIVERY_STRIDE + f64::EPSILON,
                    "one stride at most: {to:?}"
                );
            }
            other => panic!("expected a walk, got {other:?}"),
        }
        assert_eq!(
            delivery_step([219.5, 101.0, 0.5], Some(target), DELIVERY_REACH),
            Some(Step::Deliver(target)),
            "within reach the item is handed over"
        );
        assert_eq!(
            delivery_step([200.5, 101.0, 0.5], None, DELIVERY_REACH),
            None,
            "a courier with no delivery waits"
        );
    }

    #[test]
    fn a_delivered_tool_is_held_and_a_delivered_meal_is_eaten() {
        assert_eq!(
            delivery_action(Job::Farmer, FARMER_TOOL),
            DeliveryAction::Hand
        );
        assert_eq!(delivery_action(Job::Farmer, FOOD), DeliveryAction::Eat);
        assert_eq!(delivery_action(Job::Lumberjack, FOOD), DeliveryAction::Eat);
        assert_eq!(delivery_action(Job::Deliveryman, FOOD), DeliveryAction::Eat);
        assert_eq!(
            delivery_action(Job::Unemployed, FOOD),
            DeliveryAction::Hand,
            "an unemployed citizen has no food rule to eat by"
        );
    }

    #[test]
    fn the_deliveryman_delivers_the_first_request_that_is_not_its_own() {
        let mut colony = colony();
        colony.request(delivery_of("c-1", "Ada", FARMER_TOOL));
        colony.request(delivery_of("c-2", "Bo", FOOD));
        assert_eq!(
            colony
                .delivery_request("c-1")
                .map(|request| request.citizen.as_str()),
            Some("c-2"),
            "the courier skips its own request"
        );
        assert_eq!(
            colony
                .delivery_request("c-2")
                .map(|request| request.citizen.as_str()),
            Some("c-1")
        );
        assert_eq!(
            colony
                .delivery_request("c-3")
                .map(|request| request.citizen.as_str()),
            Some("c-1"),
            "record order"
        );
        colony.settle("c-1");
        colony.settle("c-2");
        assert_eq!(colony.delivery_request("c-3"), None);
    }

    #[test]
    fn a_tool_request_is_not_a_delivery() {
        let mut colony = colony();
        colony.request(scythe_request());
        assert_eq!(colony.delivery_request("c-1"), None);
    }

    #[test]
    fn a_delivery_with_a_carried_recipe_is_still_crafted() {
        let mut delivery = scythe_request();
        delivery.need = Need::Delivery;
        let full = [(IRON_INGOT, 2), (STICK, 2)];
        assert_eq!(
            crafting_plan(&[delivery], &full).map(|recipe| recipe.output),
            Some(FARMER_TOOL),
            "a delivery of a craftable item is made first, then carried"
        );
    }

    #[test]
    fn the_record_carries_a_delivery_request() {
        let mut colony = colony();
        colony.request(delivery_of("c-2", "Bo", FARMER_TOOL));
        let fields = colony_fields(&colony);
        assert_eq!(colony_from_fields(&fields), Ok(colony));
    }

    // --- slice 25: the Warehouse, the courier's second source --------------------------------

    #[test]
    fn the_warehouse_is_a_hut_with_no_job_of_its_own() {
        assert_eq!(WAREHOUSE_HUT, "minecolonies:blockhutwarehouse");
        assert!(
            is_hut(WAREHOUSE_HUT),
            "the Warehouse is a hut the port carries"
        );
        assert_eq!(hut_for("warehouse"), Some(WAREHOUSE_HUT));
        assert_eq!(
            job_of_building(WAREHOUSE_HUT),
            None,
            "no job is assigned to the Warehouse; its couriers use it"
        );
        assert_eq!(WAREHOUSE_SLOTS, 27, "three rows of nine");
    }

    #[test]
    fn the_courier_takes_from_the_chest_first_then_the_warehouse() {
        assert_eq!(
            delivery_stores(true, true),
            &[Store::Chest, Store::Warehouse][..],
            "the chest is the workers' own store, so it is asked first"
        );
        assert_eq!(delivery_stores(true, false), &[Store::Chest][..]);
        assert_eq!(
            delivery_stores(false, true),
            &[Store::Warehouse][..],
            "the Warehouse serves when no chest stands"
        );
        assert!(
            delivery_stores(false, false).is_empty(),
            "a courier with nowhere to look carries nothing"
        );
    }

    // --- slice 28: the Warehouse's own menu --------------------------------------------------

    #[test]
    fn the_warehouse_is_the_one_hut_with_a_menu() {
        assert_eq!(WAREHOUSE_MENU_ID, "minecolonies:warehouse");
        assert_eq!(
            hut_menu(WAREHOUSE_HUT),
            Some(WAREHOUSE_MENU_ID),
            "the Warehouse opens its own storage window"
        );
        assert_eq!(
            WAREHOUSE_MENU_SLOTS, WAREHOUSE_SLOTS,
            "the menu shows every slot the racks hold"
        );
        for hut in HUTS.iter().copied().filter(|hut| *hut != WAREHOUSE_HUT) {
            assert_eq!(hut_menu(hut), None, "{hut} opens no menu");
        }
    }

    // --- slice 29: the cook serves the colony's hungry ----------------------------------------

    #[test]
    fn a_cook_serves_the_first_hungry_citizen() {
        let mut colony = colony();
        for _ in 0..MAX_SATURATION {
            colony.spend_saturation("c-2");
        }
        assert!(colony.request(food_request()));
        assert_eq!(
            hungry_request(&colony.requests, &colony.citizens)
                .map(|request| request.citizen.as_str()),
            Some("c-2"),
            "the hungry citizen's meal is the cook's next serving"
        );
    }

    #[test]
    fn a_cook_does_not_serve_a_citizen_that_is_not_hungry() {
        let mut colony = colony();
        assert!(
            colony.request(food_request()),
            "c-2 is full: the row is stale, the reconcile settles it"
        );
        colony.request(delivery_of("c-9", "Ghost", FOOD));
        assert_eq!(
            hungry_request(&colony.requests, &colony.citizens),
            None,
            "a fed citizen is not served twice, and an absent one is not on the roster"
        );
    }

    #[test]
    fn a_cook_serves_a_delivery_of_a_meal() {
        let mut colony = colony();
        for _ in 0..MAX_SATURATION {
            colony.spend_saturation("c-2");
        }
        colony.request(delivery_of("c-2", "Bo", FOOD));
        assert_eq!(
            hungry_request(&colony.requests, &colony.citizens).map(|request| request.need),
            Some(Need::Delivery),
            "a meal out of the citizen's own store reach is still a meal"
        );
    }

    #[test]
    fn a_cook_does_not_serve_a_tool_request() {
        let mut colony = colony();
        colony.request(bo_request());
        assert_eq!(
            hungry_request(&colony.requests, &colony.citizens),
            None,
            "a cook hands out food, not tools"
        );
    }
}
