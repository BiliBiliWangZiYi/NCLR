//! Photos and films small enough for the corners of a skin: about two and a half thousand bytes.
//! The usual way: brightness and colour apart, 8x8 blocks as waves, coarse where the eye doesn't
//! see it, films as the change from picture to picture, and everything through a binary range
//! coder that learns as it goes.

/// Size a photo is shown in.
pub const W: usize = 120;
pub const H: usize = 192;
/// Sizes a photo may be kept in; smaller ones leave more bytes for each pixel.
const STUFEN: [(usize, usize); 6] = [(120, 192), (100, 160), (80, 128), (60, 96), (40, 64), (30, 48)];
const SCHRITTE: u32 = 56;

/// One plane of a picture.
#[derive(Clone)]
struct Ebene {
    w: usize,
    h: usize,
    p: Vec<f32>,
}
impl Ebene {
    fn leer(w: usize, h: usize) -> Self {
        Self { w, h, p: vec![0.0; w * h] }
    }
    fn an(&self, x: usize, y: usize) -> f32 {
        self.p[y.min(self.h - 1) * self.w + x.min(self.w - 1)]
    }
    /// Between the pixels; for making it bigger.
    fn weich(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        let (i, j) = (x as usize, y as usize);
        let (f, g) = (x - i as f32, y - j as f32);
        let m = |a: f32, b: f32, t: f32| a + (b - a) * t;
        m(m(self.an(i, j), self.an(i + 1, j), f), m(self.an(i, j + 1), self.an(i + 1, j + 1), f), g)
    }
    fn groesse(&self, w: usize, h: usize) -> Self {
        let (fx, fy) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        let mut aus = Self::leer(w, h);
        if fx <= 1.0 && fy <= 1.0 {
            for y in 0..h {
                for x in 0..w {
                    aus.p[y * w + x] = self.weich((x as f32 + 0.5) * fx - 0.5, (y as f32 + 0.5) * fy - 0.5);
                }
            }
            return aus;
        }
        // Smaller: the mean of what falls on each pixel, edges by their share.
        let anteile = |n: usize, f: f32, voll: usize| -> Vec<(usize, f32)> {
            let (a, b) = (n as f32 * f, (n + 1) as f32 * f);
            (a as usize..(b.ceil() as usize).min(voll)).map(|i| (i, (b.min(i as f32 + 1.0) - a.max(i as f32)).max(0.0))).collect()
        };
        for y in 0..h {
            let ys = anteile(y, fy, self.h);
            for x in 0..w {
                let (mut s, mut g) = (0.0, 0.0);
                for (i, a) in anteile(x, fx, self.w) {
                    for (j, b) in &ys {
                        s += self.p[j * self.w + i] * a * b;
                        g += a * b;
                    }
                }
                aus.p[y * w + x] = s / g.max(1e-6);
            }
        }
        aus
    }
}
/// Brightness, and the colours at half size.
type Bild = [Ebene; 3];
fn zu_ebenen(p: &[u8], w: usize, h: usize) -> Bild {
    let mut e = [Ebene::leer(w, h), Ebene::leer(w, h), Ebene::leer(w, h)];
    for (i, c) in p.chunks(4).enumerate().take(w * h) {
        let [r, g, b] = [0, 1, 2].map(|k| f32::from(c[k]));
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        e[0].p[i] = y - 128.0;
        e[1].p[i] = (b - y) * 0.564;
        e[2].p[i] = (r - y) * 0.713;
    }
    e
}
fn zu_farben(b: &Bild, w: usize, h: usize) -> Vec<u8> {
    let [y, u, v] = b.each_ref().map(|e| e.groesse(w, h));
    let mut aus = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let (l, cb, cr) = (y.p[i] + 128.0, u.p[i], v.p[i]);
        for c in [l + 1.403 * cr, l - 0.344 * cb - 0.714 * cr, l + 1.773 * cb] {
            aus.push((c + 0.5).clamp(0.0, 255.0) as u8);
        }
        aus.push(255);
    }
    aus
}

