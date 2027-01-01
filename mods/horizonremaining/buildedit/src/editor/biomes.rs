//! "Show biomes": the ground round the camera in a colour for each biome.
use crate::api::{Client, Overlay, Region};
use crate::tuning::{BIOMES_AFRESH, BIOMES_AROUND};
use crate::world::blocks::Reader;
use crate::world::mask::{Join, Selection};
use crate::world::{Bounds, mesh};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

#[derive(Default)]
struct Shown {
    /// The chunk the camera was over, the dimension, and when it was asked for.
    asked: Option<([i32; 2], String, Instant)>,
    busy: bool,
    regions: Vec<Region>,
}
static SHOWN: Mutex<Shown> = Mutex::new(Shown { asked: None, busy: false, regions: Vec::new() });
fn shown() -> MutexGuard<'static, Shown> {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Far apart hues for neighbouring numbers.
fn color(biome: u16) -> [u8; 4] {
    let hue = f32::from(biome) * 0.618_034 % 1.0;
    let [r, g, b] = egui::ecolor::Hsva::new(hue, if biome % 2 == 0 { 0.9 } else { 0.65 }, 0.95, 1.0).to_srgb();
    [r, g, b, 95]
}
/// Looks at the ground again where the camera has gone on or some time has passed.
pub fn look(game: &mut dyn Client, camera: [f64; 3], dimension: &str) {
    let at = [camera[0], camera[2]].map(|v| (v / 16.0).floor() as i32);
    let mut s = shown();
    if s.busy {
        return;
    }
    match &s.asked {
        Some((a, d, _)) if d != dimension => {
            let _ = a;
            s.regions.clear();
        }
        Some((a, _, when)) if *a == at && when.elapsed().as_secs_f32() < BIOMES_AFRESH => return,
        _ => {}
    }
    s.asked = Some((at, dimension.to_owned(), Instant::now()));
    s.busy = true;
    drop(s);
    let middle = at.map(|v| v * 16 + 8);
    let around = Bounds { min: [middle[0] - BIOMES_AROUND, -2032, middle[1] - BIOMES_AROUND], max: [middle[0] + BIOMES_AROUND, 2031, middle[1] + BIOMES_AROUND] };
    let blocks = game.snapshot(around);
    let dimension = dimension.to_owned();
    std::thread::spawn(move || {
        let mut reader = Reader::new(&*blocks);
        let mut all: BTreeMap<u16, Selection> = BTreeMap::new();
        for z in around.min[2]..=around.max[2] {
            for x in around.min[0]..=around.max[0] {
                if let Some(y) = reader.top(x, z) {
                    let p = [x, y, z];
                    all.entry(reader.biome(p)).or_default().join(Selection::of_box(Bounds { min: p, max: p }), Join::Add);
                }
            }
        }
        let regions = all.iter().map(|(id, at)| Region { quads: Arc::new(mesh::build(at)), at: [0; 3], rgba: color(*id) }).collect();
        let mut s = shown();
        s.busy = false;
        if s.asked.as_ref().is_some_and(|a| a.1 == dimension) {
            s.regions = regions;
        }
    });
}
pub fn draw(out: &mut Overlay) {
    out.regions.extend(shown().regions.iter().cloned());
}
/// Turned off, or the world was left.
pub fn forget() {
    let mut s = shown();
    s.regions.clear();
    s.asked = None;
}
