//! The one structure type behind every layout: `{"type": "papillon_end:builder_structure", "layout": …}`.
use super::biomes::end_biome;
use super::layouts::{LAYOUTS, Layout};
use super::sculptor::{B, Bounds, Canvas, Dir, Sculptor, Spawn};
use super::theme::{THEMES, Theme};
use super::{Palette, key, lairs, palette, parse, towns};
use crate::facing;
use mod_api::{
    BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext, HeightmapType, PieceContext, Registrar,
    StructureError, StructurePiece, StructureType, Tag,
};
use std::collections::HashMap;
use std::sync::Arc;

pub fn register(registrar: &mut dyn Registrar) {
    let palette = palette(registrar);
    registrar.register_structure_type("builder_structure", Builders { palette });
}

/// The steepest ground a structure may stand on, from its centre to its edge.
const MAX_SLOPE: i32 = 10;
/// The Dawn has a sea; the End does not.
const DAWN_SEA: i32 = 63;

struct Builders {
    palette: Palette,
}
#[derive(Debug)]
struct Piece {
    layout: usize,
    theme: usize,
    center: [i32; 3],
    /// What a town's part turns to; elsewhere the centre itself.
    toward: [i32; 3],
    palette: Palette,
}
impl Piece {
    fn area(&self) -> Bounds {
        let layout = &LAYOUTS[self.layout];
        if layout.name == "town_bridge" { towns::bridge_bounds(self.center, self.toward) } else { layout.bounds(self.center) }
    }
}

/// Where the layout's centre stands, or `None` when the ground is not fit for it.
fn stand(layout: &Layout, ctx: &mut dyn GenerationContext, x: i32, z: i32) -> Option<i32> {
    let lowest = ctx.min_y() + 30;
    let y = ctx.base_height(x, z, HeightmapType::WorldSurfaceWg);
    if layout.name == "great_city" {
        return Some((y + 3).max(lowest + 36));
    }
    // The chasm's worm waits 38 blocks under the rim: keep it out of the void.
    if y < lowest.max(ctx.min_y() + layout.below - 5) || y + layout.above > ctx.max_y() {
        return None;
    }
    let mut dry = |x, z| {
        let floor = ctx.base_height(x, z, HeightmapType::OceanFloorWg);
        (floor == ctx.base_height(x, z, HeightmapType::WorldSurfaceWg)).then_some(floor)
    };
    // The road to the cathedral starts on the ground, 43 blocks east.
    if layout.name == "sanctuary" && !dry(x + 43, z).is_some_and(|foot| (foot - y).abs() <= 4) {
        return None;
    }
    let r = layout.footprint;
    let level = r == 0
        || [(0, 0), (r, 0), (-r, 0), (0, r), (0, -r), (r, r), (-r, r), (r, -r), (-r, -r)]
            .iter()
            .all(|&(dx, dz)| dry(x + dx, z + dz).is_some_and(|edge| (edge - y).abs() <= MAX_SLOPE));
    level.then_some(y)
}

impl StructureType for Builders {
    fn find_generation_point(&self, ctx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let Tag::Compound(config) = &*ctx.config() else { return None };
        let name = text(config, "layout").ok()?;
        let layout = LAYOUTS.iter().position(|l| l.name == name)?;
        let chunk = [ctx.chunk().x, ctx.chunk().z];
        let [x, z] = chunk.map(|c| c * 16 + 8);
        let in_the_dawn = ctx.sea_level() == DAWN_SEA;
        let radius = LAYOUTS[layout].radius;
        if name != "town" && !in_the_dawn && (towns::near(ctx.seed(), chunk, radius) || lairs::near(ctx.seed(), chunk, &name, radius)) {
            return None;
        }
        let seed = ctx.seed();
        let piece = |layout: usize, center: [i32; 3], toward: [i32; 3]| -> Arc<dyn StructurePiece> {
            let biome = if in_the_dawn { Some(7) } else { end_biome(center[0] >> 2, center[2] >> 2, seed) };
            Arc::new(Piece { layout, theme: biome.unwrap_or(THEMES.len() - 1), center, toward, palette: self.palette.clone() })
        };
        if name != "town" {
            let position = [x, stand(&LAYOUTS[layout], ctx, x, z)?, z];
            return Some(FoundStructure { position, pieces: vec![piece(layout, position, position)] });
        }
        let lowest = ctx.min_y() + 30;
        let mut ground = |x, z| Some(ctx.base_height(x, z, HeightmapType::WorldSurfaceWg)).filter(|&y| y > lowest);
        let position = [x, towns::site(x, z, &mut ground)?, z];
        let parts = towns::plan(position, seed ^ i64::from(x) << 32 ^ i64::from(z), ground);
        let index = |name: &str| LAYOUTS.iter().position(|l| l.name == name);
        let pieces = parts.iter().filter_map(|p| Some(piece(index(p.layout)?, p.at, p.toward))).collect();
        Some(FoundStructure { position, pieces })
    }
    fn load_piece(&self, _: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let name = text(tag, "layout")?;
        let layout = LAYOUTS.iter().position(|l| l.name == name);
        let (Some(layout), Some(Tag::IntArray(center)), Some(Tag::Int(theme))) =
            (layout, tag.get(&"center".into()), tag.get(&"theme".into()))
        else {
            return Err(StructureError(format!("unreadable saved {name}")));
        };
        let center = <[i32; 3]>::try_from(center.as_slice()).map_err(|_| StructureError("saved center".into()))?;
        let toward = match tag.get(&"toward".into()) {
            Some(Tag::IntArray(toward)) => <[i32; 3]>::try_from(toward.as_slice()).unwrap_or(center),
            _ => center,
        };
        let theme = usize::try_from(*theme).ok().filter(|&t| t < THEMES.len()).unwrap_or(THEMES.len() - 1);
        Ok(Arc::new(Piece { layout, theme, center, toward, palette: self.palette.clone() }))
    }
}
fn text(tag: &Compound, key: &str) -> Result<String, StructureError> {
    match tag.get(&key.into()) {
        Some(Tag::String(value)) => value.to_string().map_err(|e| StructureError(e.to_string())),
        _ => Err(StructureError(format!("missing {key}"))),
    }
}

