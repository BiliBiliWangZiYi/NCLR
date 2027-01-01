// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The player's face, brought to life: it blinks, looks and shows what the player feels.
mod color;
pub mod desk;
mod edit;
pub mod emotions;
mod grid;
pub mod page;
mod parts;
pub mod rig;
mod talk;

use emotions::{
    BROW_TURN, BROW_Y, LOWER_TURN, LOWER_Y, MOUTH_OPEN, PUPIL_TALL, PUPIL_WIDE, PUPIL_X, PUPIL_Y, Params, UPPER_TURN, UPPER_Y,
};
use parts::{Color, Image, Parts};
use rig::{Opens, Rect, Rig, SIZE};

/// Pixels of the drawn face for each of the skin's.
const SCALE: usize = 8;
/// How wide and high a drawn face is.
pub const DRAWN: usize = SIZE as usize * SCALE;
const TICKS: f32 = 20.0;
/// Ticks between blinks, on average.
const BLINK_EVERY: i32 = 85;
/// The original's player always blinks by this.
const SEED: i32 = 7;

/// A skin's face, ready to move.
pub struct Face {
    parts: Parts,
    opens: Opens,
}

/// A flat shape on the face, its corners in the skin's pixels.
pub struct Shape {
    pub corners: Vec<[f32; 2]>,
    pub color: Color,
    /// On the hat's layer.
    pub raised: bool,
}

/// The face at one moment.
pub struct Shown {
    /// `DRAWN` pixels square.
    pub face: Vec<u8>,
    /// What of it stands out on the hat's layer.
    pub raised: Option<Vec<u8>>,
    pub brows: Vec<Shape>,
}

impl Shown {
    /// The whole face in one picture, brows and all.
    fn picture(&self) -> Vec<Color> {
        let mut canvas: Vec<Color> = self.face.as_chunks::<4>().0.to_vec();
        for brow in &self.brows {
            let color = Image { w: 1, h: 1, pixels: vec![brow.color] };
            let corners: Corners = brow.corners.iter().map(|&[x, y]| [x, y, 0.0, 0.0]).collect();
            paint(&color, &corners, &mut canvas);
        }
        canvas
    }
}

/// Moves a face from one emotion to the next.
#[derive(Default)]
pub struct Mood {
    now: Option<Params>,
    mouth: [f32; 2],
    seen: f32,
}

/// Corners as x, y and the place in a picture.
type Corners = Vec<[f32; 4]>;

impl Face {
    /// `skin` is the RGBA of a skin 64 pixels square; nothing for any other.
    pub fn new(skin: &[u8], rig: &Rig) -> Option<Self> {
        (skin.len() == parts::SKIN * parts::SKIN * 4).then(|| Self { parts: Parts::new(skin, rig), opens: rig.opens })
    }

    /// The skin to draw under the face, with holes where it moves.
    pub fn skin(&self) -> &[u8] {
        &self.parts.skin
    }
}

impl Mood {
    /// The face with this emotion, `time` seconds into the scene.
    pub fn show(&mut self, face: &Face, emotion: &str, time: f32) -> Shown {
        self.show_saying(face, emotion, time, [0.0; 2])
    }

    /// The same with the mouth open at least this wide and high.
    fn show_saying(&mut self, face: &Face, emotion: &str, time: f32, [wide, high]: [f32; 2]) -> Shown {
        let wanted = emotions::params(emotion);
        let dt = ((time - self.seen) * TICKS).clamp(0.0, 20.0);
        self.seen = time;
        let k = 1.0 - (-dt * 0.45).exp();
        let old = self.now.unwrap_or(wanted);
        let now = std::array::from_fn(|i| [0, 1].map(|side| old[i][side] + (wanted[i][side] - old[i][side]) * k));
        self.now = Some(now);
        let tall = now[MOUTH_OPEN][0].clamp(0.0, 1.0);
        let k = 1.0 - (-dt * 1.4).exp();
        for (is, wanted) in self.mouth.iter_mut().zip([if tall > 0.0 { wide.max(0.8) } else { wide }, tall.max(high)]) {
            *is += (wanted - *is) * k;
        }
        face.draw(&now, self.mouth, blink(SEED, time * TICKS))
    }
}

