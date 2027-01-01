//! `BedrockBreaker` and `positionStorage`: a piston that is replaced while it moves back takes the bedrock along.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};

use litematica::native_api::{Click, Native, Used};
use litematica::pick;
use litematica::pos::{Axis, Dir, P, step};
use litematica::st::St;

use crate::opt::{Get, o};
use crate::printer::in_reach;
use crate::states::{at, cli, on_side, redstone_torch};
use crate::{cache, inv, msg};

const AROUND: [Dir; 4] = [Dir::East, Dir::West, Dir::North, Dir::South];
const RETRY: i64 = 20;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Setup,
    Wait,
    Extended,
    Idle,
    Fail,
    Done,
    Clear,
}
#[derive(Clone)]
struct Job {
    piston: P,
    /// Towards the bedrock: how the second piston faces.
    facing: Dir,
    first: Dir,
    torch: P,
    torch_side: Dir,
    slime: Option<P>,
    target: P,
    since: i64,
    state: State,
    /// Slime, torch and piston placed.
    set: [bool; 3],
}
struct Breaker {
    jobs: Vec<Job>,
    /// `positionStorage`: blocks of ours; those marked false are to be broken, from that side.
    own: Vec<(P, bool, Dir)>,
    now: i64,
    failed: i64,
    placed: u64,
}
static BREAKER: Mutex<Breaker> = Mutex::new(Breaker { jobs: vec![], own: vec![], now: 0, failed: -RETRY, placed: 0 });
fn lock() -> MutexGuard<'static, Breaker> {
    BREAKER.lock().unwrap_or_else(|e| e.into_inner())
}
static REJECTED: AtomicBool = AtomicBool::new(false);
pub fn reject() {
    REJECTED.store(true, Relaxed);
}
/// `consumeReachRejected`.
pub fn take_rejected() -> bool {
    REJECTED.swap(false, Relaxed)
}
pub fn tick() {
    lock().now += 1;
}
pub fn clear() {
    let mut b = lock();
    b.jobs.clear();
    b.own.clear();
    b.placed = 0;
    b.failed = -RETRY;
}
/// `isBlockNotInstantBreakable`.
pub fn unbreakable(s: St) -> bool {
    matches!(s.id(), "bedrock" | "obsidian")
}
fn piston(s: St) -> bool {
    s.id() == "piston"
}
fn slime(s: St) -> bool {
    s.id() == "slime_block"
}
fn ours(s: St) -> bool {
    piston(s) || slime(s) || redstone_torch(s)
}
/// `positionStorage.hasPos`.
pub fn own(n: &dyn Native, p: P) -> bool {
    let mut b = lock();
    if !b.own.iter().any(|e| e.0 == p && e.1) {
        return false;
    }
    let there = ours(cli(n, p));
    if !there {
        b.own.retain(|e| e.0 != p);
    }
    there
}
fn mark(p: P, keep: bool, side: Dir) {
    let mut b = lock();
    if !keep {
        b.own.retain(|e| e.0 != p);
    }
    match b.own.iter_mut().find(|e| e.0 == p) {
        Some(e) => *e = (p, keep, side),
        None => b.own.push((p, keep, side)),
    }
}
fn free(n: &dyn Native, p: P) -> bool {
    let h = litematica::app::world_y();
    let s = cli(n, p);
    in_height(p, h) && (s.is_air() || s.replaceable())
}
fn in_height(p: P, h: (i32, i32)) -> bool {
    // `y < worldTopY`, which is the highest layer.
    (h.0..h.1).contains(&p[1])
}
fn feet(n: &dyn Native) -> Option<[f64; 3]> {
    n.host().local_player()?.entity().position(n.host())
}
fn far2() -> f64 {
    let r = o::EASY_PLACE_MODE_RANGE_X.i().max(o::EASY_PLACE_MODE_RANGE_Y.i()).max(o::EASY_PLACE_MODE_RANGE_Z.i());
    f64::from(r).powi(2)
}
fn near(e: [f64; 3], p: P) -> bool {
    (0..3).map(|i| (e[i] - f64::from(p[i]) - 0.5).powi(2)).sum::<f64>() < far2()
}

