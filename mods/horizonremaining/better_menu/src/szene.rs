//! Das Lager als reine Daten: Kamera, Flächen, Licht und Anordnung.
//!
//! Horizon gibt Mods im Hauptmenü noch keine Blocktabelle (die gibt es erst in einer Welt), darum
//! baut die Mod ihre Szene selbst aus Flächen mit den Texturen des Spiels.
//! x geht nach rechts, y nach oben, z vom Betrachter weg.
use std::collections::{HashMap, HashSet};

pub type P3 = [f32; 3];

pub const FEUER: P3 = [0.0, 0.45, 0.4];
pub const SPIELER: P3 = [2.35, 0.0, 0.1];
pub const GOLEM: P3 = [-2.7, 0.0, 3.6];
pub const BAER: P3 = [0.95, 0.0, 2.3];
pub const FASS: P3 = [4.3, 0.5, 0.9];
pub const EISLOCH: P3 = [-0.6, 0.0, 7.5];
pub const ZELT: P3 = [5.9, 1.0, 4.4];
/// Rundweg des Eisbärjungen ums Feuer; benachbarte Plätze sind frei verbunden.
pub const BAERWEG: [P3; 4] = [[0.95, 0.0, 2.3], [-1.15, 0.0, 3.0], [-1.05, 0.0, -1.25], [1.0, 0.0, -1.35]];
/// Hier sitzt es, wenn der Spieler es streichelt.
pub const STREICHELN: P3 = [1.5, 0.0, -0.75];
/// So rennt der Spieler vom Baumstamm ins Zelt.
pub const INS_ZELT: [P3; 4] = [[2.1, 0.0, -0.35], [3.0, 0.0, 1.7], [5.5, 0.0, 2.9], [5.9, 0.0, 5.2]];
/// Plätze, zwischen denen das Kaninchen hoppelt.
pub const KANINCHEN: [P3; 4] = [[-2.0, 0.0, -0.4], [-0.2, 0.0, -2.4], [-3.1, 0.0, 0.9], [3.6, 0.0, -1.5]];

