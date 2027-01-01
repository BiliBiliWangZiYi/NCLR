fn make_cursors(game: &Game<'_>, event_loop: &dyn EventLoopCtl) {
    if ::mod_cursors_extended::has_images() || game.window.is_none() {
        return;
    }
    // SAFETY: outside tests `EventLoopCtl` is implemented by winit's `ActiveEventLoop` and by
    // `HeadlessLoop`, which only runs a game that never opens a window. This one has a window,
    // so the reference is to winit's loop.
    let event_loop = unsafe {
        &*::core::ptr::from_ref(event_loop).cast::<winit::event_loop::ActiveEventLoop>()
    };
    let images = ::mod_cursors_extended::IMAGES
        .iter()
        .map(|image| {
            let source = winit::window::CustomCursor::from_rgba(
                image.rgba.to_vec(),
                image.size,
                image.size,
                image.hotspot[0],
                image.hotspot[1],
            )
            .expect("the cursor images are well formed");
            event_loop.create_custom_cursor(source)
        })
        .collect::<Vec<winit::window::CustomCursor>>();
    ::mod_cursors_extended::keep_images(::std::boxed::Box::new(images));
}
