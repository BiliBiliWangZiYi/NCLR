//! The glue: the registrar call, the structure type and its pieces, and the readout.
//!
//! Every decision is in [`crate::runtime`]; this file only speaks the game's
//! vocabulary. The junction between the two is three small adapters:
//!
//! * [`ContextRandom`] makes the game's `StructureRandom` the assembly's [`runtime::Rng`];
//! * [`ContextWorld`] answers the processors' block questions from `PieceContext`;
//! * [`states`] resolves the generated state table to the game's `BlockState`s once
//!   per assembly, from the metadata the worker context lends.

use crate::pools;
use crate::runtime::{self, LiquidSettings, Payload, Piece, Rng, Rotation};
use crate::spider;
use crate::templates;
use mod_api::{
    self, BiomeModifier, BiomeModifierOperation, BlockKey, BlockMetadata, BlockState, BoundingBox,
    Command, Compound, Flow, FoundStructure, GenerationContext, HeightmapType, PieceContext,
    Registrar, RegistrationContext, RunModCommandEvent, ServerHost, StateConstraint,
    StructureError, StructurePiece, StructureRandom, StructureType, Tag, Text,
};
use std::sync::{Arc, Mutex, OnceLock};

/// The mod's id, which is also its resource namespace.
pub const MOD_ID: &str = "betterdungeons";

/// The structure type's id, the `type` a data-pack structure names.
pub const TYPE_ID: &str = "small_dungeon_type";

/// The nether structure type's id: the jar definition's own `type`, registered
/// under the mod's namespace (`betterdungeons:small_nether_dungeon`).
pub const NETHER_TYPE_ID: &str = "small_nether_dungeon";

/// The spider structure type's id: likewise the jar definition's own `type`
/// (`betterdungeons:spider_dungeon`), whose pieces are procedural.
pub const SPIDER_TYPE_ID: &str = "spider_dungeon";

/// The skeleton structure type's id (slice 6): registered under the mod's
/// namespace as `betterdungeons:skeleton_dungeon`, which the packaged
/// definition names.
pub const SKELETON_TYPE_ID: &str = "skeleton_dungeon";

/// The zombie structure type's id (slice 6), likewise
/// `betterdungeons:zombie_dungeon`.
pub const ZOMBIE_TYPE_ID: &str = "zombie_dungeon";

/// The blocks the templates and the processor chains name, in [`templates::STATES`]
/// order: requested once at registration, so every state has a key.
static BLOCKS: OnceLock<Vec<BlockKey>> = OnceLock::new();

/// The spider pieces' blocks, in [`spider::BLOCK_NAMES`] order.
static SPIDER_KEYS: OnceLock<Vec<BlockKey>> = OnceLock::new();

/// The last reason generation refused, for `/betterdungeons status`.
static REFUSAL: Mutex<Option<String>> = Mutex::new(None);

/// The registered config's file name, relative to the game's `config/`
/// folder (or a world's `serverconfig/`, where that copy was read): the
/// pin's `<mod id>-server.toml` for this mod's `ConfigKind::Server` file.
pub const CONFIG_FILE: &str = "betterdungeons-server.toml";

/// The settings in force: parsed from the loaded config by the
/// `config_loading`/`config_reloading` hooks in `lib.rs`, read at generation
/// time by `find_generation_point`/`post_process`. A static because the
/// registered structure types are unit structs the game owns, not the
/// `Hooks` value.
static SETTINGS: Mutex<runtime::settings::Settings> = Mutex::new(runtime::settings::DEFAULT);

/// The settings in force right now.
pub fn current_settings() -> runtime::settings::Settings {
    *SETTINGS.lock().expect("the settings slot is not poisoned")
}

/// Store the settings parsed from a loaded config file's text.
pub fn load_config(text: &str) {
    *SETTINGS.lock().expect("the settings slot is not poisoned") = runtime::settings::parse(text);
}

/// A server config unloaded (its world stopped): back to the jar defaults
/// until the next world's config loads.
pub fn unload_config() {
    *SETTINGS.lock().expect("the settings slot is not poisoned") = runtime::settings::DEFAULT;
}

/// The default text registered for the config file: the jar's keys at the
/// port's defaults.
pub fn config_default_text() -> String {
    runtime::settings::format_settings(&runtime::settings::DEFAULT)
}

/// Register the structure type and request the blocks it places, once at startup.
pub fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    let mut keys = Vec::with_capacity(templates::STATES.len());
    let mut seen = std::collections::BTreeMap::new();
    for state in templates::STATES {
        let key = *seen
            .entry(state.name)
            .or_insert_with(|| r.block_key(state.name));
        keys.push(key);
    }
    let _ = BLOCKS.set(keys);
    let spider_keys: Vec<BlockKey> = spider::BLOCK_NAMES
        .iter()
        .map(|name| r.block_key(name))
        .collect();
    let _ = SPIDER_KEYS.set(spider_keys);
    r.register_structure_type(TYPE_ID, SmallDungeonType);
    r.register_structure_type(NETHER_TYPE_ID, SmallNetherDungeonType);
    r.register_structure_type(SPIDER_TYPE_ID, SpiderDungeonType);
    r.register_structure_type(SKELETON_TYPE_ID, SkeletonDungeonType);
    r.register_structure_type(ZOMBIE_TYPE_ID, ZombieDungeonType);
    // Gap 2: the jar's `vanilla_dungeon_removal` biome modifier, declared in
    // code on the stamped `BiomeModifiersRegistrar` surface (the same
    // operation the jar's data file carries). A refusal stops the mods,
    // naming this one, rather than leaving vanilla monster rooms generating
    // beside the replaced dungeons.
    let removal = BiomeModifier {
        biomes: vec![runtime::vanilla_removal::BIOMES.to_owned()],
        operation: BiomeModifierOperation::RemoveFeatures {
            features: runtime::vanilla_removal::FEATURES
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
            steps: runtime::vanilla_removal::STEPS
                .iter()
                .map(|step| (*step).to_owned())
                .collect(),
        },
    };
    if let Err(error) = r.declare_biome_modifier(runtime::vanilla_removal::ID, removal) {
        cx.refuse(&format!(
            "biome modifier {}: {error:?}",
            runtime::vanilla_removal::ID
        ));
    }
}

