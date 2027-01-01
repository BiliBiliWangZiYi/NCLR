//! The game-side glue: the colony registry, founding, the citizen's job and `/minecolonies`.
//!
//! In the SDK layout this is a plain module of the mod's own crate (no injection, no `support.rs`
//! header rule from the retired `.hnmod`); the pure rules stay in [`crate::runtime`], which this
//! file only calls.
//!
//! Where the colony lives: the retired bundle scanned `game.world.block_entities` for town halls.
//! The SDK has **attachments** — mod data on levels, chunks, entities, players and block entities
//! — and an *attachment query* that lists every holder of one key in the current dimension, but
//! the query is a residency view (a hall in an unloaded chunk is not listed; `LevelRef::
//! block_entities` at this pin reads loaded chunks only too). So the colony is one attachment
//! per town hall block entity (`COLONY`), the farmer's hut is one marker attachment per hut
//! (`HUT`), and a level-scoped index (`COLONY_INDEX`) keeps each founded colony's id, name, owner
//! and centre so founding still sees a hall whose chunk is not loaded, as upstream's per-world
//! colony list does. A colony therefore still belongs to its hall, still saves with the world
//! (the codec is the saved form), and is found whether or not its hall's chunk is loaded.
//!
//! Read from MineColonies 1.1.1411 (`ColonyManager`, `CreateColonyMessage`, `ChunkDataHelper`,
//! `EntityAIWorkFarmer`, `JobFarmer`). See `../../FINDINGS.md`.

use std::sync::Mutex;

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentHolder, AttachmentQueries, AttachmentType,
    BlockKey, BlockUpdateFlags, Command, CommandArgumentValue, CommandSource, Compound, EntityRef,
    Flow, Hand, Holder, Host, HostTransaction, Identifier, ItemResource, ItemStack, LevelRef,
    MobCategory, MobRef, PlayerRef, RegisterCommandsEvent, RightClickBlockEvent,
    RunModCommandEvent, ServerHost, SpawnReason, Tag, Text,
};

use crate::runtime::{
    AIR, BUILD_STEPS, BUILDER_REACH, BUILDER_SEARCH, CITIZEN, COBBLESTONE, COOK_HUT, COOK_WHEAT,
    Citizen, Colony, ColonyIndex, CourierRound, DELIVERYMAN_HUT, Dropped, ENDER_PEARL, FARMER_HUT,
    FARMER_REACH, FOOD, GUARD_DAMAGE, GUARD_HEIGHT, GUARD_HUT, GUARD_REACH, GUARD_SEARCH, Job,
    LUMBERJACK_HUT, LUMBERJACK_REACH, LUMBERJACK_SEARCH, MAX_BUILDING_LEVEL,
    MAX_COLONY_SIZE_CHUNKS, MAX_HAPPINESS, MINER_HUT, MobSighting, Need, OAK_LOG, OAK_PLANKS,
    Owner, PRISMARINE_SHARD, Pos, RAID_WAVE_SIZE, RED_SAND, Request, SAND, SANDSTONE, SAWMILL_HUT,
    SAWMILL_LOGS, STONE_BRICKS, STONEMASON_COBBLESTONE, STONEMASON_HUT, STONEMASON_SAND, Step,
    TOWN_HALL, TownHall, Value, WHEAT, WHEAT_MAX_AGE, WHEAT_REPLANT_AGE, build_step,
    builder_status, builder_step, claim_range_at, claimed_size, clamp_size, colony_fields,
    colony_from_fields, colony_tag, cook_bake, crafted_status, default_name, farmer_step,
    founding_refusal, grows_a_sapling, guard_step, guard_target, hand_status, happiness_status,
    hire_refusal, horizontal_distance, hut_for, hut_menu, is_hungry, is_hut, is_log,
    job_of_building, level_suffix, lumberjack_step, may_manage, meals_status, miner_next, pack_pos,
    radius_blocks, read_colony_tag, requests_line, requests_status, ring_pos, sapling_for,
    saturation_status, sawmill_craft, should_work, size_change_line, stonemason_recipe,
    tool_missing, tree_at, unpack_pos, upgraded_level,
};
use crate::runtime::{Store, WAREHOUSE_HUT, WAREHOUSE_MENU_ID, WAREHOUSE_SLOTS, delivery_stores};

/// The vanilla mob a citizen falls back to when the content type is not loaded.
const VANILLA_VILLAGER: &str = "minecraft:villager";
/// The names a hired citizen can get: our own list, not the mod's name files.
const NAMES: [&str; 8] = ["Ada", "Bo", "Cass", "Dee", "Eli", "Fay", "Gus", "Hana"];
/// The block a citizen's crop search looks at, horizontally.
const CROP_RANGE: i32 = 6;
/// Vertically.
const CROP_HEIGHT: i32 = 2;
/// How far around a worker its colony's chest is looked for, horizontally and vertically.
const STORAGE_SEARCH: i32 = 16;
/// The courier's round: the hall looks over its colony's dropped items once per work interval,
/// the cadence every job steps at skill 0 (40 ticks), so an item is requested on one round and
/// taken on a later one and the request can be read between them.
const COURIER_ROUND: i64 = 40;
const STORAGE_HEIGHT: i32 = 8;
/// The colony's store: a chest standing inside the colony keeps what its workers collect.
const CHEST: &str = "minecraft:chest";
/// How far above and below a worker its tree's logs are looked for.
const LOG_SCAN_HEIGHT: i32 = 16;
/// Why a hired citizen appears: a command summons it, as `/summon` does (not natural spawning).
const SUMMONED: SpawnReason = SpawnReason::Command;
/// The raider a colony raid spawns: a vanilla zombie, the hostile the pin's mob API already
/// makes. Upstream's raiders are its own entity types with their own models (jar art this port
/// may not carry), so the port's wave is the vanilla monster its guard already fights.
const RAIDER: &str = "minecraft:zombie";
/// Where a raid wave appears: this far from the town hall, in three directions, at the hall's
/// own height. Upstream spawns raiders at the colony border; the harness arena's built floor
/// bounds this port's spawn, and a raider outside it would be in the void.
const RAID_SPAWN_OFFSET: i32 = 8;
/// The directions a wave's raiders take from the hall: east, west and south.
const RAID_SPAWN_DIRECTIONS: [(i32, i32); RAID_WAVE_SIZE as usize] = [(1, 0), (-1, 0), (0, 1)];

// ---------------------------------------------------------------------------
// The colony registry: one attachment per town hall block entity
// ---------------------------------------------------------------------------

/// A town hall's colony, saved with the hall's block entity holding it.
static COLONY: AttachmentType<Colony> = AttachmentType {
    namespace: "minecolonies",
    name: "colony",
    default: placeholder_colony,
    codec: Some(AttachmentCodec {
        encode: encode_colony,
        decode: decode_colony,
    }),
    copy_on_death: false,
    sync: false,
};

/// The colony index at level scope: every founded colony's id, name, owner and centre, so a
/// hall still counts while its chunk is not loaded. The block-entity query above is a
/// residency view; upstream keeps a per-world colony list that covers unloaded chunks.
static COLONY_INDEX: AttachmentType<ColonyIndex> = AttachmentType {
    namespace: "minecolonies",
    name: "colony_index",
    default: ColonyIndex::default,
    codec: Some(AttachmentCodec {
        encode: encode_index,
        decode: decode_index,
    }),
    copy_on_death: false,
    sync: false,
};

/// A hut standing in a colony: which building it is, so one marker answers every job's rule.
static HUT: AttachmentType<HutMarker> = AttachmentType {
    namespace: "minecolonies",
    name: "hut",
    default: HutMarker::default,
    codec: Some(AttachmentCodec {
        encode: encode_hut,
        decode: decode_hut,
    }),
    copy_on_death: false,
    sync: false,
};

/// The hut marker's value: the block's id, which is the building the job's rule asks for, the
/// building's level, and the builder's ring progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HutMarker {
    /// The hut block (`minecolonies:blockhutfarmer`, …).
    pub(crate) building: String,
    /// The building's level, 1..=5: it decides the claim radius and what the building does.
    /// A marker saved before levels existed reads level 1.
    pub(crate) level: i32,
    /// The wall blocks of the current ring, 0..=8: the builder places them one per work step
    /// and the eighth raises the level. A marker saved before the builder existed reads 0.
    pub(crate) progress: u32,
}

