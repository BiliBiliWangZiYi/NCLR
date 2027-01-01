//! Noise for painters, rocks, scripts and fills. Everything gives 0 to 1.
pub mod formula;
pub mod own;
use crate::editor::form::Hint;
use crate::editor::{form, theme};
use crate::tuning::terrain as t;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Simplex,
    Worley,
    VoronoiEdges,
    Metaball,
    White,
    Splatter,
    Ridges,
    Swirls,
    Marble,
    Patches,
    Rings,
    Stripes,
    Checker,
    Bricks,
    Own,
}
impl Kind {
    /// In the order presets number them.
    pub const ALL: [Kind; 15] = [Kind::Simplex, Kind::Worley, Kind::VoronoiEdges, Kind::Metaball, Kind::White, Kind::Splatter, Kind::Ridges, Kind::Swirls, Kind::Marble, Kind::Patches, Kind::Rings, Kind::Stripes, Kind::Checker, Kind::Bricks, Kind::Own];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Simplex => "Simplex",
            Kind::Worley => "Worley",
            Kind::VoronoiEdges => "Voronoi edges",
            Kind::Metaball => "Metaball",
            Kind::White => "White",
            Kind::Splatter => "Splatter",
            Kind::Ridges => "Ridges",
            Kind::Swirls => "Swirls",
            Kind::Marble => "Marble",
            Kind::Patches => "Patches",
            Kind::Rings => "Rings",
            Kind::Stripes => "Stripes",
            Kind::Checker => "Checkerboard",
            Kind::Bricks => "Bricks",
            Kind::Own => "Your own",
        }
    }
    pub fn what(self) -> &'static str {
        match self {
            Kind::Simplex => "Soft patches that run into each other, like clouds.",
            Kind::Worley => "Cells that get lighter towards their borders, like pebbles.",
            Kind::VoronoiEdges => "Cells with thin borders, like cracked mud or paving.",
            Kind::Metaball => "Round drops that flow together.",
            Kind::White => "Every block by pure chance.",
            Kind::Splatter => "Ragged spots, like paint that was thrown.",
            Kind::Ridges => "Thin winding lines, like veins, roots or dry riverbeds.",
            Kind::Swirls => "Patches that are stirred and drawn out, like smoke.",
            Kind::Marble => "Long bent bands, like polished stone.",
            Kind::Patches => "Pieces of one block each with clean borders, like a quilt.",
            Kind::Rings => "Uneven rings round a middle, like sawn wood.",
            Kind::Stripes => "Straight bands, one block after the other.",
            Kind::Checker => "Two blocks in turns, like a chess board.",
            Kind::Bricks => "Rows of bricks, each of one block, with the first block of the mix as mortar.",
            Kind::Own => "A pattern you draw, take from a picture or write as a formula.",
        }
    }
    /// Made of points in cells: these have a jitter.
    pub fn cellular(self) -> bool {
        matches!(self, Kind::Worley | Kind::VoronoiEdges | Kind::Metaball | Kind::Splatter | Kind::Patches)
    }
    /// Laid out on a floor or a wall like a plan.
    pub fn planned(self) -> bool {
        matches!(self, Kind::Stripes | Kind::Checker | Kind::Bricks | Kind::Own)
    }
}
/// What a noise can be set to.
#[derive(Clone, PartialEq, Debug)]
pub struct Noise {
    pub kind: Kind,
    pub seed: u64,
    /// Blocks per feature, by axis.
    pub scale: [f32; 3],
    pub octaves: u32,
    /// How much finer and how much weaker each further octave is.
    pub lacunarity: f32,
    pub gain: f32,
    /// 0 puts the points of cellular noise on a grid.
    pub jitter: f32,
    /// Worley: how much the nearest, 2nd and 3rd distance count.
    pub weights: [f32; 3],
    /// Metaball: how far a ball reaches, in cells.
    pub range: f32,
    /// Planned ones: on walls, their rows lie above each other.
    pub upright: bool,
    pub own: own::Own,
}
impl Default for Noise {
    fn default() -> Self {
        Self { kind: Kind::Simplex, seed: 0, scale: [12.0; 3], octaves: 1, lacunarity: 2.0, gain: 0.5, jitter: 1.0, weights: [-1.0, 1.0, 0.0], range: 1.0, upright: false, own: own::Own::default() }
    }
}
impl Noise {
    /// 0 to 1.
    pub fn at(&self, p: [f32; 3]) -> f32 {
        self.at64(p.map(f64::from))
    }
    /// The same, exact far from the world's middle too.
    pub fn at64(&self, p: [f64; 3]) -> f32 {
        if self.kind == Kind::White {
            return unit(mix(self.seed, p.map(|v| v.floor() as i64)));
        }
        if self.kind.planned() {
            return self.plan(p);
        }
        let mut p: [f64; 3] = std::array::from_fn(|i| p[i] / f64::from(self.scale[i]).max(1e-3));
        let (mut sum, mut all, mut part) = (0.0, 0.0, 1.0);
        for n in 0..self.octaves.clamp(1, 32) {
            sum += self.one(p, self.seed.wrapping_add(u64::from(n) * 0x9E37_79B9)) * part;
            all += part;
            part *= self.gain.max(0.0);
            p = p.map(|v| v * f64::from(self.lacunarity));
        }
        let v = sum / all;
        if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 }
    }
    /// Kinds with rows and columns.
    fn plan(&self, p: [f64; 3]) -> f32 {
        let size = self.scale.map(|v| f64::from(v).max(1e-3));
        // Across and along. A wall is read the same whichever way it runs.
        let [u, v] = if self.upright { [(p[0] + p[2]) / size[0], -p[1] / size[1]] } else { [p[0] / size[0], p[2] / size[2]] };
        match self.kind {
            Kind::Stripes => (if self.upright { v } else { u }).rem_euclid(1.0) as f32,
            Kind::Checker => if (u.floor() + v.floor()).rem_euclid(2.0) < 0.5 { 0.25 } else { 0.75 },
            Kind::Bricks => {
                // Twice as wide as high, each row half a brick further.
                let row = (v * 2.0).floor();
                let along = u + row.rem_euclid(2.0) * 0.5;
                let (wide, high) = (size[0], size[if self.upright { 1 } else { 2 }] / 2.0);
                if wide >= 3.0 && along.rem_euclid(1.0) * wide < 1.0 - 1e-6 || high >= 2.0 && (v * 2.0).rem_euclid(1.0) * high < 1.0 - 1e-6 {
                    return 0.0;
                }
                0.02 + 0.98 * unit(mix(self.seed, [along.floor() as i64, row as i64, 0]))
            }
            _ => self.own.at([u, v], std::array::from_fn(|i| p[i] / size[i]), self.seed),
        }
    }
    /// Whether height counts although the pattern is asked to be the same all the way down.
    pub fn stands(&self) -> bool {
        self.upright && self.kind.planned()
    }
    pub fn block(&self, p: crate::world::P) -> f32 {
        self.at64(p.map(f64::from))
    }
    fn one(&self, p: [f64; 3], seed: u64) -> f32 {
        match self.kind {
            Kind::Simplex => simplex(p, seed) * 0.5 + 0.5,
            Kind::Worley => {
                let d = nearest(p, seed, self.jitter).d;
                let w = self.weights;
                // The least and most a weighted sum of three rising distances can be.
                let ends = [0.0, w[2], w[2] + w[1], w[2] + w[1] + w[0]];
                let (low, high) = ends.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
                ((0..3).map(|i| w[i] * d[i]).sum::<f32>() - low) / (high - low).max(1e-6)
            }
            Kind::VoronoiEdges => (edge(p, seed, self.jitter) * t::EDGE_GAIN).min(1.0),
            Kind::Metaball => {
                let reach = f64::from(self.range).clamp(0.05, 2.0);
                let mut sum = 0.0;
                points(p, seed, self.jitter, reach.ceil() as i64, |d, _| {
                    let near = 1.0 - (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) / (reach * reach);
                    if near > 0.0 {
                        sum += (near * near) as f32;
                    }
                });
                sum.min(1.0)
            }
            Kind::Splatter => {
                // Patches of one value each, their borders bent.
                let bend: [f64; 3] = std::array::from_fn(|i| p[i] + f64::from(simplex(p.map(|v| v * 2.0), seed ^ (i as u64 + 1) << 40)) * t::SPLATTER_BEND);
                unit(nearest(bend, seed, self.jitter).id)
            }
            Kind::Ridges => (1.0 - simplex(p, seed).abs()).powi(2),
            Kind::Swirls => {
                let bend: [f64; 3] = std::array::from_fn(|i| p[i] + f64::from(simplex(p.map(|v| v * 0.8), seed ^ (i as u64 + 1) << 40)) * 0.9);
                simplex(bend, seed) * 0.5 + 0.5
            }
            Kind::Marble => {
                let bent = p[0] + p[1] * 0.35 + p[2] * 0.6 + f64::from(simplex(p, seed)) * 0.55;
                ((bent * std::f64::consts::TAU).sin() * 0.5 + 0.5) as f32
            }
            Kind::Patches => unit(nearest(p, seed, self.jitter).id),
            Kind::Rings => {
                let far = p[0].hypot(p[2]) + f64::from(simplex([p[0] * 0.8, p[1] * 0.2, p[2] * 0.8], seed)) * 0.18;
                (0.5 - (far * std::f64::consts::TAU).cos() * 0.5) as f32
            }
            _ => unit(mix(seed, p.map(|v| v.floor() as i64))),
        }
    }
    /// The noise's own values, sorted, from `n` places: its distribution.
    pub fn samples(&self, n: usize, flat: bool) -> Vec<f32> {
        let mut out: Vec<f32> = (0..n as u64)
            .map(|i| {
                let p: [f64; 3] = std::array::from_fn(|a| f64::from(unit(mix(77 + a as u64, [i as i64, 0, 0]))) * 997.0);
                self.at64(std::array::from_fn(|a| if flat && a == 1 { 0.0 } else { (p[a] * f64::from(self.scale[a])).floor() }))
            })
            .collect();
        out.sort_unstable_by(f32::total_cmp);
        out
    }
    pub fn save(&self) -> Value {
        let kind = Kind::ALL.iter().position(|k| *k == self.kind).unwrap_or(0);
        json!({ "type": kind, "seed": self.seed, "scale": self.scale, "octaves": self.octaves, "lacunarity": self.lacunarity, "gain": self.gain, "jitter": self.jitter, "weights": self.weights, "range": self.range, "upright": self.upright, "own": self.own.save() })
    }
    /// What `v` leaves out stays.
    pub fn load(&mut self, v: &Value) {
        let float = |v: &Value, to: &mut f32| {
            if let Some(f) = v.as_f64() {
                *to = f as f32;
            }
        };
        if let Some(k) = v["type"].as_u64().and_then(|n| Kind::ALL.get(n as usize)) {
            self.kind = *k;
        }
        self.seed = v["seed"].as_u64().unwrap_or(self.seed);
        self.octaves = v["octaves"].as_u64().map_or(self.octaves, |n| n.clamp(1, 32) as u32);
        for i in 0..3 {
            float(&v["scale"][i], &mut self.scale[i]);
            float(&v["weights"][i], &mut self.weights[i]);
        }
        float(&v["lacunarity"], &mut self.lacunarity);
        float(&v["gain"], &mut self.gain);
        float(&v["jitter"], &mut self.jitter);
        float(&v["range"], &mut self.range);
        self.upright = v["upright"].as_bool().unwrap_or(self.upright);
        self.own.load(&v["own"]);
    }
    /// The options as widgets; true when one was changed.
    pub fn options(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.clone();
        self.types(ui);
        self.special(ui);
        if self.kind != Kind::White {
            scale(ui, &mut self.scale, "Patch size", t::SCALE_MAX);
            self.detail(ui);
        }
        seed_field(ui, &mut self.seed);
        before != *self
    }
    /// The types, each as it looks from above.
    pub fn types(&mut self, ui: &mut egui::Ui) {
        let all = Kind::ALL.map(|k| (k, k.name(), k.what()));
        let before = self.kind;
        form::listed(ui, "Pattern", &mut self.kind, &all, (3, 66.0, true), look);
        // A drawing is one block to a square at first; other patterns would be single blocks then.
        let (one, usual) = ([1.0; 3], Self::default().scale);
        if (self.kind == Kind::Own) != (before == Kind::Own) {
            let (from, to) = if self.kind == Kind::Own { (usual, one) } else { (one, usual) };
            if self.scale == from {
                self.scale = to;
            }
        }
    }
    /// What only some types have: how it lies, and the drawing or formula.
    pub fn special(&mut self, ui: &mut egui::Ui) {
        if self.kind == Kind::Own {
            self.own.options(ui);
        }
        if self.kind.planned() {
            form::pick(ui, "Lies", &mut self.upright, &[(false, "On floors"), (true, "On walls")]);
        }
    }
    /// [`Noise::options`] for a window that shows the types and the size of the patches by itself.
    pub fn pattern(&mut self, ui: &mut egui::Ui) {
        let apart = !(self.scale[0] == self.scale[1] && self.scale[0] == self.scale[2]);
        if self.kind != Kind::White {
            self.detail(ui);
        }
        seed_field(ui, &mut self.seed);
        if self.kind != Kind::White {
            let mut split = apart;
            if form::check(ui, &mut split, "Stretch").hint("Gives the patches a size of their own along each axis, for layers and streaks.").changed() {
                self.scale = if split { [self.scale[0], self.scale[0] * 0.5, self.scale[0]] } else { [self.scale[0]; 3] };
            }
            if split {
                form::numbers(ui, "Patch size", &mut self.scale, 0.5..=1000.0, 0.5);
            }
        }
    }
    fn detail(&mut self, ui: &mut egui::Ui) {
        if self.kind.planned() {
            return;
        }
        form::Number::new(&mut self.octaves, 1..=8, "Detail").most(32.0).show(ui).hint("How many layers of ever finer noise lie on each other. More gives rougher edges.");
        if self.octaves > 1 {
            form::slider(ui, &mut self.lacunarity, 1.0..=4.0, "Detail size").hint("How much finer each further layer is than the one before.");
            form::slider(ui, &mut self.gain, 0.0..=1.0, "Detail strength").hint("How much each finer layer counts next to the one before.");
        }
        if self.kind.cellular() {
            form::slider(ui, &mut self.jitter, 0.0..=1.0, "Irregular").hint("How far the cells stray from an even grid. At 0 they stand in rows.");
        }
        if self.kind == Kind::Worley {
            for (i, w) in self.weights.iter_mut().enumerate() {
                form::slider(ui, w, -1.0..=1.0, &format!("Distance {}", i + 1)).hint("How much the distance to this nearest point counts.");
            }
        }
        if self.kind == Kind::Metaball {
            form::Number::new(&mut self.range, 0.1..=2.0, "Drop size").hold().show(ui).hint("How large the drops are that flow together.");
        }
    }
}
/// Paints a type as it looks from above, light where it is high. The pictures are made once.
fn look(p: &egui::Painter, rect: egui::Rect, kind: Kind, ink: egui::Color32) {
    const SIZE: [usize; 2] = [96, 60];
    static MADE: std::sync::Mutex<Option<(egui::Context, Vec<egui::TextureHandle>)>> = std::sync::Mutex::new(None);
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if made.as_ref().is_none_or(|m| m.0 != *p.ctx()) {
        let all = Kind::ALL.map(|kind| {
            // Pure chance is seen in larger dots.
            let size = match kind { Kind::Simplex => 26.0, Kind::Ridges | Kind::Swirls | Kind::Marble => 40.0, Kind::Rings => 14.0, Kind::Stripes | Kind::Checker => 12.0, Kind::Own => 3.0, _ => 22.0 };
            let of = Noise { kind, scale: [size; 3], ..Noise::default() };
            let dot = if kind == Kind::White { 4 } else { 1 };
            let v: Vec<f32> = (0..SIZE[0] * SIZE[1]).map(|i| of.at([(i % SIZE[0] / dot) as f32, 0.0, (i / SIZE[0] / dot) as f32])).collect();
            let (low, high) = v.iter().fold((1.0f32, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
            let grey = v.iter().map(|v| (28.0 + 220.0 * (v - low) / (high - low).max(1e-3)) as u8).collect::<Vec<u8>>();
            p.ctx().load_texture(kind.name(), egui::ColorImage::from_gray(SIZE, &grey), egui::TextureOptions::LINEAR)
        });
        *made = Some((p.ctx().clone(), all.into()));
    }
    let Some(t) = made.as_ref().and_then(|m| m.1.get(Kind::ALL.iter().position(|k| *k == kind)?)) else { return };
    // Cut, not squeezed.
    let part = (rect.height() / rect.width() * SIZE[0] as f32 / SIZE[1] as f32).min(1.0);
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, part));
    p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(rect, 3.0, ink).with_texture(t.id(), uv)));
}
/// One slider, or one per axis.
pub fn scale(ui: &mut egui::Ui, v: &mut [f32; 3], name: &str, max: f32) {
    let id = ui.make_persistent_id((name, "anisotropic"));
    let mut apart = ui.data(|d| d.get_temp(id)).unwrap_or(v[0] != v[1] || v[0] != v[2]);
    let slider = |ui: &mut egui::Ui, v, name: &str| form::Number::new(v, 0.5..=max, name).log().decimals(1).show(ui);
    if apart {
        for (v, axis) in v.iter_mut().zip(["X", "Y", "Z"]) {
            slider(ui, v, &format!("{name} {axis}"));
        }
    } else {
        slider(ui, &mut v[0], name);
        *v = [v[0]; 3];
    }
    if form::check(ui, &mut apart, "Scale per axis").changed() {
        ui.data_mut(|d| d.insert_temp(id, apart));
        if !apart {
            *v = [v[0]; 3];
        }
    }
}
/// The seed as text or number, and a button for another one.
pub fn seed_field(ui: &mut egui::Ui, seed: &mut u64) {
    form::row(ui, "Seed", |ui| {
        let id = ui.make_persistent_id("seed text");
        let mut text: String = ui.data(|d| d.get_temp::<(u64, String)>(id)).filter(|k| k.0 == *seed).map_or_else(|| seed.to_string(), |k| k.1);
        ui.spacing_mut().item_spacing.x = 4.0;
        let wide = form::room(ui) - theme::ROW - 4.0;
        let field = form::line(ui, "seed", egui::TextEdit::singleline(&mut text), wide).hint("The same seed always gives the same pattern. A word works too.");
        if field.changed() {
            *seed = seed_of(&text);
            ui.data_mut(|d| d.insert_temp(id, (*seed, text)));
        }
        if form::small(ui, "refresh", "New seed", "Takes another number by chance, for a new pattern of the same kind.").clicked() {
            *seed = random_seed();
        }
    });
}
/// A number is itself, other text its hash.
pub fn seed_of(text: &str) -> u64 {
    let text = text.trim();
    text.parse().unwrap_or_else(|_| text.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)))
}
pub fn random_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() % 1_000_000_000
}

