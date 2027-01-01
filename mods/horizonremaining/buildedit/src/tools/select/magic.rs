//! Magic selection: everything alike that hangs together with the block clicked.
use crate::tools::build::{Later, question};
use crate::tuning::terrain::PREVIEW_LIMIT;
use crate::editor::form;
use super::{join, joins};
use crate::api::{Cx, Overlay, Phase, Pointer, Region, Tool};
use crate::tuning::{CONNECTED_LIMIT, MAGIC_RANGE, MAGIC_REACH, MAGIC_SECONDS};
use crate::world::blocks::{Blocks, Reader};
use crate::world::mask::{Join, Selection};
use crate::world::states::{States, is};
use crate::world::{Bounds, P};
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Compare {
    #[default]
    Block,
    BlockState,
    Solid,
    NonAir,
}
#[derive(Clone)]
pub struct Rules {
    pub compare: Compare,
    pub limit: usize,
    /// Steps of so many blocks: 1 only touches.
    pub range: i32,
    pub surface: bool,
    pub up: bool,
    pub down: bool,
    pub horizontal: bool,
    pub corners: bool,
}
impl Default for Rules {
    fn default() -> Self {
        Self { compare: Compare::Block, limit: CONNECTED_LIMIT, range: 1, surface: false, up: true, down: true, horizontal: true, corners: false }
    }
}
/// The blocks connected with `from`, nearest first until the limit.
pub fn connected(blocks: &dyn Blocks, states: &States, from: P, r: &Rules) -> Selection {
    let (out, ended) = walk(blocks, states, from, r, MAGIC_SECONDS);
    if !ended {
        crate::editor::say(format!("It goes on and on: stopped after {}", crate::editor::count(out.count())));
    }
    out
}
/// [`connected`] for so many seconds; false if they were too few.
fn walk(blocks: &dyn Blocks, states: &States, from: P, r: &Rules, seconds: f32) -> (Selection, bool) {
    let mut read = Reader::new(blocks);
    let first = read.get(from);
    let mut out = Selection::default();
    if states.is(first, is::AIR) {
        return (out, true);
    }
    let like = |s: u32| match r.compare {
        Compare::Block => states.states.get(s as usize).map(|s| s.block) == states.states.get(first as usize).map(|s| s.block),
        Compare::BlockState => s == first,
        Compare::Solid => states.is(s, is::SOLID),
        Compare::NonAir => !states.is(s, is::AIR),
    };
    let n = r.range.max(1);
    let mut ways: Vec<P> = Vec::new();
    for y in -n..=n {
        for z in -n..=n {
            for x in -n..=n {
                let flat = x != 0 || z != 0;
                let straight = [x, y, z].iter().filter(|v| **v != 0).count() == 1;
                let allowed = (y <= 0 || r.up) && (y >= 0 || r.down) && (!flat || r.horizontal) && (straight || r.corners && r.horizontal || n > 1 && r.horizontal && x * x + y * y + z * z <= n * n);
                if allowed && [x, y, z] != [0; 3] {
                    ways.push([x, y, z]);
                }
            }
        }
    }
    ways.sort_by_key(|w| w.iter().map(|v| v * v).sum::<i32>());
    const SIDES: [P; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
    let mut queue = VecDeque::from([from]);
    out.insert(from);
    let mut count = 1;
    let began = std::time::Instant::now();
    while let Some(p) = queue.pop_front() {
        if began.elapsed().as_secs_f32() > seconds {
            return (out, false);
        }
        for w in &ways {
            let to: P = std::array::from_fn(|i| p[i] + w[i]);
            if count >= r.limit {
                return (out, true);
            }
            if out.contains(to) || !like(read.get(to)) || r.surface && !SIDES.iter().any(|d| states.is(read.get(std::array::from_fn(|i| to[i] + d[i])), is::AIR)) {
                continue;
            }
            out.insert(to);
            count += 1;
            queue.push_back(to);
        }
    }
    (out, true)
}

#[derive(Default)]
pub struct Magic {
    join: Join,
    rules: Rules,
    /// What this drag has found, and the selection before it.
    stroke: Option<(Selection, Selection)>,
    over: Option<P>,
    /// What a click would take, and how it is called.
    tried: Later<(Region, String)>,
}
impl Magic {
    fn take(&mut self, p: P, cx: &mut Cx<'_>) {
        let Some((found, base)) = &mut self.stroke else { return };
        if found.contains(p) {
            return;
        }
        if self.rules.range > MAGIC_RANGE {
            return crate::editor::say(format!("Jumping over gaps of {} blocks would take minutes: {MAGIC_RANGE} at most", self.rules.range));
        }
        let blocks = cx.game.snapshot(Bounds { min: [p[0] - MAGIC_REACH, -2048, p[2] - MAGIC_REACH], max: [p[0] + MAGIC_REACH, 2047, p[2] + MAGIC_REACH] });
        found.join(connected(&*blocks, cx.states, p, &self.rules), Join::Add);
        let (found, base) = (found.clone(), base.clone());
        cx.selection.join(base, Join::Replace);
        join(cx, found, self.join);
    }
}
impl Tool for Magic {
    fn id(&self) -> &'static str {
        "magic_select"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Selects connected blocks of the same kind, like a whole roof or a vein. The rules below say what counts as the same.", verb: "Select", hands: &[("use", "Click a block to select all like it")] }
    }
    fn clicks(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "Magic select"
    }
    fn key(&self) -> Option<egui::Key> {
        Some(egui::Key::M)
    }
    fn settings(&self) -> Value {
        let r = &self.rules;
        json!({ "join": self.join as u8, "compare": r.compare as u8, "limit": r.limit, "range": r.range, "surface": r.surface, "up": r.up, "down": r.down, "horizontal": r.horizontal, "corners": r.corners })
    }
    fn set_settings(&mut self, v: &Value) {
        let on = |k: &str, or| v[k].as_bool().unwrap_or(or);
        self.join = [Join::Replace, Join::Add, Join::Subtract, Join::Intersect][v["join"].as_u64().unwrap_or(1).min(3) as usize];
        self.rules = Rules {
            compare: [Compare::Block, Compare::BlockState, Compare::Solid, Compare::NonAir][v["compare"].as_u64().unwrap_or(0).min(3) as usize],
            limit: v["limit"].as_u64().unwrap_or(CONNECTED_LIMIT as u64) as usize,
            range: v["range"].as_i64().unwrap_or(1).clamp(1, 1 << 30) as i32,
            surface: on("surface", false),
            up: on("up", true),
            down: on("down", true),
            horizontal: on("horizontal", true),
            corners: on("corners", false),
        };
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        joins(ui, &mut self.join);
        let r = &mut self.rules;
        form::pick(ui, "Match", &mut r.compare, &[(Compare::Block, "Same block"), (Compare::BlockState, "Same direction too"), (Compare::Solid, "Any solid block"), (Compare::NonAir, "Any but air")]);
        form::Number::new(&mut r.limit, 1..=10_000_000, "Block limit").log().show(ui);
        form::check(ui, &mut r.surface, "Surface only");
        form::group_with(ui, "How it spreads", &form::spreads(r.up, r.down, r.horizontal), false, |ui| {
            form::check(ui, &mut r.up, "Up");
            form::check(ui, &mut r.down, "Down");
            form::check(ui, &mut r.horizontal, "Sideways");
            ui.add_enabled_ui(r.horizontal, |ui| form::check(ui, &mut r.corners, "Across corners"));
            form::Number::new(&mut r.range, 1..=8, "Jump over gaps").show(ui);
        });
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.over = e.hit.map(|h| h.pos);
        match e.phase {
            Phase::Press => self.stroke = Some((Selection::default(), cx.selection.clone())),
            Phase::Release => self.stroke = None,
            Phase::Cancel => {
                if let Some((_, base)) = self.stroke.take() {
                    cx.selection.join(base, Join::Replace);
                }
            }
            _ => {}
        }
        if let (Phase::Press | Phase::Drag, Some(p)) = (e.phase, self.over) {
            self.take(p, cx);
        }
        let Some(p) = self.over.filter(|_| e.phase == Phase::Hover && self.rules.range <= MAGIC_RANGE) else {
            self.tried = Later::default();
            return;
        };
        let q = question(&(p, &self.settings(), cx.history.runs, cx.history.busy));
        if self.tried.is(q) || self.tried.busy() {
            self.tried.look();
            return;
        }
        // Not as far as a click goes: it has to follow the mouse.
        const FAR: i32 = 96;
        let rules = Rules { limit: self.rules.limit.min(PREVIEW_LIMIT), ..self.rules.clone() };
        let (blocks, states) = (cx.game.snapshot(Bounds { min: p.map(|v| v - FAR), max: p.map(|v| v + FAR) }), cx.states.clone());
        self.tried.ask(q, false, move || {
            let (found, ended) = walk(&*blocks, &states, p, &rules, 0.25);
            let n = found.count();
            let more = if ended && (n as usize) < rules.limit { "" } else { "more than " };
            (Region::of(&found, Region::BRUSH), format!("{more}{}", crate::editor::count(n)))
        });
    }
    fn draw(&self, out: &mut Overlay) {
        if let Some(p) = self.over {
            if let Some(t) = self.tried.now() {
                out.regions.push(t.0.clone());
                let [x, y, z] = p.map(|v| f64::from(v) + 0.5);
                crate::editor::measure::note([x, y + 0.85, z], t.1.clone());
            }
            out.cuboid(p.map(|v| f64::from(v) - 0.01), p.map(|v| f64::from(v) + 1.01), [255; 4], 2.0);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Two;
    impl Blocks for Two {
        /// A line of stone, a gap at x 5, stone up to 9; a diagonal block.
        fn get(&self, p: P) -> u32 {
            u32::from((0..10).contains(&p[0]) && p[0] != 5 && p[1] == 0 && p[2] == 0 || p == [-1, 0, 1])
        }
        fn section(&self, s: P, out: &mut [u32; 4096]) -> bool {
            (0..4096).for_each(|i| out[i] = self.get(crate::world::block_at(s, i)));
            true
        }
    }
    #[test]
    fn it_spreads_as_the_rules_say() {
        let n = |f: &dyn Fn(&mut Rules)| {
            let mut r = Rules::default();
            f(&mut r);
            connected(&Two, &crate::world::states::sample(), [0, 0, 0], &r).count()
        };
        assert_eq!([n(&|_| ()), n(&|r| r.corners = true), n(&|r| r.range = 2), n(&|r| r.horizontal = false), n(&|r| r.limit = 3)], [5, 6, 10, 1, 3]);
    }
}
