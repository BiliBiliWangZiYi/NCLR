//! The editor's tools, a file each. Each folder has a
//! `mod.rs` that lists its own.
pub mod flat;
pub mod brush;
pub mod build;
pub mod custom;
pub mod keep;
pub mod select;
pub mod surface;
pub mod terrain;

pub fn all() -> Vec<Box<dyn crate::api::Tool>> {
    let entities: Vec<Box<dyn crate::api::Tool>> = vec![Box::<crate::entities::windows::Entities>::default()];
    [select::all(), terrain::all(), build::all(), entities].into_iter().flatten().collect()
}
