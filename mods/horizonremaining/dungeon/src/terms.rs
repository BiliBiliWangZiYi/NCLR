//! The terminals of the seventh floor: what is left to click in each, shown and guarded.
//! After Odin's TerminalSolver, and Devonian's TerminalDisplay.

use crate::cfg::{Cat, Feature, argb, choice, color, feature, head, is, num, on, pick, slide, toggle};
use crate::hud::{Element, element};
use crate::item;
use crate::pen::{HEIGHT, Pen, Rect, WHITE, inside, rgba};
use crate::wire::Body;
use crate::world::{Task, What, World};
use mod_api::{ClientHost, Identifier, ItemStack, ServerboundPlayPacket};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const ODIN: usize = 0;
const CUSTOM: usize = 2;
pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Floor7,
        "solver",
        "Terminal Solver",
        ["Shows what to click in the terminals of floor 7, and refuses the wrong clicks.", "Montre quoi cliquer dans les terminaux de l'étage 7, et refuse les mauvais clics."],
        &[
            pick("solver.look", "Render type", 0, &["Odin", "Normal", "Custom GUI"]).tip("How the terminal shows: only the solution, the solution over the items, or a window of its own.", "L'aspect du terminal : la solution seule, la solution par-dessus les objets, ou une fenêtre à part."),
            slide("solver.scale", "Normal Term Size", 3.0, 1.0, 6.0, 1.0, "").among("solver.look", &[0, 1]).tip("The GUI scale of the terminal; 6 is as large as it fits.", "L'échelle d'interface du terminal ; 6 : aussi grand que possible."),
            slide("solver.size", "Term Size", 2.0, 1.0, 3.0, 0.1, "").among("solver.look", &[2]),
            slide("solver.round", "Roundness", 5.0, 0.0, 15.0, 1.0, "").among("solver.look", &[2]),
            slide("solver.gap", "Slot gap", 2.0, 0.0, 8.0, 1.0, "").among("solver.look", &[2]),
            head("Solver Functionality"),
            toggle("solver.predict", "Client Prediction", true).tip("Shows what a click does without waiting for the server.", "Montre l'effet d'un clic sans attendre le serveur."),
            slide("solver.timeout", "Resolve timeout", 600.0, 300.0, 1200.0, 10.0, "ms").on("solver.predict").tip("When to show the terminal as the server has it again, if a click did nothing.", "Quand remontrer le terminal tel que le serveur le connaît, si un clic n'a rien fait."),
            toggle("solver.nomelody", "Stop Melody Solver", false),
            slide("solver.melodysize", "Melody Size", 1.5, 1.0, 3.0, 0.1, "").among("solver.look", &[2]),
            pick("solver.rubix", "Rubix Mode", 0, &["Fewest Clicks", "Left Clicks Only"]),
            slide("solver.protect", "Final Click Prot Time", 350.0, 0.0, 600.0, 10.0, "ms").tip("How soon after opening a terminal its last click is let through.", "Combien de temps après l'ouverture le dernier clic passe."),
            toggle("solver.colors", "Color Settings", false),
            color("solver.back", "Background", 0x801A_1A1A, true).on("solver.colors"),
            color("solver.panes", "Panes", 0xFF55_FF55, true).on("solver.colors"),
            color("solver.rubixtext", "Rubix Text", WHITE, true).on("solver.colors"),
            color("solver.rubix1", "Rubix 1", 0xFF55_FF55, true).on("solver.colors"),
            color("solver.rubix2", "Rubix 2", 0xFF2B_802B, true).on("solver.colors"),
            color("solver.rubix3", "Rubix -1", 0xFFAA_0000, true).on("solver.colors"),
            color("solver.rubix4", "Rubix -2", 0xFF55_0000, true).on("solver.colors"),
            color("solver.numberstext", "Numbers Text", WHITE, true).on("solver.colors"),
            color("solver.numbers1", "Numbers 1", 0xFF55_FF55, true).on("solver.colors"),
            color("solver.numbers2", "Numbers 2", 0xFF2B_802B, true).on("solver.colors"),
            color("solver.numbers3", "Numbers 3", 0xFF15_4015, true).on("solver.colors"),
            color("solver.numbers4", "Numbers 4", 0xFF0B_200B, true).on("solver.colors"),
            color("solver.starts", "Starts With", 0xFF55_FF55, true).on("solver.colors"),
            color("solver.select", "Select", 0xFF55_FF55, true).on("solver.colors"),
            color("solver.melodycolumn", "Melody Column", 0xFFAA_00AA, true).on("solver.colors"),
            color("solver.melodypointer", "Melody Pointer", 0xFF55_FF55, true).on("solver.colors"),
            color("solver.melodyback", "Melody Background", 0xFF26_2626, true).on("solver.colors"),
        ],
    ),
    feature(
        Cat::Floor7,
        "termdisplay",
        "Terminal Display",
        ["What is done of the section of terminals being fought for.", "Ce qui est fait de la section de terminaux en cours."],
        &[toggle("termdisplay.simple", "Simple Mode", true).tip("Only the total, such as 3/7: green once the gate is gone.", "Seulement le total, comme 3/7 : vert une fois le portail détruit.")],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Panes,
    Rubix,
    Numbers,
    Starts(char),
    /// The names what has this colour starts with.
    Select(usize),
    Melody,
}
/// The dyes, and what the items of each are called.
pub const DYES: [(&str, &[&str]); 16] = [
    ("white", &["white", "bone", "wool"]),
    ("orange", &["orange"]),
    ("magenta", &["magenta"]),
    ("light blue", &["light blue"]),
    ("yellow", &["yellow", "dandelion"]),
    ("lime", &["lime"]),
    ("pink", &["pink"]),
    ("gray", &["gray"]),
    ("silver", &["silver", "light gray"]),
    ("cyan", &["cyan"]),
    ("purple", &["purple"]),
    ("blue", &["blue", "lapis"]),
    ("brown", &["brown", "cocoa"]),
    ("green", &["green", "cactus"]),
    ("red", &["red", "rose"]),
    ("black", &["black", "ink"]),
];
impl Kind {
    pub fn titled(title: &str) -> Option<Self> {
        Some(match title {
            "Correct all the panes!" => Self::Panes,
            "Change all to same color!" => Self::Rubix,
            "Click in order!" => Self::Numbers,
            "Click the button on time!" => Self::Melody,
            _ => {
                if let Some(letter) = title.strip_prefix("What starts with: '") {
                    return Some(Self::Starts(letter.strip_suffix("'?")?.chars().next()?.to_ascii_lowercase()));
                }
                let dye = title.strip_prefix("Select all the ")?.strip_suffix(" items!")?.to_lowercase();
                let dye = if dye == "light gray" { "silver" } else { &dye };
                Self::Select(DYES.iter().position(|d| d.0 == dye)?)
            }
        })
    }
    pub fn title(self) -> String {
        match self {
            Self::Panes => "Correct all the panes!".into(),
            Self::Rubix => "Change all to same color!".into(),
            Self::Numbers => "Click in order!".into(),
            Self::Melody => "Click the button on time!".into(),
            Self::Starts(letter) => format!("What starts with: '{}'?", letter.to_ascii_uppercase()),
            Self::Select(dye) => format!("Select all the {} items!", DYES[dye].0.to_uppercase()),
        }
    }
    /// How many slots its window has.
    pub fn window(self) -> usize {
        match self {
            Self::Numbers => 36,
            Self::Panes | Self::Rubix | Self::Starts(_) => 45,
            Self::Select(_) | Self::Melody => 54,
        }
    }
    /// Of what is clicked: how many rows and columns, and where they start.
    pub fn grid(self) -> [usize; 4] {
        match self {
            Self::Panes => [3, 5, 1, 2],
            Self::Rubix => [3, 3, 1, 3],
            Self::Numbers => [2, 5, 1, 2],
            Self::Starts(_) => [3, 7, 1, 1],
            Self::Select(_) => [4, 7, 1, 1],
            Self::Melody => [5, 7, 0, 1],
        }
    }
}

