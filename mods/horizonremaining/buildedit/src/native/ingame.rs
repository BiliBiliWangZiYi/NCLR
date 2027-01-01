// For Horizon (a module of `game::remote`): normal play's switches where the game must be asked or
// told. Each function lets the game go on by itself unless a switch asks otherwise; `ingame::on()`
// is false outside creative with operator rights in the player's own world.

use super::*;
use ::core::ops::ControlFlow::{self, Break, Continue};
use ::std::sync::Mutex;
use ::std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use horizon_core::geometry::Direction;
use horizon_core::position::BlockPos;
use horizon_world::level::{PlaceContext, PlacementContext, PlacementSource, Ticks};
use mod_buildedit::ingame::{self, Act};
use mod_buildedit::tuning;

type Aim = super::super::Hit;

static ATTACKED: AtomicU32 = AtomicU32::new(0);
/// The game's own flying speed while ours is in its place.
static SPEED: Mutex<Option<f32>> = Mutex::new(None);
static FLIGHT: Mutex<[f64; 3]> = Mutex::new([0.0; 3]);
/// The last use: the block clicked, its side, where a block came, the player's place.
type Used = ([i32; 3], [i32; 3], [i32; 3], [f64; 3]);
static USED: Mutex<Option<Used>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> ::std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A decorated pot's data with the item in hand on the side clicked.
fn with_sherd(game: &Game<'_>, item: &str, h: &Aim) -> Option<Vec<u8>> {
    use horizon_core::nbt::{self, Tag};
    let state = game.world.block(h.pos[0], h.pos[1], h.pos[2]);
    let b = game.pack.assets.registry.state(state).filter(|b| b.name == "minecraft:decorated_pot")?;
    let side = ingame::blocks::pot_side(item, b.properties.get("facing")?, h.face)?;
    use super::super::block_edits::buildedit_apply::save;
    let data = save(game, (h.pos[0], h.pos[1], h.pos[2]))?;
    let (mut data, _) = nbt::read_network(&data, nbt::Limits::default()).ok()?;
    let Tag::Compound(pot) = &mut data else { return None };
    let id = if item.contains(':') { item.to_owned() } else { format!("minecraft:{item}") };
    let sherds = pot.entry("sherds".into()).or_insert_with(|| Tag::Compound(Default::default()));
    let Tag::Compound(sherds) = sherds else { return None };
    sherds.insert(side.into(), Tag::compound([("id", Tag::String(id.as_str().into()))]));
    nbt::write_network(&data, nbt::Limits::default()).ok()
}

pub(crate) fn frame(game: &mut Game<'_>) {
    ingame::set_on(game.integrated.is_some() && game.player.is_some() && game.can_use_game_master_blocks());
    if let Some(s) = &game.integrated {
        ingame::set_world(&s.world_name, &s.save_folder);
    }
    orbit(game);
    creative(game);
    preview(game);
}

