//! The Bumblezone for Horizon 26.3 — the one `impl Hooks` at the crate root.
//!
//! Slice 1 registers the dimension the jar declares (`the_bumblezone:the_bumblezone`)
//! and its two Java-named ids (`the_bumblezone:chunk_generator`,
//! `the_bumblezone:biome_source`) with the jar's `dimension_type` values. All pure
//! values, deterministic answers and the readout text live in [`runtime`]; this
//! file is only typed glue to the SDK.
//!
//! Slice 0.1.1 carries the jar's nine `worldgen/biome` definitions as authored
//! 26.3 data and composes the seven `BzBiomeSource` layer families in pure
//! logic, so the source answers mod biomes instead of vanilla stand-ins.
//! Slice 0.1.2 adds those nine biomes' mob spawner lists as authored values and a
//! `/the_bumblezone spawners <biome:id>` readout parsed in game. Slice 0.1.4 adds
//! their climate and effect colours plus the `spawn_costs` overlay, read out by
//! `/the_bumblezone biome <biome:id>`; 0.1.5 adds `/the_bumblezone biome-decoded
//! <biome:id>` (the game's decoded biome view) and 0.1.6 adds
//! `/the_bumblezone spawners-decoded <biome:id>` (the decoded spawner table).
//! The Java terrain shape and configured features remain measured gaps
//! (`blocked(configured-feature-not-registered)`, `blocked(level_reset:R11)`);
//! `notes.md` records both with their symbols.
use mod_api::{
    self, AddPackFindersEvent, BiomeSource, BlockKey, BlockMetadata, BoundingBox, ChunkAccess,
    ChunkGenerator, Command, CommandArgumentValue, Compound, DimensionSettings, Flow,
    FoundStructure, GenerationContext, HeightmapType, Hooks, HostSide, Identifier,
    PackRegistration, PackType, PieceContext, RegisterCommandsEvent, Registrar,
    RegistrationContext, RunModCommandEvent, ServerHost, StructureError, StructurePiece,
    StructureRandom, StructureType, Tag, Text, VanillaStages,
};
use std::sync::Arc;

mod runtime;

/// The mod's biome source id. Its `possible_biomes` names the nine biomes the
/// package carries as authored 26.3 data (`runtime::BIOMES`), and `noise_biome`
/// answers one of them through the deterministic `BzBiomeSource` layer stack.
#[derive(Default)]
struct BzBiomeSource;

impl BiomeSource for BzBiomeSource {
    fn possible_biomes(&self) -> Vec<String> {
        runtime::BIOMES.iter().map(|id| (*id).to_owned()).collect()
    }

    fn noise_biome(&self, quart: [i32; 3], seed: i64) -> u16 {
        runtime::biome_index(quart, seed)
    }
}

/// The registered generator. The jar's `BzChunkGenerator` builds the
/// Bumblezone's honeycomb terrain from `bz_noise_settings`; this port builds it
/// one layer family at a time. The layers so far are `final_density`
/// ([`runtime::final_density`]): its pure-y terms, the floor and ceiling
/// gradients (each moved by its own octave noise) and the Java
/// `biome_function` term ([`runtime::biome_function`]), clamped as the density
/// function declares. Both solid runs of every column are written with the
/// noise settings' default block. The level's surface stage then applies the
/// jar's `surface_rule` - carried as the 26.3 material rule
/// `the_bumblezone:bz_surface_rule` - over those runs, because
/// [`BzChunkGenerator::vanilla_stages`] asks for it.
struct BzChunkGenerator {
    default_block: BlockKey,
}

impl ChunkGenerator for BzChunkGenerator {
    fn build_terrain(&self, chunk: &mut dyn ChunkAccess) {
        // Resolve the state once per chunk, before the writing loop.
        let solid_block = chunk.state(self.default_block);
        let pos = chunk.pos();
        let min_y = chunk.min_y();
        let max_y = min_y + chunk.height() - 1;
        let seed = chunk.seed();
        let noise = runtime::TerrainNoise::new(seed);
        let min_x = pos.x * 16;
        let min_z = pos.z * 16;
        for x in 0..16 {
            for z in 0..16 {
                let (block_x, block_z) = (min_x + x, min_z + z);
                let biome_term = runtime::biome_function(block_x, block_z, seed);
                let column = runtime::ColumnTerrain::at(block_x, block_z, &noise, biome_term);
                for y in min_y..=max_y {
                    if column.solid(y) {
                        chunk.set_block([block_x, y, block_z], solid_block);
                    }
                }
            }
        }
    }

