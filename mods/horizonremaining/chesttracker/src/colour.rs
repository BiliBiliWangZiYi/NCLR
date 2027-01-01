//! JackFredLib's `Colour`, `Gradient`, `GradientBuilder` and `Gradients`, and Where Is It's
//! `ColourScheme` gradients and `CurrentGradientHolder`.
use crate::config::{ColourScheme, wii};
use crate::util::random;
use std::sync::RwLock;

/// `Colour`: a packed ARGB.
pub type Colour = u32;

pub const fn rgb(r: u32, g: u32, b: u32) -> Colour {
    0xFF00_0000 | r << 16 | g << 8 | b
}
pub const RED: Colour = rgb(255, 0, 0);
pub const YELLOW: Colour = rgb(255, 216, 0);
pub const PURPLE: Colour = rgb(170, 0, 255);
pub const BLUE: Colour = rgb(0, 38, 255);
pub const WHITE: Colour = rgb(255, 255, 255);
pub const BLACK: Colour = rgb(0, 0, 0);

/// `Colour.lerp`, with `Mth.lerpInt` per channel.
pub fn lerp(from: Colour, to: Colour, delta: f32) -> Colour {
    if delta <= 0.0 {
        return from;
    }
    if delta >= 1.0 {
        return to;
    }
    let channel = |shift: u32| {
        let a = (from >> shift & 0xFF) as i32;
        let b = (to >> shift & 0xFF) as i32;
        ((a + (delta * (b - a) as f32).floor() as i32) as u32 & 0xFF) << shift
    };
    channel(24) | channel(16) | channel(8) | channel(0)
}

/// `Colour.fromHSV`: `Mth.hsvToRgb`, opaque.
pub fn hsv(hue: f32, saturation: f32, value: f32) -> Colour {
    let sector = (hue * 6.0) as i32 % 6;
    let f = hue * 6.0 - sector as f32;
    let p = value * (1.0 - saturation);
    let q = value * (1.0 - f * saturation);
    let t = value * (1.0 - (1.0 - f) * saturation);
    let (r, g, b) = match sector {
        0 => (value, t, p),
        1 => (q, value, p),
        2 => (p, value, t),
        3 => (p, q, value),
        4 => (t, p, value),
        _ => (value, p, q),
    };
    let c = |v: f32| ((v * 255.0) as i32).clamp(0, 255) as u32;
    rgb(c(r), c(g), c(b))
}

/// `GradientBuilder.START` and `END`, `Math.nextDown(1F)`.
pub const START: f32 = 0.0;
pub const END: f32 = 1.0_f32.next_down();

/// `Gradient.wrapPoint`.
pub fn wrap_point(point: f32) -> f32 {
    if point == -1.0 {
        return 0.0;
    }
    let m = point % 1.0;
    if m == 0.0 {
        0.0
    } else if m > 0.0 {
        m
    } else {
        1.0 + m
    }
}

/// The frames of a `GradientImpl`, a `TreeMap<Float, Colour>`; a solid `Colour` has one entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient(Vec<(f32, Colour)>);

fn put(map: &mut Vec<(f32, Colour)>, key: f32, colour: Colour) {
    match map.binary_search_by(|e| e.0.total_cmp(&key)) {
        Ok(i) => map[i].1 = colour,
        Err(i) => map.insert(i, (key, colour)),
    }
}
fn has(map: &[(f32, Colour)], key: f32) -> bool {
    map.binary_search_by(|e| e.0.total_cmp(&key)).is_ok()
}

