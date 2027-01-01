// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Moves what the title screen drew to the left, where the original has it, and the mouse with it.
use crate::game::Game;
use horizon_client::{hud::{Blend, HudAtlas, HudBatch, HudVertex}, title::{Mode, Title}};
use mod_dreamsmenu::{title as layout, ui};
use std::{ops::Range, sync::Mutex};

/// How the title's column moves, in GUI pixels.
#[derive(Clone)]
struct Moved {
    /// To the right; below 0.
    x: f32,
    up: f32,
    /// The top of the buttons, as the game has them, and what is under them all.
    top: f32,
    bottom: f32,
    middle: f32,
    /// Each button as the game has it, and as it is seen.
    places: Vec<([f32; 4], [f32; 4])>,
}

impl Moved {
    /// What the box is that this point of the game's is in.
    fn place(&self, at: [f32; 2]) -> Option<usize> {
        self.places.iter().position(|(from, _)| ui::inside(*from, at))
    }

    /// How far a button moves.
    fn way(&self, place: usize) -> [f32; 2] {
        let (from, to) = self.places[place];
        [to[0] - from[0], to[1] - from[1]]
    }
}

static MOVED: Mutex<Option<Moved>> = Mutex::new(None);

fn moved() -> Option<Moved> {
    MOVED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Finds out where the buttons of the title that is shown are this frame.
pub fn watch(shown: Option<&Title>, atlas: &HudAtlas, [w, h]: [f32; 2]) {
    let children = shown.filter(|t| matches!(t.mode, Mode::Main)).map(|t| t.init_children(w, h, atlas));
    let place = children.map(|children| {
        let column: Vec<(&str, [f32; 4])> =
            children.iter().map(|c| (c.label.as_str(), c.bounds)).filter(|(_, b)| b[1] < h - 20.0).collect();
        let middle = (w / 2.0).floor();
        let arranged = layout::arrange(&column, middle);
        let top = column.iter().map(|(_, b)| b[1]).fold(f32::MAX, f32::min);
        let bottom = column.iter().map(|(_, b)| b[1] + b[3]).fold(0.0, f32::max);
        let (x, up) = (layout::shift(w), layout::lift(h, top, bottom.max(arranged.about[1] + arranged.about[3])));
        let go = |[left, top, wide, tall]: [f32; 4]| [left + x, top - up, wide, tall];
        let (sound, about) = (arranged.sound.map(go), go(arranged.about));
        let seen: Vec<[f32; 4]> = arranged.boxes.into_iter().map(go).collect();
        layout::set_taken(seen.iter().copied().chain(sound).chain([about]).collect());
        layout::set_sound(sound);
        layout::set_about(Some(about));
        Moved { x, up, top, bottom, middle, places: column.iter().map(|c| c.1).zip(seen).collect() }
    });
    *MOVED.lock().unwrap_or_else(|e| e.into_inner()) = place;
}

/// A box of the title's, as the game has it, where it is seen.
pub fn seen(place: [f32; 4]) -> [f32; 4] {
    let found = moved().and_then(|m| m.places.into_iter().find(|(from, _)| *from == place));
    found.map_or(place, |(_, to)| to)
}

/// Where the game should find the mouse for what is seen under it.
pub fn pointer([x, y]: [f64; 2]) -> [f64; 2] {
    let Some(m) = moved() else { return [x, y] };
    if let Some(over) = m.places.iter().position(|(_, to)| ui::inside(*to, [x as f32, y as f32])) {
        let [right, down] = m.way(over).map(f64::from);
        return [x - right, y - down];
    }
    let across = f64::from(m.middle) - 102.0..f64::from(m.middle) + 102.0;
    let down = f64::from(m.top)..f64::from(m.bottom);
    // Nothing is where the game still has its buttons.
    if across.contains(&x) && down.contains(&y) { [-1.0, y] } else { [x, y] }
}

/// Before the game asks whether to open a link: it draws its plain title under that, without telling
/// the mods, so the scene takes that title's place.
pub fn cover(game: &Game<'_>, batch: &mut HudBatch) {
    if game.link_prompt.is_none() || game.title.is_none() {
        return;
    }
    let (Some((_, [w, h])), Some(metrics)) = (game.dynamic_textures.lookup(mod_dreamsmenu::SCENE), game.pointer_metrics()) else { return };
    batch.reset_with_gui_size(metrics.gui);
    let whole = [0.0, 0.0, batch.width, batch.height];
    game.native_sprite(batch, mod_dreamsmenu::SCENE, [0.0, 0.0, w as f32, h as f32], whole, None);
}

type Quad = [HudVertex; 6];

/// The splash is the only thing that stands askew.
fn is_askew(quad: &Quad) -> bool {
    let [a, b] = [quad[0].pos, quad[1].pos];
    (a[0] - b[0]).abs() > 0.01 && (a[1] - b[1]).abs() > 0.01 && {
        let c = quad[2].pos;
        ![a, b].iter().any(|p| (p[0] - c[0]).abs() < 0.01 || (p[1] - c[1]).abs() < 0.01)
    }
}

/// Where what the title drew goes, quad after quad. It draws the logo, the splash and the lines at the
/// top and bottom, then its buttons in their order, and at last the words about the one under the
/// mouse, which go where that button goes. Those words begin at the number that comes with it.
fn ways(m: &Moved, quads: &[Quad], height: f32, over: Option<usize>) -> (Vec<[f32; 2]>, usize) {
    let mut button = None;
    let mut has_words = false;
    let mut is_after = false;
    let mut after = 0;
    let ways = quads
        .iter()
        .map(|quad| {
            let [x0, y0, x1, y1] = quad.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, v| {
                [b[0].min(v.pos[0]), b[1].min(v.pos[1]), b[2].max(v.pos[0]), b[3].max(v.pos[1])]
            });
            // A button begins with its picture; its words may be wider than it.
            if quad[0].text > 0 {
                has_words = true;
            } else if !is_after && let found = m.place([(x0 + x1) / 2.0, (y0 + y1) / 2.0]) && found != button {
                // The words about a button may lie over one that came before.
                is_after = found < button;
                button = found;
                has_words = false;
            } else if button.is_some() && has_words {
                is_after = true;
            }
            after += usize::from(!is_after);
            if is_after {
                over.map_or([0.0; 2], |over| m.way(over))
            } else if let Some(button) = button {
                m.way(button)
            } else if y1 <= 13.0 || y0 >= height - 20.0 {
                [0.0; 2]
            } else {
                [m.x, 0.0]
            }
        })
        .collect();
    (ways, after)
}

