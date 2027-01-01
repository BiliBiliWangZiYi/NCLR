//! The puzzles of the Catacombs, each solved as NoammAddons does, with its solutions.
use crate::compat::ClientCompat as _;

use crate::cfg::{Cat, Feature, argb, choice, color, feature, head, is, key, keyed, num, on, pick, slide, toggle};
use crate::hud::{Element, element};
use crate::json::Json;
use crate::mark::{Marks, Style};
use crate::pen::{HEIGHT, Pen, faded};
use crate::rooms::{Block, Blocks, Point, Room, State, is_air, place, turned};
use crate::text::{cut, number, plain};
use crate::wire::Body;
use crate::world::{Ground, Near, Target, What, World, block_of, far, middle};
use mod_api::ClientHost;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

pub const FEATURES: &[Feature] = &[feature(
    Cat::Dungeon,
    "puzzles",
    "Puzzle Solvers",
    ["Shows the solution of each puzzle.", "Montre la solution de chaque énigme."],
    &[
        head("Blaze"),
        toggle("puzzles.blaze", "Blaze Solver", true),
        toggle("puzzles.blaze_done", "Blaze Done Message", false).tip("Tells the party when you finish the Blaze puzzle.", "Prévient l'équipe quand vous finissez l'énigme des Blazes.").on("puzzles.blaze"),
        slide("puzzles.blaze_count", "Blazes to Highlight", 3.0, 1.0, 10.0, 1.0, "").on("puzzles.blaze"),
        color("puzzles.blaze_first", "First Blaze", 0xFF00_FF00, false).on("puzzles.blaze"),
        color("puzzles.blaze_second", "Second Blaze", 0xFFFF_FF00, false).on("puzzles.blaze"),
        color("puzzles.blaze_third", "Other Blazes", 0xFFFF_0000, false).on("puzzles.blaze"),
        color("puzzles.blaze_line", "Line Color", 0xFFFF_FFFF, false).on("puzzles.blaze"),
        head("Boulder"),
        toggle("puzzles.boulder", "Boulder Solver", true),
        toggle("puzzles.boulder_all", "Show All Moves", true).on("puzzles.boulder"),
        color("puzzles.boulder_click", "Button Color", 0x64FF_0000, true).on("puzzles.boulder"),
        head("Creeper Beam"),
        toggle("puzzles.creeper", "Creeper Beam Solver", true),
        toggle("puzzles.creeper_lines", "Render Lines", true).on("puzzles.creeper"),
        head("Quiz"),
        toggle("puzzles.quiz", "Quiz Solver", true),
        pick("puzzles.quiz_show", "Answer Display", 2, &["Message", "Highlight", "Both"])
            .tip("Tells the right answer in the chat, colours the answers there, or both.", "Dit la bonne réponse dans le chat, y colore les réponses, ou les deux.")
            .on("puzzles.quiz"),
        color("puzzles.quiz_color", "Answer Color", 0x8000_FFFF, true).on("puzzles.quiz"),
        toggle("puzzles.quiz_timer", "Quiz Timer", true).tip("Only while you are in the room, or when you were the first in it.", "Seulement quand vous êtes dans la salle, ou si vous y êtes entré en premier.").on("puzzles.quiz"),
        toggle("puzzles.quiz_block", "Block Wrong Answers", false).tip("Refuses the clicks on a wrong answer. Sneak to click anyway.", "Refuse les clics sur une mauvaise réponse. Accroupissez-vous pour cliquer quand même.").on("puzzles.quiz"),
        head("Teleport Maze"),
        toggle("puzzles.maze", "Teleport Maze Solver", true),
        toggle("puzzles.maze_line", "Maze Tracer", true).tip("A line to the next pad.", "Une ligne vers le prochain téléporteur.").on("puzzles.maze"),
        color("puzzles.maze_right", "Correct Pad Color", 0xFF00_FF00, true).on("puzzles.maze"),
        color("puzzles.maze_wrong", "Wrong Pad Color", 0xFFFF_0000, true).on("puzzles.maze"),
        head("Three Weirdos"),
        toggle("puzzles.weirdos", "Three Weirdos Solver", true),
        toggle("puzzles.weirdos_block", "Block Wrong Chests", false).tip("Refuses the clicks on a wrong chest.", "Refuse les clics sur un mauvais coffre.").on("puzzles.weirdos"),
        color("puzzles.weirdos_right", "Correct Chest Color", 0xFF00_FF00, true).on("puzzles.weirdos"),
        color("puzzles.weirdos_wrong", "Wrong Chest Color", 0xFFFF_0000, true).on("puzzles.weirdos"),
        head("Tic Tac Toe"),
        toggle("puzzles.tic", "Tic Tac Toe Solver", true),
        toggle("puzzles.tic_block", "Prevent Miss Click", false).on("puzzles.tic"),
        color("puzzles.tic_color", "Highlight Color", 0xFF00_FF00, true).on("puzzles.tic"),
        head("Water Board"),
        toggle("puzzles.water", "Water Board Solver", true),
        color("puzzles.water_now", "Click Color", 0xFF00_FF00, false).on("puzzles.water"),
        color("puzzles.water_next", "Next Click Color", 0xFFFF_FF00, false).on("puzzles.water"),
        key("puzzles.water_again", "Recalculate Key", "").tip("Finds a new way from the levers and doors as they are, when someone clicked the wrong ones. /de water does the same.", "Cherche un nouvel itinéraire depuis l'état des leviers et des portes, quand quelqu'un s'est trompé. /de water fait pareil.").on("puzzles.water"),
        head("Ice Fill"),
        toggle("puzzles.fill", "Ice Fill Solver", true),
        color("puzzles.fill_color", "Ice Fill Line Color", 0xFF00_FF00, false).on("puzzles.fill"),
        head("Ice Path"),
        toggle("puzzles.path", "Ice Path Solver", true),
        color("puzzles.path_now", "Next Segment Color", 0xFF00_FF00, false).on("puzzles.path"),
        color("puzzles.path_next", "Segments Color", 0xFFFF_0000, false).on("puzzles.path"),
    ],
)];
pub const HUDS: &[Element] = &[element("quiz", "Quiz Timer", [480.0, 200.0], || runs("puzzles.quiz") && is("puzzles.quiz_timer"), quiz_hud).centred().sized(3.0)];
fn runs(id: &str) -> bool {
    on("puzzles") && is(id)
}

/// A move of the boulders: what goes, where to click for it.
type Boulder = [Block; 2];
static BOULDERS: LazyLock<Json> = LazyLock::new(|| Json::parse(include_str!("../assets/dungeon/data/boulder_solutions.json")).unwrap_or(Json::Null));
static BEAMS: LazyLock<Vec<[Block; 2]>> = LazyLock::new(|| {
    let all = Json::parse(include_str!("../assets/dungeon/data/creeper_beam_solutions.json")).unwrap_or(Json::Null);
    let point = |json: &Json| -> Block { std::array::from_fn(|n| json.items().get(n).and_then(Json::number).unwrap_or(0.0) as i32) };
    all.items().iter().filter_map(|pair| Some([point(pair.items().first()?), point(pair.items().get(1)?)])).collect()
});
static QUIZ: LazyLock<Vec<(String, Vec<String>)>> = LazyLock::new(|| {
    let Some(Json::Map(all)) = Json::parse(include_str!("../assets/dungeon/data/quiz_solutions.json")) else { return Vec::new() };
    all.into_iter().map(|(asked, said)| (asked, said.items().iter().filter_map(Json::text).map(str::to_owned).collect())).collect()
});
static WATER: LazyLock<Json> = LazyLock::new(|| Json::parse(include_str!("../assets/dungeon/data/water_solutions.json")).unwrap_or(Json::Null));
/// Read ahead of the first dungeon.
pub fn prepare() {
    let _ = (&*BOULDERS, BEAMS.len(), QUIZ.len(), &*WATER);
}

struct Pad {
    at: Block,
    cell: usize,
    turn: f64,
    wrong: bool,
}
#[derive(Default)]
struct Quiz {
    stage: u8,
    until: u64,
    answers: Vec<String>,
    /// Which of the three buttons is right.
    right: Option<usize>,
    /// The line to tell, and when.
    tell: Option<(u64, String)>,
}
#[derive(Default)]
struct Tic {
    known: usize,
    best: Vec<Block>,
}
#[derive(Default)]
struct Path {
    walls: Option<Vec<bool>>,
    last: Option<[i32; 2]>,
    ways: Vec<[Point; 2]>,
}
#[derive(Default)]
struct Water {
    levers: Vec<Lever>,
    started: Option<u64>,
    redo: Redo,
    /// Where water was when last looked at, and since when.
    still: (Vec<Block>, u64),
    /// Another way was offered.
    offered: bool,
    /// When the player last clicked a lever.
    last: u64,
}
/// How far the search for another way is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Redo {
    #[default]
    No,
    /// The water has to be closed.
    Close,
    /// It has to run out.
    Drain,
    /// The way is one found anew.
    Found,
}
#[derive(Debug, PartialEq)]
enum Told {
    Offer,
    Close,
    Found,
    Open,
}
struct Lever {
    water: bool,
    at: Block,
    times: Vec<f64>,
    clicked: usize,
}
#[derive(Default)]
pub struct Puzzles {
    blazes: Vec<(u32, i64)>,
    blaze_last: usize,
    boulders: Option<Vec<Boulder>>,
    beams: Vec<[Block; 2]>,
    quiz: Quiz,
    /// The player was the first in the room of the quiz.
    opened: bool,
    pads: Vec<Pad>,
    /// What the pads left suggest, the nearest to where one looked first.
    order: Vec<usize>,
    chest: Option<Block>,
    chests: Vec<Block>,
    tic: Tic,
    water: Water,
    path: Path,
    /// The room the ice was asked for.
    ice: Option<usize>,
}

