// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The panel a new world is made in. The game keeps all that is chosen there: `engine/create.rs`
//! tells what it holds with `tell` and does with it what `take_asks` says.
mod editors;
mod form;
mod packs;
pub mod read;
mod rules;
mod scroll;

use super::{list, state};
use crate::{
    kit::Rect,
    lang::game,
    ui::{BODY, Button, MUTED, Memory, Ui, WHITE, faded, half, soft},
};
use std::{path::PathBuf, sync::Arc, time::Instant};

pub use form::{Cycle, Form};
pub use packs::{Experiment, Pack, Packs, icon};
pub use rules::{Rule, Value, changed};

const PAD: f32 = 15.0;
const WARN: u32 = 0xFFFF_D060;
const HEADING: u32 = 0xFFE8_C860;
/// Behind a row under the mouse, and behind the chosen one.
const HOVERED: u32 = 0x22FF_FFFF;
const CHOSEN: u32 = 0x44FF_FFFF;
/// How long the panel's contents take to come up, in seconds.
const COMES_UP: f32 = 0.17;

/// What the panel shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Form(Form),
    Rules(Arc<Vec<Rule>>),
    Experiments(Arc<Vec<Experiment>>),
    Packs(Arc<Packs>),
    /// The layers of a flat world, the top one first.
    Layers(Vec<Layer>),
    /// The game's flat worlds, and the code of the one that is chosen.
    Presets(Arc<Vec<Preset>>, String),
    /// All the biomes, and the chosen one's id.
    Biomes(Arc<Vec<Biome>>, String),
    Question(Question),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The item shown for it.
    pub item: String,
    pub name: String,
    pub height: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub item: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Biome {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Question {
    pub title: String,
    pub message: String,
    pub details: Vec<String>,
    pub yes: String,
    pub no: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Name(String),
    Seed(String),
    Tab(usize),
    /// Goes to the next choice, or to the one before.
    Cycle(Cycle, bool),
    Customize,
    OpenRules,
    OpenExperiments,
    OpenPacks,
    Create,
    /// Out of the page without what was changed in it.
    Back,
    /// Out of the page with it.
    Done,
    Rules(Vec<(String, Value)>),
    /// The ids of the experiments that are on.
    Experiments(Vec<String>),
    /// Selects the pack with this id, or no longer does.
    Take(String),
    Leave(String),
    Move { id: String, up: bool },
    Folder,
    Dropped(Vec<PathBuf>),
    RemoveLayer(usize),
    OpenPresets,
    Preset(usize),
    Code(String),
    Copy(String),
    Biome(usize),
    Answer(bool),
}

#[derive(Default)]
pub struct Panel {
    page: Option<Page>,
    asks: Vec<Ask>,
    /// When the page came up.
    since: Option<Instant>,
    rules: rules::View,
    experiments: packs::Experiments,
    packs: scroll::Scroll,
    layers: editors::Layers,
    presets: editors::Presets,
    biomes: editors::Biomes,
}

impl Panel {
    pub fn is_up(&self) -> bool {
        self.page.is_some()
    }

    fn turn(&mut self, page: Option<Page>) -> bool {
        let kind = |page: &Option<Page>| page.as_ref().map(std::mem::discriminant);
        let turns = kind(&page) != kind(&self.page);
        if turns {
            let asks = std::mem::take(&mut self.asks);
            match &page {
                // A question comes back to where it was asked.
                Some(Page::Question(_) | Page::Packs(_) | Page::Layers(_)) => {}
                Some(Page::Rules(rules)) => self.rules = rules::View::new(rules),
                Some(Page::Experiments(experiments)) => self.experiments = packs::Experiments::new(experiments),
                Some(Page::Presets(..)) => self.presets = editors::Presets::default(),
                Some(Page::Biomes(..)) => self.biomes = editors::Biomes::default(),
                Some(Page::Form(_)) | None => *self = Self { asks, ..Self::default() },
            }
            self.since = Some(Instant::now());
        }
        self.page = page;
        turns
    }
}

/// Tells what the panel shows; nothing while the planets or the game's own screen are to be seen.
pub fn tell(page: Option<Page>) {
    let mut held = state();
    let state = held.get();
    if state.create.turn(page) {
        state.memory = Memory::default();
    }
}

pub fn take_asks() -> Vec<Ask> {
    std::mem::take(&mut state().get().create.asks)
}

/// Whether the panel takes the place of this screen of the game's.
pub fn covers(screen: &str) -> bool {
    match state().get().create.page {
        Some(Page::Layers(_) | Page::Presets(..)) => screen == "world_create_flat",
        Some(Page::Biomes(..)) => screen == "world_create_buffet",
        // The game reads what worlds are made of before it leaves its list.
        Some(Page::Form(Form { waits: true, .. })) => screen == "world_select",
        Some(Page::Question(_)) => matches!(screen, "world_create" | "world_create_confirm"),
        Some(_) => screen == "world_create",
        None => false,
    }
}

pub fn drop_files(files: &[PathBuf]) {
    let mut held = state();
    let panel = &mut held.get().create;
    if !files.is_empty() && matches!(panel.page, Some(Page::Packs(_))) {
        panel.asks.push(Ask::Dropped(files.to_vec()));
    }
}

/// Where the panel is, and what goes where in it.
#[derive(Clone, Copy)]
struct Frame {
    y: f32,
    w: f32,
    h: f32,
    /// Where its contents begin, and how wide they are.
    left: f32,
    inner: f32,
    alpha: f32,
}

impl Frame {
    fn new([w, h]: [f32; 2], alpha: f32) -> Self {
        let wide = (w * 0.42).floor().clamp(206.0, 302.0).min(w - 32.0);
        let tall = (h - 16.0).clamp(150.0, 244.0);
        Self { y: half(h - tall).max(8.0), w: wide, h: tall, left: 16.0 + PAD, inner: wide - 2.0 * PAD, alpha }
    }
    /// Under the title.
    fn top(&self) -> f32 {
        self.y + PAD + 23.0
    }
    fn footer(&self) -> f32 {
        self.y + self.h - PAD - 20.0
    }
    /// What is `under` the top of the page's contents, down to the buttons.
    fn list(&self, under: f32) -> Rect {
        let top = self.top() + under;
        [self.left, top, self.inner, self.footer() - 8.0 - top]
    }
    /// Two places next to each other at this height.
    fn halves(&self, y: f32) -> [Rect; 2] {
        let short = half(self.inner - 4.0);
        [[self.left, y, short, 20.0], [self.left + short + 4.0, y, self.inner - short - 4.0, 20.0]]
    }
}

pub fn draw(ui: &mut Ui<'_>, panel: &mut Panel) {
    let Some(page) = panel.page.clone() else { return };
    let alpha = soft(panel.since.map_or(1.0, |since| since.elapsed().as_secs_f32() / COMES_UP));
    let frame = Frame::new([ui.w, ui.h], alpha);
    list::backed(ui, [16.0, frame.y, frame.w, frame.h]);
    let asks = &mut panel.asks;
    match &page {
        Page::Form(form) => form::draw(ui, frame, form, asks),
        Page::Rules(rules) => panel.rules.draw(ui, frame, rules, asks),
        Page::Experiments(experiments) => panel.experiments.draw(ui, frame, experiments, asks),
        Page::Packs(packs) => packs::draw(ui, frame, packs, &mut panel.packs, asks),
        Page::Layers(layers) => panel.layers.draw(ui, frame, layers, asks),
        Page::Presets(presets, code) => panel.presets.draw(ui, frame, presets, code, asks),
        Page::Biomes(biomes, chosen) => panel.biomes.draw(ui, frame, biomes, chosen, asks),
        Page::Question(question) => ask(ui, frame, question, asks),
    }
    if ui.key("escape").is_some() {
        asks.push(if matches!(page, Page::Question(_)) { Ask::Answer(false) } else { Ask::Back });
    }
}

fn title(ui: &mut Ui<'_>, frame: Frame, text: &str) {
    let text = ui.cut(text, (frame.inner / 1.5).floor(), "...");
    ui.draw.text_scaled(&text, [frame.left, frame.y + PAD], faded(WHITE, frame.alpha), true, 1.5);
}

/// The two buttons at the panel's bottom; whether the first was pressed.
fn done_or_back(ui: &mut Ui<'_>, frame: Frame, done: &str, active: bool, asks: &mut Vec<Ask>) -> bool {
    let [first, second] = frame.halves(frame.footer());
    let is_done = ui.button(&Button::new(first, game(done)).primary(true).active(active).alpha(frame.alpha));
    if ui.button(&Button::new(second, game("gui.cancel")).alpha(frame.alpha)) {
        asks.push(Ask::Back);
    }
    is_done
}

/// The heading of a part of a list, `lead` under the row before it.
fn heading(ui: &mut Ui<'_>, [x, y, w, h]: Rect, text: &str, alpha: f32) {
    ui.text(text, [x + 2.0, y + h - 15.0], faded(HEADING, alpha));
    ui.fill([x + 2.0, y + h - 4.0, w - 2.0, 1.0], faded(HOVERED, alpha));
}

const HEADING_TALL: f32 = 17.0;
/// Over a heading that isn't the first row.
const LEAD: f32 = 10.0;

fn backed(ui: &mut Ui<'_>, [x, y, w, h]: Rect, hovered: bool, chosen: bool, alpha: f32) {
    if hovered || chosen {
        ui.fill([x, y, w, h - 1.0], faded(if chosen { CHOSEN } else { HOVERED }, alpha));
    }
}

/// A switch in a list, which its whole row or place presses.
fn small_switch(ui: &mut Ui<'_>, [x, y]: [f32; 2], on: bool, alpha: f32) {
    ui.fill([x, y, 24.0, 13.0], faded(0xFF19_1919, alpha));
    ui.fill([x + 1.0, y + 1.0, 22.0, 11.0], faded(if on { 0xFF40_8850 } else { 0xFF3A_3A3A }, alpha));
    ui.fill([x + if on { 14.0 } else { 2.0 }, y + 2.0, 8.0, 9.0], faded(0xFFE0_E0E0, alpha));
}

/// Whether every word that is searched for is in the text.
fn matches(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// The dots after what takes a while.
fn dots() -> &'static str {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    &"..."[..now.map_or(0, |t| (t.as_millis() / 350 % 4) as usize)]
}

fn ask(ui: &mut Ui<'_>, frame: Frame, question: &Question, asks: &mut Vec<Ask>) {
    let (left, wide, alpha) = (frame.left, frame.inner, frame.alpha);
    let mut y = frame.y + PAD;
    for line in ui.split(&question.title, wide).iter().take(3) {
        ui.draw.text(line, [left, y], faded(WHITE, alpha), true);
        y += 11.0;
    }
    y += 8.0;
    let end = frame.footer() - 17.0;
    for line in ui.split(&question.message, wide) {
        if y > end {
            break;
        }
        ui.text(&line, [left, y], faded(BODY, alpha));
        y += 10.0;
    }
    y += 4.0;
    for detail in &question.details {
        if y > end {
            ui.text("...", [left + 6.0, y], faded(BODY, alpha));
            break;
        }
        let detail = ui.cut(&format!("- {detail}"), wide - 6.0, "...");
        ui.text(&detail, [left + 6.0, y], faded(MUTED, alpha));
        y += 10.0;
    }
    let [yes, no] = frame.halves(frame.footer());
    if ui.button(&Button::new(yes, &*question.yes).primary(true).alpha(alpha)) {
        asks.push(Ask::Answer(true));
    }
    if ui.button(&Button::new(no, &*question.no).alpha(alpha)) {
        asks.push(Ask::Answer(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_fits_the_screen() {
        for size @ [w, h] in [[320.0, 240.0], [427.0, 240.0], [534.0, 300.0], [960.0, 540.0]] {
            let frame = Frame::new(size, 1.0);
            assert!(16.0 + frame.w <= w - 16.0 && frame.y >= 8.0 && frame.y + frame.h <= h - 8.0, "{size:?}");
            let [_, top, _, tall] = frame.list(46.0);
            assert!(tall >= 60.0 && top + tall < frame.footer(), "{size:?}");
            let [a, b] = frame.halves(0.0);
            assert_eq!(a[0] + a[2] + 4.0, b[0]);
            assert_eq!(b[0] + b[2], frame.left + frame.inner);
        }
    }

    #[test]
    fn a_search_wants_every_word() {
        assert!(matches("Keep Inventory minecraft:keep_inventory", " KEEP  inv ") && matches("x", ""));
        assert!(!matches("Keep Inventory", "keep mobs"));
    }

    #[test]
    fn a_question_leaves_the_page_under_it_as_it_was() {
        let packs = || Some(Page::Packs(Arc::default()));
        let mut panel = Panel::default();
        assert!(panel.turn(packs()) && !panel.turn(packs()));
        panel.packs.reveal(9, &[20.0; 10], 60.0);
        assert!(panel.turn(Some(Page::Question(Question::default()))) && panel.turn(packs()));
        assert_eq!(panel.packs.to, 140.0);
        assert!(panel.turn(None) && !panel.is_up());
        assert_eq!(panel.packs.to, 0.0);
    }
}