/// The registered type: `yungsapi:yung_jigsaw`'s assembly, as this port's own code.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmallDungeonType;

impl StructureType for SmallDungeonType {
    /// Assemble the start and its pieces for `context`'s chunk.
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        match generate(context, &pools::STRUCTURE) {
            Ok(found) => Some(found),
            Err(error) => {
                *REFUSAL.lock().expect("the refusal slot is not poisoned") = Some(error);
                None
            }
        }
    }

    /// Rebuild one saved piece: the template, its rotation and where its box is.
    fn load_piece(
        &self,
        metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        load_saved_piece(metadata, tag)
    }
}

/// The registered nether type: the same jigsaw assembly over the nether
/// family's carried templates, pools and processor chains.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmallNetherDungeonType;

impl StructureType for SmallNetherDungeonType {
    /// Assemble the nether start and its pieces for `context`'s chunk.
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        // `smallNetherDungeons.enabled`: upstream `findGenerationPoint`
        // returns empty when the toggle is off. The port's default compiles
        // it on (the slice-3 deviation), so this only fires on an explicit
        // `enabled = false` in the config file.
        if !current_settings().nether_enabled {
            *REFUSAL.lock().expect("the refusal slot is not poisoned") =
                Some("small nether dungeons disabled by config (enabled=false)".to_owned());
            return None;
        }
        match generate(context, &pools::NETHER_STRUCTURE) {
            Ok(found) => Some(found),
            Err(error) => {
                *REFUSAL.lock().expect("the refusal slot is not poisoned") = Some(error);
                None
            }
        }
    }

    /// Rebuild one saved nether piece from its tag.
    fn load_piece(
        &self,
        metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        load_saved_piece(metadata, tag)
    }
}

/// The registered spider type: the jar's procedural tunnel/nest/egg-room
/// pieces, generated by [`spider::build_pieces`] rather than assembled from
/// templates.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpiderDungeonType;

impl StructureType for SpiderDungeonType {
    /// Assemble the spider start and its pieces for `context`'s chunk.
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        match generate_spider(context) {
            Ok(found) => Some(found),
            Err(error) => {
                *REFUSAL.lock().expect("the refusal slot is not poisoned") = Some(error);
                None
            }
        }
    }

    /// Rebuild one saved spider piece from its tag.
    fn load_piece(
        &self,
        metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let states = spider_states(metadata)?;
        let spec = saved_spider_spec(tag).ok_or_else(|| {
            StructureError("the saved spider piece has no Kind/Start/End".to_owned())
        })?;
        Ok(Arc::new(SpiderPiece {
            spec,
            states: Arc::new(states),
        }))
    }
}

/// The registered skeleton type (slice 6): the same jigsaw assembly over the
/// skeleton family's carried templates, pools and processor chains, whose
/// spawner kinds write skeletons where the data route left the pig placeholder.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkeletonDungeonType;

impl StructureType for SkeletonDungeonType {
    /// Assemble the skeleton start and its pieces for `context`'s chunk.
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        match generate(context, &pools::SKELETON_STRUCTURE) {
            Ok(found) => Some(found),
            Err(error) => {
                *REFUSAL.lock().expect("the refusal slot is not poisoned") = Some(error);
                None
            }
        }
    }

    /// Rebuild one saved skeleton piece from its tag.
    fn load_piece(
        &self,
        metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        load_saved_piece(metadata, tag)
    }
}

/// The registered zombie type (slice 6): the same assembly over the zombie
/// family's carried templates, pools and processor chains.
#[derive(Clone, Copy, Debug, Default)]
pub struct ZombieDungeonType;

impl StructureType for ZombieDungeonType {
    /// Assemble the zombie start and its pieces for `context`'s chunk.
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        match generate(context, &pools::ZOMBIE_STRUCTURE) {
            Ok(found) => Some(found),
            Err(error) => {
                *REFUSAL.lock().expect("the refusal slot is not poisoned") = Some(error);
                None
            }
        }
    }

    /// Rebuild one saved zombie piece from its tag.
    fn load_piece(
        &self,
        metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        load_saved_piece(metadata, tag)
    }
}

/// The spider assembly for `context`: the chunk's middle block at the drawn
/// height, as the jar's `findGenerationPoint` starts it. A config whose
/// `start_height` is not the carried uniform range is refused.
fn generate_spider(context: &mut dyn GenerationContext) -> Result<FoundStructure, String> {
    let config_tag = context.config();
    let range = decode_spider_height(&config_tag)
        .ok_or_else(|| "the spider structure's config has no uniform start_height".to_owned())?;
    if !spider::start_height_supported(range) {
        return Err(format!(
            "config not carried for {}: start_height {range:?}",
            spider::STRUCTURE_ID
        ));
    }
    let chunk = context.chunk();
    let seed = context.seed();
    let specs = {
        let mut rng = ContextRandom {
            random: context.random(),
        };
        let start_y = range.0 + rng.int(range.1 - range.0 + 1);
        spider::build_pieces(
            [chunk.x * 16 + 8, start_y, chunk.z * 16 + 8],
            seed,
            &mut rng,
        )
    };
    let states = Arc::new(spider_states(context.metadata()).map_err(|error| error.0)?);
    let mut pieces: Vec<Arc<dyn StructurePiece>> = Vec::with_capacity(specs.len());
    for spec in &specs {
        pieces.push(Arc::new(SpiderPiece {
            spec: spec.clone(),
            states: Arc::clone(&states),
        }));
    }
    *REFUSAL.lock().expect("the refusal slot is not poisoned") = None;
    Ok(FoundStructure {
        position: specs.first().map(|spec| spec.start).unwrap_or([0, 0, 0]),
        pieces,
    })
}

