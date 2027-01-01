//! Autoshade: light worked out on the selected surface, and shown by darker and lighter blocks.
//! And the colour field, which places blocks by their colour.
use crate::editor::form::Hint;
use crate::editor::form;
use super::blocks::{Work, compute};
use crate::api::{Cx, Operation};
use crate::editor::{presets, thumbnail, widgets};
use crate::masks::Set;
use crate::tools::keep::{self, BlockList, Keep, Keeper, Values, choices};
use crate::tuning::{FIELD_SCALE, SHADE_AMBIENT, SHADE_RAYS, SHADE_REACH, SHADOW_REACH};
use crate::world::edit::{Builder, Edit};
use crate::world::states::is;
use crate::world::P;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

choices! {
    pub enum From {
        Player = "Player position",
        Custom = "Custom positions",
        Angle = "Sun angle",
    }
}
/// A sun one can place: where, and how strong.
type Sun = ([f64; 3], f32);
#[derive(Clone)]
pub struct Autoshade {
    sun: bool,
    from: From,
    suns: Vec<Sun>,
    /// Round and up, in degrees.
    yaw: f32,
    pitch: f32,
    occlusion: f32,
    global: bool,
    bounces: u32,
    dither: f32,
    custom: bool,
    /// Dark to light.
    palette: BlockList,
    /// What the automatic palette may take, all if empty, and what it leaves out.
    only: Names,
    without: Names,
}
/// Blocks and groups, as masks name them.
#[derive(Clone, Default)]
struct Names(Vec<String>);
impl keep::Field for Names {
    fn get(&self) -> serde_json::Value {
        self.0.clone().into()
    }
    fn set(&mut self, v: &serde_json::Value) {
        if let Some(all) = v.as_array() {
            self.0 = all.iter().filter_map(|n| Some(n.as_str()?.to_owned())).collect();
        }
    }
}
impl Default for Autoshade {
    fn default() -> Self {
        Self { sun: true, from: From::Player, suns: Vec::new(), yaw: 135.0, pitch: 45.0, occlusion: 1.0, global: false, bounces: 2, dither: 0.0, custom: true, palette: BlockList::of(&[("minecraft:deepslate", 25.0), ("minecraft:andesite", 25.0), ("minecraft:stone", 25.0), ("minecraft:diorite", 25.0)]), only: Names::default(), without: Names::default() }
    }
}
impl Keep for Autoshade {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("sun", &mut self.sun);
        k.field("from", &mut self.from);
        k.field("yaw", &mut self.yaw);
        k.field("pitch", &mut self.pitch);
        k.field("occlusion", &mut self.occlusion);
        k.field("global", &mut self.global);
        k.field("bounces", &mut self.bounces);
        k.field("dither", &mut self.dither);
        k.field("custom", &mut self.custom);
        k.field("palette", &mut self.palette);
        k.field("only", &mut self.only);
        k.field("without", &mut self.without);
    }
}
impl Operation for Autoshade {
    fn id(&self) -> &'static str {
        "autoshade"
    }
    fn describe(&self) -> &'static str {
        "Swaps blocks for lighter and darker ones as light and shadow would fall on the selection."
    }
    fn name(&self) -> &'static str {
        "Autoshade"
    }
    fn verb(&self) -> &'static str {
        "Shade"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let now = Keeper::save(&mut self.clone());
        if let Some(v) = presets::row(ui, "autoshade", &now) {
            Keeper::load(self, &v);
        }
        form::check(ui, &mut self.sun, "Sun").hint("Off: only ambient occlusion");
        if self.sun {
            self.from.combo(ui, "From");
            match self.from {
                From::Player => _ = form::note(ui, "The light comes from where you are"),
                From::Angle => {
                    widgets::slider(ui, &mut self.yaw, 0.0..=360.0, "Direction");
                    form::Number::new(&mut self.pitch, 0.0..=90.0, "Height").hold().show(ui);
                }
                From::Custom => {
                    let mut gone = None;
                    for (i, (at, strength)) in self.suns.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            at.iter_mut().enumerate().for_each(|(i, v)| _ = form::number_field(ui, ui.scope_id().with(("light", i)), 44.0, "", v, -1e8..=1e8, 0.5));
                            form::Number::new(strength, 0.0..=10.0, "Intensity").bare(ui, ui.scope_id().with("strength"), 74.0).hint("How brightly this light shines on the blocks around it");
                            if ui.button("-").clicked() {
                                gone = Some(i);
                            }
                        });
                    }
                    if let Some(i) = gone {
                        self.suns.remove(i);
                    }
                    if ui.button("Add position").hint("A sun where the camera is").clicked() {
                        self.suns.push((cx.camera.pos, 1.0));
                    }
                }
            }
        }
        widgets::slider(ui, &mut self.occlusion, 0.0..=2.0, "Dark corners");
        form::check(ui, &mut self.global, "Bounced light");
        if self.global {
            widgets::slider(ui, &mut self.bounces, 1..=8, "Bounces");
        }
        form::Number::new(&mut self.dither, 0.0..=1.0, "Mixed edges").hold().show(ui);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Palette");
            crate::editor::form::choice(ui, &mut self.custom, false, "Automatic").hint("Darker and lighter blocks of each block's own colour");
            crate::editor::form::choice(ui, &mut self.custom, true, "Custom");
        });
        if self.custom {
            form::note(ui, "Dark to light");
            self.palette.options(ui, cx, "autoshade palette", Values::Percent);
        } else {
            for (title, names, what) in [("Only these blocks", &mut self.only, "Every whole block, until some are added"), ("Never these blocks", &mut self.without, "None is left out")] {
                form::group(ui, title, true, |ui| {
                    if names.0.is_empty() {
                        form::note(ui, what);
                    }
                    crate::panels::masks::names::show(ui, cx, egui::Id::unique(("autoshade", title)), &mut names.0, false, true);
                });
            }
        }
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let suns: Vec<Light> = match self.from {
            _ if !self.sun => Vec::new(),
            From::Player => vec![Light::At(cx.camera.pos, 1.0)],
            From::Custom => self.suns.iter().map(|s| Light::At(s.0, s.1)).collect(),
            From::Angle => {
                let (y, p) = (f64::from(self.yaw).to_radians(), f64::from(self.pitch).to_radians());
                vec![Light::Far([-y.sin() * p.cos(), p.sin(), y.cos() * p.cos()])]
            }
        };
        if self.sun && suns.is_empty() {
            return crate::editor::say("Add a position for the sun");
        }
        self.palette.find(cx.states);
        let shades = if self.custom {
            None
        } else {
            let set = |n: &Names| Set::new(n.0.clone(), cx.states);
            let (only, without) = match (set(&self.only), set(&self.without)) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(e), _) | (_, Err(e)) => return crate::editor::say(e),
            };
            let picked = |s: u32| !self.only.0.is_empty() && only.has(s);
            let mut all = Colors(colors(cx).0.clone());
            // A block asked for by name counts, also one that falls or does something.
            let more: Vec<u32> = cx.states.blocks.iter().map(|b| b.default).filter(|&s| picked(s) && cx.states.is(s, is::FULL) && all.0.iter().all(|c| c.0 != s)).collect();
            all.0.extend(more.iter().zip(thumbnail::averages(cx, &more)).filter_map(|(s, c)| Some((*s, lab(c?)))));
            let may: Vec<bool> = all.0.iter().map(|c| (self.only.0.is_empty() || picked(c.0)) && !without.has(c.0)).collect();
            if !may.contains(&true) {
                return crate::editor::say("No whole block is left for the palette");
            }
            Some(Shades { all, may })
        };
        let options = self.clone();
        compute(cx, "Autoshade", move |w| shade(w, &options, &suns, shades.as_ref()));
    }
}
enum Light {
    At([f64; 3], f32),
    /// The way to it.
    Far([f64; 3]),
}
/// The first solid block along a ray, stepping from cell to cell.
fn meets(w: &mut Work<'_>, from: [f64; 3], dir: [f64; 3], reach: f64) -> Option<P> {
    let mut at: P = from.map(|v| v.floor() as i32);
    let step = dir.map(|d| if d < 0.0 { -1 } else { 1 });
    let mut next: [f64; 3] = std::array::from_fn(|i| if dir[i] == 0.0 { f64::INFINITY } else { (f64::from(at[i] + (step[i] + 1) / 2) - from[i]) / dir[i] });
    loop {
        let i = (0..3).min_by(|a, b| next[*a].total_cmp(&next[*b])).unwrap_or(0);
        if next[i] > reach {
            return None;
        }
        at[i] += step[i];
        next[i] += 1.0 / dir[i].abs();
        let state = w.read.get(at);
        if w.states.is(state, is::OPAQUE) {
            return Some(at);
        }
    }
}
fn shade(w: &mut Work<'_>, o: &Autoshade, suns: &[Light], shades: Option<&Shades>) -> Builder {
    // Directions evenly over a sphere.
    let around: Vec<[f64; 3]> = (0..SHADE_RAYS * 2).map(|i| {
        let y = 1.0 - (i as f64 + 0.5) / SHADE_RAYS as f64;
        let (a, r) = (i as f64 * 2.399_963, (1.0 - y * y).sqrt());
        [a.cos() * r, y, a.sin() * r]
    }).collect();
    let mut at: Vec<(P, u32)> = Vec::new();
    for p in w.cells() {
        let old = w.read.get(p);
        let bare = w.states.is(old, is::FULL) && crate::masks::SIDES.iter().any(|d| {
            let n = w.read.get(std::array::from_fn(|i| p[i] + d[i]));
            !w.states.is(n, is::OPAQUE)
        });
        if bare {
            at.push((p, old));
        }
    }
    let number: HashMap<P, usize> = at.iter().enumerate().map(|(i, c)| (c.0, i)).collect();
    let (mut direct, mut open, mut seen) = (Vec::new(), Vec::new(), Vec::new());
    let states = w.states.clone();
    for (p, _) in &at {
        let n = crate::masks::normal(&mut w.read, &states, *p, 2).unwrap_or([0.0, 1.0, 0.0]).map(f64::from);
        let dot = |d: &[f64; 3]| (0..3).map(|i| n[i] * d[i]).sum::<f64>();
        // Just outside the block, on the side the ground faces.
        let most = n.iter().map(|v| v.abs()).fold(0.0, f64::max).max(1e-6);
        let from: [f64; 3] = std::array::from_fn(|i| f64::from(p[i]) + 0.5 + n[i] / most * 0.51);
        let mut light = 0.0;
        for s in suns {
            let (dir, far, strength) = match s {
                Light::Far(d) => (*d, SHADOW_REACH, 1.0),
                Light::At(a, strength) => {
                    let d: [f64; 3] = std::array::from_fn(|i| a[i] - from[i]);
                    let far = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
                    (d.map(|v| v / far), far.min(SHADOW_REACH), *strength)
                }
            };
            let lit = dot(&dir);
            if lit > 0.0 && meets(w, from, dir, far).is_none() {
                light += lit as f32 * strength;
            }
        }
        let (mut free, mut all, mut hits) = (0.0, 0.0, Vec::new());
        for d in &around {
            let weight = dot(d);
            if weight > 0.0 {
                all += weight;
                match meets(w, from, *d, SHADE_REACH) {
                    None => free += weight,
                    Some(hit) => hits.extend(number.get(&hit).filter(|_| o.global).map(|n| (*n as u32, weight as f32))),
                }
            }
        }
        direct.push(light);
        open.push(if all > 0.0 { (free / all) as f32 } else { 1.0 });
        hits.iter_mut().for_each(|h| h.1 /= (all as f32).max(1e-6));
        seen.push(hits);
    }
    let first: Vec<f32> = (0..at.len()).map(|i| {
        let around = open[i].powf(o.occlusion);
        if o.sun { around * SHADE_AMBIENT + direct[i] * (1.0 - SHADE_AMBIENT) } else { around }
    }).collect();
    let mut light = first.clone();
    for _ in 0..if o.global { o.bounces.clamp(0, 64) } else { 0 } {
        light = (0..at.len()).map(|i| first[i] + 0.5 * seen[i].iter().map(|(n, weight)| light[*n as usize] * weight).sum::<f32>()).collect();
    }
    let mut out = Builder::default();
    let sum: f32 = o.palette.0.iter().map(|b| b.1.max(0.0)).sum();
    let levels = if shades.is_some() { 6.0 } else { o.palette.0.len().max(1) as f32 };
    for ((p, old), light) in at.iter().zip(light) {
        let v = (light + (crate::noise::white(*p, 11) - 0.5) * o.dither / levels).clamp(0.0, 1.0);
        let new = match shades {
            Some(all) => all.darker(*old, 0.45 + 0.75 * v),
            None => {
                let mut rest = v * sum;
                o.palette.0.iter().find(|b| {
                    rest -= b.1.max(0.0);
                    rest <= 0.0
                }).or(o.palette.0.last()).map(|b| b.0.state)
            }
        };
        if let Some(n) = new.filter(|n| n != old) {
            out.set(*p, n);
        }
    }
    out
}

