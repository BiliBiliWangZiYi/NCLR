// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Takes a skin's face apart into pieces that can move.
use super::rig::{BROW, Brows, Hat, LEFT_BROW, LEFT_EYE, MOUTH, PUPIL, RIGHT_EYE, Rect, Rig, SIZE, WHITE, is_brow};

/// Red, green, blue and alpha.
pub type Color = [u8; 4];

const CLEAR: Color = [0; 4];
/// How wide and high a skin is.
pub const SKIN: usize = 64;
pub const CELLS: usize = (SIZE * SIZE) as usize;

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<Color>,
}

impl Image {
    fn new(w: i32, h: i32, pixel: impl Fn([i32; 2]) -> Color) -> Self {
        Self { w: w as usize, h: h as usize, pixels: Rect::new(0, 0, w, h).cells().map(pixel).collect() }
    }

    /// The pixel there, or the nearest at the edge.
    pub fn at(&self, x: f32, y: f32) -> Color {
        let near = |v: f32, size: usize| (v.floor().max(0.0) as usize).min(size - 1);
        self.pixels[near(y, self.h) * self.w + near(x, self.w)]
    }
}

pub struct Eye {
    pub at: Rect,
    pub white: Image,
    pub pupil: Image,
    pub upper_lid: Image,
    pub lower_lid: Image,
}

pub struct Brow {
    /// Rectangles as x, y, width and height, on the face's pixels.
    pub pieces: Vec<[f32; 4]>,
    pub color: Color,
    /// On the hat's layer.
    pub raised: bool,
}

pub struct Parts {
    /// The skin with holes where the eyes and mouth are.
    pub skin: Vec<u8>,
    pub face: Image,
    pub eyes: [Eye; 2],
    pub brows: [Option<Brow>; 2],
    pub mouth_at: Rect,
    pub mouth: Image,
    pub inside: Image,
    /// What stands out as far as the hat does.
    pub raised: [bool; CELLS],
}

fn index([x, y]: [i32; 2]) -> usize {
    (y * SIZE + x) as usize
}

fn on_face([x, y]: [i32; 2]) -> bool {
    (0..SIZE).contains(&x) && (0..SIZE).contains(&y)
}

fn whole() -> impl Iterator<Item = [i32; 2]> {
    Rect::new(0, 0, SIZE, SIZE).cells()
}

/// The face as the editor shows it, with what of the hat moves, and the hat's layer.
pub fn layers(skin: &[u8], rig: &Rig) -> [[Color; CELLS]; 2] {
    let source = Source::new(skin);
    let merged = source.merged(&source.raised(rig));
    [merged.face, merged.hat]
}

/// The two layers of a skin's face.
struct Source {
    face: [Color; CELLS],
    hat: [Color; CELLS],
}

impl Source {
    fn new(skin: &[u8]) -> Self {
        let layer = |left: usize| std::array::from_fn(|i| {
            let at = (((8 + i / 8) * SKIN) + left + i % 8) * 4;
            [skin[at], skin[at + 1], skin[at + 2], skin[at + 3]]
        });
        Self { face: layer(8).map(solid), hat: layer(40) }
    }

    fn at(&self, at: [i32; 2]) -> Color {
        self.face[index(at)]
    }

    fn is_covered(&self, at: [i32; 2]) -> bool {
        self.hat[index(at)][3] >= 250
    }

    /// The colour on top there.
    fn seen(&self, at: [i32; 2]) -> Color {
        if self.is_covered(at) { solid(self.hat[index(at)]) } else { self.at(at) }
    }

