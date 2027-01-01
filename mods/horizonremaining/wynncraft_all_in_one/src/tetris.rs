//! Tetris, for the queue. WynnExtras has it too; this one is written anew.
use crate::paint::{GOLD, GREY, WHITE};
use mod_api::DrawContext;

const WIDE: i32 = 10;
const TALL: i32 = 20;
/// Cells of each piece, in a box as wide as the number.
const PIECES: [(i32, [[i32; 2]; 4], u32); 7] = [
    (4, [[0, 1], [1, 1], [2, 1], [3, 1]], 0xFF50_D8E8),
    (2, [[0, 0], [1, 0], [0, 1], [1, 1]], 0xFFE8_D850),
    (3, [[1, 0], [0, 1], [1, 1], [2, 1]], 0xFFB0_60E0),
    (3, [[1, 0], [2, 0], [0, 1], [1, 1]], 0xFF60_D060),
    (3, [[0, 0], [1, 0], [1, 1], [2, 1]], 0xFFE0_5050),
    (3, [[0, 0], [0, 1], [1, 1], [2, 1]], 0xFF50_70E0),
    (3, [[2, 0], [0, 1], [1, 1], [2, 1]], 0xFFE8_9840),
];

#[derive(Clone, Copy)]
struct Piece {
    kind: usize,
    turn: u8,
    at: [i32; 2],
}

impl Piece {
    fn new(kind: usize) -> Self {
        Self { kind, turn: 0, at: [(WIDE - PIECES[kind].0) / 2, 0] }
    }
    fn cells(self) -> [[i32; 2]; 4] {
        let (size, cells, _) = PIECES[self.kind];
        cells.map(|cell| {
            let [x, y] = (0..self.turn).fold(cell, |[x, y], _| [size - 1 - y, x]);
            [x + self.at[0], y + self.at[1]]
        })
    }
}

pub struct Tetris {
    grid: [[u32; WIDE as usize]; TALL as usize],
    piece: Piece,
    next: usize,
    seed: u64,
    bag: Vec<usize>,
    pub score: u32,
    lines: u32,
    pub best: u32,
    over: bool,
    running: bool,
    fell: u64,
}

impl Default for Tetris {
    fn default() -> Self {
        Self {
            grid: [[0; WIDE as usize]; TALL as usize],
            piece: Piece::new(0),
            next: 0,
            seed: 1,
            bag: Vec::new(),
            score: 0,
            lines: 0,
            best: 0,
            over: false,
            running: false,
            fell: 0,
        }
    }
}

impl Tetris {
    fn draw_kind(&mut self) -> usize {
        if self.bag.is_empty() {
            self.bag = (0..PIECES.len()).collect();
        }
        self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.bag.swap_remove((self.seed >> 33) as usize % self.bag.len())
    }

    pub fn start(&mut self, now: u64) {
        *self = Self { best: self.best, seed: now | 1, running: true, fell: now, ..Self::default() };
        self.piece = Piece::new(self.draw_kind());
        self.next = self.draw_kind();
    }

    fn fits(&self, piece: Piece) -> bool {
        piece.cells().iter().all(|[x, y]| (0..WIDE).contains(x) && *y < TALL && (*y < 0 || self.grid[*y as usize][*x as usize] == 0))
    }

    fn shift(&mut self, by: [i32; 2]) -> bool {
        let moved = Piece { at: [self.piece.at[0] + by[0], self.piece.at[1] + by[1]], ..self.piece };
        let fits = self.fits(moved);
        if fits {
            self.piece = moved;
        }
        fits
    }

    fn settle(&mut self) {
        for [x, y] in self.piece.cells() {
            if y >= 0 {
                self.grid[y as usize][x as usize] = PIECES[self.piece.kind].2;
            }
        }
        let kept: Vec<_> = self.grid.iter().copied().filter(|row| row.contains(&0)).collect();
        let full = self.grid.len() - kept.len();
        self.grid = [[0; WIDE as usize]; TALL as usize];
        self.grid[full..].copy_from_slice(&kept);
        self.score += [0, 100, 300, 500, 800][full] * (self.lines / 10 + 1);
        self.lines += full as u32;
        self.best = self.best.max(self.score);
        self.piece = Piece::new(self.next);
        self.next = self.draw_kind();
        if !self.fits(self.piece) {
            self.over = true;
            self.running = false;
        }
    }