    fn vanilla_stages(&self) -> VanillaStages {
        terrain_stages()
    }
}

/// The vanilla stages the Bumblezone level runs over the port's terrain: the
/// surface stage paints the jar's material rule, and the FEATURES stage runs
/// the biomes' placed features (hive_pillar's step 0 carries the port's
/// `beehive_beeswax_boundaries`). Carvers and structures stay off: the jar's
/// biomes declare no carvers, and the BZ generator has no structure stages yet.
fn terrain_stages() -> VanillaStages {
    // The jar's surface rule is the level's material rule
    // (`data/the_bumblezone/worldgen/material_rule/bz_surface_rule.json`,
    // carried from the jar's values) and the noise settings that name it are
    // carried too, so the vanilla surface stage paints this terrain.
    VanillaStages {
        surface: true,
        features: true,
        ..VanillaStages::default()
    }
}

/// The jar's `beehive_beeswax_boundaries` feature type: it writes the mod's
/// beehive beeswax across the level's bottom seven and top six layers, over
/// the 16x16 area of the feature's origin, thinning the rows away from the
/// edge with the jar's own per-row chance. The rows and the chance are pure
/// logic in [`runtime`]; this struct is the typed glue. The jar's own feature
/// adds `origin.y` to the absolute layer index, which double-counts the origin
/// during decoration (it starts at y 0) and puts the write out of bounds from
/// a command at another height; this port writes the absolute level layers.
struct BzBeeswaxBoundaries {
    wax: BlockKey,
}

impl mod_api::FeatureType for BzBeeswaxBoundaries {
    fn place(
        &self,
        context: &mut dyn mod_api::FeatureContext,
        origin: [i32; 3],
    ) -> Result<bool, mod_api::FeatureError> {
        let (Some(min_y), Some(max_y)) = (context.min_y(), context.max_y()) else {
            return Ok(false);
        };
        let wax = context.state(self.wax);
        for (y, diff) in runtime::wax_boundary_layers(min_y, max_y) {
            for x in 0..16 {
                for z in 0..16 {
                    let written = match runtime::wax_layer_threshold(diff) {
                        None => true,
                        Some(threshold) => threshold < context.random().next_float(),
                    };
                    if written {
                        let pos = [origin[0] + x, y, origin[2] + z];
                        context.set_block(pos, wax, mod_api::BlockUpdateFlags::NONE);
                    }
                }
            }
        }
        Ok(true)
    }
}

/// The temple's materials as the host registry resolves them once at startup.
#[derive(Clone, Copy, Debug)]
struct TempleMaterials {
    honey_block: BlockKey,
    honeycomb_block: BlockKey,
    red_glass: BlockKey,
    orange_glass: BlockKey,
    yellow_glass: BlockKey,
}

impl TempleMaterials {
    fn key(self, material: runtime::TempleMaterial) -> BlockKey {
        match material {
            runtime::TempleMaterial::HoneyBlock => self.honey_block,
            runtime::TempleMaterial::HoneycombBlock => self.honeycomb_block,
            runtime::TempleMaterial::RedGlass => self.red_glass,
            runtime::TempleMaterial::OrangeGlass => self.orange_glass,
            runtime::TempleMaterial::YellowGlass => self.yellow_glass,
        }
    }
}

/// The three material slots of one regenerated layout, resolved once.
#[derive(Clone, Copy, Debug)]
struct LayoutMaterials {
    primary: BlockKey,
    secondary: BlockKey,
    accent: BlockKey,
}

impl LayoutMaterials {
    fn key(self, kind: runtime::BlockKind) -> BlockKey {
        match kind {
            runtime::BlockKind::Primary => self.primary,
            runtime::BlockKind::Secondary => self.secondary,
            runtime::BlockKind::Accent => self.accent,
        }
    }
}

/// The materials one piece writes with: the temple's five, or a regenerated
/// layout's three.
#[derive(Clone, Copy, Debug)]
enum PieceMaterials {
    Temple(TempleMaterials),
    Regenerated(LayoutMaterials),
}