/// The place of a room of one tile, `at` from its middle, its marks turned by `more` besides.
fn spot(room: &Room, [x, y, z]: Block, more: i32) -> Block {
    let [cx, cz] = place(room.main);
    let [x, y, z] = turned([x, y, z], 360 - room.turn + more);
    [x + cx, y, z + cz]
}
fn quiz_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let quiz = &w.all.puzzles.quiz;
    let own = w.all.puzzles.opened || w.inside("Quiz").is_some();
    let (stage, left) = if w.clearing() && own && quiz.stage > 0 && quiz.until > w.beat { (quiz.stage, quiz.until - w.beat) } else { sample.then_some((1, 200))? };
    let text = format!("§dQuiz §7(§f{stage}/3§7): §b{}s", cut(left as f64 / 20.0, 1));
    pen.middle(&text, [0.0; 2], 0xFFFF_FFFF, 1.0);
    Some([pen.width(&text), HEIGHT])
}

pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Left | What::Boss => {
            w.all.puzzles = Puzzles::default();
            FRAMES.lock().unwrap_or_else(PoisonError::into_inner).clear();
            #[cfg(target_arch = "wasm32")]
            {
                *ICE_JOB.lock().unwrap_or_else(PoisonError::into_inner) = None;
            }
        }
        _ if !w.clearing() || !on("puzzles") => {}
        What::Room { to, .. } => {
            // Begun anew at each visit, but for the quiz and the water, which go on without one.
            let old = std::mem::take(&mut w.all.puzzles);
            let first = w.grid.rooms.get(*to).is_some_and(|r| r.data.name == "Quiz" && matches!(w.grid.state(r), State::Undiscovered | State::Unopened));
            w.all.puzzles = Puzzles { quiz: old.quiz, opened: old.opened || first, water: old.water, blaze_last: 10, ..Puzzles::default() };
        }
        What::Tick => {
            if w.room().is_some_and(|r| r.corner.is_some())
                && let Some(ground) = Ground::of(host)
            {
                follow(w, &ground);
            }
        }
        What::Beat => {
            let quiz = &mut w.all.puzzles.quiz;
            if quiz.tell.as_ref().is_some_and(|t| w.beat >= t.0)
                && let Some((_, line)) = quiz.tell.take()
            {
                w.out.tell(line);
            }
        }
        What::State { room, new, .. } => match w.grid.rooms[*room].data.name.as_str() {
            "Creeper Beams" if *new == State::Green => w.all.puzzles.beams.clear(),
            "Three Weirdos" if *new == State::Discovered => (w.all.puzzles.chest, w.all.puzzles.chests) = (None, Vec::new()),
            _ => {}
        },
        What::Said(_, said) => {
            if is("puzzles.quiz") {
                hear_quiz(w, said);
            }
            if is("puzzles.weirdos") {
                hear_weirdos(w, said);
            }
        }
        What::Use { at, name } => used(w, *at, name, host),
        _ => {}
    }
}
fn follow(w: &mut World, ground: &Ground) {
    let mut all = std::mem::take(&mut w.all.puzzles);
    let slow = w.ticks % 10 == 0;
    if let Some(room) = w.room() {
        match room.data.name.as_str() {
            name if name.contains("Blaze") && is("puzzles.blaze") => {
                all.blazes = blazes(&w.near, name == "Lower Blaze");
                let last = std::mem::replace(&mut all.blaze_last, all.blazes.len());
                if last == 1 && all.blazes.is_empty() && is("puzzles.blaze_done") {
                    w.out.party("Blaze Done!");
                }
                for (n, (id, _)) in all.blazes.iter().take(num("puzzles.blaze_count") as usize).enumerate() {
                    w.glow.push((*id, argb(["puzzles.blaze_first", "puzzles.blaze_second", "puzzles.blaze_third"][n.min(2)])));
                }
            }
            "Boulder" if slow && all.boulders.is_none() && is("puzzles.boulder") => all.boulders = boulders(ground, room),
            "Creeper Beams" if slow && all.beams.is_empty() && is("puzzles.creeper") && w.grid.state(room) != State::Green => all.beams = beams(ground, room),
            "Teleport Maze" if slow && all.pads.is_empty() && is("puzzles.maze") => all.pads = pads(ground, room),
            "Tic Tac Toe" if w.ticks % 3 == 0 && is("puzzles.tic") => tic(&mut all.tic, ground, room, &w.near),
            "Water Board" if slow && is("puzzles.water") => {
                let powered = |at: Block| ground.property(at, "powered").as_deref() == Some("true");
                let told = flow(&mut all.water, ground, room, &powered, w.beat);
                match told {
                    None => {}
                    Some(Told::Offer) => w.out.links.push(("&bDungeon Explorer &8»&r &eDoors are still closed. &a&l[Recalculate]".into(), "/de water".into())),
                    Some(Told::Close) => w.out.tell("&eDoors are still closed: turn the water off for the next part."),
                    Some(Told::Found) => w.out.tell("&aNew way found: flip the levers marked CLICK, the water last."),
                    Some(Told::Open) => w.out.tell("&aAll the doors are open."),
                }
            }
            "Ice Path" if is("puzzles.path") => ice_path(&mut all.path, ground, room, &w.near),
            "Ice Fill" if slow && all.ice.is_none() && is("puzzles.fill") => {
                let boards = boards(ground, room);
                if boards.len() == 3 && !ice_busy() {
                    all.ice = Some(room.main);
                    *ICE.lock().unwrap_or_else(PoisonError::into_inner) = (None, Vec::new());
                    let main = room.main;
                    #[cfg(target_arch = "wasm32")]
                    start_ice_steps(boards, main);
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        // Off the game's thread: some take a while.
                        std::thread::spawn(move || {
                            let paths: Vec<Vec<Block>> = boards.iter().map(Board::solve).collect();
                            *ICE.lock().unwrap_or_else(PoisonError::into_inner) = (Some(main), paths);
                        });
                    }
                }
            }
            _ => {}
        }
    }
    w.all.puzzles = all;
    #[cfg(target_arch = "wasm32")]
    step_ice();
}

fn ice_busy() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        return ICE_JOB.lock().unwrap_or_else(PoisonError::into_inner).is_some();
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

#[cfg(target_arch = "wasm32")]
static ICE_JOB: Mutex<Option<IceJob>> = Mutex::new(None);

#[cfg(target_arch = "wasm32")]
struct IceJob {
    boards: std::collections::VecDeque<Board>,
    paths: Vec<Vec<Block>>,
    main: usize,
    search: Option<FillSearch>,
    done: bool,
}

#[cfg(target_arch = "wasm32")]
fn start_ice_steps(boards: Vec<Board>, main: usize) {
    *ICE_JOB.lock().unwrap_or_else(PoisonError::into_inner) = Some(IceJob {
        boards: boards.into(),
        paths: Vec::new(),
        main,
        search: None,
        done: false,
    });
}

/// Budgeted, explicit-stack search so wasm never blocks the game thread on DFS.
#[cfg(target_arch = "wasm32")]
struct FillFrame {
    at: usize,
    last: Option<usize>,
    turned: bool,
    cost: u32,
    kids: std::vec::IntoIter<(usize, usize, usize)>,
    /// Node pushed onto `way`/`seen` on entry; `None` for the root frame.
    entered: Option<usize>,
}

#[cfg(target_arch = "wasm32")]
struct FillSearch {
    board: Board,
    all: u128,
    seen: u128,
    way: Vec<usize>,
    best: Option<Vec<usize>>,
    cost: u32,
    left: u32,
    first: bool,
    stack: Vec<FillFrame>,
}

#[cfg(target_arch = "wasm32")]
fn fill_children(board: &Board, at: usize, last: Option<usize>, seen: u128) -> std::vec::IntoIter<(usize, usize, usize)> {
    let mut next: Vec<(usize, usize, usize)> = (0..4)
        .filter_map(|way| board.beside[at][way].filter(|to| (seen >> *to) & 1 == 0).map(|to| (board.beside[to].iter().flatten().filter(|n| (seen >> **n) & 1 == 0).count(), way, to)))
        .collect();
    next.sort_by_key(|(ways, way, _)| (*ways, Some(*way) != last));
    next.into_iter()
}

#[cfg(target_arch = "wasm32")]
impl FillSearch {
    fn root_frame(&self) -> FillFrame {
        FillFrame {
            at: self.board.from,
            last: None,
            turned: false,
            cost: 0,
            kids: fill_children(&self.board, self.board.from, None, self.seen),
            entered: None,
        }
    }

    fn new(board: Board) -> Self {
        let all = if board.at.len() == 128 { u128::MAX } else { (1u128 << board.at.len()) - 1 };
        let mut search = Self {
            board,
            all,
            seen: 0,
            way: Vec::new(),
            best: None,
            cost: u32::MAX,
            left: 20_000_000,
            first: true,
            stack: Vec::new(),
        };
        search.reset_pass(true);
        search
    }

    fn reset_pass(&mut self, first: bool) {
        self.first = first;
        self.left = if first { 20_000_000 } else { 4_000_000 };
        self.seen = 1 << self.board.from;
        self.way.clear();
        self.way.push(self.board.from);
        self.stack.clear();
        self.stack.push(self.root_frame());
    }

    fn leave_top(&mut self) {
        if let Some(frame) = self.stack.pop()
            && let Some(entered) = frame.entered
        {
            self.way.pop();
            self.seen &= !(1 << entered);
        }
    }

    /// Runs at most `budget` loop steps; returns true once both passes are finished.
    fn step(&mut self, budget: usize) -> bool {
        for _ in 0..budget {
            if self.stack.is_empty() || self.left == 0 {
                if self.first {
                    self.reset_pass(false);
                    continue;
                }
                return true;
            }
            if self.seen == self.all {
                if self.at_top_to() {
                    self.cost = self.stack.last().map_or(self.cost, |f| f.cost);
                    self.best = Some(self.way.clone());
                    if self.first {
                        self.reset_pass(false);
                        continue;
                    }
                }
                self.leave_top();
                continue;
            }
            if self.board.to == self.stack.last().map_or(usize::MAX, |f| f.at) {
                self.leave_top();
                continue;
            }
            let mut descended = false;
            let depth = self.stack.len() - 1;
            while let Some((_, way, to)) = self.stack[depth].kids.next() {
                let last = self.stack[depth].last;
                let turned = self.stack[depth].turned;
                let cost = self.stack[depth].cost;
                let turns = last.is_some_and(|l| l != way);
                let mut next_cost = cost;
                if turns {
                    next_cost += 1
                        + if last.is_some_and(|l| self.board.beside[self.stack[depth].at][l].is_some()) { 5 } else { 0 }
                        + if turned { 2 } else { 0 };
                }
                if next_cost >= self.cost || self.left == 0 {
                    continue;
                }
                self.seen |= 1 << to;
                self.way.push(to);
                if self.open(to) {
                    let kids = fill_children(&self.board, to, Some(way), self.seen);
                    self.stack.push(FillFrame { at: to, last: Some(way), turned: turns, cost: next_cost, kids, entered: Some(to) });
                    descended = true;
                    break;
                }
                self.way.pop();
                self.seen &= !(1 << to);
            }
            if !descended && self.stack.len() == depth + 1 {
                self.leave_top();
            }
        }
        false
    }

