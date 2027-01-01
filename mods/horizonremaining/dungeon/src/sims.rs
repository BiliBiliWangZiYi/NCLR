//! Terminals to train on, with the solver as in the game. After Odin's TerminalSimulator.

use crate::cfg::{self, Act, Cat, Feature, button, choice, feature, is, num, slide, toggle};
use crate::item;
use crate::pen::{GRAY, HEIGHT, Pen, Rect, WHITE, accent, faded, inside, rgba};
use crate::terms::{self, Cell, DYES, Kind, Place, SHINY, TURNS, Term};
use crate::world::World;
use mod_api::ClientHost;

pub const FEATURES: &[Feature] = &[feature(
    Cat::Floor7,
    "sims",
    "Terminal Simulator",
    ["Terminals to train on, as many as you like; also /termsim.", "Des terminaux pour s'entraîner, autant que voulu ; aussi avec /termsim."],
    &[toggle("sims.solver", "Solver", true).tip("Shows the solution in the simulator, in the look chosen for the Terminal Solver. The records with and without it are kept apart.", "Montre la solution dans le simulateur, avec l'aspect choisi pour le Terminal Solver. Les records avec et sans sont séparés."), slide("sims.ping", "Ping", 0.0, 0.0, 500.0, 50.0, "ms").tip("How late the clicks take effect.", "Le retard avec lequel les clics agissent."), button("Open", Act::Simulator)],
)
.starts()];

const NAMES: [&str; 7] = ["Panes", "Rubix", "Numbers", "Starts With", "Select", "Melody", "Random"];
const LETTERS: [char; 11] = ['a', 'b', 'c', 'g', 'd', 'm', 'n', 'r', 's', 't', 'w'];

