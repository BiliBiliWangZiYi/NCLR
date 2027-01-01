// `KeyCallbackHotkeysGeneric` and `commandNearbyPets`: the hotkeys that need the game.
fn tw_requests(game: &mut Game<'_>) {
    use mod_tweakeroo_port::flags;
    crate::game::native_entity_data::tweakeroo_entity::read(game);
    if let Some(id) = mod_tweakeroo_port::maps::wanted() {
        mod_tweakeroo_port::maps::put(crate::game::maps::tweakeroo_maps::decorations(game, id));
    }
    if mod_tweakeroo_port::maps::export_wanted() {
        mod_tweakeroo_port::maps::encoder(crate::game::maps::tweakeroo_maps::png);
        mod_tweakeroo_port::maps::exported(crate::game::maps::tweakeroo_maps::all(game));
    }
    flags::set_fov_setting(game.settings.fov as u32);
    let container = game.screen == crate::game::Screen::Inventory || game.screen == crate::game::Screen::Creative;
    if let Some(scale) = flags::inventory_gui_scale(container, game.settings.gui_scale) {
        game.settings.gui_scale = scale;
    }
    if let Some(scale) = flags::darkness_scale(game.settings.file.double("darknessEffectScale")) {
        game.settings.file.set("darknessEffectScale", horizon_client::options_file::V::Double(scale));
        game.settings.save(&Game::options_path());
    }
    for (slot, button) in flags::take_clicks() {
        game.remote_menu_ops(&[(Some(slot), button, horizon_client::menu::Input::Pickup)]);
    }
    for name in flags::take_requests() {
        match name {
            "copySignText" => {
                let Some(hit) = game.pick() else { continue };
                let pos = (hit.pos[0], hit.pos[1], hit.pos[2]);
                if let Some(BlockEntity::Sign(sign)) = game.world.block_entities.get(&pos) {
                    // `getSlotPlayerIsFacing`.
                    let front = game.facing_sign_front(pos);
                    let lines = if front { &sign.front.lines } else { &sign.back.lines };
                    flags::set_copied_sign(lines.clone());
                    flags::message("Sign text copied".to_owned());
                }
            }
            "toggleGrabCursor" => {
                if game.captured {
                    game.capture(false);
                    flags::message("\u{a7}6Un-focusing\u{a7}f the game (un-grabbing the cursor)".to_owned());
                } else {
                    game.capture(true);
                    flags::message("\u{a7}6Focusing\u{a7}f the game (grabbing the cursor)".to_owned());
                }
            }
            "sitDownNearbyPets" | "standUpNearbyPets" => {
                let sit = name == "sitDownNearbyPets";
                let Some(at) = game.player.as_ref().map(|p| p.position) else { continue };
                let uuid = game.acting_uuid();
                let pets: Vec<i32> = game
                    .mobs
                    .iter()
                    .filter(|m| {
                        horizon_client::mobs::tame::owned_by(m.extra.owner, uuid)
                            && m.extra.sitting_pose != sit
                            && (m.position.x - at.x).abs() <= 6.0
                            && (m.position.y - at.y).abs() <= 6.0
                            && (m.position.z - at.z).abs() <= 6.0
                    })
                    .map(|m| m.id as i32)
                    .collect();
                for id in pets {
                    game.send(horizon_protocol::packets::play::Serverbound::Interact(
                        horizon_protocol::packets::play::Interact { id, hand: 0, location: [0.0; 3], secondary: false },
                    ));
                }
            }
            _ => {}
        }
    }
}
