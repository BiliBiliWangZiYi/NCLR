fn anti_pause() -> ::core::ops::ControlFlow<()> {
    if mod_baconutil::anti_pause() {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
