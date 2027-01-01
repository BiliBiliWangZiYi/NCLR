// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Changes to where a face's parts are, which can be undone.
use super::rig::{Brows, Hat, Opens, Rect, Rig, SIZE, is_brow};

const MOST_UNDONE: usize = 200;

pub struct Edit {
    rig: Rig,
    start: Rig,
    undone: Vec<Rig>,
    done: Vec<Rig>,
    pub selected: usize,
    /// The colour being dragged, which is undone in one go.
    dragged: Option<usize>,
}

impl Edit {
    pub fn new(rig: Rig) -> Self {
        Self { start: rig.clone(), rig, undone: Vec::new(), done: Vec::new(), selected: 0, dragged: None }
    }

    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    pub fn is_changed(&self) -> bool {
        self.rig != self.start
    }

    /// Whether a part is where the rig says: brows can also be looked for.
    pub fn is_markable(&self, part: usize) -> bool {
        !is_brow(part) || self.rig.brows == Brows::Zone
    }

    /// Takes `next` in, if it is any different.
    fn put(&mut self, next: Rig) -> bool {
        if next == self.rig {
            return false;
        }
        self.keep();
        self.rig = next;
        true
    }

    fn keep(&mut self) {
        self.done.push(self.rig.clone());
        if self.done.len() > MOST_UNDONE {
            self.done.remove(0);
        }
        self.undone.clear();
        self.dragged = None;
    }

    fn put_cells(&mut self, cells: Vec<[i32; 2]>) -> bool {
        self.put(self.rig.with_cells(self.selected, cells))
    }

    pub fn mark(&mut self, zone: Rect) -> bool {
        self.put_cells(zone.cells().collect())
    }

    /// Adds a pixel to the part or takes it off; eyes and the mouth stay rectangles.
    pub fn toggle(&mut self, at: [i32; 2]) -> bool {
        if !is_brow(self.selected) {
            return toggled(self.rig.zones[self.selected], at).is_some_and(|zone| self.mark(zone));
        }
        let mut cells = self.rig.cells(self.selected);
        match cells.iter().position(|c| *c == at) {
            Some(_) if cells.len() == 1 => return false,
            Some(i) => drop(cells.remove(i)),
            None => cells.push(at),
        }
        self.put_cells(cells)
    }

    pub fn nudge(&mut self, [dx, dy]: [i32; 2]) -> bool {
        let zone = self.rig.zones[self.selected];
        let dx = (zone.x + dx).clamp(0, SIZE - zone.w) - zone.x;
        let dy = (zone.y + dy).clamp(0, SIZE - zone.h) - zone.y;
        self.put_cells(self.rig.cells(self.selected).into_iter().map(|[x, y]| [x + dx, y + dy]).collect())
    }

    pub fn grow(&mut self, [dw, dh]: [i32; 2]) -> bool {
        let old = self.rig.zones[self.selected];
        let new = Rect { w: (old.w + dw).clamp(1, SIZE - old.x), h: (old.h + dh).clamp(1, SIZE - old.y), ..old };
        let cells: Vec<_> = new.cells().filter(|&at| !old.contains(at) || self.rig.covers(self.selected, at)).collect();
        if cells.is_empty() { self.mark(new) } else { self.put_cells(cells) }
    }

    pub fn reset_part(&mut self) -> bool {
        self.mark(Rig::default().zones[self.selected])
    }

    pub fn reset(&mut self) -> bool {
        self.put(Rig::default())
    }

    pub fn set_brows(&mut self, brows: Brows) -> bool {
        self.put(Rig { brows, ..self.rig.clone() })
    }

    pub fn set_hat(&mut self, hat: Hat) -> bool {
        self.put(Rig { hat, ..self.rig.clone() })
    }

    pub fn set_opens(&mut self, opens: Opens) -> bool {
        self.put(Rig { opens, ..self.rig.clone() })
    }

    /// Changes one of the colours, `None` being the skin's own.
    pub fn set_color(&mut self, which: usize, color: Option<[u8; 3]>, is_dragged: bool) -> bool {
        if self.rig.colors[which] == color {
            return false;
        }
        if !is_dragged || self.dragged != Some(which) {
            self.keep();
        }
        self.dragged = is_dragged.then_some(which);
        self.rig.colors[which] = color;
        true
    }

