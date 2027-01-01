//! A custom tool in the Tools window, or as an entry of the Operations menu.
use crate::editor::form::Hint;
use super::runs::{self, Order, Painting, Placed, Runs};
use super::{Entry, Version, lasting};
use crate::api::{Cx, Lay, Operation, Overlay, Phase, Pointer, Tool};
use crate::editor::form;
use crate::editor::widgets::{mix, slot};
use crate::noise::random_seed;
use crate::script::declare::{self, Chosen, Kind, Val, What};
use crate::script::engine::Give;
use crate::tools::brush::{Brush, Cover, Hand, Preview};
use crate::tools::build::points::Points;
use crate::tools::build::question;
use crate::tools::keep::Keeper;
use crate::world::{Bounds, P};
use egui::{Key, Modifiers};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// What tools and operations share: the version in use and what was chosen for its options.
struct Face {
    entry: Arc<Entry>,
    version: Arc<Version>,
    name: &'static str,
    values: Chosen,
    /// Of the next run: the preview and what is placed are the same.
    seed: u64,
}
impl Face {
    fn new(entry: Arc<Entry>) -> Option<Self> {
        let version = entry.version()?;
        Some(Self { name: lasting(&version.spec.name), entry, version, values: Chosen::new(), seed: random_seed() })
    }
    /// Takes a newer version of the file; what was chosen stays where it still fits.
    fn sync(&mut self) {
        if let Some(v) = self.entry.version().filter(|v| v.number != self.version.number) {
            self.name = lasting(&v.spec.name);
            self.version = v;
        }
    }
    fn chosen(&self, cx: &Cx<'_>) -> Chosen {
        self.version.spec.values(&self.values, *cx.active)
    }
    /// A number for everything a run depends on, but its places.
    fn asks(&self, cx: &Cx<'_>) -> u64 {
        let mask = cx.mask.as_ref().map(|m| Arc::as_ptr(m).cast::<()>() as usize);
        question(&(self.version.number, self.chosen(cx), self.seed, cx.selection.revision, mask, cx.lay(), runs::changes()))
    }
    /// A script that lays the active block, by an option that follows it or by `activeBlock`,
    /// lays all blocks in hand: what it makes of the active block is mixed afterwards.
    fn lay(&self, cx: &Cx<'_>) -> Option<Lay> {
        let follows = self.version.spec.options.iter().any(|o| o.value(&self.values) == Val::Block(None)) || self.version.source.text.contains("activeBlock");
        Some(cx.lay()).filter(|l| follows && !l.plain())
    }
    /// A run in the box `b`, with the blocks as they are now.
    fn order(&self, give: Give, b: Bounds, cx: &Cx<'_>) -> Order {
        let spec = &self.version.spec;
        let area = runs::area(b, spec.reach);
        Order { version: self.version.clone(), values: self.chosen(cx), rules: runs::rules(cx, self.seed, area, Arc::default()), give, blocks: cx.game.snapshot(area), who: spec.name.clone(), lay: self.lay(cx) }
    }
    fn widgets(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.sync();
        let version = self.version.clone();
        for o in &version.spec.options {
            let mut v = o.value(&self.values);
            let before = v.clone();
            let r = ui.push_id(&o.id, |ui| match (&mut v, &o.what) {
                (Val::Number(n), What::Number { min, max, whole: true }) => {
                    let mut i = *n as i64;
                    form::Number::new(&mut i, *min as i64..=*max as i64, &o.name).hold().show(ui);
                    *n = i as f64;
                }
                (Val::Number(n), What::Number { min, max, .. }) => _ = form::Number::new(n, *min..=*max, &o.name).hold().show(ui),
                (Val::Switch(on), _) => _ = form::check(ui, on, &o.name),
                (Val::Text(now), What::Choice(all)) => {
                    let mut c = now.as_str();
                    if form::choose(ui, &o.name, &mut c, &all.iter().map(|c| (c.as_str(), c.as_str())).collect::<Vec<_>>()) {
                        *now = c.to_owned();
                    }
                }
                (Val::Text(now), _) => {
                    form::row(ui, &o.name, |ui| { let wide = form::room(ui); form::line(ui, &o.name, egui::TextEdit::singleline(now).char_limit(1000), wide) });
                }
                (Val::Block(b), _) => {
                    form::row(ui, &o.name, |ui| {
                        let mut state = b.unwrap_or(*cx.active);
                        if slot(ui, cx, (self.entry.id, &o.id), &mut state) {
                            *b = Some(state);
                        }
                        if b.is_none() {
                            form::note(ui, "Active block");
                        }
                    });
                }
                (Val::Blocks(all), _) => {
                    ui.label(&o.name);
                    mix(ui, cx, (self.entry.id, &o.id), all);
                }
                // `Opt::value` only gives values that fit.
                (Val::Number(_), _) => {}
            });
            if !o.about.is_empty() {
                r.response.hint(&o.about);
            }
            if v != before {
                self.values.insert(o.id.clone(), v);
            }
        }
    }
    /// What went wrong last, with its line.
    fn trouble(&self, ui: &mut egui::Ui) {
        if let Some((t, broken)) = self.entry.trouble() {
            form::problem(ui, t.to_string());
            if broken {
                form::note(ui, "The version before is still in use");
            }
        }
    }
    fn edit_button(&self, ui: &mut egui::Ui) {
        if ui.button("Edit tool").clicked() {
            super::window::open(&self.entry.path);
        }
    }
    fn settings(&self) -> Value {
        declare::save(&self.version.spec.options.iter().map(|o| (o.id.clone(), o.value(&self.values))).collect(), &self.version.source.states)
    }
    fn set_settings(&mut self, v: &Value) {
        self.values = declare::load(v, &self.version.source.states);
    }
}
/// "Running" with a button that ends it, once it takes long enough to notice.
fn running(ui: &mut egui::Ui, runs: &mut Runs, entry: &Entry) {
    let waits = runs::waits(entry);
    if waits || runs.running().is_some_and(|t| t.as_millis() > 300) {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Running");
            if ui.button("Stop").clicked() {
                runs.stop();
                runs::stop_waiting(entry);
            }
        });
    }
}

