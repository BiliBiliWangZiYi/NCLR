// clientEntityTargetingSelectAll: the UUID suggested in a command, of any entity under the crosshair.
fn tm_suggested_uuid(this: &Game<'_>) -> ::core::ops::ControlFlow<Option<String>> {
    match crate::game::client_tick::tweakermore_more::extended_uuid(this) {
        Some(uuid) => ::core::ops::ControlFlow::Break(Some(uuid)),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
