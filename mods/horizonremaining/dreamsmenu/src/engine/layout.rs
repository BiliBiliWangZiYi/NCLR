// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The four menu scenes, recorded from the original's `RoomLayout` (tools/layout-dump).
use glam::Vec3;
use mod_dreamsmenu::audio::effects::Maker;
use serde::Deserialize;

type V = [f32; 3];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub id: String,
    /// Block states as `id[property=value]`, default properties left out.
    pub palette: Vec<String>,
    /// x, y, z and palette index, one after the other.
    pub blocks: Vec<i32>,
    pub boxes: Vec<Box3>,
    pub lights: Vec<PointLight>,
    pub bulbs: Vec<Bulb>,
    pub campfire: Option<V>,
    pub key_color: V,
    pub shaft_color: V,
    pub ambient_color: V,
    pub block_light_color: V,
    pub sky_horizon: V,
    pub sky_zenith: V,
    pub sky_day: f32,
    pub sky_aurora: f32,
    pub moon_visible: bool,
    pub fog_color: V,
    pub fog_start: f32,
    pub fog_end: f32,
    pub shaft_strength: f32,
    pub exposure: f32,
    pub vignette: f32,
    pub bloom_strength: f32,
    pub shadow_extent: f32,
    pub grass_tint: i32,
    pub foliage_tint: i32,
    pub dust: bool,
    pub snow: bool,
    pub snow_brightness: f32,
    pub intro_path: Vec<[V; 2]>,
    pub intro_path_seconds: f32,
    pub intro_eye: V,
    pub intro_target: Option<V>,
    pub moon_dir: V,
    pub window_min: V,
    pub window_max: V,
    pub room_min: V,
    pub room_max: V,
    pub player_pos: V,
    pub monitor_center: V,
    pub monitor_normal: V,
    pub monitor_right: V,
    pub monitor_up: V,
    pub screen_width: f32,
    pub screen_height: f32,
    pub title_eye: V,
    pub title_target: V,
}

#[derive(Deserialize)]
pub struct Box3 {
    pub x0: f32,
    pub y0: f32,
    pub z0: f32,
    pub x1: f32,
    pub y1: f32,
    pub z1: f32,
    pub texture: Option<String>,
    pub emissive: bool,
    /// A gift box's colour; it has its own textures.
    pub present: Option<String>,
}

#[derive(Deserialize)]
pub struct Bulb {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub phase: f32,
}

#[derive(Deserialize)]
pub struct PointLight {
    pub pos: V,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub intensity: f32,
    pub falloff: f32,
    pub flicker: f32,
    /// Negative for a light that keeps its colour, else its place in the garland's cycle.
    pub cycle: f32,
}

impl Layout {
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
    pub fn title_pose(&self) -> super::fnr_dreams_camera::Pose {
        super::fnr_dreams_camera::Pose::look_at(self.title_eye.into(), self.title_target.into(), 50.0)
    }
    /// What is heard by itself: the campfire, one lit furnace and up to three lit candles.
    pub fn makers(&self) -> Vec<(Maker, V)> {
        let mut makers: Vec<_> = self.campfire.map(|at| (Maker::Campfire, at)).into_iter().collect();
        let kinds: Vec<_> = self
            .palette
            .iter()
            .map(|state| {
                let name = state.split('[').next().unwrap_or(state);
                match state.contains("lit=true") {
                    true if name == "furnace" => Some((Maker::Furnace, 0.5, 1)),
                    true if name.ends_with("candle") => Some((Maker::Candle, 0.3, 3)),
                    _ => None,
                }
            })
            .collect();
        for &[x, y, z, state] in self.blocks.as_chunks::<4>().0 {
            let Some((maker, up, most)) = kinds[state as usize] else { continue };
            if makers.iter().filter(|(m, _)| *m == maker).count() < most {
                makers.push((maker, [x as f32 + 0.5, y as f32 + up, z as f32 + 0.5]));
            }
        }
        makers
    }
    pub fn moon(&self) -> Vec3 {
        self.moon_dir.into()
    }
}
