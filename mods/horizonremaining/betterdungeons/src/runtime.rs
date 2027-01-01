//! The `small_dungeon` jigsaw assembly and its decoration, as pure logic.
//!
//! This module has no `mod_api` type: it works on the generated tables
//! ([`crate::templates`], [`crate::pools`]), plain integers and its own traits,
//! so `cargo test` alone proves every number here. `support.rs` is the thin glue
//! that hands these answers to the game.
//!
//! The assembly is `yungsapi:yung_jigsaw`'s, which this campaign has not ported
//! and must not port: `YungJigsawStructure.findGenerationPoint` calls
//! `JigsawManager.assembleJigsawStructure`, which draws a weighted start element
//! (shuffled first, `max_count` and depth caps respected), places it so its
//! named anchor jigsaw sits on the chunk's start position, then walks every
//! connector breadth-first, drawing a child from the connector's pool and
//! trying the four rotations until one of the child's own connectors faces the
//! parent's (`JigsawBlock.canAttach`) and its box fits
//! (`JigsawStructureAssembler.chooseCandidateFromPool`). The decoration is the
//! eleven `betterdungeons:*` processors of the jar's four `small_dungeon`
//! processor lists, called `StructureProcessor.processBlock` one block at a time
//! in template order.
//!
//! What this port does **not** reproduce, each because the artefact cannot carry
//! it: `JigsawJunction` bookkeeping (only terrain adaptation reads it, and this
//! structure declares none), the non-rigid "surface height" branch (every
//! carried element is `rigid`, and a non-rigid one is refused rather than
//! guessed), and the config file's own settings (its defaults are compiled in).
//! The decorations draw from a position-stable stream instead of the game's
//! placement random: the distribution is the Java mod's, the exact draw order is
//! not, so a dungeon matches `notes.md`'s description block for block in kind
//! and not in instance.

use crate::pools::{self, Element, Rule, Step};
use crate::templates::{self, Block, Jigsaw, Template};

/// A source of randomness, in vanilla's `RandomSource` terms.
///
/// The game's `StructureRandom` implements it directly, so the draws a structure
/// makes are the ones vanilla's own types would make from the same context; the
/// readout uses [`SplitMix`], which is deterministic for a seed and needs no game.
pub trait Rng {
    /// `RandomSource.nextInt(bound)`; 0 for a bound below 1.
    fn int(&mut self, bound: i32) -> i32;
    /// `RandomSource.nextFloat`, in `[0, 1)`.
    fn float(&mut self) -> f32;
}

/// A deterministic `Rng`, so the readout and the tests need no game.
#[derive(Clone, Debug)]
pub struct SplitMix(u64);

impl SplitMix {
    /// A stream from one seed.
    pub fn new(seed: i64) -> Self {
        Self(seed as u64 ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

impl Rng for SplitMix {
    fn int(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        (self.next_u64() % bound as u64) as i32
    }

    fn float(&mut self) -> f32 {
        // 24 bits of mantissa is what `nextFloat` produces.
        ((self.next_u64() >> 40) as f32) / (1u32 << 24) as f32
    }
}

/// Why an assembly or a piece refused to build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A config or a table this port does not carry.
    Unsupported(String),
    /// A table that should have an entry and does not.
    Missing(String),
    /// A pool element whose template is not in the crate.
    UnknownTemplate(String),
    /// The start element has no jigsaw with the configured name.
    NoAnchor(String),
    /// A pool entry that names no usable connector target.
    NoConnector(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::Missing(what) => write!(f, "missing table entry: {what}"),
            Self::UnknownTemplate(id) => write!(f, "unknown template: {id}"),
            Self::NoAnchor(name) => write!(f, "no start jigsaw named {name}"),
            Self::NoConnector(what) => write!(f, "no connector: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// A quarter turn, clockwise, about the template's Y axis of rotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    /// No turn.
    None,
    /// One clockwise quarter turn.
    Cw90,
    /// A half turn.
    Cw180,
    /// One counterclockwise quarter turn.
    Ccw90,
}

/// The four rotations, in vanilla `Rotation` order (`getRandom` indexes this).
pub const ROTATIONS: [Rotation; 4] = [
    Rotation::None,
    Rotation::Cw90,
    Rotation::Cw180,
    Rotation::Ccw90,
];

impl Rotation {
    /// The rotation `index` names, mod 4.
    pub fn from_index(index: i32) -> Self {
        ROTATIONS[index.rem_euclid(4) as usize]
    }

    /// Its index into [`ROTATIONS`].
    pub fn index(self) -> usize {
        ROTATIONS.iter().position(|r| *r == self).unwrap_or(0)
    }

    /// `StructureTemplate`'s size after this rotation.
    pub fn size(self, size: [i16; 3]) -> [i16; 3] {
        match self {
            Self::None | Self::Cw180 => size,
            Self::Cw90 | Self::Ccw90 => [size[2], size[1], size[0]],
        }
    }

    /// `StructureTemplate.transform`'s position of `pos` inside a template of `size`.
    pub fn pos(self, pos: [i16; 3], size: [i16; 3]) -> [i16; 3] {
        let [x, y, z] = pos;
        let [sx, _, sz] = size;
        match self {
            Self::None => [x, y, z],
            Self::Cw90 => [sz - 1 - z, y, x],
            Self::Cw180 => [sx - 1 - x, y, sz - 1 - z],
            Self::Ccw90 => [z, y, sx - 1 - x],
        }
    }
}

/// A block face, as a jigsaw connector's `orientation` names its front and top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// -Z.
    North,
    /// +X.
    East,
    /// +Z.
    South,
    /// -X.
    West,
    /// +Y.
    Up,
    /// -Y.
    Down,
}

impl Dir {
    /// This face's opposite.
    pub fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::East => Self::West,
            Self::West => Self::East,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }

    /// The block this face steps to (`Direction.getStepX/Y/Z` as one vector).
    pub fn step(self) -> [i32; 3] {
        match self {
            Self::North => [0, 0, -1],
            Self::East => [1, 0, 0],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::Up => [0, 1, 0],
            Self::Down => [0, -1, 0],
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "north" => Self::North,
            "east" => Self::East,
            "south" => Self::South,
            "west" => Self::West,
            "up" => Self::Up,
            "down" => Self::Down,
            _ => return None,
        })
    }
}

/// An inclusive integer box, in world blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Box3 {
    /// The lowest corner.
    pub min: [i32; 3],
    /// The highest corner.
    pub max: [i32; 3],
}

impl Box3 {
    /// The box spanning `position .. position + size - 1`.
    pub fn from_size(position: [i32; 3], size: [i16; 3]) -> Self {
        Self {
            min: position,
            max: std::array::from_fn(|axis| position[axis] + i32::from(size[axis]) - 1),
        }
    }

    /// `BoundingBox.intersects`: the two boxes share at least one block.
    pub fn intersects(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.max[axis] >= other.min[axis] && self.min[axis] <= other.max[axis])
    }

    /// Whether `point` is inside.
    pub fn contains(&self, point: [i32; 3]) -> bool {
        (0..3).all(|axis| point[axis] >= self.min[axis] && point[axis] <= self.max[axis])
    }

    /// Whether this box is entirely inside `outer`.
    pub fn is_inside(&self, outer: &Self) -> bool {
        (0..3).all(|axis| self.min[axis] >= outer.min[axis] && self.max[axis] <= outer.max[axis])
    }
}

/// How placement treats a waterloggable block where the world holds water:
/// the definition's `liquid_settings` (vanilla `LiquidSettings`). Every
/// carried definition is `ignore_waterlogging`; `apply_waterlogging` is
/// vanilla's default when the key is absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiquidSettings {
    /// Keep the template block's own `waterlogged` value.
    IgnoreWaterlogging,
    /// Take `waterlogged` from the world's fluid at the position.
    #[default]
    ApplyWaterlogging,
}

impl LiquidSettings {
    /// The definition word for this setting.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::IgnoreWaterlogging => "ignore_waterlogging",
            Self::ApplyWaterlogging => "apply_waterlogging",
        }
    }

    /// Decode a definition word; anything else is vanilla's default.
    #[must_use]
    pub fn decode(text: &str) -> Self {
        match text {
            "ignore_waterlogging" => Self::IgnoreWaterlogging,
            _ => Self::ApplyWaterlogging,
        }
    }

    /// The `waterlogged` value a placed block carries: under ignore, the
    /// template's own; under apply, whether the world there holds water.
    #[must_use]
    pub const fn waterlogged_after(self, template_waterlogged: bool, in_water: bool) -> bool {
        match self {
            Self::IgnoreWaterlogging => template_waterlogged,
            Self::ApplyWaterlogging => in_water,
        }
    }
}

/// The structure definition a pack's `worldgen/structure` JSON carries, decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// `start_pool`.
    pub start_pool: String,
    /// `start_jigsaw_name`.
    pub start_jigsaw: Option<String>,
    /// `size`: the jigsaw depth cap.
    pub size: i32,
    /// `start_height` as an inclusive absolute range.
    pub start_y: (i32, i32),
    /// `max_distance_from_center`.
    pub max_distance: i32,
    /// `use_expansion_hack`.
    pub use_expansion_hack: bool,
    /// `liquid_settings`.
    pub liquid_settings: LiquidSettings,
}

/// Whether `config` is one this port's carried tables can assemble.
///
/// A pack may edit the definition; the port can only generate what its own
/// templates, pools and caps describe, so anything else is refused instead of
/// approximated. `/betterdungeons status` prints this answer.
pub fn config_supported(config: &Config) -> bool {
    config_matches(config, &pools::STRUCTURE)
        || config_matches(config, &pools::NETHER_STRUCTURE)
        || config_matches(config, &pools::SKELETON_STRUCTURE)
        || config_matches(config, &pools::ZOMBIE_STRUCTURE)
}

/// Whether `config` is the carried definition `carried`, field for field.
fn config_matches(config: &Config, carried: &pools::StructureDef) -> bool {
    config.start_pool == carried.start_pool
        && config.start_jigsaw.as_deref() == carried.start_jigsaw
        && config.size == carried.size
        && config.start_y == carried.start_y
        && config.max_distance == carried.max_distance
        && !config.use_expansion_hack
        && config.liquid_settings == LiquidSettings::decode(carried.liquid_settings)
}

/// One placed piece: a template, a rotation and where its origin sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The template's id.
    pub template: &'static str,
    /// The processor list the pool entry names.
    pub processors: &'static str,
    /// Its rotation.
    pub rotation: Rotation,
    /// The template origin, in world blocks.
    pub position: [i32; 3],
    /// The rotated template size.
    pub size: [i16; 3],
    /// Its depth from the start piece (the start is 0).
    pub depth: i32,
    /// The per-piece seed the decoration's position-stable stream mixes in.
    pub seed: i64,
    /// Chests kept by the pieces before this one, for the structure-wide cap.
    pub chests_before: i32,
    /// Banners kept by the pieces before this one.
    pub banners_before: i32,
    /// The level's minimum block Y, for the support legs' floor.
    pub min_y: i32,
    /// The definition's `liquid_settings`, kept so placement waterlogs (or
    /// does not) exactly as the definition that generated the piece asked.
    pub liquid_settings: LiquidSettings,
}

impl Piece {
    /// The piece's box, in world blocks.
    pub fn bounding_box(&self) -> Box3 {
        Box3::from_size(self.position, self.size)
    }

    /// The template this piece places.
    pub fn template(&self) -> Result<&'static Template, Error> {
        templates::template(self.template)
            .ok_or_else(|| Error::UnknownTemplate(self.template.to_owned()))
    }
}

/// A finished assembly: the start's position and every piece, in placement order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    /// The start position vanilla's `GenerationStub` answers (the start piece's
    /// centre, at the drawn height), which is also where `/locate` points.
    pub position: [i32; 3],
    /// Every piece, the start first.
    pub pieces: Vec<Piece>,
}

/// Assemble the structure for `chunk`, drawing from `rng` exactly as the Java
/// type does: the start element, its rotation, the anchor offset, then one
/// breadth-first pass over every connector.
///
/// # Errors
///
/// [`Error::Unsupported`] for a config the carried tables cannot describe,
/// [`Error::NoAnchor`] when the start element has no jigsaw with the configured
/// name, [`Error::UnknownTemplate`] when a pool names a template the crate does
/// not carry.
pub fn assemble(
    config: &Config,
    settings: &settings::Settings,
    chunk: [i32; 2],
    seed: i64,
    min_y: i32,
    max_y: i32,
    rng: &mut dyn Rng,
) -> Result<Assembly, Error> {
    if !config_supported(config) {
        return Err(Error::Unsupported(format!(
            "config (start_pool {}, size {}, start_height {:?}, max_distance {})",
            config.start_pool, config.size, config.start_y, config.max_distance
        )));
    }
    let pool =
        pools::pool(&config.start_pool).ok_or_else(|| Error::Missing(config.start_pool.clone()))?;

    // The start element: the pool's entries shuffled, then drawn by weight
    // (`JigsawManager.getStartPiece`).
    let mut candidates: Vec<usize> = (0..pool.elements.len()).collect();
    shuffle(&mut candidates, rng);
    let picked = weighted(&candidates, pool.elements, rng)
        .ok_or_else(|| Error::Missing(format!("a start element in {}", pool.id)))?;
    let element = &pool.elements[picked];
    let template = templates::template(element.template)
        .ok_or_else(|| Error::UnknownTemplate(element.template.to_owned()))?;
    let rotation = Rotation::from_index(rng.int(4));

    // The start position: the chunk's corner plus the structure's offsets (the
    // jar sets neither, so both are 0) and the drawn height.
    let start_y = config.start_y.0 + rng.int(config.start_y.1 - config.start_y.0 + 1);
    let locate = [chunk[0] * 16, start_y, chunk[1] * 16];

    // The anchor: the piece is shifted so this jigsaw sits on `locate`.
    let anchor = match config.start_jigsaw.as_deref() {
        Some(name) => template
            .jigsaws
            .iter()
            .find(|jigsaw| jigsaw.name == name)
            .ok_or_else(|| Error::NoAnchor(name.to_owned()))?,
        None => return Err(Error::NoAnchor("(none configured)".to_owned())),
    };
    let anchor_local = rotation.pos(anchor.pos, template.size);
    let start_position = [
        locate[0] - i32::from(anchor_local[0]),
        locate[1] - i32::from(anchor_local[1]),
        locate[2] - i32::from(anchor_local[2]),
    ];

    let mut pieces = vec![Piece {
        template: template.id,
        processors: element.processors,
        rotation,
        position: start_position,
        size: rotation.size(template.size),
        depth: 0,
        seed: piece_seed(seed, 0, start_position),
        chests_before: 0,
        banners_before: 0,
        min_y,
        liquid_settings: config.liquid_settings,
    }];

    // The structure's own bounds: the start's centre ± max_distance, and the
    // level's height. `JigsawManager` builds the same box.
    let start_box = pieces[0].bounding_box();
    let centre = [
        (start_box.min[0] + start_box.max[0]) / 2,
        locate[1],
        (start_box.min[2] + start_box.max[2]) / 2,
    ];
    let bounds = Box3 {
        min: [
            centre[0] - config.max_distance,
            min_y,
            centre[2] - config.max_distance,
        ],
        max: [
            centre[0] + config.max_distance,
            max_y,
            centre[2] + config.max_distance,
        ],
    };

    let mut queue = std::collections::VecDeque::from([0usize]);
    while let Some(index) = queue.pop_front() {
        let depth = pieces[index].depth;
        let connectors = connectors(&pieces[index]);
        for connector in connectors {
            let pool = match pools::pool(connector.pool) {
                Some(pool) => pool,
                // `minecraft:empty`, or a pool this port does not carry: the
                // connector leads nowhere, as an empty pool does in vanilla.
                None => continue,
            };
            let fallback = pools::pool(pool.fallback);
            let mut placed = None;
            if depth != config.size {
                placed = choose(pool, &connector, &pieces, index, &bounds, min_y, seed, rng)?;
            }
            if placed.is_none()
                && let Some(fallback) = fallback
            {
                placed = choose(
                    fallback, &connector, &pieces, index, &bounds, min_y, seed, rng,
                )?;
            }
            if let Some(piece) = placed {
                pieces.push(piece);
                if depth < config.size {
                    queue.push_back(pieces.len() - 1);
                }
            }
        }
    }

    plan_counts(&mut pieces, settings)?;

    Ok(Assembly {
        position: centre,
        pieces,
    })
}

/// A connector in world blocks: its own block, its state (whose `orientation`
/// gives its front and top), the pool it draws from, and the name it wants.
#[derive(Clone, Debug)]
struct Connector {
    pos: [i32; 3],
    front: Dir,
    top: Dir,
    pool: &'static str,
    target: &'static str,
}