pub struct Custom {
    face: Face,
    brush: Brush,
    hand: Hand,
    preview: Preview,
    /// Ends the stroke being worked out.
    stop: Arc<AtomicBool>,
    points: Points<()>,
    /// The block under the mouse, while one more point is wanted.
    next: Option<P>,
    runs: Runs,
    /// Placed as soon as the run is done; until then the points stay.
    placing: bool,
    /// Since when a stroke is worked on.
    since: Option<Instant>,
}
impl Custom {
    pub fn new(entry: Arc<Entry>) -> Option<Self> {
        Some(Self { face: Face::new(entry)?, brush: Brush::default(), hand: Hand::default(), preview: Preview::default(), stop: Arc::default(), points: Points::default(), next: None, runs: Runs::default(), placing: false, since: None })
    }
    /// How many points it takes, least and most; None for a brush.
    fn wants(&self) -> Option<(usize, usize)> {
        match self.face.version.spec.kind {
            Kind::Points(a, b) => Some((a, b)),
            Kind::Box => Some((2, 2)),
            _ => None,
        }
    }
    /// The points a run gets: those set, and the one the mouse would add.
    fn places(&self) -> Vec<P> {
        let set = self.points.all.iter().map(|p| p.at.floor().as_ivec3().to_array());
        set.chain(self.next).collect()
    }
    /// What a run at these places gets, and the box round them; None while points are missing.
    fn give(&self, at: &[P]) -> Option<(Give, Bounds)> {
        let (least, _) = self.wants()?;
        let b = at.iter().map(|p| Bounds::of(*p, *p)).reduce(|a, b| a.union(&b)).filter(|_| at.len() >= least)?;
        Some((if self.face.version.spec.kind == Kind::Box { Give::Box(b, [at[0], at[1]]) } else { Give::Points(at.to_vec()) }, b))
    }
    fn update(&mut self, cx: &mut Cx<'_>) {
        self.face.sync();
        if self.placing {
            if runs::waits(&self.face.entry) {
                return;
            }
            self.placing = false;
            if let Some(run) = runs::started(&self.face.entry) {
                self.placed(run);
            }
        }
        let at = self.places();
        match self.give(&at) {
            Some((give, b)) => self.runs.ask(&self.face.entry, question(&(self.face.asks(cx), &at)), || self.face.order(give, b, cx)),
            None => self.runs.forget(),
        }
    }
    fn placed(&mut self, run: u64) {
        self.points.placed(run);
        self.runs.forget();
        self.face.seed = random_seed();
    }
    fn place(&mut self, cx: &mut Cx<'_>) {
        self.next = None;
        let at = self.places();
        let Some((give, b)) = self.give(&at) else { return };
        match self.runs.place(&self.face.entry, question(&(self.face.asks(cx), &at)), cx, |cx| self.face.order(give, b, cx)) {
            Placed::Now => self.placed(cx.history.runs),
            Placed::Soon => self.placing = true,
            Placed::Not => {}
        }
    }
}
impl Tool for Custom {
    fn id(&self) -> &'static str {
        self.face.entry.id
    }
    fn describe(&self) -> crate::api::About {
        let what = lasting(&self.face.version.spec.about);
        let what = if form::explains(what) { what } else { "A tool made by you or by others. Its file has no description yet." };
        crate::api::About { what, verb: "Use", hands: &[("use", "Use the tool")] }
    }
    fn name(&self) -> &'static str {
        self.face.name
    }
    fn about(&self) -> Option<[&'static str; 3]> {
        let s = &self.face.version.spec;
        Some([&s.group, &s.about, &s.key].map(|t| lasting(t)))
    }
    fn settings(&self) -> Value {
        let brush = if self.wants().is_none() { Keeper::save(&mut self.brush.clone()) } else { Value::Null };
        json!({ "options": self.face.settings(), "brush": brush })
    }
    fn set_settings(&mut self, v: &Value) {
        self.face.set_settings(&v["options"]);
        Keeper::load(&mut self.brush, &v["brush"]);
    }
    fn each_frame(&mut self, cx: &mut Cx<'_>) {
        self.points.settle(cx.history);
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        let Some((least, _)) = self.wants() else { return false };
        if key == Key::Enter && self.points.all.len() >= least {
            if !self.points.enough() {
                self.place(cx);
            }
            return true;
        }
        if key == Key::Enter && !self.points.all.is_empty() {
            self.points.clear();
            return true;
        }
        self.points.pressed(key, m, cx)
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let Some((least, most)) = self.wants() else {
            self.hand.tick(cx);
            self.brush.options(ui);
            self.face.widgets(ui, cx);
            self.face.trouble(ui);
            ui.horizontal(|ui| {
                self.face.edit_button(ui);
                self.since = self.since.filter(|_| self.hand.working()).or_else(|| self.hand.working().then(Instant::now));
                if self.since.is_some_and(|t| t.elapsed().as_millis() > 500) && ui.button("Stop").hint("Ends the stroke being worked out").clicked() {
                    self.stop.store(true, Ordering::Relaxed);
                }
            });
            return;
        };
        self.face.widgets(ui, cx);
        ui.add_space(crate::editor::theme::GAP);
        if self.points.all.len() < least {
            let what = if self.face.version.spec.kind == Kind::Box { "corners" } else { "points" };
            form::note(ui, format!("Click {} {what} in the world", if least == most { format!("{least}") } else { format!("{least} to {most}") }));
        }
        self.points.options(ui);
        self.update(cx);
        self.face.trouble(ui);
        if let Some(n) = self.runs.count().filter(|_| self.places().len() >= least) {
            form::note(ui, format!("{} blocks", crate::editor::grouped(n)));
        }
        running(ui, &mut self.runs, &self.face.entry);
        ui.horizontal(|ui| {
            if form::primary(ui, self.points.all.len() >= least && !cx.history.busy, "Place", "confirm").clicked() {
                self.place(cx);
            }
            if ui.button("New seed").hint("Draws the random parts anew. The preview shows the result.").clicked() {
                self.face.seed = random_seed();
            }
            self.face.edit_button(ui);
        });
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.face.sync();
        let Some((least, most)) = self.wants() else { return self.stroke(&e, cx) };
        if e.phase == Phase::Press {
            self.next = None;
        }
        let before = self.points.all.len();
        self.points.pointer(&e);
        // One more than it can take begins anew.
        if self.points.all.len() > before && self.points.all.len() > most {
            let last = self.points.all.len() - 1;
            self.points.all.drain(..last);
            self.points.select(Some(0));
        }
        let more = self.points.all.len() + 1;
        self.next = e.hit.filter(|_| e.phase == Phase::Hover && more >= least && more <= most && !self.points.over(&e)).map(|h| h.pos);
        self.update(cx);
    }
    fn draw(&self, out: &mut Overlay) {
        let Some((least, _)) = self.wants() else {
            self.hand.draw(out);
            if let Some(h) = self.hand.over().filter(|_| !self.hand.drawing()) {
                self.preview.draw(h.pos, false, out);
            }
            return;
        };
        let at = self.places();
        if at.len() >= least {
            self.runs.draw(out);
        }
        if self.face.version.spec.kind == Kind::Box
            && let [a, b] = at[..]
        {
            let b = Bounds::of(a, b);
            out.cuboid(b.min.map(f64::from), b.max.map(|v| f64::from(v) + 1.0), [255, 255, 255, 170], 2.0);
        }
        self.points.draw(out);
    }
}
impl Custom {
    fn stroke(&mut self, e: &Pointer, cx: &mut Cx<'_>) {
        self.hand.hover(e.hit);
        match (e.phase, e.hit) {
            (Phase::Press, Some(_)) if self.brush.too_large().is_some() => self.brush.too_large().into_iter().for_each(crate::editor::say),
            (Phase::Press, Some(h)) => {
                let version = self.face.version.clone();
                self.stop = Arc::default();
                // Each piece of a step names its own area.
                let rules = runs::rules(cx, random_seed(), Bounds::of(h.pos, h.pos), self.stop.clone());
                let touch = version.source.touch;
                self.hand.start(Box::new(Painting { entry: self.face.entry.clone(), values: self.face.chosen(cx), rules, brush: self.brush, touch, cover: Cover::default(), failed: None, lay: self.face.lay(cx).map(|l| l.within(cx.selection.bounds().unwrap_or(self.brush.bounds(h.pos)))), version }));
                self.hand.touch(h.pos, h.face, true);
            }
            (Phase::Drag, Some(h)) => self.hand.touch(h.pos, h.face, false),
            (Phase::Drag, None) => self.hand.lift(),
            (Phase::Release, _) => self.hand.release(),
            (Phase::Cancel, _) => {
                self.stop.store(true, Ordering::Relaxed);
                self.hand.cancel();
            }
            _ => {}
        }
        self.hand.tick(cx);
        self.preview.update(self.brush);
    }
}

