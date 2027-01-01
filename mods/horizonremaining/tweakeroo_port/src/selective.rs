//! `RenderTweaks`' selective blocks: the two lists with what pistons did to them, and which positions
//! are hidden. The Java puts air into the client's level; here the game asks (`src/mixin/selective.rs`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};

use crate::flags;
use crate::options::tw;

type Pos = [i32; 3];
const SIDES: [Pos; 6] = [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
fn add(p: Pos, d: Pos) -> Pos {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

/// `ListMapEntry`, with its place in the saved text.
#[derive(Clone)]
struct Entry {
    original: Pos,
    preserve: bool,
    n: u64,
}
#[derive(Default)]
pub struct List(HashMap<Pos, Entry>, u64);
impl List {
    /// `putMapFromString`.
    fn parse(text: &str) -> Self {
        let mut l = Self::default();
        for part in text.split('|') {
            let mut n = part.split(',').map(|v| v.parse::<i32>().ok());
            if let (Some(Some(x)), Some(Some(y)), Some(Some(z))) = (n.next(), n.next(), n.next()) {
                l.put([x, y, z], true);
            }
        }
        l
    }
    fn put(&mut self, pos: Pos, preserve: bool) {
        self.1 += 1;
        self.0.insert(pos, Entry { original: pos, preserve, n: self.1 });
    }
    /// `getStringFromMap`.
    fn text(&self) -> String {
        let mut l: Vec<_> = self.0.values().collect();
        l.sort_by_key(|e| e.n);
        l.iter().map(|e| format!("{},{},{}", e.original[0], e.original[1], e.original[2])).collect::<Vec<_>>().join("|")
    }
    pub fn positions(&self) -> impl Iterator<Item = Pos> {
        self.0.keys().copied()
    }
    /// One list's half of `onPistonEvent`: `heads` are the positions of extending pistons, `moved`
    /// where the blocks came from.
    fn piston(&mut self, dir: Pos, heads: &[Pos], moved: &[Pos]) -> bool {
        let mut changed = false;
        let back = [-dir[0], -dir[1], -dir[2]];
        for &head in heads {
            if self.0.contains_key(&add(head, back)) {
                match self.0.get_mut(&head) {
                    Some(e) => e.preserve = true,
                    None => self.put(head, false),
                }
                changed = true;
            }
        }
        let mut stay = vec![];
        let mut go = vec![];
        for p in moved {
            if let Some(mut e) = self.0.remove(p) {
                if std::mem::take(&mut e.preserve) {
                    stay.push(*p);
                }
                go.push((add(*p, dir), e));
            }
        }
        for (to, mut e) in go {
            e.preserve |= self.0.contains_key(&to);
            self.0.insert(to, e);
            changed = true;
        }
        for p in stay {
            self.put(p, false);
        }
        changed
    }
}

#[derive(Default)]
struct Lists {
    white: List,
    black: List,
    read: Option<(Arc<str>, Arc<str>, Mode)>,
}
static LISTS: Mutex<Option<Lists>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Mode {
    #[default]
    Off,
    White,
    Black,
}
fn mode() -> Mode {
    if !flags::tweak(tw::SELECTIVE_BLOCKS_RENDERING) {
        return Mode::Off;
    }
    match flags::string("selectiveBlocksListType").to_lowercase().as_str() {
        "whitelist" => Mode::White,
        "blacklist" => Mode::Black,
        _ => Mode::Off,
    }
}
/// The lists, read again when a setting changed (`rebuildLists`).
pub fn lists<R>(f: impl FnOnce(&mut List, &mut List) -> R) -> R {
    let mut l = LISTS.lock().unwrap_or_else(|e| e.into_inner());
    let l = l.get_or_insert_default();
    let now = (flags::string("selectiveBlocksWhitelist"), flags::string("selectiveBlocksBlacklist"), mode());
    if l.read.as_ref() != Some(&now) {
        (l.white, l.black) = (List::parse(&now.0), List::parse(&now.1));
        l.read = Some(now);
    }
    f(&mut l.white, &mut l.black)
}
/// `addSelectionToList` and `removeSelectionFromList` on one list; then `rebuildStrings`.
pub fn change(white: bool, add: bool, all: impl Iterator<Item = Pos>) -> usize {
    let (count, texts) = lists(|w, b| {
        let l = if white { &mut *w } else { &mut *b };
        let mut count = 0;
        for p in all {
            if add && !l.0.contains_key(&p) {
                l.put(p, false);
                count += 1;
            } else if !add && l.0.remove(&p).is_some() {
                count += 1;
            }
        }
        (count, (w.text(), b.text()))
    });
    flags::set("selectiveBlocksWhitelist", &texts.0);
    flags::set("selectiveBlocksBlacklist", &texts.1);
    count
}
/// Whether pistons are followed now.
pub fn tracks_pistons() -> bool {
    flags::bool("selectiveBlocksTrackPistons") && (flags::tweak(tw::SELECTIVE_BLOCKS_RENDERING) || flags::tweak(tw::SELECTIVE_BLOCKS_RENDER_OUTLINE))
}
/// `onPistonEvent`: the moves that began this tick, by direction.
pub fn pistons(dir: Pos, heads: &[Pos], moved: &[Pos]) {
    lists(|w, b| {
        w.piston(dir, heads, moved);
        b.piston(dir, heads, moved);
    });
}

/// What the game's threads read.
#[derive(Default, PartialEq)]
pub struct View {
    pub mode: Mode,
    set: HashSet<Pos>,
    /// Light of hidden places (sky in the high half), as after the relight air would bring.
    light: HashMap<Pos, u8>,
    open: u8,
}
static VIEW: RwLock<Option<Arc<View>>> = RwLock::new(None);
static ON: AtomicBool = AtomicBool::new(false);

pub fn view() -> Option<Arc<View>> {
    if !ON.load(Relaxed) {
        return None;
    }
    VIEW.read().unwrap_or_else(|e| e.into_inner()).clone()
}
impl View {
    /// Not `isPositionValidForRendering`.
    pub fn hides(&self, p: Pos) -> bool {
        match self.mode {
            Mode::Off => false,
            Mode::White => !self.set.contains(&p),
            Mode::Black => self.set.contains(&p),
        }
    }
    pub fn light(&self, p: Pos) -> u8 {
        self.light.get(&p).copied().unwrap_or(self.open)
    }
}
pub fn hides(p: Pos) -> bool {
    view().is_some_and(|v| v.hides(p))
}
pub fn hides_at(p: [f64; 3]) -> bool {
    hides(p.map(|v| v.floor() as i32))
}

/// With `selectiveBlocksHideEntities`: whether an entity there is left out.
pub fn hides_entity(p: [f64; 3]) -> bool {
    view().is_some() && flags::bool("selectiveBlocksHideEntities") && hides_at(p)
}

std::thread_local! {
    /// The place the boat's ray is in is a hidden one.
    pub static RAY_IN_HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What of the world has to be meshed again.
pub enum Redraw {
    Nothing,
    All,
    Blocks(Vec<Pos>),
}
/// `reloadSelective`, each tick. `at`: a place's light, and whether its block lets none through.
pub fn update(sky: bool, relight: bool, at: &dyn Fn(Pos) -> (u8, bool)) -> Redraw {
    let mode = mode();
    let old = view();
    if mode == Mode::Off {
        ON.store(false, Relaxed);
        *VIEW.write().unwrap_or_else(|e| e.into_inner()) = None;
        return if old.is_some() { Redraw::All } else { Redraw::Nothing };
    }
    let set: HashSet<Pos> = lists(|w, b| if mode == Mode::White { w.positions().collect() } else { b.positions().collect() });
    let same = old.as_ref().is_some_and(|o| o.mode == mode && o.set == set);
    if same && !relight {
        return Redraw::Nothing;
    }
    let mut new = View { mode, set, light: HashMap::new(), open: if sky && mode == Mode::White { 0xF0 } else { 0 } };
    new.relight(sky, at);
    let redraw = match &old {
        Some(o) if o.mode == mode => {
            let mut l: Vec<Pos> = o.set.symmetric_difference(&new.set).copied().collect();
            l.extend(new.light.iter().filter(|(p, v)| o.light.get(*p) != Some(*v)).map(|(p, _)| *p));
            if l.is_empty() {
                return Redraw::Nothing;
            }
            Redraw::Blocks(l)
        }
        _ => Redraw::All,
    };
    *VIEW.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(new));
    ON.store(true, Relaxed);
    redraw
}
impl View {
    /// The light engine's result with air in the hidden places: level by level from the places whose
    /// light is known.
    fn relight(&mut self, sky: bool, at: &dyn Fn(Pos) -> (u8, bool)) {
        let mut cells: HashSet<Pos> = HashSet::new();
        let mut known: Vec<(Pos, [u8; 2])> = vec![];
        if self.mode == Mode::White {
            // Around the shown blocks; everything else is open.
            let mut tops: HashMap<(i32, i32), i32> = HashMap::new();
            for p in &self.set {
                for n in 0..27 {
                    let c = add(*p, [n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1]);
                    if !self.set.contains(&c) {
                        cells.insert(c);
                    }
                }
                if at(*p).1 {
                    let top = tops.entry((p[0], p[2])).or_insert(p[1]);
                    *top = (*top).max(p[1]);
                }
            }
            for c in &cells {
                let open = sky && tops.get(&(c[0], c[2])).is_none_or(|t| *t < c[1]);
                known.push((*c, [if open { 15 } else { 0 }, at(*c).0 & 15]));
            }
        } else {
            for &p in &self.set {
                cells.insert(p);
                let mut own = [0, at(p).0 & 15];
                for d in SIDES {
                    let n = add(p, d);
                    if self.set.contains(&n) {
                        continue;
                    }
                    let (light, _) = at(n);
                    let (s, b) = (light >> 4, light & 15);
                    own[0] = own[0].max(if d[1] == 1 && s == 15 { 15 } else { s.saturating_sub(1) });
                    own[1] = own[1].max(b.saturating_sub(1));
                }
                known.push((p, own));
            }
        }
        let mut light: HashMap<Pos, [u8; 2]> = known.iter().copied().collect();
        for k in 0..2 {
            let mut queue: Vec<VecDeque<Pos>> = (0..16).map(|_| VecDeque::new()).collect();
            known.iter().for_each(|(p, l)| queue[usize::from(l[k])].push_back(*p));
            for level in (1..16u8).rev() {
                while let Some(p) = queue[usize::from(level)].pop_front() {
                    if light[&p][k] != level {
                        continue;
                    }
                    for d in SIDES {
                        let n = add(p, d);
                        let next = if k == 0 && level == 15 && d[1] == -1 { 15 } else { level - 1 };
                        if let Some(l) = light.get_mut(&n)
                            && l[k] < next
                        {
                            l[k] = next;
                            queue[usize::from(next)].push_back(n);
                        }
                    }
                }
            }
        }
        self.light = light.into_iter().map(|(p, [s, b])| (p, s << 4 | b)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pistons_move_entries() {
        let mut l = List::parse("0,0,0|1,0,0|x");
        // The piston at 0 pushes the block at 1: its head stands at 1.
        assert!(l.piston([1, 0, 0], &[[1, 0, 0]], &[[1, 0, 0]]));
        let mut p: Vec<_> = l.positions().collect();
        p.sort();
        assert_eq!(p, [[0, 0, 0], [1, 0, 0], [2, 0, 0]]);
    }
    #[test]
    fn light_comes_down_a_shaft() {
        let mut v = View { mode: Mode::Black, set: (0..3).map(|y| [0, y, 0]).collect(), ..View::default() };
        v.relight(true, &|p| if p[1] > 2 { (0xF0, false) } else { (0, true) });
        assert!((0..3).all(|y| v.light([0, y, 0]) == 0xF0));
    }
}