impl Face {
    /// `mouth` is how wide and how high it is open, `blink` how far the eyes are closed.
    fn draw(&self, now: &Params, mouth: [f32; 2], blink: f32) -> Shown {
        let parts = &self.parts;
        let mut canvas = vec![[0; 4]; DRAWN * DRAWN];
        let mut put = |image: &Image, corners: Corners, within: Rect| paint(image, &inside(corners, within), &mut canvas);
        let at = parts.mouth_at;
        put(&parts.inside, quad(&parts.inside, grown(at), [0.0; 2]), at);
        for eye in &parts.eyes {
            put(&eye.white, quad(&eye.white, grown(eye.at), [0.0; 2]), eye.at);
        }
        for (i, eye) in parts.eyes.iter().enumerate() {
            let middle = middle(&eye.pupil, eye.at);
            let (wide, tall) = (now[PUPIL_WIDE][i], now[PUPIL_TALL][i]);
            let to = |[x, y, u, v]: [f32; 4]| {
                let x = middle[0] + (x - middle[0]) * wide + now[PUPIL_X][i];
                [x, middle[1] + (y - middle[1]) * tall - now[PUPIL_Y][i], u, v]
            };
            put(&eye.pupil, quad(&eye.pupil, area(eye.at), [0.0; 2]).into_iter().map(to).collect(), eye.at);
        }
        for (half, shift) in self.lips(mouth) {
            put(&parts.mouth, half.into_iter().map(|[x, y, u, v]| [x + shift[0], y + shift[1], u, v]).collect(), at);
        }
        for (i, eye) in parts.eyes.iter().enumerate() {
            let side = if i == 0 { -1.0 } else { 1.0 };
            let half = eye.at.h as f32 / 2.0;
            let [x, y, w, h] = area(eye.at);
            let (margin, tall) = (h.max(1.0), (1.5 * h).max(1.5));
            let mut lid = |image: &Image, top: f32, hinge: f32, down: f32, turn: f32| {
                let corners = quad(image, [x - margin, top, w + 2.0 * margin, tall], [0.0, down]);
                put(image, turned(corners, [x + w / 2.0, hinge + down], side * turn), eye.at);
            };
            let closed = |open: f32| open + (1.0 - open) * blink;
            lid(&eye.lower_lid, y + h, y + h, -closed(now[LOWER_Y][i]) * half, now[LOWER_TURN][i]);
            lid(&eye.upper_lid, y - tall, y, closed(-now[UPPER_Y][i]) * half, now[UPPER_TURN][i]);
        }
        paint(&parts.face, &quad(&parts.face, [0.0, 0.0, SIZE as f32, SIZE as f32], [0.0; 2]), &mut canvas);
        let brows = [0, 1].into_iter().flat_map(|i| self.brow(i, -now[BROW_Y][i], now[BROW_TURN][i])).collect();
        let is_raised = |i: usize| parts.raised[i / DRAWN / SCALE * SIZE as usize + i % DRAWN / SCALE];
        let raised = parts.raised.contains(&true).then(|| {
            canvas.iter().enumerate().flat_map(|(i, &c)| if is_raised(i) { c } else { [0; 4] }).collect()
        });
        Shown { face: canvas.concat(), raised, brows }
    }

