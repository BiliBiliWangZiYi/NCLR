//! `PlacementTweaks.tryPlaceBlock`, the parts that move or refuse the clicked position: flexible
//! block placement (offset and adjacent), fake sneak placement, the restrictions, grid, limit, fast
//! placement and the hotbar slot cycle and randomizer.
//! The mixin on the client's pick hands the hit here; the world is read once a frame.

use std::sync::Mutex;

use mod_api::{ClientHost, CrosshairTarget, Hand, HostBlockStates};

use crate::flags;
use crate::options::{dis, tw};

/// Cells around the crosshair block, -2 to 2 on each axis.
const SPAN: i32 = 5;

struct Cache {
    /// How far the row the held block forms goes from the targeted block, by direction.
    scaffold: [[Option<i32>; 6]; 2],
    /// A block item is held, for the angel block.
    angel: bool,
    /// The yaw the click about to be made turns the player to (`handleFlexibleBlockPlacement`).
    turn: Option<f32>,
    /// `playerYawFirst`, `firstWasRotation`, `firstWasOffset`.
    first_yaw: f32,
    first_rotation: bool,
    first_offset: bool,
    held: Held,
    facing: [Facings; 2],
    center: Option<[i32; 3]>,
    replaceable: [bool; 125],
    ids: Vec<Option<String>>,
    /// Block items in the main and off hand.
    held_block: [bool; 2],
    held_id: [Option<String>; 2],
    offset: bool,
    adjacent: bool,
    /// The block first clicked while use stays held (`stateClickedOn`).
    first: Option<String>,
    /// `posFirst` and its companions, while use stays held.
    anchor: Option<Anchor>,
    /// `anchor` as it becomes if the click about to be made places.
    candidate: Option<Anchor>,
    /// `posLast`.
    last: [i32; 3],
    /// `placementCount`.
    count: i64,
    /// A fast placement click on its way: the position, face and point to use.
    fast: Option<Click>,
    /// The fast placement clicks still on their way this tick.
    pending: u32,
}

type Click = ([i32; 3], Side, [f64; 3]);

#[derive(Clone, Copy)]
struct Anchor {
    pos: [i32; 3],
    face: Side,
    /// The hit point relative to `pos`.
    point: [f64; 3],
    main_hand: bool,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache {
    scaffold: [[None; 6]; 2],
    angel: false,
    turn: None,
    first_yaw: 0.0,
    first_rotation: false,
    first_offset: false,
    held: Held { offset: false, adjacent: false, rotation: false, mirror: false, accurate_in: false, accurate_reverse: false },
    facing: [Facings { any: false, up: false, down: false, orientation: false, half: false, observer: false }; 2],
    center: None,
    replaceable: [false; 125],
    ids: Vec::new(),
    held_block: [false; 2],
    held_id: [None, None],
    offset: false,
    adjacent: false,
    first: None,
    anchor: None,
    candidate: None,
    last: [0; 3],
    count: 0,
    fast: None,
    pending: 0,
});

fn index(center: [i32; 3], pos: [i32; 3]) -> Option<usize> {
    let d: Vec<i32> = (0..3).map(|k| pos[k] - center[k] + 2).collect();
    d.iter().all(|&v| (0..SPAN).contains(&v)).then(|| (d[0] + d[1] * SPAN + d[2] * SPAN * SPAN) as usize)
}

/// `CachedTagManager.buildAxeStrippableCache`.
const STRIPPABLE: [&str; 25] = [
    "oak_wood", "oak_log", "dark_oak_wood", "dark_oak_log", "pale_oak_wood", "pale_oak_log", "poplar_wood",
    "poplar_log", "acacia_wood", "acacia_log", "cherry_wood", "cherry_log", "birch_wood", "birch_log", "jungle_wood",
    "jungle_log", "spruce_wood", "spruce_log", "warped_stem", "warped_hyphae", "crimson_stem", "crimson_hyphae",
    "mangrove_wood", "mangrove_log", "bamboo_block",
];

/// The `turns_into_dirt_path` block tag.
const PATHABLE: [&str; 6] = ["dirt", "grass_block", "coarse_dirt", "podzol", "mycelium", "rooted_dirt"];

fn active() -> bool {
    if flags::disabled(dis::AXE_STRIPPING) || flags::disabled(dis::SHOVEL_PATHING) {
        return true;
    }
    [
        tw::FLEXIBLE_BLOCK_PLACEMENT,
        tw::FAKE_SNEAK_PLACEMENT,
        tw::PLACEMENT_RESTRICTION_FIRST,
        tw::PLACEMENT_RESTRICTION_HAND,
        tw::PLACEMENT_RESTRICTION,
        tw::PLACEMENT_GRID,
        tw::PLACEMENT_LIMIT,
        tw::FAST_BLOCK_PLACEMENT,
        tw::ACCURATE_BLOCK_PLACEMENT,
        tw::Y_MIRROR,
        tw::AFTER_CLICKER,
        tw::SCAFFOLD_PLACE,
        tw::PICK_BEFORE_PLACE,
    ]
        .into_iter()
        .any(flags::tweak)
}