/// One spider piece: its procedural spec and the resolved block states.
#[derive(Debug)]
pub struct SpiderPiece {
    /// The tunnel walk or room radii, and where the piece sits.
    spec: spider::Piece,
    /// Every spider block's default state, resolved for this worker.
    states: Arc<Vec<BlockState>>,
}

impl StructurePiece for SpiderPiece {
    /// The piece's box, in world blocks.
    fn bounding_box(&self) -> BoundingBox {
        BoundingBox::new(self.spec.bounds.min, self.spec.bounds.max)
    }

    /// Place the part of this piece that falls in the chunk `context` clips to.
    fn post_process(&self, context: &mut dyn PieceContext) -> Result<(), StructureError> {
        let placed = {
            let mut world = ContextWorld { context };
            spider::decorate(&self.spec, &mut world)
        };
        let clip = context.chunk_box();
        for block in placed {
            if !clip.is_inside(block.pos) {
                continue;
            }
            let Some(state) = self.states.get(block.block.index()) else {
                return Err(StructureError(format!(
                    "spider block {} is not in the resolved table",
                    block.block.index()
                )));
            };
            context.set_block(block.pos, *state);
            match block.block {
                spider::Block::SpawnerSpider => {
                    context.block_entity(block.pos, spawner_nbt("minecraft:spider"));
                }
                spider::Block::SpawnerCaveSpider => {
                    context.block_entity(block.pos, spawner_nbt("minecraft:cave_spider"));
                }
                spider::Block::ChestEggRoom => {
                    context.block_entity(
                        block.pos,
                        compound([
                            ("id", string("minecraft:chest")),
                            ("LootTable", string(spider::EGG_LOOT)),
                        ]),
                    );
                }
                spider::Block::CaveAir
                | spider::Block::Cobblestone
                | spider::Block::WhiteWool
                | spider::Block::Cobweb => {}
            }
        }
        Ok(())
    }

    /// The piece's own fields, beside the engine's `BB`/`O`/`GD`.
    fn add_additional_save_data(&self, tag: &mut Compound) {
        let spec = &self.spec;
        tag.insert("Kind".into(), Tag::Byte(spec.kind.index() as i8));
        tag.insert("Start".into(), Tag::IntArray(spec.start.to_vec()));
        tag.insert("End".into(), Tag::IntArray(spec.end.to_vec()));
        tag.insert("Pitch".into(), Tag::Float(spec.pitch.to_bits()));
        tag.insert(
            "YawList".into(),
            Tag::List(spec.yaws.iter().map(|y| Tag::Float(y.to_bits())).collect()),
        );
        tag.insert(
            "Radii".into(),
            Tag::List(spec.radii.iter().map(|r| Tag::Float(r.to_bits())).collect()),
        );
        tag.insert("Depth".into(), Tag::Int(spec.depth));
        tag.insert("Seed".into(), Tag::Long(spec.seed));
    }
}

/// A saved spider piece's own fields, from the tag `load_piece` is given.
fn saved_spider_spec(tag: &Compound) -> Option<spider::Piece> {
    let kind = spider::Kind::from_index(int_of(tag, "Kind")?);
    let start = int_array3(tag, "Start")?;
    let end = int_array3(tag, "End")?;
    let pitch = float_of(tag, "Pitch")?;
    let yaws = float_list(tag, "YawList")?;
    let radii = float_list(tag, "Radii")?;
    let seed = match lookup(tag, "Seed")? {
        Tag::Long(value) => *value,
        _ => return None,
    };
    let Tag::IntArray(bounds) = lookup(tag, "BB")? else {
        return None;
    };
    if bounds.len() != 6 {
        return None;
    }
    Some(spider::Piece {
        kind,
        start,
        end,
        pitch,
        yaws,
        radii,
        depth: int_of(tag, "Depth").unwrap_or(0),
        bounds: crate::runtime::Box3 {
            min: [bounds[0], bounds[1], bounds[2]],
            max: [bounds[3], bounds[4], bounds[5]],
        },
        seed,
    })
}

fn int_array3(tag: &Compound, name: &str) -> Option<[i32; 3]> {
    match lookup(tag, name)? {
        Tag::IntArray(values) if values.len() == 3 => Some([values[0], values[1], values[2]]),
        _ => None,
    }
}

fn float_of(tag: &Compound, name: &str) -> Option<f32> {
    match lookup(tag, name)? {
        Tag::Float(bits) => Some(f32::from_bits(*bits)),
        _ => None,
    }
}

fn float_list<const N: usize>(tag: &Compound, name: &str) -> Option<[f32; N]> {
    match lookup(tag, name)? {
        Tag::List(values) if values.len() == N => {
            let mut out = [0.0f32; N];
            for (slot, value) in out.iter_mut().zip(values.iter()) {
                match value {
                    Tag::Float(bits) => *slot = f32::from_bits(*bits),
                    _ => return None,
                }
            }
            Some(out)
        }
        _ => None,
    }
}

/// The spider blocks' default states, as the game's `BlockState`s.
fn spider_states(metadata: &dyn BlockMetadata) -> Result<Vec<BlockState>, StructureError> {
    let keys = SPIDER_KEYS
        .get()
        .ok_or_else(|| StructureError("the spider block keys were not registered".to_owned()))?;
    let mut out = Vec::with_capacity(spider::BLOCK_NAMES.len());
    for (index, key) in keys.iter().enumerate() {
        let resolved = BlockState::of(metadata, *key, &[]).map_err(|error| {
            StructureError(format!("{}: {error:?}", spider::BLOCK_NAMES[index]))
        })?;
        out.push(resolved);
    }
    Ok(out)
}

