//! `BreakingFlow.kt`, `BreakingFlowController.kt` and `ClientTickScheduler.kt`. Kotlin's
//! coroutines are futures here, polled once a client tick.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

use crate::approach::{self, Approach};
use crate::malilib::options::Kind;
use crate::mc::{self, Pos, UP, tr};
use crate::options::*;
use crate::{area, auto_miner, inventory, placer, server};

/// `BlockInteractionRangeException`.
#[derive(Debug)]
pub struct OutOfRange;
pub type Reached = Result<(), OutOfRange>;

const MAX_NORMAL_MINE_TICKS: i32 = 100;

pub struct Flow {
    pub target: Pos,
    /// The target's state when the flow began.
    pub state: Rc<mc::State>,
    pub approach: RefCell<Option<Rc<Approach>>>,
    cleans_up: Cell<bool>,
}

/// A block is being broken; read by Horizon's own server, which has its own thread.
static BREAKING: AtomicBool = AtomicBool::new(false);
/// The packets left at the last question.
static LEFT: AtomicUsize = AtomicUsize::new(0);

/// Whether the server is to take the `left` packets it holds back in this tick too: as long as
/// that gets it any further.
pub fn resume_inbox(left: usize) -> bool {
    let more = left > 0 && BREAKING.load(Ordering::Relaxed) && LEFT.load(Ordering::Relaxed) != left;
    LEFT.store(if more { left } else { 0 }, Ordering::Relaxed);
    more
}

type Task = Pin<Box<dyn Future<Output = ()>>>;

thread_local! {
    static ENABLED_NOW: Cell<bool> = const { Cell::new(false) };
    static ACTIVE: RefCell<Vec<Rc<Flow>>> = const { RefCell::new(Vec::new()) };
    static TASKS: RefCell<Vec<Task>> = const { RefCell::new(Vec::new()) };
    /// Counts the cancels, so a task polled during one does not come back.
    static SCOPE: Cell<u32> = const { Cell::new(0) };
    static TICK: Cell<u64> = const { Cell::new(0) };
    static INTERNAL: Cell<bool> = const { Cell::new(false) };
    static EXCLUSIVE: Cell<bool> = const { Cell::new(false) };
    /// `VanillaAllDirectionApproach.mutex`: who has it, then who waits.
    static LOOK_QUEUE: RefCell<VecDeque<u64>> = const { RefCell::new(VecDeque::new()) };
    static NEXT_TICKET: Cell<u64> = const { Cell::new(0) };
    static LOOK: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
}

// ---- ClientTickScheduler ----

/// `awaitTicks`.
pub async fn ticks(count: i64) {
    for _ in 0..count {
        let from = TICK.get();
        std::future::poll_fn(|_| if TICK.get() > from { Poll::Ready(()) } else { Poll::Pending }).await;
    }
}

fn poll(task: &mut Task) -> bool {
    task.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_ready()
}

/// Runs a task to its first wait.
pub fn launch_task(task: impl Future<Output = ()> + 'static) {
    let mut task: Task = Box::pin(task);
    let scope = SCOPE.get();
    if !poll(&mut task) && SCOPE.get() == scope {
        TASKS.with_borrow_mut(|t| t.push(task));
    }
}

fn poll_all() {
    let scope = SCOPE.get();
    let mut left = Vec::new();
    for mut task in TASKS.take() {
        // A cancel drops the rest.
        if SCOPE.get() == scope && !poll(&mut task) {
            left.push(task);
        }
    }
    if SCOPE.get() == scope {
        TASKS.with_borrow_mut(|t| {
            left.append(t);
            *t = left;
        });
    }
}

pub fn on_tick() {
    TICK.set(TICK.get() + 1);
    BREAKING.store(ACTIVE.with_borrow(|a| !a.is_empty()), Ordering::Relaxed);
    loop {
        let holder = LOOK_QUEUE.with_borrow(|q| q.front().copied());
        poll_all();
        // The next in line goes on at once when the look is given back.
        let now = LOOK_QUEUE.with_borrow(|q| q.front().copied());
        if now == holder || now.is_none() {
            break;
        }
    }
    placer::remove_ghosts();
}

/// The hold on the look the server is told (`currentYawPitch`).
pub struct Look(u64);

impl Look {
    pub fn set(&self, look: (f32, f32)) {
        LOOK.set(Some(look));
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        LOOK_QUEUE.with_borrow_mut(|q| {
            if q.front() == Some(&self.0) {
                LOOK.set(None);
            }
            q.retain(|t| *t != self.0);
        });
    }
}

