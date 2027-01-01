//! `automine/AutoPilot.kt`: mines the box by itself, walking, collecting and eating.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};

use crate::area::Area;
use crate::inventory::{PISTON, TORCH};
use crate::mc::{self, *};
use crate::options::*;
use crate::path_finder::{self, Goal};
use crate::player_mover::{self as mover, Walk};
use crate::{approach, auto_miner, flow, inventory, placer};

const CLOSE_ITEM_RADIUS: f64 = 8.0;
const DESPAWN_RISK_TICKS: i64 = 4800;
const ITEM_WALK_TIMEOUT_TICKS: i32 = 160;
const ITEM_PICKUP_RADIUS: f64 = 0.6;
const PASSED_ITEM_RETRY_TICKS: i64 = 100;
const DEFER_RETRY_TICKS: i64 = 1200;
const DEFER_HARD_RETRY_TICKS: i64 = 2400;
const DEFER_WALKABLE_RETRY_TICKS: i64 = 200;
const ITEM_SEARCH_MARGIN: f64 = 8.0;
const ITEM_SWEEP_INTERVAL: i64 = 20;
const SUPPLY_HEADROOM: i32 = 2;
const MAX_CLEAR_ROUNDS: i32 = 2;
const CLEAR_PHASE_TIMEOUT_TICKS: i32 = 300;
const MAX_CLEAR_BLOCKS: usize = 4;
const CLEAR_BOX_MARGIN: i32 = 2;
const MINING_IDLE_TIMEOUT_TICKS: i32 = 150;
const UNREACHABLE_RETRY_TICKS: i64 = 2400;
const UNREACHABLE_SOFT_RETRY_TICKS: i64 = 600;
const ARRIVE_RANGE_MARGIN: f64 = 0.05;
const RELOCATE_STALL_TICKS: i32 = 8;
const COMFORT_EYE_DISTANCE: f64 = 2.4;
const REMAINING_COUNT_INTERVAL: i64 = 100;
const REACHABLE_CACHE_TICKS: i64 = 3;
const STALL_RESET_TICKS: i64 = 600;
const EAT_TRIGGER_FOOD: i32 = 14;
const EAT_UNTIL_FOOD: i32 = 20;
const EAT_PHASE_TIMEOUT_TICKS: i32 = 400;
const ESCAPE_TIMEOUT_TICKS: i32 = 300;
const ESCAPE_MAX_PILLARS: i32 = 5;
const TRAP_CHECK_INTERVAL: i64 = 10;
const LONG_AGO: i64 = i64::MIN / 2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Mining,
    Collecting,
    Clearing,
    Relocating,
    Eating,
    Escaping,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Mining => "MINING",
            Phase::Collecting => "COLLECTING",
            Phase::Clearing => "CLEARING",
            Phase::Relocating => "RELOCATING",
            Phase::Eating => "EATING",
            Phase::Escaping => "ESCAPING",
        }
    }
}

struct Pilot {
    phase: Phase,
    mining_idle: i32,
    collect_all: bool,
    item: Option<u32>,
    item_ticks: i32,
    final_sweep_done: bool,
    had_active_flows: bool,
    retried_exhaust: bool,
    clear_targets: VecDeque<Pos>,
    clear_item: Option<u32>,
    clear_rounds: i32,
    clear_ticks: i32,
    relocate: Option<Pos>,
    relocate_stall: i32,
    last_arrived: Option<Pos>,
    boxed_in_rounds: i32,
    sidestep: Option<Pos>,
    sidestep_drop: i32,
    unreachable: HashMap<Pos, i64>,
    deferred: HashMap<u32, i64>,
    first_seen: HashMap<u32, i64>,
    near_player: HashMap<u32, bool>,
    initial_targets: usize,
    remaining_targets: usize,
    items_collected: i32,
    nearby_items: usize,
    risk_items: usize,
    reachable: bool,
    reachable_tick: i64,
    last_progress: i64,
    warm: Option<Pos>,
    target_cache: VecDeque<Pos>,
    target_cache_tick: i64,
    eat_ticks: i32,
    /// The height to pillar up to; `None` when only getting out of a pit.
    escape_until: Option<i32>,
    escape_stage: u8,
    escape_start: f64,
    escape_cell: Option<Pos>,
    escape_pillars: i32,
    escape_ticks: i32,
}

