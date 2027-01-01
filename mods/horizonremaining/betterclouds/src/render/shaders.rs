// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Embedded WGSL shader sources for the cloud depth, color, and composite passes.

/// Vertex + depth fragment + color fragment shader (`assets/betterclouds/shaders/clouds.wgsl`).
pub const CLOUDS_WGSL: &str = include_str!("../../assets/betterclouds/shaders/clouds.wgsl");

/// Fullscreen triangle composite shader (`assets/betterclouds/shaders/cloud_composite.wgsl`).
pub const CLOUD_COMPOSITE_WGSL: &str =
    include_str!("../../assets/betterclouds/shaders/cloud_composite.wgsl");
