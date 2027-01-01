fn sbp_skip_attack() -> ::core::ops::ControlFlow<()> {
    // `handleKeybinds` already returned at the cancelled startUseItem.
    if mod_smartblockplacement::take_skip_attack() {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