impl Default for Pilot {
    fn default() -> Self {
        Self {
            phase: Phase::Mining,
            mining_idle: 0,
            collect_all: false,
            item: None,
            item_ticks: 0,
            final_sweep_done: false,
            had_active_flows: false,
            retried_exhaust: false,
            clear_targets: VecDeque::new(),
            clear_item: None,
            clear_rounds: 0,
            clear_ticks: 0,
            relocate: None,
            relocate_stall: 0,
            last_arrived: None,
            boxed_in_rounds: 0,
            sidestep: None,
            sidestep_drop: 3,
            unreachable: HashMap::new(),
            deferred: HashMap::new(),
            first_seen: HashMap::new(),
            near_player: HashMap::new(),
            initial_targets: 0,
            remaining_targets: 0,
            items_collected: 0,
            nearby_items: 0,
            risk_items: 0,
            reachable: false,
            reachable_tick: LONG_AGO,
            last_progress: 0,
            warm: None,
            target_cache: VecDeque::new(),
            target_cache_tick: LONG_AGO,
            eat_ticks: 0,
            escape_until: None,
            escape_stage: 0,
            escape_start: 0.0,
            escape_cell: None,
            escape_pillars: 0,
            escape_ticks: 0,
        }
    }
}

thread_local! {
    static PILOT: RefCell<Pilot> = RefCell::default();
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static TICK: Cell<i64> = const { Cell::new(0) };
    static EVENTS: RefCell<VecDeque<(String, i64)>> = const { RefCell::new(VecDeque::new()) };
    static USE_KEY_FORCED: Cell<bool> = const { Cell::new(false) };
    /// The use key's new state, when the game could not be reached to set it.
    static USE_KEY_OWED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// What the overlay and the panel show.
#[derive(Clone, Default)]
pub struct View {
    pub phase: Phase,
    pub elapsed: i64,
    pub initial: usize,
    pub remaining: usize,
    pub collected: i32,
    pub nearby: usize,
    pub at_risk: usize,
    pub events: Vec<String>,
    pub relocate: Option<Pos>,
    pub sidestep: Option<Pos>,
    pub clearing: Vec<Pos>,
    pub item: Option<u32>,
}

pub fn active() -> bool {
    ACTIVE.get()
}

pub fn view() -> Option<View> {
    active().then(|| {
        PILOT.with_borrow(|p| View {
            phase: p.phase,
            elapsed: TICK.get(),
            initial: p.initial_targets,
            remaining: p.remaining_targets,
            collected: p.items_collected,
            nearby: p.nearby_items,
            at_risk: p.risk_items,
            events: EVENTS.with_borrow(|e| e.iter().filter(|e| TICK.get() - e.1 <= 400).take(3).map(|e| e.0.clone()).collect()),
            relocate: p.relocate,
            sidestep: p.sidestep,
            clearing: if p.phase == Phase::Clearing { p.clear_targets.iter().copied().collect() } else { Vec::new() },
            item: p.item.filter(|_| p.phase == Phase::Collecting),
        })
    })
}

/// How the overlay marks an item on the ground.
pub fn item_at_risk(id: u32) -> bool {
    active() && PILOT.with_borrow(|p| p.first_seen.get(&id).is_some_and(|t| TICK.get() - t >= DESPAWN_RISK_TICKS))
}
pub fn item_deferred(id: u32) -> bool {
    active() && PILOT.with_borrow(|p| p.deferred.contains_key(&id))
}
pub fn wanted_items() -> [String; 3] {
    [PISTON.to_string(), TORCH.to_string(), support_block()]
}
/// `easyToReach`.
pub fn item_accessible(player: &Player, item: &Item) -> bool {
    let dy = item.pos[1] - player.pos[1];
    let p = containing(add(item.pos, [0.0, 0.2, 0.0]));
    (-2.5..=1.2).contains(&dy) && mc::passable(p) && mc::passable(above(p, 1)) && (1..=2).any(|i| !mc::passable(above(p, -i)))
}

fn event(key: &str) {
    EVENTS.with_borrow_mut(|e| {
        e.push_front((tr(key, &[]), TICK.get()));
        e.truncate(4);
    });
}
pub fn external_event(key: &str) {
    if active() {
        event(key);
    }
}

fn say(key: &str) {
    mc::chat(tr(&format!("bedrockminer.message.autopilot.{key}"), &[]));
}
fn refuse(key: &str) {
    mc::chat(format!("§c{}", tr(&format!("bedrockminer.message.autopilot.{key}"), &[])));
}

// ---- /bedrockbreaker automate ----

pub fn start() {
    if active() {
        return refuse("already_active");
    }
    let Some(area) = auto_miner::area() else { return refuse("no_area") };
    if !ENABLED.get() {
        ENABLED.put(true);
    }
    if !AUTO_MINE.get() {
        AUTO_MINE.put(true);
    }
    TICK.set(0);
    EVENTS.take();
    ACTIVE.set(true);
    PILOT.with_borrow_mut(|p| {
        *p = Pilot::default();
        if let Some(player) = mc::player() {
            p.initial_targets = p.remaining(&player, area).len();
            p.remaining_targets = p.initial_targets;
        }
        p.enter(Phase::Mining);
    });
    say("started");
}

pub fn stop_by_command() {
    if !active() {
        return refuse("not_active");
    }
    deactivate();
    say("stopped");
}

pub fn send_status() {
    if active() {
        let phase = PILOT.with_borrow(|p| p.phase.name());
        mc::chat(tr("bedrockminer.message.autopilot.status_on", &[&phase]));
    } else {
        say("status_off");
    }
}

/// Stops without a word, the world being left.
pub fn abandon() {
    if ACTIVE.replace(false) {
        force_use_key(false);
        mover::clear();
        auto_miner::suppress_launches(false);
    }
}

fn deactivate() {
    if active() {
        abandon();
        if AUTO_MINE.get() {
            AUTO_MINE.put(false);
        }
    }
}

fn give_up(key: &str) {
    if active() {
        deactivate();
        say(key);
    }
}

fn force_use_key(down: bool) {
    if USE_KEY_FORCED.replace(down) != down {
        USE_KEY_OWED.set((!mc::use_key(down)).then_some(down));
    }
}

fn update_suppression() {
    auto_miner::suppress_launches(active() && PILOT.with_borrow(|p| p.phase != Phase::Mining));
}

pub fn on_tick() {
    if let Some(down) = USE_KEY_OWED.take() {
        mc::use_key(down);
    }
    update_suppression();
    if !active() {
        return;
    }
    TICK.set(TICK.get() + 1);
    let Some(player) = mc::player() else { return abandon() };
    if player.dead || !flow::enabled() || !AUTO_MINE.get() {
        return give_up("aborted");
    }
    let Some(area) = auto_miner::area() else { return give_up("no_area") };
    PILOT.with_borrow_mut(|p| p.tick(&player, area));
    update_suppression();
}

fn has_flows() -> bool {
    !flow::active().is_empty()
}

fn is_target_block(p: Pos) -> bool {
    let state = mc::state(p);
    auto_miner::is_mine_target(&auto_miner::target_blocks(), p, &state)
        || CLEAR_ALL_BLOCKS.get() && auto_miner::is_contraption(&state.block, &support_block())
}

fn can_reach(player: &Player, at: V3, radius: f64, vertical: f64) -> bool {
    path_finder::can_reach(&mc::passable, player.block(), Goal { at, radius, vertical, max_drop: 3 })
}
fn can_reach_block(player: &Player, p: Pos) -> bool {
    can_reach(player, center(p), 2.0, 3.5)
}

fn in_pit(player: &Player) -> bool {
    path_finder::is_trap_region(&mc::passable, player.block(), 12)
}

fn pillar_item() -> Option<String> {
    [PISTON.to_string(), support_block()].into_iter().find(|i| inventory::count(i) > 0)
}

fn supplies_low() -> bool {
    let needed = MAX_CONCURRENT.num() as i32 + SUPPLY_HEADROOM;
    inventory::count(PISTON) < needed || inventory::count(TORCH) < needed || inventory::count(&support_block()) < SUPPLY_HEADROOM
}

/// The `kotlin.random.Random(seed)` the walk to a target is offset by.
struct XorWow([i32; 5], i32);

impl XorWow {
    fn new(seed: i32) -> Self {
        let high = seed >> 31;
        let mut r = Self([seed, high, 0, 0, !seed], (seed << 10) ^ ((high as u32) >> 4) as i32);
        for _ in 0..64 {
            r.next();
        }
        r
    }
    fn next(&mut self) -> i32 {
        let [x, y, z, w, v] = self.0;
        let t = x ^ ((x as u32) >> 2) as i32;
        let t = (t ^ (t << 1)) ^ v ^ (v << 4);
        self.0 = [y, z, w, v, t];
        self.1 = self.1.wrapping_add(362_437);
        t.wrapping_add(self.1)
    }
    fn double(&mut self) -> f64 {
        let high = i64::from((self.next() as u32) >> 6);
        let low = i64::from((self.next() as u32) >> 5);
        ((high << 27) + low) as f64 / (1i64 << 53) as f64
    }
}

impl Pilot {
    fn mark_progress(&mut self) {
        self.last_progress = TICK.get();
    }

    fn enter(&mut self, phase: Phase) {
        force_use_key(false);
        mover::clear();
        self.reachable_tick = LONG_AGO;
        self.mark_progress();
        self.retried_exhaust = false;
        self.phase = phase;
    }

    fn set_aside(&mut self, p: Pos, ticks: i64) {
        self.unreachable.insert(p, TICK.get() + ticks);
    }

    fn defer(&mut self, id: Option<u32>, ticks: i64) {
        if let Some(id) = id {
            self.deferred.insert(id, TICK.get() + ticks);
        }
        self.item = None;
        self.clear_rounds = 0;
        self.mark_progress();
    }

    fn has_reachable_work(&mut self, player: &Player) -> bool {
        if TICK.get() - self.reachable_tick >= REACHABLE_CACHE_TICKS {
            self.reachable = !auto_miner::reachable_work(player).is_empty();
            self.reachable_tick = TICK.get();
        }
        self.reachable
    }

    fn escape(&mut self, until: Option<i32>) {
        event("bedrockminer.hud.event.escape");
        self.escape_stage = 0;
        self.escape_pillars = 0;
        self.escape_ticks = 0;
        self.escape_until = until;
        self.enter(Phase::Escaping);
    }

    fn mine_again(&mut self) {
        auto_miner::clear_cooldowns();
        auto_miner::request_scan();
        self.enter(Phase::Mining);
    }

    fn tick(&mut self, player: &Player, area: Area) {
        let tick = TICK.get();
        self.unreachable.retain(|_, until| *until > tick);
        self.deferred.retain(|_, until| *until > tick);
        if tick % ITEM_SWEEP_INTERVAL == 0 {
            self.track_items(player, area);
        }
        if tick % REMAINING_COUNT_INTERVAL == 0 {
            self.remaining_targets = self.remaining(player, area).len();
        }
        if tick - self.last_progress > STALL_RESET_TICKS {
            self.unreachable.clear();
            self.deferred.clear();
            self.last_arrived = None;
            self.relocate = None;
            self.sidestep = None;
            self.item = None;
            event("bedrockminer.hud.event.watchdog_reset");
            return self.mine_again();
        }
        if self.phase != Phase::Escaping && tick % TRAP_CHECK_INTERVAL == 0 && !has_flows() && player.on_ground && in_pit(player) {
            if pillar_item().is_none() {
                return give_up("stuck");
            }
            self.escape(None);
        }
        if AUTO_EAT.get()
            && self.phase != Phase::Eating
            && player.food <= EAT_TRIGGER_FOOD
            && !has_flows()
            && inventory::food_slot().is_some()
        {
            event("bedrockminer.hud.event.eating");
            self.eat_ticks = 0;
            self.enter(Phase::Eating);
        }
        match self.phase {
            Phase::Mining => self.tick_mining(player, area),
            Phase::Collecting => self.tick_collecting(player, area),
            Phase::Clearing => self.tick_clearing(player),
            Phase::Relocating => self.tick_relocating(player, area),
            Phase::Eating => self.tick_eating(player),
            Phase::Escaping => self.tick_escaping(player),
        }
    }

    fn tick_mining(&mut self, player: &Player, area: Area) {
        if has_flows() {
            self.had_active_flows = true;
            self.mining_idle = 0;
            self.mark_progress();
            mover::clear();
            return self.warm_next(player, area);
        }
        if self.had_active_flows {
            self.had_active_flows = false;
            auto_miner::request_scan();
            self.reachable_tick = LONG_AGO;
        }
        if self.has_reachable_work(player) {
            if let Some(missing) = inventory::check_required() {
                self.mining_idle = 0;
                if inventory::tools_worn() || !inventory::has_usable_pickaxe() {
                    give_up("tools_worn");
                } else if !inventory::supplies_missing() {
                    mc::action_bar(missing);
                    self.mark_progress();
                } else if self.nearest_item(player, area).is_some() {
                    self.start_collecting(true);
                } else {
                    give_up("out_of_items");
                }
                return;
            }
            self.mining_idle += 1;
            if self.mining_idle < MINING_IDLE_TIMEOUT_TICKS {
                return;
            }
            for p in auto_miner::reachable_work(player) {
                self.set_aside(p, UNREACHABLE_RETRY_TICKS);
            }
        }
        self.mining_idle = 0;
        if !self.retried_exhaust {
            self.retried_exhaust = true;
            auto_miner::clear_cooldowns();
            auto_miner::request_scan();
            self.reachable_tick = LONG_AGO;
        } else if supplies_low() && self.nearest_item(player, area).is_some() {
            self.start_collecting(true);
        } else if self.wanted(area).iter().any(|i| self.age(i.id) >= DESPAWN_RISK_TICKS) {
            self.start_collecting(false);
        } else {
            self.plan_next(player, area);
        }
    }

    fn start_collecting(&mut self, all: bool) {
        self.collect_all = all;
        self.item = None;
        self.item_ticks = 0;
        self.enter(Phase::Collecting);
    }

    fn tick_collecting(&mut self, player: &Player, area: Area) {
        let mut item = self.item.and_then(|id| mc::items().into_iter().find(|i| i.id == id));
        if item.is_none() {
            let was = self.item;
            item = self.select_item(player, area);
            if item.as_ref().map(|i| i.id) != was {
                self.clear_rounds = 0;
            }
            self.item_ticks = 0;
        }
        for _ in 0..8 {
            let Some(i) = item.as_ref().filter(|i| within_pickup(player, i)) else { break };
            self.defer(Some(i.id), PASSED_ITEM_RETRY_TICKS);
            item = self.select_item(player, area);
            self.item_ticks = 0;
        }
        self.item = item.as_ref().map(|i| i.id);
        let Some(item) = item else {
            if has_flows() {
                mover::clear();
                self.mark_progress();
                return self.warm_next(player, area);
            }
            return self.plan_next(player, area);
        };
        self.item_ticks += 1;
        if self.item_ticks > ITEM_WALK_TIMEOUT_TICKS {
            return self.item_unreachable(player, area, &item);
        }
        mover::set_target(Goal { at: item.pos, radius: ITEM_PICKUP_RADIUS, vertical: 2.0, max_drop: 3 });
        match mover::tick(player) {
            Walk::Moving => self.mark_progress(),
            Walk::Stuck => self.item_unreachable(player, area, &item),
            Walk::Arrived => self.defer(Some(item.id), DEFER_RETRY_TICKS),
            Walk::Idle => {}
        }
    }

    fn item_unreachable(&mut self, player: &Player, area: Area, item: &Item) {
        let id = Some(item.id);
        if !self.collect_all {
            return self.defer(id, DEFER_RETRY_TICKS);
        }
        if area.contains(containing(item.pos)) && self.age(item.id) < DESPAWN_RISK_TICKS
            || can_reach(player, item.pos, ITEM_PICKUP_RADIUS + 0.6, 2.0)
        {
            return self.defer(id, DEFER_WALKABLE_RETRY_TICKS);
        }
        if self.clear_rounds >= MAX_CLEAR_ROUNDS {
            return self.defer(id, DEFER_HARD_RETRY_TICKS);
        }
        let blocking = blocking_blocks(player, area, item.pos);
        if blocking.is_empty() {
            return self.defer(id, DEFER_HARD_RETRY_TICKS);
        }
        self.clear_rounds += 1;
        self.clear_targets = blocking.into();
        self.clear_item = id;
        self.clear_ticks = 0;
        event("bedrockminer.hud.event.clearing_path");
        self.enter(Phase::Clearing);
    }

    fn tick_clearing(&mut self, player: &Player) {
        self.clear_ticks += 1;
        if self.clear_ticks > CLEAR_PHASE_TIMEOUT_TICKS {
            self.defer(self.clear_item, DEFER_HARD_RETRY_TICKS);
            self.clear_targets.clear();
            return self.enter(Phase::Collecting);
        }
        if has_flows() {
            return;
        }
        let range = f64::from(MAX_RANGE.float());
        while let Some(p) = self.clear_targets.pop_front() {
            if !is_target_block(p)
                || dist_sqr(player.eye, center(p)) > range * range
                || auto_miner::uses_pistons(p, &mc::state(p)) && approach::find_best(p).is_none()
            {
                continue;
            }
            if flow::enqueue_automatic(p).is_some() {
                return;
            }
        }
        self.item_ticks = 0;
        self.enter(Phase::Collecting);
    }

    /// Finds the next place to go while the last blocks here are mined.
    fn warm_next(&mut self, player: &Player, area: Area) {
        if self.warm.is_some_and(|p| is_target_block(p) && !self.unreachable.contains_key(&p)) {
            return;
        }
        self.warm = None;
        let Some(next) = self.nearest_target(player, area) else { return };
        if Some(next) == self.last_arrived {
            return;
        }
        if can_reach_block(player, next) {
            self.warm = Some(next);
        } else if !in_pit(player) {
            self.set_aside(next, UNREACHABLE_SOFT_RETRY_TICKS);
        }
    }

    fn plan_next(&mut self, player: &Player, area: Area) {
        loop {
            if self.phase != Phase::Mining && !auto_miner::reachable_work(player).is_empty() {
                auto_miner::request_scan();
                return self.enter(Phase::Mining);
            }
            let warm = self.warm.take().filter(|p| is_target_block(*p) && !self.unreachable.contains_key(p));
            let mut next = warm.or_else(|| self.nearest_target(player, area));
            if let Some(p) = next.filter(|p| Some(*p) == self.last_arrived) {
                self.set_aside(p, UNREACHABLE_RETRY_TICKS);
                next = self.nearest_target(player, area);
            }
            let mut failed = Vec::new();
            while let Some(p) = next.filter(|_| failed.len() < 6) {
                if can_reach_block(player, p) {
                    break;
                }
                failed.push(p);
                self.set_aside(p, UNREACHABLE_SOFT_RETRY_TICKS);
                next = self.nearest_target(player, area);
            }
            if failed.len() >= 6 || next.is_none() && !failed.is_empty() {
                self.unreachable.retain(|p, _| !failed.contains(p));
                auto_miner::clear_cooldowns();
                auto_miner::request_scan();
                self.boxed_in_rounds += 1;
                if self.boxed_in_rounds <= 2 && !auto_miner::reachable_work(player).is_empty() {
                    event("bedrockminer.hud.event.escape");
                    return self.enter(Phase::Mining);
                }
                return if pillar_item().is_some() { self.escape(None) } else { give_up("stuck") };
            }
            let Some(p) = next else { break };
            self.boxed_in_rounds = 0;
            self.relocate = Some(p);
            self.relocate_stall = 0;
            self.sidestep = None;
            let [dx, _, dz] = sub(center(p), player.pos);
            if dx * dx + dz * dz < 1.5 * 1.5 && player.pos[1] >= f64::from(p[1]) {
                self.sidestep = self.stand_spot_away(player, p);
                if self.sidestep.is_none() {
                    self.set_aside(p, UNREACHABLE_RETRY_TICKS);
                    self.relocate = None;
                    continue;
                }
                event("bedrockminer.hud.event.step_aside");
            }
            return self.enter(Phase::Relocating);
        }
        if !self.final_sweep_done && self.nearest_item(player, area).is_some() {
            self.final_sweep_done = true;
            return self.start_collecting(true);
        }
        let skipped = self.remaining(player, area).len();
        if skipped > 0 {
            deactivate();
            mc::chat(tr("bedrockminer.message.autopilot.done_skipped", &[&skipped]));
        } else {
            give_up("done");
        }
    }

    fn tick_relocating(&mut self, player: &Player, area: Area) {
        let Some(target) = self.relocate.filter(|p| is_target_block(*p)) else {
            self.relocate = None;
            self.sidestep = None;
            return self.plan_next(player, area);
        };
        if let Some([x, y, z]) = self.sidestep {
            let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
            mover::set_target(Goal { at, radius: 0.9, vertical: 3.0, max_drop: self.sidestep_drop });
            match mover::tick(player) {
                Walk::Arrived => self.sidestep = None,
                Walk::Stuck => {
                    self.sidestep = None;
                    self.set_aside(target, UNREACHABLE_RETRY_TICKS);
                    self.relocate = None;
                }
                _ => {}
            }
            return;
        }
        let middle = center(target);
        let arrive = (f64::from(MAX_RANGE.float()) - ARRIVE_RANGE_MARGIN).min(COMFORT_EYE_DISTANCE).max(1.0);
        if dist_sqr(player.eye, middle).sqrt() <= arrive {
            self.last_arrived = Some(target);
            self.relocate = None;
            return self.mine_again();
        }
        let [x, y, z] = target;
        let hash = y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31).wrapping_add(x);
        let mut random = XorWow::new(hash.wrapping_mul(31).wrapping_add((TICK.get() / 600) as i32));
        let mut offset = || (random.double() - 0.5) * 1.6;
        let at = add(middle, [offset(), 0.0, offset()]);
        mover::set_target(Goal { at, radius: (arrive - 0.8).max(0.9), vertical: 3.0, max_drop: 3 });
        match mover::tick(player) {
            Walk::Stuck => {
                if target[1] > player.block()[1] + 1 && pillar_item().is_some() {
                    return self.escape(Some(target[1]));
                }
                self.set_aside(target, UNREACHABLE_RETRY_TICKS);
                self.relocate = None;
                event("bedrockminer.hud.event.target_skipped");
            }
            Walk::Arrived => {
                self.relocate_stall += 1;
                if self.relocate_stall > RELOCATE_STALL_TICKS {
                    auto_miner::clear_cooldowns();
                    self.relocate = None;
                    if auto_miner::reachable_work(player).is_empty() {
                        self.set_aside(target, UNREACHABLE_RETRY_TICKS);
                    } else {
                        auto_miner::request_scan();
                        self.last_arrived = Some(target);
                        self.enter(Phase::Mining);
                    }
                }
            }
            _ => {
                self.relocate_stall = 0;
                self.mark_progress();
            }
        }
    }

    fn tick_eating(&mut self, player: &Player) {
        mover::clear();
        self.mark_progress();
        self.eat_ticks += 1;
        let slot = inventory::food_slot();
        if player.food >= EAT_UNTIL_FOOD || self.eat_ticks > EAT_PHASE_TIMEOUT_TICKS || !player.using_item && slot.is_none() {
            force_use_key(false);
            if player.using_item {
                mc::release_using();
            }
            auto_miner::request_scan();
            return self.enter(Phase::Mining);
        }
        mc::set_look(player.yaw, (player.pitch - 8.0).max(-60.0));
        if inventory::selected().is_some_and(|s| inventory::edible(&s)) {
            return force_use_key(true);
        }
        force_use_key(false);
        if let Some(slot) = slot {
            inventory::select_now(slot);
        }
    }

    fn tick_escaping(&mut self, player: &Player) {
        mover::clear();
        self.mark_progress();
        self.escape_ticks += 1;
        if self.escape_ticks > ESCAPE_TIMEOUT_TICKS || self.escape_pillars >= ESCAPE_MAX_PILLARS {
            if self.escape_until.take().is_none() {
                return give_up("stuck");
            }
            if let Some(p) = self.relocate.take() {
                self.set_aside(p, UNREACHABLE_RETRY_TICKS);
            }
            return self.enter(Phase::Mining);
        }
        let out = match self.escape_until {
            Some(y) => player.block()[1] >= y,
            None => !in_pit(player),
        };
        if out {
            self.escape_until = None;
            return self.mine_again();
        }
        let height = player.pos[1] - self.escape_start;
        match self.escape_stage {
            0 if player.on_ground => {
                self.escape_cell = Some(player.block());
                self.escape_start = player.pos[1];
                let [x, _, z] = player.velocity;
                mc::set_velocity([x * 0.2, 0.42, z * 0.2]);
                self.escape_stage = 1;
            }
            1 if height > 0.9 => {
                if let (Some(cell), Some(item)) = (self.escape_cell, pillar_item()) {
                    let _ = placer::place(cell, &item);
                }
                self.escape_stage = 2;
            }
            1 if self.escape_ticks % 20 == 19 && player.on_ground => self.escape_stage = 0,
            2 if player.on_ground && height > 0.5 => {
                self.escape_pillars += 1;
                self.escape_stage = 0;
            }
            2 if self.escape_ticks % 30 == 29 && player.on_ground => self.escape_stage = 0,
            _ => {}
        }
    }

    // ---- targets ----

    /// Every block left in the box, and the mod's own leftovers just round it.
    fn remaining(&self, _: &Player, area: Area) -> Vec<Pos> {
        let (targets, support, clear_all) = (auto_miner::target_blocks(), support_block(), CLEAR_ALL_BLOCKS.get());
        area.blocks(auto_miner::CLEANUP_MARGIN)
            .filter(|p| {
                let state = mc::state(*p);
                if area.contains(*p) {
                    auto_miner::is_target(&targets, clear_all, &state)
                } else {
                    clear_all && auto_miner::is_contraption(&state.block, &support)
                }
            })
            .collect()
    }

    fn nearest_target(&mut self, player: &Player, area: Area) -> Option<Pos> {
        if TICK.get() - self.target_cache_tick <= 100 {
            while let Some(p) = self.target_cache.pop_front() {
                if !self.unreachable.contains_key(&p) && is_target_block(p) {
                    return Some(p);
                }
            }
        }
        let mut found = self.remaining(player, area);
        self.remaining_targets = found.len();
        found.retain(|p| !self.unreachable.contains_key(p));
        let distance = |p: &Pos| dist_sqr(player.pos, center(*p));
        found.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        found.truncate(128);
        self.target_cache = found.into();
        self.target_cache_tick = TICK.get();
        self.target_cache.pop_front()
    }

    /// Somewhere to stand off the block to be mined.
    fn stand_spot_away(&mut self, player: &Player, avoid: Pos) -> Option<Pos> {
        let feet = player.block();
        for (heights, drop) in [(&[0, -1, 1, -2, -3][..], 4), (&[-4, -5][..], 6)] {
            for radius in 2i32..=4 {
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx.abs().max(dz.abs()) != radius {
                            continue;
                        }
                        for dy in heights {
                            let p = offset(feet, [dx, *dy, dz]);
                            if p != avoid && below(p) != avoid && mc::passable(p) && mc::passable(above(p, 1)) && !mc::passable(below(p)) {
                                self.sidestep_drop = drop;
                                return Some(p);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    // ---- items ----

    /// Ticks since the item was first seen.
    fn age(&self, id: u32) -> i64 {
        TICK.get() - self.first_seen.get(&id).copied().unwrap_or(TICK.get())
    }

    fn wanted(&self, area: Area) -> Vec<Item> {
        let wanted = wanted_items();
        let (low, _) = block_box(area.min);
        let (_, high) = block_box(area.max);
        let search = (low.map(|v| v - ITEM_SEARCH_MARGIN), high.map(|v| v + ITEM_SEARCH_MARGIN));
        let bounds = |p: V3| (sub(p, [0.125, 0.0, 0.125]), add(p, [0.125, 0.25, 0.125]));
        let mut items = mc::items();
        items.retain(|i| !self.deferred.contains_key(&i.id) && wanted.contains(&i.item) && intersects(bounds(i.pos), search));
        items
    }

    fn nearest_item(&self, player: &Player, area: Area) -> Option<Item> {
        let distance = |i: &Item| dist_sqr(i.pos, player.pos);
        self.wanted(area).into_iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }

    fn select_item(&mut self, player: &Player, area: Area) -> Option<Item> {
        let distance = |i: &Item| dist_sqr(i.pos, player.pos);
        let mut items = self.wanted(area);
        items.retain(|i| {
            self.collect_all || distance(i) <= CLOSE_ITEM_RADIUS * CLOSE_ITEM_RADIUS || self.age(i.id) >= DESPAWN_RISK_TICKS
        });
        items.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        for i in items.into_iter().take(5) {
            if distance(&i) <= 4.0 || can_reach(player, i.pos, ITEM_PICKUP_RADIUS, 2.0) {
                return Some(i);
            }
            self.defer(Some(i.id), PASSED_ITEM_RETRY_TICKS);
        }
        None
    }

    fn track_items(&mut self, player: &Player, area: Area) {
        let mut seen = HashSet::new();
        self.risk_items = 0;
        for i in self.wanted(area) {
            seen.insert(i.id);
            self.first_seen.entry(i.id).or_insert(TICK.get());
            self.near_player.insert(i.id, dist_sqr(i.pos, player.pos) < 9.0);
            self.risk_items += usize::from(self.age(i.id) >= DESPAWN_RISK_TICKS);
        }
        let gone = self.first_seen.keys().filter(|id| !seen.contains(id) && self.near_player.get(id) == Some(&true)).count();
        self.items_collected += gone as i32;
        self.first_seen.retain(|id, _| seen.contains(id));
        self.near_player.retain(|id, _| seen.contains(id));
        self.nearby_items = seen.len();
    }
}

fn within_pickup(player: &Player, item: &Item) -> bool {
    let [dx, dy, dz] = sub(item.pos, player.pos);
    dx * dx + dz * dz <= 1.0 && dy > -0.55 && dy < 2.2
}

/// The blocks between the player and an item that may be mined.
fn blocking_blocks(player: &Player, area: Area, to: V3) -> Vec<Pos> {
    let delta = sub(to, player.pos);
    let length = dist_sqr(to, player.pos).sqrt();
    let mut found = Vec::new();
    if length < 0.5 {
        return found;
    }
    let (targets, support, clear_all) = (auto_miner::target_blocks(), support_block(), CLEAR_ALL_BLOCKS.get());
    let near = Area { min: area.min.map(|v| v - CLEAR_BOX_MARGIN), max: area.max.map(|v| v + CLEAR_BOX_MARGIN) };
    let steps = (length / 0.5).ceil() as i32;
    for i in 1..=steps {
        let point = add(player.pos, scale(delta, f64::from(i) / f64::from(steps)));
        for dy in 0..=1 {
            let p = containing(add(point, [0.0, f64::from(dy), 0.0]));
            let state = mc::state(p);
            let ours = clear_all && auto_miner::is_contraption(&state.block, &support);
            if !auto_miner::is_target(&targets, clear_all, &state)
                || !area.contains(p) && (state.hardness >= 0.0 && !ours || !near.contains(p))
                || found.contains(&p)
            {
                continue;
            }
            found.push(p);
            if found.len() >= MAX_CLEAR_BLOCKS {
                return found;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    #[test]
    fn random_is_repeatable_and_in_range() {
        let mut r = super::XorWow::new(12345);
        let v: Vec<f64> = (0..100).map(|_| r.double()).collect();
        assert!(v.iter().all(|v| (0.0..1.0).contains(v)) && v.iter().any(|v| *v < 0.2) && v.iter().any(|v| *v > 0.8));
        assert_eq!(super::XorWow::new(12345).double(), v[0]);
    }
}
