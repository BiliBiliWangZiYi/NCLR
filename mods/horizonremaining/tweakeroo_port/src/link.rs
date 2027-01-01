//! Where TweakerMore, a mod of its own, takes part: the places its mixins patch in Tweakeroo, and its way to the free camera.
use std::sync::OnceLock;

pub struct Hooks {
    /// `HAND_RESTORE_RESTRICTION.isAllowed`, asked with the item's id together with `tweakHandRestock`.
    pub restock_allowed: fn(&str) -> bool,
    /// `mlShulkerBoxPreviewSupportEnderChest`
    pub ender_chest_preview: fn() -> bool,
    /// serverDataSyncer: the own ender chest on a server, `None` when it may not ask.
    pub ender_chest: fn(&dyn mod_api::ClientHost) -> Option<Vec<(i32, mod_api::ItemStack)>>,
    /// serverDataSyncer: the preview shows this block; the answer comes to `block_entity_data`.
    pub look_at_block: fn([i32; 3]),
}
static HOOKS: OnceLock<Hooks> = OnceLock::new();
pub fn install(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}
pub(crate) fn restock_allowed(id: &str) -> bool {
    HOOKS.get().is_none_or(|h| (h.restock_allowed)(id))
}
pub(crate) fn ender_chest_preview() -> bool {
    HOOKS.get().is_some_and(|h| (h.ender_chest_preview)())
}
pub(crate) fn ender_chest(host: &dyn mod_api::ClientHost) -> Option<Vec<(i32, mod_api::ItemStack)>> {
    HOOKS.get().and_then(|h| (h.ender_chest)(host))
}
pub(crate) fn look_at_block(pos: [i32; 3]) {
    if let Some(h) = HOOKS.get() {
        (h.look_at_block)(pos);
    }
}
/// `IDataSyncer.handleBlockEntityData`; the client's own block entity is loaded by the one who asked.
pub fn block_entity_data(pos: [i32; 3], data: mod_api::Compound) {
    crate::servux::sync().put(crate::servux::Key::Block(pos), data, crate::servux::now());
}

/// `CameraEntity` is a standing player; `freecam` keeps its eyes.
const EYES: f64 = 1.62;
/// `TweakerooAccess.getFreecamEntity()`: where the free camera's feet are, None while it is off.
pub fn free_camera() -> Option<[f64; 3]> {
    crate::freecam::place().map(|[x, y, z]| [x, y - EYES, z])
}
/// `freecam.setPos`
pub fn move_free_camera([x, y, z]: [f64; 3]) {
    crate::freecam::set_place([x, y + EYES, z]);
}
