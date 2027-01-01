//! `client/feature/PlacementFeature.java`.
//!
//! Java reaches the game through `Minecraft client`, `client.player`, `player.level()` and
//! `client.gameMode`. Here those reads are [`Client`] (and [`GameModeClient`] for the use-item
//! callback): [`HostClient`] answers them from the client host in the tick and draw hooks, and
//! the use-item mixin's support module (`src/mixin/game_client.rs`) answers them from Horizon's
//! client `Game`, where `MultiPlayerGameMode.useItem` runs.

use crate::client::handler::ray_trace_handler;
use crate::mc::{
    Axis, BlockHitResult, BlockPos, Direction, HitResult, HitResultType, InteractionHand, InteractionResult,
    SlabType, Vec3,
};
use mod_api::{ClientHost, ClipBlock, ClipFluid, Hand, HostBlockStates, LevelRef, PlayerRef, Text};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};

// Constants
const MIN_VERTICAL_DISTANCE: f64 = 1.0;
const LENIENCY_HORIZONTAL: f32 = 0.5;
const LENIENCY_VERTICAL: f32 = 0.5;
const RANGE_ADJUSTMENT: f32 = 0.5;
// Ray trace cache to avoid duplicate calculations within the same tick
static RAY_TRACE_CACHE: Mutex<Option<HashMap<RayTraceKey, HitResult>>> = Mutex::new(None);
pub static TICKS_DISPLAYED: AtomicI32 = AtomicI32::new(0);
static CURRENT_TARGET: Mutex<Option<ReacharoundTarget>> = Mutex::new(None);

/// `client.player` and `player.level()` as `getPlacement` reads them.
pub trait Client {
    /// A `BlockState` of `player.level()`.
    type BlockState: Copy;
    /// `player.getXRot()`.
    fn player_x_rot(&self) -> f32;
    /// `player.getYRot()`.
    fn player_y_rot(&self) -> f32;
    /// `player.level().getBlockState(pos)`.
    fn get_block_state(&self, pos: BlockPos) -> Self::BlockState;
    /// `block.hasProperty(BlockStateProperties.SLAB_TYPE) && block.getValue(BlockStateProperties.SLAB_TYPE) == slab`.
    fn is_slab_type(&self, block: Self::BlockState, slab: SlabType) -> bool;
    /// `player.getDirection()`.
    fn player_direction(&self) -> Direction {
        Direction::from_y_rot(f64::from(self.player_y_rot()))
    }
}

/// `client.gameMode` and `client.player` as `executeReacharound` uses them.
pub trait GameModeClient: Client {
    /// `client.gameMode.useItemOn(client.player, hand, blockHitResult)`.
    fn use_item_on(&mut self, hand: InteractionHand, hit: BlockHitResult) -> InteractionResult;
    /// `client.player.swing(hand, itemStack.getInteractAnimation(), false)`.
    fn swing(&mut self, hand: InteractionHand);
    /// `player.getItemInHand(hand).getCount()`, 0 for an empty stack.
    fn item_count(&self, hand: InteractionHand) -> u32;
    /// `client.player.isCreative()`.
    fn is_creative(&self) -> bool;
    /// `client.player.itemUsed(hand)`.
    fn item_used(&mut self, hand: InteractionHand);
}

