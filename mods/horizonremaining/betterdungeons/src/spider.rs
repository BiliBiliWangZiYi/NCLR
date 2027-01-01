//! The `spider_dungeon` procedural pieces, as pure logic.
//!
//! The jar's third family has no templates and no pools: its structure type
//! (`betterdungeons:spider_dungeon`) builds hand-written pieces — big and
//! small tunnels of thirty overlapping ellipsoids, a nest room and egg rooms —
//! and carves them into cave air with a cobblestone shell, wool cocoons and
//! cobweb spheres. This module is that graph and those placements, with no
//! `mod_api` type; `support` is the thin glue that registers the type and
//! writes the blocks.

use crate::runtime::{Box3, Rng, SplitMix, World};

/// Steps in one tunnel piece (`LENGTH` in the jar's tunnel pieces).
pub const TUNNEL_LENGTH: usize = 30;
/// The carried definition's `start_height`: uniform absolute 70..=71.
pub const START_Y: (i32, i32) = (70, 71);
/// The structure id, the jar definition's own path.
pub const STRUCTURE_ID: &str = "betterdungeons:spider_dungeon";
/// The registered type's local name (`betterdungeons:spider_dungeon`).
pub const TYPE_ID: &str = "spider_dungeon";
/// The egg room chest's loot table.
pub const EGG_LOOT: &str = "betterdungeons:spider_dungeon/chests/egg_room";
/// The structure set's placement (salt, spacing, separation).
pub const SET_PLACEMENT: (i32, i32, i32) = (596_523_129, 44, 22);

/// The blocks the spider pieces place, in [`Block::index`] order: resolved
/// once at registration, so cobweb and white wool the jigsaw templates never
/// named still get keys.
pub const BLOCK_NAMES: [&str; 6] = [
    "minecraft:cave_air",
    "minecraft:cobblestone",
    "minecraft:white_wool",
    "minecraft:cobweb",
    "minecraft:spawner",
    "minecraft:chest",
];

/// Whether a `start_height` range is the carried one this port generates.
pub fn start_height_supported(range: (i32, i32)) -> bool {
    range == START_Y
}

/// One spider piece kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A wide descending tunnel; the start piece and its chained continuation.
    BigTunnel,
    /// A narrow offshoot tunnel from a big tunnel's end.
    SmallTunnel,
    /// The main room at a big tunnel's end, with the cave spider spawner.
    Nest,
    /// A small room at a small tunnel's end, with a chest or a spider spawner.
    EggRoom,
}

impl Kind {
    const ALL: [Self; 4] = [
        Self::BigTunnel,
        Self::SmallTunnel,
        Self::Nest,
        Self::EggRoom,
    ];

    /// The saved-data index of this kind.
    pub(crate) fn index(self) -> i32 {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0) as i32
    }

    /// The kind an index names, mod 4.
    pub(crate) fn from_index(index: i32) -> Self {
        Self::ALL[index.rem_euclid(4) as usize]
    }
}

/// One spider piece: its kind, where it starts (and, for tunnels, ends after
/// thirty steps), the pitch and yaw walk that lays its centres out, its room
/// radii, and the seed its decoration stream mixes in.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// What kind of piece this is.
    pub kind: Kind,
    /// The piece's start position (`startPos` in the jar).
    pub start: [i32; 3],
    /// A tunnel's end position; a room's start position.
    pub end: [i32; 3],
    /// The tunnel's pitch, radians; rooms carry 0.
    pub pitch: f32,
    /// The tunnel's yaw per step; rooms carry zeros.
    pub yaws: [f32; TUNNEL_LENGTH],
    /// A room's ellipsoid radii (x, y, z); tunnels carry zeros.
    pub radii: [f32; 3],
    /// Depth from the start piece (the start big tunnel is 0).
    pub depth: i32,
    /// The piece's world box.
    pub bounds: Box3,
    /// The structure seed, for the decoration stream.
    pub seed: i64,
}

impl Piece {
    /// The piece's box, in world blocks.
    pub fn bounding_box(&self) -> Box3 {
        self.bounds
    }
}

