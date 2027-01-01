//! What the parts of the mod agree on: the game as the client sees it ([`Client`]), tools
//! ([`Tool`]), windows ([`Panel`]) and what they work with ([`Cx`]).
pub use crate::mix::{Lay, Mix};
use crate::world::blocks::Blocks;
use crate::world::clip::Clip;
use crate::world::history::History;
use crate::world::mask::Selection;
use crate::world::mesh::Quad;
use crate::world::states::States;
use crate::world::{Bounds, P, S};
use glam::DVec3;
use std::sync::Arc;

/// A block the mouse points at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub pos: P,
    /// The side hit, as a unit step out of the block.
    pub face: P,
    pub point: [f64; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub from: [f64; 3],
    pub dir: [f64; 3],
}
impl Ray {
    /// The block of the level `y` under the ray.
    pub fn at_height(&self, y: i32, reach: f64) -> Option<P> {
        let t = (f64::from(y) + 0.5 - self.from[1]) / self.dir[1];
        (t > 0.0 && t < reach).then(|| [0, 1, 2].map(|i| if i == 1 { y } else { (self.from[i] + self.dir[i] * t).floor() as i32 }))
    }
}

/// The client's game, on its own thread (`native/client.rs`).
pub trait Client {
    fn host(&mut self) -> &mut dyn mod_api::ClientHost;
    /// Whether the game's window is in front.
    fn focused(&mut self) -> bool {
        true
    }
    /// The window in pixels, the game's interface scale, and the mouse in points of that scale.
    fn window(&mut self) -> Option<([u32; 2], f32, [f32; 2])> {
        // ABI 1 exposes the GUI scale and cursor, but not the framebuffer dimensions.
        // Without a physical window size the editor cannot lay out a frame.
        None
    }
    /// The player's eyes as this frame shows them, and where they look.
    fn eye(&mut self) -> Option<([f64; 3], f32, f32)> {
        None
    }
    /// Moves the player by so much at once (only in one's own world), and turns them.
    fn go(&mut self, _by: [f64; 3], _yaw: f32, _pitch: f32) {}
    /// The time the sky shows, in ticks. Another mod may hold it at one.
    fn sky_time(&mut self) -> Option<i64> {
        None
    }
    /// With the game's option "Sprint: Toggle": whether it is on, after switching it if `flip`.
    fn sprint(&mut self, _flip: bool) -> Option<bool> {
        None
    }
    /// A window texture (`buildedit:...`): new, or with `at` a part of one; no pixels frees it.
    fn texture(&mut self, name: &str, at: Option<[u32; 2]>, size: [u32; 2], rgba: &[u8]) -> Result<(), String>;
    /// The player is in a level; false for some frames while they change dimension.
    fn in_world(&self) -> bool;
    /// Tells the worlds of one run of the game apart.
    fn world(&self) -> String;
    /// The world's server runs in this game, so edits are written directly.
    fn own_world(&self) -> bool;
    fn dimension(&self) -> String;
    fn state(&self, p: P) -> u32;
    /// The states of a loaded section; false leaves `out` alone.
    fn section(&self, s: S, out: &mut [u32; 4096]) -> bool;
    fn ray(&self, ray: Ray, reach: f64) -> Option<Hit>;
    /// The loaded blocks round `b`, to read on any thread. Cheap: chunks are shared until changed.
    fn snapshot(&self, b: Bounds) -> Arc<dyn Blocks>;
    /// The world's biomes by their numbers in `BiomeEdit::ids`, `minecraft:plains`.
    fn biomes(&self) -> Vec<String>;
    /// The colours of grass, leaves and water in each of them, as 0xRRGGBB.
    fn biome_colors(&self) -> Vec<[u32; 3]>;
    /// The item models of the game and its resource packs, `minecraft:stone`, those of packs first.
    /// Reads their folders: not for every frame.
    fn item_models(&self) -> Vec<String> {
        Vec::new()
    }
    /// Shows a folder of this computer in the system's file window.
    fn open_folder(&mut self, folder: &std::path::Path) -> Result<(), String>;
    /// The biome at a block, by number.
    fn biome(&self, p: P) -> u16;
    /// Every state of the game, collected anew: [`Cx::states`] has it.
    fn states(&self) -> States;
    /// Light, chunk and mesh work not finished.
    fn pending(&self) -> usize;
}

