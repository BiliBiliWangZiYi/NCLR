//! Two places of the inventory bound to one another: a click with shift on either swaps what is in
//! them. One of the two is in the hotbar, as for the game's own keys 1 to 9: the server hears of one
//! click for the one the player made.

use crate::paint::Rect;
use crate::ui::World;
use mod_api::DrawContext;

/// The inventory's own menu, and its places that can be bound: the three rows, then the hotbar.
pub const MENU: usize = 46;
const FIRST: usize = 9;
const HOTBAR: usize = 36;
/// The last place of the hotbar has SkyBlock's own menu, which never moves.
const STAR: usize = 44;

const GREEN: u32 = 0xFF55_FF55;
const FAINT: u32 = 0x9055_FF55;

pub fn can(slot: usize) -> bool {
    (FIRST..STAR).contains(&slot)
}

/// What a press of the key came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    /// The line now follows the pointer.
    Starts,
    Bound,
    /// Pressed on a bound place: its bond is gone.
    Free,
    /// Pressed again where the line started: it is given up.
    Stops,
    /// Neither is in the hotbar.
    Apart,
    /// Nothing can be bound there.
    Not,
}

#[derive(Default)]
pub struct Binds {
    file: String,
    all: Vec<[usize; 2]>,
    /// Where the line that follows the pointer starts.
    pub from: Option<usize>,
}
impl Binds {
    /// Goes by the profile whose file is `file`.
    pub fn at(&mut self, world: &dyn World, file: String) {
        if self.file == file {
            return;
        }
        let mut all = Self { file, ..Self::default() };
        for line in world.load(&all.file).unwrap_or_default().lines() {
            let mut slots = line.split_whitespace().map_while(|n| n.parse::<usize>().ok());
            if let (Some(a), Some(b)) = (slots.next(), slots.next())
                && can(a) && can(b) && a != b && a.max(b) >= HOTBAR
                && all.of(a).or(all.of(b)).is_none()
            {
                all.all.push([a, b]);
            }
        }
        *self = all;
    }
    /// What `slot` is bound to.
    pub fn of(&self, slot: usize) -> Option<usize> {
        self.all.iter().find_map(|&[a, b]| if a == slot { Some(b) } else { (b == slot).then_some(a) })
    }
    fn free(&mut self, slot: usize) {
        self.all.retain(|bond| !bond.contains(&slot));
    }
    /// The key was pressed over `slot`.
    pub fn press(&mut self, world: &dyn World, slot: Option<usize>) -> Said {
        let Some(slot) = slot.filter(|&s| can(s)) else {
            self.from = None;
            return Said::Not;
        };
        let Some(from) = self.from.take() else {
            if self.of(slot).is_some() {
                self.free(slot);
                self.keep(world);
                return Said::Free;
            }
            self.from = Some(slot);
            return Said::Starts;
        };
        if from == slot {
            return Said::Stops;
        }
        if from.max(slot) < HOTBAR {
            // The line stays: another place may do.
            self.from = Some(from);
            return Said::Apart;
        }
        self.free(from);
        self.free(slot);
        self.all.push([from, slot]);
        self.keep(world);
        Said::Bound
    }
    fn keep(&self, world: &dyn World) {
        let text: String = self.all.iter().map(|[a, b]| format!("{a} {b}\n")).collect();
        world.keep(&self.file, &text);
    }
    /// For a click with shift on `slot`: the place to swap, and the hotbar's to swap it with.
    pub fn swap(&self, slot: usize) -> Option<(usize, u8)> {
        let other = self.of(slot)?;
        let (place, bar) = if other >= HOTBAR { (slot, other) } else { (other, slot) };
        Some((place, u8::try_from(bar.checked_sub(HOTBAR)?).ok()?))
    }
    /// The lines, over the items; `place` tells where a slot is, `over` the one pointed at. Without
    /// `always`, only the bond of that one shows.
    pub fn draw(&self, draw: &mut dyn DrawContext, place: &dyn Fn(usize) -> Option<[f32; 2]>, over: Option<usize>, mouse: [f32; 2], always: bool) {
        let middle = |[x, y]: [f32; 2]| [x + 8.0, y + 8.0];
        for bond in &self.all {
            let lit = over.is_some_and(|slot| bond.contains(&slot));
            let (true, [Some(a), Some(b)]) = (lit || always, bond.map(place)) else { continue };
            let colour = paint_with(lit);
            line(draw, middle(a), middle(b), colour);
            ring(draw, a, colour);
            ring(draw, b, colour);
        }
        if let Some(a) = self.from.and_then(place) {
            line(draw, middle(a), mouse, GREEN);
            ring(draw, a, GREEN);
        }
    }
}
fn paint_with(lit: bool) -> u32 {
    if lit { GREEN } else { FAINT }
}
fn ring(draw: &mut dyn DrawContext, [x, y]: [f32; 2], colour: u32) {
    for side in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y + 1.0, 1.0, 14.0], [x + 15.0, y + 1.0, 1.0, 14.0]] {
        draw.fill(side, colour);
    }
}
/// The pieces of a line two pixels thick, none over another.
pub fn pieces([ax, ay]: [f32; 2], [bx, by]: [f32; 2]) -> Vec<Rect> {
    let flat = (bx - ax).abs() >= (by - ay).abs();
    // Along the longer way, from its lower end.
    let ((from, side), (to, end)) = if flat { ((ax, ay), (bx, by)) } else { ((ay, ax), (by, bx)) };
    let ((from, side), (to, end)) = if from <= to { ((from, side), (to, end)) } else { ((to, end), (from, side)) };
    let (from, to) = (from.round(), to.round());
    let slope = if to > from { (end - side) / (to - from) } else { 0.0 };
    let mut runs: Vec<[f32; 3]> = Vec::new();
    for n in 0..=(to - from) as usize {
        let across = (side + slope * n as f32).round();
        match runs.last_mut() {
            Some(run) if run[2] == across => run[1] += 1.0,
            _ => runs.push([from + n as f32, 1.0, across]),
        }
    }
    runs.into_iter().map(|[at, long, across]| if flat { [at, across - 1.0, long, 2.0] } else { [across - 1.0, at, 2.0, long] }).collect()
}
fn line(draw: &mut dyn DrawContext, a: [f32; 2], b: [f32; 2], colour: u32) {
    pieces(a, b).into_iter().for_each(|piece| draw.fill(piece, colour));
}