/// What a slot holds.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    /// Without `minecraft:`.
    pub id: String,
    /// In small letters.
    pub name: String,
    pub count: u32,
    pub shines: bool,
    pub stack: Option<ItemStack>,
}
impl Cell {
    pub fn of(host: &dyn ClientHost, stack: ItemStack) -> Self {
        Self { id: item::plain_id(host, &stack), name: item::english(host, &stack).trim().to_lowercase(), count: stack.count() as u32, shines: item::shines(&stack), stack: Some(stack) }
    }
    fn pane(&self) -> Option<&str> {
        self.id.strip_suffix("_stained_glass_pane")
    }
    pub fn is_pane(&self, color: &str) -> bool {
        self.pane() == Some(color)
    }
}
/// The panes of the rubix, in the order a click turns them.
pub const TURNS: [&str; 5] = ["orange", "yellow", "green", "blue", "red"];
/// What shines without being chosen.
pub const SHINY: [&str; 9] = ["enchanted_golden_apple", "golden_apple", "experience_bottle", "nether_star", "enchanted_book", "written_book", "end_crystal", "debug_stick", "knowledge_book"];

pub const RIGHT: u8 = 1;
pub const MIDDLE: u8 = 2;

/// An open terminal.
#[derive(Debug)]
pub struct Term {
    pub kind: Kind,
    container: i32,
    pub cells: Vec<Cell>,
    pub left: Vec<usize>,
    /// The clicks the server has not answered.
    clicked: Vec<(usize, u8)>,
    last: u64,
    pub opened: u64,
    /// The pane the rubix goes to, and what turns the other way.
    goal: Option<usize>,
    back: HashSet<usize>,
    /// What was clicked of what shines anyway, and whether the server answered.
    chosen: HashMap<usize, bool>,
    /// What the server sent since the slots were read.
    due: Vec<usize>,
}
impl Term {
    pub fn new(kind: Kind, container: i32, now: u64) -> Self {
        Self { kind, container, cells: vec![Cell::default(); kind.window()], left: Vec::new(), clicked: Vec::new(), last: 0, opened: now, goal: None, back: HashSet::new(), chosen: HashMap::new(), due: Vec::new() }
    }
    /// Slot `n` holds something new.
    pub fn put(&mut self, n: usize, cell: Cell) {
        if n >= self.cells.len() {
            return;
        }
        let black = cell.is_pane("black");
        self.cells[n] = cell;
        if n < self.kind.window() - 9 && !black {
            if let Some(at) = self.clicked.iter().position(|c| c.0 == n) {
                self.clicked.drain(..=at);
            }
            if let Some(answered) = self.chosen.get_mut(&n) {
                *answered = true;
            }
            self.solve(n);
        }
    }
    fn solve(&mut self, new: usize) {
        self.left = self.find(new);
        if is("solver.predict") {
            for n in 0..self.clicked.len() {
                self.expect(self.clicked[n].0);
            }
        }
    }
    fn find(&mut self, new: usize) -> Vec<usize> {
        let most = self.kind.window() - 9;
        let cells = &self.cells[..most];
        let among = |f: &dyn Fn(usize, &Cell) -> bool| (0..most).filter(|&n| f(n, &cells[n])).collect::<Vec<_>>();
        match self.kind {
            Kind::Panes => among(&|_, c| c.is_pane("red")),
            Kind::Numbers => {
                let mut all = among(&|_, c| c.is_pane("red"));
                all.sort_by_key(|&n| cells[n].count);
                all
            }
            Kind::Select(dye) => among(&|_, c| !c.is_pane("black") && !c.shines && DYES[dye].1.iter().any(|name| c.name.starts_with(name))),
            Kind::Starts(letter) => among(&|n, c| c.name.starts_with(letter) && self.chosen.get(&n) != Some(&true) && (!c.shines || SHINY.contains(&c.id.as_str()))),
            Kind::Melody => {
                let first = cells.iter().position(|c| c.is_pane("magenta"));
                let green = cells.iter().rposition(|c| c.is_pane("lime"));
                let clay = cells.iter().rposition(|c| c.id == "lime_terracotta");
                let mut all: Vec<usize> = green.into_iter().chain(first).chain(first.map(|n| n + 36)).collect();
                if let (Some(green), Some(first)) = (green, first) && green % 9 == first % 9 {
                    all.extend(clay);
                }
                all
            }
            Kind::Rubix => {
                let panes: Vec<(usize, usize)> = cells.iter().enumerate().filter_map(|(n, c)| Some((n, TURNS.iter().position(|t| Some(*t) == c.pane())?))).collect();
                let simple = choice("solver.rubix") == 1;
                let turns = |goal: usize| {
                    panes.iter().map(move |&(n, pane)| {
                        let ahead = (goal + 5 - pane) % 5;
                        (n, if ahead > 2 && !simple { ahead as i32 - 5 } else { ahead as i32 })
                    })
                };
                if new == 32 && self.goal.is_none() {
                    self.goal = (0..5).min_by_key(|&goal| turns(goal).map(|t| t.1.abs()).sum::<i32>());
                }
                let Some(goal) = self.goal else { return Vec::new() };
                let all: Vec<_> = turns(goal).filter(|t| t.1 != 0).collect();
                self.back = all.iter().filter(|t| t.1 < 0).map(|t| t.0).collect();
                all.iter().flat_map(|t| std::iter::repeat_n(t.0, t.1.unsigned_abs() as usize)).collect()
            }
        }
    }
    /// What a click on slot `n` is about to do.
    fn expect(&mut self, n: usize) {
        match self.kind {
            Kind::Numbers if !self.left.is_empty() => _ = self.left.remove(0),
            _ => {
                if let Some(at) = self.left.iter().position(|l| *l == n) {
                    self.left.remove(at);
                }
            }
        }
    }
    fn takes(&self, n: usize, right: bool) -> bool {
        match self.kind {
            Kind::Melody => [16, 25, 34].contains(&n),
            Kind::Numbers => self.left.first() == Some(&n),
            Kind::Rubix => self.left.contains(&n) && right == self.back.contains(&n),
            _ => self.left.contains(&n),
        }
    }
    /// The player clicks slot `n`: the button to send, if it is one to click.
    pub fn click(&mut self, n: usize, right: bool, now: u64) -> Option<u8> {
        let last = self.left[..] == [n] || self.kind == Kind::Melody && n == 34;
        if !self.takes(n, right) || last && now.saturating_sub(self.opened) < num("solver.protect") as u64 {
            return None;
        }
        let button = if right && self.kind == Kind::Rubix { RIGHT } else { MIDDLE };
        if let Kind::Starts(_) = self.kind {
            self.chosen.entry(n).or_insert(false);
        }
        self.clicked.push((n, button));
        self.last = now;
        if is("solver.predict") {
            self.expect(n);
        }
        Some(button)
    }
    /// Shows what the server has again once a click got no answer.
    pub fn follow(&mut self, now: u64) {
        if !self.clicked.is_empty() && now.saturating_sub(self.last) >= num("solver.timeout") as u64 {
            self.clicked.clear();
            self.solve(0);
        }
    }
    /// The colour of slot `n` and what is written on it.
    fn shown(&self, n: usize) -> Option<(u32, Option<String>)> {
        let place = self.left.iter().position(|l| *l == n)?;
        let (id, text) = match self.kind {
            Kind::Panes => ("solver.panes", None),
            Kind::Starts(_) => ("solver.starts", None),
            Kind::Select(_) => ("solver.select", None),
            Kind::Melody => (if matches!(n / 9, 0 | 4) { "solver.melodycolumn" } else { "solver.melodypointer" }, None),
            Kind::Numbers => {
                let id = ["solver.numbers1", "solver.numbers2", "solver.numbers3", "solver.numbers4"].get(place);
                let text = (10usize.saturating_sub(self.left.len()) + place + 1).to_string();
                return Some((id.map_or(0, |id| argb(id)), Some(text)));
            }
            Kind::Rubix => {
                let turns = self.left.iter().filter(|l| **l == n).count() as i32;
                let turns = if self.back.contains(&n) { -turns } else { turns };
                let id = match turns {
                    1 => "solver.rubix1",
                    2 => "solver.rubix2",
                    -1 | 4 => "solver.rubix3",
                    _ => "solver.rubix4",
                };
                (id, Some(turns.to_string()))
            }
        };
        Some((argb(id), text))
    }
}

