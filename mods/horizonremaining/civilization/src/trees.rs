//! Infer a tree from a bounded snapshot before changing any of its neighbours.
pub(crate) mod chop;
pub(crate) mod fall;
pub(crate) mod growth;
pub(crate) mod placed;
use mod_api::*;
use std::collections::{HashMap, HashSet, VecDeque};

use std::sync::Mutex;

type Pos = [i32; 3];
const MAX_LOGS: usize = 256;
const MAX_LEAVES: usize = 1536;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Log,
    OtherLog,
    Leaf(u8),
    Ground,
    Other,
    Unknown,
}
use Cell::*;

fn can_fell(tool: &str) -> bool {
    tool.ends_with("_axe") && !(tool.starts_with("civilization:") && tool.ends_with("_crude_axe"))
}

fn species(id: &str) -> Option<&str> {
    let name = id.strip_prefix("minecraft:")?;
    name.strip_prefix("stripped_")
        .unwrap_or(name)
        .strip_suffix("_log")
}

fn snapshot<'a>(h: &'a mut dyn Host, l: LevelRef, tree: &'a str) -> impl FnMut(Pos) -> Cell + 'a {
    let mut positions = HashMap::new();
    let mut placed = placed::Index::default();
    let mut kinds = HashMap::new();
    move |pos| {
        *positions.entry(pos).or_insert_with(|| {
            let Some(s) = l.block_state(h, pos) else {
                return Unknown;
            };
            let cell = *kinds.entry(s).or_insert_with(|| {
                let id = s.block().id(h);
                if species(&id) == Some(tree) {
                    return Log;
                }
                if h.block_in_tag(s.block(), "minecraft:logs") == Some(true) {
                    return OtherLog;
                }
                if h.block_in_tag(s.block(), "minecraft:leaves") == Some(true) {
                    let states = h.block_states();
                    if s.property(&states, "persistent").ok().flatten() == Some("false") {
                        let distance = s
                            .property(&states, "distance")
                            .ok()
                            .flatten()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(7);
                        return Leaf(distance);
                    }
                }
                if h.block_in_tag(s.block(), "minecraft:dirt") == Some(true)
                    || matches!(
                        id.as_str(),
                        "minecraft:grass_block"
                            | "minecraft:podzol"
                            | "minecraft:mycelium"
                            | "minecraft:moss_block"
                            | "minecraft:pale_moss_block"
                            | "minecraft:mangrove_roots"
                            | "minecraft:muddy_mangrove_roots"
                            | "minecraft:mud"
                            | "minecraft:farmland"
                    )
                {
                    Ground
                } else {
                    Other
                }
            });
            if cell == Log && placed.contains(h, pos) {
                OtherLog
            } else {
                cell
            }
        })
    }
}

fn faces([x, y, z]: Pos) -> [Pos; 6] {
    [
        [x + 1, y, z],
        [x - 1, y, z],
        [x, y + 1, z],
        [x, y - 1, z],
        [x, y, z + 1],
        [x, y, z - 1],
    ]
}
fn neighbours([x, y, z]: Pos) -> impl Iterator<Item = Pos> {
    (x - 1..=x + 1).flat_map(move |a| {
        (y - 1..=y + 1).flat_map(move |b| (z - 1..=z + 1).map(move |c| [a, b, c]))
    })
}

struct Stand {
    logs: HashSet<Pos>,
    roots: Vec<Pos>,
    crown: bool,
}

fn scan(start: Pos, read: &mut impl FnMut(Pos) -> Cell) -> Option<Stand> {
    // The originating log is already gone in player_destroyed_block.
    let mut logs = HashSet::from([start]);
    let mut roots = vec![];
    let mut crown = false;
    let mut queue = VecDeque::from([start]);
    while let Some(p @ [x, y, z]) = queue.pop_front() {
        if read([x, y - 1, z]) == Ground {
            roots.push(p);
        }
        for q in neighbours(p) {
            match read(q) {
                Log if logs.insert(q) => {
                    if logs.len() > MAX_LOGS {
                        return None;
                    }
                    queue.push_back(q);
                }
                Leaf(1) if faces(p).contains(&q) => crown = true,
                Unknown => return None,
                _ => {}
            }
        }
    }
    // A previous single-block break can leave a floating trunk. There
    // is no competing owner for a single straight column with a crown.
    if crown && roots.is_empty() && logs.iter().all(|p| p[0] == start[0] && p[2] == start[2]) {
        roots.push(*logs.iter().min_by_key(|p| p[1])?);
    }
    Some(Stand { logs, roots, crown })
}