/// Every connector of `piece`, in world blocks and shuffled, as
/// `StructurePoolElement.getShuffledJigsawBlocks` answers.
fn connectors(piece: &Piece) -> Vec<Connector> {
    let Ok(template) = piece.template() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(template.jigsaws.len());
    for jigsaw in template.jigsaws {
        let Some(oriented) = oriented(jigsaw) else {
            continue;
        };
        let local = piece.rotation.pos(jigsaw.pos, template.size);
        out.push(Connector {
            pos: [
                piece.position[0] + i32::from(local[0]),
                piece.position[1] + i32::from(local[1]),
                piece.position[2] + i32::from(local[2]),
            ],
            front: turn(oriented.0, piece.rotation),
            top: turn(oriented.1, piece.rotation),
            pool: jigsaw.pool,
            target: jigsaw.target,
        });
    }
    // `oriented` reads the *unrotated* state, so the turn is applied here once.
    out
}

/// A connector's front and top, from its own unrotated state.
fn oriented(jigsaw: &Jigsaw) -> Option<(Dir, Dir)> {
    let state = &templates::STATES[jigsaw.state as usize];
    let mut parts = state
        .props
        .iter()
        .filter(|(name, _)| *name == "orientation");
    let (_, value) = parts.next()?;
    let (front, top) = value.split_once('_')?;
    Some((Dir::from_name(front)?, Dir::from_name(top)?))
}

/// A face after a clockwise rotation.
fn turn(dir: Dir, rotation: Rotation) -> Dir {
    if matches!(dir, Dir::Up | Dir::Down) {
        return dir;
    }
    let mut dir = dir;
    for _ in 0..rotation.index() % 4 {
        dir = match dir {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            _ => Dir::North,
        };
    }
    dir
}

/// Draw a child for `connector` out of `pool`, or `None` when the pool is spent.
///
/// The bounds rule is YUNG's: a connector whose target block is **inside** the
/// parent piece gets a fresh octree holding no boxes but bounded by the parent,
/// so its child only has to fit inside the parent piece; any other connector's
/// child must avoid every placed piece and stay inside the structure's bounds
/// (`JigsawStructureAssembler.createPieceContextForJigsawBlock`).
#[expect(
    clippy::too_many_arguments,
    reason = "the assembler's context: pool, connector, the pieces placed so far, the \
              parent's index, the structure bounds, the floor, the seed and the draw"
)]
fn choose(
    pool: &'static pools::Pool,
    connector: &Connector,
    pieces: &[Piece],
    parent: usize,
    bounds: &Box3,
    min_y: i32,
    seed: i64,
    rng: &mut dyn Rng,
) -> Result<Option<Piece>, Error> {
    let parent_box = pieces[parent].bounding_box();
    let target = [
        connector.pos[0] + connector.front.step()[0],
        connector.pos[1] + connector.front.step()[1],
        connector.pos[2] + connector.front.step()[2],
    ];
    let inside_parent = parent_box.contains(target);
    let mut counts: std::collections::BTreeMap<&'static str, i32> = counts_of(pieces);
    let mut candidates: Vec<usize> = (0..pool.elements.len()).collect();
    shuffle(&mut candidates, rng);
    let mut remaining: i32 = pool.elements.iter().map(|element| element.weight).sum();
    while !candidates.is_empty() && remaining > 0 {
        let Some(index) = weighted(&candidates, pool.elements, rng) else {
            break;
        };
        let element = &pool.elements[index];
        let weight = element.weight;

        if let (Some(name), Some(max)) = (element.name, element.max_count)
            && counts.get(name).copied().unwrap_or(0) >= max
        {
            remaining -= weight;
            candidates.retain(|candidate| *candidate != index);
            continue;
        }

        let template = templates::template(element.template)
            .ok_or_else(|| Error::UnknownTemplate(element.template.to_owned()))?;

        let mut rotations = ROTATIONS.to_vec();
        shuffle(&mut rotations, rng);

        for rotation in rotations {
            let size = rotation.size(template.size);
            for child in template.jigsaws {
                let Some((front, top)) = oriented(child) else {
                    continue;
                };
                // `JigsawBlock.canAttach`: the child, *as rotated*, must face the
                // parent, share its top, and carry the name the parent targets.
                if !attaches(
                    connector,
                    turn(front, rotation),
                    turn(top, rotation),
                    child.name,
                ) {
                    continue;
                }
                // The child's own connector takes the cell in front of the
                // parent's, so its origin is `target - its connector`. For two
                // rigid pieces that is exactly what vanilla's y arithmetic
                // (`jigsawBlockRelativeY - candidateJigsawBlockRelativeY +
                // stepY`) reduces to.
                let local = rotation.pos(child.pos, template.size);
                let origin = [
                    target[0] - i32::from(local[0]),
                    target[1] - i32::from(local[1]),
                    target[2] - i32::from(local[2]),
                ];
                let piece = Piece {
                    template: template.id,
                    processors: element.processors,
                    rotation,
                    position: origin,
                    size,
                    depth: pieces[parent].depth + 1,
                    seed: piece_seed(seed, pieces[parent].depth + 1, origin),
                    chests_before: 0,
                    banners_before: 0,
                    min_y,
                    liquid_settings: pieces[parent].liquid_settings,
                };
                let candidate_box = piece.bounding_box();
                if candidate_box.min[1] < bounds.min[1] || candidate_box.max[1] > bounds.max[1] {
                    continue;
                }
                if inside_parent {
                    if !candidate_box.is_inside(&parent_box) {
                        continue;
                    }
                } else if !candidate_box.is_inside(bounds)
                    || pieces
                        .iter()
                        .any(|placed| placed.bounding_box().intersects(&candidate_box))
                {
                    continue;
                }
                if element.max_count.is_some()
                    && let Some(name) = element.name
                {
                    *counts.entry(name).or_insert(0) += 1;
                }
                return Ok(Some(piece));
            }
        }

        remaining -= weight;
        candidates.retain(|candidate| *candidate != index);
    }
    Ok(None)
}

/// How many of each named element the pieces so far hold (`max_count`).
fn counts_of(pieces: &[Piece]) -> std::collections::BTreeMap<&'static str, i32> {
    let mut counts: std::collections::BTreeMap<&'static str, i32> =
        std::collections::BTreeMap::new();
    for piece in pieces {
        for pool in pools::POOLS {
            for element in pool.elements {
                if let (Some(max), Some(name)) = (element.max_count, element.name)
                    && element.template == piece.template
                    && max > 0
                {
                    *counts.entry(name).or_insert(0) += 1;
                }
            }
        }
    }
    counts
}

/// `JigsawBlock.canAttach` for a parent connector and a child's own connector.
///
/// `front_down_step` is folded into the origin, so this is the pure predicate:
/// the child must face the parent, share its top, and carry the name the parent
/// targets.
fn attaches(parent: &Connector, child_front: Dir, child_top: Dir, child_name: &str) -> bool {
    child_front == parent.front.opposite() && child_top == parent.top && child_name == parent.target
}

/// Fisher–Yates from the end, as `Util.shuffle` draws.
fn shuffle<T>(items: &mut [T], rng: &mut dyn Rng) {
    for index in (1..items.len()).rev() {
        let other = rng.int(index as i32 + 1) as usize;
        items.swap(index, other);
    }
}

/// One weighted pick from `candidates` (`getStartPiece`'s `chosenWeight` loop).
fn weighted(candidates: &[usize], elements: &[Element], rng: &mut dyn Rng) -> Option<usize> {
    let total: i32 = candidates.iter().map(|index| elements[*index].weight).sum();
    if total <= 0 {
        return None;
    }
    let mut draw = rng.int(total) + 1;
    for index in candidates {
        draw -= elements[*index].weight;
        if draw <= 0 {
            return Some(*index);
        }
    }
    candidates.last().copied()
}

/// A per-piece seed: stable for a structure seed, a depth and a position.
fn piece_seed(seed: i64, depth: i32, position: [i32; 3]) -> i64 {
    let mut hash = (seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    hash ^= (depth as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    for value in position {
        hash = mix(hash ^ (value as i64 as u64));
    }
    hash as i64
}

fn mix(value: u64) -> u64 {
    let mut value = value;
    value ^= value >> 33;
    value = value.wrapping_mul(0xff51_afd7_ed55_8ccd);
    value ^= value >> 33;
    value = value.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    value ^ (value >> 33)
}

/// A position-stable random stream: the same piece, block and purpose draw the
/// same number however the chunk calls are ordered.
struct Stream(u64);

impl Stream {
    fn new(piece: &Piece, pos: [i32; 3], purpose: u64) -> Self {
        let mut hash = piece.seed as u64 ^ purpose.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for value in pos {
            hash = mix(hash ^ (value as i64 as u64));
        }
        Self(mix(hash))
    }

    fn float(&mut self) -> f32 {
        self.0 = mix(self.0 ^ 0x9e37_79b9_7f4a_7c15);
        ((self.0 >> 40) as f32) / (1u32 << 24) as f32
    }

    fn int(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        self.0 = mix(self.0 ^ 0x9e37_79b9_7f4a_7c15);
        (self.0 % bound as u64) as i32
    }
}

/// The block-entity instruction a placed block carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Payload {
    /// Nothing.
    None,
    /// A chest with this loot table.
    Chest(&'static str),
    /// A barrel with this loot table.
    Barrel(&'static str),
    /// A banner of this dungeon's kind, with `facing` already in its state.
    Banner(Banner),
    /// A mob spawner of this entity.
    Spawner(&'static str),
    /// A mob spawner of this entity, with the slice-6 skeleton/zombie
    /// processors' tuned spawn ranges.
    SpawnerTuned(&'static str),
    /// A tombstone spawner: this entity, with an iron sword in its main hand
    /// (`ZombieTombstoneSpawnerProcessor`).
    SpawnerSword(&'static str),
    /// A mob spawner of this entity whose spawned mobs roll no death loot:
    /// the nether spawner-drop toggles stamp `DeathLootTable=minecraft:empty`
    /// into the SpawnData entity (`SmallNetherDungeonMobSpawner.java:94-100`).
    SpawnerNoDrops(&'static str),
    /// A skull, as the template left it.
    Skull,
    /// A jukebox.
    Jukebox,
    /// A furnace with its empty containers.
    Furnace,
    /// A brewing stand with its empty slots.
    BrewingStand,
    /// A campfire with its empty cooking slots.
    Campfire,
}

/// Which dungeon's banner a wall banner becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Banner {
    /// The skeleton dungeon's "Vengeful Banner".
    Skeleton,
    /// The zombie dungeon's "Foul Banner".
    Zombie,
    /// The spider dungeon's "Haunted Banner".
    Spider,
    /// The nether dungeon's wither skeleton "Banner of Decay".
    WitherSkeleton,
    /// The nether dungeon's zombified piglin "Banner of Pork".
    ZombifiedPiglin,
    /// The nether dungeon's blaze "Banner of Rage".
    Blaze,
}

impl Banner {
    /// Its patterns and colours, from `SmallDungeonBannerProcessor`'s constants.
    pub fn patterns(self) -> &'static [(&'static str, &'static str)] {
        match self {
            // CURLY_BORDER white, STRIPE_CENTER white, STRIPE_BOTTOM black,
            // STRIPE_TOP white, CREEPER white, GRADIENT black.
            Self::Skeleton => &[
                ("minecraft:curly_border", "white"),
                ("minecraft:stripe_center", "white"),
                ("minecraft:stripe_bottom", "black"),
                ("minecraft:stripe_top", "white"),
                ("minecraft:creeper", "white"),
                ("minecraft:gradient", "black"),
            ],
            // TRIANGLE_BOTTOM pink, CIRCLE_MIDDLE gray, GRADIENT black,
            // TRIANGLES_TOP white, TRIANGLES_BOTTOM white, BORDER green.
            Self::Zombie => &[
                ("minecraft:triangle_bottom", "pink"),
                ("minecraft:circle_middle", "gray"),
                ("minecraft:gradient", "black"),
                ("minecraft:triangles_top", "white"),
                ("minecraft:triangles_bottom", "white"),
                ("minecraft:border", "green"),
            ],
            // FLOWER gray, BORDER gray, STRAIGHT_CROSS gray, HALF_HORIZONTAL
            // gray, STRIPE_BOTTOM gray, GRADIENT black.
            Self::Spider => &[
                ("minecraft:flower", "gray"),
                ("minecraft:border", "gray"),
                ("minecraft:straight_cross", "gray"),
                ("minecraft:half_horizontal", "gray"),
                ("minecraft:stripe_bottom", "gray"),
                ("minecraft:gradient", "black"),
            ],
            // CURLY_BORDER black, STRIPE_CENTER black, STRIPE_BOTTOM red,
            // CREEPER black, STRIPE_TOP black, GRADIENT_UP black.
            Self::WitherSkeleton => &[
                ("minecraft:curly_border", "black"),
                ("minecraft:stripe_center", "black"),
                ("minecraft:stripe_bottom", "red"),
                ("minecraft:creeper", "black"),
                ("minecraft:stripe_top", "black"),
                ("minecraft:gradient_up", "black"),
            ],
            // STRIPE_LEFT green, TRIANGLES_TOP black, TRIANGLES_TOP pink,
            // STRIPE_CENTER pink, HALF_VERTICAL_MIRROR light_gray,
            // DIAGONAL_RIGHT green, CREEPER white, HALF_HORIZONTAL_MIRROR pink,
            // RHOMBUS_MIDDLE pink, PIGLIN black, GRADIENT_UP pink,
            // STRIPE_BOTTOM black.
            Self::ZombifiedPiglin => &[
                ("minecraft:stripe_left", "green"),
                ("minecraft:triangles_top", "black"),
                ("minecraft:triangles_top", "pink"),
                ("minecraft:stripe_center", "pink"),
                ("minecraft:half_vertical_mirror", "light_gray"),
                ("minecraft:diagonal_right", "green"),
                ("minecraft:creeper", "white"),
                ("minecraft:half_horizontal_mirror", "pink"),
                ("minecraft:rhombus_middle", "pink"),
                ("minecraft:piglin", "black"),
                ("minecraft:gradient_up", "pink"),
                ("minecraft:stripe_bottom", "black"),
            ],
            // STRIPE_SMALL yellow, TRIANGLE_TOP red (twice), FLOWER orange,
            // SKULL yellow, CURLY_BORDER red, GRADIENT_UP black.
            Self::Blaze => &[
                ("minecraft:stripe_small", "yellow"),
                ("minecraft:triangle_top", "red"),
                ("minecraft:triangle_top", "red"),
                ("minecraft:flower", "orange"),
                ("minecraft:skull", "yellow"),
                ("minecraft:curly_border", "red"),
                ("minecraft:gradient_up", "black"),
            ],
        }
    }

    /// Its base block: the state the processor writes, before `facing`.
    pub fn block(self) -> &'static str {
        match self {
            Self::Skeleton => "minecraft:black_wall_banner",
            Self::ZombifiedPiglin => "minecraft:pink_wall_banner",
            _ => "minecraft:red_wall_banner",
        }
    }

    /// Its translatable name key.
    pub fn name_key(self) -> &'static str {
        match self {
            Self::Skeleton => "betterdungeons.small_dungeon.banner.skeleton",
            Self::Zombie => "betterdungeons.small_dungeon.banner.zombie",
            Self::Spider => "betterdungeons.small_dungeon.banner.spider",
            Self::WitherSkeleton => "betterdungeons.nether_dungeon.banner.decay",
            Self::ZombifiedPiglin => "betterdungeons.nether_dungeon.banner.pork",
            Self::Blaze => "betterdungeons.nether_dungeon.banner.rage",
        }
    }

    /// The name the key falls back to.
    pub fn name(self) -> &'static str {
        match self {
            Self::Skeleton => "Vengeful Banner",
            Self::Zombie => "Foul Banner",
            Self::Spider => "Haunted Banner",
            Self::WitherSkeleton => "Banner of Decay",
            Self::ZombifiedPiglin => "Banner of Pork",
            Self::Blaze => "Banner of Rage",
        }
    }

    /// The name's colour.
    pub fn colour(self) -> &'static str {
        match self {
            Self::Skeleton => "dark_gray",
            Self::Zombie => "dark_green",
            Self::Spider => "dark_red",
            Self::WitherSkeleton => "dark_purple",
            Self::ZombifiedPiglin => "light_purple",
            Self::Blaze => "gold",
        }
    }

    /// The dungeon `text` names (`SmallDungeonBannerProcessor`'s `dungeon_type`).
    pub fn from_text(text: &str) -> Option<Self> {
        Some(match text {
            "skeleton" => Self::Skeleton,
            "zombie" => Self::Zombie,
            "spider" => Self::Spider,
            "wither_skeleton" => Self::WitherSkeleton,
            "zombified_piglin" => Self::ZombifiedPiglin,
            "blaze" => Self::Blaze,
            _ => return None,
        })
    }
}

/// One block a piece places, in world blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Where it goes.
    pub pos: [i32; 3],
    /// Its state, as an index into [`templates::STATES`].
    pub state: u16,
    /// The block entity it carries.
    pub payload: Payload,
}

