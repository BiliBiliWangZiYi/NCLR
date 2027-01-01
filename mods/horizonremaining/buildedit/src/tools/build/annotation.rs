//! Annotations: lines, marked areas, texts and pictures in the world that are no blocks. They are
//! kept for each world and stay visible in normal play.
use crate::editor::form::Hint;
use crate::editor::form;
use super::fetch::{self, State};
use super::letters::{FINE, Style, letters};
use crate::api::{Cx, Hit, Line, Overlay, Phase, Picture, Pixels, Pointer, Region, Tool};
use crate::editor::{camera, config, say, theme, widgets::slider};
use crate::gizmo::Gizmo;
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::note as t;
use crate::world::blocks::Reader;
use crate::world::mask::Selection;
use crate::world::states::is;
use crate::world::{Bounds, P};
use egui::{Key, Modifiers};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, OnceLock};

choices! {
    pub enum Mode {
        Draw = "Draw",
        Outline = "Outline",
        Text = "Text",
        Image = "Image",
        Erase = "Erase",
        Move = "Move",
    }
}
choices! {
    pub enum Way {
        Freehand = "Freehand",
        Lines = "Lines",
        Box = "Box",
    }
}
#[derive(Clone)]
struct Options {
    mode: Mode,
    way: Way,
    color: [i32; 3],
    width: f32,
    fluids: bool,
    text: String,
    size: f32,
    shadow: bool,
    billboard: bool,
    url: String,
    wide: f32,
    opacity: f32,
}
impl Default for Options {
    fn default() -> Self {
        Self { mode: Mode::Draw, way: Way::Freehand, color: [255, 70, 70], width: 4.0, fluids: false, text: String::new(), size: 1.0, shadow: true, billboard: false, url: String::new(), wide: 8.0, opacity: 1.0 }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("mode", &mut self.mode);
        k.field("outline", &mut self.way);
        k.field("color", &mut self.color);
        k.field("width", &mut self.width);
        k.field("raycast_fluids", &mut self.fluids);
        k.field("text", &mut self.text);
        k.field("size", &mut self.size);
        k.field("shadow", &mut self.shadow);
        k.field("billboard", &mut self.billboard);
        k.field("url", &mut self.url);
        k.field("image_width", &mut self.wide);
        k.field("opacity", &mut self.opacity);
    }
}
#[derive(Clone, Serialize, Deserialize)]
enum What {
    Line { width: f32 },
    /// Marked blocks as rows along x: x, y, z, how many. The points are the line round them.
    Area { rows: Vec<[i32; 4]> },
    Text { text: String, size: f32, shadow: bool },
    Image { source: String, width: f32, opacity: f32 },
}
#[derive(Clone, Serialize, Deserialize)]
struct Note {
    dimension: String,
    what: What,
    color: [u8; 3],
    /// The line's points; a text or picture has one, the middle of its lower side.
    points: Vec<DVec3>,
    /// The ways along its lower side and up, for what has a front; None turns to the camera.
    #[serde(default)]
    stands: Option<[DVec3; 2]>,
    #[serde(skip)]
    region: OnceLock<Region>,
    #[serde(skip)]
    pixels: OnceLock<Arc<Pixels>>,
}
/// Where it is held to be moved.
fn node(n: &Note) -> DVec3 {
    match n.what {
        What::Line { .. } => n.points.first().copied().unwrap_or_default(),
        What::Area { .. } => n.points.iter().sum::<DVec3>() / n.points.len().max(1) as f64,
        _ => n.points[0],
    }
}
fn quads(rows: &[[i32; 4]], color: [u8; 3]) -> Region {
    let mut s = Selection::default();
    for [x, y, z, n] in rows {
        s.join(Selection::of_box(Bounds { min: [*x, *y, *z], max: [x + n - 1, *y, *z] }), crate::world::mask::Join::Add);
    }
    Region::of(&s, [color[0], color[1], color[2], 70])
}
/// Letters as a picture, smooth at the edges, with a shadow behind them.
fn written(text: &str, color: [u8; 3], shadow: bool) -> Option<Pixels> {
    const HIGH: usize = 48;
    let l = letters(Some((epaint_default_fonts::UBUNTU_LIGHT, 0)), text, &Style { size: HIGH as f32, ..Default::default() }).ok()?;
    let part = 3;
    let [w, h] = l.size().map(|v| (v * FINE as f64) as usize / part);
    let off = if shadow { HIGH / 12 * FINE / part } else { 0 };
    let (wide, high) = (w + off + 2, h + off + 2);
    if w * h == 0 || wide * high > t::PIXELS {
        return None;
    }
    // Strokes get a little wider than the font has them: it is a light one.
    let bold = 2i32;
    let cover = |x: i32, y: i32| {
        let one = |x: i32, y: i32| l.at((f64::from(x) + 0.5) / FINE as f64, (f64::from(y) + 0.5) / FINE as f64) > 0;
        let near = |x: i32, y: i32| (-bold..=bold).any(|d| one(x + d, y) || one(x, y + d));
        (0..9).filter(|i| near(x * part as i32 + i % 3, y * part as i32 + i / 3)).count() as f32 / 9.0
    };
    let mut rgba = vec![0; wide * high * 4];
    for y in 0..high {
        for x in 0..wide {
            // Row 0 of the picture is on top, of the letters below.
            let up = (high - 1 - y) as i32 - 1;
            let front = cover(x as i32 - 1, up - off as i32);
            let back = if shadow { cover(x as i32 - 1 - off as i32, up) * 0.8 } else { 0.0 };
            let alpha = front + back * (1.0 - front);
            let at = (y * wide + x) * 4;
            for c in 0..3 {
                rgba[at + c] = if alpha > 0.0 { (f32::from(color[c]) * (front + back * (1.0 - front) * 0.2) / alpha) as u8 } else { 0 };
            }
            rgba[at + 3] = (alpha * 255.0) as u8;
        }
    }
    Some(Pixels::new([wide as u32, high as u32], rgba))
}
impl Note {
    /// Its picture's size in blocks.
    fn size(&self) -> Option<[f64; 2]> {
        let [w, h] = self.pixels.get()?.size().map(f64::from);
        match &self.what {
            What::Text { size, .. } => Some([w, h].map(|v| v / 96.0 * f64::from(*size))),
            What::Image { width, .. } => Some([f64::from(*width), f64::from(*width) * h / w]),
            _ => None,
        }
    }
    /// Makes what is drawn, once.
    fn ready(&self) {
        match &self.what {
            What::Area { rows } => _ = self.region.get_or_init(|| quads(rows, self.color)),
            What::Text { text, shadow, .. } if self.pixels.get().is_none() => {
                if let Some(p) = written(text, self.color, *shadow) {
                    let _ = self.pixels.set(Arc::new(p));
                }
            }
            What::Image { source, .. } if self.pixels.get().is_none() => {
                if let State::Ready(p) = fetch::picture(source) {
                    let _ = self.pixels.set(p);
                }
            }
            _ => {}
        }
    }
    fn stand(&self) -> Option<[DVec3; 2]> {
        self.stands.or_else(|| {
            let looks = camera::view()?.1;
            let right = looks.cross(DVec3::Y).try_normalize()?;
            Some([right, right.cross(looks)])
        })
    }
    /// The corners of what it is seen as.
    fn corners(&self) -> Vec<DVec3> {
        match (self.size(), self.stand()) {
            (Some([w, h]), Some([right, up])) => [(-0.5, 0.0), (0.5, 0.0), (0.5, 1.0), (-0.5, 1.0)].map(|(x, y)| self.points[0] + right * x * w + up * y * h).to_vec(),
            _ => self.points.clone(),
        }
    }
    fn draw(&self, out: &mut Overlay) {
        let color = [self.color[0], self.color[1], self.color[2], 255];
        let mut chain = |width: f32| out.lines.extend(self.points.windows(2).map(|w| Line { from: w[0].to_array(), to: w[1].to_array(), rgba: color, width }));
        match &self.what {
            What::Line { width } => chain(*width),
            What::Area { .. } => {
                chain(3.0);
                out.regions.extend(self.region.get().cloned());
            }
            What::Text { .. } | What::Image { .. } => {
                let (Some(pixels), Some([w, h]), Some([right, up])) = (self.pixels.get().cloned(), self.size(), self.stand()) else {
                    // Still to come, or failed.
                    let at = self.points[0];
                    return out.cuboid((at - 0.2).to_array(), (at + 0.2).to_array(), color, 2.0);
                };
                let opacity = if let What::Image { opacity, .. } = &self.what { *opacity } else { 1.0 };
                out.pictures.push(Picture { pixels, at: (self.points[0] - right * w / 2.0).to_array(), right: (right * w).to_array(), up: (up * h).to_array(), opacity });
            }
        }
    }
}
/// What the mouse is doing.
enum Doing {
    Drawing(Vec<DVec3>),
    /// The two blocks of a box.
    Boxing(P, P),
    /// Two places on the screen, from 0 to 1.
    Erasing([f32; 2], [f32; 2]),
}
#[derive(Default)]
pub struct Annotation {
    o: Options,
    notes: Vec<Note>,
    world: String,
    dimension: String,
    doing: Option<Doing>,
    /// Corners of an area made of lines, until "Finish".
    corners: Vec<DVec3>,
    selected: Option<usize>,
    gizmo: Gizmo,
    /// Asked whether really all shall go.
    sure: bool,
}
impl Annotation {
    fn file(&self) -> std::path::PathBuf {
        let (dir, world) = (config::dir().join("annotations"), self.world.replace('/', "_"));
        // Files from before names were told apart stay in use.
        let old = dir.join(config::plain_name(&world) + ".json");
        if old.exists() { old } else { dir.join(config::file_name(&world) + ".json") }
    }
    fn save(&self) {
        let r = if self.notes.is_empty() {
            std::fs::remove_file(self.file()).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(|e| e.to_string())
        } else {
            serde_json::to_vec(&self.notes).map_err(|e| e.to_string()).and_then(|b| config::write(&self.file(), &b))
        };
        if let Err(e) = r {
            say(format!("The annotations are not saved: {e}"));
        }
    }
    fn here(&self, n: &Note) -> bool {
        n.dimension == self.dimension
    }
    fn add(&mut self, what: What, points: Vec<DVec3>, stands: Option<[DVec3; 2]>) {
        let color = self.o.color.map(|v| v.clamp(0, 255) as u8);
        let n = Note { dimension: self.dimension.clone(), what, color, points, stands, region: OnceLock::new(), pixels: OnceLock::new() };
        n.ready();
        if matches!(n.what, What::Text { .. }) && n.pixels.get().is_none() {
            return say("This text cannot be drawn");
        }
        self.notes.push(n);
        self.save();
    }
    /// The hit, or the fluid before it.
    fn target(&self, e: &Pointer, cx: &Cx<'_>) -> Option<Hit> {
        let (from, dir) = (DVec3::from_array(e.ray.from), DVec3::from_array(e.ray.dir));
        let far = e.hit.map_or(t::REACH, |h| (DVec3::from_array(h.point) - from).length().min(t::REACH));
        if self.o.fluids {
            let mut last = from.floor();
            let first = cx.states.is(cx.game.state(last.as_ivec3().to_array()), is::FLUID);
            for i in 1..(far * 10.0) as i32 {
                let p = from + dir * f64::from(i) * 0.1;
                let b = p.floor();
                if b != last {
                    if !first && cx.states.is(cx.game.state(b.as_ivec3().to_array()), is::FLUID) {
                        let face = (last - b).as_ivec3().to_array();
                        return Some(Hit { pos: b.as_ivec3().to_array(), face: if face.iter().map(|v| v.abs()).sum::<i32>() == 1 { face } else { [0, 1, 0] }, point: p.to_array() });
                    }
                    last = b;
                }
            }
        }
        e.hit
    }
    /// Marks the blocks inside a line round them: those of the columns it encloses, seen along the
    /// axis it is flattest in, from its lowest to its highest place there.
    fn area(&mut self, round: Vec<DVec3>, cx: &Cx<'_>) {
        if round.len() < 3 {
            return;
        }
        let (min, max) = round.iter().fold((round[0], round[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let size = max - min;
        let axis = if size.y <= size.x.max(size.z) * 0.6 || size.y <= size.x.min(size.z) { 1 } else if size.x < size.z { 0 } else { 2 };
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let inside = |a: f64, b: f64| {
            let mut odd = false;
            for (p, q) in round.iter().zip(round.iter().cycle().skip(1)) {
                if (p[v] > b) != (q[v] > b) && a < p[u] + (b - p[v]) / (q[v] - p[v]) * (q[u] - p[u]) {
                    odd = !odd;
                }
            }
            odd
        };
        // The line lies on the blocks, not in them.
        let mut b = Bounds { min: min.floor().as_ivec3().to_array(), max: max.floor().as_ivec3().to_array() };
        b.min[axis] -= 1;
        self.mark(b, |p| inside(f64::from(p[u]) + 0.5, f64::from(p[v]) + 0.5), cx, round.iter().copied().chain([round[0]]).collect());
    }
    fn mark(&mut self, b: Bounds, belongs: impl Fn(P) -> bool, cx: &Cx<'_>, round: Vec<DVec3>) {
        if b.volume() > t::AREA {
            return say("The area is too large");
        }
        let blocks = cx.game.snapshot(b);
        let mut reader = Reader::new(&*blocks);
        let mut rows: Vec<[i32; 4]> = Vec::new();
        for y in b.min[1]..=b.max[1] {
            for z in b.min[2]..=b.max[2] {
                for x in b.min[0]..=b.max[0] {
                    if !belongs([x, y, z]) || cx.states.is(reader.get([x, y, z]), is::AIR) {
                        continue;
                    }
                    match rows.last_mut() {
                        Some(r) if r[1] == y && r[2] == z && r[0] + r[3] == x => r[3] += 1,
                        _ => rows.push([x, y, z, 1]),
                    }
                }
            }
        }
        if rows.is_empty() {
            return say("Only air there");
        }
        self.add(What::Area { rows }, round, None);
    }
    /// The place on the screen a ray goes through.
    fn screen(e: &Pointer) -> Option<[f32; 2]> {
        camera::on_screen(std::array::from_fn(|i| e.ray.from[i] + e.ray.dir[i]))
    }
    fn erase(&mut self, a: [f32; 2], b: [f32; 2]) {
        let (lo, hi) = ([a[0].min(b[0]) - 0.002, a[1].min(b[1]) - 0.002], [a[0].max(b[0]) + 0.002, a[1].max(b[1]) + 0.002]);
        let within = |p: DVec3| camera::on_screen(p.to_array()).is_some_and(|p| (0..2).all(|i| (lo[i]..=hi[i]).contains(&p[i])));
        let here = self.dimension.clone();
        let before = self.notes.len();
        self.notes.retain(|n| {
            let c = n.corners();
            // Along the lines too, not only at their ends.
            let hit = c.iter().any(|p| within(*p)) || within(node(n)) || c.windows(2).any(|w| (1..16).any(|i| within(w[0].lerp(w[1], f64::from(i) / 16.0))));
            n.dimension != here || !hit
        });
        if self.notes.len() != before {
            self.selected = None;
            self.save();
        }
    }
    /// All notes of this dimension: a click takes one in hand, the buttons go to it and remove it.
    fn list(&mut self, ui: &mut egui::Ui) {
        let (mut chosen, mut gone, mut changed) = (None, None, false);
        let here: Vec<usize> = (0..self.notes.len()).filter(|i| self.here(&self.notes[*i])).collect();
        form::group_with(ui, "All notes", &here.len().to_string(), true, |ui| {
            for i in here {
                let n = &self.notes[i];
                let name = match &n.what {
                    What::Line { .. } => "Line".to_owned(),
                    What::Area { .. } => "Marked area".into(),
                    What::Text { text, .. } => text.lines().next().unwrap_or_default().to_owned(),
                    What::Image { source, .. } => source.rsplit(['/', '\\']).next().unwrap_or_default().to_owned(),
                };
                ui.horizontal(|ui| {
                    let wide = (form::room(ui) - 2.0 * theme::ROW - 12.0).max(24.0);
                    let on = self.selected == Some(i);
                    let name = egui::RichText::new(name).color(if on { theme::now().on_accent } else { theme::now().text });
                    let b = egui::Button::selectable(on, name).truncate().min_size(egui::vec2(wide, theme::ROW));
                    if ui.add_sized([wide, theme::ROW], b).hint("Takes this note in hand, to move or change it").clicked() {
                        chosen = Some(i);
                    }
                    if form::small(ui, "pin", "Go to", "Turns the camera to this note").clicked() {
                        crate::editor::wish(crate::editor::Wish::LookAt(node(n).to_array()));
                    }
                    if form::small(ui, "close", "Remove", "Takes this note away. It cannot be undone").clicked() {
                        gone = Some(i);
                    }
                });
            }
        });
        if let Some(n) = self.selected.and_then(|i| self.notes.get_mut(i)) && let What::Text { text, .. } = &mut n.what {
            ui.label("Text");
            if ui.add(egui::TextEdit::multiline(text).id_salt("note chosen").desired_rows(2).desired_width(f32::INFINITY)).changed() {
                // The picture of the letters is made anew.
                n.pixels = OnceLock::new();
                changed = true;
            }
        }
        if chosen.is_some() {
            self.select(chosen);
        }
        if let Some(i) = gone {
            self.notes.remove(i);
            self.select(None);
            changed = true;
        }
        if changed {
            self.save();
        }
    }
    fn select(&mut self, i: Option<usize>) {
        self.selected = i;
        if let Some(n) = i.and_then(|i| self.notes.get(i)) {
            self.gizmo = Gizmo::full(node(n).to_array(), false, false);
        }
    }
    fn shift(&mut self, e: &Pointer) {
        let held = self.gizmo.held();
        if let Some(i) = self.selected.filter(|i| *i < self.notes.len()) {
            let before = DVec3::from_array(self.gizmo.at);
            let took = self.gizmo.pointer(e);
            let by = DVec3::from_array(self.gizmo.at) - before;
            if by != DVec3::ZERO {
                let n = &mut self.notes[i];
                n.points.iter_mut().for_each(|p| *p += by);
                if let What::Area { rows } = &mut n.what {
                    let by = by.round().as_ivec3();
                    rows.iter_mut().for_each(|r| (r[0], r[1], r[2]) = (r[0] + by.x, r[1] + by.y, r[2] + by.z));
                    // Its faces are the same, elsewhere.
                    if let Some(r) = n.region.get_mut() {
                        r.at = [r.at[0] + by.x, r.at[1] + by.y, r.at[2] + by.z];
                    }
                }
            }
            if held && !self.gizmo.held() {
                self.save();
            }
            if took {
                return;
            }
        }
        if e.phase == Phase::Press {
            let near: Vec<usize> = (0..self.notes.len()).filter(|i| self.here(&self.notes[*i])).collect();
            let found = super::points::seen(e, near.iter().map(|i| node(&self.notes[*i])));
            self.select(found.map(|k| near[k]));
        }
    }
    /// How a picture stands on the side that was hit: upright on walls, flat on the ground with
    /// its top away from the camera.
    fn stands(&self, h: &Hit, cx: &Cx<'_>) -> Option<[DVec3; 2]> {
        if self.o.billboard {
            return None;
        }
        let face = DVec3::from_array(h.face.map(f64::from));
        let up = if h.face[1] == 0 {
            DVec3::Y
        } else {
            let yaw = f64::from(cx.camera.yaw).to_radians();
            if yaw.sin().abs() > yaw.cos().abs() { DVec3::X * -yaw.sin().signum() } else { DVec3::Z * yaw.cos().signum() }
        };
        Some([up.cross(face), up])
    }
    fn finish(&mut self, cx: &Cx<'_>) {
        let round = std::mem::take(&mut self.corners);
        self.area(round, cx);
    }
}
impl Tool for Annotation {
    fn id(&self) -> &'static str {
        "annotation"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Draws lines, notes and pictures that are not blocks. Use them to plan a build or leave remarks.", verb: match self.o.mode { Mode::Draw | Mode::Outline => "Draw", Mode::Text | Mode::Image => "Place", Mode::Erase => "Erase", Mode::Move => "Move" }, hands: &[("use", "Draw or place")] }
    }
    fn name(&self) -> &'static str {
        "Annotation"
    }
    fn settings(&self) -> Value {
        Keeper::save(&mut self.o.clone())
    }
    fn set_settings(&mut self, v: &Value) {
        Keeper::load(&mut self.o, v);
    }
    fn every_move(&self) -> bool {
        self.o.mode == Mode::Draw || self.o.mode == Mode::Outline && self.o.way == Way::Freehand
    }
    fn came(&mut self, world: &str, dimension: &str) {
        (self.dimension, self.doing) = (dimension.into(), None);
        self.corners.clear();
        self.select(None);
        if self.world != world {
            self.world = world.into();
            self.notes = match std::fs::read(self.file()) {
                Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                    // Not to be written over by the next one drawn.
                    let _ = std::fs::rename(self.file(), self.file().with_extension("broken"));
                    log::warn!("the annotations of this world cannot be read: {e}");
                    Vec::new()
                }),
                Err(_) => Vec::new(),
            };
            self.notes.retain(|n| !n.points.is_empty());
        }
    }
    fn pressed(&mut self, key: Key, _: Modifiers, cx: &mut Cx<'_>) -> bool {
        match key {
            Key::Enter if self.corners.len() > 2 => self.finish(cx),
            Key::Enter if !self.corners.is_empty() => self.corners.clear(),
            Key::Delete | Key::Backspace if !self.corners.is_empty() => _ = self.corners.pop(),
            Key::Delete | Key::Backspace if self.o.mode == Mode::Move => {
                let Some(i) = self.selected.take().filter(|i| *i < self.notes.len()) else { return false };
                self.notes.remove(i);
                self.save();
            }
            _ => return false,
        }
        true
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let before = self.o.mode;
        self.o.mode.pick(ui, "Mode");
        if self.o.mode != before {
            self.corners.clear();
            self.select(None);
            self.sure = false;
        }
        let o = &mut self.o;
        if !matches!(o.mode, Mode::Erase | Mode::Move | Mode::Image) {
            form::row(ui, "Colour", |ui| {
                let mut c = o.color.map(|v| v.clamp(0, 255) as u8);
                ui.color_edit_button_srgb(&mut c);
                o.color = c.map(i32::from);
            });
        }
        match o.mode {
            Mode::Draw => _ = slider(ui, &mut o.width, 1.0..=20.0, "Width"),
            Mode::Outline => {
                if o.way.pick(ui, "Line") {
                    self.corners.clear();
                }
                if self.o.way == Way::Lines {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(self.corners.len() > 2, egui::Button::new("Finish")).clicked() {
                            self.finish(cx);
                        }
                        form::note(ui, format!("{} corners", self.corners.len()));
                    });
                }
            }
            Mode::Text => {
                ui.add(egui::TextEdit::multiline(&mut o.text).id_salt("note new").hint_text("Write the note here").desired_rows(2).desired_width(f32::INFINITY));
                slider(ui, &mut o.size, 0.1..=16.0, "Size").hint("How high a capital letter is, in blocks.");
                o.size = o.size.max(0.05);
                form::check(ui, &mut o.shadow, "Shadow");
                form::check(ui, &mut o.billboard, "Always face me").hint("Turns with the camera, so that it can be read from everywhere.");
            }
            Mode::Image => {
                crate::files::pick::field(ui, &mut o.url, "Web address or file", &crate::files::pick::PICTURES);
                slider(ui, &mut o.wide, 0.5..=64.0, "Width");
                o.wide = o.wide.max(0.05);
                form::Number::new(&mut o.opacity, 0.0..=1.0, "Opacity").hold().show(ui);
                form::check(ui, &mut o.billboard, "Always face me").hint("Turns with the camera, so that it can be read from everywhere.");
            }
            Mode::Erase => {
                form::note(ui, "Drag a rectangle over what shall go");
                ui.horizontal(|ui| {
                    if !self.sure {
                        self.sure = ui.add_enabled(!self.notes.is_empty(), egui::Button::new("Remove all...")).hint("In this world; it cannot be undone").clicked();
                        return;
                    }
                    ui.label(format!("Remove {}? No undo.", self.notes.len()));
                    if ui.button("Remove").clicked() {
                        self.notes.clear();
                        self.save();
                        self.sure = false;
                    }
                    if ui.button("Keep").clicked() {
                        self.sure = false;
                    }
                });
            }
            Mode::Move => {
                form::note(ui, "Click a node, then use the gizmo; Delete removes it");
                self.list(ui);
            }
        }
        if !matches!(self.o.mode, Mode::Erase | Mode::Move) {
            form::check(ui, &mut self.o.fluids, "Stop at water").hint("Draws on the surface of water and lava, not on the ground below.");
        }
        // Pictures on their way: questions and failures of those here.
        let sources: Vec<String> = self.notes.iter().filter(|n| self.here(n) && n.pixels.get().is_none()).filter_map(|n| if let What::Image { source, .. } = &n.what { Some(source.clone()) } else { None }).collect();
        for s in sources.iter().take(3) {
            match fetch::picture(s) {
                State::Loading => _ = form::note(ui, "Loading a picture"),
                State::Ready(_) => {}
                State::Failed(e) => {
                    form::problem(ui, format!("{s}: {e}"));
                    if ui.button("Try again").clicked() {
                        fetch::forget(|f| matches!(f, State::Failed(_)));
                    }
                }
                State::Asks(host) => {
                    ui.separator();
                    ui.label(format!("Load a picture from {host}? The server sees your address."));
                    ui.horizontal(|ui| {
                        if ui.button("Once").clicked() {
                            fetch::allow(&host, true);
                        }
                        if ui.button("Always").clicked() {
                            fetch::allow(&host, false);
                        }
                        if ui.button("Remove").clicked() {
                            self.notes.retain(|n| !matches!(&n.what, What::Image { source, .. } if source == s));
                            self.save();
                        }
                    });
                }
            }
        }
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        if self.o.mode == Mode::Move {
            return self.shift(&e);
        }
        if e.phase == Phase::Cancel {
            self.doing = None;
            return;
        }
        if self.o.mode == Mode::Erase {
            let Some(at) = Self::screen(&e) else { return };
            match (e.phase, &mut self.doing) {
                (Phase::Press, _) => self.doing = Some(Doing::Erasing(at, at)),
                (Phase::Drag, Some(Doing::Erasing(_, b))) => *b = at,
                (Phase::Release, Some(Doing::Erasing(a, _))) => {
                    let a = *a;
                    self.doing = None;
                    self.erase(a, at);
                }
                _ => {}
            }
            return;
        }
        let hit = if e.phase == Phase::Hover { None } else { self.target(&e, cx) };
        // A little off the blocks, so that it is not half in them.
        let spot = hit.map(|h| DVec3::from_array(h.point) + DVec3::from_array(h.face.map(f64::from)) * 0.04);
        match (e.phase, self.o.mode) {
            (Phase::Press, Mode::Draw) => self.doing = spot.map(|p| Doing::Drawing(vec![p])),
            (Phase::Press, Mode::Outline) => match self.o.way {
                Way::Freehand => self.doing = spot.map(|p| Doing::Drawing(vec![p])),
                Way::Lines => self.corners.extend(spot),
                Way::Box => self.doing = hit.map(|h| Doing::Boxing(h.pos, h.pos)),
            },
            (Phase::Drag, _) => match &mut self.doing {
                Some(Doing::Drawing(l)) => {
                    if let Some(p) = spot.filter(|p| l.last().is_none_or(|q| (*p - *q).length() > t::SPACING))
                        && l.len() < t::POINTS
                    {
                        l.push(p);
                    }
                }
                Some(Doing::Boxing(_, b)) => *b = hit.map_or(*b, |h| h.pos),
                _ => {}
            },
            (Phase::Release, mode) => match self.doing.take() {
                Some(Doing::Drawing(l)) if mode == Mode::Draw => {
                    if l.len() > 1 {
                        self.add(What::Line { width: self.o.width.clamp(1.0, 1024.0) }, l, None);
                    }
                }
                Some(Doing::Drawing(l)) => self.area(l, cx),
                Some(Doing::Boxing(a, b)) => {
                    let b = Bounds::of(a, b);
                    let (lo, hi) = (DVec3::from_array(b.min.map(f64::from)) - 0.02, DVec3::from_array(b.max.map(|v| f64::from(v) + 1.0)) + 0.02);
                    // Once round every edge.
                    let c = |i: usize| DVec3::new(if i & 1 > 0 { hi.x } else { lo.x }, if i & 2 > 0 { hi.y } else { lo.y }, if i & 4 > 0 { hi.z } else { lo.z });
                    self.mark(b, |_| true, cx, [0, 1, 5, 4, 0, 2, 3, 1, 3, 7, 5, 7, 6, 4, 6, 2].map(c).to_vec());
                }
                _ => {}
            },
            (Phase::Press, Mode::Text) => {
                if self.o.text.trim().is_empty() {
                    crate::editor::say("Write the note in the tool options first");
                }
                if let (Some(h), Some(at), false) = (hit, spot, self.o.text.trim().is_empty()) {
                    let stands = self.stands(&h, cx);
                    self.add(What::Text { text: self.o.text.clone(), size: self.o.size, shadow: self.o.shadow }, vec![at], stands);
                }
            }
            (Phase::Press, Mode::Image) => {
                let source = self.o.url.trim().to_owned();
                if source.is_empty() {
                    return say("Type the picture's address first");
                }
                if let (Some(h), Some(at)) = (hit, spot) {
                    let stands = self.stands(&h, cx);
                    self.add(What::Image { source, width: self.o.wide, opacity: self.o.opacity }, vec![at], stands);
                }
            }
            _ => {}
        }
    }
    fn draw(&self, out: &mut Overlay) {
        self.leaves(out);
        let color = [self.o.color[0] as u8, self.o.color[1] as u8, self.o.color[2] as u8, 255];
        let mut chain = |l: &[DVec3], width: f32| out.lines.extend(l.windows(2).map(|w| Line { from: w[0].to_array(), to: w[1].to_array(), rgba: color, width }));
        chain(&self.corners, 3.0);
        match &self.doing {
            Some(Doing::Drawing(l)) => chain(l, if self.o.mode == Mode::Draw { self.o.width } else { 3.0 }),
            Some(Doing::Boxing(a, b)) => {
                let b = Bounds::of(*a, *b);
                out.cuboid(b.min.map(f64::from), b.max.map(|v| f64::from(v) + 1.0), color, 3.0);
            }
            Some(Doing::Erasing(a, b)) => {
                // On a pane right before the camera.
                let c = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]], [a[0], a[1]]].map(camera::mouse_ray);
                for w in c.windows(2) {
                    if let [Some(p), Some(q)] = w {
                        let at = |r: &crate::api::Ray| std::array::from_fn(|i| r.from[i] + r.dir[i]);
                        out.lines.push(Line { from: at(p), to: at(q), rgba: [255, 60, 60, 255], width: -3.0 });
                    }
                }
            }
            None => {}
        }
        for p in &self.corners {
            out.cuboid((*p - 0.12).to_array(), (*p + 0.12).to_array(), color, -3.0);
        }
        if self.o.mode == Mode::Move {
            for (i, n) in self.notes.iter().enumerate().filter(|(_, n)| self.here(n)) {
                let (at, on) = (node(n), self.selected == Some(i));
                out.node(at, on);
            }
            if self.selected.is_some() {
                self.gizmo.draw(out);
            }
        }
    }
    fn leaves(&self, out: &mut Overlay) {
        for n in self.notes.iter().filter(|n| self.here(n)) {
            n.ready();
            n.draw(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn note(what: What, stands: Option<[DVec3; 2]>) -> Note {
        Note { dimension: "minecraft:overworld".into(), what, color: [1, 2, 3], points: vec![DVec3::new(1.0, 2.5, 3.0), DVec3::Y], stands, region: OnceLock::new(), pixels: OnceLock::new() }
    }
    #[test]
    fn the_file_brings_every_kind_back() {
        let all = vec![
            note(What::Line { width: 4.0 }, None),
            note(What::Area { rows: vec![[1, 2, 3, 4]] }, None),
            note(What::Text { text: "a\nb".into(), size: 2.0, shadow: true }, Some([DVec3::X, DVec3::Y])),
            note(What::Image { source: "a.png".into(), width: 3.0, opacity: 0.5 }, None),
        ];
        let text = serde_json::to_string(&all).unwrap();
        let back: Vec<Note> = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), text);
        assert_eq!(back.len(), 4);
    }
    #[test]
    fn letters_become_a_picture() {
        let p = written("Ab", [200, 100, 0], true).unwrap();
        let [w, h] = p.size();
        assert!(w > 60 && h > 90 && h < 130, "{w} {h}");
        let full = p.levels[0].1.as_chunks::<4>().0.iter().filter(|c| c[3] > 250 && c[0] > 190).count();
        assert!(full > 200, "{full}");
        assert_eq!(p.levels.last().unwrap().0, [1, 1]);
        assert!(written(" ", [0; 3], false).is_none());
    }
}
