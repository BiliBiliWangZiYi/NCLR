//! Shape: a ball, a box, a cone and many more. A click puts it over the world, the gizmo moves,
//! turns and stretches it, Enter places it.
use crate::editor::form::Hint;
use crate::editor::form;
use super::fine::Fine;
use super::solids::{Kind, Solid};
use super::{Later, question};
use crate::api::{Cx, Ghost, Lay, Overlay, Phase, Pointer, Tool};
use crate::editor::widgets::slider;
use crate::placement::{Form, Maker, Placement};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::{SMALL_CLIP, build as t};
use crate::world::clip::Clip;
use crate::world::states::States;
use serde_json::Value;
use std::sync::Arc;

choices! {
    pub enum Pivot {
        /// The shape stands on the block clicked.
        Base = "Base",
        Center = "Center" => "Middle",
    }
}
#[derive(Clone)]
struct Options {
    solid: Solid,
    pivot: Pivot,
    extend: bool,
    /// Degrees round x, y and z a new shape is turned by.
    angles: [f64; 3],
}
impl Options {
    fn turned(&self) -> Form {
        Form { angles: self.angles, ..Form::default() }
    }
}
impl Default for Options {
    fn default() -> Self {
        Self { solid: Solid::default(), pivot: Pivot::Center, extend: false, angles: [0.0; 3] }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        self.solid.keep(k);
        k.field("pivot", &mut self.pivot);
        k.field("extend_to_ground", &mut self.extend);
        let mut angles = self.angles.map(|a| a as f32);
        k.field("angles", &mut angles);
        self.angles = angles.map(f64::from);
    }
}
#[derive(Default)]
pub struct ShapeTool {
    o: Options,
    preview: Later<Clip>,
    /// Where the preview is shown.
    over: Option<[f64; 3]>,
    /// What the held shape was made from.
    made: u64,
}
const NAME: &str = "Shape";
impl ShapeTool {
    fn fine(&self, state: u32, states: &States) -> Option<Fine> {
        self.o.solid.halves.then(|| Fine::of(states, state)).flatten()
    }
    fn maker(&self, lay: Lay, states: &States) -> Maker {
        let solid = self.o.solid.clone();
        let fine = self.fine(lay.active(), states).map(Arc::new);
        Maker { size: solid.full().to_array().map(|v| v.ceil().max(1.0) as i32), work: solid.work(), lay: lay.clone(), make: Arc::new(move |m| lay.clip(solid.clip(m, lay.active(), fine.as_deref()))) }
    }
    /// The middle for a click on this block.
    fn middle(&self, e: &Pointer) -> Option<[f64; 3]> {
        let h = e.hit?;
        // Even sizes have their middle between blocks.
        let half = self.o.solid.full().to_array().map(|v| v.ceil() / 2.0);
        let mut at = h.pos.map(f64::from);
        if self.o.pivot == Pivot::Base {
            // It lies against the side that was hit.
            for i in 0..3 {
                at[i] += match h.face[i] {
                    1 => 1.0 + half[i],
                    -1 => -half[i],
                    _ => 0.5,
                };
            }
        } else {
            at = at.map(|v| v + 0.5);
        }
        Some(at)
    }
    fn held<'a>(cx: &'a mut Cx<'_>) -> Option<&'a mut Placement> {
        cx.placement.as_mut().filter(|p| p.is_made() && p.name == NAME)
    }
    /// The held shape follows the options.
    fn follow(&mut self, cx: &mut Cx<'_>) {
        let (now, maker, states) = (question(&(&self.o.solid, cx.lay())), self.maker(cx.lay(), cx.states), cx.states.clone());
        let (extend, foot) = (self.o.extend, self.o.pivot == Pivot::Base);
        if let Some(p) = Self::held(cx) {
            if self.made != now {
                self.made = now;
                p.remake(maker);
            }
            p.extend = extend;
            p.stand(foot);
            p.update(&states);
        }
    }
}
impl Tool for ShapeTool {
    fn id(&self) -> &'static str {
        "shape"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Places spheres, boxes, cones and other shapes. You can move, turn and scale one before you confirm it.", verb: "Place", hands: &[("use", "Click where it should stand")] }
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn settings(&self) -> Value {
        Keeper::save(&mut self.o.clone())
    }
    fn set_settings(&mut self, v: &Value) {
        Keeper::load(&mut self.o, v);
    }
    fn clicks(&self) -> bool {
        true
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        // The placement's own window can switch this too.
        if let Some(p) = Self::held(cx) {
            self.o.extend = p.extend;
        }
        let s = &mut self.o.solid;
        for (flat, title) in [(false, "Shape"), (true, "Flat shape")] {
            let some: Vec<_> = Kind::ALL.iter().filter(|k| k.flat() == flat).map(|k| (*k, k.shown(), k.what())).collect();
            form::gallery(ui, title, &mut s.kind, &some, |p, at, kind, ink| crate::editor::icons::draw(p, at, kind.picture(), "", ink));
        }
        if s.separate {
            for (i, name) in ["Size X", "Size Y", "Size Z"].into_iter().enumerate().filter(|(i, _)| *i != 1 || !s.kind.flat()) {
                slider(ui, &mut s.size[i], 1.0..=t::SIZE_MAX as f32, name);
            }
        } else {
            form::Number::new(&mut s.size[0], 1.0..=t::SIZE_MAX as f32, "Diameter").unit("blocks").show(ui);
        }
        match s.kind {
            Kind::Supersphere | Kind::Supercylinder | Kind::Superellipse => _ = slider(ui, &mut s.power, 0.5..=10.0, "Boxiness"),
            Kind::Tube | Kind::Torus => _ = form::Number::new(&mut s.ring, 0.05..=1.0, "Ring thickness").least(0.01).most(1.0).show(ui),
            Kind::Polygon => _ = slider(ui, &mut s.sides, 3..=12, "Sides"),
            Kind::Spiral => {
                slider(ui, &mut s.turns, 1.0..=10.0, "Turns");
                form::Number::new(&mut s.ring, 0.05..=1.0, "Line width").least(0.01).most(1.0).show(ui);
            }
            _ => {}
        }
        if s.kind.flat() {
            slider(ui, &mut s.thick, 1.0..=16.0, "Thickness");
        }
        form::check(ui, &mut s.hollow, "Hollow");
        if s.hollow {
            slider(ui, &mut s.wall, 1..=16, "Wall thickness");
        }
        form::check(ui, &mut s.halves, "Stairs and slabs").hint("Round and slanted sides get finer steps, with the stairs and slabs of the same block.");
        if s.halves && Fine::of(cx.states, cx.lay().active()).is_none() {
            form::note(ui, "This block has no stairs or slabs, so whole blocks are used. Try stone or planks.");
        }
        let state = form::on(&[(s.separate, "Own sizes"), (s.metaball && !s.kind.flat(), "Melted"), (s.cutoff < 1.0, "Cut off")], "Whole");
        form::group_with(ui, "Form", &state, false, |ui| {
            if form::check(ui, &mut s.separate, "Size per axis").changed() && s.separate {
                s.size = [s.size[0]; 3];
            }
            form::Number::new(&mut s.cutoff, 0.0..=1.0, "Part kept").percent().hold().show(ui).hint("How much of the form is placed, from the bottom up. Half a sphere makes a bowl.");
            if !s.kind.flat() {
                form::check(ui, &mut s.metaball, "Melt at the edges").hint("The edges flow into the blocks beside them, like a drop.");
                if s.metaball {
                    slider(ui, &mut s.melt, 0.5..=8.0, "Melting").hint("How softly the form flows into the blocks beside it.");
                }
            }
        });
        // One that is held may have been turned by its rings since.
        let mut angles = Self::held(cx).map_or(self.o.angles, |p| p.form.angles);
        let before = angles;
        form::group_with(ui, "Turn", if angles == [0.0; 3] { "Upright" } else { "Turned" }, true, |ui| {
            for (axis, name, what) in [(1, "Yaw", "Round the upright axis, like looking left and right."), (0, "Pitch", "Tips it forwards or back."), (2, "Roll", "Tips it to a side.")] {
                form::Number::new(&mut angles[axis], -180.0..=180.0, name).unit("\u{b0}").decimals(0).step(5.0).default(0.0).show(ui).hint(what);
            }
        });
        if angles != before {
            self.o.angles = angles;
            if let Some(p) = Self::held(cx) {
                p.form.angles = angles;
            }
        }
        let s = &mut self.o.solid;
        s.size = s.size.map(|v| v.max(1.0));
        if let Some(t) = s.too_large() {
            form::problem(ui, t);
        }
        let kept = crate::placement::OPTIONS.lock().unwrap_or_else(|e| e.into_inner()).keep_existing;
        let state = form::on(&[(self.o.pivot == Pivot::Base, "Stands on it"), (kept, "Only empty space"), (self.o.extend, "To the ground")], "Standard");
        form::group_with(ui, "Placing", &state, false, |ui| {
        self.o.pivot.pick(ui, "Place by its");
        form::pick(ui, "Arrows follow", &mut crate::placement::OPTIONS.lock().unwrap_or_else(|e| e.into_inner()).local, &[(true, "The form"), (false, "The world")]);
        form::check(ui, &mut self.o.extend, "Extend to ground");
        form::check(ui, &mut crate::placement::OPTIONS.lock().unwrap_or_else(|e| e.into_inner()).keep_existing, "Keep existing blocks").hint("Leaves the blocks that are there and fills only air.");
        });
        self.follow(cx);
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.follow(cx);
        let at = self.middle(&e);
        let trouble = self.o.solid.too_large();
        self.over = if e.phase == Phase::Hover && cx.placement.is_none() && trouble.is_none() { at } else { None };
        if self.over.is_some() {
            let (solid, lay, turn) = (self.o.solid.clone(), cx.lay(), self.o.turned().matrix());
            let fine = self.fine(lay.active(), cx.states);
            self.preview.ask(question(&(&solid, &lay, self.o.angles.map(f64::to_bits))), solid.work() < SMALL_CLIP, move || lay.clip(solid.clip(turn, lay.active(), fine.as_ref())));
        }
        if let (Phase::Press, Some(at)) = (e.phase, at) {
            if let Some(p) = Self::held(cx) {
                p.move_to(at);
            } else if let Some(why) = trouble {
                crate::editor::say(why);
            } else {
                self.made = question(&(&self.o.solid, cx.lay()));
                let mut p = Placement::made(NAME, self.maker(cx.lay(), cx.states), at);
                p.form = self.o.turned();
                p.extend = self.o.extend;
                p.stand(self.o.pivot == Pivot::Base);
                p.update(cx.states);
                *cx.placement = Some(p);
            }
        }
    }
    fn draw(&self, out: &mut Overlay) {
        if let (Some(at), Some(clip)) = (self.over, self.preview.now()) {
            let at = std::array::from_fn(|i| (at[i] - f64::from(clip.size[i]) / 2.0 + 0.25).floor() as i32);
            out.ghosts.push(Ghost { opacity: 0.5, tint: [70, 150, 255, 90], ..Ghost::new(clip, at) });
        }
    }
}
