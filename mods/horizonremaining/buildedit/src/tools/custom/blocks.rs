//! Custom tools without code: rules put together by hand, each a "where" and a "what". A tool
//! made so is a script like any other; the rules stand in a comment at its top, so that they can
//! be opened again.
use super::{entries, window};
use crate::api::Cx;
use crate::editor::form::{self, Hint, Number};
use crate::editor::{Wish, theme, widgets, wish};
use crate::masks::{Node, words};
use crate::panels::masks::Masks;
use crate::script::declare::Kind;
use crate::world::states::States;
use egui::{RichText, Ui};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const HEAD: &str = "--[==[rules\n";
const END: &str = "\n]==]";

/// What happens to a block a rule takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Act {
    #[default]
    Turn,
    Top,
    Under,
    Remove,
    Keep,
}
const ACTS: &[(Act, &str, &str)] = &[
    (Act::Turn, "Turn it into", "The block becomes one of the blocks you choose."),
    (Act::Top, "Put on top of it", "The block stays, and one of yours goes above it if there is room."),
    (Act::Under, "Hang below it", "The block stays, and one of yours goes below it if there is room."),
    (Act::Remove, "Remove it", "The block becomes air."),
    (Act::Keep, "Leave it alone", "Nothing happens to it, and the rules below are not asked either."),
];
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    /// The text of a mask; empty takes every block.
    only: String,
    /// Percent of the places it takes that change.
    chance: f32,
    act: Act,
    /// The block in hand instead of `blocks`.
    hand: bool,
    blocks: Vec<(String, f32)>,
}
impl Default for Rule {
    fn default() -> Self {
        Self { only: String::new(), chance: 100.0, act: Act::Turn, hand: true, blocks: vec![] }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub name: String,
    pub about: String,
    /// A brush, else an operation on the selection.
    pub brush: bool,
    pub rules: Vec<Rule>,
}
impl Default for Recipe {
    fn default() -> Self {
        Self { name: "My Tool".into(), about: String::new(), brush: true, rules: vec![Rule::default()] }
    }
}
/// `[[..]]` with as many `=` as the text needs.
fn long(text: &str) -> String {
    let level = (0..).map(|n| "=".repeat(n)).find(|l| !text.contains(&format!("]{l}]")) && !text.ends_with(&format!("]{l}"))).unwrap_or_default();
    format!("[{level}[{text}]{level}]")
}
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " "))
}
impl Recipe {
    pub fn read(script: &str) -> Option<Self> {
        let json = script.strip_prefix(HEAD)?;
        serde_json::from_str(&json[..json.find(END)?]).ok()
    }
    pub fn script(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default().replace("]==]", "\\u005d==]");
        let about = if self.about.trim().is_empty() { "Made with rules." } else { self.about.trim() };
        let mut s = format!("{HEAD}{json}{END}\n-- Made without code: \"Edit\" in Custom tools opens the rules. Saving them writes this script anew.\n");
        let _ = writeln!(s, "tool {{\n    name = {},\n    about = {},\n    kind = \"{}\",\n    icon = {{ light = \"M3 6H12M3 12H12M3 18H12\", amber = \"M15 4H21V10H15ZM15 14H21V20H15Z\" }},\n}}\n", quoted(&self.name), quoted(about), if self.brush { "brush" } else { "operation" });
        for (i, r) in self.rules.iter().enumerate().filter(|(_, r)| !r.hand && !r.blocks.is_empty()) {
            let all: Vec<String> = r.blocks.iter().map(|(b, share)| format!("{{ block = blockState({}), share = {share} }}", quoted(b))).collect();
            let _ = writeln!(s, "local blocks{} = {{ {} }}", i + 1, all.join(", "));
        }
        s += "\n-- The first rule that takes a block decides what happens to it.\nlocal function change(x, y, z)\n";
        for (i, r) in self.rules.iter().enumerate() {
            let mut when = Vec::new();
            if !r.only.trim().is_empty() {
                when.push(format!("fits(x, y, z, {})", long(r.only.trim())));
            }
            if let Some(y) = match r.act { Act::Top => Some("y + 1"), Act::Under => Some("y - 1"), _ => None } {
                when.push(format!("isReplaceable(getBlock(x, {y}, z))"));
            }
            if r.chance < 100.0 {
                when.push(format!("chance({})", f64::from(r.chance) / 100.0));
            }
            let block = if r.hand { "activeBlock()".to_owned() } else if r.blocks.is_empty() { "nil".into() } else { format!("pick(blocks{})", i + 1) };
            let what = match r.act {
                Act::Turn => format!("return {block}"),
                Act::Top | Act::Under if block == "nil" => "return".into(),
                Act::Top => format!("setBlock(x, y + 1, z, {block}) return"),
                Act::Under => format!("setBlock(x, y - 1, z, {block}) return"),
                Act::Remove => "return blocks.air".into(),
                Act::Keep => "return".into(),
            };
            // A bare `return` has to stand last in its block, so each rule is one.
            let _ = writeln!(s, "    if {} then {what} end", if when.is_empty() { "true".to_owned() } else { when.join(" and ") });
        }
        s += "end\n\n";
        s += if self.brush {
            "function paint(x, y, z)\n    return change(x, y, z)\nend\n"
        } else {
            "function run(box)\n    for y = box.min.y, box.max.y do\n        for z = box.min.z, box.max.z do\n            for x = box.min.x, box.max.x do\n                if isSelected(x, y, z) then\n                    local block = change(x, y, z)\n                    if block then setBlock(x, y, z, block) end\n                end\n            end\n        end\n    end\nend\n"
        };
        s
    }
}