impl Gradient {
    pub fn solid(colour: Colour) -> Self {
        Self(vec![(START, colour)])
    }
    /// `Gradient.of`.
    pub fn of(points: &[Colour]) -> Self {
        if let [one] = points {
            return Self::solid(*one);
        }
        let factor = 1.0 / (points.len() - 1) as f32;
        let mut b = Builder::default();
        for (i, c) in points.iter().enumerate() {
            b = b.add((i as f32 * factor).min(END), *c);
        }
        b.build()
    }
    pub fn points(&self) -> Vec<(f32, Colour)> {
        match self.0[..] {
            [(_, c)] => vec![(START, c), (END, c)],
            _ => self.0.clone(),
        }
    }
    pub fn sample(&self, progress: f32) -> Colour {
        if let [(_, c)] = self.0[..] {
            return c;
        }
        let progress = wrap_point(progress);
        let after = self.0.partition_point(|e| e.0 <= progress);
        let start = self.0[after.saturating_sub(1)];
        if start.0 == progress || after >= self.0.len() {
            return start.1;
        }
        let end = self.0[after];
        lerp(start.1, end.1, (progress - start.0) / (end.0 - start.0))
    }
    pub fn squish(&self, margin: f32) -> Self {
        if self.0.len() == 1 || margin == 0.0 {
            return self.clone();
        }
        let factor = 1.0 - 2.0 * margin;
        let mut map = Vec::new();
        for (k, c) in &self.0 {
            put(&mut map, k * factor + margin, *c);
        }
        let edge = lerp(self.0[0].1, self.0[self.0.len() - 1].1, 0.5);
        put(&mut map, START, edge);
        put(&mut map, END, edge);
        Self(map)
    }
    pub fn repeat(&self, copies: u32) -> Self {
        if self.0.len() == 1 || copies == 1 {
            return self.clone();
        }
        let mut b = Builder::default();
        for i in 0..copies {
            let end = ((i + 1) as f32 / copies as f32).next_down();
            b = b.block(i as f32 / copies as f32, end.min(END), self);
        }
        b.build()
    }
}

#[derive(Default)]
struct Builder(Vec<(f32, Colour)>);

impl Builder {
    fn add(mut self, point: f32, colour: Colour) -> Self {
        put(&mut self.0, wrap_point(point), colour);
        self
    }
    /// `addBlock` with `start < end`, the only way the gradients here use it.
    fn block(mut self, start: f32, end: f32, gradient: &Gradient) -> Self {
        let (start, end) = (wrap_point(start), wrap_point(end));
        self.0.retain(|e| e.0 < start || e.0 > end);
        let scale = end - start;
        for (k, c) in gradient.points() {
            let mut key = start + k * scale;
            while has(&self.0, key) && key != END {
                key = key.next_up();
            }
            put(&mut self.0, key, c);
        }
        self
    }
    fn build(mut self) -> Gradient {
        let (first, last) = (self.0[0], self.0[self.0.len() - 1]);
        if self.0.len() > 1 {
            if first.0 != START && last.0 != END {
                let distance = first.0 + (END - last.0);
                let c = lerp(first.1, last.1, first.0 / distance);
                put(&mut self.0, START, c);
                put(&mut self.0, END, c);
            } else if first.0 != START {
                put(&mut self.0, START, last.1);
            } else if last.0 != END {
                put(&mut self.0, END, first.1);
            }
        }
        Gradient(self.0)
    }
}

