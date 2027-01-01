//! "How to": the steps of a tool in plain words, at the top of its options. Only shown once the
//! button beside the tool's name was pressed.
use super::{learn, room, theme};
use crate::editor::{config, keys};
use egui::{RichText, Ui, vec2};

/// `{use}` is the button tools are used with.
const ALL: &[(&str, &[&str])] = &[
    ("gradient_painter", &["Choose the blocks, or take a ready-made gradient. Flat layers keeps them apart, Mixed blends them.", "Point at a wall or floor and click with the {use}: all of it is covered.", "Pull the two ends to where it should start and stop, then press Enter."]),
    ("noise_painter", &["Under Blocks, choose what to mix and how much of each.", "Patch size sets how large the spots of one block get.", "Hold the {use} and paint over the ground or a wall."]),
    ("biome_painter", &["Choose a biome from the list.", "Hold the {use} and paint. Grass, leaves and water take its colours."]),
    ("script_brush", &["Choose what it paints, then set the blocks and numbers below.", "Hold the {use} and paint: the rule decides about each block under the brush.", "Window > Custom tools builds a brush of your own without any script."]),
    ("path", &["Choose a block and the radius, how thick the path gets.", "Click the points one after another with the {use}. Pull the arrows to move the last one.", "Press Enter to build it."]),
    ("modelling", &["Click three or more points with the {use}: a skin spans between them.", "New line starts the next row, for sails, roofs and tents.", "Pull the arrows to move a point, then press Enter to build it."]),
    ("text", &["Type your text and choose size and line thickness.", "Click in the world with the {use}: the letters stand there to be moved and turned.", "Change what you like, it follows at once. Enter places it."]),
    ("shape", &["Choose a shape and its size.", "Click in the world with the {use}: it stands there to be moved and turned.", "Enter places it, Delete drops it."]),
    ("stamp", &["Add a blueprint, or copy something and add the clipboard.", "Hold the {use} and drag: copies are scattered along the way.", "Spacing and chance set how close they stand."]),
    ("modify", &["Select the blocks first, with Box select for example.", "Choose what happens: copies in a row, copies in a circle, a round sweep or a twist.", "Click with the {use} to set the middle it turns round, then press Enter."]),
    ("floodfill", &["Choose the block, water for example.", "Click inside a hollow with the {use}: it fills up to that height."]),
    ("fluid_ball", &["Choose water, lava or snow.", "Click with the {use} where it should pour from. It runs downhill by itself."]),
    ("slope", &["Click where the slope should start or end up.", "Hold the {use} and drag from the other end: the ground becomes an even ramp.", "Enter puts the point away, to start another one."]),
    ("weld", &["Choose a block.", "Hold the {use} over a corner, a gap or a step: it is filled softly.", "A lower Fills from fills more."]),
    ("melt", &["Hold the {use} over edges and corners: they wear away.", "A higher Holds from takes more away."]),
    ("roughen", &["Hold the {use} over a smooth wall or ground: single blocks fall out.", "Amount sets how many."]),
    ("distort", &["Hold the {use} over straight walls or flat cliffs: they bend.", "Distance sets how far, wave size how long the bends are."]),
    ("shatter", &["Hold the {use} over solid blocks: cracks run through them.", "Piece size and crack width set how it breaks. Fill the cracks lays your block in them."]),
    ("blend", &["Find a hard border between two kinds of blocks.", "Hold the {use} and drag along it: the two wander into each other.", "Reach sets how wide the border gets."]),
    ("extrude", &["Click a flat side with the {use}: it grows by one layer of the same block.", "Push in does the opposite: it takes a layer away."]),
    ("sculpt_draw", &["Hold the {use} over the ground, a cliff or a ceiling: it bulges towards you.", "Carve instead pushes it in."]),
    ("rock", &["Choose a block and a size.", "Click with the {use}: each rock comes out different."]),
    ("display_entity", &["Click a display, marker or armour stand with the {use} to select it.", "Pull its arrows and rings to move and turn it.", "Its text, block and size are further down here."]),
];

/// The button beside a tool's name that shows its steps, for every tool until it is pressed again.
pub fn help(ui: &mut Ui, tool: &str) {
    if ALL.iter().any(|a| a.0 == tool) && super::small(ui, "help", "How to", "Shows or hides the steps of using this tool.").clicked() {
        config::with(|c| c.steps = !c.steps);
    }
}
/// The steps of a tool, if it has some and they were asked for.
pub fn how_to(ui: &mut Ui, tool: &str) {
    if learn::learns() || !config::with(|c| c.steps) {
        return;
    }
    let Some((_, steps)) = ALL.iter().find(|a| a.0 == tool) else { return };
    let t = theme::now();
    let button = keys::using().1;
    egui::Frame::new().fill(t.deep).corner_radius(5.0).inner_margin(egui::Margin::symmetric(9, 6)).show(ui, |ui| {
        ui.set_width(room(ui));
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        for (i, step) in steps.iter().enumerate() {
            ui.horizontal_top(|ui| {
                ui.add_sized(vec2(12.0, 0.0), egui::Label::new(RichText::new((i + 1).to_string()).font(theme::bold(theme::SMALL)).color(t.accent)));
                ui.add(egui::Label::new(RichText::new(step.replace("{use}", button)).font(theme::body(theme::SMALL))).wrap());
            });
        }
    });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_steps_belong_to_tools_and_are_short() {
        let tools: Vec<_> = crate::tools::all().iter().map(|t| t.id()).collect();
        for (id, steps) in super::ALL {
            assert!(tools.contains(id), "no tool {id}");
            assert!((2..=3).contains(&steps.len()) && steps.iter().all(|s| s.len() < 110 && s.ends_with('.')), "{id}");
        }
    }
}