/// The average colours of all whole blocks, in CIELAB.
pub struct Colors(Vec<(u32, [f32; 3])>);
/// The colours, and which of the blocks may be laid.
struct Shades {
    all: Colors,
    may: Vec<bool>,
}
impl Shades {
    /// The block of a colour's own hue, but `by` times as light.
    fn darker(&self, state: u32, by: f32) -> Option<u32> {
        let own = self.all.0.iter().find(|c| c.0 == state)?.1;
        let want = [(own[0] * by).min(100.0), own[1], own[2]];
        self.all.0.iter().zip(&self.may).filter(|c| *c.1).map(|c| c.0).min_by(|a, b| apart(&a.1, &want).total_cmp(&apart(&b.1, &want))).map(|c| c.0)
    }
}
fn apart(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}
/// Up to `n` whole blocks that come nearest in colour, the nearest first.
pub fn alike(cx: &mut Cx<'_>, state: u32, n: usize) -> Vec<u32> {
    // Tests have no game with textures.
    if cfg!(test) {
        return cx.states.blocks.iter().filter(|b| b.item && b.default != state).take(n).map(|b| b.default).collect();
    }
    let all = colors(cx);
    let own = all.0.iter().find(|c| c.0 == state).map(|c| c.1).or_else(|| {
        let [r, g, b] = [16, 8, 0].map(|by| (thumbnail::colors(cx, &[state])[0].unwrap_or(0) >> by & 255) as f32 / 255.0);
        (r + g + b > 0.0).then(|| lab([r, g, b]))
    });
    let Some(own) = own else { return Vec::new() };
    let mut near: Vec<_> = all.0.iter().filter(|c| c.0 != state).map(|c| (apart(&c.1, &own), c.0)).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().take(n).map(|c| c.1).collect()
}
/// Made once: the textures do not change while the game runs, or only with a resource pack.
pub fn colors(cx: &mut Cx<'_>) -> Arc<Colors> {
    static KEPT: Mutex<Option<Arc<Colors>>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = &*kept {
        return k.clone();
    }
    let states = cx.states.clone();
    // Blocks that fall, change or do something do not make a wall.
    let odd = ["sand", "gravel", "concrete_powder", "command", "structure_block", "jigsaw", "spawner", "infested", "bedrock", "tnt", "shulker", "dragon_egg", "coral_block", "ice", "test_", "barrier"];
    let whole: Vec<u32> = states.blocks.iter().filter(|b| b.item && states.is(b.default, is::FULL) && states.is(b.default, is::OPAQUE) && !states.is(b.default, is::DATA) && !odd.iter().any(|o| b.id.contains(o) && !b.id.contains("sandstone"))).map(|b| b.default).collect();
    let found = thumbnail::averages(cx, &whole);
    let new = Arc::new(Colors(whole.into_iter().zip(found).filter_map(|(s, c)| Some((s, lab(c?)))).collect()));
    log::info!("{} blocks with a colour", new.0.len());
    *kept = Some(new.clone());
    new
}
/// sRGB, 0 to 1, as CIELAB with the light of day (D65).
pub fn lab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let f = |v: f32| if v > 0.008_856 { v.cbrt() } else { 7.787 * v + 16.0 / 116.0 };
    let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047);
    let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
    let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// Whole blocks at the place of their colour: lightness along x, red to green y, yellow to blue z.