/// The placement keys held.
#[derive(Clone, Copy, Default)]
pub struct Held {
    pub offset: bool,
    pub adjacent: bool,
    pub rotation: bool,
    pub mirror: bool,
    pub accurate_in: bool,
    pub accurate_reverse: bool,
}

/// What the held block's states can face, for the placement protocol.
#[derive(Clone, Copy, Default)]
struct Facings {
    any: bool,
    up: bool,
    down: bool,
    orientation: bool,
    half: bool,
    observer: bool,
}

fn facings(host: &dyn ClientHost, stack: &mod_api::ItemStack) -> Facings {
    let mut out = Facings::default();
    let Some(block) = host.item_block(stack.item()) else { return out };
    let id = stack.item().id(host);
    out.half = id.ends_with("trapdoor") || id.ends_with("_stairs");
    out.observer = id == "minecraft:observer";
    let Some(range) = mod_api::HostBlockStates::block_states(host).states_of(block) else { return out };
    for state in range.iter() {
        let Some(text) = host.block_state_string(state) else { continue };
        let Some((_, props)) = text.split_once('[') else { continue };
        for p in props.trim_end_matches(']').split(',') {
            match p.split_once('=') {
                Some(("facing", value)) => {
                    out.any = true;
                    out.up |= value == "up";
                    out.down |= value == "down";
                }
                Some(("orientation", _)) => out.orientation = true,
                _ => {}
            }
        }
    }
    out
}

/// `Direction.get3DDataValue`.
fn data_value(d: Side) -> i32 {
    match d {
        [0, -1, 0] => 0,
        [0, 1, 0] => 1,
        [0, 0, -1] => 2,
        [0, 0, 1] => 3,
        [-1, 0, 0] => 4,
        _ => 5,
    }
}

/// The x offset the server's accurate placement protocol reads a facing from, or None.
fn protocol_value(f: Facings, facing: Side) -> Option<f64> {
    let index = data_value(facing);
    // `isFacingValidForDirection`: FACING, the hopper's (no up) or HORIZONTAL_FACING.
    let direction = f.any && (f.up && f.down || f.down && !f.up && index != 1 || !f.up && !f.down && index > 1);
    if direction {
        let half = if f.half { 1 << 4 } else { 0 };
        return Some(f64::from((index << 1) | half));
    }
    // `FrontAndTop`'s first entry with that front.
    f.orientation.then(|| f64::from([0, 4, 10, 11, 8, 9][index as usize] * 2))
}

pub fn update(host: &dyn ClientHost, held: Held, using: bool) {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if !using {
        // `clearClickedBlockInfoUse`.
        cache.first = None;
        cache.first_rotation = false;
        cache.first_offset = false;
        cache.anchor = None;
        cache.candidate = None;
        cache.count = 0;
        cache.fast = None;
        cache.pending = 0;
    }
    cache.center = None;
    cache.angel = flags::tweak(tw::ANGEL_BLOCK)
        && [Hand::Main, Hand::Off]
            .into_iter()
            .any(|h| host.local_held_stack(h).is_some_and(|s| host.item_block(s.item()).is_some()));
    if !active() {
        return;
    }
    let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return };
    let Some(level) = host.client_session().client_level() else { return };
    let center = [pos.x, pos.y, pos.z];
    cache.ids.clear();
    for i in 0..125 {
        let at = [center[0] + i % 5 - 2, center[1] + i / 5 % 5 - 2, center[2] + i / 25 - 2];
        let state = level.block_state(host, at);
        cache.replaceable[i as usize] = state.and_then(|s| host.block_states().replaceable(s)).unwrap_or(false);
        cache.ids.push(
            state
                .and_then(|s| host.block_state_string(s))
                .map(|s| s.split('[').next().unwrap_or_default().to_string()),
        );
    }
    for (i, hand) in [Hand::Main, Hand::Off].into_iter().enumerate() {
        let stack = host.local_held_stack(hand);
        cache.held_block[i] = stack.as_ref().is_some_and(|s| host.item_block(s.item()).is_some());
        cache.facing[i] = stack.as_ref().map(|s| facings(host, s)).unwrap_or_default();
        cache.held_id[i] = stack.map(|s| s.item().id(host));
    }
    if flags::tweak(tw::SCAFFOLD_PLACE) {
        cache.scaffold = scaffold_rows(host, &level, center, &cache);
    }
    cache.center = Some(center);
    cache.offset = held.offset;
    cache.adjacent = held.adjacent;
    cache.held = held;
}

