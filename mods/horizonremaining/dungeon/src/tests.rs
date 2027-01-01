//! Drives the menu as a player would, on a screen that only records what is drawn.

use crate::cfg::{self, Kind, Value};
use crate::gui::{Gui, Page, Want};
use crate::pen::Pen;
use mod_api::prelude::*;
use mod_api::{ClientHost, ClientModifiers, DrawContext, GuiDraw, GuiVertex, Host};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The options are one for the whole mod: tests that touch them take turns.
pub fn alone() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut all = cfg::Cfg::new();
    for feature in crate::features().filter(|f| matches!(f.cat, cfg::Cat::Dungeon | cfg::Cat::Floor7)) {
        all.switch(feature.id);
    }
    ASKED.iter().for_each(|id| all.put(id, Value::Bool(true)));
    all.dirty = false;
    *cfg::change() = all;
    turn
}

pub fn lang(text: &str) -> HashMap<String, String> {
    let entry = |line: &str| {
        let (key, value) = line.trim().trim_end_matches(',').split_once("\": \"")?;
        Some((key.trim_start_matches('"').to_owned(), value.trim_end_matches('"').to_owned()))
    };
    text.lines().filter_map(entry).collect()
}
#[derive(Default)]
pub struct Fake {
    pub now: Cell<u64>,
    pub words: HashMap<String, String>,
}
impl Host for Fake {}
mod_api::impl_host_areas!(Fake);
impl ClientHost for Fake {}
mod_api::impl_client_host_areas!(Fake, except(client_input, config));
impl ConfigClientHost for Fake {
    fn translate(&self, key: &str) -> Option<String> {
        self.words.get(key).cloned()
    }
}
impl ClientInputClientHost for Fake {
    fn millis(&self) -> u64 {
        self.now.get()
    }
    fn modifiers(&self) -> ClientModifiers {
        ClientModifiers::default()
    }
}