/// To start from: name, sentence, brush, and the rules (where, percent, what, blocks).
#[allow(clippy::type_complexity)]
const READY: &[(&str, &str, bool, &[(&str, f32, Act, &[(&str, f32)])])] = &[
    ("Meadow", "Grass and flowers on grassy ground.", true, &[
        ("top, block = grass_block, patches(8, 45)", 12.0, Act::Top, &[("poppy", 2.0), ("dandelion", 2.0), ("cornflower", 1.0), ("azure_bluet", 1.0)]),
        ("top, block = grass_block", 35.0, Act::Top, &[("short_grass", 6.0), ("fern", 1.0)]),
    ]),
    ("Hill Layers", "Gives bare hills their layers: grass on top, dirt below, stone inside.", true, &[
        ("top, block = @solid", 100.0, Act::Turn, &[("grass_block", 1.0)]),
        ("block = @solid, or{ offset(0, 1, 0){ top }, offset(0, 2, 0){ top }, offset(0, 3, 0){ top } }", 100.0, Act::Turn, &[("dirt", 1.0)]),
        ("block = @solid", 100.0, Act::Turn, &[("stone", 6.0), ("andesite", 1.0)]),
    ]),
    ("Moss Patches", "Moss in soft patches on every surface.", true, &[("surface, block = @solid, patches(6, 40)", 100.0, Act::Turn, &[("moss_block", 1.0)])]),
    ("Old Stone Bricks", "Makes stone bricks look worn.", true, &[("block = stone_bricks", 35.0, Act::Turn, &[("cracked_stone_bricks", 3.0), ("mossy_stone_bricks", 2.0), ("cobblestone", 1.0)])]),
    ("Beach", "Sand and gravel on the ground close to water.", true, &[("near(3) = water, block = (grass_block, dirt, coarse_dirt, stone)", 100.0, Act::Turn, &[("sand", 8.0), ("gravel", 1.0)])]),
    ("Footpath", "A worn path into grass.", true, &[("top, block = grass_block", 85.0, Act::Turn, &[("dirt_path", 5.0), ("coarse_dirt", 2.0), ("gravel", 1.0)])]),
    ("Snow Cover", "Thin snow wherever the sky is open.", false, &[("top, sky, block = @solid", 100.0, Act::Top, &[("snow", 1.0)])]),
    ("Hanging Roots", "Roots under ceilings and overhangs.", true, &[("underside, block = @solid", 20.0, Act::Under, &[("hanging_roots", 1.0)])]),
    ("Cobweb Corners", "Cobwebs where walls meet the ceiling or the floor.", true, &[("nook, block = @air", 10.0, Act::Turn, &[("cobweb", 1.0)])]),
    ("Clear Plants", "Takes away grass, flowers and leaves, and leaves the ground.", true, &[("block = @plants", 100.0, Act::Remove, &[])]),
];
fn ready(r: &(&str, &str, bool, &[(&str, f32, Act, &[(&str, f32)])])) -> Recipe {
    let rules = r.3.iter().map(|(only, chance, act, blocks)| Rule { only: (*only).into(), chance: *chance, act: *act, hand: false, blocks: blocks.iter().map(|(b, s)| (format!("minecraft:{b}"), *s)).collect() }).collect();
    Recipe { name: r.0.into(), about: r.1.into(), brush: r.2, rules }
}
/// The entries of "New tool" for tools without code.
pub fn menu(ui: &mut Ui) {
    form::entries(ui);
    let mut new = None;
    if ui.button("Empty brush").hint("A brush you put together from rules: where it works, and what it does there.").clicked() {
        new = Some(Recipe { name: "My Brush".into(), ..Default::default() });
    }
    if ui.button("Empty operation").hint("The same rules, for everything you have selected.").clicked() {
        new = Some(Recipe { name: "My Operation".into(), brush: false, ..Default::default() });
    }
    ui.separator();
    ui.label(RichText::new("Ready-made, to use or to change").color(theme::now().weak));
    for r in READY {
        if ui.button(r.0).hint(r.1).clicked() {
            new = Some(ready(r));
        }
    }
    if let Some(mut r) = new {
        let path = window::free(&r.name, ".lua");
        // A second one of the kind gets the number of its file.
        if let Some(n) = path.file_stem().unwrap_or_default().to_string_lossy().rsplit_once(' ').and_then(|p| p.1.parse::<u32>().ok()) {
            r.name = format!("{} {n}", r.name);
        }
        if window::write(&path, &r.script()) {
            edit(&path);
        }
        ui.close();
    }
}

