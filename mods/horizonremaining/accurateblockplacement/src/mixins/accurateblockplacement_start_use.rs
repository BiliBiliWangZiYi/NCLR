fn abp_start_use() -> ::core::ops::ControlFlow<()> {
    // if (AccurateBlockPlacementMod.disableNormalItemUse) info.cancel();
    if mod_accurateblockplacement::normal_item_use_disabled() {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