#[derive(Default)]
pub struct Field;
impl Operation for Field {
    fn id(&self) -> &'static str {
        "colour_field"
    }
    fn describe(&self) -> &'static str {
        "Fills the selection with blocks that run through the colours, to choose a palette from."
    }
    fn name(&self) -> &'static str {
        "Generate colour field"
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let Some(b) = cx.selection.bounds() else { return crate::editor::say("Select a place for it first") };
        let all = colors(cx);
        let mut taken: HashSet<P> = HashSet::new();
        let mut out = Builder::default();
        for (state, c) in &all.0 {
            let want: P = std::array::from_fn(|i| ((c[i] + if i == 0 { 0.0 } else { 60.0 }) * FIELD_SCALE).round() as i32);
            // The nearest place that is still free.
            let free = (0i32..12).find_map(|r| {
                let near = (-r..=r).flat_map(|x| (-r..=r).flat_map(move |y| (-r..=r).map(move |z| [x, y, z])));
                near.map(|d| -> P { std::array::from_fn(|i| want[i] + d[i]) }).filter(|p| !taken.contains(p)).min_by_key(|p| (0..3).map(|i| (p[i] - want[i]).pow(2)).sum::<i32>())
            });
            if let Some(p) = free {
                taken.insert(p);
                out.set(std::array::from_fn(|i| p[i] + b.min[i]), *state);
            }
        }
        let edit: Edit = out.finish("Colour field");
        cx.history.run(edit, cx.dimension);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_by_eye() {
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.6);
        assert!(near(lab([1.0, 1.0, 1.0]), [100.0, 0.0, 0.0]) && near(lab([1.0, 0.0, 0.0]), [53.2, 80.1, 67.2]));
        let mut c = Shades { all: Colors(vec![(1, [80.0, 0.0, 0.0]), (2, [40.0, 0.0, 0.0]), (3, [40.0, 50.0, 0.0])]), may: vec![true; 3] };
        assert_eq!((c.darker(1, 0.5), c.darker(1, 1.0), c.darker(9, 1.0)), (Some(2), Some(1), None));
        c.may[1] = false;
        assert_eq!(c.darker(1, 0.5), Some(1), "one that is left out");
    }
}