/// Big tunnel radii bounds (min, max) per axis, from the jar's constants.
const BIG_RADII: [(f32, f32); 3] = [(2.0, 2.5), (2.0, 2.5), (2.0, 2.5)];
/// Small tunnel radii bounds (min, max) per axis.
const SMALL_RADII: [(f32, f32); 3] = [(1.0, 1.5), (2.0, 2.0), (1.0, 1.5)];
/// Nest room radii bounds (min, max) per axis.
const NEST_RADII: [(f32, f32); 3] = [(6.0, 10.0), (4.0, 6.0), (6.0, 10.0)];
/// Egg room radii bounds (min, max) per axis.
const EGG_RADII: [(f32, f32); 3] = [(2.0, 3.0), (2.0, 3.0), (2.0, 3.0)];

/// The yaw walk and centre path of one tunnel, exactly as `addChildren`
/// lays it out: step 0 at `yaws[0]`, then a decaying modifier nudges each
/// next yaw. Returns the end position and the piece box.
fn tunnel_walk(
    start: [i32; 3],
    pitch: f32,
    yaws: &mut [f32; TUNNEL_LENGTH],
    max_radii: [f32; 3],
    yaw_step: f32,
    rng: &mut dyn Rng,
) -> ([i32; 3], Box3) {
    let pitch_y = pitch.sin();
    let dy = pitch_y.sin();
    let pitch_xz = pitch.cos();
    let mut centre = [start[0] as f32, start[1] as f32, start[2] as f32];
    let mut min = [i32::MAX; 3];
    let mut max = [i32::MIN; 3];
    let mut yaw_modifier = 0.0f32;
    for i in 0..TUNNEL_LENGTH {
        if i > 0 {
            yaw_modifier = yaw_modifier * 0.75 + rng.float() * rng.float();
            yaws[i] = yaws[i - 1] + yaw_modifier * yaw_step;
        }
        centre[0] += yaws[i].cos() * pitch_xz;
        centre[1] += dy;
        centre[2] += yaws[i].sin() * pitch_xz;
        for axis in 0..3 {
            let lo = centre[axis] - max_radii[axis] - 4.0;
            if lo < min[axis] as f32 {
                min[axis] = centre[axis] as i32 - max_radii[axis] as i32 - 4;
            }
            let hi = centre[axis] + max_radii[axis] + 4.0;
            if hi > max[axis] as f32 {
                max[axis] = centre[axis] as i32 + max_radii[axis] as i32 + 4;
            }
        }
    }
    (
        [centre[0] as i32, centre[1] as i32, centre[2] as i32],
        Box3 { min, max },
    )
}

/// A room's box: the start inflated by its radii plus four, per `addChildren`.
fn room_bounds(start: [i32; 3], radii: [f32; 3]) -> Box3 {
    let mut min = [0; 3];
    let mut max = [0; 3];
    for axis in 0..3 {
        let reach = radii[axis] as i32 + 4;
        min[axis] = start[axis] - reach;
        max[axis] = start[axis] + reach;
    }
    Box3 { min, max }
}

fn room_radii(bounds: [(f32, f32); 3], rng: &mut dyn Rng) -> [f32; 3] {
    std::array::from_fn(|axis| rng.float() * (bounds[axis].1 - bounds[axis].0) + bounds[axis].0)
}

/// The recursive `addChildren` chain, in the jar's draw order.
struct Builder<'a> {
    rng: &'a mut dyn Rng,
    seed: i64,
    out: Vec<Piece>,
}