impl StructurePiece for Piece {
    fn bounding_box(&self) -> BoundingBox {
        let b = self.area();
        BoundingBox::new(b.min, b.max)
    }
    fn post_process(&self, ctx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let (chunk, own) = (ctx.chunk_box(), self.area());
        let clip = Bounds {
            min: std::array::from_fn(|i| chunk.min[i].max(own.min[i])),
            max: std::array::from_fn(|i| chunk.max[i].min(own.max[i])),
        };
        let [x, y, z] = self.center;
        let seed = (i64::from(x) << 38 ^ i64::from(z) << 12 ^ i64::from(y)) * 31 + self.layout as i64;
        let theme: &'static Theme = &THEMES[self.theme];
        let mut world = World { ctx, palette: &self.palette, states: HashMap::new() };
        let mut sculptor = Sculptor::new(&mut world, clip, seed);
        sculptor.toward = self.toward;
        (LAYOUTS[self.layout].build)(&mut sculptor, x, y, z, theme);
        Ok(())
    }
    fn add_additional_save_data(&self, tag: &mut Compound) {
        tag.insert("layout".into(), Tag::String(LAYOUTS[self.layout].name.into()));
        tag.insert("theme".into(), Tag::Int(self.theme as i32));
        tag.insert("center".into(), Tag::IntArray(self.center.to_vec()));
        if self.toward != self.center {
            tag.insert("toward".into(), Tag::IntArray(self.toward.to_vec()));
        }
    }
}

/// The chunk being generated, as the layouts see it.
struct World<'a> {
    ctx: &'a mut dyn PieceContext,
    palette: &'a Palette,
    /// Each block text resolved once per chunk.
    states: HashMap<B, BlockState>,
}
impl Canvas for World<'_> {
    fn set(&mut self, at: [i32; 3], block: B) {
        let state = *self.states.entry(block).or_insert_with(|| {
            let (name, properties) = parse(block);
            self.ctx.state_with(key(self.palette, name), &properties)
        });
        self.ctx.set_block(at, state);
    }
    fn is_air(&mut self, at: [i32; 3]) -> bool {
        self.ctx.block(at).is_some_and(|state| self.ctx.is_air(state))
    }
    fn chest(&mut self, at: [i32; 3], facing: Dir, loot: &'static str, seed: i64) {
        self.set(at, facing!(facing, "minecraft:chest"));
        self.ctx.block_entity(
            at,
            compound([
                ("id", Tag::String("minecraft:chest".into())),
                ("LootTable", Tag::String(format!("papillon_end:{loot}").as_str().into())),
                ("LootTableSeed", Tag::Long(seed)),
            ]),
        );
    }
    fn spawn(&mut self, at: [i32; 3], what: Spawn, yaw: f32) {
        let middle = [0.5, 0.0, 0.5];
        let (id, offset, mut tag) = match what {
            Spawn::Mob(kind) => (
                kind,
                middle,
                compound([
                    ("PersistenceRequired", Tag::Byte(1)),
                    ("horizon:finalize", Tag::Byte(1)),
                    ("Rotation", Tag::List(vec![Tag::Float(yaw.to_bits()), Tag::Float(0)])),
                ]),
            ),
            Spawn::Crystal(target) => {
                ("minecraft:end_crystal", middle, compound([("ShowBottom", Tag::Byte(1)), ("beam_target", Tag::IntArray(target.to_vec()))]))
            }
            Spawn::Elytra(side) => {
                let elytra = compound([("id", Tag::String("minecraft:elytra".into())), ("count", Tag::Int(1))]);
                // The frame hangs flat against the wall behind it.
                let (dx, dz) = side.step();
                (
                    "minecraft:item_frame",
                    [0.5 - 0.46875 * f64::from(dx), 0.5, 0.5 - 0.46875 * f64::from(dz)],
                    compound([
                        ("block_pos", Tag::IntArray(at.to_vec())),
                        ("Facing", Tag::Byte([2, 5, 3, 4][side as usize])),
                        ("Item", Tag::Compound(elytra)),
                    ]),
                )
            }
        };
        let id = if id.contains(':') { id.to_owned() } else { format!("papillon_end:{id}") };
        tag.insert("id".into(), Tag::String(id.as_str().into()));
        let pos = (0..3).map(|i| Tag::Double((f64::from(at[i]) + offset[i]).to_bits())).collect();
        tag.insert("Pos".into(), Tag::List(pos));
        self.ctx.entity(tag);
    }
}
fn compound<const N: usize>(fields: [(&str, Tag); N]) -> Compound {
    let mut tag = Compound::default();
    for (name, value) in fields {
        tag.insert(name.into(), value);
    }
    tag
}
