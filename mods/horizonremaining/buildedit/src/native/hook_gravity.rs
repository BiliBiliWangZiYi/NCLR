// For Horizon: see the manifest. Without block gravity a due tick of sand and the like does nothing.
fn buildedit_gravity(level: &GameLevel<'_>, state: BlockStateId, handled: &mut bool) {
    use mod_buildedit::editor::server;
    if server::NO_GRAVITY.load(std::sync::atomic::Ordering::Acquire) && server::falls(&level.facts.get(state).name) {
        *handled = true;
    }
}