pub fn minus(a: P3, b: P3) -> P3 {
    std::array::from_fn(|i| a[i] - b[i])
}
pub fn punkt(a: P3, b: P3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn laenge(a: P3) -> f32 {
    punkt(a, a).sqrt()
}

/// Eine feste Zufallszahl von 0 bis 1 zu `n`.
pub fn zufall(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}
pub fn zufall2(a: i32, b: i32) -> f32 {
    zufall((a.wrapping_mul(7349) ^ b.wrapping_mul(91_283)) as u32)
}

/// Ein Ort auf einem Streckenzug, `t` von 0 bis 1, und die Richtung dort.
pub fn strecke(weg: &[P3], t: f32) -> (P3, P3) {
    let ganz: f32 = weg.windows(2).map(|w| laenge(minus(w[1], w[0]))).sum();
    let mut rest = ganz * t.clamp(0.0, 1.0);
    for w in weg.windows(2) {
        let d = minus(w[1], w[0]);
        let l = laenge(d).max(1e-4);
        if rest <= l {
            return (std::array::from_fn(|i| w[0][i] + d[i] * rest / l), d.map(|v| v / l));
        }
        rest -= l;
    }
    let n = weg.len();
    let d = if n > 1 { minus(weg[n - 1], weg[n - 2]) } else { [0.0, 0.0, -1.0] };
    (weg[n - 1], d.map(|v| v / laenge(d).max(1e-4)))
}

/// Von 0 nach 1, weich an beiden Enden.
pub fn weich(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Von 0 nach 1 mit leichtem Überschwingen, für Blöcke, die an ihren Platz springen.
pub fn feder(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * t * t * t + 1.4 * t * t
}

#[derive(Clone, Copy, Debug)]
pub struct Kamera {
    pub ort: P3,
    /// Grad; positiv schaut nach rechts beziehungsweise nach unten.
    pub yaw: f32,
    pub pitch: f32,
    pub brennweite: f32,
    pub mitte: [f32; 2],
}

impl Kamera {
    /// In Kamerakoordinaten: rechts, oben, Tiefe.
    pub fn lokal(&self, p: P3) -> P3 {
        let [x, y, z] = minus(p, self.ort);
        let (s, c) = self.yaw.to_radians().sin_cos();
        let (x, z) = (x * c - z * s, x * s + z * c);
        let (s, c) = self.pitch.to_radians().sin_cos();
        [x, y * c + z * s, z * c - y * s]
    }
    /// Bildpunkt und Größe eines Blocks dort in GUI-Pixeln; nichts, wenn es hinter der Kamera liegt.
    pub fn bild(&self, p: P3) -> Option<([f32; 2], f32)> {
        let [x, y, z] = self.lokal(p);
        (z > 0.25).then(|| {
            let s = self.brennweite / z;
            ([self.mitte[0] + x * s, self.mitte[1] - y * s], s)
        })
    }
    /// Wo der Blickstrahl durch einen Bildpunkt den Boden trifft.
    pub fn boden(&self, [mx, my]: [f32; 2]) -> Option<P3> {
        let (x, y, z) = ((mx - self.mitte[0]) / self.brennweite, (self.mitte[1] - my) / self.brennweite, 1.0);
        let (s, c) = self.pitch.to_radians().sin_cos();
        let (y, z) = (y * c - z * s, y * s + z * c);
        let (s, c) = self.yaw.to_radians().sin_cos();
        let (x, z) = (x * c + z * s, z * c - x * s);
        let t = -self.ort[1] / y;
        (y < -0.02 && t < 30.0).then(|| [self.ort[0] + x * t, 0.0, self.ort[2] + z * t])
    }
    pub fn misch(self, b: Kamera, t: f32) -> Kamera {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Kamera {
            ort: std::array::from_fn(|i| m(self.ort[i], b.ort[i])),
            yaw: m(self.yaw, b.yaw),
            pitch: m(self.pitch, b.pitch),
            brennweite: m(self.brennweite, b.brennweite),
            mitte: std::array::from_fn(|i| m(self.mitte[i], b.mitte[i])),
        }
    }
}

/// Die ruhige Kamera; sie atmet leicht und folgt der Maus (`maus` von -1 bis 1).
pub fn ruhe([w, h]: [f32; 2], zeit: f32, maus: [f32; 2]) -> Kamera {
    // Auf schmalen Fenstern rückt sie zurück, damit Feuer und Figur im Bild bleiben.
    let zurueck = (1.5 - w / h).max(0.0) * 6.0;
    // Sie schwenkt um das Feuer herum, dadurch verschiebt sich Nahes gegen Fernes.
    let seite = maus[0] * 1.7 + (zeit * 0.21).sin() * 0.45;
    Kamera {
        ort: [0.3 + seite, 2.8 - maus[1] * 0.7 + (zeit * 0.31).sin() * 0.06, -7.3 - zurueck],
        yaw: -(seite / 8.6).atan().to_degrees(),
        pitch: 7.0 - maus[1] * 3.4,
        brennweite: h * 1.32,
        mitte: [if w / h > 1.5 { w * 0.52 } else { w * 0.5 }, h * 0.5],
    }
}

/// Eine Textur mit Ersatzfarbe, falls ein Ressourcenpaket sie nicht hat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stoff {
    pub name: &'static str,
    /// Farbe, mit der die Textur multipliziert wird, 0 bis 1.
    pub ton: P3,
    /// Hat Löcher: dann kein weicher Schatten darüber.
    pub loechrig: bool,
}
const fn stoff(name: &'static str) -> Stoff {
    Stoff { name, ton: [1.0; 3], loechrig: false }
}
const SCHNEE: Stoff = stoff("minecraft:block/snow");
const ERDE: Stoff = stoff("minecraft:block/grass_block_snow");
const EIS: Stoff = stoff("minecraft:block/packed_ice");
const STAMM: Stoff = stoff("minecraft:block/spruce_log");
const NADELN: Stoff = Stoff { name: "minecraft:block/spruce_leaves", ton: [0.62, 0.92, 0.66], loechrig: true };

pub struct Flaeche {
    pub ecken: [P3; 4],
    pub uv: [[f32; 2]; 4],
    pub normale: P3,
    pub mitte: P3,
    pub stoff: Stoff,
    /// Wann sie beim Aufbau erscheint, und woher (Blöcke über oder unter dem Platz).
    pub start: f32,
    pub fall: f32,
}

pub fn hoehe(x: i32, z: i32) -> i32 {
    let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
    // Um das Lager ist es flach, nach außen und hinten steigt der Schnee an.
    let rand = ((fx.abs() - 8.0) * 0.32).max((fz - 13.0) * 0.38).max(0.0);
    let welle = (fx * 0.55).sin() * 0.6 + (fz * 0.45 + fx * 0.2).cos() * 0.6;
    if rand <= 0.0 { 0 } else { (rand + welle * rand.min(1.0)).round().clamp(0.0, 5.0) as i32 }
}

pub fn see(x: i32, z: i32) -> bool {
    let (dx, dz) = ((x as f32 + 1.0) / 5.4, (z as f32 - 8.0) / 3.1);
    dx * dx + dz * dz + (x as f32 * 1.7 + z as f32).sin() * 0.08 < 1.0
}

struct Bau {
    f: Vec<Flaeche>,
    fest: HashSet<[i32; 3]>,
}

impl Bau {
    fn flaeche(&mut self, ecken: [P3; 4], uv: [[f32; 2]; 4], normale: P3, stoff: Stoff, start: f32, fall: f32) {
        let mitte = std::array::from_fn(|i| ecken.iter().map(|e| e[i]).sum::<f32>() / 4.0);
        self.f.push(Flaeche { ecken, uv, normale, mitte, stoff, start, fall });
    }

    /// Ein Quader, in Stücke von höchstens einem Block geteilt. `stoffe`: oben, Seiten.
    fn quader(&mut self, a: P3, b: P3, stoffe: [Stoff; 2], start: f32, fall: f32) {
        let schritte = |i: usize| {
            let mut v = vec![a[i]];
            let mut n = a[i].floor() + 1.0;
            while n < b[i] - 1e-3 {
                v.push(n);
                n += 1.0;
            }
            v.push(b[i]);
            v
        };
        let (xs, ys, zs) = (schritte(0), schritte(1), schritte(2));
        let br = |lo: f32, hi: f32| {
            let g = lo.floor();
            [(lo - g).clamp(0.0, 1.0), (hi - g).clamp(0.0, 1.0)]
        };
        let frei = |s: &Self, p: P3| !s.fest.contains(&p.map(|v| v.floor() as i32));
        for x in xs.windows(2) {
            for z in zs.windows(2) {
                let ([u0, u1], [w0, w1]) = (br(x[0], x[1]), br(z[0], z[1]));
                if frei(self, [(x[0] + x[1]) / 2.0, b[1] + 0.1, (z[0] + z[1]) / 2.0]) {
                    self.flaeche(
                        [[x[0], b[1], z[1]], [x[1], b[1], z[1]], [x[1], b[1], z[0]], [x[0], b[1], z[0]]],
                        [[u0, 1.0 - w1], [u1, 1.0 - w1], [u1, 1.0 - w0], [u0, 1.0 - w0]],
                        [0.0, 1.0, 0.0], stoffe[0], start, fall,
                    );
                }
                if a[1] > 0.0 && frei(self, [(x[0] + x[1]) / 2.0, a[1] - 0.1, (z[0] + z[1]) / 2.0]) {
                    self.flaeche(
                        [[x[0], a[1], z[0]], [x[1], a[1], z[0]], [x[1], a[1], z[1]], [x[0], a[1], z[1]]],
                        [[u0, w0], [u1, w0], [u1, w1], [u0, w1]],
                        [0.0, -1.0, 0.0], stoffe[1], start, fall,
                    );
                }
            }
        }
        for y in ys.windows(2) {
            let [v0, v1] = br(y[0], y[1]);
            let (oben, unten) = (1.0 - v1, 1.0 - v0);
            for x in xs.windows(2) {
                let [u0, u1] = br(x[0], x[1]);
                if frei(self, [(x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0, a[2] - 0.01]) {
                    self.flaeche(
                        [[x[0], y[1], a[2]], [x[1], y[1], a[2]], [x[1], y[0], a[2]], [x[0], y[0], a[2]]],
                        [[u0, oben], [u1, oben], [u1, unten], [u0, unten]],
                        [0.0, 0.0, -1.0], stoffe[1], start, fall,
                    );
                }
            }
            for z in zs.windows(2) {
                let [u0, u1] = br(z[0], z[1]);
                for (x, n) in [(a[0], -1.0), (b[0], 1.0)] {
                    if frei(self, [x + n * 0.01, (y[0] + y[1]) / 2.0, (z[0] + z[1]) / 2.0]) {
                        self.flaeche(
                            [[x, y[1], z[0]], [x, y[1], z[1]], [x, y[0], z[1]], [x, y[0], z[0]]],
                            [[u0, oben], [u1, oben], [u1, unten], [u0, unten]],
                            [n, 0.0, 0.0], stoffe[1], start, fall,
                        );
                    }
                }
            }
        }
    }
}

/// Wo Bäume stehen: x, z und wie hoch.
fn baeume() -> Vec<(i32, i32, i32)> {
    let mut b = vec![(-9, 5, 9), (-12, 1, 10), (13, 9, 11), (13, 2, 9), (-11, 11, 11)];
    for x in (-34..=34).step_by(4) {
        for z in [11, 15, 19, 22] {
            let (x, z) = (x + (zufall2(x, z) * 3.0) as i32, z + (zufall2(z, x) * 3.0) as i32);
            let sichtbar = (x.abs() as f32) < 1.15 * (z as f32 + 8.0) + 2.0;
            let platz = b.iter().all(|t| (t.0 - x).abs() + (t.1 - z).abs() > 3);
            if sichtbar && platz && !see(x, z) && !(x.abs() < 9 && z < 17) {
                b.push((x, z, (if x.abs() < 15 { 5 } else { 7 }) + (zufall2(x * 3, z * 5) * 2.9) as i32));
            }
        }
    }
    b
}

/// Baut alles auf. Dauert einen Moment und passiert nur einmal.
pub fn baue() -> Vec<Flaeche> {
    let mut b = Bau { f: Vec::new(), fest: HashSet::new() };
    let spaet = |x: f32, z: f32| laenge([x - FEUER[0], 0.0, z - FEUER[2]]) * 0.044;

    // Erst die festen Blöcke sammeln, damit verdeckte Flächen wegbleiben.
    let mut boden = HashMap::new();
    for z in -6..=24 {
        let breite = (1.15 * (z as f32 + 8.0) + 3.0) as i32;
        for x in -breite..=breite {
            let h = hoehe(x, z);
            boden.insert((x, z), h);
            for y in -1..h {
                b.fest.insert([x, y, z]);
            }
        }
    }
    let mut nadeln = HashMap::new();
    let mut staemme = Vec::new();
    for (x, z, h) in baeume() {
        let fuss = hoehe(x, z);
        staemme.push((x, z, fuss));
        for i in 0..h {
            // Von oben: Spitze, dann abwechselnd schmal und breit.
            let r2 = match i { 0 => 0, 1 | 2 => 1, 3 => 5, 4 => 2, 5 => 8, 6 => 4, 7 => 10, 8 => 5, _ => 13 };
            if i == h - 1 {
                continue;
            }
            for dx in -3..=3i32 {
                for dz in -3..=3i32 {
                    if dx * dx + dz * dz <= r2 {
                        nadeln.insert([x + dx, fuss + h - i, z + dz], ());
                    }
                }
            }
        }
    }
    for p in nadeln.keys() {
        b.fest.insert(*p);
    }

    for (&(x, z), &h) in &boden {
        let (fx, fy, fz) = (x as f32, h as f32, z as f32);
        let start = spaet(fx, fz) + zufall2(x, z) * 0.18;
        if h == 0 && see(x, z) {
            let hell = Stoff { ton: [0.85, 0.95, 1.1], ..EIS };
            b.quader([fx, -1.0, fz], [fx + 1.0, -0.08, fz + 1.0], [hell, hell], start, -4.0);
        } else {
            b.quader([fx, fy - 1.0, fz], [fx + 1.0, fy, fz + 1.0], [SCHNEE, ERDE], start, -4.0);
        }
    }
    for (x, z, fuss) in staemme {
        let (fx, fz) = (x as f32, z as f32);
        b.quader([fx, fuss as f32, fz], [fx + 1.0, (fuss + 2) as f32, fz + 1.0], [STAMM, STAMM], spaet(fx, fz) + 0.35, -3.0);
    }
    for &[x, y, z] in nadeln.keys() {
        let [fx, fy, fz] = [x as f32, y as f32, z as f32];
        let start = spaet(fx, fz) + 0.4 + fy * 0.05 + zufall2(x + y, z) * 0.1;
        b.quader([fx, fy, fz], [fx + 1.0, fy + 1.0, fz + 1.0], [SCHNEE, NADELN], start, 5.0);
    }

    // Zelt: zwei schräge Stoffbahnen aus Stufen, vorne offen, hinten zu.
    let [zx, _, zz] = [ZELT[0], 0.0, 3.4];
    for k in 0..12 {
        let y = k as f32 * 0.25;
        let r = 2.4 - k as f32 * 0.2;
        // Unten und oben ein heller Streifen, sonst rot.
        let farbe = stoff(if matches!(k, 1 | 2 | 8) { "minecraft:block/white_wool" } else { "minecraft:block/red_wool" });
        let start = 0.8 + k as f32 * 0.05;
        for (a, e) in [(-r, -r + 0.3), (r - 0.3, r)] {
            b.quader([zx + a, y, zz], [zx + e, y + 0.25, zz + 3.0], [farbe; 2], start, 6.0);
        }
        b.quader([zx - r + 0.3, y, zz + 2.7], [zx + r - 0.3, y + 0.25, zz + 3.0], [stoff("minecraft:block/brown_wool"); 2], start, 6.0);
    }
    b.quader([zx - 0.24, 3.0, zz - 0.15], [zx + 0.24, 3.2, zz + 3.1], [stoff("minecraft:block/spruce_planks"); 2], 1.5, 6.0);
    b.quader([zx - 1.2, 0.0, zz + 0.5], [zx + 1.2, 0.18, zz + 2.6], [stoff("minecraft:block/orange_wool"); 2], 1.45, 3.0);
    b.quader([zx - 0.16, 0.18, zz + 0.7], [zx + 0.16, 0.6, zz + 1.02], [stoff("minecraft:block/glowstone"); 2], 1.55, 3.0);

    // Fass mit den Raketen und ein paar Holzscheite daneben.
    let [bx, _, bz] = FASS;
    b.quader([bx - 0.45, 0.0, bz - 0.45], [bx + 0.45, 0.95, bz + 0.45], [stoff("minecraft:block/barrel_top"), stoff("minecraft:block/barrel_side")], 1.3, 6.0);
    b.quader([bx - 0.1, 0.95, bz - 0.1], [bx + 0.02, 1.35, bz + 0.02], [stoff("minecraft:block/red_wool"); 2], 1.5, 6.0);
    b.quader([bx + 0.12, 0.95, bz + 0.05], [bx + 0.24, 1.28, bz + 0.17], [stoff("minecraft:block/yellow_wool"); 2], 1.55, 6.0);

    // Schlitten mit Kisten, links.
    let holz = stoff("minecraft:block/spruce_planks");
    for z in [1.4, 2.3] {
        b.quader([-5.6, 0.0, z], [-3.4, 0.14, z + 0.14], [holz; 2], 1.2, 5.0);
    }
    b.quader([-5.5, 0.26, 1.35], [-3.5, 0.4, 2.5], [holz; 2], 1.3, 5.0);
    for (x, g, n) in [(-5.35, 0.8, "minecraft:block/light_blue_wool"), (-4.4, 0.62, "minecraft:block/barrel_side")] {
        b.quader([x, 0.4, 1.55], [x + g, 0.4 + g, 1.55 + g], [stoff(n); 2], 1.45, 5.0);
    }

    // Eisloch mit Angelrute.
    let [ex, _, ez] = EISLOCH;
    b.quader([ex - 0.55, -0.1, ez - 0.45], [ex + 0.55, -0.05, ez + 0.45], [Stoff { ton: [0.25, 0.4, 0.75], ..stoff("minecraft:block/blue_ice") }; 2], 1.2, -1.0);
    for (dx, dz, bb, t) in [(-0.8, -0.7, 1.6, 0.22), (-0.8, 0.45, 1.6, 0.22), (-0.8, -0.5, 0.25, 0.95), (0.55, -0.5, 0.25, 0.95)] {
        b.quader([ex + dx, -0.08, ez + dz], [ex + dx + bb, 0.1, ez + dz + t], [SCHNEE; 2], 1.3, 3.0);
    }

    // Schneehaufen, Steine und trockene Büsche: ohne sie wirkt der Boden wie ein Tuch.
    let frei = |x: f32, z: f32, r: f32| {
        [FEUER, SPIELER, GOLEM, BAER, FASS, EISLOCH, [ZELT[0], 0.0, ZELT[2]], [-4.5, 0.0, 1.9], [-1.9, 0.0, 1.8]]
            .iter()
            .zip([2.3, 1.2, 0.9, 1.0, 1.0, 1.5, 3.4, 1.8, 1.1])
            .chain(KANINCHEN.iter().zip([0.6; 4]))
            .chain(BAERWEG.iter().zip([0.9; 4]))
            .chain(INS_ZELT.iter().zip([0.8; 4]))
            .all(|(p, weit)| laenge([p[0] - x, 0.0, p[2] - z]) > weit + r)
    };
    for i in 0..150u32 {
        let r = |n: u32| zufall(i * 7 + n + 700);
        let z = -5.0 + r(0) * 19.0;
        let x = (r(1) * 2.0 - 1.0) * (1.05 * (z + 8.0) + 1.0);
        let (ix, iz) = (x.floor() as i32, z.floor() as i32);
        if see(ix, iz) || see(ix, iz + 1) || !frei(x, z, 0.4) {
            continue;
        }
        let y = hoehe(ix, iz) as f32;
        let start = 0.9 + r(2) * 0.8;
        match i % 5 {
            0 | 1 => {
                let (bx, bz, bh) = (0.35 + r(3) * 0.6, 0.3 + r(4) * 0.45, 0.07 + r(5) * 0.14);
                b.quader([x - bx, y, z - bz], [x + bx, y + bh, z + bz], [SCHNEE; 2], start, -0.6);
                b.quader([x - bx * 0.55, y + bh, z - bz * 0.5], [x + bx * 0.6, y + bh * 1.8, z + bz * 0.6], [SCHNEE; 2], start, -0.6);
            }
            2 => {
                let g = 0.14 + r(3) * 0.2;
                let stein = stoff(if r(4) < 0.5 { "minecraft:block/cobblestone" } else { "minecraft:block/mossy_cobblestone" });
                b.quader([x - g, y, z - g * 0.8], [x + g, y + g * 1.1, z + g * 0.8], [stein; 2], start, 4.0);
            }
            _ => {
                let busch = Stoff { loechrig: true, ..stoff(if r(3) < 0.6 { "minecraft:block/dead_bush" } else { "minecraft:block/spruce_sapling" }) };
                let g = 0.32 + r(4) * 0.14;
                for (a, e) in [([-g, -g], [g, g]), ([-g, g], [g, -g])] {
                    let p = |q: [f32; 2], h: f32| [x + q[0], y + h, z + q[1]];
                    b.flaeche(
                        [p(a, g * 2.0), p(e, g * 2.0), p(e, 0.0), p(a, 0.0)],
                        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        [0.0, 0.0, -1.0], busch, start, 2.0,
                    );
                }
            }
        }
    }
    b.f
}

/// Himmel, Kamera und Knöpfe für eine Fenstergröße.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub logo: [f32; 4],
    /// Einzelspieler, Mehrspieler, Mods, Optionen, Beenden: `[x, y, breite, höhe]`.
    pub knoepfe: [[f32; 4]; 5],
}

pub fn layout(w: f32, h: f32) -> Layout {
    let breit = w / h > 1.5 && w >= 380.0;
    let bw = if breit { (w * 0.25).clamp(120.0, 176.0).floor() } else { 160.0f32.min(w - 20.0) };
    let x = if breit { (w * 0.065).floor() } else { ((w - bw) / 2.0).floor() };
    let logo_h = (bw * 44.0 / 256.0).floor();
    let hoehe = logo_h + 14.0 + 3.0 * 24.0 + 20.0;
    let y = ((h - hoehe) / 2.0 - 8.0).max(4.0).floor();
    let k = y + logo_h + 14.0;
    let halb = ((bw - 4.0) / 2.0).floor();
    Layout {
        logo: [x, y, bw, logo_h],
        knoepfe: [
            [x, k, bw, 20.0],
            [x, k + 24.0, bw, 20.0],
            [x, k + 48.0, bw, 20.0],
            [x, k + 72.0, halb, 20.0],
            [x + bw - halb, k + 72.0, halb, 20.0],
        ],
    }
}

pub fn drin([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_szene_ist_vollstaendig_und_klein_genug() {
        let f = baue();
        assert!((1500..16000).contains(&f.len()), "{}", f.len());
        for a in &f {
            assert!(a.uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)), "{} {:?}", a.stoff.name, a.uv);
            assert!(a.ecken.iter().flatten().all(|v| v.is_finite()) && a.start < 3.0);
        }
        for p in KANINCHEN.into_iter().chain([SPIELER, GOLEM, BAER]) {
            assert_eq!(hoehe(p[0].floor() as i32, p[2].floor() as i32), 0);
        }
        assert!(see(EISLOCH[0].floor() as i32, EISLOCH[2].floor() as i32));
    }

    #[test]
    fn boden_und_bild_gehoeren_zusammen() {
        let k = ruhe([860.0, 342.0], 3.0, [0.4, -0.3]);
        for p in [[1.0, 0.0, 2.0], [-3.0, 0.0, 6.0], SPIELER] {
            let b = k.boden(k.bild(p).unwrap().0).unwrap();
            assert!(laenge(minus(b, p)) < 0.01, "{p:?} {b:?}");
        }
    }

    #[test]
    fn alles_wichtige_ist_im_bild_und_neben_den_knoepfen() {
        for (w, h) in [(860.0, 342.0), (640.0, 360.0), (427.0, 240.0)] {
            let l = layout(w, h);
            for m in [[-1.0, -1.0], [1.0, 1.0], [0.0, 0.0]] {
                let k = ruhe([w, h], 0.0, m);
                for p in [FEUER, SPIELER, BAER, FASS] {
                    let [x, y] = k.bild(p).unwrap().0;
                    assert!(x > l.knoepfe[0][0] + l.knoepfe[0][2] && x < w && y > 0.0 && y < h, "{p:?} {w}x{h}: {x} {y}");
                }
            }
        }
        for (w, h) in [(320.0, 240.0), (427.0, 240.0), (860.0, 342.0), (240.0, 400.0)] {
            for r in layout(w, h).knoepfe {
                assert!(r[0] >= 0.0 && r[0] + r[2] <= w && r[1] >= 0.0 && r[1] + r[3] <= h - 8.0, "{w}x{h} {r:?}");
            }
        }
    }
}