impl Default for HutMarker {
    fn default() -> Self {
        Self {
            building: String::new(),
            level: 1,
            progress: 0,
        }
    }
}
/// The value an absent colony reads as. `COLONY` is only ever read with `get_existing`, so this
/// is never stored; it exists because `AttachmentType` asks for a default.
fn placeholder_colony() -> Colony {
    Colony {
        id: 0,
        name: String::new(),
        owner: String::new(),
        owner_name: String::new(),
        center: Pos::new(0, 0, 0),
        size_chunks: 0,
        founded: 0,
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

/// The colony record as the saved compound, through the runtime's field mapping (the same
/// function the retired `.hnmod` wrote into the block entity's `Colony` tag).
fn encode_colony(colony: &Colony) -> Result<Compound, AttachmentError> {
    let mut saved = Compound::new();
    for (key, value) in colony_fields(colony) {
        let tag = match value {
            Value::Int(value) => Tag::Int(value),
            Value::Long(value) => Tag::Long(value),
            Value::Str(value) => Tag::String(value.as_str().into()),
            Value::Citizens(rows) => Tag::List(
                rows.into_iter()
                    .map(|row| {
                        let mut saved = Compound::new();
                        saved.insert("Id".into(), Tag::String(row.id.as_str().into()));
                        saved.insert("Name".into(), Tag::String(row.name.as_str().into()));
                        saved.insert("Job".into(), Tag::String(row.job.as_str().into()));
                        if let Some(saturation) = row.saturation {
                            saved.insert("Saturation".into(), Tag::Int(i32::from(saturation)));
                        }
                        Tag::Compound(saved)
                    })
                    .collect(),
            ),
            Value::Requests(rows) => Tag::List(
                rows.into_iter()
                    .map(|row| {
                        let mut saved = Compound::new();
                        saved.insert("Citizen".into(), Tag::String(row.citizen.as_str().into()));
                        saved.insert("Name".into(), Tag::String(row.name.as_str().into()));
                        saved.insert("Job".into(), Tag::String(row.job.as_str().into()));
                        if let Some(need) = row.need {
                            saved.insert("Kind".into(), Tag::String(need.id().into()));
                        }
                        saved.insert("Item".into(), Tag::String(row.item.as_str().into()));
                        Tag::Compound(saved)
                    })
                    .collect(),
            ),
            Value::Dismissed(rows) => Tag::List(
                rows.into_iter()
                    .map(|row| {
                        let mut saved = Compound::new();
                        saved.insert("Citizen".into(), Tag::String(row.citizen.as_str().into()));
                        if let Some(need) = row.need {
                            saved.insert("Kind".into(), Tag::String(need.id().into()));
                        }
                        saved.insert("Item".into(), Tag::String(row.item.as_str().into()));
                        Tag::Compound(saved)
                    })
                    .collect(),
            ),
        };
        saved.insert(key.into(), tag);
    }
    Ok(saved)
}

/// A saved compound back to the record, through the runtime's parser.
fn decode_colony(saved: &Compound) -> Result<Colony, AttachmentError> {
    let fields = read_fields(saved);
    colony_from_fields(&fields).map_err(|_| AttachmentError::Decode)
}

/// The colony index as its saved compound: one `Halls` list of `{Id, Name, Owner, Center}`.
fn encode_index(index: &ColonyIndex) -> Result<Compound, AttachmentError> {
    let mut saved = Compound::new();
    let rows: Vec<Tag> = index
        .rows()
        .iter()
        .map(|hall| {
            let mut row = Compound::new();
            row.insert("Id".into(), Tag::Int(hall.id as i32));
            row.insert("Name".into(), Tag::String(hall.name.as_str().into()));
            row.insert("Owner".into(), Tag::String(hall.owner.as_str().into()));
            row.insert("Center".into(), Tag::Long(pack_pos(hall.center)));
            Tag::Compound(row)
        })
        .collect();
    saved.insert("Halls".into(), Tag::List(rows));
    Ok(saved)
}

/// The saved compound back to the index. A row the decoder cannot read is skipped, never a
/// failed load: one bad row must not lose the other colonies.
fn decode_index(saved: &Compound) -> Result<ColonyIndex, AttachmentError> {
    let mut index = ColonyIndex::default();
    let Some(Tag::List(rows)) = saved.get(&"Halls".into()) else {
        return Ok(index);
    };
    for row in rows {
        let Tag::Compound(row) = row else {
            continue;
        };
        let (Some(id), Some(name), Some(owner), Some(center)) = (
            int_of(row, "Id"),
            text_of(row, "Name"),
            text_of(row, "Owner"),
            long_of(row, "Center"),
        ) else {
            continue;
        };
        index.record(TownHall {
            id: id as u32,
            name,
            owner,
            center: unpack_pos(center),
        });
    }
    Ok(index)
}

fn encode_hut(marker: &HutMarker) -> Result<Compound, AttachmentError> {
    let mut saved = Compound::new();
    saved.insert(
        "Building".into(),
        Tag::String(marker.building.as_str().into()),
    );
    saved.insert("Level".into(), Tag::Int(marker.level));
    saved.insert(
        "Progress".into(),
        Tag::Int(i32::try_from(marker.progress).unwrap_or(i32::MAX)),
    );
    Ok(saved)
}

fn decode_hut(saved: &Compound) -> Result<HutMarker, AttachmentError> {
    let building = text_of(saved, "Building").ok_or(AttachmentError::Decode)?;
    Ok(HutMarker {
        building,
        // 0.2.17 and earlier saved no level: a hut placed then reads as level 1.
        level: int_of(saved, "Level")
            .unwrap_or(1)
            .clamp(1, MAX_BUILDING_LEVEL),
        // 0.2.18 and earlier saved no ring: a hut built then reads as an unbuilt one.
        progress: int_of(saved, "Progress")
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(0)
            .min(BUILD_STEPS),
    })
}

fn read_fields(map: &Compound) -> Vec<(&'static str, Value)> {
    let mut fields = Vec::new();
    for key in [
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
        "Dismissed",
    ] {
        let Some(tag) = map.get(&key.into()) else {
            continue;
        };
        let value = match (key, tag) {
            ("Citizens", Tag::List(rows)) => Value::Citizens(
                rows.iter()
                    .filter_map(|row| {
                        let Tag::Compound(row) = row else {
                            return None;
                        };
                        Some(crate::runtime::CitizenRow {
                            id: text_of(row, "Id")?,
                            name: text_of(row, "Name")?,
                            job: text_of(row, "Job")?,
                            saturation: int_of(row, "Saturation")
                                .and_then(|value| u8::try_from(value).ok()),
                        })
                    })
                    .collect(),
            ),
            ("Requests", Tag::List(rows)) => Value::Requests(
                rows.iter()
                    .filter_map(|row| {
                        let Tag::Compound(row) = row else {
                            return None;
                        };
                        Some(crate::runtime::RequestRow {
                            citizen: text_of(row, "Citizen")?,
                            name: text_of(row, "Name")?,
                            job: text_of(row, "Job")?,
                            need: text_of(row, "Kind")
                                .as_deref()
                                .and_then(crate::runtime::Need::from_id),
                            item: text_of(row, "Item")?,
                        })
                    })
                    .collect(),
            ),
            ("Dismissed", Tag::List(rows)) => Value::Dismissed(
                rows.iter()
                    .filter_map(|row| {
                        let Tag::Compound(row) = row else {
                            return None;
                        };
                        Some(crate::runtime::DismissedRow {
                            citizen: text_of(row, "Citizen")?,
                            need: text_of(row, "Kind")
                                .as_deref()
                                .and_then(crate::runtime::Need::from_id),
                            item: text_of(row, "Item")?,
                        })
                    })
                    .collect(),
            ),
            (_, Tag::Int(value)) => Value::Int(*value),
            (_, Tag::Long(value)) => Value::Long(*value),
            (_, Tag::String(value)) => Value::Str(value.to_string_lossy()),
            _ => continue,
        };
        fields.push((key, value));
    }
    fields
}

fn text_of(map: &Compound, key: &str) -> Option<String> {
    match map.get(&key.into())? {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

fn int_of(map: &Compound, key: &str) -> Option<i32> {
    match map.get(&key.into())? {
        Tag::Int(value) => Some(*value),
        _ => None,
    }
}

fn long_of(map: &Compound, key: &str) -> Option<i64> {
    match map.get(&key.into())? {
        Tag::Long(value) => Some(*value),
        _ => None,
    }
}

/// Every town hall with a colony: the loaded halls from the dimension's colony attachments,
/// laid over the level's saved colony index, so a hall in an unloaded chunk still counts
/// (upstream's per-world colony list does; the attachment query is a residency view).
fn halls(host: &mut dyn ServerHost) -> Vec<TownHall> {
    let mut found = Vec::new();
    for (pos, colony) in colonies(host) {
        found.push(TownHall {
            id: colony.id,
            name: colony.name.clone(),
            owner: colony.owner.clone(),
            center: Pos::new(pos[0], pos[1], pos[2]),
        });
    }
    let index = COLONY_INDEX
        .get_existing(host.attachments(), Holder::Level)
        .ok()
        .flatten()
        .unwrap_or_default();
    index.merged(&found)
}

/// Every `(hall position, colony)` in the dimension, in holder order.
fn colonies(host: &dyn Host) -> Vec<([i32; 3], Colony)> {
    let Ok(query) = host.query(&COLONY) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for row in query.iter() {
        let Ok(row) = row else {
            continue;
        };
        let AttachmentHolder::BlockEntity(entity) = row.holder else {
            continue;
        };
        let Some(pos) = entity.position(host) else {
            continue;
        };
        found.push((pos, row.value.clone()));
    }
    found
}

/// The town hall whose colony is `id`.
fn hall_by_id(host: &dyn Host, id: u32) -> Option<([i32; 3], Colony)> {
    colonies(host)
        .into_iter()
        .find(|(_, colony)| colony.id == id)
}

/// Writes the colony into the town hall at `pos`, replacing what was there, and keeps the
/// level's colony index in step so the hall is known while its chunk is not loaded.
fn write_colony(host: &mut dyn ServerHost, pos: [i32; 3], colony: &Colony) {
    let _ = COLONY.set(host.attachments(), Holder::BlockEntity(pos), colony.clone());
    let mut index = COLONY_INDEX
        .get_existing(host.attachments(), Holder::Level)
        .ok()
        .flatten()
        .unwrap_or_default();
    if index.record(TownHall {
        id: colony.id,
        name: colony.name.clone(),
        owner: colony.owner.clone(),
        center: Pos::new(pos[0], pos[1], pos[2]),
    }) {
        let _ = COLONY_INDEX.set(host.attachments(), Holder::Level, index);
    }
}

/// Every standing hut inside the colony: its position and its saved marker.
fn all_huts(host: &dyn Host, colony: &Colony) -> Vec<([i32; 3], HutMarker)> {
    let Ok(query) = host.query(&HUT) else {
        return Vec::new();
    };
    query
        .iter()
        .flatten()
        .filter_map(|row| {
            let AttachmentHolder::BlockEntity(entity) = row.holder else {
                return None;
            };
            let pos = entity.position(host)?;
            colony
                .contains(Pos::new(pos[0], pos[1], pos[2]))
                .then(|| (pos, row.value.clone()))
        })
        .collect()
}

/// Every standing hut of `building` inside the colony: its position and recorded level. One
/// query answers every job's rule and the level readout.
fn colony_huts(host: &dyn Host, colony: &Colony, building: &str) -> Vec<([i32; 3], HutMarker)> {
    all_huts(host, colony)
        .into_iter()
        .filter(|(_, marker)| marker.building == building)
        .collect()
}

/// The nearest standing hut inside the colony, within the builder's search: the hut a builder
/// raises and the one `job info` reads for it.
fn nearest_hut(host: &dyn Host, colony: &Colony, at: [f64; 3]) -> Option<([i32; 3], HutMarker)> {
    let centre = Pos::new(
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    );
    all_huts(host, colony)
        .into_iter()
        .filter_map(|(pos, marker)| {
            let hut = Pos::new(pos[0], pos[1], pos[2]);
            let distance = horizontal_distance(centre, hut);
            (distance <= f64::from(BUILDER_SEARCH)).then_some((distance, pos, marker))
        })
        .min_by(|(a, _, _), (b, _, _)| a.total_cmp(b))
        .map(|(_, pos, marker)| (pos, marker))
}

/// Whether the building `building` stands inside the colony: the block a job's rule asks for.
/// One query answers every job — the marker says *which* hut it is (`Job::building`), so a new
/// job needs a constant, not a new attachment.
fn has_building(host: &dyn Host, colony: &Colony, building: &str) -> bool {
    !colony_huts(host, colony, building).is_empty()
}

/// The level a building's standing huts read: the highest, because a duplicate hut of the same
/// building can only raise what the building does.
fn building_level(host: &dyn Host, colony: &Colony, building: &str) -> Option<i32> {
    colony_huts(host, colony, building)
        .into_iter()
        .map(|(_, marker)| marker.level)
        .max()
}

/// The acting player's colony: the one they own, else the closest town hall that reaches them.
fn player_colony(host: &mut dyn ServerHost, player: PlayerRef) -> Option<([i32; 3], Colony)> {
    let mine = uuid_text(player.uuid());
    let at = player.entity().position(host)?;
    let at = Pos::new(
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    );
    let mut owned = None;
    let mut nearest: Option<(f64, [i32; 3], Colony)> = None;
    for (hall, colony) in colonies(host) {
        if colony.owner == mine {
            owned = Some((hall, colony.clone()));
        }
        let reach = f64::from(radius_blocks(colony.size_chunks) + 32);
        let distance = horizontal_distance(at, Pos::new(hall[0], hall[1], hall[2]));
        if distance <= reach && nearest.as_ref().is_none_or(|(near, _, _)| distance < *near) {
            nearest = Some((distance, hall, colony));
        }
    }
    owned.or_else(|| nearest.map(|(_, hall, colony)| (hall, colony)))
}

/// The colony `player` **owns**, the only one they may manage. Reading a nearby
/// colony (`player_colony`) is a neighbour's courtesy; renaming it, resizing it,
/// hiring into it or reassigning its citizens is the owner's alone.
fn owned_colony(host: &mut dyn ServerHost, player: PlayerRef) -> Option<([i32; 3], Colony)> {
    let mine = uuid_text(player.uuid());
    colonies(host)
        .into_iter()
        .find(|(_, colony)| may_manage(colony, &mine))
}

/// The refusal a management usage answers when the player owns no colony.
const OWNER_ONLY: &str = "Only a colony's owner may manage it: found one with a town hall first.";

// ---------------------------------------------------------------------------
// Declaration: the block entity types and the citizen's Part
// ---------------------------------------------------------------------------

/// The Warehouse's container: every slot reachable from every face, all of them inputs and
/// outputs. A store, not a machine: nothing here decides what may go in, the courier takes what
/// a delivery asks for and the harness fills it through the same slots a chest has.
#[must_use]
fn warehouse_container() -> mod_api::ModContainer {
    mod_api::ModContainer {
        slots: WAREHOUSE_SLOTS,
        faces: std::array::from_fn(|_| (0..WAREHOUSE_SLOTS).collect()),
        inputs: (0..WAREHOUSE_SLOTS).collect(),
        outputs: (0..WAREHOUSE_SLOTS).collect(),
        // The Warehouse's own window: a player's right click opens it over these racks, so
        // the window and the courier reach the same store (the menu type is content-declared).
        menu: crate::runtime::hut_menu(WAREHOUSE_HUT).map(str::to_owned),
        facing: None,
    }
}

/// The town hall keeps the colony and each hut marks where a job's building stands: all of them
/// get a declared block entity type, which is what creates their block entity (the retired
/// bundle's `block_entity` hook). The colony itself is the `COLONY` attachment on the hall's.
pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let hall = r
        .block_entity_type("town_hall")
        .blocks(&["blockhuttownhall"])
        .build();
    // One type per hut; the block id is `HUTS`' own, so the declaration cannot drift from the
    // rule that reads the marker.
    for (type_id, hut) in [
        ("farmer_hut", FARMER_HUT),
        ("lumberjack_hut", LUMBERJACK_HUT),
        ("miner_hut", MINER_HUT),
        ("guard_tower", GUARD_HUT),
        ("dining_hall", COOK_HUT),
        ("sawmill", SAWMILL_HUT),
        ("stonemason_hut", STONEMASON_HUT),
        ("deliveryman_hut", DELIVERYMAN_HUT),
    ] {
        let block = hut.strip_prefix("minecolonies:").unwrap_or(hut);
        let _ = r.block_entity_type(type_id).blocks(&[block]).build();
    }
    // The Warehouse's block entity is kept: its Part is the block's menu window (the client
    // layout of the storage screen its container names).
    let warehouse_type = r
        .block_entity_type("warehouse")
        .blocks(&["blockhutwarehouse"])
        .build();
    // The Warehouse's racks: a mod container on its block entity, so a hopper, a comparator,
    // a break, the courier and the player's own window reach its slots as they reach a chest's.
    let warehouse = r.block_key(WAREHOUSE_HUT);
    r.block_container(&warehouse, warehouse_container());
    // The scythe's own use: a player's right click harvests the crop it points at and wears the
    // tool. An item part is available on both targets, so this is not in the native-only block.
    let scythe = r.item_key(crate::runtime::FARMER_TOOL);
    r.item_part(scythe, ScytheHarvest);
    // The request GUI: blockless content menus, one row per open request. Their types are data
    // declarations (`tools/assemble_content.py`); this attaches the screen's layout to both the
    // colony's window and the citizen's own.
    r.menu_part(crate::runtime::REQUEST_MENU_ID, RequestsMenu);
    r.menu_part(crate::runtime::CITIZEN_REQUEST_MENU_ID, RequestsMenu);
    // Entity Parts are native-only: the API attaches code to an entity type, and a wasm mod
    // cannot (yet). A wasm build therefore registers the huts and has no citizen tick.
    #[cfg(not(target_arch = "wasm32"))]
    {
        r.block_entity_part(&hall, crate::parts::TownHallWorker)
            .expect("minecolonies: the town hall takes its Part");
        r.block_entity_part(&warehouse_type, crate::parts::WarehouseWindow)
            .expect("minecolonies: the Warehouse takes its Part");
        r.entity_part(CITIZEN, crate::parts::CitizenWorker);
    }
}

// ---------------------------------------------------------------------------
// Founding
// ---------------------------------------------------------------------------

/// What a placement this mod completes once the block exists turns into.
enum PendingKind {
    /// A town hall that founds a colony for the player who placed it.
    Founding {
        player: u128,
        owner: Owner,
        name: String,
    },
    /// A hut that marks where its job's building stands.
    Building {
        block: String,
        /// The player whose placement it was: the colony the claim grows is theirs.
        player: Option<u128>,
    },
}

/// A placement this mod completes once the block exists.
struct Pending {
    dimension: String,
    pos: [i32; 3],
    /// What the placement becomes.
    kind: PendingKind,
    /// Level ticks that did not match this placement's dimension, so a level that never ticks
    /// cannot leave it queued forever.
    misses: u32,
}

/// How many level ticks a pending placement may miss its own dimension before it is dropped.
const PENDING_MISSES: u32 = 200;

/// Placements seen this tick. The block is written after `entity_place` returns, so the colony can
/// only be stored from the next tick.
static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

fn queue(pending: Pending) {
    PENDING
        .lock()
        .expect("the pending-placement queue is never poisoned by a panic-free push")
        .push(pending);
}

/// The player whose placement this is: the placer entity for `BlockItem.place`, or the acting
/// player for a placement the game makes on their behalf.
fn placing_player(host: &mut dyn ServerHost, event: &mod_api::EntityPlaceEvent) -> Option<u128> {
    event
        .placer
        .and_then(|entity| entity.uuid(host))
        .or_else(|| host.players().acting_player().map(PlayerRef::uuid))
}

/// A block is about to be placed (`BlockEvent.EntityPlaceEvent`): a town hall that could not
/// found a colony is refused, so no town hall stands without its colony. This is the only moment
/// that can stop the write (`block_entity`/`block_entity_tick` only hear about it).
pub(crate) fn on_entity_place(
    host: &mut dyn ServerHost,
    event: &mut mod_api::EntityPlaceEvent,
) -> Flow {
    let placed = event.state.block().id(host);
    if is_hut(&placed) {
        queue(Pending {
            dimension: host.dimension().to_owned(),
            pos: [event.pos.x, event.pos.y, event.pos.z],
            kind: PendingKind::Building {
                block: placed,
                player: placing_player(host, event),
            },
            misses: 0,
        });
        return Flow::Continue;
    }
    if placed != TOWN_HALL {
        return Flow::Continue;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let Some(uuid) = placing_player(host, event) else {
        return Flow::Continue;
    };
    let Some(player) = host.player(uuid) else {
        return Flow::Continue;
    };
    let Some(name) = player.name(host) else {
        return Flow::Continue;
    };
    let owner = Owner {
        id: uuid_text(uuid),
        name: name.clone(),
    };
    let colony_name = default_name(&owner.name);
    if let Err(refusal) = founding_refusal(
        &colony_name,
        Some(&owner),
        Pos::new(pos[0], pos[1], pos[2]),
        &halls(host),
    ) {
        // Outside a command `feedback` only reaches the server's own chat, so the refusal is told
        // to the player whose placement it was.
        let _ = player.tell(host, Text::literal(format!("No colony here: {refusal}.")));
        return Flow::Cancel;
    }
    queue(Pending {
        dimension: host.dimension().to_owned(),
        pos,
        kind: PendingKind::Founding {
            player: uuid,
            owner,
            name: colony_name,
        },
        misses: 0,
    });
    Flow::Continue
}

/// A player right-clicks a block: the Warehouse opens its own storage window over the racks the
/// courier reaches, titled with the block's display name as a chest's window is
/// (`ServerPlayer.openMenu` on its block entity). The click ends there, so the game does not
/// open it a second time; any other block is left to the game.
pub(crate) fn on_right_click_block(
    host: &mut dyn ServerHost,
    event: &mut RightClickBlockEvent<'_>,
) -> Flow {
    let click = event.click;
    let Some(level) = host.level(click.dimension.key().id()) else {
        return Flow::Continue;
    };
    let Some(block) = level.block(host, click.pos) else {
        return Flow::Continue;
    };
    if hut_menu(&block.id(host)) != Some(WAREHOUSE_MENU_ID) {
        return Flow::Continue;
    }
    let Some(entity) = host.block_entity(level, click.pos) else {
        return Flow::Continue;
    };
    let Some(player) = host.player(click.player) else {
        return Flow::Continue;
    };
    if !matches!(player.open_menu(host, entity), Ok(true)) {
        return Flow::Continue;
    }
    *event.cancellation_result = mod_api::InteractionResult::Success;
    Flow::Cancel
}

/// Stores a completed placement: the colony in a fresh town hall, the marker in a hut.
fn complete(host: &mut dyn ServerHost, level: LevelRef, item: Pending) {
    let Pending { pos, kind, .. } = item;
    let Some(block) = level.block(host, pos) else {
        return;
    };
    let placed = block.id(host);
    let (uuid, owner, colony_name) = match kind {
        PendingKind::Building { block, player } => {
            if placed == block {
                let _ = HUT.set(
                    host.attachments(),
                    Holder::BlockEntity(pos),
                    HutMarker {
                        building: block.clone(),
                        level: 1,
                        progress: 0,
                    },
                );
                if let Some(player) = player {
                    grow_colony(host, pos, &block, player, 1);
                }
            }
            return;
        }
        PendingKind::Founding {
            player,
            owner,
            name,
        } => (player, owner, name),
    };
    if placed != TOWN_HALL {
        return;
    }
    // The use hook already said yes; re-check so a colony can never appear without its rules.
    let Ok(founding) = founding_refusal(
        &colony_name,
        Some(&owner),
        Pos::new(pos[0], pos[1], pos[2]),
        &halls(host),
    ) else {
        return;
    };
    let now = level.game_time(host).unwrap_or(0);
    let colony = Colony::founded(founding, now);
    write_colony(host, pos, &colony);
    let line = format!(
        "Colony {} founded: {} blocks around the town hall, owner {}.",
        colony.name,
        colony.radius(),
        colony.owner_name
    );
    if let Some(player) = host.player(uuid) {
        let _ = player.tell(host, Text::literal(line));
    }
}

/// A hut now stands: its claim grows the colony it belongs to, as upstream's
/// `ChunkDataHelper.buildingClaimInRange` does (the building's range around its chunk, never
/// past `maxColonySize` from the centre), and the colony's manager is told when the size
/// changed. The colony is the placing player's own, whether or not its hall's chunk is loaded
/// (the level's colony index keeps it known; the hall itself must be loaded to write it, which
/// the harness arranges with `/forceload` for a hut placed far away).
fn grow_colony(host: &mut dyn ServerHost, pos: [i32; 3], building: &str, player: u128, level: i32) {
    let Some(player) = host.player(player) else {
        return;
    };
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        return;
    };
    let range = claim_range_at(building, level);
    let size = claimed_size(
        colony.size_chunks,
        colony.center,
        Pos::new(pos[0], pos[1], pos[2]),
        range,
    );
    if size == colony.size_chunks {
        return;
    }
    colony.size_chunks = size;
    write_colony(host, hall, &colony);
    let label = job_of_building(building)
        .and_then(Job::building_label)
        .unwrap_or(building);
    let _ = player.tell(host, Text::literal(size_change_line(range, label)));
}

/// A player broke a block (`Hooks::player_destroyed_block`): a hut's marker goes with it, so the
/// colony never claims a building that is not standing. `job info` then reads "missing" and the
/// job's tick stops, which is what a break has to mean.
pub(crate) fn on_player_destroyed_block(
    host: &mut dyn ServerHost,
    event: &mod_api::PlayerDestroyedBlockEvent,
) {
    let broken = event.state.block().id(host);
    if !is_hut(&broken) {
        return;
    }
    let _ = HUT.remove(host.attachments(), Holder::BlockEntity(event.pos));
}

/// A level's tick ended on the server: completes the placements queued in that level, then
/// applies the deliveries its workers made. A level-scoped hook, because the colony is written
/// through *this* level's attachment store (`server_tick` does not say which level the host
/// holds) and a block-entity write made *inside* a tick can be overwritten by that entity's own
/// write-back (HANDOVER §9d) — so the chest is filled here, as a delta, not from the job's tick.
pub(crate) fn on_level_tick_post(host: &mut dyn ServerHost, level: LevelRef) {
    // `level.dimension().id(host)` is the level's own dimension name; `server_tick` has no level.
    let dimension = level.dimension().id(host);
    let mut queue = PENDING
        .lock()
        .expect("the pending-placement queue is never poisoned by a panic-free push");
    let mut due = Vec::new();
    let mut waiting = Vec::new();
    for mut item in std::mem::take(&mut *queue) {
        if dimension.as_deref() == Some(item.dimension.as_str()) {
            due.push(item);
        } else {
            item.misses += 1;
            if item.misses < PENDING_MISSES {
                waiting.push(item);
            }
        }
    }
    *queue = waiting;
    drop(queue);
    for item in due {
        complete(host, level, item);
    }
    flush_pickups(host, level, dimension.as_deref());
    flush_courier_takes(host, level, dimension.as_deref());
    flush_deliveries(host, level, dimension.as_deref());
    flush_crafts(host, level, dimension.as_deref());
    flush_builds(host, level, dimension.as_deref());
}

// ---------------------------------------------------------------------------
// Deliveries: what a worker collected, applied at the end of that level's tick
// ---------------------------------------------------------------------------

/// One worker's delivery: the drops it collected and, for a felled tree, the sapling its stump
/// gets back. Queued from the job tick and applied at that level's `level_tick_post`.
struct Delivery {
    dimension: String,
    /// The colony chest the drops go into, and the sapling comes out of, when one stands near.
    chest: Option<[i32; 3]>,
    /// Where anything the chest cannot take falls, so a full chest loses nothing.
    at: [i32; 3],
    /// What the worker collected (`destroy_block`'s drops, not item entities).
    items: Vec<ItemStack>,
    /// The replant: the stump's position and the sapling item to take from the chest first.
    replant: Option<([i32; 3], String)>,
    /// Level ticks that did not match this delivery's dimension.
    misses: u32,
}

/// Deliveries seen this tick, applied at the level's end.
static DELIVERIES: Mutex<Vec<Delivery>> = Mutex::new(Vec::new());

fn deliver(delivery: Delivery) {
    DELIVERIES
        .lock()
        .expect("the delivery queue is never poisoned by a panic-free push")
        .push(delivery);
}

/// Applies this level's deliveries: the sapling first (so a full chest can still replant), then
/// the drops, with anything that does not fit falling at the worker's feet.
fn flush_deliveries(host: &mut dyn ServerHost, level: LevelRef, dimension: Option<&str>) {
    let mut queue = DELIVERIES
        .lock()
        .expect("the delivery queue is never poisoned by a panic-free push");
    let mut due = Vec::new();
    let mut waiting = Vec::new();
    for mut item in std::mem::take(&mut *queue) {
        if dimension == Some(item.dimension.as_str()) {
            due.push(item);
        } else {
            item.misses += 1;
            if item.misses < PENDING_MISSES {
                waiting.push(item);
            }
        }
    }
    *queue = waiting;
    drop(queue);
    for item in due {
        if let Some((stump, sapling)) = item.replant
            && take_one(host, level, item.chest, &sapling)
        {
            plant(host, level, stump, &sapling);
        }
        let leftover = insert_drops(host, level, item.chest, &item.items);
        for stack in leftover {
            let _ = level.pop_resource(host, item.at, stack);
        }
    }
}

/// The colony's stores near a worker, found in one pass: the nearest chest and the nearest
/// Warehouse standing inside the colony.
#[derive(Default)]
struct Stores {
    /// The colony's chest: the workers' own store.
    chest: Option<[i32; 3]>,
    /// The Warehouse (`blockhutwarehouse`): the courier's second source.
    warehouse: Option<[i32; 3]>,
}

impl Stores {
    /// Whether any store stands: a courier with none has nowhere to look.
    fn any(&self) -> bool {
        self.chest.is_some() || self.warehouse.is_some()
    }
}

/// The nearest `minecraft:chest` and the nearest Warehouse inside the colony, within a worker's
/// reach of its building: the colony's storage, which is where a worker's harvest goes and its
/// saplings come from, and where the courier finds what it carries.
/// (Upstream delivers to the worker's own building's rack and keeps the colony's excess in the
/// Warehouse; this port has one chest as the store and the Warehouse as the courier's second
/// source — recorded in `notes.md`.)
fn colony_stores(host: &dyn Host, level: LevelRef, at: [f64; 3], colony: &Colony) -> Stores {
    let chest = host.block_key(CHEST);
    let warehouse = host.block_key(WAREHOUSE_HUT);
    let centre = Pos::new(
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    );
    let mut best_chest: Option<(f64, [i32; 3])> = None;
    let mut best_warehouse: Option<(f64, [i32; 3])> = None;
    for dx in -STORAGE_SEARCH..=STORAGE_SEARCH {
        for dz in -STORAGE_SEARCH..=STORAGE_SEARCH {
            for dy in -STORAGE_HEIGHT..=STORAGE_HEIGHT {
                let pos = Pos::new(centre.x + dx, centre.y + dy, centre.z + dz);
                if !colony.contains(pos) {
                    continue;
                }
                let block = [pos.x, pos.y, pos.z];
                let Some(placed) = level.block(host, block) else {
                    continue;
                };
                let distance = horizontal_distance(centre, pos);
                if Some(placed) == chest && best_chest.is_none_or(|(near, _)| distance < near) {
                    best_chest = Some((distance, block));
                }
                if Some(placed) == warehouse
                    && best_warehouse.is_none_or(|(near, _)| distance < near)
                {
                    best_warehouse = Some((distance, block));
                }
            }
        }
    }
    Stores {
        chest: best_chest.map(|(_, pos)| pos),
        warehouse: best_warehouse.map(|(_, pos)| pos),
    }
}

/// The nearest chest inside the colony: the store a worker's own search reaches.
fn colony_chest(
    host: &dyn Host,
    level: LevelRef,
    at: [f64; 3],
    colony: &Colony,
) -> Option<[i32; 3]> {
    colony_stores(host, level, at, colony).chest
}

/// Puts `items` into the chest, answering what did not fit. No chest (or no storage) keeps
/// everything, which the caller drops.
fn insert_drops(
    host: &mut dyn ServerHost,
    level: LevelRef,
    chest: Option<[i32; 3]>,
    items: &[ItemStack],
) -> Vec<ItemStack> {
    let Some(chest) = chest else {
        return items.to_vec();
    };
    let mut left = items.to_vec();
    let won = host
        .transaction(|host, tx| {
            let Some(storage) = level.capability(host, &mod_api::STORAGE, chest, None) else {
                return Ok::<bool, ()>(false);
            };
            let mut rest = Vec::new();
            for stack in left.drain(..) {
                let resource = ItemResource::of(&stack);
                let count = u64::from(stack.count());
                let put = u32::try_from(storage.insert(host, tx, &resource, count)).unwrap_or(0);
                if let Some(remainder) = stack.shrink(put) {
                    rest.push(remainder);
                }
            }
            left = rest;
            Ok(true)
        })
        .unwrap_or(false);
    if !won {
        return items.to_vec();
    }
    left
}

/// Takes one `item` out of the chest: whether the colony's storage had one to replant with.
fn take_one(
    host: &mut dyn ServerHost,
    level: LevelRef,
    chest: Option<[i32; 3]>,
    item: &str,
) -> bool {
    let Some(chest) = chest else {
        return false;
    };
    let Some(key) = item_key(host, item) else {
        return false;
    };
    let resource = ItemResource::of(&ItemStack::of(key));
    host.transaction(|host, tx| {
        let Some(storage) = level.capability(host, &mod_api::STORAGE, chest, None) else {
            return Ok::<bool, ()>(false);
        };
        Ok(storage.extract(host, tx, &resource, 1) >= 1)
    })
    .unwrap_or(false)
}

/// Takes one `item` from the first store that holds it, answering the store it came from: the
/// colony's chest first, then the Warehouse (`delivery_stores`). None when neither holds one.
fn take_from_stores(
    host: &mut dyn ServerHost,
    level: LevelRef,
    chest: Option<[i32; 3]>,
    warehouse: Option<[i32; 3]>,
    item: &str,
) -> Option<[i32; 3]> {
    for store in delivery_stores(chest.is_some(), warehouse.is_some()) {
        let pos = match store {
            Store::Chest => chest,
            Store::Warehouse => warehouse,
        };
        if take_one(host, level, pos, item) {
            return pos;
        }
    }
    None
}

/// Plants a sapling on the stump's soil, when the soil grows one and the stump's cell is free.
fn plant(host: &mut dyn ServerHost, level: LevelRef, stump: [i32; 3], sapling: &str) {
    let soil = level
        .block(host, [stump[0], stump[1] - 1, stump[2]])
        .map(|block| block.id(host));
    if !soil.as_deref().is_some_and(grows_a_sapling) {
        return;
    }
    if level
        .block(host, stump)
        .map(|block| block.id(host))
        .as_deref()
        != Some(AIR)
    {
        return;
    }
    let Some(state) = host.block_state_id(sapling) else {
        return;
    };
    let _ = level.set_block(
        host,
        stump,
        state,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    );
}

/// An item key from its id, when the game knows the item.
fn item_key(host: &dyn Host, id: &str) -> Option<mod_api::ItemKey> {
    let identifier = Identifier::parse(id).ok()?;
    host.item_key(&identifier)
}

// ---------------------------------------------------------------------------
// The crafters: the colony's store turned into goods, applied at the end of the tick
// ---------------------------------------------------------------------------

/// One crafter's transaction: the store it works, the colony that counts the product and which
/// recipe it runs. Queued from the job tick and applied at that level's `level_tick_post`,
/// because a block-entity write made inside a tick is overwritten by that entity's own
/// write-back (the delivery rule).
struct Craft {
    dimension: String,
    /// The colony's town hall, so the product is counted on the right record.
    hall: [i32; 3],
    /// The colony's store.
    chest: [i32; 3],
    /// Which recipe the worker runs.
    kind: CraftKind,
    /// Level ticks that did not match this craft's dimension.
    misses: u32,
}

/// The crafting rules this port carries, one per crafting job.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CraftKind {
    /// The cook's bake: three `minecraft:wheat` become one `minecraft:bread`.
    Bake,
    /// The sawmill's craft: one `minecraft:oak_log` becomes four `minecraft:oak_planks`.
    Sawmill,
    /// The stonemason's craft: one `minecraft:cobblestone` and one `minecraft:sand` become one
    /// `minecraft:sandstone` (the jar's own `crafterrecipes/stonemason/sandstone.json`).
    Stonemason,
    /// A crafting request's recipe: the item a citizen asked for, made from the store's own
    /// ingredients (`StandardRequests$AbstractCraftingRequest`, resolved by the crafter).
    Request(&'static crate::runtime::CraftRecipe),
}

impl CraftKind {
    /// The items the store is read for, with the most one craft can take of each: one for the
    /// cook and the sawmill, the union of the stonemason's recipes.
    fn inputs(self) -> &'static [(&'static str, u32)] {
        match self {
            Self::Bake => &[(WHEAT, COOK_WHEAT)],
            Self::Sawmill => &[(OAK_LOG, SAWMILL_LOGS)],
            Self::Stonemason => STONEMASON_INPUTS,
            Self::Request(recipe) => recipe.inputs,
        }
    }

    /// What one craft does given what the store holds (`stored` in `inputs()`' order): how many
    /// of each input it takes, the item it puts back and how many. The runtime rules answer it;
    /// None when there is nothing to do.
    fn plan(self, stored: &[u32]) -> Option<CraftPlan> {
        match self {
            Self::Bake => {
                let bread = cook_bake(*stored.first()?)?;
                Some(CraftPlan {
                    take: vec![COOK_WHEAT],
                    output: FOOD,
                    give: bread,
                })
            }
            Self::Sawmill => {
                let planks = sawmill_craft(*stored.first()?)?;
                Some(CraftPlan {
                    take: vec![SAWMILL_LOGS],
                    output: OAK_PLANKS,
                    give: planks,
                })
            }
            Self::Stonemason => {
                let held: Vec<(&str, u32)> = self
                    .inputs()
                    .iter()
                    .zip(stored)
                    .map(|((id, _), count)| (*id, *count))
                    .collect();
                let recipe = stonemason_recipe(&held)?;
                let mut take = Vec::with_capacity(self.inputs().len());
                for (id, _) in self.inputs() {
                    let count = recipe
                        .inputs
                        .iter()
                        .find(|(input, _)| input == id)
                        .map_or(0, |(_, count)| *count);
                    take.push(count);
                }
                Some(CraftPlan {
                    take,
                    output: recipe.output.0,
                    give: recipe.output.1,
                })
            }
            Self::Request(recipe) => {
                let mut take = Vec::new();
                for (index, (_, count)) in recipe.inputs.iter().enumerate() {
                    let held = stored.get(index).copied().unwrap_or(0);
                    if held < *count {
                        return None;
                    }
                    take.push(*count);
                }
                Some(CraftPlan {
                    take,
                    output: recipe.output,
                    give: recipe.count,
                })
            }
        }
    }

    /// Counts one product on the colony's record: one craft, however many items it made (the
    /// counter is the number of crafts, and eight end stone is one of them).
    fn count(self, colony: &mut Colony) {
        match self {
            Self::Bake => colony.count_meals(1),
            Self::Sawmill | Self::Stonemason | Self::Request(_) => colony.count_crafted(1),
        }
    }
}

/// Every item the stonemason's recipes can take, with the most one craft takes of it: the store
/// is read once for this list, and the runtime's selector decides the recipe.
/// `the_stonemasons_inputs_are_its_recipes` keeps it equal to `STONEMASON_RECIPES`.
const STONEMASON_INPUTS: &[(&str, u32)] = &[
    (SANDSTONE, 8),
    (ENDER_PEARL, 1),
    (COBBLESTONE, STONEMASON_COBBLESTONE),
    (SAND, STONEMASON_SAND),
    (PRISMARINE_SHARD, 1),
    (STONE_BRICKS, 1),
    (RED_SAND, 1),
];

/// What one craft does: takes these amounts of the kind's inputs (in its order) and puts this
/// many of this item back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CraftPlan {
    take: Vec<u32>,
    output: &'static str,
    give: u32,
}