    /// What of the hat's layer moves with the face, as the eyes or mouth are drawn on it.
    fn raised(&self, rig: &Rig) -> [bool; CELLS] {
        let mut out = [false; CELLS];
        if rig.hat != Hat::Merge {
            return out;
        }
        let mut eyes = 0;
        for part in (0..rig.zones.len()).filter(|&p| !is_brow(p) || rig.brows == Brows::Zone) {
            let cells: Vec<_> = rig.zones[part].cells().filter(|&at| rig.covers(part, at)).collect();
            let covered = cells.iter().filter(|&&at| self.is_covered(at)).count();
            let is_flat = || cells.iter().all(|&at| apart(self.at(at), self.at(cells[0])) <= 40);
            if covered == 0 || (covered < cells.len() && !is_flat()) || (is_brow(part) && !self.has_brow_on_hat(rig, part, &out)) {
                continue;
            }
            if matches!(part, LEFT_EYE | RIGHT_EYE) {
                eyes += 1;
            }
            for at in cells {
                out[index(at)] = true;
            }
        }
        // A mask over most of the face moves as a whole.
        let covered: Vec<_> = whole().filter(|&at| self.is_covered(at)).collect();
        if eyes == 2 && covered.len() * 5 >= CELLS * 3 {
            for at in covered {
                out[index(at)] = true;
            }
        }
        out
    }

    /// Whether what covers a brow is that brow and not hair.
    fn has_brow_on_hat(&self, rig: &Rig, brow: usize, raised: &[bool; CELLS]) -> bool {
        if rig.zones[brow - LEFT_BROW].cells().any(|at| raised[index(at)]) {
            return true;
        }
        let zone = rig.zones[brow];
        (zone.y..zone.y + zone.h)
            .flat_map(|y| [[zone.x - 1, y], [zone.x + zone.w, y]])
            .all(|at| !on_face(at) || !self.is_covered(at))
    }

    /// With what is raised drawn on the face itself.
    fn merged(&self, raised: &[bool; CELLS]) -> Self {
        let face = std::array::from_fn(|i| if raised[i] && self.hat[i][3] >= 250 { solid(self.hat[i]) } else { self.face[i] });
        Self { face, hat: self.hat }
    }

    /// The commonest colour around the eyes and below.
    fn skin_color(&self, rig: &Rig) -> Color {
        let top = rig.zones[LEFT_EYE].y.min(rig.zones[RIGHT_EYE].y);
        let plain = whole().filter(|&[x, y]| y >= top - 1 && !rig.any_covers([x, y])).map(|at| self.at(at));
        commonest(plain).or_else(|| commonest(self.face.into_iter())).unwrap_or(CLEAR)
    }

    /// The commonest colour right around a zone.
    fn around(&self, rig: &Rig, zone: Rect, other: Color, with_hat: bool) -> Color {
        let ring = Rect::new(zone.x - 1, zone.y - 1, zone.w + 2, zone.h + 2).cells();
        let ring = ring.filter(|&at| on_face(at) && !zone.contains(at) && !rig.any_covers(at));
        commonest(ring.map(|at| if with_hat { self.seen(at) } else { self.at(at) })).unwrap_or(other)
    }

    /// Dark pixels right above an eye.
    fn find_brow(&self, rig: &Rig, eye: Rect, skin: Color) -> Option<Rect> {
        let y = eye.y - 1;
        let ring = self.around(rig, eye, skin, false);
        let is_dark = |x: &i32| {
            let color = self.at([*x, y]);
            apart(color, ring) > 60 && brightness(color) < brightness(ring) - 30
        };
        let mut dark = (eye.x..eye.x + eye.w).filter(|x| y >= 0 && is_dark(x));
        let first = dark.next()?;
        Some(Rect::new(first, y, dark.last().unwrap_or(first) - first + 1, 1))
    }

    /// For a face without brows: a shade of the hair, or else of the skin.
    fn brow_color(&self, skin: Color) -> Color {
        let hair = commonest((0..SIZE).map(|x| self.at([x, 0]))).unwrap_or(skin);
        if brightness(hair) < brightness(skin) - 25 { shade(hair, 0.8) } else { shade(skin, 0.5) }
    }
}

