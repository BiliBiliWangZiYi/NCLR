// The mod's calls into the game: a support module compiled inside the game's `game::remote`
// module (horizon-mod.toml, [[native.module]] "bedrock_miner").
use super::*;
use horizon_core::geometry::Direction;
use horizon_core::position::BlockPos;
use horizon_protocol::packets::play::Serverbound;
use horizon_world::level::{LevelAccess, PlaceContext, PlacementSource, Ticks};
use mod_api::{BlockFace, BlockShapeKind, ClipBlock, ClipFluid};
use mod_bedrock_miner::mc::{self, Dir, Pos, V3};

type P = *mut ();

pub static OPS: mc::Ops = mc::Ops {
    in_level: |g| game(g).player.is_some() && game(g).remote.as_ref().is_some_and(|r| r.has_level()),
    paused: |g| game(g).is_paused(),
    block: |g, [x, y, z]| u32::from(game(g).world.block(x, y, z).0),
    state: bm_state,
    property: bm_property,
    passable: bm_passable,
    clip: bm_clip,
    can_place: bm_can_place,
    torch_survives: bm_torch_survives,
    piston_signal: bm_piston_signal,
    stone_pushable: bm_stone_pushable,
    in_range: |g, p| game(g).within_block_interaction_range(p, 0.0),
    sturdy: bm_sturdy,
    player: bm_player,
    set_velocity: |g, [x, y, z]| {
        if let Some(p) = game(g).player.as_mut() {
            p.velocity = Vec3::new(x, y, z);
        }
    },
    set_sprinting: |g, on| {
        if let Some(p) = game(g).player.as_mut() {
            p.sprinting = on;
        }
    },
    set_look: |g, yaw, pitch| (game(g).yaw, game(g).pitch) = (yaw, pitch),
    send_look: |g, yaw, pitch| {
        let on_ground = game(g).player.as_ref().is_some_and(|p| p.ground.on_ground);
        game(g).send(Serverbound::MovePlayerRot(horizon_protocol::packets::play::MovePlayerRot { yaw, pitch, flags: u8::from(on_ground) }));
    },
    survival: |g| matches!(game(g).mode, horizon_client::command::args::GameMode::Survival),
    digging: bm_digging,
    stack: bm_stack,
    selected: |g| game(g).selected,
    select: |g, slot| game(g).selected = slot,
    sync_selected: |g| game(g).remote_send_carried(),
    own_menu: |g| game(g).remote.as_ref().is_some_and(|r| r.menu.as_ref().is_none()),
    click: bm_click,
    use_offhand_on: |g, pos, face, point| {
        bm_at(game(g), crate::game::Hit { pos, face: mc::STEPS[face], point, inside: false }, |g| g.remote_use_item_on(Hand::Off));
    },
    start_destroy: |g, pos, face| {
        bm_at(game(g), bm_hit(pos, face), |g| g.remote_mining(true));
    },
    continue_destroy: |g, pos, face| {
        bm_at(game(g), bm_hit(pos, face), |g| {
            g.remote_send_carried();
            g.remote_mining(false)
        });
    },
    stop_destroy: |g| {
        if game(g).stop_remote_mining() {
            game(g).mining = None;
        }
    },
    swing: |g| {
        let hand = game(g).hand;
        game(g).try_swing_hand(hand, SwingAnimation::DEFAULT);
        game(g).send(Serverbound::Punch(horizon_protocol::packets::Empty));
    },
    use_key: |g, down| {
        let _ = game(g).set_mapping_down("key.use", down);
    },
    release_using: |g| {
        if game(g).using.is_some() {
            game(g).release_remote_use();
        }
    },
    items: |g| {
        let item = |i: &ItemEntity| mc::Item { id: i.id as u32, pos: xyz(i.position), item: i.stack.item.to_string() };
        game(g).dropped.iter().map(item).collect()
    },
    integrated: |g| game(g).integrated.is_some(),
    remesh: |g, [x, y, z]| {
        game(g).world.mark_block_dirty(x, y, z);
    },
    block_table: bm_block_table,
    translate: bm_translate,
};