const DIRECTIONS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// `getScaffoldPlacePosition` from `center` in every direction: the steps to the first free
/// place past the held block's row, within reach.
fn scaffold_rows(
    host: &dyn ClientHost,
    level: &mod_api::LevelRef,
    center: [i32; 3],
    cache: &Cache,
) -> [[Option<i32>; 6]; 2] {
    let mut out = [[None; 6]; 2];
    let Some(player) = host.local_player() else { return out };
    let Some(eye) = player.entity().eye_position(host) else { return out };
    let reach = host.living(player.entity()).and_then(|l| l.attribute_value(host, "minecraft:block_interaction_range")).unwrap_or(4.5);
    let far = flags::int("scaffoldPlaceDistance");
    for hand in 0..2 {
        let Some(held) = cache.held_id[hand].as_deref().filter(|_| cache.held_block[hand]) else { continue };
        for (i, d) in DIRECTIONS.into_iter().enumerate() {
            for step in 1..=far as i32 {
                let at = [0, 1, 2].map(|k| center[k] + d[k] * step);
                let squared: f64 = (0..3).map(|k| (eye[k] - f64::from(at[k]) - 0.5).powi(2)).sum();
                if squared > reach * reach {
                    break;
                }
                let Some(state) = level.block_state(host, at) else { break };
                let id = host.block_state_string(state).unwrap_or_default();
                if id.split('[').next() != Some(held) {
                    if host.block_states().replaceable(state) == Some(true) {
                        out[hand][i] = Some(step);
                    }
                    break;
                }
            }
        }
    }
    out
}

/// Whether a use on nothing places an angel block, and how far away.
pub fn angel() -> Option<f64> {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    (cache.angel && flags::tweak(tw::ANGEL_BLOCK)).then(|| flags::double("angelBlockPlacementDistance"))
}

/// `PICK_BEFORE_PLACE`: whether the block clicked against is another item than the one held.
pub fn pick_first() -> bool {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    flags::tweak(tw::PICK_BEFORE_PLACE)
        && cache.center.and_then(|c| index(c, c)).is_some_and(|i| cache.ids[i] != cache.held_id[0])
}

/// `Direction` as its step.
type Side = [i32; 3];

fn horizontal(yaw: f32) -> Side {
    [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]][((yaw / 90.0 + 0.5).floor() as i32 & 3) as usize]
}

fn negate(d: Side) -> Side {
    [-d[0], -d[1], -d[2]]
}

fn clockwise(d: Side) -> Side {
    [-d[2], 0, d[0]]
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Left,
    Right,
    Bottom,
    Top,
    Center,
}

/// `PositionUtils.getHitPart` (MaLiLib).
fn hit_part(side: Side, facing: Side, pos: [i32; 3], point: [f64; 3]) -> Part {
    let [x, y, z] = [0, 1, 2].map(|k| point[k] - f64::from(pos[k]));
    let (h, v) = if side[1] != 0 {
        let (h, mut v) = match facing {
            [0, 0, -1] => (x, 1.0 - z),
            [0, 0, 1] => (1.0 - x, z),
            [-1, 0, 0] => (1.0 - z, 1.0 - x),
            _ => (z, x),
        };
        if side[1] < 0 {
            v = 1.0 - v;
        }
        (h, v)
    } else if side[2] != 0 {
        (if side[2] > 0 { x } else { 1.0 - x }, y)
    } else {
        (if side[0] < 0 { z } else { 1.0 - z }, y)
    };
    let (off_h, off_v) = ((h - 0.5).abs(), (v - 0.5).abs());
    if off_h > 0.25 || off_v > 0.25 {
        if off_h > off_v {
            if h < 0.5 { Part::Left } else { Part::Right }
        } else if v < 0.5 {
            Part::Bottom
        } else {
            Part::Top
        }
    } else {
        Part::Center
    }
}

/// `getRotatedFacing`.
fn rotated(side: Side, facing: Side, part: Part) -> Side {
    if side[1] != 0 {
        match part {
            Part::Left => clockwise(facing),
            Part::Right => negate(clockwise(facing)),
            Part::Bottom => if side[1] > 0 { facing } else { negate(facing) },
            Part::Top => if side[1] < 0 { facing } else { negate(facing) },
            Part::Center => negate(side),
        }
    } else {
        match part {
            Part::Left => negate(clockwise(side)),
            Part::Right => clockwise(side),
            Part::Bottom => [0, 1, 0],
            Part::Top => [0, -1, 0],
            Part::Center => negate(side),
        }
    }
}

/// The first block broken while the attack key is held (`posFirstBreaking`, `sideFirstBreaking`).
static BREAKING: Mutex<Option<([i32; 3], Side)>> = Mutex::new(None);

/// `isPositionAllowedByBreakingRestriction`, its restriction and grid part.
pub fn break_allowed(pos: [i32; 3], face: Side) -> bool {
    let (restriction, grid) = (flags::tweak(tw::BREAKING_RESTRICTION), flags::tweak(tw::BREAKING_GRID));
    let mut first = BREAKING.lock().unwrap_or_else(|e| e.into_inner());
    if !restriction && !grid {
        return true;
    }
    let (at, side) = *first.get_or_insert((pos, face));
    let anchor = Anchor { pos: at, face: side, point: [0.0; 3], main_hand: true };
    let size = flags::int("breakingGridSize");
    allowed_by(pos, face, &anchor, restriction.then(|| flags::string("breakingRestrictionMode")).as_deref(), grid.then_some(size))
}

