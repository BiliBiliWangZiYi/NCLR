// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What is written and pressed over the stars the player's servers are. The stars themselves are in
//! `engine/servers.rs`, which tells of them with `show` and does what `take_asks` says.
mod card;
mod form;
mod list;
pub mod look;
pub mod names;

use super::{DOUBLE, Phase, SUBTITLE, State, state};
use crate::{
    lang::{game, tr, trf},
    ui::{Button, ERROR, Memory, Ui, WHITE, half},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const SHIFT: u32 = 1;

/// What a server answered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Pinging,
    Online,
    OtherVersion,
    Unreachable,
}

/// One of the player's servers, or a world open on the local network.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    /// Tells it from the others, also from one with the same address.
    pub key: String,
    pub name: String,
    pub address: String,
    /// The address as it can be shown.
    pub shown: String,
    pub lan: bool,
    pub status: Status,
    pub ms: Option<u64>,
    /// How many play there, and how many can.
    pub players: Option<[i64; 2]>,
    /// Who plays there.
    pub names: Vec<String>,
    /// What it says of itself.
    pub motd: Vec<look::Piece>,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub phase: Phase,
    /// The saved ones, and those on the local network after them. After the last one are the planet
    /// that adds one and the wormhole.
    pub servers: Arc<Vec<Server>>,
    /// The star under the mouse and where its name goes.
    pub hovered: Option<(usize, [f32; 2])>,
    pub over_focused: bool,
    /// How far the flight into one is, and what is flown to.
    pub launch: f32,
    pub flies_to: String,
    /// The list is shown in place of the stars' buttons.
    pub listed: bool,
    /// Which one the card is about.
    pub selected: Option<String>,
    /// Addresses are not to be seen.
    pub hides: bool,
    /// Shown in place of the list and the card.
    pub panel: Option<Panel>,
    /// Whether what is typed in the panel can be an address.
    pub valid: bool,
}

/// What is asked in place of a screen of the game's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panel {
    /// `edits`: the server is there already. `packs`: whether its resource packs are taken.
    Form { edits: bool, name: String, address: String, packs: Option<bool> },
    Direct { address: String, recent: Vec<String> },
    /// About the selected one.
    Delete { name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Back,
    /// To the list, or back from it.
    List,
    /// The wheel turned.
    Zoom(i32),
    Select(String),
    Join(String),
    Add,
    Direct,
    Edit,
    Delete,
    /// Moves the selected one a place down, or up.
    Move(bool),
    /// Moves this one to a place among the saved ones.
    MoveTo(String, usize),
    Refresh,
    /// The panel's buttons.
    Save,
    Packs,
    Connect,
    Cancel,
    Erase,
}

#[derive(Default)]
pub(super) struct View {
    scene: Option<Scene>,
    asks: Vec<Ask>,
    list: list::View,
    form: form::View,
    clicked: Option<Instant>,
    /// Since when the panel is there.
    opened: Option<Instant>,
}

/// Which panel it is, whatever is typed in it.
fn kind(panel: Option<&Panel>) -> Option<(std::mem::Discriminant<Panel>, bool)> {
    panel.map(|p| (std::mem::discriminant(p), matches!(p, Panel::Form { edits: true, .. })))
}

/// Tells what the scene shows; nothing while it isn't there.
pub fn show(scene: Option<Scene>) {
    let mut held = state();
    let state = held.get();
    let before = state.servers.scene.as_ref();
    if scene.is_none() && before.is_some() {
        state.servers = View::default();
        state.memory = Memory::default();
        return;
    }
    let now = scene.as_ref().and_then(|s| s.panel.as_ref());
    if kind(before.and_then(|s| s.panel.as_ref())) != kind(now) {
        // What was pressed so far was meant for what was there before.
        state.memory = Memory::default();
        state.servers.opened = Some(Instant::now());
        state.servers.form = now.map(form::View::new).unwrap_or_default();
    }
    state.servers.scene = scene;
}

pub fn take_asks() -> Vec<Ask> {
    std::mem::take(&mut state().get().servers.asks)
}

/// The name and the address in the panel, if one is there.
pub fn typed() -> Option<[String; 2]> {
    let mut held = state();
    let view = &held.get().servers;
    view.scene.as_ref()?.panel.as_ref().map(|_| view.form.typed())
}

/// Whether the stars take the place of this screen of the game's.
pub(super) fn covers(state: &State, screen: &str) -> bool {
    state.servers.is_up()
        && matches!(screen, "title" | "multiplayer" | "add_server" | "edit_server" | "direct_connect" | "server_delete")
}

