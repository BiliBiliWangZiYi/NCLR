// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Pure-Rust cloud generation and parameter math with zero Horizon dependencies.
//!
//! Every algorithm in this module mirrors upstream Better Clouds 1.15.2 (and Minecraft 26.3's
//! `LegacyRandomSource` / `SimplexNoise` / `NoiseStack`) bit-for-bit where IEEE-754 allows.

pub mod daytime;
pub mod generator;
pub mod hash;
pub mod noise;
pub mod path;
pub mod sampler;
pub mod settings;
pub mod tint;
