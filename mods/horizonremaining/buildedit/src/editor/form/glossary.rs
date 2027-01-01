//! What settings do whose name leaves room for doubt. A control with a sentence of its own
//! (`.hint`) wins; for the others the card comes from here, over the whole row.
use super::{card, learn};
use egui::{Context, Id, Rect, Sense, Ui};
use std::cell::RefCell;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The tool or operation, or `""` for all; the setting as it is on screen; the sentence.
const ALL: &[(&str, &str, &str)] = &[
    ("", "Radius", "How far the brush reaches from its middle, in blocks."),
    ("", "Strength", "How much one pass changes. Low values let you work your way there."),
    ("", "Seed", "The number behind the randomness. The same seed always gives the same result."),
    ("", "Extend to ground", "Fills the room below with the lowest blocks until they meet the ground."),
    ("", "Copy air", "Air in the box is copied as well and clears what stands in its place later."),
    ("", "Copy entities", "Item frames, armour stands and other entities come along."),
    ("", "Across corners", "Blocks that only touch at an edge or a corner count as connected."),
    ("", "Up", "Also spreads upwards from the block you click."),
    ("", "Down", "Also spreads downwards from the block you click."),
    ("", "Sideways", "Also spreads to the sides of the block you click."),
    ("", "Block limit", "Stops after this many blocks, so that one click cannot take the whole world."),
    ("", "Match", "What has to be the same for a block to belong to the one you click."),
    ("", "Transition", "How the steps between two blocks are spread: hard, even, or gentle at both ends."),
    ("", "Position", "The corner with the smallest coordinates, in blocks of the world."),
    ("", "Place air", "Air in the copy clears the blocks that stand in its place."),
    ("", "Apply tool mask", "Places blocks only where the tool mask allows it."),
    ("", "Rotate", "Turns the copy around its middle, in degrees for each axis."),
    ("", "Scale", "The size compared with the original. 2 doubles it, 0.5 halves it."),
    ("", "Brush shape", "What the brush covers at once: click to see all shapes as pictures."),
    ("", "Pattern", "How the blocks lie among each other: click to see all patterns as pictures."),
    ("script_brush", "Paints", "The rule that decides which block comes where; your own script is the last one."),
    ("", "Resample", "How blocks are chosen when the copy is turned freely or has another size. Smooth rounds the steps."),
    ("", "Flip", "Mirrors the copy along an axis."),
    ("", "Close the ring", "Joins the last point to the first one, so that the line closes."),
    ("", "Tags", "Words to find a blueprint by later."),
    ("box_select", "Corners", "Whether a corner is the block you point at or the empty place in front of it."),
    ("box_select", "Takes", "What of the box is selected: all of it, only its blocks or only its empty places."),
    ("box_select", "Size", "How many blocks the box takes up along each axis."),
    ("freehand_select", "Shape", "The form of the brush you select with."),
    ("freehand_select", "Include air", "Selects the empty places the brush passes too."),
    ("lasso_select", "Depth", "How far behind the first block the selection goes on, seen from the camera."),
    ("lasso_select", "Plants and water too", "Selects grass, flowers, water and other blocks you can walk through too."),
    ("magic_select", "Jump over gaps", "How large a gap may be. 1 takes only blocks that touch each other."),
    ("magic_select", "Surface only", "Takes only blocks with air beside them and leaves the inside alone."),
    ("ruler", "Parts", "Divides the measured line into this many equal parts."),
    ("annotation", "Mode", "Draw, outline blocks, write or show a picture, or erase and move what is there."),
    ("annotation", "Colour", "The colour of the next annotation."),
    ("annotation", "Width", "How thick the line is, or how wide the picture."),
    ("annotation", "Line", "Draw freely, set straight lines, or pull up a box."),
    ("annotation", "Shadow", "Puts a dark shadow behind the letters, so they stand out."),
    ("annotation", "Opacity", "How much the picture hides what lies behind it."),
    ("painter", "Paint with", "What the brush lays: the block in hand, the clipboard, or a gradient."),
    ("gradient_painter", "Direction", "Which way the blocks change: from the middle of the brush, upwards, along your stroke, or between points."),
    ("", "Covers", "What a click paints: under the brush, all of a wall or floor, or the selection."),
    ("gradient_painter", "Blocks meet", "Clean layers, or blocks scattered into each other."),
    ("gradient_painter", "Start", "The block where the gradient begins."),
    ("gradient_painter", "End", "The block where the gradient ends."),
    ("gradient_painter", "Outside", "How far out the last block begins."),
    ("gradient_painter", "Centre", "The point the rings of blocks grow from."),
    ("gradient_painter", "Heights", "By itself it takes the height of the selection, or of the brush. You can also type both heights."),
    ("gradient_painter", "Beyond the ends", "What is painted before the first and after the last block: the same block, nothing, or the run once more."),
    ("biome_painter", "Full height", "Changes the biome over the full height of the world, not only in the brush."),
    ("shape", "Shape", "The form you place."),
    ("shape", "Flat shape", "Forms that are flat, one layer thick unless you choose more."),
    ("shape", "Diameter", "The size from one side to the other, in blocks."),
    ("shape", "Size per axis", "Gives length, height and width a value of their own."),
    ("shape", "Boxiness", "How boxy the form is. 2 is round, higher values come close to a cube."),
    ("shape", "Ring thickness", "How thick the ring is, compared with the whole."),
    ("shape", "Sides", "How many straight sides the form has."),
    ("shape", "Turns", "How many times the spiral goes round."),
    ("shape", "Line width", "How thick the ring or line is, compared with the whole."),
    ("shape", "Thickness", "How thick the form is, in blocks."),
    ("shape", "Hollow", "Leaves the inside empty and keeps only a wall."),
    ("shape", "Wall thickness", "How thick the wall of a hollow form is, in blocks."),
    ("shape", "Place by its", "Whether the form stands on the block you point at, or has its middle there."),
    ("shape", "Arrows follow", "The form: they turn along with it. The world: they always point north, east and up."),
    ("path", "Curve", "How the line runs between its points: straight, hanging like a rope, or in a curve."),
    ("path", "Hangs down", "How far the rope hangs down between two points."),
    ("path", "Arch upwards", "Turns the rope upside down, so that it makes an arch."),
    ("path", "Cross-section", "What runs along the line: round, flat, pointed, or the clipboard."),
    ("path", "Radius", "How thick the path is, from its middle to its edge."),
    ("path", "Own block", "Gives this point a block of its own. The path changes over to it."),
    ("path", "Own radius", "Gives this point a thickness of its own."),
    ("path", "Tilt", "Tilts the path to one side at this point, in degrees."),
    ("modelling", "Surface", "How the points are joined into a surface."),
    ("text", "Direction", "The side the text faces."),
    ("text", "Depth", "How many blocks thick the letters are."),
    ("text", "Font", "The typeface of the letters. The list shows your own words in each of them."),
    ("text", "Font style", "Bold, italic and the other faces of this font."),
    ("text", "Style", "Filled letters, only their outline, or filled ones with an outline, a shadow or a board of another block."),
    ("text", "Align lines", "Where shorter lines stand when the text has several."),
    ("text", "Letter spacing", "More room between the letters, in blocks. Below 0 they move together."),
    ("text", "Line spacing", "More room between the lines, in blocks."),
    ("stamp", "Offset", "Moves this one away from the place you click, in blocks."),
    ("stamp", "Share", "How often this one is taken compared with the others."),
    ("stamp", "Place", "At once places when you let go. After Enter lets you move each stamp first."),
    ("stamp", "Random turn", "Turns each stamp by chance, so that copies look different."),
    ("stamp", "Random flip", "Mirrors each stamp by chance, so that copies look different."),
    ("stamp", "Points to", "The side of the ground the stamps stand on."),
    ("stamp", "Mask looks at", "Tests the tool mask with the blocks of the stamp, the blocks in the world, or both."),
    ("modify", "Mode", "Make copies in a row or a ring, or turn, twist and bend the blocks themselves."),
    ("modify", "Axis", "The axis the copies go round."),
    ("modify", "Angle", "How far each copy is turned from the one before."),
    ("modify", "Copies", "How many copies are made."),
    ("modify", "Distance in", "Measure the distance between copies in blocks, or in sizes of the selection."),
    ("modify", "Distance", "The distance from one copy to the next."),
    ("modify", "Turns round", "The point everything turns around and grows from."),
    ("sculpt_draw", "Carve instead", "Carves into the surface instead of building it up."),
    ("rock", "Roughness", "How rough the rock is. 0 gives a smooth ball."),
    ("rock", "Smoothing", "Rounds off the roughness afterwards."),
    ("fluid_ball", "Fluid", "Water or lava, or snow that lies down in layers."),
    ("fluid_ball", "Flow length", "How far the fluid runs away from the brush."),
    ("fluid_ball", "Dry up loose fluid", "Clears flowing water and lava that nothing feeds any more."),
    ("elevation", "Mode", "Raise or lower the ground, or level it to the height where you start."),
    ("elevation", "Apply", "Keep changing while you hold the button, or once for each stroke."),
    ("elevation", "Speed", "How many blocks the ground rises or falls in a second."),
    ("elevation", "Amount", "How many blocks one stroke raises or lowers the ground."),
    ("elevation", "Smoothing", "Evens out the ground while you work on it."),
    ("elevation", "Hill shape", "How the effect fades from the middle of the brush to its edge."),
    ("elevation", "Picture", "The grey picture that gives the hill its form. White is high."),
    ("elevation", "File", "Reads a heightmap from a picture on your computer."),
    ("slope", "Sharpness", "How closely the ground follows the slope. Low values leave a soft edge."),
    ("slope", "Form", "Plane makes a flat slope. Cone falls off to all sides."),
    ("smooth", "Mode", "Keep leaves as many blocks as before. Take off removes some, Add on adds some."),
    ("smooth", "Blocks left", "How many blocks are left afterwards, compared with before."),
    ("distort", "Distance", "How far blocks are moved at most."),
    ("distort", "Distance per axis", "Gives each direction a distance of its own."),
    ("roughen", "Amount", "How many of the blocks that qualify are taken away."),
    ("shatter", "Piece size", "How large the pieces are, in blocks."),
    ("shatter", "Crack width", "How wide the cracks between the pieces are."),
    ("shatter", "Cracks", "In all directions, or as straight cuts along one axis."),
    ("extrude", "Direction", "Pull out adds layers to the face you click. Push in takes them away."),
    ("autoshade", "From", "Where the light comes from: you, lights you set, or an angle."),
    ("autoshade", "Direction", "The compass direction the sun shines from."),
    ("autoshade", "Height", "How high the sun stands. Low suns make long shadows."),
    ("autoshade", "Dark corners", "Darkens corners and gaps where less light gets in."),
    ("autoshade", "Bounced light", "Light that bounces off lit blocks brightens the shadows."),
    ("autoshade", "Bounces", "How often light is thrown back. More takes longer."),
    ("autoshade", "Mixed edges", "Mixes the blocks where two shades meet, so no hard line shows."),
    ("", "Size", "How far the brush reaches from its middle, in blocks."),
    ("", "Threshold", "Where the pattern ends. Higher leaves less of it."),
    ("extrude", "Layers", "How many layers one click adds or takes away."),
    ("", "Old selection", "What happens to blocks that are selected already when you select more."),
    ("", "Scale per axis", "Lets you stretch the pattern in one direction, for layers or streaks."),
    ("", "Type", "The kind of pattern. Simplex makes soft patches, others make cells or plain chance."),
    ("", "Split by", "Give each block a limit in the pattern, or a share of all blocks."),
    ("", "Patch size", "How large the patches of the pattern are, in blocks."),
    ("", "Patch size X", "How long the patches are from west to east, in blocks."),
    ("", "Patch size Y", "How high the patches are, in blocks."),
    ("", "Patch size Z", "How long the patches are from north to south, in blocks."),
    ("", "Wave size", "How large the waves are, in blocks."),
    ("", "Wave size X", "How large the waves are from west to east, in blocks."),
    ("", "Wave size Y", "How high the waves are, in blocks."),
    ("", "Wave size Z", "How large the waves are from north to south, in blocks."),
    ("shape", "Size X", "How long the form is from west to east, in blocks."),
    ("shape", "Size Y", "How high the form is, in blocks."),
    ("shape", "Size Z", "How long the form is from north to south, in blocks."),
    ("modify", "Move along", "How far everything moves on the way round. It makes a spiral."),
    ("analyze", "Count air", "Lists the empty places in the selection too."),
    ("animated_rebuild", "I have a copy", "Tick this once the world, or the build in it, is saved somewhere else."),
    ("fill", "Block", "What the selection is filled with. Click it to choose another one from the library."),
    ("fill_outline", "Block", "What the shell is made of. Click it to choose another one from the library."),
    ("fill_walls", "Block", "What the walls are made of. Click it to choose another one from the library."),
    ("fill_top", "Block", "What the top layer is made of. Click it to choose another one from the library."),
    ("fill_bottom", "Block", "What the lowest layer is made of. Click it to choose another one from the library."),
    ("save_blueprint", "File type", "What the file is for: this editor, Litematica, WorldEdit or structure blocks. The last choice is kept."),
    ("save_blueprint", "Folder", "Where the file is kept. The blueprint window can make new folders."),
    ("select_distort", "Distance", "How far the edge of the selection moves at most."),
    ("select_expand", "Blocks", "How far the selection grows to every side."),
    ("select_shrink", "Blocks", "How much the selection loses on every side."),
    ("select_smooth", "Softness", "How far it looks around each block. Higher rounds off larger bumps."),
    ("select_smooth", "Holds from", "How much round a block must be selected for it to stay. Higher takes more away."),
    ("", "Display context", "How an item is posed: as in a hand, on a head, on the ground or in a frame."),
    ("", "Line width", "After how many pixels the text goes on in a new line."),
    ("", "Text opacity", "How solid the letters are. 255 is fully solid."),
    ("", "Alignment", "Whether lines of text stand at the left, in the middle or at the right."),
    ("", "See through", "The text can be seen through walls."),
    ("", "Default background", "The grey background that chat messages have."),
    ("", "Response", "The player's arm swings when they click the area."),
    ("", "Billboard", "Whether it turns to whoever looks at it: not at all, around one axis, or fully."),
    ("", "View range", "From how far it can be seen. 1 is about 64 blocks."),
    ("", "Culling width", "It is drawn only while a box this wide is on screen. 0 always draws it."),
    ("", "Culling height", "It is drawn only while a box this high is on screen. 0 always draws it."),
    ("", "Interpolation ticks", "How long a change of its form takes, in ticks. 20 are a second."),
    ("", "Teleport ticks", "How long it glides to a new place, in ticks. 20 are a second."),
    ("", "Glowing", "Draws a bright outline round it that shows through walls."),
    ("", "Shadow radius", "How large the shadow below it is, in blocks. 0 is none."),
    ("", "Shadow strength", "How dark the shadow below it is."),
];