/// Orbit camera: while its key is held the player circles what was looked at.
fn orbit(game: &mut Game<'_>) {
    static ROUND: Mutex<Option<([f64; 3], f64)>> = Mutex::new(None);
    let mut round = lock(&ROUND);
    let Some(eye) = game.eye_position().filter(|_| ingame::orbits()) else { return *round = None };
    let (yaw, pitch) = (f64::from(game.yaw).to_radians(), f64::from(game.pitch).to_radians());
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    if round.is_none() {
        let far = match game.crosshair_entity(false) {
            Some(e) => Some(e.distance),
            None => game.clip_ray(eye, dir, tuning::ingame::ORBIT_REACH).map(|h| (0..3).map(|i| (h.point[i] - eye[i]).powi(2)).sum::<f64>().sqrt()),
        };
        *round = far.map(|far| (::std::array::from_fn(|i| eye[i] + dir[i] * far), far));
    }
    let Some((at, far)) = *round else { return };
    let Some(p) = game.player.as_mut() else { return };
    let to = Vec3::new(at[0] - dir[0] * far + p.position.x - eye[0], at[1] - dir[1] * far + p.position.y - eye[1], at[2] - dir[2] * far + p.position.z - eye[2]);
    (p.position, p.old_position, p.velocity) = (to, to, Vec3::ZERO);
    game.previous_position = to;
}
/// What the creative screen shows, and what our tabs on it ask for.
fn creative(game: &mut Game<'_>) {
    use crate::game::api_values::TryIntoApi;
    use mod_buildedit::ingame::creative::{Shown, Wish, show};
    if !ingame::on() || game.screen != crate::game::Screen::Creative {
        return;
    }
    let shown = Shown { search: game.creative_screen.tab().search, carried: game.carried.as_ref().and_then(|s| s.try_into_api().ok()) };
    for wish in show(shown) {
        match wish {
            Wish::First => {
                if let Some(s) = game.creative_screen.items(&game.pack.names).first().and_then(|s| s.try_into_api().ok()) {
                    let slot = game.selected as u32;
                    mod_buildedit::editor::server::ask(mod_buildedit::editor::server::Ask::Slot(slot, Some(s)));
                }
            }
            Wish::Carry(id) => game.carried = id.map(|id| ItemStack::new(id.as_str(), 1)),
        }
    }
}
/// `BlockState.getShape` as the crosshair meets it.
pub(crate) fn outline(game: &Game<'_>, pos: [i32; 3], boxes: Vec<[f64; 6]>) -> Vec<[f64; 6]> {
    let [light, whole] = ingame::aims();
    if !light && !whole {
        return boxes;
    }
    let state = game.world.block(pos[0], pos[1], pos[2]);
    if game.res.facts().is_air(state) || !(whole && !boxes.is_empty() || light && &*game.res.facts().get(state).name == "minecraft:light") {
        return boxes;
    }
    vec![::std::array::from_fn(|i| f64::from(pos[i % 3]) + if i < 3 { 0.0 } else { 1.0 })]
}
/// While the game draws its hotbar the tools' slot beside it counts as slot 10, so its mark lies
/// there (below ours) and not on the slot last used.
pub(crate) fn hotbar(game: &mut Game<'_>, drawing: bool) {
    static KEPT: Mutex<Option<usize>> = Mutex::new(None);
    let mut kept = lock(&KEPT);
    if let Some(slot) = kept.take() {
        game.selected = slot;
    }
    if drawing && ingame::slot() {
        *kept = Some(::core::mem::replace(&mut game.selected, 9));
    }
}

/// `Player.blockInteractionRange`.
pub(crate) fn reach(value: f64) -> f64 {
    if !ingame::on() {
        return value;
    }
    let s = ingame::settings();
    match s.infinite_reach {
        true if s.reach_limit >= 5 => f64::from(s.reach_limit).max(value),
        true => tuning::ingame::REACH,
        false => value,
    }
}

fn place(game: &Game<'_>) -> [f64; 3] {
    game.player.as_ref().map_or([0.0; 3], |p| [p.position.x, p.position.y, p.position.z])
}
fn block_of(game: &Game<'_>, stack: &ItemStack, replace: bool) -> Option<BlockStateId> {
    let id = match &*stack.item {
        "minecraft:water_bucket" if replace => "minecraft:water",
        "minecraft:lava_bucket" if replace => "minecraft:lava",
        id => return game.items().get(id).and_then(|i| i.block),
    };
    game.pack.assets.registry.default_state(id)
}
/// The states an item names, as Ctrl+C makes them.
fn exact(game: &Game<'_>, stack: &ItemStack) -> Vec<(String, String)> {
    let stack = horizon_client::item_render::stack_view_shared(stack);
    let view = game.pack.item_renderer.models.components_view(&stack);
    let of = view.get("minecraft:block_state").and_then(|v| v.as_object());
    of.map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect()).unwrap_or_default()
}