/// The attack key is up.
pub fn breaking_released() {
    *BREAKING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `isPositionAllowedByRestrictions`.
fn allowed_at(pos: [i32; 3], face: Side, anchor: &Anchor) -> bool {
    let grid = flags::tweak(tw::PLACEMENT_GRID).then(|| flags::int("placementGridSize"));
    let mode = flags::tweak(tw::PLACEMENT_RESTRICTION).then(|| flags::string("placementRestrictionMode"));
    allowed_by(pos, face, anchor, mode.as_deref(), grid)
}

fn allowed_by(pos: [i32; 3], face: Side, anchor: &Anchor, mode: Option<&str>, grid: Option<i64>) -> bool {
    if let Some(size) = grid {
        let size = size.max(1) as i32;
        if (0..3).any(|k| (pos[k] - anchor.pos[k]).abs() % size != 0) {
            return false;
        }
    }
    let Some(mode) = mode else {
        return true;
    };
    let axis = (0..3).find(|&k| anchor.face[k] != 0).unwrap_or(1);
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let same = |k: usize| pos[k] == anchor.pos[k];
    let off = |k: usize| (pos[k] - anchor.pos[k]).abs();
    match mode.to_lowercase().as_str() {
        "column" => same(a) && same(b),
        "diagonal" => same(axis) && off(a) == off(b),
        "face" => face == anchor.face,
        "layer" => match flags::int("restrictionLayerHeight") as i32 {
            0 => true,
            h if h > 0 => (1..=h).contains(&(pos[1] - anchor.pos[1] + 1)),
            h => (1..=-h).contains(&(anchor.pos[1] - pos[1] + 1)),
        },
        "line" => same(axis) && (same(a) || same(b)),
        _ => same(axis),
    }
}

/// `canUseItemWithRestriction` over both hands.
fn fast_item(cache: &Cache) -> bool {
    cache.held_id.iter().all(|id| {
        crate::tweaks::allowed(
            "fastPlacementItemListType",
            "fastPlacementItemBlackList",
            "fastPlacementItemWhiteList",
            id.as_deref().unwrap_or("minecraft:air"),
        )
    })
}

fn fast_active(cache: &Cache) -> bool {
    cache.anchor.is_some() && flags::tweak(tw::FAST_BLOCK_PLACEMENT) && fast_item(cache)
}

/// The click to make in place of the one at `pos`, or None for none at all (`PASS`).
pub fn adjust(pos: [i32; 3], face: [i32; 3], point: [f64; 3], yaw: f32, main_hand: bool) -> Option<Click> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).turn = None;
    let (mut pos, mut face, mut point) = restricted(pos, face, point, yaw, main_hand)?;
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    // `PLACEMENT_Y_MIRROR`: the point flipped, and the other face of a horizontal one.
    if cache.held.mirror && flags::tweak(tw::Y_MIRROR) {
        point[1] = 1.0 - point[1] + 2.0 * f64::from(pos[1]);
        if face[1] != 0 {
            pos = [pos[0], pos[1] + face[1], pos[2]];
            face = negate(face);
        }
    }
    Some((pos, face, point))
}

/// The yaw the adjusted click is made with, when it turns the player.
pub fn turn() -> Option<f32> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).turn.take()
}

fn flexible_rotation(cache: &Cache) -> bool {
    flags::tweak(tw::FLEXIBLE_BLOCK_PLACEMENT)
        && (cache.held.rotation || flags::bool("rememberFlexibleFromClick") && cache.first_rotation)
}

/// The held item, when the accurate placement protocol speaks for this click: the game then
/// works out the state vanilla would place, and `protocol` the facing asked of the server.
pub fn protocol_item(main_hand: bool) -> Option<String> {
    if !flags::bool("accuratePlacementProtocol") {
        return None;
    }
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.center?;
    let held = cache.held;
    let accurate = flags::tweak(tw::ACCURATE_BLOCK_PLACEMENT)
        && (held.accurate_in || held.accurate_reverse || flags::tweak(tw::AFTER_CLICKER));
    if !accurate && !flexible_rotation(&cache) {
        return None;
    }
    cache.held_id[usize::from(!main_hand)].clone()
}

/// Where the block of `click` would go.
pub fn place_of((pos, face, _): Click) -> [i32; 3] {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let replaceable = cache.center.and_then(|c| index(c, pos)).is_some_and(|i| cache.replaceable[i]);
    if replaceable { pos } else { [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]] }
}

/// The facing and after clicker count moved into the click's x, as `tryPlaceBlock` and
/// `processRightClickBlockWrapper` do. `vanilla` is the facing of the state vanilla would place.
pub fn protocol((pos, face, mut point): Click, main_hand: bool, vanilla: Option<[i32; 3]>) -> Click {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let held = cache.held;
    let accurate = flags::tweak(tw::ACCURATE_BLOCK_PLACEMENT);
    let after = flags::tweak(tw::AFTER_CLICKER);
    let count = flags::int("afterClickerClickCount").clamp(0, 32) as f64;
    let f = cache.facing[usize::from(!main_hand)];
    let flexible = flags::tweak(tw::FLEXIBLE_BLOCK_PLACEMENT);
    let keys = accurate && (held.accurate_in || held.accurate_reverse);
    let rotation = flexible_rotation(&cache);
    // Flexible rotation: the face clicked towards is the facing asked for.
    if rotation && !keys {
        if let Some(value) = protocol_value(f, negate(face)) {
            point[0] = f64::from(pos[0]) + 2.0 + value + if after { count * 16.0 } else { 0.0 };
            return (pos, face, point);
        }
    }
    if accurate && (keys || after) {
        if keys {
            let mut facing = vanilla.unwrap_or(face);
            if held.accurate_in {
                // Observers point their output into the block.
                facing = if f.observer { face } else { negate(face) };
            }
            if held.accurate_reverse && (held.accurate_in || !flexible || !rotation) {
                facing = negate(facing);
            }
            if let Some(value) = protocol_value(f, facing) {
                point[0] += 2.0 + value;
            }
        }
        if after {
            point[0] += count * 16.0;
        }
    }
    (pos, face, point)
}

