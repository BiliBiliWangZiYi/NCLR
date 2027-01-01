//! Inventory sorting UI for this WASM ABI version.
use mod_api::{ClientHost, DrawContext, ItemStack, MenuRef};

pub const SORT_BUTTON: f32 = 9.0;
#[derive(Clone, Debug)]
pub struct SortButton { pub rect: [f32; 4], pub slots: Vec<usize> }
pub fn is_sortable_container(menu_id: Option<&str>) -> bool {
    match menu_id {
        None | Some("inventory") => true,
        Some(name) => name.starts_with("minecraft:generic_9x") || name == "minecraft:shulker_box",
    }
}
pub fn sort_buttons(_host: &dyn ClientHost, _menu: MenuRef) -> Vec<SortButton> { Vec::new() }
pub fn draw_sort_buttons(_host: &dyn ClientHost, _menu: MenuRef, _mouse: [f32; 2], _draw: &mut dyn DrawContext) {}
pub fn handle_button_press(_host: &mut dyn ClientHost, _menu: MenuRef, _cursor: [f32; 2]) -> bool { false }
pub fn sort_hovered_section(_host: &mut dyn ClientHost, _menu: MenuRef) -> bool { false }
pub fn sort_slots(_host: &mut dyn ClientHost, _menu: MenuRef, _slots: &[usize]) {}
#[allow(dead_code)] fn _keep(_: ItemStack) {}
