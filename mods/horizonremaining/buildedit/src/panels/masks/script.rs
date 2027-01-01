//! "Script": the mask as a formula and in Lua, with examples to start from.
use super::{list, tidy};
use crate::api::Cx;
use crate::editor::form::{self, Hint};
use crate::editor::{presets, theme};
use crate::masks::Node;
use crate::script::mask::Code;
use egui::{Id, Popup, RichText, Ui};

pub const FORMULAS: &[(&str, &str)] = &[
    ("Stone on the surface", "block = stone & surface"),
    ("Grass with nothing on it", "block = grass_block & above = @air"),
    ("All but trees", "block != (@logs, @leaves)"),
    ("Banks of a lake", "top & near(3) = water & y <= 66"),
    ("Steep rock and high peaks", "block = @stone & (slope >= 50 | y >= 120)"),
    ("Edges of a wall, one in three", "edge & random(33)"),
    ("Dirt under grass", "block = dirt & offset(0, 1, 0){ block = grass_block }"),
];
pub const SCRIPTS: &[(&str, &str)] = &[
    ("Air above", Code::FIRST),
    ("Checkerboard", "-- Every second block, like a chessboard.\nlocal size = $int(Size, 1, 1, 16)$\nlocal cell = math.floor(x / size) + math.floor(y / size) + math.floor(z / size)\nreturn cell % 2 == 0\n"),
    ("Stripes", "-- Stripes along x, some blocks wide.\nlocal wide = $int(Width, 2, 1, 32)$\nlocal gap = $int(Gap, 2, 1, 32)$\nreturn z % (wide + gap) < wide\n"),
    ("Fade with height", "-- Rare at the foot, everywhere at the top.\nlocal from = $int(From, 64, -64, 320)$\nlocal to = $int(To, 96, -64, 320)$\nlocal noise = (getSimplexNoise(x * 7.3, y * 7.3, z * 7.3, 1) + 1) / 2\nreturn noise < (y - from) / math.max(to - from, 1)\n"),
    ("One block in a grid", "-- For lamps, posts and windows.\nlocal step = $int(Step, 5, 2, 32)$\nreturn x % step == 0 and z % step == 0\n"),
];
/// Every condition as it is written.
const WORDS: &[(&str, &str)] = &[
    ("block = stone", "The block itself. (stone, dirt): one of them."),
    ("block != stone", "Any other block."),
    ("oak_stairs[facing=east]", "Only blocks turned like this."),
    ("@logs  #planks", "A group of the Groups menu, a tag of the game."),
    ("above = ..  below = ..", "The block above or below it."),
    ("neighbour = ..", "Any of its six neighbours."),
    ("adjacent = ..", "Any of the four beside it."),
    ("near(3) = ..", "Anything within 3 blocks."),
    ("y >= 64", "Its height; also <, <=, =, != and >."),
    ("slope <= 20", "0 is level ground, 90 a wall."),
    ("surface  top  wall", "Open on any side, above, to a side."),
    ("underside  edge  nook", "Open below, edges, inner corners."),
    ("sky  selection", "Sees the sky; is selected."),
    ("random(30)", "30 % of all blocks."),
    ("patches(6, 40)", "Patches 6 wide over 40 %."),
    ("offset(0, 1, 0){ .. }", "Asks the block one higher."),
    ("a & b   a | b   !a", "Both, one of them, not."),
];