impl Parts {
    /// `skin` is the RGBA of a skin 64 pixels square.
    pub fn new(skin: &[u8], rig: &Rig) -> Self {
        let original = Source::new(skin);
        let raised = original.raised(rig);
        let source = original.merged(&raised);
        let plain = source.skin_color(rig);
        let mut bare = source.face;
        let brows = [0, 1].map(|i| brow(&source, rig, i, plain, &raised, &mut bare));
        let eyes = [0, 1].map(|i| eye(&source, rig, rig.zones[i], plain, &raised, &bare));
        let mouth_at = rig.zones[MOUTH];
        let is_hole = |at: [i32; 2]| [LEFT_EYE, RIGHT_EYE, MOUTH].iter().any(|&p| rig.zones[p].contains(at));
        let face = Image::new(SIZE, SIZE, |at| if is_hole(at) { CLEAR } else { bare[index(at)] });
        let (wide, tall) = (mouth_at.w * 2, mouth_at.h * 2);
        let is_tongue = |[x, y]: [i32; 2]| y >= tall / 2 && (wide / 4..wide - wide / 4).contains(&x);
        Self {
            skin: without_face(skin, rig, &face, &raised),
            face,
            eyes,
            brows,
            mouth_at,
            mouth: Image::new(mouth_at.w, mouth_at.h, |[x, y]| source.at([mouth_at.x + x, mouth_at.y + y])),
            inside: Image::new(wide, tall, |at| if is_tongue(at) { [170, 74, 82, 255] } else { [52, 16, 22, 255] }),
            raised,
        }
    }
}

impl Parts {
    /// The colours of the brows, the eyes' whites and the pupils.
    pub fn colors(&self) -> [Option<[u8; 3]>; 3] {
        let rgb = |[r, g, b, _]: Color| [r, g, b];
        [
            self.brows.iter().flatten().next().map(|brow| rgb(brow.color)),
            self.eyes[0].white.pixels.first().copied().map(rgb),
            self.eyes.iter().find_map(|eye| dominant(eye.pupil.pixels.iter().copied())).map(rgb),
        ]
    }
}

/// The skin with this face, and without what of the hat moves with it.
fn without_face(skin: &[u8], rig: &Rig, face: &Image, raised: &[bool; CELLS]) -> Vec<u8> {
    let mut out = skin.to_vec();
    for [x, y] in whole() {
        let i = index([x, y]);
        let at = ((8 + y as usize) * SKIN + 8 + x as usize) * 4;
        out[at..at + 4].copy_from_slice(&face.pixels[i]);
        if rig.hat == Hat::Hide || raised[i] {
            out[at + 32 * 4..at + 33 * 4].fill(0);
        }
    }
    out
}

/// Lifts a brow off the face, leaving plain skin in `bare`.
fn brow(source: &Source, rig: &Rig, side: usize, plain: Color, raised: &[bool; CELLS], bare: &mut [Color; CELLS]) -> Option<Brow> {
    let part = LEFT_BROW + side;
    let eye = rig.zones[side];
    let chosen = rig.colors[BROW].map(|[r, g, b]| [r, g, b, 255]);
    let zone = match rig.brows {
        Brows::None => return None,
        Brows::Zone => Some(rig.zones[part]),
        Brows::Auto => source.find_brow(rig, eye, plain),
    };
    let drawn = source.brow_color(plain);
    let Some(zone) = zone else {
        let above = [eye.x as f32 - 0.1, eye.y as f32 - 1.0, eye.w as f32 + 0.2, 0.75];
        return Some(Brow { pieces: vec![above], color: chosen.unwrap_or(drawn), raised: false });
    };
    let behind = source.around(rig, zone, plain, false);
    let marked: Vec<_> = zone.cells().filter(|&at| rig.brows == Brows::Auto || rig.covers(part, at)).collect();
    let hairs: Vec<_> = marked.iter().copied().filter(|&at| apart(source.at(at), behind) > 40).collect();
    for &at in &marked {
        bare[index(at)] = behind;
    }
    let fill = dominant(hairs.iter().map(|&at| source.at(at))).unwrap_or(drawn);
    let is_explicit = rig.brows == Brows::Zone && rig.mask(part).is_some();
    let used = if hairs.is_empty() || is_explicit { marked } else { hairs.clone() };
    let color = dominant(used.iter().map(|at| if hairs.contains(at) { source.at(*at) } else { fill }));
    let up = used.iter().filter(|&&at| raised[index(at)]).count();
    Some(Brow { pieces: rows(&used), color: chosen.or(color).unwrap_or(drawn), raised: up * 2 > used.len() })
}

