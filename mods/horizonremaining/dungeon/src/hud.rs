//! What shows over the world, each where the player puts it.

use crate::cfg::cfg;
use crate::gui::scale;
use crate::pen::Pen;
use crate::world::World;

/// Draws itself at 0, 0 and gives the room it took; nothing when it has nothing to show. The
/// second says to show an example.
pub type Draw = fn(&mut Pen, &World, bool) -> Option<[f32; 2]>;
#[derive(Clone, Copy)]
pub struct Element {
    pub id: &'static str,
    pub name: &'static str,
    pub at: [f32; 2],
    pub centred: bool,
    /// How large it starts.
    pub size: f32,
    /// Whether its feature is on.
    pub on: fn() -> bool,
    pub draw: Draw,
}
pub const fn element(id: &'static str, name: &'static str, at: [f32; 2], on: fn() -> bool, draw: Draw) -> Element {
    Element { id, name, at, centred: false, size: 1.0, on, draw }
}
impl Element {
    pub const fn sized(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    pub const fn centred(mut self) -> Self {
        self.centred = true;
        self
    }
}
pub const ELEMENTS: &[&[Element]] = crate::HUDS;

/// Where it is and how large, on a screen of 960 by 540.
pub fn placed(element: &Element) -> [f32; 3] {
    cfg().huds.get(element.id).copied().unwrap_or([element.at[0], element.at[1], element.size])
}
pub fn draw(element: &Element, pen: &mut Pen, example: bool) -> Option<[f32; 2]> {
    let world = crate::world::world();
    (element.draw)(pen, &world, example)
}
/// All of them, over the game.
pub fn draw_all(pen: &mut Pen, world: &World) {
    let size = scale(pen.size());
    pen.moved([0.0; 2], size, |pen| {
        for element in ELEMENTS.iter().copied().flatten().filter(|e| (e.on)()) {
            let [x, y, scale] = placed(element);
            pen.moved([x, y], scale, |pen| (element.draw)(pen, world, false));
        }
    });
}