    fn at_top_to(&self) -> bool {
        self.stack.last().is_some_and(|f| f.at == self.board.to)
    }

    fn open(&self, at: usize) -> bool {
        let free = self.all & !self.seen;
        if free == 0 {
            return true;
        }
        let (mut met, mut stack) = (1u128 << at, vec![at]);
        while let Some(one) = stack.pop() {
            let mut ways = 0;
            for next in self.board.beside[one].into_iter().flatten() {
                if next == at || free >> next & 1 == 1 {
                    ways += 1;
                    if met >> next & 1 == 0 {
                        met |= 1 << next;
                        stack.push(next);
                    }
                }
            }
            if one != at && one != self.board.to && ways < 2 {
                return false;
            }
        }
        met | self.seen == self.all
    }

    fn finish(self) -> Vec<Block> {
        self.best.unwrap_or_default().into_iter().map(|n| self.board.at[n]).collect()
    }
}

#[cfg(target_arch = "wasm32")]
fn step_ice() {
    let mut guard = ICE_JOB.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(job) = guard.as_mut() else { return };
    loop {
        if job.done {
            let main = job.main;
            let paths = std::mem::take(&mut job.paths);
            *guard = None;
            *ICE.lock().unwrap_or_else(PoisonError::into_inner) = (Some(main), paths);
            return;
        }
        if job.search.is_none() {
            match job.boards.pop_front() {
                Some(board) => job.search = Some(FillSearch::new(board)),
                None => {
                    job.done = true;
                    continue;
                }
            }
        }
        let mut search = job.search.take().unwrap();
        if search.step(20_000) {
            job.paths.push(search.finish());
        } else {
            job.search = Some(search);
            return;
        }
    }
}

/// The ways over the ice, and the room they are of.
static ICE: Mutex<(Option<usize>, Vec<Vec<Block>>)> = Mutex::new((None, Vec::new()));

fn blazes(near: &[Near], reversed: bool) -> Vec<(u32, i64)> {
    let mut all: Vec<(u32, i64)> = Vec::new();
    for stand in near.iter().filter(|n| n.kind == "armor_stand" && n.name.contains("Blaze")) {
        let name = plain(&stand.name);
        let Some(health) = name.strip_suffix('❤').filter(|n| n.starts_with("[Lv")).and_then(|n| number(n.rsplit_once('/')?.1)) else { continue };
        let [x, y, z] = stand.at;
        let blaze = near.iter().find(|n| n.kind == "blaze" && (n.at[0] - x).abs() < 0.8 && (n.at[2] - z).abs() < 0.8 && n.at[1] < y + 2.0 && n.at[1] > y - 3.8);
        if let Some(blaze) = blaze.filter(|b| all.iter().all(|a| a.0 != b.id)) {
            all.push((blaze.id, health as i64));
        }
    }
    all.sort_by_key(|b| if reversed { -b.1 } else { b.1 });
    all
}
fn boulders(blocks: &dyn Blocks, room: &Room) -> Option<Vec<Boulder>> {
    let mut pattern = String::new();
    for z in 0..6 {
        for x in 0..7 {
            let there = is_air(blocks.name(spot(room, [x * 3 - 9, 65, z * 3 - 9], 180))?);
            pattern.push(if there { '0' } else { '1' });
        }
    }
    let at = |m: &Json, n: usize| m.items().get(n).and_then(Json::number).map(|v| v as i32);
    let moves = BOULDERS.get(&pattern)?.items().iter();
    Some(moves.filter_map(|m| Some([[at(m, 0)?, 65, at(m, 1)?], [at(m, 2)?, 65, at(m, 3)?]].map(|b| spot(room, b, 180)))).collect())
}
fn lights(name: Option<&str>) -> bool {
    matches!(name, Some("prismarine" | "sea_lantern"))
}
fn beams(blocks: &dyn Blocks, room: &Room) -> Vec<[Block; 2]> {
    BEAMS.iter().map(|pair| pair.map(|at| spot(room, at, 180))).filter(|pair| pair.iter().all(|at| lights(blocks.name(*at)))).collect()
}

fn hear_quiz(w: &mut World, said: &str) {
    let beat = w.beat;
    let quiz = &mut w.all.puzzles.quiz;
    let stage = [("I am Oruo the Omniscient. I have lived many lives.", 1, 220), ("2 questions left... Then you will have proven your worth to me!", 2, 100), ("One more question!", 3, 100)];
    if let Some((_, stage, wait)) = stage.iter().find(|s| said.contains(s.0)) {
        *quiz = Quiz { stage: *stage, until: beat + wait, ..Quiz::default() };
    } else if said.starts_with("[STATUE] Oruo the Omniscient: ") && said.contains("answered the final question") && said.ends_with("correctly!") {
        *quiz = Quiz::default();
    } else if let Some(n) = answer(said) {
        if let Some(right) = quiz.answers.iter().find(|a| said.trim_end().ends_with(a.as_str())) {
            quiz.right = Some(n);
            if choice("puzzles.quiz_show") != 1 {
                quiz.tell = Some((beat + 2, format!("&aCorrect answer is: &b{} {right}", ['ⓐ', 'ⓑ', 'ⓒ'][n])));
            }
        }
    } else if said.trim() == "What SkyBlock year is it?" {
        quiz.answers = vec![format!("Year {}", year(crate::clock::unix_secs()))];
    } else if let Some((_, answers)) = QUIZ.iter().find(|(asked, _)| said.contains(asked.as_str())) {
        quiz.answers.clone_from(answers);
    }
}
fn year(seconds: u64) -> u64 {
    seconds.saturating_sub(1_560_276_000) / 446_400 + 1
}
/// Which of the three answers a line is.
fn answer(said: &str) -> Option<usize> {
    ['ⓐ', 'ⓑ', 'ⓒ'].iter().position(|c| said.trim_start().starts_with(*c))
}
/// What a line of the chat is to be shown as instead.
pub fn repaint(w: &World, line: &str) -> Option<String> {
    let quiz = &w.all.puzzles.quiz;
    if !w.clearing() || quiz.answers.is_empty() || !line.contains(['ⓐ', 'ⓑ', 'ⓒ']) || !runs("puzzles.quiz") || choice("puzzles.quiz_show") == 0 {
        return None;
    }
    let said = plain(line);
    answer(&said)?;
    let right = quiz.answers.iter().any(|a| said.trim_end().ends_with(a.as_str()));
    Some(format!("{}{said}", if right { "§a" } else { "§c" }))
}
const ANSWERS: [Block; 3] = [[5, 70, -9], [0, 70, -6], [-5, 70, -9]];

const HONEST: [[&str; 2]; 6] = [
    ["The reward is not in my chest!", ""],
    ["At least one of them is lying, and the reward is not in ", "'s chest"],
    ["My chest doesn't have the reward. We are all telling the truth", ""],
    ["My chest has the reward and I'm telling the truth!", ""],
    ["The reward isn't in any of our chests", ""],
    ["Both of them are telling the truth. Also, ", " has the reward in their chest"],
];
const LYING: [[&str; 2]; 12] = [
    ["One of us is telling the truth!", ""],
    ["They are both telling the truth. The reward isn't in ", "'s chest"],
    ["We are all telling the truth!", ""],
    ["", " is telling the truth and the reward is in his chest"],
    ["My chest doesn't have the reward. At least one of the others is telling the truth!", ""],
    ["One of the others is lying", ""],
    ["They are both telling the truth, the reward is in ", "'s chest"],
    ["They are both lying, the reward is in my chest!", ""],
    ["The reward is in my chest", ""],
    ["The reward is not in my chest. They are both lying", ""],
    ["", " is telling the truth"],
    ["My chest has the reward", ""],
];
/// Whether what a weirdo says makes theirs the chest, or rules it out.
fn weirdo(said: &str) -> Option<bool> {
    let said = said.trim().trim_end_matches('.');
    let is = |[start, end]: &[&str; 2]| if end.is_empty() { said == *start } else { said.len() > start.len() + end.len() && said.starts_with(start) && said.ends_with(end) };
    if HONEST.iter().any(is) { Some(true) } else { LYING.iter().any(is).then_some(false) }
}
fn hear_weirdos(w: &mut World, said: &str) {
    let Some(room) = w.inside("Three Weirdos") else { return };
    let Some((who, said)) = said.strip_prefix("[NPC] ").and_then(|s| s.split_once(": ")) else { return };
    let Some(right) = weirdo(said) else { return };
    let Some(stand) = w.stands().find(|s| s.name.contains(who)) else { return };
    let [x, _, z] = block_of(stand.at);
    let [dx, _, dz] = turned([1, 0, 0], 360 - room.turn);
    let chest = [x + dx, 69, z + dz];
    if right {
        w.all.puzzles.chest = Some(chest);
        w.out.sound("minecraft:block.note_block.pling", 2.0, 1.0);
    } else if !w.all.puzzles.chests.contains(&chest) {
        w.all.puzzles.chests.push(chest);
    }
}