pub fn get_current_target() -> Option<ReacharoundTarget> {
    *CURRENT_TARGET.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_current_target(target: Option<ReacharoundTarget>) {
    *CURRENT_TARGET.lock().unwrap_or_else(|e| e.into_inner()) = target;
}

// Cached ray trace method to avoid duplicate calculations
fn cached_ray_trace(
    host: &dyn ClientHost,
    world: LevelRef,
    start_pos: Vec3,
    ray: Vec3,
    block_mode: ClipBlock,
    fluid_mode: ClipFluid,
) -> HitResult {
    let end_pos = start_pos.add(ray);
    let key = RayTraceKey::new(start_pos, end_pos, block_mode, fluid_mode);

    let mut cache = RAY_TRACE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *cache
        .get_or_insert_with(HashMap::new)
        .entry(key)
        .or_insert_with(|| ray_trace_handler::clip(host, world, start_pos, end_pos, block_mode, fluid_mode))
}

fn block_is_top_slab<C: Client>(client: &C, block: C::BlockState) -> bool {
    client.is_slab_type(block, SlabType::Top)
}

fn block_is_bottom_slab<C: Client>(client: &C, block: C::BlockState) -> bool {
    client.is_slab_type(block, SlabType::Bottom)
}

pub fn get_placement<C: Client>(player: &C) -> C::BlockState {
    let block;

    if is_vertical() {
        let is_looking_down = player.player_x_rot() > 0.0;

        let target = get_current_target().expect("getPlacement: no target");
        block = player.get_block_state(target.pos.offset(0, if is_looking_down { 1 } else { -1 }, 0));
        if is_looking_down && block_is_top_slab(player, block) {
            set_current_target(Some(ReacharoundTarget { pos: target.pos.offset(0, 1, 0), ..target }));
        } else if !is_looking_down && block_is_bottom_slab(player, block) {
            set_current_target(Some(ReacharoundTarget { pos: target.pos.offset(0, -1, 0), ..target }));
        }
    } else {
        let facing = player.player_direction();
        let target = get_current_target().expect("getPlacement: no target");
        block = player.get_block_state(target.pos.offset(-facing.get_step_x(), 0, -facing.get_step_z()));
    }

    block
}

pub fn can_place(player: &HostClient<'_>) -> bool {
    let block = get_placement(player);
    let target = get_current_target();
    target.is_some_and(|target| player.is_unobstructed(block, target.pos))
}

pub fn execute_reacharound<C: GameModeClient>(client: &mut C, hand: InteractionHand) -> bool {
    let target = get_current_target();
    if let Some(target) = target {
        let x = target.pos.get_x();
        let y = target.pos.get_y();
        let z = target.pos.get_z();
        let mut source = Vec3::new(f64::from(x), f64::from(y), f64::from(z));

        let is_looking_down = client.player_x_rot() > 0.0;

        let block = get_placement(&*client);

        if block_is_top_slab(&*client, block) {
            source = source.add_xyz(0.0, 1.0, 0.0);
        }

        let direction = if is_vertical() {
            Direction::get_nearest(0, if is_looking_down { -1 } else { 1 }, 0, Direction::Up)
        } else {
            let facing = client.player_direction();
            Direction::get_nearest(-facing.get_step_x(), 0, -facing.get_step_z(), Direction::North)
        };

        let block_hit_result =
            BlockHitResult { location: source, direction, block_pos: target.pos, inside: false };

        let count = client.item_count(hand);
        let result = client.use_item_on(hand, block_hit_result);
        if result.consumes_action() {
            client.swing(hand);
            let now = client.item_count(hand);
            if now != 0 && (now != count || client.is_creative()) {
                client.item_used(hand);
            }

            return true;
        }
    }
    false
}

pub fn check_player_reacharound_target(client: &HostClient<'_>) {
    let host = client.host;
    let player = client.player;
    let mut hand = None;
    if validate_reacharound_stack(host, Hand::Main) {
        hand = Some(InteractionHand::MainHand);
    } else if validate_reacharound_stack(host, Hand::Off) {
        hand = Some(InteractionHand::OffHand);
    }

    let Some(hand) = hand else {
        return;
    };

    let world = client.level;

    let Some((eye, look)) = ray_trace_handler::get_entity_params(host, player) else {
        return;
    };
    let Some(interaction_range) = host
        .living(player.entity())
        .and_then(|living| living.attribute_value(host, "minecraft:block_interaction_range"))
    else {
        return;
    };
    let range = interaction_range - f64::from(RANGE_ADJUSTMENT);
    let ray_pos = eye.add(look.scale(f64::from(0.5_f32)));
    let ray = look.scale(range);

    let normal_res = cached_ray_trace(host, world, ray_pos, ray, ClipBlock::Outline, ClipFluid::None);

    if normal_res.get_type() == HitResultType::Miss {
        match crate::config().axis {
            1 => set_current_target(get_player_horizontal_reacharound_target(client, hand, ray_pos, ray)),
            2 => set_current_target(get_player_vertical_reacharound_target(client, hand, ray_pos, ray)),
            _ => {
                let target = get_player_vertical_reacharound_target(client, hand, ray_pos, ray);
                if target.is_some() {
                    set_current_target(target);
                    return;
                }
                set_current_target(get_player_horizontal_reacharound_target(client, hand, ray_pos, ray));
            }
        }
    }
}

fn get_player_vertical_reacharound_target(
    player: &HostClient<'_>,
    hand: InteractionHand,
    mut ray_pos: Vec3,
    ray: Vec3,
) -> Option<ReacharoundTarget> {
    let (host, world) = (player.host, player.level);
    let is_looking_down = player.player_x_rot() > 0.0;
    if is_looking_down {
        ray_pos = ray_pos.add_xyz(0.0, f64::from(LENIENCY_VERTICAL), 0.0);
    } else {
        ray_pos = ray_pos.add_xyz(0.0, f64::from(-LENIENCY_VERTICAL), 0.0);
    }
    let take2_res = cached_ray_trace(host, world, ray_pos, ray, ClipBlock::Outline, ClipFluid::None);

    if take2_res.get_type() == HitResultType::Block {
        let mut pos = take2_res.get_block_pos();
        if is_looking_down {
            pos = pos.below();
        } else {
            pos = pos.above();
        }
        let state = player.get_block_state(pos);

        let mut distance = f64::from(pos.get_y()) - player.position_y();
        if is_looking_down {
            distance = -distance;
        }

        // Check world height limits
        let (min_y, max_y) = player.world_height();
        if pos.get_y() < min_y || pos.get_y() > max_y {
            return None;
        }

        if distance > MIN_VERTICAL_DISTANCE && (player.is_air(state) || player.can_be_replaced(state)) {
            return Some(ReacharoundTarget {
                pos,
                dir: if is_looking_down { Direction::Down } else { Direction::Up },
                hand,
            });
        }
    }

    None
}

fn get_player_horizontal_reacharound_target(
    player: &HostClient<'_>,
    hand: InteractionHand,
    mut ray_pos: Vec3,
    ray: Vec3,
) -> Option<ReacharoundTarget> {
    let (host, world) = (player.host, player.level);
    let dir = Direction::from_y_rot(f64::from(player.player_y_rot()));
    ray_pos = ray_pos.subtract(
        f64::from(LENIENCY_HORIZONTAL * dir.get_step_x() as f32),
        0.0,
        f64::from(LENIENCY_HORIZONTAL * dir.get_step_z() as f32),
    );
    let take2_res = cached_ray_trace(host, world, ray_pos, ray, ClipBlock::Outline, ClipFluid::None);

    if take2_res.get_type() == HitResultType::Block {
        let pos = take2_res.get_block_pos().relative(dir);

        // Check world height limits
        let (min_y, max_y) = player.world_height();
        if pos.get_y() < min_y || pos.get_y() > max_y {
            return None;
        }

        let state = player.get_block_state(pos);
        if player.is_air(state) || player.can_be_replaced(state) {
            return Some(ReacharoundTarget { pos, dir: dir.get_opposite(), hand });
        }
    }

    None
}

/// `stack.getItem() instanceof BlockItem`.
fn validate_reacharound_stack(host: &dyn ClientHost, hand: Hand) -> bool {
    host.local_held_stack(hand).is_some_and(|stack| host.item_block(stack.item()).is_some())
}

pub fn is_vertical() -> bool {
    let target = get_current_target();
    target.is_some_and(|target| target.dir.get_axis() == Axis::Y)
}

/// `canReachAround(client)`. `client.hitResult` is never null in a world (a miss is a MISS result),
/// so the client half is the player and its level.
pub fn can_reach_around(client: Option<&HostClient<'_>>) -> bool {
    let target = get_current_target();
    let config = crate::config();
    config.enabled
        && target.is_some_and(|target| {
            target.hand != InteractionHand::OffHand || (target.hand == InteractionHand::OffHand && config.offhand)
        })
        && client.is_some()
}

/// `tick(client)`, at `ClientTickEvents.END_CLIENT_TICK`.
pub fn tick(host: &dyn ClientHost) {
    if !crate::config().enabled {
        return;
    }

    // Clear ray trace cache at the start of each tick
    if let Some(cache) = RAY_TRACE_CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        cache.clear();
    }

    set_current_target(None);

    if let Some(client) = HostClient::of(host) {
        check_player_reacharound_target(&client);
    }

    if get_current_target().is_some() {
        if TICKS_DISPLAYED.load(Ordering::Relaxed) < crate::config().indicator_animation_duration {
            TICKS_DISPLAYED.fetch_add(1, Ordering::Relaxed);
        }
    } else {
        TICKS_DISPLAYED.store(0, Ordering::Relaxed);
    }
}

