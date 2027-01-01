//! "Simple": some blocks, and ticks that all have to hold.
use super::names;
use crate::api::Cx;
use crate::editor::form::{self, Hint, Number};
use crate::editor::theme;
use crate::masks::{Compare, Node, Part, Set};
use crate::world::states::States;
use egui::{RichText, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Rule {
    Surface,
    Top,
    Underside,
    Wall,
    Edge,
    Nook,
    Solid,
    Air,
    Ground,
    Touch,
    Near,
    Away,
    Above,
    Below,
    Sky,
    Cover,
    Inside,
    Outside,
    Flat,
    Steep,
    Random,
    Patches,
}
use Rule::*;
/// The ticks by their headings: rule, picture, name, sentence.
#[allow(clippy::type_complexity)]
const ALL: &[(&str, &[(Rule, &str, &str, &str)])] = &[
    ("Shape", &[
        (Surface, "mask_surface", "Surface", "Only blocks that air or water touches on any side. What is hidden inside stays."),
        (Top, "mask_top", "Top surface", "Only blocks that are open above: floors, hills, roofs."),
        (Wall, "mask_wall", "Walls", "Only blocks that are open to at least one side."),
        (Underside, "mask_under", "Undersides", "Only blocks that are open below: ceilings and overhangs."),
        (Edge, "mask_edge", "Edges", "Only blocks where two open sides meet, such as the rim of a roof or the corner of a house."),
        (Nook, "mask_nook", "Inner corners", "Only the air where a wall meets a floor, a ceiling or another wall. Good for moss, cobwebs and rubble."),
    ]),
    ("What is there now", &[
        (Solid, "mask_solid", "Solid blocks", "Replaces what is built and leaves air, water and plants alone."),
        (Air, "mask_air", "Only air", "Fills empty places and leaves every block as it is."),
        (Ground, "mask_ground", "Air on ground", "Only the empty places right on top of solid blocks. Good for plants, snow and carpets."),
    ]),
    ("Around it", &[
        (Touch, "mask_touch", "Touching", "Only places that touch one of the blocks you choose, on any of the six sides."),
        (Near, "mask_near", "Near", "Only places close to the blocks you choose. It starts with water, for beaches and banks."),
        (Away, "mask_away", "Away from", "Keeps clear of the blocks you choose. It starts with water."),
    ]),
    ("Place", &[
        (Above, "mask_above", "Above height", "Only from this height upwards. The height itself counts."),
        (Below, "mask_below", "Below height", "Only from this height downwards. The height itself counts."),
        (Sky, "mask_sky", "Open sky", "Only blocks with nothing above them up to the sky."),
        (Cover, "mask_cover", "Under cover", "Only blocks with something above them: caves, rooms, under trees."),
        (Inside, "mask_inside", "In selection", "Only inside the selection."),
        (Outside, "mask_outside", "Not selected", "Only outside the selection, to protect what is selected."),
    ]),
    ("Slope and chance", &[
        (Flat, "mask_flat", "Flat ground", "Only where the ground is flat or rises gently. You set how much."),
        (Steep, "mask_steep", "Steep slopes", "Only where the ground is steep, such as cliffs. You set how much."),
        (Random, "way_chance", "By chance", "Only a part of the blocks, drawn by lot. The same places are drawn each time, so a second stroke adds nothing."),
        (Patches, "way_patches", "Patches", "Only in random patches with soft, natural outlines."),
    ]),
];
fn bit(r: Rule) -> u32 {
    1 << r as u8
}
/// Rules of which only one can hold at a time.
const ONE: &[(&[Rule], &[Rule])] = &[(&[Surface, Top, Wall, Underside, Edge, Solid], &[Nook, Air, Ground]), (&[Sky], &[Cover]), (&[Inside], &[Outside]), (&[Flat], &[Steep])];

#[derive(Clone, PartialEq, Debug)]
pub struct Simple {
    pub never: bool,
    pub names: Vec<String>,
    on: u32,
    touch: Vec<String>,
    near: (i32, Vec<String>),
    away: (i32, Vec<String>),
    above: i32,
    below: i32,
    flat: i32,
    steep: i32,
    random: (i32, u32),
    patches: (i32, i32, u32),
}
impl Default for Simple {
    fn default() -> Self {
        let water = || vec!["minecraft:water".to_owned()];
        Self { never: false, names: vec![], on: 0, touch: vec![], near: (3, water()), away: (3, water()), above: 64, below: 64, flat: 20, steep: 45, random: (50, 1), patches: (6, 40, 1) }
    }
}
impl Simple {
    pub fn has(&self, r: Rule) -> bool {
        self.on & bit(r) != 0
    }
    pub fn set(&mut self, r: Rule, on: bool) {
        self.on = if on { self.on | bit(r) } else { self.on & !bit(r) };
        for (a, b) in ONE.iter().filter(|_| on) {
            for (mine, others) in [(a, b), (b, a)] {
                if mine.contains(&r) {
                    others.iter().for_each(|o| self.on &= !bit(*o));
                }
            }
        }
    }
    fn one(&self, r: Rule, states: &States) -> Option<Node> {
        let set = |names: &[String]| Set::new(names.to_vec(), states).ok().filter(|_| !names.is_empty());
        let word = |w: &str| set(&[w.to_owned()]);
        let not = |n: Node| Node::Not(Box::new(n));
        Some(match r {
            Surface => Node::Surface,
            Top => Node::Part(Part::Top),
            Underside => Node::Part(Part::Underside),
            Wall => Node::Part(Part::Wall),
            Edge => Node::Part(Part::Edge),
            Nook => Node::Part(Part::Nook),
            Solid => Node::Block(word("@solid")?),
            Air => Node::Block(word("@air")?),
            Ground => Node::And(vec![Node::Block(word("@air")?), Node::Below(word("@solid")?)]),
            Touch => Node::Neighbour(set(&self.touch)?),
            Near => Node::Near(self.near.0, set(&self.near.1)?),
            Away => not(Node::Near(self.away.0, set(&self.away.1)?)),
            Above => Node::Y(Compare::GreaterEqual, self.above),
            Below => Node::Y(Compare::LessEqual, self.below),
            Sky => Node::Sky,
            Cover => not(Node::Sky),
            Inside => Node::Selection,
            Outside => not(Node::Selection),
            Flat => Node::Slope(Compare::LessEqual, self.flat),
            Steep => Node::Slope(Compare::GreaterEqual, self.steep),
            Random => Node::Random(self.random.0, self.random.1),
            Patches => Node::Patches(self.patches.0, self.patches.1, self.patches.2),
        })
    }
    pub fn node(&self, states: &States) -> Node {
        let mut all = Vec::new();
        if let Some(s) = Set::new(self.names.clone(), states).ok().filter(|_| !self.names.is_empty()) {
            all.push(if self.never { Node::Not(Box::new(Node::Block(s))) } else { Node::Block(s) });
        }
        all.extend(ALL.iter().flat_map(|a| a.1).filter(|a| self.has(a.0)).filter_map(|a| self.one(a.0, states)));
        Node::And(all)
    }
    /// The mask as ticks; None if it says more than they can.
    pub fn read(n: &Node) -> Option<Self> {
        let mut out = Self::default();
        match n {
            // Air on the ground is two conditions and one tick.
            Node::And(l) if out.one_of(n).is_none() => l.iter().try_for_each(|n| out.take(n))?,
            n => out.take(n)?,
        }
        Some(out)
    }
    fn one_of(&self, n: &Node) -> Option<Rule> {
        let is = |s: &Set, word: &str| s.names.len() == 1 && s.names[0] == word;
        Some(match n {
            Node::Surface => Surface,
            Node::Part(Part::Top) => Top,
            Node::Part(Part::Underside) => Underside,
            Node::Part(Part::Wall) => Wall,
            Node::Part(Part::Edge) => Edge,
            Node::Part(Part::Nook) => Nook,
            Node::Block(s) if is(s, "@solid") => Solid,
            Node::Block(s) if is(s, "@air") => Air,
            Node::And(l) => match &l[..] {
                [Node::Block(a), Node::Below(b)] if is(a, "@air") && is(b, "@solid") => Ground,
                _ => return None,
            },
            Node::Neighbour(_) => Touch,
            Node::Near(..) => Near,
            Node::Y(Compare::GreaterEqual | Compare::Greater, _) => Above,
            Node::Y(Compare::LessEqual | Compare::Less, _) => Below,
            Node::Sky => Sky,
            Node::Selection => Inside,
            Node::Slope(Compare::LessEqual, _) => Flat,
            Node::Slope(Compare::GreaterEqual, _) => Steep,
            Node::Random(..) => Random,
            Node::Patches(..) => Patches,
            Node::Not(n) => match &**n {
                Node::Near(..) => Away,
                Node::Sky => Cover,
                Node::Selection => Outside,
                _ => return None,
            },
            _ => return None,
        })
    }
    fn take(&mut self, n: &Node) -> Option<()> {
        let free = self.names.is_empty();
        let Some(r) = self.one_of(n) else {
            let (never, s) = match n {
                Node::Block(s) => (false, s),
                Node::Not(n) => (true, if let Node::Block(s) = &**n { s } else { return None }),
                _ => return None,
            };
            (self.never, self.names) = (never, s.names.clone());
            return free.then_some(());
        };
        if self.has(r) {
            return None;
        }
        let before = self.on.count_ones();
        self.set(r, true);
        match n {
            Node::Neighbour(s) => self.touch = s.names.clone(),
            Node::Near(d, s) => self.near = (*d, s.names.clone()),
            Node::Y(Compare::Greater, y) => self.above = y + 1,
            Node::Y(Compare::Less, y) => self.below = y - 1,
            Node::Y(_, y) => *(if r == Above { &mut self.above } else { &mut self.below }) = *y,
            Node::Slope(_, a) => *(if r == Flat { &mut self.flat } else { &mut self.steep }) = *a,
            Node::Random(part, seed) => self.random = (*part, *seed),
            Node::Patches(size, part, seed) => self.patches = (*size, *part, *seed),
            Node::Not(n) => if let Node::Near(d, s) = &**n { self.away = (*d, s.names.clone()) },
            _ => {}
        }
        // Two that shut each other out, as only a formula holds them.
        (self.on.count_ones() > before).then_some(())
    }
    /// Why no block can fit, if that is so.
    pub fn clash(&self, states: &States) -> Option<&'static str> {
        if self.has(Above) && self.has(Below) && self.above > self.below {
            return Some("No height is above the one and below the other.");
        }
        let any = |l: &[Rule]| l.iter().any(|r| self.has(*r));
        if self.never || self.names.is_empty() || !any(ONE[0].0) && !any(ONE[0].1) {
            return None;
        }
        let (s, all) = (Set::new(self.names.clone(), states).ok()?, 0..states.states.len() as u32);
        let solid = any(ONE[0].0);
        let fits = |i: u32| if solid || self.has(Nook) { states.is(i, crate::world::states::is::SOLID) == solid } else { states.is(i, crate::world::states::is::AIR) };
        (!all.into_iter().any(|i| s.has(i) && fits(i))).then_some(if solid { "The chosen blocks are not solid, but a tick below asks for solid ones." } else { "The chosen blocks are not air, but a tick below asks for air." })
    }
    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        form::across(ui, "Which blocks", &mut self.never, &[(false, "Only change"), (true, "Never change")], None);
        ui.add_space(2.0);
        let id = ui.make_persistent_id("simple blocks");
        let exact = id.with("exact");
        let mut on: bool = ui.data(|d| d.get_temp(exact)).unwrap_or_default() || names::exact(&self.names);
        names::show(ui, cx, id, &mut self.names, on, true);
        if names::turns(cx.states, &self.names) {
            if form::check(ui, &mut on, "Exact state").hint(names::EXACT).changed() {
                names::turn_all(ui, cx.states, &mut self.names, on);
            }
        } else if self.names.is_empty() {
            on = false;
        }
        ui.data_mut(|d| d.insert_temp(exact, on));
        for (title, rules) in ALL {
            ui.add_space(6.0);
            ui.label(RichText::new(*title).font(theme::body(theme::SMALL)).color(theme::now().weak));
            for two in rules.chunks(2) {
                let wide = ((form::room(ui) - theme::GAP) / 2.0).floor();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::GAP;
                    for (rule, icon, name, what) in two {
                        let mut on = self.has(*rule);
                        if names::tile(ui, wide, &mut on, icon, name, what).changed() {
                            self.set(*rule, on);
                            // Touching starts with the block in hand.
                            if *rule == Touch && on && self.touch.is_empty() {
                                self.touch = cx.states.of(*cx.active).map(|b| b.id.clone()).into_iter().collect();
                            }
                        }
                    }
                });
                for (rule, ..) in two {
                    if self.has(*rule) {
                        self.settings(ui, cx, *rule);
                    }
                }
            }
        }
    }
    /// What a tick asks for, right under it.
    fn settings(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, r: Rule) {
        let mut blocks = |ui: &mut Ui, l: &mut Vec<String>| {
            let id = ui.make_persistent_id(("simple", r as u8));
            row(ui, |ui| names::show(ui, cx, id, l, names::exact(l), false));
        };
        match r {
            Touch => blocks(ui, &mut self.touch),
            Near | Away => {
                let (by, l) = if r == Near { &mut self.near } else { &mut self.away };
                blocks(ui, l);
                Number::new(by, 1..=12, if r == Near { "Near: at most" } else { "Away: more than" }).unit("blocks").most(32.0).small(ui).hint("How far, in blocks. Large numbers make tools slower.");
            }
            Above => height(ui, cx, &mut self.above, "Above height"),
            Below => height(ui, cx, &mut self.below, "Below height"),
            Flat => _ = Number::new(&mut self.flat, 0..=60, "Flat: at most").hold().unit("°").small(ui).hint("0° is level ground, 45° rises one block with each block."),
            Steep => _ = Number::new(&mut self.steep, 10..=90, "Steep: at least").hold().unit("°").small(ui).hint("45° rises one block with each block, 90° is a wall."),
            Random => {
                Number::new(&mut self.random.0, 1..=99, "Share of blocks").hold().unit("%").small(ui).hint("How many of all blocks are drawn.");
                again(ui, &mut self.random.1);
            }
            Patches => {
                Number::new(&mut self.patches.0, 1..=64, "Patch size").most(1e6).unit("blocks").small(ui).hint("About how wide one patch is.");
                Number::new(&mut self.patches.1, 1..=99, "Share covered").hold().unit("%").small(ui).hint("How much of the area the patches cover together.");
                again(ui, &mut self.patches.2);
            }
            _ => {}
        }
    }
}
/// Controls of different heights beside each other, in as many lines as they need.
pub fn row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = names::SIZE;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            add(ui);
        });
    });
}
/// Another draw with the same settings.
pub fn again(ui: &mut Ui, seed: &mut u32) {
    if ui.button("Shuffle").hint("Draws other places with the same settings.").clicked() {
        *seed = *seed % 9999 + 1;
    }
}
/// The height of the block in the middle of the view.
pub fn here(ui: &mut Ui, cx: &mut Cx<'_>, y: &mut i32) {
    if ui.button("Here").hint("Takes the height of the block in the middle of your view.").clicked() {
        let ray = crate::api::Ray { from: cx.camera.pos, dir: crate::editor::camera::facing(cx.camera.yaw, cx.camera.pitch).to_array() };
        match cx.game.ray(ray, crate::tuning::EDITOR_REACH) {
            Some(hit) => *y = hit.pos[1],
            None => crate::editor::say("There is no block in the middle of the view"),
        }
    }
}
fn height(ui: &mut Ui, cx: &mut Cx<'_>, y: &mut i32, name: &str) {
    form::wide_row(ui, name, |ui| {
        let wide = (form::room(ui) - 52.0).clamp(60.0, 104.0);
        let id = ui.scope_id().with(name);
        Number::new(y, -2032..=2031, name).hold().bare(ui, id, wide);
        here(ui, cx, y);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    use std::sync::Arc;
    #[test]
    fn ticks_and_trees_are_the_same_mask() {
        let states = Arc::new(sample());
        for (never, exact) in [(false, false), (true, true)] {
            let mut all = Simple { never, names: vec![if exact { "minecraft:oak_stairs[facing=north,half=top]" } else { "minecraft:stone" }.into()], ..Default::default() };
            (all.touch, all.near, all.away) = (vec!["minecraft:stone".into()], (2, vec!["@stairs".into()]), (5, vec!["minecraft:stone".into()]));
            (all.above, all.below, all.flat, all.steep, all.random, all.patches) = (-3, 90, 11, 61, (12, 7), (9, 33, 2));
            for r in ALL.iter().flat_map(|a| a.1) {
                all.set(r.0, true);
                for s in [all.clone(), Simple { on: bit(r.0), ..all.clone() }] {
                    let n = s.node(&states);
                    // What is off keeps no numbers in the tree.
                    let back = Simple::read(&n).unwrap_or_else(|| panic!("{}", n.text()));
                    assert_eq!((back.on, &back.names, back.never), (s.on, &s.names, s.never), "{}", n.text());
                    assert_eq!(back.node(&states), n);
                    // And by way of the text, as presets keep it.
                    let read = Node::parse(&n.text(), &states).unwrap();
                    assert_eq!(Simple::read(&read).map(|b| b.node(&states).text()), Some(n.text()));
                }
            }
        }
    }
    #[test]
    fn what_ticks_cannot_say_is_left_to_the_blocks() {
        let states = Arc::new(sample());
        for text in ["block = stone | surface", "sky, or{ top, wall }", "above = air", "y = 4", "block = stone, block != oak_stairs", "near(3) = stone, near(5) = stone", "sky, !sky", "offset(0, 1, 0){ sky }", "lua[[return true]]"] {
            assert_eq!(Simple::read(&Node::parse(text, &states).unwrap()), None, "{text}");
        }
        assert_eq!(Simple::read(&Node::parse("y > 63", &states).unwrap()).unwrap().above, 64);
        assert_eq!(Simple::read(&Node::And(vec![])), Some(Simple::default()));
    }
    #[test]
    fn rules_that_shut_each_other_out_are_not_both_on() {
        let mut s = Simple::default();
        for r in [Surface, Top, Air] {
            s.set(r, true);
        }
        assert!(s.has(Air) && !s.has(Surface) && !s.has(Top));
        let states = sample();
        s.names = vec!["minecraft:stone".into()];
        assert!(s.clash(&states).is_some());
        s.set(Edge, true);
        assert!(s.clash(&states).is_none() && !s.has(Air));
        (s.above, s.below) = (9, 3);
        (s.set(Above, true), s.set(Below, true));
        assert!(s.clash(&states).is_some());
    }
}
