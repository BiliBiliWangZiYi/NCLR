//! Letters of TrueType and OpenType fonts as a field of small squares.
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use crate::tools::keep::choices;

/// Squares a block's side has.
pub const FINE: usize = 6;
/// What a square belongs to.
pub const FILL: u8 = 1;
pub const EDGE: u8 = 2;
/// Text laid out flat, `FINE` squares a block, row 0 at the bottom.
#[derive(Default)]
pub struct Letters {
    pub wide: usize,
    pub high: usize,
    on: Vec<u8>,
    /// How much of a block must be covered: less for small letters, whose strokes are thinner
    /// than a block.
    pub least: f32,
}
impl Letters {
    /// 0, [`FILL`] or [`EDGE`].
    pub fn at(&self, x: f64, y: f64) -> u8 {
        let (x, y) = ((x * FINE as f64).floor(), (y * FINE as f64).floor());
        if x >= 0.0 && y >= 0.0 && x < self.wide as f64 && y < self.high as f64 { self.on[y as usize * self.wide + x as usize] } else { 0 }
    }
    /// Blocks across and up.
    pub fn size(&self) -> [f64; 2] {
        [self.wide, self.high].map(|v| v as f64 / FINE as f64)
    }
    /// So many blocks more to each side.
    fn padded(self, by: usize) -> Self {
        let by = by * FINE;
        let (wide, high) = (self.wide + 2 * by, self.high + 2 * by);
        let mut on = vec![0; wide * high];
        for y in 0..self.high {
            on[(y + by) * wide + by..][..self.wide].copy_from_slice(&self.on[y * self.wide..][..self.wide]);
        }
        Self { wide, high, on, least: self.least }
    }
    /// Without the rows and columns of blocks at the sides that hold nothing.
    fn cropped(self) -> Self {
        let (w, h) = (self.wide / FINE, self.high / FINE);
        let full = |x: usize, y: usize| (0..FINE).any(|dy| self.on[(y * FINE + dy) * self.wide + x * FINE..][..FINE].iter().any(|v| *v > 0));
        let column = |x: &usize| (0..h).any(|y| full(*x, y));
        let row = |y: &usize| (0..w).any(|x| full(x, *y));
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = ((0..w).find(column), (0..w).rfind(column), (0..h).find(row), (0..h).rfind(row)) else { return Self::default() };
        let wide = (x1 - x0 + 1) * FINE;
        let on = (y0 * FINE..(y1 + 1) * FINE).flat_map(|y| self.on[y * self.wide + x0 * FINE..][..wide].iter().copied()).collect();
        Self { wide, high: (y1 - y0 + 1) * FINE, on, least: self.least }
    }
    /// Every square drawn on over so many more to the right and up.
    fn grown(self, by: [usize; 2]) -> Self {
        let round = |v: usize| v.div_ceil(FINE) * FINE;
        let (wide, high) = (self.wide + round(by[0]), self.high + round(by[1]));
        let mut on = vec![0; wide * high];
        for y in 0..self.high {
            let mut left = 0;
            for x in 0..wide {
                left = if x < self.wide && self.on[y * self.wide + x] > 0 { by[0] + 1 } else { usize::saturating_sub(left, 1) };
                on[y * wide + x] = u8::from(left > 0);
            }
        }
        for x in 0..wide {
            let mut left = 0;
            for y in 0..high {
                left = if on[y * wide + x] > 0 { by[1] + 1 } else { usize::saturating_sub(left, 1) };
                on[y * wide + x] = u8::from(left > 0);
            }
        }
        Self { wide, high, on, least: self.least }
    }
    /// Squares from each to the nearest one that is `of`, its square.
    fn far(&self, of: impl Fn(u8) -> bool) -> Vec<f32> {
        const NONE: f32 = 1e12;
        let mut all: Vec<f32> = self.on.iter().map(|v| if of(*v) { 0.0 } else { NONE }).collect();
        let (mut line, mut out) = (Vec::new(), Vec::new());
        for y in 0..self.high {
            nearest(&all[y * self.wide..][..self.wide], &mut out);
            all[y * self.wide..][..self.wide].copy_from_slice(&out);
        }
        for x in 0..self.wide {
            line.clear();
            line.extend((0..self.high).map(|y| all[y * self.wide + x]));
            nearest(&line, &mut out);
            (0..self.high).for_each(|y| all[y * self.wide + x] = out[y]);
        }
        all
    }
    /// Lines so many blocks thicker, or thinner below 0; then an outline.
    fn styled(self, thicker: f32, look: Look, rim: f32) -> Self {
        let more = if matches!(look, Look::Both | Look::Shadow | Look::Board) { rim } else { 0.0 } + thicker.max(0.0) / 2.0;
        let mut l = self.padded(more.ceil() as usize);
        let squares = |blocks: f32| (blocks * FINE as f32).powi(2);
        if thicker > 0.0 {
            let far = l.far(|v| v > 0);
            l.on.iter_mut().zip(far).for_each(|(v, d)| *v = u8::from(d <= squares(thicker / 2.0)));
        } else if thicker < 0.0 {
            let far = l.padded(1);
            let deep = far.far(|v| v == 0);
            l = far;
            l.on.iter_mut().zip(deep).for_each(|(v, d)| *v = u8::from(*v > 0 && d > squares(thicker / 2.0)));
        }
        match look {
            Look::Filled => {}
            Look::Outline => {
                l = l.padded(1);
                let deep = l.far(|v| v == 0);
                l.on.iter_mut().zip(deep).for_each(|(v, d)| *v = u8::from(*v > 0 && d <= squares(rim)));
            }
            Look::Both => {
                let far = l.far(|v| v > 0);
                l.on.iter_mut().zip(far).for_each(|(v, d)| if *v == 0 && d <= squares(rim) { *v = EDGE });
            }
            // Drawn on to the right and down, so that it hangs together with the letter.
            Look::Shadow => {
                let long = (rim * FINE as f32).round() as usize;
                let mut above = vec![0; l.wide];
                for y in (0..l.high).rev() {
                    let row = &mut l.on[y * l.wide..][..l.wide];
                    let now: Vec<usize> = (0..row.len()).map(|x| if row[x] > 0 { long } else if x > 0 { usize::saturating_sub(above[x - 1], 1) } else { 0 }).collect();
                    row.iter_mut().zip(&now).for_each(|(v, n)| if *v == 0 && *n > 0 { *v = EDGE });
                    above = now;
                }
            }
            Look::Board => {
                l = l.cropped().padded(rim.ceil().max(1.0) as usize);
                l.on.iter_mut().filter(|v| **v == 0).for_each(|v| *v = EDGE);
            }
        }
        l.cropped()
    }
}
/// The lower edge of the parabolas over `f`: squared distances along one line.
fn nearest(f: &[f32], out: &mut Vec<f32>) {
    let n = f.len();
    let (mut at, mut from) = (Vec::with_capacity(n), Vec::with_capacity(n + 1));
    for q in 0..n {
        let meet = |p: usize| ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * q - 2 * p) as f32;
        while let Some(&p) = at.last() {
            if meet(p) > from[at.len() - 1] {
                break;
            }
            at.pop();
            from.pop();
        }
        from.push(at.last().map_or(f32::MIN, |&p| meet(p)));
        at.push(q);
    }
    out.clear();
    let mut k = 0;
    for x in 0..n {
        while k + 1 < at.len() && from[k + 1] < x as f32 {
            k += 1;
        }
        let d = x as f32 - at[k] as f32;
        out.push(d * d + f[at[k]]);
    }
}
choices! {
    pub enum Look {
        Filled = "Filled",
        Outline = "Outline",
        Both = "Both",
        Shadow = "Shadow",
        Board = "Board" => "On a board",
    }
}
choices! {
    pub enum Align {
        Left = "Left",
        Middle = "Middle",
        Right = "Right",
    }
}
/// How letters are set, all lengths in blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// How high a capital letter is.
    pub size: f32,
    /// Without a font: [`TINY`] instead of [`SMALL`].
    pub tiny: bool,
    /// How many steps a block's side has, across and up: 2 with slabs and stairs. Small letters
    /// start on them.
    pub parts: [u8; 2],
    pub thicker: f32,
    pub look: Look,
    /// Of the outline.
    pub rim: f32,
    pub align: Align,
    /// More between letters, and between lines.
    pub gap: [f32; 2],
    /// Sideways for each block up.
    pub slant: f32,
    /// Degrees from the first letter to the last; below 0 it hangs.
    pub arch: f32,
}
impl Default for Style {
    fn default() -> Self {
        Self { size: 10.0, tiny: false, parts: [1, 1], thicker: 0.0, look: Look::Filled, rim: 1.0, align: Align::Left, gap: [0.0; 2], slant: 0.0, arch: 0.0 }
    }
}
/// Capitals and signs of 5 x 7 blocks, a row in two digits, its left square the highest bit.
const SMALL: &str = "A0E11111F111111B1E11111E11111EC0E11101010110ED1E11111111111EE1F10101E10101FF1F10101E101010G0E11101711110EH1111111F111111I1C08080808081CJ0702020202120CK11121418141211L1010101010101FM111B1515111111N11191513111111O0E11111111110EP1E11111E101010Q0E11111115120DR1E11111E141211S0F10100E01011ET1F040404040404U1111111111110EV11111111110A04W1111111515150AX11110A040A1111Y11110A04040404Z1F01020408101F00E11131519110E10818080808081C20E11010608101F31E01010E01011E402060A121F020251F101E0101110E60608101E11110E71F01020408080880E11110E11110E90E11110F01020C.00000000000010,00000000000810!10101010100010?0E110106040004:00100000001000-0000001C000000+0004041F040400=00001F001F0000/01010204081010'10100000000000\"14140000000000(08101010101008)10080808080810&0C12140815120D#0A0A1F0A1F0A0A*000A041F040A00%18190204081303_0000000000001F<02040810080402>10080402040810\u{2665}000A1F1F0E0400";
/// The rows of a letter, and how wide it is.
fn small(c: char) -> Option<([u8; 7], f32)> {
    let c = c.to_uppercase().next()?;
    let mut all = SMALL;
    while let Some(k) = all.chars().next() {
        let (rows, rest) = all[k.len_utf8()..].split_at(14);
        if k == c {
            let rows: [u8; 7] = std::array::from_fn(|i| u8::from_str_radix(&rows[i * 2..i * 2 + 2], 16).unwrap_or(0));
            let low = rows.iter().fold(0, |a, b| a | b).trailing_zeros().min(4);
            return Some((rows, 5.0 - low as f32));
        }
        all = rest;
    }
    None
}
/// Capitals and signs of 3 x 5 blocks, a row in one digit.
const TINY: &str = "A25755B65656C34443D65556E74647F74644G34553H55755I72227J11152K55655L44447M57755N65555O25552P65644Q25563R65655S34216T72222U55557V55552W55775X55255Y55222Z71247075557126227261247361216455711574616634757771244875757975716.00002,00024!22202?61202:02020-00700+02720=07070/11244'22000\"55000(12221)42224#57575*05250%51245_00007<12421>42124&25253\u{2665}05772";
/// The rows of a tiny letter, and how wide it is.
fn tiny(c: char) -> Option<([u8; 5], f32)> {
    let c = c.to_uppercase().next()?;
    let all: Vec<char> = TINY.chars().collect();
    let rows = &all.chunks_exact(6).find(|k| k[0] == c)?[1..];
    let rows: [u8; 5] = std::array::from_fn(|i| rows[i].to_digit(8).unwrap_or(0) as u8);
    let low = rows.iter().fold(0, |a, b| a | b).trailing_zeros().min(2);
    Some((rows, 3.0 - low as f32))
}
/// Outlines as closed lines.
struct Pen {
    lines: Vec<[[f32; 2]; 2]>,
    start: [f32; 2],
    at: [f32; 2],
    offset: [f32; 2],
}
impl Pen {
    fn to(&mut self, p: [f32; 2]) {
        let o = self.offset;
        self.lines.push([self.at, p].map(|p| [p[0] + o[0], p[1] + o[1]]));
        self.at = p;
    }
    fn curve(&mut self, f: impl Fn(f32) -> [f32; 2]) {
        (1..=12).for_each(|i| self.to(f(i as f32 / 12.0)));
    }
}
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        (self.start, self.at) = ([x, y], [x, y]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.to([x, y]);
    }
    fn quad_to(&mut self, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, [bx, by], [x, y]);
        self.curve(|t| std::array::from_fn(|i| a[i] * (1.0 - t) * (1.0 - t) + 2.0 * b[i] * t * (1.0 - t) + c[i] * t * t));
    }
    fn curve_to(&mut self, bx: f32, by: f32, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, [bx, by], [cx, cy], [x, y]);
        self.curve(|t| {
            let u = 1.0 - t;
            std::array::from_fn(|i| a[i] * u * u * u + 3.0 * b[i] * t * u * u + 3.0 * c[i] * t * t * u + d[i] * t * t * t)
        });
    }
    fn close(&mut self) {
        self.to(self.start);
    }
}
/// One line of the text: its outlines from 0, and how far it goes.
type Row = (Vec<[[f32; 2]; 2]>, f32);
/// A font of the computer, or none for the own letters.
pub fn letters(font: Option<(&[u8], u32)>, text: &str, s: &Style) -> Result<Letters, String> {
    let high = s.size * FINE as f32;
    if !high.is_finite() || high > 24_000.0 {
        return Err("These letters are too large. Make them smaller.".into());
    }
    let steps = s.parts.map(|p| FINE as f32 / f32::from(p.max(1)));
    let in_steps = s.size * f32::from(s.parts[1].max(1));
    let snaps = in_steps < 24.0 && s.arch == 0.0;
    let across = |v: f32| if snaps { (v / steps[0]).round() * steps[0] } else { v };
    // Thicker lines take the room of the letters beside them, so those move on.
    let more = across(s.thicker.max(0.0) * FINE as f32);
    let gap = [s.gap[0] * FINE as f32 + more, s.gap[1] * FINE as f32 + more];
    let (mut rows, line): (Vec<Row>, f32) = match font {
        Some((font, i)) => typeset(font, i, text, high, across, snaps, gap[0])?,
        None => {
            // Squares as large as fit the blocks.
            let tall = if s.tiny { 5.0 } else { 7.0 };
            let one = steps.map(|s| if in_steps < 24.0 { (high / tall / s).round().max(1.0) * s } else { high / tall });
            (text.lines().map(|l| blocky(l, one, gap[0], s.tiny)).collect(), one[1] * (tall + 2.0))
        }
    };
    let line = if snaps { ((line + gap[1]) / steps[1]).round() * steps[1] } else { line + gap[1] };
    let widest = rows.iter().map(|r| r.1).fold(0.0, f32::max);
    for (n, (lines, wide)) in rows.iter_mut().enumerate() {
        let left = match s.align {
            Align::Left => 0.0,
            Align::Middle => across((widest - *wide) / 2.0),
            Align::Right => widest - *wide,
        };
        lines.iter_mut().flatten().for_each(|p| (p[0], p[1]) = (p[0] + left, p[1] - n as f32 * line));
    }
    let mut lines: Vec<_> = rows.into_iter().flat_map(|r| r.0).collect();
    if lines.is_empty() {
        return Ok(Letters::default());
    }
    if s.slant != 0.0 {
        lines.iter_mut().flatten().for_each(|p| p[0] += p[1] * s.slant);
    }
    if s.arch.abs() > 0.5 && widest > 0.0 {
        lines = arched(&lines, widest, s.arch.to_radians());
    }
    let drawn = fill(&lines, if snaps { steps } else { [0.0; 2] })?;
    if s.thicker == 0.0 && s.look == Look::Filled {
        return Ok(Letters { least: 0.3 + 0.2 * ((in_steps - 6.0) / 14.0).clamp(0.0, 1.0), ..drawn });
    }
    // As large as they get with that round them.
    let more = f64::from(s.thicker.max(0.0) / 2.0 + if matches!(s.look, Look::Both | Look::Shadow | Look::Board) { s.rim.max(0.1) } else { 0.0 }) * 2.0;
    let [wide, high] = drawn.size().map(|v| (v + more) * FINE as f64);
    if wide * high > 2e7 {
        return Err("These letters are too large for thicker lines or an outline. Make them smaller.".into());
    }
    if snaps && s.thicker >= 0.0 {
        // Half a block more to each side would stand on no block: small letters grow by whole
        // steps, up and to the right, and so stay even.
        let by: [usize; 2] = std::array::from_fn(|i| ((s.thicker * FINE as f32 / steps[i]).round() * steps[i]) as usize);
        return Ok(Letters { least: 0.45, ..drawn.grown(by).styled(0.0, s.look, s.rim.round().max(1.0)) });
    }
    // Lines keep the thickness that was asked for: half a block counts as a whole one.
    Ok(Letters { least: 0.45, ..drawn.styled(s.thicker, s.look, s.rim.max(0.1)) })
}
fn typeset(font: &[u8], i: u32, text: &str, high: f32, across: impl Fn(f32) -> f32, snaps: bool, gap: f32) -> Result<(Vec<Row>, f32), String> {
    let font = FontRef::from_index(font, i).map_err(|e| format!("not a font: {e}"))?;
    let unit = font.metrics(Size::new(1000.0), LocationRef::default());
    let cap = unit.cap_height.filter(|c| *c > 100.0).unwrap_or(unit.ascent * 0.75).max(1.0);
    // Squares for 1000 units.
    let scale = high / cap * 1000.0;
    let at = Size::new(scale);
    let (metrics, widths, map, outlines) = (font.metrics(at, LocationRef::default()), font.glyph_metrics(at, LocationRef::default()), font.charmap(), font.outline_glyphs());
    let rows = text.lines().map(|row| {
        let mut pen = Pen { lines: vec![], start: [0.0; 2], at: [0.0; 2], offset: [0.0; 2] };
        for c in row.chars() {
            let glyph = map.map(c).unwrap_or_default();
            let first = pen.lines.len();
            if let Some(o) = outlines.get(glyph) {
                let _ = o.draw(DrawSettings::unhinted(at, LocationRef::default()), &mut pen);
                let own = &mut pen.lines[first..];
                let left = own.iter().flatten().map(|p| p[0]).fold(f32::MAX, f32::min);
                let by = across(left) - left;
                if snaps && left < f32::MAX {
                    own.iter_mut().flatten().for_each(|p| p[0] += by);
                }
            }
            pen.offset[0] += across(widths.advance_width(glyph).unwrap_or(scale * 0.5) + gap);
        }
        (pen.lines, pen.offset[0])
    }).collect();
    Ok((rows, (metrics.ascent - metrics.descent + metrics.leading).max(1.0)))
}
/// A line of own letters whose squares are so wide and high.
fn blocky(text: &str, [one, up]: [f32; 2], gap: f32, little: bool) -> Row {
    let (mut lines, mut x) = (Vec::new(), 0.0);
    for c in text.chars() {
        let across = if little { 3 } else { 5 };
        let Some((rows, wide)) = (if little { tiny(c).map(|t| (t.0.to_vec(), t.1)) } else { small(c).map(|t| (t.0.to_vec(), t.1)) }) else {
            x += one * if little { 2.0 } else { 3.0 } + gap;
            continue;
        };
        let tall = rows.len();
        for (i, row) in rows.into_iter().enumerate() {
            for k in (0..across).filter(|k| row >> (across - 1 - k) & 1 == 1) {
                let (a, b) = ([x + k as f32 * one, (tall - 1 - i) as f32 * up], [x + (k + 1) as f32 * one, (tall - i) as f32 * up]);
                let round = [a, [a[0], b[1]], b, [b[0], a[1]]];
                lines.extend((0..4).map(|i| [round[i], round[(i + 1) % 4]]));
            }
        }
        x += (wide + 1.0) * one + gap;
    }
    (lines, (x - one - gap).max(0.0))
}
/// Bent over a circle, `angle` from end to end; below 0 the other way.
fn arched(lines: &[[[f32; 2]; 2]], wide: f32, angle: f32) -> Vec<[[f32; 2]; 2]> {
    let round = wide / angle.abs();
    let bend = |[x, y]: [f32; 2]| {
        let a = (x - wide / 2.0) / round;
        let r = (round + y * angle.signum()).max(0.0);
        [r * a.sin(), (r * a.cos() - round) * angle.signum()]
    };
    let mut out = Vec::new();
    for [a, b] in lines {
        let parts = ((a[0] - b[0]).hypot(a[1] - b[1]) / 3.0).ceil().clamp(1.0, 4000.0) as usize;
        let at = |i: usize| bend(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * i as f32 / parts as f32));
        out.extend((0..parts).map(|i| [at(i), at(i + 1)]));
    }
    out
}
/// What closed outlines cover; `steps` is what small letters stand on, 0 for any place.
fn fill(lines: &[[[f32; 2]; 2]], steps: [f32; 2]) -> Result<Letters, String> {
    let end = |i: usize, most: bool| lines.iter().flatten().map(|p| p[i]).fold(if most { f32::MIN } else { f32::MAX }, |a, b| if most { a.max(b) } else { a.min(b) });
    let low = |v: f32, by: f32| if by > 0.0 { (v / by + 0.25).floor() * by } else { v.floor() };
    let (min, max) = ([low(end(0, false), steps[0]), low(end(1, false), steps[1])], [end(0, true).ceil(), end(1, true).ceil()]);
    // Whole blocks, so that upright letters keep sharp sides.
    // Round letters reach a little further than straight ones: that is no row of its own.
    let whole = |v: f32, by: f32| ((v - by * 0.25).max(1.0).ceil() as usize).div_ceil(FINE) * FINE;
    let (wide, high) = (whole(max[0] - min[0], steps[0]), whole(max[1] - min[1], steps[1]));
    if wide * high > 60_000_000 {
        return Err("These letters are too large. Make them smaller.".into());
    }
    let mut on = vec![0; wide * high];
    let mut crossings: Vec<Vec<(f32, i32)>> = vec![vec![]; high];
    for [a, b] in lines {
        let (low, top, way) = if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) };
        // Row y has its middle at y + 0.5.
        // Both ends are asked the same way: two lines that meet in a row cross it once, or the row runs on.
        let from = ((low[1] - min[1] - 1.5).floor().max(0.0)) as usize;
        for (y, row) in crossings.iter_mut().enumerate().skip(from) {
            let at = y as f32 + 0.5 + min[1];
            if at < low[1] {
                continue;
            }
            if at >= top[1] {
                break;
            }
            row.push((low[0] + (top[0] - low[0]) * (at - low[1]) / (top[1] - low[1]) - min[0], way));
        }
    }
    for (y, mut row) in crossings.into_iter().enumerate() {
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut turns = 0;
        for w in row.windows(2) {
            turns += w[0].1;
            if turns != 0 {
                let (from, to) = ((w[0].0 - 0.5).ceil().max(0.0) as usize, (w[1].0 - 0.5).ceil().max(0.0) as usize);
                on[y * wide..][from.min(wide)..to.min(wide)].fill(FILL);
            }
        }
    }
    Ok(Letters { wide, high, on, least: 0.5 })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(size: f32) -> Style {
        Style { size, ..Default::default() }
    }
    fn area(l: &Letters, what: u8) -> f32 {
        l.on.iter().filter(|v| **v == what).count() as f32 / (FINE * FINE) as f32
    }
    #[test]
    fn tiny_letters_shadows_and_boards() {
        // Each letter once, five digits of 0 to 7.
        let all: Vec<char> = TINY.chars().collect();
        assert_eq!(all.len() % 6, 0);
        assert!(all.chunks(6).all(|k| k[1..].iter().all(|d| d.is_digit(8))));
        assert_eq!(('A'..='Z').chain('0'..='9').filter(|c| tiny(*c).is_none()).count(), 0);
        let s = |look| Style { tiny: true, look, rim: 1.0, ..of(5.0) };
        let l = letters(None, "L", &s(Look::Filled)).unwrap();
        assert_eq!((l.size(), area(&l, FILL)), ([3.0, 5.0], 7.0));
        let d = letters(None, "L", &s(Look::Shadow)).unwrap();
        assert_eq!((d.size(), area(&d, FILL)), ([4.0, 6.0], 7.0));
        assert!(area(&d, EDGE) > 5.0 && d.at(3.5, 0.5) == EDGE && d.at(0.5, 5.5) == FILL && d.at(3.5, 5.5) == 0);
        let b = letters(None, "L", &s(Look::Board)).unwrap();
        assert_eq!((b.size(), area(&b, FILL), area(&b, EDGE)), ([5.0, 7.0], 7.0, 28.0));
    }
    /// An I that is one block wide and seven high.
    #[test]
    fn lines_get_as_thick_as_asked_and_an_outline_goes_round_them() {
        let make = |s: Style| letters(None, "l'", &s).unwrap();
        let plain = make(of(7.0));
        assert_eq!((plain.size(), area(&plain, FILL)), ([7.0, 7.0], 13.0));
        let line = |s: Style| letters(None, "-", &Style { size: 7.0, ..s }).unwrap();
        assert_eq!(line(of(7.0)).size(), [3.0, 1.0]);
        // Any number may be typed: it is refused before it takes gigabytes.
        for s in [Style { thicker: 1e9, ..of(7.0) }, Style { look: Look::Both, rim: 1e6, ..of(7.0) }] {
            assert!(letters(None, "I", &s).is_err());
        }
        let thick = line(Style { thicker: 2.0, ..of(7.0) });
        assert_eq!(thick.size(), [5.0, 3.0]);
        let both = line(Style { look: Look::Both, ..of(7.0) });
        assert_eq!((both.size(), area(&both, FILL)), ([5.0, 3.0], 3.0));
        assert!(area(&both, EDGE) > 10.0);
        let ring = line(Style { thicker: 4.0, look: Look::Outline, ..of(7.0) });
        assert!(ring.at(3.5, 2.5) == 0 && ring.at(3.5, 0.5) == FILL);
        // Thinner by half: what was one block is half a one.
        let thin = line(Style { thicker: -0.5, ..of(7.0) });
        assert!((area(&thin, FILL) - 1.25).abs() < 0.6, "{}", area(&thin, FILL));
    }
    #[test]
    fn lines_of_text_are_aligned_spaced_and_bent() {
        let make = |s: Style| letters(None, "HHH\nI", &s).unwrap();
        let left = make(of(7.0));
        assert_eq!(left.size(), [17.0, 16.0]);
        assert!(left.at(0.5, 0.5) > 0 && left.at(8.5, 3.5) == 0);
        assert!(make(Style { align: Align::Middle, ..of(7.0) }).at(8.5, 3.5) > 0);
        assert!(make(Style { align: Align::Right, ..of(7.0) }).at(15.5, 3.5) > 0);
        assert_eq!(make(Style { gap: [1.0, 2.0], ..of(7.0) }).size(), [19.0, 18.0]);
        let flat = letters(None, "HHHHHH", &of(7.0)).unwrap();
        let bent = letters(None, "HHHHHH", &Style { arch: 90.0, ..of(7.0) }).unwrap();
        assert!(bent.size()[1] > flat.size()[1] + 3.0 && bent.size()[0] < flat.size()[0] + 8.0);
        let more = area(&bent, FILL) / area(&flat, FILL);
        assert!((1.0..1.25).contains(&more), "{more} {:?} {:?}", flat.size(), bent.size());
        assert!(letters(None, "HH", &Style { slant: 0.5, ..of(7.0) }).unwrap().size()[0] > 13.0);
        for c in ('A'..='Z').chain('0'..='9') {
            assert!(small(c).is_some_and(|r| r.0[0] | r.0[6] > 0), "{c}");
        }
    }
    /// Small letters keep every stroke, a block wide: in each row of blocks of an A and B there is
    /// something, and nothing thinner than the middle of a block.
    #[test]
    fn small_letters_stand_on_the_blocks() {
        for (font, size) in [(epaint_default_fonts::UBUNTU_LIGHT, 6.0), (epaint_default_fonts::UBUNTU_LIGHT, 8.0), (epaint_default_fonts::HACK_REGULAR, 6.0)] {
            let l = letters(Some((font, 0)), "ABe", &of(size)).unwrap();
            let [w, h] = l.size().map(|v| v as i32);
            let full = |x: i32, y: i32| (0..36).filter(|i| l.at(f64::from(x) + f64::from(i % 6) / 6.0 + 0.01, f64::from(y) + f64::from(i / 6) / 6.0 + 0.01) > 0).count() as f32 >= 36.0 * l.least;
            for y in (0..h).rev() {
                println!("{}", (0..w).map(|x| if full(x, y) { '#' } else { '.' }).collect::<String>());
            }
            assert!((size as i32..=size as i32 + 1).contains(&h));
            // The stem of the B is whole.
            assert!((0..w).any(|x| (0..h).all(|y| full(x, y))));
        }
    }
    #[test]
    fn a_capital_i_is_as_high_as_asked() {
        let l = letters(Some((epaint_default_fonts::HACK_REGULAR, 0)), "I", &of(10.0)).unwrap();
        assert_eq!(l.size()[1], 10.0);
        // Its stem is in the middle, the corners beside it are empty.
        let w = l.size()[0];
        assert!(l.at(w / 2.0, 5.0) > 0 && l.at(0.1, 5.0) == 0);
        let o = letters(Some((epaint_default_fonts::HACK_REGULAR, 0)), "O", &of(12.0)).unwrap();
        assert!(o.at(o.size()[0] / 2.0, 6.0) == 0 && o.at(o.size()[0] / 2.0, 0.6) > 0);
        let two = letters(Some((epaint_default_fonts::UBUNTU_LIGHT, 0)), "a\nb", &of(5.0)).unwrap();
        assert!(two.size()[1] > 9.0);
        assert!(letters(Some((b"nothing", 0)), "a", &of(5.0)).is_err());
    }
}
