//! From any picture to a cape: 64x32 RGBA, with wings for the elytra.
pub const B: usize = 64;
pub const H: usize = 32;
pub const GROSS: usize = B * H * 4;
use crate::cape::foto;

/// How many pictures an animated cape can have, drawn in pixels or from photos.
pub const BILDER: usize = 23;
pub const FOTOS: usize = 12;

/// One picture of a cape: the game's own 64x32 one, and for photos the back again, fine
/// ([`foto::W`]x[`foto::H`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Bild {
    pub klein: Vec<u8>,
    pub fein: Option<Vec<u8>>,
}
impl Bild {
    /// A photo; the game's picture is made from it.
    pub fn aus_foto(fein: Vec<u8>) -> Self {
        let mut klein = vec![0u8; GROSS];
        for y in 0..16 {
            for x in 0..10 {
                let (a, b) = ((x * 12) as f64, (y * 12) as f64);
                setze(&mut klein, 1 + x, 1 + y, mittel(&fein, foto::W, [a, b, a + 12.0, b + 12.0]));
            }
        }
        naht(&mut klein);
        fluegel(&mut klein);
        Self { klein, fein: Some(fein) }
    }
}
pub fn dauer(ms: u32) -> u16 {
    ms.clamp(50, 5000) as u16
}
/// A finished cape: one picture, or several that change every `ms` milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Umhang {
    pub bilder: Vec<Bild>,
    pub ms: u16,
}
impl Umhang {
    pub fn neu(bilder: Vec<Bild>, ms: u32) -> Option<Self> {
        let gut = (1..=BILDER).contains(&bilder.len())
            && bilder.iter().all(|b| b.klein.len() == GROSS && b.fein.is_some() == bilder[0].fein.is_some() && b.fein.as_ref().is_none_or(|f| f.len() == foto::W * foto::H * 4));
        gut.then_some(Self { bilder, ms: dauer(ms) })
    }
    pub fn fein(&self) -> bool {
        self.bilder[0].fein.is_some()
    }

    /// From a file: a GIF, or a picture the game decodes.
    pub fn aus_datei(b: &[u8], png: impl Fn(&[u8]) -> Option<(u32, u32, Vec<u8>)>) -> Option<Self> {
        if b.starts_with(b"GIF8") {
            let mut alle: Vec<(Bild, u32)> = Vec::new();
            crate::cape::gif::lies(b, |w, h, p, ms| {
                // A picture that can't be a cape is left out.
                alle.extend(umhang(w, h, p, w == B || vorlage(w, h, p).is_some_and(|v| v.spalten != B)).map(|b| (b, ms.min(5000))));
                alle.len() < 400
            })?;
            return Self::aus_folge(alle);
        }
        let (w, h, p) = png(b)?;
        let (w, h) = (w as usize, h as usize);
        if p.len() != w * h * 4 {
            return None;
        }
        // Finished pictures under each other, as animated cape templates come.
        if let Some(v) = vorlage(w, h, &p).filter(|v| v.zahl > 1) {
            let eins = h / v.zahl;
            let alle = p.chunks(eins * w * 4).take(400).filter_map(|t| umhang(w, eins, t, true)).map(|b| (b, 100)).collect();
            return Self::aus_folge(alle);
        }
        Self::neu(vec![umhang(w, h, &p, true)?], 100)
    }
    /// Evens out the times and thins out what is too much.
    fn aus_folge(mut alle: Vec<(Bild, u32)>) -> Option<Self> {
        let erste = alle.first()?.1;
        let hoechstens = if alle[0].0.fein.is_some() { FOTOS } else { BILDER };
        if alle.iter().all(|a| a.0 == alle[0].0) {
            alle.truncate(1);
        }
        if alle.len() <= hoechstens && alle.iter().all(|a| a.1 == erste) {
            return Self::neu(alle.into_iter().map(|a| a.0).collect(), erste);
        }
        let ganz: u32 = alle.iter().map(|a| a.1).sum();
        let n = hoechstens.min((ganz / 50).max(1) as usize);
        let bilder = (0..n).map(|i| {
            let t = (u64::from(ganz) * (2 * i as u64 + 1) / (2 * n as u64)) as u32;
            let mut bis = 0;
            alle.iter().find(|a| { bis += a.1; t < bis }).or(alle.last()).map(|a| a.0.clone())
        });
        Self::neu(bilder.collect::<Option<_>>()?, ganz / n as u32)
    }


