//! Ability trees: each class's tree from Wynncraft's API, to plan in and to see a player's.
//! After WynnExtras' ability tree viewer and planner (GPL-3.0).
use crate::json::Json;
use crate::paint::{GOLD, GREY, WHITE};
use crate::ui::Hits;
use crate::world::inside;
use mod_api::text::TextStyle;
use mod_api::{DrawContext, Text};
use std::collections::BTreeSet;

pub const CLASSES: [&str; 5] = ["Warrior", "Mage", "Archer", "Assassin", "Shaman"];
/// Points of a character at the highest level.
const POINTS: u32 = 50;
const CELL: f32 = 24.0;
const DOWN: f32 = 13.0;
/// Rows on one page of the game's own menu.
const PAGE_ROWS: i32 = 6;

#[derive(Debug, Default)]
struct Node {
    id: String,
    name: String,
    colour: u32,
    /// Which sort of node it is, by its picture.
    kind: String,
    lines: Vec<Vec<(String, u32)>>,
    at: [i32; 2],
    cost: u32,
    needs: Vec<String>,
    /// How many nodes of an archetype must come before it.
    after: Option<(String, u32)>,
    archetype: Option<String>,
    links: Vec<String>,
    locks: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Tree {
    /// Id and shown name.
    archetypes: Vec<(String, String)>,
    nodes: Vec<Node>,
}

/// The coloured pieces of a line of the API's HTML.
fn pieces(html: &str) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut colours = vec![0xAA_AAAA];
    let mut rest = html;
    while !rest.is_empty() {
        let (text, tag) = rest.split_once('<').unwrap_or((rest, ""));
        let text: String = text.replace("&#39;", "'").replace("&amp;", "&").chars().filter(|c| !(0xE000..0xF900).contains(&(*c as u32))).collect();
        let colour = colours.last().copied().unwrap_or(0xAA_AAAA);
        if !text.is_empty() {
            match out.last_mut().filter(|(_, last)| *last == colour) {
                Some((line, _)) => line.push_str(&text),
                None => out.push((text, colour)),
            }
        }
        let (tag, after) = tag.split_once('>').unwrap_or(("", ""));
        if tag.starts_with("span") {
            let own = tag.split_once("color:#").and_then(|(_, hex)| u32::from_str_radix(hex.get(..6)?, 16).ok());
            colours.push(own.unwrap_or(colour));
        } else if tag == "/span" {
            colours.pop();
        }
        rest = after;
    }
    out
}

fn words(html: &str) -> String {
    pieces(html).into_iter().map(|(text, _)| text).collect::<String>().trim().to_owned()
}