    /// The mouth's halves and how far each moves apart: the upper, lower, left and right one.
    fn lips(&self, [wide, tall]: [f32; 2]) -> [(Corners, [f32; 2]); 4] {
        let (image, [x, y, w, h]) = (&self.parts.mouth, area(self.parts.mouth_at));
        let [wide, tall] = match self.opens {
            Opens::Vertical => [1.0, tall],
            Opens::Horizontal => [tall.max(wide * tall), if tall > 0.05 { 1.0 } else { 0.0 }],
            Opens::Both => [wide, tall],
        };
        let (dx, dy) = (wide * w / 2.0, tall * h / 2.0);
        let (iw, ih) = (image.w as f32, image.h as f32);
        let piece = |[fx, fy, fw, fh]: [f32; 4]| {
            corners([x + w * fx, y + h * fy, w * fw, h * fh], [iw * fx, ih * fy, iw * fw, ih * fh])
        };
        [
            (piece([0.0, 0.0, 1.0, 0.5]), [0.0, -dy]),
            (piece([0.0, 0.5, 1.0, 0.5]), [0.0, dy]),
            (piece([0.0, 0.0, 0.5, 1.0]), [-dx, 0.0]),
            (piece([0.5, 0.0, 0.5, 1.0]), [dx, 0.0]),
        ]
    }

    fn brow(&self, i: usize, down: f32, turn: f32) -> Vec<Shape> {
        let Some(brow) = &self.parts.brows[i] else { return Vec::new() };
        let size: f32 = brow.pieces.iter().map(|[_, _, w, h]| w * h).sum();
        let middle = [0, 1].map(|a| brow.pieces.iter().map(|p| (p[a] + p[a + 2] / 2.0) * p[2] * p[3]).sum::<f32>() / size);
        let down = down.clamp(-middle[1], SIZE as f32 - middle[1]);
        let side = if i == 0 { -1.0 } else { 1.0 };
        let shape = |&[x, y, w, h]: &[f32; 4]| {
            let there = turned(corners([x, y + down, w, h], [0.0; 4]), [middle[0], middle[1] + down], side * turn);
            let corners: Vec<_> = inside(there, Rect::new(0, 0, SIZE, SIZE)).into_iter().map(|[x, y, ..]| [x, y]).collect();
            (corners.len() >= 3).then_some(Shape { corners, color: brow.color, raised: brow.raised })
        };
        brow.pieces.iter().filter_map(shape).collect()
    }
}

fn area(r: Rect) -> [f32; 4] {
    [r.x, r.y, r.w, r.h].map(|v| v as f32)
}

/// Half a pixel bigger all round.
fn grown(r: Rect) -> [f32; 4] {
    let [x, y, w, h] = area(r);
    [x - 0.5, y - 0.5, w + 1.0, h + 1.0]
}

fn corners([x, y, w, h]: [f32; 4], [u, v, uw, vh]: [f32; 4]) -> Corners {
    vec![[x, y, u, v], [x, y + h, u, v + vh], [x + w, y + h, u + uw, v + vh], [x + w, y, u + uw, v]]
}

/// All of an image, over `[x, y, w, h]` moved by `shift`.
fn quad(image: &Image, [x, y, w, h]: [f32; 4], shift: [f32; 2]) -> Corners {
    corners([x + shift[0], y + shift[1], w, h], [0.0, 0.0, image.w as f32, image.h as f32])
}

/// Where the middle of what can be seen of a pupil is.
fn middle(pupil: &Image, at: Rect) -> [f32; 2] {
    let seen: Vec<_> = (0..pupil.pixels.len()).filter(|&i| pupil.pixels[i][3] > 16).collect();
    let [x, y, w, h] = area(at);
    if seen.is_empty() {
        return [x + w / 2.0, y + h / 2.0];
    }
    let mean = |place: &dyn Fn(usize) -> usize| seen.iter().map(|&i| place(i) as f32 + 0.5).sum::<f32>() / seen.len() as f32;
    [x + mean(&|i| i % pupil.w), y + mean(&|i| i / pupil.w)]
}

fn turned(corners: Corners, [cx, cy]: [f32; 2], degrees: f32) -> Corners {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let turn = |[x, y, u, v]: [f32; 4]| [cx + (x - cx) * cos - (y - cy) * sin, cy + (x - cx) * sin + (y - cy) * cos, u, v];
    corners.into_iter().map(turn).collect()
}