/// The jar's structure type is a Java class (`GenericOptimizedStructure` for
/// every carried structure but `honey_cave_room`, which has its own): one
/// template at a start height. This Rust type answers the carried declarations:
/// it reads each structure JSON's own config for its start height and
/// heightmap projection, finds the start column of the chunk and lays one piece
/// of the port's regenerated layout. The templates themselves are ARR art and
/// are not carried (`notes.md` records the gap); the game's spacing, biome and
/// terrain-adaptation checks around the start stay its own.
struct BzStructureType {
    temple: TempleMaterials,
    /// One resolved material set per `runtime::LAYOUTS` entry, in its order.
    layouts: Vec<LayoutMaterials>,
}

impl BzStructureType {
    fn layout_materials(&self, id: &str) -> Option<LayoutMaterials> {
        let index = runtime::LAYOUTS.iter().position(|spec| spec.id == id)?;
        self.layouts.get(index).copied()
    }

    /// The piece's box and materials for one carried structure id.
    fn piece_box(&self, id: &str) -> Result<([i32; 3], PieceMaterials), StructureError> {
        if id == "the_bumblezone:hive_temple" {
            return Ok((runtime::TEMPLE_SIZE, PieceMaterials::Temple(self.temple)));
        }
        let materials = self
            .layout_materials(id)
            .ok_or_else(|| StructureError(format!("{id} has no registered layout")))?;
        let size = runtime::structure_template_size(id)
            .ok_or_else(|| StructureError(format!("{id} has no carried template census")))?;
        Ok((size, PieceMaterials::Regenerated(materials)))
    }
}

impl StructureType for BzStructureType {
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let config = context.config();
        let pool = config_text(&config, "start_pool")?;
        let id = runtime::structure_id_for_pool(&pool)?;
        let (size, materials) = self.piece_box(id).ok()?;
        let start_height = config_start_height(&config);
        let heightmap = config_heightmap(&config);
        let offset = start_height.map_or(0, |height| height.sample(context.random()));
        // The jar's structures either start at an absolute height, or project
        // the start onto a heightmap and add the offset (vanilla's
        // `project_start_to_heightmap`): only the projected case adds terrain.
        let y = if runtime::structure_project_heightmap(id).is_some() {
            let chunk = context.chunk();
            let surface = context.base_height(chunk.x * 16, chunk.z * 16, heightmap);
            surface + offset
        } else {
            offset
        };
        let chunk = context.chunk();
        let origin = [
            chunk.x * 16,
            y.clamp(context.min_y(), context.max_y() - size[1]),
            chunk.z * 16,
        ];
        let seed = context.random().next_long() as u64;
        Some(FoundStructure {
            position: origin,
            pieces: vec![Arc::new(BzStructurePiece {
                origin,
                seed,
                size,
                structure: id,
                materials,
            })],
        })
    }

    fn load_piece(
        &self,
        _metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let origin = saved_position(tag, "origin")?;
        let seed = match tag.get(&"seed".into()) {
            Some(Tag::Long(value)) => *value as u64,
            _ => return Err(StructureError("missing or invalid saved seed".into())),
        };
        let saved = saved_text(tag, "structure")?;
        let structure = runtime::structure_id(&saved)
            .ok_or_else(|| StructureError(format!("saved structure {saved} is not carried")))?;
        let (size, materials) = self.piece_box(structure)?;
        Ok(Arc::new(BzStructurePiece {
            origin,
            seed,
            size,
            structure,
            materials,
        }))
    }
}

/// One piece of a carried structure: the port's regenerated layout at `origin`,
/// rebuilt exactly from `seed`.
#[derive(Debug)]
struct BzStructurePiece {
    origin: [i32; 3],
    seed: u64,
    size: [i32; 3],
    structure: &'static str,
    materials: PieceMaterials,
}

impl StructurePiece for BzStructurePiece {
    fn bounding_box(&self) -> BoundingBox {
        BoundingBox::new(
            self.origin,
            [
                self.origin[0] + self.size[0] - 1,
                self.origin[1] + self.size[1] - 1,
                self.origin[2] + self.size[2] - 1,
            ],
        )
    }