/// Crafts seen this tick, applied at the level's end.
static CRAFTS: Mutex<Vec<Craft>> = Mutex::new(Vec::new());

fn craft(dimension: String, hall: [i32; 3], chest: [i32; 3], kind: CraftKind) {
    let item = Craft {
        dimension,
        hall,
        chest,
        kind,
        misses: 0,
    };
    CRAFTS
        .lock()
        .expect("the craft queue is never poisoned by a panic-free push")
        .push(item);
}

/// Applies this level's crafts, counting each product that landed on its colony.
fn flush_crafts(host: &mut dyn ServerHost, level: LevelRef, dimension: Option<&str>) {
    let mut queue = CRAFTS
        .lock()
        .expect("the craft queue is never poisoned by a panic-free push");
    let mut due = Vec::new();
    let mut waiting = Vec::new();
    for mut item in std::mem::take(&mut *queue) {
        if dimension == Some(item.dimension.as_str()) {
            due.push(item);
        } else {
            item.misses += 1;
            if item.misses < PENDING_MISSES {
                waiting.push(item);
            }
        }
    }
    *queue = waiting;
    drop(queue);
    for item in due {
        if craft_once(host, level, item.chest, item.kind) {
            bump_colony(host, item.hall, |colony| item.kind.count(colony));
        }
    }
}