/// Where a terminal is drawn, and how large.
pub struct Place {
    look: usize,
    at: [f32; 2],
    k: f32,
    gap: f32,
    kind: Kind,
}
impl Place {
    /// On a screen this large, whose GUI scale is `gui`; `look` is that of the solver.
    pub fn of(kind: Kind, look: usize, [w, h]: [f32; 2], gui: f32) -> Self {
        let gap = num("solver.gap") as f32;
        if look == CUSTOM {
            let [rows, columns, ..] = kind.grid();
            let k = num(if kind == Kind::Melody { "solver.melodysize" } else { "solver.size" }) as f32;
            let side = |n: usize| (n as f32 * (24.0 + gap) - gap) * k;
            return Self { look, at: [(w - side(columns)) / 2.0, (h - side(rows)) / 2.0], k, gap, kind };
        }
        let (wide, tall) = (176.0, 114.0 + (kind.window() / 9) as f32 * 18.0);
        let fits = (w / wide).min(h / tall);
        let asked = num("solver.scale") as f32;
        let k = if asked >= 6.0 { fits } else { fits.min(asked / gui.max(1.0)) };
        Self { look, at: [(w - wide * k) / 2.0, (h - tall * k) / 2.0], k, gap, kind }
    }
    /// The box of slot `n`, in pixels of the terminal.
    fn slot(&self, n: usize) -> Option<Rect> {
        let [row, column] = [n / 9, n % 9];
        if self.look == CUSTOM {
            let [rows, columns, top, left] = self.kind.grid();
            let (row, column) = (row.checked_sub(top)?, column.checked_sub(left)?);
            let step = 24.0 + self.gap;
            return (row < rows && column < columns).then(|| [column as f32 * step, row as f32 * step, 24.0, 24.0]);
        }
        let rows = self.kind.window() / 9;
        let y = match row {
            _ if row < rows => 18.0 + row as f32 * 18.0,
            _ if row < rows + 3 => row as f32 * 18.0 + 31.0,
            _ => row as f32 * 18.0 + 35.0,
        };
        Some([8.0 + column as f32 * 18.0, y, 16.0, 16.0])
    }
    /// The slot of the terminal under the pointer.
    pub fn aimed(&self, mouse: [f32; 2]) -> Option<usize> {
        let mouse = [(mouse[0] - self.at[0]) / self.k, (mouse[1] - self.at[1]) / self.k];
        (0..self.kind.window()).find(|&n| self.slot(n).is_some_and(|r| inside(if self.look == CUSTOM { r } else { [r[0] - 1.0, r[1] - 1.0, 18.0, 18.0] }, mouse)))
    }
}