// ---- placing
fn stack(n: &dyn Native, id: &str) -> Option<mod_api::ItemStack> {
    pick::stack_of(n.host(), &format!("minecraft:{id}"), 1)
}
fn swap(n: &mut dyn Native, id: &str) -> bool {
    stack(n, id).is_some_and(|s| inv::swap_to(n, &s))
}
fn placed(p: P) -> bool {
    mark(p, true, Dir::Up);
    lock().placed = cache::millis();
    true
}
/// `placeViaCarpet` or `placeViaPacketReversed`: the server is told a look that turns the piston so.
fn place(n: &mut dyn Native, id: &str, p: P, face: Dir) -> bool {
    if !free(n, p) || !in_reach(n, p, 0.0) || !swap(n, id) {
        return false;
    }
    msg::debug(|| if id == "piston" { format!("Places piston at {} with facing {}", at(p), face.name()) } else { format!("Places slime at {}", at(p)) });
    let mut hit = p.map(f64::from);
    if o::PRINTER_ACCURATE_BLOCK_PLACEMENT.on() {
        hit[0] += f64::from(2 + face as i32 * 2);
        return inv::interact(n, Click { pos: p, side: face, at: hit }) == Used::Success && placed(p);
    }
    let Some(v) = crate::states::view(n) else { return false };
    let (yaw, pitch) = match face {
        Dir::Down => (v.yaw, -90.0),
        Dir::Up => (v.yaw, 90.0),
        Dir::East => (90.0, v.pitch),
        Dir::West => (-90.0, v.pitch),
        Dir::North => (0.0, v.pitch),
        Dir::South => (180.0, v.pitch),
    };
    n.send_look(yaw, pitch);
    let done = inv::interact(n, Click { pos: p, side: face, at: hit }) == Used::Success;
    n.send_look(v.yaw, v.pitch);
    done && placed(p)
}
fn torch(n: &mut dyn Native, p: P, side: Dir) -> bool {
    let side = if side.axis() == Axis::Y { Dir::Up } else { side };
    let to = step(p, side.opposite(), 1);
    if !free(n, p) || !holds_torch(n, to, side) || !in_reach(n, to, 0.0) || !swap(n, "redstone_torch") {
        return false;
    }
    msg::debug(|| format!("Places torch at {} with facing {}", at(p), side.name()));
    let v = on_side(to, side);
    msg::debug(|| format!("Hitresult is ({:?}, {:?}, {:?}) {}", v[0], v[1], v[2], at(to)));
    inv::interact(n, Click { pos: to, side, at: on_side(to, side) }) == Used::Success && placed(p)
}
fn holds_torch(n: &dyn Native, to: P, side: Dir) -> bool {
    let kind = if side == Dir::Up { mod_api::SupportType::Center } else { mod_api::SupportType::Full };
    in_height(to, litematica::app::world_y()) && !piston(cli(n, to)) && n.face_sturdy(to, side, kind)
}
/// `attackBlock`: only the packet, with sequence 64.
fn attack(n: &mut dyn Native, p: P, side: Dir) -> bool {
    if !in_height(p, litematica::app::world_y()) || cli(n, p).is_air() {
        return false;
    }
    n.send_start_destroy(p, side, 64);
    if o::PRINTER_SHOULD_SWING_HAND.on() {
        n.swing(false);
    }
    true
}
fn pickaxe(n: &mut dyn Native) -> bool {
    let Some(want) = litematica::st::block("minecraft:piston") else { return false };
    if inv::main_hand(n.host()).is_some_and(|s| n.mining_speed(&s, want) > 1.0) {
        return true;
    }
    {
        let b = lock();
        if b.now - b.failed < RETRY {
            return false;
        }
    }
    let tool = inv::best_tool(n, want).and_then(|i| inv::stacks(n.host()).get(i).cloned().flatten());
    let done = tool.is_some_and(|s| {
        msg::debug(|| format!("Swaps to Pickaxe {}", inv::stack_text(n.host(), Some(&s))));
        inv::swap_to(n, &s)
    });
    if done {
        msg::debug(|| format!("Holding stack {}", inv::stack_text(n.host(), inv::main_hand(n.host()).as_ref())));
    }
    if !done {
        let mut b = lock();
        b.failed = b.now;
    }
    done
}