/// Rectangles that cover these pixels: runs of a row, joined with the same run in the row above.
fn rows(cells: &[[i32; 2]]) -> Vec<[f32; 4]> {
    let mut runs: Vec<Rect> = Vec::new();
    for &[x, y] in cells {
        match runs.last_mut().filter(|r| r.y == y && r.x + r.w == x) {
            Some(run) => run.w += 1,
            None => runs.push(Rect::new(x, y, 1, 1)),
        }
    }
    let mut out: Vec<Rect> = Vec::new();
    for run in runs {
        match out.iter_mut().find(|r| (r.x, r.w, r.y + r.h) == (run.x, run.w, run.y)) {
            Some(above) => above.h += 1,
            None => out.push(run),
        }
    }
    out.into_iter().map(|r| [r.x, r.y, r.w, r.h].map(|v| v as f32)).collect()
}

fn eye(source: &Source, rig: &Rig, zone: Rect, plain: Color, raised: &[bool; CELLS], bare: &[Color; CELLS]) -> Eye {
    let is_up = raised[index([zone.x, zone.y])];
    let around = source.around(rig, zone, plain, is_up);
    let mut white = CLEAR;
    let mut most = -1;
    for color in zone.cells().map(|at| source.at(at)) {
        if brightness(color) > most {
            (most, white) = (brightness(color), color);
        }
    }
    let has_white = most > 150 && most > brightness(around) + 20;
    let socket = if has_white { white } else { shade(around, 0.55) };
    let lid = |y: i32| Image::new(zone.w, zone.h, |[x, _]| {
        let at = [zone.x + x, y];
        let color = match on_face(at) {
            false => around,
            true if is_up => source.seen(at),
            true => bare[index(at)],
        };
        if apart(color, around) > 60 { around } else { color }
    });
    let pupil = Image::new(zone.w, zone.h, |[x, y]| {
        let color = source.at([zone.x + x, zone.y + y]);
        if has_white && apart(color, white) < 60 { CLEAR } else { color }
    });
    let socket = rig.colors[WHITE].map_or(socket, |[r, g, b]| [r, g, b, 255]);
    Eye {
        at: zone,
        white: Image::new(zone.w, zone.h, |_| socket),
        pupil: match rig.colors[PUPIL] {
            Some(color) => recolored(pupil, color),
            None => pupil,
        },
        upper_lid: lid(zone.y - 1),
        lower_lid: lid(zone.y + zone.h),
    }
}

/// In another colour, as light and dark as it was.
fn recolored(image: Image, color: [u8; 3]) -> Image {
    let seen: Vec<i32> = image.pixels.iter().filter(|c| c[3] > 16).map(|&c| brightness(c)).collect();
    let mean = (seen.iter().sum::<i32>() as f32 / seen.len().max(1) as f32).max(1.0);
    let paint = |c: Color| {
        if c[3] <= 16 {
            return c;
        }
        let [r, g, b, _] = shade([color[0], color[1], color[2], 255], (brightness(c) as f32 / mean).clamp(0.55, 1.45));
        [r, g, b, c[3]]
    };
    Image { pixels: image.pixels.into_iter().map(paint).collect(), ..image }
}

fn solid([r, g, b, _]: Color) -> Color {
    [r, g, b, 255]
}

fn brightness([r, g, b, _]: Color) -> i32 {
    (i32::from(r) * 299 + i32::from(g) * 587 + i32::from(b) * 114) / 1000
}

fn apart(a: Color, b: Color) -> i32 {
    (0..3).map(|i| (i32::from(a[i]) - i32::from(b[i])).abs()).sum()
}

fn shade([r, g, b, _]: Color, k: f32) -> Color {
    let [r, g, b] = [r, g, b].map(|v| (f32::from(v) * k).round().clamp(0.0, 255.0) as u8);
    [r, g, b, 255]
}

fn commonest(colors: impl Iterator<Item = Color>) -> Option<Color> {
    let all: Vec<_> = colors.collect();
    let count = |color: &Color| all.iter().filter(|c| *c == color).count();
    // The first of equals.
    all.iter().rev().max_by_key(|c| count(c)).copied()
}

/// The commonest of those that can be seen.
fn dominant(colors: impl Iterator<Item = Color>) -> Option<Color> {
    commonest(colors.filter(|c| c[3] > 16))
}