/// One craft: the store swap of the recipe, in one transaction. Every input the recipe names is
/// read, checked and taken before the product goes back, so a craft lands whole or leaves the
/// store as it was. Answers whether it landed.
fn craft_once(
    host: &mut dyn ServerHost,
    level: LevelRef,
    chest: [i32; 3],
    kind: CraftKind,
) -> bool {
    let mut inputs = Vec::with_capacity(kind.inputs().len());
    for (id, _) in kind.inputs() {
        let Some(key) = item_key(host, id) else {
            return false;
        };
        inputs.push(ItemResource::of(&ItemStack::of(key)));
    }
    host.transaction(|host, tx| {
        let Some(storage) = level.capability(host, &mod_api::STORAGE, chest, None) else {
            return Ok::<bool, ()>(false);
        };
        let stored: Vec<u32> = inputs
            .iter()
            .map(|input| {
                u32::try_from(storage.amount(host, input).unwrap_or(0)).unwrap_or(u32::MAX)
            })
            .collect();
        let Some(plan) = kind.plan(&stored) else {
            return Ok(false);
        };
        let Some(output_key) = item_key(host, plan.output) else {
            return Ok(false);
        };
        let output = ItemResource::of(&ItemStack::of(output_key));
        for (input, count) in inputs.iter().zip(plan.take.iter()) {
            let taken = storage.extract(host, tx, input, u64::from(*count));
            if taken < u64::from(*count) {
                return Err(());
            }
        }
        let put = storage.insert(host, tx, &output, u64::from(plan.give));
        if put < u64::from(plan.give) {
            return Err(());
        }
        Ok(true)
    })
    .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// The builder: a hut's ring, raised from the colony's store at the level's end
// ---------------------------------------------------------------------------

/// One ring block a builder queued: the store the wall comes from and the hut it raises.
/// Applied at that level's `level_tick_post`, because a block-entity write made inside a tick
/// is overwritten by that entity's own write-back (the delivery rule).
struct Build {
    dimension: String,
    /// The colony's town hall, so the raised hut's claim is written to the right colony.
    hall: [i32; 3],
    /// The colony's store.
    chest: [i32; 3],
    /// The hut whose ring grows.
    hut: [i32; 3],
    /// Level ticks that did not match this build's dimension.
    misses: u32,
}

/// Builds seen this tick, applied at the level's end.
static BUILDS: Mutex<Vec<Build>> = Mutex::new(Vec::new());

fn build(dimension: String, hall: [i32; 3], chest: [i32; 3], hut: [i32; 3]) {
    BUILDS
        .lock()
        .expect("the build queue is never poisoned by a panic-free push")
        .push(Build {
            dimension,
            hall,
            chest,
            hut,
            misses: 0,
        });
}

/// Applies this level's builds: one wall block out of the store, into the ring, and the ring's
/// progress (and its level) written back to the hut's marker.
fn flush_builds(host: &mut dyn ServerHost, level: LevelRef, dimension: Option<&str>) {
    let mut queue = BUILDS
        .lock()
        .expect("the build queue is never poisoned by a panic-free push");
    let mut due = Vec::new();
    let mut waiting = Vec::new();
    for mut item in std::mem::take(&mut *queue) {
        if dimension == Some(item.dimension.as_str()) {
            due.push(item);
        } else {
            item.misses += 1;
            if item.misses < PENDING_MISSES {
                waiting.push(item);
            }
        }
    }
    *queue = waiting;
    drop(queue);
    for item in due {
        build_once(host, level, item);
    }
}

/// One ring block: the hut's marker is read fresh, the next ring cell is placed with the hut's
/// own block, and the progress is saved. The eighth block raises the level and re-derives the
/// hut's claim.
fn build_once(host: &mut dyn ServerHost, level: LevelRef, item: Build) {
    let Some(marker) = HUT
        .get_existing(host.attachments(), Holder::BlockEntity(item.hut))
        .ok()
        .flatten()
    else {
        return;
    };
    let Some(cell) = ring_pos(
        Pos::new(item.hut[0], item.hut[1], item.hut[2]),
        marker.progress,
    ) else {
        return;
    };
    if !take_one(host, level, Some(item.chest), &marker.building) {
        return;
    }
    let Some(state) = host.block_state_id(&marker.building) else {
        put_back(host, level, item.chest, &marker.building);
        return;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let placed = level.set_block(host, [cell.x, cell.y, cell.z], state, flags);
    if !matches!(placed, Ok(true)) {
        put_back(host, level, item.chest, &marker.building);
        return;
    }
    let (progress, raised) = build_step(marker.progress, marker.level);
    let _ = HUT.set(
        host.attachments(),
        Holder::BlockEntity(item.hut),
        HutMarker {
            building: marker.building.clone(),
            level: raised,
            progress,
        },
    );
    if raised != marker.level {
        rederive_claim(host, item.hall, item.hut, &marker.building, raised);
    }
}

/// A wall block goes back to the store (or the ground) when its placement failed: a failed
/// write never loses the item.
fn put_back(host: &mut dyn ServerHost, level: LevelRef, chest: [i32; 3], item: &str) {
    let Some(key) = item_key(host, item) else {
        return;
    };
    let stack = ItemStack::of(key);
    let leftover = insert_drops(host, level, Some(chest), std::slice::from_ref(&stack));
    for stack in leftover {
        let _ = level.pop_resource(host, chest, stack);
    }
}

/// A completed ring raised a hut's level: the claim is re-derived at the new level's radius
/// (`AbstractBuilding.getClaimRadius`) and the colony's saved size follows it.
fn rederive_claim(
    host: &mut dyn ServerHost,
    hall: [i32; 3],
    hut: [i32; 3],
    building: &str,
    level: i32,
) {
    let Some(mut colony) = COLONY
        .get_existing(host.attachments(), Holder::BlockEntity(hall))
        .ok()
        .flatten()
    else {
        return;
    };
    let before = colony.size_chunks;
    colony.size_chunks = claimed_size(
        colony.size_chunks,
        colony.center,
        Pos::new(hut[0], hut[1], hut[2]),
        claim_range_at(building, level),
    );
    if colony.size_chunks != before {
        write_colony(host, hall, &colony);
    }
}

/// The builder's work tick: the nearest standing hut in the colony is walked to and one wall
/// block of its ring is queued (taken from the colony's store at the level's end). The eighth
/// block raises the hut's level and re-derives its claim.
fn builder_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some((hut, marker)) = nearest_hut(&*host, colony, at) else {
        return;
    };
    if marker.progress >= BUILD_STEPS {
        return;
    }
    match builder_step(at, Some(Pos::new(hut[0], hut[1], hut[2])), BUILDER_REACH) {
        Some(Step::Walk(to)) => {
            entity.teleport_to(host, to, None);
        }
        Some(Step::Build(_)) => {
            let Some(chest) = colony_chest(host, level, at, colony) else {
                return;
            };
            build(host.dimension().to_owned(), hall, chest, hut);
        }
        _ => {}
    }
}

/// The cook's work tick: the colony's store is the dining hall's pantry. The Waiter's other half
/// comes first - a hungry citizen's meal request is served from that pantry - and a bake is queued
/// when there is nobody to serve or no bread to serve them.
fn cook_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some(chest) = colony_chest(host, level, at, colony) else {
        return;
    };
    // One bread leaves the store for the first hungry citizen at the level's end (the pickup
    // queue), where it is eaten and its request settles. Without bread in the pantry there is
    // nothing to serve, so the bake below is what the cook does instead.
    let target = crate::runtime::hungry_request(&colony.requests, &colony.citizens).cloned();
    if let Some(request) = target {
        let bread = store_counts(host, level, Some(chest), &[crate::runtime::FOOD]);
        let bread = bread.first().map_or(0, |(_, count)| *count);
        if bread > 0
            && let Some(citizen) = uuid_value(&request.citizen)
        {
            ask_for_need(Pickup {
                dimension: host.dimension().to_owned(),
                hall,
                citizen,
                item: crate::runtime::FOOD.to_owned(),
                chest: Some(chest),
                warehouse: None,
                eat: true,
                misses: 0,
            });
            return;
        }
    }
    craft(host.dimension().to_owned(), hall, chest, CraftKind::Bake);
}

/// The sawmill's work tick: the colony's store is the carpenter's workbench, and one craft (one
/// log to four planks) is queued for the level's end.
fn sawmill_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some(chest) = colony_chest(host, level, at, colony) else {
        return;
    };
    // The crafting request first: a citizen's open request the store can fill is this
    // carpenter's work (the resolver), and its own log-to-planks recipe runs when none is.
    let held = store_counts(
        host,
        level,
        Some(chest),
        crate::runtime::CRAFTING_STORE_ITEMS,
    );
    let kind = crate::runtime::crafting_plan(&colony.requests, &held);
    let kind = kind.map_or(CraftKind::Sawmill, CraftKind::Request);
    craft(host.dimension().to_owned(), hall, chest, kind);
}

/// What the colony's store holds of `ids`, in order: the read the crafting resolver plans from.
fn store_counts(
    host: &mut dyn ServerHost,
    level: LevelRef,
    chest: Option<[i32; 3]>,
    ids: &[&'static str],
) -> Vec<(&'static str, u32)> {
    let Some(chest) = chest else {
        return Vec::new();
    };
    let mut counts = Vec::new();
    host.transaction(|host, _tx| {
        let Some(storage) = level.capability(host, &mod_api::STORAGE, chest, None) else {
            return Ok::<(), ()>(());
        };
        for &id in ids {
            let Some(key) = item_key(host, id) else {
                continue;
            };
            let resource = ItemResource::of(&ItemStack::of(key));
            let amount = storage.amount(host, &resource).unwrap_or(0);
            counts.push((id, u32::try_from(amount).unwrap_or(u32::MAX)));
        }
        Ok(())
    })
    .ok();
    counts
}

/// The stonemason's work tick: the colony's store is the mason's workbench, and one craft (a
/// cobblestone and a sand to one sandstone) is queued for the level's end.
fn stonemason_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some(chest) = colony_chest(host, level, at, colony) else {
        return;
    };
    craft(
        host.dimension().to_owned(),
        hall,
        chest,
        CraftKind::Stonemason,
    );
}

/// The courier's work tick: the first open delivery request (not its own) names a citizen; the
/// courier walks to it and, within reach, queues the hand-over for the level's end. The item
/// comes from the colony's chest near the courier, the store the worker could not reach; the
/// chest write waits for `level_tick_post` (a block-entity write inside a tick is overwritten by
/// its own write-back, the delivery rule every queue here follows).
fn deliveryman_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some(own) = entity.uuid(host) else {
        return;
    };
    let Some(request) = colony.delivery_request(&uuid_text(own)).cloned() else {
        return;
    };
    let Some(target_uuid) = uuid_value(&request.citizen) else {
        return;
    };
    let Some(target) = host.entity_by_uuid(mod_api::EntityUuid(target_uuid)) else {
        return;
    };
    if target.level(host) != Some(level) {
        return;
    }
    let Some(target_at) = target.position(host) else {
        return;
    };
    let target_cell = Pos::new(
        target_at[0].floor() as i32,
        target_at[1].floor() as i32,
        target_at[2].floor() as i32,
    );
    match crate::runtime::delivery_step(at, Some(target_cell), crate::runtime::DELIVERY_REACH) {
        Some(Step::Walk(to)) => {
            entity.teleport_to(host, to, None);
        }
        Some(Step::Deliver(_)) => {
            // The courier's stores are the colony's, found from its hall (as the pickup round
            // does), not from the citizen it walks to: the worker could not reach them, that is
            // why the delivery exists at all. The chest is tried first, then the Warehouse.
            let store = store_origin(Job::Deliveryman, at, hall);
            let stores = colony_stores(host, level, store, colony);
            if !stores.any() {
                return;
            }
            ask_for_need(Pickup {
                dimension: host.dimension().to_owned(),
                hall,
                citizen: target_uuid,
                item: request.item.clone(),
                chest: stores.chest,
                warehouse: stores.warehouse,
                eat: crate::runtime::delivery_action(request.job, &request.item)
                    == crate::runtime::DeliveryAction::Eat,
                misses: 0,
            });
        }
        _ => {}
    }
}

/// A town hall ticked: step its colony's citizens' jobs. See `parts::TownHallWorker` for why
/// the hall drives them (a vanilla-family entity type hears no `general_entity_tick` at this
/// pin). The colony is read back from the store at the hall's own position, which the tick has.
pub(crate) fn on_hall_tick(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(colony) = COLONY
        .get_existing(host.attachments(), Holder::BlockEntity(pos))
        .ok()
        .flatten()
    else {
        return;
    };
    let Some(level) = host
        .levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
    else {
        return;
    };
    for citizen in &colony.citizens {
        let Some(uuid) = uuid_value(&citizen.id) else {
            continue;
        };
        let Some(entity) = host.entity_by_uuid(mod_api::EntityUuid(uuid)) else {
            continue;
        };
        step_job(host, entity, level, pos, &colony);
    }
    raid_tick(host, level, pos);
    courier_tick(host, level, pos, &colony);
}

/// One courier round on the hall's tick, once per [`COURIER_ROUND`] ticks: every dropped item
/// inside the colony is a **pickup request** the first round it is seen, and a request seen on a
/// later round with its pickup delay over is queued for the level's end, where its stack goes
/// into the colony's chest and the item entity is removed (a chest write inside a tick would be
/// overwritten by that block entity's own write-back, the deliveries' rule).
fn courier_tick(host: &mut dyn ServerHost, level: LevelRef, hall: [i32; 3], colony: &Colony) {
    let Some(now) = level.game_time(host) else {
        return;
    };
    if now.rem_euclid(COURIER_ROUND) != 0 {
        return;
    }
    let Some(items) = level.item_entities(&*host) else {
        return;
    };
    let mut seen = Vec::new();
    for (entity, stack) in items {
        let Some(at) = entity.position(host) else {
            continue;
        };
        let cell = Pos::new(
            at[0].floor() as i32,
            at[1].floor() as i32,
            at[2].floor() as i32,
        );
        if !colony.contains(cell) {
            continue;
        }
        let Some(uuid) = entity.uuid(host) else {
            continue;
        };
        let delay = host
            .item_entity(entity)
            .and_then(|item| item.pickup_delay(&*host))
            .unwrap_or(0);
        seen.push(Dropped {
            id: uuid_text(uuid),
            item: stack.item().id(&*host),
            delay,
        });
    }
    let mut round = CourierRound::default();
    update_colony(host, hall, |colony| {
        round = colony.courier_round(&seen);
        round.record_changed()
    });
    for id in round.take {
        ask_take(host.dimension().to_owned(), hall, id);
    }
}

/// One raid step on the hall's tick: when every raider of the wave now out is gone, the next
/// wave spawns, and the fall of the last wave's last raider ends the raid and costs the colony
/// one happiness. The raiders are saved by id on the colony record, so a raid survives a
/// relaunch; a raider in an unloaded chunk reads as gone, the same limit the roster's entity
/// lookup has.
fn raid_tick(host: &mut dyn ServerHost, level: LevelRef, hall: [i32; 3]) {
    let Some(colony) = COLONY
        .get_existing(host.attachments(), Holder::BlockEntity(hall))
        .ok()
        .flatten()
    else {
        return;
    };
    let Some(raid) = colony.raid() else {
        return;
    };
    for id in &raid.raiders {
        if raider_alive(host, id) {
            return;
        }
    }
    if colony.raid_on_last_wave() {
        update_colony(host, hall, Colony::finish_raid);
        return;
    }
    let wave = raid.wave + 1;
    let raiders = spawn_raid_wave(host, level, hall);
    if raiders.is_empty() {
        // No raider could appear (no room, or the chunks are gone): the raid ends rather than
        // retrying every tick. It costs nothing, because no wave was fought.
        update_colony(host, hall, Colony::abandon_raid);
        return;
    }
    update_colony(host, hall, |colony| colony.set_raid_wave(wave, raiders));
}

/// Whether the raider saved as `id` is still alive in the world: an entity that resolves and
/// reads a positive health. A killed or removed raider answers false.
fn raider_alive(host: &mut dyn ServerHost, id: &str) -> bool {
    let Some(uuid) = uuid_value(id) else {
        return false;
    };
    let Some(entity) = host.entity_by_uuid(mod_api::EntityUuid(uuid)) else {
        return false;
    };
    host.living(entity)
        .and_then(|living| living.health(&*host))
        .is_some_and(|health| health > 0.0)
}

/// Spawns one raid wave around `hall` in `level`, answering the raiders' saved ids.
fn spawn_raid_wave(host: &mut dyn ServerHost, level: LevelRef, hall: [i32; 3]) -> Vec<String> {
    let mut raiders = Vec::with_capacity(RAID_SPAWN_DIRECTIONS.len());
    for (dx, dz) in RAID_SPAWN_DIRECTIONS {
        let pos = [
            f64::from(hall[0] + dx * RAID_SPAWN_OFFSET) + 0.5,
            f64::from(hall[1]),
            f64::from(hall[2] + dz * RAID_SPAWN_OFFSET) + 0.5,
        ];
        let Some(entity) = level.spawn_mob(host, RAIDER, pos, SpawnReason::Event) else {
            continue;
        };
        if let Some(uuid) = entity.uuid(host) {
            raiders.push(uuid_text(uuid));
        }
    }
    raiders
}

/// A citizen ticked through its entity Part: resolve its colony by tag and step the job.
/// (The hall's tick uses `on_hall_tick`, which reads its own colony.)
pub(crate) fn on_citizen_tick(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(level) = entity.level(host) else {
        return;
    };
    let Some(tags) = entity.tags(host) else {
        return;
    };
    let Some(colony_id) = read_colony_tag(&tags) else {
        return;
    };
    let Some((hall, colony)) = hall_by_id(host, colony_id) else {
        return;
    };
    step_job(host, entity, level, hall, &colony);
}

