// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Monitors: blocks that join into one screen and show a terminal in the world.
//!
//! Monitor blocks facing the same way that touch form a group when together they fill a rectangle of
//! up to 8x6 blocks, as in CC; otherwise each stands alone. A group has one terminal, sized by its
//! blocks and its text scale (a single block at scale 1 holds 7x5 characters).

use std::collections::{HashMap, HashSet, VecDeque};

use mod_api::Direction;

use crate::computers::machine::terminal::Terminal;

pub const MAX_W: i32 = 8;
pub const MAX_H: i32 = 6;
/// The frame around a screen, in blocks.
pub const BORDER: f64 = 1.0 / 16.0;
/// A character's size at text scale 1, in blocks.
pub const CELL_W: f64 = 6.0 / 48.0;
pub const CELL_H: f64 = 9.0 / 48.0;

pub type Key = (&'static str, [i32; 3]);

/// The way a viewer's right hand points, looking at a screen that faces `front`.
pub fn right_of(front: Direction) -> [i32; 3] {
    match front {
        Direction::North => [-1, 0, 0],
        Direction::South => [1, 0, 0],
        Direction::East => [0, 0, -1],
        Direction::West => [0, 0, 1],
        _ => [1, 0, 0],
    }
}

pub fn facing_vec(front: Direction) -> [i32; 3] {
    match front {
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::East => [1, 0, 0],
        Direction::West => [-1, 0, 0],
        Direction::Up => [0, 1, 0],
        Direction::Down => [0, -1, 0],
    }
}

fn dot(a: [i32; 3], b: [i32; 3]) -> i32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [i32; 3], k: i32) -> [i32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// A group of monitor blocks: its top left block (as a viewer sees it), size and facing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub origin: [i32; 3],
    pub w: i32,
    pub h: i32,
    pub front: Direction,
}

impl Group {
    /// Where block `pos` sits in the group: (column, row) from the top left, if it's a member.
    pub fn cell_of(&self, pos: [i32; 3]) -> Option<(i32, i32)> {
        let r = right_of(self.front);
        let d = [pos[0] - self.origin[0], pos[1] - self.origin[1], pos[2] - self.origin[2]];
        let col = dot(d, r);
        let row = -d[1];
        // In the screen's plane: no offset along the way it faces.
        let along = dot(d, facing_vec(self.front));
        (along == 0 && (0..self.w).contains(&col) && (0..self.h).contains(&row)).then_some((col, row))
    }

    /// Every block of the group.
    pub fn members(&self) -> Vec<[i32; 3]> {
        let r = right_of(self.front);
        let mut out = Vec::new();
        for row in 0..self.h {
            for col in 0..self.w {
                out.push(add(add(self.origin, scale(r, col)), [0, -row, 0]));
            }
        }
        out
    }

    /// The terminal size for this group at `text_scale`.
    pub fn term_size(&self, text_scale: f64) -> (usize, usize) {
        let w = ((f64::from(self.w) - 2.0 * BORDER) / (CELL_W * text_scale)).round().max(1.0);
        let h = ((f64::from(self.h) - 2.0 * BORDER) / (CELL_H * text_scale)).round().max(1.0);
        (w as usize, h as usize)
    }
}

/// The group block `pos` belongs to, among `blocks` (each monitor block and the way it faces).
pub fn group_of(blocks: &HashMap<[i32; 3], Direction>, pos: [i32; 3]) -> Option<Group> {
    let front = *blocks.get(&pos)?;
    let alone = Group { origin: pos, w: 1, h: 1, front };
    if matches!(front, Direction::Up | Direction::Down) {
        return Some(alone);
    }
    let r = right_of(front);
    // Every block touching this one in the screen's plane, facing the same way.
    let mut seen = HashSet::from([pos]);
    let mut queue = VecDeque::from([pos]);
    while let Some(p) = queue.pop_front() {
        for step in [r, scale(r, -1), [0, 1, 0], [0, -1, 0]] {
            let n = add(p, step);
            if blocks.get(&n) == Some(&front) && seen.insert(n) && seen.len() <= (MAX_W * MAX_H * 2) as usize {
                queue.push_back(n);
            }
        }
    }
    let cols: Vec<i32> = seen.iter().map(|p| dot(*p, r)).collect();
    let (umin, umax) = (*cols.iter().min()?, *cols.iter().max()?);
    let ymax = seen.iter().map(|p| p[1]).max()?;
    let ymin = seen.iter().map(|p| p[1]).min()?;
    let (w, h) = (umax - umin + 1, ymax - ymin + 1);
    if w > MAX_W || h > MAX_H || seen.len() as i32 != w * h {
        return Some(alone);
    }
    // The top left block: highest row, furthest to the viewer's left.
    let origin = *seen.iter().find(|p| p[1] == ymax && dot(**p, r) == umin)?;
    Some(Group { origin, w, h, front })
}