/// Part `[x, y, w, h]` of a picture, [`W`]x[`H`]; where it is see-through it becomes dark.
pub fn zuschnitt(p: &[u8], w: usize, h: usize, [x, y, b, hh]: [f32; 4]) -> Vec<u8> {
    let (x0, y0) = ((x.round() as usize).min(w - 1), (y.round() as usize).min(h - 1));
    let (b, hh) = ((b.round() as usize).clamp(1, w - x0), (hh.round() as usize).clamp(1, h - y0));
    let farben = [0, 1, 2].map(|k| {
        let mut e = Ebene::leer(b, hh);
        for j in 0..hh {
            for i in 0..b {
                let o = ((y0 + j) * w + x0 + i) * 4;
                let a = f32::from(p[o + 3]) / 255.0;
                e.p[j * b + i] = f32::from(p[o + k]) * a + 18.0 * (1.0 - a);
            }
        }
        e.groesse(W, H)
    });
    (0..W * H).flat_map(|i| [0, 1, 2, 3].map(|k| if k == 3 { 255 } else { (farben[k].p[i] + 0.5) as u8 })).collect()
}

// The range coder: every yes-or-no question has a place that remembers how it was answered.
const N_ORTE: usize = 2048;
trait Weg {
    fn frage(&mut self, ort: usize, ja: bool) -> bool;
    fn gleich(&mut self, ja: bool) -> bool;
}
struct Schreiber {
    p: Vec<u16>,
    tief: u64,
    weite: u32,
    halt: u8,
    zahl: u32,
    aus: Vec<u8>,
}
impl Schreiber {
    fn neu() -> Self {
        Self { p: vec![2048; N_ORTE], tief: 0, weite: !0, halt: 0, zahl: 0, aus: Vec::new() }
    }
    fn schiebe(&mut self) {
        if self.tief < 0xFF00_0000 || self.tief > 0xFFFF_FFFF {
            let ueber = (self.tief >> 32) as u8;
            if self.zahl > 0 {
                self.aus.push(self.halt.wrapping_add(ueber));
                for _ in 1..self.zahl {
                    self.aus.push(0xFFu8.wrapping_add(ueber));
                }
            }
            self.zahl = 0;
            self.halt = (self.tief >> 24) as u8;
        }
        self.zahl += 1;
        self.tief = (self.tief & 0x00FF_FFFF) << 8;
    }
    fn nach(&mut self) {
        while self.weite < 1 << 24 {
            self.weite <<= 8;
            self.schiebe();
        }
    }
    fn fertig(mut self) -> Vec<u8> {
        for _ in 0..5 {
            self.schiebe();
        }
        // The reader takes missing bytes as zero.
        while self.aus.last() == Some(&0) {
            self.aus.pop();
        }
        self.aus
    }
}
fn lerne(p: &mut u16, ja: bool) {
    if ja { *p += (4096 - *p) >> 4 } else { *p -= *p >> 4 }
    *p = (*p).clamp(32, 4064);
}
impl Weg for Schreiber {
    fn frage(&mut self, ort: usize, ja: bool) -> bool {
        let grenze = (self.weite >> 12) * u32::from(self.p[ort]);
        if ja {
            self.weite = grenze;
        } else {
            self.tief += u64::from(grenze);
            self.weite -= grenze;
        }
        lerne(&mut self.p[ort], ja);
        self.nach();
        ja
    }
    fn gleich(&mut self, ja: bool) -> bool {
        self.weite >>= 1;
        if !ja {
            self.tief += u64::from(self.weite);
        }
        self.nach();
        ja
    }
}
struct Leser<'a> {
    p: Vec<u16>,
    b: &'a [u8],
    i: usize,
    weite: u32,
    wert: u32,
}
impl<'a> Leser<'a> {
    fn neu(b: &'a [u8]) -> Self {
        let mut l = Self { p: vec![2048; N_ORTE], b, i: 0, weite: !0, wert: 0 };
        (0..4).for_each(|_| l.wert = l.wert << 8 | l.byte());
        l
    }
    fn byte(&mut self) -> u32 {
        self.i += 1;
        self.b.get(self.i - 1).map_or(0, |b| u32::from(*b))
    }
    fn nach(&mut self) {
        while self.weite < 1 << 24 {
            self.weite <<= 8;
            self.wert = self.wert << 8 | self.byte();
        }
    }
}
impl Weg for Leser<'_> {
    fn frage(&mut self, ort: usize, _: bool) -> bool {
        let grenze = (self.weite >> 12) * u32::from(self.p[ort]);
        let ja = self.wert < grenze;
        if ja {
            self.weite = grenze;
        } else {
            self.wert -= grenze;
            self.weite -= grenze;
        }
        lerne(&mut self.p[ort], ja);
        self.nach();
        ja
    }
    fn gleich(&mut self, _: bool) -> bool {
        self.weite >>= 1;
        let ja = self.wert < self.weite;
        if !ja {
            self.wert -= self.weite;
        }
        self.nach();
        ja
    }
}