    pub fn end_drag(&mut self) {
        self.dragged = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(rig) = self.done.pop() else { return false };
        self.undone.push(std::mem::replace(&mut self.rig, rig));
        self.dragged = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(rig) = self.undone.pop() else { return false };
        self.done.push(std::mem::replace(&mut self.rig, rig));
        self.dragged = None;
        true
    }
}

/// The rectangle grown to a pixel outside it, or without the shorter edge that a pixel inside is on.
fn toggled(zone: Rect, [x, y]: [i32; 2]) -> Option<Rect> {
    if !zone.contains([x, y]) {
        let (left, top) = (zone.x.min(x), zone.y.min(y));
        let (right, bottom) = ((zone.x + zone.w).max(x + 1), (zone.y + zone.h).max(y + 1));
        return Some(Rect::new(left, top, right - left, bottom - top));
    }
    let edges = [
        (zone.w > 1 && x == zone.x, zone.h, Rect { x: zone.x + 1, w: zone.w - 1, ..zone }),
        (zone.w > 1 && x == zone.x + zone.w - 1, zone.h, Rect { w: zone.w - 1, ..zone }),
        (zone.h > 1 && y == zone.y, zone.w, Rect { y: zone.y + 1, h: zone.h - 1, ..zone }),
        (zone.h > 1 && y == zone.y + zone.h - 1, zone.w, Rect { h: zone.h - 1, ..zone }),
    ];
    edges.into_iter().filter(|e| e.0).min_by_key(|e| e.1).map(|e| e.2)
}

#[cfg(test)]
mod tests {
    use super::{*, super::rig::{LEFT_BROW, LEFT_EYE, MOUTH}};

    #[test]
    fn an_eye_stays_a_rectangle() {
        let mut edit = Edit::new(Rig::default());
        assert!(edit.toggle([1, 5]));
        assert_eq!(edit.rig().zones[LEFT_EYE], Rect::new(1, 4, 2, 2));
        assert!(edit.toggle([2, 5]), "the corner takes one edge off");
        assert_eq!(edit.rig().zones[LEFT_EYE], Rect::new(1, 4, 1, 2));
        assert!(edit.mark(Rect::new(3, 3, 1, 1)) && !edit.toggle([3, 3]), "the last pixel stays");
    }

    #[test]
    fn a_brow_can_have_any_shape() {
        let mut edit = Edit::new(Rig { brows: Brows::Zone, ..Rig::default() });
        edit.selected = LEFT_BROW;
        assert!(edit.toggle([3, 2]));
        let covered = |edit: &Edit| edit.rig().cells(LEFT_BROW);
        assert_eq!(covered(&edit), [[3, 2], [1, 3], [2, 3]]);
        assert!(edit.nudge([9, 0]), "stops at the edge");
        assert_eq!(covered(&edit), [[7, 2], [5, 3], [6, 3]]);
        assert!(edit.toggle([7, 2]));
        assert!(edit.rig().mask(LEFT_BROW).is_none(), "a rectangle again");
    }

    #[test]
    fn parts_stay_on_the_face() {
        let mut edit = Edit::new(Rig::default());
        edit.selected = MOUTH;
        for step in [[-1, -1], [1, 1]] {
            for _ in 0..12 {
                edit.nudge(step);
                edit.grow(step.map(|v| -v));
                let Rect { x, y, w, h } = edit.rig().zones[MOUTH];
                assert!(x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= SIZE && y + h <= SIZE);
            }
        }
    }

    #[test]
    fn undoes_and_redoes_a_dragged_colour_at_once() {
        let mut edit = Edit::new(Rig::default());
        assert!(!edit.reset() && !edit.can_undo());
        for red in 1..5 {
            edit.set_color(2, Some([red, 0, 0]), true);
        }
        edit.end_drag();
        edit.set_color(2, Some([9, 0, 0]), true);
        assert!(edit.is_changed() && edit.undo());
        assert_eq!(edit.rig().colors[2], Some([4, 0, 0]));
        assert!(edit.undo() && !edit.is_changed() && !edit.undo());
        assert!(edit.redo() && edit.redo() && !edit.redo());
        assert_eq!(edit.rig().colors[2], Some([9, 0, 0]));
    }
}
