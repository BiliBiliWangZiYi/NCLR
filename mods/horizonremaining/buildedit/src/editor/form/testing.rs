//! A mouse and a keyboard for the tests of controls.
use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui, pos2, vec2};

pub fn context() -> Context {
    let ctx = Context::default();
    ctx.set_fonts(crate::editor::theme::fonts());
    crate::editor::theme::apply(&ctx, &crate::editor::config::Look::dark());
    ctx
}
pub fn raw() -> RawInput {
    RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))), focused: true, ..Default::default() }
}
pub fn elsewhere(ui: &mut Ui) {
    ui.label("nothing");
}
pub struct Hand {
    pub ctx: Context,
    pub modifiers: Modifiers,
    events: Vec<Event>,
    shapes: Vec<egui::epaint::ClippedShape>,
    time: f64,
}
impl Hand {
    pub fn new() -> Self {
        Self { ctx: context(), modifiers: Modifiers::NONE, events: Vec::new(), shapes: Vec::new(), time: 0.0 }
    }
    /// One frame of `add` in a column 240 wide from 10, 10.
    pub fn frame(&mut self, mut add: impl FnMut(&mut Ui)) {
        self.time += 0.016;
        let events = std::iter::once(Event::ModifiersChanged(self.modifiers)).chain(self.events.drain(..)).collect();
        let raw = RawInput { time: Some(self.time), events, ..raw() };
        let mut out = self.ctx.run_ui(raw, |ui| {
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("test").max_rect(Rect::from_min_size(pos2(10.0, 10.0), vec2(240.0, 600.0))).layout(egui::Layout::top_down(egui::Align::Min)));
            add(&mut ui);
        });
        out.textures_delta.clear();
        self.shapes = out.shapes;
    }
    /// All texts of the last frame.
    pub fn texts(&self) -> String {
        fn of(s: &egui::Shape, out: &mut String) {
            match s {
                egui::Shape::Text(t) => { out.push_str(t.galley.text()); out.push('\n') }
                egui::Shape::Vec(v) => v.iter().for_each(|s| of(s, out)),
                _ => {}
            }
        }
        let mut out = String::new();
        self.shapes.iter().for_each(|s| of(&s.shape, &mut out));
        out
    }
    /// Where the texts of the last frame stand.
    pub fn words(&self, out: &mut std::collections::HashMap<String, Pos2>) {
        fn of(s: &egui::Shape, out: &mut std::collections::HashMap<String, Pos2>) {
            match s {
                egui::Shape::Text(t) => _ = out.insert(t.galley.text().into(), t.visual_bounding_rect().center()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| of(s, out)),
                _ => {}
            }
        }
        out.clear();
        self.shapes.iter().for_each(|s| of(&s.shape, out));
    }
    /// A click with the right button.
    pub fn right(&mut self, x: f32, y: f32) {
        for pressed in [true, false] {
            self.to(x, y);
            self.events.push(Event::PointerButton { pos: pos2(x, y), button: PointerButton::Secondary, pressed, modifiers: self.modifiers });
        }
    }
    pub fn to(&mut self, x: f32, y: f32) {
        self.events.push(Event::PointerMoved(pos2(x, y)));
    }
    fn button(&mut self, x: f32, y: f32, pressed: bool) {
        self.to(x, y);
        self.events.push(Event::PointerButton { pos: pos2(x, y), button: PointerButton::Primary, pressed, modifiers: self.modifiers });
    }
    pub fn down(&mut self, x: f32, y: f32) {
        self.button(x, y, true);
    }
    pub fn up(&mut self, x: f32, y: f32) {
        self.button(x, y, false);
    }
    pub fn click<T>(&mut self, x: f32, y: f32, show: &mut impl FnMut(&mut Self) -> T) {
        self.to(x, y);
        show(self);
        self.down(x, y);
        show(self);
        self.up(x, y);
        show(self);
        show(self);
    }
    pub fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: self.modifiers });
        }
    }
    pub fn text(&mut self, text: &str) {
        self.events.push(Event::Text(text.into()));
    }
    pub fn wheel(&mut self, by: f32) {
        self.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, by), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: self.modifiers });
    }
    pub fn wait(&mut self, seconds: f64) {
        self.time += seconds;
    }
}