fn game<'a>(ptr: P) -> &'a mut Game<'a> {
    // SAFETY: `ptr` is the `Game` a mixin was given (`&mut *self`) for the call it is armed in.
    unsafe { &mut *(ptr as *mut Game<'a>) }
}

/// Runs `f` with the mod's calls going to this game, then says what the mod had to say.
pub fn during<R>(game: &mut Game<'_>, f: impl FnOnce() -> R) -> R {
    let result = mc::during(game as *mut Game<'_> as P, &OPS, f);
    for message in mc::take_messages() {
        match message {
            mc::Message::ActionBar(text) => {
                if !mod_bedrock_miner::show_on_screen(&text) {
                    game.show_action_bar(Text::literal(format!("\u{a7}f{text}\u{a7}r")));
                }
            }
            mc::Message::Chat(text) => game.chat_line(Text::literal(text)),
        }
    }
    result
}

/// Acts on the given block, as the game's own `Game::forced_hit`.
fn bm_at<R>(game: &mut Game<'_>, hit: crate::game::Hit, f: impl FnOnce(&mut Game<'_>) -> R) -> R {
    let before = game.forced_hit.replace(hit);
    let result = f(game);
    game.forced_hit = before;
    result
}

fn bm_hit(pos: Pos, face: Dir) -> crate::game::Hit {
    let step = mc::STEPS[face];
    let point = std::array::from_fn(|i| f64::from(pos[i]) + 0.5 + f64::from(step[i]) * 0.5);
    crate::game::Hit { pos, face: step, point, inside: false }
}

fn xyz(v: Vec3) -> V3 {
    [v.x, v.y, v.z]
}

fn at([x, y, z]: Pos) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn bm_state(g: P, id: u32) -> mc::State {
    let id = BlockStateId(id as _);
    let facts = game(g).res.facts();
    let f = facts.get(id);
    mc::State { id: u32::from(id.0), block: f.name.to_string(), air: facts.is_air(id), hardness: f.hardness, replaceable: f.replaceable }
}

fn bm_property(g: P, id: u32, name: &str) -> Option<String> {
    game(g).res.collision().registry().state(BlockStateId(id as _))?.properties.get(name).map(|v| v.to_string())
}

fn bm_passable(g: P, p: Pos) -> bool {
    let game = game(g);
    let state = game.world.block(p[0], p[1], p[2]);
    game.res.facts().is_air(state) || game.state_shape_boxes(&game.world, &game.be_anims, state, p, BlockShapeKind::Collision).is_empty()
}

fn bm_clip(g: P, from: V3, to: V3) -> Option<Pos> {
    let game = game(g);
    let level = game.native_client_level()?;
    game.level_clip(level, from, to, ClipBlock::Collider, ClipFluid::None).filter(|hit| !hit.miss).map(|hit| hit.block)
}

/// `BlockPlaceContext.canPlace` and `BlockItem.canPlace` with the block's default state.
fn bm_can_place(g: P, p: Pos, block: &str) -> bool {
    let game = game(g);
    let Some(state) = game.res.collision().registry().default_state(block) else { return false };
    let (yaw, pitch, sneaking) = (game.yaw, game.pitch, game.remote_shift_down());
    let ctx = PlaceContext {
        clicked_pos: at(p),
        face: Direction::Up,
        hit: Vec3::new(f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5),
        inside: false,
        source: PlacementSource::Player { yaw, pitch, sneaking },
        item: block.to_string(),
        can_use_game_master_blocks: false,
    };
    // `BlockItem.canPlace` tests the position the context replaces: the clicked one, or the one above.
    let target = if game.res.facts().get(game.world.block(p[0], p[1], p[2])).replaceable { ctx.clicked_pos } else { at(mc::rel(p, mc::UP)) };
    game.with_level(|b, level, _| {
        let mut level = super::dry_level::DryLevel::new(level);
        b.can_survive(&mut level, &mut Ticks::default(), target, state) && level.is_unobstructed(target, state)
    })
}

fn bm_torch_survives(g: P, p: Pos) -> bool {
    let game = game(g);
    let registry = game.res.collision().registry();
    let mut states: Vec<BlockStateId> = registry.default_state("minecraft:redstone_torch").into_iter().collect();
    for facing in ["north", "east", "south", "west"] {
        states.extend(registry.id_by_properties("minecraft:redstone_wall_torch", &[("facing", facing), ("lit", "true")]));
    }
    game.with_level(|b, level, _| {
        let mut level = super::dry_level::DryLevel::new(level);
        states.iter().any(|s| b.can_survive(&mut level, &mut Ticks::default(), at(p), *s))
    })
}

fn bm_piston_signal(g: P, p: Pos, push: Dir) -> bool {
    game(g).with_level(|b, level, ticks| {
        let signals = b.signals(&*level, &*ticks);
        let has = |p: Pos, d: Dir| signals.has_signal(at(p), Direction::ALL[d]);
        let up = mc::rel(p, mc::UP);
        (0..6).any(|d| d != push && has(mc::rel(p, d), d)) || has(p, mc::DOWN) || (1..6).any(|d| has(mc::rel(up, d), d))
    })
}

fn bm_stone_pushable(g: P, p: Pos, d: Dir) -> bool {
    game(g).with_level(|_, level, _| {
        let (min, max) = (level.min_y(), level.max_y() - 1);
        (min..=max).contains(&p[1])
            && level.within_world_border(at(p))
            && !(d == mc::DOWN && p[1] == min)
            && !(d == mc::UP && p[1] == max)
    })
}

fn bm_sturdy(g: P, block: &str) -> Option<bool> {
    let game = game(g);
    let state = game.res.collision().registry().default_state(block)?;
    crate::game::native_entity_refs::face_sturdy_in(
        &game.world,
        game.res.behaviours(),
        game.res.collision(),
        state,
        [0, 0, 0],
        BlockFace::Up,
        mod_api::SupportType::Center,
    )
}

fn bm_player(g: P) -> Option<mc::Player> {
    let game = game(g);
    let eye = game.eye_position()?;
    let p = game.player.as_ref()?;
    let b = p.bounds();
    Some(mc::Player {
        pos: xyz(p.position),
        velocity: xyz(p.velocity),
        eye,
        bounds: (xyz(b.min), xyz(b.max)),
        yaw: game.yaw,
        pitch: game.pitch,
        on_ground: p.ground.on_ground,
        horizontal_collision: p.collision.horizontal,
        food: p.health.food.food as i32,
        dead: p.health.dead_or_dying(),
        using_item: game.using.is_some(),
    })
}

fn bm_digging(g: P) -> mc::Digging {
    let game = game(g);
    let level = |id: &str| game.potions.effects.get(id).map(|e| i32::from(e.amplifier));
    let haste = level("haste").max(level("conduit_power"));
    let fatigue = level("mining_fatigue");
    let submerged = game.mining_eyes_in_water().then(|| game.submerged_mining_speed());
    let break_speed = game.block_break_speed();
    let on_ground = game.player.as_ref().is_none_or(|p| p.ground.on_ground);
    mc::Digging { haste, fatigue, break_speed, submerged, on_ground }
}

/// `Inventory.getItem`: 0-35 the inventory, 36-39 the armour from the feet, 40 the off hand.
fn bm_stack(g: P, slot: usize) -> Option<mc::Stack> {
    let game = game(g);
    let stack = match slot {
        0..=35 => game.stack_in(slot),
        36..=39 => game.armor[39 - slot].as_ref(),
        _ => game.offhand.as_ref(),
    }?;
    if stack.count == 0 || &*stack.item == "minecraft:air" {
        return None;
    }
    let items = game.items();
    let info = items.get(&stack.item);
    let max_damage = stack.max_damage(info);
    Some(mc::Stack {
        item: stack.item.to_string(),
        count: stack.count as i32,
        damageable: max_damage > 0,
        damage: stack.effective_damage(info),
        max_damage,
        piston_speed: items.mining_speed(Some(stack), "minecraft:piston"),
        efficiency: stack.enchantment_level("minecraft:efficiency") as i32,
        enchanted: !stack.enchantments().is_empty(),
        food: info.is_some_and(|i| i.food.is_some()),
    })
}

fn bm_click(g: P, slot: usize, button: i32, swap: bool) {
    let Some(internal) = Game::inventory_screen_slot("inventory", slot as i32) else { return };
    let input = if swap { horizon_client::menu::Input::Swap } else { horizon_client::menu::Input::Pickup };
    game(g).remote_menu_ops(&[(Some(internal), button, input)]);
}

fn bm_block_table(g: P) -> Vec<mc::Block> {
    let registry = game(g).res.collision().registry();
    let block = |name: &str| {
        let state = registry.default_state(name).and_then(|s| registry.state(s));
        let property = |(key, value): (&String, &String)| {
            (key.to_string(), value.to_string(), registry.property_values(name, key).into_iter().map(String::from).collect())
        };
        mc::Block { id: name.to_string(), properties: state.map(|s| s.properties.iter().map(property).collect()).unwrap_or_default() }
    };
    registry.block_names().map(block).collect()
}

fn bm_translate(key: &str) -> Option<String> {
    let text = horizon_client::lang::get_or(key, "");
    (!text.is_empty()).then(|| text.to_string())
}
