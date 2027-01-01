// tickFreezeAutoReplaceWithUnfreeze, on a server or a world of one's own with the server thread.
fn tm_unfreeze_remote(this: &mut Game<'_>, command: &str) -> ::core::ops::ControlFlow<()> {
    if command == "tick freeze" && ::mod_tweakermore::flags::on("tickFreezeAutoReplaceWithUnfreeze") && this.clock.frozen() {
        this.send_command("tick unfreeze");
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