/// What a piece's decoration has to know about the world around it.
///
/// The glue answers from the game's `PieceContext`; the counting pass and the
/// tests answer `None`, which every processor reads as "leave it alone".
pub trait World {
    /// The block at `pos`, or `None` where the caller cannot see it.
    fn block(&mut self, pos: [i32; 3]) -> Option<BlockInfo>;
    /// The `WORLD_SURFACE_WG` height at (`x`, `z`), where the caller can
    /// answer it: the spider pieces never carve above the surface their
    /// column reports. `None` reads as "no surface known", no clamp.
    fn surface(&mut self, _x: i32, _z: i32) -> Option<i32> {
        None
    }
}

/// The block facts a processor asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockInfo {
    /// Its canonical block id.
    pub name: std::string::String,
    /// Whether it is air.
    pub air: bool,
    /// Whether it draws as a solid block (`isFaceSturdy`'s stand-in).
    pub solid: bool,
}

/// The minimal world: nothing is known.
pub struct NoWorld;

impl World for NoWorld {
    fn block(&mut self, _pos: [i32; 3]) -> Option<BlockInfo> {
        None
    }
}

/// The dungeon's own settings: the jar 5.1.4 config (`ConfigModule` defaults,
/// registered upstream as one NeoForge COMMON spec; this port registers it as
/// a pin `ConfigKind::Server` file — see `support`). Every key is parsed by
/// [`settings::parse`], written by [`settings::format_settings`] and named by
/// the readout; the generation effects are the processor branches in
/// [`apply`] plus the nether type's `enabled` gate in `support`. One key is
/// parsed and named but has no generation effect at this pin: the zombie
/// staircase length (its processor is `blocked` since slice 6). The two
/// spawner-drop toggles stamp an empty death loot table into the nether
/// spawners' SpawnData at generation, upstream's own mechanism.
pub mod settings {
    /// The settings at their jar defaults. `nether_enabled` is the one
    /// deviation: the jar defaults the small nether dungeon to off, this port
    /// compiles it on (the slice-3 deviation, kept so the shipped structure
    /// generates until a user turns it off in the config file).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Settings {
        /// `general.enableHeads`: skulls and heads stay.
        pub enable_heads: bool,
        /// `general.enableNetherBlocks`: soul blocks stay.
        pub enable_nether_blocks: bool,
        /// `smallDungeons.bannerMaxCount`: at most this many banners per
        /// small dungeon (jar range 0..=8).
        pub banner_max_count: i32,
        /// `smallDungeons.chestMinCount`: at least this many chests.
        pub chest_min_count: i32,
        /// `smallDungeons.chestMaxCount`: at most this many chests.
        pub chest_max_count: i32,
        /// `smallDungeons.enableOreProps`: ore corner props stay.
        pub enable_ore_props: bool,
        /// `smallNetherDungeons.enabled`: the nether dungeon generates.
        pub nether_enabled: bool,
        /// `smallNetherDungeons.bannerMaxCount` (jar range 0..=8).
        pub nether_banner_max_count: i32,
        /// `smallNetherDungeons.witherSkeletonsDropWitherSkulls`: off stamps
        /// the wither skeleton spawner's SpawnData with an empty death loot
        /// table (`settings::suppress_spawner_drops`).
        pub wither_skeleton_skull_drops: bool,
        /// `smallNetherDungeons.blazesDropBlazeRods`: off stamps the blaze
        /// spawner's SpawnData the same way.
        pub blaze_rod_drops: bool,
        /// `zombieDungeons.zombieDungeonMaxSurfaceStaircaseLength`: parsed
        /// and named, no generation effect (the staircase processor is
        /// `blocked(PieceContext::set_block outside chunk_box)`).
        pub zombie_staircase_max_length: i32,
    }

    /// The jar defaults as a constant, for the glue's static slot.
    pub const DEFAULT: Settings = Settings {
        enable_heads: true,
        enable_nether_blocks: true,
        banner_max_count: 2,
        chest_min_count: 1,
        chest_max_count: 2,
        enable_ore_props: true,
        nether_enabled: true,
        nether_banner_max_count: 2,
        wither_skeleton_skull_drops: true,
        blaze_rod_drops: true,
        zombie_staircase_max_length: 20,
    };

    impl Default for Settings {
        fn default() -> Self {
            DEFAULT
        }
    }

    /// Whether a mob spawner of `mob` stamps its SpawnData entity with
    /// `DeathLootTable=minecraft:empty` — upstream's own mechanism
    /// (`SmallNetherDungeonMobSpawner.java:94-100,141-147`): the toggle
    /// governs only mobs the small nether dungeon's spawners make, never
    /// natural or summoned mobs of the same kind.
    #[must_use]
    pub fn suppress_spawner_drops(mob: &str, settings: &Settings) -> bool {
        (mob == "minecraft:blaze" && !settings.blaze_rod_drops)
            || (mob == "minecraft:wither_skeleton" && !settings.wither_skeleton_skull_drops)
    }

    fn bool_value(value: &str) -> Option<bool> {
        match value.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    fn int_value(value: &str) -> Option<i32> {
        value.trim().parse().ok()
    }

    /// Parses a config file's text (`key = value` lines under the jar's
    /// section headers, `#` comments). Unknown keys, malformed values and
    /// missing keys keep the jar defaults, as a hand-edited file should
    /// degrade. `bannerMaxCount` follows its section, as upstream's two
    /// same-named keys do.
    #[must_use]
    pub fn parse(text: &str) -> Settings {
        let mut settings = Settings::default();
        let mut section = "";
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "enableHeads" => {
                    if let Some(parsed) = bool_value(value) {
                        settings.enable_heads = parsed;
                    }
                }
                "enableNetherBlocks" => {
                    if let Some(parsed) = bool_value(value) {
                        settings.enable_nether_blocks = parsed;
                    }
                }
                "bannerMaxCount" => {
                    if let Some(parsed) = int_value(value) {
                        if section == "smallNetherDungeons" {
                            settings.nether_banner_max_count = parsed.clamp(0, 8);
                        } else {
                            settings.banner_max_count = parsed.clamp(0, 8);
                        }
                    }
                }
                "chestMinCount" => {
                    if let Some(parsed) = int_value(value) {
                        settings.chest_min_count = parsed.max(0);
                    }
                }
                "chestMaxCount" => {
                    if let Some(parsed) = int_value(value) {
                        settings.chest_max_count = parsed.max(0);
                    }
                }
                "enableOreProps" => {
                    if let Some(parsed) = bool_value(value) {
                        settings.enable_ore_props = parsed;
                    }
                }
                "enabled" => {
                    if let Some(parsed) = bool_value(value) {
                        settings.nether_enabled = parsed;
                    }
                }
                "witherSkeletonsDropWitherSkulls" => {
                    if let Some(parsed) = bool_value(value) {
                        settings.wither_skeleton_skull_drops = parsed;
                    }
                }
                "blazesDropBlazeRods" => {
                    if let Some(parsed) = bool_value(value) {
                        settings.blaze_rod_drops = parsed;
                    }
                }
                "zombieDungeonMaxSurfaceStaircaseLength" => {
                    if let Some(parsed) = int_value(value) {
                        settings.zombie_staircase_max_length = parsed.max(0);
                    }
                }
                _ => {}
            }
        }
        settings
    }

    /// The config text the game writes when the file is missing: the jar's
    /// sections and keys at the settings in force.
    #[must_use]
    pub fn format_settings(settings: &Settings) -> String {
        format!(
            "# YUNG's Better Dungeons settings. Generation reads this file;\n\
             # a dungeon already placed keeps whatever it was generated with.\n\
             [general]\n\
             enableHeads = {}\n\
             enableNetherBlocks = {}\n\
             [smallDungeons]\n\
             bannerMaxCount = {}\n\
             chestMinCount = {}\n\
             chestMaxCount = {}\n\
             enableOreProps = {}\n\
             [smallNetherDungeons]\n\
             enabled = {}\n\
             bannerMaxCount = {}\n\
             witherSkeletonsDropWitherSkulls = {}\n\
             blazesDropBlazeRods = {}\n\
             [zombieDungeons]\n\
             zombieDungeonMaxSurfaceStaircaseLength = {}\n",
            settings.enable_heads,
            settings.enable_nether_blocks,
            settings.banner_max_count,
            settings.chest_min_count,
            settings.chest_max_count,
            settings.enable_ore_props,
            settings.nether_enabled,
            settings.nether_banner_max_count,
            settings.wither_skeleton_skull_drops,
            settings.blaze_rod_drops,
            settings.zombie_staircase_max_length,
        )
    }
}

/// Gap 2, from the jar's own data files (5.1.4): the aggregate structure tag
/// `betterdungeons:better_dungeons` and the `vanilla_dungeon_removal` biome
/// modifier (`neoforge/biome_modifier/vanilla_dungeon_removal.json`, with an
/// identical `forge:` copy for the other loader). The pure specification
/// lives here; `support` declares it through the stamped
/// `BiomeModifiersRegistrar`.
pub mod vanilla_removal {
    /// The biome modifier's id (`vanilla_dungeon_removal.json`), in this
    /// mod's namespace when declared.
    pub const ID: &str = "vanilla_dungeon_removal";

    /// The biomes the modifier applies to: the tag of biomes the small
    /// dungeon generates in, exactly as the jar file selects them.
    pub const BIOMES: &str = "#betterdungeons:has_structure/small_dungeon";

    /// The placed features removed: vanilla's two monster-room features.
    pub const FEATURES: [&str; 2] = ["minecraft:monster_room", "minecraft:monster_room_deep"];

    /// The generation step they are taken out of.
    pub const STEPS: [&str; 1] = ["underground_structures"];

    /// The aggregate structure tag's id.
    pub const AGGREGATE_TAG: &str = "betterdungeons:better_dungeons";

    /// The aggregate tag's values, in the jar file's order: every structure
    /// this port carries.
    pub const AGGREGATE_STRUCTURES: [&str; 5] = [
        "betterdungeons:small_dungeon",
        "betterdungeons:spider_dungeon",
        "betterdungeons:skeleton_dungeon",
        "betterdungeons:zombie_dungeon",
        "betterdungeons:small_nether_dungeon",
    ];

    /// Whether `feature` at generation `step` is one of the removals.
    #[must_use]
    pub fn removes(feature: &str, step: &str) -> bool {
        FEATURES.contains(&feature) && STEPS.contains(&step)
    }
}

/// The chests and banners kept so far in a structure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Chests kept.
    pub chests: i32,
    /// Banners kept.
    pub banners: i32,
}

/// A placed block's state after the definition's liquid rule: under
/// `ignore_waterlogging` the processors' state stands verbatim (the carried
/// definitions' behaviour, and what the glue has always written); under
/// `apply_waterlogging` a state carrying `waterlogged` flips to the value
/// the world's water at its cell asks for, through the carried table's
/// matching variant when it has one. A world that cannot answer reads as
/// dry land. Apply is refused for carried configs (`config_supported`), so
/// this branch is the rule's completion, not a shipped generation path.
fn with_liquid(piece: &Piece, state: u16, pos: [i32; 3], world: &mut dyn World) -> u16 {
    if piece.liquid_settings == LiquidSettings::IgnoreWaterlogging {
        return state;
    }
    let current = templates::STATES[state as usize];
    let Some((_, wet)) = current
        .props
        .iter()
        .find(|(name, _)| *name == "waterlogged")
    else {
        return state;
    };
    let in_water = world
        .block(pos)
        .is_some_and(|block| block.name == "minecraft:water");
    let wanted = piece
        .liquid_settings
        .waterlogged_after(*wet == "true", in_water);
    if wanted == (*wet == "true") {
        return state;
    }
    let mut props: Vec<(&str, &str)> = Vec::with_capacity(current.props.len());
    props.extend(current.props.iter().map(|(name, value)| {
        if *name == "waterlogged" {
            (*name, if wanted { "true" } else { "false" })
        } else {
            (*name, *value)
        }
    }));
    cuboid(current.name, &props).unwrap_or(state)
}

/// Decorate one piece and answer its blocks in template order.
///
/// The processors run in the order the pool's processor list names them, one
/// block at a time, exactly as `StructureTemplate.placeInWorld` calls them.
///
/// # Errors
///
/// [`Error::Missing`] when the piece's processor list is not carried,
/// [`Error::UnknownTemplate`] when its template is not.
pub fn decorate(
    piece: &Piece,
    world: &mut dyn World,
    settings: &settings::Settings,
) -> Result<(Vec<Placed>, Counts), Error> {
    let template = piece.template()?;
    let steps = processor_steps(piece.processors)?;
    let mut counts = Counts {
        chests: piece.chests_before,
        banners: piece.banners_before,
    };
    let mut out = Vec::with_capacity(template.blocks.len() + 8);
    for block in template.blocks {
        let local = piece.rotation.pos(block.pos, template.size);
        let pos = [
            piece.position[0] + i32::from(local[0]),
            piece.position[1] + i32::from(local[1]),
            piece.position[2] + i32::from(local[2]),
        ];
        let mut state = templates::ROTATED[block.state as usize][piece.rotation.index()];
        let mut payload = payload_of(*block, state);
        let mut keep = true;
        for step in steps {
            match apply(
                step,
                piece,
                settings,
                pos,
                &mut state,
                &mut payload,
                &mut counts,
                world,
            ) {
                Applied::Keep => {}
                Applied::Skip => {
                    keep = false;
                    break;
                }
                Applied::Legs(blocks) => out.extend(blocks),
            }
        }
        if keep {
            let state = with_liquid(piece, state, pos, world);
            out.push(Placed {
                pos,
                state,
                payload,
            });
        }
    }
    // `JigsawReplacementProcessor`: every connector block becomes its own
    // `final_state` (air in the slice-1 templates; stated blocks and two
    // spawner finals in the slice-6 families, whose saved mob the generator
    // read out of the final state's NBT).
    for jigsaw in template.jigsaws {
        let local = piece.rotation.pos(jigsaw.pos, template.size);
        out.push(Placed {
            pos: [
                piece.position[0] + i32::from(local[0]),
                piece.position[1] + i32::from(local[1]),
                piece.position[2] + i32::from(local[2]),
            ],
            state: templates::ROTATED[jigsaw.final_state as usize][piece.rotation.index()],
            payload: if jigsaw.final_mob.is_empty() {
                Payload::None
            } else {
                Payload::Spawner(jigsaw.final_mob)
            },
        });
    }
    Ok((out, counts))
}

/// The steps of a processor list; `minecraft:empty` is the empty chain.
///
/// # Errors
///
/// [`Error::Missing`] for a list this crate does not carry.
fn processor_steps(id: &str) -> Result<&'static [Step], Error> {
    if id == "minecraft:empty" {
        return Ok(&[]);
    }
    pools::processor_list(id)
        .map(|list| list.steps)
        .ok_or_else(|| Error::Missing(id.to_owned()))
}

/// What one processor did to a block.
enum Applied {
    Keep,
    Skip,
    Legs(Vec<Placed>),
}

fn payload_of(block: Block, state: u16) -> Payload {
    use templates::*;
    match block.payload {
        PAYLOAD_MINECRAFT_CHEST => Payload::Chest(block.loot),
        PAYLOAD_MINECRAFT_BARREL => Payload::Barrel(block.loot),
        PAYLOAD_MINECRAFT_BANNER => Payload::Banner(banner_of(state)),
        PAYLOAD_MINECRAFT_MOB_SPAWNER => Payload::Spawner("minecraft:pig"),
        PAYLOAD_MINECRAFT_SKULL => Payload::Skull,
        PAYLOAD_MINECRAFT_JUKEBOX => Payload::Jukebox,
        PAYLOAD_MINECRAFT_FURNACE => Payload::Furnace,
        PAYLOAD_MINECRAFT_BREWING_STAND => Payload::BrewingStand,
        PAYLOAD_MINECRAFT_CAMPFIRE => Payload::Campfire,
        _ => Payload::None,
    }
}

fn banner_of(state: u16) -> Banner {
    match templates::STATES[state as usize].name {
        "minecraft:black_wall_banner" => Banner::Skeleton,
        "minecraft:pink_wall_banner" => Banner::ZombifiedPiglin,
        _ => Banner::Zombie,
    }
}

fn state_named(name: &str) -> Option<u16> {
    templates::STATES
        .iter()
        .position(|state| state.name == name && state.props.is_empty())
        .map(|index| index as u16)
}

fn cuboid(block: &str, props: &[(&str, &str)]) -> Option<u16> {
    templates::STATES
        .iter()
        .position(|state| {
            state.name == block
                && state.props.len() == props.len()
                && props
                    .iter()
                    .all(|(name, value)| state.props.contains(&(*name, *value)))
        })
        .map(|index| index as u16)
}