    fn post_process(&self, context: &mut dyn PieceContext) -> Result<(), StructureError> {
        match self.materials {
            PieceMaterials::Temple(materials) => {
                for block in runtime::hive_temple(self.origin, self.seed) {
                    let state = context.state(materials.key(block.material));
                    context.set_block(block.pos, state);
                }
            }
            PieceMaterials::Regenerated(materials) => {
                let blocks = runtime::regenerated(self.structure, self.origin, self.seed)
                    .ok_or_else(|| StructureError(format!("{} has no layout", self.structure)))?;
                for block in blocks {
                    let state = context.state(materials.key(block.kind));
                    context.set_block(block.pos, state);
                }
            }
        }
        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        tag.insert("origin".into(), Tag::IntArray(self.origin.to_vec()));
        tag.insert("seed".into(), Tag::Long(self.seed as i64));
        tag.insert("structure".into(), Tag::String(self.structure.into()));
    }
}

/// A structure's `start_height`, as the jar declares it: one absolute value or
/// a uniform range (vanilla's `HeightProvider`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartHeight {
    Absolute(i32),
    Uniform { min: i32, max: i32 },
}

impl StartHeight {
    /// `HeightProvider.sample`: the absolute value; a uniform range draws from
    /// the start's own random, both bounds inclusive.
    fn sample(self, random: &mut dyn StructureRandom) -> i32 {
        match self {
            Self::Absolute(value) => value,
            Self::Uniform { min, max } => min + random.next_int_bound(max - min + 1),
        }
    }
}

/// One JSON integer as the narrowest NBT integer tag (`json_to_tag` tries
/// byte, short, then int), so every integer variant is read.
fn integer(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Byte(value) => Some(i32::from(*value)),
        Tag::Short(value) => Some(i32::from(*value)),
        Tag::Int(value) => Some(*value),
        Tag::Long(value) => i32::try_from(*value).ok(),
        _ => None,
    }
}

/// The structure config's `start_height`, as the jar declares it: an absolute
/// value, or vanilla's uniform range of two absolute bounds.
fn config_start_height(config: &Tag) -> Option<StartHeight> {
    let height = config.get("start_height")?;
    if let Some(absolute) = height.get("absolute") {
        return integer(absolute).map(StartHeight::Absolute);
    }
    let min = integer(height.get("min_inclusive")?.get("absolute")?)?;
    let max = integer(height.get("max_inclusive")?.get("absolute")?)?;
    Some(StartHeight::Uniform { min, max })
}

/// The structure config's `project_start_to_heightmap`, as the pin's heightmap
/// kinds name it; an unknown or absent value keeps the surface heightmap the
/// jar uses.
fn config_heightmap(config: &Tag) -> HeightmapType {
    let name = match config.get("project_start_to_heightmap") {
        Some(Tag::String(name)) => name.to_string().ok(),
        _ => None,
    };
    match name.as_deref() {
        Some("WORLD_SURFACE") => HeightmapType::WorldSurface,
        Some("OCEAN_FLOOR_WG") => HeightmapType::OceanFloorWg,
        Some("OCEAN_FLOOR") => HeightmapType::OceanFloor,
        Some("MOTION_BLOCKING") => HeightmapType::MotionBlocking,
        Some("MOTION_BLOCKING_NO_LEAVES") => HeightmapType::MotionBlockingNoLeaves,
        _ => HeightmapType::WorldSurfaceWg,
    }
}

/// A saved three-integer position.
fn saved_position(tag: &Compound, key: &str) -> Result<[i32; 3], StructureError> {
    match tag.get(&key.into()) {
        Some(Tag::IntArray(values)) if values.len() == 3 => Ok([values[0], values[1], values[2]]),
        _ => Err(StructureError(format!("missing or invalid saved {key}"))),
    }
}

/// A saved string.
fn saved_text(tag: &Compound, key: &str) -> Result<String, StructureError> {
    let Some(Tag::String(value)) = tag.get(&key.into()) else {
        return Err(StructureError(format!("missing or invalid saved {key}")));
    };
    value
        .to_string()
        .map_err(|error| StructureError(error.to_string()))
}

/// One string field of a structure config, as the jar's JSON declared it.
fn config_text(config: &Tag, key: &str) -> Option<String> {
    match config.get(key)? {
        Tag::String(value) => value.to_string().ok(),
        _ => None,
    }
}