    pub fn tick(&mut self, now: u64) {
        let pause = 800_u64.saturating_sub(u64::from(self.lines / 10) * 70).max(90);
        if self.running && now >= self.fell + pause {
            self.fell = now;
            if !self.shift([0, 1]) {
                self.settle();
            }
        }
    }

    /// Whether the game took the key.
    pub fn key(&mut self, key: &str, now: u64) -> bool {
        let key = key.trim_start_matches("key.keyboard.");
        if !self.running {
            if key == "enter" {
                self.start(now);
            }
            return key == "enter";
        }
        match key {
            "left" => drop(self.shift([-1, 0])),
            "right" => drop(self.shift([1, 0])),
            "down" => {
                if self.shift([0, 1]) {
                    self.fell = now;
                    self.score += 1;
                }
            }
            "up" => {
                let turned = Piece { turn: (self.piece.turn + 1) % 4, ..self.piece };
                // A piece at a wall or another piece may step aside to turn.
                let aside = [[0, 0], [-1, 0], [1, 0], [0, -1], [-2, 0], [2, 0]];
                let found = aside.into_iter().map(|[x, y]| Piece { at: [turned.at[0] + x, turned.at[1] + y], ..turned }).find(|p| self.fits(*p));
                self.piece = found.unwrap_or(self.piece);
            }
            "space" => {
                while self.shift([0, 1]) {
                    self.score += 2;
                }
                self.fell = now;
                self.settle();
            }
            _ => return false,
        }
        true
    }

    pub fn draw(&self, draw: &mut dyn DrawContext, [x, y, width, height]: [f32; 4]) {
        let cell = (height / TALL as f32).floor().clamp(4.0, 14.0);
        let left = (x + (width - cell * WIDE as f32) / 2.0).floor();
        draw.fill([left - 2.0, y, cell * WIDE as f32 + 4.0, cell * TALL as f32 + 2.0], 0xE010_1218);
        let block = |draw: &mut dyn DrawContext, [cx, cy]: [i32; 2], colour: u32| {
            if cy >= 0 {
                draw.fill([left + cx as f32 * cell, y + cy as f32 * cell, cell - 1.0, cell - 1.0], colour);
            }
        };
        for (cy, row) in self.grid.iter().enumerate() {
            for (cx, colour) in row.iter().enumerate().filter(|(_, colour)| **colour != 0) {
                block(draw, [cx as i32, cy as i32], *colour);
            }
        }
        if self.running {
            let mut ghost = self.piece;
            while self.fits(Piece { at: [ghost.at[0], ghost.at[1] + 1], ..ghost }) {
                ghost.at[1] += 1;
            }
            ghost.cells().into_iter().for_each(|at| block(draw, at, 0x5080_8890));
            self.piece.cells().into_iter().for_each(|at| block(draw, at, PIECES[self.piece.kind].2));
            Piece { at: [WIDE + 1, 1], ..Piece::new(self.next) }.cells().into_iter().for_each(|at| block(draw, at, PIECES[self.next].2));
        }
        let text = [format!("Score {}", self.score), format!("Lines {}", self.lines), format!("Best {}", self.best)];
        for (i, line) in text.iter().enumerate() {
            draw.text(line, [x + 4.0, y + 4.0 + i as f32 * 11.0], if i == 0 { GOLD } else { WHITE }, true);
        }
        let help = if self.over { "Game over. Enter: again" } else if self.running { "Arrows, Space" } else { "Enter: start" };
        draw.text(help, [x + 4.0, y + 44.0], GREY, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_line_goes_and_a_full_well_ends_it() {
        let mut game = Tetris::default();
        game.start(5);
        game.grid[19] = [1; 10];
        game.grid[19][4] = 0;
        game.grid[19][5] = 0;
        game.grid[18][0] = 7;
        game.piece = Piece::new(1);
        assert!(game.key("key.keyboard.space", 6));
        assert_eq!((game.lines, game.grid[19][0], game.grid[19][4] != 0), (1, 7, true));
        for _ in 0..200 {
            game.key("key.keyboard.space", 7);
        }
        assert!(game.over && !game.running && game.best >= 100);
    }

    #[test]
    fn a_piece_turns_back_after_four() {
        for kind in 0..PIECES.len() {
            let piece = Piece::new(kind);
            let mut back = Piece { turn: 4, ..piece }.cells();
            let mut cells = piece.cells();
            back.sort_unstable();
            cells.sort_unstable();
            assert_eq!(back, cells);
        }
    }
}