fn mix(seed: u64, c: [i64; 3]) -> u64 {
    let mut h = seed ^ 0x9E37_79B9_7F4A_7C15;
    for v in c {
        h = (h ^ v as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 32;
    }
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ h >> 29
}
fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u32 << 24) as f32
}
/// White noise of a block, 0 to 1.
pub fn white(p: crate::world::P, seed: u64) -> f32 {
    unit(mix(seed, p.map(i64::from)))
}

/// Simplex noise, about -1 to 1.
pub fn simplex(p: [f64; 3], seed: u64) -> f32 {
    let s = (p[0] + p[1] + p[2]) / 3.0;
    let c = p.map(|v| (v + s).floor());
    let t = (c[0] + c[1] + c[2]) / 6.0;
    let d: [f64; 3] = std::array::from_fn(|i| p[i] - c[i] + t);
    let c = c.map(|v| v as i64);
    // The corners go along the axes by the size of the offset, largest first.
    let rank: [u8; 3] = std::array::from_fn(|i| (0..3).filter(|&j| d[j] > d[i] || d[j] == d[i] && j < i).count() as u8);
    let mut sum = 0.0;
    for n in 0..4u8 {
        let step: [i64; 3] = std::array::from_fn(|i| i64::from(rank[i] < n));
        let e: [f64; 3] = std::array::from_fn(|i| d[i] - step[i] as f64 + f64::from(n) / 6.0);
        let near = 0.6 - e[0] * e[0] - e[1] * e[1] - e[2] * e[2];
        if near > 0.0 {
            let h = mix(seed, std::array::from_fn(|i| c[i] + step[i])) & 15;
            let (u, v) = (if h < 8 { e[0] } else { e[1] }, if h < 4 { e[1] } else if h == 12 || h == 14 { e[0] } else { e[2] });
            sum += near * near * near * near * (if h & 1 == 0 { u } else { -u } + if h & 2 == 0 { v } else { -v });
        }
    }
    ((sum * 32.0) as f32).clamp(-1.0, 1.0)
}