pub fn standing(h: &mut dyn Host, l: LevelRef, pos: Pos, state: BlockState) -> bool {
    let id = state.block().id(h);
    let Some(tree) = species(&id) else {
        return false;
    };
    let mut read = snapshot(h, l, tree);
    if read(pos) != Log {
        return false;
    }
    // Don't split a potentially living tree across an unloaded chunk boundary.
    scan(pos, &mut read).is_none_or(|s| s.standing())
}

impl Stand {
    // Removing the leaves should not turn a full trunk into loose firewood.
    // The snapshot already excludes player-placed logs.
    fn standing(&self) -> bool {
        self.crown
            || self.roots.iter().any(|&[x, y, z]| {
                self.logs.contains(&[x, y + 1, z]) && self.logs.contains(&[x, y + 2, z])
            })
    }

    // The four columns of a large trunk share one root. Otherwise every grounded
    // column is a competing trunk, even when two crowns touch diagonally.
    fn base(&self, p: Pos) -> Pos {
        let [x, y, z] = p;
        for a in x - 1..=x {
            for b in z - 1..=z {
                if (a..=a + 1).all(|i| {
                    (b..=b + 1).all(|j| {
                        self.roots.contains(&[i, y, j]) && self.logs.contains(&[i, y + 1, j])
                    })
                }) {
                    return [a, y, b];
                }
            }
        }
        p
    }

    fn above(&self, cut: Pos) -> HashSet<Pos> {
        // Multi-source flood from the vertical spines. Equal distances are
        // ambiguous and do not belong to either tree.
        let mut owners = HashMap::new();
        let mut queue = VecDeque::new();
        for &root in &self.roots {
            let mut p = root;
            let base = self.base(root);
            while self.logs.contains(&p) {
                owners.insert(p, (0, Some(base)));
                queue.push_back(p);
                p[1] += 1;
            }
        }
        while let Some(p) = queue.pop_front() {
            let (d, owner) = owners[&p];
            for q in neighbours(p).filter(|q| self.logs.contains(q)) {
                if let Some((dist, other)) = owners.get_mut(&q) {
                    if *dist == d + 1 && *other != owner {
                        *other = None;
                    }
                } else {
                    owners.insert(q, (d + 1, owner));
                    queue.push_back(q);
                }
            }
        }
        let Some(&(_, Some(base))) = owners.get(&cut) else {
            return HashSet::new();
        };
        let mut result = HashSet::from([cut]);
        queue.push_back(cut);
        while let Some(p) = queue.pop_front() {
            for q in neighbours(p) {
                if q[1] >= cut[1]
                    && owners.get(&q).is_some_and(|&(_, o)| o == Some(base))
                    && result.insert(q)
                {
                    queue.push_back(q);
                }
            }
        }
        result
    }
}

// Before the scheduled updates, a shortest path to a removed log runs
// through distances 1, 2, ..., 6. This only identifies candidates. A longer
// path to a surviving log may still support a candidate after the cut.
fn canopy(logs: &HashSet<Pos>, read: &mut impl FnMut(Pos) -> Cell) -> Option<Vec<Pos>> {
    let mut frontier = logs.clone();
    let mut leaves = vec![];
    for d in 1..=6 {
        let mut next = HashSet::new();
        for p in frontier {
            for q in faces(p) {
                if read(q) == Leaf(d) {
                    next.insert(q);
                    if leaves.len() + next.len() > MAX_LEAVES {
                        return None;
                    }
                }
            }
        }
        leaves.extend(&next);
        frontier = next;
    }
    Some(leaves)
}

// Allow six layers of scheduled neighbour updates plus the cut tick and
// one tick of margin. Never force-load a chunk or simulate a random tick.
const SETTLE_TICKS: u8 = 8;
struct Pending {
    cut: Pos,
    tree: fall::Tree,
    player: u128,
    level: LevelRef,
    dimension: LevelDimension,
    ticks: u8,
    leaves: HashMap<Pos, BlockKey>,
}
static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