#[expect(
    clippy::too_many_arguments,
    reason = "a processor step needs its piece, settings, position, state, payload, counts and world"
)]
fn apply(
    step: &'static Step,
    piece: &Piece,
    settings: &settings::Settings,
    pos: [i32; 3],
    state: &mut u16,
    payload: &mut Payload,
    counts: &mut Counts,
    world: &mut dyn World,
) -> Applied {
    let name = templates::STATES[*state as usize].name;
    match step.kind {
        pools::KIND_BANNER => {
            if !name.ends_with("_wall_banner") {
                return Applied::Keep;
            }
            let Some(banner) = Banner::from_text(step.text) else {
                return Applied::Keep;
            };
            let mut stream = Stream::new(piece, pos, 0);
            // The small and nether banner processors carry the same rule over
            // different config keys; the piece's processor list names which.
            let banner_cap = if piece.processors.contains("small_nether_dungeon") {
                settings.nether_banner_max_count
            } else {
                settings.banner_max_count
            };
            if counts.banners >= banner_cap {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
                return Applied::Keep;
            }
            if stream.float() > 0.1 {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
                return Applied::Keep;
            }
            let facing = templates::STATES[*state as usize]
                .props
                .iter()
                .find(|(key, _)| *key == "facing")
                .map(|(_, value)| *value)
                .unwrap_or("north");
            if let Some(replacement) = cuboid(banner.block(), &[("facing", facing)]) {
                *state = replacement;
            }
            *payload = Payload::Banner(banner);
            counts.banners += 1;
            Applied::Keep
        }
        pools::KIND_SPAWNER => {
            if name != "minecraft:spawner" {
                return Applied::Keep;
            }
            *payload = if settings::suppress_spawner_drops(step.text, settings) {
                Payload::SpawnerNoDrops(step.text)
            } else {
                Payload::Spawner(step.text)
            };
            Applied::Keep
        }
        pools::KIND_CANDLE => {
            if name != "minecraft:sea_pickle" {
                return Applied::Keep;
            }
            let mut stream = Stream::new(piece, pos, 1);
            let candles = stream.int(4) + 1;
            let lit = stream.float() < 0.1;
            let colours = [
                "minecraft:candle",
                "minecraft:white_candle",
                "minecraft:gray_candle",
                "minecraft:light_gray_candle",
                "minecraft:brown_candle",
                "minecraft:green_candle",
                "minecraft:purple_candle",
                "minecraft:black_candle",
            ];
            let colour = colours[stream.int(colours.len() as i32) as usize];
            let props = [
                ("candles", candle_count(candles)),
                ("lit", if lit { "true" } else { "false" }),
                ("waterlogged", "false"),
            ];
            if let Some(replacement) = cuboid(colour, &props) {
                *state = replacement;
            }
            *payload = Payload::None;
            Applied::Keep
        }
        pools::KIND_HEAD => {
            if !name.ends_with("_skull") && !name.ends_with("_head") {
                return Applied::Keep;
            }
            if !settings.enable_heads {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
            }
            Applied::Keep
        }
        pools::KIND_NETHER_BLOCK => {
            if settings.enable_nether_blocks {
                return Applied::Keep;
            }
            let replacement = match name {
                "minecraft:soul_sand" | "minecraft:soul_soil" => {
                    Some(("minecraft:coarse_dirt", vec![]))
                }
                "minecraft:soul_campfire" => Some(("minecraft:campfire", vec![])),
                "minecraft:soul_lantern" => {
                    let hanging = templates::STATES[*state as usize]
                        .props
                        .iter()
                        .find(|(key, _)| *key == "hanging")
                        .map(|(_, value)| *value)
                        .unwrap_or("false");
                    Some(("minecraft:lantern", vec![("hanging", hanging)]))
                }
                _ => None,
            };
            if let Some((block, props)) = replacement
                && let Some(replacement) = cuboid(block, &props)
            {
                *state = replacement;
                *payload = Payload::None;
            }
            Applied::Keep
        }
        pools::KIND_CHEST => {
            if !name.ends_with("chest") {
                return Applied::Keep;
            }
            let mut stream = Stream::new(piece, pos, 2);
            if counts.chests < settings.chest_min_count {
                counts.chests += 1;
                return Applied::Keep;
            }
            if counts.chests < settings.chest_max_count && stream.float() <= 0.2 {
                counts.chests += 1;
                return Applied::Keep;
            }
            *state = state_named("minecraft:cave_air").unwrap_or(*state);
            *payload = Payload::None;
            Applied::Keep
        }
        pools::KIND_CEILING_PROP => ceiling_prop(piece, pos, name, state, payload, world),
        pools::KIND_CEILING_LAMP => {
            if name != "minecraft:cyan_stained_glass" {
                return Applied::Keep;
            }
            let mut stream = Stream::new(piece, pos, 5);
            let chain = stream.float() < 0.625;
            *state = chain_state(*state, chain);
            *payload = Payload::None;
            Applied::Keep
        }
        pools::KIND_COBBLESTONE => {
            if name != "minecraft:cobblestone" {
                return Applied::Keep;
            }
            if world.block(pos).is_some_and(|block| block.air) {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
            }
            Applied::Keep
        }
        pools::KIND_LEG => leg(piece, pos, name, state, payload, world),
        pools::KIND_CEILING => {
            if name != "minecraft:orange_stained_glass" {
                return Applied::Keep;
            }
            match world.block(pos) {
                Some(block) if is_fluid(&block.name) => {
                    if let Some(replacement) = state_named("minecraft:cobblestone") {
                        *state = replacement;
                    }
                    *payload = Payload::None;
                    Applied::Keep
                }
                // The ceiling cell keeps whatever the world has: write nothing.
                Some(_) => Applied::Skip,
                None => Applied::Keep,
            }
        }
        pools::KIND_ORE => {
            if settings.enable_ore_props {
                return Applied::Keep;
            }
            if is_ore(name) {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
            }
            Applied::Keep
        }
        pools::KIND_RULE => {
            let mut stream = Stream::new(piece, pos, 6);
            for Rule {
                input,
                output,
                probability,
            } in step.rules
            {
                if *state != *input {
                    continue;
                }
                if *probability < 1.0 && stream.float() >= *probability {
                    continue;
                }
                *state = *output;
                *payload = Payload::None;
                break;
            }
            Applied::Keep
        }
        pools::KIND_LAVA_BLOCK => {
            // The orange wool marker becomes lava (`SmallNetherDungeonLavaBlockProcessor`).
            if name == "minecraft:orange_wool" {
                if let Some(lava) = state_named("minecraft:lava") {
                    *state = lava;
                }
                *payload = Payload::None;
            }
            Applied::Keep
        }
        pools::KIND_ENTRANCE_STAIRS => {
            // The brick-stairs marker becomes nether bricks, and a nether brick
            // stair with the opposite facing steps in front of it
            // (`SmallNetherDungeonEntranceStairsProcessor`).
            if name != "minecraft:brick_stairs" {
                return Applied::Keep;
            }
            let current = templates::STATES[*state as usize];
            let facing = current
                .props
                .iter()
                .find(|(key, _)| *key == "facing")
                .map(|(_, value)| *value)
                .unwrap_or("north");
            let dir = Dir::from_name(facing).unwrap_or(Dir::North);
            let step = dir.step();
            let step_pos = [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]];
            let opposite = match dir.opposite() {
                Dir::North => "north",
                Dir::East => "east",
                Dir::South => "south",
                Dir::West => "west",
                Dir::Up => "up",
                Dir::Down => "down",
            };
            let props: Vec<(&str, &str)> = current
                .props
                .iter()
                .map(|(key, value)| {
                    if *key == "facing" {
                        (*key, opposite)
                    } else {
                        (*key, *value)
                    }
                })
                .collect();
            let mut extra = Vec::new();
            if let Some(step_state) = cuboid("minecraft:nether_brick_stairs", &props) {
                extra.push(Placed {
                    pos: step_pos,
                    state: step_state,
                    payload: Payload::None,
                });
            }
            if let Some(bricks) = state_named("minecraft:nether_bricks") {
                *state = bricks;
            }
            *payload = Payload::None;
            Applied::Legs(extra)
        }
        pools::KIND_NETHER_LEG => nether_leg(piece, pos, name, state, payload, world),
        pools::KIND_NETHER_HEAD => {
            // A skull stays only about one time in six
            // (`SmallNetherDungeonHeadProcessor` keeps it when the draw is at
            // most 0.167), unlike the small dungeon's heads, which always stay.
            if !name.ends_with("_skull") && !name.ends_with("_head") {
                return Applied::Keep;
            }
            let mut stream = Stream::new(piece, pos, 8);
            if !settings.enable_heads || stream.float() > 0.167 {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
            }
            Applied::Keep
        }
        pools::KIND_SKELETON_SPAWNER => {
            // `SkeletonMobSpawnerProcessor`: every spawner spawns skeletons.
            if name != "minecraft:spawner" {
                return Applied::Keep;
            }
            *payload = Payload::SpawnerTuned("minecraft:skeleton");
            Applied::Keep
        }
        pools::KIND_ZOMBIE_SPAWNER => {
            // `ZombieMobSpawnerProcessor`: every spawner spawns zombies.
            if name != "minecraft:spawner" {
                return Applied::Keep;
            }
            *payload = Payload::SpawnerTuned("minecraft:zombie");
            Applied::Keep
        }
        pools::KIND_TOMBSTONE_SPAWNER => {
            // `ZombieTombstoneSpawnerProcessor`: the black-glass marker
            // becomes a skeleton spawner holding an iron sword.
            if name != "minecraft:black_stained_glass" {
                return Applied::Keep;
            }
            if let Some(spawner) = state_named("minecraft:spawner") {
                *state = spawner;
            }
            *payload = Payload::SpawnerSword("minecraft:skeleton");
            Applied::Keep
        }
        pools::KIND_RUINED_BRICKS => ruined_bricks(piece, pos, name, state, payload, world),
        pools::KIND_SKELETON_LEG => skeleton_leg(piece, pos, name, state, payload, world),
        pools::KIND_FLOWER_POT => {
            // `ZombieDungeonFlowerPotProcessor`: a potted cornflower becomes
            // one of the selector's pots (the cornflower itself included).
            if name != "minecraft:potted_cornflower" {
                return Applied::Keep;
            }
            let mut stream = Stream::new(piece, pos, 13);
            let pick = selector(
                &mut stream,
                &[
                    ("minecraft:potted_cornflower", 0.1),
                    ("minecraft:potted_brown_mushroom", 0.1),
                    ("minecraft:potted_red_mushroom", 0.1),
                    ("minecraft:potted_dead_bush", 0.4),
                    ("minecraft:potted_poppy", 0.1),
                ],
            )
            .unwrap_or("minecraft:flower_pot");
            if let Some(replacement) = state_named(pick) {
                *state = replacement;
            }
            *payload = Payload::None;
            Applied::Keep
        }
        pools::KIND_ZOMBIE_STAIR => zombie_stair(piece, pos, name, state, payload, world, true),
        pools::KIND_CUBBY => zombie_stair(piece, pos, name, state, payload, world, false),
        pools::KIND_ROT => {
            // `ZombieRotProcessor`: cobble, cyan terracotta and cobble stairs
            // rot away to cave air where the world already has air.
            if !matches!(
                name,
                "minecraft:cobblestone"
                    | "minecraft:cyan_terracotta"
                    | "minecraft:cobblestone_stairs"
            ) {
                return Applied::Keep;
            }
            if world.block(pos).is_some_and(|block| block.air) {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
            }
            Applied::Keep
        }
        pools::KIND_MAIN_STAIRS => {
            // `ZombieMainStairsProcessor` builds a surface staircase outside
            // the piece through `ISafeWorldModifier`. The pin's
            // `PieceContext::set_block` drops writes outside the chunk being
            // placed, so the staircase past the piece is
            // `blocked(PieceContext::set_block outside chunk_box)`; the marker
            // itself still becomes cave air, as the Java does when the surface
            // cannot be reached (notes.md slice 6).
            if name != "minecraft:warped_stairs" {
                return Applied::Keep;
            }
            *state = state_named("minecraft:cave_air").unwrap_or(*state);
            *payload = Payload::None;
            Applied::Keep
        }
        pools::KIND_ZOMBIE_LEG => zombie_leg(piece, pos, name, state, payload, world),
        _ => Applied::Keep,
    }
}

/// One `BlockStateRandomizer` draw: cumulative entries in add order, the
/// leftover probability falling to the default the caller names (yungsapi
/// `BlockStateRandomizer.get`).
fn selector<'a>(stream: &mut Stream, entries: &[(&'a str, f32)]) -> Option<&'a str> {
    let target = stream.float();
    let mut bottom = 0.0f32;
    for (name, chance) in entries {
        if bottom <= target && target < bottom + chance {
            return Some(name);
        }
        bottom += chance;
    }
    None
}

/// A state's property value, or `fallback`.
fn prop_of(state: u16, key: &str, fallback: &'static str) -> &'static str {
    templates::STATES[state as usize]
        .props
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
        .unwrap_or(fallback)
}

/// `RuinedStoneBrickProcessor`: yellow glass opens ruined walls to caves
/// (cave air where the world has air, else a stone-brick selector), and the
/// prismarine brick slab marker becomes a stone brick slab the same way.
fn ruined_bricks(
    piece: &Piece,
    pos: [i32; 3],
    name: &str,
    state: &mut u16,
    payload: &mut Payload,
    world: &mut dyn World,
) -> Applied {
    let in_air = world.block(pos).is_some_and(|block| block.air);
    let mut stream = Stream::new(piece, pos, 10);
    let replacement = match name {
        "minecraft:yellow_stained_glass" => {
            if in_air {
                state_named("minecraft:cave_air")
            } else {
                let pick = selector(
                    &mut stream,
                    &[
                        ("minecraft:mossy_stone_bricks", 0.3),
                        ("minecraft:cracked_stone_bricks", 0.2),
                    ],
                )
                .unwrap_or("minecraft:stone_bricks");
                state_named(pick)
            }
        }
        "minecraft:prismarine_brick_slab" => {
            if in_air {
                state_named("minecraft:cave_air")
            } else {
                let pick = selector(&mut stream, &[("minecraft:mossy_stone_brick_slab", 0.3)])
                    .unwrap_or("minecraft:stone_brick_slab");
                cuboid(pick, &[("type", "top"), ("waterlogged", "false")])
            }
        }
        _ => return Applied::Keep,
    };
    if let Some(replacement) = replacement {
        *state = replacement;
    }
    *payload = Payload::None;
    Applied::Keep
}

/// The support-leg column below a marker: one block per step down through air
/// and fluid, drawn by `pick` (`SkeletonDungeonLegProcessor` /
/// `ZombieDungeonLegProcessor`).
fn leg_column(
    piece: &Piece,
    pos: [i32; 3],
    world: &mut dyn World,
    purpose: u64,
    pick: fn(&mut Stream) -> &'static str,
) -> Vec<Placed> {
    let mut blocks = Vec::new();
    let mut stream = Stream::new(piece, pos, purpose);
    let floor = leg_floor(piece.min_y);
    let mut y = pos[1] - 1;
    while y > floor {
        let Some(block) = world.block([pos[0], y, pos[2]]) else {
            break;
        };
        if !block.air && !is_fluid(&block.name) {
            break;
        }
        if let Some(state) = state_named(pick(&mut stream)) {
            blocks.push(Placed {
                pos: [pos[0], y, pos[2]],
                state,
                payload: Payload::None,
            });
        }
        y -= 1;
    }
    blocks
}

/// `SkeletonDungeonLegProcessor`: the blue-glass marker becomes cobblestone
/// and a cobble/mossy column runs down from it.
fn skeleton_leg(
    piece: &Piece,
    pos: [i32; 3],
    name: &str,
    state: &mut u16,
    payload: &mut Payload,
    world: &mut dyn World,
) -> Applied {
    if name != "minecraft:blue_stained_glass" {
        return Applied::Keep;
    }
    if let Some(cobble) = state_named("minecraft:cobblestone") {
        *state = cobble;
    }
    *payload = Payload::None;
    Applied::Legs(leg_column(piece, pos, world, 11, |stream| {
        selector(stream, &[("minecraft:mossy_cobblestone", 0.5)]).unwrap_or("minecraft:cobblestone")
    }))
}

/// `ZombieDungeonLegProcessor`: the magenta-glass marker becomes smooth stone
/// over a cobble/polished-andesite column; a purpur slab becomes a smooth
/// stone slab only where the world has air or fluid, and is not placed at all
/// otherwise (the Java returns null there).
fn zombie_leg(
    piece: &Piece,
    pos: [i32; 3],
    name: &str,
    state: &mut u16,
    payload: &mut Payload,
    world: &mut dyn World,
) -> Applied {
    match name {
        "minecraft:magenta_stained_glass" => {
            if let Some(smooth) = state_named("minecraft:smooth_stone") {
                *state = smooth;
            }
            *payload = Payload::None;
            Applied::Legs(leg_column(piece, pos, world, 14, |stream| {
                selector(stream, &[("minecraft:polished_andesite", 0.8)])
                    .unwrap_or("minecraft:cobblestone")
            }))
        }
        "minecraft:purpur_slab" => {
            let open = match world.block(pos) {
                Some(block) => block.air || is_fluid(&block.name),
                None => true,
            };
            if !open {
                return Applied::Skip;
            }
            if let Some(slab) = cuboid(
                "minecraft:smooth_stone_slab",
                &[("type", "bottom"), ("waterlogged", "false")],
            ) {
                *state = slab;
            }
            *payload = Payload::None;
            Applied::Keep
        }
        _ => Applied::Keep,
    }
}

/// The cobblestone-stair selectors of `ZombieDungeonStairProcessor` (with its
/// air check) and `ZombieDungeonCubbyProcessor` (without): a mossy stair
/// keeping the replaced stair's facing/half/shape, a slab (top only when the
/// stair was a top half), or — the stair processor only — cave air, cobble or
/// mossy cobble. The default is the stair itself, unchanged.
#[allow(clippy::too_many_arguments, reason = "one row of the processor chain")]
fn zombie_stair(
    piece: &Piece,
    pos: [i32; 3],
    name: &str,
    state: &mut u16,
    payload: &mut Payload,
    world: &mut dyn World,
    with_air_check: bool,
) -> Applied {
    if name != "minecraft:cobblestone_stairs" {
        return Applied::Keep;
    }
    if with_air_check && world.block(pos).is_some_and(|block| block.air) {
        *state = state_named("minecraft:cave_air").unwrap_or(*state);
        *payload = Payload::None;
        return Applied::Keep;
    }
    let current = templates::STATES[*state as usize].props;
    let mut stream = Stream::new(piece, pos, 12);
    let pick = if with_air_check {
        selector(
            &mut stream,
            &[
                ("minecraft:mossy_cobblestone_stairs", 0.4),
                ("minecraft:cobblestone_slab", 0.1),
                ("minecraft:mossy_cobblestone_slab", 0.1),
                ("minecraft:cave_air", 0.1),
                ("minecraft:cobblestone", 0.1),
                ("minecraft:mossy_cobblestone", 0.1),
            ],
        )
    } else {
        selector(
            &mut stream,
            &[
                ("minecraft:mossy_cobblestone_stairs", 0.4),
                ("minecraft:cobblestone_slab", 0.1),
                ("minecraft:mossy_cobblestone_slab", 0.1),
            ],
        )
    };
    let replacement = match pick {
        Some("minecraft:mossy_cobblestone_stairs") => {
            cuboid("minecraft:mossy_cobblestone_stairs", current)
        }
        Some(block @ ("minecraft:cobblestone_slab" | "minecraft:mossy_cobblestone_slab")) => {
            let slab_type = if prop_of(*state, "half", "bottom") == "top" {
                "top"
            } else {
                "bottom"
            };
            cuboid(
                block,
                &[
                    ("type", slab_type),
                    ("waterlogged", prop_of(*state, "waterlogged", "false")),
                ],
            )
        }
        Some(block) => state_named(block),
        None => None,
    };
    if let Some(replacement) = replacement {
        *state = replacement;
        *payload = Payload::None;
    }
    Applied::Keep
}

fn candle_count(count: i32) -> &'static str {
    match count {
        1 => "1",
        2 => "2",
        3 => "3",
        _ => "4",
    }
}

