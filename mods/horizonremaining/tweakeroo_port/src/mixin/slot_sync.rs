// `shouldSkipSlotSync` (`slotSyncWorkaround`): while the clicking keys run, the server's word on
// the held stacks is not taken.
fn tw_slot_sync(game: &Game<'_>, container: i32, slot: i32) -> ::core::ops::ControlFlow<()> {
    use mod_tweakeroo_port::{flags, options::tw};
    let held = slot == 45 || slot - 36 == game.selected as i32;
    let skip = flags::bool("slotSyncWorkaround")
        && !flags::tweak(tw::PICK_BEFORE_PLACE)
        && container == 0
        && held
        && (game.keys.held(Action::Use)
            && (flags::bool("slotSyncWorkaroundAlways")
                || flags::tweak(tw::FAST_BLOCK_PLACEMENT)
                || flags::tweak(tw::FAST_RIGHT_CLICK))
            || game.keys.held(Action::Attack) && flags::tweak(tw::FAST_LEFT_CLICK));
    if skip {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