/// The spider definition's `start_height`, as an inclusive absolute range.
fn decode_spider_height(tag: &Tag) -> Option<(i32, i32)> {
    let height = tag.get("start_height")?;
    if text_of_tag(height, "type").as_deref() != Some("minecraft:uniform") {
        return None;
    }
    let low = int_of_tag(height.get("min_inclusive")?, "absolute")?;
    let high = int_of_tag(height.get("max_inclusive")?, "absolute")?;
    Some((low, high))
}

/// Rebuild one saved piece (either family's) from its tag.
fn load_saved_piece(
    metadata: &dyn BlockMetadata,
    tag: &Compound,
) -> Result<Arc<dyn StructurePiece>, StructureError> {
    let states = states(metadata)?;
    let spec = saved_spec(tag)
        .ok_or_else(|| StructureError("the saved piece has no Template/Rotation/BB".to_owned()))?;
    Ok(Arc::new(SmallDungeonPiece {
        spec,
        states: Arc::new(states),
    }))
}

/// The assembly for `def`, or the reason it refused. A config naming another
/// family's start pool is refused here, so the two types never cross-assemble.
fn generate(
    context: &mut dyn GenerationContext,
    def: &pools::StructureDef,
) -> Result<FoundStructure, String> {
    let config_tag = context.config();
    let config = decode_config(&config_tag)
        .ok_or_else(|| "the structure's config is not a uniform-start jigsaw".to_owned())?;
    if config.start_pool != def.start_pool || !runtime::config_supported(&config) {
        return Err(format!(
            "config not carried for {}: start_pool {}, size {}, start_height {:?}",
            def.id, config.start_pool, config.size, config.start_y
        ));
    }
    let chunk = context.chunk();
    let seed = context.seed();
    let min_y = context.min_y();
    let max_y = context.max_y();
    let assembly = {
        let mut rng = ContextRandom {
            random: context.random(),
        };
        runtime::assemble(
            &config,
            &current_settings(),
            [chunk.x, chunk.z],
            seed,
            min_y,
            max_y,
            &mut rng,
        )
        .map_err(|error| error.to_string())?
    };
    let states = states(context.metadata()).map_err(|error| error.0)?;
    let states = Arc::new(states);

    let mut pieces: Vec<Arc<dyn StructurePiece>> = Vec::with_capacity(assembly.pieces.len());
    for spec in &assembly.pieces {
        pieces.push(Arc::new(SmallDungeonPiece {
            spec: spec.clone(),
            states: Arc::clone(&states),
        }));
    }
    let position = assembly.position;
    *REFUSAL.lock().expect("the refusal slot is not poisoned") = None;
    Ok(FoundStructure { position, pieces })
}

/// One piece of the dungeon: its template, rotation, origin and decoration counts.
#[derive(Debug)]
pub struct SmallDungeonPiece {
    /// What the template and rotation say, and where the piece sits.
    spec: Piece,
    /// Every state the templates name, resolved against this worker's metadata.
    states: Arc<Vec<BlockState>>,
}

impl StructurePiece for SmallDungeonPiece {
    /// The piece's box, in world blocks.
    fn bounding_box(&self) -> BoundingBox {
        let box3 = self.spec.bounding_box();
        BoundingBox::new(box3.min, box3.max)
    }

    /// Place the part of this piece that falls in the chunk `context` clips to.
    fn post_process(&self, context: &mut dyn PieceContext) -> Result<(), StructureError> {
        let placed = {
            let mut world = ContextWorld { context };
            let (placed, _) = runtime::decorate(&self.spec, &mut world, &current_settings())
                .map_err(|error| StructureError(error.to_string()))?;
            placed
        };
        let clip = context.chunk_box();
        for block in placed {
            if !clip.is_inside(block.pos) {
                continue;
            }
            let Some(state) = self.states.get(block.state as usize) else {
                return Err(StructureError(format!(
                    "state {} is not in the resolved table",
                    block.state
                )));
            };
            context.set_block(block.pos, *state);
            match block.payload {
                Payload::None => {}
                Payload::Chest(loot) => {
                    context.block_entity(
                        block.pos,
                        compound([
                            ("id", string("minecraft:chest")),
                            ("LootTable", string(loot)),
                        ]),
                    );
                }
                Payload::Barrel(loot) => {
                    context.block_entity(
                        block.pos,
                        compound([
                            ("id", string("minecraft:barrel")),
                            ("LootTable", string(loot)),
                        ]),
                    );
                }
                Payload::Banner(banner) => {
                    context.block_entity(block.pos, banner_nbt(banner));
                }
                Payload::Spawner(mob) => {
                    context.block_entity(block.pos, spawner_nbt(mob));
                }
                Payload::SpawnerNoDrops(mob) => {
                    context.block_entity(block.pos, spawner_no_drops_nbt(mob));
                }
                Payload::SpawnerTuned(mob) => {
                    context.block_entity(block.pos, spawner_tuned_nbt(mob));
                }
                Payload::SpawnerSword(mob) => {
                    context.block_entity(block.pos, spawner_sword_nbt(mob));
                }
                Payload::BrewingStand => {
                    context.block_entity(
                        block.pos,
                        compound([
                            ("id", string("minecraft:brewing_stand")),
                            ("Items", Tag::List(Vec::new())),
                            ("BrewTime", Tag::Short(0)),
                            ("Fuel", Tag::Short(0)),
                        ]),
                    );
                }
                Payload::Campfire => {
                    context.block_entity(
                        block.pos,
                        compound([
                            ("id", string("minecraft:campfire")),
                            ("Items", Tag::List(Vec::new())),
                            ("CookingTimes", Tag::IntArray(vec![0, 0, 0, 0])),
                            ("CookingTotalTimes", Tag::IntArray(vec![0, 0, 0, 0])),
                        ]),
                    );
                }
                Payload::Skull => {
                    context.block_entity(block.pos, compound([("id", string("minecraft:skull"))]));
                }
                Payload::Jukebox => {
                    context
                        .block_entity(block.pos, compound([("id", string("minecraft:jukebox"))]));
                }
                Payload::Furnace => {
                    context.block_entity(
                        block.pos,
                        compound([
                            ("id", string("minecraft:furnace")),
                            ("BurnTime", Tag::Short(0)),
                            ("CookTime", Tag::Short(0)),
                            ("CookTimeTotal", Tag::Short(0)),
                            ("Items", Tag::List(Vec::new())),
                            ("RecipesUsed", compound_tag([])),
                        ]),
                    );
                }
            }
        }
        Ok(())
    }