fn pads(blocks: &dyn Blocks, room: &Room) -> Vec<Pad> {
    let [cx, cz] = place(room.main);
    let spots = (0..32).flat_map(|x| (0..32).map(move |z| [cx + x - 16, 69, cz + z - 16]));
    let all: Vec<Block> = spots.filter(|at| blocks.name(*at) == Some("end_portal_frame")).collect();
    let least = |axis: usize| all.iter().map(|at| at[axis]).min().unwrap_or(0);
    let low = [least(0), least(2)];
    all.iter().map(|at| Pad { at: *at, cell: cell(low, at[0], at[2]).unwrap_or(0), turn: 0.0, wrong: false }).collect()
}
/// The cell of the maze, of nine.
fn cell(low: [i32; 2], x: i32, z: i32) -> Option<usize> {
    let (x, z) = (x - low[0], z - low[1]);
    ((0..24).contains(&x) && (0..24).contains(&z)).then(|| (x / 8 * 3 + z / 8) as usize)
}
fn cell_at(pads: &[Pad], at: Point) -> Option<usize> {
    let least = |axis: usize| pads.iter().map(|p| p.at[axis]).min().unwrap_or(0);
    cell([least(0), least(2)], at[0].floor() as i32, at[2].floor() as i32)
}
fn pad_near(pads: &[Pad], at: Point) -> Option<usize> {
    let cell = cell_at(pads, at)?;
    pads.iter().position(|p| p.cell == cell && (at[0] - f64::from(p.at[0]) - 0.5).abs() + (at[2] - f64::from(p.at[2]) - 0.5).abs() <= 3.0)
}
/// In the cell one starts from, or the one the chest is in.
fn at_an_end(pads: &[Pad], n: usize) -> bool {
    pads[n].cell == 4 || pads.iter().filter(|p| p.cell == pads[n].cell).count() == 1
}
/// The game moved the player from `feet` onto a pad, looking `yaw`.
fn teleported(all: &mut Puzzles, feet: Point, at: Point, yaw: f32) {
    if at[1] != 69.5 || at[0] % 0.5 != 0.0 || at[2] % 0.5 != 0.0 {
        return;
    }
    let pads = &mut all.pads;
    let (Some(old), Some(new)) = (pad_near(pads, feet), pad_near(pads, at)) else { return };
    if at_an_end(pads, new) {
        return;
    }
    pads[old].wrong = true;
    pads[new].wrong = true;
    let look = [-f64::from(yaw).to_radians().sin(), f64::from(yaw).to_radians().cos()];
    let mut order: Vec<usize> = (0..pads.len()).filter(|n| !pads[*n].wrong && !at_an_end(pads, *n)).collect();
    for n in &order {
        let to = [f64::from(pads[*n].at[0]) + 0.5 - at[0], f64::from(pads[*n].at[2]) + 0.5 - at[2]];
        let long = to[0].hypot(to[1]).max(1e-9);
        pads[*n].turn += ((look[0] * to[0] + look[1] * to[1]) / long).clamp(-1.0, 1.0).acos().to_degrees();
    }
    order.sort_by(|a, b| pads[*a].turn.total_cmp(&pads[*b].turn));
    all.order = order;
}
pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, body: &[u8]) {
    if name == "player_position" && !w.all.puzzles.pads.is_empty() && w.inside("Teleport Maze").is_some() {
        let mut body = Body(body);
        body.varint();
        let (at, _, yaw) = (body.point(), body.point(), body.float());
        if let (Some(at), Some(yaw)) = (at, yaw) {
            let feet = w.feet;
            teleported(&mut w.all.puzzles, feet, at, yaw);
        }
    }
}

/// What is in a frame: a map, an arrow or something else.
#[derive(Clone, Copy, Debug)]
pub struct Framed {
    pub id: u32,
    pub map: Option<i32>,
    pub arrow: bool,
}
/// As they are first drawn.
static FRAMES: Mutex<Vec<Framed>> = Mutex::new(Vec::new());
pub fn frames() -> Vec<Framed> {
    FRAMES.lock().unwrap_or_else(PoisonError::into_inner).clone()
}
pub fn framed(id: u32, holds: impl FnOnce() -> (Option<i32>, bool)) {
    if let Ok(mut frames) = FRAMES.try_lock()
        && frames.iter().all(|f| f.id != id)
    {
        if frames.len() > 256 {
            frames.clear();
        }
        let (map, arrow) = holds();
        frames.push(Framed { id, map, arrow });
    }
}
fn tic(tic: &mut Tic, ground: &Ground, room: &Room, near: &[Near]) {
    let [cx, cz] = place(room.main);
    let inside = |n: &&Near| n.kind == "item_frame" && (n.at[0] - f64::from(cx)).abs() < 9.5 && (n.at[2] - f64::from(cz)).abs() < 9.5 && (65.0..73.0).contains(&n.at[1]);
    let there: Vec<&Near> = near.iter().filter(inside).collect();
    if there.len() == tic.known {
        return;
    }
    let known = frames();
    let mut played = Vec::new();
    for frame in &there {
        // Not drawn yet: the board isn't known whole.
        let Some(held) = known.iter().find(|k| k.id == frame.id) else { return };
        let Some(map) = held.map else { continue };
        let Some(colour) = ground.host.map_data(map).and_then(|m| m.colors.get(8256).copied()) else { return };
        match colour {
            114 => played.push((frame.at, 'X')),
            33 => played.push((frame.at, 'O')),
            _ => {}
        }
    }
    tic.known = there.len();
    tic.best = tic_moves(ground, &played).unwrap_or_default();
}
/// The best places to play.
fn tic_moves(blocks: &dyn Blocks, played: &[(Point, char)]) -> Option<Vec<Block>> {
    if played.len() % 2 == 0 || played.len() >= 9 {
        return None;
    }
    let mut board = [' '; 9];
    let (mut left, mut axis, mut sign) = (None, 0, 1);
    for (at, who) in played {
        let own = block_of(*at);
        // On a wall that faces north or south, the board goes along x.
        axis = if at[0] % 0.5 == 0.0 { 0 } else { 2 };
        let part = at[2 - axis] - at[2 - axis].floor();
        // Out of the wall, to the south or the west.
        sign = if (axis == 0) == (part < 0.5) { -1 } else { 1 };
        let row = (0..3).rev().find(|n| {
            let mut to = own;
            to[axis] += n * sign;
            let free = blocks.name(to).is_some_and(|b| b == "stone_button" || is_air(b));
            if free {
                left = Some(to);
            }
            free
        });
        let column = 72 - own[1];
        if let Some(row) = row.filter(|_| (0..3).contains(&column)) {
            board[(column * 3 + row) as usize] = *who;
        }
    }
    let left = left?;
    let put = |n: usize| {
        let mut at = left;
        at[axis] -= sign * (n as i32 % 3);
        at[1] = 72 - n as i32 / 3;
        at
    };
    Some(best_moves(&board, 'O', 'X').into_iter().map(put).collect())
}
fn won(b: &[char; 9]) -> bool {
    const LINES: [[usize; 3]; 8] = [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [6, 4, 2]];
    LINES.iter().any(|[x, y, z]| b[*x] != ' ' && b[*x] == b[*y] && b[*x] == b[*z])
}
fn best_moves(board: &[char; 9], own: char, other: char) -> Vec<usize> {
    fn worth(board: &mut [char; 9], own: char, other: char, mine: bool, depth: u32) -> f64 {
        if won(board) {
            return if mine { -1.0 } else { 1.0 } / f64::from(depth);
        }
        let mut best: Option<f64> = None;
        for n in 0..9 {
            if board[n] == ' ' {
                board[n] = if mine { own } else { other };
                let then = worth(board, own, other, !mine, depth + 1);
                board[n] = ' ';
                best = Some(best.map_or(then, |b| if mine { b.max(then) } else { b.min(then) }));
            }
        }
        best.unwrap_or(0.0)
    }
    let mut board = *board;
    let mut all = Vec::new();
    for n in 0..9 {
        if board[n] == ' ' {
            board[n] = own;
            all.push((n, worth(&mut board, own, other, false, 1)));
            board[n] = ' ';
        }
    }
    let best = all.iter().map(|m| m.1).fold(f64::NEG_INFINITY, f64::max);
    all.into_iter().filter(|m| m.1 >= best - 0.0001).map(|m| m.0).collect()
}