/// One citizen's job step: the job's own delay, its building when it has one, its trade tool,
/// then the job.
fn step_job(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(uuid) = entity.uuid(host) else {
        return;
    };
    let id = uuid_text(uuid);
    let Some(citizen) = colony.citizen(&id) else {
        return;
    };
    let job = citizen.job;
    let Some(delay) = job.delay() else {
        return;
    };
    // A job that needs its building does not work without it (upstream's `AbstractJob` has a
    // building per job; every working job in this slice has its own hut block).
    if let Some(building) = job.building()
        && !has_building(host, colony, building)
    {
        return;
    }
    let Some(now) = level.game_time(host) else {
        return;
    };
    if !should_work(now, entity.id(), delay) {
        return;
    }
    // A job's rule needs its trade tool in the citizen's hand. Without it the worker asks the
    // colony for one — the request — and does not work; the tool is taken from the colony's
    // store at the level's end (`Pickup`), and the request is settled when it is in the hand.
    if let Some(tool) = job.tool() {
        let held = held_item(&*host, entity);
        if tool_missing(job, held.as_deref()) {
            // A tool the colony carries a recipe for is asked for as a crafting request
            // (`StandardRequests$AbstractCraftingRequest`), the rest as a plain tool request;
            // a worker whose own store search finds nothing asks for a delivery instead.
            ask_for(
                host,
                entity,
                level,
                hall,
                colony,
                crate::runtime::tool_request_kind(tool.item),
                tool.item,
            );
            return;
        }
    }
    // The work tick itself: one point of saturation, spent whether or not there is work to do
    // (`CitizenData.decreaseSaturationForAction`; this slice spends it on the work tick). The
    // colony's happiness moves with it: a fed tick recovers a point, the tick that starves the
    // citizen costs one (`CitizenHappinessHandler`'s hunger modifier). At zero the citizen
    // stops and asks the colony for food (`CitizenAI.shouldEat`, `StandardRequests$FoodRequest`)
    // instead of walking, harvesting, felling or digging.
    let Some(saturation) = work_tick(host, hall, &id) else {
        return;
    };
    if is_hungry(saturation) {
        let Some(food) = job.food() else {
            return;
        };
        ask_for(host, entity, level, hall, colony, Need::Food, food.item);
        return;
    }
    // The tool is in the hand and the citizen has eaten: a request it owed is settled.
    update_colony(host, hall, |colony| colony.settle(&id));
    match job {
        Job::Farmer => farmer_work(host, entity, level, hall, colony),
        Job::Lumberjack => lumberjack_work(host, entity, level, hall, colony),
        Job::Miner => miner_work(host, entity, level, hall, colony),
        Job::Guard => guard_work(host, entity, level, hall, colony),
        Job::Cook => cook_work(host, entity, level, hall, colony),
        Job::Sawmill => sawmill_work(host, entity, level, hall, colony),
        Job::Stonemason => stonemason_work(host, entity, level, hall, colony),
        Job::Builder => builder_work(host, entity, level, hall, colony),
        Job::Deliveryman => deliveryman_work(host, entity, level, hall, colony),
        Job::Unemployed => {}
    }
}

/// One work tick of `citizen` on the live record: spends a point of saturation and moves the
/// colony's happiness with it (a fed tick recovers a point, the starving tick costs one), then
/// answers the saturation after the step (`None` for a citizen the roster does not have). A
/// delta on the live value, so two citizens working on the same tick cannot lose each other's
/// spend.
fn work_tick(host: &mut dyn ServerHost, hall: [i32; 3], citizen: &str) -> Option<u8> {
    let mut after = None;
    update_colony(host, hall, |colony| {
        let before = colony.citizen(citizen).map(|citizen| citizen.saturation);
        after = colony.work_tick(citizen);
        after != before
    });
    after
}

/// Where a worker's store is looked for from: its own feet, except the courier's, whose store
/// is the colony's and is found from its hall (the pickup round finds the chest the same way).
/// A courier that walked away from the store still reaches it, as upstream's courier reaches the
/// warehouse.
fn store_origin(job: Job, at: [f64; 3], hall: [i32; 3]) -> [f64; 3] {
    if job == Job::Deliveryman {
        [
            f64::from(hall[0]) + 0.5,
            f64::from(hall[1]),
            f64::from(hall[2]) + 0.5,
        ]
    } else {
        at
    }
}

/// Asks the colony for `item` on the citizen's behalf: records the request and queues the
/// level-end pickup that takes it from the colony's chest. A worker whose own store search
/// finds no chest records a **delivery** instead: the colony's courier carries the item to it.
fn ask_for(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
    base: Need,
    item: &str,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some(uuid) = entity.uuid(host) else {
        return;
    };
    let id = uuid_text(uuid);
    let Some(citizen) = colony.citizen(&id) else {
        return;
    };
    let job = citizen.job;
    let name = citizen.name.clone();
    let chest = colony_chest(host, level, store_origin(job, at, hall), colony);
    let need = crate::runtime::worker_request_kind(job, base, chest.is_some());
    update_colony(host, hall, |colony| {
        colony.request(Request {
            citizen: id,
            name,
            job,
            need,
            item: item.to_owned(),
        })
    });
    if need == Need::Delivery {
        // The courier carries it: the deliveryman's own work tick resolves the row.
        return;
    }
    ask_for_need(Pickup {
        dimension: host.dimension().to_owned(),
        hall,
        citizen: uuid,
        item: item.to_owned(),
        chest,
        warehouse: None,
        eat: base == Need::Food,
        misses: 0,
    });
}

/// The item id in an entity's main hand, or `None` for an empty hand (or an unreadable entity).
fn held_item(host: &dyn Host, entity: EntityRef) -> Option<String> {
    let living = host.living(entity)?;
    let stack = living.hand_item(host, Hand::Main)?;
    Some(stack.item().id(host))
}

/// The item id in a roster citizen's main hand, resolved through its entity uuid.
fn citizen_hand(host: &mut dyn ServerHost, citizen: &str) -> Option<String> {
    let uuid = uuid_value(citizen)?;
    let entity = host.entity_by_uuid(mod_api::EntityUuid(uuid))?;
    held_item(host, entity)
}

/// A roster citizen's saved saturation at `hall`, read from the live colony record.
fn citizen_saturation(host: &mut dyn ServerHost, hall: [i32; 3], citizen: &str) -> Option<u8> {
    COLONY
        .get_existing(host.attachments(), Holder::BlockEntity(hall))
        .ok()
        .flatten()
        .and_then(|colony| colony.citizen(citizen).map(|citizen| citizen.saturation))
}

// ---------------------------------------------------------------------------
// Tool pickups: a requested tool is taken from the colony's store at the level's end
// ---------------------------------------------------------------------------

/// What a worker asked its colony for: a trade tool (put in the citizen's main hand) or a meal
/// (eaten), taken from the colony's store at that level's `level_tick_post`. A block-entity write
/// made inside a tick is overwritten by that entity's own write-back (the same rule the
/// deliveries follow), so the chest is touched here and not in the job tick.
struct Pickup {
    dimension: String,
    /// The colony's town hall, so the request the pickup settles is written to the right record.
    hall: [i32; 3],
    /// The citizen, as its entity uuid.
    citizen: u128,
    /// Whether the item is a meal the citizen eats (its job's food) rather than a tool it holds.
    eat: bool,
    /// The item the job or the hunger needs.
    item: String,
    /// The colony's store, when one stands inside the colony near the worker.
    chest: Option<[i32; 3]>,
    /// The Warehouse, when one stands inside the colony: the courier's second source, tried
    /// after the chest (`delivery_stores`).
    warehouse: Option<[i32; 3]>,
    /// Level ticks that did not match this pickup's dimension.
    misses: u32,
}

static PICKUPS: Mutex<Vec<Pickup>> = Mutex::new(Vec::new());

fn ask_for_need(pickup: Pickup) {
    PICKUPS
        .lock()
        .expect("the pickup queue is never poisoned by a panic-free push")
        .push(pickup);
}

/// Gives each waiting worker the tool its colony holds, and settles the request it made.
fn flush_pickups(host: &mut dyn ServerHost, level: LevelRef, dimension: Option<&str>) {
    let mut queue = PICKUPS
        .lock()
        .expect("the pickup queue is never poisoned by a panic-free push");
    let mut due = Vec::new();
    let mut waiting = Vec::new();
    for mut item in std::mem::take(&mut *queue) {
        if dimension == Some(item.dimension.as_str()) {
            due.push(item);
        } else {
            item.misses += 1;
            if item.misses < PENDING_MISSES {
                waiting.push(item);
            }
        }
    }
    *queue = waiting;
    drop(queue);
    for item in due {
        let Some(entity) = host.entity_by_uuid(mod_api::EntityUuid(item.citizen)) else {
            continue;
        };
        let id = uuid_text(item.citizen);
        if item.eat {
            // A meal: taken from the colony's store and eaten, so the citizen is full again and
            // the request it made is settled. Only a citizen that is still hungry eats one.
            if !citizen_saturation(host, item.hall, &id).is_some_and(is_hungry) {
                update_colony(host, item.hall, |colony| colony.settle(&id));
                continue;
            }
            if take_from_stores(host, level, item.chest, item.warehouse, &item.item).is_none() {
                // The colony has no food yet: the request stays open.
                continue;
            }
            update_colony(host, item.hall, |colony| colony.deliver_meal(&id));
            continue;
        }
        if held_item(&*host, entity).as_deref() == Some(item.item.as_str()) {
            update_colony(host, item.hall, |colony| colony.settle(&id));
            continue;
        }
        let Some(living) = host.living(entity) else {
            continue;
        };
        let Some(key) = item_key(host, &item.item) else {
            continue;
        };
        let source = take_from_stores(host, level, item.chest, item.warehouse, &item.item);
        let Some(source) = source else {
            // The colony has no such tool (yet): the request stays open.
            continue;
        };
        let stack = ItemStack::of(key);
        if living
            .set_hand_item(host, Hand::Main, Some(stack.clone()))
            .unwrap_or(false)
        {
            update_colony(host, item.hall, |colony| colony.settle(&id));
            continue;
        }
        // The hand could not be written: the tool goes back to the store it came from, and to
        // the ground if that store cannot take it, so a failed write never loses the item.
        let leftover = insert_drops(host, level, Some(source), std::slice::from_ref(&stack));
        if let Some(at) = entity.position(host) {
            let feet = [
                at[0].floor() as i32,
                at[1].floor() as i32,
                at[2].floor() as i32,
            ];
            for stack in leftover {
                let _ = level.pop_resource(host, feet, stack);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Courier takes: a requested dropped item is carried into the colony's chest
// ---------------------------------------------------------------------------

/// One item the courier takes at the level's end: the colony hall it belongs to, the item
/// entity's saved id and its dimension.
struct CourierTake {
    dimension: String,
    hall: [i32; 3],
    id: String,
    /// Level ticks that did not match this take's dimension.
    misses: u32,
}

static COURIER_TAKES: Mutex<Vec<CourierTake>> = Mutex::new(Vec::new());

fn ask_take(dimension: String, hall: [i32; 3], id: String) {
    COURIER_TAKES
        .lock()
        .expect("the courier queue is never poisoned by a panic-free push")
        .push(CourierTake {
            dimension,
            hall,
            id,
            misses: 0,
        });
}

/// Applies this level's courier takes: the dropped stack goes into the colony's chest and the
/// item entity is removed. What the chest cannot hold stays on the entity, so its request stays
/// open and no item is lost or duplicated.
fn flush_courier_takes(host: &mut dyn ServerHost, level: LevelRef, dimension: Option<&str>) {
    let mut queue = COURIER_TAKES
        .lock()
        .expect("the courier queue is never poisoned by a panic-free push");
    let mut due = Vec::new();
    let mut waiting = Vec::new();
    for mut item in std::mem::take(&mut *queue) {
        if dimension == Some(item.dimension.as_str()) {
            due.push(item);
        } else {
            item.misses += 1;
            if item.misses < PENDING_MISSES {
                waiting.push(item);
            }
        }
    }
    *queue = waiting;
    drop(queue);
    for item in due {
        let Some(uuid) = uuid_value(&item.id) else {
            continue;
        };
        let Some(entity) = host.entity_by_uuid(mod_api::EntityUuid(uuid)) else {
            continue;
        };
        let Some(dropped) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = dropped.stack(&*host) else {
            continue;
        };
        let Some(colony) = COLONY
            .get_existing(host.attachments(), Holder::BlockEntity(item.hall))
            .ok()
            .flatten()
        else {
            continue;
        };
        let at = [
            f64::from(item.hall[0]) + 0.5,
            f64::from(item.hall[1]),
            f64::from(item.hall[2]) + 0.5,
        ];
        let chest = colony_chest(host, level, at, &colony);
        let leftover = insert_drops(host, level, chest, std::slice::from_ref(&stack));
        if let Some(left) = leftover.into_iter().next() {
            // A partial (or refused) deposit: the entity keeps what the chest did not take.
            let _ = dropped.set_stack(host, left);
            continue;
        }
        if entity.discard(host) {
            update_colony(host, item.hall, |colony| colony.settle(&item.id));
        } else {
            // The entity could not be removed: the chest's share goes back to it, so the item
            // is never in two places at once.
            let item_id = stack.item().id(&*host);
            let _ = take_items(host, level, chest, &item_id, stack.count());
        }
    }
}

/// Takes up to `count` of `item` out of the chest: how many the colony's storage gave back.
fn take_items(
    host: &mut dyn ServerHost,
    level: LevelRef,
    chest: Option<[i32; 3]>,
    item: &str,
    count: u32,
) -> u32 {
    let Some(chest) = chest else {
        return 0;
    };
    let Some(key) = item_key(host, item) else {
        return 0;
    };
    let resource = ItemResource::of(&ItemStack::of(key));
    host.transaction(|host, tx| {
        let Some(storage) = level.capability(host, &mod_api::STORAGE, chest, None) else {
            return Ok::<u32, ()>(0);
        };
        Ok(u32::try_from(storage.extract(host, tx, &resource, u64::from(count))).unwrap_or(0))
    })
    .unwrap_or(0)
}

/// Applies `change` to the colony as it stands *now* at `hall`, then writes it back when `change`
/// says it altered the record. A worker's counter is a delta on the live record, so two citizens
/// that work on the same tick cannot lose each other's increment (HANDOVER §9d: a write is
/// applied as a delta, not from a stale copy).
fn update_colony(
    host: &mut dyn ServerHost,
    hall: [i32; 3],
    change: impl FnOnce(&mut Colony) -> bool,
) {
    let Some(mut colony) = COLONY
        .get_existing(host.attachments(), Holder::BlockEntity(hall))
        .ok()
        .flatten()
    else {
        return;
    };
    if change(&mut colony) {
        write_colony(host, hall, &colony);
    }
}

/// A counter bump: always a change, so the record is always written back.
fn bump_colony(host: &mut dyn ServerHost, hall: [i32; 3], change: impl FnOnce(&mut Colony)) {
    update_colony(host, hall, |colony| {
        change(colony);
        true
    });
}

/// The farmer's work tick: walk to the nearest mature crop, harvest it and leave it replanted.
fn farmer_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some(crop) = nearest_mature_crop(host, level, at, colony) else {
        return;
    };
    match farmer_step(at, Some(crop), FARMER_REACH) {
        Some(Step::Walk(to)) => {
            // A `NoAI` citizen is moved by its job: one stride, the height it stands at.
            entity.teleport_to(host, to, None);
        }
        Some(Step::Harvest(at_crop)) => {
            let pos = [at_crop.x, at_crop.y, at_crop.z];
            if host.set_block_property(pos, "age", WHEAT_REPLANT_AGE) {
                bump_colony(host, hall, Colony::harvest);
            }
        }
        None
        | Some(Step::Fell(_))
        | Some(Step::Attack(_))
        | Some(Step::Build(_))
        | Some(Step::Deliver(_)) => {}
    }
}

/// The lumberjack's work tick: find the tree nearest to it inside the colony, walk to it and
/// fell one log — the highest one first. The last log puts a sapling back on the stump's soil
/// when the colony's chest holds one (upstream's lumberjack replants from its own inventory).
fn lumberjack_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let Some(tree) = nearest_tree(host, level, at, colony) else {
        return;
    };
    if tree.is_empty() {
        return;
    }
    match lumberjack_step(at, Some(&tree), LUMBERJACK_REACH) {
        Some(Step::Walk(to)) => {
            entity.teleport_to(host, to, None);
        }
        Some(Step::Fell(log)) => {
            let pos = [log.x, log.y, log.z];
            let Ok(drops) = level.destroy_block(host, pos, true, None, true) else {
                return;
            };
            let Some(drops) = drops else {
                return;
            };
            bump_colony(host, hall, |colony| colony.count_felled(1));
            // The last log is the stump: its soil gets the tree's sapling back, if there is one.
            let replant = if tree.len() == 1 {
                tree.stump()
                    .zip(sapling_for(&tree.log))
                    .map(|(stump, sapling)| ([stump.x, stump.y, stump.z], sapling))
            } else {
                None
            };
            let chest = colony_chest(host, level, at, colony);
            deliver(Delivery {
                dimension: host.dimension().to_owned(),
                chest,
                at: [
                    at[0].floor() as i32,
                    at[1].floor() as i32,
                    at[2].floor() as i32,
                ],
                items: drops,
                replant,
                misses: 0,
            });
        }
        _ => {}
    }
}

/// The miner's work tick: break the first block under the shaft it stands over, one per tick,
/// and deliver the drops. It stops at bedrock, at water or lava, at the world floor and outside
/// the colony (`runtime::miner_next`).
fn miner_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let stand = Pos::new(
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    );
    let floor = level.height(host).map_or(i32::MIN, |(min, _)| min);
    match miner_next(stand, colony, floor, |pos| {
        level
            .block(host, [pos.x, pos.y, pos.z])
            .map(|block| block.id(host))
    }) {
        crate::runtime::Mining::Next(block) => {
            let pos = [block.x, block.y, block.z];
            let Ok(drops) = level.destroy_block(host, pos, true, None, true) else {
                return;
            };
            let Some(drops) = drops else {
                return;
            };
            bump_colony(host, hall, |colony| colony.count_dug(1));
            let chest = colony_chest(host, level, at, colony);
            deliver(Delivery {
                dimension: host.dimension().to_owned(),
                chest,
                at: [
                    at[0].floor() as i32,
                    at[1].floor() as i32,
                    at[2].floor() as i32,
                ],
                items: drops,
                replant: None,
                misses: 0,
            });
        }
        crate::runtime::Mining::Stop(_) => {}
    }
}

/// The guard's work tick: the nearest hostile mob inside the colony is walked to and struck with
/// the sword the guard holds, and a kill is counted on the colony's record.
fn guard_work(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    level: LevelRef,
    hall: [i32; 3],
    colony: &Colony,
) {
    let Some(at) = entity.position(host) else {
        return;
    };
    let mobs = nearby_mobs(&*host, level, at);
    let sightings: Vec<MobSighting> = mobs
        .iter()
        .map(|(pos, _, hostile)| MobSighting {
            pos: *pos,
            hostile: *hostile,
        })
        .collect();
    let target = guard_target(at, &sightings, colony);
    match guard_step(at, target, GUARD_REACH) {
        Some(Step::Walk(to)) => {
            entity.teleport_to(host, to, None);
        }
        Some(Step::Attack(pos)) => {
            let Some((_, mob, _)) = mobs.iter().find(|(mob_pos, _, _)| *mob_pos == pos) else {
                return;
            };
            // The engine's own hurt path (`Entity.hurtServer`): the damage type, the
            // attacker, armor, the cooldown and every hurt hook kept.
            let taken = mob.hurt(
                host,
                "minecraft:mob_attack",
                GUARD_DAMAGE,
                Some(entity),
                Some(entity),
            );
            let handle = host.living(*mob);
            let after = handle.and_then(|living| living.health(&*host));
            // A stale handle after a taken hit is the removal a death leaves, so it counts
            // too: the counter must not miss the killing blow.
            if taken == Some(true) && after.is_none_or(|health| health <= 0.0) {
                bump_colony(host, hall, |colony| colony.count_killed(1));
            }
        }
        _ => {}
    }
}

/// The mobs around `at`, with their block positions and whether their type is hostile: the pin's
/// own category (`MobCategory::Monster`), read inside the guard's box.
fn nearby_mobs(host: &dyn Host, level: LevelRef, at: [f64; 3]) -> Vec<(Pos, EntityRef, bool)> {
    let range = f64::from(GUARD_SEARCH);
    let height = f64::from(GUARD_HEIGHT);
    let min = [at[0] - range, at[1] - height, at[2] - range];
    let max = [at[0] + range, at[1] + height, at[2] + range];
    let Some(entities) = level.entities_in(host, min, max) else {
        return Vec::new();
    };
    entities
        .into_iter()
        .filter_map(|entity| {
            let pos = entity.block_position(host)?;
            let hostile = entity.classification(host) == Some(MobCategory::Monster);
            Some((Pos::new(pos[0], pos[1], pos[2]), entity, hostile))
        })
        .collect()
}

/// The tree nearest to `at` inside the colony: the log, its whole connected cluster.
fn nearest_tree(
    host: &dyn Host,
    level: LevelRef,
    at: [f64; 3],
    colony: &Colony,
) -> Option<crate::runtime::Tree> {
    let centre = Pos::new(
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    );
    let mut best: Option<(f64, Pos, String)> = None;
    for dx in -LUMBERJACK_SEARCH..=LUMBERJACK_SEARCH {
        for dz in -LUMBERJACK_SEARCH..=LUMBERJACK_SEARCH {
            for dy in -LOG_SCAN_HEIGHT..=LOG_SCAN_HEIGHT {
                let pos = Pos::new(centre.x + dx, centre.y + dy, centre.z + dz);
                if !colony.contains(pos) {
                    continue;
                }
                let Some(id) = level
                    .block(host, [pos.x, pos.y, pos.z])
                    .map(|block| block.id(host))
                else {
                    continue;
                };
                if !is_log(&id) {
                    continue;
                }
                let distance = horizontal_distance(centre, pos);
                if best.as_ref().is_none_or(|(near, _, _)| distance < *near) {
                    best = Some((distance, pos, id));
                }
            }
        }
    }
    let (_, seed, log) = best?;
    Some(tree_at(seed, &log, |pos| {
        level
            .block(host, [pos.x, pos.y, pos.z])
            .map(|block| block.id(host))
    }))
}

/// The colony's nearest mature wheat around `at`, all of it inside the colony.
fn nearest_mature_crop(
    host: &dyn Host,
    level: LevelRef,
    at: [f64; 3],
    colony: &Colony,
) -> Option<Pos> {
    let centre = Pos::new(
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    );
    let wheat: Option<BlockKey> = host.block_key(WHEAT);
    let mut best: Option<(f64, Pos)> = None;
    for dx in -CROP_RANGE..=CROP_RANGE {
        for dz in -CROP_RANGE..=CROP_RANGE {
            for dy in -CROP_HEIGHT..=CROP_HEIGHT {
                let pos = Pos::new(centre.x + dx, centre.y + dy, centre.z + dz);
                if !colony.contains(pos) {
                    continue;
                }
                let block = [pos.x, pos.y, pos.z];
                if level.block(host, block) != wheat {
                    continue;
                }
                if level.block_property(host, block, "age").as_deref() != Some(WHEAT_MAX_AGE) {
                    continue;
                }
                let distance = horizontal_distance(centre, pos);
                if best.as_ref().is_none_or(|(near, _)| distance < *near) {
                    best = Some((distance, pos));
                }
            }
        }
    }
    best.map(|(_, pos)| pos)
}

// ---------------------------------------------------------------------------
// The scythe: the farmer's tool, used by a player
// ---------------------------------------------------------------------------

/// The scythe as an `ItemPart`: its own use harvests the mature crop it points at and wears the
/// tool. The wear is one `hurt_and_break`, so it travels the game's existing `damage_item`
/// dispatch; the part adds no wear policy of its own (the scythe is a plain damageable item).
pub(crate) struct ScytheHarvest;

#[mod_api::horizon_part]
impl mod_api::ItemPart for ScytheHarvest {
    /// A player's right click with the scythe: the first block along the view ray is read, a
    /// mature crop is left replanted, and the scythe loses one point. The client predicts
    /// nothing (the cut is a world write); `SuccessServer` swings on the server.
    fn use_item(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseItemEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        use crate::runtime::{SCYTHE_REACH, ray_target, scythe_cut};

        let mod_api::HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        let entity = player.entity();
        let eye = entity.eye_position(host)?;
        let view = entity.view_vector(host)?;
        let level = entity.level(host)?;
        let target = ray_target(eye, view, SCYTHE_REACH, |pos| {
            let at = [pos.x, pos.y, pos.z];
            level
                .block(host, at)
                .is_some_and(|block| block.id(host) != AIR)
        })?;
        let pos = [target.x, target.y, target.z];
        let age = level.block_property(host, pos, "age");
        let block = level.block(host, pos)?;
        let cut = scythe_cut(&block.id(host), age.as_deref())?;
        if !host.set_block_property(pos, "age", cut.replant) {
            return None;
        }
        let slot = match event.hand {
            Hand::Main => mod_api::EquipmentSlot::MainHand,
            Hand::Off => mod_api::EquipmentSlot::OffHand,
        };
        if let Some(living) = host.living(entity) {
            let _ = living.hurt_and_break(host, slot, cut.wear);
        }
        Some(mod_api::InteractionResult::SuccessServer)
    }
}

// ---------------------------------------------------------------------------
// `/minecolonies colony|citizen|job`
// ---------------------------------------------------------------------------

/// The commands (`register_commands`). `citizens` is the mod's own spelling (`EntryPoint.java:70`),
/// kept beside the slice's `citizen`; `mc` is the mod's alias.
pub(crate) fn on_register_commands(event: &mut RegisterCommandsEvent<'_>) {
    for root in ["minecolonies", "mc"] {
        event
            .commands
            .push(Command::new(&format!("{root} colony info")));
        event
            .commands
            .push(Command::new(&format!("{root} colony rename <name:text>")));
        event.commands.push(Command::new(&format!(
            "{root} colony radius <chunks:integer>"
        )));
        event
            .commands
            .push(Command::new(&format!("{root} colony raid")));
        event
            .commands
            .push(Command::new(&format!("{root} requests")));
        event
            .commands
            .push(Command::new(&format!("{root} requests open")));
        event.commands.push(Command::new(&format!(
            "{root} building upgrade <hut:word> [level:integer]"
        )));
        for citizen in ["citizen", "citizens"] {
            event
                .commands
                .push(Command::new(&format!("{root} {citizen} hire [name:text]")));
            event
                .commands
                .push(Command::new(&format!("{root} {citizen} list")));
            event.commands.push(Command::new(&format!(
                "{root} {citizen} open <citizen:word>"
            )));
            event.commands.push(Command::new(&format!(
                "{root} job assign <citizen:word> <job:word>"
            )));
            event
                .commands
                .push(Command::new(&format!("{root} job info <citizen:word>")));
        }
    }
}

fn usage() -> String {
    "usage: /minecolonies colony info|rename <name>|radius <chunks>|raid · citizen hire [name]|list|open <name> · job assign <citizen> <job>|info <citizen> · building upgrade <hut> [level] · requests [open]"
        .to_owned()
}

/// Runs a parsed `/minecolonies …` usage.
pub(crate) fn on_run_mod_command(
    host: &mut dyn ServerHost,
    event: &mut RunModCommandEvent<'_>,
) -> Flow {
    let literals: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    let Some(root) = literals.first().copied() else {
        return Flow::Continue;
    };
    if root != "minecolonies" && root != "mc" {
        return Flow::Continue;
    }
    let player = match event.source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => host.players().acting_player(),
    };
    let Some(player) = player else {
        feedback(host, "This command needs a player.".to_owned());
        return Flow::Cancel;
    };
    match literals.get(1).copied() {
        Some("colony") => match literals.get(2).copied() {
            Some("rename") => rename(host, player, event),
            Some("radius") => radius(host, player, event),
            Some("raid") => raid(host, player, event),
            _ => info(host, player),
        },
        Some("citizen" | "citizens") => match literals.get(2).copied() {
            Some("hire") => hire(host, player, event),
            Some("open") => open_citizen_requests(host, player, event),
            _ => list(host, player),
        },
        Some("job") => match literals.get(2).copied() {
            Some("assign") => assign(host, player, event),
            Some("info") => info_of(host, player, event),
            _ => feedback(host, usage()),
        },
        Some("building") => match literals.get(2).copied() {
            Some("upgrade") => upgrade(host, player, event),
            _ => feedback(host, usage()),
        },
        Some("requests") => match literals.get(2).copied() {
            Some("open") => open_requests_menu(host, player),
            _ => open_requests(host, player),
        },
        _ => feedback(host, usage()),
    }
    Flow::Cancel
}

