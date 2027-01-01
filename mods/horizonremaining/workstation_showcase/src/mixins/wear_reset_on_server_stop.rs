// The anvil-wear rename-only note is per take; a portable station (no block)
// and a no-remote local take never call `anvil_used` to consume it. Clear it
// when a server/world stops and drops its configs, so nothing outlives the
// world whose anvil it described.
fn wear_reset_on_server_stop() {
    crate::game::native_configs::ws_config::reset();
}