const LEVERS: [(&str, Block); 7] = [
    ("quartz_block", [5, 61, 5]),
    ("gold_block", [5, 61, 0]),
    ("coal_block", [5, 61, -5]),
    ("diamond_block", [-5, 61, 5]),
    ("emerald_block", [-5, 61, 0]),
    ("hardened_clay", [-5, 61, -5]),
    ("water", [0, 60, -10]),
];
fn gates(blocks: &dyn Blocks, room: &Room) -> String {
    (0..5).filter(|n| blocks.name(spot(room, [0, 56, 4 - n], 0)).is_some_and(|b| b.ends_with("_wool"))).map(|n| n.to_string()).collect()
}
/// Which of the four boards it is.
fn board(blocks: &dyn Blocks, room: &Room) -> Option<&'static Json> {
    let boards = [([-1, 77, 12], "terracotta"), ([1, 78, 12], "emerald_block"), ([-1, 78, 12], "diamond_block"), ([-1, 78, 12], "quartz_block")];
    let board = boards.iter().position(|(at, name)| blocks.name(spot(room, *at, 0)) == Some(name))?;
    WATER.get(&board.to_string())
}
fn levers(blocks: &dyn Blocks, room: &Room) -> Option<Vec<Lever>> {
    let gates = gates(blocks, room);
    if gates.len() != 3 {
        return None;
    }
    let times = board(blocks, room)?.get(&gates)?;
    let lever = |(name, at): &(&str, Block)| Some(Lever { water: *name == "water", at: spot(room, *at, 0), times: times.get(name)?.items().iter().filter_map(Json::number).collect(), clicked: 0 });
    Some(LEVERS.iter().filter_map(lever).collect())
}
/// Water opens a closed door and closes an open one: what is closed once it came to `run`.
fn turned_over(closed: &str, run: &str) -> String {
    "01234".chars().filter(|c| closed.contains(*c) != run.contains(*c)).collect()
}
/// The three doors to bring water to next. Solutions are known for three only: other numbers take more than one run.
fn next_run(board: &Json, closed: &str) -> Option<String> {
    let Json::Map(all) = board else { return None };
    let runs = |left: usize| [0, 3, 2, 1, 2, 3][left.min(5)];
    let lasts = |times: &Json| if let Json::Map(all) = times { all.iter().flat_map(|l| l.1.items()).filter_map(Json::number).fold(0.0, f64::max) } else { 0.0 };
    all.iter()
        .min_by(|a, b| {
            let left = |run: &str| runs(turned_over(closed, run).len());
            left(&a.0).cmp(&left(&b.0)).then(lasts(&a.1).total_cmp(&lasts(&b.1)))
        })
        .map(|(run, _)| run.clone())
}
/// The way from the levers as they are, the water being off.
fn way(blocks: &dyn Blocks, room: &Room, powered: &dyn Fn(Block) -> bool) -> Option<Vec<Lever>> {
    let board = board(blocks, room)?;
    let times = board.get(&next_run(board, &gates(blocks, room))?)?;
    let lever = |(name, at): &(&str, Block)| {
        let (at, water) = (spot(room, *at, 0), *name == "water");
        let mut all: Vec<f64> = times.get(name).map(|t| t.items().iter().filter_map(Json::number).collect()).unwrap_or_default();
        if !water {
            // What is flipped before the water comes depends on how the lever is now.
            let first = all.iter().filter(|t| **t <= 0.0).count() % 2 == 1;
            all.retain(|t| *t > 0.0);
            if first != powered(at) {
                all.insert(0, 0.0);
            }
        }
        Lever { water, at, times: all, clicked: 0 }
    };
    Some(LEVERS.iter().map(lever).collect())
}
/// Whether the water has not moved for two seconds.
fn settled(still: &mut (Vec<Block>, u64), blocks: &dyn Blocks, room: &Room, beat: u64) -> bool {
    let all = (10..=13).flat_map(|z| (58..=82).flat_map(move |y| (-10..=10).map(move |x| [x, y, z])));
    let now: Vec<Block> = all.filter(|at| blocks.name(spot(room, *at, 0)) == Some("water")).collect();
    if still.1 == 0 || now != still.0 {
        *still = (now, beat.max(1));
    }
    beat >= still.1 + 40
}
fn flow(water: &mut Water, blocks: &dyn Blocks, room: &Room, powered: &dyn Fn(Block) -> bool, beat: u64) -> Option<Told> {
    let runs = powered(spot(room, LEVERS[6].1, 0));
    match water.redo {
        Redo::No if water.levers.is_empty() => water.levers = levers(blocks, room).unwrap_or_default(),
        Redo::Close if !runs => (water.redo, water.still) = (Redo::Drain, Default::default()),
        Redo::Close => {}
        Redo::Drain if runs => water.redo = Redo::Close,
        Redo::Drain => {
            if settled(&mut water.still, blocks, room, beat) {
                if gates(blocks, room).is_empty() {
                    *water = Water::default();
                    return Some(Told::Open);
                }
                water.levers = way(blocks, room, powered)?;
                (water.redo, water.still) = (Redo::Found, Default::default());
                return Some(Told::Found);
            }
        }
        Redo::Found if water.started.is_none() => {
            if runs {
                // Another player may have opened it.
                water.started = Some(beat);
                water.levers.iter_mut().filter(|l| l.water).for_each(|l| l.clicked = l.clicked.max(1));
            } else if beat >= water.last + 20 {
                // The others flip levers too.
                water.levers = way(blocks, room, powered)?;
            }
        }
        _ => {
            let done = water.started.is_some() && !water.offered && water.levers.iter().all(|l| l.clicked >= l.times.len());
            if done && settled(&mut water.still, blocks, room, beat) && !gates(blocks, room).is_empty() {
                if water.redo == Redo::No {
                    water.offered = true;
                    return Some(Told::Offer);
                }
                *water = Water { redo: Redo::Close, ..Water::default() };
                return Some(Told::Close);
            }
        }
    }
    None
}
/// `/de water`, or its key: another way is looked for, from how things are.
pub fn again(w: &mut World) {
    if !on("puzzles") || !is("puzzles.water") {
        w.out.tell("&cThe Water Board Solver is off.");
    } else if !w.clearing() || w.inside("Water Board").is_none() {
        w.out.tell("&cYou are not in the Water Board room.");
    } else {
        w.all.puzzles.water = Water { redo: Redo::Close, ..Water::default() };
        w.out.tell("&eRecalculating: the water has to be off and drained first.");
    }
}
pub fn pressed_key(w: &mut World, name: &str) {
    if keyed("puzzles.water_again", name) && w.clearing() && w.inside("Water Board").is_some() {
        again(w);
    }
}
fn used(w: &mut World, at: Block, name: &str, host: &dyn ClientHost) {
    let beat = w.beat;
    let chest = matches!(name, "chest" | "trapped_chest");
    let closed = chest && w.inside("Water Board").is_some_and(|r| Ground::of(host).is_some_and(|g| !gates(&g, r).is_empty()));
    let water = w.inside("Water Board").is_some();
    let all = &mut w.all.puzzles;
    if let Some(moves) = &mut all.boulders {
        if chest {
            moves.clear();
        } else if name.ends_with("_button") || name == "lever" || name.ends_with("_sign") {
            if let Some(n) = moves.iter().position(|m| m[1] == at) {
                moves.remove(n);
            }
        }
    }
    if water && chest && !closed {
        all.water.levers.iter_mut().for_each(|l| l.clicked = l.times.len());
    } else if let Some(lever) = all.water.levers.iter_mut().find(|l| l.at == at) {
        lever.clicked += 1;
        all.water.last = beat;
        if lever.water {
            all.water.started.get_or_insert(beat);
        }
    }
    if all.chest == Some(at) {
        (all.chest, all.chests) = (None, Vec::new());
    }
}
/// Whether a click on a block is refused.
pub fn stops(w: &World, host: &dyn ClientHost, target: &Target) -> bool {
    let Target::Block { at, name, strikes: false } = *target else { return false };
    if !w.clearing() || !on("puzzles") {
        return false;
    }
    let all = &w.all.puzzles;
    if is("puzzles.quiz") && is("puzzles.quiz_block") && let Some(right) = all.quiz.right && let Some(room) = w.inside("Quiz").filter(|r| r.corner.is_some()) {
        let beside = |b: Block| (0..3).map(|n| (b[n] - at[n]).abs()).sum::<i32>() <= 1;
        let clicked = ANSWERS.iter().position(|a| beside(spot(room, *a, 0)));
        let sneaks = host.local_player().is_some_and(|p| p.entity().is_crouching(host).unwrap_or(false));
        return clicked.is_some_and(|n| n != right) && !sneaks;
    }
    if is("puzzles.tic") && is("puzzles.tic_block") && name == "stone_button" && w.inside("Tic Tac Toe").is_some() {
        return !all.tic.best.contains(&at);
    }
    is("puzzles.weirdos") && is("puzzles.weirdos_block") && all.chests.contains(&at)
}

const ICE_SIDE: i32 = 19;
const ICE_LOW: i32 = -8;
fn ice_path(path: &mut Path, blocks: &dyn Blocks, room: &Room, near: &[Near]) {
    let [cx, cz] = place(room.main);
    let inside = |n: &&Near| n.kind == "silverfish" && (n.at[0] - f64::from(cx)).abs() < 10.5 && (n.at[2] - f64::from(cz)).abs() < 10.5 && (66.0..69.0).contains(&n.at[1]);
    let Some(fish) = near.iter().find(inside) else {
        path.ways.clear();
        path.last = None;
        return;
    };
    if path.walls.is_none() {
        let at = (0..ICE_SIDE).flat_map(|z| (0..ICE_SIDE).map(move |x| [ICE_LOW + x, 67, ICE_LOW + z]));
        path.walls = at.map(|at| blocks.name(spot(room, at, 0)).map(|b| !is_air(b))).collect();
    }
    let Some(walls) = &path.walls else { return };
    let [x, _, z] = block_of(fish.at);
    let [x, _, z] = turned([x - cx, 0, z - cz], room.turn - 360);
    let now = [x - ICE_LOW, z - ICE_LOW];
    if path.last == Some(now) || now.iter().any(|n| !(0..ICE_SIDE).contains(n)) {
        return;
    }
    path.last = Some(now);
    if let Some([from, to]) = path.ways.first() {
        if (fish.at[0] - to[0]).abs() + (fish.at[2] - to[2]).abs() <= 0.8 {
            path.ways.remove(0);
            return;
        }
        let on = |axis: usize| (from[axis].min(to[axis]) - 0.8..=from[axis].max(to[axis]) + 0.8).contains(&fish.at[axis]);
        if on(0) && on(2) {
            return;
        }
    }
    let real = |[x, z]: [i32; 2]| -> Point {
        let [x, _, z] = spot(room, [ICE_LOW + x, 66, ICE_LOW + z], 0);
        [f64::from(x) + 0.5, 67.5, f64::from(z) + 0.5]
    };
    let way = slides(walls, now);
    if way.len() >= 2 {
        path.ways = way.windows(2).map(|w| [real(w[0]), real(w[1])]).collect();
    }
}
/// The fewest slides from `from` to the way out.
fn slides(walls: &[bool], from: [i32; 2]) -> Vec<[i32; 2]> {
    let index = |[x, z]: [i32; 2]| (z * ICE_SIDE + x) as usize;
    let mut before: Vec<Option<[i32; 2]>> = vec![None; walls.len()];
    before[index(from)] = Some(from);
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some(at) = queue.pop_front() {
        for [dx, dz] in [[0, -1], [1, 0], [0, 1], [-1, 0]] {
            let mut to = at;
            loop {
                let next = [to[0] + dx, to[1] + dz];
                if next.iter().any(|n| !(0..ICE_SIDE).contains(n)) || walls[index(next)] {
                    break;
                }
                to = next;
            }
            if before[index(to)].is_some() {
                continue;
            }
            before[index(to)] = Some(at);
            if to == [7, 18] {
                let mut way = vec![to];
                while let Some(prior) = before[index(way[way.len() - 1])].filter(|p| *p != way[way.len() - 1]) {
                    way.push(prior);
                }
                way.reverse();
                return way;
            }
            queue.push_back(to);
        }
    }
    Vec::new()
}