/// Where a click meets nothing: a block in the air before the player.
fn in_air(game: &Game<'_>) -> Option<Aim> {
    let eye = game.eye_position()?;
    let (yaw, pitch) = (f64::from(game.yaw).to_radians(), f64::from(game.pitch).to_radians());
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let point: [f64; 3] = ::std::array::from_fn(|i| eye[i] + dir[i] * tuning::ANGEL_DISTANCE);
    let axis = (0..3).max_by(|&a, &b| dir[a].abs().total_cmp(&dir[b].abs())).unwrap_or(1);
    let mut face = [0; 3];
    face[axis] = if dir[axis] > 0.0 { -1 } else { 1 };
    Some(Aim { pos: point.map(|v| v.floor() as i32), face, point, inside: false })
}
type Placed = ([i32; 3], BlockStateId, Option<([i32; 3], u32)>);
/// What a click with `stack` places there; none where the game would refuse it.
fn would(game: &mut Game<'_>, s: &ingame::Settings, stack: &ItemStack, default: BlockStateId, hit: &Aim) -> Option<Placed> {
    let face = Direction::ALL[face_direction(hit.face) as usize];
    let clicked = BlockPos::new(hit.pos[0], hit.pos[1], hit.pos[2]);
    let sneaking = game.remote_shift_down();
    let source = PlacementSource::Player { yaw: game.yaw, pitch: game.pitch, sneaking };
    let point = Vec3::new(hit.point[0], hit.point[1], hit.point[2]);
    let ours = |pos: BlockPos, replace_clicked: bool| PlacementContext { pos, hit_pos: clicked, face, hit: point, inside: hit.inside, source, item: stack.item.to_string(), replace_clicked };
    let fits = s.replace || s.force || game.remote_can_place(hit, stack).is_some();
    if !fits {
        return None;
    }
    Some(if s.replace {
        let ctx = ours(clicked, true);
        let state = game.with_level(|b, level, ticks| b.state_for_placement_context(&mut DryLevel::new(level), ticks, b.block(default), &ctx));
        (hit.pos, state.unwrap_or(default), None)
    } else {
        let ctx = PlaceContext { clicked_pos: clicked, face, hit: point, inside: hit.inside, source, item: stack.item.to_string(), can_use_game_master_blocks: true };
        let made = game.with_level(|b, level, _| b.placement_preview(&mut DryLevel::new(level), &mut Ticks::default(), &ctx));
        match made {
            Some(p) => ([p.pos.x, p.pos.y, p.pos.z], p.state, p.companion.map(|(q, s)| ([q.x, q.y, q.z], s.0))),
            None => {
                // Against all rules: beside the block clicked, or in its place where it gives way.
                let gives = game.res.facts().get(game.world.block(hit.pos[0], hit.pos[1], hit.pos[2])).replaceable;
                let at = if gives { hit.pos } else { ::std::array::from_fn(|i| hit.pos[i] + hit.face[i]) };
                let ctx = ours(BlockPos::new(at[0], at[1], at[2]), gives);
                let state = game.with_level(|b, level, ticks| b.state_for_placement_context(&mut DryLevel::new(level), ticks, b.block(default), &ctx));
                (at, state.unwrap_or(default), None)
            }
        }
    })
}
/// The block a click would place, seen through before it is placed: in replace mode and in the air,
/// or always.
fn preview(game: &mut Game<'_>) {
    let s = ingame::settings();
    let shown = (|| {
        if !ingame::on() || ingame::slot() || !s.ghost || !(s.replace || s.angel || s.ghost_always) || game.hands_busy() || game.entity_targeted() {
            return None;
        }
        let stack = game.held().cloned()?;
        let default = block_of(game, &stack, s.replace)?;
        let hit = game.pick();
        if hit.is_some() && !s.replace && !s.ghost_always {
            return None;
        }
        let hit = hit.or_else(|| in_air(game).filter(|_| s.angel))?;
        if !s.replace && !s.prevent_interactions && !game.remote_shift_down() && game.block_takes_click(&hit, Some(&stack)) {
            return None;
        }
        // The same view of the same block needs no second look.
        type Asked = (([i32; 3], [i32; 3], [i64; 3], [i32; 2]), String, u32, bool);
        static LAST: Mutex<Option<(Asked, Option<Placed>)>> = Mutex::new(None);
        let there = game.world.block(hit.pos[0], hit.pos[1], hit.pos[2]).0;
        let ask: Asked = ((hit.pos, hit.face, hit.point.map(|v| (v * 16.0) as i64), [game.yaw as i32, game.pitch as i32]), stack.item.to_string(), there, s.replace);
        let mut last = lock(&LAST);
        if last.as_ref().is_none_or(|l| l.0 != ask) {
            let new = would(game, &s, &stack, default, &hit);
            *last = Some((ask, new));
        }
        let (at, state, second) = last.as_ref()?.1?;
        let old = game.world.block(at[0], at[1], at[2]).0;
        Some(ingame::Ghosted { at, old, state: state.0, second, exact: exact(game, &stack), replaces: s.replace })
    })();
    ingame::ghost(shown);
}