/// The waves of an 8x8 block, and the order from slow to fast.
struct Tafel {
    cos: [[f32; 8]; 8],
    folge: [usize; 64],
}
fn tafel() -> Tafel {
    let cos = std::array::from_fn(|u| {
        std::array::from_fn(|x| {
            let f = if u == 0 { (0.125f32).sqrt() } else { 0.5 };
            f * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos()
        })
    });
    let mut folge: [usize; 64] = std::array::from_fn(|i| i);
    folge.sort_by_key(|i| {
        let (x, y) = (i % 8, i / 8);
        (x + y, if (x + y) % 2 == 0 { x } else { y })
    });
    Tafel { cos, folge }
}
impl Tafel {
    fn hin(&self, b: &[f32; 64]) -> [f32; 64] {
        let mut z = [0.0; 64];
        for y in 0..8 {
            for u in 0..8 {
                z[y * 8 + u] = (0..8).map(|x| b[y * 8 + x] * self.cos[u][x]).sum();
            }
        }
        let mut aus = [0.0; 64];
        for v in 0..8 {
            for u in 0..8 {
                aus[v * 8 + u] = (0..8).map(|y| z[y * 8 + u] * self.cos[v][y]).sum();
            }
        }
        aus
    }
    fn her(&self, b: &[f32; 64]) -> [f32; 64] {
        let mut z = [0.0; 64];
        for v in 0..8 {
            for x in 0..8 {
                z[v * 8 + x] = (0..8).map(|u| b[v * 8 + u] * self.cos[u][x]).sum();
            }
        }
        let mut aus = [0.0; 64];
        for y in 0..8 {
            for x in 0..8 {
                aus[y * 8 + x] = (0..8).map(|v| z[v * 8 + x] * self.cos[v][y]).sum();
            }
        }
        aus
    }
}

/// Codes one whole number, its size first.
fn zahl(weg: &mut impl Weg, ort: usize, v: i32) -> i32 {
    // Known not to be zero.
    let minus = weg.gleich(v < 0);
    let g = v.unsigned_abs().max(1);
    let mut n = 1;
    while n < 14 && weg.frage(ort + n - 1, g > n as u32) {
        n += 1;
    }
    let mut wert = n as u32;
    if n == 14 {
        // Rare and big: plain bits.
        let rest = g.saturating_sub(14).min(1023);
        let mut r = 0;
        for k in (0..10).rev() {
            r |= u32::from(weg.gleich(rest >> k & 1 == 1)) << k;
        }
        wert = 14 + r;
    }
    if minus { -(wert as i32) } else { wert as i32 }
}

fn stufe(q: u32) -> f32 {
    2.0 * 1.09f32.powi(q as i32)
}