    /// A 64x64 picture for the game's texture sheet.
    pub fn stueck(&self, nr: usize, was: Stueck) -> Vec<u8> {
        let b = &self.bilder[nr.min(self.bilder.len() - 1)];
        match (was, &b.fein) {
            (Stueck::Kachel(k), Some(f)) => (0..64 * 64)
                .flat_map(|i| {
                    // 60 wide; the last column again beside it, so nothing foreign shows at the seam.
                    let (x, y) = (k % 2 * 60 + (i % 64).min(59), k / 2 * 64 + i / 64);
                    lies(f, foto::W, x, y)
                })
                .collect(),
            (Stueck::Vorschau, Some(f)) => (0..64 * 64)
                .flat_map(|i| {
                    let (x, y) = ((i % 64).min(39) as f64 * 3.0, (i / 64) as f64 * 3.0);
                    mittel(f, foto::W, [x, y, x + 3.0, y + 3.0])
                })
                .collect(),
            // As the game keeps a cape: the upper half of a skin's place.
            _ => {
                let mut aus = b.klein.clone();
                aus.resize(64 * 64 * 4, 0);
                aus
            }
        }
    }
}
/// What goes into one place of the texture sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stueck {
    /// The game's own cape picture.
    Grund,
    /// One of the six tiles of a photo, two beside each other.
    Kachel(usize),
    /// A photo at 40x64, for lists.
    Vorschau,
}

type Rgba = [u8; 4];
fn lies(p: &[u8], breit: usize, x: usize, y: usize) -> Rgba {
    let i = (y * breit + x) * 4;
    [p[i], p[i + 1], p[i + 2], p[i + 3]]
}
fn setze(p: &mut [u8], x: usize, y: usize, c: Rgba) {
    let i = (y * B + x) * 4;
    p[i..i + 4].copy_from_slice(&c);
}
fn dunkler(c: Rgba, f: f32) -> Rgba {
    let d = |i: usize| (f32::from(c[i]) * f) as u8;
    [d(0), d(1), d(2), c[3]]
}

/// The mean of a rectangle of the picture.
fn mittel(p: &[u8], w: usize, r: [f64; 4]) -> Rgba {
    let (x0, y0) = (r[0] as usize, r[1] as usize);
    let (x1, y1) = ((r[2].ceil() as usize).max(x0 + 1), (r[3].ceil() as usize).max(y0 + 1));
    let mut s = [0u64; 4];
    let mut n = 0u64;
    for y in y0..y1.min(p.len() / 4 / w) {
        for x in x0..x1.min(w) {
            let c = lies(p, w, x, y);
            let a = u64::from(c[3]);
            for i in 0..3 {
                s[i] += u64::from(c[i]) * a;
            }
            s[3] += a;
            n += 1;
        }
    }
    if s[3] == 0 {
        return [0; 4];
    }
    [(s[0] / s[3]) as u8, (s[1] / s[3]) as u8, (s[2] / s[3]) as u8, (s[3] / n.max(1)) as u8]
}

/// How a cape template is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Vorlage {
    spalten: usize,
    zeilen: usize,
    /// Pixels to a texel.
    mal: usize,
    /// Pictures under each other.
    zahl: usize,
}
/// The game's own 64x32; cut off after the cape, 22x17; or after the wings, 46x22. In any of them
/// a texel may be many pixels.
fn vorlage(w: usize, h: usize, p: &[u8]) -> Option<Vorlage> {
    if p.len() != w * h * 4 {
        return None;
    }
    [(64, 32), (22, 17), (46, 22)].into_iter().find_map(|(spalten, zeilen)| {
        let mal = w / spalten;
        if mal == 0 || mal > 64 || w % spalten != 0 || h == 0 || h % (zeilen * mal) != 0 {
            return None;
        }
        let v = Vorlage { spalten, zeilen, mal, zahl: h / (zeilen * mal) };
        // A photo can have the same shape; a template has places that show nowhere, and they are
        // of one colour: beside the cape's upper edge, and below the cape.
        let nah = |a: Rgba, b: Rgba| a[3] < 8 && b[3] < 8 || a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 4);
        let einfarbig = |x: [usize; 2], y: [usize; 2]| {
            (0..v.zahl).all(|n| {
                let y0 = n * zeilen * mal;
                let c = lies(p, w, x[0] * mal, y0 + y[0] * mal);
                (y0 + y[0] * mal..y0 + y[1] * mal).all(|j| (x[0] * mal..x[1] * mal).all(|i| nah(lies(p, w, i, j), c)))
            })
        };
        let echt = match spalten {
            64 => v.zahl == 1 || einfarbig([46, 64], [0, 32]),
            22 => einfarbig([21, 22], [0, 1]),
            _ => einfarbig([0, 22], [17, 22]),
        };
        echt.then_some(v)
    })
}

