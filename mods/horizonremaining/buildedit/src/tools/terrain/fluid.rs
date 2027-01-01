//! Fluid Ball: puts water, lava or snow into the brush and lets it flow over the ground.
use crate::editor::form::Hint;
use crate::editor::form;
use super::field::plus;
use crate::api::{Cx, Hit};
use crate::tools::brush::{Brush, BrushTool, Canvas, Cover, Swept, Touch, Work, blocks_of};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::terrain as t;
use crate::world::blocks::Reader;
use crate::world::states::{States, is};
use crate::world::{AIR, P, S, section_of};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

choices! {
    pub enum Fluid {
        Water = "Water",
        Lava = "Lava",
        Snow = "Snow",
    }
}
impl Fluid {
    /// The state `level` steps from its source (0: the source; 8: falling), at the most 7.
    fn state(self, states: &States, level: i32) -> u32 {
        let text = match self {
            // A snow layer gets thinner with each step.
            Fluid::Snow if level > 0 && level < 8 => format!("minecraft:snow[layers={}]", 8 - level),
            Fluid::Snow => "minecraft:snow_block".into(),
            Fluid::Water => format!("minecraft:water[level={level}]"),
            Fluid::Lava => format!("minecraft:lava[level={level}]"),
        };
        states.parse(&text).unwrap_or(AIR)
    }
}
#[derive(Clone)]
pub struct FluidBall {
    brush: Brush,
    fluid: Fluid,
    quality: i32,
    length: i32,
    dry: bool,
    edges: bool,
    infinite: bool,
    support: bool,
}
impl Default for FluidBall {
    fn default() -> Self {
        Self { brush: Brush { radius: 3, ..Default::default() }, fluid: Fluid::Water, quality: t::FLUID_QUALITY, length: 7, dry: false, edges: false, infinite: true, support: true }
    }
}
impl Keep for FluidBall {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("fluid", &mut self.fluid);
        k.field("quality", &mut self.quality);
        k.field("flow_length", &mut self.length);
        k.field("remove_without_sources", &mut self.dry);
        k.field("fill_edges", &mut self.edges);
        k.field("infinite_sources", &mut self.infinite);
        k.field("require_support", &mut self.support);
    }
}
impl BrushTool for FluidBall {
    const ID: &'static str = "fluid_ball";
    const ABOUT: crate::api::About = crate::api::About { what: "Drops water, lava or snow that runs downhill and settles.", verb: "Pour", hands: &[("use", "Click where it should pour from")] };
    const NAME: &'static str = "Fluid ball";
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.brush.options(ui);
        self.fluid.pick(ui, "Fluid");
        form::Number::new(&mut self.length, 0..=7, "Flow length").hold().show(ui);
        let state = form::on(&[(self.dry, "Dries up"), (self.edges, "Gaps closed"), (!self.infinite, "No new sources"), (!self.support, "Over air")], "Standard");
        form::group_with(ui, "How it flows", &state, false, |ui| {
            form::check(ui, &mut self.infinite, "New sources").hint("Between two sources a new one forms, as in the game.");
            form::check(ui, &mut self.support, "Only over ground").hint("Spreads sideways only over solid ground or its own fluid.");
            form::check(ui, &mut self.edges, "Close small gaps").hint("Closes small gaps between the fluid and the ground.");
            form::check(ui, &mut self.dry, "Dry up loose fluid");
            form::slider(ui, &mut self.quality, 1..=8, "Accuracy").hint("How far the flow is followed. Higher looks better and takes longer.");
        });
    }
    fn middle(&self, h: Hit) -> P {
        std::array::from_fn(|i| h.pos[i] + h.face[i])
    }
    fn work(&mut self, _: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        Some(Box::new(Flowing { swept: Swept::new(self.brush), options: FluidBall { length: self.length.clamp(0, 7), ..self.clone() }, sources: Cover::default() }))
    }
}
struct Flowing {
    swept: Swept,
    options: FluidBall,
    sources: Cover,
}
const FALLS: i32 = 8;
const BESIDE: [P; 4] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
impl Work for Flowing {
    fn name(&self) -> String {
        "Fluid ball".into()
    }
    fn reach(&self) -> i32 {
        self.swept.brush.radius.saturating_add(self.options.quality.max(1).saturating_mul(9))
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let moved = self.swept.add(path);
        let o = &self.options;
        let states = c.states.clone();
        let blocks = c.blocks.clone();
        let mut r = Reader::new(&*blocks);
        let level_of = [0, 1, 2, 3, 4, 5, 6, 7, FALLS].map(|l| o.fluid.state(&states, l));
        let own: HashSet<u32> = states.of(level_of[0]).map(|b| b.states.iter().copied().collect()).unwrap_or_default();
        let open = |r: &mut Reader<'_>, p: P| !states.is(r.get(p), is::SOLID) || own.contains(&r.get(p));
        {
            let mut h = c.here();
            for m in &moved {
                for p in blocks_of(m.at, &m.new) {
                    if !h.solid(p) && h.may(p) {
                        self.sources.set(p);
                    }
                }
            }
        }
        // Sources first, then everything they reach, strongest first.
        let mut wet: HashMap<P, i32> = HashMap::new();
        let mut next: VecDeque<P> = VecDeque::new();
        for (s, m) in &self.sources.0 {
            for p in blocks_of(*s, m) {
                wet.insert(p, 0);
                next.push_back(p);
            }
        }
        if o.edges {
            // Open blocks with fluid or ground on three sides fill up too.
            for p in next.clone() {
                for d in BESIDE {
                    let q = plus(p, d);
                    if !wet.contains_key(&q) && open(&mut r, q) && !open(&mut r, plus(q, [0, -1, 0])) && BESIDE.iter().filter(|e| wet.get(&plus(q, **e)) == Some(&0) || !open(&mut r, plus(q, **e))).count() >= 3 {
                        wet.insert(q, 0);
                        next.push_back(q);
                    }
                }
            }
        }
        let limit = wet.len() + t::FLUID_BLOCKS * o.quality.max(1) as usize;
        loop {
            while let Some(p) = next.pop_front() {
                if wet.len() > limit {
                    break;
                }
                let level = wet[&p];
                let down = plus(p, [0, -1, 0]);
                let below = open(&mut r, down);
                if below && wet.get(&down).is_none_or(|l| *l > 0 && *l != FALLS) {
                    wet.insert(down, FALLS);
                    next.push_back(down);
                }
                // Falling fluid spreads where it lands, sources also in the air unless they need support.
                let held = !below || wet.get(&down) == Some(&0);
                if !(held || level == 0 && !o.support) {
                    continue;
                }
                let weaker = if level == FALLS { 1 } else { level + 1 };
                if weaker > o.length {
                    continue;
                }
                for d in BESIDE {
                    let q = plus(p, d);
                    if open(&mut r, q) && wet.get(&q).is_none_or(|l| *l > weaker && *l != FALLS) {
                        wet.insert(q, weaker);
                        next.push_back(q);
                    }
                }
            }
            if !(o.infinite && o.fluid == Fluid::Water) || wet.len() > limit {
                break;
            }
            // As in the game: flowing or falling water with two sources beside it becomes one, over
            // ground or over a source. What it feeds flows on, and may become one next.
            let below = |p: P| plus(p, [0, -1, 0]);
            let ripe = |p: P| BESIDE.iter().filter(|d| wet.get(&plus(p, **d)) == Some(&0)).count() >= 2;
            let new: Vec<P> = wet.iter().filter(|w| *w.1 != 0 && ripe(*w.0)).map(|w| *w.0).filter(|p| wet.get(&below(*p)) == Some(&0) || !open(&mut r, below(*p))).collect();
            if new.is_empty() {
                break;
            }
            for p in new {
                wet.insert(p, 0);
                next.push_back(p);
            }
        }
        let mut changes: BTreeMap<S, Vec<(P, u32)>> = BTreeMap::new();
        let mut put = |p: P, s: u32| changes.entry(section_of(p)).or_default().push((p, s));
        for (p, level) in &wet {
            put(*p, level_of[*level as usize]);
        }
        if o.dry {
            // Flowing fluid in and around the brush that nothing stronger feeds, until nothing changes.
            let brush = || self.swept.far.iter().flat_map(|(s, far)| far.iter().enumerate().filter(|v| *v.1 < 1.0).map(|(i, _)| crate::world::block_at(*s, i)));
            let ends = |k: usize| (brush().map(|p| p[k]).min().unwrap_or(0) - o.length, brush().map(|p| p[k]).max().unwrap_or(-1) + o.length);
            let ((x0, x1), (y0, y1), (z0, z1)) = (ends(0), ends(1), ends(2));
            let flows: HashMap<P, i32> = (y0..=y1)
                .flat_map(|y| (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| [x, y, z])))
                .filter(|p| !wet.contains_key(p))
                .filter_map(|p| {
                    let old = r.get(p);
                    let level = if own.contains(&old) { states.get(old, "level")?.parse().ok()? } else { 0 };
                    (level > 0).then_some((p, level))
                })
                .collect();
            let mut gone: HashSet<P> = HashSet::new();
            let mut look: Vec<P> = flows.keys().copied().collect();
            while let Some(p) = look.pop() {
                if gone.contains(&p) {
                    continue;
                }
                let mut level = |q: P| wet.get(&q).copied().or_else(|| (!gone.contains(&q) && own.contains(&r.get(q))).then(|| flows.get(&q).copied().unwrap_or_else(|| states.get(r.get(q), "level").and_then(|l| l.parse().ok()).unwrap_or(0))));
                // Falling fluid spreads like a source.
                let strength = |l: i32| if l >= FALLS { 0 } else { l };
                let fed = level(plus(p, [0, 1, 0])).is_some() || flows[&p] < FALLS && BESIDE.iter().any(|d| level(plus(p, *d)).is_some_and(|l| strength(l) < flows[&p]));
                if !fed {
                    gone.insert(p);
                    put(p, AIR);
                    look.extend(BESIDE.into_iter().chain([[0, -1, 0]]).map(|d| plus(p, d)).filter(|q| flows.contains_key(q)));
                }
            }
        }
        let changes: Vec<_> = changes.into_iter().collect();
        c.parts.clear();
        c.each(&changes, |b| b.0, false, |h, _, b| b.1.iter().for_each(|(p, s)| h.set(*p, *s)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{Hills, draw, now};
    use super::*;
    use crate::world::states::{Block, State};
    use std::sync::Arc;
    #[test]
    fn water_runs_down_a_step_and_thins_out() {
        let mut states = vec![State { block: 0, properties: vec![], is: is::AIR }, State { block: 1, properties: vec![], is: is::SOLID }, State { block: 1, properties: vec![], is: is::SOLID }];
        states.extend((0..9).map(|l| State { block: 2, properties: vec![("level".into(), l.to_string().into())], is: is::FLUID }));
        let block = |id: &str, default| Block { id: format!("minecraft:{id}"), name: id.into(), default, states: vec![], item: true };
        let states = States::new(states, vec![block("air", 0), block("stone", 1), block("water", 3)]);
        let blocks = Arc::new(Hills(|x, _| if x > 2 { 36 } else { 40 }));
        let mut c = Canvas { blocks, states: Arc::new(states), mask: None, selection: None, parts: HashMap::new(), biomes: HashMap::new(), full: false };
        let options = FluidBall { brush: Brush { radius: 0, ..Default::default() }, ..Default::default() };
        draw(&mut Flowing { swept: Swept::new(options.brush), options, sources: Cover::default() }, &mut c, &[[0, 41, 0]], 1);
        let level = |x, y| now(&c, [x, y, 0]) as i32 - 3;
        assert_eq!([level(0, 41), level(2, 41), level(3, 41), level(3, 40), level(3, 37), level(4, 37), level(10, 37)], [0, 2, 3, 8, 8, 1, 7]);
        assert_eq!([now(&c, [4, 41, 0]), now(&c, [-8, 41, 0])], [0, 0]);
    }
    #[test]
    fn a_corner_between_two_sources_becomes_one() {
        let mut states = vec![State { block: 0, properties: vec![], is: is::AIR }, State { block: 1, properties: vec![], is: is::SOLID }, State { block: 1, properties: vec![], is: is::SOLID }];
        states.extend((0..9).map(|l| State { block: 2, properties: vec![("level".into(), l.to_string().into())], is: is::FLUID }));
        let block = |id: &str, default| Block { id: format!("minecraft:{id}"), name: id.into(), default, states: vec![], item: true };
        let states = Arc::new(States::new(states, vec![block("air", 0), block("stone", 1), block("water", 3)]));
        let sources = |infinite| {
            let mut c = Canvas { blocks: Arc::new(Hills(|_, _| 40)), states: states.clone(), mask: None, selection: None, parts: HashMap::new(), biomes: HashMap::new(), full: false };
            let options = FluidBall { infinite, ..Default::default() };
            draw(&mut Flowing { swept: Swept::new(options.brush), options, sources: Cover::default() }, &mut c, &[[0, 41, 0]], 1);
            (-6..7).flat_map(|x| (-6..7).map(move |z| [x, 41, z])).filter(|p| now(&c, *p) == 3).count()
        };
        // The round disc of 37 fills up; without the option it stays.
        assert_eq!((sources(false), sources(true) > 37), (37, true));
    }
    /// Flat ground with walls and some water already there.
    struct Wet;
    impl crate::world::blocks::Blocks for Wet {
        fn get(&self, p: P) -> u32 {
            match p {
                [_, (..=40), _] | [2 | -2, 41..=46, _] => 1,
                // A source with its flow, and a flow nothing feeds.
                [5, 41, 0] => 3,
                [6, 41, 0] => 4,
                [-5, 41, 0] => 6,
                [-6, 41, 0] => 7,
                _ => 0,
            }
        }
        fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
            out.iter_mut().enumerate().for_each(|(i, o)| *o = self.get(crate::world::block_at(s, i)));
            true
        }
    }
    #[test]
    fn flows_without_a_source_dry_up() {
        let mut states = vec![State { block: 0, properties: vec![], is: is::AIR }, State { block: 1, properties: vec![], is: is::SOLID }, State { block: 1, properties: vec![], is: is::SOLID }];
        states.extend((0..9).map(|l| State { block: 2, properties: vec![("level".into(), l.to_string().into())], is: is::FLUID }));
        let block = |id: &str, default| Block { id: format!("minecraft:{id}"), name: id.into(), default, states: vec![], item: true };
        let states = Arc::new(States::new(states, vec![block("air", 0), block("stone", 1), block("water", 3)]));
        for (dry, radius) in [(false, 0), (true, 0), (true, 1)] {
            let mut c = Canvas { blocks: Arc::new(Wet), states: states.clone(), mask: None, selection: None, parts: HashMap::new(), biomes: HashMap::new(), full: false };
            let options = FluidBall { brush: Brush { radius, ..Default::default() }, dry, ..Default::default() };
            draw(&mut Flowing { swept: Swept::new(options.brush), options, sources: Cover::default() }, &mut c, &[[0, 41, 0]], 1);
            assert_eq!([5, 6, -5, -6].map(|x| now(&c, [x, 41, 0])), if dry { [3, 4, 0, 0] } else { [3, 4, 6, 7] });
        }
    }
}
