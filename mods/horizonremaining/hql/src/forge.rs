//! The Golemforge's Rock Petting Zoo: its rocks are clicked in one order for a Resonating Blueprint
//! Scrap. The order is that of the wiki's page of the scrap.

type Block = [i32; 3];
type Point = [f64; 3];

/// The rocks, in the order they are clicked: three of them twice. In the game they are one block
/// further north than the wiki says, measured on a picture of the zoo.
pub const ROCKS: [Block; 10] = [
    [20, 66, -278], [23, 67, -279], [22, 66, -281], [24, 67, -282], [23, 67, -279],
    [24, 67, -282], [19, 67, -283], [20, 66, -276], [19, 66, -280], [19, 67, -283],
];
/// The middle of the zoo, and how far from it one is still there.
const ZOO: Point = [21.5, 67.0, -279.5];
const NEAR: f64 = 14.0;
/// How far a rock is clicked from, and how far beside its middle.
const REACH: f64 = 6.5;
const BESIDE: f64 = 0.75;

fn away(a: Point, b: Point) -> f64 {
    (0..3).map(|n| (a[n] - b[n]).powi(2)).sum::<f64>().sqrt()
}
/// The rock looked at along `look`, of length one.
pub fn aimed(eye: Point, look: Point) -> Option<Block> {
    let beside = |at: &Block| {
        let to: Point = std::array::from_fn(|n| f64::from(at[n]) + if n == 1 { 0.35 } else { 0.5 } - eye[n]);
        let along: f64 = (0..3).map(|n| to[n] * look[n]).sum();
        let off = away(to, look.map(|n| n * along));
        (along > 0.0 && along < REACH && off < BESIDE).then_some((off, *at))
    };
    ROCKS.iter().filter_map(beside).min_by(|a, b| a.0.total_cmp(&b.0)).map(|r| r.1)
}

#[derive(Default)]
pub struct Rocks {
    here: bool,
    step: usize,
    last: Option<Block>,
}
impl Rocks {
    /// Follows the player: who comes back starts again.
    pub fn follow(&mut self, feet: Point) {
        let here = away(feet, ZOO) < NEAR;
        if here != self.here {
            *self = Self { here, ..Self::default() };
        }
    }
    /// A rock was clicked. No rock comes twice in a row: the same again is the same click.
    pub fn click(&mut self, rock: Block) {
        if !self.here || self.step >= ROCKS.len() || self.last == Some(rock) {
            return;
        }
        // From the first again after a wrong one: the whole order is right wherever it starts.
        self.step = if ROCKS[self.step] == rock { self.step + 1 } else { usize::from(ROCKS[0] == rock) };
        self.last = Some(rock);
    }
    /// The rocks left to click, the next one first, each with its number.
    pub fn left(&self) -> impl Iterator<Item = (usize, Block)> + '_ {
        ROCKS.into_iter().enumerate().skip(if self.here { self.step } else { ROCKS.len() }).map(|(n, at)| (n + 1, at))
    }
}

/// Where Spot, the cat that sleeps, lies one place after the other: clicked in all ten it gives a
/// Feline Blueprint Scrap. The places and their order are those of the wiki's page of the cat.
pub const CATS: [Point; 10] = [
    [14.5, 90.0, -282.5], [14.5, 83.0, -253.5], [-21.5, 80.0, -271.5], [-7.5, 92.0, -241.5], [0.5, 74.0, -265.5],
    [17.5, 66.0, -280.5], [7.5, 71.0, -299.5], [-53.5, 80.0, -264.5], [-56.5, 124.0, -341.5], [46.5, 99.0, -312.5],
];
/// How far from its place it may lie, how near the player sees that it isn't there, and for how long.
const LIES: f64 = 3.0;
const LOOKS: f64 = 10.0;
const GONE: u64 = 2500;

/// The search for the cat: which place is next, `CATS.len()` once all are done.
#[derive(Default)]
pub struct Cats {
    pub file: String,
    step: usize,
    seen: Option<Point>,
    missed: Option<u64>,
}
impl Cats {
    pub fn read(file: String, text: &str) -> Self {
        Self { file, step: text.trim().parse().unwrap_or(0).min(CATS.len()), ..Self::default() }
    }
    pub fn text(&self) -> String {
        self.step.to_string()
    }
    /// All are found, or none.
    pub fn all(&mut self, found: bool) {
        (self.step, self.seen, self.missed) = (if found { CATS.len() } else { 0 }, None, None);
    }
    /// Follows the player among the `cats` near: true when the next place is another one.
    pub fn follow(&mut self, feet: Point, cats: &[Point], now: u64) -> bool {
        let before = self.step;
        let found = cats.iter().find_map(|cat| CATS.iter().position(|at| away(*at, *cat) < LIES).map(|n| (n, *cat)));
        self.seen = found.map(|f| f.1);
        if let Some((n, _)) = found {
            (self.step, self.missed) = (n, None);
        } else if CATS.get(self.step).is_some_and(|at| away(*at, feet) < LOOKS) {
            // Right there and no cat: it was clicked enough, or lies further on.
            if now.saturating_sub(*self.missed.get_or_insert(now)) >= GONE {
                self.step += 1;
                self.missed = None;
            }
        } else {
            self.missed = None;
        }
        self.step != before
    }
    /// The number of the next place and the block there: the cat's own once it is seen.
    pub fn next(&self) -> Option<(usize, Block)> {
        let at = CATS.get(self.step)?;
        Some((self.step + 1, self.seen.unwrap_or(*at).map(|n| n.floor() as i32)))
    }
}
/// `/hql cats reset` starts again, `/hql cats all` has them all found.
pub fn order(command: &str) -> Option<bool> {
    let command = command.trim().trim_start_matches('/').to_lowercase();
    match command.split_whitespace().collect::<Vec<_>>()[..] {
        ["hql", "cats", "reset"] => Some(false),
        ["hql", "cats", "all"] => Some(true),
        _ => None,
    }
}