impl Builder<'_> {
    fn big(&mut self, start: [i32; 3], depth: i32, pitch_in: f32, yaw_in: f32) {
        let pitch = if pitch_in == 0.0 {
            let drawn = (self.rng.float() * -std::f32::consts::PI).clamp(-2.6, -0.6);
            if drawn > -2.2 && drawn < -1.0 {
                -2.2
            } else {
                drawn
            }
        } else {
            pitch_in
        };
        let mut yaws = [0.0; TUNNEL_LENGTH];
        yaws[0] = if yaw_in == 0.0 {
            self.rng.float() * std::f32::consts::TAU
        } else {
            yaw_in
        };
        let max_radii = [BIG_RADII[0].1, BIG_RADII[1].1, BIG_RADII[2].1];
        let (end, bounds) = tunnel_walk(start, pitch, &mut yaws, max_radii, 0.01, self.rng);
        self.out.push(Piece {
            kind: Kind::BigTunnel,
            start,
            end,
            pitch,
            yaws,
            radii: [0.0; 3],
            depth,
            bounds,
            seed: self.seed,
        });
        if depth == 0 {
            self.big(end, depth + 1, 0.0, yaws[TUNNEL_LENGTH - 1]);
        }
        let mut angle = yaws[TUNNEL_LENGTH - 1] + 0.3;
        for _ in 0..3 {
            angle += self.rng.float() * 0.4 + 0.9;
            self.small(end, angle, depth + 1);
        }
        angle += self.rng.float() * 0.4 + 0.9;
        if self.rng.float() < 0.5 {
            self.small(end, angle, depth + 1);
        } else if depth == 0 {
            let extra_pitch =
                self.rng.float() * std::f32::consts::PI / 6.0 - std::f32::consts::PI / 6.0;
            self.big(end, depth + 1, extra_pitch, angle);
        }
        self.nest(end, depth + 1);
    }

    fn small(&mut self, start: [i32; 3], yaw_in: f32, depth: i32) {
        let pitch = self.rng.float() * std::f32::consts::PI / 4.0 - std::f32::consts::PI / 6.0;
        let mut yaws = [0.0; TUNNEL_LENGTH];
        yaws[0] = yaw_in;
        let max_radii = [SMALL_RADII[0].1, SMALL_RADII[1].1, SMALL_RADII[2].1];
        let (end, bounds) = tunnel_walk(start, pitch, &mut yaws, max_radii, 0.02, self.rng);
        self.out.push(Piece {
            kind: Kind::SmallTunnel,
            start,
            end,
            pitch,
            yaws,
            radii: [0.0; 3],
            depth,
            bounds,
            seed: self.seed,
        });
        if self.rng.float() < 0.8 {
            self.egg(end, depth + 1);
        }
    }

    fn nest(&mut self, start: [i32; 3], depth: i32) {
        let radii = room_radii(NEST_RADII, self.rng);
        self.out.push(Piece {
            kind: Kind::Nest,
            start,
            end: start,
            pitch: 0.0,
            yaws: [0.0; TUNNEL_LENGTH],
            radii,
            depth,
            bounds: room_bounds(start, radii),
            seed: self.seed,
        });
    }

    fn egg(&mut self, start: [i32; 3], depth: i32) {
        let radii = room_radii(EGG_RADII, self.rng);
        self.out.push(Piece {
            kind: Kind::EggRoom,
            start,
            end: start,
            pitch: 0.0,
            yaws: [0.0; TUNNEL_LENGTH],
            radii,
            depth,
            bounds: room_bounds(start, radii),
            seed: self.seed,
        });
    }
}

/// The piece graph from `start`, drawn from `rng` exactly as the jar's
/// `addChildren` chain draws: pitch, yaw walk, chained big tunnel, small
/// tunnels, nest, and each small tunnel's egg room at 80%.
pub fn build_pieces(start: [i32; 3], seed: i64, rng: &mut dyn Rng) -> Vec<Piece> {
    let mut builder = Builder {
        rng,
        seed,
        out: Vec::new(),
    };
    builder.big(start, 0, 0.0, 0.0);
    builder.out
}

/// The readout's own spider graph, from a seed rather than a game.
pub fn sample_pieces() -> Vec<Piece> {
    let mut rng = SplitMix::new(20_261_105);
    build_pieces([8, START_Y.0, 8], 20_261_105, &mut rng)
}

/// One block a spider piece places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// Carved room air.
    CaveAir,
    /// The shell one cell outside the carved ellipsoid.
    Cobblestone,
    /// Cocoon and egg wool.
    WhiteWool,
    /// Sphere and rim cobwebs.
    Cobweb,
    /// The nest's cave spider spawner.
    SpawnerCaveSpider,
    /// An egg room's spider spawner (the 40% branch).
    SpawnerSpider,
    /// An egg room's chest (the 60% branch), carrying [`EGG_LOOT`].
    ChestEggRoom,
}

impl Block {
    /// The block's index into [`BLOCK_NAMES`] for state resolution.
    pub fn index(self) -> usize {
        match self {
            Self::CaveAir => 0,
            Self::Cobblestone => 1,
            Self::WhiteWool => 2,
            Self::Cobweb => 3,
            Self::SpawnerCaveSpider | Self::SpawnerSpider => 4,
            Self::ChestEggRoom => 5,
        }
    }
}

/// One placed spider block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Where it sits.
    pub pos: [i32; 3],
    /// What it is.
    pub block: Block,
}