/// A Lua condition: its script in a window of its own, the options it asks for, its mistakes.
pub fn lua(ui: &mut Ui, cx: &mut Cx<'_>, own: Id, c: &mut Code) {
    let id = own.with("script");
    let mut open: bool = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if form::quiet(ui, if open { "Close script" } else { "Edit script" }).clicked() {
        open = !open;
    }
    let (mut source, mut values, trouble) = (c.source.clone(), c.values.clone(), c.trouble());
    let r = form::quiet(ui, "Examples...").hint("Puts a small script in place of this one.");
    Popup::menu(&r).show(|ui| {
        form::entries(ui);
        for (name, text) in SCRIPTS {
            if ui.button(*name).clicked() {
                (source, values) = ((*text).into(), Default::default());
            }
        }
    });
    ui.end_row();
    ui.vertical(|ui| {
        crate::tools::build::script::widgets(&mut values, &c.asks, ui, cx);
        if let Some(t) = &trouble {
            form::problem(ui, t.to_string());
        }
    });
    if open {
        let mut chosen = None;
        crate::tools::build::script::window(ui.ctx(), id.with("window"), "Lua mask", &mut source, trouble.as_ref(), &[], "Runs for every block a tool would change", &mut open, |ui, source| {
            let now = serde_json::json!({ "script": source, "values": crate::tools::keep::Field::get(&values) });
            chosen = presets::row(ui, "tool_masks_lua", &now);
        });
        if let Some(v) = chosen {
            source = v["script"].as_str().unwrap_or_default().to_owned();
            crate::tools::keep::Field::set(&mut values, &v["values"]);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, open));
    if source != c.source || values != c.values {
        crate::tools::build::script::colors(&source, cx);
        *c = Code::new(&source, values, cx.states);
    }
}
fn scripts<'a>(n: &'a mut Node, out: &mut Vec<&'a mut Code>) {
    match n {
        Node::Lua(c) => out.push(c),
        Node::Or(l) | Node::And(l) => l.iter_mut().for_each(|n| scripts(n, out)),
        Node::Not(n) | Node::Offset(_, n) => scripts(n, out),
        _ => {}
    }
}
/// True when the text changed and has to be read.
pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, text: &mut String, error: Option<&str>, root: &mut Node) -> bool {
    let mut read = false;
    ui.horizontal(|ui| {
        ui.label("Formula");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = form::quiet(ui, "Examples...").hint("Puts a ready formula in place of this one, to use or to change.");
            Popup::menu(&r).show(|ui| {
                form::entries(ui);
                for (name, formula) in FORMULAS {
                    if ui.button(*name).hint(format!("Writes {formula}")).clicked() {
                        (*text, read) = ((*formula).into(), true);
                    }
                }
            });
        });
    });
    let edit = egui::TextEdit::multiline(text).id_salt("mask text").hint_text("block = stone & surface").desired_rows(4).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace);
    read |= ui.add(edit).changed();
    if let Some(e) = error {
        form::problem(ui, e);
    }
    form::group(ui, "What you can write", false, |ui| {
        for (word, what) in WORDS {
            ui.label(RichText::new(*word).monospace().size(theme::SMALL));
            form::note(ui, *what);
            ui.add_space(2.0);
        }
    });
    form::group(ui, "Lua", true, |ui| {
        form::note(ui, "A small program that says true or false for each block.");
        let own = ui.make_persistent_id("mask lua");
        let mut all = Vec::new();
        scripts(root, &mut all);
        let none = all.is_empty();
        for (i, c) in all.into_iter().enumerate() {
            ui.push_id(i, |ui| ui.horizontal_wrapped(|ui| lua(ui, cx, own.with(i), c)));
        }
        if none {
            let r = form::quiet(ui, "+  Add Lua script").hint("The script has to agree as well as the rest of the mask.");
            Popup::menu(&r).show(|ui| {
                form::entries(ui);
                for (name, source) in SCRIPTS {
                    if ui.button(*name).clicked() {
                        let new = Node::Lua(Code::new(source, Default::default(), cx.states));
                        let old = std::mem::replace(root, Node::Sky);
                        *root = if let Node::And(mut l) = old { l.push(new); Node::And(l) } else { Node::And(vec![old, new]) };
                        tidy(root);
                    }
                }
            });
        }
    });
    debug_assert!(list(root).is_some());
    read
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::BlockMask;
    use crate::world::blocks::{Blocks, Reader};
    use std::sync::Arc;
    struct Air;
    impl Blocks for Air {
        fn get(&self, _: crate::world::P) -> u32 { 0 }
        fn section(&self, _: crate::world::S, _: &mut [u32; 4096]) -> bool { false }
    }
    #[test]
    fn examples_can_be_read() {
        let s = Arc::new(crate::world::states::sample());
        // Blocks the sample lacks are stone here.
        for (name, text) in FORMULAS {
            let text = ["grass_block", "dirt", "water"].iter().fold((*text).to_owned(), |t, b| t.replace(b, "stone"));
            Node::parse(&text, &s).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        for (name, text) in SCRIPTS {
            let c = Code::new(text, Default::default(), &s);
            let mut r = Reader::new(&Air);
            let n = (0..1000).filter(|i| c.test(&mut r, &s, [i % 10 - 5, i / 10 % 10 * 10, i / 100])).count();
            assert!(c.trouble().is_none(), "{name}: {:?}", c.trouble());
            assert!(n < 1000 && (n > 0 || *name == "Air above"), "{name}: {n}");
        }
    }
}