/// A rule while it is worked on.
struct Live {
    only: Masks,
    chance: f32,
    act: Act,
    hand: bool,
    blocks: Vec<(u32, f32)>,
}
impl Live {
    fn new(r: &Rule, states: &Arc<States>) -> Self {
        let blocks = r.blocks.iter().filter_map(|(b, s)| Some((states.parse(b)?, *s))).collect();
        Self { only: Masks::of(&r.only, states), chance: r.chance, act: r.act, hand: r.hand, blocks }
    }
    fn rule(&self, states: &States) -> Rule {
        Rule { only: self.only.text(), chance: self.chance, act: self.act, hand: self.hand, blocks: self.blocks.iter().map(|(b, s)| (states.text(*b).to_string(), *s)).collect() }
    }
    fn tells(&self, states: &Arc<States>) -> String {
        let only = self.only.text();
        let only = if only.is_empty() { "Every block".into() } else { Node::parse(&only, states).map_or(only, |n| capital(words::tell(&n, states).trim_start_matches("Tools change ").trim_end_matches('.'))) };
        let names = || {
            let all: Vec<String> = self.blocks.iter().take(3).map(|b| widgets::name(states, b.0)).collect();
            if self.hand { "the chosen block".into() } else if all.is_empty() { "nothing yet".into() } else { format!("{}{}", all.join(", "), if self.blocks.len() > 3 { "..." } else { "" }) }
        };
        let so = |one: &'static str, more: &'static str| if only.starts_with("Every") { one } else { more };
        let what = match self.act {
            Act::Turn => format!("{} {}", so("becomes", "become"), names()),
            Act::Top => format!("{} {} on top", so("gets", "get"), names()),
            Act::Under => format!("{} {} below", so("gets", "get"), names()),
            Act::Remove => so("is removed", "are removed").into(),
            Act::Keep => so("stays as it is", "stay as they are").into(),
        };
        let part = if self.chance < 100.0 { format!(", {:.0}% of them", self.chance) } else { String::new() };
        format!("{only} {what}{part}.")
    }
}
fn capital(s: &str) -> String {
    s.get(..1).map_or(String::new(), |c| c.to_uppercase() + &s[1..])
}
struct Open {
    path: PathBuf,
    name: String,
    about: String,
    brush: bool,
    rules: Vec<Live>,
    /// The rule that shows its settings.
    now: usize,
    saved: Recipe,
    /// Somebody has changed the script itself.
    by_hand: bool,
    closing: bool,
    /// Taken in hand as soon as the saved tool is there: the version before it.
    take: Option<u64>,
}
impl Open {
    fn recipe(&self, states: &States) -> Recipe {
        Recipe { name: self.name.clone(), about: self.about.clone(), brush: self.brush, rules: self.rules.iter().map(|r| r.rule(states)).collect() }
    }
}
/// Asked for; the window reads it when it has the game's blocks.
static ASKED: Mutex<Option<PathBuf>> = Mutex::new(None);
static OPEN: Mutex<Option<Open>> = Mutex::new(None);