/// What of a shape lies in a rectangle.
fn inside(shape: Corners, r: Rect) -> Corners {
    let [x, y, w, h] = area(r);
    [(0, x, 1.0), (0, x + w, -1.0), (1, y, 1.0), (1, y + h, -1.0)].into_iter().fold(shape, |shape, (axis, edge, way)| {
        let mut out = Vec::with_capacity(shape.len() + 1);
        for (i, a) in shape.iter().enumerate() {
            let b = &shape[(i + 1) % shape.len()];
            let [da, db] = [a, b].map(|p| (p[axis] - edge) * way);
            if da >= 0.0 {
                out.push(*a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                out.push(std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t));
            }
        }
        out
    })
}

fn paint(image: &Image, shape: &[[f32; 4]], canvas: &mut [Color]) {
    for t in 1..shape.len().saturating_sub(1) {
        triangle(image, [shape[0], shape[t], shape[t + 1]], canvas);
    }
}

fn triangle(image: &Image, corners: [[f32; 4]; 3], canvas: &mut [Color]) {
    const EDGE: f32 = -1.0e-4;
    let [a, b, c] = corners.map(|[x, y, ..]| [x * SCALE as f32, y * SCALE as f32]);
    let cross = |p: [f32; 2], q: [f32; 2], o: [f32; 2]| (p[0] - o[0]) * (q[1] - o[1]) - (q[0] - o[0]) * (p[1] - o[1]);
    let size = cross(b, c, a);
    if size.abs() < 1.0e-6 {
        return;
    }
    let span = |axis: usize| {
        let (low, high) = (a[axis].min(b[axis]).min(c[axis]), a[axis].max(b[axis]).max(c[axis]));
        low.floor().max(0.0) as usize..(high.ceil().max(0.0) as usize + 1).min(DRAWN)
    };
    for y in span(1) {
        for x in span(0) {
            let at = [x as f32 + 0.5, y as f32 + 0.5];
            let (w0, w1) = (cross(b, c, at) / size, cross(c, a, at) / size);
            let w = [w0, w1, 1.0 - w0 - w1];
            if w.iter().all(|w| *w >= EDGE) {
                let [u, v] = [2, 3].map(|i| (0..3).map(|k| w[k] * corners[k][i]).sum::<f32>());
                let pixel = &mut canvas[y * DRAWN + x];
                *pixel = over(image.at(u, v), *pixel);
            }
        }
    }
}

/// One colour over another.
fn over(top: Color, under: Color) -> Color {
    if top[3] == 0 {
        return under;
    }
    if top[3] == 255 || under[3] == 0 {
        return top;
    }
    let share = f32::from(top[3]) / 255.0;
    let mix = |i: usize| (f32::from(top[i]) * share + f32::from(under[i]) * (1.0 - share)).round() as u8;
    let alpha = f32::from(top[3]) + f32::from(under[3]) * (1.0 - share);
    [mix(0), mix(1), mix(2), alpha.round().min(255.0) as u8]
}

/// How far the eyes are closed, `age` in ticks.
fn blink(seed: i32, age: f32) -> f32 {
    let shifted = age + (seed * 37) as f32;
    let cycle = (shifted / BLINK_EVERY as f32).floor();
    let start = mixed((cycle as i32).wrapping_mul(31).wrapping_add(seed)).rem_euclid(BLINK_EVERY - 10);
    match shifted - cycle * BLINK_EVERY as f32 - start as f32 {
        t if !(0.0..=3.6).contains(&t) => 0.0,
        t if t < 1.6 => t / 1.6,
        t => 1.0 - (t - 1.6) / 2.0,
    }
}

/// The last step of MurmurHash3, as the game mixes numbers.
fn mixed(value: i32) -> i32 {
    let mut k = value as u32;
    k = (k ^ k >> 16).wrapping_mul(0x85EB_CA6B);
    k = (k ^ k >> 13).wrapping_mul(0xC2B2_AE35);
    (k ^ k >> 16) as i32
}

#[cfg(test)]
mod tests;