/// The jar's `dimension_type`, field for field where the SDK has a field.
///
/// The jar's `fixed_time: 6000` has no value field here: `has_fixed_time` plus
/// `day_cycle: "none"` keeps the clock still (the exact 6000 is recorded in
/// `notes.md`). `effects`, `natural` and the `main_biomes`/`blob_biomes` tags
/// have no counterpart on `DimensionSettings`.
fn settings() -> DimensionSettings {
    let v = runtime::dimension_values();
    DimensionSettings {
        min_y: v.min_y,
        height: v.height,
        logical_height: v.logical_height,
        has_skylight: v.has_skylight,
        has_ceiling: v.has_ceiling,
        ambient_light: v.ambient_light,
        coordinate_scale: v.coordinate_scale,
        monster_spawn_block_light_limit: v.monster_spawn_block_light_limit,
        monster_spawn_light_level: v.monster_spawn_light_level,
        can_start_raid: v.can_start_raid,
        respawn_anchor_works: v.respawn_anchor_works,
        piglins_zombify: v.piglins_zombify,
        has_fixed_time: v.fixed_time > 0,
        day_cycle: "none".to_owned(),
        // `bed_works: true`: sleep at night and set the respawn point, as the Overworld.
        bed_can_sleep: "when_dark".to_owned(),
        bed_can_set_spawn: "always".to_owned(),
        water_evaporates: v.ultrawarm,
        generator: runtime::CHUNK_GENERATOR_ID.to_owned(),
        noise_settings: runtime::NOISE_SETTINGS_ID.to_owned(),
        biome: "minecraft:plains".to_owned(),
        mod_biome_source: Some(runtime::BIOME_SOURCE_ID.to_owned()),
        infiniburn: "#minecraft:infiniburn_overworld".to_owned(),
        ..DimensionSettings::default()
    }
}

/// Once at startup: the source and generator first, then the level that names
/// both, then the two structure types the carried declarations name. The short
/// names are namespaced by the registrar to the jar's ids.
pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        r.register_biome_source("biome_source", BzBiomeSource);
        let default_block = r.block_key(runtime::TERRAIN_DEFAULT_BLOCK);
        r.register_chunk_generator("chunk_generator", BzChunkGenerator { default_block });
        r.register_dimension("the_bumblezone", settings());
    }
    let temple = TempleMaterials {
        honey_block: r.block_key("minecraft:honey_block"),
        honeycomb_block: r.block_key("minecraft:honeycomb_block"),
        red_glass: r.block_key("minecraft:red_stained_glass"),
        orange_glass: r.block_key("minecraft:orange_stained_glass"),
        yellow_glass: r.block_key("minecraft:yellow_stained_glass"),
    };
    let layouts: Vec<LayoutMaterials> = runtime::LAYOUTS
        .iter()
        .map(|spec| LayoutMaterials {
            primary: r.block_key(spec.primary),
            secondary: r.block_key(spec.secondary),
            accent: r.block_key(spec.accent),
        })
        .collect();
    r.register_structure_type(
        runtime::STRUCTURE_TYPE_ID,
        BzStructureType {
            temple,
            layouts: layouts.clone(),
        },
    );
    // `honey_cave_room` is the one carried structure on a Java type of its own.
    r.register_structure_type(
        runtime::HONEY_CAVE_ROOM_TYPE_ID,
        BzStructureType { temple, layouts },
    );
    // The one feature type this port implements; its configured feature is the
    // bundled worldgen pack's `worldgen/feature/beehive_beeswax_boundaries.json`.
    #[cfg(not(target_arch = "wasm32"))]
    {
        let wax = r.block_key("the_bumblezone:beehive_beeswax");
        r.register_feature_type(
            "beehive_beeswax_boundaries",
            Vec::new(),
            BzBeeswaxBoundaries { wax },
        );
    }
}

/// Plain usages, with no optional `[…]` group: the engine drops a usage whose
/// arguments are optional, so a single `[x]` form would never be in the tree.
pub fn register_commands(event: &mut RegisterCommandsEvent<'_>) {
    event
        .commands
        .push(Command::new("the_bumblezone dimension"));
    event.commands.push(Command::new(
        "the_bumblezone dimension <x:integer> <y:integer> <z:integer> <seed:integer>",
    ));
    event
        .commands
        .push(Command::new("the_bumblezone spawners <biome:id>"));
    event
        .commands
        .push(Command::new("the_bumblezone features <biome:id>"));
    event
        .commands
        .push(Command::new("the_bumblezone biome <biome:id>"));
    event
        .commands
        .push(Command::new("the_bumblezone biome-decoded <biome:id>"));
    event
        .commands
        .push(Command::new("the_bumblezone spawners-decoded <biome:id>"));
    event.commands.push(Command::new(
        "the_bumblezone biome-tag <biome:id> <tag:text>",
    ));
    event
        .commands
        .push(Command::new("the_bumblezone structure <structure:id>"));
}

