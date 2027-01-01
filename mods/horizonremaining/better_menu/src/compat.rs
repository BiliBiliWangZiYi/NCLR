use mod_api::DrawContext;

/// Compatibility methods used by this mod's source API but absent from this WASM host surface.
pub trait DrawCompat {
    fn focus_target(&mut self, _rect: [f32; 4], _kind: ()) -> bool { true }
    fn sprite_quad(&mut self, _name: &str, _corners: [[f32; 2]; 4], _uv: [[f32; 2]; 4], _tint: Option<u32>) -> bool { false }
}
impl DrawCompat for dyn DrawContext + '_ {}