/// Blocks a spider piece never overwrites (`BLOCK_BLACKLIST` in the jar):
/// the pieces carve around them and place no shell on them.
const BLACKLIST: [&str; 12] = [
    "minecraft:diamond_block",
    "minecraft:white_wool",
    "minecraft:spawner",
    "minecraft:chest",
    "minecraft:acacia_leaves",
    "minecraft:birch_leaves",
    "minecraft:oak_leaves",
    "minecraft:dark_oak_leaves",
    "minecraft:jungle_leaves",
    "minecraft:spruce_leaves",
    "minecraft:short_grass",
    "minecraft:tall_grass",
];

fn blacklisted(name: &str) -> bool {
    BLACKLIST.contains(&name)
}

/// What one cell reads as, from the overlay or the world.
struct Info {
    name: String,
    air: bool,
    solid: bool,
}

impl Info {
    fn fluid(&self) -> bool {
        self.name == "minecraft:water" || self.name == "minecraft:lava"
    }
}

/// The piece's placements so far, answering block questions the way the
/// level would after the writes already made: a sphere placed into carved
/// air sees that air, exactly as the jar's sequential `placeBlock` calls do.
struct Overlay<'w> {
    world: &'w mut dyn World,
    placed: std::collections::BTreeMap<[i32; 3], Block>,
}

impl<'w> Overlay<'w> {
    fn new(world: &'w mut dyn World) -> Self {
        Self {
            world,
            placed: std::collections::BTreeMap::new(),
        }
    }

    fn info(&mut self, pos: [i32; 3]) -> Info {
        if let Some(block) = self.placed.get(&pos) {
            return Info {
                name: BLOCK_NAMES[block.index()].to_owned(),
                air: *block == Block::CaveAir,
                solid: matches!(
                    block,
                    Block::Cobblestone
                        | Block::WhiteWool
                        | Block::SpawnerCaveSpider
                        | Block::SpawnerSpider
                        | Block::ChestEggRoom
                ),
            };
        }
        match self.world.block(pos) {
            Some(info) => Info {
                name: info.name,
                air: info.air,
                solid: info.solid,
            },
            None => Info {
                name: "minecraft:air".to_owned(),
                air: true,
                solid: false,
            },
        }
    }

    fn put(&mut self, pos: [i32; 3], block: Block) {
        self.placed.insert(pos, block);
    }
}

/// The ellipsoid distance test both room kinds and tunnels share: the jar
/// offsets x/z by +0.5 and y by -0.5 from the centre.
fn radial(pos: [i32; 3], centre: [f32; 3], radii: [f32; 3]) -> f32 {
    let dx = (pos[0] as f32 - centre[0] + 0.5) / radii[0];
    let dy = (pos[1] as f32 - centre[1] - 0.5) / radii[1];
    let dz = (pos[2] as f32 - centre[2] + 0.5) / radii[2];
    dx * dx + dy * dy + dz * dz
}

fn cell_range(centre: f32, radius: f32) -> (i32, i32) {
    (
        (centre - radius).floor() as i32 - 1,
        (centre + radius).floor() as i32 + 1,
    )
}

/// Carve one room ellipsoid into cave air and shell its rim with cobblestone,
/// recording the carved cells for the rim cobwebs. `nest` selects the nest's
/// wool column and its 80% shell draw; the egg room's shell follows its air
/// short-circuit and always lands.
fn carve_room(
    ov: &mut Overlay<'_>,
    deco: &mut SplitMix,
    spec: &Piece,
    nest: bool,
    carved: &mut Vec<[i32; 3]>,
) {
    let centre = [
        spec.start[0] as f32,
        spec.start[1] as f32,
        spec.start[2] as f32,
    ];
    let (x0, x1) = cell_range(centre[0], spec.radii[0]);
    let (y0, y1) = cell_range(centre[1], spec.radii[1]);
    let (z0, z1) = cell_range(centre[2], spec.radii[2]);
    let shell_radii = [
        spec.radii[0] + 1.2,
        spec.radii[1] + 1.2,
        spec.radii[2] + 1.2,
    ];
    for gx in x0..=x1 {
        for gz in z0..=z1 {
            let surface = ov.world.surface(gx, gz);
            for gy in y0..=y1 {
                if surface.is_some_and(|s| gy > s) {
                    break;
                }
                let pos = [gx, gy, gz];
                let column_wool =
                    nest && gx == spec.start[0] && gz == spec.start[2] && gy > spec.start[1];
                let dist = radial(pos, centre, spec.radii);
                if dist < 1.0 {
                    if column_wool {
                        ov.put(pos, Block::WhiteWool);
                    } else if !carved.contains(&pos) {
                        let info = ov.info(pos);
                        if !blacklisted(&info.name) {
                            ov.put(pos, Block::CaveAir);
                            carved.push(pos);
                        }
                    }
                } else if radial(pos, centre, shell_radii) < 1.0 && !carved.contains(&pos) {
                    if column_wool {
                        ov.put(pos, Block::WhiteWool);
                    } else {
                        let info = ov.info(pos);
                        if !blacklisted(&info.name)
                            && info.air
                            && (!nest || info.fluid() || deco.float() < 0.8)
                        {
                            ov.put(pos, Block::Cobblestone);
                        }
                    }
                }
            }
        }
    }
}

