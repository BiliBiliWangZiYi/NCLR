// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Turns the game's buttons and sliders, once drawn, into the original's.
use crate::game::{Game, Screen};
use horizon_client::{
    hud::{HudAtlas, HudBatch, HudVertex, Rect},
    title::{Mode, Title},
};
use mod_dreamsmenu::{
    config,
    kit::{self, Fill, Look},
    settings, ui,
};

/// The size the game's own button and slider pictures have.
const PICTURE: [f32; 2] = [200.0, 20.0];

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Button { active: bool, lit: bool },
    Slider { lit: bool },
    Handle { lit: bool },
}

const PARTS: [(&str, Part); 7] = [
    ("button", Part::Button { active: true, lit: false }),
    ("button_highlighted", Part::Button { active: true, lit: true }),
    ("button_disabled", Part::Button { active: false, lit: false }),
    ("slider", Part::Slider { lit: false }),
    ("slider_highlighted", Part::Slider { lit: true }),
    ("slider_handle", Part::Handle { lit: false }),
    ("slider_handle_highlighted", Part::Handle { lit: true }),
];

type Quad = [HudVertex; 6];

/// Left, top, right and bottom of what `of` gives for a quad's corners.
fn bounds(quads: &[Quad], of: impl Fn(&HudVertex) -> [f32; 2]) -> [f32; 4] {
    quads.iter().flatten().map(of).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, [x, y]| {
        [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    })
}

/// A button or slider as the game drew it.
struct Widget {
    rect: kit::Rect,
    /// The top and bottom a list cut it at.
    cut: [f32; 2],
}

impl Widget {
    fn new(quads: &[Quad], picture: &Rect) -> Self {
        let [x0, y0, x1, y1] = bounds(quads, |v| v.pos);
        let [_, v0, _, v1] = bounds(quads, |v| v.uv).map(|v| (v - picture.v0) / (picture.v1 - picture.v0));
        let (mut top, mut bottom, mut cut) = (y0, y1, [f32::MIN, f32::MAX]);
        if v0 > 0.01 {
            (top, cut[0]) = (y1 - PICTURE[1], y0);
        }
        if v1 < 0.99 {
            (bottom, cut[1]) = (top + PICTURE[1], y1);
        }
        Self { rect: [x0, top, x1 - x0, bottom - top], cut }
    }
}

/// How many quads the first widget has. The next one can come right after it, with no words
/// between them when a list cut those off: it starts at its picture's left again, no lower.
fn length(quads: &[Quad], picture: &Rect, same: impl Fn(&Quad) -> bool) -> usize {
    let starts = |pair: &[Quad]| {
        let [before, now] = [0, 1].map(|i| bounds(&pair[i..=i], |v| v.uv));
        let [above, here] = [0, 1].map(|i| bounds(&pair[i..=i], |v| v.pos));
        let near = 1.0e-6;
        let repeats = here[0] == above[0] && here[1] == above[3];
        now[0] <= picture.u0 + near && now[1] <= before[1] + near && !repeats
    };
    1 + quads.windows(2).take_while(|pair| same(&pair[1]) && !starts(pair)).count()
}

