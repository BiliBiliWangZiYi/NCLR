fn pick_cursor(original: Result<()>, game: &mut Game<'_>) -> Result<()> {
    use horizon_client::widgets::Cursor;
    use ::mod_cursors_extended::Shape;
    if game.captured || !game.settings.allow_cursor_changes {
        ::mod_cursors_extended::forget();
        return original;
    }
    let asked = match game.cursor_icon {
        Cursor::Arrow => Shape::Default,
        Cursor::PointingHand => Shape::PointingHand,
        Cursor::Ibeam => Shape::Ibeam,
        Cursor::NotAllowed => Shape::NotAllowed,
        Cursor::ResizeNs => Shape::ResizeNs,
        Cursor::ResizeEw => Shape::ResizeEw,
        Cursor::ResizeAll => Shape::ResizeAll,
        Cursor::Crosshair => Shape::Crosshair,
    };
    let shape = ::mod_cursors_extended::choose(asked, game.carried.is_some());
    if let Some(window) = &game.window {
        ::mod_cursors_extended::show(shape, |images| {
            if let Some(cursor) = images
                .downcast_ref::<Vec<winit::window::CustomCursor>>()
                .and_then(|images| images.get(shape as usize))
            {
                window.set_cursor(cursor.clone());
            }
        });
    }
    original
}