/// Carve one tunnel: thirty ellipsoid steps along its pitch and yaw walk,
/// shelling the rim at the tunnels' 20% draw on solid ground.
fn carve_tunnel(
    ov: &mut Overlay<'_>,
    deco: &mut SplitMix,
    spec: &Piece,
    carved: &mut Vec<[i32; 3]>,
) {
    let bounds = if spec.kind == Kind::BigTunnel {
        BIG_RADII
    } else {
        SMALL_RADII
    };
    let pitch_xz = spec.pitch.cos();
    let dy = spec.pitch.sin().sin();
    let mut centre = [
        spec.start[0] as f32,
        spec.start[1] as f32,
        spec.start[2] as f32,
    ];
    for step in 0..TUNNEL_LENGTH {
        centre[0] += spec.yaws[step].cos() * pitch_xz;
        centre[1] += dy;
        centre[2] += spec.yaws[step].sin() * pitch_xz;
        let blend = (step as f32 * std::f32::consts::PI / TUNNEL_LENGTH as f32).sin();
        let radii: [f32; 3] =
            std::array::from_fn(|axis| bounds[axis].0 + (bounds[axis].1 - bounds[axis].0) * blend);
        let shell_radii = [radii[0] + 1.2, radii[1] + 1.2, radii[2] + 1.2];
        let (x0, x1) = cell_range(centre[0], radii[0]);
        let (y0, y1) = cell_range(centre[1], radii[1]);
        let (z0, z1) = cell_range(centre[2], radii[2]);
        for gx in x0..=x1 {
            for gz in z0..=z1 {
                let surface = ov.world.surface(gx, gz);
                for gy in y0..=y1 {
                    if surface.is_some_and(|s| gy > s) {
                        break;
                    }
                    let pos = [gx, gy, gz];
                    if carved.contains(&pos) {
                        continue;
                    }
                    if radial(pos, centre, radii) < 1.0 {
                        let info = ov.info(pos);
                        if !blacklisted(&info.name) {
                            ov.put(pos, Block::CaveAir);
                            carved.push(pos);
                        }
                    } else if radial(pos, centre, shell_radii) < 1.0 {
                        let info = ov.info(pos);
                        if !blacklisted(&info.name)
                            && (info.air || info.fluid() || deco.float() < 0.2)
                        {
                            ov.put(pos, Block::Cobblestone);
                        }
                    }
                }
            }
        }
    }
}

/// `placeSphereRandomized`: integer offsets inside the radius, each taken at
/// `chance`, optionally only into air.
fn sphere(
    ov: &mut Overlay<'_>,
    deco: &mut SplitMix,
    centre: [i32; 3],
    radius: f32,
    chance: f32,
    block: Block,
    replace_only_air: bool,
) {
    let reach = radius as i32;
    for x in -reach..=reach {
        for y in -reach..=reach {
            for z in -reach..=reach {
                let offset = [x as f32, y as f32, z as f32];
                if offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]
                    >= radius * radius
                {
                    continue;
                }
                let pos = [centre[0] + x, centre[1] + y, centre[2] + z];
                if (!replace_only_air || ov.info(pos).air) && deco.float() < chance {
                    ov.put(pos, block);
                }
            }
        }
    }
}