/// Answer only our own `dimension`, `spawners`, `features`, `biome`,
/// `biome-decoded`, `spawners-decoded`, `biome-tag` and `structure` usages; let
/// everything else through.
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    const NAME: &str = "the_bumblezone";
    if event.command.literals.first().map(String::as_str) != Some(NAME) {
        return Flow::Continue;
    }
    let line = match event.command.literals.get(1).map(String::as_str) {
        Some("dimension") => {
            let mut line = runtime::status_line();
            if let (
                Some(CommandArgumentValue::Integer(x)),
                Some(CommandArgumentValue::Integer(y)),
                Some(CommandArgumentValue::Integer(z)),
                Some(CommandArgumentValue::Integer(seed)),
            ) = (
                event.command.argument("x"),
                event.command.argument("y"),
                event.command.argument("z"),
                event.command.argument("seed"),
            ) {
                let index = runtime::biome_index([*x >> 2, *y >> 2, *z >> 2], i64::from(*seed));
                line.push_str(&format!(
                    " | biome {} ({index})",
                    runtime::BIOMES[usize::from(index)]
                ));
            }
            line
        }
        Some("spawners") => {
            // The `id` usage kind delivers a free `namespace:path` identifier as
            // its canonical String (not `CommandArgumentValue::Id`, which is for
            // `resource:<registry>` arguments that must name a held id).
            let Some(CommandArgumentValue::String(biome)) = event.command.argument("biome") else {
                return Flow::Continue;
            };
            runtime::spawners_line(biome)
        }
        Some("features") => {
            let Some(CommandArgumentValue::String(biome)) = event.command.argument("biome") else {
                return Flow::Continue;
            };
            runtime::features_line(biome)
        }
        Some("biome") => {
            let Some(CommandArgumentValue::String(biome)) = event.command.argument("biome") else {
                return Flow::Continue;
            };
            // Two feedback lines: the climate/effects contract and the
            // spawn-cost overlay, each parsed by the in-game leg.
            for line in [runtime::biome_line(biome), runtime::costs_line(biome)] {
                let _ = host.commands().feedback(Text::literal(line));
            }
            return Flow::Cancel;
        }
        Some("biome-decoded") => {
            let Some(CommandArgumentValue::String(biome)) = event.command.argument("biome") else {
                return Flow::Continue;
            };
            // The game's own decode of the authored biome JSON, read through the
            // Bumblezone level's biome table (`LevelRef::biome_properties` and
            // `biome_effects`): the same values `biome` prints from this port's
            // compiled contract, but answered by the 26.3 decoder.
            let level = host.levels().list_levels().into_iter().find(|level| {
                level.dimension().id(&*host).as_deref() == Some(runtime::DIMENSION_ID)
            });
            let decoded = match level {
                Some(level) => match (
                    level.biome_properties(&*host, biome),
                    level.biome_effects(&*host, biome),
                ) {
                    (Some(properties), Some(effects)) => Ok(runtime::DecodedBiome {
                        temperature: properties.temperature,
                        downfall: properties.downfall,
                        has_precipitation: properties.has_precipitation,
                        frozen: properties.frozen,
                        sky: effects.sky,
                        fog: effects.fog,
                        water: effects.water,
                        water_fog: effects.water_fog,
                    }),
                    _ => Err(runtime::DecodeGap::UnknownBiome),
                },
                None => Err(runtime::DecodeGap::LevelUnavailable),
            };
            let line = runtime::decoded_line(biome, decoded);
            let _ = host.commands().feedback(Text::literal(line));
            return Flow::Cancel;
        }
        Some("spawners-decoded") => {
            let Some(CommandArgumentValue::String(biome)) = event.command.argument("biome") else {
                return Flow::Continue;
            };
            // The game's own decode of the authored spawner lists, read through
            // the Bumblezone level's biome table (`LevelRef::biome_spawners`):
            // the same numbers `spawners` prints from this port's compiled
            // contract, but answered by the 26.3 decoder after it parsed the
            // authored `natural_mob_spawns` argument.
            let level = host.levels().list_levels().into_iter().find(|level| {
                level.dimension().id(&*host).as_deref() == Some(runtime::DIMENSION_ID)
            });
            let decoded = match level {
                Some(level) => match level.biome_spawners(&*host, biome) {
                    Some(categories) => {
                        let mut plain = Vec::new();
                        for category in categories {
                            let mut entries = Vec::new();
                            for entry in category.entries {
                                entries.push(runtime::DecodedSpawnEntry {
                                    entity: entry.entity,
                                    weight: entry.weight,
                                    min: entry.min,
                                    max: entry.max,
                                    constant: entry.constant,
                                });
                            }
                            plain.push(runtime::DecodedSpawnCategory {
                                category: category.category,
                                entries,
                            });
                        }
                        Ok(plain)
                    }
                    None => Err(runtime::DecodeGap::UnknownBiome),
                },
                None => Err(runtime::DecodeGap::LevelUnavailable),
            };
            let line = runtime::spawners_decoded_line(biome, decoded);
            let _ = host.commands().feedback(Text::literal(line));
            return Flow::Cancel;
        }
        Some("biome-tag") => {
            let Some(CommandArgumentValue::String(biome)) = event.command.argument("biome") else {
                return Flow::Continue;
            };
            let Some(CommandArgumentValue::String(tag)) = event.command.argument("tag") else {
                return Flow::Continue;
            };
            // Whether the level's live tag tables put the biome in the tag
            // (`LevelRef::biome_in_tag`): the tags this package carries are
            // merged with vanilla's and every other pack's, so the answer is
            // the game's, not this port's compiled mirror.
            let level = host.levels().list_levels().into_iter().find(|level| {
                level.dimension().id(&*host).as_deref() == Some(runtime::DIMENSION_ID)
            });
            let member = match level {
                Some(level) => {
                    let answer = level.biome_in_tag(&*host, biome, tag);
                    answer.ok_or(runtime::DecodeGap::UnknownBiome)
                }
                None => Err(runtime::DecodeGap::LevelUnavailable),
            };
            let line = runtime::biome_tag_line(biome, tag, member);
            let _ = host.commands().feedback(Text::literal(line));
            return Flow::Cancel;
        }
        Some("structure") => {
            let argument = event.command.argument("structure");
            let Some(CommandArgumentValue::String(structure)) = argument else {
                return Flow::Continue;
            };
            let _ = host
                .commands()
                .feedback(Text::literal(runtime::structure_line(structure)));
            // The tag row is the game's answer, not the compiled mirror: ask
            // the Bumblezone level's biome tag tables for every carried biome.
            if let Some(tag) = runtime::structure_tag(structure) {
                let level = host.levels().list_levels().into_iter().find(|level| {
                    level.dimension().id(&*host).as_deref() == Some(runtime::DIMENSION_ID)
                });
                let mut answers: Vec<(&str, Option<bool>)> = Vec::new();
                for biome in runtime::BIOMES {
                    let answer = match &level {
                        Some(level) => level.biome_in_tag(&*host, biome, tag),
                        None => None,
                    };
                    answers.push((biome, answer));
                }
                let line = runtime::structure_tag_line(tag, &answers);
                let _ = host.commands().feedback(Text::literal(line));
            }
            return Flow::Cancel;
        }
        _ => return Flow::Continue,
    };
    let _ = host.commands().feedback(Text::literal(line));
    Flow::Cancel
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _context: &RegistrationContext) {
        register(r);
    }

    fn add_pack_finders(&self, _host: HostSide<'_>, event: &mut AddPackFindersEvent<'_>) {
        // The Bumblezone's worldgen values (its material rule and the noise
        // settings that name it) travel as a bundled data pack: a generator
        // reads them from the world's data packs, and this is the API that
        // registers one. It overrides no vanilla id.
        const PACK: &str = "the_bumblezone:data/the_bumblezone/worldgen_pack";
        let Ok(location) = Identifier::parse(PACK) else {
            return;
        };
        let mut pack = PackRegistration::new(
            location,
            PackType::ServerData,
            Text::literal("The Bumblezone worldgen"),
        );
        pack.always_active = true;
        pack.hidden = true;
        let _ = event.packs.add_pack_finders(pack);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        register_commands(event);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        run_command(host, event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registered_settings_pass_the_sdks_own_validation() {
        let actual = settings();
        assert_eq!(actual.invalid_field(), None);
        assert_eq!(actual.invalid_biome_source(), None);
    }

    #[test]
    fn the_settings_are_the_jars_dimension_type() {
        let actual = settings();
        let v = runtime::dimension_values();
        assert_eq!(actual.min_y, 0);
        assert_eq!(actual.height, 256);
        assert_eq!(actual.logical_height, 256);
        assert!(!actual.has_skylight);
        assert!(actual.has_ceiling);
        assert_eq!(actual.ambient_light, v.ambient_light);
        assert_eq!(actual.coordinate_scale, 4.0);
        assert_eq!(actual.monster_spawn_light_level, (11, 11));
        assert_eq!(actual.monster_spawn_block_light_limit, 12);
        assert!(!actual.can_start_raid);
        assert!(!actual.respawn_anchor_works);
        assert!(!actual.piglins_zombify);
        assert!(actual.has_fixed_time);
        assert_eq!(actual.generator, runtime::CHUNK_GENERATOR_ID);
        assert_eq!(actual.noise_settings, runtime::NOISE_SETTINGS_ID);
        assert_eq!(
            actual.mod_biome_source.as_deref(),
            Some(runtime::BIOME_SOURCE_ID)
        );
    }

    #[test]
    fn the_generator_runs_the_biomes_decoration() {
        // The level runs the FEATURES status (the biomes' placed features)
        // only when the generator asks for it; the carried placed feature in
        // hive_pillar's step 0 is proved in game in the e2e's decoration leg.
        let stages = terrain_stages();
        assert!(stages.surface, "the surface rule stage stays on");
        assert!(
            stages.features,
            "the biomes' placed features run at the FEATURES status"
        );
        assert!(!stages.carvers, "the jar declares no carvers");
        assert!(
            !stages.structures,
            "the BZ generator has no structure stages yet"
        );
    }

    #[test]
    fn the_source_lists_the_jars_nine_biomes() {
        let source = BzBiomeSource;
        let biomes = source.possible_biomes();
        let want: Vec<String> = runtime::BIOMES.iter().map(|id| (*id).to_owned()).collect();
        assert_eq!(biomes, want);
        assert!(biomes.iter().all(|id| id.starts_with("the_bumblezone:")));
        for quart in [[0, 16, 0], [5, -8, 2]] {
            let index = source.noise_biome(quart, 20_261_105);
            assert!(usize::from(index) < biomes.len());
            assert!(biomes[usize::from(index)].starts_with("the_bumblezone:"));
        }
    }

    #[test]
    fn the_probed_cell_readout_names_a_mod_biome() {
        // Mirrors the in-game leg: `ctl chat "/the_bumblezone dimension 0 8 0 20261105"`.
        let index = runtime::biome_index([0 >> 2, 8 >> 2, 0 >> 2], 20_261_105);
        let id = runtime::BIOMES[usize::from(index)];
        assert!(
            id.starts_with("the_bumblezone:"),
            "the probed cell must name a mod biome, got {id}"
        );
    }

    #[test]
    fn the_readouts_are_declared_as_plain_usages() {
        let mut commands = Vec::new();
        let mut event = RegisterCommandsEvent {
            commands: &mut commands,
        };
        register_commands(&mut event);
        let usages: Vec<&str> = commands.iter().map(|c| c.usage.as_str()).collect();
        assert_eq!(
            usages,
            vec![
                "the_bumblezone dimension",
                "the_bumblezone dimension <x:integer> <y:integer> <z:integer> <seed:integer>",
                "the_bumblezone spawners <biome:id>",
                "the_bumblezone features <biome:id>",
                "the_bumblezone biome <biome:id>",
                "the_bumblezone biome-decoded <biome:id>",
                "the_bumblezone spawners-decoded <biome:id>",
                "the_bumblezone biome-tag <biome:id> <tag:text>",
                "the_bumblezone structure <structure:id>",
            ]
        );
        assert!(usages.iter().all(|usage| !usage.contains('[')));
        // The id usages take a namespaced biome id, delivered as a String and
        // parsed by `run_command`; the in-game leg asserts the game-side reply.
        assert!(usages[2].ends_with("<biome:id>"));
        assert!(usages[3].ends_with("<biome:id>"));
    }
}