/// One group's screen on the server.
pub struct Screen {
    pub group: Group,
    pub term: Terminal,
    pub text_scale: f64,
    /// Goes up when the screen is remade (resized), so clients take the new one.
    pub generation: u64,
}

impl Screen {
    pub fn new(group: Group, generation: u64) -> Self {
        let (w, h) = group.term_size(1.0);
        Screen { group, term: Terminal::new(w, h, true), text_scale: 1.0, generation }
    }

    /// The version clients compare: a new generation or any change to the terminal.
    pub fn version(&self) -> u64 {
        (self.generation << 40) | self.term.version()
    }

    pub fn set_scale(&mut self, scale: f64) {
        self.text_scale = scale;
        let (w, h) = self.group.term_size(scale);
        self.term = Terminal::new(w, h, true);
        self.generation += 1;
    }
}

/// Every screen, by its group's origin.
#[derive(Default)]
pub struct Screens {
    pub screens: HashMap<Key, Screen>,
    next_generation: u64,
}

impl Screens {
    /// The screen for `group`, made (or remade, when its blocks changed) as needed. The bool says it was
    /// resized, for a `monitor_resize` event.
    pub fn get(&mut self, dimension: &'static str, group: Group) -> (&mut Screen, bool) {
        let key = (dimension, group.origin);
        let changed = self.screens.get(&key).is_some_and(|s| s.group != group);
        if changed || !self.screens.contains_key(&key) {
            self.next_generation += 1;
            let scale = self.screens.get(&key).map_or(1.0, |s| s.text_scale);
            let mut screen = Screen::new(group, self.next_generation);
            if scale != 1.0 {
                screen.set_scale(scale);
            }
            self.screens.insert(key, screen);
        }
        (self.screens.get_mut(&key).unwrap(), changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(front: Direction, cells: &[[i32; 3]]) -> HashMap<[i32; 3], Direction> {
        cells.iter().map(|p| (*p, front)).collect()
    }

    #[test]
    fn a_single_block_holds_7_by_5() {
        let g = Group { origin: [0, 0, 0], w: 1, h: 1, front: Direction::North };
        assert_eq!(g.term_size(1.0), (7, 5));
        assert_eq!(g.term_size(0.5), (14, 9));
    }

    #[test]
    fn a_full_rectangle_joins() {
        // Facing north: a viewer's right is -x. A 3 wide, 2 high wall at z = 0.
        let mut cells = Vec::new();
        for x in 0..3 {
            for y in 0..2 {
                cells.push([x, y, 0]);
            }
        }
        let blocks = wall(Direction::North, &cells);
        let g = group_of(&blocks, [1, 0, 0]).unwrap();
        assert_eq!((g.w, g.h), (3, 2));
        assert_eq!(g.origin, [2, 1, 0], "top left as the viewer sees it");
        assert_eq!(g.cell_of([0, 0, 0]), Some((2, 1)));
        assert_eq!(g.cell_of([0, 0, 1]), None, "not in the plane");
        assert_eq!(g.members().len(), 6);
        assert_eq!(g.term_size(1.0), (23, 10));
    }

    #[test]
    fn an_l_shape_or_mixed_facing_stays_alone() {
        let blocks = wall(Direction::South, &[[0, 0, 0], [1, 0, 0], [0, 1, 0]]);
        let g = group_of(&blocks, [0, 0, 0]).unwrap();
        assert_eq!((g.w, g.h, g.origin), (1, 1, [0, 0, 0]));
        let mut mixed = wall(Direction::South, &[[0, 0, 0]]);
        mixed.insert([1, 0, 0], Direction::North);
        assert_eq!(group_of(&mixed, [0, 0, 0]).unwrap().w, 1);
    }

    #[test]
    fn east_and_west_walls_run_along_z() {
        let blocks = wall(Direction::East, &[[0, 0, 0], [0, 0, 1]]);
        let g = group_of(&blocks, [0, 0, 0]).unwrap();
        assert_eq!((g.w, g.h), (2, 1));
        // Facing east, a viewer's right is -z: the left (origin) is the larger z.
        assert_eq!(g.origin, [0, 0, 1]);
    }

    #[test]
    fn rescaling_remakes_the_terminal() {
        let mut screens = Screens::default();
        let g = Group { origin: [0, 0, 0], w: 2, h: 1, front: Direction::North };
        let (s, _) = screens.get("minecraft:overworld", g);
        let v = s.version();
        s.set_scale(0.5);
        assert_ne!(s.version(), v);
        assert_eq!(s.term.size(), g.term_size(0.5));
        let bigger = Group { w: 3, ..g };
        let (_, resized) = screens.get("minecraft:overworld", bigger);
        assert!(resized);
    }
}
