fn look_turn(x: f64, y: f64) -> ::core::ops::ControlFlow<()> {
    if tweakeroo_horizon::native_look_turn(x, y) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