    /// The piece's own fields, beside the engine's `BB`/`O`/`GD`.
    fn add_additional_save_data(&self, tag: &mut Compound) {
        let spec = &self.spec;
        tag.insert("Template".into(), string(spec.template));
        tag.insert("Processors".into(), string(spec.processors));
        tag.insert("Rotation".into(), Tag::Byte(spec.rotation.index() as i8));
        tag.insert("Depth".into(), Tag::Int(spec.depth));
        tag.insert("Seed".into(), Tag::Long(spec.seed));
        tag.insert("Chests".into(), Tag::Int(spec.chests_before));
        tag.insert("Banners".into(), Tag::Int(spec.banners_before));
        tag.insert("MinY".into(), Tag::Int(spec.min_y));
        tag.insert(
            "Liquid".into(),
            Tag::Byte(match spec.liquid_settings {
                LiquidSettings::IgnoreWaterlogging => 0,
                LiquidSettings::ApplyWaterlogging => 1,
            }),
        );
    }
}

/// A saved piece's own fields, from the tag `load_piece` is given.
fn saved_spec(tag: &Compound) -> Option<Piece> {
    let template = templates::TEMPLATES
        .iter()
        .find(|template| Some(template.id) == text_of(tag, "Template").as_deref())?;
    let processors_name = text_of(tag, "Processors")?;
    let processors = pools::PROCESSOR_LISTS
        .iter()
        .find(|list| list.id == processors_name)
        .map(|list| list.id)
        // `minecraft:empty` is the pile entries' "no processors".
        .or((processors_name == "minecraft:empty").then_some("minecraft:empty"))?;
    let rotation = Rotation::from_index(int_of(tag, "Rotation").unwrap_or(0));
    let Tag::IntArray(bounds) = lookup(tag, "BB")? else {
        return None;
    };
    if bounds.len() != 6 {
        return None;
    }
    Some(Piece {
        template: template.id,
        processors,
        rotation,
        position: [bounds[0], bounds[1], bounds[2]],
        size: rotation.size(template.size),
        depth: int_of(tag, "Depth").unwrap_or(0),
        seed: match lookup(tag, "Seed")? {
            Tag::Long(value) => *value,
            _ => return None,
        },
        chests_before: int_of(tag, "Chests").unwrap_or(0),
        banners_before: int_of(tag, "Banners").unwrap_or(0),
        min_y: int_of(tag, "MinY").unwrap_or(-64),
        // Saves from before slice 9 carry no byte: every carried definition
        // is ignore_waterlogging, so absence reads as ignore, not the
        // vanilla default.
        liquid_settings: match int_of(tag, "Liquid").unwrap_or(0) {
            1 => LiquidSettings::ApplyWaterlogging,
            _ => LiquidSettings::IgnoreWaterlogging,
        },
    })
}

/// The generated state table as the game's `BlockState`s.
fn states(metadata: &dyn BlockMetadata) -> Result<Vec<BlockState>, StructureError> {
    let keys = BLOCKS
        .get()
        .ok_or_else(|| StructureError("the block keys were not registered".to_owned()))?;
    let mut out = Vec::with_capacity(templates::STATES.len());
    for (index, state) in templates::STATES.iter().enumerate() {
        let key = *keys
            .get(index)
            .ok_or_else(|| StructureError(format!("{} has no block key", state.name)))?;
        let constraints: Vec<StateConstraint> = state
            .props
            .iter()
            .map(|(name, value)| StateConstraint::new(*name, *value))
            .collect();
        let resolved = BlockState::of(metadata, key, &constraints).map_err(|error| {
            StructureError(format!("{} {:?}: {error:?}", state.name, state.props))
        })?;
        out.push(resolved);
    }
    Ok(out)
}

/// The game's structure random, as the assembly's [`runtime::Rng`].
struct ContextRandom<'a> {
    random: &'a mut dyn StructureRandom,
}

impl runtime::Rng for ContextRandom<'_> {
    fn int(&mut self, bound: i32) -> i32 {
        self.random.next_int_bound(bound)
    }

    fn float(&mut self) -> f32 {
        self.random.next_float()
    }
}

/// `PieceContext`, as the processors' [`runtime::World`].
struct ContextWorld<'a> {
    context: &'a mut dyn PieceContext,
}

impl runtime::World for ContextWorld<'_> {
    fn block(&mut self, pos: [i32; 3]) -> Option<runtime::BlockInfo> {
        let state = self.context.block(pos)?;
        let air = self.context.is_air(state);
        let solid = self.context.solid_render(state);
        let name = {
            let metadata = self.context.metadata();
            metadata.name(state.block()).ok().map(str::to_owned)?
        };
        Some(runtime::BlockInfo { name, air, solid })
    }

    fn surface(&mut self, x: i32, z: i32) -> Option<i32> {
        self.context.height(HeightmapType::WorldSurfaceWg, x, z)
    }
}