/// A chest's window, as the game draws it, with `rows` of nine slots over the player's own.
fn chest(pen: &mut Pen, title: &str, rows: usize) {
    let (w, h) = (176.0, 114.0 + rows as f32 * 18.0);
    pen.rect([2.0, 0.0, w - 5.0, h], 0xFF00_0000);
    pen.rect([0.0, 2.0, w, h - 5.0], 0xFF00_0000);
    pen.rect([1.0, 1.0, w - 3.0, h - 3.0], WHITE);
    pen.rect([3.0, 3.0, w - 4.0, h - 4.0], 0xFF55_5555);
    pen.rect([3.0, 3.0, w - 6.0, h - 6.0], 0xFFC6_C6C6);
    pen.text_at(title, [8.0, 6.0], 0xFF40_4040, 1.0, false);
    pen.text_at("Inventory", [8.0, h - 94.0], 0xFF40_4040, 1.0, false);
}
/// Draws an open terminal; `look` is that of the solver, none for the items alone.
pub fn draw_term(pen: &mut Pen, term: &Term, place: &Place, look: Option<usize>, title: &str) {
    let melody = term.kind == Kind::Melody;
    let written = argb(if term.kind == Kind::Numbers { "solver.numberstext" } else { "solver.rubixtext" });
    let mouse = pen.mouse;
    pen.moved(place.at, place.k, |pen| {
        if look == Some(CUSTOM) {
            let [rows, columns, ..] = term.kind.grid();
            let side = |n: usize| n as f32 * (24.0 + place.gap) - place.gap + 4.0;
            let round = num("solver.round") as f32;
            pen.round([-2.0, -2.0, side(columns), side(rows)], round, argb("solver.back"));
            for n in 0..term.kind.window() {
                let Some(rect) = place.slot(n) else { continue };
                let still = || (melody && !matches!(n / 9, 0 | 4) && n % 9 != 6).then(|| (argb("solver.melodyback"), None));
                let Some((tint, text)) = term.shown(n).or_else(still) else { continue };
                pen.round(rect, round, tint);
                if let Some(text) = text {
                    pen.middle(&text, [rect[0] + 12.0, rect[1] + 8.0], written, 1.0);
                }
            }
            return;
        }
        let window = term.kind.window();
        chest(pen, title, window / 9);
        for n in 0..term.cells.len().max(window) {
            let Some(rect) = place.slot(n) else { continue };
            let [x, y, ..] = rect;
            pen.rect([x - 1.0, y - 1.0, 17.0, 17.0], 0xFF37_3737);
            pen.rect([x, y, 17.0, 17.0], WHITE);
            pen.rect(rect, 0xFF8B_8B8B);
        }
        if look == Some(ODIN) {
            pen.rect([7.0, 16.0, 162.0, 114.0 + (window / 9) as f32 * 18.0 - 112.0], argb("solver.back"));
        }
        for n in 0..term.cells.len() {
            let Some(rect) = place.slot(n) else { continue };
            let [x, y, ..] = rect;
            let shown = (n < window && look.is_some()).then(|| term.shown(n)).flatten();
            if let Some((tint, text)) = shown {
                pen.rect(rect, tint);
                if let Some(text) = text {
                    pen.middle(&text, [x + 8.0, y + 4.0], written, 1.0);
                }
            } else if (look != Some(ODIN) || n >= window) && let Some(stack) = &term.cells[n].stack {
                pen.item(stack, [x, y], 16.0);
                if term.cells[n].count > 1 {
                    let count = term.cells[n].count.to_string();
                    pen.text(&count, [x + 17.0 - pen.width(&count), y + 9.0], WHITE);
                }
            }
        }
        if let Some(rect) = place.aimed(mouse).and_then(|n| place.slot(n)) {
            pen.rect(rect, rgba(255, 255, 255, 96));
        }
    });
}

