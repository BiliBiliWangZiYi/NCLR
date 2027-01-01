//! A shallow recess cut into a real slope. All reads and writes stay in
//! the start chunk, including the entrance and the optional resident.
use super::*;
use std::sync::Arc;

type Pos = [i32; 3];
const ID: &str = "civilization:rock_shelter";
const DEN: &str = "civilization.den/";
const AXES: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];

#[derive(Clone, Copy, Debug)]
struct Rock {
    air: BlockKey,
    stone: BlockKey,
    andesite: BlockKey,
}

pub(super) fn register(r: &mut dyn Registrar) {
    let rock = Rock {
        air: r.block_key("minecraft:air"),
        stone: r.block_key("minecraft:stone"),
        andesite: r.block_key("minecraft:andesite"),
    };
    r.register_structure_type(ID, rock);
}

#[derive(Clone, Copy, Debug)]
struct Shelter {
    rock: Rock,
    center: Pos,
    direction: usize,
    seed: i64,
}

fn slope(edges: [i32; 4], sea: i32) -> Option<usize> {
    (0..4)
        .filter(|&i| {
            let foot = edges[(i + 2) % 4];
            foot > sea && edges[i] - foot >= 5
        })
        .max_by_key(|&i| edges[i] - edges[(i + 2) % 4])
}

impl StructureType for Rock {
    fn find_generation_point(&self, c: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let chunk = c.chunk();
        let x = chunk.x * 16 + 7 + c.random().next_int_bound(2);
        let z = chunk.z * 16 + 7 + c.random().next_int_bound(2);
        let edges = AXES
            .map(|[dx, dz]| c.base_height(x + dx * 6, z + dz * 6, HeightmapType::WorldSurfaceWg));
        let direction = slope(edges, c.sea_level())?;
        let [dx, dz] = AXES[direction];
        let y = edges[(direction + 2) % 4];
        if y < c.min_y() + 2 || y > c.max_y() - 8 || !c.column_has_valid_biome(x, z, y, y + 4) {
            return None;
        }
        let foot = c.noise_column(x - dx * 6, z - dz * 6);
        let back = c.noise_column(x + dx * 3, z + dz * 3);
        if !foot.get(y - 1).is_solid() || !(y - 1..=y + 3).all(|a| back.get(a).is_solid()) {
            return None;
        }
        let center = [x, y, z];
        let piece = Shelter {
            rock: *self,
            center,
            direction,
            seed: c.random().next_long(),
        };
        Some(FoundStructure {
            position: center,
            pieces: vec![Arc::new(piece)],
        })
    }

    fn load_piece(
        &self,
        _: &dyn BlockMetadata,
        nbt: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let bad = || StructureError("invalid rock shelter".into());
        let int = |key: &str| match nbt.get(&key.into()) {
            Some(Tag::Int(n)) => Ok(*n),
            _ => Err(bad()),
        };
        let direction = int("inward")? as usize;
        let Some(Tag::Long(seed)) = nbt.get(&"shape".into()) else {
            return Err(bad());
        };
        if direction >= AXES.len() {
            return Err(bad());
        }
        Ok(Arc::new(Shelter {
            rock: *self,
            center: [int("x")?, int("y")?, int("z")?],
            direction,
            seed: *seed,
        }))
    }
}

fn natural(id: &str) -> bool {
    matches!(
        id,
        "minecraft:stone"
            | "minecraft:granite"
            | "minecraft:diorite"
            | "minecraft:andesite"
            | "minecraft:tuff"
            | "minecraft:dirt"
            | "minecraft:grass_block"
            | "minecraft:podzol"
            | "minecraft:coarse_dirt"
            | "minecraft:rooted_dirt"
            | "minecraft:moss_block"
            | "minecraft:calcite"
            | "minecraft:snow_block"
    )
}

// Wide at the mouth, tapering behind the chamber. Offset the arch and
// vary the two shoulders independently, keeping a two-high walkable spine.
fn profile(seed: i64, depth: i32, side: i32) -> i32 {
    let bits = seed as u64;
    // The two lowest bits decide occupancy. They must not give away
    // whether a bear lives here through the shape of the opening.
    let bend = if bits & 8 == 0 { 1 } else { -1 };
    let width = 3 + ((bits >> 4) & 1) as i32;
    let noise = ((bits.rotate_left((depth * 9 + side).rem_euclid(64) as u32)) & 3) as i32;
    let offset = (side - if depth >= 1 { bend } else { 0 }).abs();
    let radius = width - (depth - 3).max(0) - (-depth - 3).max(0);
    if depth < -3 && side.abs() <= 1 {
        return 2;
    }
    if offset > radius || (offset == radius && noise == 0) {
        return 0;
    }
    if offset == radius {
        return 1;
    }
    if depth >= -2 && offset <= 1 && depth <= 3 {
        return 3 + i32::from(noise == 3 && bits & 4 != 0);
    }
    2
}