/// The after clicker without the protocol: how many more uses, and on which block.
pub fn after_clicks() -> Option<(i64, [i32; 3])> {
    if !flags::tweak(tw::AFTER_CLICKER) || flags::bool("accuratePlacementProtocol") {
        return None;
    }
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let at = cache.candidate.map(|a| a.pos)?;
    Some((flags::int("afterClickerClickCount").clamp(0, 32), at))
}

fn restricted(pos: [i32; 3], face: [i32; 3], point: [f64; 3], yaw: f32, main_hand: bool) -> Option<Click> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let same = Some((pos, face, point));
    if flags::tweak(tw::PLACEMENT_LIMIT) && cache.count >= flags::int("placementLimit") {
        return None;
    }
    if cache.pending > 0 {
        // The other hand's turn after a refusal places nothing.
        if cache.anchor.is_some_and(|a| a.main_hand != main_hand) {
            return None;
        }
        cache.pending -= 1;
        cache.fast = fast_target(&cache, pos, face);
        if cache.fast.is_none() {
            cache.pending = 0;
            return None;
        }
    }
    if let Some(click) = cache.fast {
        cache.candidate = None;
        // `fastPlacementRememberOrientation` turns every repeat as the first click was made.
        if cache.first_rotation || cache.first_offset || flags::bool("fastPlacementRememberOrientation") {
            let first = cache.first_yaw;
            cache.turn = Some(horizontal(first)).map(|d| match d {
                [0, 0, 1] => 0.0,
                [-1, 0, 0] => 90.0,
                [0, 0, -1] => 180.0,
                _ => 270.0,
            });
        }
        return Some(click);
    }
    // The held key's own repeats do nothing while fast placement runs (`setItemUseCooldown`).
    if fast_active(&cache) {
        return None;
    }
    let Some(center) = cache.center else { return same };
    let Some(at) = index(center, pos) else { return same };
    let hand = usize::from(!main_hand);
    let clicked = cache.ids[at].clone();
    // `MixinDisable` checks at the head of `onProcessRightClickBlock`.
    let name = |id: &Option<String>| id.as_deref().and_then(|i| i.strip_prefix("minecraft:")).map(str::to_string);
    let (tool, block) = (name(&cache.held_id[hand]).unwrap_or_default(), name(&clicked).unwrap_or_default());
    if flags::disabled(dis::AXE_STRIPPING) && tool.contains("_axe") && STRIPPABLE.contains(&block.as_str()) {
        return None;
    }
    if flags::disabled(dis::SHOVEL_PATHING) && tool.contains("_shovel") && PATHABLE.contains(&block.as_str()) {
        return None;
    }
    // `canPlaceBlockAgainst`.
    if flags::tweak(tw::PLACEMENT_RESTRICTION_FIRST) {
        match &cache.first {
            Some(first) if Some(first) != clicked.as_ref() => return None,
            Some(_) => {}
            None => cache.first = clicked.clone(),
        }
    }
    if flags::tweak(tw::PLACEMENT_RESTRICTION_HAND) && clicked != cache.held_id[hand] {
        return None;
    }
    let replaceable = |p: [i32; 3]| index(center, p).is_some_and(|i| cache.replaceable[i]);
    let add = |a: [i32; 3], b: Side| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    // `getScaffoldPlaceDirection` and the click moved to the end of the row.
    let (mut pos, mut face, mut point) = (pos, face, point);
    if flags::tweak(tw::SCAFFOLD_PLACE)
        && !(flags::tweak(tw::FLEXIBLE_BLOCK_PLACEMENT) && (cache.offset || cache.adjacent || cache.held.rotation))
    {
        let facing = horizontal(yaw);
        let part = hit_part(face, facing, pos, point);
        let plain = part == Part::Center || flags::bool("scaffoldPlaceVanilla");
        let away = negate(rotated(face, facing, part));
        let towards = match (face[1] != 0, plain) {
            (true, true) => facing,
            (false, true) => [0, 1, 0],
            (_, false) => away,
        };
        let steps = cache.scaffold[hand][data_value(towards) as usize].filter(|_| pos == center)?;
        let new = [0, 1, 2].map(|k| pos[k] + towards[k] * (steps - 1));
        point = [0, 1, 2].map(|k| point[k] + f64::from(new[k] - pos[k]));
        (pos, face) = (new, towards);
    }
    // `getPlacementPositionForTargetedPosition`.
    let target = if replaceable(pos) { pos } else { add(pos, face) };
    let move_point = |p: [f64; 3], by: Side| [0, 1, 2].map(|k| p[k] + f64::from(by[k]));
    if flags::tweak(tw::FLEXIBLE_BLOCK_PLACEMENT) {
        let facing = horizontal(yaw);
        let part = hit_part(face, facing, pos, point);
        let side = rotated(face, facing, part);
        let (mut new, mut new_point, mut handled) = (pos, point, false);
        let rotation = flexible_rotation(&cache);
        let offset = cache.offset || flags::bool("rememberFlexibleFromClick") && cache.first_offset;
        if offset || cache.adjacent || rotation {
            new = target;
        }
        // Turned: the block faces the rotated side.
        let mut towards = face;
        if rotation {
            towards = side;
            handled = true;
        }
        if cache.adjacent && part != Part::Center {
            new = add(add(new, negate(side)), negate(face));
            new_point = move_point(move_point(new_point, negate(side)), negate(face));
            handled = true;
        }
        if offset {
            new = add(new, negate(side));
            new_point = move_point(new_point, negate(side));
            handled = true;
        }
        if handled {
            let click = replaceable(new).then_some((new, towards, new_point))?;
            let part = if rotation { part } else { Part::Bottom };
            let snapped = match part {
                Part::Center => negate(facing),
                Part::Left => negate(clockwise(facing)),
                Part::Right => clockwise(facing),
                _ => facing,
            };
            cache.turn = Some(match snapped {
                [0, 0, 1] => 0.0,
                [-1, 0, 0] => 90.0,
                [0, 0, -1] => 180.0,
                _ => 270.0,
            });
            let result = remember(&mut cache, click, main_hand);
            if cache.anchor.is_none() {
                cache.first_rotation = rotation;
                cache.first_offset = offset;
                cache.first_yaw = yaw;
            }
            return result;
        }
    }
    if flags::tweak(tw::FAKE_SNEAK_PLACEMENT) && cache.held_block[hand] {
        return remember(&mut cache, (target, face, point), main_hand);
    }
    remember(&mut cache, (pos, face, point), main_hand)
}