/// `decorateCave`: every carved cell draws 15%; a draw beside an occluding
/// neighbour (our `solid_render`) becomes a cobweb unless blacklisted.
fn decorate_cave(ov: &mut Overlay<'_>, deco: &mut SplitMix, carved: &[[i32; 3]]) {
    const STEPS: [[i32; 3]; 6] = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ];
    for pos in carved {
        if deco.float() >= 0.15 {
            continue;
        }
        let beside_solid = STEPS
            .iter()
            .any(|s| ov.info([pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]]).solid);
        if beside_solid && !blacklisted(&ov.info(*pos).name) {
            ov.put(*pos, Block::Cobweb);
        }
    }
}

/// The blocks one piece places, evaluated against `world` (which answers the
/// blacklist, air/solid and surface questions the jar asks the level).
pub fn decorate(spec: &Piece, world: &mut dyn World) -> Vec<Placed> {
    let mut ov = Overlay::new(world);
    // The jar seeds its decoration stream from the world seed and the piece
    // start (`setLargeFeatureSeed`); the distribution is the jar's, the
    // stream is this port's, as slice 1 records for its own processors.
    let mix = spec.seed
        ^ (spec.start[0] as i64).wrapping_mul(0x85eb_ca6b)
        ^ (spec.start[2] as i64).wrapping_mul(0xc2b2_ae35)
        ^ spec.kind.index() as i64;
    let mut deco = SplitMix::new(mix);
    let mut carved: Vec<[i32; 3]> = Vec::new();
    match spec.kind {
        Kind::Nest => {
            carve_room(&mut ov, &mut deco, spec, true, &mut carved);
            let centre = [spec.start[0], spec.start[1] + 1, spec.start[2]];
            sphere(&mut ov, &mut deco, centre, 2.0, 0.5, Block::WhiteWool, true);
            for pos in [
                [centre[0] + 1, centre[1], centre[2]],
                [centre[0] - 1, centre[1], centre[2]],
                [centre[0], centre[1], centre[2] + 1],
                [centre[0], centre[1], centre[2] - 1],
                [centre[0], centre[1] - 1, centre[2]],
            ] {
                ov.put(pos, Block::WhiteWool);
            }
            sphere(&mut ov, &mut deco, centre, 3.0, 0.5, Block::Cobweb, true);
            ov.put(centre, Block::SpawnerCaveSpider);
        }
        Kind::EggRoom => {
            carve_room(&mut ov, &mut deco, spec, false, &mut carved);
            let centre = [
                spec.start[0],
                spec.start[1] - spec.radii[1] as i32 + 1,
                spec.start[2],
            ];
            sphere(
                &mut ov,
                &mut deco,
                centre,
                2.0,
                0.5,
                Block::WhiteWool,
                false,
            );
            for step in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                ov.put(
                    [
                        centre[0] + step[0],
                        centre[1] + step[1],
                        centre[2] + step[2],
                    ],
                    Block::WhiteWool,
                );
            }
            sphere(&mut ov, &mut deco, centre, 2.0, 0.4, Block::Cobweb, true);
            if deco.float() < 0.6 {
                ov.put(centre, Block::ChestEggRoom);
            } else {
                ov.put(centre, Block::SpawnerSpider);
            }
        }
        Kind::BigTunnel | Kind::SmallTunnel => {
            carve_tunnel(&mut ov, &mut deco, spec, &mut carved);
        }
    }
    decorate_cave(&mut ov, &mut deco, &carved);
    ov.placed
        .into_iter()
        .map(|(pos, block)| Placed { pos, block })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::BlockInfo;

    /// A world of one block kind, with one surface height everywhere.
    struct OneWorld {
        name: &'static str,
        air: bool,
        solid: bool,
        surface: Option<i32>,
    }

    impl OneWorld {
        fn stone() -> Self {
            Self {
                name: "minecraft:stone",
                air: false,
                solid: true,
                surface: Some(320),
            }
        }
        fn air() -> Self {
            Self {
                name: "minecraft:air",
                air: true,
                solid: false,
                surface: Some(320),
            }
        }
    }

    impl World for OneWorld {
        fn block(&mut self, _pos: [i32; 3]) -> Option<BlockInfo> {
            Some(BlockInfo {
                name: self.name.to_owned(),
                air: self.air,
                solid: self.solid,
            })
        }
        fn surface(&mut self, _x: i32, _z: i32) -> Option<i32> {
            self.surface
        }
    }

    fn nest(seed: i64) -> Piece {
        Piece {
            kind: Kind::Nest,
            start: [8, 52, 8],
            end: [8, 52, 8],
            pitch: 0.0,
            yaws: [0.0; TUNNEL_LENGTH],
            radii: [8.0, 5.0, 8.0],
            depth: 1,
            bounds: Box3 {
                min: [8 - 12, 52 - 9, 8 - 12],
                max: [8 + 12, 52 + 9, 8 + 12],
            },
            seed,
        }
    }

    fn egg_room(seed: i64) -> Piece {
        Piece {
            kind: Kind::EggRoom,
            start: [0, 40, 0],
            end: [0, 40, 0],
            pitch: 0.0,
            yaws: [0.0; TUNNEL_LENGTH],
            radii: [2.5, 2.5, 2.5],
            depth: 2,
            bounds: Box3 {
                min: [-6, 34, -6],
                max: [6, 46, 6],
            },
            seed,
        }
    }

    fn count(blocks: &[Placed], block: Block) -> usize {
        blocks.iter().filter(|p| p.block == block).count()
    }

    #[test]
    fn only_the_carried_start_height_is_supported() {
        assert!(start_height_supported((70, 71)));
        assert!(!start_height_supported((35, 100)));
        assert!(!start_height_supported((70, 72)));
    }

    #[test]
    fn the_graph_starts_with_a_big_tunnel_and_chains_a_second() {
        for seed in [1i64, 7, 42, 20261105] {
            let mut rng = SplitMix::new(seed);
            let pieces = build_pieces([8, 70, 8], seed, &mut rng);
            assert_eq!(pieces[0].kind, Kind::BigTunnel, "seed {seed}");
            assert_eq!(pieces[0].depth, 0, "seed {seed}");
            let bigs = pieces.iter().filter(|p| p.kind == Kind::BigTunnel).count();
            assert!(
                bigs >= 2,
                "the chained continuation: seed {seed} has {bigs}"
            );
            let nests = pieces.iter().filter(|p| p.kind == Kind::Nest).count();
            assert_eq!(nests, bigs, "one nest per big tunnel: seed {seed}");
            let smalls = pieces
                .iter()
                .filter(|p| p.kind == Kind::SmallTunnel)
                .count();
            assert!(smalls >= 6, "three guaranteed per big tunnel: seed {seed}");
            for piece in &pieces {
                assert!(
                    (0..3).all(|a| piece.bounds.min[a] <= piece.bounds.max[a]),
                    "{piece:?}"
                );
            }
        }
    }

    #[test]
    fn a_big_tunnel_pitch_descends_and_skips_the_vertical_band() {
        for seed in 0i64..40 {
            let mut rng = SplitMix::new(seed);
            let pieces = build_pieces([8, 70, 8], seed, &mut rng);
            for piece in pieces.iter().filter(|p| p.kind == Kind::BigTunnel) {
                let in_main = (-2.6..=-0.6).contains(&piece.pitch)
                    && !(piece.pitch > -2.2 && piece.pitch < -1.0);
                let in_extra =
                    (-std::f32::consts::FRAC_PI_6 - 0.001..=0.001).contains(&piece.pitch);
                assert!(
                    in_main || in_extra,
                    "seed {seed} pitch {} from {}",
                    piece.pitch,
                    piece.depth
                );
            }
            let first = &pieces[0];
            assert!(
                first.end[1] <= first.start[1] - 10,
                "seed {seed}: the first big tunnel descends to {}",
                first.end[1]
            );
        }
    }

    #[test]
    fn the_graph_is_deterministic_for_a_seed() {
        let mut a = SplitMix::new(99);
        let mut b = SplitMix::new(99);
        assert_eq!(
            build_pieces([8, 70, 8], 99, &mut a),
            build_pieces([8, 70, 8], 99, &mut b)
        );
        let mut c = SplitMix::new(100);
        assert_ne!(
            build_pieces([8, 70, 8], 99, &mut a),
            build_pieces([8, 70, 8], 100, &mut c)
        );
    }

    #[test]
    fn a_nest_places_its_cave_spider_spawner_and_many_cobwebs() {
        // The r=3 cobweb sphere alone carries 93 candidates at 0.5 after
        // carving; ten is a floor six standard deviations under its mean.
        for seed in 0i64..20 {
            let mut world = OneWorld::stone();
            let placed = decorate(&nest(seed), &mut world);
            let spawners: Vec<_> = placed
                .iter()
                .filter(|p| p.block == Block::SpawnerCaveSpider)
                .collect();
            assert_eq!(spawners.len(), 1, "seed {seed}");
            assert_eq!(spawners[0].pos, [8, 53, 8], "seed {seed}");
            assert!(
                count(&placed, Block::Cobweb) >= 10,
                "seed {seed}: {} cobwebs",
                count(&placed, Block::Cobweb)
            );
            assert!(count(&placed, Block::CaveAir) > 100, "seed {seed}");
            // The guaranteed wool ring around the spawner.
            for pos in [[9, 53, 8], [7, 53, 8], [8, 53, 9], [8, 53, 7], [8, 52, 8]] {
                assert!(
                    placed
                        .iter()
                        .any(|p| p.pos == pos && p.block == Block::WhiteWool),
                    "seed {seed} at {pos:?}"
                );
            }
        }
    }

    #[test]
    fn an_egg_room_places_guaranteed_wool_and_one_of_chest_or_spawner() {
        let mut chests = 0;
        let mut spiders = 0;
        let mut cobwebs = 0;
        for seed in 0i64..20 {
            let mut world = OneWorld::air();
            let placed = decorate(&egg_room(seed), &mut world);
            // chestPos: centre y minus (int) yRadius plus one.
            let centre = [0, 40 - 2 + 1, 0];
            let chest = placed
                .iter()
                .filter(|p| p.pos == centre && p.block == Block::ChestEggRoom)
                .count();
            let spider = placed
                .iter()
                .filter(|p| p.pos == centre && p.block == Block::SpawnerSpider)
                .count();
            assert_eq!(chest + spider, 1, "seed {seed}");
            chests += chest;
            spiders += spider;
            cobwebs += count(&placed, Block::Cobweb);
            for step in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let pos = [
                    centre[0] + step[0],
                    centre[1] + step[1],
                    centre[2] + step[2],
                ];
                assert!(
                    placed
                        .iter()
                        .any(|p| p.pos == pos && p.block == Block::WhiteWool),
                    "seed {seed} guaranteed wool at {pos:?}"
                );
            }
            assert!(count(&placed, Block::Cobblestone) > 0, "seed {seed} shell");
        }
        assert!(chests > 0 && spiders > 0, "both branches over 20 seeds");
        assert!(cobwebs >= 20, "the r=2 sphere over 20 seeds: {cobwebs}");
    }

    #[test]
    fn nothing_carves_above_the_surface_height() {
        let mut world = OneWorld::stone();
        world.surface = Some(50);
        let placed = decorate(&nest(3), &mut world);
        assert!(
            placed
                .iter()
                .filter(|p| p.block == Block::CaveAir)
                .all(|p| p.pos[1] <= 50),
            "carved air above the surface"
        );
    }

    #[test]
    fn a_blacklisted_block_is_never_carved() {
        struct Diamond;
        impl World for Diamond {
            fn block(&mut self, pos: [i32; 3]) -> Option<BlockInfo> {
                let diamond = pos == [8, 52, 8];
                Some(BlockInfo {
                    name: if diamond {
                        "minecraft:diamond_block".to_owned()
                    } else {
                        "minecraft:stone".to_owned()
                    },
                    air: false,
                    solid: true,
                })
            }
            fn surface(&mut self, _x: i32, _z: i32) -> Option<i32> {
                Some(320)
            }
        }
        let placed = decorate(&nest(5), &mut Diamond);
        assert!(
            !placed
                .iter()
                .any(|p| p.pos == [8, 52, 8] && p.block == Block::CaveAir),
            "the diamond block kept its place"
        );
    }

    #[test]
    fn tunnel_pieces_carve_a_descending_path() {
        let mut rng = SplitMix::new(20261105);
        let pieces = build_pieces([8, 70, 8], 20261105, &mut rng);
        let mut world = OneWorld::stone();
        let placed = decorate(&pieces[0], &mut world);
        assert!(
            count(&placed, Block::CaveAir) > 50,
            "the start tunnel carves"
        );
        // The first centre sits one descending step in, and the shell range
        // reaches one cell past its top radius: nothing above y=72.
        assert!(
            placed.iter().all(|p| p.pos[1] <= 72),
            "nothing above the first shell row"
        );
    }
}