/// Moves the logo, the splash and the buttons, and the splash in front of the buttons, as in the
/// original's game. What the mod draws after the title begins with `scene`, its own picture, used a
/// second time.
pub fn lay(batch: &mut HudBatch, scene: u32) {
    let Some(m) = moved() else { return };
    let mut used = batch.blends.iter().filter(|b| b.1 == Blend::DynamicTexture(scene)).map(|b| b.0.clone());
    let Some(first) = used.next().map(|r| r.end) else { return };
    let last = used.next().map_or(batch.vertices.len() as u32, |r| r.start).max(first);
    let mouse = mod_dreamsmenu::mouse();
    let over = m.places.iter().position(|(_, to)| ui::inside(*to, mouse));
    let quads = batch.vertices[first as usize..last as usize].as_chunks_mut::<6>().0;
    let (ways, after) = ways(&m, quads, batch.height, over);
    for (quad, way) in quads.iter_mut().zip(&ways) {
        for v in quad {
            v.pos = [v.pos[0] + way[0], v.pos[1] + way[1]];
        }
    }
    for (range, blend) in &mut batch.blends {
        if (first..last).contains(&range.start)
            && let Blend::GuiFill(_, Some(clip)) | Blend::PackBlitClipped(_, clip) = blend
            && let Some([right, down]) = ways.get((range.start - first) as usize / 6)
        {
            let [x0, y0, x1, y1] = clip.map(f32::from_bits);
            *clip = [x0 + right, y0 + down, x1 + right, y1 + down].map(f32::to_bits);
        }
    }
    let splash = quads[..after].iter().position(is_askew);
    let count = splash.map_or(0, |from| quads[from..after].iter().take_while(|quad| is_askew(quad)).count());
    let quad = |i: usize| first + i as u32 * 6;
    // What is said about a button is over the mod's own buttons too.
    let whole = batch.vertices.len() as u32;
    to_front(batch, quad(after)..last, whole);
    if let Some(from) = splash {
        to_front(batch, quad(from)..quad(from + count), quad(after));
    }
}

/// Draws a part of the batch after what follows it, up to `end`.
fn to_front(batch: &mut HudBatch, part: Range<u32>, end: u32) {
    let (count, back) = (part.end - part.start, end - part.end);
    batch.vertices[part.start as usize..end as usize].rotate_left(count as usize);
    for (range, _) in &mut batch.blends {
        if part.contains(&range.start) {
            *range = range.start + back..range.end + back;
        } else if (part.end..end).contains(&range.start) {
            *range = range.start - count..range.end - count;
        }
    }
    batch.blends.sort_by_key(|(range, _)| range.start);
}
