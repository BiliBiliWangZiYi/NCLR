//! Locate starts from terrain noise, then check the actual decorated surface before writing.
use super::*;
use std::sync::Arc;
type Pos = [i32; 3];
const SURFACE: HeightmapType = HeightmapType::MotionBlockingNoLeaves;

#[derive(Clone, Copy, Debug)]
struct Wild {
    cat: BlockKey,
    stem: BlockKey,
    fungus: BlockKey,
    rot: BlockKey,
    mushroom: BlockKey,
    water: BlockKey,
    hosts: [BlockKey; 3],
}
pub(super) fn register(r: &mut dyn Registrar) {
    let wild = Wild {
        cat: r.block_key(CAT),
        stem: r.block_key(STEM),
        fungus: r.block_key(FUNGUS),
        rot: r.block_key(ROT),
        mushroom: r.block_key("civilization:wood_mushroom_cluster"),
        water: r.block_key("minecraft:water"),
        hosts: [
            "minecraft:birch_log",
            "minecraft:oak_log",
            "minecraft:dark_oak_log",
        ]
        .map(|s| r.block_key(s)),
    };
    r.register_structure_type("civilization:wild_tinder", wild);
    #[cfg(not(target_arch = "wasm32"))]
    r.register_feature_type("civilization:trunk_fungus", vec![], wild);
    crate::rubble::add_surface_features(
        r,
        "trunk_fungus",
        &[&[
            "minecraft:forest",
            "minecraft:birch_forest",
            "minecraft:old_growth_birch_forest",
            "minecraft:dark_forest",
            "minecraft:swamp",
        ]],
        "civilization:trunk_fungus",
    );
}

#[derive(Clone, Copy, Debug)]
enum Site {
    Shore,
    Wood,
    Fungus,
}
impl Site {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "cattail" => Some(Self::Shore),
            "fallen_deadwood" => Some(Self::Wood),
            "tinder_fungus" => Some(Self::Fungus),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Shore => "cattail",
            Self::Wood => "fallen_deadwood",
            Self::Fungus => "tinder_fungus",
        }
    }
}
#[derive(Debug)]
struct Patch {
    wild: Wild,
    site: Site,
    pos: Pos,
    seed: u32,
}

// The anchor is the first air cell above the water, never the dry bank.
// Sample across the chunk and refine only transects that cross the shoreline.
fn shore(c: &mut dyn GenerationContext, x: i32, z: i32) -> Option<Pos> {
    for (dx, dz) in [(1, 0), (0, 1)] {
        let mut last = None;
        for t in [-6, -3, 0, 3, 6] {
            let (a, b) = (x + dx * t, z + dz * t);
            let y = c.base_height(a, b, HeightmapType::WorldSurfaceWg);
            let wet = c.noise_column(a, b).get(y - 1) == NoiseBlock::Water;
            if let Some((prev, py)) = last
                && prev != wet
            {
                let (h, land, dir) = if wet { (y, t - 3, 1) } else { (py, t, -1) };
                for i in 1..=3 {
                    let u = land + i * dir;
                    let (a, b) = (x + dx * u, z + dz * u);
                    let col = c.noise_column(a, b);
                    if col.get(h - 1) != NoiseBlock::Water {
                        continue;
                    }
                    if col.get(h) == NoiseBlock::Air
                        && shallow_depth([col.get(h - 1), col.get(h - 2), col.get(h - 3)]).is_some()
                    {
                        return Some([a, h, b]);
                    }
                    break;
                }
            }
            last = Some((wet, y));
        }
    }
    None
}

