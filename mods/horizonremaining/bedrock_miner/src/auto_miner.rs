//! `automine/AutoMiner.kt`.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use crate::area::{Area, coordinates};
use crate::flow::{self, Flow};
use crate::mc::{self, *};
use crate::malilib::options::Opt;
use crate::options::*;
use crate::{approach, inventory};

const SCAN_RADIUS: i32 = 7;
const MIN_APPROACH_CHECKS_PER_SCAN: i64 = 4;
pub const CLEANUP_MARGIN: i32 = 2;

thread_local! {
    static TICK: Cell<i64> = const { Cell::new(0) };
    static COOLDOWNS: RefCell<HashMap<Pos, i64>> = RefCell::default();
    static LAUNCHED: RefCell<Vec<Rc<Flow>>> = const { RefCell::new(Vec::new()) };
    static PENDING: RefCell<VecDeque<Pos>> = const { RefCell::new(VecDeque::new()) };
    static LAST_LAUNCH: Cell<i64> = const { Cell::new(-1) };
    static SUPPRESSED: Cell<bool> = const { Cell::new(false) };
    static SCAN_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

pub fn suppress_launches(on: bool) {
    SUPPRESSED.set(on);
}
pub fn request_scan() {
    SCAN_REQUESTED.set(true);
}
pub fn clear_cooldowns() {
    COOLDOWNS.with_borrow_mut(HashMap::clear);
}
pub fn pending() -> Vec<Pos> {
    PENDING.with_borrow(|p| p.iter().copied().collect())
}

pub fn valid_pos(text: &str) -> bool {
    text.is_empty() || coordinates(text).is_some()
}
pub fn pos1() -> Option<Pos> {
    coordinates(&POS1.value())
}
pub fn pos2() -> Option<Pos> {
    coordinates(&POS2.value())
}
pub fn area() -> Option<Area> {
    Some(Area::new(pos1()?, pos2()?))
}
/// The box as far as it is set.
pub fn preview_area() -> Option<Area> {
    let (a, b) = (pos1(), pos2());
    Some(Area::new(a.or(b)?, b.or(a)?))
}

/// The "Set here" buttons.
pub fn set_pos_here(option: &'static Opt, index: i32, at: Pos) {
    let [x, y, z] = at;
    with(|c| option.set_text(c, &format!("{x},{y},{z}")));
    mc::action_bar(tr("bedrockminer.message.automine.pos_set", &[&index, &x, &y, &z]));
}

pub fn on_toggled(now: bool) {
    reset();
    if !now {
        return mc::action_bar(tr("bedrockminer.message.automine.stopped", &[]));
    }
    if !flow::enabled() {
        ENABLED.put(true);
    }
    let key = if area().is_none() { "no_area" } else { "started" };
    mc::action_bar(tr(&format!("bedrockminer.message.automine.{key}"), &[]));
}

pub fn on_main_disabled() {
    if AUTO_MINE.get() {
        AUTO_MINE.put(false);
    }
}

pub fn reset() {
    clear_cooldowns();
    LAUNCHED.take();
    PENDING.take();
    LAST_LAUNCH.set(-1);
}

fn cool_down(p: Pos) {
    let until = TICK.get() + FAIL_COOLDOWN.num();
    COOLDOWNS.with_borrow_mut(|c| c.insert(p, until));
}
fn cooling(p: Pos) -> bool {
    COOLDOWNS.with_borrow(|c| c.contains_key(&p))
}

pub fn on_tick() {
    let tick = TICK.get() + 1;
    TICK.set(tick);
    if !AUTO_MINE.get() || !flow::enabled() || !mc::in_level() || SUPPRESSED.get() {
        return;
    }
    let Some(player) = mc::player() else { return };
    if tick % SCAN_INTERVAL.num() == 0 || SCAN_REQUESTED.get() {
        SCAN_REQUESTED.set(false);
        retire_finished();
        COOLDOWNS.with_borrow_mut(|c| c.retain(|_, until| *until > tick));
        PENDING.set(area().map(|a| candidates(&player, a)).unwrap_or_default().into());
    }
    let max_concurrent = MAX_CONCURRENT.num();
    let active = || flow::active().len() as i64;
    if PENDING.with_borrow(VecDeque::is_empty) || active() >= max_concurrent {
        return;
    }
    let delay = LAUNCH_DELAY.num();
    if delay > 0 && tick - LAST_LAUNCH.get() < delay {
        return;
    }
    if let Some(missing) = inventory::check_required() {
        return mc::action_bar(missing);
    }
    let max_checks = MIN_APPROACH_CHECKS_PER_SCAN.max(max_concurrent + 2);
    let mut checks = 0;
    let mut waiting = Vec::new();
    while !flow::exclusive_mine() && active() < max_concurrent && checks < max_checks {
        let Some(p) = PENDING.with_borrow_mut(VecDeque::pop_front) else { break };
        let state = mc::state(p);
        if cooling(p) || state.air || flow::is_protected(p) {
            continue;
        }
        let normal = !uses_pistons(p, &state);
        if normal && active() > 0 {
            waiting.push(p);
            continue;
        }
        checks += 1;
        if !normal && approach::find_best(p).is_none() {
            cool_down(p);
            continue;
        }
        let Some(flow) = flow::enqueue_automatic(p) else {
            cool_down(p);
            continue;
        };
        LAUNCHED.with_borrow_mut(|l| l.push(flow));
        LAST_LAUNCH.set(tick);
        if normal || delay > 0 {
            break;
        }
    }
    PENDING.with_borrow_mut(|p| waiting.into_iter().rev().for_each(|w| p.push_front(w)));
}

fn retire_finished() {
    let (running, done): (Vec<_>, Vec<_>) = LAUNCHED.take().into_iter().partition(flow::is_active);
    LAUNCHED.set(running);
    done.iter().filter(|f| mc::block_id(f.target) == f.state.id).for_each(|f| cool_down(f.target));
}

fn candidates(player: &Player, area: Area) -> Vec<Pos> {
    let targets = target_blocks();
    if targets.is_empty() && !CLEAR_ALL_BLOCKS.get() {
        return Vec::new();
    }
    let max_range = f64::from(MAX_RANGE.float());
    let radius = SCAN_RADIUS.min(max_range.ceil() as i32 + 1);
    let eye = containing(player.eye);
    let min: Pos = std::array::from_fn(|i| (area.min[i] - CLEANUP_MARGIN).max(eye[i] - radius));
    let max: Pos = std::array::from_fn(|i| (area.max[i] + CLEANUP_MARGIN).min(eye[i] + radius));
    let skip_touching = SKIP_TOUCHING.get();
    let (mut low, mut high) = player.bounds;
    low[1] -= 0.1;
    high[1] += 0.1;
    let support = support_block();
    let clear_all = CLEAR_ALL_BLOCKS.get();
    let mut found = Vec::new();
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                let p = [x, y, z];
                let state = mc::state(p);
                let wanted = if area.contains(p) {
                    is_target(&targets, clear_all, &state)
                } else {
                    clear_all && is_contraption(&state.block, &support)
                };
                if wanted
                    && !cooling(p)
                    && dist_sqr(player.eye, center(p)) <= max_range * max_range
                    && mc::in_range(p)
                    && !flow::is_protected(p)
                    && !(skip_touching && intersects(block_box(p), (low, high)))
                    && (!uses_pistons(p, &state) || (0..6).any(|d| mc::replaceable(rel(p, d))))
                {
                    found.push(p);
                }
            }
        }
    }
    found.sort_by(|a, b| dist_sqr(player.eye, center(*a)).total_cmp(&dist_sqr(player.eye, center(*b))));
    found
}

