//! Surface geological rock outcrop structures (locatable via `/locate structure`).
//!
//! Each outcrop forms a natural rock mound/ridge embedded into the Overworld surface with a dense
//! apron of matching gatherable rubble piles around its base and ledges.

use std::collections::BTreeMap;
use std::sync::Arc;

use mod_api::{
    BlockKey, BlockMetadata, BoundingBox, Compound, FoundStructure, GenerationContext,
    HeightmapType, PieceContext, Registrar, StructureError, StructurePiece, StructureType, Tag,
};

use crate::rubble::{FACINGS, GROUND_BLOCKS, is_natural_terracotta};

pub const RUBBLE_OUTCROP_TYPE_ID: &str = "civilization:rubble_outcrop";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RockKind {
    Pyrite,
    Obsidian,
    Flint,
    Limestone,
    Sandstone,
    Basalt,
}

impl RockKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Obsidian => "obsidian",
            Self::Flint => "flint",
            Self::Pyrite => "pyrite",
            Self::Limestone => "limestone",
            Self::Sandstone => "sandstone",
            Self::Basalt => "basalt",
        }
    }

    fn from_str(value: &str) -> Option<Self> {
        match value {
            "obsidian" => Some(Self::Obsidian),
            "flint" => Some(Self::Flint),
            "pyrite" => Some(Self::Pyrite),
            "limestone" => Some(Self::Limestone),
            "sandstone" => Some(Self::Sandstone),
            "basalt" => Some(Self::Basalt),
            _ => None,
        }
    }

    fn rubble_block_id(self) -> &'static str {
        match self {
            Self::Obsidian => "civilization:obsidian_rubble",
            Self::Flint => "civilization:flint_rubble",
            Self::Pyrite => "civilization:pyrite_rubble",
            Self::Limestone => "civilization:limestone_rubble",
            Self::Sandstone => "civilization:sandstone_rubble",
            Self::Basalt => "civilization:basalt_rubble",
        }
    }

    fn rock_palette_ids(self) -> (&'static str, &'static str, &'static str, &'static str) {
        // (core, secondary, accent, apron)
        match self {
            Self::Obsidian => (
                "minecraft:obsidian",
                "minecraft:smooth_basalt",
                "minecraft:basalt",
                "minecraft:tuff",
            ),
            Self::Pyrite => (
                "minecraft:tuff",
                "minecraft:andesite",
                "minecraft:granite",
                "minecraft:gravel",
            ),
            Self::Flint => (
                "minecraft:gravel",
                "minecraft:andesite",
                "minecraft:tuff",
                "minecraft:coarse_dirt",
            ),
            Self::Limestone => (
                "minecraft:calcite",
                "minecraft:diorite",
                "minecraft:stone",
                "minecraft:gravel",
            ),
            Self::Sandstone => (
                "minecraft:sandstone",
                "minecraft:smooth_sandstone",
                "minecraft:sand",
                "minecraft:sand",
            ),
            Self::Basalt => (
                "minecraft:basalt",
                "minecraft:smooth_basalt",
                "minecraft:tuff",
                "minecraft:gravel",
            ),
        }
    }

    fn base_height_range(self) -> (i32, i32) {
        match self {
            Self::Obsidian | Self::Basalt => (3, 4),
            Self::Limestone | Self::Sandstone => (2, 3),
            Self::Flint | Self::Pyrite => (1, 2),
        }
    }

    const ALL: [Self; 6] = [
        Self::Pyrite,
        Self::Obsidian,
        Self::Flint,
        Self::Limestone,
        Self::Sandstone,
        Self::Basalt,
    ];
}

#[derive(Clone, Copy, Debug)]
struct RockPalette {
    rubble: BlockKey,
    pyrite: BlockKey,
    core: BlockKey,
    secondary: BlockKey,
    accent: BlockKey,
    apron: BlockKey,
}

impl RockPalette {
    fn resolve(r: &mut dyn Registrar, kind: RockKind) -> Self {
        let (core, secondary, accent, apron) = kind.rock_palette_ids();
        Self {
            rubble: r.block_key(kind.rubble_block_id()),
            pyrite: r.block_key(RockKind::Pyrite.rubble_block_id()),
            core: r.block_key(core),
            secondary: r.block_key(secondary),
            accent: r.block_key(accent),
            apron: r.block_key(apron),
        }
    }
}

struct RubbleOutcropStructure {
    palettes: BTreeMap<RockKind, RockPalette>,
    ground_blocks: Vec<BlockKey>,
}