#[derive(Debug)]
struct Game {
    term: Term,
    /// Which of the names it goes by.
    which: usize,
    /// Whether the solver helps, from its start to its end.
    solved: bool,
    start: u64,
    /// The clicks on their way: when they arrive, the slot and the button.
    coming: Vec<(u64, usize, u8)>,
    /// Of what shines anyway, what was chosen.
    chosen: Vec<usize>,
    /// Of the melody: its column, the moving pane, its way, the row, and when it moves next.
    melody: [usize; 3],
    back: bool,
    next: u64,
}
#[derive(Default)]
pub struct Sims {
    game: Option<Game>,
    seed: u64,
    /// The last one done: which, whether with the solver, its time, and whether it is a record.
    last: Option<(usize, bool, f64, bool)>,
}
impl Sims {
    fn random(&mut self, below: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as usize % below.max(1)
    }
}
fn made(host: &dyn ClientHost, id: &str, count: u32) -> Cell {
    let stack = item::made(host, &format!("{{id:\"minecraft:{id}\",count:{count},components:{{\"minecraft:custom_name\":\"\"}}}}"));
    Cell { id: id.to_owned(), count, stack, ..Cell::default() }
}
fn pane(host: &dyn ClientHost, color: &str, count: u32) -> Cell {
    made(host, &format!("{color}_stained_glass_pane"), count)
}
/// The real thing, by its own name.
fn real(host: &dyn ClientHost, id: &str) -> Cell {
    let stack = item::made(host, &format!("{{id:\"minecraft:{id}\",count:1}}"));
    match stack {
        Some(stack) => Cell { shines: false, ..Cell::of(host, stack) },
        None => Cell { id: id.to_owned(), name: item::by_id(id), count: 1, ..Cell::default() },
    }
}
fn chosen(host: &dyn ClientHost, cell: &Cell) -> Cell {
    let stack = item::made(host, &format!("{{id:\"minecraft:{}\",count:1,components:{{\"minecraft:enchantment_glint_override\":true}}}}", cell.id));
    Cell { shines: true, stack: stack.or_else(|| cell.stack.clone()), ..cell.clone() }
}
/// The items of a dye.
fn dyed(dye: usize) -> [String; 4] {
    let color = if DYES[dye].0 == "silver" { "light_gray".to_owned() } else { DYES[dye].0.replace(' ', "_") };
    let fourth = match color.as_str() {
        "white" => "bone_meal".into(),
        "blue" => "lapis_lazuli".into(),
        "black" => "ink_sac".into(),
        "brown" => "cocoa_beans".into(),
        _ => format!("{color}_dye"),
    };
    [format!("{color}_stained_glass"), format!("{color}_wool"), format!("{color}_concrete"), fourth]
}
impl Game {
    fn new(sims: &mut Sims, which: usize, host: &dyn ClientHost) -> Self {
        let which = if which == 6 { sims.random(5) } else { which };
        let kind = match which {
            0 => Kind::Panes,
            1 => Kind::Rubix,
            2 => Kind::Numbers,
            3 => Kind::Starts(LETTERS[sims.random(LETTERS.len())]),
            4 => Kind::Select(sims.random(DYES.len())),
            _ => Kind::Melody,
        };
        let now = host.millis();
        let mut game = Self { term: Term::new(kind, 0, now), which, solved: is("sims.solver"), start: now, coming: Vec::new(), chosen: Vec::new(), melody: [1 + sims.random(5), 1, 1], back: false, next: now + 500 };
        let [rows, columns, top, left] = kind.grid();
        let spots: Vec<usize> = (0..rows * columns).map(|n| (top + n / columns) * 9 + left + n % columns).collect();
        let sure = spots[sims.random(spots.len())];
        let mut numbers: Vec<u32> = (1..=10).collect();
        for n in (1..10).rev() {
            numbers.swap(n, sims.random(n + 1));
        }
        let names: Vec<String> = match kind {
            Kind::Starts(_) => {
                let all: Vec<String> = item::all(host).into_iter().filter(|id| !id.contains("pane") && id != "air").collect();
                if all.is_empty() { ["apple", "bread", "cactus", "gravel", "dirt", "melon", "name_tag", "redstone", "stone", "torch", "wheat"].map(String::from).into() } else { all }
            }
            _ => Vec::new(),
        };
        for n in 0..kind.window() {
            let cell = if kind == Kind::Melody {
                game.melody_cell(host, n)
            } else if let Some(place) = spots.iter().position(|s| *s == n) {
                match kind {
                    Kind::Panes => pane(host, if n != sure && sims.random(4) == 0 { "lime" } else { "red" }, 1),
                    Kind::Rubix => pane(host, TURNS[sims.random(5)], 1),
                    Kind::Numbers => pane(host, "red", numbers[place]),
                    Kind::Starts(letter) => {
                        let wanted = n == sure || sims.random(10) > 6;
                        let all: Vec<&String> = names.iter().filter(|id| id.starts_with(letter) == wanted).collect();
                        // Some are not called as their id: one at least is to be found.
                        let from = sims.random(all.len());
                        let mut cells = (0..all.len()).map(|k| real(host, all[(from + k) % all.len()]));
                        cells.find(|c| n != sure || c.name.starts_with(letter)).unwrap_or_else(|| real(host, all[from]))
                    }
                    Kind::Select(dye) => {
                        let other = (dye + 1 + sims.random(15)) % 16;
                        real(host, &dyed(if n == sure || sims.random(4) == 0 { dye } else { other })[sims.random(4)])
                    }
                    Kind::Melody => unreachable!(),
                }
            } else {
                pane(host, "black", 1)
            };
            game.term.put(n, cell);
        }
        game
    }
    fn melody_cell(&self, host: &dyn ClientHost, n: usize) -> Cell {
        let [column, moving, now] = self.melody;
        match (n / 9, n % 9) {
            (0 | 4, c) if c == column => pane(host, "magenta", 1),
            (row, c) if row == now && c == moving => pane(host, "lime", 1),
            (row, 1..=5) if row == now => pane(host, "red", 1),
            (row, 7) if row == now => made(host, "lime_terracotta", 1),
            (1..=3, 7) => made(host, "red_terracotta", 1),
            (1..=3, 1..=5) => pane(host, "white", 1),
            _ => pane(host, "black", 1),
        }
    }
    fn melody_draw(&mut self, host: &dyn ClientHost, rows: &[usize]) {
        for n in rows.iter().flat_map(|row| row * 9..row * 9 + 9) {
            self.term.put(n, self.melody_cell(host, n));
        }
    }
    /// A click arrives: whether it did something.
    fn takes(&mut self, sims: &mut Sims, host: &dyn ClientHost, n: usize, button: u8) -> bool {
        let cell = self.term.cells[n].clone();
        let new = match self.term.kind {
            Kind::Panes => pane(host, if cell.is_pane("red") { "lime" } else { "red" }, 1),
            Kind::Rubix => {
                let Some(now) = TURNS.iter().position(|t| cell.is_pane(t)) else { return false };
                pane(host, TURNS[(now + if button == terms::RIGHT { 4 } else { 1 }) % 5], 1)
            }
            Kind::Numbers => {
                let least = self.term.cells.iter().filter(|c| c.is_pane("red")).map(|c| c.count).min();
                if !cell.is_pane("red") || Some(cell.count) != least {
                    return false;
                }
                pane(host, "lime", cell.count)
            }
            Kind::Select(_) | Kind::Starts(_) => {
                let shiny = SHINY.contains(&cell.id.as_str());
                if !self.wanted(&cell) || cell.shines && !shiny || self.chosen.contains(&n) {
                    return false;
                }
                self.chosen.push(n);
                chosen(host, &cell)
            }
            Kind::Melody => {
                let [column, moving, row] = self.melody;
                if n % 9 != 7 || column != moving || n / 9 != row {
                    return false;
                }
                self.melody = [1 + sims.random(4), moving, row + 1];
                self.melody_draw(host, &[0, row, (row + 1).min(3), 4]);
                return true;
            }
        };
        self.term.put(n, new);
        true
    }
    fn wanted(&self, cell: &Cell) -> bool {
        match self.term.kind {
            Kind::Starts(letter) => cell.name.starts_with(letter),
            Kind::Select(dye) => dyed(dye).contains(&cell.id),
            _ => false,
        }
    }
    fn done(&self) -> bool {
        let cells = &self.term.cells;
        match self.term.kind {
            Kind::Panes | Kind::Numbers => !cells.iter().any(|c| c.is_pane("red")),
            Kind::Rubix => [13, 14, 21, 22, 23, 30, 31, 32].iter().all(|&n| cells[n].id == cells[12].id),
            Kind::Melody => self.melody[2] > 3,
            _ => !cells.iter().enumerate().any(|(n, c)| self.wanted(c) && !self.chosen.contains(&n)),
        }
    }
}

