//! Inventory drag/scroll controls. The current WASM API lacks required menu queries.
use mod_api::{ClientHost, MenuRef};
#[derive(Default)]
pub struct TweaksState { _private: () }
impl TweaksState {
    pub fn reset(&mut self) {}
    pub fn on_press(&mut self, _host: &mut dyn ClientHost, _menu: MenuRef, _right: bool, _shift: bool) -> bool { false }
    pub fn on_drag(&mut self, _host: &mut dyn ClientHost, _menu: MenuRef, _shift: bool) -> bool { false }
    pub fn on_release(&mut self, _button: i32) -> bool { false }
    pub fn on_scroll(&mut self, _host: &mut dyn ClientHost, _menu: MenuRef, _delta_y: f64) -> bool { false }
}