/// One line drawn in the world, `width` in pixels.
#[derive(Clone, Copy)]
pub struct Line {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub rgba: [u8; 4],
    /// Below 0: as wide, and as bright behind blocks as in front of them (handles).
    pub width: f32,
}

/// A part of a handle, over everything in the world: flat, in one colour (`gizmo::shapes`). Widths
/// and halves are in points of a window 900 high.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// Its head's length and half its width stay the same near and far.
    Arrow { from: DVec3, tip: DVec3, width: f64, head: (f64, f64), rgba: [u8; 4] },
    /// Round `at`, where `u` is 0 and `v` a quarter of the way; angles in radians.
    Arc { at: DVec3, u: DVec3, v: DVec3, from: f64, to: f64, width: f64, rgba: [u8; 4] },
    /// With a corner at `at` and its sides `u` and `v`.
    Square { at: DVec3, u: DVec3, v: DVec3, rgba: [u8; 4] },
    /// A disc or a square that faces the screen; with a thin dark `rim` to be seen on snow too.
    Knob { at: DVec3, half: f64, round: bool, rim: bool, rgba: [u8; 4] },
}

/// What a frame draws in the world, made anew each frame; meshes are shared.
#[derive(Clone, Default)]
pub struct Overlay {
    pub lines: Vec<Line>,
    /// The selection's faces, and the number that changes with them.
    pub selection: Arc<Vec<Quad>>,
    pub selection_version: u64,
    /// It has an outline (a box has its edges instead), and lines between its blocks.
    pub outlined: bool,
    pub grid: bool,
    /// The box whose edges, and with `true` its sides' lengths, are shown.
    pub measured: Option<(Bounds, bool)>,
    /// Blocks not placed yet.
    pub ghosts: Vec<Ghost>,
    /// More sets of blocks shown as coloured faces: a brush's hover preview, a box not confirmed.
    pub regions: Vec<Region>,
    pub pictures: Vec<Picture>,
    /// Handles, over all the rest: the first are the furthest back.
    pub shapes: Vec<Shape>,
}
/// Pixels for a [`Picture`], straight alpha, with every smaller size of it.
pub struct Pixels {
    pub levels: Vec<([u32; 2], Vec<u8>)>,
}
impl Pixels {
    pub fn new(size: [u32; 2], rgba: Vec<u8>) -> Self {
        let mut levels = vec![(size, rgba)];
        while let Some((s, p)) = levels.last().filter(|l| l.0 != [1, 1]) {
            let (from, to) = (*s, s.map(|v| (v / 2).max(1)));
            let mut out = Vec::with_capacity((to[0] * to[1] * 4) as usize);
            for y in 0..to[1] {
                for x in 0..to[0] {
                    let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| (((y * 2 + dy).min(from[1] - 1) * from[0] + (x * 2 + dx).min(from[0] - 1)) * 4) as usize);
                    let alpha: u32 = four.iter().map(|i| u32::from(p[i + 3])).sum();
                    // Clear pixels have no say in the colour.
                    (0..3).for_each(|c| out.push((four.iter().map(|i| u32::from(p[i + c]) * u32::from(p[i + 3])).sum::<u32>() / alpha.max(1)) as u8));
                    out.push((alpha / 4) as u8);
                }
            }
            levels.push((to, out));
        }
        Self { levels }
    }
    pub fn size(&self) -> [u32; 2] {
        self.levels[0].0
    }
}
/// A picture standing in the world, seen from both sides. Keep the same `Arc` while it stays.
#[derive(Clone)]
pub struct Picture {
    pub pixels: Arc<Pixels>,
    /// Its lower left corner, and the ways along its lower and its left side.
    pub at: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    /// 0 to 1.
    pub opacity: f32,
}
/// Translucent blocks of a clip, its origin at `at`. Keep the same `Arc` while the blocks stay the
/// same: moving one costs nothing. A changed clip is meshed anew only in the 16x16 columns that
/// differ, so a growing stroke keeps its blocks at world coordinates and `at` at [0, 0, 0].
#[derive(Clone)]
pub struct Ghost {
    pub clip: Arc<Clip>,
    pub at: P,
    /// 0 to 1.
    pub opacity: f32,
    /// A colour laid over the blocks, its last number how strongly.
    pub tint: [u8; 4],
}
impl Ghost {
    pub fn new(clip: Arc<Clip>, at: P) -> Self {
        Self { clip, at, opacity: crate::tuning::GHOST_OPACITY, tint: [0; 4] }
    }
}
/// The faces of a set of blocks (`world::mesh::build`) in a colour, `at` added to each position.
/// Keep the same `Arc` while the blocks stay the same.
#[derive(Clone)]
pub struct Region {
    pub quads: Arc<Vec<Quad>>,
    pub at: P,
    pub rgba: [u8; 4],
}
impl Region {
    /// The blue of a brush over the world.
    pub const BRUSH: [u8; 4] = [61, 127, 217, 46];
    pub fn of(blocks: &Selection, rgba: [u8; 4]) -> Self {
        Self { quads: Arc::new(crate::world::mesh::build(blocks)), at: [0; 3], rgba }
    }
}
impl Overlay {
    /// A point to take hold of.
    pub fn node(&mut self, at: DVec3, chosen: bool) {
        let (half, rgba) = if chosen { (6.0, [61, 127, 217, 255]) } else { (4.5, [255; 4]) };
        self.shapes.push(Shape::Knob { at, half, round: true, rim: true, rgba });
    }
    pub fn cuboid(&mut self, min: [f64; 3], max: [f64; 3], rgba: [u8; 4], width: f32) {
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (a, b) in [(false, false), (false, true), (true, false), (true, true)] {
                let mut from = min;
                from[u] = if a { max[u] } else { min[u] };
                from[v] = if b { max[v] } else { min[v] };
                let mut to = from;
                to[axis] = max[axis];
                self.lines.push(Line { from, to, rgba, width });
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Hover,
    /// The "use tool" button (right by default) goes down, is held, goes up.
    Press,
    Drag,
    Release,
    /// Escape or a change of tool during a drag.
    Cancel,
}

/// The mouse over the world (never over a window, never while the camera turns).
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub phase: Phase,
    pub ray: Ray,
    pub hit: Option<Hit>,
    pub modifiers: egui::Modifiers,
}

/// What tools and windows change. The selection's `revision` tells the drawing about changes.
pub struct Cx<'a> {
    pub game: &'a mut dyn Client,
    pub dimension: &'a str,
    pub selection: &'a mut Selection,
    pub history: &'a mut History,
    /// The active block state: the block in hand, always `mix.parts[mix.chosen]`.
    pub active: &'a mut u32,
    /// All blocks tools lay, with their shares and how they are laid. The tool options show and
    /// change this; see `mix.rs`.
    pub mix: &'a mut Mix,
    pub states: &'a Arc<States>,
    /// The tool mask; None lets every block through.
    pub mask: &'a mut Option<Arc<dyn BlockMask>>,
    pub clipboard: &'a mut Option<Arc<Clip>>,
    /// Blocks held over the world until Enter.
    pub placement: &'a mut Option<crate::placement::Placement>,
    pub camera: &'a mut crate::editor::camera::Camera,
}

