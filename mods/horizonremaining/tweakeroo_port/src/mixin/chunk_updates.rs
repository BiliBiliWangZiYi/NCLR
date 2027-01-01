// disableChunkRendering: sections already meshed are not meshed again.
// disableClientLightUpdates: the client works out no light; the server's still arrives.
fn tw_chunk_updates(game: &mut Game<'_>) {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    let chunks = disabled(dis::CHUNK_RENDERING);
    let light = disabled(dis::CLIENT_LIGHT_UPDATES) && game.remote.is_some();
    if !chunks && !light {
        return;
    }
    if light {
        game.world.light_edits.clear();
    }
    let Some(renderer) = game.renderer.as_ref() else {
        return;
    };
    if chunks {
        let columns: Vec<_> = game.world.dirty_sections.columns().collect();
        for ((x, z), mask) in columns {
            let mut at = mask.next_from(0);
            while let Some(i) = at {
                let key = (x, i as i32, z);
                if renderer.has_section(key) {
                    game.world.dirty_sections.remove(key);
                }
                at = mask.next_from(i + 1);
            }
        }
    }
    if light {
        let sections = game.world.layout().sections() as i32;
        game.world.dirty_light.retain(|&(x, z)| !(0..sections).any(|y| renderer.has_section((x, y, z))));
    }
}