/// A board of ice to walk over whole, at most 128 blocks.
#[derive(Debug)]
struct Board {
    at: Vec<Block>,
    /// For each block, those north, east, south and west of it.
    beside: Vec<[Option<usize>; 4]>,
    from: usize,
    to: usize,
}
const STOPS: [Block; 4] = [[0, 69, -8], [0, 70, -3], [0, 71, 4], [0, 71, 11]];
fn boards(blocks: &dyn Blocks, room: &Room) -> Vec<Board> {
    let [cx, cz] = place(room.main);
    let mut ice = Vec::new();
    for x in -16..=16 {
        for z in -16..=16 {
            for y in 68..=73 {
                if matches!(blocks.name([cx + x, y, cz + z]), Some("ice" | "packed_ice")) && blocks.name([cx + x, y + 1, cz + z]).is_some_and(is_air) {
                    ice.push([cx + x, y + 1, cz + z]);
                }
            }
        }
    }
    let stops = STOPS.map(|at| spot(room, at, 0));
    let away = |a: &Block, b: &Block| (0..3).map(|n| (a[n] - b[n]).pow(2)).sum::<i32>();
    let mut parts: Vec<Vec<Block>> = Vec::new();
    while let Some(first) = ice.pop() {
        let mut part = vec![first];
        let mut n = 0;
        while n < part.len() {
            for to in sides(part[n]) {
                if let Some(k) = ice.iter().position(|at| *at == to) {
                    part.push(ice.swap_remove(k));
                }
            }
            n += 1;
        }
        parts.push(part);
    }
    parts.retain(|p| p.len() <= 128);
    parts.sort_by_key(|p| p.iter().map(|at| away(at, &stops[0])).min());
    parts.truncate(3);
    let board = |(n, at): (usize, Vec<Block>)| {
        let nearest = |stop: &Block| (0..at.len()).min_by_key(|k| away(&at[*k], stop)).unwrap_or(0);
        let (from, to) = (nearest(&stops[n]), nearest(&stops[n + 1]));
        let beside = at.iter().map(|a| sides(*a).map(|to| at.iter().position(|b| *b == to))).collect();
        Board { at, beside, from, to }
    };
    parts.into_iter().enumerate().map(board).collect()
}
fn sides([x, y, z]: Block) -> [Block; 4] {
    [[x, y, z - 1], [x + 1, y, z], [x, y, z + 1], [x - 1, y, z]]
}
struct Search<'a> {
    board: &'a Board,
    all: u128,
    seen: u128,
    way: Vec<usize>,
    best: Option<Vec<usize>>,
    cost: u32,
    /// How many more steps it may try.
    left: u32,
}
impl Search<'_> {
    /// Whether all that is left can still be walked, but for `at` where one stands.
    fn open(&self, at: usize) -> bool {
        let free = self.all & !self.seen;
        if free == 0 {
            return true;
        }
        let (mut met, mut stack) = (1u128 << at, vec![at]);
        while let Some(one) = stack.pop() {
            let mut ways = 0;
            for next in self.board.beside[one].into_iter().flatten() {
                if next == at || free >> next & 1 == 1 {
                    ways += 1;
                    if met >> next & 1 == 0 {
                        met |= 1 << next;
                        stack.push(next);
                    }
                }
            }
            if one != at && one != self.board.to && ways < 2 {
                return false;
            }
        }
        met | self.seen == self.all
    }
    /// Turns cost; more so without a wall to stop at, and right after another.
    fn walk(&mut self, at: usize, last: Option<usize>, turned: bool, cost: u32, first: bool) -> bool {
        if cost >= self.cost || self.left == 0 {
            return false;
        }
        self.left -= 1;
        if self.seen == self.all {
            if at == self.board.to {
                self.cost = cost;
                self.best = Some(self.way.clone());
                return first;
            }
            return false;
        }
        if at == self.board.to {
            return false;
        }
        let free = |n: &usize| self.seen >> n & 1 == 0;
        let mut next: Vec<(usize, usize, usize)> = (0..4).filter_map(|way| self.board.beside[at][way].filter(free).map(|to| (self.board.beside[to].iter().flatten().filter(|n| free(n)).count(), way, to))).collect();
        next.sort_by_key(|(ways, way, _)| (*ways, Some(*way) != last));
        for (_, way, to) in next {
            let turns = last.is_some_and(|l| l != way);
            let mut cost = cost;
            if turns {
                cost += 1 + if last.is_some_and(|l| self.board.beside[at][l].is_some()) { 5 } else { 0 } + if turned { 2 } else { 0 };
            }
            if cost >= self.cost {
                continue;
            }
            self.seen |= 1 << to;
            self.way.push(to);
            let stop = self.open(to) && self.walk(to, Some(way), turns, cost, first);
            self.way.pop();
            self.seen &= !(1 << to);
            if stop {
                return true;
            }
        }
        false
    }
}
impl Board {
    fn solve(&self) -> Vec<Block> {
        let all = if self.at.len() == 128 { u128::MAX } else { (1 << self.at.len()) - 1 };
        let mut search = Search { board: self, all, seen: 1 << self.from, way: vec![self.from], best: None, cost: u32::MAX, left: 20_000_000 };
        search.walk(self.from, None, false, 0, true);
        // Then the easiest to walk, as far as that is found in time.
        search.left = 4_000_000;
        search.walk(self.from, None, false, 0, false);
        search.best.unwrap_or_default().into_iter().map(|n| self.at[n]).collect()
    }
}