impl RubbleOutcropStructure {
    fn new(r: &mut dyn Registrar) -> Self {
        let mut palettes = BTreeMap::new();
        for kind in RockKind::ALL {
            palettes.insert(kind, RockPalette::resolve(r, kind));
        }
        let ground_blocks = GROUND_BLOCKS.iter().map(|id| r.block_key(id)).collect();
        Self {
            palettes,
            ground_blocks,
        }
    }

    fn read_rock_from_config(config: &Tag) -> Option<RockKind> {
        let Tag::String(value) = config.get("rock")? else {
            return None;
        };
        RockKind::from_str(&value.to_string_lossy())
    }
}

fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn column_hash(salt: i64, dx: i32, dz: i32) -> u64 {
    let packed = ((dx as u32 as u64) << 32) ^ (dz as u32 as u64);
    mix64((salt as u64) ^ packed.wrapping_mul(0x517c_c1b7_2722_0a95))
}

fn make_bbox(origin: [i32; 3], apron_radius: i32, max_height: i32) -> BoundingBox {
    BoundingBox::new(
        [
            origin[0] - apron_radius,
            origin[1] - 6,
            origin[2] - apron_radius,
        ],
        [
            origin[0] + apron_radius,
            origin[1] + max_height + 4,
            origin[2] + apron_radius,
        ],
    )
}

impl StructureType for RubbleOutcropStructure {
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let rock = Self::read_rock_from_config(&context.config())?;
        let chunk = context.chunk();
        let ox = chunk.x * 16 + 8 + context.random().next_int_bound(7) - 3;
        let oz = chunk.z * 16 + 8 + context.random().next_int_bound(7) - 3;

        let y = context.base_height(ox, oz, HeightmapType::WorldSurfaceWg);
        let sea_level = context.sea_level();
        let min_y = context.min_y();
        let max_y = context.max_y();
        if y <= sea_level || y <= min_y + 4 || y >= max_y - 12 {
            return None;
        }

        // Only place on solid land columns (avoid water/lava surfaces).
        let column = context.noise_column(ox, oz);
        if !column.get(y - 1).is_solid() {
            return None;
        }

        if !context.column_has_valid_biome(ox, oz, y - 4, y + 4) {
            return None;
        }

        let (min_h, max_h) = rock.base_height_range();
        let height = if max_h > min_h {
            min_h + context.random().next_int_bound(max_h - min_h + 1)
        } else {
            min_h
        };
        let core_radius = 2 + context.random().next_int_bound(2); // 2..=3
        let apron_radius = core_radius + 3; // 5..=6
        let salt = context.random().next_long();

        let origin = [ox, y, oz];
        let palette = *self.palettes.get(&rock)?;
        let piece = Arc::new(RubbleOutcropPiece {
            rock,
            palette,
            ground_blocks: self.ground_blocks.clone(),
            origin,
            core_radius,
            apron_radius,
            height,
            salt,
            bbox: make_bbox(origin, apron_radius, height),
        });

        Some(FoundStructure {
            position: origin,
            pieces: vec![piece],
        })
    }

    fn load_piece(
        &self,
        _metadata: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let mut rock_name: Option<String> = None;
        let mut ox: Option<i32> = None;
        let mut oy: Option<i32> = None;
        let mut oz: Option<i32> = None;
        let mut core_radius: Option<i32> = None;
        let mut apron_radius: Option<i32> = None;
        let mut height: Option<i32> = None;
        let mut salt: Option<i64> = None;

        for (key, value) in tag {
            match (key.to_string_lossy().as_str(), value) {
                ("rock", Tag::String(s)) => rock_name = Some(s.to_string_lossy()),
                ("ox", Tag::Int(v)) => ox = Some(*v),
                ("oy", Tag::Int(v)) => oy = Some(*v),
                ("oz", Tag::Int(v)) => oz = Some(*v),
                ("core_r", Tag::Int(v)) => core_radius = Some(*v),
                ("apron_r", Tag::Int(v)) => apron_radius = Some(*v),
                ("height", Tag::Int(v)) => height = Some(*v),
                ("salt", Tag::Long(v)) => salt = Some(*v),
                _ => {}
            }
        }

        let rock_str =
            rock_name.ok_or_else(|| StructureError("rubble outcrop missing rock".into()))?;
        let rock = RockKind::from_str(&rock_str)
            .ok_or_else(|| StructureError(format!("unknown outcrop rock: {rock_str}")))?;
        let palette = *self
            .palettes
            .get(&rock)
            .ok_or_else(|| StructureError(format!("missing palette for rock: {rock_str}")))?;
        let origin = [
            ox.ok_or_else(|| StructureError("rubble outcrop missing ox".into()))?,
            oy.ok_or_else(|| StructureError("rubble outcrop missing oy".into()))?,
            oz.ok_or_else(|| StructureError("rubble outcrop missing oz".into()))?,
        ];
        let core_radius = core_radius
            .filter(|v| (1..=6).contains(v))
            .ok_or_else(|| StructureError("rubble outcrop invalid core_r".into()))?;
        let apron_radius = apron_radius
            .filter(|v| (core_radius..=10).contains(v))
            .ok_or_else(|| StructureError("rubble outcrop invalid apron_r".into()))?;
        let height = height
            .filter(|v| (1..=8).contains(v))
            .ok_or_else(|| StructureError("rubble outcrop invalid height".into()))?;
        let salt = salt.ok_or_else(|| StructureError("rubble outcrop missing salt".into()))?;

        Ok(Arc::new(RubbleOutcropPiece {
            rock,
            palette,
            ground_blocks: self.ground_blocks.clone(),
            origin,
            core_radius,
            apron_radius,
            height,
            salt,
            bbox: make_bbox(origin, apron_radius, height),
        }))
    }
}

