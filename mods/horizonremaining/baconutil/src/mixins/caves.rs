fn cave_scan(result: (), game: &Game<'_>) {
    mod_baconutil::install_map_writer(|path, pixels| {
        // Horizon needs the mod ID on the writer thread too
        let _scope = mod_api::content::crash::enter_native_mod(mod_api::content::crash::ModCall {
            id: "baconutil",
            hook: "map_save",
            part: None,
        });
        Game::data_files().write(path, pixels).is_ok()
    });

    // Read the palette directly so we don't call the host for every block
    let private_world = !game.is_multiplayer_server() && !game.has_split_players();
    mod_baconutil::scan_caves(game.dim.id(), private_world, |[chunk_x, chunk_z], y| {
        let chunk = game.world.chunks.get(&(chunk_x, chunk_z))?;
        let facts = game.res.facts();
        Some(mod_baconutil::caves::scan(
            y,
            |x, block_y, z| {
                if block_y < game.world.bottom_y() || block_y >= game.world.top_y() {
                    return 0;
                }
                let state = facts.get(chunk.block(chunk_x * 16 + x, block_y, chunk_z * 16 + z));
                if state.fluid_level > 0 && !state.waterlogged {
                    return if state.name.as_ref() == "minecraft:lava" {
                        4
                    } else {
                        12
                    };
                }
                if state.full_collision || state.legacy_solid {
                    state.map_color.max(1)
                } else {
                    0
                }
            },
            |x, block_y, z| {
                game.world
                    .light(chunk_x * 16 + x, block_y, chunk_z * 16 + z)
            },
        ))
    });
    result
}