/// Filled as far as its colour allows without hiding what it marks.
fn boxed(marks: &mut Marks, at: Block, argb: u32) {
    let low = at.map(f64::from);
    let alpha = (argb >> 24).min(100) as f32;
    marks.bounds(low, low.map(|n| n + 1.0), faded(argb | 0xFF00_0000, alpha), Style::BOTH);
}
pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    if !w.clearing() || !on("puzzles") {
        return;
    }
    let Some(room) = w.room() else { return };
    let all = &w.all.puzzles;
    if let Some(quiz) = all.quiz.right.filter(|_| is("puzzles.quiz") && room.data.name == "Quiz" && room.corner.is_some()) {
        boxed(marks, spot(room, ANSWERS[quiz], 0), argb("puzzles.quiz_color"));
    }
    if is("puzzles.blaze") {
        let middle = |id: u32| {
            let [x, y, z] = w.near.iter().find(|n| n.id == id)?.entity.position_at(host, marks.partial)?;
            Some([x, y + 0.9, z])
        };
        let points: Vec<Point> = all.blazes.iter().take(num("puzzles.blaze_count") as usize).map_while(|b| middle(b.0)).collect();
        marks.path(&points, argb("puzzles.blaze_line"), 2.0);
    }
    if all.boulders.is_some() && let Some(ground) = Ground::of(host) {
        for [_, click] in all.boulders.iter().flatten().take(if is("puzzles.boulder_all") { usize::MAX } else { 1 }) {
            let Some(name) = ground.name(*click) else { continue };
            let of = |key| ground.property(*click, key).unwrap_or_default();
            if let Some([a, b]) = pressed(*click, name, &of("face"), &of("facing")) {
                marks.bounds(a, b, argb("puzzles.boulder_click"), Style::BOTH);
            }
        }
    }
    if !all.beams.is_empty() && let Some(ground) = Ground::of(host) {
        const COLOURS: [u32; 8] = [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FF00, 0xFF00_FFFF, 0xFFFF_C800, 0xFFFF_FFFF, 0xFFFF_00FF];
        for (n, pair) in all.beams.iter().enumerate().filter(|(_, pair)| pair.iter().any(|at| ground.name(*at) == Some("sea_lantern"))) {
            let tint = COLOURS[n % 8];
            pair.iter().for_each(|at| boxed(marks, *at, tint));
            if is("puzzles.creeper_lines") {
                marks.line(middle(pair[0]), middle(pair[1]), tint, 2.0);
            }
        }
    }
    if !all.pads.is_empty() {
        let right = argb("puzzles.maze_right");
        if let [first, second, ..] = all.order[..] && all.pads[first].turn != all.pads[second].turn {
            boxed(marks, all.pads[first].at, right);
        }
        all.pads.iter().filter(|p| p.wrong).for_each(|p| boxed(marks, p.at, argb("puzzles.maze_wrong")));
        if is("puzzles.maze_line") && let Some(cell) = cell_at(&all.pads, w.feet).filter(|c| *c != 4) {
            let order = |a: &&Pad, b: &&Pad| a.turn.total_cmp(&b.turn).then(far(middle(a.at), w.feet).total_cmp(&far(middle(b.at), w.feet)));
            if let Some(pad) = all.pads.iter().filter(|p| p.cell == cell && !p.wrong).min_by(order) {
                let [x, y, z] = middle(pad.at);
                marks.tracer([x, y + 0.3125, z], right, 2.0);
            }
        }
    }
    if let Some(at) = all.chest {
        boxed(marks, at, argb("puzzles.weirdos_right"));
    }
    all.chests.iter().for_each(|at| boxed(marks, *at, argb("puzzles.weirdos_wrong")));
    if room.data.name == "Tic Tac Toe" && is("puzzles.tic") && let Some(ground) = Ground::of(host) {
        // One button, even when others are as good.
        if let Some(at) = all.tic.best.iter().find(|at| ground.name(**at) == Some("stone_button")) {
            let [a, b] = button(*at, room.turn);
            marks.bounds(a, b, argb("puzzles.tic_color"), Style::FACES);
        }
    }
    if room.data.name == "Water Board" && is("puzzles.water") {
        mark_water(w, marks);
    }
    if is("puzzles.path") {
        for (n, [from, to]) in all.path.ways.iter().enumerate() {
            marks.line(*from, *to, argb(if n == 0 { "puzzles.path_now" } else { "puzzles.path_next" }), 5.0);
        }
    }
    if all.ice.is_some() && is("puzzles.fill") && let Ok(ice) = ICE.try_lock() && ice.0 == all.ice {
        for way in &ice.1 {
            let points: Vec<Point> = way.iter().map(|[x, y, z]| [f64::from(*x) + 0.5, f64::from(*y) + 0.01, f64::from(*z) + 0.5]).collect();
            marks.path(&points, argb("puzzles.fill_color"), 5.0);
        }
    }
}
/// The box around a button, a lever or a sign alone, from its `face` and its `facing`.
fn pressed(at: Block, name: &str, face: &str, facing: &str) -> Option<[Point; 2]> {
    // How wide, how high and how thick, in sixteenths.
    let [wide, high, thick]: [f64; 3] = match name {
        n if n.ends_with("_button") => [6.0, 4.0, 2.0],
        "lever" => [6.0, 8.0, 6.0],
        n if n.ends_with("_wall_sign") => [16.0, 8.0, 2.0],
        n if n.ends_with("_sign") => return Some([[4.0, 0.0, 4.0], [12.0, 16.0, 12.0]].map(|p| std::array::from_fn(|n| f64::from(at[n]) + p[n] / 16.0))),
        _ => return None,
    };
    let along = usize::from(matches!(facing, "east" | "west")) * 2;
    let (mut low, mut size) = ([0.0; 3], [0.0; 3]);
    match face {
        "floor" | "ceiling" => {
            (size[along], size[1], size[2 - along]) = (wide, thick, high);
            low = size.map(|s| 8.0 - s / 2.0);
            low[1] = if face == "floor" { 0.0 } else { 16.0 - thick };
        }
        _ => {
            // Along the wall, and out of it: it looks away from the block that holds it.
            (size[along], size[1], size[2 - along]) = (wide, high, thick);
            for n in [along, 1] {
                low[n] = 8.0 - size[n] / 2.0;
            }
            low[2 - along] = if matches!(facing, "north" | "west") { 16.0 - thick } else { 0.0 };
        }
    }
    let from: Point = std::array::from_fn(|n| f64::from(at[n]) + low[n] / 16.0);
    Some([from, std::array::from_fn(|n| from[n] + size[n] / 16.0)])
}
/// The box around a button on the wall of a room turned by `turn`.
fn button(at: Block, turn: i32) -> [Point; 2] {
    let [x, y, z] = at.map(f64::from);
    let (low, high) = (y + 0.37, y + 0.63);
    match turn {
        0 => [[x, low, z + 0.3], [x + 0.2, high, z + 0.7]],
        90 => [[x + 0.3, low, z], [x + 0.7, high, z + 0.2]],
        180 => [[x + 0.8, low, z + 0.3], [x + 1.0, high, z + 0.7]],
        _ => [[x + 0.3, low, z + 0.8], [x + 0.7, high, z + 1.0]],
    }
}
fn mark_water(w: &World, marks: &mut Marks) {
    let water = &w.all.puzzles.water;
    if let (Redo::Close | Redo::Drain, Some(room)) = (water.redo, w.room()) {
        let at = spot(room, LEVERS[6].1, 0);
        let [x, y, z] = at.map(f64::from);
        let text = if water.redo == Redo::Close { "§cTURN OFF" } else { "§eDraining..." };
        marks.text(text, [x + 0.5, y + 1.5, z + 0.5], 1.35);
        if water.redo == Redo::Close {
            marks.tracer(middle(at), argb("puzzles.water_now"), 2.5);
        }
        return;
    }
    let mut clicks: Vec<(f64, &Lever)> = water.levers.iter().flat_map(|l| l.times.iter().skip(l.clicked).map(move |t| (t + if l.water { 0.01 } else { 0.0 }, l))).collect();
    clicks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, first)) = clicks.first() else { return };
    marks.tracer(middle(first.at), argb("puzzles.water_now"), 2.5);
    if let Some((_, second)) = clicks.get(1).filter(|c| c.1.at != first.at) {
        marks.line(middle(first.at), middle(second.at), argb("puzzles.water_next"), 1.5);
    }
    for lever in &water.levers {
        for (n, time) in lever.times.iter().enumerate().skip(lever.clicked) {
            let left = match water.started {
                Some(at) => (at as f64 + (time * 20.0).floor() - w.beat as f64) / 20.0,
                None => *time,
            };
            let text = match left {
                l if l <= 0.0 => "§aCLICK".to_owned(),
                l => format!("{}{}s", if l < 2.0 { "§c" } else if l < 6.0 { "§e" } else { "§a" }, cut(l, 1)),
            };
            let [x, y, z] = lever.at.map(f64::from);
            marks.text(&text, [x + 0.5, y + 1.5 + n as f64 * 0.5, z + 0.5], 1.35);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::by_name;

    #[derive(Default)]
    struct Made(HashMap<Block, &'static str>);
    impl Blocks for Made {
        fn name(&self, at: Block) -> Option<&'static str> {
            Some(self.0.get(&at).copied().unwrap_or("air"))
        }
        fn loaded(&self, _: i32, _: i32) -> bool {
            true
        }
    }
    fn room(name: &str, turn: i32) -> Room {
        let mut room = Room::new(by_name(name).unwrap(), 24);
        room.corner = Some([0, 0, 0]);
        room.turn = turn;
        room
    }

    #[test]
    fn solutions_are_all_there() {
        assert!(BEAMS.len() > 10 && QUIZ.len() > 30, "{} {}", BEAMS.len(), QUIZ.len());
        for name in ["Boulder", "Creeper Beams", "Quiz", "Teleport Maze", "Three Weirdos", "Tic Tac Toe", "Water Board", "Ice Path", "Ice Fill", "Lower Blaze"] {
            assert!(by_name(name).is_some(), "no room {name}");
        }
        assert_eq!(year(1_560_276_000), 1);
    }
    /// The lines of a run of 25 December 2026, as Hypixel sent them.
    #[test]
    fn the_quiz_is_answered() {
        let _alone = crate::tests::alone();
        let host = crate::tests::Fake::default();
        let mut w = World::default();
        w.dungeon = true;
        let asks = |w: &mut World, question: &str, answers: [&str; 3]| {
            w.hear(&host, "");
            w.hear(&host, "                                 §6§lQuestion #1");
            w.hear(&host, &format!("         §6{question}"));
            w.hear(&host, "");
            for (sign, answer) in ['ⓐ', 'ⓑ', 'ⓒ'].iter().zip(answers) {
                let mut line = mod_api::Text::literal(format!("     §6 {sign} §a{answer}"));
                line.style.hover = Some(mod_api::text::TextHover::Text(Box::new(mod_api::Text::literal("Click to answer!"))));
                line.style.click = Some(mod_api::text::TextClick::RunCommand("/answer".into()));
                let said = crate::text::flat(&line);
                w.hear(&host, &said);
                // The right one alone is green, and a click on it still answers.
                let right = w.all.puzzles.quiz.answers.iter().any(|a| a == answer);
                let new = repaint(w, &said).expect("an answer");
                assert_eq!(new, format!("{}      {sign} {answer}", if right { "§a" } else { "§c" }));
                let shown = crate::text::alike(crate::text::styled(&new), &mod_api::Text::literal("").append(line.clone()));
                assert_eq!((shown.style.click, shown.style.hover), (line.style.click, line.style.hover));
            }
            w.hear(&host, "");
            for _ in 0..3 {
                w.beat(&host);
            }
            (w.all.puzzles.quiz.right, std::mem::take(&mut w.out.lines))
        };
        w.hear(&host, "§c[STATUE] Oruo the Omniscient§f: I am Oruo the Omniscient. I have lived many lives. I have learned all there is to know.");
        // Begun by someone else, somewhere else.
        assert!(w.all.puzzles.quiz.stage == 1 && !crate::tests::drawn([960.0, 540.0], &host, |pen| assert!(quiz_hud(pen, &w, false).is_none())).contains("Quiz"));
        w.all.puzzles.opened = true;
        crate::tests::drawn([960.0, 540.0], &host, |pen| assert!(quiz_hud(pen, &w, false).is_some()));
        let (right, lines) = asks(&mut w, "What is the status of Sadan?", ["Necromancer Lord", "Shaman Necromancer", "Apprentice Necromancer"]);
        assert_eq!((right, lines.len()), (Some(0), 1), "{lines:?}");
        assert!(lines[0].contains("ⓐ Necromancer Lord"));
        w.hear(&host, "§c[STATUE] Oruo the Omniscient§f: §6Steve §aanswered Question #1 correctly!");
        w.hear(&host, "§c[STATUE] Oruo the Omniscient§f: 2 questions left... Then you will have proven your worth to me!");
        assert_eq!(asks(&mut w, "How many Fairy Souls are there in Deep Caverns?", ["22 Fairy Souls", "26 Fairy Souls", "17 Fairy Souls"]).0, Some(0));
        w.hear(&host, "§c[STATUE] Oruo the Omniscient§f: One more question!");
        assert_eq!(asks(&mut w, "Which brother is on the Spider's Den?", ["Paul", "Richard", "Rick"]).0, Some(2));
    }
    #[test]
    fn only_the_button_itself_is_marked() {
        // As the game draws them: on the wall behind, five to eleven sixteenths along it.
        assert_eq!(pressed([0; 3], "stone_button", "wall", "north"), Some([[0.3125, 0.375, 0.875], [0.6875, 0.625, 1.0]]));
        assert_eq!(pressed([0; 3], "stone_button", "wall", "south"), Some([[0.3125, 0.375, 0.0], [0.6875, 0.625, 0.125]]));
        assert_eq!(pressed([0; 3], "stone_button", "wall", "east"), Some([[0.0, 0.375, 0.3125], [0.125, 0.625, 0.6875]]));
        assert_eq!(pressed([0; 3], "stone_button", "floor", "east"), Some([[0.375, 0.0, 0.3125], [0.625, 0.125, 0.6875]]));
        assert_eq!(pressed([0; 3], "oak_wall_sign", "", "west"), Some([[0.875, 0.25, 0.0], [1.0, 0.75, 1.0]]));
        assert_eq!(pressed([0; 3], "stone", "", ""), None);
    }
    #[test]
    fn boulders_and_levers_follow_the_room() {
        for turn in [0, 90, 180, 270] {
            let at = room("Boulder", turn);
            let Json::Map(all) = &*BOULDERS else { panic!() };
            let (pattern, moves) = &all[0];
            let mut made = Made::default();
            for (n, _) in pattern.chars().enumerate().filter(|c| c.1 == '1') {
                made.0.insert(spot(&at, [n as i32 % 7 * 3 - 9, 65, n as i32 / 7 * 3 - 9], 180), "stone");
            }
            assert_eq!(boulders(&made, &at).unwrap().len(), moves.items().len());

            let at = room("Water Board", turn);
            let mut made = Made::default();
            for z in [4, 3, 2] {
                made.0.insert(spot(&at, [0, 56, z], 0), "red_wool");
            }
            made.0.insert(spot(&at, [1, 78, 12], 0), "emerald_block");
            assert_eq!(gates(&made, &at), "012");
            assert!(levers(&made, &at).unwrap().iter().any(|l| l.water && l.at == spot(&at, [0, 60, -10], 0)));
        }
    }
    #[test]
    fn a_spoiled_water_board_gets_another_way() {
        // Whatever is closed, all opens within three runs.
        let Json::Map(boards) = &*WATER else { panic!() };
        for (_, board) in boards {
            for set in 1..32 {
                let mut closed: String = "01234".chars().enumerate().filter(|(n, _)| set >> n & 1 == 1).map(|c| c.1).collect();
                let mut runs = 0;
                while !closed.is_empty() {
                    if closed.len() == 3 {
                        assert_eq!(next_run(board, &closed).as_ref(), Some(&closed));
                    }
                    closed = turned_over(&closed, &next_run(board, &closed).unwrap());
                    runs += 1;
                    assert!(runs <= 3, "{set}");
                }
            }
        }
        for turn in [0, 90, 180, 270] {
            let at = room("Water Board", turn);
            let place = |name: &str| spot(&at, LEVERS.iter().find(|l| l.0 == name).unwrap().1, 0);
            let mut made = Made::default();
            made.0.insert(spot(&at, [-1, 77, 12], 0), "terracotta");
            for z in [4, 3, 2] {
                made.0.insert(spot(&at, [0, 56, z], 0), "red_wool");
            }
            let mut up = vec![place("water"), place("gold_block"), place("coal_block"), place("emerald_block")];
            let mut water = Water { redo: Redo::Close, ..Water::default() };
            let step = |water: &mut Water, made: &Made, up: &[Block], beat| flow(water, made, &at, &|b| up.contains(&b), beat);
            assert_eq!(step(&mut water, &made, &up, 100), None);
            assert_eq!(water.redo, Redo::Close);
            // Closed, it still runs down for a while.
            up.remove(0);
            made.0.insert(spot(&at, [0, 70, 12], 0), "water");
            for beat in [110, 120, 150] {
                assert_eq!(step(&mut water, &made, &up, beat), None);
            }
            made.0.remove(&spot(&at, [0, 70, 12], 0));
            assert_eq!(step(&mut water, &made, &up, 160), None);
            assert_eq!(step(&mut water, &made, &up, 200), Some(Told::Found));
            let times = |water: &Water, name: &str| water.levers.iter().find(|l| l.at == place(name)).unwrap().times.clone();
            assert!(times(&water, "gold_block").is_empty(), "already as it has to be");
            assert_eq!(times(&water, "coal_block"), [0.0], "has no part in it: put back");
            assert_eq!(times(&water, "emerald_block"), [0.0, 7.9]);
            assert_eq!(times(&water, "quartz_block"), [0.0, 10.0]);
            assert_eq!(times(&water, "water"), [0.0]);
            // Another player puts one back, then opens the water.
            up.retain(|b| *b != place("coal_block"));
            step(&mut water, &made, &up, 210);
            assert!(times(&water, "coal_block").is_empty());
            up.push(place("water"));
            step(&mut water, &made, &up, 220);
            assert_eq!(water.started, Some(220));
            // All was clicked and a door is left: on with the next.
            water.levers.iter_mut().for_each(|l| l.clicked = l.times.len());
            assert_eq!(step(&mut water, &made, &up, 230), None);
            assert_eq!(step(&mut water, &made, &up, 270), Some(Told::Close));
            made.0.retain(|_, name| *name != "red_wool");
            up.clear();
            for beat in [280, 290] {
                assert_eq!(step(&mut water, &made, &up, beat), None);
            }
            assert_eq!(step(&mut water, &made, &up, 330), Some(Told::Open));
        }
    }
    #[test]
    fn weirdos_are_believed_or_not() {
        assert_eq!(weirdo("The reward is not in my chest!"), Some(true));
        assert_eq!(weirdo("The reward is not in my chest. They are both lying."), Some(false));
        assert_eq!(weirdo("Both of them are telling the truth. Also, Hope has the reward in their chest."), Some(true));
        assert_eq!(weirdo("Hope is telling the truth."), Some(false));
        assert_eq!(weirdo("Hello."), None);
    }
    #[test]
    fn a_game_of_tic_tac_toe_is_never_lost() {
        fn play(board: [char; 9], own: bool) {
            let next = if own { best_moves(&board, 'O', 'X') } else { (0..9).filter(|n| board[*n] == ' ').collect() };
            for n in next {
                let mut then = board;
                then[n] = if own { 'O' } else { 'X' };
                if won(&then) {
                    assert!(own, "lost: {then:?}");
                } else {
                    play(then, !own);
                }
            }
        }
        let mut board = [' '; 9];
        board[0] = 'X';
        play(board, true);
        let mut board = [' '; 9];
        board[4] = 'X';
        play(board, true);
    }
    #[test]
    fn the_board_of_tic_tac_toe_is_read_from_its_frames() {
        // A wall at z = 10 that faces south; seen from the south, the left of it is the west.
        let mut made = Made::default();
        for x in -2..8 {
            for y in 68..75 {
                let board = (3..6).contains(&x) && (70..73).contains(&y);
                made.0.insert([x, y, 10], if board { "stone_button" } else { "stone" });
            }
        }
        made.0.insert([5, 72, 10], "air");
        let best = tic_moves(&made, &[([5.5, 72.5, 10.03125], 'X')]).unwrap();
        // Only the middle answers a corner.
        assert_eq!(best, [[4, 71, 10]]);
    }
    #[test]
    fn the_silverfish_slides_out() {
        let mut walls = vec![false; 361];
        // From the corner it slides along the wall to the last row; a stone stops it at the way out.
        walls[18 * 19 + 8] = true;
        let way = slides(&walls, [0, 0]);
        assert_eq!(way, [[0, 0], [0, 18], [7, 18]]);
        assert!(slides(&vec![false; 361], [0, 0]).is_empty());
    }
    fn near(id: u32, kind: &'static str, name: &str, at: Point) -> Near {
        Near { entity: mod_api::EntityRef::new(mod_api::WorldEpoch::new(1), id), id, kind, name: name.to_owned(), at }
    }
    #[test]
    fn blazes_are_told_by_the_names_over_them() {
        let all = [
            near(1, "blaze", "", [0.5, 70.0, 0.5]),
            near(2, "armor_stand", "§8[§7Lv15§8] §c§lBlaze §a9,000§f/§a9,000§c❤", [0.5, 72.0, 0.5]),
            near(3, "blaze", "", [5.5, 80.0, 0.5]),
            near(4, "armor_stand", "§8[§7Lv15§8] §c♨ §cBlaze §a12,500§f/§a12,500§c❤", [5.5, 82.0, 0.5]),
            near(5, "blaze", "", [9.5, 60.0, 0.5]),
            near(6, "armor_stand", "§8[§7Lv15§8] §cBlaze §a700§f/§a700§c❤", [9.5, 62.0, 0.5]),
        ];
        assert_eq!(blazes(&all, false), [(5, 700), (1, 9000), (3, 12500)]);
        assert_eq!(blazes(&all, true), [(3, 12500), (1, 9000), (5, 700)]);
    }
    #[test]
    fn the_ice_path_is_shown_from_the_silverfish() {
        for turn in [0, 90, 180, 270] {
            let at_room = room("Ice Path", turn);
            let mut made = Made::default();
            made.0.insert(spot(&at_room, [ICE_LOW + 8, 67, ICE_LOW + 18], 0), "cobblestone");
            let [x, _, z] = spot(&at_room, [ICE_LOW, 67, ICE_LOW], 0);
            let mut path = Path::default();
            ice_path(&mut path, &made, &at_room, &[near(1, "silverfish", "", [f64::from(x) + 0.5, 67.0, f64::from(z) + 0.5])]);
            assert_eq!(path.ways.len(), 2, "turned {turn}");
            assert_eq!(path.ways[0][0], [f64::from(x) + 0.5, 67.5, f64::from(z) + 0.5]);
            let [x, _, z] = spot(&at_room, [ICE_LOW + 7, 67, ICE_LOW + 18], 0);
            assert_eq!(path.ways[1][1], [f64::from(x) + 0.5, 67.5, f64::from(z) + 0.5]);
        }
    }
    #[test]
    fn ice_is_walked_whole() {
        for turn in [0, 90, 180, 270] {
            let at_room = room("Ice Fill", turn);
            let mut made = Made::default();
            let mut fill = |x: std::ops::RangeInclusive<i32>, y: i32, z: std::ops::RangeInclusive<i32>| {
                for x in x {
                    for z in z.clone() {
                        made.0.insert(spot(&at_room, [x, y, z], 0), "ice");
                    }
                }
            };
            fill(-1..=1, 68, -8..=-5);
            fill(-2..=2, 69, -3..=2);
            fill(-3..=3, 70, 4..=11);
            for at in [[1, 68, -8], [-1, 68, -5]] {
                made.0.remove(&spot(&at_room, at, 0));
            }
            let boards = boards(&made, &at_room);
            assert_eq!(boards.iter().map(|b| b.at.len()).collect::<Vec<_>>(), [10, 30, 56]);
            for board in &boards {
                let way = board.solve();
                assert_eq!(way.len(), board.at.len(), "turned {turn}");
                assert!(way.windows(2).all(|w| sides(w[0]).contains(&w[1])));
            }
        }
    }
    #[test]
    fn the_maze_is_solved_by_where_one_looks() {
        let pad = |x: i32, z: i32| Pad { at: [x, 69, z], cell: cell([0, 0], x, z).unwrap(), turn: 0.0, wrong: false };
        let mut all = Puzzles { pads: vec![pad(0, 0), pad(6, 6), pad(0, 8), pad(6, 14), pad(0, 16), pad(6, 22), pad(16, 0), pad(22, 6)], ..Puzzles::default() };
        // Off a pad of the first cell onto one of the second, looking south.
        teleported(&mut all, [6.5, 69.5, 6.0], [0.5, 69.5, 9.5], 0.0);
        assert!(all.pads[1].wrong && all.pads[2].wrong && !all.pads[0].wrong);
        assert_eq!(all.pads[all.order[0]].at, [0, 69, 16]);
    }
}