/// Words other editors use, or this one used before: the tool, the word, the setting's name now.
/// The search finds a setting by both.
pub const OLD: &[(&str, &str, &str)] = &[
    ("elevation", "Falloff", "Hill shape"),
    ("shape", "Cuboid", "Shape"),
    ("shape", "Octahedron", "Shape"),
    ("shape", "Torus", "Shape"),
    ("shape", "Dodecahedron", "Shape"),
    ("shape", "Icosahedron", "Shape"),
    ("shape", "Superellipse", "Flat shape"),
    ("shape", "Plane", "Flat shape"),
    ("elevation", "Heightmap", "Picture"),
    ("elevation", "Flatten", "Mode"),
    ("elevation", "Y limit", "Reach up and down"),
    ("gradient_painter", "Interpolation", "Blocks meet"),
    ("gradient_painter", "Blending", "Blocks meet"),
    ("gradient_painter", "Clamp to edge", "Beyond the ends"),
    ("gradient_painter", "Shape", "Direction"),
    ("weld", "Threshold", "Fills from"),
    ("melt", "Threshold", "Holds from"),
    ("distort", "Scale", "Wave size"),
    ("roughen", "Ratio", "Amount"),
    ("roughen", "Faces", "Open sides"),
    ("shatter", "Scale", "Piece size"),
    ("blend", "Range", "Reach"),
    ("sculpt_draw", "Invert", "Carve instead"),
    ("sculpt_draw", "Mask Y", "Only up and down"),
    ("sculpt_draw", "Denoise", "Tidy up"),
    ("smooth", "Stable, melt, grow", "Mode"),
    ("smooth", "Block ratio", "Blocks left"),
    ("rock", "Noise radius", "Bump size"),
    ("rock", "Noisiness", "Roughness"),
    ("rock", "Meld strength", "Blend into the ground"),
    ("extrude", "Expand, shrink", "Direction"),
    ("extrude", "Displace", "Move the layer"),
    ("extrude", "Compare", "Match"),
    ("floodfill", "Detect leaks", "Show leaks"),
    ("magic_select", "Compare", "Match"),
    ("magic_select", "Range", "Jump over gaps"),
    ("fluid_ball", "Infinite sources", "New sources"),
    ("fluid_ball", "Quality", "Accuracy"),
    ("painter", "Tiled clipboard", "Paint with"),
    ("noise_painter", "Metaballs range", "Drop size"),
    ("lasso_select", "Non-solid", "Plants and water too"),
    ("modelling", "Looped", "Close the ring"),
    ("modelling", "Convex hull, Catmull-Rom, Bezier, triangle strip", "Surface"),
    ("modelling", "Offset", "Points beside blocks"),
    ("path", "Catenary, slack", "Hangs down"),
    ("path", "Catmull-Rom, Bezier, Bresenham, DDA", "Curve"),
    ("path", "Profile", "Cross-section"),
    ("path", "Roll", "Tilt"),
    ("path", "Looped", "Close the ring"),
    ("path", "Keep existing", "Only fill empty space"),
    ("shape", "Exponent", "Boxiness"),
    ("shape", "Cutoff", "Part kept"),
    ("shape", "Metaball", "Melt at the edges"),
    ("shape", "Pivot", "Place by its"),
    ("shape", "Gizmo", "Arrows follow"),
    ("shape", "Keep existing", "Only fill empty space"),
    ("stamp", "Deferred", "Place"),
    ("stamp", "Gravity", "Settle on the ground"),
    ("stamp", "Random yaw, rotation", "Random turn"),
    ("stamp", "Radius", "Size"),
    ("modify", "Offset", "Distance"),
    ("modify", "Pivot", "Turns round"),
    ("modify", "Count", "Copies"),
    ("modify", "Revolve, translate, rotate", "Mode"),
    ("annotation", "Billboard", "Always face me"),
    ("annotation", "Hit fluids", "Stop at water"),
    ("autoshade", "Ambient occlusion, AO", "Dark corners"),
    ("autoshade", "Global illumination, GI", "Bounced light"),
    ("autoshade", "Dither", "Mixed edges"),
];