/// An operation on the selection.
pub struct CustomOp {
    face: Face,
    preview: bool,
    runs: Runs,
}
impl CustomOp {
    pub fn new(entry: Arc<Entry>) -> Option<Self> {
        Some(Self { face: Face::new(entry)?, preview: true, runs: Runs::default() })
    }
}
impl Operation for CustomOp {
    fn id(&self) -> &'static str {
        self.face.entry.id
    }
    fn describe(&self) -> &'static str {
        let what = lasting(&self.face.version.spec.about);
        if form::explains(what) { what } else { "An operation made by you or by others. Its file has no description yet." }
    }
    fn name(&self) -> &'static str {
        self.face.name
    }
    fn key(&self) -> &'static str {
        lasting(&self.face.version.spec.key)
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.face.widgets(ui, cx);
        form::check(ui, &mut self.preview, "Preview").hint("Shows the result in the world before it is placed.");
        if cx.selection.is_empty() {
            form::note(ui, "Select blocks first");
            self.runs.forget();
        } else if !self.preview {
            self.runs.forget();
        } else if let Some(b) = cx.selection.bounds() {
            self.runs.ask(&self.face.entry, self.face.asks(cx), || self.face.order(Give::Box(b, [b.min, b.max]), b, cx));
        }
        self.face.trouble(ui);
        if let Some(n) = self.runs.count() {
            form::note(ui, format!("{} blocks", crate::editor::grouped(n)));
        }
        running(ui, &mut self.runs, &self.face.entry);
        if let Some(v) = crate::editor::presets::row(ui, self.face.entry.id, &self.face.settings()) {
            self.face.set_settings(&v);
        }
        ui.horizontal(|ui| {
            if ui.button("New seed").hint("Draws the random parts anew. The preview shows the result.").clicked() {
                self.face.seed = random_seed();
            }
            self.face.edit_button(ui);
        });
    }
    fn draw(&self, out: &mut Overlay) {
        self.runs.draw(out);
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        self.face.sync();
        let Some(b) = cx.selection.bounds() else { return crate::editor::say("Select blocks first") };
        let q = self.face.asks(cx);
        if self.runs.place(&self.face.entry, q, cx, |cx| self.face.order(Give::Box(b, [b.min, b.max]), b, cx)) != Placed::Not {
            self.runs.forget();
            self.face.seed = random_seed();
        }
    }
}
