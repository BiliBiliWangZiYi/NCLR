//! The Fossil Excavator: which tile to chisel next, from the shapes the fossils have.

/// The excavator's menu, nine tiles by six.
pub const MENU: &str = "Fossil Excavator";
const WIDE: usize = 9;
const HIGH: usize = 6;
pub const TILES: usize = WIDE * HIGH;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    Dirt,
    Fossil,
    Empty,
}
/// How a shape may lie.
#[derive(Clone, Copy, PartialEq)]
enum Turns {
    One,
    /// As it is and upside down, each in a mirror too.
    Half,
    Four,
    All,
}
type Shape = &'static [(i32, i32)];
const SHAPES: [(&str, Turns, Shape); 8] = [
    ("Tusk", Turns::All, &[(0, 2), (0, 3), (0, 4), (1, 1), (2, 0), (3, 1), (3, 3), (4, 2)]),
    ("Webbed", Turns::One, &[(0, 2), (1, 1), (2, 0), (3, 0), (3, 1), (3, 2), (3, 3), (4, 0), (5, 1), (6, 2)]),
    ("Club", Turns::Half, &[(0, 2), (0, 3), (1, 2), (1, 3), (2, 1), (3, 0), (4, 0), (5, 0), (6, 0), (6, 2), (7, 1)]),
    ("Spine", Turns::Four, &[(0, 2), (1, 1), (1, 2), (2, 0), (2, 1), (2, 2), (3, 0), (3, 1), (3, 2), (4, 1), (4, 2), (5, 2)]),
    ("Claw", Turns::All, &[(0, 3), (1, 2), (1, 4), (2, 1), (2, 3), (3, 1), (3, 2), (3, 4), (4, 0), (4, 1), (4, 2), (4, 3), (5, 1)]),
    ("Footprint", Turns::Four, &[(0, 2), (1, 1), (1, 2), (1, 3), (2, 1), (2, 2), (2, 3), (3, 0), (3, 2), (3, 4), (4, 0), (4, 2), (4, 4)]),
    ("Helix", Turns::All, &[(0, 0), (0, 1), (0, 2), (0, 4), (1, 0), (1, 2), (1, 4), (2, 0), (2, 4), (3, 0), (3, 1), (3, 2), (3, 3), (3, 4)]),
    ("Ugly", Turns::Four, &[(0, 1), (1, 0), (1, 1), (1, 2), (2, 0), (2, 1), (2, 2), (2, 3), (3, 0), (3, 1), (3, 2), (3, 3), (4, 0), (4, 1), (4, 2), (5, 1)]),
];
/// A fossil as it may lie: which, and the tiles it is under, a bit for each.
pub type Lying = (usize, u64);
/// Every way each fossil may lie.
pub fn places() -> Vec<Lying> {
    let mut all = Vec::new();
    for (which, (_, turns, shape)) in SHAPES.iter().enumerate() {
        let ways: &[(u8, bool)] = match turns {
            Turns::One => &[(0, false)],
            Turns::Half => &[(0, false), (2, false), (0, true), (2, true)],
            Turns::Four => &[(0, false), (1, false), (2, false), (3, false)],
            Turns::All => &[(0, false), (1, false), (2, false), (3, false), (0, true), (1, true), (2, true), (3, true)],
        };
        for &(turn, mirrored) in ways {
            let mut tiles: Vec<(i32, i32)> = shape.iter().map(|&(x, y)| if mirrored { (x, -y) } else { (x, y) }).collect();
            (0..turn).for_each(|_| tiles.iter_mut().for_each(|t| *t = (-t.1, t.0)));
            let (left, top) = (tiles.iter().map(|t| t.0).min().unwrap_or(0), tiles.iter().map(|t| t.1).min().unwrap_or(0));
            tiles.iter_mut().for_each(|t| *t = (t.0 - left, t.1 - top));
            let (wide, high) = (tiles.iter().map(|t| t.0).max().unwrap_or(0), tiles.iter().map(|t| t.1).max().unwrap_or(0));
            for (x, y) in (0..HIGH as i32 - high).flat_map(|y| (0..WIDE as i32 - wide).map(move |x| (x, y))) {
                let lies = (which, tiles.iter().fold(0, |bits, t| bits | 1 << ((t.1 + y) * WIDE as i32 + t.0 + x)));
                if !all.contains(&lies) {
                    all.push(lies);
                }
            }
        }
    }
    all
}
/// How much of the fossil shows, in percent: "Fossil Excavation Progress: 8.3%".
pub fn progress(line: &str) -> Option<f64> {
    line.trim().strip_prefix("Fossil Excavation Progress: ")?.strip_suffix('%')?.replace(',', ".").parse().ok()
}
/// The tile to chisel, how likely it holds a part of the fossil, and the fossils it can still be.
#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub tile: usize,
    pub chance: f64,
    pub left: Vec<&'static str>,
}
pub fn advise(all: &[Lying], tiles: &[Tile], progress: Option<f64>) -> Option<Advice> {
    let bits = |kind: Tile| tiles.iter().take(TILES).enumerate().filter(|t| *t.1 == kind).fold(0_u64, |bits, t| bits | 1 << t.0);
    let (hits, holes) = (bits(Tile::Fossil), bits(Tile::Empty));
    let found = f64::from(hits.count_ones());
    // What a part of it counts for tells how many it has.
    let size = |which: usize| {
        let whole = SHAPES[which].2.len() as f64;
        progress.filter(|p| found > 0.0 && *p > 0.0).is_none_or(|p| (100.0 * found / whole - p).abs() < 0.12 * found + 0.05)
    };
    let fits: Vec<_> = all.iter().filter(|(which, bits)| bits & hits == hits && bits & holes == 0 && size(*which)).collect();
    let count = |tile: usize| fits.iter().filter(|f| f.1 >> tile & 1 == 1).count();
    let open = tiles.iter().take(TILES).enumerate().filter(|t| *t.1 == Tile::Dirt).map(|t| (t.0, count(t.0))).filter(|t| t.1 > 0);
    let (tile, many) = open.max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?;
    let left = SHAPES.iter().enumerate().filter(|(n, _)| fits.iter().any(|f| f.0 == *n)).map(|s| s.1.0).collect();
    Some(Advice { tile, chance: many as f64 / fits.len() as f64, left })
}