impl ColourScheme {
    pub fn gradient(self) -> Gradient {
        let b = Builder::default;
        match self {
            Self::Solid => Gradient::solid(RED),
            Self::Flashing => Gradient::of(&[RED, BLACK, RED]).repeat(2),
            // `Gradient.linear(RED, RED, HSV_LONG)`: the whole hue circle, a frame every sixth.
            Self::Pride => {
                let frames = (0..=6).map(|i| i as f32 / 6.0);
                frames.fold(b(), |b, hue| b.add(if hue == 1.0 { END } else { hue }, hsv(wrap_point(hue), 1.0, 1.0))).build()
            }
            Self::Gay => b()
                .add(0.0, rgb(63, 137, 133))
                .add(0.4, rgb(169, 228, 195))
                .add(0.5, WHITE)
                .add(0.6, rgb(113, 171, 223))
                .add(END, rgb(57, 30, 116))
                .build(),
            Self::Lesbian => b()
                .add(0.0, rgb(213, 45, 0))
                .add(0.4, rgb(255, 154, 86))
                .add(0.5, WHITE)
                .add(0.6, rgb(209, 98, 164))
                .add(END, rgb(163, 2, 98))
                .build(),
            Self::Bisexual => Gradient::of(&[rgb(208, 0, 112), rgb(140, 71, 153), rgb(0, 50, 160)]),
            Self::Pansexual => b()
                .add(0.0, rgb(234, 80, 139))
                .block(0.45, 0.55, &Gradient::solid(rgb(248, 217, 63)))
                .add(END, rgb(83, 173, 250))
                .build(),
            Self::Intersex => b()
                .add(0.425, YELLOW)
                .block(0.475, 0.525, &Gradient::solid(PURPLE))
                .add(0.575, YELLOW)
                .build(),
            Self::Nonbinary => Gradient::of(&[rgb(253, 243, 82), WHITE, rgb(146, 94, 203), rgb(45, 45, 45)]),
            Self::Trans => Gradient::of(&[
                rgb(120, 202, 246),
                rgb(234, 173, 184),
                WHITE,
                rgb(234, 173, 184),
                rgb(120, 202, 246),
            ]),
            Self::Ace => Gradient::of(&[BLACK, rgb(162, 162, 162), WHITE, rgb(117, 33, 125)]),
            Self::Aro => {
                Gradient::of(&[rgb(90, 161, 74), rgb(175, 208, 127), WHITE, rgb(169, 169, 169), BLACK])
            }
            Self::British => Gradient::of(&[RED, WHITE, BLUE, RED]),
        }
    }
}

/// `CurrentGradientHolder.RANDOM_CANDIDATES`.
const RANDOM: [ColourScheme; 10] = [
    ColourScheme::Pride,
    ColourScheme::Gay,
    ColourScheme::Lesbian,
    ColourScheme::Bisexual,
    ColourScheme::Pansexual,
    ColourScheme::Nonbinary,
    ColourScheme::Intersex,
    ColourScheme::Trans,
    ColourScheme::Ace,
    ColourScheme::Aro,
];
static CURRENT: RwLock<Option<Gradient>> = RwLock::new(None);

/// `refreshColourScheme`.
pub fn refresh() {
    let config = wii();
    let solid = config.client.solid_colour as u32;
    let selected = if config.client.random_scheme {
        RANDOM[(random() * RANDOM.len() as f64) as usize].gradient()
    } else {
        match config.client.colour_scheme {
            ColourScheme::Solid => Gradient::solid(solid),
            ColourScheme::Flashing => Gradient::of(&[solid, BLACK, solid]).repeat(2),
            scheme => scheme.gradient(),
        }
    };
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(selected.squish(0.025));
}

/// `getColour`.
pub fn current(factor: f32) -> Colour {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(RED, |g| g.sample(factor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemes_sample_as_in_java() {
        let rainbow = ColourScheme::Pride.gradient();
        assert_eq!(rainbow.sample(0.0), RED);
        assert_eq!(rainbow.sample(1.0 / 3.0) & 0xFF_FFFF, 0x00_FF00);
        assert_eq!(rainbow.sample(1.0), RED);
        assert_eq!(ColourScheme::British.gradient().sample(1.0 / 3.0), WHITE);
        for scheme in ColourScheme::ALL {
            let g = scheme.gradient().squish(0.025);
            // The two edges meet in one colour, so the gradient loops without a jump.
            assert_eq!(g.sample(START), g.sample(END), "{}", scheme.name());
        }
        let flashing = ColourScheme::Flashing.gradient();
        assert_eq!(flashing.sample(0.5), RED);
        assert!(flashing.sample(0.25) & 0xFF_FFFF < 0x03_0000);
    }

    #[test]
    fn points_wrap() {
        assert_eq!([wrap_point(1.25), wrap_point(-0.25), wrap_point(-1.0), wrap_point(3.0)], [0.25, 0.75, 0.0, 0.0]);
    }
}
