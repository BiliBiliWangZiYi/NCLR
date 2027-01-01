//! `PoolShading.java`

pub const STEP: i32 = 5;
const DIAGONAL: i32 = 7;
pub const UNSET: i32 = i32::MAX / 2;
const BODY_RAMP: f32 = 4.0;
const BODY_DARKEN: f32 = 0.14;
const BODY_RICHER: f32 = 0.08;
const EDGE_LIGHTEN: f32 = 0.05;
const EDGE_CLEAR: f32 = 0.12;
const RING_WIDTH: f32 = 2.0;
const RING_DARKEN: f32 = 0.30;
const MIDDLE_DARKEN: f32 = 0.07;
const MIDDLE_FADE: f32 = 0.20;

pub fn edge_distances(dist: &mut [i32], w: usize, h: usize) {
    fn relax(d: i32, neighbour: i32, step: i32) -> i32 {
        if neighbour == 0 { d } else { d.min(neighbour + step) }
    }
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut d = dist[i];
            if d <= STEP {
                continue;
            }
            if x > 0 {
                d = relax(d, dist[i - 1], STEP);
            }
            if y > 0 {
                d = relax(d, dist[i - w], STEP);
                if x > 0 {
                    d = relax(d, dist[i - w - 1], DIAGONAL);
                }
                if x < w - 1 {
                    d = relax(d, dist[i - w + 1], DIAGONAL);
                }
            }
            dist[i] = d;
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            let mut d = dist[i];
            if d <= STEP {
                continue;
            }
            if x < w - 1 {
                d = relax(d, dist[i + 1], STEP);
            }
            if y < h - 1 {
                d = relax(d, dist[i + w], STEP);
                if x < w - 1 {
                    d = relax(d, dist[i + w + 1], DIAGONAL);
                }
                if x > 0 {
                    d = relax(d, dist[i + w - 1], DIAGONAL);
                }
            }
            dist[i] = d;
        }
    }
}

pub fn pixels(distance: i32) -> f32 {
    distance as f32 / STEP as f32
}
fn inward(edge: f32, ramp: f32) -> f32 {
    let t = ((edge - 1.0) / ramp).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn depth_weight(deep: f32, dry: f32) -> f32 {
    deep * (1.0 - dry)
}
pub fn depth_tone(edge: f32, deep: f32, dry: f32) -> f32 {
    let body = inward(edge, BODY_RAMP);
    1.0 + depth_weight(deep, dry) * (EDGE_LIGHTEN * (1.0 - body) - BODY_DARKEN * body)
}
pub fn depth_richness(edge: f32, deep: f32, dry: f32) -> f32 {
    1.0 - BODY_RICHER * depth_weight(deep, dry) * inward(edge, BODY_RAMP)
}
pub fn depth_alpha(edge: f32, deep: f32, dry: f32) -> f32 {
    1.0 - EDGE_CLEAR * depth_weight(deep, dry) * (1.0 - inward(edge, BODY_RAMP))
}
pub fn ring_tone(edge: f32, dry: f32) -> f32 {
    let rim = 1.0 - inward(edge, RING_WIDTH);
    1.0 - dry * MIDDLE_DARKEN - dry.sqrt() * (RING_DARKEN - MIDDLE_DARKEN) * rim
}
pub fn ring_alpha(edge: f32, dry: f32) -> f32 {
    1.0 - MIDDLE_FADE * dry * inward(edge, RING_WIDTH)
}
