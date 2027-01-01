// `ClientPlayerInteractionManagerMixin.clientSidePickBlock`.
fn tm_client_pick(this: &mut Game<'_>, block: &mut Option<BlockPos>, entity: &mut Option<EntityRef>, canceled: &mut bool) -> ::core::ops::ControlFlow<()> {
    if let Some(any) = crate::game::client_tick::tweakermore_more::extended(this) {
        (*block, *entity) = (None, Some(any));
    }
    if crate::game::client_tick::tweakermore_more::pick(this, *block, *entity) {
        *canceled = true;
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
