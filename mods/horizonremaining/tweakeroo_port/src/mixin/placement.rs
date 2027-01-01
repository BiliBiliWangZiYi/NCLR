// `MixinMultiPlayerGameMode`: the block and point a use clicks (`onProcessRightClickBlock`).
fn tw_placement(game: &mut Game<'_>, hand: Hand, operation: impl FnOnce(&mut Game<'_>, Hand) -> bool) -> bool {
    /// The accurate placement protocol: the facing goes into the click's x, and the state it asks
    /// for (vanilla's with `PlacementHandler`'s properties) is left for the placement to take.
    fn tw_protocol(
        game: &mut Game<'_>,
        hit: &crate::game::Hit,
        click: ([i32; 3], [i32; 3], [f64; 3]),
        hand: Hand,
    ) -> ([i32; 3], [i32; 3], [f64; 3]) {
        use mod_tweakeroo_port::placement;
        let Some(item) = placement::protocol_item(hand == Hand::Main) else { return click };
        let (pos, face, point) = click;
        let side = horizon_core::geometry::Direction::ALL[placement::face_index(face)];
        let registry = game.pack.assets.registry;
        let input = horizon_world::level::PlaceContext {
            clicked_pos: horizon_core::position::BlockPos::new(pos[0], pos[1], pos[2]),
            face: side,
            hit: horizon_core::geometry::Vec3::new(point[0], point[1], point[2]),
            inside: hit.inside,
            source: horizon_world::level::PlacementSource::Player {
                yaw: game.yaw,
                pitch: game.pitch,
                sneaking: game.remote_shift_down(),
            },
            item: item.clone(),
            can_use_game_master_blocks: game.can_use_game_master_blocks(),
        };
        let vanilla = game.with_level_dry(|behaviours, live, _| {
            let block = behaviours.item_binding(&item)?.block;
            let mut dry = crate::game::remote::dry_level::DryLevel::new(live);
            behaviours.state_for_placement(&mut dry, &mut horizon_world::level::Ticks::default(), block, &input)
        });
        let state = vanilla.and_then(|s| registry.state(s).map(|found| (s, found)));
        let facing = state.as_ref().and_then(|(_, s)| s.properties.get("facing")).map(|f| match f.as_str() {
            "down" => [0, -1, 0],
            "up" => [0, 1, 0],
            "north" => [0, 0, -1],
            "south" => [0, 0, 1],
            "west" => [-1, 0, 0],
            _ => [1, 0, 0],
        });
        let sent = placement::protocol(click, hand == Hand::Main, facing);
        if sent.2[0] == point[0] {
            return sent;
        }
        let Some((mut wanted, found)) = state else { return sent };
        let place = placement::place_of(sent);
        let value = placement::offset_of(sent.2[0], place);
        let Some(definition) = game.pack.block_registries.blocks.get(&found.name) else { return sent };
        let definition: Vec<(String, Vec<String>)> = definition.clone();
        let player = [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]][((game.yaw / 90.0 + 0.5).floor() as i32 & 3) as usize];
        let current = |name: &str| found.properties.get(name).map(|v| v.to_string());
        for (key, value) in placement::protocol_properties(value, &definition, &current, player) {
            if let Some(next) = crate::game::native_hooks::with_property(registry, wanted, &key, &value) {
                // `clientPlacementValidation`: a property the block could not survive with is left out.
                let kept = !mod_tweakeroo_port::flags::bool("clientPlacementValidation")
                    || game.with_level_dry(|behaviours, live, _| {
                        let mut dry = crate::game::remote::dry_level::DryLevel::new(live);
                        let at = horizon_core::position::BlockPos::new(place[0], place[1], place[2]);
                        behaviours.can_survive(&mut dry, &mut horizon_world::level::Ticks::default(), at, next)
                    });
                if kept {
                    wanted = next;
                }
            }
        }
        placement::expect(place, value, &found.name.to_string(), wanted.0);
        sent
    }

    let Some(mut hit) = game.pick().filter(|_| game.forced_hit.is_none()) else {
        return operation(game, hand);
    };
    let original = (hit.pos, hit.face, hit.point);
    let adjusted = mod_tweakeroo_port::placement::adjust(hit.pos, hit.face, hit.point, game.yaw, hand == Hand::Main);
    let Some((pos, face, point)) = adjusted else { return false };
    // `tweakPickBeforePlace`: the block clicked against comes to hand first.
    if mod_tweakeroo_port::placement::pick_first() {
        game.send(horizon_protocol::packets::play::Serverbound::PickItemFromBlock(
            horizon_protocol::packets::play::PickItemFromBlock {
                pos: original.0,
                include_data: false,
            },
        ));
    }
    // Flexible rotation and offset: the player turns for the click.
    let yaw = game.yaw;
    let turned = mod_tweakeroo_port::placement::turn();
    if let Some(turned) = turned {
        game.yaw = turned;
        game.send(horizon_protocol::packets::play::Serverbound::MovePlayerRot(
            horizon_protocol::packets::play::MovePlayerRot { yaw: game.yaw, pitch: game.pitch, flags: 0 },
        ));
    }
    let click = tw_protocol(game, &hit, (pos, face, point), hand);
    let done = if click == (hit.pos, hit.face, hit.point) {
        operation(game, hand)
    } else {
        let mut moved = hit.clone();
        (moved.pos, moved.face, moved.point) = click;
        game.forced_hit = Some(moved);
        let done = operation(game, hand);
        game.forced_hit = None;
        done
    };
    if turned.is_some() {
        game.yaw = yaw;
        game.send(horizon_protocol::packets::play::Serverbound::MovePlayerRot(
            horizon_protocol::packets::play::MovePlayerRot { yaw, pitch: game.pitch, flags: 0 },
        ));
    }
    // `tweakAfterClicker` without the placement protocol: more uses on the block just placed.
    if done && let Some((count, at)) = mod_tweakeroo_port::placement::after_clicks() {
        for _ in 0..count {
            let mut next = hit.clone();
            next.pos = at;
            game.forced_hit = Some(next);
            game.remote_use_item_on(hand);
            game.forced_hit = None;
        }
    }
    if let Some(slot) = mod_tweakeroo_port::placement::placed(done, game.selected) {
        game.selected = slot;
    }
    done
}