/// `useItem(player, world, hand)`, the `UseItemCallback`. It runs on the client only (the mixin is
/// on `MultiPlayerGameMode.useItem`), so `world.isClientSide()` holds.
pub fn use_item<C: GameModeClient>(client: &mut C, hand: InteractionHand) -> InteractionResult {
    let config = crate::config();
    if config.enabled && (hand != InteractionHand::OffHand || (hand == InteractionHand::OffHand && config.offhand))
        && execute_reacharound(client, hand)
    {
        return InteractionResult::Success;
    }

    InteractionResult::Pass
}

/// `keybindToggle(client)`, at `ClientTickEvents.END_CLIENT_TICK`.
pub fn keybind_toggle(host: &mut dyn ClientHost) {
    while host.consume_click(crate::ID, crate::KEY_BINDING_TOGGLE) {
        let enabled = crate::config_mut(|config| {
            config.enabled = !config.enabled;
            config.enabled
        });

        let enabled_text = Text::translate(
            if enabled { "reacharound.config.indicator.enabled" } else { "reacharound.config.indicator.disabled" },
            vec![],
        );
        if let Err(e) = host.chat_line(Text::literal("Reacharound ").append(enabled_text)) {
            eprintln!("[reacharound] system message refused: {e:?}");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReacharoundTarget {
    pub pos: BlockPos,
    pub dir: Direction,
    pub hand: InteractionHand,
}

// Ray trace cache key
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RayTraceKey {
    start: [u64; 3],
    end: [u64; 3],
    shape_type: u8,
    fluid_handling: u8,
}

impl RayTraceKey {
    fn new(start: Vec3, end: Vec3, shape_type: ClipBlock, fluid_handling: ClipFluid) -> Self {
        // `Vec3.equals` compares the doubles by `Double.compare`: their bits, with -0.0 != 0.0.
        let bits = |v: Vec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
        Self {
            start: bits(start),
            end: bits(end),
            shape_type: match shape_type {
                ClipBlock::Collider => 0,
                ClipBlock::Outline => 1,
                _ => 2,
            },
            fluid_handling: match fluid_handling {
                ClipFluid::None => 0,
                ClipFluid::SourceOnly => 1,
                ClipFluid::Any => 2,
                _ => 3,
            },
        }
    }
}

/// `Minecraft client` in the tick and draw hooks: the local player and its level, read through
/// the client host.
pub struct HostClient<'a> {
    pub host: &'a dyn ClientHost,
    pub player: PlayerRef,
    pub level: LevelRef,
}

impl<'a> HostClient<'a> {
    /// `client.player` and `client.level`, when both are there.
    pub fn of(host: &'a dyn ClientHost) -> Option<Self> {
        let player = host.local_player()?;
        let level = player.level(host)?;
        Some(Self { host, player, level })
    }

    /// `player.position().y`.
    fn position_y(&self) -> f64 {
        self.player.entity().position(self.host).map_or(0.0, |p| p[1])
    }

    /// `world.getMinY()`, `world.getMaxY()`.
    fn world_height(&self) -> (i32, i32) {
        self.level
            .height(self.host)
            .map_or((i32::MIN, i32::MAX), |(min_y, height)| (min_y, min_y + height - 1))
    }

    /// `state.isAir()`; a state the level doesn't hold (an unloaded chunk) reads as air.
    fn is_air(&self, state: Option<mod_api::BlockState>) -> bool {
        state.is_none_or(|state| self.host.block_states().is_air(state).unwrap_or(false))
    }

    /// `state.canBeReplaced()`.
    fn can_be_replaced(&self, state: Option<mod_api::BlockState>) -> bool {
        state.is_none_or(|state| self.host.block_states().replaceable(state).unwrap_or(false))
    }

    /// `player.level().isUnobstructed(block, pos, CollisionContext.empty())`.
    fn is_unobstructed(&self, block: Option<mod_api::BlockState>, pos: BlockPos) -> bool {
        let Some(block) = block else {
            // Air: an empty collision shape.
            return true;
        };
        self.level.is_unobstructed(self.host, pos.to_array(), block).unwrap_or(false)
    }
}

impl Client for HostClient<'_> {
    type BlockState = Option<mod_api::BlockState>;

    fn player_x_rot(&self) -> f32 {
        self.host.local_rotation().map_or(0.0, |[_, pitch]| pitch)
    }

    fn player_y_rot(&self) -> f32 {
        self.host.local_rotation().map_or(0.0, |[yaw, _]| yaw)
    }

    fn get_block_state(&self, pos: BlockPos) -> Self::BlockState {
        self.level.block_state(self.host, pos.to_array())
    }

    fn is_slab_type(&self, block: Self::BlockState, slab: SlabType) -> bool {
        block.is_some_and(|state| {
            state
                .property(&self.host.block_states(), "type")
                .ok()
                .flatten()
                .is_some_and(|value| value == slab.serialized_name())
        })
    }
}