/// The structure JSON's own fields, as [`runtime::Config`].
fn decode_config(tag: &Tag) -> Option<runtime::Config> {
    let start_pool = text_of_tag(tag, "start_pool")?;
    let start_jigsaw = text_of_tag(tag, "start_jigsaw_name");
    let size = int_of_tag(tag, "size")?;
    let max_distance = int_of_tag(tag, "max_distance_from_center")?;
    let use_expansion_hack = matches!(tag.get("use_expansion_hack"), Some(Tag::Byte(1)));
    let height = tag.get("start_height")?;
    if text_of_tag(height, "type").as_deref() != Some("minecraft:uniform") {
        return None;
    }
    let low = int_of_tag(height.get("min_inclusive")?, "absolute")?;
    let high = int_of_tag(height.get("max_inclusive")?, "absolute")?;
    Some(runtime::Config {
        start_pool,
        start_jigsaw,
        size,
        start_y: (low, high),
        max_distance,
        use_expansion_hack,
        liquid_settings: LiquidSettings::decode(
            text_of_tag(tag, "liquid_settings")
                .as_deref()
                .unwrap_or_default(),
        ),
    })
}

fn string(value: &str) -> Tag {
    Tag::String(value.into())
}

/// A compound as a value.
fn compound_tag<const N: usize>(entries: [(&str, Tag); N]) -> Tag {
    Tag::Compound(compound(entries))
}

/// A compound on its own, for `PieceContext::block_entity`.
fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut out = Compound::new();
    for (name, value) in entries {
        // `Compound`'s key type is the SDK's Java string; it converts from `&str`.
        out.insert(name.into(), value);
    }
    out
}

/// A compound's entry. `Compound`'s key type is not re-exported by the API, so
/// the lookup compares the stored keys' text instead of naming one.
fn lookup<'a>(tag: &'a Compound, name: &str) -> Option<&'a Tag> {
    tag.iter()
        .find(|(key, _)| key.to_string_lossy() == name)
        .map(|(_, value)| value)
}

/// A banner's saved data: its patterns and its named, coloured display.
fn banner_nbt(banner: runtime::Banner) -> Compound {
    let patterns = banner
        .patterns()
        .iter()
        .map(|(pattern, colour)| {
            Tag::Compound(compound([
                ("pattern", string(pattern)),
                ("color", string(colour)),
            ]))
        })
        .collect();
    let mut out = compound([
        ("id", string("minecraft:banner")),
        ("patterns", Tag::List(patterns)),
    ]);
    out.insert(
        "CustomName".into(),
        string(&format!(
            r#"{{"translate":"{}","fallback":"{}","color":"{}","italic":false}}"#,
            banner.name_key(),
            banner.name(),
            banner.colour()
        )),
    );
    out
}

/// A spawner's saved data, in the shape the jar's generic `MobSpawnerProcessor`
/// writes (slice 1's defaults).
fn spawner_nbt(mob: &str) -> Compound {
    spawner_nbt_inner(mob, false, false, 16, 6, 800)
}

/// A nether spawner's saved data with its drop toggle off: the SpawnData
/// entity (potentials and next-spawn copies share it here, as upstream
/// writes both) carries `DeathLootTable=minecraft:empty`, so mobs this
/// spawner makes roll no death loot while natural mobs are untouched.
fn spawner_no_drops_nbt(mob: &str) -> Compound {
    spawner_nbt_inner(mob, false, true, 16, 6, 800)
}

/// A slice-6 spawner's saved data: `SkeletonMobSpawnerProcessor` tunes the
/// required player range to 18, max nearby entities to 8 and max spawn delay
/// to 650; `ZombieMobSpawnerProcessor` tunes max nearby entities to 8.
fn spawner_tuned_nbt(mob: &str) -> Compound {
    let (required_range, max_nearby, max_delay) = match mob {
        "minecraft:skeleton" => (18, 8, 650),
        "minecraft:zombie" => (16, 8, 800),
        _ => (16, 6, 800),
    };
    spawner_nbt_inner(mob, false, false, required_range, max_nearby, max_delay)
}

/// A tombstone spawner's saved data: its skeleton holds an iron sword in its
/// main hand (`ZombieTombstoneSpawnerProcessor` puts the sword's item-stack
/// NBT into the entity's `HandItems`).
fn spawner_sword_nbt(mob: &str) -> Compound {
    spawner_nbt_inner(mob, true, false, 16, 6, 800)
}

fn spawner_nbt_inner(
    mob: &str,
    sword: bool,
    empty_loot: bool,
    required_range: i16,
    max_nearby: i16,
    max_delay: i16,
) -> Compound {
    let entity = || {
        let mut entity = compound([("id", string(mob))]);
        if empty_loot {
            entity.insert("DeathLootTable".into(), string("minecraft:empty"));
        }
        if sword {
            entity.insert(
                "HandItems".into(),
                Tag::List(vec![Tag::Compound(compound([
                    ("id", string("minecraft:iron_sword")),
                    ("count", Tag::Byte(1)),
                ]))]),
            );
        }
        Tag::Compound(entity)
    };
    let spawn_data = || Tag::Compound(compound([("entity", entity())]));
    compound([
        ("id", string("minecraft:mob_spawner")),
        ("Delay", Tag::Short(0)),
        ("MinSpawnDelay", Tag::Short(200)),
        ("MaxSpawnDelay", Tag::Short(max_delay)),
        ("SpawnCount", Tag::Short(4)),
        ("MaxNearbyEntities", Tag::Short(max_nearby)),
        ("RequiredPlayerRange", Tag::Short(required_range)),
        ("SpawnRange", Tag::Short(4)),
        ("SpawnData", spawn_data()),
        (
            "SpawnPotentials",
            Tag::List(vec![Tag::Compound(compound([
                ("data", spawn_data()),
                ("weight", Tag::Int(1)),
            ]))]),
        ),
    ])
}