// ---- where to put them
struct Plan {
    piston: P,
    first: Dir,
    facing: Dir,
    torch: P,
    side: Dir,
    slime: Option<P>,
}
/// `shouldExtend`: something powers it already.
fn powered(n: &mut dyn Native, p: P, face: Dir) -> bool {
    let above = step(p, Dir::Up, 1);
    Dir::ALL.into_iter().any(|d| d != face && n.signal(false, step(p, d, 1), d))
        || n.signal(false, p, Dir::Down)
        || Dir::ALL.into_iter().any(|d| d != Dir::Down && n.signal(false, step(above, d, 1), d))
}
fn plan(n: &mut dyn Native, target: P) -> Option<Plan> {
    for d in Dir::ALL {
        if !o::PRINTER_ACCURATE_BLOCK_PLACEMENT.on() && d.axis() != Axis::Y {
            continue;
        }
        let piston = step(target, d, 1);
        if !free(n, piston) || !in_reach(n, piston, 0.0) {
            continue;
        }
        for first in Dir::ALL {
            let head = step(piston, first, 1);
            if first.opposite() == d || !free(n, head) || powered(n, piston, first) {
                continue;
            }
            if let Some((torch, side, slime)) = torch_spot(n, target, piston, head) {
                return Some(Plan { piston, first, facing: d.opposite(), torch, side, slime });
            }
        }
    }
    None
}
/// `getPossiblePowerableTorchPosFace`.
fn torch_spot(n: &dyn Native, target: P, piston_at: P, head: P) -> Option<(P, Dir, Option<P>)> {
    let slimes = o::PRINTER_BEDROCK_BREAKING_USE_SLIMEBLOCK.on() && stack(n, "slime_block").is_some_and(|s| inv::slot_of(n.host(), &s).is_some());
    let open = |p: P| p != target && p != head && free(n, p);
    let floor = |p: P| {
        let q = step(p, Dir::Down, 1);
        if holds_torch(n, q, Dir::Up) {
            return Some((p, Dir::Up, None));
        }
        (slimes && q != target && q != piston_at && q != head && free(n, q)).then_some((p, Dir::Up, Some(q)))
    };
    for base in [piston_at, step(piston_at, Dir::Up, 1)] {
        for d in AROUND {
            let p = step(base, d, 1);
            if !open(p) {
                continue;
            }
            if let Some(f) = floor(p) {
                return Some(f);
            }
            if !slimes && let Some(side) = AROUND.into_iter().find(|s| *s != d && holds_torch(n, step(p, s.opposite(), 1), *s)) {
                return Some((p, side, None));
            }
        }
    }
    let p = step(piston_at, Dir::Down, 1);
    if open(p) { floor(p) } else { None }
}

// ---- the steps of one
impl Job {
    fn blocks_left(&self, n: &dyn Native) -> bool {
        redstone_torch(cli(n, self.torch)) || piston(cli(n, self.piston)) || self.slime.is_some_and(|p| slime(cli(n, p)))
    }
    fn all(&self) -> impl Iterator<Item = P> + '_ {
        [self.piston, self.torch, self.target].into_iter().chain(self.slime)
    }
    /// `setFalse`.
    fn give_up_blocks(&self, n: &dyn Native) {
        for (p, side) in [(Some(self.torch), Dir::Up), (self.slime, Dir::Up), (Some(self.piston), self.facing)] {
            if let Some(p) = p.filter(|p| ours(cli(n, *p))) {
                mark(p, false, side);
            }
        }
    }
    fn work(&mut self, n: &mut dyn Native, now: i64, max: i32) -> i32 {
        match self.state {
            State::Setup if now - self.since > 200 => self.state = State::Fail,
            State::Wait if now == self.since + 1 || now > self.since + 4 => self.state = State::Extended,
            State::Idle if self.since + i64::from(o::PRINTER_BEDROCK_DELAY.i()) < now => {
                self.give_up_blocks(n);
                self.state = if cli(n, self.target).id() == "bedrock" { State::Fail } else { State::Done };
            }
            _ => {}
        }
        match self.state {
            State::Setup => self.setup(n, now, max),
            State::Extended => self.take_down(n, now, max, false),
            State::Fail => self.take_down(n, now, max, true),
            _ => 0,
        }
    }
    fn setup(&mut self, n: &mut dyn Native, now: i64, max: i32) -> i32 {
        let mut done = 0;
        for i in 0..3 {
            if done >= max {
                break;
            }
            if self.set[i] {
                continue;
            }
            let there = match i {
                0 => self.slime.is_none_or(|p| slime(cli(n, p))),
                1 => redstone_torch(cli(n, self.torch)),
                _ => piston(cli(n, self.piston)),
            };
            if there {
                self.set[i] = true;
                continue;
            }
            let ok = match i {
                0 => self.slime.is_some_and(|p| place(n, "slime_block", p, Dir::Up)),
                1 => torch(n, self.torch, self.torch_side),
                _ => place(n, "piston", self.piston, self.first),
            };
            if ok {
                self.set[i] = true;
                done += 1;
            }
        }
        if self.set == [true; 3] {
            self.since = now;
            self.state = State::Wait;
        }
        done
    }
    /// `processBreaking` and `resetFailure`.
    fn take_down(&mut self, n: &mut dyn Native, now: i64, max: i32, failed: bool) -> i32 {
        let mut done = 0;
        let what = if failed { "at + (failure)" } else { "at" };
        let slime_at = self.slime.filter(|p| slime(cli(n, *p)));
        for (name, p) in [("torch", Some(self.torch).filter(|p| redstone_torch(cli(n, *p)))), ("slime", slime_at)] {
            if let Some(p) = p.filter(|_| done < max)
                && attack(n, p, Dir::Up)
            {
                done += 1;
                msg::debug(|| format!("Broke {name} {what} {}", at(p)));
            }
        }
        if done >= max {
            return done;
        }
        if piston(cli(n, self.piston)) && pickaxe(n) && attack(n, self.piston, self.facing) {
            done += 1;
            msg::debug(|| format!("Broke piston {what} {}", at(self.piston)));
        }
        let stands = piston(cli(n, self.piston));
        if failed {
            if !stands {
                self.state = State::Clear;
                self.give_up_blocks(n);
            }
        } else if done < max && !stands && place(n, "piston", self.piston, self.facing) {
            done += 1;
            self.since = now;
            self.state = State::Idle;
        }
        done
    }
}