impl View {
    pub(super) fn is_up(&self) -> bool {
        self.scene.is_some()
    }

    pub(super) fn draw(&mut self, ui: &mut Ui<'_>) {
        let Some(scene) = &self.scene else { return };
        let whole = [0.0, 0.0, ui.w, ui.h];
        let open_for = self.opened.map_or(Duration::MAX, |at| at.elapsed());
        let selected = scene.selected.as_ref().and_then(|key| scene.servers.iter().find(|s| s.key == *key));
        let asks = &mut self.asks;
        match (scene.phase, &scene.panel) {
            (Phase::Launch, _) => {
                super::flight(ui, scene.launch, &trf("space.flying", &[&scene.flies_to]));
                back(ui, asks);
            }
            // Escape works on the way as well.
            (Phase::Flying, _) => back(ui, asks),
            (_, Some(Panel::Form { edits, packs, .. })) => self.form.edit(ui, [*edits, scene.valid], *packs, asks),
            (_, Some(Panel::Direct { recent, .. })) => self.form.direct(ui, scene.valid, recent, scene.hides, asks),
            (Phase::Overview | Phase::Focus, panel) if scene.listed => {
                let question = panel.as_ref().and_then(|p| if let Panel::Delete { name } = p { Some((name.as_str(), open_for)) } else { None });
                self.list.draw(ui, scene, selected, question, asks);
                if question.is_none() && !list::covers([ui.w, ui.h], ui.mouse) {
                    if let Some((i, at)) = scene.hovered {
                        label(ui, scene, i, at);
                        if ui.pressed(whole, 0) {
                            asks.push(scene.servers.get(i).map_or_else(|| other(scene, i), |s| Ask::Select(s.key.clone())));
                        }
                    }
                    zoom(ui, asks);
                }
            }
            (_, Some(Panel::Delete { name })) => {
                if let Some(server) = selected {
                    card::draw(ui, server, scene.hides, None, Some((name, open_for)), asks);
                }
            }
            (Phase::Overview, None) => overview(ui, scene, asks),
            (Phase::Focus, None) => {
                back(ui, asks);
                if let Some(server) = selected {
                    keys(ui, server, asks);
                    card::draw(ui, server, scene.hides, None, None, asks);
                    if scene.over_focused && ui.pressed(whole, 0) && twice(&mut self.clicked) {
                        asks.push(Ask::Join(server.key.clone()));
                    }
                }
            }
        }
    }
}

/// Whether this click is the second one of a double click.
fn twice(before: &mut Option<Instant>) -> bool {
    let now = Instant::now();
    let twice = before.is_some_and(|before| now - before < DOUBLE);
    *before = (!twice).then_some(now);
    twice
}

fn back(ui: &Ui<'_>, asks: &mut Vec<Ask>) {
    if ui.key("escape").is_some() {
        asks.push(Ask::Back);
    }
}

fn zoom(ui: &mut Ui<'_>, asks: &mut Vec<Ask>) {
    let turned = ui.scrolled([0.0, 0.0, ui.w, ui.h]);
    if turned.abs() >= 0.5 {
        asks.push(Ask::Zoom(turned.round() as i32));
    }
}

/// What the planet after the servers does, or the wormhole.
fn other(scene: &Scene, i: usize) -> Ask {
    if i == scene.servers.len() { Ask::Add } else { Ask::Direct }
}

/// The keys for the server the card is about.
fn keys(ui: &Ui<'_>, server: &Server, asks: &mut Vec<Ask>) {
    if ui.key("f5").is_some() {
        asks.push(Ask::Refresh);
    }
    for (name, down) in [("up", false), ("down", true)] {
        if ui.key(name).is_some_and(|held| held & SHIFT != 0) && !server.lan {
            asks.push(Ask::Move(down));
        }
    }
}