fn shallow_depth(column: [NoiseBlock; 3]) -> Option<i32> {
    use NoiseBlock::{Solid, Water};
    match column {
        [Water, Solid, _] => Some(1),
        [Water, Water, Solid] => Some(2),
        _ => None,
    }
}
impl StructureType for Wild {
    fn find_generation_point(&self, c: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let config = c.config();
        let Tag::String(kind) = config.get("habitat")? else {
            return None;
        };
        let site = Site::parse(&kind.to_string_lossy())?;
        let (x, z) = (c.chunk().x * 16 + 8, c.chunk().z * 16 + 8);
        let pos = match site {
            Site::Shore => shore(c, x, z)?,
            _ => {
                let y = c.base_height(x, z, HeightmapType::WorldSurfaceWg);
                if !c.noise_column(x, z).get(y - 1).is_solid() {
                    return None;
                }
                [x, y, z]
            }
        };
        let [a, y, b] = pos;
        if !c.column_has_valid_biome(a, b, y - 2, y + 2) {
            return None;
        }
        Some(FoundStructure {
            position: pos,
            pieces: vec![Arc::new(Patch {
                wild: *self,
                site,
                pos,
                seed: c.random().next_long() as u32,
            })],
        })
    }
    fn load_piece(
        &self,
        _: &dyn BlockMetadata,
        t: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let err = || StructureError("invalid wild tinder patch".into());
        let int = |key: &str| match t.get(&key.into()) {
            Some(Tag::Int(n)) => Ok(*n),
            _ => Err(err()),
        };
        let Some(Tag::String(name)) = t.get(&"habitat".into()) else {
            return Err(err());
        };
        Ok(Arc::new(Patch {
            wild: *self,
            site: Site::parse(&name.to_string_lossy()).ok_or_else(err)?,
            pos: [int("x")?, int("y")?, int("z")?],
            seed: int("seed")? as u32,
        }))
    }
}

fn clear(c: &mut dyn PieceContext, p: Pos) -> bool {
    c.block(p).is_some_and(|s| c.is_air(s))
}
fn ground(c: &mut dyn PieceContext, [x, y, z]: Pos) -> bool {
    c.block([x, y - 1, z]).is_some_and(|s| {
        c.metadata()
            .name(s.block())
            .is_ok_and(|name| crate::rubble::GROUND_BLOCKS.contains(&name))
    })
}

const MAX_CATTAILS: usize = 60;

// Flood the largest connected shallows, starting near the shoreline anchor.
// Keep root heights separate so a change in water depth doesn't split the bed.
fn cattail_clump(mut sites: Vec<Pos>, [x, _, z]: Pos) -> Vec<Pos> {
    sites.sort_by_key(|[a, _, b]| (a - x).pow(2) + (b - z).pow(2));
    let mut remaining: std::collections::BTreeMap<_, _> =
        sites.iter().map(|&[a, h, b]| ([a, b], h)).collect();
    let mut best = Vec::new();
    for start @ [a, _, b] in sites {
        if remaining.remove(&[a, b]).is_none() {
            continue;
        }
        let mut bed = vec![start];
        let mut next = 0;
        while let Some(&[u, _, v]) = bed.get(next) {
            next += 1;
            for [dx, dz] in OFFSETS {
                let key = [u + dx, v + dz];
                if let Some(h) = remaining.remove(&key) {
                    bed.push([key[0], h, key[1]]);
                    if bed.len() == MAX_CATTAILS {
                        return bed;
                    }
                }
            }
        }
        if bed.len() >= 2 && bed.len() > best.len() {
            best = bed;
        }
    }
    best
}