/// The `text` argument of a usage, trimmed; an absent one is `None`.
fn text_argument(event: &RunModCommandEvent<'_>, name: &str) -> Option<String> {
    match event.command.argument(name)? {
        CommandArgumentValue::String(value) => {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        _ => None,
    }
}

/// The `word` argument of a usage.
fn word_argument(event: &RunModCommandEvent<'_>, name: &str) -> Option<String> {
    match event.command.argument(name)? {
        CommandArgumentValue::String(value) => Some(value.clone()),
        _ => None,
    }
}

fn feedback(host: &mut dyn ServerHost, line: String) {
    let _ = host.commands().feedback(Text::literal(line));
}

fn no_colony(host: &mut dyn ServerHost) {
    feedback(
        host,
        "You have no colony: place a town hall to found one.".to_owned(),
    );
}

fn info(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((_, colony)) = player_colony(host, player) else {
        no_colony(host);
        return;
    };
    feedback(host, colony_summary(&colony));
}

/// `/minecolonies colony raid`: the owner starts a raid on the colony. Its first wave spawns at
/// once; the hall's tick brings the next wave when a wave falls, and the last wave's fall ends
/// the raid and costs the colony one happiness (upstream's raiders damage a colony's morale).
fn raid(host: &mut dyn ServerHost, player: PlayerRef, event: &RunModCommandEvent<'_>) {
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        feedback(host, OWNER_ONLY.to_owned());
        return;
    };
    if colony.raid().is_some() {
        feedback(
            host,
            format!(
                "A raid is already running: {}. Defeat it first.",
                colony.raid_line()
            ),
        );
        return;
    }
    // The command's own execution dimension (`execute in` applies to it), not the level that
    // happens to be in place, as the hire command reads it.
    let dimension = event
        .command
        .dimension
        .id(host)
        .unwrap_or_else(|| host.dimension().to_owned());
    let Some(level) = host.level(&dimension) else {
        feedback(host, "The raiders could not be spawned.".to_owned());
        return;
    };
    let raiders = spawn_raid_wave(host, level, hall);
    if raiders.is_empty() {
        feedback(
            host,
            "The raiders could not be spawned: load the chunks around the town hall.".to_owned(),
        );
        return;
    }
    colony.start_raid(raiders);
    write_colony(host, hall, &colony);
    feedback(
        host,
        format!(
            "Raid started for {}: {}, {} raiders.",
            colony.name,
            colony.raid_line(),
            RAID_WAVE_SIZE
        ),
    );
}

fn rename(host: &mut dyn ServerHost, player: PlayerRef, event: &RunModCommandEvent<'_>) {
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        feedback(host, OWNER_ONLY.to_owned());
        return;
    };
    let Some(name) = text_argument(event, "name") else {
        feedback(host, usage());
        return;
    };
    match crate::runtime::validate_name(&name) {
        Ok(name) => {
            colony.name = name;
            write_colony(host, hall, &colony);
            feedback(host, colony_summary(&colony));
        }
        Err(refusal) => feedback(host, format!("{refusal}.")),
    }
}

fn radius(host: &mut dyn ServerHost, player: PlayerRef, event: &RunModCommandEvent<'_>) {
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        feedback(host, OWNER_ONLY.to_owned());
        return;
    };
    let Some(CommandArgumentValue::Integer(chunks)) = event.command.argument("chunks") else {
        feedback(
            host,
            "usage: /minecolonies colony radius <chunks>".to_owned(),
        );
        return;
    };
    colony.size_chunks = clamp_size(*chunks);
    write_colony(host, hall, &colony);
    feedback(
        host,
        format!(
            "Colony {} now claims {} blocks ({} chunks, max {}).",
            colony.name,
            colony.radius(),
            colony.size_chunks,
            MAX_COLONY_SIZE_CHUNKS
        ),
    );
}

/// `/minecolonies building upgrade <hut> [level]`: the builder's stand-in (the builder job itself
/// is not ported). Every standing hut of that building in the colony is raised one level, or set
/// to the given level, the marker saves it, and the colony's claim is re-derived from the new
/// level's radius (`AbstractBuilding.getClaimRadius`).
fn upgrade(host: &mut dyn ServerHost, player: PlayerRef, event: &RunModCommandEvent<'_>) {
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        feedback(host, OWNER_ONLY.to_owned());
        return;
    };
    let Some(word) = word_argument(event, "hut") else {
        feedback(host, usage());
        return;
    };
    let Some(building) = hut_for(&word) else {
        feedback(
            host,
            format!("Unknown building '{word}': try farmer or sawmill."),
        );
        return;
    };
    let label = job_of_building(building)
        .and_then(Job::building_label)
        .unwrap_or(building);
    let huts = colony_huts(host, &colony, building);
    if huts.is_empty() {
        feedback(
            host,
            format!("No {label} stands in the colony: place one first."),
        );
        return;
    }
    let requested = match event.command.argument("level") {
        Some(CommandArgumentValue::Integer(level)) => Some(*level),
        _ => None,
    };
    let mut levels = Vec::with_capacity(huts.len());
    for (pos, current) in huts {
        let level = requested.map_or_else(
            || upgraded_level(current.level),
            |level| level.clamp(1, MAX_BUILDING_LEVEL),
        );
        let marker = HutMarker {
            building: building.to_owned(),
            level,
            progress: 0,
        };
        let _ = HUT.set(host.attachments(), Holder::BlockEntity(pos), marker);
        levels.push((pos, level));
    }
    let level = levels.iter().map(|(_, level)| *level).max().unwrap_or(1);
    let range = claim_range_at(building, level);
    let before = colony.size_chunks;
    for (pos, level) in &levels {
        colony.size_chunks = claimed_size(
            colony.size_chunks,
            colony.center,
            Pos::new(pos[0], pos[1], pos[2]),
            claim_range_at(building, *level),
        );
    }
    write_colony(host, hall, &colony);
    if colony.size_chunks != before {
        let _ = player.tell(host, Text::literal(size_change_line(range, label)));
    }
    feedback(
        host,
        format!(
            "{label} is now level {level} (claim range {range}): the colony claims {} blocks ({} chunks, max {}).",
            radius_blocks(colony.size_chunks),
            colony.size_chunks,
            MAX_COLONY_SIZE_CHUNKS
        ),
    );
}

fn list(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((_, colony)) = player_colony(host, player) else {
        no_colony(host);
        return;
    };
    let mut line = format!(
        "Colony {}: {} citizens.",
        colony.name,
        colony.citizens.len()
    );
    for (index, citizen) in colony.citizens.iter().enumerate() {
        let need = colony
            .open_request(&citizen.id)
            .map(|request| format!(", needs {}", request.item))
            .unwrap_or_default();
        line.push_str(&format!(
            "\n{}. {} — {}{need}",
            index + 1,
            citizen.name,
            citizen.job.label()
        ));
    }
    feedback(host, line);
}

