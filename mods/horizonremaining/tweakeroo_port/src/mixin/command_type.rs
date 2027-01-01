fn tw_command_type(typed: &str) -> ::core::ops::ControlFlow<()> {
    if tw_command_fields_tweakeroo::typed(typed) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
