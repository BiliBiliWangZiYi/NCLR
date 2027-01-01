//! `BlockMotion.java`: where blood goes when its block opens, shuts or is pressed.

use super::blocks::{Shapes, World};
use super::geom::{Aabb, Dir};
use crate::vec::{V3, v3};

const EPS: f64 = 1.0e-4;

#[derive(Clone, Copy, Debug)]
pub struct QuarterTurn {
    axis: usize,
    pi: f64,
    pj: f64,
    sign: f64,
}

impl QuarterTurn {
    fn turn(self, p: V3, ci: f64, cj: f64) -> V3 {
        let mut c = p.0;
        let (i, j) = ((self.axis + 1) % 3, (self.axis + 2) % 3);
        let (di, dj) = (p.0[i] - ci, p.0[j] - cj);
        c[i] = ci - self.sign * dj;
        c[j] = cj + self.sign * di;
        V3(c)
    }
    fn point(self, p: V3) -> V3 {
        self.turn(p, self.pi, self.pj)
    }
    fn inverse(self) -> Self {
        Self { sign: -self.sign, ..self }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Motion {
    Stay,
    Turn(QuarterTurn),
    Press(Aabb, Aabb),
    /// A fence gate's halves.
    Gate { was_open: bool, spans_x: bool, left: QuarterTurn, right: QuarterTurn },
}

impl Motion {
    fn half(&self, p: V3) -> Option<QuarterTurn> {
        match *self {
            Self::Turn(t) => Some(t),
            Self::Gate { was_open, spans_x, left, right } => {
                let (s, f) = if spans_x { (p.x(), p.z()) } else { (p.z(), p.x()) };
                let side = if s < 0.5 { left } else { right };
                if was_open {
                    ((f - 0.5).abs() >= 1.5 / 16.0).then(|| side.inverse())
                } else {
                    (2.0 / 16.0..=14.0 / 16.0).contains(&s).then_some(side)
                }
            }
            _ => None,
        }
    }
    pub fn point(&self, p: V3) -> V3 {
        if let Self::Press(a, b) = self {
            return V3(std::array::from_fn(|k| b.min[k] + (p.0[k] - a.min[k]) / a.size(k) * b.size(k)));
        }
        self.half(p).map_or(p, |t| t.point(p))
    }
    pub fn normal(&self, local: V3, n: V3) -> V3 {
        self.half(local).map_or(n, |t| t.turn(n, 0.0, 0.0))
    }

    pub fn of(shapes: &Shapes, w: &dyn World, pos: [i32; 3], from: u32, to: u32) -> Option<Self> {
        let (a, b) = (w.info(from), w.info(to));
        if from == to || a.id != b.id {
            return None;
        }
        if a.name().ends_with("fence_gate") {
            let (was_open, is_open) = (a.prop("open") == Some("true"), b.prop("open") == Some("true"));
            if was_open == is_open {
                return None;
            }
            let open = if is_open { &b } else { &a }.facing()?;
            let spans_x = open.axis() == 2;
            let out = if open.positive() { 1.0 } else { -1.0 };
            let reach = 0.5 + out * 7.0 / 16.0;
            let (left, right) = (gate_turn(spans_x, 1.0 / 16.0, reach)?, gate_turn(spans_x, 15.0 / 16.0, reach)?);
            return Some(Self::Gate { was_open, spans_x, left, right });
        }
        let (a, b) = (shapes.outline(w, from, pos), shapes.outline(w, to, pos));
        let ([a], [b]) = (a.as_slice(), b.as_slice()) else { return None };
        if (0..3).all(|k| together(a, b, k)) {
            return None;
        }
        hinge(a, b).or_else(|| press(a, b))
    }
}

fn together(a: &Aabb, b: &Aabb, k: usize) -> bool {
    (a.min[k] - b.min[k]).abs() <= EPS && (a.max[k] - b.max[k]).abs() <= EPS
}

fn hinge(a: &Aabb, b: &Aabb) -> Option<Motion> {
    for k in 0..3 {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        let (ai, aj, bi, bj) = (a.size(i), a.size(j), b.size(i), b.size(j));
        if !together(a, b, k) || (ai - bj).abs() > EPS || (aj - bi).abs() > EPS || (ai - aj).abs() < EPS {
            continue;
        }
        let shared = |i: usize| (a.min[i].max(b.min[i]), a.max[i].min(b.max[i]));
        let ((lo_i, hi_i), (lo_j, hi_j)) = (shared(i), shared(j));
        if hi_i < lo_i - EPS || hi_j < lo_j - EPS {
            continue;
        }
        for sign in [-1.0, 1.0] {
            let turn = QuarterTurn { axis: k, pi: (lo_i + hi_i) / 2.0, pj: (lo_j + hi_j) / 2.0, sign };
            if (turn.point(a.center()) - b.center()).length() < 1.0e-3 {
                return Some(Motion::Turn(turn));
            }
        }
    }
    None
}

fn press(a: &Aabb, b: &Aabb) -> Option<Motion> {
    for k in 0..3 {
        let (sa, sb) = (a.size(k), b.size(k));
        if sa < EPS || sb < EPS {
            return None;
        }
        let ratio = sb / sa;
        if !(0.4..=2.5).contains(&ratio) && (sb - sa).abs() > 2.0 / 16.0 {
            return None;
        }
    }
    Some(Motion::Press(*a, *b))
}

fn gate_turn(spans_x: bool, s: f64, to: f64) -> Option<QuarterTurn> {
    let target = if spans_x { v3(s, 0.5, to) } else { v3(to, 0.5, s) };
    let (px, pz) = if spans_x { (s, 0.5) } else { (0.5, s) };
    [-1.0, 1.0]
        .map(|sign| QuarterTurn { axis: 1, pi: pz, pj: px, sign })
        .into_iter()
        .find(|t| (t.point(v3(0.5, 0.5, 0.5)) - target).length() < 1.0e-3)
}

/// The way a normal points, as `BloodSurfaces.axisDirection`.
pub fn face_of(n: V3) -> Dir {
    Dir::of_axis(n)
}
