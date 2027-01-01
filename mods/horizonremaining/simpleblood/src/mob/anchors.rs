//! `WoundAnchors`: wounds that move with the limb they are on.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::face::{Face, Key};
use crate::config;
use crate::vec::V3;

const MAX: usize = 128;
const MAX_PINS: usize = 64;
const FRESH: Duration = Duration::from_millis(250);
const SKIN_GAP: f64 = 0.03;

#[derive(Debug)]
struct Spot {
    struck: V3,
    face: Option<(Key, f64, f64)>,
    /// Where it is now, which way it faces, and when that was seen.
    now: Option<(V3, V3, Instant)>,
}

impl Spot {
    fn new(struck: V3) -> Self {
        Self { struck, face: None, now: None }
    }
    fn follow(&mut self, faces: &[Face]) {
        if self.face.is_none() {
            let mut best = f64::MAX;
            for f in faces {
                let Some([a, b, _]) = f.locate(self.struck) else { continue };
                let (a, b) = (a.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
                let d = f.point(a, b).distance_sqr(self.struck);
                if d < best {
                    best = d;
                    self.face = Some((f.key, a, b));
                }
            }
        }
        let Some((key, a, b)) = self.face else { return };
        if let Some(f) = faces.iter().find(|f| f.key == key) {
            self.now = Some((f.point(a, b) + f.n * SKIN_GAP, f.n, Instant::now()));
        }
    }
    fn fresh(&self) -> Option<(V3, V3)> {
        self.now.filter(|(_, _, seen)| seen.elapsed() <= FRESH).map(|(at, n, _)| (at, n))
    }
}

#[derive(Debug)]
struct Pin {
    id: u64,
    spot: Spot,
    until: Instant,
}

#[derive(Debug, Default)]
pub struct Anchors {
    anchors: HashMap<i32, (Spot, Instant)>,
    pins: HashMap<i32, Vec<Pin>>,
    next: u64,
}

fn expired(marked: Instant) -> bool {
    let keep = i64::from(config::get().low_health.drip_duration_seconds) * 1000 + 2_000;
    marked.elapsed().as_millis() as i64 > keep
}

impl Anchors {
    pub fn mark(&mut self, id: i32, wound: Option<V3>) {
        let Some(wound) = wound else {
            self.anchors.remove(&id);
            return;
        };
        if !self.anchors.contains_key(&id) && self.anchors.len() >= MAX {
            self.anchors.retain(|_, (_, marked)| !expired(*marked));
            if self.anchors.len() >= MAX {
                return;
            }
        }
        self.anchors.insert(id, (Spot::new(wound), Instant::now()));
    }
    pub fn pin(&mut self, entity: i32, struck: V3, lasts: Duration) -> Option<u64> {
        let now = Instant::now();
        let count = |pins: &HashMap<i32, Vec<Pin>>| pins.values().map(Vec::len).sum::<usize>();
        if count(&self.pins) >= MAX_PINS {
            self.pins.retain(|_, pins| {
                pins.retain(|p| now <= p.until);
                !pins.is_empty()
            });
            if count(&self.pins) >= MAX_PINS {
                return None;
            }
        }
        self.next += 1;
        self.pins.entry(entity).or_default().push(Pin { id: self.next, spot: Spot::new(struck), until: now + lasts });
        Some(self.next)
    }
    pub fn unpin(&mut self, entity: i32, id: u64) {
        if let Some(pins) = self.pins.get_mut(&entity) {
            pins.retain(|p| p.id != id);
            if pins.is_empty() {
                self.pins.remove(&entity);
            }
        }
    }
    /// Where a pin is, and which way it faces.
    pub fn pinned(&self, entity: i32, id: u64) -> Option<(V3, V3)> {
        self.pins.get(&entity)?.iter().find(|p| p.id == id)?.spot.fresh()
    }
    pub fn wants(&mut self, id: i32) -> bool {
        if self.anchors.get(&id).is_some_and(|(_, marked)| expired(*marked)) {
            self.anchors.remove(&id);
        }
        self.anchors.contains_key(&id) || self.pins.contains_key(&id)
    }
    pub fn posed(&mut self, id: i32, faces: &[Face]) {
        if faces.is_empty() {
            return;
        }
        if let Some((spot, _)) = self.anchors.get_mut(&id) {
            spot.follow(faces);
        }
        if let Some(pins) = self.pins.get_mut(&id) {
            let now = Instant::now();
            pins.retain(|p| now <= p.until);
            pins.iter_mut().for_each(|p| p.spot.follow(faces));
            if pins.is_empty() {
                self.pins.remove(&id);
            }
        }
    }
    pub fn at(&self, id: i32) -> Option<V3> {
        self.anchors.get(&id)?.0.fresh().map(|(at, _)| at)
    }
    pub fn clear(&mut self) {
        self.anchors.clear();
        self.pins.clear();
    }
}