impl Tree {
    pub fn read(json: &Json) -> Option<Self> {
        let archetypes: Vec<(String, String)> =
            json.at(&["archetypes"]).entries().iter().map(|(id, a)| (id.clone(), words(a.at(&["name"]).text().unwrap_or(id)))).collect();
        let strings = |list: &Json| list.items().iter().filter_map(Json::text).filter(|s| !s.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        let whole = |n: &Json| n.number().map(|n| n as i32);
        let mut nodes = Vec::new();
        for (id, node) in json.at(&["pages"]).entries().iter().flat_map(|(_, page)| page.entries()) {
            let name = pieces(node.at(&["name"]).text()?);
            let lines: Vec<Vec<(String, u32)>> = node.at(&["description"]).items().iter().filter_map(Json::text).map(pieces).collect();
            let archetype = lines.iter().find_map(|line| {
                let line: String = line.iter().map(|(text, _)| text.as_str()).collect();
                let shown = line.trim().strip_suffix(" Archetype")?;
                archetypes.iter().find(|(_, name)| name == shown).map(|(id, _)| id.clone())
            });
            let needs = node.at(&["requirements"]);
            let after = needs.at(&["ARCHETYPE"]);
            nodes.push(Node {
                id: id.clone(),
                colour: name.first().map_or(0xFF_FFFF, |(_, colour)| *colour),
                name: name.into_iter().map(|(text, _)| text).collect::<String>().trim().to_owned(),
                kind: node.at(&["icon", "value", "name"]).text().unwrap_or("").to_owned(),
                lines,
                at: [whole(node.at(&["coordinates", "x"]))?, (whole(node.at(&["page"]))? - 1) * PAGE_ROWS + whole(node.at(&["coordinates", "y"]))?],
                cost: whole(needs.at(&["ABILITY_POINTS"])).unwrap_or(1).max(0) as u32,
                needs: strings(needs.at(&["NODE"])),
                after: after.at(&["name"]).text().map(|name| (name.to_owned(), whole(after.at(&["amount"])).unwrap_or(0).max(0) as u32)),
                archetype,
                links: strings(node.at(&["links"])),
                locks: strings(node.at(&["locks"])),
            });
        }
        nodes.sort_by_key(|node| (node.at[1], node.at[0]));
        (!nodes.is_empty()).then_some(Self { archetypes, nodes })
    }

    fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    fn count(&self, picked: &BTreeSet<String>, archetype: &str) -> u32 {
        picked.iter().filter(|id| self.node(id).is_some_and(|node| node.archetype.as_deref() == Some(archetype))).count() as u32
    }

    fn cost(&self, picked: &BTreeSet<String>) -> u32 {
        picked.iter().filter_map(|id| self.node(id)).map(|node| node.cost).sum()
    }

    /// Why a node can't be taken after those already taken.
    fn hindrance(&self, taken: &BTreeSet<String>, node: &Node) -> Option<String> {
        let shown = |id: &String| self.node(id).map_or_else(|| id.clone(), |node| node.name.clone());
        if let Some(other) = node.locks.iter().find(|id| taken.contains(*id)) {
            return Some(format!("Blocked by {}", shown(other)));
        }
        if let Some(missing) = node.needs.iter().find(|id| !taken.contains(*id)) {
            return Some(format!("Needs {}", shown(missing)));
        }
        if let Some((archetype, amount)) = &node.after
            && self.count(taken, archetype) < *amount
        {
            let name = self.archetypes.iter().find(|(id, _)| id == archetype).map_or(archetype, |(_, name)| name);
            return Some(format!("Needs {amount} {name} abilities before it"));
        }
        let first = self.nodes.first().is_some_and(|root| root.id == node.id);
        if !first && !taken.iter().filter_map(|id| self.node(id)).any(|from| from.links.contains(&node.id)) {
            return Some("Not connected to an ability you have".to_owned());
        }
        None
    }

    /// The part of `picked` that can be taken in some order.
    fn possible(&self, picked: &BTreeSet<String>) -> BTreeSet<String> {
        let mut taken = BTreeSet::new();
        loop {
            let next = self.nodes.iter().find(|n| picked.contains(&n.id) && !taken.contains(&n.id) && self.hindrance(&taken, n).is_none());
            match next {
                Some(node) => taken.insert(node.id.clone()),
                None => return taken,
            };
        }
    }

    /// Takes a node, or gives it back with all that hung on it.
    pub fn toggle(&self, picked: &mut BTreeSet<String>, id: &str) -> Result<(), String> {
        if picked.remove(id) {
            *picked = self.possible(picked);
            return Ok(());
        }
        let node = self.node(id).ok_or("Unknown ability")?;
        if let Some(why) = self.hindrance(picked, node) {
            return Err(why);
        }
        if self.cost(picked) + node.cost > POINTS {
            return Err(format!("That is more than {POINTS} points"));
        }
        picked.insert(id.to_owned());
        Ok(())
    }

    pub fn status(&self, picked: &BTreeSet<String>) -> String {
        let counts = self.archetypes.iter().map(|(id, name)| format!("{name} {}", self.count(picked, id)));
        format!("{} of {POINTS} points.  {}", self.cost(picked), counts.collect::<Vec<_>>().join("  "))
    }

    /// Draws the tree with a node's text beside the mouse. Gives how far it can scroll.
    pub fn draw<A: Clone>(&self, draw: &mut dyn DrawContext, view: [f32; 4], mouse: [f32; 2], scroll: f32, picked: &BTreeSet<String>, hits: &mut Hits<A>, action: impl Fn(&str) -> A) -> f32 {
        let [x, y, width, height] = view;
        let last = self.nodes.iter().map(|n| n.at[1]).max().unwrap_or(0);
        let most = ((last + 1) as f32 * DOWN - height).max(0.0);
        let scroll = scroll.min(most);
        let left = x + (width - 10.0 * CELL) / 2.0;
        let middle = |node: &Node| [left + node.at[0] as f32 * CELL, y + node.at[1] as f32 * DOWN - scroll];
        draw.fill(view, 0xC010_1218);
        let mut hovered = None;
        if draw.push_clip(view).is_err() {
            return most;
        }
        // Lit lines go over the dark ones they share a stretch with.
        for lit in [false, true] {
            for node in &self.nodes {
                let [x0, y0] = middle(node);
                for to in node.links.iter().filter_map(|id| self.node(id)) {
                    if (picked.contains(&node.id) && picked.contains(&to.id)) != lit {
                        continue;
                    }
                    let [x1, y1] = middle(to);
                    let colour = if lit { 0xFFE0_E0A0 } else { 0xFF50_5560 };
                    draw.fill([x0.min(x1) - 1.0, y0 - 1.0, (x0 - x1).abs() + 2.0, 2.0], colour);
                    draw.fill([x1 - 1.0, y0.min(y1) - 1.0, 2.0, (y1 - y0).abs() + 2.0], colour);
                }
            }
        }
        for node in &self.nodes {
            let [cx, cy] = middle(node);
            if cy < y - CELL || cy > y + height + CELL {
                continue;
            }
            // Spells and ultimates are larger, as in the game.
            let half = if node.kind.ends_with("White") { 4.0 } else if node.kind.contains("ultimate") || node.at[1] == 1 { 8.0 } else { 6.0 };
            let rect = [cx - half, cy - half, half * 2.0, half * 2.0];
            let has = picked.contains(&node.id);
            let can = !has && self.hindrance(picked, node).is_none();
            let over = inside(rect, mouse) && inside(view, mouse);
            let edge = if over { WHITE } else if has { 0xFFFF_FF80 } else if can { 0xFFA0_A8B0 } else { 0xFF30_343C };
            draw.fill(rect, edge);
            let alpha = if has { 0xFF00_0000 } else if can { 0x9000_0000 } else { 0x4800_0000 };
            let inner = [rect[0] + 1.5, rect[1] + 1.5, rect[2] - 3.0, rect[3] - 3.0];
            draw.fill(inner, 0xFF10_1218);
            draw.fill(inner, alpha | node.colour);
            hits.within(view, rect, action(&node.id));
            if over {
                hovered = Some(node);
            }
        }
        let _ = draw.pop_clip();
        if let Some(node) = hovered {
            let mut lines = vec![coloured(&[(node.name.clone(), node.colour)])];
            lines.extend(node.lines.iter().map(|line| coloured(line)));
            if let Some(why) = self.hindrance(picked, node).filter(|_| !picked.contains(&node.id)) {
                lines.push(coloured(&[(why, 0xFF_7070)]));
            }
            let _ = draw.gui_tooltip(&lines, mouse);
        }
        most
    }
}

fn coloured(line: &[(String, u32)]) -> Text {
    line.iter().fold(Text::literal(""), |text, (piece, rgb)| {
        let mut style = TextStyle::default();
        style.color = Some(format!("#{rgb:06X}"));
        text.append(Text::literal(piece.as_str()).with_style(style))
    })
}

/// What was asked of the API, in the order the answers lead on.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Tree(usize),
    Characters(String),
    Abilities { name: String, id: String, class: usize },
}

