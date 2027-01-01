//! Heightmaps for the elevation tool: a few of our own, and pictures from disk.
use crate::editor::form;
use crate::noise::simplex;
use crate::tools::keep::{Keep, Keeper, choices};
use std::sync::Arc;

/// Heights from 0 to 1 in a square.
pub struct Heightmap {
    pub size: [usize; 2],
    pub heights: Vec<f32>,
}
impl Heightmap {
    /// `x` and `z` from -1 to 1; 0 outside.
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let [w, h] = self.size;
        let (x, z) = ((x + 1.0) * 0.5 * w as f32 - 0.5, (z + 1.0) * 0.5 * h as f32 - 0.5);
        if x < -0.5 || z < -0.5 || x > w as f32 - 0.5 || z > h as f32 - 0.5 {
            return 0.0;
        }
        let one = |x: f32, z: f32| self.heights[(z.max(0.0) as usize).min(h - 1) * w + (x.max(0.0) as usize).min(w - 1)];
        let (fx, fz) = (x - x.floor(), z - z.floor());
        let (x, z) = (x.floor(), z.floor());
        (one(x, z) * (1.0 - fx) + one(x + 1.0, z) * fx) * (1.0 - fz) + (one(x, z + 1.0) * (1.0 - fx) + one(x + 1.0, z + 1.0) * fx) * fz
    }
    fn make(f: impl Fn(f32, f32) -> f32) -> Self {
        const N: usize = 128;
        let at = |i: usize| (i as f32 + 0.5) / N as f32 * 2.0 - 1.0;
        Self { size: [N; 2], heights: (0..N * N).map(|i| f(at(i % N), at(i / N)).clamp(0.0, 1.0)).collect() }
    }
}
choices! {
    pub enum Builtin {
        Mountain = "Mountain",
        Ridge = "Ridge",
        Crater = "Crater",
        Mesa = "Mesa",
        Dunes = "Dunes",
        Boulders = "Boulders",
        Picture = "Picture file" => "Own picture",
    }
}
/// Ridged noise in octaves.
fn ridges(x: f32, z: f32, seed: u64) -> f32 {
    let (mut sum, mut part, mut size) = (0.0, 0.5, 1.6);
    for i in 0..4 {
        sum += (1.0 - simplex([f64::from(x * size), 0.0, f64::from(z * size)], seed + i).abs()) * part;
        part *= 0.42;
        size *= 2.0;
    }
    sum
}
impl Builtin {
    fn make(self) -> Heightmap {
        let round = |x: f32, z: f32| (1.0 - (x * x + z * z).sqrt()).max(0.0);
        let soft = super::field::smooth_step;
        match self {
            Builtin::Mountain | Builtin::Picture => Heightmap::make(|x, z| round(x, z).powf(0.8) * (0.3 + 0.95 * ridges(x, z, 11).powi(2))),
            Builtin::Ridge => Heightmap::make(|x, z| {
                let bend = z + 0.22 * simplex([f64::from(x) * 1.5, 0.0, 3.0], 4);
                soft(1.0 - x.abs()) * (1.0 - bend.abs() * 1.5).max(0.0) * (0.4 + 0.8 * ridges(x, z, 5).powi(2))
            }),
            Builtin::Crater => Heightmap::make(|x, z| {
                let r = (x * x + z * z).sqrt() + 0.04 * simplex([f64::from(x) * 3.0, 0.0, f64::from(z) * 3.0], 8);
                if r < 0.6 { 0.15 + 0.85 * (r / 0.6).powi(3) } else { soft((1.0 - r) / 0.4) }
            }),
            Builtin::Mesa => Heightmap::make(|x, z| {
                let r = (x * x + z * z).sqrt() + 0.12 * simplex([f64::from(x) * 2.5, 0.0, f64::from(z) * 2.5], 9);
                let step = |a: f32| soft((a - r) / 0.06);
                0.45 * step(0.88) + 0.3 * step(0.7) + 0.25 * step(0.5)
            }),
            Builtin::Dunes => Heightmap::make(|x, z| {
                let wave = (x * 7.0 + 1.3 * simplex([f64::from(x), 0.0, f64::from(z) * 1.5], 2) * 2.0).sin() * 0.5 + 0.5;
                soft(round(x, z) * 2.5) * (0.2 + 0.8 * wave)
            }),
            Builtin::Boulders => Heightmap::make(|x, z| {
                let near = crate::noise::nearest([f64::from(x) * 3.0, 0.5, f64::from(z) * 3.0], 21, 0.9).d[0];
                soft(round(x, z) * 3.0) * (1.0 - (near * 1.6).powi(2)).max(0.0).sqrt()
            }),
        }
    }
}
#[derive(Clone, Default)]
pub struct Choice {
    which: Builtin,
    path: String,
    /// What it was made from, or why it could not be.
    made: Option<(Builtin, String, Result<Arc<Heightmap>, String>)>,
    shown: Option<egui::TextureHandle>,
}
impl Keep for Choice {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("map", &mut self.which);
        k.field("picture", &mut self.path);
    }
}
impl Choice {
    pub fn get(&mut self) -> Option<Arc<Heightmap>> {
        if self.made.as_ref().is_none_or(|m| m.0 != self.which || self.which == Builtin::Picture && m.1 != self.path) {
            let new = if self.which == Builtin::Picture { read(&self.path) } else { Ok(self.which.make()) };
            self.made = Some((self.which, self.path.clone(), new.map(Arc::new)));
            self.shown = None;
        }
        self.made.as_ref()?.2.as_ref().ok().cloned()
    }
    pub fn options(&mut self, ui: &mut egui::Ui) {
        self.which.combo(ui, "Picture");
        if self.which == Builtin::Picture {
            crate::files::pick::field(ui, &mut self.path, "Path of a picture", &crate::files::pick::PICTURES);
        }
        let Some(map) = self.get() else {
            if let Some((.., Err(e))) = &self.made {
                form::note(ui, e);
            }
            return;
        };
        let shown = self.shown.get_or_insert_with(|| {
            const N: usize = 96;
            let at = |i: usize| (i as f32 + 0.5) / N as f32 * 2.0 - 1.0;
            let grey: Vec<u8> = (0..N * N).map(|i| (map.at(at(i % N), at(i / N)) * 255.0) as u8).collect();
            ui.ctx().load_texture("buildedit heightmap", egui::ColorImage::from_gray([N; 2], &grey), Default::default())
        });
        ui.image((shown.id(), egui::vec2(96.0, 96.0)));
    }
}
fn read(path: &str) -> Result<Heightmap, String> {
    let path = path.trim().trim_matches('"');
    if path.is_empty() {
        return Err("Type the path of a picture (PNG, JPEG, WebP)".into());
    }
    let path = path.strip_prefix("~/").and_then(|rest| Some(std::path::Path::new(&std::env::var_os("HOME")?).join(rest))).unwrap_or_else(|| path.into());
    let file = std::fs::read(path).map_err(|e| e.to_string())?;
    if !file.starts_with(b"\x89PNG") {
        let (size, rgba) = crate::tools::build::fetch::decode(&file)?.levels.swap_remove(0);
        let grey = |c: &[u8; 4]| (0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])) / 255.0 * f32::from(c[3]) / 255.0;
        return Ok(Heightmap { size: size.map(|v| v as usize), heights: rgba.as_chunks::<4>().0.iter().map(grey).collect() });
    }
    // PNG is read here, as it can hold 65 536 heights.
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("the picture is too large")?];
    let info = reader.next_frame(&mut bytes).map_err(|e| e.to_string())?;
    let wide = if info.bit_depth == png::BitDepth::Sixteen { 2 } else { 1 };
    let value = |b: &[u8]| if wide == 2 { f32::from(u16::from_be_bytes([b[0], b[1]])) / 65535.0 } else { f32::from(b[0]) / 255.0 };
    let n = info.color_type.samples();
    let heights = bytes[..info.buffer_size()]
        .chunks_exact(n * wide)
        .map(|p| {
            let v: Vec<f32> = p.chunks_exact(wide).map(value).collect();
            let grey = if n >= 3 { 0.299 * v[0] + 0.587 * v[1] + 0.114 * v[2] } else { v[0] };
            if n % 2 == 0 { grey * v[n - 1] } else { grey }
        })
        .collect();
    Ok(Heightmap { size: [info.width as usize, info.height as usize], heights })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn own_maps_use_the_whole_height_and_end_at_the_border() {
        for b in Builtin::ALL {
            let m = b.make();
            let high = m.heights.iter().copied().fold(0.0, f32::max);
            assert!(high > 0.7, "{b:?} {high}");
            for i in 0..32 {
                let a = i as f32 / 16.0 * std::f32::consts::PI;
                assert!(m.at(a.cos(), a.sin()) < 0.12, "{b:?} at {i}: {}", m.at(a.cos(), a.sin()));
            }
        }
    }
}
