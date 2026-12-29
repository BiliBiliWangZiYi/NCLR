mod background;
pub use background::{Background, Scene};
mod expr;
mod layout;
mod studio;
pub mod surface;
pub use layout::*;
pub fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 1024
        && !s.contains(['\\', ':'])
        && !s.chars().any(char::is_control)
        && s.split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && part.len() <= 255)
}

mod pack;
pub use pack::{Bundle, request};
use std::sync::{Arc, RwLock};
static CURRENT: RwLock<Option<Arc<Bundle>>> = RwLock::new(None);
static SAFE: RwLock<Bounds> = RwLock::new([0.; 4]);

pub fn activate(path: &std::path::Path, player: &str, version: &str) {
    activate_for(path, player, version, false);
}
pub fn activate_for(path: &std::path::Path, player: &str, version: &str, fabric: bool) {
    surface::reset();
    PRESSED.store(false, std::sync::atomic::Ordering::Relaxed);
    let next = (!path.as_os_str().is_empty())
        .then(|| Bundle::open(path).ok())
        .flatten()
        .filter(|m| m.enabled)
        .map(|mut m| {
            m.fabric = fabric;
            m.scenes = [Scene::Title, Scene::Worlds, Scene::Options, Scene::Multiplayer, Scene::Realms]
                .into_iter().filter(|&scene| m.backgrounds(scene).next().is_some()).collect();
            m.player = player.to_string();
            m.version = version.to_string();
            Arc::new(m)
        });
    if let Ok(mut current) = CURRENT.write() {
        *current = next
    }
}
pub fn active() -> Option<Arc<Bundle>> {
    CURRENT.read().ok()?.clone()
}
pub fn safe_area(edges: Bounds) {
    if let Ok(mut s) = SAFE.write() {
        *s = edges.map(|v| if v.is_finite() { v.clamp(0., 0.25) } else { 0. })
    }
}
pub fn insets(w: f32, h: f32) -> Bounds {
    let [l, t, r, b] = SAFE.read().map(|s| *s).unwrap_or_default();
    [l * w, t * h, r * w, b * h]
}

#[cfg(test)]
mod tests;

pub static PRESSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