fn text_of(tag: &Compound, name: &str) -> Option<String> {
    match lookup(tag, name)? {
        Tag::String(value) => value.to_string().ok(),
        _ => None,
    }
}

fn int_of(tag: &Compound, name: &str) -> Option<i32> {
    match lookup(tag, name)? {
        Tag::Int(value) => Some(*value),
        Tag::Short(value) => Some(i32::from(*value)),
        Tag::Byte(value) => Some(i32::from(*value)),
        _ => None,
    }
}

fn text_of_tag(tag: &Tag, name: &str) -> Option<String> {
    match tag.get(name)? {
        Tag::String(value) => value.to_string().ok(),
        _ => None,
    }
}

fn int_of_tag(tag: &Tag, name: &str) -> Option<i32> {
    match tag.get(name)? {
        Tag::Int(value) => Some(*value),
        Tag::Short(value) => Some(i32::from(*value)),
        Tag::Byte(value) => Some(i32::from(*value)),
        _ => None,
    }
}

/// The commands, each usage on its own.
pub fn declare_commands(commands: &mut Vec<Command>) {
    commands.push(Command::new("betterdungeons"));
    commands.push(Command::new("betterdungeons status"));
}

/// Answer `/betterdungeons …` and take it; `Flow::Continue` for a line that is not ours.
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let invocation = event.command;
    let path: Vec<&str> = invocation.literals.iter().map(String::as_str).collect();
    let lines = match path.as_slice() {
        ["betterdungeons"] => usage(),
        ["betterdungeons", "status"] => status(),
        _ => return Flow::Continue,
    };
    for line in lines {
        let _ = host.commands().feedback(Text::literal(line));
    }
    Flow::Cancel
}

fn usage() -> Vec<String> {
    vec![format!("{MOD_ID}: /betterdungeons status")]
}