fn hire(host: &mut dyn ServerHost, player: PlayerRef, event: &RunModCommandEvent<'_>) {
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        feedback(host, OWNER_ONLY.to_owned());
        return;
    };
    // A hire spawns a persistent mob and saves a roster row: the cap is what bounds
    // both, and it is checked before a mob exists.
    if let Some(refusal) = hire_refusal(&colony) {
        feedback(host, format!("{refusal}."));
        return;
    }
    let name = text_argument(event, "name")
        .unwrap_or_else(|| NAMES[colony.citizens.len() % NAMES.len()].to_owned());
    let spawn = spawn_point(hall, colony.citizens.len());
    // The command's own execution dimension (`execute in` applies to it), not the level that
    // happens to be in place.
    let dimension = event
        .command
        .dimension
        .id(host)
        .unwrap_or_else(|| host.dimension().to_owned());
    let Some(level) = host.level(&dimension) else {
        feedback(host, "The citizen could not be registered.".to_owned());
        return;
    };
    // The content type when the game knows it; the villager it copies otherwise, so a missing
    // content half is visible in the harness (the entity's kind is asserted) rather than silent.
    let mut spawned = None;
    for kind in [CITIZEN, VANILLA_VILLAGER] {
        spawned = level.spawn_mob(host, kind, spawn, SUMMONED);
        if spawned.is_some() {
            break;
        }
    }
    let Some(entity) = spawned else {
        feedback(
            host,
            format!("No room for a citizen at {spawn:?}: load the chunks around the town hall."),
        );
        return;
    };
    let _ = entity.set_custom_name(host, Some(Text::literal(name.clone())));
    // `NoAI`: a citizen is stepped by its job, not by the mob's own AI (the retired bundle's
    // `NativeSpawn { no_ai: true }`).
    MobRef::new(entity).set_no_ai(host, true);
    let Some(uuid) = entity.uuid(host) else {
        feedback(host, "The citizen could not be registered.".to_owned());
        return;
    };
    entity.add_tag(host, &colony_tag(colony.id));
    colony.hire(Citizen {
        id: uuid_text(uuid),
        name: name.clone(),
        job: Job::Unemployed,
        saturation: crate::runtime::MAX_SATURATION,
    });
    write_colony(host, hall, &colony);
    feedback(
        host,
        format!(
            "{name} joined {} ({} citizens). Give them a job: /minecolonies job assign {name} farmer|lumberjack|miner|guard|cook|sawmill|stonemason|builder|deliveryman.",
            colony.name,
            colony.citizens.len()
        ),
    );
}

fn info_of(host: &mut dyn ServerHost, player: PlayerRef, event: &RunModCommandEvent<'_>) {
    let Some((_, colony)) = player_colony(host, player) else {
        no_colony(host);
        return;
    };
    let Some(who) = word_argument(event, "citizen") else {
        feedback(host, usage());
        return;
    };
    let Some(index) = citizen_index(&colony, &who) else {
        feedback(host, format!("{} has no citizen {who}.", colony.name));
        return;
    };
    let citizen = &colony.citizens[index];
    let building = citizen
        .job
        .building()
        .is_some_and(|building| has_building(host, &colony, building));
    let level = citizen
        .job
        .building()
        .and_then(|building| building_level(host, &colony, building));
    let held = citizen_hand(host, &citizen.id);
    // The builder's ring: its readout is the target hut's progress and level (the nearest
    // standing hut, the one its rule raises). A builder with no standing hut reads an empty
    // ring at level 1.
    let ring = if citizen.job == Job::Builder {
        citizen_position(host, &citizen.id)
            .and_then(|at| nearest_hut(&*host, &colony, at))
            .map_or((0, 1), |(_, marker)| (marker.progress, marker.level))
    } else {
        (0, 0)
    };
    let ring_suffix = if citizen.job == Job::Builder {
        format!(", {}", builder_status(ring.0, ring.1))
    } else {
        String::new()
    };
    feedback(
        host,
        format!(
            "{}: job {}, colony {} ({} crops harvested), {} logs felled, {} blocks mined, {} mobs killed, {}, {}, {}, {}{}{}, {}.",
            citizen.name,
            citizen.job.label(),
            colony.name,
            colony.harvested,
            colony.felled,
            colony.dug,
            colony.killed,
            saturation_status(citizen.saturation),
            meals_status(colony.meals),
            crafted_status(colony.crafted),
            crate::runtime::building_status(citizen.job, building),
            level_suffix(level),
            ring_suffix,
            hand_status(citizen.job, held.as_deref())
        ),
    );
}

/// The position of a roster citizen's entity, if it stands in the world.
fn citizen_position(host: &mut dyn ServerHost, citizen: &str) -> Option<[f64; 3]> {
    let uuid = uuid_value(citizen)?;
    let entity = host.entity_by_uuid(mod_api::EntityUuid(uuid))?;
    entity.position(host)
}

/// `/minecolonies requests`: the colony's open tool requests. The saved list is the record, and
/// it is brought in line with what the citizens hold right now before it is printed, so a row
/// whose tool arrived (or whose citizen lost its job or building) cannot survive a read.
fn open_requests(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((hall, mut colony)) = player_colony(host, player) else {
        no_colony(host);
        return;
    };
    if let Some(level) = player.entity().level(host)
        && reconcile_requests(host, level, &mut colony)
    {
        write_colony(host, hall, &colony);
    }
    feedback(host, requests_line(&colony.requests));
}

/// The request rule over the live colony: a citizen whose job has its building but not its tool
/// has an open **tool** request; a citizen that holds its tool but has no saturation has an open
/// **food** request; one that has both — or no working job — has none. A need the citizen's own
/// store search cannot serve is a **delivery** instead (the deliveryman carries it). Answers
/// whether the record changed.
fn reconcile_requests(host: &mut dyn ServerHost, level: LevelRef, colony: &mut Colony) -> bool {
    let roster: Vec<(String, String, Job, u8)> = colony
        .citizens
        .iter()
        .map(|citizen| {
            (
                citizen.id.clone(),
                citizen.name.clone(),
                citizen.job,
                citizen.saturation,
            )
        })
        .collect();
    let mut changed = false;
    for (id, name, job, saturation) in roster {
        let working = job
            .building()
            .is_none_or(|building| has_building(host, colony, building));
        if !working {
            changed |= colony.settle(&id);
            continue;
        }
        // The store the citizen can reach right now: the same search its own work tick runs
        // (the courier searches the colony's store from its hall). None means the colony must
        // deliver the item (the deliveryman's row).
        let hall = [colony.center.x, colony.center.y, colony.center.z];
        let reachable = match citizen_position(host, &id) {
            Some(at) => colony_chest(host, level, store_origin(job, at, hall), colony).is_some(),
            None => false,
        };
        match job.tool() {
            Some(tool) if citizen_hand(host, &id).as_deref() != Some(tool.item) => {
                let need = crate::runtime::worker_request_kind(
                    job,
                    crate::runtime::tool_request_kind(tool.item),
                    reachable,
                );
                changed |= colony.request(Request {
                    citizen: id,
                    name,
                    job,
                    need,
                    item: tool.item.to_owned(),
                });
            }
            _ if is_hungry(saturation) => match job.food() {
                Some(food) => {
                    let need = crate::runtime::worker_request_kind(job, Need::Food, reachable);
                    changed |= colony.request(Request {
                        citizen: id,
                        name,
                        job,
                        need,
                        item: food.item.to_owned(),
                    });
                }
                None => changed |= colony.settle(&id),
            },
            _ => changed |= colony.settle(&id),
        }
    }
    changed
}

// ---------------------------------------------------------------------------
// The request GUI: a blockless content menu over the colony's requests
// ---------------------------------------------------------------------------

/// The request menus open now, by player: the window and the citizen each slot names. The saved
/// colony is the record; this is the window's own layout, rebuilt on every open and refresh.
static REQUESTS_MENUS: Mutex<Vec<(u128, RequestsWindow)>> = Mutex::new(Vec::new());

/// One open request menu.
struct RequestsWindow {
    window: i32,
    /// The citizen each request slot names, in slot order.
    citizens: Vec<String>,
    /// The citizen whose own window this is, when it is not the colony's: a click refreshes
    /// the window with that citizen's requests only.
    only: Option<String>,
}

/// `/minecolonies requests open`: the request GUI. The colony's open requests are laid out one
/// per menu slot (`REQUEST_MENU_SLOTS` rows); a click on a row cancels it (`menu_clicked`).
fn open_requests_menu(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((hall, mut colony)) = player_colony(host, player) else {
        no_colony(host);
        return;
    };
    if let Some(level) = player.entity().level(host)
        && reconcile_requests(host, level, &mut colony)
    {
        write_colony(host, hall, &colony);
    }
    open_request_menu(host, player, &colony.requests, None);
}

/// `/minecolonies citizen open <citizen>`: the citizen's own request window (upstream's
/// `RequestWindowCitizen`), the colony's requests filtered to that citizen.
fn open_citizen_requests(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    event: &RunModCommandEvent<'_>,
) {
    let Some((hall, mut colony)) = player_colony(host, player) else {
        no_colony(host);
        return;
    };
    let Some(who) = word_argument(event, "citizen") else {
        feedback(host, usage());
        return;
    };
    let Some(index) = citizen_index(&colony, &who) else {
        feedback(host, format!("{} has no citizen {who}.", colony.name));
        return;
    };
    if let Some(level) = player.entity().level(host)
        && reconcile_requests(host, level, &mut colony)
    {
        write_colony(host, hall, &colony);
    }
    let id = colony.citizens[index].id.clone();
    let rows = crate::runtime::citizen_requests(&colony.requests, &id);
    open_request_menu(host, player, &rows, Some(id));
}

/// Opens the request menu with `rows` laid out one per slot and remembers which citizen each
/// row names. `only` is the citizen whose own window it is, so a click's refresh keeps the
/// window's filter; the colony's window passes none.
fn open_request_menu(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    rows: &[Request],
    only: Option<String>,
) {
    let menu_id = if only.is_some() {
        crate::runtime::CITIZEN_REQUEST_MENU_ID
    } else {
        crate::runtime::REQUEST_MENU_ID
    };
    let Some(menu) = host
        .menu_keys()
        .into_iter()
        .find(|key| key.id(host) == menu_id)
    else {
        feedback(host, "The requests menu is not registered.".to_owned());
        return;
    };
    let title = Text::literal(crate::runtime::REQUEST_MENU_TITLE);
    match player.open_mod_menu(
        host,
        menu,
        title,
        Vec::new(),
        None,
        mod_api::MenuReplace::CloseFirst,
    ) {
        Ok(Some(window)) => {
            let items = request_menu_stacks(host, rows);
            match host.menu_set_items(player.uuid(), window, items) {
                Ok(()) => remember_requests_menu(player.uuid(), window, rows, only),
                Err(refusal) => feedback(
                    host,
                    format!("The requests menu could not be filled: {refusal:?}"),
                ),
            }
        }
        Ok(None) => feedback(host, "The requests menu was cancelled.".to_owned()),
        Err(error) => feedback(host, format!("The requests menu did not open: {error:?}")),
    }
}

/// The menu's rows as stacks: each request's item in its slot, empty elsewhere.
fn request_menu_stacks(host: &dyn Host, requests: &[Request]) -> Vec<Option<ItemStack>> {
    crate::runtime::request_menu_items(requests)
        .into_iter()
        .map(|item| item.and_then(|id| item_key(host, id)).map(ItemStack::of))
        .collect()
}

fn remember_requests_menu(uuid: u128, window: i32, rows: &[Request], only: Option<String>) {
    let citizens = rows
        .iter()
        .take(crate::runtime::REQUEST_MENU_SLOTS)
        .map(|request| request.citizen.clone())
        .collect();
    let mut menus = REQUESTS_MENUS
        .lock()
        .expect("the requests-menu table is never poisoned by a panic-free update");
    menus.retain(|(who, _)| *who != uuid);
    menus.push((
        uuid,
        RequestsWindow {
            window,
            citizens,
            only,
        },
    ));
}

fn requests_menu_of(uuid: u128) -> Option<(i32, Vec<String>, Option<String>)> {
    let menus = REQUESTS_MENUS
        .lock()
        .expect("the requests-menu table is never poisoned by a panic-free update");
    let (_, menu) = menus.iter().find(|(who, _)| *who == uuid)?;
    Some((menu.window, menu.citizens.clone(), menu.only.clone()))
}

/// A click in a mod menu: a row of the request GUI cancels that citizen's request, and the row
/// leaves the menu at once.
pub(crate) fn on_menu_clicked(host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
    let Some((window, citizens, only)) = requests_menu_of(event.uuid) else {
        return;
    };
    if event.window != window {
        return;
    }
    let Ok(slot) = usize::try_from(event.slot) else {
        return;
    };
    let Some(citizen) = citizens.get(slot).cloned() else {
        return;
    };
    let Some(player) = host.player(event.uuid) else {
        return;
    };
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        feedback(host, OWNER_ONLY.to_owned());
        return;
    };
    if !colony.dismiss(&citizen) {
        return;
    }
    write_colony(host, hall, &colony);
    let rows = match &only {
        Some(id) => crate::runtime::citizen_requests(&colony.requests, id),
        None => colony.requests.clone(),
    };
    let items = request_menu_stacks(host, &rows);
    if host.menu_set_items(event.uuid, window, items).is_ok() {
        remember_requests_menu(event.uuid, window, &rows, only);
    }
}

/// A menu this mod opened closed: its window is forgotten.
pub(crate) fn on_menu_closed(_host: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
    let mut menus = REQUESTS_MENUS
        .lock()
        .expect("the requests-menu table is never poisoned by a panic-free update");
    let open = menus
        .iter()
        .position(|(who, menu)| *who == event.uuid && menu.window == event.window);
    if let Some(index) = open {
        menus.remove(index);
    }
}

/// The request GUI's screen: a blockless content menu (the client half of the request
/// system), three rows of nine at the chest layout.
pub(crate) struct RequestsMenu;

#[mod_api::horizon_part]
impl mod_api::MenuPart for RequestsMenu {
    /// The client half: place every container slot of the menu type.
    fn menu_screen(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::MenuScreenEvent<'_>,
    ) -> Option<mod_api::Screen> {
        if event.menu != crate::runtime::REQUEST_MENU_ID
            && event.menu != crate::runtime::CITIZEN_REQUEST_MENU_ID
        {
            return None;
        }
        let slots = (0..crate::runtime::REQUEST_MENU_SLOTS)
            .map(|slot| {
                let x = 8.0 + 18.0 * (slot % 9) as f32;
                let y = 18.0 + 18.0 * (slot / 9) as f32;
                Some(mod_api::ScreenSlot {
                    position: [x, y],
                    no_item_icon: None,
                })
            })
            .collect();
        Some(mod_api::Screen {
            width: 176.0,
            height: 166.0,
            slots,
            inventory_y: 84.0,
            inventory_x: 8.0,
            ..mod_api::Screen::default()
        })
    }
}

fn assign(host: &mut dyn ServerHost, player: PlayerRef, event: &RunModCommandEvent<'_>) {
    let Some((hall, mut colony)) = owned_colony(host, player) else {
        feedback(host, OWNER_ONLY.to_owned());
        return;
    };
    let (Some(who), Some(job_id)) = (word_argument(event, "citizen"), word_argument(event, "job"))
    else {
        feedback(host, usage());
        return;
    };
    let Some(index) = citizen_index(&colony, &who) else {
        feedback(host, format!("{} has no citizen {who}.", colony.name));
        return;
    };
    let Some(job) = Job::from_id(&job_id) else {
        feedback(
            host,
            format!(
                "Unknown job {job_id}: the colony's jobs are farmer, lumberjack, miner, guard, cook, sawmill, stonemason, builder and deliveryman."
            ),
        );
        return;
    };
    if let Some(building) = job.building()
        && !has_building(host, &colony, building)
    {
        let label = job.building_label().unwrap_or("its building");
        feedback(
            host,
            format!(
                "A {} needs {label} in the colony: place {building}.",
                job.label().to_lowercase()
            ),
        );
        return;
    }
    let who_id = colony.citizens[index].id.clone();
    if colony.assign(&who_id, job).is_err() {
        return;
    }
    // The request belonged to the job that is gone: the new job's tool is asked for on its own
    // first work tick (or by `/minecolonies requests`), never carried over from the old one.
    colony.settle(&who_id);
    let citizen = &colony.citizens[index];
    feedback(
        host,
        format!(
            "{} is now the colony's {}.",
            citizen.name,
            job.label().to_lowercase()
        ),
    );
    write_colony(host, hall, &colony);
}

// ---------------------------------------------------------------------------
// Citizens
// ---------------------------------------------------------------------------

/// Where a hired citizen appears: beside the town hall, spread along +x by roster size.
fn spawn_point(hall: [i32; 3], index: usize) -> [f64; 3] {
    [
        f64::from(hall[0]) + 2.5 + index as f64,
        f64::from(hall[1]),
        f64::from(hall[2]) + 0.5,
    ]
}

/// The roster index of the citizen named `who` or numbered `who` (1-based).
fn citizen_index(colony: &Colony, who: &str) -> Option<usize> {
    if let Ok(number) = who.parse::<usize>()
        && number >= 1
        && number <= colony.citizens.len()
    {
        return Some(number - 1);
    }
    colony
        .citizens
        .iter()
        .position(|citizen| citizen.name.eq_ignore_ascii_case(who))
}

