//! The editor's windows. Each lives in a file of its own; [`all`] lists them in the order of the
//! Window menu. A package with a window adds its line here; one that is not docked says
//! `floats`.
mod active;
pub mod blueprints;
mod clipboard;
mod history;
pub mod image;
mod inventory;
pub mod keybinds;
pub mod masks;
pub mod materials;
pub mod palette;
mod style;
mod target;
mod world;

pub fn all() -> Vec<Box<dyn crate::api::Panel>> {
    vec![
        Box::new(clipboard::Held::default()),
        Box::new(target::Target),
        Box::new(palette::Palette::default()),
        Box::new(inventory::Inventory),
        Box::new(active::Active),
        Box::new(history::Past),
        Box::new(blueprints::Browser::default()),
        Box::new(world::Properties::default()),
        Box::new(materials::Materials::default()),
        Box::new(masks::Masks::default()),
        Box::new(crate::tools::custom::window::Tools::default()),
        Box::new(keybinds::Keybinds::default()),
        Box::new(style::Style),
        Box::<crate::entities::windows::Create>::default(),
        Box::<crate::entities::windows::Edit>::default(),
        Box::new(crate::placement::PlacementPanel),
        Box::new(crate::tools::select::popup::SelectionPopup),
        Box::new(crate::world::journal::Interrupted),
    ]
}