/// A cape template ([`vorlage`]) as it is; any other picture goes on the back of a new
/// cape, cut to fit.
pub fn umhang(w: usize, h: usize, p: &[u8], darf_vorlage: bool) -> Option<Bild> {
    if w == 0 || h == 0 || w > 8192 || h > 8192 || p.len() != w * h * 4 {
        return None;
    }
    if let Some(v) = vorlage(w, h, p).filter(|v| darf_vorlage && v.zahl == 1) {
        let f = v.mal;
        let mut klein = vec![0u8; GROSS];
        let mut glatt = true;
        for y in 0..v.zeilen {
            for x in 0..v.spalten {
                let c = lies(p, w, x * f, y * f);
                let gleich = (0..f * f).all(|i| lies(p, w, x * f + i % f, y * f + i / f) == c);
                glatt &= gleich;
                let c = if gleich { c } else { mittel(p, w, [x * f, y * f, (x + 1) * f, (y + 1) * f].map(|v| v as f64)) };
                setze(&mut klein, x, y, c);
            }
        }
        // A cape with nothing on the back would be an invisible one.
        let zu = (0..160).filter(|i| lies(&klein, B, 1 + i % 10, 1 + i / 10)[3] > 128).count();
        if zu < 16 {
            return None;
        }
        if !glatt {
            // Finer than the game's own capes: kept as a photo.
            return Some(Bild::aus_foto(foto::zuschnitt(p, w, h, [f, f, 10 * f, 16 * f].map(|v| v as f32))));
        }
        fluegel(&mut klein);
        return Some(Bild { klein, fein: None });
    }
    // The back shows 10x16 texels.
    let s = (w as f64 / 10.0).min(h as f64 / 16.0);
    let (x0, y0) = ((w as f64 - 10.0 * s) / 2.0, (h as f64 - 16.0 * s) / 2.0);
    if s >= 3.0 {
        return Some(Bild::aus_foto(foto::zuschnitt(p, w, h, [x0, y0, 10.0 * s, 16.0 * s].map(|v| v as f32))));
    }
    let mut klein = vec![0u8; GROSS];
    for y in 0..16 {
        for x in 0..10 {
            let r = [x0 + x as f64 * s, y0 + y as f64 * s, x0 + (x + 1) as f64 * s, y0 + (y + 1) as f64 * s];
            let c = mittel(p, w, r);
            // Cloth has no holes: see-through places become dark.
            let a = f32::from(c[3]) / 255.0;
            let [r, g, b] = [0, 1, 2].map(|i| (f32::from(c[i]) * a + 24.0 * (1.0 - a)) as u8);
            setze(&mut klein, 1 + x, 1 + y, [r, g, b, 255]);
        }
    }
    naht(&mut klein);
    fluegel(&mut klein);
    Some(Bild { klein, fein: None })
}

/// Edges and lining, made from the back.
pub fn naht(p: &mut [u8]) {
    for y in 0..16 {
        let (l, r) = (lies(p, B, 1, 1 + y), lies(p, B, 10, 1 + y));
        setze(p, 0, 1 + y, dunkler(l, 0.8));
        setze(p, 11, 1 + y, dunkler(r, 0.8));
        for x in 0..10 {
            let c = lies(p, B, 10 - x, 1 + y);
            setze(p, 12 + x, 1 + y, dunkler(c, 0.45));
        }
    }
    for x in 0..10 {
        let (o, u) = (lies(p, B, 1 + x, 1), lies(p, B, 1 + x, 16));
        setze(p, 1 + x, 0, dunkler(o, 0.9));
        setze(p, 11 + x, 0, dunkler(u, 0.7));
    }
}

/// The game takes the elytra's picture from the cape too. Without one the wings would vanish.
pub fn fluegel(p: &mut [u8]) {
    if (0..22).any(|y| (24..46).any(|x| lies(p, B, x, y)[3] > 0)) {
        return;
    }
    for y in 0..20 {
        for x in 0..10 {
            let c = lies(p, B, 1 + x, 1 + y * 16 / 20);
            let c = [c[0], c[1], c[2], 255];
            setze(p, 24 + x, 2 + y, dunkler(c, 0.8));
            setze(p, 36 + x, 2 + y, c);
        }
        for x in 0..2 {
            for (nach, von) in [(22 + x, 24), (34 + x, 45)] {
                let c = lies(p, B, von, 2 + y);
                setze(p, nach, 2 + y, dunkler(c, 0.7));
            }
        }
    }
    for x in 0..10 {
        let (o, u) = (lies(p, B, 36 + x, 2), lies(p, B, 36 + x, 21));
        for y in 0..2 {
            setze(p, 24 + x, y, o);
            setze(p, 34 + x, y, u);
        }
    }
}