/// The restriction on a click that would be made, and what it sets if it places.
fn remember(cache: &mut Cache, click: Click, main_hand: bool) -> Option<Click> {
    let (pos, face, point) = click;
    if cache.anchor.is_some_and(|anchor| !allowed_at(pos, face, &anchor)) {
        return None;
    }
    let center = cache.center?;
    let replaceable = index(center, pos).is_some_and(|i| cache.replaceable[i]);
    let placed = if replaceable { pos } else { [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]] };
    let relative = [0, 1, 2].map(|k| point[k] - f64::from(placed[k]));
    cache.candidate = Some(Anchor { pos: placed, face, point: relative, main_hand });
    Some(click)
}

/// A use that did something (`InteractionResult.Success`); the hotbar slot to select instead.
pub fn placed(done: bool, selected: usize) -> Option<usize> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let fast = cache.fast.take();
    let candidate = cache.candidate.take();
    if !done {
        cache.pending = 0;
        return None;
    }
    cache.count += 1;
    if let Some((pos, ..)) = fast {
        cache.last = pos;
        // The next click of this tick sees the block just placed.
        if let (Some(center), Some(anchor)) = (cache.center, cache.anchor)
            && let Some(i) = index(center, pos)
        {
            cache.replaceable[i] = false;
            cache.ids[i] = cache.held_id[usize::from(!anchor.main_hand)].clone();
        }
    } else if cache.anchor.is_none()
        && (flags::tweak(tw::PLACEMENT_RESTRICTION) || flags::tweak(tw::PLACEMENT_GRID))
        && let Some(anchor) = candidate
    {
        cache.last = anchor.pos;
        cache.anchor = Some(anchor);
    }
    if flags::tweak(tw::HOTBAR_SLOT_CYCLE) {
        let next = selected + 1;
        Some(if next >= 9 || next as i64 >= flags::int("hotbarSlotCycleMax") { 0 } else { next })
    } else if flags::tweak(tw::HOTBAR_SLOT_RANDOMIZER) {
        let max = flags::int("hotbarSlotRandomizerMax").clamp(1, 9) as u128;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        // The clock's low bits, mixed (splitmix64's finalizer).
        let mut z = now as u64;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Some((u128::from(z ^ (z >> 31)) % max) as usize)
    } else {
        None
    }
}

/// `onUsingTick` with fast placement: how many uses to make this tick. Each is picked afresh and
/// placed or refused in `adjust` (`fast_target`).
pub fn fast_begin(host: &dyn ClientHost) -> u32 {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.fast = None;
    cache.pending = 0;
    if fast_active(&cache) && matches!(host.crosshair_target(), Some(CrosshairTarget::Block { .. })) {
        cache.pending = flags::int("fastBlockPlacementCount").clamp(0, 64) as u32;
    }
    cache.pending
}