#[cfg(test)]
pub fn close() {
    *super::lock(&OPEN) = None;
}
pub fn edit(path: &Path) {
    *super::lock(&ASKED) = Some(path.to_owned());
}
fn load(path: PathBuf, states: &Arc<States>) -> Option<Open> {
    let text = std::fs::read_to_string(&path).ok()?.replace("\r\n", "\n");
    let mut r = Recipe::read(&text)?;
    let by_hand = r.script() != text;
    // A copy has a name of its own.
    if let Some(e) = entries().iter().find(|e| e.path == path && by_hand) {
        r.name = e.title();
    }
    let rules = r.rules.iter().map(|r| Live::new(r, states)).collect();
    let mut o = Open { path, name: r.name, about: r.about, brush: r.brush, rules, now: 0, saved: Recipe::default(), by_hand: false, closing: false, take: None };
    o.saved = o.recipe(states);
    o.by_hand = by_hand && differs(&text, &o.saved);
    Some(o)
}
/// The script does something else than the rules.
fn differs(text: &str, r: &Recipe) -> bool {
    let body = |t: &str| t.find("local function change").map(|i| t[i..].to_owned());
    body(text) != body(&r.script())
}
/// Each frame, whatever tool is in hand.
pub fn show(ctx: &egui::Context, cx: &mut Cx<'_>, world: egui::Rect) {
    let asked = super::lock(&ASKED).take();
    let mut slot = super::lock(&OPEN);
    let id = egui::Id::unique("buildedit rules");
    if let Some(path) = asked {
        match &*slot {
            Some(o) if o.path == path => {}
            Some(o) if o.recipe(cx.states) != o.saved => crate::editor::say("Save the open rules first"),
            _ => match load(path, cx.states) {
                Some(o) => *slot = Some(o),
                None => crate::editor::say("The rules cannot be read"),
            },
        }
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
    }
    let Some(o) = slot.as_mut() else { return };
    let entry = entries().into_iter().find(|e| e.path == o.path);
    let version = entry.as_ref().and_then(|e| e.version());
    if let (Some(old), Some(e), Some(v)) = (o.take, &entry, &version)
        && v.number != old
    {
        o.take = None;
        wish(if v.spec.kind == Kind::Operation { Wish::Action(format!("operation.{}", e.id)) } else { Wish::Tool(e.id) });
    }
    let mut stays = form::float::stays(ctx, id);
    let (mut save, mut take, mut leave, mut script) = (false, false, false, false);
    let now = o.recipe(cx.states);
    let dirty = now != o.saved;
    egui::Window::new("Build a tool").id(id).open(&mut stays).collapsible(false).resizable([false, true]).default_pos(world.left_top() + egui::vec2(14.0, 14.0)).default_width(372.0).default_height((world.height() - 90.0).clamp(240.0, 640.0)).show(ctx, |ui| {
        ui.set_width(372.0);
        form::row(ui, "Name", |ui| {
            let wide = ui.available_width();
            form::line(ui, "tool name", egui::TextEdit::singleline(&mut o.name).char_limit(40), wide);
        });
        form::row(ui, "What it does", |ui| {
            let wide = ui.available_width();
            form::line(ui, "about", egui::TextEdit::singleline(&mut o.about).char_limit(200).hint_text("Shown under the mouse"), wide);
        });
        form::across(ui, "How it is used", &mut o.brush, &[(true, "Brush"), (false, "On the selection")], None);
        ui.add_space(theme::GAP);
        let below = 74.0 + if o.by_hand { 40.0 } else { 0.0 };
        egui::ScrollArea::vertical().id_salt("rules").auto_shrink([false, false]).max_height((ui.available_height() - below).max(120.0)).show(ui, |ui| rules(ui, cx, o));
        ui.separator();
        if o.by_hand {
            form::warning(ui, "The script was changed by hand. Saving the rules writes it anew.");
        }
        if let Some((t, _)) = entry.as_ref().and_then(|e| e.trouble()).filter(|_| !dirty) {
            form::problem(ui, t.to_string());
        }
        ui.horizontal(|ui| {
            take = form::primary(ui, true, if dirty { "Save and use" } else { "Use" }, "").clicked();
            save = ui.add_enabled(dirty, egui::Button::new("Save")).clicked();
            if o.closing && dirty {
                leave = ui.button("Close without saving").clicked();
            } else {
                script = ui.add_enabled(!dirty, egui::Button::new("Show script")).hint("The same tool as Lua, for those who write code. Changes there are kept until the rules are saved again.").clicked();
            }
        });
    });
    if take {
        o.take = Some(version.as_ref().filter(|_| dirty).map_or(u64::MAX, |v| v.number));
    }
    if (save || take && dirty) && window::write(&o.path, &now.script()) {
        (o.saved, o.by_hand) = (now, false);
        crate::editor::say(format!("Saved {}", o.name));
    }
    if !stays {
        o.closing = true;
    }
    if script {
        window::edit(&o.path);
        o.take = None;
    }
    if leave || script || o.closing && !dirty {
        *slot = None;
    }
}
fn rules(ui: &mut Ui, cx: &mut Cx<'_>, o: &mut Open) {
    let (mut swap, mut gone, mut copy) = (None, None, None);
    let many = o.rules.len();
    for (i, r) in o.rules.iter_mut().enumerate() {
        let t = theme::now();
        let on = o.now == i;
        ui.push_id(("rule", i), |ui| {
            egui::Frame::new().fill(t.deep).corner_radius(5).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.set_width(form::room(ui));
                ui.horizontal(|ui| {
                    let head = ui.add(egui::Button::new(RichText::new(format!("Rule {}", i + 1)).font(theme::bold(theme::BODY)).color(t.text)).frame(false)).hint(if on { "Shuts its settings." } else { "Shows its settings." });
                    if head.clicked() {
                        o.now = if on { usize::MAX } else { i };
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if many > 1 && form::small(ui, "remove", "Remove the rule", "").clicked() {
                            gone = Some(i);
                        }
                        if form::small(ui, "copy", "Copy the rule", "").clicked() {
                            copy = Some(i);
                        }
                        if i + 1 < many && form::small(ui, "down", "Later", "Rules above it are asked first.").clicked() {
                            swap = Some((i, i + 1));
                        }
                        if i > 0 && form::small(ui, "up", "Earlier", "Rules above it are asked first.").clicked() {
                            swap = Some((i, i - 1));
                        }
                    });
                });
                let told = ui.add(egui::Label::new(RichText::new(r.tells(cx.states)).color(if on { t.text } else { t.weak })).wrap().sense(egui::Sense::click()));
                if !on {
                    if told.clicked() {
                        o.now = i;
                    }
                    return;
                }
                ui.add_space(theme::GAP);
                part(ui, "Where");
                r.only.edit(ui, cx);
                ui.add_space(theme::GAP);
                part(ui, "What happens there");
                let shown = ACTS.iter().find(|a| a.0 == r.act).map_or("", |a| a.1);
                form::combo_box(ui, ui.scope_id().with("act"), shown, |ui| {
                    for (a, name, what) in ACTS {
                        form::choice(ui, &mut r.act, *a, *name).hint(*what);
                    }
                });
                if !matches!(r.act, Act::Remove | Act::Keep) {
                    form::across(ui, "Which blocks", &mut r.hand, &[(true, "Chosen block"), (false, "Own blocks")], None);
                    if r.hand {
                        let mut state = *cx.active;
                        ui.horizontal(|ui| {
                            if widgets::slot(ui, cx, "chosen", &mut state) {
                                *cx.active = state;
                            }
                            form::note(ui, "Click to choose another block. All tools share it.");
                        });
                    } else {
                        widgets::mix(ui, cx, "blocks", &mut r.blocks);
                        if r.blocks.is_empty() {
                            form::note(ui, "Press + and choose a block. Several are mixed by their shares.");
                        }
                    }
                }
                if r.act != Act::Keep {
                    Number::new(&mut r.chance, 0.0..=100.0, "How many").unit("%").decimals(0).default(100.0).small(ui).hint("100% changes every place that fits; less changes some of them, by chance.");
                }
            });
        });
        ui.add_space(4.0);
    }
    if form::quiet(ui, "Add rule").hint("The first rule that fits a block decides. What no rule takes stays as it is.").clicked() {
        o.rules.push(Live::new(&Rule::default(), cx.states));
        o.now = o.rules.len() - 1;
    }
    if let Some((a, b)) = swap {
        o.rules.swap(a, b);
        o.now = if o.now == a { b } else if o.now == b { a } else { o.now };
    }
    if let Some(i) = copy {
        let r = Live::new(&o.rules[i].rule(cx.states), cx.states);
        o.rules.insert(i + 1, r);
        o.now = i + 1;
    }
    if let Some(i) = gone {
        o.rules.remove(i);
        o.now = if o.now > i && o.now != usize::MAX { o.now - 1 } else { o.now };
    }
}
fn part(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).font(theme::bold(theme::BODY)).color(theme::now().text));
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::engine::Source;
    /// Every ready-made tool is a script that can be read, and its rules come back out of it.
    #[test]
    fn rules_become_scripts_and_come_back() {
        let states = Arc::new(crate::world::states::sample());
        for r in READY.iter().map(ready).chain([Recipe::default(), Recipe { name: "a \"b\" ]==]\\".into(), brush: false, rules: vec![Rule { only: "block = stone".into(), act: Act::Keep, ..Default::default() }, Rule { act: Act::Top, ..Default::default() }, Rule { hand: false, ..Default::default() }], ..Default::default() }]) {
            let script = r.script();
            assert_eq!(Recipe::read(&script).as_ref(), Some(&r), "{script}");
            let (_, spec) = Source::new(&script, &states).unwrap_or_else(|e| panic!("{}: {e}\n{script}", r.name));
            assert_eq!(spec.kind == Kind::Brush, r.brush);
        }
    }
}
