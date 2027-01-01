// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The floor under the player as it breaks: the pieces fall ahead into space, and come back
//! together when the player does.
use super::{
    fnr_dreams_fx::Vertex,
    fnr_dreams_mesh as mesh,
    fnr_dreams_mth::{self as mth, Dice, lerp, smooth},
};
use glam::{Quat, Vec3};
use mod_dreamsmenu::audio::effects;
use std::{collections::HashMap, f32::consts::{PI, TAU}};

/// A block of the floor.
#[derive(Clone)]
pub struct Tile {
    pub at: [i32; 3],
    /// Its texture's place in the atlas, and the colour over it.
    pub uv: [f32; 4],
    pub tint: [f32; 3],
    /// A carpet.
    pub thin: bool,
    /// The name of its sounds.
    pub sounds: String,
}

struct Piece {
    home: Vec3,
    at: Vec3,
    speed: Vec3,
    from: Vec3,
    axis: Vec3,
    angle: f32,
    spin: f32,
    delay: f32,
    half: f32,
    uv: [f32; 4],
    tint: [f32; 3],
}

/// How long a piece takes back to its place.
const HOMING: f32 = 0.9;
/// Full skylight makes the scene's shader glow; in this colour it's as bright as the player.
const IN_SPACE: f32 = 0.6476;

pub struct Debris {
    pieces: Vec<Piece>,
    /// Sounds still to be heard, by when.
    due: Vec<(f32, String, Vec3)>,
    /// Since when they come back together.
    gathers: Option<f32>,
    time: f32,
    dice: Dice,
}

impl Debris {
    pub fn new() -> Self {
        Self { pieces: Vec::new(), due: Vec::new(), gathers: None, time: 0.0, dice: Dice::new() }
    }

    pub fn shatter(&mut self, tiles: &[Tile], middle: Vec3) {
        let dice = &mut self.dice;
        for tile in tiles {
            let at = Vec3::from(tile.at.map(|v| v as f32));
            let (layers, half) = if tile.thin { (1, 0.12) } else { (2, 0.25) };
            let [u0, v0, u1, v1] = tile.uv;
            let [du, dv] = [(u1 - u0) / 2.0, (v1 - v0) / 2.0];
            for i in 0..4 * layers {
                let [ix, iz, iy] = [i & 1, i >> 1 & 1, i >> 2].map(|v| v as f32);
                let up = if tile.thin { 0.031_25 } else { 0.25 + iy * 0.5 };
                let home = at + Vec3::new(0.25 + ix * 0.5, up, 0.25 + iz * 0.5);
                let mut jolt = |by: f32| (dice.float() - 0.5) * by;
                let axis = Vec3::new(jolt(1.0), jolt(1.0), jolt(1.0)).normalize_or(Vec3::Y);
                let out = home - middle;
                self.pieces.push(Piece {
                    home,
                    at: home,
                    speed: Vec3::new(out.x * 0.9 + jolt(0.8), 2.0 + jolt(1.6), out.z * 0.9 + jolt(0.8)),
                    from: home,
                    axis,
                    angle: 0.0,
                    spin: jolt(12.0),
                    delay: 0.0,
                    half,
                    uv: [u0 + ix * du, v0 + iz * dv, u0 + (ix + 1.0) * du, v0 + (iz + 1.0) * dv],
                    tint: tile.tint,
                });
            }
        }
    }

    /// A few of the blocks are heard breaking, one after the other and each kind at least once.
    pub fn sound(&mut self, tiles: &[Tile]) {
        let dice = &mut self.dice;
        let mut left: Vec<&Tile> = tiles.iter().collect();
        let mut picked: Vec<&Tile> = Vec::new();
        let most = 4 + dice.below(3);
        while !left.is_empty() && picked.len() < most {
            let fresh: Vec<_> = (0..left.len()).filter(|&i| picked.iter().all(|p| p.sounds != left[i].sounds)).collect();
            let i = if fresh.is_empty() { dice.below(left.len()) } else { fresh[dice.below(fresh.len())] };
            picked.push(left.swap_remove(i));
        }
        let mut at = self.time + dice.between(0.0, 0.07);
        for tile in picked {
            self.due.push((at, tile.sounds.clone(), Vec3::from(tile.at.map(|v| v as f32 + 0.5))));
            at += dice.between(0.11, 0.28);
        }
    }