/// The boxes of the start's buttons, on a screen this large.
fn buttons([w, h]: [f32; 2]) -> [Rect; 7] {
    std::array::from_fn(|n| [w / 2.0 - 110.0, h / 2.0 - 72.0 + n as f32 * 24.0, 220.0, 20.0])
}
/// The button that turns the solver on and off, over them.
fn switch([w, h]: [f32; 2]) -> Rect {
    [w / 2.0 - 110.0, h / 2.0 - 106.0, 220.0, 18.0]
}
/// The middles of the records without and with the solver, from the left of a button.
const COLUMNS: [f32; 2] = [138.0, 192.0];
/// Which look the terminal has: none without the solver.
fn look(solved: bool) -> Option<usize> {
    solved.then(|| choice("solver.look"))
}
fn scale_of(host: &dyn ClientHost) -> f32 {
    // The host of the tests has no options.
    if cfg!(test) { 2.0 } else { host.gui_scale().unwrap_or(2) as f32 }
}
/// Starts over, at the choice of a terminal.
pub fn open(w: &mut World) {
    w.all.sims = Sims { seed: w.all.sims.seed, ..Sims::default() };
}
/// Lets what is on its way arrive, then draws.
pub fn draw(pen: &mut Pen, w: &mut World) {
    let host = pen.host;
    let mut sims = std::mem::take(&mut w.all.sims);
    if sims.seed == 0 {
        sims.seed = pen.now | 1;
    }
    follow(&mut sims, w, host, pen.now);
    let size = pen.size();
    pen.down([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    match &sims.game {
        Some(game) => {
            let kind = game.term.kind;
            let look = look(game.solved);
            terms::draw_term(pen, &game.term, &Place::of(kind, look.unwrap_or(1), size, scale_of(host)), look, &kind.title());
            let time = format!("§7{}s", crate::text::cut(pen.now.saturating_sub(game.start) as f64 / 1000.0, 2));
            pen.middle(&time, [size[0] / 2.0, 8.0], WHITE, 1.0);
        }
        None => {
            let all = buttons(size);
            let (solved, turn) = (is("sims.solver"), switch(size));
            pen.middle("§lTerminal Simulator", [size[0] / 2.0, turn[1] - 12.0], WHITE, 1.0);
            pen.rect(turn, rgba(15, 15, 15, 200));
            if pen.over(turn) {
                pen.rect(turn, faded(accent(), 60.0));
            }
            pen.middle(if solved { "Solver: §aON" } else { "Solver: §cOFF" }, [turn[0] + turn[2] / 2.0, turn[1] + 5.0], WHITE, 1.0);
            for (n, name) in ["No solver", "Solver"].into_iter().enumerate() {
                pen.middle(name, [all[0][0] + COLUMNS[n], all[0][1] - 12.0], if solved == (n == 1) { WHITE } else { GRAY }, 1.0);
            }
            for (n, rect) in all.into_iter().enumerate() {
                let over = pen.over(rect);
                pen.rect(rect, rgba(15, 15, 15, 200));
                if over {
                    pen.rect(rect, faded(accent(), 60.0));
                }
                pen.rect([rect[0], rect[1], 2.0, rect[3]], accent());
                pen.text(NAMES[n], [rect[0] + 8.0, rect[1] + 6.0], WHITE);
                for (with, column) in [false, true].into_iter().zip(COLUMNS).filter(|_| n < 6) {
                    let best = w.records.best(&key(n, with)).map_or("-".into(), |best| format!("{}s", crate::text::cut(best, 2)));
                    pen.middle(&best, [rect[0] + column, rect[1] + 6.0], if solved == with { WHITE } else { GRAY }, 1.0);
                }
            }
            if let Some((which, with, time, best)) = sims.last {
                let line = format!("§a{} §7in §f{}s §7{}{}", NAMES[which], crate::text::cut(time, 2), if with { "with solver" } else { "without solver" }, if best { " §d§l(PB)" } else { "" });
                pen.middle(&line, [size[0] / 2.0, all[6][1] + 24.0 + HEIGHT], WHITE, 1.0);
            }
        }
    }
    w.all.sims = sims;
}
/// The name of a record: those without the solver have the plain one.
fn key(which: usize, solved: bool) -> String {
    format!("sim.{which}{}", if solved { ".solver" } else { "" })
}
fn follow(sims: &mut Sims, w: &mut World, host: &dyn ClientHost, now: u64) {
    let Some(mut game) = sims.game.take() else { return };
    if game.term.kind == Kind::Melody && now >= game.next {
        game.next = now + 500;
        game.melody[1] = if game.back { game.melody[1] - 1 } else { game.melody[1] + 1 };
        game.back = match game.melody[1] {
            5 => true,
            1 => false,
            _ => game.back,
        };
        let row = game.melody[2].min(3);
        game.melody_draw(host, &[row]);
    }
    while game.coming.first().is_some_and(|c| c.0 <= now) {
        let (_, n, button) = game.coming.remove(0);
        if game.takes(sims, host, n, button) {
            w.out.sound("minecraft:entity.experience_orb.pickup", 1.0, 1.0);
        }
        if game.done() {
            let time = now.saturating_sub(game.start) as f64 / 1000.0;
            sims.last = Some((game.which, game.solved, time, w.record(&key(game.which, game.solved), time)));
            return;
        }
    }
    game.term.follow(now);
    sims.game = Some(game);
}
/// The player presses the mouse at `mouse`.
pub fn press(w: &mut World, host: &dyn ClientHost, mouse: [f32; 2], right: bool, size: [f32; 2]) {
    let mut sims = std::mem::take(&mut w.all.sims);
    let now = host.millis();
    if let Some(game) = &mut sims.game {
        let kind = game.term.kind;
        let look = look(game.solved);
        if let Some(slot) = Place::of(kind, look.unwrap_or(1), size, scale_of(host)).aimed(mouse) {
            let button = if look.is_some() { game.term.click(slot, right, now) } else { Some(if right { terms::RIGHT } else { 0 }) };
            if let Some(button) = button.filter(|_| !game.term.cells[slot].is_pane("black")) {
                game.coming.push((now + num("sims.ping") as u64, slot, button));
            }
        }
        follow(&mut sims, w, host, now);
    } else if inside(switch(size), mouse) {
        let solved = is("sims.solver");
        cfg::change().put("sims.solver", cfg::Value::Bool(!solved));
        w.out.sound("minecraft:ui.button.click", 0.25, 1.0);
    } else if let Some(n) = buttons(size).iter().position(|r| inside(*r, mouse)) {
        sims.seed |= u64::from(sims.seed == 0) * (now | 1);
        sims.game = Some(Game::new(&mut sims, n, host));
        w.out.sound("minecraft:ui.button.click", 0.25, 1.0);
    }
    w.all.sims = sims;
}
/// Escape goes back to the choice first; false when there already.
pub fn back(w: &mut World) -> bool {
    w.all.sims.game.take().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone, drawn, picture};

    #[test]
    fn every_terminal_can_be_done_by_its_solution() {
        let _alone = alone();
        cfg::change().put("sims.solver", cfg::Value::Bool(true));
        let host = Fake::default();
        for seed in 1..40u64 {
            for which in 0..6 {
                let mut sims = Sims { seed: seed * 7919, ..Sims::default() };
                let mut w = World::default();
                sims.game = Some(Game::new(&mut sims, which, &host));
                let mut now = 1000;
                for _ in 0..400 {
                    let Some(game) = &mut sims.game else { break };
                    now += 100;
                    let kind = game.term.kind;
                    let slot = match kind {
                        Kind::Melody => game.term.left.get(3).copied(),
                        _ => game.term.left.first().copied(),
                    };
                    if let Some(slot) = slot {
                        let button = game.term.click(slot, false, now).or_else(|| game.term.click(slot, true, now)).expect("a click of the solution");
                        game.coming.push((now, slot, button));
                    }
                    follow(&mut sims, &mut w, &host, now);
                }
                assert!(sims.game.is_none(), "{which} with {seed} is never done: {:?}", sims.game.map(|g| (g.term.kind, g.term.left, g.melody)));
                assert_eq!(sims.last.unwrap().0, which);
                assert!(w.records.best(&key(which, true)).is_some() && w.records.best(&key(which, false)).is_none());
            }
        }
    }
    #[test]
    fn what_is_wanted_is_what_the_solver_finds() {
        let _alone = alone();
        let host = Fake::default();
        for seed in 1..60u64 {
            for which in [3, 4] {
                let mut sims = Sims { seed: seed * 104_729, ..Sims::default() };
                let game = Game::new(&mut sims, which, &host);
                let wanted: Vec<usize> = (0..game.term.cells.len()).filter(|&n| game.wanted(&game.term.cells[n])).collect();
                assert!(!wanted.is_empty(), "{which} with {seed} has nothing to click");
                assert_eq!(game.term.left, wanted, "{:?} with {seed}", game.term.kind);
            }
        }
        assert!(item::by_id("experience_bottle").starts_with('b') && item::by_id("orange_wool") == "orange wool");
    }
    #[test]
    fn the_start_is_drawn() {
        let _alone = alone();
        let mut w = World::default();
        w.record(&key(0, false), 3.03);
        w.record(&key(0, true), 1.52);
        w.record(&key(2, false), 17.326);
        w.all.sims.last = Some((0, true, 1.52, true));
        for size in [[960.0, 540.0], [427.0, 240.0]] {
            let log = drawn(size, &Fake::default(), |pen| draw(pen, &mut w));
            assert!(log.contains("Terminal Simulator") && log.contains("Random") && log.contains("ON"));
            picture(if size[0] > 900.0 { "sims" } else { "sims_small" }, &log);
        }
    }
    #[test]
    fn the_button_turns_the_solver_for_the_simulator_alone() {
        let _alone = alone();
        let (mut w, host, size) = (World::default(), Fake::default(), [960.0, 540.0]);
        let middle = |r: Rect| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
        let mut looks = Vec::new();
        for solved in [true, false] {
            assert_eq!(is("sims.solver"), solved);
            press(&mut w, &host, middle(buttons(size)[2]), false, size);
            let game = w.all.sims.game.as_ref().expect("a terminal opens");
            assert_eq!((game.solved, look(game.solved).is_some()), (solved, solved));
            // A wrong click is refused by the solver alone.
            let wrong = game.term.left[5];
            let place = Place::of(Kind::Numbers, look(solved).unwrap_or(1), size, scale_of(&host));
            let at = (0..540).flat_map(|y| (0..960).map(move |x| [x as f32, y as f32])).find(|at| place.aimed(*at) == Some(wrong)).unwrap();
            let game = w.all.sims.game.as_mut().unwrap();
            assert_eq!(game.term.click(wrong, false, 5000), None);
            press(&mut w, &host, at, false, size);
            looks.push(drawn(size, &host, |pen| draw(pen, &mut w)));
            assert!(back(&mut w));
            press(&mut w, &host, middle(switch(size)), false, size);
        }
        assert_ne!(looks[0], looks[1]);
        assert!(is("sims.solver") && cfg::cfg().dirty, "the choice is kept");
        press(&mut w, &host, middle(switch(size)), false, size);
        assert!(!is("sims.solver") && cfg::on("solver"), "that of the real terminals stays as it was");
    }
}
