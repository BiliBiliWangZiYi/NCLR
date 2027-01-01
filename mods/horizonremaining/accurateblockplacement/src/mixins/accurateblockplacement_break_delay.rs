fn abp_break_delay(value: bool, game: &mut Game<'_>, start: bool) -> bool {
    // continueDestroyBlock only (`start` is startAttack's startDestroyBlock): both places it sets
    // destroyDelay to 5. A delay counting down never stands at 5 after being at 5 or less.
    if !start
        && mod_accurateblockplacement::fast_breaking()
        && let Some(r) = game.remote.as_mut()
        && r.destroy_delay == 5
    {
        r.destroy_delay = 0;
    }
    value
}