/// The body of Java's loop: the click for the block the ray is on now, or None to stop.
fn fast_target(cache: &Cache, pos: [i32; 3], face: [i32; 3]) -> Option<Click> {
    let (anchor, center) = (cache.anchor?, cache.center?);
    let replaceable = |p: [i32; 3]| index(center, p).is_some_and(|i| cache.replaceable[i]);
    let target = if replaceable(pos) { pos } else { [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]] };
    if target == cache.last || !replaceable(target) || !allowed_at(target, face, &anchor) {
        return None;
    }
    let hand = usize::from(!anchor.main_hand);
    let clicked = index(center, pos).and_then(|i| cache.ids[i].clone());
    if flags::tweak(tw::PLACEMENT_RESTRICTION_FIRST) && cache.first.is_some() && cache.first != clicked
        || flags::tweak(tw::PLACEMENT_RESTRICTION_HAND) && clicked != cache.held_id[hand]
    {
        return None;
    }
    let point = [0, 1, 2].map(|k| anchor.point[k] + f64::from(target[k]));
    Some((target, anchor.face, point))
}

/// The properties the placement protocol sets on the state vanilla would place
/// (`PlacementHandler`), from `value`, the offset in the hit's x. `definition` is the block's
/// properties with their values, `current` the vanilla state's.
pub fn protocol_properties(
    value: i32,
    definition: &[(String, Vec<String>)],
    current: &dyn Fn(&str) -> Option<String>,
    player: [i32; 3],
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mode = flags::string("accuratePlacementProtocolMode");
    let version = match &*mode {
        "auto" | "v3" => 3,
        "v2" => 2,
        _ => return out,
    };
    if value < 0 || !flags::bool("clientPlacementRotation") {
        return out;
    }
    let mut v = value as u32;
    let has = |name: &str| definition.iter().find(|p| p.0 == name).map(|p| p.1.as_slice());
    let directional = has("facing");
    let direction = |v: u32, out: &mut Vec<(String, String)>| {
        let Some(values) = directional else { return };
        const DATA: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
        let decoded = ((v & 0xF) >> 1) as usize;
        let Some(before) = current("facing") else { return };
        let facing = match decoded {
            6 => DATA.iter().position(|d| *d == before).map_or(before.clone(), |i| DATA[i ^ 1].to_string()),
            0..=5 if values.iter().any(|x| x == DATA[decoded]) => DATA[decoded].to_string(),
            0..=5 => {
                let away = negate(player);
                match away {
                    [0, 0, -1] => "north",
                    [0, 0, 1] => "south",
                    [-1, 0, 0] => "west",
                    _ => "east",
                }
                .to_string()
            }
            _ => before.clone(),
        };
        if facing != before && values.iter().any(|x| *x == facing) {
            out.push(("facing".into(), facing));
        }
    };
    if version == 2 {
        if directional.is_some() {
            direction(v, &mut out);
        } else if let Some(values) = has("axis") {
            let axis = ["x", "y", "z"][((v >> 1) & 3) as usize % 3];
            if values.iter().any(|x| x == axis) {
                out.push(("axis".into(), axis.into()));
            }
        }
        v >>= 5;
        if v > 0 {
            if has("delay").is_some_and(|d| d.contains(&v.to_string())) {
                out.push(("delay".into(), v.to_string()));
            } else if has("mode").is_some_and(|m| m.iter().any(|x| x == "compare")) {
                out.push(("mode".into(), "subtract".into()));
            }
        }
        if has("half").is_some_and(|h| h.iter().any(|x| x == "top")) {
            out.push(("half".into(), if v > 0 { "top" } else { "bottom" }.into()));
        }
        return out;
    }
    if directional.is_some() {
        direction(v, &mut out);
        v >>= 3;
    }
    v >>= 1;
    let mut properties: Vec<&(String, Vec<String>)> = definition.iter().collect();
    properties.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, values) in properties {
        let is = |x: &str| values.iter().any(|v| v == x);
        // `WHITELISTED_PROPERTIES`, told apart from same-named ones by their values.
        let order: &[&str] = match name.as_str() {
            "attachment" => &["floor", "ceiling", "single_wall", "double_wall"],
            "axis" if is("y") => &["x", "y", "z"],
            "copper_golem_pose" => &["standing", "sitting", "running", "star"],
            "face" => &["floor", "wall", "ceiling"],
            "half" if is("top") => &["top", "bottom"],
            "hinge" => &["left", "right"],
            "inverted" | "open" => &["false", "true"],
            "mode" if is("compare") => &["compare", "subtract"],
            "orientation" => &[
                "down_east", "down_north", "down_south", "down_west", "up_east", "up_north", "up_south",
                "up_west", "west_up", "east_up", "north_up", "south_up",
            ],
            "shape" => &[
                "straight", "inner_left", "inner_right", "outer_left", "outer_right", "north_south", "east_west",
                "ascending_east", "ascending_west", "ascending_north", "ascending_south", "south_east",
                "south_west", "north_west", "north_east",
            ],
            "type" if is("single") || is("double") => &["single", "left", "right", "top", "bottom", "double"],
            "bites" | "delay" | "note" | "rotation" => &[],
            _ => continue,
        };
        let mut sorted = values.clone();
        sorted.sort_by_key(|x| {
            order.iter().position(|o| o == x).unwrap_or_else(|| x.parse::<usize>().unwrap_or(0))
        });
        let bits = sorted.len().next_power_of_two().trailing_zeros();
        let index = (v & !(u32::MAX << bits)) as usize;
        if let Some(chosen) = sorted.get(index) {
            if current(name).as_deref() != Some(chosen.as_str()) && chosen != "double" {
                out.push((name.clone(), chosen.clone()));
            }
            v >>= bits;
        }
    }
    if has("powered").is_some() {
        out.push(("powered".into(), "false".into()));
    }
    out
}

