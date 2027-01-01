fn eingabe(
    laden: &mut Loading,
    schleife: &dyn EventLoopCtl,
    event: WindowEvent,
    normal: impl FnOnce(&mut Loading, &dyn EventLoopCtl, WindowEvent) -> Result<()>,
) -> Result<()> {
    use winit::keyboard::{KeyCode, PhysicalKey};
    let haupt = !::mod_better_menu::wahl::aus()
        && laden.gui.is_some()
        && laden
            .menu
            .title
            .as_ref()
            .is_some_and(|t| matches!(t.mode, horizon_client::title::Mode::Main));
    let wartet = haupt && !laden.menu.options_open && laden.menu.win.is_none() && laden.menu.pending.is_none();
    // Die Knöpfe des normalen Menüs sind nicht zu sehen, also darf sie auch niemand treffen.
    let taub = wartet
        && match &event {
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } => true,
            WindowEvent::KeyboardInput { event, .. } => {
                matches!(event.physical_key, PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space | KeyCode::Tab))
            }
            _ => false,
        };
    if taub { Ok(()) } else { normal(laden, schleife, event) }
}