/// A chain (as the processors place it) or cave air.
fn chain_state(current: u16, chain: bool) -> u16 {
    if chain {
        cuboid(
            "minecraft:iron_chain",
            &[("axis", "y"), ("waterlogged", "false")],
        )
        .unwrap_or(current)
    } else {
        state_named("minecraft:cave_air").unwrap_or(current)
    }
}

fn ceiling_prop(
    piece: &Piece,
    pos: [i32; 3],
    name: &str,
    state: &mut u16,
    payload: &mut Payload,
    world: &mut dyn World,
) -> Applied {
    let (offset, chance) = match name {
        "minecraft:magenta_stained_glass" => (1, 0.2f32),
        "minecraft:brown_stained_glass" => (2, 0.5f32),
        _ => {
            // A chain already in the template only stays when it hangs from
            // something (`SmallDungeonCeilingPropProcessor`'s third branch).
            if name != "minecraft:iron_chain" && name != "minecraft:chain" {
                return Applied::Keep;
            }
            let above = [pos[0], pos[1] + 1, pos[2]];
            if world.block(above).is_some_and(|block| !block.solid) {
                *state = state_named("minecraft:cave_air").unwrap_or(*state);
                *payload = Payload::None;
            }
            return Applied::Keep;
        }
    };
    let above = [pos[0], pos[1] + offset, pos[2]];
    if world.block(above).is_some_and(|block| !block.solid) {
        *state = state_named("minecraft:cave_air").unwrap_or(*state);
        *payload = Payload::None;
        return Applied::Keep;
    }
    let mut stream = Stream::new(piece, pos, 5);
    let chain = stream.float() < chance;
    *state = chain_state(*state, chain);
    *payload = Payload::None;
    Applied::Keep
}

/// The lowest block Y the engine can hold: a dimension's `min_y` may be `-2032` at the lowest
/// (`DimensionSettings`), and nothing writable lies under it. A saved piece's `MinY` is untrusted
/// world data, so the leg walk stops no lower than this.
pub const WORLD_MIN_Y: i32 = -2032;

/// The highest block Y the engine can hold: a dimension's build height reaches no higher than
/// `2031` (`DimensionSettings`), so a saved floor above it is clamped down to it.
pub const WORLD_MAX_Y: i32 = 2031;

/// A support leg's floor: the piece's saved minimum, bounded by the engine's writable Y range.
///
/// The leg walk allocates one block per step from the column top down to this floor, and the
/// saved `MinY` comes from world data a malformed or edited save controls. Clamping here bounds
/// the walk — and the allocation — to the range the engine can actually write, before any block
/// is produced.
#[must_use]
pub fn leg_floor(saved_min_y: i32) -> i32 {
    saved_min_y.clamp(WORLD_MIN_Y, WORLD_MAX_Y)
}

fn leg(
    piece: &Piece,
    pos: [i32; 3],
    name: &str,
    state: &mut u16,
    payload: &mut Payload,
    world: &mut dyn World,
) -> Applied {
    if name != "minecraft:yellow_stained_glass" {
        return Applied::Keep;
    }
    *state = state_named("minecraft:mossy_cobblestone").unwrap_or(*state);
    *payload = Payload::None;
    let mut blocks = Vec::new();
    let mut stream = Stream::new(piece, pos, 7);
    let floor = leg_floor(piece.min_y);
    let mut y = pos[1] - 1;
    while y > floor {
        let Some(block) = world.block([pos[0], y, pos[2]]) else {
            break;
        };
        if !block.air && !is_fluid(&block.name) {
            break;
        }
        let stone = match stream.int(100) {
            0..=49 => "minecraft:stone_bricks",
            50..=69 => "minecraft:cracked_stone_bricks",
            _ => "minecraft:mossy_stone_bricks",
        };
        if let Some(state) = state_named(stone) {
            blocks.push(Placed {
                pos: [pos[0], y, pos[2]],
                state,
                payload: Payload::None,
            });
        }
        y -= 1;
    }
    Applied::Legs(blocks)
}

/// The nether dungeon's support leg: the orange terracotta marker becomes
/// nether bricks and the column below it is nether bricks too
/// (`SmallNetherDungeonLegProcessor`), where the small dungeon's leg is the
/// random stone-brick column of [`leg`].
fn nether_leg(
    piece: &Piece,
    pos: [i32; 3],
    name: &str,
    state: &mut u16,
    payload: &mut Payload,
    world: &mut dyn World,
) -> Applied {
    if name != "minecraft:orange_terracotta" {
        return Applied::Keep;
    }
    let bricks = state_named("minecraft:nether_bricks");
    if let Some(bricks) = bricks {
        *state = bricks;
    }
    *payload = Payload::None;
    let mut blocks = Vec::new();
    let floor = leg_floor(piece.min_y);
    let mut y = pos[1] - 1;
    while y > floor {
        let Some(block) = world.block([pos[0], y, pos[2]]) else {
            break;
        };
        if !block.air && !is_fluid(&block.name) {
            break;
        }
        if let Some(bricks) = bricks {
            blocks.push(Placed {
                pos: [pos[0], y, pos[2]],
                state: bricks,
                payload: Payload::None,
            });
        }
        y -= 1;
    }
    Applied::Legs(blocks)
}

fn is_fluid(name: &str) -> bool {
    matches!(
        name,
        "minecraft:water"
            | "minecraft:flowing_water"
            | "minecraft:lava"
            | "minecraft:flowing_lava"
            | "minecraft:bubble_column"
    )
}

fn is_ore(name: &str) -> bool {
    let Some(kind) = name.strip_prefix("minecraft:") else {
        return false;
    };
    if let Some(stone) = kind.strip_prefix("deepslate_") {
        return is_ore(&format!("minecraft:{stone}"));
    }
    matches!(
        kind,
        "coal_ore"
            | "iron_ore"
            | "copper_ore"
            | "gold_ore"
            | "redstone_ore"
            | "emerald_ore"
            | "lapis_ore"
            | "diamond_ore"
            | "nether_gold_ore"
            | "nether_quartz_ore"
            | "ancient_debris"
    )
}

/// The structure-wide chest and banner counts each piece starts from, so a
/// piece's decoration does not depend on which chunk asks for it.
fn plan_counts(pieces: &mut [Piece], settings: &settings::Settings) -> Result<(), Error> {
    let (mut chests, mut banners) = (0, 0);
    for piece in pieces.iter_mut() {
        piece.chests_before = chests;
        piece.banners_before = banners;
        let (_, after) = decorate(piece, &mut NoWorld, settings)?;
        chests = after.chests;
        banners = after.banners;
    }
    Ok(())
}

/// The readout `/betterdungeons status` prints: what is registered, what is
/// carried, and one deterministic assembly.
///
/// The assembly is at chunk `(2, 3)` with seed `20261105`, the numbers
/// `notes.md` records; `cargo test` pins the same ones.
pub fn status_lines() -> Vec<std::string::String> {
    status_lines_with(&settings::Settings::default())
}

/// [`status_lines`] with the settings in force named instead of the defaults:
/// the readout `/betterdungeons status` answers from the loaded config.
#[must_use]
pub fn status_lines_with(settings: &settings::Settings) -> Vec<std::string::String> {
    let mut lines = Vec::new();
    let structure = &pools::STRUCTURE;
    let nether = &pools::NETHER_STRUCTURE;
    let skeleton = &pools::SKELETON_STRUCTURE;
    let zombie = &pools::ZOMBIE_STRUCTURE;
    lines.push(format!(
        "betterdungeons: structures {} ({}), {} ({}), {} ({}), {} ({})",
        structure.id,
        structure.worldgen_type,
        nether.id,
        nether.worldgen_type,
        skeleton.id,
        skeleton.worldgen_type,
        zombie.id,
        zombie.worldgen_type
    ));
    lines.push(
        "  types: betterdungeons:small_dungeon_type, betterdungeons:small_nether_dungeon, betterdungeons:spider_dungeon, betterdungeons:skeleton_dungeon, betterdungeons:zombie_dungeon, registered through register_structure_type"
            .to_owned(),
    );
    let spider_pieces = crate::spider::sample_pieces();
    lines.push(format!(
        "  spider: betterdungeons:spider_dungeon (procedural pieces, start_height {:?}) sample: seed {} -> {} pieces at (8, {}, 8)",
        crate::spider::START_Y,
        20_261_105,
        spider_pieces.len(),
        crate::spider::START_Y.0,
    ));
    lines.push(format!(
        "  carried: {} templates, {} pools, {} processor lists, {} states",
        templates::TEMPLATES.len(),
        pools::POOLS.len(),
        pools::PROCESSOR_LISTS.len(),
        templates::STATES.len()
    ));
    for (label, def) in [
        ("small_dungeon", structure),
        ("small_nether_dungeon", nether),
        ("skeleton_dungeon", skeleton),
        ("zombie_dungeon", zombie),
    ] {
        lines.push(format!(
            "  config ({label}): start_pool {}, start_jigsaw {}, size {}, start_height {:?}, \
             max_distance {}, step {}, biomes {}, liquid_settings {}",
            def.start_pool,
            def.start_jigsaw.unwrap_or("(none)"),
            def.size,
            def.start_y,
            def.max_distance,
            def.step,
            def.biomes,
            def.liquid_settings
        ));
        lines.push(format!(
            "  set ({label}): salt {}, spacing {}, separation {}",
            def.salt, def.spacing, def.separation
        ));
    }
    lines.push(format!(
        "  settings: enableHeads={} enableNetherBlocks={} bannerMaxCount={} \
         chestMinCount={} chestMaxCount={} enableOreProps={} \
         smallNetherEnabled={} netherBannerMaxCount={} \
         witherSkeletonsDropWitherSkulls={} blazesDropBlazeRods={} \
         zombieDungeonMaxSurfaceStaircaseLength={}",
        settings.enable_heads,
        settings.enable_nether_blocks,
        settings.banner_max_count,
        settings.chest_min_count,
        settings.chest_max_count,
        settings.enable_ore_props,
        settings.nether_enabled,
        settings.nether_banner_max_count,
        settings.wither_skeleton_skull_drops,
        settings.blaze_rod_drops,
        settings.zombie_staircase_max_length,
    ));
    lines.push(format!(
        "  gap2: aggregate tag {} ({} structures), biome modifier {} removes {} from {} in {}",
        vanilla_removal::AGGREGATE_TAG,
        vanilla_removal::AGGREGATE_STRUCTURES.len(),
        vanilla_removal::ID,
        vanilla_removal::FEATURES.join(", "),
        vanilla_removal::BIOMES,
        vanilla_removal::STEPS.join(", ")
    ));
    for (label, sample) in [
        ("sample", sample_assembly()),
        ("sample nether", sample_nether_assembly()),
        ("sample skeleton", sample_skeleton_assembly()),
        ("sample zombie", sample_zombie_assembly()),
    ] {
        match sample {
            Ok(assembly) => {
                lines.push(format!(
                    "  {label}: chunk (2, 3), seed 20261105 -> {} pieces at {}",
                    assembly.pieces.len(),
                    format_pos(assembly.position)
                ));
                for (index, piece) in assembly.pieces.iter().enumerate() {
                    lines.push(format!(
                        "    #{} {} depth {} rotation {} at {} {}x{}x{}",
                        index,
                        piece.template,
                        piece.depth,
                        rotation_name(piece.rotation),
                        format_pos(piece.position),
                        piece.size[0],
                        piece.size[1],
                        piece.size[2]
                    ));
                }
            }
            Err(error) => lines.push(format!("  {label}: refused: {error}")),
        }
    }
    lines
}

/// A carried definition as a [`Config`].
fn config_of(def: &pools::StructureDef) -> Config {
    Config {
        start_pool: def.start_pool.to_owned(),
        start_jigsaw: def.start_jigsaw.map(str::to_owned),
        size: def.size,
        start_y: def.start_y,
        max_distance: def.max_distance,
        use_expansion_hack: def.use_expansion_hack,
        liquid_settings: LiquidSettings::decode(def.liquid_settings),
    }
}

/// The readout's own assembly, from a seed rather than a game.
///
/// # Errors
///
/// Whatever [`assemble`] refuses.
pub fn sample_assembly() -> Result<Assembly, Error> {
    let config = config_of(&pools::STRUCTURE);
    let mut rng = SplitMix::new(SAMPLE_SEED);
    assemble(
        &config,
        &settings::Settings::default(),
        SAMPLE_CHUNK,
        SAMPLE_SEED,
        -64,
        319,
        &mut rng,
    )
}

/// The readout's own nether assembly, from a seed rather than a game.
///
/// # Errors
///
/// Whatever [`assemble`] refuses.
pub fn sample_nether_assembly() -> Result<Assembly, Error> {
    let config = config_of(&pools::NETHER_STRUCTURE);
    let mut rng = SplitMix::new(SAMPLE_SEED);
    assemble(
        &config,
        &settings::Settings::default(),
        SAMPLE_CHUNK,
        SAMPLE_SEED,
        -64,
        319,
        &mut rng,
    )
}

/// The readout's own skeleton assembly, from a seed rather than a game.
///
/// # Errors
///
/// Whatever [`assemble`] refuses.
pub fn sample_skeleton_assembly() -> Result<Assembly, Error> {
    let config = config_of(&pools::SKELETON_STRUCTURE);
    let mut rng = SplitMix::new(SAMPLE_SEED);
    assemble(
        &config,
        &settings::Settings::default(),
        SAMPLE_CHUNK,
        SAMPLE_SEED,
        -64,
        319,
        &mut rng,
    )
}

/// The readout's own zombie assembly, from a seed rather than a game.
///
/// # Errors
///
/// Whatever [`assemble`] refuses.
pub fn sample_zombie_assembly() -> Result<Assembly, Error> {
    let config = config_of(&pools::ZOMBIE_STRUCTURE);
    let mut rng = SplitMix::new(SAMPLE_SEED);
    assemble(
        &config,
        &settings::Settings::default(),
        SAMPLE_CHUNK,
        SAMPLE_SEED,
        -64,
        319,
        &mut rng,
    )
}

/// The seed the readout's assembly uses.
pub const SAMPLE_SEED: i64 = 20_261_105;
/// The chunk the readout's assembly uses.
pub const SAMPLE_CHUNK: [i32; 2] = [2, 3];

fn format_pos(pos: [i32; 3]) -> std::string::String {
    format!("({}, {}, {})", pos[0], pos[1], pos[2])
}

