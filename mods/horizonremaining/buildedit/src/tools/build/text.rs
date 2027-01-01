//! Text: letters of a font as blocks. A click holds them over the world as a placement.
use crate::editor::form::Hint;
use crate::editor::form;
use super::fine::{Fine, Smooth};
use super::fonts;
use super::letters::{Align, EDGE, Letters, Look, Style, letters};
use super::{Later, question};
use crate::api::{Cx, Ghost, Overlay, Phase, Pointer, Tool};
use crate::editor::widgets::slot_sized;
use crate::placement::{Maker, Placement};
use crate::tools::keep::{Chosen, Keep, Keeper, choices};
use crate::tuning::SMALL_CLIP;
use crate::world::clip::Clip;
use crate::world::edit::Builder;
use crate::world::states::States;
use glam::{DMat3, DVec3};
use serde_json::Value;
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

choices! {
    pub enum Facing {
        /// Toward the camera.
        Camera = "Camera" => "Towards me",
        South = "South",
        East = "East",
        North = "North",
        West = "West",
        Up = "Up",
        Down = "Down",
    }
}
impl Facing {
    fn turn(self, yaw: f64) -> DMat3 {
        match self {
            // Yaw 0 looks south: the text faces north then.
            Facing::Camera => DMat3::from_rotation_y(((180.0 - yaw) / 90.0).round() * FRAC_PI_2),
            Facing::South => DMat3::IDENTITY,
            Facing::East => DMat3::from_rotation_y(FRAC_PI_2),
            Facing::North => DMat3::from_rotation_y(PI),
            Facing::West => DMat3::from_rotation_y(-FRAC_PI_2),
            Facing::Up => DMat3::from_rotation_x(-FRAC_PI_2),
            Facing::Down => DMat3::from_rotation_x(FRAC_PI_2),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Options {
    text: String,
    font: String,
    size: f32,
    deep: i32,
    facing: Facing,
    full: bool,
    thicker: f32,
    look: Look,
    rim: f32,
    /// The outline's block.
    edge: Chosen,
    align: Align,
    gap: [f32; 2],
    slant: f32,
    arch: f32,
    /// One letter under the other.
    down: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            text: "Text".into(),
            font: fonts::BLOCKY.into(),
            size: 7.0,
            deep: 1,
            facing: Facing::Camera,
            full: true,
            thicker: 0.0,
            look: Look::Filled,
            rim: 1.0,
            edge: Chosen::named("minecraft:black_concrete"),
            align: Align::Left,
            gap: [0.0; 2],
            slant: 0.0,
            arch: 0.0,
            down: false,
        }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("text", &mut self.text);
        k.field("font", &mut self.font);
        k.field("size", &mut self.size);
        k.field("depth", &mut self.deep);
        k.field("direction", &mut self.facing);
        k.field("full_blocks", &mut self.full);
        k.field("thicker", &mut self.thicker);
        k.field("look", &mut self.look);
        k.field("outline", &mut self.rim);
        k.field("outline_block", &mut self.edge);
        k.field("align", &mut self.align);
        k.field("letter_gap", &mut self.gap[0]);
        k.field("line_gap", &mut self.gap[1]);
        k.field("slant", &mut self.slant);
        k.field("arch", &mut self.arch);
        k.field("downwards", &mut self.down);
    }
}
impl Options {
    /// `half`: the block has slabs or stairs, and they are wanted.
    fn style(&self, half: bool) -> Style {
        // Standing letters gain rows from slabs. Nothing halves a block sideways.
        let up = if half && !matches!(self.facing, Facing::Up | Facing::Down) { 2 } else { 1 };
        Style { size: self.size.max(1.0), tiny: self.font == fonts::TINY, parts: [1, up], thicker: self.thicker, look: self.look, rim: self.rim, align: if self.down { Align::Middle } else { self.align }, gap: self.gap, slant: self.slant, arch: self.arch }
    }
}
/// `text` with each letter on a line of its own; an empty one is left between its lines.
fn under_each_other(text: &str) -> String {
    text.trim_end().chars().map(|c| if c == '\n' { "\n".to_owned() } else { format!("{c}\n") }).collect()
}
/// A block letters are made of, and its slabs and stairs.
#[derive(Clone)]
struct Stuff {
    state: u32,
    fine: Option<Arc<Fine>>,
}
impl Stuff {
    fn new(states: &States, state: u32, half: bool) -> Self {
        Self { state, fine: half.then(|| Fine::of(states, state)).flatten().map(Arc::new) }
    }
}
/// The blocks of letters in a matrix: `of` has the block of the letters and the outline's.
fn blocks(l: &Letters, deep: i32, m: DMat3, of: &[Stuff; 2]) -> Clip {
    let [w, h] = l.size();
    let half = DVec3::new(w, h, f64::from(deep)) / 2.0;
    let size: [i32; 3] = std::array::from_fn(|i| ((0..3).map(|k| (m.col(k)[i] * half[k] * 2.0).abs()).sum::<f64>() - 1e-6).ceil().max(1.0) as i32);
    let (back, middle) = (m.inverse(), DVec3::from_array(size.map(|v| f64::from(v) / 2.0)));
    let on = |p: DVec3| {
        let q = back * (p - middle) + half;
        if q.z >= -1e-6 && q.z < f64::from(deep) - 1e-6 { l.at(q.x + 1e-9, q.y + 1e-9) } else { 0 }
    };
    let mut out = Builder::default();
    let mut smooth = Smooth::new(size);
    let mut whose = vec![0u8; smooth.cost.len()];
    for y in 0..size[1] {
        for z in 0..size[2] {
            for x in 0..size[0] {
                let corner = DVec3::new(f64::from(x), f64::from(y), f64::from(z));
                // Each eighth of a block is looked at in 3 x 3 x 3 places.
                let mut edge = 0;
                let covered: [usize; 8] = std::array::from_fn(|i| {
                    let c = corner + 0.25 + DVec3::new((i & 1) as f64, (i >> 2 & 1) as f64, (i >> 1 & 1) as f64) * 0.5;
                    (0..27)
                        .filter(|i| {
                            let v = on(c + (DVec3::new(f64::from(i % 3), f64::from(i / 3 % 3), f64::from(i / 9)) - 1.0) / 6.0);
                            edge += usize::from(v == EDGE);
                            v > 0
                        })
                        .count()
                });
                let all: usize = covered.iter().sum();
                if all == 0 {
                    continue;
                }
                let i = smooth.at(x as usize, y as usize, z as usize);
                whose[i] = u8::from(edge * 2 > all);
                match &of[usize::from(whose[i])].fine {
                    Some(_) => smooth.cost[i] = covered.map(|c| Smooth::price(c as f32 / 27.0, l.least)),
                    None if all as f32 >= 216.0 * l.least => smooth.cost[i] = [-1.0; 8],
                    None => {}
                }
            }
        }
    }
    let whole = [0, 1].map(|i: usize| [(0u8, None), (0xff, Some(of[i].state))]);
    let sets = |i: usize| match &of[usize::from(whose[i])].fine {
        Some(f) => &f.sets[..],
        None => &whole[usize::from(whose[i])],
    };
    let flat = (0..3).find(|i| m.z_axis[*i].abs() > 0.999);
    let (wide, deep) = (size[0] as usize, size[2] as usize);
    for (i, s) in smooth.settle(sets, flat).into_iter().enumerate() {
        if let Some(s) = s {
            out.set([(i % wide) as i32, (i / wide / deep) as i32, (i / wide % deep) as i32], s);
        }
    }
    Clip { edit: out.finish(""), size, entities: vec![], biomes: None }
}
/// A font's file, and which one in it; none for the built-in letters.
type Font = Option<(Arc<Vec<u8>>, u32)>;
#[derive(Default)]
pub struct Text {
    o: Options,
    /// Read anew only for another font.
    font: Option<(String, Result<Font, String>)>,
    letters: Option<(u64, Arc<Letters>)>,
    trouble: Option<String>,
    /// The block the last letters were made of, and whether it has slabs or stairs.
    shapes: Option<(u32, bool)>,
    typeface: super::typeface::Typeface,
    preview: Later<Clip>,
    over: Option<[f64; 3]>,
    made: u64,
}
const NAME: &str = "Text";
impl Text {
    fn half(&mut self, cx: &Cx<'_>) -> bool {
        let state = cx.lay().active();
        if self.shapes.is_none_or(|s| s.0 != state) {
            self.shapes = Some((state, Fine::of(cx.states, state).is_some()));
        }
        !self.o.full && self.shapes.is_some_and(|s| s.1)
    }
    fn letters(&mut self, half: bool) -> Arc<Letters> {
        if self.font.as_ref().is_none_or(|f| f.0 != self.o.font) {
            let read = if fonts::own(&self.o.font) { Ok(None) } else { fonts::data(&self.o.font).map(Some) };
            self.font = Some((self.o.font.clone(), read));
            self.letters = None;
        }
        let style = self.o.style(half);
        let q = question(&(&self.o.text, self.o.down, &style));
        if self.letters.as_ref().is_none_or(|l| l.0 != q) {
            let text = if self.o.down { under_each_other(&self.o.text) } else { self.o.text.clone() };
            let made = match self.font.as_ref().map(|f| &f.1) {
                Some(Ok(font)) => letters(font.as_ref().map(|f| (&f.0[..], f.1)), &text, &style),
                Some(Err(e)) => Err(e.clone()),
                None => Ok(Letters::default()),
            };
            self.trouble = made.as_ref().err().cloned();
            self.letters = Some((q, Arc::new(made.unwrap_or_default())));
        }
        self.letters.as_ref().map(|l| l.1.clone()).unwrap_or_default()
    }
    fn maker(&mut self, turn: DMat3, cx: &Cx<'_>) -> Maker {
        let (half, lay) = (self.half(cx), cx.lay());
        self.o.edge.find(cx.states);
        let (l, deep) = (self.letters(half), self.o.deep.max(1));
        let of = [lay.active(), self.o.edge.state].map(|s| Stuff::new(cx.states, s, !self.o.full));
        let [w, h] = l.size();
        let size = turn * DVec3::new(w, h, f64::from(deep));
        Maker { size: size.abs().to_array().map(|v| (v - 1e-6).ceil().max(1.0) as i32), work: w * h * f64::from(deep) * 60.0, lay: lay.clone(), make: Arc::new(move |m| lay.clip(blocks(&l, deep, m * turn, &of))) }
    }
    /// Why nothing is written: no font, or too large.
    fn too_large(&mut self, cx: &Cx<'_>) -> Option<String> {
        let half = self.half(cx);
        let [w, h] = self.letters(half).size();
        self.trouble.clone().or_else(|| crate::editor::too_large(w * h * f64::from(self.o.deep.max(1)), crate::tuning::build::TEXT_BLOCKS))
    }
    fn follow(&mut self, cx: &mut Cx<'_>) {
        if !cx.placement.as_ref().is_some_and(|p| p.is_made() && p.name == NAME) {
            return;
        }
        let q = question(&(&self.o, cx.lay()));
        if self.made != q && self.too_large(cx).is_none() {
            // Turning the camera does not turn what is held.
            let maker = self.maker(self.o.facing.turn(f64::from(cx.camera.yaw)), cx);
            self.made = question(&(&self.o, cx.lay()));
            if let Some(p) = cx.placement.as_mut() {
                p.remake(maker);
            }
        }
        if let Some(p) = cx.placement.as_mut() {
            p.update(cx.states);
        }
    }
}
impl Tool for Text {
    fn id(&self) -> &'static str {
        "text"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Writes with blocks in any font of this computer.", verb: "Place", hands: &[("use", "Click where the text should stand")] }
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
        ui.add(egui::TextEdit::multiline(&mut self.o.text).id_salt("words").desired_rows(2).desired_width(f32::INFINITY));
        self.typeface.show(ui, &mut self.o.font, &self.o.text);
        form::Number::new(&mut self.o.size, 3.0..=64.0, "Size").unit("blocks").show(ui).hint("How high a capital letter is, in blocks.");
        self.o.size = self.o.size.max(1.0);
        form::Number::new(&mut self.o.thicker, -2.0..=6.0, "Line thickness").unit("blocks").step(0.25).decimals(2).show(ui).hint("Makes every line of the letters thicker, or thinner below 0, in blocks.");
        self.o.look.pick(ui, "Style");
        let (rim, what, block, of) = match self.o.look {
            Look::Shadow => ("Shadow length", "How far the shadow reaches to the right and down, in blocks.", "Shadow block", "What the shadow is made of. The letters take your build block."),
            Look::Board => ("Board edge", "How much of the board is seen around the letters, in blocks.", "Board block", "What the board is made of. The letters take your build block."),
            _ => ("Outline width", "How thick the outline is, in blocks.", "Outline block", "What the outline is made of. The letters take your build block."),
        };
        if self.o.look != Look::Filled {
            form::Number::new(&mut self.o.rim, 0.5..=6.0, rim).unit("blocks").step(0.25).decimals(2).show(ui).hint(what);
        }
        if matches!(self.o.look, Look::Both | Look::Shadow | Look::Board) {
            form::row(ui, block, |ui| {
                self.o.edge.find(cx.states);
                let mut state = self.o.edge.state;
                if slot_sized(ui, cx, "text outline", &mut state, 28.0) {
                    self.o.edge = Chosen::new(state, cx.states);
                }
            }).response.hint(of);
        }
        form::Number::new(&mut self.o.deep, 1..=16, "Depth").unit("blocks").show(ui);
        self.o.facing.combo(ui, "Direction");
        let mut half = !self.o.full;
        form::check(ui, &mut half, "Stairs and slabs").hint("Round and slanted lines get finer steps, with the stairs and slabs of the same block.");
        self.o.full = !half;
        if half && !self.half(cx) {
            form::note(ui, "This block has no stairs or slabs, so whole blocks are used. Try stone or planks.");
        }
        form::group(ui, "Layout", false, |ui| {
            form::check(ui, &mut self.o.down, "Downwards").hint("Writes one letter under the other, as on a tall sign.");
            if !self.o.down {
                self.o.align.pick(ui, "Align lines");
            }
            form::numbers(ui, "Letter spacing", &mut self.o.gap[..1], -4.0..=16.0, 0.5);
            form::numbers(ui, "Line spacing", &mut self.o.gap[1..], -8.0..=32.0, 0.5);
            form::Number::new(&mut self.o.slant, -1.0..=1.0, "Slant").step(0.05).decimals(2).show(ui).hint("Leans the letters over: 1 moves them one block sideways for each block up.");
            form::Number::new(&mut self.o.arch, -300.0..=300.0, "Arch").step(5.0).decimals(0).unit("°").show(ui).hint("Bends the line of letters round a circle. Below 0 it hangs down.");
        });
        if let Some(t) = self.too_large(cx) {
            form::problem(ui, t);
        }
        self.follow(cx);
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.follow(cx);
        let turn = self.o.facing.turn(f64::from(cx.camera.yaw));
        self.over = None;
        let Some(h) = e.hit else { return };
        if let Some(why) = self.too_large(cx) {
            if e.phase == Phase::Press {
                crate::editor::say(why);
            }
            return;
        }
        let maker = self.maker(turn, cx);
        // It stands on (or lies against) the side that was hit.
        let half = maker.size.map(|v| f64::from(v) / 2.0);
        let at: [f64; 3] = std::array::from_fn(|i| {
            f64::from(h.pos[i])
                + match h.face[i] {
                    1 => 1.0 + half[i],
                    -1 => -half[i],
                    _ => 0.5,
                }
        });
        if e.phase == Phase::Hover && cx.placement.is_none() {
            self.over = Some(at);
            let quick = maker.work < SMALL_CLIP;
            self.preview.ask(question(&(&self.o, cx.lay(), turn.to_cols_array().map(|v| v.round() as i32))), quick, move || (maker.make)(DMat3::IDENTITY));
        } else if e.phase == Phase::Press {
            if let Some(p) = cx.placement.as_mut().filter(|p| p.is_made() && p.name == NAME) {
                p.move_to(at);
            } else {
                self.made = question(&(&self.o, cx.lay()));
                let mut p = Placement::made(NAME, maker, at);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters_stand_as_they_face() {
        let l = letters(Some((epaint_default_fonts::HACK_REGULAR, 0)), "L", &Style { size: 9.0, ..Default::default() }).unwrap();
        let whole = [1, 7].map(|state| Stuff { state, fine: None });
        let at = |f: Facing| {
            let c = blocks(&l, 1, f.turn(0.0), &whole);
            let mut b = c.edit.sections.iter().flat_map(|s| s.mask.iter().map(|i| crate::world::block_at(s.at, i))).collect::<Vec<_>>();
            b.sort();
            (c.size, b)
        };
        // The foot of an L reaches to the reader's right.
        let ((size, south), (_, north)) = (at(Facing::South), at(Facing::North));
        assert_eq!((size[1], size[2]), (9, 1));
        let right = |b: &[[i32; 3]], x: i32| b.iter().filter(|p| p[1] > 3 && p[0] == x).count();
        assert!(right(&south, 0) + right(&south, 1) > 3 && right(&south, size[0] - 1) == 0);
        assert!(right(&north, size[0] - 1) + right(&north, size[0] - 2) > 3);
        let (flat, up) = at(Facing::Up);
        // Read from above with north at the top: the foot lies in the south.
        assert_eq!(flat[1], 1);
        assert!(up.iter().filter(|p| p[2] == flat[2] - 1).count() > up.iter().filter(|p| p[2] == 0).count());
        let s = super::super::fine::tests::stones();
        let half = [1, 1].map(|b| Stuff::new(&s, b, true));
        assert!(half[0].fine.is_some());
        assert!(blocks(&l, 1, DMat3::from_rotation_z(0.4), &half).edit.blocks() > 15);
        // A bar of three blocks with an outline of another block round it.
        let bar = letters(None, "-", &Style { size: 7.0, look: Look::Both, ..Default::default() }).unwrap();
        let c = blocks(&bar, 1, DMat3::IDENTITY, &whole);
        let count = |want: u32| c.edit.sections.iter().flat_map(|s| s.mask.iter().map(|i| s.states.get(i))).filter(|b| *b == want).count();
        assert_eq!((c.size, count(1)), ([5, 3, 1], 3));
        assert!(count(7) >= 8, "{}", count(7));
    }
    #[test]
    fn slabs_and_stairs_make_curves_finer() {
        let s = super::super::fine::tests::stones();
        let o = |half: bool| {
            let mut style = Options { size: 8.0, full: !half, ..Default::default() }.style(half);
            style.gap = [0.0; 2];
            let l = letters(Some((epaint_default_fonts::UBUNTU_LIGHT, 0)), "OS", &Style { thicker: 0.8, ..style }).unwrap();
            let c = blocks(&l, 1, DMat3::IDENTITY, &[1, 1].map(|b| Stuff::new(&s, b, half)));
            let kinds: std::collections::BTreeSet<u32> = c.edit.sections.iter().flat_map(|s| s.mask.iter().map(|i| s.states.get(i))).collect();
            kinds.len()
        };
        assert_eq!(o(false), 1);
        assert!(o(true) > 4, "{}", o(true));
    }
    /// `LETTERS="size thicker text" test/check.sh drawn -- --ignored`, with SHOW=1: letters as they are built,
    /// two rows and two columns a block.
    #[test]
    #[ignore = "to look at"]
    fn drawn() {
        let s = super::super::fine::tests::stones();
        let want = std::env::var("LETTERS").unwrap_or("9 0.6 Rag58".into());
        let mut want = want.splitn(3, ' ');
        let mut number = || want.next().and_then(|n| n.parse::<f32>().ok()).unwrap_or(9.0);
        let (size, thicker) = (number(), number());
        let text = want.next().unwrap_or("Rag58").to_owned();
        for font in [None, Some((epaint_default_fonts::UBUNTU_LIGHT, 0)), Some((epaint_default_fonts::HACK_REGULAR, 0))] {
            let style = Options { size, thicker, ..Default::default() }.style(true);
            let l = letters(font, &text, &style).unwrap();
            let c = blocks(&l, 1, DMat3::IDENTITY, &[1, 1].map(|b| Stuff::new(&s, b, true)));
            let all: std::collections::HashMap<_, _> = c.edit.sections.iter().flat_map(|s| s.mask.iter().map(|i| (crate::world::block_at(s.at, i), s.states.get(i)))).collect();
            for y in (0..c.size[1] * 2).rev() {
                let row: String = (0..c.size[0] * 2).map(|x| {
                    let cubes = all.get(&[x / 2, y / 2, 0]).map_or(0, |s2| if *s2 == 1 { 0xff } else { super::super::fine::cubes(&s, *s2).unwrap_or(0) });
                    if cubes & super::super::fine::bit(x % 2, y % 2, 0) != 0 { '#' } else { '.' }
                }).collect();
                println!("{row}");
            }
            println!();
        }
    }
}