/// `Minecraft.startUseItem`.
pub(crate) fn start_use(game: &mut Game<'_>, attempt: mod_api::InteractionAttempt) -> ControlFlow<()> {
    if !ingame::on() {
        return Continue(());
    }
    if ingame::slot() {
        if attempt == mod_api::InteractionAttempt::Press {
            ingame::act(Act::Click(1, None));
            game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
        }
        game.use_delay = 4;
        return Break(());
    }
    if game.remote.as_ref().is_some_and(|r| r.is_destroying) || game.hands_busy() || game.entity_targeted() {
        return Continue(());
    }
    let s = ingame::settings();
    let hit = game.pick();
    let sneaking = game.remote_shift_down();
    let Some(stack) = game.held().cloned() else {
        if let Some(h) = hit.filter(|_| s.tinker && !sneaking) {
            ingame::act(Act::Tinker(mod_buildedit::api::Hit { pos: h.pos, face: h.face, point: h.point }));
            game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
            game.suppress_legacy_block();
            game.use_delay = 4;
            return Break(());
        }
        return Continue(());
    };
    if s.tinker && !sneaking && let Some(h) = &hit {
        let state = game.world.block(h.pos[0], h.pos[1], h.pos[2]);
        let new = game.pack.assets.registry.state(state).and_then(|b| ingame::blocks::tinker_with(&stack.item, &b.name));
        if let Some(new) = new {
            ingame::act(Act::Turn(mod_buildedit::api::Hit { pos: h.pos, face: h.face, point: h.point }, new));
            game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
            game.suppress_legacy_block();
            game.use_delay = 4;
            return Break(());
        }
    }
    if s.tinker && !sneaking && let Some(h) = &hit && let Some(data) = with_sherd(game, &stack.item, h) {
        ingame::act(Act::Data(h.pos, data));
        game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
        game.suppress_legacy_block();
        game.use_delay = 4;
        return Break(());
    }
    let Some(default) = block_of(game, &stack, s.replace) else { return Continue(()) };
    let air = hit.is_none();
    let Some(hit) = hit.or_else(|| in_air(game).filter(|_| s.angel)) else { return Continue(()) };
    let to = if air || s.replace { hit.pos } else { ::std::array::from_fn(|i| hit.pos[i] + hit.face[i]) };
    let used: Used = (hit.pos, hit.face, to, place(game));
    let special = s.replace || s.force || s.no_updates || ingame::symmetry();
    if !air && !s.replace && !s.prevent_interactions && !sneaking && game.block_takes_click(&hit, Some(&stack)) {
        return Continue(());
    }
    *lock(&USED) = Some(used);
    if !special && !(s.prevent_interactions && !air) {
        if !air {
            return Continue(());
        }
        // The game places in the air itself, told of a click there; the server takes it.
        let before = game.forced_hit;
        game.forced_hit = Some(hit);
        game.remote_use_block(Hand::Main);
        game.forced_hit = before;
        game.suppress_legacy_block();
        game.use_delay = 4;
        return Break(());
    }
    let Some((at, state, second)) = would(game, &s, &stack, default, &hit) else { return Continue(()) };
    let exact = exact(game, &stack);
    ingame::act(Act::Place { at, state: state.0, second, exact, replaces: s.replace });
    game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
    game.suppress_legacy_block();
    game.use_delay = 4;
    Break(())
}

/// Fast Place: the held button does not wait where the target is a new one.
pub(crate) fn held_use(game: &mut Game<'_>, down: bool) {
    if !down || game.use_delay == 0 || !ingame::on() || ingame::slot() || game.entity_targeted() {
        return;
    }
    let s = ingame::settings();
    let Some(stack) = game.held().cloned().filter(|_| s.fast_place) else { return };
    let Some((pos, face, placed, stood)) = *lock(&USED) else { return };
    if block_of(game, &stack, s.replace).is_none() {
        return;
    }
    let now = place(game);
    let moved = (0..3).any(|i| (now[i] - stood[i]).abs() > 0.05);
    let fresh = match game.pick() {
        Some(h) if (h.pos, h.face) == (pos, face) => false,
        // Standing still, a row would grow towards the player from the block just placed.
        Some(h) if h.pos == placed && !moved => false,
        Some(h) => s.replace || game.remote_shift_down() || !game.block_takes_click(&h, Some(&stack)),
        None => s.angel && moved,
    };
    if fresh {
        game.use_delay = 0;
    }
}