impl Patch {
    fn reeds(&self, c: &mut dyn PieceContext) {
        let [_, y, _] = self.pos;
        let base = c.state_with(self.wild.cat, &[("stage", "base")]);
        let ripe = c.state_with(self.wild.cat, &[("stage", "ripe")]);
        let root = c.state_with(
            self.wild.stem,
            &[("stage", "root"), ("waterlogged", "true")],
        );
        let stem = c.state_with(
            self.wild.stem,
            &[("stage", "stem"), ("waterlogged", "true")],
        );
        let water = c.state(self.wild.water);
        let bounds = self.bounding_box();
        let mut sites = Vec::new();
        for a in bounds.min[0]..=bounds.max[0] {
            for b in bounds.min[2]..=bounds.max[2] {
                if c.block([a, y - 1, b]) != Some(water)
                    || !clear(c, [a, y, b])
                    || !clear(c, [a, y + 1, b])
                {
                    continue;
                }
                let depth = if c.block([a, y - 2, b]) == Some(water) {
                    2
                } else {
                    1
                };
                let foot = [a, y - depth, b];
                if ground(c, foot) {
                    sites.push(foot);
                }
            }
        }
        for foot @ [a, h, b] in cattail_clump(sites, self.pos) {
            c.set_block(foot, root);
            if h == y - 2 {
                c.set_block([a, y - 1, b], stem);
            }
            c.set_block([a, y, b], base);
            c.set_block([a, y + 1, b], ripe);
        }
    }
    fn stump(&self, c: &mut dyn PieceContext) {
        let [x, y, z] = self.pos;
        // Search outward within the chunk, leaving one cell for the cap.
        for radius in 0i32..=3 {
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    if dx.abs().max(dz.abs()) != radius {
                        continue;
                    }
                    let (a, b) = (x + dx, z + dz);
                    let Some(h) = c.height(SURFACE, a, b) else {
                        continue;
                    };
                    if (h - y).abs() > 3 || !ground(c, [a, h, b]) {
                        continue;
                    }
                    let layers = stump_layers([a, h, b], self.seed, |p| clear(c, p));
                    if layers.is_empty() {
                        continue;
                    }
                    let log = c.state_with(self.wild.rot, &[("axis", "y")]);
                    let crown = [a, h + layers.len() as i32, b];
                    for (trunk, cap, side) in layers {
                        c.set_block(trunk, log);
                        let fungus = c.state_with(self.wild.fungus, &[("facing", FACINGS[side])]);
                        c.set_block(cap, fungus);
                    }
                    if matches!(self.site, Site::Wood) && self.seed & 8 == 0 && clear(c, crown) {
                        let cluster = c.state_with(self.wild.mushroom, &[]);
                        c.set_block(crown, cluster);
                    }
                    return;
                }
            }
        }
    }
}

// One shelf per layer. Prefer a different side above, but allow a narrow gap.
fn stump_layers(
    [x, y, z]: Pos,
    seed: u32,
    mut free: impl FnMut(Pos) -> bool,
) -> Vec<(Pos, Pos, usize)> {
    let mut layers = Vec::with_capacity(2);
    let mut start = (seed as usize >> 1) % 4;
    for level in 0..=(seed & 1) as i32 {
        let trunk = [x, y + level, z];
        if !free(trunk) {
            break;
        }
        let Some((cap, side)) = (0..4).find_map(|i| {
            let side = (start + i) % 4;
            let [dx, dz] = OFFSETS[side];
            let cap = [x + dx, y + level, z + dz];
            free(cap).then_some((cap, side))
        }) else {
            break;
        };
        layers.push((trunk, cap, side));
        start = (side + 1) % 4;
    }
    layers
}
impl StructurePiece for Patch {
    fn bounding_box(&self) -> BoundingBox {
        let [x, y, z] = self.pos;
        if matches!(self.site, Site::Shore) {
            // Keep the entire bed in one generation pass for a single size limit.
            let (a, b) = (x.div_euclid(16) * 16, z.div_euclid(16) * 16);
            return BoundingBox::new([a, y - 2, b], [a + 15, y + 1, b + 15]);
        }
        BoundingBox::new([x - 4, y - 3, z - 4], [x + 4, y + 4, z + 4])
    }
    fn post_process(&self, c: &mut dyn PieceContext) -> Result<(), StructureError> {
        match self.site {
            Site::Shore => self.reeds(c),
            _ => self.stump(c),
        }
        Ok(())
    }
    fn add_additional_save_data(&self, t: &mut Compound) {
        let [x, y, z] = self.pos;
        if let Tag::Compound(entries) = Tag::compound([
            ("habitat", Tag::String(self.site.name().into())),
            ("x", Tag::Int(x)),
            ("y", Tag::Int(y)),
            ("z", Tag::Int(z)),
            ("seed", Tag::Int(self.seed as i32)),
        ]) {
            t.extend(entries)
        }
    }
}