#[derive(Debug)]
struct RubbleOutcropPiece {
    rock: RockKind,
    palette: RockPalette,
    ground_blocks: Vec<BlockKey>,
    origin: [i32; 3],
    core_radius: i32,
    apron_radius: i32,
    height: i32,
    salt: i64,
    bbox: BoundingBox,
}

impl RubbleOutcropPiece {
    fn is_valid_ground(&self, context: &dyn PieceContext, block: BlockKey) -> bool {
        if self.ground_blocks.contains(&block) {
            return true;
        }
        context
            .metadata()
            .name(block)
            .ok()
            .is_some_and(is_natural_terracotta)
    }

    fn pick_outcrop_block(
        &self,
        context: &dyn PieceContext,
        h: u64,
        is_top: bool,
        dist_sq: f32,
        core_r_sq: f32,
    ) -> mod_api::BlockState {
        let roll = (h >> 16) % 100;
        let key = if self.rock == RockKind::Obsidian {
            if is_top && roll < 55 || roll < 38 {
                self.palette.core
            } else if roll < 75 {
                self.palette.secondary
            } else {
                self.palette.accent
            }
        } else if dist_sq <= core_r_sq * 0.45 && roll < 65 {
            self.palette.core
        } else if roll < 72 {
            self.palette.secondary
        } else if roll < 92 {
            self.palette.accent
        } else {
            self.palette.apron
        };
        context.state(key)
    }
}

impl StructurePiece for RubbleOutcropPiece {
    fn bounding_box(&self) -> BoundingBox {
        self.bbox
    }