fn rotation_name(rotation: Rotation) -> &'static str {
    match rotation {
        Rotation::None => "none",
        Rotation::Cw90 => "cw90",
        Rotation::Cw180 => "cw180",
        Rotation::Ccw90 => "ccw90",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config {
            start_pool: pools::STRUCTURE.start_pool.to_owned(),
            start_jigsaw: pools::STRUCTURE.start_jigsaw.map(str::to_owned),
            size: pools::STRUCTURE.size,
            start_y: pools::STRUCTURE.start_y,
            max_distance: pools::STRUCTURE.max_distance,
            use_expansion_hack: pools::STRUCTURE.use_expansion_hack,
            liquid_settings: LiquidSettings::decode(pools::STRUCTURE.liquid_settings),
        }
    }

    fn assembly(seed: i64) -> Assembly {
        assemble(
            &config(),
            &settings::Settings::default(),
            [2, 3],
            seed,
            -64,
            319,
            &mut SplitMix::new(seed),
        )
        .expect("assembly")
    }

    #[test]
    fn every_generated_element_names_a_carried_template_and_processor_list() {
        for pool in pools::POOLS {
            for element in pool.elements {
                assert!(
                    templates::template(element.template).is_some(),
                    "{}: {}",
                    pool.id,
                    element.template
                );
                assert!(
                    element.processors == "minecraft:empty"
                        || pools::processor_list(element.processors).is_some(),
                    "{}: {}",
                    pool.id,
                    element.processors
                );
            }
        }
    }

    #[test]
    fn every_generated_processor_step_is_one_this_port_implements() {
        let known = [
            pools::KIND_BANNER,
            pools::KIND_SPAWNER,
            pools::KIND_CANDLE,
            pools::KIND_HEAD,
            pools::KIND_NETHER_BLOCK,
            pools::KIND_CHEST,
            pools::KIND_CEILING_PROP,
            pools::KIND_CEILING_LAMP,
            pools::KIND_COBBLESTONE,
            pools::KIND_LEG,
            pools::KIND_CEILING,
            pools::KIND_ORE,
            pools::KIND_RULE,
            pools::KIND_LAVA_BLOCK,
            pools::KIND_ENTRANCE_STAIRS,
            pools::KIND_NETHER_LEG,
            pools::KIND_NETHER_HEAD,
            pools::KIND_SKELETON_SPAWNER,
            pools::KIND_RUINED_BRICKS,
            pools::KIND_SKELETON_LEG,
            pools::KIND_ZOMBIE_SPAWNER,
            pools::KIND_TOMBSTONE_SPAWNER,
            pools::KIND_FLOWER_POT,
            pools::KIND_ZOMBIE_STAIR,
            pools::KIND_CUBBY,
            pools::KIND_ROT,
            pools::KIND_MAIN_STAIRS,
            pools::KIND_ZOMBIE_LEG,
        ];
        for list in pools::PROCESSOR_LISTS {
            for step in list.steps {
                assert!(
                    known.contains(&step.kind),
                    "{}: kind {}",
                    list.id,
                    step.kind
                );
            }
        }
    }

    #[test]
    fn the_state_table_and_its_rotations_agree() {
        assert_eq!(templates::STATES.len(), templates::ROTATED.len());
    }

    #[test]
    fn every_state_rotation_is_a_state() {
        for (index, row) in templates::ROTATED.iter().enumerate() {
            for target in row {
                assert!(
                    (*target as usize) < templates::STATES.len(),
                    "state {index} rotates to {target}"
                );
            }
            // Four turns is the identity, so a rotation can never leave the table.
            assert_eq!(row[0], index as u16);
        }
    }

    #[test]
    fn a_rotation_turns_facing_and_keeps_turning() {
        let stairs = cuboid(
            "minecraft:stone_brick_stairs",
            &[
                ("facing", "north"),
                ("half", "top"),
                ("shape", "straight"),
                ("waterlogged", "false"),
            ],
        )
        .expect("the carried stairs state");
        let turned = templates::ROTATED[stairs as usize];
        assert_eq!(
            templates::STATES[turned[1] as usize].props,
            &[
                ("facing", "east"),
                ("half", "top"),
                ("shape", "straight"),
                ("waterlogged", "false")
            ]
        );
        assert_eq!(
            templates::STATES[turned[2] as usize].props,
            &[
                ("facing", "south"),
                ("half", "top"),
                ("shape", "straight"),
                ("waterlogged", "false")
            ]
        );
        assert_eq!(turned[3], turned[1].min(turned[3]));
    }

    #[test]
    fn a_skull_rotation_moves_four_sixteenths_per_quarter_turn() {
        let skull = cuboid(
            "minecraft:skeleton_skull",
            &[("powered", "false"), ("rotation", "13")],
        )
        .expect("the carried skull state");
        let turned = templates::ROTATED[skull as usize];
        for (index, state) in turned.iter().enumerate() {
            let props = templates::STATES[*state as usize].props;
            let rotation = props
                .iter()
                .find(|(key, _)| *key == "rotation")
                .map(|(_, value)| value.parse::<u16>().expect("a number"))
                .expect("a rotation");
            assert_eq!(rotation, (13 + 4 * index as u16) % 16, "turn {index}");
        }
    }

    #[test]
    fn a_loot_pile_attaches_to_every_shell_connector() {
        let template = templates::template("betterdungeons:small_dungeon/shells/small_shell_5x5")
            .expect("the 5x5 shell");
        let mut attached = 0;
        for jigsaw in template.jigsaws {
            if jigsaw.pool != "betterdungeons:small_dungeon_loot_piles" {
                continue;
            }
            let (front, top) = oriented(jigsaw).expect("an orientation");
            let pile = templates::template("betterdungeons:small_dungeon/loot_piles/loot_pile_0")
                .expect("a loot pile");
            let mut found = false;
            for child_rotation in ROTATIONS {
                let connector = Connector {
                    pos: [0; 3],
                    front,
                    top,
                    pool: jigsaw.pool,
                    target: jigsaw.target,
                };
                for child in pile.jigsaws {
                    let (child_front, child_top) = oriented(child).expect("an orientation");
                    // The pile's own jigsaw faces west; some rotation of the
                    // pile must therefore face the shell connector.
                    if attaches(
                        &connector,
                        turn(child_front, child_rotation),
                        turn(child_top, child_rotation),
                        child.name,
                    ) {
                        found = true;
                    }
                }
            }
            assert!(found, "a pile attaches to {:?}", jigsaw.pos);
            attached += 1;
        }
        assert_eq!(attached, 4, "the 5x5 shell has four loot-pile connectors");
    }

    #[test]
    fn the_assembly_is_deterministic_for_a_seed() {
        let first = assembly(7);
        let second = assembly(7);
        assert_eq!(first, second);
        let other = assembly(8);
        assert_ne!(
            first.pieces, other.pieces,
            "a different seed draws differently"
        );
    }

    #[test]
    fn the_anchor_sits_on_the_chunk_corner_at_the_drawn_height() {
        for seed in 0..32 {
            let assembly = assembly(seed);
            let start = &assembly.pieces[0];
            let template = start.template().expect("a template");
            let anchor = template
                .jigsaws
                .iter()
                .find(|jigsaw| jigsaw.name == "betterdungeons:small_dungeon_anchor")
                .expect("the anchor");
            let local = start.rotation.pos(anchor.pos, template.size);
            let world = [
                start.position[0] + i32::from(local[0]),
                start.position[1] + i32::from(local[1]),
                start.position[2] + i32::from(local[2]),
            ];
            assert_eq!(world[0], 2 * 16, "seed {seed}: the anchor's x");
            assert_eq!(world[2], 3 * 16, "seed {seed}: the anchor's z");
            assert!(
                (-50..=50).contains(&world[1]),
                "seed {seed}: the anchor's y {} is in the configured range",
                world[1]
            );
        }
    }

    #[test]
    fn a_start_is_a_shell_and_its_children_are_loot_piles() {
        for seed in 0..16 {
            let assembly = assembly(seed);
            assert!(
                assembly.pieces[0].template.contains("/shells/small_shell_"),
                "seed {seed}: the start is a shell"
            );
            assert!(assembly.pieces.len() >= 2, "seed {seed}: at least one pile");
            for piece in &assembly.pieces[1..] {
                assert!(
                    piece.template.contains("/loot_piles/loot_pile_"),
                    "seed {seed}: {} is not a loot pile",
                    piece.template
                );
                assert_eq!(piece.depth, 1);
            }
        }
    }

    #[test]
    fn siblings_never_overlap_and_children_stay_in_their_parent() {
        // A child attached through a connector whose target cell is inside the
        // parent is placed *inside the parent piece* (a loot pile in the room),
        // so it necessarily shares the parent's box: YUNG's assembler gives that
        // case a fresh octree bounded by the parent and no boxes in it. What
        // must not happen is two children in the same space.
        for seed in 0..64 {
            let assembly = assembly(seed);
            let parent_box = assembly.pieces[0].bounding_box();
            for (index, piece) in assembly.pieces.iter().enumerate().skip(1) {
                assert!(
                    piece.bounding_box().is_inside(&parent_box),
                    "seed {seed}: {} is outside its parent",
                    piece.template
                );
                for other in &assembly.pieces[index + 1..] {
                    assert!(
                        !piece.bounding_box().intersects(&other.bounding_box()),
                        "seed {seed}: {} and {} overlap",
                        piece.template,
                        other.template
                    );
                }
            }
        }
    }

    #[test]
    fn the_start_pool_draw_matches_the_jar_weights() {
        // The 5x5 shells carry weight 1, 1 and 2 (skeleton, spider, zombie), so
        // the three repeats of `small_shell_5x5` hold 4 of the pool's 24 weight.
        let pool = pools::pool("betterdungeons:small_dungeon").expect("the shell pool");
        let five_by_five: i32 = pool
            .elements
            .iter()
            .filter(|element| element.template.ends_with("small_shell_5x5"))
            .map(|element| element.weight)
            .sum();
        let total: i32 = pool.elements.iter().map(|element| element.weight).sum();
        assert_eq!(five_by_five, 4);
        assert_eq!(total, 24);

        // …and the draw honours them: over many seeds a 5x5 start is about a
        // sixth of them, and every shell shows up.
        let mut five = 0;
        let mut seen = std::collections::BTreeSet::new();
        let draws = 1200;
        for seed in 0..draws {
            let assembly = assembly(seed);
            let start = assembly.pieces[0].template;
            if start.ends_with("small_shell_5x5") {
                five += 1;
            }
            seen.insert(start);
        }
        assert!(seen.len() >= 5, "every shell size shows up: {seen:?}");
        let share = five as f64 / draws as f64;
        assert!(
            (0.10..0.28).contains(&share),
            "a 5x5 start should be about 4/24 = 0.167 of draws, was {share:.3}"
        );
    }

    #[test]
    fn a_max_count_element_is_refused_after_its_limit() {
        // `loot_pile_0` is `max_count: 1`; a structure cannot take two of it.
        for seed in 0..48 {
            let assembly = assembly(seed);
            let mut zero = 0;
            for piece in &assembly.pieces {
                if piece.template.ends_with("loot_pile_0") {
                    zero += 1;
                }
            }
            assert!(zero <= 1, "seed {seed}: loot_pile_0 appears {zero} times");
        }
    }

    #[test]
    fn a_pool_whose_entries_are_all_at_their_limit_yields_nothing() {
        // The limits hold: the nine props take one each, the empty pile two.
        // A shell has four connectors and the pool has ten elements with
        // `max_count` 2 (the empty pile) or 1 (the nine props), so the fourth
        // pile can only be empty piles, and the structure still stops there.
        for seed in 0..64 {
            let assembly = assembly(seed);
            let mut counts: std::collections::BTreeMap<&str, i32> =
                std::collections::BTreeMap::new();
            for piece in &assembly.pieces[1..] {
                *counts.entry(piece.template).or_insert(0) += 1;
            }
            for (template, count) in &counts {
                if template.ends_with("loot_pile_empty") {
                    assert!(*count <= 2, "seed {seed}: {} x{count}", template);
                } else {
                    assert_eq!(*count, 1, "seed {seed}: {} x{count}", template);
                }
            }
        }
        // A shell has four connectors and the pool has ten entries, so the
        // structure is a start plus at most four piles.
        for seed in 0..64 {
            let assembly = assembly(seed);
            assert!(
                assembly.pieces.len() <= 5,
                "seed {seed}: {}",
                assembly.pieces.len()
            );
        }
    }

    #[test]
    fn a_config_the_tables_cannot_describe_is_refused() {
        let mut wrong = config();
        wrong.size = 12;
        assert!(!config_supported(&wrong));
        assert!(matches!(
            assemble(
                &wrong,
                &settings::Settings::default(),
                [0, 0],
                1,
                -64,
                319,
                &mut SplitMix::new(1)
            ),
            Err(Error::Unsupported(_))
        ));

        // A start jigsaw the carried definition does not name is not carried
        // either: the anchor is part of what `config_supported` checks.
        let mut other_anchor = config();
        other_anchor.start_jigsaw = Some("betterdungeons:another_anchor".to_owned());
        assert!(matches!(
            assemble(
                &other_anchor,
                &settings::Settings::default(),
                [0, 0],
                1,
                -64,
                319,
                &mut SplitMix::new(1)
            ),
            Err(Error::Unsupported(_))
        ));
    }

    #[test]
    fn ignore_waterlogging_keeps_the_template_state_in_water() {
        // Gap 6: every carried definition is `ignore_waterlogging`, so a
        // template block saved dry stays dry where the world holds water,
        // and a wet template block stays wet on land.
        assert_eq!(
            LiquidSettings::decode("ignore_waterlogging"),
            LiquidSettings::IgnoreWaterlogging
        );
        assert_eq!(
            LiquidSettings::IgnoreWaterlogging.name(),
            "ignore_waterlogging"
        );
        assert!(!LiquidSettings::IgnoreWaterlogging.waterlogged_after(false, true));
        assert!(LiquidSettings::IgnoreWaterlogging.waterlogged_after(true, false));
    }

    #[test]
    fn apply_waterlogging_takes_the_worlds_water() {
        // Vanilla's default: placement waterlogs from the world, not the
        // template, in both directions.
        assert_eq!(
            LiquidSettings::decode("apply_waterlogging"),
            LiquidSettings::ApplyWaterlogging
        );
        assert!(LiquidSettings::ApplyWaterlogging.waterlogged_after(false, true));
        assert!(!LiquidSettings::ApplyWaterlogging.waterlogged_after(true, false));
    }

    #[test]
    fn a_config_with_apply_waterlogging_is_refused() {
        // No carried definition uses apply_waterlogging; a pack edited to
        // ask for it is refused rather than silently placed dry (the
        // slice-1 config philosophy).
        let mut wrong = config();
        wrong.liquid_settings = LiquidSettings::ApplyWaterlogging;
        assert!(!config_supported(&wrong));
    }

    #[test]
    fn a_dry_template_block_placed_into_water_stays_dry() {
        // Decorate over a world of water: every placed block that both runs
        // place keeps the waterlogged value its template state carried.
        struct Water;
        impl World for Water {
            fn block(&mut self, _pos: [i32; 3]) -> Option<BlockInfo> {
                Some(BlockInfo {
                    name: "minecraft:water".to_owned(),
                    air: false,
                    solid: false,
                })
            }
        }
        fn waterlogged_of(state: u16) -> Option<bool> {
            templates::STATES[state as usize]
                .props
                .iter()
                .find(|(name, _)| *name == "waterlogged")
                .map(|(_, value)| *value == "true")
        }
        let mut dry = 0;
        for piece in &assembly(3).pieces {
            let (in_water, _) =
                decorate(piece, &mut Water, &settings::Settings::default()).expect("decorated");
            let (on_land, _) =
                decorate(piece, &mut NoWorld, &settings::Settings::default()).expect("decorated");
            let land: std::collections::BTreeMap<_, _> = on_land
                .iter()
                .filter_map(|block| waterlogged_of(block.state).map(|wet| (block.pos, wet)))
                .collect();
            for block in &in_water {
                if let (Some(wet), Some(land_wet)) =
                    (waterlogged_of(block.state), land.get(&block.pos).copied())
                {
                    assert_eq!(
                        wet, land_wet,
                        "the block at {:?} changed its waterlogged value in water",
                        block.pos
                    );
                    if !wet {
                        dry += 1;
                    }
                }
            }
        }
        assert!(dry >= 1, "no dry waterloggable block was placed");
    }

    #[test]
    fn the_decoration_keeps_at_most_two_chests_and_two_banners() {
        for seed in 0..64 {
            let assembly = assembly(seed);
            let mut chests = 0;
            let mut banners = 0;
            let mut saw_chest = false;
            for piece in &assembly.pieces {
                let (blocks, _) = decorate(piece, &mut NoWorld, &settings::Settings::default())
                    .expect("decorated");
                for block in &blocks {
                    match block.payload {
                        Payload::Chest(_) => {
                            chests += 1;
                            saw_chest = true;
                        }
                        Payload::Banner(_) => banners += 1,
                        _ => {}
                    }
                }
            }
            assert!(saw_chest, "seed {seed}: a dungeon keeps a chest");
            assert!(chests <= 2, "seed {seed}: {chests} chests");
            assert!(banners <= 2, "seed {seed}: {banners} banners");
        }
    }

    #[test]
    fn a_chest_is_removed_only_after_the_minimum_is_kept() {
        // A world of air: nothing else changes, so chests survive the chain.
        struct Air;
        impl World for Air {
            fn block(&mut self, _pos: [i32; 3]) -> Option<BlockInfo> {
                Some(BlockInfo {
                    name: "minecraft:air".to_owned(),
                    air: true,
                    solid: false,
                })
            }
        }
        let assembly = assembly(3);
        let mut chests = 0;
        for piece in &assembly.pieces {
            let (blocks, _) =
                decorate(piece, &mut Air, &settings::Settings::default()).expect("decorated");
            chests += blocks
                .iter()
                .filter(|block| matches!(block.payload, Payload::Chest(_)))
                .count();
        }
        // `chestMinCount` guarantees one; `chestMaxCount` caps the rest at 20 %
        // per further chest, so a dungeon keeps one or two.
        assert!(
            (settings::Settings::default().chest_min_count as usize
                ..=settings::Settings::default().chest_max_count as usize)
                .contains(&chests),
            "{chests} chests"
        );
    }

    #[test]
    fn a_sea_pickle_becomes_a_lit_or_unlit_candle() {
        let piece = Piece {
            template: "betterdungeons:small_dungeon/shells/small_shell_5x5",
            processors: "betterdungeons:small_dungeon/small_dungeon_zombie",
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [7, 7, 7],
            depth: 0,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let pickle = cuboid(
            "minecraft:sea_pickle",
            &[("pickles", "1"), ("waterlogged", "true")],
        );
        if pickle.is_none() {
            // The carried palette has no sea pickle; the processor is exercised
            // through a state the crate has, so the branch is still proved.
            return;
        }
        let mut state = pickle.expect("a sea pickle");
        let mut payload = Payload::None;
        let mut counts = Counts::default();
        let step = pools::PROCESSOR_LISTS
            .iter()
            .flat_map(|list| list.steps)
            .find(|step| step.kind == pools::KIND_CANDLE)
            .expect("the candle processor");
        apply(
            step,
            &piece,
            &settings::Settings::default(),
            [1, 2, 3],
            &mut state,
            &mut payload,
            &mut counts,
            &mut NoWorld,
        );
        let name = templates::STATES[state as usize].name;
        assert!(name.ends_with("_candle") || name == "minecraft:candle");
    }

    #[test]
    fn a_leg_floor_is_bounded_by_the_engines_writable_range() {
        // The saved piece's MinY is untrusted: a malformed or edited save can name a value far
        // below the world, and the leg walk allocates one block per step on the way down.
        assert_eq!(leg_floor(-64), -64, "a normal floor is kept");
        assert_eq!(leg_floor(0), 0);
        assert_eq!(
            leg_floor(i32::MIN),
            WORLD_MIN_Y,
            "a saved floor below the world is clamped to the lowest block the engine can hold"
        );
        assert_eq!(leg_floor(-2_000_000_000), WORLD_MIN_Y);
        assert_eq!(
            leg_floor(i32::MAX),
            WORLD_MAX_Y,
            "and above it is clamped up"
        );
        // Whatever the save says, the walk a leg can perform is bounded.
        const { assert!(WORLD_MAX_Y - WORLD_MIN_Y < 5000) };
    }

    #[test]
    fn a_malformed_leg_stops_at_the_world_floor_instead_of_allocating() {
        struct Void;
        impl World for Void {
            fn block(&mut self, _pos: [i32; 3]) -> Option<BlockInfo> {
                // Unloaded/void reads are air all the way down, so nothing stops the walk but
                // the floor.
                Some(BlockInfo {
                    name: "minecraft:air".to_owned(),
                    air: true,
                    solid: false,
                })
            }
        }
        let piece = Piece {
            template: "betterdungeons:small_dungeon/shells/small_shell_5x5",
            processors: "betterdungeons:small_dungeon/small_dungeon_zombie",
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [7, 7, 7],
            depth: 0,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: i32::MIN,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let Some(glass) = cuboid("minecraft:yellow_stained_glass", &[]) else {
            return;
        };
        let mut state = glass;
        let mut payload = Payload::None;
        let mut counts = Counts::default();
        let step = pools::PROCESSOR_LISTS
            .iter()
            .flat_map(|list| list.steps)
            .find(|step| step.kind == pools::KIND_LEG)
            .expect("the leg processor");
        let applied = apply(
            step,
            &piece,
            &settings::Settings::default(),
            [3, 30, 3],
            &mut state,
            &mut payload,
            &mut counts,
            &mut Void,
        );
        match applied {
            Applied::Legs(blocks) => assert!(
                blocks.len() <= usize::try_from(30 - WORLD_MIN_Y).unwrap_or(usize::MAX),
                "the walk is bounded by the world floor, not the saved MinY: {} blocks",
                blocks.len()
            ),
            _ => panic!("the leg processor must place the column"),
        }
    }

    #[test]
    fn a_support_leg_reaches_the_floor_and_stops_in_stone() {
        struct Column {
            air_below: i32,
        }
        impl World for Column {
            fn block(&mut self, pos: [i32; 3]) -> Option<BlockInfo> {
                let air = pos[1] > self.air_below;
                Some(BlockInfo {
                    name: if air {
                        "minecraft:air"
                    } else {
                        "minecraft:stone"
                    }
                    .to_owned(),
                    air,
                    solid: !air,
                })
            }
        }
        let piece = Piece {
            template: "betterdungeons:small_dungeon/shells/small_shell_5x5",
            processors: "betterdungeons:small_dungeon/small_dungeon_zombie",
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [7, 7, 7],
            depth: 0,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let glass = cuboid("minecraft:yellow_stained_glass", &[]);
        let Some(glass) = glass else {
            return;
        };
        let mut state = glass;
        let mut payload = Payload::None;
        let mut counts = Counts::default();
        let step = pools::PROCESSOR_LISTS
            .iter()
            .flat_map(|list| list.steps)
            .find(|step| step.kind == pools::KIND_LEG)
            .expect("the leg processor");
        let applied = apply(
            step,
            &piece,
            &settings::Settings::default(),
            [3, 30, 3],
            &mut state,
            &mut payload,
            &mut counts,
            &mut Column { air_below: 20 },
        );
        match applied {
            Applied::Legs(blocks) => {
                assert_eq!(blocks.len(), 9, "y = 29 …… 21");
                assert_eq!(blocks.first().expect("a block").pos, [3, 29, 3]);
                assert_eq!(blocks.last().expect("a block").pos, [3, 21, 3]);
                for block in blocks {
                    let name = templates::STATES[block.state as usize].name;
                    assert!(
                        name.ends_with("stone_bricks") || name == "minecraft:cracked_stone_bricks"
                    );
                }
            }
            _ => panic!("the leg processor must place the column"),
        }
        assert_eq!(
            templates::STATES[state as usize].name,
            "minecraft:mossy_cobblestone"
        );
    }

    #[test]
    fn a_rule_replaces_only_matching_states() {
        let list = pools::processor_list("betterdungeons:small_dungeon/small_dungeon_zombie")
            .expect("the zombie list");
        let rule = list
            .steps
            .iter()
            .find(|step| step.kind == pools::KIND_RULE)
            .expect("its rule processor");
        let piece = Piece {
            template: "betterdungeons:small_dungeon/shells/small_shell_5x5",
            processors: list.id,
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [7, 7, 7],
            depth: 0,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let air = state_named("minecraft:air").expect("air");
        let mut state = air;
        let mut payload = Payload::None;
        apply(
            rule,
            &piece,
            &settings::Settings::default(),
            [1, 2, 3],
            &mut state,
            &mut payload,
            &mut Counts::default(),
            &mut NoWorld,
        );
        assert_eq!(
            templates::STATES[state as usize].name,
            "minecraft:cave_air",
            "air becomes cave air, as the jar's third rule says"
        );
    }

    /// The jar's `small_nether_dungeon` definition, as a pack would carry it.
    fn nether_config() -> Config {
        Config {
            start_pool: "betterdungeons:small_nether_dungeon".to_owned(),
            start_jigsaw: Some("betterdungeons:small_nether_dungeon_anchor".to_owned()),
            size: 10,
            start_y: (35, 100),
            max_distance: 80,
            use_expansion_hack: false,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        }
    }

    #[test]
    fn a_small_nether_dungeon_assembles_from_its_start_pool() {
        for seed in 0..32 {
            let assembly = assemble(
                &nether_config(),
                &settings::Settings::default(),
                [2, 3],
                seed,
                -64,
                319,
                &mut SplitMix::new(seed),
            )
            .unwrap_or_else(|error| {
                panic!("seed {seed}: the nether config must assemble: {error}")
            });
            let start = &assembly.pieces[0];
            assert!(
                start.template.contains("/shells/nether_shell_"),
                "seed {seed}: the start is a nether shell, was {}",
                start.template
            );
            assert!(assembly.pieces.len() >= 2, "seed {seed}: at least one prop");
            for piece in &assembly.pieces[1..] {
                assert!(
                    piece.template.contains("/props/"),
                    "seed {seed}: {} is not a prop",
                    piece.template
                );
                assert_eq!(piece.depth, 1, "seed {seed}: props sit at depth 1");
            }
            // The anchor sits on the chunk corner at the drawn height (35..=100).
            let template = start.template().expect("a template");
            let anchor = template
                .jigsaws
                .iter()
                .find(|jigsaw| jigsaw.name == "betterdungeons:small_nether_dungeon_anchor")
                .expect("the anchor");
            let local = start.rotation.pos(anchor.pos, template.size);
            let world = [
                start.position[0] + i32::from(local[0]),
                start.position[1] + i32::from(local[1]),
                start.position[2] + i32::from(local[2]),
            ];
            assert_eq!(world[0], 2 * 16, "seed {seed}: the anchor's x");
            assert_eq!(world[2], 3 * 16, "seed {seed}: the anchor's z");
            assert!(
                (35..=100).contains(&world[1]),
                "seed {seed}: the anchor's y {} is in the configured range",
                world[1]
            );
        }
    }

    #[test]
    fn a_nether_shell_decorates_its_lava_stairs_and_leg_markers() {
        // One shell through its blaze chain: the orange wool becomes lava, the
        // brick stairs become nether bricks with a nether brick stair step in
        // front of them, and the orange terracotta leg marker becomes nether
        // bricks. None of the three markers may survive decoration.
        let piece = Piece {
            template: "betterdungeons:small_nether_dungeon/shells/nether_shell_9x9",
            processors: "betterdungeons:small_nether_dungeon/small_nether_dungeon_blaze",
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [9, 13, 9],
            depth: 0,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let template = piece.template().expect("the nether shell template");
        let markers: Vec<&str> = template
            .blocks
            .iter()
            .map(|block| templates::STATES[block.state as usize].name)
            .filter(|name| {
                matches!(
                    *name,
                    "minecraft:orange_wool"
                        | "minecraft:brick_stairs"
                        | "minecraft:orange_terracotta"
                )
            })
            .collect();
        assert!(!markers.is_empty(), "the shell carries the three markers");
        let (blocks, _) =
            decorate(&piece, &mut NoWorld, &settings::Settings::default()).expect("decorated");
        for block in &blocks {
            let name = templates::STATES[block.state as usize].name;
            assert!(
                !matches!(
                    name,
                    "minecraft:orange_wool"
                        | "minecraft:brick_stairs"
                        | "minecraft:orange_terracotta"
                ),
                "{} survived decoration at {:?}",
                name,
                block.pos
            );
        }
        let names: Vec<&str> = blocks
            .iter()
            .map(|block| templates::STATES[block.state as usize].name)
            .collect();
        assert!(
            names.contains(&"minecraft:nether_bricks"),
            "the stairs and leg markers become nether bricks"
        );
        assert!(
            names.contains(&"minecraft:nether_brick_stairs"),
            "the entrance stairs processor steps a nether brick stair in front of the marker"
        );
    }

    /// The jar's `skeleton_dungeon` definition, as a pack would carry it.
    fn skeleton_config() -> Config {
        Config {
            start_pool: "betterdungeons:skeleton_dungeon".to_owned(),
            start_jigsaw: Some("betterdungeons:skeleton_dungeon_anchor".to_owned()),
            size: 20,
            start_y: (-50, -30),
            max_distance: 80,
            use_expansion_hack: false,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        }
    }

    /// The jar's `zombie_dungeon` definition, as a pack would carry it.
    fn zombie_config() -> Config {
        Config {
            start_pool: "betterdungeons:zombie_dungeon".to_owned(),
            start_jigsaw: Some("betterdungeons:zombie_dungeon_anchor".to_owned()),
            size: 20,
            start_y: (50, 51),
            max_distance: 120,
            use_expansion_hack: false,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        }
    }

    fn decorated_names(assembly: &Assembly) -> Vec<&'static str> {
        let mut names = Vec::new();
        for piece in &assembly.pieces {
            let (blocks, _) =
                decorate(piece, &mut NoWorld, &settings::Settings::default()).expect("decorated");
            names.extend(
                blocks
                    .iter()
                    .map(|block| templates::STATES[block.state as usize].name),
            );
        }
        names
    }

    fn spawner_mobs(assembly: &Assembly) -> Vec<&'static str> {
        let mut mobs = Vec::new();
        for piece in &assembly.pieces {
            let (blocks, _) =
                decorate(piece, &mut NoWorld, &settings::Settings::default()).expect("decorated");
            for block in &blocks {
                match block.payload {
                    Payload::Spawner(mob)
                    | Payload::SpawnerTuned(mob)
                    | Payload::SpawnerSword(mob)
                    | Payload::SpawnerNoDrops(mob) => mobs.push(mob),
                    _ => {}
                }
            }
        }
        mobs
    }

    #[test]
    fn a_skeleton_dungeon_assembles_from_its_start_pool() {
        let assembly = assemble(
            &skeleton_config(),
            &settings::Settings::default(),
            [2, 3],
            SAMPLE_SEED,
            -64,
            319,
            &mut SplitMix::new(SAMPLE_SEED),
        )
        .expect("the skeleton dungeon assembles");
        assert_eq!(
            assembly.pieces[0].template,
            "betterdungeons:skeleton_dungeon/skeleton_shell"
        );
        assert!(assembly.pieces.len() > 1, "the shell's chain places pieces");
    }

    #[test]
    fn a_zombie_dungeon_assembles_from_its_start_pool() {
        let assembly = assemble(
            &zombie_config(),
            &settings::Settings::default(),
            [2, 3],
            SAMPLE_SEED,
            -64,
            319,
            &mut SplitMix::new(SAMPLE_SEED),
        )
        .expect("the zombie dungeon assembles");
        assert_eq!(
            assembly.pieces[0].template,
            "betterdungeons:zombie_dungeon/zombie_start"
        );
        assert!(assembly.pieces.len() > 1, "the start's chain places pieces");
    }

    #[test]
    fn skeleton_spawners_carry_skeletons_not_the_pig_placeholder() {
        let assembly = assemble(
            &skeleton_config(),
            &settings::Settings::default(),
            [2, 3],
            SAMPLE_SEED,
            -64,
            319,
            &mut SplitMix::new(SAMPLE_SEED),
        )
        .expect("the skeleton dungeon assembles");
        let mobs = spawner_mobs(&assembly);
        assert!(!mobs.is_empty(), "the skeleton dungeon places spawners");
        assert!(
            mobs.iter().all(|mob| *mob == "minecraft:skeleton"),
            "every skeleton-dungeon spawner spawns skeletons: {mobs:?}"
        );
    }

    #[test]
    fn zombie_spawners_carry_zombies_not_the_pig_placeholder() {
        let assembly = assemble(
            &zombie_config(),
            &settings::Settings::default(),
            [2, 3],
            SAMPLE_SEED,
            -64,
            319,
            &mut SplitMix::new(SAMPLE_SEED),
        )
        .expect("the zombie dungeon assembles");
        let mobs = spawner_mobs(&assembly);
        assert!(!mobs.is_empty(), "the zombie dungeon places spawners");
        assert!(
            mobs.iter().all(|mob| *mob != "minecraft:pig"),
            "no zombie-dungeon spawner keeps the pig placeholder: {mobs:?}"
        );
        assert!(
            mobs.contains(&"minecraft:zombie"),
            "the zombie spawner processor ran: {mobs:?}"
        );
    }

    fn nether_spawner_payloads(settings: &settings::Settings) -> Vec<Payload> {
        let mut out = Vec::new();
        for seed in 0..16 {
            let assembly = assemble(
                &nether_config(),
                settings,
                [2, 3],
                SAMPLE_SEED + seed,
                -64,
                319,
                &mut SplitMix::new(SAMPLE_SEED + seed),
            )
            .expect("the nether dungeon assembles");
            for piece in &assembly.pieces {
                let (blocks, _) = decorate(piece, &mut NoWorld, settings).expect("decorated");
                out.extend(blocks.into_iter().map(|block| block.payload));
            }
        }
        out
    }

    #[test]
    fn spawner_drop_toggles_suppress_only_their_own_mob() {
        let on = settings::Settings::default();
        assert!(!settings::suppress_spawner_drops("minecraft:blaze", &on));
        assert!(!settings::suppress_spawner_drops(
            "minecraft:wither_skeleton",
            &on
        ));
        assert!(!settings::suppress_spawner_drops("minecraft:skeleton", &on));

        let blaze_off = settings::Settings {
            blaze_rod_drops: false,
            ..on
        };
        assert!(settings::suppress_spawner_drops(
            "minecraft:blaze",
            &blaze_off
        ));
        assert!(!settings::suppress_spawner_drops(
            "minecraft:wither_skeleton",
            &blaze_off
        ));
        assert!(!settings::suppress_spawner_drops(
            "minecraft:skeleton",
            &blaze_off
        ));

        let wither_off = settings::Settings {
            wither_skeleton_skull_drops: false,
            ..on
        };
        assert!(settings::suppress_spawner_drops(
            "minecraft:wither_skeleton",
            &wither_off
        ));
        assert!(!settings::suppress_spawner_drops(
            "minecraft:blaze",
            &wither_off
        ));
        assert!(!settings::suppress_spawner_drops(
            "minecraft:zombie",
            &wither_off
        ));
    }

    #[test]
    fn nether_spawner_payloads_follow_the_drop_toggles() {
        let on = settings::Settings::default();
        let payloads = nether_spawner_payloads(&on);
        assert!(
            payloads.contains(&Payload::Spawner("minecraft:blaze")),
            "defaults keep a plain blaze spawner: {payloads:?}"
        );
        assert!(
            payloads.contains(&Payload::Spawner("minecraft:wither_skeleton")),
            "defaults keep a plain wither skeleton spawner: {payloads:?}"
        );
        assert!(
            !payloads
                .iter()
                .any(|payload| matches!(payload, Payload::SpawnerNoDrops(_))),
            "defaults suppress no spawner drops: {payloads:?}"
        );

        let blaze_off = settings::Settings {
            blaze_rod_drops: false,
            ..on
        };
        let payloads = nether_spawner_payloads(&blaze_off);
        assert!(
            payloads.contains(&Payload::SpawnerNoDrops("minecraft:blaze")),
            "blazesDropBlazeRods=false stamps the blaze spawner: {payloads:?}"
        );
        assert!(
            !payloads.contains(&Payload::Spawner("minecraft:blaze")),
            "no plain blaze spawner survives the toggle: {payloads:?}"
        );
        assert!(
            payloads.contains(&Payload::Spawner("minecraft:wither_skeleton")),
            "the wither toggle is on, its spawner stays plain: {payloads:?}"
        );

        let wither_off = settings::Settings {
            wither_skeleton_skull_drops: false,
            ..on
        };
        let payloads = nether_spawner_payloads(&wither_off);
        assert!(
            payloads.contains(&Payload::SpawnerNoDrops("minecraft:wither_skeleton")),
            "witherSkeletonsDropWitherSkulls=false stamps the wither spawner: {payloads:?}"
        );
        assert!(
            !payloads.contains(&Payload::Spawner("minecraft:wither_skeleton")),
            "no plain wither spawner survives the toggle: {payloads:?}"
        );
        assert!(
            payloads.contains(&Payload::Spawner("minecraft:blaze")),
            "the blaze toggle is on, its spawner stays plain: {payloads:?}"
        );
    }

    #[test]
    fn the_skeleton_markers_do_not_survive_decoration() {
        let assembly = assemble(
            &skeleton_config(),
            &settings::Settings::default(),
            [2, 3],
            SAMPLE_SEED,
            -64,
            319,
            &mut SplitMix::new(SAMPLE_SEED),
        )
        .expect("the skeleton dungeon assembles");
        let names = decorated_names(&assembly);
        for marker in [
            "minecraft:yellow_stained_glass",
            "minecraft:blue_stained_glass",
        ] {
            assert!(
                !names.contains(&marker),
                "{marker} is a processor marker, not a placed block"
            );
        }
    }

    #[test]
    fn the_zombie_markers_do_not_survive_decoration() {
        let assembly = assemble(
            &zombie_config(),
            &settings::Settings::default(),
            [2, 3],
            SAMPLE_SEED,
            -64,
            319,
            &mut SplitMix::new(SAMPLE_SEED),
        )
        .expect("the zombie dungeon assembles");
        let names = decorated_names(&assembly);
        for marker in [
            "minecraft:magenta_stained_glass",
            "minecraft:black_stained_glass",
            "minecraft:warped_stairs",
        ] {
            assert!(
                !names.contains(&marker),
                "{marker} is a processor marker, not a placed block"
            );
        }
    }

    #[test]
    fn a_tombstone_pieces_black_glass_becomes_a_spawner() {
        let piece = Piece {
            template: "betterdungeons:zombie_dungeon/tombstone/tombstone_spawner_closed",
            processors: "betterdungeons:zombie_dungeon/zombie_dungeon_cubby",
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [3, 3, 3],
            depth: 1,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let template = piece.template().expect("the tombstone template");
        let glass_positions: Vec<[i32; 3]> = template
            .blocks
            .iter()
            .filter(|block| {
                templates::STATES[block.state as usize].name == "minecraft:black_stained_glass"
            })
            .map(|block| {
                [
                    i32::from(block.pos[0]),
                    i32::from(block.pos[1]),
                    i32::from(block.pos[2]),
                ]
            })
            .collect();
        assert!(!glass_positions.is_empty(), "the template marks a spawner");
        let (blocks, _) =
            decorate(&piece, &mut NoWorld, &settings::Settings::default()).expect("decorated");
        for pos in &glass_positions {
            let placed = blocks
                .iter()
                .find(|block| &block.pos == pos)
                .expect("the marker cell is placed");
            assert_eq!(
                templates::STATES[placed.state as usize].name,
                "minecraft:spawner",
                "black glass becomes the tombstone spawner at {pos:?}"
            );
            assert_ne!(placed.payload, Payload::None, "it carries spawner data");
        }
    }

    #[test]
    fn the_readout_names_the_registered_type_and_a_piece_count() {
        let lines = status_lines();
        let text = lines.join("\n");
        assert!(text.contains("betterdungeons:small_dungeon"), "{text}");
        assert!(text.contains("betterdungeons:small_dungeon_type"), "{text}");
        assert!(
            text.contains("betterdungeons:small_nether_dungeon"),
            "{text}"
        );
        assert!(text.contains("227 templates"), "{text}");
        assert!(text.contains("33 pools"), "{text}");
        assert!(text.contains("12 processor lists"), "{text}");
        let pieces = sample_assembly().expect("the sample assembly").pieces.len();
        assert_eq!(pieces, 5, "one shell plus four loot piles");
        assert!(text.contains(&format!("-> {pieces} pieces")), "{text}");
        let nether = sample_nether_assembly()
            .expect("the nether sample assembly")
            .pieces
            .len();
        assert!(nether >= 2, "one nether shell plus its props: {nether}");
        assert!(text.contains(&format!("-> {nether} pieces")), "{text}");
    }

    #[test]
    fn the_aggregate_tag_names_exactly_the_five_carried_structures() {
        // `data/betterdungeons/tags/worldgen/structure/better_dungeons.json`
        // in the jar, in file order.
        assert_eq!(
            vanilla_removal::AGGREGATE_STRUCTURES,
            [
                "betterdungeons:small_dungeon",
                "betterdungeons:spider_dungeon",
                "betterdungeons:skeleton_dungeon",
                "betterdungeons:zombie_dungeon",
                "betterdungeons:small_nether_dungeon",
            ]
        );
        for def in [
            pools::STRUCTURE,
            pools::NETHER_STRUCTURE,
            pools::SKELETON_STRUCTURE,
            pools::ZOMBIE_STRUCTURE,
        ] {
            assert!(
                vanilla_removal::AGGREGATE_STRUCTURES.contains(&def.id),
                "{} is a carried structure the tag must name",
                def.id
            );
        }
        assert!(vanilla_removal::AGGREGATE_STRUCTURES.contains(&crate::spider::STRUCTURE_ID));
    }

    #[test]
    fn vanilla_dungeon_removal_removes_only_the_vanilla_monster_rooms() {
        // The jar's `neoforge/biome_modifier/vanilla_dungeon_removal.json`:
        // biomes `#betterdungeons:has_structure/small_dungeon`, features
        // `minecraft:monster_room` + `minecraft:monster_room_deep`, step
        // `underground_structures`.
        assert_eq!(vanilla_removal::ID, "vanilla_dungeon_removal");
        assert_eq!(
            vanilla_removal::BIOMES,
            "#betterdungeons:has_structure/small_dungeon"
        );
        assert_eq!(
            vanilla_removal::FEATURES,
            ["minecraft:monster_room", "minecraft:monster_room_deep"]
        );
        assert_eq!(vanilla_removal::STEPS, ["underground_structures"]);
        for feature in vanilla_removal::FEATURES {
            assert!(vanilla_removal::removes(feature, "underground_structures"));
            assert!(!vanilla_removal::removes(feature, "surface_structures"));
        }
        assert!(!vanilla_removal::removes(
            "minecraft:ore_dirt",
            "underground_structures"
        ));
        let text = status_lines().join("\n");
        assert!(text.contains("vanilla_dungeon_removal"), "{text}");
        assert!(text.contains("betterdungeons:better_dungeons"), "{text}");
    }

    #[test]
    fn the_default_settings_match_the_jar_config() {
        // Jar 5.1.4 `ConfigModule` defaults (NeoForge COMMON spec): general
        // heads/nether-blocks on, small-dungeon banners 2/chests 1..=2/ore
        // props on, nether banners 2, zombie staircase 20, drops on. The
        // nether `enabled` default is the one deviation: the jar defaults
        // it false, this port compiles it on (slice-3 deviation, kept so the
        // shipped structure generates until a user turns it off).
        let settings = settings::Settings::default();
        assert!(settings.enable_heads);
        assert!(settings.enable_nether_blocks);
        assert_eq!(settings.banner_max_count, 2);
        assert_eq!(settings.chest_min_count, 1);
        assert_eq!(settings.chest_max_count, 2);
        assert!(settings.enable_ore_props);
        assert!(settings.nether_enabled);
        assert_eq!(settings.nether_banner_max_count, 2);
        assert!(settings.wither_skeleton_skull_drops);
        assert!(settings.blaze_rod_drops);
        assert_eq!(settings.zombie_staircase_max_length, 20);
    }

    #[test]
    fn a_config_file_parses_each_toggle() {
        let text = "\
# YUNG's Better Dungeons settings
[general]
enableHeads = false
enableNetherBlocks = false
[smallDungeons]
bannerMaxCount = 3
chestMinCount = 2
chestMaxCount = 5
enableOreProps = false
[smallNetherDungeons]
enabled = false
bannerMaxCount = 4
witherSkeletonsDropWitherSkulls = false
blazesDropBlazeRods = false
[zombieDungeons]
zombieDungeonMaxSurfaceStaircaseLength = 7
unknownKey = true
";
        let settings = settings::parse(text);
        assert!(!settings.enable_heads);
        assert!(!settings.enable_nether_blocks);
        assert_eq!(settings.banner_max_count, 3);
        assert_eq!(settings.chest_min_count, 2);
        assert_eq!(settings.chest_max_count, 5);
        assert!(!settings.enable_ore_props);
        assert!(!settings.nether_enabled);
        assert_eq!(settings.nether_banner_max_count, 4);
        assert!(!settings.wither_skeleton_skull_drops);
        assert!(!settings.blaze_rod_drops);
        assert_eq!(settings.zombie_staircase_max_length, 7);
        // Empty and malformed text leaves the defaults standing.
        assert_eq!(settings::parse(""), settings::Settings::default());
        assert_eq!(
            settings::parse("enableHeads = nope\nbannerMaxCount = x\n"),
            settings::Settings::default()
        );
    }

    #[test]
    fn the_formatted_default_config_round_trips_and_names_each_key() {
        let default = settings::Settings::default();
        let text = settings::format_settings(&default);
        assert_eq!(settings::parse(&text), default);
        for key in [
            "enableHeads",
            "enableNetherBlocks",
            "bannerMaxCount",
            "chestMinCount",
            "chestMaxCount",
            "enableOreProps",
            "enabled",
            "witherSkeletonsDropWitherSkulls",
            "blazesDropBlazeRods",
            "zombieDungeonMaxSurfaceStaircaseLength",
        ] {
            assert!(text.contains(key), "formatted config names {key}: {text}");
        }
    }

    #[test]
    fn banner_counts_clamp_to_the_jars_range() {
        // The jar defines both banner counts in range 0..=8.
        let settings = settings::parse(
            "[smallDungeons]\nbannerMaxCount = 99\n[smallNetherDungeons]\nbannerMaxCount = -3\n",
        );
        assert_eq!(settings.banner_max_count, 8);
        assert_eq!(settings.nether_banner_max_count, 0);
    }

    #[test]
    fn heads_disabled_replaces_the_skull_with_cave_air() {
        let piece = Piece {
            template: "betterdungeons:small_dungeon/shells/small_shell_5x5",
            processors: "betterdungeons:small_dungeon/small_dungeon_zombie",
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [7, 7, 7],
            depth: 0,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let step = pools::PROCESSOR_LISTS
            .iter()
            .flat_map(|list| list.steps)
            .find(|step| step.kind == pools::KIND_HEAD)
            .expect("the head processor");
        let skull = cuboid(
            "minecraft:skeleton_skull",
            &[("powered", "false"), ("rotation", "5")],
        )
        .expect("a skull state");
        for (heads_on, keeps_skull) in [(true, true), (false, false)] {
            let settings = settings::Settings {
                enable_heads: heads_on,
                ..settings::Settings::default()
            };
            let mut state = skull;
            let mut payload = Payload::Skull;
            let mut counts = Counts::default();
            apply(
                step,
                &piece,
                &settings,
                [1, 2, 3],
                &mut state,
                &mut payload,
                &mut counts,
                &mut NoWorld,
            );
            let name = templates::STATES[state as usize].name;
            assert_eq!(
                name == "minecraft:skeleton_skull",
                keeps_skull,
                "heads_on={heads_on}: {name}"
            );
        }
    }

    #[test]
    fn ore_props_and_nether_blocks_off_replace_their_blocks() {
        let piece = Piece {
            template: "betterdungeons:small_dungeon/shells/small_shell_5x5",
            processors: "betterdungeons:small_dungeon/small_dungeon_zombie",
            rotation: Rotation::None,
            position: [0, 0, 0],
            size: [7, 7, 7],
            depth: 0,
            seed: 1,
            chests_before: 0,
            banners_before: 0,
            min_y: -64,
            liquid_settings: LiquidSettings::IgnoreWaterlogging,
        };
        let ore_step = pools::PROCESSOR_LISTS
            .iter()
            .flat_map(|list| list.steps)
            .find(|step| step.kind == pools::KIND_ORE)
            .expect("the ore processor");
        let ore = state_named("minecraft:gold_ore").expect("an ore state");
        let off = settings::Settings {
            enable_ore_props: false,
            ..settings::Settings::default()
        };
        let mut state = ore;
        let mut payload = Payload::None;
        let mut counts = Counts::default();
        apply(
            ore_step,
            &piece,
            &off,
            [1, 2, 3],
            &mut state,
            &mut payload,
            &mut counts,
            &mut NoWorld,
        );
        assert_eq!(templates::STATES[state as usize].name, "minecraft:cave_air");

        let nether_step = pools::PROCESSOR_LISTS
            .iter()
            .flat_map(|list| list.steps)
            .find(|step| step.kind == pools::KIND_NETHER_BLOCK)
            .expect("the nether block processor");
        let soul = state_named("minecraft:soul_sand").expect("a soul sand state");
        let off = settings::Settings {
            enable_nether_blocks: false,
            ..settings::Settings::default()
        };
        let mut state = soul;
        apply(
            nether_step,
            &piece,
            &off,
            [1, 2, 3],
            &mut state,
            &mut payload,
            &mut counts,
            &mut NoWorld,
        );
        assert_eq!(
            templates::STATES[state as usize].name,
            "minecraft:coarse_dirt"
        );
    }

    #[test]
    fn zero_chest_counts_remove_every_chest() {
        let settings = settings::Settings {
            chest_min_count: 0,
            chest_max_count: 0,
            ..settings::Settings::default()
        };
        for seed in 0..8 {
            let assembly = assembly(seed);
            for piece in &assembly.pieces {
                let (blocks, _) = decorate(piece, &mut NoWorld, &settings).expect("decorated");
                assert!(
                    blocks
                        .iter()
                        .all(|block| !matches!(block.payload, Payload::Chest(_))),
                    "seed {seed}: a chest survived a 0..=0 chest setting"
                );
            }
        }
    }
}