/// `processRemainder`: our own blocks that are no longer needed, pistons last.
fn clean(n: &mut dyn Native, max: i32) -> i32 {
    let Some(e) = feet(n) else { return 0 };
    let (mut list, late): (Vec<_>, Vec<_>) = {
        let b = lock();
        b.own.iter().filter(|o| !o.1 && near(e, o.0)).map(|o| (o.0, o.2)).partition(|o| !piston(cli(n, o.0)))
    };
    list.extend(late);
    let (mut done, mut tool) = (0, None);
    for (p, side) in list {
        if done >= max {
            break;
        }
        if piston(cli(n, p)) && !*tool.get_or_insert_with(|| pickaxe(n)) {
            continue;
        }
        done += i32::from(attack(n, p, side));
    }
    done
}
/// `scheduledTickHandler`.
pub fn run(n: &mut dyn Native, target: Option<P>, max: i32) -> i32 {
    let Some(e) = feet(n).filter(|_| max > 0) else { return 0 };
    lock().own.retain(|o| ours(cli(n, o.0)));
    let mut done = clean(n, max);
    let (now, mut jobs) = {
        let mut b = lock();
        (b.now, std::mem::take(&mut b.jobs))
    };
    jobs.retain(|j| {
        let left = j.blocks_left(n);
        left || !(matches!(j.state, State::Done | State::Clear | State::Fail) || j.state == State::Setup && now - j.since > 200 || now - j.since > 400)
    });
    for j in &mut jobs {
        if done >= max {
            break;
        }
        if j.all().all(|p| near(e, p)) {
            done += j.work(n, now, max - done);
        }
    }
    let safe = f64::from(o::PRINTER_BEDROCK_BREAKING_RANGE_SAFE.i()).powi(2);
    let close = |t: P| {
        let near = |p: P| (0..3).map(|i| f64::from(p[i] - t[i]).powi(2)).sum::<f64>() < safe;
        jobs.iter().any(|j| (j.target == t || j.all().any(near)) && (!matches!(j.state, State::Clear | State::Done) || j.blocks_left(n)))
    };
    let blocked = target.is_none_or(|t| !near(e, t) || close(t));
    lock().jobs = jobs;
    if done >= max {
        return done;
    }
    let have = |id: &str| stack(n, id).is_some_and(|s| inv::slot_of(n.host(), &s).is_some());
    if !have("piston") || !have("redstone_torch") || litematica::st::block("minecraft:piston").and_then(|s| inv::best_tool(n, s)).is_none() {
        msg::unique(|| "[BedrockBreaking]Items is not prepared, requires Redstone torch, Piston block + haste2 + eff 5 diamond+ pickaxe.".into());
        return done;
    }
    let waited = (cache::millis().saturating_sub(lock().placed)) as f64 > 1000.0 * o::EASY_PLACE_MODE_DELAY.d();
    let Some(target) = target.filter(|_| !blocked && waited) else { return done };
    let Some(t) = plan(n, target) else { return done };
    let mut j = Job { piston: t.piston, facing: t.facing, first: t.first, torch: t.torch, torch_side: t.side, slime: t.slime, target, since: now, state: State::Setup, set: [t.slime.is_none(), false, false] };
    if !j.all().all(|p| near(e, p)) {
        return done;
    }
    msg::debug(|| format!("Will place Torch at {}, facing {}\n Piston at {}, Facing {}, and changes as {}\n Optional Slime at {}", at(t.torch), t.side.name(), at(t.piston), t.first.name(), t.facing.name(), t.slime.map_or("null".into(), |p| format!("BlockPos{{x={}, y={}, z={}}}", p[0], p[1], p[2]))));
    let k = j.setup(n, now, max - done);
    if k > 0 {
        let mut b = lock();
        b.jobs.retain(|o| o.target != target);
        b.jobs.push(j);
    }
    done + k
}