/// Both ways in one, so reader and writer can't drift apart: with `soll` it writes that picture,
/// without it reads. Returns the picture as the reader sees it.
fn bild(weg: &mut impl Weg, t: &Tafel, soll: Option<&Bild>, vorher: Option<&Bild>, w: usize, h: usize, q: u32) -> Bild {
    let mut aus = [Ebene::leer(w, h), Ebene::leer(w.div_ceil(2), h.div_ceil(2)), Ebene::leer(w.div_ceil(2), h.div_ceil(2))];
    for k in 0..3 {
        let farbe = usize::from(k > 0);
        let grob = stufe(q) * if farbe == 1 { 1.5 } else { 1.0 };
        let (ew, eh) = (aus[k].w, aus[k].h);
        // How much was in the blocks to the left and above.
        let mut voll = vec![0usize; ew.div_ceil(8) + 1];
        for by in (0..eh).step_by(8) {
            let mut links = 0;
            for bx in (0..ew).step_by(8) {
                // First guess: the picture before, or the pixels along the edge already there.
                let mut rand = Vec::with_capacity(16);
                if bx > 0 {
                    rand.extend((0..8).map(|j| aus[k].an(bx - 1, by + j)));
                }
                if by > 0 {
                    rand.extend((0..8).map(|i| aus[k].an(bx + i, by - 1)));
                }
                let (hat_l, hat_o) = (bx > 0, by > 0);
                let mittel = if rand.is_empty() { 0.0 } else { rand.iter().sum::<f32>() / rand.len() as f32 };
                let neben: [f32; 64] = std::array::from_fn(|i| {
                    let (x, y) = (i % 8, i / 8);
                    // Smoothly on from both edges.
                    let l = if hat_l { aus[k].an(bx - 1, by + y) } else { mittel };
                    let o = if hat_o { aus[k].an(bx + x, by - 1) } else { mittel };
                    let (a, b) = ((8 - x) as f32, (8 - y) as f32);
                    (l * a + o * b + mittel * 6.0) / (a + b + 6.0)
                });
                let davor: Option<[f32; 64]> = vorher.map(|v| std::array::from_fn(|i| v[k].an(bx + i % 8, by + i / 8)));
                let ziel: Option<[f32; 64]> = soll.map(|s| std::array::from_fn(|i| s[k].an(bx + i % 8, by + i / 8)));
                let fern = |a: &[f32; 64], b: &[f32; 64]| a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>();
                let anfang = match &davor {
                    Some(d) => {
                        let neu = ziel.as_ref().is_some_and(|z| fern(z, &neben) < fern(z, d) * 0.8);
                        if weg.frage(farbe, neu) { neben } else { *d }
                    }
                    None => neben,
                };
                let wellen = ziel.map(|z| t.hin(&std::array::from_fn(|i| z[i] - anfang[i])));
                let schritt = |i: usize| grob * (1.0 + 0.16 * (i % 8 + i / 8) as f32);
                let werte: Option<[i32; 64]> = wellen.map(|c| {
                    std::array::from_fn(|n| {
                        let i = t.folge[n];
                        let v = c[i] / schritt(i);
                        // Small ones cost more than they are worth.
                        let rund = if n == 0 { 0.5 } else { 0.34 };
                        ((v.abs() + rund) as i32).min(1000) * if v < 0.0 { -1 } else { 1 }
                    })
                });
                let ende = werte.map_or(0, |v| v.iter().rposition(|v| *v != 0).map_or(0, |n| n + 1));
                let nah = (links + voll[bx / 8]).min(24) / 5;
                let lage = |n: usize| [0, 1, 2, 3, 4, 4, 5, 5, 6, 6, 7, 7, 7, 7, 8].get(n).copied().unwrap_or(if n < 28 { 9 } else { 10 });
                let mut c = [0.0f32; 64];
                let (mut n, mut da, mut letzte) = (0, 0, 1);
                while n < 64 {
                    // Anything more in this block?
                    if letzte != 0 && !weg.frage(16 + farbe * 60 + if n == 0 { nah } else { 5 + lage(n) + 11 * usize::from(da > 2) }, n < ende) {
                        break;
                    }
                    let v = werte.map_or(0, |v| v[n]);
                    let ja = weg.frage(160 + farbe * 60 + lage(n) + 11 * usize::from(da > 0) + 11 * usize::from(letzte > 1), v != 0);
                    letzte = 0;
                    if ja {
                        let v = zahl(weg, 320 + farbe * 200 + lage(n) * 14, v);
                        let i = t.folge[n];
                        c[i] = v as f32 * schritt(i);
                        da += 1;
                        letzte = v.unsigned_abs() as usize;
                    }
                    n += 1;
                }
                links = da;
                voll[bx / 8] = da;
                let r = t.her(&c);
                for i in 0..64 {
                    let (x, y) = (bx + i % 8, by + i / 8);
                    if x < ew && y < eh {
                        aus[k].p[y * ew + x] = (anfang[i] + r[i]).clamp(-140.0, 140.0);
                    }
                }
            }
        }
    }
    aus
}

