// When the level (or the distance cap) changed, and on the first frame: the settings switch to
// the boost's values or back to the player's. Then the world's resolution for this frame. The
// player's Resolution Scale setting is never written.
fn perf_boost_frame(game: &mut Game<'_>, elapsed: Duration) {
    use crate::game::frame_autotune;
    use ::mod_perf_boost::{
        ID, NAME, config, state,
        state::{Frame, Resolution},
        store,
        values::{self, Values},
    };
    use horizon_client::graphics::{EntityCullingMode, FILE, LeafCullingMode, Upscaling};

    if !game.options.execution_role.is_client() || game.options.split_guest {
        return;
    }
    let on = game.on(ID);
    if !on {
        // The page can change while the mod is off, and doesn't tell it.
        state::with(|s| s.forget_config());
    } else if !state::with(|s| s.has_config())
        && let Some(level) = game
            .setting(ID, "level")
            .and_then(|stored| config::migrated_level(&stored))
    {
        game.set_setting(ID, "level", &level);
    }
    let cfg = if on {
        state::with(|s| s.config(|key| game.setting(ID, key)))
    } else {
        config::Config::default()
    };

    if let Some(to) = state::with(|s| s.switch_to(cfg, on)) {
        let dir = game.instance_dir().join(store::DIR);
        let s = &game.settings;
        let g = &s.horizon;
        let current = Values {
            render_distance: s.render_distance,
            simulation_distance: s.simulation_distance,
            entity_distance: s.entity_distance,
            particles: s.particles,
            clouds: s.clouds.clone(),
            entity_shadows: s.entity_shadows,
            biome_blend: s.biome_blend,
            weather_radius: s.weather_radius,
            improved_transparency: s.improved_transparency,
            entity_culling: g.entity_culling.name().into(),
            leaf_culling: g.leaf_culling.name().into(),
            fxaa: g.fxaa,
            taa: g.taa,
            translucent_batching: g.translucent_batching,
        };
        match store::begin(&dir, to, g.upscaling != Upscaling::Native, &current) {
            Err(e) => state::with(|s| {
                s.note(format!(
                    "{NAME}: your settings were left as they are, its files in {} failed: {e}",
                    store::DIR
                ));
            }),
            Ok(mut plan) => {
                let v = &mut plan.values;
                // 4x MSAA replaces both: the game never has them on together.
                if g.msaa4x {
                    (v.fxaa, v.taa) = (false, false);
                }
                let changes = values::changes(&current, v);
                let mut saved = true;
                if !changes.is_empty() {
                    let s = &mut game.settings;
                    s.render_distance = v.render_distance;
                    s.simulation_distance = v.simulation_distance;
                    s.entity_distance = v.entity_distance;
                    s.particles = v.particles;
                    s.clouds = v.clouds.clone();
                    s.entity_shadows = v.entity_shadows;
                    s.biome_blend = v.biome_blend;
                    s.weather_radius = v.weather_radius;
                    s.improved_transparency = v.improved_transparency;
                    let g = &mut s.horizon;
                    if let Some(mode) = EntityCullingMode::ALL
                        .into_iter()
                        .find(|m| m.name() == v.entity_culling)
                    {
                        g.entity_culling = mode;
                    }
                    if let Some(mode) = LeafCullingMode::ALL
                        .into_iter()
                        .find(|m| m.name() == v.leaf_culling)
                    {
                        g.leaf_culling = mode;
                    }
                    g.fxaa = v.fxaa;
                    g.taa = v.taa;
                    g.translucent_batching = v.translucent_batching;
                    // `save` reports nothing: the record is only settled once the files are seen
                    // to hold the settings.
                    let path = crate::game::Game::options_path();
                    s.save(&path);
                    let holds = |path: &::std::path::Path, text: String| {
                        ::std::fs::read_to_string(path).is_ok_and(|t| t == text)
                    };
                    saved = holds(&path, s.serialize())
                        && holds(&path.with_file_name(FILE), s.horizon.serialize());
                    game.apply_settings();
                    state::with(|s| {
                        s.note(format!(
                            "{NAME}: {}: {}",
                            to.level.label(),
                            changes.join(", ")
                        ));
                        if current.translucent_batching != plan.values.translucent_batching {
                            s.note(format!(
                                "{NAME}: translucent batching takes effect at the next start"
                            ));
                        }
                    });
                }
                if !saved {
                    state::with(|s| {
                        s.note(format!("{NAME}: the game could not save its settings"));
                    });
                } else if let Err(e) = store::finish(&dir, &plan) {
                    state::with(|s| s.note(format!("{NAME}: {}: {e}", store::DIR)));
                }
            }
        }
    }

    let in_world = game.title.is_none() && game.player.is_some();
    let frame = Frame {
        ms: elapsed.as_secs_f32() * 1000.0,
        gpu_percent: game.gpu_utilization,
        max_fps: game.settings.max_fps,
        base: game.settings.horizon.resolution_scale,
        playing: in_world && game.screen == Screen::Playing,
        taken: game.settings.horizon.dynamic_resolution || game.export.is_some(),
    };
    let own = frame_autotune::world_scale(&game.settings.horizon, &game.dynamic_resolution);
    let resolution = state::with(|s| s.resolution(cfg, on, frame));
    let scale = match resolution {
        Resolution::Boost(scale) => scale,
        Resolution::Own | Resolution::Unchanged => own,
    };
    // Every frame while it is the boost's: applying any setting puts the player's own back.
    if resolution != Resolution::Unchanged
        && let Some(renderer) = game.renderer.as_mut()
    {
        frame_autotune::apply_world_post(renderer, &game.settings.horizon, scale);
    }

    if !in_world {
        return;
    }
    if state::with(|s| s.take_status()) {
        let (fps, _, low) = game.frame_reading();
        let s = &game.settings;
        let dynamic = match (s.horizon.dynamic_resolution, cfg.dynamic_resolution) {
            (true, _) => "left to the game's own",
            (false, true) => "on",
            (false, false) => "off",
        };
        let lines = [
            format!(
                "{NAME}: {} · {fps} FPS (1% low {low}) · world resolution {scale}% · \
                 GPU busy {:.0}% of CPU time",
                cfg.switch.level.label(),
                game.gpu_utilization
            ),
            format!(
                "Render distance {} · simulation {} · dynamic resolution {dynamic} \
                 (target {} FPS, lowest {}%)",
                s.render_distance, s.simulation_distance, cfg.target_fps, cfg.min_scale
            ),
        ];
        state::with(|s| lines.into_iter().for_each(|line| s.note(line)));
    }
    for note in state::with(|s| s.take_notes()) {
        game.chat_line(horizon_client::text::Text::literal(note));
    }
}
