// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
fn dreams_start_input(loading: &mut Loading, event: &WindowEvent) -> ::core::ops::ControlFlow<Result<()>> {
    if fnr_dreams_start::event(loading, event) { ::core::ops::ControlFlow::Break(Ok(())) } else { ::core::ops::ControlFlow::Continue(()) }
}