fn schreibe(t: &Tafel, bilder: &[Bild], w: usize, h: usize, q: u32) -> (Vec<u8>, Vec<Bild>) {
    let mut s = Schreiber::neu();
    let mut fertig: Vec<Bild> = Vec::with_capacity(bilder.len());
    for b in bilder {
        let neu = bild(&mut s, t, Some(b), fertig.last(), w, h, q);
        fertig.push(neu);
    }
    (s.fertig(), fertig)
}

/// Pictures of [`W`]x[`H`] RGBA in at most `platz` bytes, as good as that allows.
pub fn packe(bilder: &[Vec<u8>], platz: usize) -> Option<Vec<u8>> {
    if bilder.is_empty() || bilder.iter().any(|b| b.len() != W * H * 4) || platz < 60 {
        return None;
    }
    let t = tafel();
    let ganz: Vec<Bild> = bilder.iter().map(|b| zu_ebenen(b, W, H)).collect();
    let mut beste: Option<(f64, Vec<u8>)> = None;
    for (nr, (w, h)) in STUFEN.into_iter().enumerate() {
        // Many big pictures can't fit; don't waste time on them.
        if w * h * bilder.len() > 70_000 && nr + 1 < STUFEN.len() {
            continue;
        }
        let klein: Vec<Bild> = ganz
            .iter()
            .map(|b| [b[0].groesse(w, h), b[1].groesse(w.div_ceil(2), h.div_ceil(2)), b[2].groesse(w.div_ceil(2), h.div_ceil(2))])
            .collect();
        let (mut fein, mut grob) = (0, SCHRITTE - 1);
        while fein < grob {
            let m = (fein + grob) / 2;
            if schreibe(&t, &klein, w, h, m).0.len() + 2 <= platz { grob = m } else { fein = m + 1 }
        }
        let (daten, fertig) = schreibe(&t, &klein, w, h, fein);
        if daten.len() + 2 > platz {
            continue;
        }
        let mut fehler = 0.0f64;
        for (a, b) in ganz.iter().zip(&fertig) {
            for k in 0..3 {
                let g = b[k].groesse(W, H);
                fehler += a[k].p.iter().zip(&g.p).map(|(a, b)| f64::from((a - b).powi(2))).sum::<f64>() * if k == 0 { 1.0 } else { 0.4 };
            }
        }
        if beste.as_ref().is_none_or(|b| fehler < b.0) {
            beste = Some((fehler, [&[nr as u8, fein as u8][..], &daten].concat()));
        }
    }
    beste.map(|b| b.1)
}
/// `zahl` pictures back, [`W`]x[`H`] RGBA. Anything unreadable gives nonsense pictures, no crash.
pub fn entpacke(b: &[u8], zahl: usize) -> Option<Vec<Vec<u8>>> {
    let (w, h) = *STUFEN.get(usize::from(*b.first()?))?;
    let q = u32::from(*b.get(1)?);
    if q >= SCHRITTE || zahl == 0 || zahl > 64 || w * h * zahl > 70_000 && w != 30 {
        return None;
    }
    let (t, mut l) = (tafel(), Leser::neu(&b[2..]));
    let mut letzte: Option<Bild> = None;
    let mut aus = Vec::with_capacity(zahl);
    for _ in 0..zahl {
        let neu = bild(&mut l, &t, None, letzte.as_ref(), w, h, q);
        aus.push(zu_farben(&neu, W, H));
        letzte = Some(neu);
    }
    Some(aus)
}
