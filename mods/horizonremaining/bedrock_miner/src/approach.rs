//! `breaking/approach/`: where the piston, the torch and its support go.
use crate::inventory::{PISTON, TORCH};
use crate::mc::{self, *};
use crate::options::*;
use crate::{flow, placer};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    VanillaFast,
    Carpet,
    AllDirection,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Approach {
    pub mode: Mode,
    pub target: Pos,
    pub piston: Pos,
    pub extend: Dir,
    pub torch: Pos,
    pub support: Option<Pos>,
}

pub fn mode() -> Mode {
    match APPROACH_MODE.value().as_str() {
        "CARPET_ACCURATE" => Mode::Carpet,
        "VANILLA_ALL_DIRECTION" => Mode::AllDirection,
        _ => Mode::VanillaFast,
    }
}

impl Approach {
    /// The piston's side the target is on.
    pub fn push(&self) -> Dir {
        (0..6).find(|d| rel(self.piston, *d) == self.target).unwrap_or(DOWN)
    }

    pub fn extend_pos(&self) -> Pos {
        rel(self.piston, self.extend)
    }

    pub fn occupies(&self, p: Pos) -> bool {
        p == self.piston || p == self.torch || Some(p) == self.support || p == self.extend_pos() || p == self.target
    }

    /// 0 is best; `None` cannot be built.
    fn quality(&self) -> Option<usize> {
        let used = || [Some(self.piston), Some(self.torch), self.support].into_iter().flatten();
        if used().any(flow::is_protected) {
            return None;
        }
        let player = mc::player()?;
        if used().any(|p| !mc::in_range(p)) || used().any(|p| !can_see(player.eye, p)) || !mc::can_place(self.piston, PISTON) {
            return None;
        }
        let extend = self.extend_pos();
        if !mc::replaceable(extend) || flow::is_protected(extend) || !mc::replaceable(self.torch) {
            return None;
        }
        match self.support {
            None if !mc::torch_survives(self.torch) => return None,
            Some(s) if !mc::can_place(s, &support_block()) => return None,
            _ => {}
        }
        Some(if mc::piston_signal(self.piston, self.push()) {
            3
        } else if intersects(player.bounds, block_box(extend)) {
            2
        } else {
            usize::from(self.support.is_some())
        })
    }

    /// `placePistonAfter`: `pre` breaks the torch and the first piston.
    pub async fn place_piston(&self, direction: Dir, breaks: bool) -> flow::Reached {
        let pre = async || {
            if breaks {
                placer::break_block(self.torch).await?;
                placer::break_block(self.piston).await?;
            }
            Ok(())
        };
        match self.mode {
            Mode::VanillaFast => {
                pre().await?;
                placer::face(direction);
                placer::place_piston(self.piston, direction)
            }
            Mode::Carpet => {
                pre().await?;
                placer::place_piston_carpet(self.piston, direction)
            }
            Mode::AllDirection => {
                let look = flow::lock_look().await;
                look.set(placer::face(direction));
                flow::ticks(WAIT_LOOK_TICKS.num()).await;
                pre().await?;
                placer::place_piston(self.piston, direction)
            }
        }
    }
}

fn can_see(eye: V3, p: Pos) -> bool {
    STEPS.iter().any(|s| {
        let face = add(center(p), s.map(|v| f64::from(v) * 0.49));
        mc::clip(eye, face).is_none_or(|hit| hit == p)
    })
}

/// `sortedBy { eye.distanceTo(center(from.relative(it))) }`.
fn by_distance(dirs: &[Dir], eye: V3, from: Pos) -> Vec<Dir> {
    let mut dirs = dirs.to_vec();
    dirs.sort_by(|a, b| dist_sqr(eye, center(rel(from, *a))).total_cmp(&dist_sqr(eye, center(rel(from, *b)))));
    dirs
}

pub fn find_best(target: Pos) -> Option<Approach> {
    let mode = mode();
    let dirs: &[Dir] = if mode == Mode::VanillaFast { &[UP, DOWN] } else { &[DOWN, UP, NORTH, SOUTH, WEST, EAST] };
    let eye = mc::player()?.eye;
    let mut faces = by_distance(dirs, eye, target);
    faces.truncate(5);
    if faces.len() > 2 {
        faces.rotate_left(1);
    }
    let mut candidates: [Option<Approach>; 4] = Default::default();
    for face in faces {
        let piston = rel(target, face);
        if !mc::replaceable(piston) {
            continue;
        }
        let mut extends = dirs.to_vec();
        extends.sort_by(|a, b| dist_sqr(eye, center(rel(piston, *b))).total_cmp(&dist_sqr(eye, center(rel(piston, *a)))));
        for extend in extends {
            if !mc::stone_pushable(piston, extend) || !mc::replaceable(rel(piston, extend)) {
                continue;
            }
            for torch in by_distance(&HORIZONTAL, eye, piston).into_iter().map(|d| rel(piston, d)) {
                if torch == rel(piston, extend) || !mc::replaceable(torch) {
                    continue;
                }
                for support in [None, Some(below(torch))] {
                    let a = Approach { mode, target, piston, extend, torch, support };
                    match a.quality() {
                        Some(0) => return Some(a),
                        Some(q) if candidates[q].is_none() => candidates[q] = Some(a),
                        _ => {}
                    }
                }
            }
        }
    }
    candidates.into_iter().flatten().next()
}

/// Puts the support and the torch down.
pub fn place_torch(a: &Approach) -> flow::Reached {
    if let Some(s) = a.support {
        placer::place(s, &support_block())?;
    }
    placer::place(a.torch, TORCH)
}
