//! Tools that paint and shape what is there: painters, sculpting, heightmaps, fluids.
mod biome;
mod click;
mod columns;
mod draw;
mod elevation;
pub mod field;
mod fluid;
mod gradient;
mod heightmap;
mod local;
pub mod materials;
pub mod noise_painter;
mod painter;
pub mod ramp;
mod rock;
mod sculpt;
mod slope;
mod smooth;

pub use biome::blocks as biome_blocks;

use crate::api::Tool;
use crate::tools::brush::Brushed;

pub fn all() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(Brushed::<painter::Painter>::default()),
        Box::new(Brushed::<noise_painter::NoisePainter>::default()),
        Box::new(Brushed::<biome::BiomePainter>::default()),
        Box::new(Brushed::<gradient::GradientPainter>::default()),
        Box::new(Brushed::<draw::Freehand>::default()),
        Box::new(Brushed::<sculpt::Sculpt>::default()),
        Box::new(Brushed::<rock::Rock>::default()),
        Box::new(Brushed::<local::Weld>::default()),
        Box::new(Brushed::<local::Melt>::default()),
        Box::new(click::Clicked::<click::Flood>::default()),
        Box::new(Brushed::<fluid::FluidBall>::default()),
        Box::new(Brushed::<elevation::Elevation>::default()),
        Box::new(Brushed::<slope::Slope>::default()),
        Box::new(Brushed::<smooth::Smooth>::default()),
        Box::new(Brushed::<local::Distort>::default()),
        Box::new(Brushed::<local::Roughen>::default()),
        Box::new(Brushed::<local::Shatter>::default()),
        Box::new(click::Clicked::<click::Extrude>::default()),
        Box::new(Brushed::<local::Blend>::default()),
    ]
}