/// Blocks broken by hand where no neighbour may hear of it, or with their mirror images.
fn breaks(game: &mut Game<'_>) -> Option<[i32; 3]> {
    let s = ingame::settings();
    if !(s.no_updates || ingame::symmetry()) || game.entity_targeted() || !game.res.items().can_destroy_block(game.held(), true) {
        return None;
    }
    if game.held().is_some_and(|i| &*i.item == "minecraft:debug_stick") {
        return None;
    }
    game.pick().map(|h| h.pos)
}
/// `Minecraft.startAttack`.
pub(crate) fn start_attack(game: &mut Game<'_>) -> ControlFlow<bool> {
    if !ingame::on() || game.hands_busy() {
        return Continue(());
    }
    if ingame::slot() {
        ingame::act(Act::Click(0, None));
        game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
        return Break(true);
    }
    let Some(at) = breaks(game) else { return Continue(()) };
    ingame::act(Act::Break(at));
    if let Some(r) = game.remote.as_mut() {
        r.destroy_delay = 5;
    }
    game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
    Break(true)
}
/// `Minecraft.continueAttack`, every tick.
pub(crate) fn hold_attack(game: &mut Game<'_>, down: bool) -> ControlFlow<()> {
    if !down || !ingame::on() {
        ATTACKED.store(0, Relaxed);
        return Continue(());
    }
    if ingame::slot() {
        return Break(());
    }
    let held = ATTACKED.fetch_add(1, Relaxed) + 1;
    if held > tuning::BULLDOZER_WARM_UP_TICKS && ingame::settings().bulldozer && let Some(r) = game.remote.as_mut() {
        r.destroy_delay = 0;
    }
    let Some(at) = breaks(game) else { return Continue(()) };
    let Some(r) = game.remote.as_mut() else { return Continue(()) };
    if r.destroy_delay > 0 {
        r.destroy_delay -= 1;
        return Break(());
    }
    r.destroy_delay = 5;
    ingame::act(Act::Break(at));
    game.swing_hand(Hand::Main, SwingAnimation::DEFAULT);
    Break(())
}
/// `Minecraft.pickBlockOrEntity`.
pub(crate) fn pick() -> ControlFlow<()> {
    if !ingame::slot() {
        return Continue(());
    }
    ingame::act(Act::Click(2, None));
    Break(())
}

/// Just before the player's own movement: the flight's speed, direction and momentum.
pub(crate) fn motion(game: &mut Game<'_>, keys: &Keys) {
    use mod_buildedit::editor::{self, camera::{self, Flight}};
    // In the editor the player flies all the time.
    let edits = editor::is_open() && game.integrated.is_some();
    let on = edits || ingame::on();
    let (yaw, pitch) = (game.yaw, game.pitch);
    let Some(p) = game.player.as_mut() else { return };
    if edits && p.may_fly {
        (p.flying, p.jump_trigger_time, p.fall_flying) = (true, 0, false);
        if editor::passes() {
            p.nudge = [None; 2];
        }
    }
    let s = (on && p.flying).then(|| {
        camera::flight().unwrap_or_else(|| {
            let s = ingame::settings();
            Flight { speed: s.fly_speed, camera: s.fly_camera, momentum: s.momentum }
        })
    });
    let mut own = lock(&SPEED);
    let Some(s) = s.filter(|s| s.camera || s.momentum.is_some() || s.speed != 100.0) else {
        if let Some(v) = own.take() {
            p.flying_speed = v;
        }
        *lock(&FLIGHT) = [0.0; 3];
        return;
    };
    let vanilla = *own.get_or_insert(p.flying_speed);
    let part = s.speed / 100.0;
    if !s.camera && s.momentum.is_none() {
        p.flying_speed = (f64::from(vanilla) * part) as f32;
        return;
    }
    let held = [keys.forward, keys.backward, keys.left, keys.right, keys.jump, keys.shift, if edits { keys.sprint } else { p.sprinting }];
    let to = camera::way(yaw, pitch, held, s.camera, tuning::ingame::FLY_SPEED / 20.0 * part).to_array();
    let mut last = lock(&FLIGHT);
    let keep = s.momentum.map_or(0.91, camera::keeps);
    let now = [p.velocity.x, p.velocity.y, p.velocity.z];
    for i in 0..3 {
        // A wall took it.
        let from = if now[i] == 0.0 { 0.0 } else { last[i] };
        last[i] = from * keep + to[i] * (1.0 - keep);
    }
    p.velocity = Vec3::new(last[0], last[1], last[2]);
    p.flying_speed = 0.0;
}
/// The keys the editor hands on, as if no window were open.
pub(crate) fn moves(keys: Keys) -> Keys {
    match mod_buildedit::editor::moves() {
        Some([forward, backward, left, right, jump, shift, sprint]) => Keys { forward, backward, left, right, jump, shift, sprint, sprint_suppressed: !sprint, analog: None, stick: None },
        None => keys,
    }
}