impl FeatureType for Wild {
    fn place(&self, c: &mut dyn FeatureContext, [x, _, z]: Pos) -> Result<bool, FeatureError> {
        // Decoration follows trees. Only attach to a standing run of at least four logs.
        for _ in 0..24 {
            let a = x + c.random().next_int_bound(13) - 6;
            let b = z + c.random().next_int_bound(13) - 6;
            let Some(top) = c.height(SURFACE, a, b) else {
                continue;
            };
            let Some(s) = c.block([a, top - 1, b]) else {
                continue;
            };
            if !self.hosts.contains(&s.block())
                || !(2..=4).all(|i| c.block([a, top - i, b]) == Some(s))
            {
                continue;
            }
            // Find the shaded lower trunk below the crown, away from leaves.
            let mut bottom = top - 4;
            while bottom > top - 14 && c.block([a, bottom - 1, b]) == Some(s) {
                bottom -= 1;
            }
            let start = c.random().next_int_bound(4) as usize;
            for i in 0..4 {
                let j = (start + i) % 4;
                let [dx, dz] = OFFSETS[j];
                let p = [a + dx, bottom + 1, b + dz];
                if c.ensure_can_write(p) && c.block(p).is_some_and(|st| c.is_air(st)) {
                    let cap = c.state_with(self.fungus, &[("facing", FACINGS[j])]);
                    return Ok(c.set_block(p, cap, BlockUpdateFlags::CLIENTS));
                }
            }
        }
        Ok(false)
    }
}

#[test]
fn cattails_require_one_or_two_water_cells_over_solid_ground() {
    use NoiseBlock::*;
    assert_eq!(shallow_depth([Water, Solid, Water]), Some(1));
    assert_eq!(shallow_depth([Water, Water, Solid]), Some(2));
    for col in [
        [Water, Water, Water],
        [Solid, Solid, Solid],
        [Water, Air, Solid],
        [Water, Lava, Solid],
        [Air, Water, Solid],
    ] {
        assert_eq!(shallow_depth(col), None);
    }
}

#[test]
fn cattail_beds_fill_the_largest_connected_shallows() {
    let mut sites = vec![[0, 62, 0], [1, 62, 0], [2, 62, 1]];
    let bank: Vec<_> = (0..16).map(|x| [x, 62 - x % 2, 4]).collect();
    sites.extend_from_slice(&bank);
    assert_eq!(cattail_clump(sites, [0, 63, 0]), bank);
    assert!(cattail_clump(vec![[0, 62, 0], [1, 61, 1]], [0, 63, 0]).is_empty());
}

#[test]
fn cattail_beds_stop_at_sixty_connected_columns() {
    let sites = (0..16)
        .flat_map(|x| (0..16).map(move |z| [x, 62, z]))
        .collect();
    let bed = cattail_clump(sites, [8, 63, 8]);
    assert_eq!(bed.len(), 60);
    assert_eq!(bed[0], [8, 62, 8]);
    for (i, &[x, y, z]) in bed.iter().enumerate().skip(1) {
        assert!(!bed[..i].contains(&[x, y, z]));
        assert!(
            bed[..i]
                .iter()
                .any(|[a, _, b]| (a - x).abs() + (b - z).abs() == 1)
        );
    }
}

#[test]
fn stumps_have_one_outward_cap_per_layer() {
    for seed in 0..8 {
        let layers = stump_layers([3, 60, 7], seed, |_| true);
        assert_eq!(layers.len(), 1 + seed as usize % 2);
        for (i, &(trunk, cap, side)) in layers.iter().enumerate() {
            let [dx, dz] = OFFSETS[side];
            assert_eq!(trunk, [3, 60 + i as i32, 7]);
            assert_eq!(cap, [3 + dx, trunk[1], 7 + dz]);
            if i > 0 {
                assert_ne!(side, layers[0].2);
            }
        }
    }
}

#[test]
fn stumps_avoid_obstructions() {
    let base = [0, 60, 0];
    assert!(stump_layers(base, 1, |p| p == base).is_empty());
    assert!(stump_layers(base, 1, |p| p != base).is_empty());
    let short = stump_layers(base, 1, |p| p != [0, 61, 0] && p != [0, 60, -1]);
    assert_eq!(short, [(base, [1, 60, 0], 1)]);
    assert_eq!(
        stump_layers(base, 1, |p| p[1] == 60 || p == [0, 61, 0]).len(),
        1
    );
}