/// The states asked for by clicks on their way to the server: position, value, block, state.
static EXPECTED: Mutex<Vec<([i32; 3], i32, String, u32)>> = Mutex::new(Vec::new());

/// The offset the protocol reads from a hit's x.
pub fn offset_of(x: f64, place: [i32; 3]) -> i32 {
    (x - f64::from(place[0])) as i32 - 2
}

pub fn expect(place: [i32; 3], value: i32, block: &str, state: u32) {
    let mut expected = EXPECTED.lock().unwrap_or_else(|e| e.into_inner());
    expected.retain(|e| !(e.0 == place && e.2 == block));
    if expected.len() >= 64 {
        expected.remove(0);
    }
    expected.push((place, value, block.to_string(), state));
}

/// The state a protocol hit at `x` asks the block placed at `place` to take.
pub fn expected(place: [i32; 3], x: f64) -> Option<u32> {
    if x - f64::from(place[0]) < 2.0 {
        return None;
    }
    let value = offset_of(x, place);
    let expected = EXPECTED.lock().unwrap_or_else(|e| e.into_inner());
    // The server rebuilds x from a float offset, which can round across a whole number.
    expected.iter().rev().find(|e| e.0 == place && (e.1 - value).abs() <= 1).map(|e| e.3)
}

thread_local! {
    /// The protocol x of the use packet the server is handling.
    static PACKET: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// `itemUsePacketCheckBypass`: for a hit past the server's position check, the x to check in
/// its place; the packet's own x is kept for the placement until `packet_done`.
pub fn packet_x(block: i32, x: f64) -> Option<f64> {
    let past = x - f64::from(block);
    if past <= 0.0 || (past - 0.5).abs() < 1.0000001 || !flags::bool("itemUsePacketCheckBypass") {
        return None;
    }
    PACKET.set(Some(x));
    Some(f64::from(block) + past.fract())
}

pub fn packet_done() {
    PACKET.set(None);
}

pub fn packet() -> Option<f64> {
    PACKET.get()
}

/// `Direction.get3DDataValue` of a step.
pub fn face_index(face: [i32; 3]) -> usize {
    data_value(face) as usize
}

/// `renderBlockTargetingOverlay`: the parts of the targeted face, the one under the crosshair lit.
pub fn targeting_overlay(
    pos: [i32; 3],
    face: [i32; 3],
    point: [f64; 3],
    yaw: f32,
    color: u32,
    draw: &mut dyn mod_api::WorldDrawContext,
) {
    let facing = horizontal(yaw);
    let part = hit_part(face, facing, pos, point);
    // The face's own right and up, as the Java's rotations leave them.
    let right_of_player = [-facing[2], 0, facing[0]];
    let (right, up) = match face {
        [0, 1, 0] => (right_of_player, facing),
        [0, -1, 0] => (right_of_player, [-facing[0], 0, -facing[2]]),
        [0, 0, 1] => ([1, 0, 0], [0, 1, 0]),
        [0, 0, -1] => ([-1, 0, 0], [0, 1, 0]),
        [-1, 0, 0] => ([0, 0, 1], [0, 1, 0]),
        _ => ([0, 0, -1], [0, 1, 0]),
    };
    let at = |u: f64, v: f64| {
        [0, 1, 2].map(|k| {
            f64::from(pos[k]) + 0.5 + f64::from(face[k]) * 0.51 + f64::from(right[k]) * u + f64::from(up[k]) * v
        })
    };
    let quad = |c: [(f64, f64); 4], color: u32| {
        mod_api::WorldQuad::new(c.map(|(u, v)| at(u, v)), color, mod_api::WorldDepth::ThroughWalls)
    };
    const O: f64 = 0.5;
    const I: f64 = 0.25;
    let lit = match part {
        Part::Center => [(-I, -I), (I, -I), (I, I), (-I, I)],
        Part::Left => [(-O, -O), (-I, -I), (-I, I), (-O, O)],
        Part::Right => [(O, -O), (I, -I), (I, I), (O, O)],
        Part::Top => [(-O, O), (-I, I), (I, I), (O, O)],
        Part::Bottom => [(-O, -O), (-I, -I), (I, -I), (O, -O)],
    };
    let _ = draw.quads(&[quad([(-O, -O), (O, -O), (O, O), (-O, O)], 0x2DFF_FFFF), quad(lit, color)]);
    let line = |a: (f64, f64), b: (f64, f64)| {
        mod_api::WorldLine::new(at(a.0, a.1), at(b.0, b.1), 0xFFFF_FFFF, 1.6, mod_api::WorldDepth::ThroughWalls)
    };
    let middle = [(-I, -I), (I, -I), (I, I), (-I, I)];
    let mut lines: Vec<_> = (0..4).map(|k| line(middle[k], middle[(k + 1) % 4])).collect();
    for (u, v) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        lines.push(line((u * O, v * O), (u * I, v * I)));
    }
    let _ = draw.lines(&lines);
}
