//! The Operations menu and the file entries of others. Each group lives in a file of its own;
//! [`all`] is the menus' order.
mod analyze;
pub mod blocks;
pub mod files;
pub mod rebuild;
pub mod shade;

pub fn all() -> Vec<Box<dyn crate::api::Operation>> {
    let mut all: Vec<Box<dyn crate::api::Operation>> = vec![Box::<files::Import>::default(), Box::<files::Save>::default(), Box::<files::Table>::default(), Box::<files::Axiom>::default()];
    all.extend(blocks::all());
    all.extend(crate::tools::select::ops::all());
    all
}