/// A click owed to a menu of the game.
#[derive(Clone, Copy, Debug)]
struct Owed {
    container: i32,
    slot: usize,
    button: u8,
}
#[derive(Default)]
pub struct Terms {
    pub open: Option<Term>,
    owed: Vec<Owed>,
    /// The terminals, devices and levers of the section, and whether its gate is down.
    pub done: [u32; 3],
    gate: bool,
}
/// Whether something waits for the next frame.
static WAITS: AtomicBool = AtomicBool::new(false);

/// The terminal the solver takes care of.
pub fn covers(w: &World) -> Option<&Term> {
    let term = w.all.terms.open.as_ref().filter(|_| !w.menu.is_empty() && on("solver"))?;
    (term.kind != Kind::Melody || !is("solver.nomelody")).then_some(term)
}
fn scale_of(host: &dyn ClientHost) -> f32 {
    host.gui_scale().unwrap_or(2) as f32
}
/// Draws the terminal in the place of its menu; false when there is none.
pub fn draw(pen: &mut Pen, w: &World) -> bool {
    let Some(term) = covers(w) else { return false };
    let size = pen.size();
    let look = choice("solver.look");
    pen.down([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    draw_term(pen, term, &Place::of(term.kind, look, size, scale_of(pen.host)), Some(look), &w.menu);
    true
}
/// The player presses a button of the mouse over a terminal, or a key a slot answers to.
pub fn press(w: &mut World, host: &dyn ClientHost, mouse: [f32; 2], right: bool, size: [f32; 2]) {
    let Some(kind) = covers(w).map(|t| t.kind) else { return };
    let Some(slot) = Place::of(kind, choice("solver.look"), size, scale_of(host)).aimed(mouse) else { return };
    let now = host.millis();
    let terms = &mut w.all.terms;
    if let Some(term) = &mut terms.open && let Some(button) = term.click(slot, right, now) {
        terms.owed.push(Owed { container: term.container, slot, button });
        WAITS.store(true, Relaxed);
    }
}
/// The body of a click no slot changes by, as the game sends a middle one.
fn body(container: i32, state: i32, slot: usize, button: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let varint = |mut n: u32, out: &mut Vec<u8>| {
        while n > 127 {
            out.push(n as u8 | 128);
            n >>= 7;
        }
        out.push(n as u8);
    };
    varint(container as u32, &mut out);
    varint(state as u32, &mut out);
    out.extend((slot as i16).to_be_bytes());
    // A middle click clones, any other picks up; nothing changes and nothing is carried.
    out.extend([button, if button == MIDDLE { 3 } else { 0 }, 0, 0]);
    out
}
/// Before each frame: the clicks go, and what the server sent is read.
pub fn frame(host: &mut dyn ClientHost) {
    if !WAITS.load(Relaxed) {
        return;
    }
    let Some(mut w) = crate::world::free() else { return };
    WAITS.store(false, Relaxed);
    let terms = &mut w.all.terms;
    let owed = std::mem::take(&mut terms.owed);
    let menu = host.screen_menu();
    if let (Some(term), Some(menu)) = (&mut terms.open, menu) && menu.container_id(host) == Some(term.container) {
        for n in std::mem::take(&mut term.due) {
            let cell = menu.slot(host, n).flatten().map(|stack| Cell::of(host, stack)).unwrap_or_default();
            if term.cells.len() <= n {
                term.cells.resize_with(n + 1, Cell::default);
            }
            term.put(n, cell);
        }
    }
    drop(w);
    for Owed { container, slot, button } in owed {
        let Some(menu) = menu.filter(|m| m.container_id(host) == Some(container)) else { continue };
        let state = menu.state_id(host).unwrap_or(0);
        if let Ok(id) = Identifier::parse("minecraft:container_click") {
            let _ = host.send_packet(ServerboundPlayPacket::new(id, body(container, state, slot, button)));
        }
    }
}
pub fn read(w: &mut World, host: &dyn ClientHost, name: &str, body: &[u8]) {
    match name {
        "open_screen" => {
            let container = Body(body).varint().unwrap_or(0);
            w.all.terms.open = Kind::titled(w.menu.trim()).filter(|_| w.dungeon).map(|kind| Term::new(kind, container, host.millis()));
        }
        "container_close" => w.all.terms.open = None,
        "container_set_content" | "container_set_slot" => {
            let Some(term) = &mut w.all.terms.open else { return };
            let mut body = Body(body);
            if body.varint() != Some(term.container) {
                return;
            }
            body.varint();
            if name == "container_set_slot" {
                term.due.extend(body.take::<2>().map(|n| i16::from_be_bytes(n)).and_then(|n| usize::try_from(n).ok()).filter(|n| *n < 100));
            } else {
                term.due.extend(0..term.kind.window() + 36);
            }
            WAITS.store(true, Relaxed);
        }
        _ => {}
    }
}

/// How many terminals each section has.
const COUNTS: [u32; 4] = [4, 5, 4, 4];
pub fn hear(w: &mut World, _: &dyn ClientHost, what: &What) {
    let (now, closed) = (w.now, w.menu.is_empty());
    let terms = &mut w.all.terms;
    match what {
        What::Tick => {
            if closed {
                terms.open = None;
            }
            if let Some(term) = &mut terms.open {
                term.follow(now);
            }
        }
        What::Left => *terms = Terms::default(),
        What::Section(n) => {
            terms.done = [0; 3];
            terms.gate = *n == 4;
        }
        What::Task { task, .. } => {
            terms.done[match task {
                Task::Terminal => 0,
                Task::Lever => 1,
                Task::Device => 2,
            }] += 1;
        }
        What::Said(_, said) if said == "The gate has been destroyed!" => terms.gate = true,
        _ => {}
    }
}

pub const HUDS: &[Element] = &[element("termdisplay", "Terminal Display", [600.0, 250.0], || on("termdisplay"), display)];
fn display(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let terms = &w.all.terms;
    let (done, most, gate) = match w.section {
        _ if sample => ([3, 2, 1], 4, false),
        n @ 1..=4 if w.phase == 3 => (terms.done, COUNTS[usize::from(n) - 1], terms.gate),
        _ => return None,
    };
    let sign = |yes: bool| if yes { ("§a", "§l✔") } else { ("§c", "§l✘") };
    let shade = |n: u32, most: u32| if n == 0 { "§c" } else if n >= most { "§a" } else { "§e" };
    let lines = if is("termdisplay.simple") {
        vec![format!("{}{}/{}", sign(gate).0, done.iter().sum::<u32>(), most + 3)]
    } else {
        let (device, gate) = (sign(done[2] > 0), sign(gate));
        vec![
            format!("{}Terms: {}/{most}", shade(done[0], most), done[0]),
            format!("{}Levers: {}/2", shade(done[1], 2), done[1]),
            format!("{0}Device: {0}{1}", device.0, device.1),
            format!("{0}Gate: {0}{1}", gate.0, gate.1),
        ]
    };
    let wide = lines.iter().map(|l| pen.width(l)).fold(0.0, f32::max);
    for (n, line) in lines.iter().enumerate() {
        pen.text(line, [0.0, n as f32 * HEIGHT], WHITE);
    }
    Some([wide, lines.len() as f32 * HEIGHT])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone, drawn, picture};

    fn cell(id: &str, count: u32) -> Cell {
        Cell { id: id.into(), name: id.replace('_', " "), count, ..Cell::default() }
    }
    fn filled(kind: Kind, with: impl Fn(usize) -> Option<Cell>) -> Term {
        let mut term = Term::new(kind, 1, 0);
        for n in 0..kind.window() {
            term.put(n, with(n).unwrap_or_else(|| cell("black_stained_glass_pane", 1)));
        }
        term
    }
    fn within(kind: Kind, n: usize) -> bool {
        let [rows, columns, top, left] = kind.grid();
        (top..top + rows).contains(&(n / 9)) && (left..left + columns).contains(&(n % 9))
    }

    #[test]
    fn windows_are_known_by_their_titles() {
        for kind in [Kind::Panes, Kind::Rubix, Kind::Numbers, Kind::Starts('b'), Kind::Select(8), Kind::Melody] {
            assert_eq!(Kind::titled(&kind.title()), Some(kind));
        }
        assert_eq!(Kind::titled("Select all the LIGHT BLUE items!"), Some(Kind::Select(3)));
        assert_eq!(Kind::titled("Large Chest"), None);
    }
    #[test]
    fn numbers_go_in_order_and_come_back_unanswered() {
        let _alone = alone();
        let mut term = filled(Kind::Numbers, |n| within(Kind::Numbers, n).then(|| cell("red_stained_glass_pane", if n < 18 { n as u32 - 10 } else { n as u32 - 14 })));
        assert_eq!(term.left, [11, 12, 13, 14, 15, 20, 21, 22, 23, 24]);
        assert_eq!(term.click(12, false, 1000), None);
        assert_eq!(term.click(11, false, 1000), Some(MIDDLE));
        assert_eq!(term.click(12, false, 1010), Some(MIDDLE), "predicted");
        assert_eq!(term.left[0], 13);
        term.put(11, cell("lime_stained_glass_pane", 1));
        assert_eq!(term.left[0], 13, "the second click still is on its way");
        term.follow(1700);
        assert_eq!(term.left[0], 12, "it got lost");
        assert_eq!(term.shown(12), Some((0xFF55_FF55, Some("2".into()))));
    }
    #[test]
    fn rubix_turns_the_shorter_way() {
        let _alone = alone();
        let mut term = filled(Kind::Rubix, |n| within(Kind::Rubix, n).then(|| cell(&format!("{}_stained_glass_pane", if n == 12 { "blue" } else if n == 13 { "red" } else { "orange" }), 1)));
        assert_eq!(term.goal, Some(0));
        assert_eq!(term.left, [12, 12, 13].map(|n| n), "blue needs two back or two on");
        assert_eq!(term.click(13, true, 1000), None, "red goes on to orange");
        assert_eq!(term.click(13, false, 1000), Some(MIDDLE));
        assert_eq!(term.shown(12).unwrap().1.as_deref(), Some("2"));
    }
    #[test]
    fn letters_and_colours() {
        let _alone = alone();
        let mut term = filled(Kind::Starts('n'), |n| Some(cell(match n { 10 => "nether_star", 11 => "name_tag", 12 => "stone", _ => return None }, 1)));
        assert_eq!(term.left, [10, 11]);
        assert_eq!(term.click(10, false, 100), Some(MIDDLE));
        term.put(10, Cell { shines: true, ..cell("nether_star", 1) });
        assert_eq!(term.left, [11], "a star shines anyway, but was clicked");
        assert_eq!(term.click(11, false, 200), None, "too soon for the last");
        assert_eq!(term.click(11, false, 400), Some(MIDDLE));
        let term = filled(Kind::Select(11), |n| Some(cell(match n { 10 => "blue_wool", 11 => "lapis_lazuli", 12 => "light_blue_wool", _ => return None }, 1)));
        assert_eq!(term.left, [10, 11]);
    }
    #[test]
    fn melody_shows_its_column() {
        let _alone = alone();
        let mut term = filled(Kind::Melody, |n| {
            Some(cell(match n { 3 | 39 => "magenta_stained_glass_pane", 12 => "lime_stained_glass_pane", 16 => "lime_terracotta", 25 | 34 => "red_terracotta", 10..=14 => "red_stained_glass_pane", _ => return None }, 1))
        });
        assert_eq!(term.left, [12, 3, 39, 16]);
        assert_eq!(term.click(34, false, 100), None, "guarded");
        assert_eq!(term.click(16, false, 100), Some(MIDDLE));
    }
    #[test]
    fn every_look_answers_where_it_is_drawn() {
        let _alone = alone();
        let term = filled(Kind::Numbers, |n| within(Kind::Numbers, n).then(|| cell("red_stained_glass_pane", if n < 18 { n as u32 - 10 } else { n as u32 - 14 })));
        for (look, name) in ["term_odin", "term_normal", "term_custom"].iter().enumerate() {
            let place = Place::of(term.kind, look, [960.0, 540.0], 2.0);
            let [x, y, w, _] = place.slot(21).unwrap();
            let at = [place.at[0] + (x + w / 2.0) * place.k, place.at[1] + (y + w / 2.0) * place.k];
            assert_eq!(place.aimed(at), Some(21));
            let log = drawn([960.0, 540.0], &Fake::default(), |pen| draw_term(pen, &term, &place, Some(look), &term.kind.title()));
            assert!(log.contains("\t10\t"), "the tenth is numbered");
            picture(name, &log);
        }
    }
    #[test]
    fn clicks_read_as_the_game_reads_them() {
        assert_eq!(body(3, 300, 11, MIDDLE), [3, 0xAC, 2, 0, 11, 2, 3, 0, 0]);
    }
    #[test]
    fn the_section_is_counted() {
        let (mut w, host) = (World::default(), Fake::default());
        hear(&mut w, &host, &What::Section(2));
        hear(&mut w, &host, &What::Task { section: 2, task: Task::Lever, who: "Bob".into() });
        assert_eq!(w.all.terms.done, [0, 1, 0]);
        w.phase = 3;
        w.section = 2;
        let log = drawn([960.0, 540.0], &host, |pen| assert!(display(pen, &w, false).is_some()));
        assert!(log.contains("1/8"));
    }
}
