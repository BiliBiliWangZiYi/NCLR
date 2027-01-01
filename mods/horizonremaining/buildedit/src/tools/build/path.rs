//! Path: a line or curve through points, with a round, flat, pointed or copied profile. Right
//! click sets points, the gizmo moves the selected one, E pulls another out of it, Enter places.
use crate::editor::form::Hint;
use crate::editor::{form, theme};
use super::curve::{Curve, Node, Profile, Way, line};
use super::points::Points;
use super::{Later, commit, ghost_of, question};
use crate::api::{Cx, Ghost, Line, Overlay, Pointer, Tool};
use crate::editor::widgets::{slider, slot};
use crate::tools::keep::{Keep, Keeper};
use crate::tuning::{SMALL_CLIP, build as t};
use crate::world::clip::Clip;
use egui::{Key, Modifiers};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Default, PartialEq, Debug)]
struct Extra {
    block: Option<u32>,
    radius: Option<f32>,
    roll: f32,
}
#[derive(Clone, Debug)]
struct Options {
    curve: Curve,
    slack: f32,
    inverted: bool,
    looped: bool,
    fine: bool,
    profile: Profile,
    radius: f32,
    depth: i32,
    keep: bool,
    extend: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self { curve: Curve::default(), slack: 0.1, inverted: false, looped: false, fine: false, profile: Profile::Sphere, radius: 1.0, depth: 1, keep: false, extend: false }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("type", &mut self.curve);
        k.field("slack", &mut self.slack);
        k.field("inverted", &mut self.inverted);
        k.field("looped", &mut self.looped);
        k.field("stairs_and_slabs", &mut self.fine);
        k.field("profile", &mut self.profile);
        k.field("radius", &mut self.radius);
        k.field("depth", &mut self.depth);
        k.field("keep_existing", &mut self.keep);
        k.field("extend_to_ground", &mut self.extend);
    }
}
#[derive(Default)]
pub struct Path {
    o: Options,
    points: Points<Extra>,
    /// The blocks, at world coordinates.
    made: Later<Clip>,
    /// Why nothing is made of the points.
    trouble: Option<String>,
    line: Vec<super::curve::Sample>,
}
impl Path {
    /// The question the blocks answer, and the way that makes them.
    fn way(&self, cx: &Cx<'_>) -> (u64, Way) {
        let o = &self.o;
        let at: Vec<_> = self.points.all.iter().map(|p| p.at).collect();
        let clip = cx.clipboard.clone().filter(|_| o.profile == Profile::Clipboard);
        let q = question(&(o, &self.points.all, cx.lay(), clip.as_ref().map(|c| Arc::as_ptr(c) as usize)));
        let nodes = self.points.all.iter().map(|p| Node { block: p.more.block, radius: p.more.radius.map(f64::from), roll: f64::from(p.more.roll) }).collect();
        let line = line(o.curve, &at, o.looped && at.len() > 2, f64::from(o.slack.max(0.0)), o.inverted);
        (q, Way { curve: o.curve, line, nodes, profile: o.profile, state: *cx.active, radius: f64::from(o.radius), depth: f64::from(o.depth), looped: o.looped && at.len() > 2, fine: o.fine, clip })
    }
    fn update(&mut self, cx: &mut Cx<'_>) {
        let (q, way) = self.way(cx);
        self.line.clone_from(&way.line);
        self.trouble = way.too_large();
        if self.trouble.is_some() {
            return;
        }
        let (states, lay) = (cx.states.clone(), cx.lay());
        self.made.ask(q, way.work() < SMALL_CLIP, move || ghost_of(lay.edit(way.blocks(&states).finish(""))));
    }
    fn place(&mut self, cx: &mut Cx<'_>, keep: bool) {
        if self.points.all.is_empty() {
            return;
        }
        // Not what is still shown, but what the options say now.
        let (q, way) = self.way(cx);
        if let Some(why) = way.too_large() {
            return crate::editor::say(why);
        }
        let edit = match self.made.now().filter(|_| self.made.is(q)) {
            Some(c) => c.edit.clone(),
            None if way.work() > SMALL_CLIP * 100.0 => return crate::editor::say(crate::editor::MAKING),
            None => cx.lay().edit(way.blocks(cx.states).finish("")),
        };
        let lay = Some(cx.lay());
        if commit(cx, "Path", edit, self.o.keep, self.o.extend, lay) {
            if keep { self.points.kept(cx.history.runs) } else { self.points.placed(cx.history.runs) }
        }
    }
}
impl Tool for Path {
    fn id(&self) -> &'static str {
        "path"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Builds a road, wall, pipe or cable along points you set, straight or curved.", verb: "Set a point", hands: &[("use", "Click to add a point, drag one to move it")] }
    }
    fn name(&self) -> &'static str {
        "Path"
    }
    fn settings(&self) -> Value {
        Keeper::save(&mut self.o.clone())
    }
    fn set_settings(&mut self, v: &Value) {
        Keeper::load(&mut self.o, v);
    }
    fn each_frame(&mut self, cx: &mut Cx<'_>) {
        self.points.settle(cx.history);
    }
    fn clicks(&self) -> bool {
        true
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        if key == Key::Enter && !self.points.all.is_empty() {
            if !self.points.enough() {
                self.place(cx, false);
            }
            return true;
        }
        self.points.pressed(key, m, cx)
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let o = &mut self.o;
        o.curve.combo(ui, "Curve");
        if o.curve == Curve::Catenary {
            slider(ui, &mut o.slack, 0.0..=1.0, "Hangs down");
            form::check(ui, &mut o.inverted, "Arch upwards");
        }
        form::check(ui, &mut o.looped, "Close the ring");
        if o.curve != Curve::Bresenham {
            o.profile.combo(ui, "Cross-section");
            if o.profile == Profile::Clipboard {
                if cx.clipboard.is_none() {
                    form::note(ui, "The clipboard is empty. Select blocks and copy them first.");
                }
            } else {
                form::Number::new(&mut o.radius, 0.0..=t::RADIUS_MAX, "Radius").unit("blocks").show(ui);
                if o.profile == Profile::Flat {
                    slider(ui, &mut o.depth, -16..=16, "Depth").hint("How far it goes down below the line. Below 0 it grows upwards.");
                }
                form::check(ui, &mut o.fine, "Use stairs and slabs").hint("Makes slopes smoother, if the block has stairs and slabs.");
            }
        }
        let state = form::on(&[(o.keep, "Only empty space"), (o.extend, "To the ground")], "Standard");
        form::group_with(ui, "Placing", &state, false, |ui| {
            form::check(ui, &mut o.keep, "Keep existing blocks").hint("Leaves the blocks that are there and fills only air.");
            form::check(ui, &mut o.extend, "Extend to ground");
        });
        if let Some(i) = self.points.options(ui) {
            let mut more = self.points.all[i].more.clone();
            let before = more.clone();
            form::row(ui, "Own block", |ui| {
                let mut on = more.block.is_some();
                form::check(ui, &mut on, "");
                more.block = on.then(|| more.block.unwrap_or(*cx.active));
                if let Some(b) = &mut more.block {
                    slot(ui, cx, ("path block", i), b);
                }
            });
            form::row(ui, "Own radius", |ui| {
                let mut on = more.radius.is_some();
                form::check(ui, &mut on, "");
                more.radius = on.then(|| more.radius.unwrap_or(self.o.radius));
                if let Some(r) = &mut more.radius {
                    form::Number::new(r, 0.0..=256.0, "Radius").bare(ui, ui.scope_id().with("own radius"), 84.0);
                }
            });
            if self.o.profile == Profile::Flat {
                slider(ui, &mut more.roll, -180.0..=180.0, "Tilt");
            }
            if more != before {
                // Dragging a slider is one step.
                if !ui.input(|i| i.pointer.primary_down()) || ui.input(|i| i.pointer.primary_pressed()) {
                    self.points.change();
                }
                self.points.all[i].more = more;
            }
        }
        self.update(cx);
        if let Some(t) = &self.trouble {
            form::problem(ui, t);
        }
        ui.add_enabled_ui(!self.points.all.is_empty() && !cx.history.busy, |ui| {
            ui.add_space(theme::GAP);
            ui.horizontal_wrapped(|ui| {
                if form::primary(ui, true, "Place", "confirm").clicked() {
                    self.place(cx, false);
                }
                if ui.button("Place and keep").hint("Places it and keeps the points, to change them and place it again.").clicked() {
                    self.place(cx, true);
                }
            });
        });
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.points.pointer(&e);
        self.update(cx);
    }
    fn draw(&self, out: &mut Overlay) {
        if let Some(clip) = self.made.now().filter(|c| self.trouble.is_none() && !c.edit.sections.is_empty() && !self.points.all.is_empty()) {
            out.ghosts.push(Ghost::new(clip, [0; 3]));
        }
        let every = (self.line.len() / 2000 + 2).min(16);
        let shown: Vec<_> = self.line.iter().step_by(every).chain(self.line.last()).collect();
        out.lines.extend(shown.windows(2).map(|w| Line { from: w[0].at.to_array(), to: w[1].at.to_array(), rgba: [255, 255, 255, 170], width: 2.0 }));
        self.points.draw(out);
    }
}