/// Every cell point within `reach` cells: its offset from `p`, and its number.
fn points(p: [f64; 3], seed: u64, jitter: f32, reach: i64, mut f: impl FnMut([f64; 3], u64)) {
    let c = p.map(|v| v.floor() as i64);
    let jitter = f64::from(jitter);
    for y in -reach..=reach {
        for z in -reach..=reach {
            for x in -reach..=reach {
                let cell = [c[0].saturating_add(x), c[1].saturating_add(y), c[2].saturating_add(z)];
                let h = mix(seed, cell);
                let at: [f64; 3] = std::array::from_fn(|i| cell[i] as f64 + 0.5 + ((h >> (i * 21) & 0x1F_FFFF) as f64 / 0x1F_FFFF as f64 - 0.5) * jitter - p[i]);
                f(at, h);
            }
        }
    }
}
pub struct Nearest {
    /// The distances to the three nearest points, in cells.
    pub d: [f32; 3],
    /// Where the nearest one is from here, and its number.
    pub to: [f64; 3],
    pub id: u64,
}
pub fn nearest(p: [f64; 3], seed: u64, jitter: f32) -> Nearest {
    let mut best = [f64::MAX; 3];
    let (mut to, mut id) = ([0.0; 3], 0);
    points(p, seed, jitter, 1, |d, h| {
        let far = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        if far < best[0] {
            best = [far, best[0], best[1]];
            (to, id) = (d, h);
        } else if far < best[1] {
            best = [best[0], far, best[1]];
        } else if far < best[2] {
            best[2] = far;
        }
    });
    Nearest { d: best.map(|v| v.sqrt() as f32), to, id }
}
/// The distance to the next border between two cells, in cells.
pub fn edge(p: [f64; 3], seed: u64, jitter: f32) -> f32 {
    let near = nearest(p, seed, jitter);
    let mut least = f64::MAX;
    points(p, seed, jitter, 2, |d, h| {
        let across: [f64; 3] = std::array::from_fn(|i| d[i] - near.to[i]);
        let long = across.iter().map(|v| v * v).sum::<f64>().sqrt();
        if h != near.id && long > 1e-9 {
            let middle = (0..3).map(|i| (d[i] + near.to[i]) * 0.5 * across[i]).sum::<f64>() / long;
            least = least.min(middle);
        }
    });
    least as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A share asked for is the share of a wide area, whatever the noise.
    /// Not of stripes: one of twelve blocks can only be divided into twelfths.
    #[test]
    fn samples_know_the_spread() {
        for (kind, seed) in Kind::ALL.into_iter().filter(|k| !matches!(k, Kind::Stripes | Kind::Checker | Kind::Own)).zip([5183916839149603856, 1, 2, 3, 4, 1978125633, 5, 6, 7, 8, 9, 10]) {
            let n = Noise { kind, seed, ..Default::default() };
            let s = n.samples(t::NOISE_SAMPLES, false);
            for share in [0.2, 0.6, 0.9] {
                let limit = s[(s.len() as f32 * share) as usize];
                let all = 60_000;
                let under = (0..all).filter(|i| n.block(std::array::from_fn(|a| (unit(mix(5 + a as u64, [*i, 1, 0])) * 4000.0) as i32 - 2000)) < limit).count();
                let got = under as f32 / all as f32;
                // Metaballs are fully 1 inside and mortar is 0: such a part cannot be divided.
                assert!((got - share).abs() < if limit > 0.0 && limit < 1.0 { 0.025 } else { 1.0 }, "{kind:?}: {got} instead of {share}");
            }
        }
    }
    #[test]
    fn every_kind_is_spread_smooth_and_repeatable() {
        for kind in Kind::ALL {
            let n = Noise { kind, seed: 5, octaves: 2, ..Default::default() };
            let s = n.samples(4000, false);
            assert!(s[0] >= 0.0 && s[3999] <= 1.0, "{kind:?}");
            assert!(s[3600] - s[400] > 0.15, "{kind:?} {} {}", s[400], s[3600]);
            assert_eq!(n.at([3.0, 4.0, 5.0]), n.at([3.0, 4.0, 5.0]));
            if !matches!(kind, Kind::Stripes | Kind::Checker | Kind::Own) {
                assert_ne!(n.samples(9, false), Noise { seed: 6, ..n.clone() }.samples(9, false));
            }
            if !matches!(kind, Kind::White | Kind::Splatter | Kind::Patches) && !kind.planned() {
                let far = 29_000_000.0;
                let jump = (0..2000).map(|i| (n.at64([far + f64::from(i) * 0.01, 60.0, -far]) - n.at64([far + f64::from(i + 1) * 0.01, 60.0, -far])).abs()).fold(0.0, f32::max);
                assert!(jump < 0.03, "{kind:?} {jump}");
            }
        }
    }
    #[test]
    fn edges_lie_where_two_points_are_equally_near() {
        for i in 0..500 {
            let p = [f64::from(i) * 0.37, f64::from(i) * 0.11, 0.5];
            let d = nearest(p, 1, 1.0).d;
            assert!(edge(p, 1, 1.0) >= (d[1] - d[0]) * 0.5 - 1e-4);
        }
    }
    #[test]
    fn saved_and_loaded() {
        let n = Noise { kind: Kind::Metaball, seed: 12, scale: [1.0, 2.0, 3.0], octaves: 3, ..Default::default() };
        let mut m = Noise::default();
        m.load(&n.save());
        assert_eq!(n, m);
        assert_eq!(seed_of("42"), 42);
        assert_ne!(seed_of("hill"), seed_of("hills"));
    }
}