/// The buttons under the stars, and the name of the one under the mouse.
fn overview(ui: &mut Ui<'_>, scene: &Scene, asks: &mut Vec<Ask>) {
    back(ui, asks);
    if ui.key("f5").is_some() {
        asks.push(Ask::Refresh);
    }
    ui.draw.text(&tr("space.servers"), [14.0, 12.0], WHITE, true);
    if scene.servers.is_empty() {
        ui.draw.text(&tr("space.no_servers"), [14.0, 26.0], 0xFFA8_B4CC, true);
    }
    let mut x = 12.0;
    for (key, ask) in [("back", Ask::Back), ("list", Ask::List)] {
        let label = tr(&format!("space.{key}"));
        let wide = (ui.width(&label) + 16.0).max(40.0);
        if ui.button(&Button::new([x, ui.h - 32.0, wide, 20.0], label)) {
            asks.push(ask);
        }
        x += wide + 4.0;
    }
    zoom(ui, asks);
    let Some((i, at)) = scene.hovered else { return };
    label(ui, scene, i, at);
    let whole = [0.0, 0.0, ui.w, ui.h];
    let server = scene.servers.get(i);
    if ui.pressed(whole, 0) {
        asks.push(server.map_or_else(|| other(scene, i), |s| Ask::Join(s.key.clone())));
    } else if ui.pressed(whole, 1) || ui.pressed(whole, 2) {
        asks.push(server.map_or_else(|| other(scene, i), |s| Ask::Select(s.key.clone())));
    }
}

/// The name over a star, and how the server is.
fn label(ui: &mut Ui<'_>, scene: &Scene, i: usize, at: [f32; 2]) {
    let server = scene.servers.get(i);
    let title = match server {
        Some(server) => server.name.clone(),
        None => tr(if i == scene.servers.len() { "space.add_server" } else { "space.connect.title" }),
    };
    let title = ui.cut(&title, (ui.w - 20.0).min(240.0), "...");
    let under = server.map(look::summary);
    let wide = under.iter().map(|text| ui.width(text)).fold(ui.width(&title), f32::max) + 10.0;
    let tall = if under.is_some() { 24.0 } else { 14.0 };
    let x = (at[0] - wide / 2.0).clamp(2.0, (ui.w - wide - 2.0).max(2.0)).floor();
    let y = (at[1] - tall - 4.0).clamp(2.0, ui.h - tall - 2.0).floor();
    ui.fill([x, y, wide, tall], 0xB010_1420);
    ui.centered(&title, [x + half(wide), y + 3.0], WHITE);
    if let Some(text) = under {
        ui.centered(&text, [x + half(wide), y + 13.0], SUBTITLE);
    }
}

/// Asks whether to delete a server, from `top` on, with the two buttons at these heights.
fn question(
    ui: &mut Ui<'_>,
    (name, open_for): (&str, Duration),
    [left, top, wide]: [f32; 3],
    buttons: [f32; 2],
    asks: &mut Vec<Ask>,
) {
    let mut y = top;
    for line in ui.split(&game("selectServer.deleteQuestion"), wide) {
        ui.text(&line, [left, y], WHITE);
        y += 10.0;
    }
    y += 6.0;
    for line in ui.split(&crate::lang::fill(&game("selectServer.deleteWarning"), &[&name]), wide) {
        if y + 9.0 <= buttons[0] {
            ui.text(&line, [left, y], ERROR);
        }
        y += 10.0;
    }
    let erase = Button::new([left, buttons[0], wide, 20.0], game("selectServer.deleteButton")).active(open_for >= super::delete::CAREFUL);
    let erases = ui.button(&erase);
    let keeps = ui.button(&Button::new([left, buttons[1], wide, 20.0], game("gui.cancel")));
    if erases {
        asks.push(Ask::Erase);
    } else if keeps || ui.key("escape").is_some() {
        asks.push(Ask::Cancel);
    }
}

#[cfg(test)]
pub(super) fn covers_only_its_own_screens() {
    let is_covered = |screen: &str| super::covers(screen);
    assert!(!is_covered("multiplayer") && !is_covered("title"));
    show(Some(Scene { phase: Phase::Overview, ..Scene::default() }));
    assert!(super::is_up() && is_covered("multiplayer") && is_covered("title") && is_covered("server_delete"));
    assert!(!is_covered("multiplayer_warning") && !is_covered("disconnected") && !is_covered("world_select"));
    assert!(typed().is_none());
    let form = |address: &str| Panel::Form { edits: false, name: "Mine".into(), address: address.into(), packs: None };
    super::key("key.keyboard.enter", 0, false);
    show(Some(Scene { panel: Some(form("a.net")), ..Scene::default() }));
    assert!(state().get().memory.input.keys.is_empty());
    assert_eq!(typed(), Some(["Mine".into(), "a.net".into()]));
    // What the game was told comes back, and what was typed since stays.
    show(Some(Scene { panel: Some(form("a.ne")), ..Scene::default() }));
    assert_eq!(typed(), Some(["Mine".into(), "a.net".into()]));
    state().get().servers.asks.push(Ask::Save);
    assert_eq!(take_asks(), [Ask::Save]);
    show(None);
    assert!(!super::is_up() && typed().is_none());
}