impl Want {
    pub fn path(&self) -> String {
        let escape = crate::web::escaped;
        match self {
            Want::Tree(class) => format!("/ability/tree/{}", CLASSES[*class].to_lowercase()),
            Want::Characters(name) => format!("/player/{}/characters", escape(name)),
            Want::Abilities { name, id, .. } => format!("/player/{}/characters/{}/abilities", escape(name), escape(id)),
        }
    }
}

/// A character's class, level and id.
type Character = (usize, u32, String);

pub struct Trees {
    pub class: usize,
    trees: [Option<Tree>; 5],
    picked: [BTreeSet<String>; 5],
    pub line: String,
    /// Whose characters are listed.
    owner: String,
    characters: Vec<Character>,
    pub want: Option<Want>,
    pub waiting: Option<(u64, Want)>,
    /// Classes already asked for, so a failure isn't asked again each frame.
    asked: [bool; 5],
}

impl Default for Trees {
    fn default() -> Self {
        Self {
            class: 0,
            trees: Default::default(),
            picked: Default::default(),
            line: String::new(),
            owner: String::new(),
            characters: Vec::new(),
            want: None,
            waiting: None,
            asked: [false; 5],
        }
    }
}

impl Trees {
    pub fn load(&mut self, text: &str) {
        for (line, picked) in text.lines().zip(&mut self.picked) {
            *picked = line.split(',').filter(|id| !id.is_empty()).map(str::to_owned).collect();
        }
    }
    pub fn save(&self) -> String {
        self.picked.iter().map(|picked| picked.iter().cloned().collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\n")
    }
    pub fn tree(&self) -> Option<&Tree> {
        self.trees[self.class].as_ref()
    }
    pub fn picked(&self) -> &BTreeSet<String> {
        &self.picked[self.class]
    }
    /// Asks for the shown class's tree once; `again` after a failure.
    pub fn wish(&mut self, again: bool) {
        if self.trees[self.class].is_none() && self.want.is_none() && self.waiting.is_none() && (again || !self.asked[self.class]) {
            self.asked[self.class] = true;
            self.want = Some(Want::Tree(self.class));
        }
    }
    pub fn toggle(&mut self, id: &str) {
        let (tree, picked) = (&self.trees[self.class], &mut self.picked[self.class]);
        if let Some(tree) = tree {
            self.line = tree.toggle(picked, id).err().unwrap_or_default();
        }
    }
    pub fn clear(&mut self) {
        self.picked[self.class].clear();
        self.line.clear();
    }
    pub fn of_player(&mut self, name: &str) {
        self.line = "Asking Wynncraft...".to_owned();
        self.owner = name.to_owned();
        self.want = Some(Want::Characters(name.to_owned()));
    }
    /// Characters of the listed player: button label and place in the list.
    pub fn characters(&self) -> Vec<(String, usize)> {
        let list = self.characters.iter().enumerate();
        list.map(|(i, (class, level, _))| (format!("{} {level}", CLASSES[*class]), i)).collect()
    }
    pub fn show_character(&mut self, index: usize) {
        if let Some((class, _, id)) = self.characters.get(index) {
            self.class = *class;
            self.line = "Asking Wynncraft...".to_owned();
            self.want = Some(Want::Abilities { name: self.owner.clone(), id: id.clone(), class: *class });
        }
    }

    pub fn answer(&mut self, token: u64, answer: Result<Json, &'static str>) -> bool {
        let Some((_, want)) = self.waiting.take_if(|(waited, _)| *waited == token) else { return false };
        let json = match answer {
            Ok(json) => json,
            Err(why) => {
                self.line = why.to_owned();
                return true;
            }
        };
        self.line.clear();
        match want {
            Want::Tree(class) => match Tree::read(&json) {
                Some(tree) => self.trees[class] = Some(tree),
                None => self.line = "The tree could not be read".to_owned(),
            },
            Want::Characters(_) => {
                let read = |(id, c): &(String, Json)| {
                    let kind = c.at(&["type"]).text()?.to_lowercase();
                    let class = CLASSES.iter().position(|class| class.to_lowercase() == kind)?;
                    Some((class, c.at(&["level"]).number()? as u32, id.clone()))
                };
                self.characters = json.entries().iter().filter_map(read).collect();
                self.characters.sort_by_key(|(_, level, _)| std::cmp::Reverse(*level));
                self.line = if self.characters.is_empty() { "No characters are shown" } else { "Choose a character" }.to_owned();
            }
            Want::Abilities { class, .. } => {
                let ids = json.items().iter().filter(|e| e.at(&["type"]).text() == Some("ability")).filter_map(|e| e.at(&["meta", "id"]).text());
                self.picked[class] = ids.map(str::to_owned).collect();
                if self.picked[class].is_empty() {
                    self.line = "This character's abilities are hidden or none".to_owned();
                }
            }
        }
        true
    }

    pub fn status(&self) -> (String, u32) {
        match self.tree() {
            _ if !self.line.is_empty() => (self.line.clone(), GOLD),
            Some(tree) => (tree.status(self.picked()), GREY),
            None if self.waiting.is_some() || self.want.is_some() => ("Asking Wynncraft...".to_owned(), GREY),
            None => ("No tree yet: click the class to ask again".to_owned(), GREY),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        let node = |id: &str, y: i32, links: &[&str], needs: &[&str], after: u32| Node {
            id: id.into(),
            name: id.into(),
            at: [1, y],
            cost: 1,
            links: links.iter().map(|s| (*s).to_owned()).collect(),
            needs: needs.iter().map(|s| (*s).to_owned()).collect(),
            after: (after > 0).then(|| ("a".to_owned(), after)),
            archetype: Some("a".into()),
            locks: if id == "d" { vec!["c".into()] } else { Vec::new() },
            ..Node::default()
        };
        Tree {
            archetypes: vec![("a".into(), "Alpha".into())],
            nodes: vec![node("root", 1, &["b", "c"], &[], 0), node("b", 2, &["d"], &[], 0), node("c", 2, &["d"], &[], 0), node("d", 3, &[], &["b"], 2)],
        }
    }

    #[test]
    fn abilities_need_what_comes_before_them() {
        let tree = tree();
        let mut picked = BTreeSet::new();
        assert!(tree.toggle(&mut picked, "b").is_err());
        for id in ["root", "c"] {
            tree.toggle(&mut picked, id).unwrap();
        }
        assert_eq!(tree.toggle(&mut picked, "d"), Err("Blocked by c".to_owned()));
        tree.toggle(&mut picked, "c").unwrap();
        assert_eq!(tree.toggle(&mut picked, "d"), Err("Needs b".to_owned()));
        tree.toggle(&mut picked, "b").unwrap();
        tree.toggle(&mut picked, "d").unwrap();
        tree.toggle(&mut picked, "b").unwrap();
        assert_eq!(picked, BTreeSet::from(["root".to_owned()]));
    }

    #[test]
    fn html_becomes_coloured_text() {
        let line = "<span style='color:#AAAAAA'>Mana: <span class='x'>\u{E007}</span><span style='color:#FFFFFF'>4</span></span> x";
        assert_eq!(pieces(line), [("Mana: ".to_owned(), 0xAA_AAAA), ("4".to_owned(), 0xFF_FFFF), (" x".to_owned(), 0xAA_AAAA)]);
    }
}
