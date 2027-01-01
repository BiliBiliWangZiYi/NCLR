// signEditScreenCancelButton: Done moves up to make room.
fn tm_sign_done(w: f32, h: f32) -> ::core::ops::ControlFlow<(f32, f32)> {
    if mod_tweakermore::flags::on("signEditScreenCancelButton") {
        return ::core::ops::ControlFlow::Break(((w.ceil() / 2.0).floor() - 100.0, (h.ceil() / 4.0).floor() + 120.0));
    }
    ::core::ops::ControlFlow::Continue(())
}