    fn post_process(&self, context: &mut dyn PieceContext) -> Result<(), StructureError> {
        let chunk_box = context.chunk_box();
        let ox = self.origin[0];
        let oy = self.origin[1];
        let oz = self.origin[2];

        // Resolve rubble states once per chunk placement.
        let rubble_states: [[mod_api::BlockState; 4]; 3] = std::array::from_fn(|c_idx| {
            let count_str = match c_idx {
                0 => "1",
                1 => "2",
                _ => "3",
            };
            std::array::from_fn(|f_idx| {
                context.state_with(
                    self.palette.rubble,
                    &[("count", count_str), ("facing", FACINGS[f_idx])],
                )
            })
        });
        let pyrite = context.state(self.palette.pyrite);
        let apron_state = context.state(self.palette.apron);
        let core_state = context.state(self.palette.core);

        let r = self.apron_radius;
        let core_r = self.core_radius as f32;
        let core_r_sq = core_r * core_r;
        let apron_r_sq = (r as f32) * (r as f32);

        // Slight elliptical distortion makes outcrops feel geological instead of circular disks.
        let shape_hash = mix64(self.salt as u64);
        let stretch_x = if shape_hash & 1 == 0 { 1.15 } else { 0.85 };
        let stretch_z = if shape_hash & 1 == 0 { 0.85 } else { 1.15 };

        for dz in -r..=r {
            let z = oz + dz;
            if z < chunk_box.min[2] || z > chunk_box.max[2] {
                continue;
            }
            for dx in -r..=r {
                let x = ox + dx;
                if x < chunk_box.min[0] || x > chunk_box.max[0] {
                    continue;
                }

                let ex = (dx as f32) / stretch_x;
                let ez = (dz as f32) / stretch_z;
                let h = column_hash(self.salt, dx, dz);
                let jitter = (((h & 0xff) as f32) / 255.0 - 0.5) * 1.1;
                let dist_sq = ex * ex + ez * ez;
                let effective_dist = dist_sq.sqrt() + jitter * 0.6;

                if dist_sq > apron_r_sq + 1.0 {
                    continue;
                }

                let Some(ground_y) = context.height(HeightmapType::MotionBlockingNoLeaves, x, z)
                else {
                    continue;
                };
                if (ground_y - oy).abs() > 4 {
                    continue;
                }
                let Some(ground_state) = context.block([x, ground_y - 1, z]) else {
                    continue;
                };
                if !context.solid_render(ground_state)
                    || !self.is_valid_ground(context, ground_state.block())
                {
                    continue;
                }

                if effective_dist <= core_r {
                    // Inner geological rock mound/ridge rooted below the surface.
                    let norm = (1.0 - (effective_dist / (core_r + 0.35))).clamp(0.0, 1.0);
                    let raw_h =
                        norm * (self.height as f32) + (((h >> 8) & 0x3) as f32 - 0.6) * 0.55;
                    let col_height = raw_h.round() as i32;

                    // Root foundation down 3 blocks so steep slopes never leave gaps.
                    let base_y = ground_y - 3;
                    let top_y = ground_y + col_height.max(0) - 1;
                    for y in base_y..=top_y {
                        if y < chunk_box.min[1] || y > chunk_box.max[1] {
                            continue;
                        }
                        let is_top = y == top_y;
                        let block_state = self.pick_outcrop_block(
                            context,
                            h ^ ((y as u64).wrapping_mul(131)),
                            is_top,
                            dist_sq,
                            core_r_sq,
                        );
                        context.set_block([x, y, z], block_state);
                    }

                    // Place rubble piles on top of outcrop ledges.
                    let ledge_pos = [x, top_y + 1, z];
                    let rubble_roll = (h >> 24) % 100;
                    if top_y + 1 >= chunk_box.min[1]
                        && top_y + 1 <= chunk_box.max[1]
                        && rubble_roll < 52
                        && context.block(ledge_pos).is_some_and(|s| context.is_air(s))
                    {
                        let count_idx = match (h >> 32) % 6 {
                            0 => 0,
                            1..=3 => 1,
                            _ => 2,
                        };
                        let facing_idx = ((h >> 36) % 4) as usize;
                        context.set_block(ledge_pos, rubble_states[count_idx][facing_idx]);
                    }
                } else if effective_dist <= r as f32 {
                    // Outer talus apron: occasional surface rock patch + generous rubble piles.
                    let apron_roll = (h >> 20) % 100;
                    let surface_y = ground_y - 1;
                    if apron_roll < 36
                        && surface_y >= chunk_box.min[1]
                        && surface_y <= chunk_box.max[1]
                    {
                        let patch = if apron_roll < 10 && self.rock != RockKind::Flint {
                            core_state
                        } else {
                            apron_state
                        };
                        context.set_block([x, surface_y, z], patch);
                    }

                    let rubble_chance = if effective_dist <= core_r + 1.5 {
                        68
                    } else {
                        36
                    };
                    let rubble_roll = (h >> 28) % 100;
                    let pos = [x, ground_y, z];
                    if ground_y >= chunk_box.min[1]
                        && ground_y <= chunk_box.max[1]
                        && rubble_roll < rubble_chance
                        && context.block(pos).is_some_and(|s| context.is_air(s))
                    {
                        let count_idx = if effective_dist <= core_r + 1.5 {
                            match (h >> 40) % 6 {
                                0 => 0,
                                1..=2 => 1,
                                _ => 2,
                            }
                        } else {
                            match (h >> 40) % 5 {
                                0..=2 => 0,
                                3 => 1,
                                _ => 2,
                            }
                        };
                        let facing_idx = ((h >> 44) % 4) as usize;
                        let pile = if matches!(self.rock, RockKind::Flint | RockKind::Limestone)
                            && (h >> 48).is_multiple_of(8)
                        {
                            pyrite
                        } else {
                            rubble_states[count_idx][facing_idx]
                        };
                        context.set_block(pos, pile);
                    }
                }
            }
        }

        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        if let Tag::Compound(entries) = Tag::compound([
            ("rock", Tag::String(self.rock.as_str().into())),
            ("ox", Tag::Int(self.origin[0])),
            ("oy", Tag::Int(self.origin[1])),
            ("oz", Tag::Int(self.origin[2])),
            ("core_r", Tag::Int(self.core_radius)),
            ("apron_r", Tag::Int(self.apron_radius)),
            ("height", Tag::Int(self.height)),
            ("salt", Tag::Long(self.salt)),
        ]) {
            tag.extend(entries);
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let structure = RubbleOutcropStructure::new(r);
    r.register_structure_type(RUBBLE_OUTCROP_TYPE_ID, structure);
}