pub fn reachable_work(player: &Player) -> Vec<Pos> {
    area().map(|a| candidates(player, a)).unwrap_or_default()
}

/// Whether it cannot be mined by hand.
pub fn uses_pistons(_: Pos, state: &State) -> bool {
    state.hardness < 0.0
}

pub fn is_mine_target(targets: &HashSet<String>, _: Pos, state: &State) -> bool {
    is_target(targets, CLEAR_ALL_BLOCKS.get(), state)
}

pub fn is_target(targets: &HashSet<String>, clear_all: bool, state: &State) -> bool {
    /// `LiquidBlock`, `VineBlock` and `GrowingPlantBlock`.
    const LEFT: [&str; 11] = [
        "water", "lava", "vine", "kelp", "kelp_plant", "twisting_vines", "twisting_vines_plant", "weeping_vines", "weeping_vines_plant",
        "cave_vines", "cave_vines_plant",
    ];
    !state.air
        && (targets.contains(&state.block)
            || clear_all && state.hardness >= 0.0 && !state.block.strip_prefix("minecraft:").is_some_and(|b| LEFT.contains(&b)))
}

/// `isLeftoverContraption`, with everything to be cleared.
pub fn is_contraption(block: &str, support: &str) -> bool {
    ["minecraft:piston", "minecraft:piston_head", "minecraft:redstone_torch", "minecraft:redstone_wall_torch"].contains(&block)
        || block == support
}

pub fn target_blocks() -> HashSet<String> {
    TARGET_BLOCKS.strings().iter().filter(|s| !s.is_empty()).filter_map(|s| mc::block_from_name(s)).collect()
}