/// The game font's widths.
pub fn wide(c: char) -> f32 {
    match c {
        'i' | '!' | '.' | ',' | ':' | '\'' | '|' => 2.0,
        'l' => 3.0,
        't' | 'I' | ' ' | '[' | ']' => 4.0,
        'f' | 'k' | '(' | ')' | '"' => 5.0,
        _ => 6.0,
    }
}
pub struct Screen {
    pub size: [f32; 2],
    pub log: String,
    clips: usize,
    poses: Vec<[f32; 4]>,
}
impl Screen {
    pub fn new(size: [f32; 2]) -> Self {
        Self { size, log: String::new(), clips: 0, poses: Vec::new() }
    }
}
/// The numbers in what a pose reads as: x, y, turn, scale.
fn posed(push: &GuiDraw) -> [f32; 4] {
    let said = format!("{push:?}");
    let numbers: Vec<f32> = said.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter_map(|n| n.parse().ok()).collect();
    [numbers[0], numbers[1], numbers[2], numbers[3]]
}
impl DrawContext for Screen {
    fn size(&self) -> [f32; 2] {
        self.size
    }
    fn fill(&mut self, [x, y, w, h]: [f32; 4], argb: u32) {
        writeln!(self.log, "F\t{x}\t{y}\t{w}\t{h}\t{argb:08X}").unwrap();
    }
    fn fill_gradient(&mut self, [x, y, w, h]: [f32; 4], top: u32, bottom: u32) {
        writeln!(self.log, "G\t{x}\t{y}\t{w}\t{h}\t{top:08X}\t{bottom:08X}\ty").unwrap();
    }
    fn triangles(&mut self, triangles: &[[GuiVertex; 3]]) {
        if triangles.len() > 2 {
            for t in triangles {
                self.quad([t[0].pos, t[1].pos, t[2].pos, t[2].pos], t[0].argb);
            }
        } else if let [[a, _, c], [_, _, d]] = triangles {
            let ([x, y], [right, below]) = (a.pos, c.pos);
            writeln!(self.log, "G\t{x}\t{y}\t{}\t{}\t{:08X}\t{:08X}\tx", right - x, below - y, a.argb, d.argb).unwrap();
        }
    }
    fn quad(&mut self, p: [[f32; 2]; 4], argb: u32) {
        let all: Vec<String> = p.iter().flatten().map(f32::to_string).collect();
        writeln!(self.log, "Q\t{}\t{argb:08X}", all.join("\t")).unwrap();
    }
    fn text(&mut self, text: &str, at: [f32; 2], argb: u32, shadow: bool) {
        self.text_scaled(text, at, argb, shadow, 1.0);
    }
    fn text_scaled(&mut self, text: &str, [x, y]: [f32; 2], argb: u32, _: bool, scale: f32) {
        writeln!(self.log, "T\t{x}\t{y}\t{argb:08X}\t{text}\t{scale}\t{}", self.text_width(text) * scale).unwrap();
    }
    fn sprite(&mut self, name: &str, _: [f32; 4], [x, y, w, h]: [f32; 4], _: Option<u32>) -> bool {
        writeln!(self.log, "S\t{x}\t{y}\t{w}\t{h}\t{}", name.trim_start_matches("dungeon:")).unwrap();
        true
    }
    fn gui_paint(&mut self, draws: &[GuiDraw]) -> Result<(), mod_api::text::TextFormError> {
        for draw in draws {
            match draw {
                GuiDraw::Push(_) => self.poses.push(posed(draw)),
                GuiDraw::Pop => drop(self.poses.pop()),
                GuiDraw::Text { text, color, .. } => {
                    let [x, y, _, k] = *self.poses.last().expect("a pose");
                    let text = text.plain();
                    let bold = text.chars().count() as f32;
                    writeln!(self.log, "T\t{x}\t{y}\t{color:08X}\t{text}\t{k}\t{}", (self.text_width(&text) + bold) * k).unwrap();
                }
                GuiDraw::PlayerFace { .. } => {
                    let [x, y, turn, k] = *self.poses.last().expect("a pose");
                    let corner = |a: f32, b: f32| [x + (a * turn.cos() - b * turn.sin()) * k, y + (a * turn.sin() + b * turn.cos()) * k];
                    self.quad([corner(-8.0, -8.0), corner(-8.0, 8.0), corner(8.0, 8.0), corner(8.0, -8.0)], 0xFFC6_8E6A);
                    self.quad([corner(-8.0, -8.0), corner(-8.0, -3.0), corner(8.0, -3.0), corner(8.0, -8.0)], 0xFF4A_3020);
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn item_stack(&mut self, _: &mod_api::ItemStack, [x, y]: [f32; 2], size: f32) -> bool {
        self.fill([x + 1.0, y + 1.0, size - 2.0, size - 2.0], 0xFF80_8080);
        true
    }
    fn text_width(&self, text: &str) -> f32 {
        text.chars().map(wide).sum()
    }
    fn push_clip(&mut self, [x, y, w, h]: [f32; 4]) -> Result<(), mod_api::GuiClipRefusal> {
        self.clips += 1;
        writeln!(self.log, "C\t{x}\t{y}\t{w}\t{h}").unwrap();
        Ok(())
    }
    fn pop_clip(&mut self) -> Result<(), mod_api::GuiClipRefusal> {
        self.clips -= 1;
        writeln!(self.log, "P").unwrap();
        Ok(())
    }
}
/// Writes a drawing for the picture maker, when asked.
pub fn picture(name: &str, log: &str) {
    if let Ok(folder) = std::env::var("DUNGEON_PREVIEW") {
        std::fs::write(format!("{folder}/{name}.txt"), log).unwrap();
    }
}
/// What `draw` puts on a screen this large.
pub fn drawn(size: [f32; 2], host: &Fake, draw: impl FnOnce(&mut Pen)) -> String {
    let mut screen = Screen::new(size);
    draw(&mut Pen::new(&mut screen, host, host.now.get()));
    assert!(screen.clips == 0 && screen.poses.is_empty(), "a clip or a pose stays open");
    screen.log
}

struct Player {
    gui: Gui,
    host: Fake,
    size: [f32; 2],
    mouse: [f32; 2],
}
impl Player {
    fn new(page: Page) -> Self {
        let mut gui = Gui::default();
        gui.open(page);
        let host = Fake { now: Cell::new(1000), words: lang(include_str!("../assets/dungeon/lang/fr_fr.json")) };
        Self { gui, host, size: [960.0, 540.0], mouse: [1.0, 500.0] }
    }
    fn look(&mut self) -> String {
        self.host.now.set(self.host.now.get() + 1000);
        let (gui, mouse) = (&mut self.gui, self.mouse);
        drawn(self.size, &self.host, |pen| {
            pen.mouse = mouse;
            gui.draw(pen);
        })
    }
    fn find(&mut self, text: &str) -> [f32; 2] {
        self.look();
        let log = self.look();
        let line = log.lines().rev().find(|l| l.starts_with('T') && l.split('\t').nth(4) == Some(text)).unwrap_or_else(|| panic!("{text} is not on screen:\n{log}"));
        let mut parts = line.split('\t').skip(1).map(|n| n.parse::<f32>().unwrap());
        [parts.next().unwrap() + 1.0, parts.next().unwrap() + 2.0]
    }
    fn click(&mut self, text: &str, button: i32) {
        self.mouse = self.find(text);
        self.gui.press(self.mouse, button, false, self.size);
        self.gui.release();
    }
}

#[test]
fn every_option_has_its_own_name_and_is_read() {
    let _alone = alone();
    let (mut ids, mut features) = (HashSet::new(), HashSet::new());
    for feature in crate::features() {
        assert!(features.insert(feature.id), "{} twice", feature.id);
        assert!(feature.tip.iter().all(|t| !t.is_empty()), "{} says nothing", feature.id);
        for set in feature.sets.iter().filter(|s| !matches!(s.kind, Kind::Head | Kind::Button(_))) {
            assert!(ids.insert(set.id), "{} twice", set.id);
        }
    }
    // What exists is asked for somewhere besides where it is listed.
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path());
    let source: String = files.filter(|f| f.extension().is_some_and(|e| e == "rs") && !f.ends_with("tests.rs")).map(|f| std::fs::read_to_string(f).unwrap()).collect();
    for id in &ids {
        assert!(id.starts_with("class.") || source.matches(&format!("\"{id}\"")).count() > 1, "nothing reads {id}");
    }
}
#[test]
fn no_one_asks_a_client_what_only_a_server_knows() {
    for source in [include_str!("world.rs"), include_str!("gear.rs"), include_str!("looks.rs"), include_str!("puzzles.rs"), include_str!("foes.rs")] {
        assert!(!source.contains(".all_entities("));
    }
}
#[test]
fn a_face_is_of_the_line_or_of_who_was_seen() {
    use crate::run::{face, who};
    assert_eq!(who("§8[§r§b342§r§8] §r§aSomey §r§f(§r§dArcher L§r§f)").as_deref(), Some("Somey"));
    assert_eq!(who("§8[§r§b342§r§8] §r§aSomey §r§f(§r§cDEAD§r§f)").as_deref(), Some("Somey"));
    assert_eq!(who("§r§b§lParty §r§f(5)"), None);
    assert_eq!(face(Some((7, true)), Some(9)), Some(7));
    assert_eq!(face(Some((7, false)), Some(9)), Some(9));
    assert_eq!(face(Some((7, false)), None), Some(7));
    assert_eq!(face(None, Some(9)), Some(9));
    assert_eq!(face(None, None), None);
}
/// What refuses a click, takes a key or writes to the party, asked for apart.
const ASKED: [&str; 21] = [
    "simon.block", "simon.tell", "simon.again", "arrows.block", "puzzles.quiz_block", "puzzles.weirdos_block", "puzzles.tic_block", "puzzles.blaze_done", "leapmenu.keys",
    "leapmenu.tell", "party.commands", "party.chat", "invincible.tell", "score.mimic", "score.prince", "score.bat", "score.say270", "score.say300", "dragons.time",
    "dragons.spray", "dragons.arrows",
];
#[test]
fn everything_waits_to_be_turned_on() {
    let cfg = cfg::Cfg::new();
    // The menu itself, its colours, and the terminals to train on.
    let shown = ["gui", "class", "sims"];
    crate::features().filter(|f| !shown.contains(&f.id)).for_each(|f| assert!(!cfg.feature(f.id), "{} is on", f.id));
    ASKED.iter().for_each(|id| assert_eq!(cfg.value(id), Some(&Value::Bool(false)), "{id}"));
    assert!(cfg::Cfg::read("f\tdoors\t1\n").feature("doors"), "what is turned on stays so");
}
#[test]
fn elements_of_the_hud_show_an_example() {
    let _alone = alone();
    for element in crate::HUDS.iter().copied().flatten() {
        let world = crate::world::World::default();
        let log = drawn([960.0, 540.0], &Fake::default(), |pen| {
            let size = (element.draw)(pen, &world, true).unwrap_or_else(|| panic!("{} has no example", element.id));
            assert!(size[0] > 3.0 && size[1] > 3.0, "{} is {size:?}", element.id);
            assert!((element.draw)(pen, &world, false).is_none(), "{} shows outside", element.id);
        });
        assert!(!log.is_empty());
    }
}
#[test]
fn the_menu_opens_features_and_keeps_what_is_chosen() {
    let _alone = alone();
    let mut p = Player::new(Page::Menu);
    let log = p.look();
    picture("menu", &log);
    // Further down in its column.
    p.mouse = [190.0, 200.0];
    p.look();
    p.gui.wheel(-20.0);
    p.click("Secrets", 0);
    assert!(!cfg::on("secrets"));
    p.click("Secrets", 1);
    p.click("Highlight Clicked Secret", 0);
    assert!(!cfg::is("secrets.mark"));
    let log = p.look();
    picture("secrets", &log);
    let kept = cfg::Cfg::read(&cfg::cfg().write());
    assert_eq!(kept.value("secrets.mark"), Some(&Value::Bool(false)));
    assert!(!kept.feature("secrets") && kept.feature("doors"));
    assert!(p.gui.wants.iter().any(|w| matches!(w, Want::Click(_))));
}
#[test]
fn the_map_has_its_preview() {
    let _alone = alone();
    let mut p = Player::new(Page::Menu);
    p.gui.show("map");
    p.look();
    let log = p.look();
    picture("map", &log);
    for (style, name) in [(2, "names"), (4, "secrets_and_names")] {
        cfg::change().put("map.style", Value::Pick(style));
        cfg::change().put("map.names", Value::Pick(2));
        cfg::change().put("map.extra", Value::Bool(true));
        let log = drawn([140.0, 150.0], &p.host, |pen| pen.moved([5.0; 2], 1.0, crate::mapdraw::preview));
        assert!(log.lines().filter(|l| l.starts_with('T')).count() > 5);
        picture(&format!("map_{name}"), &log);
    }
}
#[test]
fn elements_move_on_the_hud_page() {
    let _alone = alone();
    let mut p = Player::new(Page::Hud);
    let log = p.look();
    picture("hud", &log);
}
