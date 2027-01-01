//! The parts of TweakerMore that patch Tweakeroo (`tweakeroo::link`); without it nothing is done.
use mod_api::ClientHost;

/// Once a client tick.
#[allow(unused_variables)]
pub fn tick(host: &dyn ClientHost) {
    #[cfg(feature = "tweakeroo")]
    if installed(host) {
        tweakeroo::link::install(tweakeroo::link::Hooks {
            restock_allowed,
            ender_chest_preview: || crate::flags::on("mlShulkerBoxPreviewSupportEnderChest"),
            ender_chest: |host| crate::syncer::ender_chest(host, host.local_player()?.entity().id() as i32),
            look_at_block: crate::syncer::sync_inventory,
        });
    }
}

/// `dataSyncer.handleBlockEntityData` of Tweakeroo's preview
#[allow(unused_variables)]
pub fn preview_data(pos: [i32; 3], data: mod_api::Compound) {
    #[cfg(feature = "tweakeroo")]
    tweakeroo::link::block_entity_data(pos, data);
}

/// `TweakerooAccess.getFreecamEntity`: where the free camera's feet are.
#[allow(unused_variables)]
pub fn free_camera(host: &dyn ClientHost) -> Option<[f64; 3]> {
    #[cfg(feature = "tweakeroo")]
    if installed(host) {
        return tweakeroo::link::free_camera();
    }
    None
}

#[allow(unused_variables)]
pub fn move_free_camera(host: &dyn ClientHost, to: [f64; 3]) {
    #[cfg(feature = "tweakeroo")]
    if installed(host) {
        tweakeroo::link::move_free_camera(to);
    }
}

#[cfg(feature = "tweakeroo")]
fn installed(host: &dyn ClientHost) -> bool {
    mod_api::prelude::LevelsHost::is_loaded(host, "tweakeroo")
}

/// `HAND_RESTORE_RESTRICTION.isAllowed`
#[cfg(feature = "tweakeroo")]
fn restock_allowed(id: &str) -> bool {
    use crate::flags;
    let listed = |name: &str| flags::list(name).iter().any(|e| e == id || format!("minecraft:{e}") == id);
    match flags::string("handRestockListType").to_lowercase().as_str() {
        "blacklist" => !listed("handRestockBlackList"),
        "whitelist" => listed("handRestockWhiteList"),
        _ => true,
    }
}

/// MiniHUD's side (`minihud/src`, an optional dependency on this mod): what its patched places ask.
pub mod minihud {
    use crate::flags::on;
    /// `minihudDisableLightOverlaySpawnCheck`: a light number wherever the block itself does not conduct redstone
    /// and the one below is neither air nor a liquid (`OverlayRendererLightLevel.canSpawnAt`).
    pub fn simple_spawn_check() -> bool {
        on("minihudDisableLightOverlaySpawnCheck")
    }
    /// `minihudHideIfChatScreenOpened`: nothing of `onRenderGameOverlayPost` while the chat is open.
    pub fn hide_on_chat() -> bool {
        on("minihudHideIfChatScreenOpened")
    }
    /// serverDataSyncer: asks the server for the block entity the line or the preview is about (both halves of a double
    /// chest) and gives what is known of it.
    pub fn synced_block(pos: [i32; 3]) -> Option<mod_api::Compound> {
        crate::syncer::sync_inventory(pos);
        crate::syncer::block(pos)
    }
    /// `EnderChestItemFetcherMixin`: the own ender chest on a server; `None` without permission or with the option off.
    pub fn ender_chest(host: &dyn mod_api::ClientHost) -> Option<Vec<(i32, mod_api::ItemStack)>> {
        crate::syncer::ender_chest(host, host.local_player()?.entity().id() as i32)
    }
    /// `mlShulkerBoxPreviewSupportEnderChest`
    pub fn ender_chest_preview() -> bool {
        on("mlShulkerBoxPreviewSupportEnderChest")
    }
}