/// A box as two triangles.
fn boxed(([x, y, w, h], argb): Fill, [top, bottom]: [f32; 2], atlas: &HudAtlas) -> Option<Quad> {
    let (y0, y1) = (y.max(top), (y + h).min(bottom));
    let white = atlas.white;
    let uv = [(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0];
    let corners = [[x, y0], [x + w, y0], [x + w, y1], [x, y1]];
    (y1 > y0).then(|| {
        [0, 1, 2, 0, 2, 3].map(|i| HudVertex {
            pos: corners[i],
            uv,
            color: abgr(argb),
            depth: 0.0,
            glint_uv: [0.0; 2],
            cit_tint: u32::MAX,
            text: 0,
        })
    })
}

pub fn abgr(argb: u32) -> u32 {
    argb & 0xFF00_FF00 | (argb & 0xFF) << 16 | argb >> 16 & 0xFF
}

/// Whether the open screen has the original's buttons: all of them outside a world, and the
/// settings inside one.
pub fn wanted(game: &Game<'_>) -> bool {
    let [on, everywhere] = config::read(|c| [c.enabled && c.kit_buttons, c.kit_buttons_everywhere]);
    on && (game.title.is_some()
        || everywhere && matches!(game.screen, Screen::Paused | Screen::Options | Screen::WorldOptions))
}

/// The game's Done on the options' first page, as it is drawn, and as it is seen: to the right of
/// the mod's own button.
fn done([w, h]: [f32; 2]) -> [kit::Rect; 2] {
    let x = (w / 2.0).floor();
    [[x - 100.0, h - 27.0, 200.0, 20.0], [x + 5.0, h - 27.0, 150.0, 20.0]]
}

/// Where the game should find the mouse for what is seen under it, in GUI pixels.
pub fn pointer([x, y]: [f64; 2], size: [f64; 2]) -> [f64; 2] {
    let size = size.map(|v| v as f32);
    let [drawn, seen] = done(size);
    let inside = |rect| ui::inside(rect, [x as f32, y as f32]);
    if !mod_dreamsmenu::on_options() || !(f64::from(drawn[1])..f64::from(drawn[1] + drawn[3])).contains(&y) {
        return [x, y];
    }
    let own = settings::entry(size);
    if inside(seen) {
        [x.min(f64::from(drawn[0] + drawn[2]) - 1.0), y]
    } else if inside(own) {
        // Kept off Done, which the game still has there.
        let left = f64::from(own[0]);
        [left + (x - left) * (f64::from(drawn[0] - own[0]) - 1.0) / f64::from(own[2]), y]
    } else {
        [f64::from(own[0]) - 1.0, y]
    }
}

/// Goes through what a frame's screens drew. The first quad of each widget becomes all of its
/// boxes, and its words follow in the original's colours.
pub fn dress(atlas: &HudAtlas, kit: bool, title: Option<&Title>, batch: &mut HudBatch) {
    let size = [batch.width, batch.height];
    let moved = mod_dreamsmenu::on_options().then(|| done(size));
    if !kit && moved.is_none() {
        return;
    }
    let parts: Vec<(&Rect, Part)> = PARTS
        .iter()
        .filter_map(|(name, part)| Some((atlas.sprites.get(format!("gui/sprites/widget/{name}").as_str())?, *part)))
        .collect();
    let part_of = |quad: &Quad| {
        let [u0, v0, u1, v1] = bounds(std::slice::from_ref(quad), |v| v.uv);
        let near = 1.0e-6;
        parts.iter().find(|(r, _)| {
            quad[0].text == 0 && u0 >= r.u0 - near && v0 >= r.v0 - near && u1 <= r.u1 + near && v1 <= r.v1 + near
        })
    };
    // Resting on Singleplayer is what the title is for: its button is green.
    let primary = title
        .filter(|t| mod_dreamsmenu::on_title() && matches!(t.mode, Mode::Main))
        .and_then(|t| t.init_children(size[0], size[1], atlas).into_iter().find(|c| c.label == "menu.singleplayer"))
        .map(|c| super::fnr_dreams_title::seen(c.bounds));
    let quads = batch.vertices.as_chunks::<6>().0;
    if quads.len() * 6 != batch.vertices.len() {
        return;
    }
    let mut out: Vec<HudVertex> = Vec::with_capacity(batch.vertices.len());
    // Where each quad went.
    let mut places: Vec<u32> = Vec::with_capacity(quads.len() + 1);
    // The last widget: its place, its own colours, and how far its words move.
    let mut current: Option<(kit::Rect, Look, [f32; 2])> = None;
    let mut i = 0;
    while i < quads.len() {
        let Some(&(picture, part)) = part_of(&quads[i]) else {
            places.push(out.len() as u32);
            let mut quad = quads[i];
            if let Some((rect, look, shift)) = current {
                let [x0, y0, x1, y1] = bounds(&quads[i..=i], |v| v.pos);
                let middle = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
                if !ui::inside(rect, middle) {
                    current = None;
                } else {
                    for v in &mut quad {
                        v.pos = [v.pos[0] + shift[0], v.pos[1] + shift[1]];
                    }
                    if kit && quad[0].text > 0 && !recolour(&mut quad, look) {
                        i += 1;
                        continue;
                    }
                }
            }
            out.extend_from_slice(&quad);
            i += 1;
            continue;
        };
        let count = length(&quads[i..], picture, |q| part_of(q).is_some_and(|p| p.1 == part));
        let group = &quads[i..i + count];
        i += count;
        places.extend(std::iter::repeat_n(out.len() as u32, count));
        let widget = Widget::new(group, picture);
        let go = moved.filter(|[drawn, _]| widget.rect == *drawn && matches!(part, Part::Button { .. })).map(|m| m[1]);
        if !kit {
            // Only Done changes: its middle gives way.
            let Some(to) = go else {
                out.extend(group.iter().flatten());
                current = None;
                continue;
            };
            out.extend(narrowed(group, widget.rect, to, picture).iter().flatten());
            let shift = [to[0] + to[2] / 2.0 - widget.rect[0] - widget.rect[2] / 2.0, 0.0];
            current = Some((widget.rect, Look { primary: false, active: true, hover: 0.0 }, shift));
            continue;
        }
        let rect = go.unwrap_or(widget.rect);
        let mut shift = [rect[0] + rect[2] / 2.0 - widget.rect[0] - widget.rect[2] / 2.0, 0.0];
        // The slider's picture is the disabled button's too: the handle after it tells them apart.
        let next = quads.get(i).and_then(part_of).copied();
        let handle = next.filter(|(_, part)| matches!(part, Part::Handle { .. }));
        let part = match (part, handle) {
            (Part::Button { active: false, lit }, Some(_)) => Part::Slider { lit },
            _ => part,
        };
        let (fills, look) = match part {
            Part::Button { active, lit } => {
                let look = Look { primary: primary == Some(rect), active, hover: kit::hover(rect, lit) };
                (kit::slab(rect, batch.scale, look), look)
            }
            Part::Slider { lit } => {
                let (mut value, mut lit) = (0.0, lit);
                if let Some((picture, part)) = handle {
                    let count = length(&quads[i..], picture, |q| part_of(q).is_some_and(|p| p.1 == part));
                    let knob = Widget::new(&quads[i..i + count], picture).rect;
                    value = (knob[0] - rect[0]) / (rect[2] - knob[2]).max(1.0);
                    lit |= part == Part::Handle { lit: true };
                    places.extend(std::iter::repeat_n(out.len() as u32, count));
                    i += count;
                }
                shift[1] = -2.0;
                let look = Look { primary: false, active: true, hover: kit::hover(rect, lit) };
                (kit::slider(rect, batch.scale, look, value), look)
            }
            Part::Handle { .. } => {
                out.extend(group.iter().flatten());
                continue;
            }
        };
        out.extend(fills.into_iter().filter_map(|fill| boxed(fill, widget.cut, atlas)).flatten());
        current = Some((widget.rect, look, shift));
    }
    places.push(out.len() as u32);
    let at = |v: u32| places[(v as usize / 6).min(places.len() - 1)];
    for (range, _) in &mut batch.blends {
        *range = at(range.start)..at(range.end);
    }
    batch.blends.retain(|(range, _)| !range.is_empty());
    if batch.blur_at != u32::MAX {
        batch.blur_at = at(batch.blur_at);
    }
    batch.vertices = out;
}

/// Gives a letter on a button the original's colour; its shadow goes, but for a green button's.
fn recolour(quad: &mut Quad, look: Look) -> bool {
    let color = quad[0].color;
    let brightest = [0, 8, 16].map(|s| color >> s & 0xFF).into_iter().max().unwrap_or(0);
    let to = match color & 0xFF_FFFF {
        0xFF_FFFF if look.active => kit::TEXT,
        0xFF_FFFF | 0xA0_A0A0 => kit::TEXT_OFF,
        _ if brightest >= 0x40 => return true,
        _ if look.primary && look.active => kit::GREEN_SHADOW,
        _ => return false,
    };
    for v in quad {
        v.color = v.color & 0xFF00_0000 | abgr(to) & 0xFF_FFFF;
    }
    true
}

/// A button's quads in a narrower place: its ends stay whole and its middle is cut.
fn narrowed(quads: &[Quad], from: kit::Rect, to: kit::Rect, picture: &Rect) -> Vec<Quad> {
    const END: f32 = 3.0;
    let texel = (picture.u1 - picture.u0) / PICTURE[0];
    let right = to[0] + to[2];
    let mut out = Vec::with_capacity(quads.len() * 2);
    for quad in quads {
        let [x0, _, x1, _] = bounds(std::slice::from_ref(quad), |v| v.pos);
        // The part before the right end, and the part in it.
        let ends = [from[0] + from[2] - END, from[0] + from[2]];
        for (left, limit, moved, stop) in [
            (from[0], ends[0], to[0] - from[0], right - END),
            (ends[0], ends[1], right - ends[1], right),
        ] {
            let [a, b] = [x0.max(left), x1.min(limit)];
            let [to_a, to_b] = [a + moved, (b + moved).min(stop)];
            if a >= b || to_a >= to_b {
                continue;
            }
            let mut part = *quad;
            for v in &mut part {
                let (now, then) = if v.pos[0] == x0 { (a, to_a) } else { (a + to_b - to_a, to_b) };
                v.uv[0] += (now - v.pos[0]) * texel;
                v.pos[0] = then;
            }
            out.push(part);
        }
    }
    out
}
