use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Instant,
};
#[derive(Default)]
struct Scene {
    pos: [f64; 3],
    yaw: f32,
    at: Option<Instant>,
    sources: HashMap<u128, (Option<[f64; 3]>, Instant)>,
}
static SCENE: LazyLock<Mutex<Scene>> = LazyLock::new(Default::default);
pub fn listener(pos: [f64; 3], yaw: f32, locate: impl Fn(u128) -> Option<[f64; 3]>) {
    if !super::options::ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Ok(mut scene) = SCENE.try_lock() else {
        return;
    };
    if scene.at.is_some_and(|t| t.elapsed().as_millis() < 50) {
        return;
    }
    scene.at = Some(Instant::now());
    scene.pos = pos;
    scene.yaw = yaw;
    scene.sources.retain(|id, (point, t)| {
        if t.elapsed().as_secs() > 2 {
            return false;
        }
        *point = locate(*id);
        true
    });
}
pub enum Placement {
    Group,
    Player(u128),
    Location([f64; 3]),
}
pub fn gains(p: &Placement, range: f32) -> [f32; 2] {
    if matches!(p, Placement::Group) {
        return [1.; 2];
    }
    let mut s = SCENE.lock().unwrap();
    let point = match p {
        Placement::Player(id) => {
            if s.sources.len() >= 32 && !s.sources.contains_key(id) {
                return [0.; 2];
            }
            let e = s.sources.entry(*id).or_insert((None, Instant::now()));
            e.1 = Instant::now();
            e.0
        }
        Placement::Location(v) => Some(*v),
        _ => None,
    };
    let Some([x, y, z]) = point else {
        return [0.; 2];
    };
    let [a, b, c] = s.pos;
    pan(
        [(x - a) as f32, (y - b) as f32, (z - c) as f32],
        s.yaw,
        range,
    )
}
fn pan([x, y, z]: [f32; 3], yaw: f32, range: f32) -> [f32; 2] {
    let d = (x * x + y * y + z * z).sqrt();
    if !d.is_finite() || range <= 0. || !range.is_finite() {
        return [0.; 2];
    }
    let v = ((range - d) / (range * 0.9)).clamp(0., 1.);
    let (sin, cos) = yaw.to_radians().sin_cos();
    let side = (-(x * cos + z * sin) / d.max(0.5)).clamp(-1., 1.);
    [
        v * (1. - side.max(0.)).sqrt(),
        v * (1. + side.min(0.)).sqrt(),
    ]
}
#[test]
fn placement() {
    assert_eq!(pan([0., 0., 50.], 0., 48.), [0., 0.]);
    assert_eq!(pan([1., 0., 0.], 0., 48.), [1., 0.]);
    assert_eq!(pan([-1., 0., 0.], 0., 48.), [0., 1.]);
}
