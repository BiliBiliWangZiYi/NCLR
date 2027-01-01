fn click_guard(game: &mut Game<'_>, local: (f32, f32)) -> ::core::ops::ControlFlow<bool> {
    let Some(m) = game.station.as_mut().and_then(|s| s.merchant.as_mut()) else {
        return ::core::ops::ControlFlow::Break(false);
    };
    let real = m.session.offers.len();
    let total = crate::game::trading::vt_state::total_rows(real);
    if on_scroller(local, total) {
        m.dragging = true;
        return ::core::ops::ControlFlow::Break(true);
    }
    for i in 0..7 {
        let (x, y) = (5.0 + SHIFT, 18.0 + 20.0 * i as f32);
        if local.0 >= x
            && local.0 < x + 88.0
            && local.1 >= y
            && local.1 < y + 20.0
            && i + m.scroll < total
        {
            if i + m.scroll >= real {
                return ::core::ops::ControlFlow::Break(false);
            }
            break;
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