/// The blocks a tool keeps by itself, with their shares of 100; a share that is no number means
/// that they have none (a run from the first to the last). The tool options show and change them.
pub trait Shares {
    fn all(&mut self, states: &States) -> Vec<(u32, f32)>;
    fn put(&mut self, all: Vec<(u32, f32)>, states: &States);
}
impl Cx<'_> {
    /// The block or blocks in hand, ready to lay: `lay.at(p)`, `lay.edit(edit)`, `lay.clip(clip)`.
    /// For a gradient say first where it goes from end to end (`within`; `edit` and `clip` know).
    pub fn lay(&self) -> Lay {
        Lay::new(self.mix, *self.active, self.states)
    }
    /// For a stroke, whose end nobody knows: a gradient spans the selection, or without one `b`,
    /// the brush where the stroke began.
    pub fn lay_stroke(&self, b: Bounds) -> Lay {
        self.lay().within(self.selection.bounds().unwrap_or(b))
    }
}

/// Which blocks a tool may change. Tested on the tool's own thread.
pub trait BlockMask: Send + Sync {
    fn test(&self, blocks: &mut crate::world::blocks::Reader<'_>, states: &States, p: P) -> bool;
}

/// What a tool says about itself: its hover card, the head of its options and the status bar.
#[derive(Clone, Copy)]
pub struct About {
    /// One or two plain sentences: what it does, and when it helps.
    pub what: &'static str,
    /// One or two words for the status bar: what the tool's button does.
    pub verb: &'static str,
    /// What the mouse does: a picture of `icons.rs` (`mouse_right`) and a few words.
    pub hands: &'static [(&'static str, &'static str)],
}
pub trait Tool: Send {
    /// Also the key in config files.
    fn id(&self) -> &'static str;
    fn describe(&self) -> About;
    /// None for one that lays the block or the mix in hand.
    fn blocks(&mut self) -> Option<&mut dyn Shares> {
        None
    }
    /// Its options have all its blocks, and nothing it lays comes from the hand.
    fn lists_blocks(&self) -> bool {
        false
    }
    fn name(&self) -> &'static str;
    /// The key that takes the tool, without modifiers.
    fn key(&self) -> Option<egui::Key> {
        None
    }
    /// The options as a preset keeps them; null for a tool without presets.
    fn settings(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
    fn set_settings(&mut self, _: &serde_json::Value) {}
    /// For tools the toolbox does not know (custom ones): the group they stand in, a line about
    /// them, and the default binding as `editor/keys.rs` writes it.
    fn about(&self) -> Option<[&'static str; 3]> {
        None
    }
    /// A key while the tool is in hand; true keeps it from the editor.
    fn pressed(&mut self, _: egui::Key, _: egui::Modifiers, _: &mut Cx<'_>) -> bool {
        false
    }
    /// The tool's options, in the "Tool options" window.
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>);
    /// True for a tool that needs each place the mouse passed in a drag, not only the last of a
    /// frame (a drawn line).
    fn every_move(&self) -> bool {
        false
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>);
    /// A plain click of the left button uses it too while that button turns the camera: for tools
    /// that only mark. What [`crate::gizmo::find`] reports in [`Phase::Hover`] the left button
    /// takes in any case.
    fn clicks(&self) -> bool {
        false
    }
    /// The two points of a gradient.
    #[cfg(test)]
    fn ends(&self) -> Vec<DVec3> {
        vec![]
    }
    fn draw(&self, out: &mut Overlay);
    #[cfg(test)]
    fn as_any(&self) -> &dyn std::any::Any {
        &()
    }
    /// The player came to a dimension of a world (`Client::world`): tools are new in each world.
    fn came(&mut self, _world: &str, _dimension: &str) {}
    /// Every frame in a world, in hand or not and with the editor closed too: strokes that are
    /// still on their way go on.
    fn each_frame(&mut self, _: &mut Cx<'_>) {}
    /// What is still seen while another tool is in hand and while the editor is closed (a ruler);
    /// then no ghosts.
    fn leaves(&self, _: &mut Overlay) {}
}

/// An entry of the Operations menu: works on the selection.
pub trait Operation: Send {
    fn id(&self) -> &'static str;
    /// One or two plain sentences: what it does, and when it helps.
    fn describe(&self) -> &'static str;
    fn name(&self) -> &'static str;
    /// The main menu it stands in: `File`, `Edit`, `Select` or `Operations`.
    fn menu(&self) -> &'static str {
        "Operations"
    }
    /// Its default binding as `editor/keys.rs` writes them (`ctrl+f`); every operation can be
    /// bound in the keybind window.
    fn key(&self) -> &'static str {
        ""
    }
    /// What is drawn here comes up in a window with a "Run" button; without any it runs at once.
    fn options(&mut self, _: &mut egui::Ui, _: &mut Cx<'_>) {}
    /// What has to be done before it can run ("Select blocks first."), or None if it can.
    fn missing(&self, cx: &Cx<'_>) -> Option<&'static str> {
        (matches!(self.menu(), "Operations" | "Select") && cx.selection.is_empty()).then_some("Select blocks first.")
    }
    /// What the button of its window says.
    fn verb(&self) -> &'static str {
        "Run"
    }
    /// What is seen in the world while its window is open.
    fn draw(&self, _: &mut Overlay) {}
    /// Usually [`History::compute`] with a snapshot of the selection's bounds.
    fn run(&mut self, cx: &mut Cx<'_>);
}

pub trait Panel: Send {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>);
    /// A window that is not docked and has no menu entry: the editor shows it over the world
    /// while [`Panel::wanted`] says so (selection popup, placement options).
    fn floats(&self) -> bool {
        false
    }
    /// For one that floats: where in the world it belongs (it follows that point), or None to
    /// stay away. A point behind the camera puts it at the lower edge.
    fn wanted(&self, _: &Cx<'_>) -> Option<[f64; 3]> {
        None
    }
}

/// An item's picture in a window, drawn by the game: put it into an `egui::PaintCallback`.
pub struct Icon(pub String);
/// A picture of `item`, `size` points square.
pub fn icon(ui: &mut egui::Ui, item: &str, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(Icon(item.to_owned())) });
    }
    response
}