pub fn reset() {
    placed::reset();
    growth::reset();
    PENDING.lock().unwrap().clear();
}

fn unsupported(distance: Option<&str>, persistent: Option<&str>) -> bool {
    distance == Some("7") && persistent == Some("false")
}

// Natural decay can win the race with our delayed pass. Apply the same
// drop rule in that event, without spawning a second set of drops.
pub fn early_decay(level: &dyn LevelHost, e: &BlockDropsEvent<'_>) -> bool {
    if e.breaker_entity.is_some()
        || e.breaker.is_some()
        || e.tool.is_some()
        || !unsupported(
            level.state_property(e.state, "distance"),
            level.state_property(e.state, "persistent"),
        )
    {
        return false;
    }
    let pos = [e.pos.x, e.pos.y, e.pos.z];
    PENDING
        .lock()
        .unwrap()
        .iter()
        .any(|job| job.dimension == e.dimension && job.leaves.get(&pos) == Some(&e.state.block()))
}

pub fn hold_drops(level: &dyn LevelHost, e: &mut BlockDropsEvent<'_>) {
    let pos = [e.pos.x, e.pos.y, e.pos.z];
    let leaf = early_decay(level, e);
    if !leaf && e.breaker.is_none() {
        return;
    }
    let mut list = PENDING.lock().unwrap();
    if let Some(job) = list.iter_mut().find(|job| {
        job.dimension == e.dimension
            && if leaf {
                job.leaves.get(&pos) == Some(&e.state.block())
            } else {
                job.cut == pos && job.ticks == SETTLE_TICKS && Some(job.player) == e.breaker
            }
    }) {
        job.tree.collect(pos, e.drops.drain(..).map(|d| d.stack));
    }
}
pub fn flush(h: &mut dyn ServerHost) {
    let pending = std::mem::take(&mut *PENDING.lock().unwrap());
    for job in pending {
        job.tree.release(h);
    }
    fall::tick(h, true);
}
pub fn tick(h: &mut dyn ServerHost) {
    fall::tick(h, false);
    // Drop the lock before invoking the host: destruction re-enters block_drops.
    let ready: Vec<_> = PENDING
        .lock()
        .unwrap()
        .extract_if(.., |job| {
            job.ticks -= 1;
            job.ticks == 0
        })
        .collect();
    for mut job in ready {
        let l = job.level;
        let p = h
            .player(job.player)
            .filter(|p| p.level(h) == Some(l) && p.is_spectator(h) == Some(false));
        if let Some(p) = p {
            for (pos, original) in job.leaves {
                let Some(s) = l.block_state(h, pos) else {
                    continue;
                };
                if s.block() != original {
                    continue;
                }
                let states = h.block_states();
                if !unsupported(
                    s.property(&states, "distance").ok().flatten(),
                    s.property(&states, "persistent").ok().flatten(),
                ) {
                    continue;
                }
                // Roll the actual loot table but avoid emitting a burst of
                // break particles and a sound at every leaf in the old crown.
                if p.may_interact(h, pos) == Some(true)
                    && true
                    && l.block_state(h, pos) == Some(s)
                    && let Ok(Some(mut loot)) = l.block_drops(h, pos, None, Some(p.entity()))
                    && l.remove_block(h, pos, false)
                {
                    crate::tools::apply_canopy_drops(pos, &mut loot);
                    job.tree.add(h, pos, s, loot);
                }
            }
        }
        job.tree.begin(h);
    }
}