fn status() -> Vec<String> {
    let mut lines = runtime::status_lines_with(&current_settings());
    if let Some(refusal) = REFUSAL
        .lock()
        .expect("the refusal slot is not poisoned")
        .clone()
    {
        lines.push(format!("  last refusal: {refusal}"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_piece_round_trips_through_its_own_fields() {
        let spec = Piece {
            template: "betterdungeons:small_dungeon/shells/small_shell_5x5",
            processors: "betterdungeons:small_dungeon/small_dungeon_zombie",
            rotation: Rotation::Cw180,
            position: [10, -20, 30],
            size: Rotation::Cw180.size(
                templates::template("betterdungeons:small_dungeon/shells/small_shell_5x5")
                    .expect("the shell")
                    .size,
            ),
            depth: 1,
            seed: 42,
            chests_before: 1,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let piece = SmallDungeonPiece {
            spec: spec.clone(),
            states: Arc::new(Vec::new()),
        };
        let mut tag = compound([("BB", Tag::IntArray(vec![10, -20, 30, 16, -14, 36]))]);
        piece.add_additional_save_data(&mut tag);
        let restored = saved_spec(&tag).expect("a saved piece");
        assert_eq!(restored, spec);
    }

    #[test]
    fn a_config_without_a_uniform_start_height_is_refused() {
        let tag = Tag::compound([
            ("start_pool", string("betterdungeons:small_dungeon")),
            ("size", Tag::Int(10)),
            ("max_distance_from_center", Tag::Int(80)),
            (
                "start_height",
                Tag::compound([("type", string("minecraft:constant"))]),
            ),
        ]);
        assert!(decode_config(&tag).is_none());
    }

    #[test]
    fn the_carried_config_decodes_to_the_carried_cap() {
        let structure = &pools::STRUCTURE;
        let tag = Tag::compound([
            ("start_pool", string(structure.start_pool)),
            (
                "start_jigsaw_name",
                string(structure.start_jigsaw.expect("an anchor")),
            ),
            ("size", Tag::Int(structure.size)),
            (
                "start_height",
                Tag::compound([
                    ("type", string("minecraft:uniform")),
                    (
                        "min_inclusive",
                        Tag::compound([("absolute", Tag::Int(structure.start_y.0))]),
                    ),
                    (
                        "max_inclusive",
                        Tag::compound([("absolute", Tag::Int(structure.start_y.1))]),
                    ),
                ]),
            ),
            ("max_distance_from_center", Tag::Int(structure.max_distance)),
            ("use_expansion_hack", Tag::Byte(0)),
            ("liquid_settings", string(structure.liquid_settings)),
        ]);
        let config = decode_config(&tag).expect("the carried config");
        assert!(runtime::config_supported(&config));
    }

    #[test]
    fn a_spawner_carries_its_mob_in_both_fields() {
        let nbt = spawner_nbt("minecraft:skeleton");
        assert_eq!(
            text_of(&nbt, "id").as_deref(),
            Some("minecraft:mob_spawner")
        );
        let Tag::Compound(data) = lookup(&nbt, "SpawnData").expect("SpawnData") else {
            panic!("SpawnData is a compound");
        };
        let Tag::Compound(entity) = lookup(data, "entity").expect("entity") else {
            panic!("entity is a compound");
        };
        assert_eq!(text_of(entity, "id").as_deref(), Some("minecraft:skeleton"));
        let Tag::List(potentials) = lookup(&nbt, "SpawnPotentials").expect("potentials") else {
            panic!("potentials is a list");
        };
        assert_eq!(potentials.len(), 1);
    }

    #[test]
    fn a_no_drops_spawner_stamps_the_empty_loot_table_in_both_fields() {
        // `SmallNetherDungeonMobSpawner.java:94-100,141-147`: with a drop
        // toggle off, the spawner's SpawnData entity carries
        // `DeathLootTable=minecraft:empty` in both the potentials and the
        // next-spawn copy, so only mobs this spawner makes roll no loot.
        let entity_of = |nbt: &Compound, field: &str| -> Compound {
            let Tag::Compound(data) = lookup(nbt, field).expect(field) else {
                panic!("{field} is a compound");
            };
            let Tag::Compound(entity) = lookup(data, "entity").expect("entity") else {
                panic!("entity is a compound");
            };
            entity.clone()
        };
        let field = "SpawnData";
        let entity = entity_of(&spawner_no_drops_nbt("minecraft:blaze"), field);
        assert_eq!(text_of(&entity, "id").as_deref(), Some("minecraft:blaze"));
        assert_eq!(
            text_of(&entity, "DeathLootTable").as_deref(),
            Some("minecraft:empty"),
            "{field} entity carries the empty death loot table"
        );
        let plain = entity_of(&spawner_nbt("minecraft:blaze"), "SpawnData");
        assert!(
            text_of(&plain, "DeathLootTable").is_none(),
            "a plain spawner stamps no death loot table"
        );
        let nbt = spawner_no_drops_nbt("minecraft:wither_skeleton");
        let Tag::List(potentials) = lookup(&nbt, "SpawnPotentials").expect("potentials") else {
            panic!("potentials is a list");
        };
        assert_eq!(potentials.len(), 1);
        let Tag::Compound(potential) = &potentials[0] else {
            panic!("the potential is a compound");
        };
        let Tag::Compound(entity) = lookup(potential, "data").expect("data") else {
            panic!("data is a compound");
        };
        let Tag::Compound(entity) = lookup(entity, "entity").expect("entity") else {
            panic!("entity is a compound");
        };
        assert_eq!(
            text_of(entity, "id").as_deref(),
            Some("minecraft:wither_skeleton")
        );
        assert_eq!(
            text_of(entity, "DeathLootTable").as_deref(),
            Some("minecraft:empty"),
            "the potentials entity carries the empty death loot table too"
        );
    }

    #[test]
    fn a_tuned_spawner_carries_the_skeleton_processors_ranges() {
        let nbt = spawner_tuned_nbt("minecraft:skeleton");
        let short = |name: &str| match lookup(&nbt, name) {
            Some(Tag::Short(value)) => *value,
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(short("RequiredPlayerRange"), 18);
        assert_eq!(short("MaxNearbyEntities"), 8);
        assert_eq!(short("MaxSpawnDelay"), 650);
        let Tag::Compound(data) = lookup(&nbt, "SpawnData").expect("SpawnData") else {
            panic!("SpawnData is a compound");
        };
        let Tag::Compound(entity) = lookup(data, "entity").expect("entity") else {
            panic!("entity is a compound");
        };
        assert_eq!(text_of(entity, "id").as_deref(), Some("minecraft:skeleton"));
    }

    #[test]
    fn a_tombstone_spawner_carries_its_sword() {
        let nbt = spawner_sword_nbt("minecraft:skeleton");
        let Tag::Compound(data) = lookup(&nbt, "SpawnData").expect("SpawnData") else {
            panic!("SpawnData is a compound");
        };
        let Tag::Compound(entity) = lookup(data, "entity").expect("entity") else {
            panic!("entity is a compound");
        };
        assert_eq!(text_of(entity, "id").as_deref(), Some("minecraft:skeleton"));
        let Tag::List(hand) = lookup(entity, "HandItems").expect("HandItems") else {
            panic!("HandItems is a list");
        };
        assert_eq!(hand.len(), 1);
        let Tag::Compound(sword) = &hand[0] else {
            panic!("the held item is a compound");
        };
        assert_eq!(
            text_of(sword, "id").as_deref(),
            Some("minecraft:iron_sword")
        );
    }

    #[test]
    fn a_banner_carries_its_patterns_and_name() {
        let nbt = banner_nbt(runtime::Banner::Zombie);
        let Tag::List(patterns) = lookup(&nbt, "patterns").expect("patterns") else {
            panic!("patterns is a list");
        };
        assert_eq!(patterns.len(), 6);
        let name = text_of(&nbt, "CustomName").expect("a name");
        assert!(
            name.contains("betterdungeons.small_dungeon.banner.zombie"),
            "{name}"
        );
        assert!(name.contains("Foul Banner"), "{name}");
    }

    #[test]
    fn a_spider_piece_round_trips_through_its_own_fields() {
        let spec = spider::sample_pieces()[0].clone();
        assert_eq!(spec.kind, spider::Kind::BigTunnel);
        let piece = SpiderPiece {
            spec: spec.clone(),
            states: Arc::new(Vec::new()),
        };
        let bounds = spec.bounds;
        let mut tag = compound([(
            "BB",
            Tag::IntArray(vec![
                bounds.min[0],
                bounds.min[1],
                bounds.min[2],
                bounds.max[0],
                bounds.max[1],
                bounds.max[2],
            ]),
        )]);
        piece.add_additional_save_data(&mut tag);
        let restored = saved_spider_spec(&tag).expect("a saved spider piece");
        assert_eq!(restored, spec);
    }

    #[test]
    fn the_carried_spider_height_decodes_and_a_constant_is_refused() {
        let tag = Tag::compound([(
            "start_height",
            Tag::compound([
                ("type", string("minecraft:uniform")),
                ("min_inclusive", Tag::compound([("absolute", Tag::Int(70))])),
                ("max_inclusive", Tag::compound([("absolute", Tag::Int(71))])),
            ]),
        )]);
        let range = decode_spider_height(&tag).expect("the carried range");
        assert!(spider::start_height_supported(range));
        let constant = Tag::compound([(
            "start_height",
            Tag::compound([("type", string("minecraft:constant"))]),
        )]);
        assert!(decode_spider_height(&constant).is_none());
    }
}