/// Every setting of a tool or operation that can be searched for: whose it is, its name, the older
/// words for it, and what it does.
pub fn settings() -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static str)> {
    let word = |place: &str, name: &str| OLD.iter().find(|o| o.0 == place && o.2 == name).map_or("", |o| o.1);
    let plain = ALL.iter().filter(|a| !a.0.is_empty()).map(move |a| (a.0, a.1, word(a.0, a.1), a.2));
    plain.chain(OLD.iter().filter(|o| !ALL.iter().any(|a| a.0 == o.0 && a.1 == o.2)).map(|o| (o.0, o.2, o.1, "")))
}
/// A setting someone looks for: it gets a frame for a moment, and its group opens.
static SOUGHT: Mutex<Option<(&'static str, Instant)>> = Mutex::new(None);
const SHOWN: Duration = Duration::from_millis(2500);
pub fn seek(name: &'static str) {
    *SOUGHT.lock().unwrap_or_else(|e| e.into_inner()) = Some((name, Instant::now()));
}
fn sought() -> Option<(&'static str, Duration)> {
    SOUGHT.lock().unwrap_or_else(|e| e.into_inner()).map(|s| (s.0, s.1.elapsed())).filter(|s| s.1 < SHOWN)
}
/// Whether the setting looked for lies in the group `title` of the tool in hand.
pub fn in_group(title: &str) -> bool {
    let Some((name, _)) = sought().filter(|s| s.1 < SHOWN / 2) else { return false };
    GROUPS.with_borrow(|g| g.iter().any(|g| PLACE.with_borrow(|p| g.0 == *p) && g.1 == name && g.2.split('/').any(|t| t == title)))
}

/// The sentence for `name` in the tool or operation in hand.
fn of(name: &str) -> Option<&'static str> {
    let find = |place: &str| ALL.iter().find(|a| a.0 == place && a.1 == name).map(|a| a.2);
    PLACE.with_borrow(|p| find(p)).or_else(|| find(""))
}
thread_local! {
    static PLACE: RefCell<&'static str> = const { RefCell::new("") };
    /// Where each setting lies: tool, name, the groups around it. Noted while defaults are learnt.
    static GROUPS: RefCell<Vec<(&'static str, String, String)>> = const { RefCell::new(Vec::new()) };
}
/// Settings in `add` belong to the tool or operation `id`.
pub fn within<R>(id: &'static str, add: impl FnOnce() -> R) -> R {
    let old = PLACE.replace(id);
    let r = add();
    PLACE.replace(old);
    r
}
#[derive(Clone, Default)]
struct Waits {
    id: Option<Id>,
    name: String,
    what: &'static str,
}
/// Settings that were on screen: tool, name, whether something says what they do.
#[cfg(test)]
pub static SEEN: Mutex<std::collections::BTreeMap<(&'static str, String), bool>> = Mutex::new(std::collections::BTreeMap::new());
#[cfg(test)]
pub fn told(name: &str) {
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert((PLACE.with_borrow(|p| *p), name.to_owned()), true);
}
/// A setting called `name` stands in `rect`.
pub fn note(ui: &mut Ui, rect: Rect, name: &str) {
    #[cfg(test)]
    {
        let here = PLACE.with_borrow(|p| *p);
        *SEEN.lock().unwrap_or_else(|e| e.into_inner()).entry((here, name.to_owned())).or_default() |= of(name).is_some();
    }
    if learn::learns() {
        let this = (PLACE.with_borrow(|p| *p), name.to_owned(), learn::scopes());
        GROUPS.with_borrow_mut(|g| if !g.contains(&this) { g.push(this) });
        return;
    }
    if let Some((_, since)) = sought().filter(|s| s.0 == name) {
        if since < SHOWN / 4 {
            ui.scroll_to_rect(rect, None);
        }
        let left = 1.0 - since.as_secs_f32() / SHOWN.as_secs_f32();
        ui.painter().rect_stroke(rect.expand2(egui::vec2(4.0, 1.0)), 4.0, egui::Stroke::new(1.5, super::theme::now().accent.gamma_multiply((left * 2.0).min(1.0))), egui::StrokeKind::Outside);
        ui.ctx().request_repaint();
    }
    if !ui.rect_contains_pointer(rect) {
        return;
    }
    let Some(what) = of(name) else { return };
    let id = Id::unique(("buildedit glossary", name)).with(ui.scope_id());
    ui.interact(rect, id, Sense::hover());
    ui.data_mut(|d| d.insert_temp(Id::NULL, Waits { id: Some(id), name: name.to_owned(), what }));
}
/// At the end of a frame: the card, unless a control has shown one of its own.
pub fn show(ctx: &Context) {
    let own = card::told(ctx);
    let Some(w) = ctx.data_mut(|d| d.remove_temp::<Waits>(Id::NULL)) else { return };
    if own {
        return;
    }
    if let Some(r) = w.id.and_then(|id| ctx.read_response(id)) {
        card::Hint::explain(r, &w.name, "", w.what);
        card::told(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::form::{self, Hint, testing::Hand};
    /// The texts on screen after the mouse has rested at `x`, `y`.
    fn seen(own: bool, on: &mut bool) -> String {
        let mut h = Hand::new();
        h.to(200.0, 12.0);
        let mut show = |h: &mut Hand| {
            h.frame(|ui| {
                within("shape", || {
                    let r = form::check(ui, on, "Hollow");
                    if own { r.hint("A sentence of its own here."); }
                });
                super::show(ui.ctx());
            })
        };
        (0..40).for_each(|_| _ = show(&mut h));
        let text = h.texts();
        h.down(200.0, 12.0);
        _ = show(&mut h);
        h.up(200.0, 12.0);
        _ = show(&mut h);
        text
    }
    #[test]
    fn a_setting_without_a_sentence_takes_the_one_from_here_and_still_works() {
        let mut on = false;
        let text = seen(false, &mut on);
        assert!(text.contains("Leaves the inside empty"), "{text}");
        assert!(on, "the click went to the card's rectangle");
        let text = seen(true, &mut on);
        assert!(text.contains("of its own") && !text.contains("Leaves"), "{text}");
    }
    #[test]
    fn every_sentence_is_one_and_belongs_to_something() {
        let tools: Vec<_> = crate::tools::all().iter().map(|t| t.id()).collect();
        let ops: Vec<_> = crate::ops::all().iter().map(|o| o.id()).collect();
        for (i, (place, name, what)) in ALL.iter().enumerate() {
            assert!(place.is_empty() || tools.contains(place) || ops.contains(place), "{place} is no tool");
            assert!(what.split_whitespace().count() > 3 && what.ends_with('.') && what.len() < 110, "{place} {name}: {what}");
            assert!(!name.is_empty() && !ALL[..i].iter().any(|a| a.0 == *place && a.1 == *name), "{place} {name} twice");
        }
        for (place, ..) in OLD {
            assert!(tools.contains(place) || ops.contains(place), "{place} is no tool");
        }
    }
}
