// `FabricDebugMixin` + `DebugMixin`: while BetterF3 is on, vanilla's debug entries do not run. What
// the modules read from the game is collected here instead, from the sources Horizon's own entries use.
fn debug_lines(game: &Game<'_>, framebuffer: [i32; 2]) -> ::core::ops::ControlFlow<()> {
    use mod_betterf3_port::data::{GameData, Target};
    if !mod_betterf3_port::takes_over() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let settings = &game.settings;
    let server = game.server_debug(true, false);
    let side = (settings.render_distance * 2 + 1) as usize;
    let range = game.remote.as_ref().map_or(settings.render_distance, |r| r.view_distance);
    let cache = (2 * (range.max(2) + 3) + 1) as usize;
    let mut g = GameData {
        overlay: game.debug,
        screen_ok: matches!(game.screen, crate::game::Screen::Playing | crate::game::Screen::Chat),
        render_distance: settings.render_distance,
        graphics_preset: settings.graphics_preset.clone(),
        clouds: settings.clouds.clone(),
        biome_blend: settings.biome_blend,
        max_fps: settings.max_fps,
        vsync: settings.vsync,
        post_effects: game.requested_post_effects().iter().map(ToString::to_string).collect(),
        integrated: game.integrated.is_some(),
        tick_ms: game.integrated.as_ref().map_or(game.debug_charts.smoothed_tick_ms, |s| s.smoothed_tick_ms()),
        packets: game.debug_charts.packet_rates,
        sprinting: game.clock.sprinting(),
        stepping: game.clock.stepping(),
        frozen: game.clock.frozen(),
        total_sections: side * side * (game.world.layout().height() / 16) as usize,
        pending_sections: game.streaming.pending() as usize,
        chunk_cache: cache * cache,
        loaded_chunks: game.world.chunks.len(),
        forced_chunks: game.streaming.forced.len(),
        server_chunks_line: server.as_ref().and_then(|s| s.chunks.as_ref()).map(|(loaded, rest)| format!("Chunks[S] W: {loaded} E: {rest}")),
        spawn_line: server.as_ref().and_then(|s| s.spawn_counts).map(|(chunks, counts)| {
            counts.iter().fold(chunks.to_string(), |line, n| format!("{line},{n}"))
        }),
        entities_rendered: game.rendered_mobs.get(),
        entities_total: game.debug_entity_count(),
        particles: game.particles.len(),
        sounds: {
            let used = game.audio.engine.used_channels();
            [
                used[0],
                horizon_client::sound_engine::STATIC_CHANNELS,
                used[1],
                horizon_client::sound_engine::STREAMING_CHANNELS,
            ]
        },
        mood: game.ambience.moodiness,
        fps_chart: game.debug_charts.fps,
        network_chart: game.debug_charts.network,
        dimension: game.dim.id().to_string(),
        day_time: game.world.day_time,
        memory: horizon_client::debug_overlay::ProcessMemory::read().map(|m| [m.used, m.allocated, m.max]),
        framebuffer,
        gpu_utilization: game.gpu_utilization,
        target_entity: game.debug_crosshair_entity().map(|(kind, _)| kind),
        ..GameData::default()
    };
    if let Some(r) = game.renderer.as_ref() {
        g.rendered_sections = r.drawn_sections;
        g.cpu = mod_betterf3_port::data::cpu(|| horizon_client::crash::cpu().to_string());
        let info = &r.info;
        g.vendor = if info.vendor == 0 && info.backend == wgpu::Backend::Metal {
            "Apple".into()
        } else {
            horizon_client::debug_overlay::vendor_name(info.vendor).to_string()
        };
        g.gpu = info.name.clone();
        g.graphics_api = format!("{:?}", info.backend);
        g.gpu_driver = format!("{} {}", info.driver, info.driver_info).trim().lines().next().unwrap_or("").to_owned();
    }
    if let Some([x, y, z]) = game.debug_feet() {
        g.chunk_loaded = game.world.loaded(x, z);
        let light = game.world.light(x, y, z);
        g.sky_light = light >> 4;
        g.block_light = light & 15;
        if g.chunk_loaded {
            // `ChunkAccess.getHeight`: the highest block itself, one under the first free one.
            use horizon_world::heightmap::HeightmapType as H;
            g.heights = [H::WorldSurface, H::MotionBlocking, H::MotionBlockingNoLeaves]
                .map(|kind| game.column_height(kind, x, z) - 1);
        }
        g.server_heights = server.as_ref().and_then(|s| s.heights).map(|h| h.map(|y| y - 1));
        if y >= game.world.bottom_y() && y < game.world.top_y() {
            if let Some(chunk) = game.world.chunks.get(&(x >> 4, z >> 4))
                && let Some(biome) = game.res.biomes().list.get(chunk.biome(x, y, z) as usize)
            {
                g.biome = biome.name.to_string();
            }
            g.difficulty = if game.integrated.is_some() {
                server.as_ref().and_then(|s| s.difficulty)
            } else {
                Some(game.local_difficulty([f64::from(x), f64::from(y), f64::from(z)]).effective)
            };
        }
    }
    let tags_of = |tags, id: &str| horizon_client::debug_overlay::tag_lines(tags, id);
    if let Some(pos) = game.debug_block_hit()
        && let Some(state) = game.pack.assets.registry.state(game.world.block(pos[0], pos[1], pos[2]))
    {
        g.target_block = Some(Target {
            pos,
            id: state.name.to_string(),
            properties: state.properties.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            tags: tags_of(&game.items().block_tags, &state.name),
        });
    }
    if let Some(pos) = game.debug_fluid_hit() {
        let (name, properties) = game.fluid_state(pos);
        g.target_fluid = Some(Target {
            pos,
            tags: tags_of(&game.items().fluid_tags, &name),
            id: name,
            properties: properties.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        });
    }
    mod_betterf3_port::data::set(g);
    ::core::ops::ControlFlow::Break(())
}
