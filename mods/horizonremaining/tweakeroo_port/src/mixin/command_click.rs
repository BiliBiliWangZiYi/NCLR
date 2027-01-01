fn tw_command_click(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    if tw_command_fields_tweakeroo::click(game) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