pub async fn lock_look() -> Look {
    let ticket = NEXT_TICKET.get();
    NEXT_TICKET.set(ticket + 1);
    LOOK_QUEUE.with_borrow_mut(|q| q.push_back(ticket));
    let look = Look(ticket);
    std::future::poll_fn(|_| {
        if LOOK_QUEUE.with_borrow(|q| q.front() == Some(&ticket)) { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    look
}

/// The look movement packets carry instead of the player's.
pub fn held_look() -> Option<(f32, f32)> {
    LOOK.get()
}

// ---- BreakingFlow ----

async fn wait_for(max: i64, condition: impl Fn() -> bool) -> bool {
    for _ in 0..max {
        if condition() {
            return true;
        }
        ticks(1).await;
    }
    condition()
}

struct Exclusive;
impl Drop for Exclusive {
    fn drop(&mut self) {
        EXCLUSIVE.set(false);
    }
}

impl Flow {
    fn name(&self) -> String {
        mc::block_name(&self.state.block)
    }

    fn stands(&self) -> bool {
        mc::block_id(self.target) == self.state.id
    }

    async fn execute(&self) {
        if !mc::in_level() || !self.stands() {
            return;
        }
        if !auto_miner::uses_pistons(self.target, &self.state) {
            return self.mine().await;
        }
        for _ in 0..MAX_RETRIES.num() {
            if let Some(missing) = inventory::check_required() {
                return mc::action_bar(missing);
            }
            let Some(a) = approach::find_best(self.target) else {
                let mode = APPROACH_MODE.value();
                let Kind::Options { values, .. } = APPROACH_MODE.kind else { return };
                let shown = values.iter().find(|v| v.0 == mode).map_or(mode.as_str(), |v| v.1);
                return mc::action_bar(tr("bedrockminer.message.cannot_find_approach", &[&tr(shown, &[])]));
            };
            let a = Rc::new(a);
            self.approach.replace(Some(a.clone()));
            let broken = self.attempt(&a).await;
            if broken.is_err() {
                mc::action_bar(tr("bedrockminer.message.out_of_range", &[]));
            }
            self.approach.replace(None);
            if self.cleans_up.get() {
                clean_up(&a).await;
            }
            if let Ok(true) = broken {
                return;
            }
        }
        mc::action_bar(tr("bedrockminer.message.breaking_failed", &[&self.name()]));
    }

    async fn attempt(&self, a: &Approach) -> Result<bool, OutOfRange> {
        approach::place_torch(a)?;
        a.place_piston(a.extend, false).await?;
        let extended = |value: &str| mc::property(a.piston, "extended").as_deref() == Some(value);
        let wait = WAIT_TICKS.num();
        wait_for(wait, || extended("true")).await;
        a.place_piston(a.push(), true).await?;
        wait_for(wait, || mc::state(a.piston).block != "minecraft:moving_piston").await;
        wait_for(wait, || extended("false") && mc::property(a.piston, "facing").as_deref() == Some(mc::NAMES[a.extend])).await;
        let broken = !self.stands();
        if broken {
            mc::action_bar(tr("bedrockminer.message.block_broken", &[&self.name()]));
        }
        Ok(broken)
    }

    /// `executeNormalMine`.
    async fn mine(&self) {
        if !mc::in_range(self.target) {
            return;
        }
        if !inventory::switch_to_pickaxe().await || inventory::selected_protected() {
            return mc::action_bar(inventory::worn());
        }
        EXCLUSIVE.set(true);
        let _exclusive = Exclusive;
        internal_break(|| mc::start_destroy(self.target, UP));
        let mut n = 0;
        while self.stands() && n < MAX_NORMAL_MINE_TICKS {
            if n % 10 == 9 && inventory::selected_protected() {
                return mc::stop_destroy();
            }
            internal_break(|| mc::continue_destroy(self.target, UP));
            mc::swing();
            ticks(1).await;
            n += 1;
        }
        if self.stands() {
            mc::stop_destroy();
            mc::action_bar(tr("bedrockminer.message.breaking_failed", &[&self.name()]));
        } else {
            mc::action_bar(tr("bedrockminer.message.block_broken", &[&self.name()]));
        }
    }
}

async fn clean_up(a: &Approach) {
    let left = || [Some(a.piston), Some(a.torch), a.support].into_iter().flatten().filter(|p| !mc::replaceable(*p));
    for p in [Some(a.piston), Some(a.torch), a.support].into_iter().flatten() {
        if !mc::replaceable(p) && placer::break_block(p).await.is_err() {
            break;
        }
    }
    wait_for(WAIT_TICKS.num(), || left().next().is_none()).await;
}

// ---- BreakingFlowController ----

pub fn enabled() -> bool {
    ENABLED_NOW.get()
}
/// Turned on while loading, with nobody to tell.
pub fn set_enabled() {
    ENABLED_NOW.set(true);
}
pub fn exclusive_mine() -> bool {
    EXCLUSIVE.get()
}
pub fn active() -> Vec<Rc<Flow>> {
    ACTIVE.with_borrow(Clone::clone)
}
pub fn is_active(flow: &Rc<Flow>) -> bool {
    ACTIVE.with_borrow(|a| a.iter().any(|f| Rc::ptr_eq(f, flow)))
}

/// `f` with the mod's own breaking let through.
pub fn internal_break(f: impl FnOnce()) {
    INTERNAL.set(true);
    f();
    INTERNAL.set(false);
}

pub fn is_protected(p: Pos) -> bool {
    ACTIVE.with_borrow(|a| a.iter().any(|f| f.approach.borrow().as_ref().is_some_and(|a| a.occupies(p))))
}

pub fn enable() {
    if !ENABLED_NOW.replace(true) {
        mc::action_bar(tr("bedrockminer.message.started", &[]));
    }
}

pub fn disable() {
    if ENABLED_NOW.replace(false) {
        auto_miner::on_main_disabled();
        mc::action_bar(tr("bedrockminer.message.stopped", &[]));
        cancel_all();
    }
}

/// `cancelAllFlows`: they stop where they are.
pub fn cancel_all() {
    SCOPE.set(SCOPE.get() + 1);
    for f in ACTIVE.take() {
        f.cleans_up.set(false);
    }
    drop(TASKS.take());
    // A task cancelled while it runs is dropped by its poller.
    LOOK.set(None);
}

fn list_contains(list: &[String], block: &str) -> bool {
    list.iter().any(|s| s == block) || {
        let name = mc::block_name(block).to_lowercase();
        list.iter().any(|s| s.to_lowercase() == name)
    }
}

pub fn is_type_allowed(block: &str, notify: bool, bypass_client_lists: bool) -> bool {
    let refuse = |key: &str| {
        if notify {
            mc::action_bar(tr(key, &[&mc::block_name(block)]));
        }
        false
    };
    if !mc::integrated() {
        let server = server::config();
        if !server.has_mod {
            if server::SPECIAL_BLOCKS.contains(&block) {
                return refuse("bedrockminer.message.restricted.server_special_block");
            }
        } else if server.block_list.iter().any(|b| b == block) {
            return refuse("bedrockminer.message.restricted.server_block_list");
        } else if !server.allow_list.iter().any(|b| b == block) && server.mode == "BLOCKED" {
            return refuse("bedrockminer.message.restricted.server_allow_list");
        }
    }
    if bypass_client_lists || list_contains(&ALLOW_LIST.strings(), block) {
        return true;
    }
    !list_contains(&BLOCK_LIST.strings(), block) && LIST_MODE.value() == "ALLOWED"
}

/// `tryEnqueueBlock`: true when the player's own breaking is to be stopped.
pub fn try_enqueue(p: Pos) -> bool {
    if !mc::in_level() || !enabled() || INTERNAL.get() {
        return false;
    }
    if is_protected(p) {
        return true;
    }
    let state = mc::state(p);
    if !is_type_allowed(&state.block, true, false) {
        return false;
    }
    if !area::allowed(p) {
        mc::action_bar(tr("bedrockminer.message.restricted.area", &[&p[0], &p[1], &p[2]]));
        return false;
    }
    launch(p, state);
    true
}

/// `enqueueAutomatic`.
pub fn enqueue_automatic(p: Pos) -> Option<Rc<Flow>> {
    if !mc::in_level() || !enabled() || is_protected(p) {
        return None;
    }
    let state = mc::state(p);
    let target = auto_miner::is_mine_target(&auto_miner::target_blocks(), p, &state);
    (is_type_allowed(&state.block, false, target) && area::allowed(p)).then(|| launch(p, state))
}

fn launch(target: Pos, state: Rc<mc::State>) -> Rc<Flow> {
    let flow = Rc::new(Flow { target, state, approach: RefCell::default(), cleans_up: Cell::new(true) });
    ACTIVE.with_borrow_mut(|a| a.push(flow.clone()));
    BREAKING.store(true, Ordering::Relaxed);
    let running = flow.clone();
    launch_task(async move {
        running.execute().await;
        ACTIVE.with_borrow_mut(|a| a.retain(|f| !Rc::ptr_eq(f, &running)));
    });
    flow
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_wait_ticks_and_share_the_look_in_turn() {
        let log: Rc<RefCell<Vec<(u32, u64)>>> = Rc::default();
        let start = TICK.get();
        for id in 0..3 {
            let log = log.clone();
            launch_task(async move {
                let look = lock_look().await;
                look.set((id as f32, 0.0));
                ticks(2).await;
                log.borrow_mut().push((id, TICK.get() - start));
            });
        }
        assert_eq!(held_look(), Some((0.0, 0.0)));
        for _ in 0..6 {
            on_tick();
        }
        assert_eq!(*log.borrow(), [(0, 2), (1, 4), (2, 6)]);
        assert_eq!(held_look(), None);
        launch_task(async {
            lock_look().await.set((1.0, 1.0));
            ticks(100).await;
        });
        cancel_all();
        assert!(held_look().is_none() && TASKS.with_borrow(Vec::is_empty) && LOOK_QUEUE.with_borrow(VecDeque::is_empty));
    }
}