pub fn fell(h: &mut dyn ServerHost, e: &PlayerDestroyedBlockEvent) -> Option<()> {
    let id = e.state.block().id(h);
    let tree = species(&id)?;
    let p = h.players().acting_player()?;
    if p.is_creative(h)? || p.is_spectator(h)? {
        return None;
    }
    let axe = LivingRef::new(p.entity()).hand_item(h, Hand::Main)?;
    if !can_fell(&axe.item().id(h)) {
        return None;
    }
    let l = p.level(h)?;
    if placed::Index::default().contains(h, e.pos) {
        return None;
    }
    let (mut logs, leaves) = {
        let mut read = snapshot(h, l, tree);
        let stand = scan(e.pos, &mut read)?;
        if !stand.crown {
            return None;
        }
        let mut logs = stand.above(e.pos);
        let leaves = canopy(&logs, &mut read)?;
        if leaves.is_empty() {
            return None;
        }
        logs.remove(&e.pos);
        (logs.into_iter().collect::<Vec<_>>(), leaves)
    };
    let height = logs
        .iter()
        .map(|pos| pos[1] - e.pos[1] + 1)
        .max()
        .unwrap_or(1);
    let mut job = Pending {
        cut: e.pos,
        tree: fall::Tree::new(
            l,
            e.pos,
            p.entity().position(h)?,
            height,
            l.game_time(h)? + i64::from(SETTLE_TICKS),
        ),
        player: p.uuid(),
        level: l,
        dimension: LevelDimension::of_level(LevelKey::try_from(p.dimension(h)?.to_string()).ok()?),
        ticks: SETTLE_TICKS,
        leaves: leaves
            .into_iter()
            .map(|pos| Some((pos, l.block_state(h, pos)?.block())))
            .collect::<Option<_>>()?,
    };
    logs.sort_unstable_by_key(|pos| std::cmp::Reverse(pos[1]));
    for &pos in &logs {
        if !p.may_interact(h, pos)? || chop::check_log(p.uuid(), pos, || false)
        {
            return None;
        }
    }
    // Level destruction runs loot and block_drops without recursively
    // invoking player_destroyed_block or charging durability per leaf.
    job.tree.add(h, e.pos, e.state, vec![]);
    for pos in logs {
        let Some(s) = l.block_state(h, pos) else {
            break;
        };
        if species(&s.block().id(h)) != Some(tree) {
            break;
        }
        let Ok(Some(loot)) =
            l.destroy_block_with_entity(h, pos, true, Some(p.entity()), Some(&axe), true)
        else {
            break;
        };
        job.tree.add(h, pos, s, loot);
    }
    job.tree.show(h);
    PENDING.lock().unwrap().push(job);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knapped_axes_do_not_fell_adult_trees() {
        for material in ["flint", "basalt", "obsidian"] {
            assert!(!can_fell(&format!("civilization:{material}_crude_axe")));
        }
        assert!(!can_fell("civilization:flint_knife"));
        assert!(can_fell("minecraft:stone_axe"));
        assert!(can_fell("minecraft:iron_axe"));
    }

    fn world(blocks: HashMap<Pos, Cell>) -> impl FnMut(Pos) -> Cell {
        move |p| {
            blocks
                .get(&p)
                .copied()
                .unwrap_or(if p[1] < 0 { Ground } else { Other })
        }
    }

    #[test]
    fn isolated_crowned_column_can_fall_after_a_missing_cut() {
        let cut = [0, 3, 0];
        let mut blocks = HashMap::from([([0, 4, 0], Log), ([0, 5, 0], Leaf(1))]);
        let s = scan(cut, &mut world(blocks.clone())).unwrap();
        assert_eq!(s.above(cut), HashSet::from([cut, [0, 4, 0]]));
        blocks.insert([1, 4, 0], Log);
        assert!(scan(cut, &mut world(blocks)).unwrap().above(cut).is_empty());
    }
    #[test]
    fn middle_cut_keeps_stump_and_reaches_diagonal_branch() {
        let cut = [0, 2, 0];
        let mut blocks: HashMap<_, _> = (0..5).map(|y| ([0, y, 0], Log)).collect();
        blocks.remove(&cut);
        blocks.insert([1, 5, 0], Log);
        blocks.insert([1, 6, 0], Leaf(1));
        blocks.insert([1, 7, 0], Leaf(2));
        blocks.insert([1, 1, 0], Leaf(1));
        let mut read = world(blocks);
        let s = scan(cut, &mut read).unwrap();
        assert!(s.crown);
        let logs = s.above(cut);
        assert_eq!(logs, HashSet::from([cut, [0, 3, 0], [0, 4, 0], [1, 5, 0]]));
        assert_eq!(canopy(&logs, &mut read).unwrap(), [[1, 6, 0], [1, 7, 0]]);
    }

    #[test]
    fn two_by_two_trunk_shares_one_root() {
        let mut blocks = HashMap::new();
        for x in 0..2 {
            for z in 0..2 {
                for y in 0..5 {
                    blocks.insert([x, y, z], Log);
                }
            }
        }
        let cut = [1, 1, 1];
        blocks.remove(&cut);
        let s = scan(cut, &mut world(blocks)).unwrap();
        assert_eq!(s.above(cut).len(), 16);
    }

    #[test]
    fn touching_trunks_and_shared_leaves_stay_separate() {
        let mut blocks = HashMap::new();
        for x in [0, 4] {
            for y in 0..5 {
                blocks.insert([x, y, 0], Log);
            }
        }
        for x in 1..4 {
            blocks.insert([x, 4, 0], Log);
        }
        blocks.insert([1, 2, 0], Leaf(1));
        blocks.insert([2, 2, 0], Leaf(2));
        blocks.insert([3, 2, 0], Leaf(1));
        let cut = [0, 0, 0];
        blocks.remove(&cut);
        let mut read = world(blocks);
        let s = scan(cut, &mut read).unwrap();
        let logs = s.above(cut);
        assert_eq!(logs.len(), 6);
        assert!(logs.contains(&[1, 4, 0]));
        assert!(!logs.contains(&[2, 4, 0]));
        let candidates = canopy(&logs, &mut read).unwrap();
        assert_eq!(candidates, [[1, 2, 0], [2, 2, 0]]);
        // After the cut, the other trunk is three steps from the near leaf
        // and two from the shared one. Both survive.
        assert!(!unsupported(Some("3"), Some("false")));
        assert!(!unsupported(Some("2"), Some("false")));
    }

    #[test]
    fn only_previously_supported_natural_leaves_can_be_collected() {
        let logs = HashSet::from([[0, 0, 0]]);
        let mut blocks = HashMap::new();
        for x in 1..=7 {
            blocks.insert([x, 0, 0], Leaf(x as u8));
        }
        // Unconnected diagonal and pre-existing decay are outside the wave.
        blocks.insert([-1, 1, 0], Leaf(1));
        blocks.insert([0, 0, 1], Leaf(7));
        let candidates = canopy(&logs, &mut world(blocks)).unwrap();
        assert_eq!(candidates, (1..=6).map(|x| [x, 0, 0]).collect::<Vec<_>>());
        assert!(unsupported(Some("7"), Some("false")));
        assert!(!unsupported(Some("7"), Some("true")));
        assert!(!unsupported(Some("7"), None));
        assert!(!unsupported(None, Some("false")));
        assert!(!unsupported(Some("6"), Some("false")));
    }

    #[test]
    fn longer_path_to_another_tree_preserves_part_of_the_old_crown() {
        // Logs at x=0 and x=10. Removing x=0 leaves x=4..9 in range.
        let logs = HashSet::from([[0, 0, 0]]);
        let before = (1..10)
            .map(|x| ([x, 0, 0], Leaf(x.min(10 - x) as u8)))
            .collect();
        let candidates = canopy(&logs, &mut world(before)).unwrap();
        assert_eq!(candidates.len(), 5);
        let lost: Vec<_> = candidates
            .into_iter()
            .filter(|[x, _, _]| {
                let settled = (10 - x).min(7).to_string();
                unsupported(Some(&settled), Some("false"))
            })
            .collect();
        assert_eq!(lost, [[1, 0, 0], [2, 0, 0], [3, 0, 0]]);
    }

    #[test]
    fn stripped_crown_still_leaves_a_standing_trunk_but_a_fallen_log_is_loose() {
        let trunk = (0..5).map(|y| ([0, y, 0], Log)).collect();
        assert!(scan([0, 2, 0], &mut world(trunk)).unwrap().standing());
        let fallen = (0..5).map(|x| ([x, 0, 0], Log)).collect();
        assert!(!scan([2, 0, 0], &mut world(fallen)).unwrap().standing());
        let stump = HashMap::from([([0, 0, 0], Log), ([0, 1, 0], Log)]);
        assert!(!scan([0, 0, 0], &mut world(stump)).unwrap().standing());
    }

    #[test]
    fn loose_log_and_unreadable_or_oversized_trees() {
        assert!(!scan([0; 3], &mut world(HashMap::new())).unwrap().crown);
        assert!(scan([0; 3], &mut |_| Unknown).is_none());
        assert!(scan([0; 3], &mut |_| Log).is_none());
        assert_eq!(
            species("minecraft:stripped_birch_log"),
            species("minecraft:birch_log")
        );
        assert_ne!(
            species("minecraft:dark_oak_log"),
            species("minecraft:oak_log")
        );
    }
}