fn colony_summary(colony: &Colony) -> String {
    let mut line = format!(
        "Colony {} (id {}, owner {}): centre {}, {} blocks ({} chunks), {} citizens, {} crops harvested, {} logs felled, {} blocks mined, {} mobs killed, {} meals baked, {} items crafted, {}, {}, {}, founded at tick {}.",
        colony.name,
        colony.id,
        colony.owner_name,
        colony.center,
        colony.radius(),
        colony.size_chunks,
        colony.citizens.len(),
        colony.harvested,
        colony.felled,
        colony.dug,
        colony.killed,
        colony.meals,
        colony.crafted,
        happiness_status(colony.happiness),
        colony.raid_line(),
        requests_status(colony.requests.len()),
        colony.founded
    );
    if colony.citizens.is_empty() {
        line.push_str("\nNo citizens: /minecolonies citizen hire.");
    } else {
        let jobs = colony
            .citizens
            .iter()
            .map(|citizen| format!("{} ({})", citizen.name, citizen.job.label()))
            .collect::<Vec<_>>()
            .join(", ");
        line.push_str(&format!("\nCitizens: {jobs}."));
    }
    line
}

/// A UUID's text form, as `/data` prints one.
fn uuid_value(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|character| *character != '-').collect();
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}

fn uuid_text(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_crafter_swaps_its_own_items() {
        // The queue is shared by the three crafters: the rule and the counts are the worker's
        // own, so a stonemason can never bake or saw.
        let baked = CraftKind::Bake.plan(&[3]).expect("three wheat are a meal");
        assert_eq!(baked.take, vec![COOK_WHEAT]);
        assert_eq!(baked.output, FOOD);
        assert_eq!(baked.give, 1);
        assert_eq!(CraftKind::Bake.plan(&[2]), None, "two wheat are not a meal");
        let sawn = CraftKind::Sawmill.plan(&[1]).expect("a log is planks");
        assert_eq!(sawn.take, vec![SAWMILL_LOGS]);
        assert_eq!(sawn.output, OAK_PLANKS);
        assert_eq!(sawn.give, crate::runtime::SAWMILL_PLANKS);
        assert_eq!(
            CraftKind::Sawmill.plan(&[0]),
            None,
            "an empty store crafts nothing"
        );
        assert_eq!(CraftKind::Stonemason.plan(&[0, 0, 0, 0]), None);
        let paired = CraftKind::Stonemason
            .plan(&[0, 0, 1, 1])
            .expect("one cobblestone and one sand are a sandstone");
        assert_eq!(
            paired.take,
            vec![0, 0, STONEMASON_COBBLESTONE, STONEMASON_SAND, 0, 0, 0]
        );
        assert_eq!(paired.output, SANDSTONE);
        assert_eq!(paired.give, 1);
        assert_eq!(
            CraftKind::Stonemason.plan(&[0, 0, 1, 0]),
            None,
            "one input is not a sandstone"
        );
        let end = CraftKind::Stonemason
            .plan(&[8, 1, 0, 0])
            .expect("eight sandstone and a pearl are end stone");
        assert_eq!(
            end.take,
            vec![8, 1, 0, 0, 0, 0, 0],
            "eight sandstone and one pearl"
        );
        assert_eq!(end.output, crate::runtime::END_STONE);
        assert_eq!(end.give, 8, "eight end stone, not one");
        assert_eq!(
            CraftKind::Stonemason.plan(&[7, 1, 0, 0]),
            None,
            "seven sandstone is one short"
        );
        assert_eq!(
            CraftKind::Stonemason
                .plan(&[8, 1, 1, 1])
                .map(|plan| plan.output),
            Some(crate::runtime::END_STONE),
            "the end_stone recipe is tried first when both could run"
        );
    }

    #[test]
    fn the_stonemasons_inputs_are_its_recipes() {
        // The store is read once for STONEMASON_INPUTS and the runtime selector decides from
        // what was read, so the list must carry every recipe input, at least the recipe's count,
        // and nothing no recipe takes.
        for recipe in crate::runtime::STONEMASON_RECIPES {
            for (id, count) in recipe.inputs.iter().copied() {
                let (_, most) = STONEMASON_INPUTS
                    .iter()
                    .copied()
                    .find(|(input, _)| *input == id)
                    .unwrap_or_else(|| {
                        panic!("{id} is a recipe input but not read from the store")
                    });
                assert!(
                    most >= count,
                    "{id}: the store read allows less than the recipe takes"
                );
            }
        }
        for (id, _) in STONEMASON_INPUTS.iter().copied() {
            let mut taken = false;
            for recipe in crate::runtime::STONEMASON_RECIPES {
                if recipe.inputs.iter().any(|(input, _)| *input == id) {
                    taken = true;
                }
            }
            assert!(taken, "{id} is read from the store but no recipe takes it");
        }
    }

    #[test]
    fn the_stonemasons_remaining_recipes_plan_from_the_store() {
        // `stored` builds the vector STONEMASON_INPUTS' order expects from only the ids a case
        // names, so this test does not repeat the store list.
        fn stored(counts: &[(&str, u32)]) -> Vec<u32> {
            STONEMASON_INPUTS
                .iter()
                .map(|(id, _)| {
                    counts
                        .iter()
                        .find(|(named, _)| named == id)
                        .map_or(0, |(_, count)| *count)
                })
                .collect()
        }
        let shard = crate::runtime::PRISMARINE_SHARD;
        let prismarine = CraftKind::Stonemason
            .plan(&stored(&[(COBBLESTONE, 1), (shard, 1)]))
            .expect("one cobblestone and one shard are a prismarine");
        assert_eq!(prismarine.output, crate::runtime::PRISMARINE);
        assert_eq!(prismarine.give, 1);
        let bricks = CraftKind::Stonemason
            .plan(&stored(&[(crate::runtime::STONE_BRICKS, 1), (shard, 1)]))
            .expect("one stone bricks and one shard are prismarine bricks");
        assert_eq!(bricks.output, crate::runtime::PRISMARINE_BRICKS);
        assert_eq!(bricks.give, 1);
        let red = CraftKind::Stonemason
            .plan(&stored(&[(COBBLESTONE, 1), (crate::runtime::RED_SAND, 1)]))
            .expect("one cobblestone and one red sand are a red sandstone");
        assert_eq!(red.output, crate::runtime::RED_SANDSTONE);
        assert_eq!(red.give, 1);
    }

    #[test]
    fn a_crafting_request_plans_its_recipe_from_the_store() {
        let recipe = crate::runtime::crafting_recipe(crate::runtime::FARMER_TOOL)
            .expect("the scythe is craftable on request");
        // `stored` puts the counts in the recipe's input order, so this test does not repeat
        // the recipe's input list.
        let stored = |counts: &[(&str, u32)]| -> Vec<u32> {
            let mut out = Vec::new();
            for (id, _) in recipe.inputs {
                let count = counts.iter().find(|(named, _)| named == id);
                out.push(count.map_or(0, |(_, count)| *count));
            }
            out
        };
        let ingots = crate::runtime::IRON_INGOT;
        let sticks = crate::runtime::STICK;
        let full = stored(&[(ingots, 2), (sticks, 2)]);
        let plan = CraftKind::Request(recipe).plan(&full);
        let plan = plan.expect("two ingots and two sticks are a scythe");
        assert_eq!(plan.output, crate::runtime::FARMER_TOOL);
        assert_eq!(plan.give, 1);
        assert_eq!(plan.take, vec![2, 2], "one craft takes each ingredient");
        let short = stored(&[(ingots, 1), (sticks, 2)]);
        assert_eq!(
            CraftKind::Request(recipe).plan(&short),
            None,
            "one ingredient short is no craft"
        );
    }

    #[test]
    fn a_roster_id_round_trips_to_the_entity_uuid() {
        // The roster saves the hyphenated text; `EntityUuid` takes the raw 128-bit value.
        let uuid = 0x0123_4567_89ab_cdef_0011_2233_4455_6677;
        assert_eq!(uuid_value(&uuid_text(uuid)), Some(uuid));
        assert_eq!(uuid_value("not-a-uuid"), None);
        assert_eq!(uuid_value("0123456789abcdef"), None);
    }

    #[test]
    fn a_colony_round_trips_through_its_saved_compound() {
        // The saved form is the only way a colony survives a relaunch: every field the record
        // carries has to come back, including the counters a later slice added, the requests
        // this one does, each citizen's **saturation** and each request's **kind**. A key the
        // decoder skips is a field that silently resets on load.
        let colony = Colony {
            id: 4,
            name: "Riverside".to_owned(),
            owner: "00000000-0000-0000-0000-000000000001".to_owned(),
            owner_name: "Builder".to_owned(),
            center: Pos::new(200, 101, 0),
            size_chunks: 4,
            founded: 1234,
            harvested: 9,
            felled: 3,
            dug: 5,
            killed: 1,
            meals: 2,
            crafted: 1,
            happiness: 9,
            raid: Some(crate::runtime::Raid {
                wave: 2,
                raiders: vec!["r-1".to_owned(), "r-2".to_owned()],
            }),
            requests: vec![
                crate::runtime::Request {
                    citizen: "c-2".to_owned(),
                    name: "Bo".to_owned(),
                    job: Job::Lumberjack,
                    need: crate::runtime::Need::Tool,
                    item: crate::runtime::LUMBERJACK_TOOL.to_owned(),
                },
                crate::runtime::Request {
                    citizen: "c-1".to_owned(),
                    name: "Ada".to_owned(),
                    job: Job::Farmer,
                    need: crate::runtime::Need::Food,
                    item: crate::runtime::FOOD.to_owned(),
                },
                crate::runtime::Request {
                    citizen: "item-1".to_owned(),
                    name: crate::runtime::COURIER.to_owned(),
                    job: Job::Unemployed,
                    need: crate::runtime::Need::Pickup,
                    item: "minecraft:iron_ingot".to_owned(),
                },
                crate::runtime::Request {
                    citizen: "c-4".to_owned(),
                    name: "Fay".to_owned(),
                    job: Job::Sawmill,
                    need: crate::runtime::Need::Crafting,
                    item: crate::runtime::FARMER_TOOL.to_owned(),
                },
                crate::runtime::Request {
                    citizen: "c-5".to_owned(),
                    name: "Gus".to_owned(),
                    job: Job::Deliveryman,
                    need: crate::runtime::Need::Delivery,
                    item: crate::runtime::FARMER_TOOL.to_owned(),
                },
            ],
            dismissed: vec![crate::runtime::Dismissed {
                citizen: "c-3".to_owned(),
                need: crate::runtime::Need::Tool,
                item: crate::runtime::MINER_TOOL.to_owned(),
            }],
            citizens: vec![
                Citizen {
                    id: "c-2".to_owned(),
                    name: "Bo".to_owned(),
                    job: Job::Lumberjack,
                    saturation: 12,
                },
                Citizen {
                    id: "c-1".to_owned(),
                    name: "Ada".to_owned(),
                    job: Job::Farmer,
                    saturation: 0,
                },
            ],
        };
        let saved = encode_colony(&colony).expect("a colony encodes");
        assert_eq!(decode_colony(&saved), Ok(colony));
    }

    #[test]
    fn a_colony_index_round_trips_through_its_saved_compound() {
        // The index is what knows a hall while its chunk is unloaded: its rows have to come
        // back exactly (id order kept), and one unreadable row must not lose the others.
        let mut index = ColonyIndex::default();
        assert!(index.record(TownHall {
            id: 2,
            name: "Second".to_owned(),
            owner: "someone".to_owned(),
            center: Pos::new(-12, 70, 400),
        }));
        assert!(index.record(TownHall {
            id: 1,
            name: "Riverside".to_owned(),
            owner: "me".to_owned(),
            center: Pos::new(200, 101, 0),
        }));
        let saved = encode_index(&index).expect("an index encodes");
        assert_eq!(decode_index(&saved), Ok(index));
        let mut broken = Compound::new();
        broken.insert("Halls".into(), Tag::List(vec![Tag::Int(3)]));
        assert_eq!(
            decode_index(&broken),
            Ok(ColonyIndex::default()),
            "a row that is not a compound is skipped"
        );
    }

    #[test]
    fn a_saved_roster_row_without_its_saturation_reads_full() {
        // A 0.2.6 colony's roster rows carry Id/Name/Job only: the decoder must not drop the
        // citizen, and an absent saturation is a new citizen's (full).
        let mut row = Compound::new();
        row.insert("Id".into(), Tag::String("c-2".into()));
        row.insert("Name".into(), Tag::String("Bo".into()));
        row.insert("Job".into(), Tag::String("lumberjack".into()));
        let mut saved = encode_colony(&Colony {
            id: 4,
            name: "Riverside".to_owned(),
            owner: "o".to_owned(),
            owner_name: "Builder".to_owned(),
            center: Pos::new(200, 101, 0),
            size_chunks: 4,
            founded: 1234,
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
            citizens: vec![Citizen {
                id: "c-2".to_owned(),
                name: "Bo".to_owned(),
                job: Job::Lumberjack,
                saturation: 5,
            }],
        })
        .expect("a colony encodes");
        saved.insert("Citizens".into(), Tag::List(vec![Tag::Compound(row)]));
        let read = decode_colony(&saved).expect("a 0.2.6 roster still reads");
        assert_eq!(
            read.citizens,
            vec![Citizen {
                id: "c-2".to_owned(),
                name: "Bo".to_owned(),
                job: Job::Lumberjack,
                saturation: crate::runtime::MAX_SATURATION,
            }]
        );
    }

    #[test]
    fn a_saved_request_row_without_its_kind_reads_a_tool() {
        // 0.2.6's only request family was the tool: an absent Kind must read as one, not as food
        // and never as a dropped row.
        let mut row = Compound::new();
        row.insert("Citizen".into(), Tag::String("c-2".into()));
        row.insert("Name".into(), Tag::String("Bo".into()));
        row.insert("Job".into(), Tag::String("lumberjack".into()));
        row.insert(
            "Item".into(),
            Tag::String(crate::runtime::LUMBERJACK_TOOL.into()),
        );
        let mut saved = encode_colony(&Colony {
            id: 4,
            name: "Riverside".to_owned(),
            owner: "o".to_owned(),
            owner_name: "Builder".to_owned(),
            center: Pos::new(200, 101, 0),
            size_chunks: 4,
            founded: 1234,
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
        })
        .expect("a colony encodes");
        saved.insert("Requests".into(), Tag::List(vec![Tag::Compound(row)]));
        let read = decode_colony(&saved).expect("a 0.2.6 request still reads");
        assert_eq!(
            read.open_request("c-2").map(|request| request.need),
            Some(crate::runtime::Need::Tool)
        );
    }

    #[test]
    fn a_hut_marker_saves_which_building_it_is() {
        // The marker is what `job info` reads and what a break removes; the building it names is
        // the whole point, so the saved form has to carry it byte for byte.
        let marker = HutMarker {
            building: LUMBERJACK_HUT.to_owned(),
            level: 1,
            progress: 0,
        };
        let saved = encode_hut(&marker).expect("a marker encodes");
        assert_eq!(text_of(&saved, "Building").as_deref(), Some(LUMBERJACK_HUT));
        assert_eq!(decode_hut(&saved), Ok(marker));
        // A marker written without its building is not a hut this port can answer for: 0.2.4's
        // empty compound must not read as any building.
        assert_eq!(decode_hut(&Compound::new()), Err(AttachmentError::Decode));
    }

    #[test]
    fn a_hut_marker_saves_and_reads_its_level() {
        let marker = HutMarker {
            building: FARMER_HUT.to_owned(),
            level: 4,
            progress: 0,
        };
        let saved = encode_hut(&marker).expect("a marker encodes");
        assert_eq!(int_of(&saved, "Level"), Some(4));
        assert_eq!(decode_hut(&saved), Ok(marker));
        // 0.2.17 and earlier saved no level: a hut placed then is level 1, not level 0.
        let mut old = Compound::new();
        old.insert("Building".into(), Tag::String(FARMER_HUT.into()));
        assert_eq!(
            decode_hut(&old).map(|marker| marker.level),
            Ok(1),
            "a marker without a level reads level 1"
        );
        // A damaged level is clamped into the building's range rather than trusted.
        old.insert("Level".into(), Tag::Int(9));
        assert_eq!(decode_hut(&old).map(|marker| marker.level), Ok(5));
    }

    #[test]
    fn a_hut_marker_saves_and_reads_its_ring_progress() {
        let marker = HutMarker {
            building: FARMER_HUT.to_owned(),
            level: 1,
            progress: 4,
        };
        let saved = encode_hut(&marker).expect("a marker encodes");
        assert_eq!(int_of(&saved, "Progress"), Some(4));
        assert_eq!(decode_hut(&saved), Ok(marker));
        // 0.2.18 and earlier saved no ring: a hut built then reads as unbuilt.
        let mut old = Compound::new();
        old.insert("Building".into(), Tag::String(FARMER_HUT.into()));
        old.insert("Level".into(), Tag::Int(2));
        assert_eq!(decode_hut(&old).map(|marker| marker.progress), Ok(0));
        // A damaged ring is clamped into the ring's range rather than trusted.
        old.insert("Progress".into(), Tag::Int(99));
        assert_eq!(
            decode_hut(&old).map(|marker| marker.progress),
            Ok(BUILD_STEPS)
        );
        old.insert("Progress".into(), Tag::Int(-3));
        assert_eq!(decode_hut(&old).map(|marker| marker.progress), Ok(0));
    }

    #[test]
    fn the_warehouse_container_names_its_menu() {
        // The block's container is the window's backing store: the menu it names is the rule's,
        // and it declares as many slots as the racks hold, or the game refuses the open.
        let container = warehouse_container();
        assert_eq!(container.slots, crate::runtime::WAREHOUSE_MENU_SLOTS);
        assert_eq!(
            container.menu.as_deref(),
            crate::runtime::hut_menu(WAREHOUSE_HUT)
        );
    }
}