impl Shelter {
    fn at(&self, depth: i32, side: i32, dy: i32) -> Pos {
        let [x, y, z] = self.center;
        let [dx, dz] = AXES[self.direction];
        [
            x + depth * dx - side * dz,
            y + dy,
            z + depth * dz + side * dx,
        ]
    }

    fn plan(&self, c: &mut dyn PieceContext) -> Option<Vec<(Pos, BlockState)>> {
        let mut edits = Vec::new();
        let mut roofed = 0;
        let air = c.state(self.rock.air);
        let stone = c.state(self.rock.stone);
        let andesite = c.state(self.rock.andesite);
        for depth in -5..=5 {
            for side in -5..=5 {
                let mut height = profile(self.seed, depth, side);
                if height == 0 {
                    continue;
                }
                let floor = c.block(self.at(depth, side, -1))?;
                if !c.metadata().name(floor.block()).is_ok_and(natural) {
                    if side == 0 || !c.is_air(floor) {
                        return None;
                    }
                    continue;
                }
                // Validate before writing. Leave aquifers, ore, other
                // structures and unstable sand/gravel untouched.
                let mut top = 0;
                for dy in 0..=height + 1 {
                    let s = c.block(self.at(depth, side, dy))?;
                    let solid = c.metadata().name(s.block()).is_ok_and(natural);
                    if !solid && !c.is_air(s) {
                        return None;
                    }
                    // A second overhang could otherwise block headroom
                    // above an existing air pocket on the way out.
                    if solid && top < dy && dy < 2 && side.abs() <= 1 && depth <= 3 {
                        return None;
                    }
                    if solid && top == dy {
                        top += 1;
                    }
                }
                if top == 0 {
                    continue;
                }
                // Leave irregular footholds and partial ribs either side of
                // the central passage, rather than a level rectangular cut.
                let seam = (self.seed as u64).rotate_left((depth * 5 + side).rem_euclid(64) as u32);
                let ledge = side.abs() >= 2 && (height == 1 || seam % 4 == 0);
                if ledge && top <= 2 {
                    continue;
                }
                if top >= 3 && height >= 2 {
                    // Preserve the contour of the hill. Give thin exposed
                    // soil lips a load-bearing stone underside.
                    height = height.min(top - 1);
                    // A bear needs room to step over a hearth in the
                    // entrance. Keep the centre of the arch taller.
                    if height == 2
                        && ((side.abs() <= 1 && depth < 2)
                            || (top == 3 && (seam & 3) == 1 && depth < 1))
                    {
                        height = 3;
                    }
                    let roof = self.at(depth, side, height);
                    let cover = c.block(roof)?;
                    if top > height + 1
                        && c.metadata().name(cover.block()).is_ok_and(|n| {
                            matches!(
                                n,
                                "minecraft:dirt"
                                    | "minecraft:coarse_dirt"
                                    | "minecraft:rooted_dirt"
                            )
                        })
                    {
                        edits.push((
                            roof,
                            if (seam >> 3) % 5 == 0 {
                                andesite
                            } else {
                                stone
                            },
                        ));
                    }
                    if depth >= 0 && side.abs() <= 2 && height < top && !ledge {
                        roofed += 1
                    }
                }
                if ledge {
                    edits.push((
                        self.at(depth, side, 0),
                        if seam & 4 == 0 { stone } else { andesite },
                    ));
                }
                for dy in i32::from(ledge)..height.min(top) {
                    edits.push((self.at(depth, side, dy), air));
                }
            }
        }
        (roofed >= 8).then_some(edits)
    }
}