    pub fn gather(&mut self, around: Vec3, seconds: f32) {
        self.gathers = Some(0.0);
        let dice = &mut self.dice;
        for piece in &mut self.pieces {
            piece.from = around + Vec3::new(dice.between(-3.0, 3.0), dice.between(-4.0, 0.0), dice.between(-3.0, 3.0));
            piece.delay = dice.float() * seconds * 0.35;
        }
    }

    pub fn is_gathering(&self) -> bool {
        self.gathers.is_some()
    }

    /// Whether they are all back.
    pub fn is_whole(&self) -> bool {
        self.gathers.is_some_and(|time| self.pieces.iter().all(|p| time >= p.delay + HOMING))
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        let time = self.time;
        self.due.retain(|(at, sounds, place)| {
            let waits = *at > time;
            if !waits {
                effects::block_break(sounds, place.to_array());
            }
            waits
        });
        if let Some(since) = &mut self.gathers {
            *since += dt;
        }
        for piece in &mut self.pieces {
            if let Some(since) = self.gathers {
                let t = ((since - piece.delay) / HOMING).clamp(0.0, 1.0);
                let back = 1.0 - (1.0 - t).powi(3);
                piece.at = piece.from.lerp(piece.home, back) + Vec3::Y * (mth::sin(t * PI) * 0.8);
                piece.angle = (1.0 - back) * piece.spin * 2.0;
            } else {
                piece.speed.y -= 9.0 * dt;
                piece.speed *= (-0.15 * dt).exp();
                piece.at += piece.speed * dt;
                piece.angle = (piece.angle + piece.spin * dt) % TAU;
            }
        }
    }

    /// The pieces seen from `eye`; `light` is what the scene's lamps give each place.
    pub fn draw(&self, eye: Vec3, light: &HashMap<[i32; 3], u8>) -> Vec<Vertex> {
        let mut out = Vec::new();
        for piece in &self.pieces {
            if self.gathers.is_none() && piece.at.y < eye.y - 60.0 {
                continue;
            }
            // Small beside the camera, so none fills the picture.
            let half = piece.half * smooth((piece.at.distance(eye) - 1.5) / 3.0);
            if half <= 0.0 {
                continue;
            }
            let (lit, bright) = if piece.at.y < -1.5 {
                ([11 << 4, 15 << 4], IN_SPACE)
            } else {
                let place = (piece.at + Vec3::Y * 0.5).floor().as_ivec3().to_array();
                ([i16::from(light.get(&place).copied().unwrap_or(0)) << 4, 0], 1.0)
            };
            piece.draw(half, lit, bright, &mut out);
        }
        out
    }
}

impl Piece {
    fn draw(&self, half: f32, light: [i16; 2], bright: f32, out: &mut Vec<Vertex>) {
        let turn = Quat::from_axis_angle(self.axis, self.angle);
        let [u0, v0, u1, v1] = self.uv;
        for (d, way) in mesh::DIRS.iter().enumerate() {
            let normal = turn * Vec3::from(way.map(|v| v as f32));
            let shade = (0.66 + 0.34 * normal.y + 0.08 * normal.z).clamp(0.42, 1.0);
            let [r, g, b] = self.tint.map(|c| (c * shade * bright * 255.0) as u8);
            let [nx, ny, nz] = normal.to_array().map(|n| (n * 127.0) as i8);
            let uvs = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
            out.extend(mesh::corners(d, [-half; 3], [half; 3]).into_iter().zip(uvs).map(|(corner, [s, t])| Vertex {
                pos: (self.at + turn * Vec3::from(corner)).to_array(),
                color: [r, g, b, 255],
                uv: [lerp(s, u0, u1), lerp(t, v0, v1)],
                light,
                normal: [nx, ny, nz, 0],
            }));
        }
    }
}
