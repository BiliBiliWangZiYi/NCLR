fn sbp_cancel_use(world: &RemoteInputWorld<'_, '_>) -> ::core::ops::ControlFlow<()> {
    // if (!FastPlaceData.isEnabled()) return; ci.cancel();
    if mod_smartblockplacement::is_enabled(Some(world.0.creative)) {
        mod_smartblockplacement::cancel_handle_keybinds();
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