impl StructurePiece for Shelter {
    fn bounding_box(&self) -> BoundingBox {
        let [x, y, z] = self.center;
        BoundingBox::new([x - 6, y - 1, z - 6], [x + 6, y + 5, z + 6])
    }
    fn post_process(&self, c: &mut dyn PieceContext) -> Result<(), StructureError> {
        let Some(plan) = self.plan(c) else {
            return Ok(());
        };
        for (pos, s) in plan {
            if !c.set_block(pos, s) {
                return Ok(());
            }
        }
        if self.seed.rem_euclid(4) == 0 {
            let at = self.at(2, 0, 0);
            let [x, y, z] = self.at(-5, 0, 0);
            let tag = format!("{DEN}{x}/{y}/{z}/{}", self.direction);
            let pos = at
                .into_iter()
                .zip([0.5, 0., 0.5])
                .map(|(n, d)| Tag::Double((n as f64 + d).to_bits()))
                .collect();
            let Tag::Compound(nbt) = Tag::compound([
                ("id", Tag::String("civilization:brown_bear".into())),
                ("Pos", Tag::List(pos)),
                ("PersistenceRequired", Tag::Byte(1)),
                ("Tags", Tag::List(vec![Tag::String(tag.as_str().into())])),
                ("horizon:finalize", Tag::Byte(1)),
            ]) else {
                unreachable!()
            };
            c.entity(nbt);
        }
        Ok(())
    }
    fn add_additional_save_data(&self, nbt: &mut Compound) {
        for (k, v) in ["x", "y", "z"].into_iter().zip(self.center) {
            nbt.insert(k.into(), Tag::Int(v));
        }
        nbt.insert("inward".into(), Tag::Int(self.direction as i32));
        nbt.insert("shape".into(), Tag::Long(self.seed));
    }
}

#[derive(Clone, Copy)]
pub(super) struct Den {
    gate: [f64; 3],
    axis: [i32; 2],
}
impl Den {
    pub fn point(self, depth: f64) -> [f64; 3] {
        [
            self.gate[0] + depth * self.axis[0] as f64,
            self.gate[1],
            self.gate[2] + depth * self.axis[1] as f64,
        ]
    }
    pub fn escape(self, pos: [f64; 3]) -> Option<[f64; 3]> {
        let [dx, dz] = self.axis.map(f64::from);
        let x = pos[0] - self.gate[0];
        let z = pos[2] - self.gate[2];
        let depth = x * dx + z * dz;
        let side = z * dx - x * dz;
        (depth > -1. && depth <= 11. && side.abs() <= 5.5 && (pos[1] - self.gate[1]).abs() <= 3.)
            .then(|| self.point(-3.))
    }
}
pub(super) fn entrance(h: &dyn Host, a: EntityRef) -> Option<Den> {
    a.tags(h)?.iter().find_map(|s| {
        let mut v = s
            .strip_prefix(DEN)?
            .split('/')
            .map(|s| s.parse::<i32>().ok());
        let gate = [
            v.next()?? as f64 + 0.5,
            v.next()?? as f64,
            v.next()?? as f64 + 0.5,
        ];
        Some(Den {
            gate,
            axis: *AXES.get(v.next()?? as usize)?,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_a_dry_hillside_and_face_uphill() {
        assert_eq!(slope([70; 4], 63), None);
        assert_eq!(slope([74, 70, 70, 70], 63), None);
        assert_eq!(slope([89, 63, 63, 63], 63), None);
        for dir in 0..4 {
            let mut edges = [72; 4];
            edges[dir] += 5;
            assert_eq!(slope(edges, 63), Some(dir));
        }
    }

    #[test]
    fn arches_vary_but_leave_a_walkable_centre() {
        let seeds = [0, -1, 42, 0x4365b285, 0x6842db91, i64::MIN];
        for seed in seeds {
            for depth in -5..=3 {
                for side in -1..=1 {
                    assert!((2..=4).contains(&profile(seed, depth, side)));
                }
                assert_eq!(profile(seed, depth, 6), 0);
                assert_eq!(profile(seed, depth, -6), 0);
            }
        }
        assert_ne!(profile(0, 2, 2), profile(8, 2, 2));
    }

    #[test]
    fn a_den_bear_heads_for_the_mouth_only_until_outside() {
        for axis in AXES {
            let den = Den {
                gate: [-91.5, 120., 39.5],
                axis,
            };
            let inside = den.point(7.);
            assert_eq!(den.escape(inside), Some(den.point(-3.)));
            assert_eq!(den.escape(den.point(-2.)), None);
            assert_eq!(den.escape(den.point(18.)), None);
            assert_eq!(
                den.escape([inside[0] + 15., inside[1], inside[2] + 15.]),
                None
            );
            assert_eq!(den.escape([inside[0], inside[1] + 8., inside[2]]), None);
        }
    }
}
