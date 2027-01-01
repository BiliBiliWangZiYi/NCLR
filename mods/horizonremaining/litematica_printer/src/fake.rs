//! `FakeAccurateBlockPlacement`: the look the server is told while a block that needs it is placed.
use std::sync::{LazyLock, Mutex, MutexGuard};

use litematica::native_api::{Click, Native};
use litematica::pos::{Axis, Dir, P};
use litematica::st::St;
use mod_api::ItemKey;

use crate::cache::hold_for;
use crate::opt::{Get, o};
use crate::states::{self as x, at, cli, dir, state_text};
use crate::{inv, msg};

struct Fake {
    dir: Option<Dir>,
    pub done: bool,
    ticks: i32,
    yaw: f32,
    pitch: f32,
    sent: (f32, f32),
    turns: i32,
    blocks: i32,
    handling: Option<St>,
    item: Option<ItemKey>,
    grindstone: Option<St>,
    queue: Option<(P, St)>,
}
static FAKE: LazyLock<Mutex<Fake>> = LazyLock::new(|| {
    Mutex::new(Fake { dir: None, done: false, ticks: -3, yaw: 0.0, pitch: 0.0, sent: (0.0, 0.0), turns: 0, blocks: 0, handling: None, item: None, grindstone: None, queue: None })
});
fn fake() -> MutexGuard<'static, Fake> {
    FAKE.lock().unwrap_or_else(|e| e.into_inner())
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Placed {
    None,
    Queued,
    Placed,
}

/// `shouldModifyValues`: the look sent instead of the player's own.
pub fn sent_look() -> Option<(f32, f32)> {
    let f = fake();
    let always = || o::EASY_PLACE_MODE.on() && (o::PRINTER_FAKE_ROTATION_AGGRESSIVE.on() || o::PRINTER_SUPPRESS_PACKETS.on());
    (f.ticks > -3 && f.dir.is_some() || always()).then_some((f.yaw, f.pitch))
}
/// The look a placement is worked out with (`ItemPlacementContextMixin`, `ItemUsageContextMixin`):
/// `getRotation`, `getHorizontalDirection` and the nearest direction are faked, the list of nearest
/// directions only with `disableSingleplayerPlacementHandling` off.
pub fn shown(s: St, replaced: bool, own: (f32, f32)) -> Option<(f32, f32)> {
    if x::rotation16(s) || x::ceiling_hanging_sign(s) {
        return sent_look();
    }
    let f = fake();
    let to = f.dir.filter(|_| f.ticks > -3)?;
    // A clicked block comes first in that list, so the look only counts where the click replaces one.
    let own_list = replaced && x::by_list(s) && o::DISABLE_SINGLEPLAYER_HANDLE.on();
    // On a floor or ceiling the facing still is the faked horizontal direction.
    let up_down = x::ordered(own.0, own.1)[0].axis() == Axis::Y;
    if own_list && !(x::face_attached(s) && up_down) {
        return None;
    }
    // Up and down fake no horizontal direction.
    let yaw = if to.axis() == Axis::Y { own.0 } else { f.yaw };
    Some((yaw, if own_list { own.1.signum() * 90.0 } else { f.pitch }))
}
/// The horizontal direction a placement sees (`getHorizontalDirection`).
pub fn flat(own: f32) -> Dir {
    let f = fake();
    let to = f.dir.filter(|d| f.ticks > -3 && d.axis() != Axis::Y);
    x::from_yaw(if to.is_some() { f.yaw } else { own })
}
pub fn busy() -> bool {
    fake().ticks > 0
}
/// `currentHandling`, as a text.
pub fn handling(n: &dyn Native) -> String {
    fake().item.map_or("minecraft:air".into(), |i| inv::item_text(n.host(), i))
}
pub fn keep_ticks() {
    let mut f = fake();
    f.ticks = f.ticks.max(-2);
}
pub fn take_done() -> bool {
    std::mem::take(&mut fake().done)
}
pub fn can_handle(i: Option<ItemKey>) -> bool {
    let f = fake();
    f.item.is_none() || f.item == i
}
fn reset(queue: bool) {
    let mut f = fake();
    f.ticks = -3;
    f.dir = None;
    f.item = None;
    f.grindstone = None;
    f.handling = None;
    f.done = false;
    if queue {
        f.queue = None;
    }
}
/// A Java float in a text.
fn num(v: f32) -> String {
    format!("{v:?}")
}
fn dir_text(d: Option<Dir>) -> &'static str {
    d.map_or("null", Dir::name)
}
/// `canHandleOtherReason`.
fn other_reason(n: &dyn Native, i: Option<ItemKey>) -> String {
    let now = fake().item;
    if now.is_none() {
        return "canHandleOther".into();
    }
    if now == i {
        return "unknown".into();
    }
    let name = |i: Option<ItemKey>| i.and_then(|i| litematica::pick::stack_of(n.host(), &inv::item_text(n.host(), i), 1)).map_or("Air".into(), |s| n.host().hover_name(&s));
    format!("currently handling {} but requested {}", name(now), name(i))
}
/// The start of each client tick.
pub fn tick(n: &mut dyn Native) {
    let Some(v) = x::view(n) else { return reset(true) };
    let ticks = fake().ticks;
    if ticks >= -1 {
        msg::order(|| format!("Requested ticks: {ticks}"));
    }
    let send = {
        let mut f = fake();
        f.turns = 0;
        f.blocks = 0;
        let turned = (f.yaw, f.pitch) != f.sent;
        let send = f.ticks >= -1 && (o::PRINTER_FAKE_ROTATION_AGGRESSIVE.on() || turned);
        if send {
            f.sent = (f.yaw, f.pitch);
        }
        if f.ticks <= -1 {
            f.item = None;
            f.grindstone = None;
            f.handling = None;
        }
        send.then_some(f.sent)
    };
    if let Some((yaw, pitch)) = send {
        let to = fake().dir;
        msg::order(|| format!("Sending look packet{} {} {}", num(yaw), num(pitch), dir_text(to)));
        n.send_look(yaw, pitch);
    }
    if fake().ticks == 0 && o::PRINTER_ONLY_FAKE_ROTATION_MODE.on() {
        from_queue(n);
    }
    let mut f = fake();
    f.ticks -= 1;
    if f.ticks <= -3 {
        f.ticks = -3;
        f.dir = None;
        f.queue = None;
        f.sent = (v.yaw, v.pitch);
    }
}
/// `placeFromQueue`.
pub fn from_queue(n: &mut dyn Native) -> bool {
    let ticks = fake().ticks;
    if ticks > 0 {
        msg::order(|| format!("Requested tick was {ticks}"));
        return false;
    }
    let Some((p, s)) = fake().queue.take() else { return false };
    msg::order(|| "found block to place".into());
    if can_place(n, s, p) {
        if place(n, p, s) {
            return true;
        }
        msg::order(|| "found block to place but placement failed".into());
        if fake().blocks < o::PRINTER_MAX_BLOCKS.i() {
            hold_for(p, false, 500);
        }
    } else {
        msg::order(|| "found block to place but can't place".into());
    }
    reset(true);
    false
}
fn turn(n: &mut dyn Native, yaw: f32, pitch: f32, to: Dir, ticks: i32, force: bool) -> bool {
    let mut f = fake();
    if f.ticks > 0 && !force {
        let (ticks, s) = (f.ticks, f.handling);
        drop(f);
        msg::order(|| format!("Already handling {} for {ticks} ticks", s.map_or("null".into(), state_text)));
        return false;
    }
    (f.dir, f.yaw, f.pitch, f.ticks) = (Some(to), yaw, pitch, ticks);
    let s = f.handling;
    drop(f);
    msg::order(|| format!("Requested {ticks} ticks of handling {} with yaw {} pitch {} direction {}", s.map_or("null".into(), state_text), num(yaw), num(pitch), to.name()));
    n.send_look(yaw, pitch);
    true
}
fn pitch_for(d: Dir) -> f32 {
    match d {
        Dir::Up => -90.0,
        Dir::Down => 90.0,
        _ => 12.0,
    }
}
fn wall_fits(s: St) -> bool {
    let to = fake().dir;
    if x::torch(s) {
        return to == if x::wall_torch(s) { dir(s, "facing").map(Dir::opposite) } else { Some(Dir::Down) };
    }
    !x::face_attached(s) || s.get("face") == Some("wall") || to == dir(s, "facing")
}
/// `requestBlockWithLook`; false waits or fails.
fn with_look(n: &mut dyn Native, s: St, p: P, yaw: f32, pitch: f32, to: Dir) -> bool {
    let delay = o::PRINTER_FAKE_ROTATION_DELAY.i();
    let same = {
        let f = fake();
        f.dir == Some(to) && f.yaw == yaw && f.pitch == pitch
    };
    if delay == 0 {
        if !same && !limited_turn(n, p, yaw, pitch, to) {
            return false;
        }
        return place(n, p, s);
    }
    if busy() && !same {
        msg::order(|| format!("Cannot handle {} at {} because requested orientation look/yaw/pitch differs from current handling state", state_text(s), at(p)));
        return false;
    }
    if !busy() && same {
        return place(n, p, s);
    }
    if fake().queue.is_some() && !queued_first(n) {
        return false;
    }
    delayed(n, s, p, yaw, pitch, to)
}
fn limited_turn(n: &mut dyn Native, p: P, yaw: f32, pitch: f32, to: Dir) -> bool {
    if fake().turns >= o::PRINTER_FAKE_ROTATION_LIMIT_PER_TICKS.i() {
        msg::debug(|| format!("Failure because limited fake rotation per tick {}", at(p)));
        return false;
    }
    fake().turns += 1;
    turn(n, yaw, pitch, to, 0, true)
}
fn queued_first(n: &mut dyn Native) -> bool {
    let holding = || fake().queue.map(|(p, s)| format!("{} at {}", state_text(s), at(p)));
    msg::order(|| format!("Queue is holding {}", holding().unwrap_or_default()));
    if !from_queue(n) {
        return false;
    }
    let Some(q) = holding() else { return true };
    msg::order(|| format!("Tried emptying queue but still holding {q}"));
    false
}
fn delayed(n: &mut dyn Native, s: St, p: P, yaw: f32, pitch: f32, to: Dir) -> bool {
    let same = {
        let f = fake();
        f.ticks <= 0 && f.dir == Some(to) && f.yaw == yaw && f.pitch == pitch
    };
    if same {
        return place(n, p, s);
    }
    if !turn(n, yaw, pitch, to, o::PRINTER_FAKE_ROTATION_DELAY.i(), false) {
        return false;
    }
    if !pick_first(n, s, p) || fake().queue.is_some() {
        reset(true);
        return false;
    }
    fake().queue = Some((p, s));
    msg::order(|| format!("Offered {} at {}", state_text(s), at(p)));
    false
}
fn grindstone(n: &mut dyn Native, s: St, p: P) -> bool {
    let f = dir(s, "facing").unwrap_or(Dir::North);
    let (pitch, to) = match s.get("face") {
        Some("ceiling") => (-90.0, f),
        Some("floor") => (90.0, f),
        _ => (0.0, f.opposite()),
    };
    if busy() || fake().queue.is_some() && !queued_first(n) {
        return false;
    }
    fake().grindstone = Some(s);
    let ok = with_look(n, s, p, x::yaw_for(to), pitch, to);
    if !ok && fake().queue.is_none() {
        reset(true);
    }
    ok
}
/// `requestFakePlacement`.
pub fn request(n: &mut dyn Native, s: St, p: P) -> Placed {
    if start(n, s, p) {
        return Placed::Placed;
    }
    if fake().queue.is_some_and(|(q, t)| q == p && x::same(t, s)) { Placed::Queued } else { Placed::None }
}
fn start(n: &mut dyn Native, s: St, p: P) -> bool {
    if s.id() == "grindstone" && fake().grindstone.is_none() {
        return grindstone(n, s, p);
    }
    let ok = can_place(n, s, p);
    let no_item = litematica::pick::build_item(n, s, Some(p)).is_none();
    if !ok || s.is_air() || no_item {
        msg::order(|| format!("Cannot place {} at {}", state_text(s), at(p)));
        msg::order(|| format!("Reason : {} {} {}", if ok { "" } else { "cannotPlace" }, if s.is_air() { "isAir" } else { "" }, if no_item { "materialWasAir" } else { "" }));
        return false;
    }
    let sneak = x::sneaking(n);
    let flat = |n: &mut dyn Native, to: Dir| with_look(n, s, p, x::yaw_for(to), 12.0, to);
    let none = |what: &str| {
        msg::order(|| format!("Cannot derive vanilla {what} for {} at {}", state_text(s), at(p)));
        false
    };
    if x::wall_hanging_sign(s) {
        return flat(n, dir(s, "facing").unwrap_or(Dir::North).opposite());
    }
    if x::ceiling_hanging_sign(s) {
        let Some(yaw) = x::ceiling_yaw(n, p, s, sneak) else { return none("ceiling hanging sign yaw") };
        return with_look(n, s, p, yaw, 12.0, x::from_yaw(yaw));
    }
    if x::dripleaf(s) {
        let Some(to) = x::dripleaf_look(n, p, s) else { return none("dripleaf facing") };
        return flat(n, to);
    }
    if x::speleothem(s) {
        let Some(to) = x::speleothem_look(n, p, s, sneak) else { return none("speleothem direction") };
        return with_look(n, s, p, 0.0, pitch_for(to), to);
    }
    if x::faces(s) {
        let Some(to) = x::face_look(n, p, s, None) else { return none("multiface/vine direction") };
        return with_look(n, s, p, x::yaw_for(to), pitch_for(to), to);
    }
    if x::rotation16(s) {
        let yaw = x::rotation16_yaw(s);
        return with_look(n, s, p, yaw, 12.0, x::from_yaw(yaw));
    }
    if x::front_and_top(s) {
        let Some(to) = x::front_top_look(s) else { return place(n, p, s) };
        let yaw = if to.axis() == Axis::Y { x::front_top_horizontal(s) } else { to };
        return with_look(n, s, p, x::yaw_for(yaw), pitch_for(to), to);
    }
    let data = x::facing_data(s);
    let free = matches!(s.id(), "hopper" | "end_rod") || x::shulker_box(s) || x::lightning_rod(s);
    if free || !s.has("facing") && !x::rail(s) && !x::torch(s) || data.is_none() && !x::rail(s) && !x::torch(s) {
        return place(n, p, s);
    }
    let f = if x::torch(s) {
        Some(if x::wall_torch(s) { dir(s, "facing").unwrap_or(Dir::North).opposite() } else { Dir::Down })
    } else {
        x::facing(s).or_else(|| x::rail(s).then(|| x::rail_face(s)))
    };
    let Some(f) = f else { return place(n, p, s) };
    let (kind, reversed) = data.map_or((0, false), |d| (d.kind, d.reversed));
    let mut pitch = 12.0;
    let to = match kind {
        0 | 1 => Some(if reversed { f.opposite() } else { f }),
        2 => {
            let f = dir(s, "facing").unwrap_or(f);
            pitch = match s.get("face") {
                Some("ceiling") => -90.0,
                Some("floor") => 90.0,
                _ => 12.0,
            };
            Some(if s.get("face") == Some("wall") { f.opposite() } else { f })
        }
        3 => Some(f.counter_clockwise()),
        5 if !matches!(s.get("attachment"), Some("floor" | "ceiling")) => None,
        _ => Some(f),
    };
    let ready = {
        let f = fake();
        to.is_none() || f.ticks <= 0 && f.dir == to && f.yaw == 0.0 && f.pitch == pitch
    };
    let Some(to) = to.filter(|_| kind == 2 || !(ready && wall_fits(s))) else { return place(n, p, s) };
    if to.axis() == Axis::Y {
        pitch = pitch_for(to);
    }
    let yaw = x::yaw_for(to);
    if o::PRINTER_FAKE_ROTATION_DELAY.i() == 0 {
        if fake().dir != Some(to) && !limited_turn(n, p, yaw, pitch, to) {
            return false;
        }
        return place(n, p, s);
    }
    let (now, y0, p0) = {
        let f = fake();
        (f.dir, f.yaw, f.pitch)
    };
    if busy() && (now.is_some_and(|d| d != to) || pitch != 12.0 && pitch != p0 || yaw != 0.0 && yaw != y0 || !wall_fits(s)) {
        msg::order(|| {
            let mut why = String::from("Failure because of isHandling ");
            if now.is_some_and(|d| d != to) {
                why += &format!("lookRefdir {} is different from {} ", to.name(), dir_text(now));
            }
            if pitch != 12.0 && pitch != p0 {
                why += &format!("fp {} is different from {} ", num(pitch), num(p0));
            }
            if yaw != 0.0 && yaw != y0 {
                why += &format!("fy {} is different from {} ", num(yaw), num(y0));
            }
            if !wall_fits(s) {
                why += "cannot place wall mounted ";
            }
            format!("Cannot handle {} at {}{why}", state_text(s), at(p))
        });
        return false;
    }
    if !busy() && now == Some(to) && pitch == p0 && yaw == y0 {
        return place(n, p, s);
    }
    if fake().queue.is_some() && !queued_first(n) {
        return false;
    }
    delayed(n, s, p, yaw, pitch, to)
}
fn fits_here(n: &mut dyn Native, p: P, s: St) -> bool {
    n.survives(p, s) || x::stem_as_leaf(n, p, s, None)
}
/// `canPlace`.
pub fn can_place(n: &mut dyn Native, s: St, p: P) -> bool {
    if !o::PRINTER_FAKE_ROTATION.on() {
        return true;
    }
    let sneak = x::sneaking(n);
    let why = if !fits_here(n, p, s) {
        "state cannot survive"
    } else if x::dripleaf(s) && x::dripleaf_look(n, p, s).is_none() {
        "vanilla dripleaf placement would use a different facing"
    } else if x::speleothem(s) && x::speleothem_look(n, p, s, sneak).is_none() {
        "vanilla speleothem placement would produce a different state"
    } else if !x::can_segments(n, p, s, None, sneak) {
        "vanilla segmented placement would keep a different existing state"
    } else if !x::can_moss(n, p, s) {
        "vanilla moss carpet placement would produce a different derived state"
    } else if !x::can_lantern(n, p, s) {
        "vanilla lantern placement would use a different hanging state"
    } else if x::faces(s) && x::face_look(n, p, s, None).is_none() {
        "vanilla multiface/vine placement would add a wrong or unsupported face"
    } else if s.id() == "end_rod" && dir(s, "facing").is_some_and(|f| x::rod_reversed(s, cli(n, litematica::pos::step(p, f.opposite(), 1)))) {
        "vanilla end rod placement would reverse it"
    } else {
        ""
    };
    if !why.is_empty() {
        msg::order(|| format!("Cannot place {} at {} because {why}", state_text(s), at(p)));
        return false;
    }
    let item = inv::stack_for(n, s, p).map(|i| i.item());
    if !can_handle(item) {
        msg::order(|| format!("Cannot handle {} at {}{}", state_text(s), at(p), other_reason(n, item)));
        return false;
    }
    let f = fake();
    if s.id() == "grindstone" {
        if f.grindstone.is_none() {
            msg::order(|| "No stateGrindStone was found".into());
        }
        return f.grindstone.is_some_and(|g| g.get("face") == s.get("face") && g.get("facing") == s.get("facing"));
    }
    let Some(h) = f.handling else { return true };
    if x::front_and_top(h) || x::front_and_top(s) {
        return x::front_and_top(h) && x::front_and_top(s) && h.get("orientation") == s.get("orientation");
    }
    !directional(h) || x::facing(h) == x::facing(s)
}
/// `DirectionalBlock` or `HorizontalDirectionalBlock`, not the face-attached ones.
fn directional(s: St) -> bool {
    let id = s.id();
    x::piston_base(s)
        || x::bed(s)
        || x::fence_gate(s)
        || x::trapdoor(s)
        || x::glazed(s)
        || x::lightning_rod(s)
        || matches!(
            id,
            "observer" | "end_rod" | "piston_head" | "repeater" | "comparator" | "carved_pumpkin" | "jack_o_lantern" | "cocoa" | "loom" | "stonecutter" | "big_dripleaf" | "big_dripleaf_stem" | "chiseled_bookshelf" | "dried_ghast"
        )
}
/// `placeBlock`.
fn place(n: &mut dyn Native, p: P, s: St) -> bool {
    msg::debug(|| format!("Handling placeBlock for {} and state {}", at(p), state_text(s)));
    let fail = |why: &str| {
        msg::debug(|| format!("Handling placeBlock failed {why} {}", at(p)));
        false
    };
    if fake().blocks >= o::PRINTER_MAX_BLOCKS.i() {
        msg::debug(|| format!("Handling placeBlock failed due to limiting max block{}", at(p)));
        return false;
    }
    let (to, yaw, pitch) = {
        let f = fake();
        (f.dir, f.yaw, f.pitch)
    };
    let sneak = x::sneaking(n);
    if !fits_here(n, p, s) {
        return fail("because state cannot survive at");
    }
    if !x::can_moss(n, p, s) {
        return fail("because moss carpet derived state would differ at");
    }
    if !x::can_lantern(n, p, s) {
        return fail("because lantern hanging state is not placeable at");
    }
    if x::rotation16(s) && !x::can_rotation16(s, yaw) {
        return fail("because yaw rotation would derive a different state at");
    }
    if x::ceiling_hanging_sign(s) && !x::can_ceiling_hanging(n, p, s, yaw, sneak) {
        return fail("because ceiling hanging sign rotation would differ at");
    }
    if x::front_and_top(s) && !x::can_front_top(s, to, x::from_yaw(yaw)) {
        return fail("because front/top orientation would differ at");
    }
    if x::dripleaf(s) && x::dripleaf_look(n, p, s).is_none() {
        return fail("because dripleaf facing is no longer placeable at");
    }
    if x::speleothem(s) && x::speleothem_look(n, p, s, sneak).is_none() {
        return fail("because speleothem direction is no longer placeable at");
    }
    let client = cli(n, p);
    if !x::replaceable(client) && !x::can_segments(n, p, s, None, sneak) {
        msg::debug(|| format!("Client block position was not replaceable at {}", at(p)));
        return false;
    }
    let click = if x::trapdoor(s) {
        let side = if s.get("half") == Some("bottom") { Dir::Up } else { Dir::Down };
        Some(Click { pos: p, side, at: x::hit_vec(p, s, side) })
    } else {
        x::vanilla_click(n, p, s, client, Dir::North, sneak, x::ordered(yaw, pitch))
    };
    let Some(click) = click else { return fail("because vanilla click target is not valid at") };
    if !crate::printer::in_reach(n, click.pos, 0.0) {
        hold_for(p, false, 500);
        msg::debug(|| format!("Handling placeBlock skipped, click target out of server reach for {}", at(p)));
        return false;
    }
    if !x::can_derive(n, s, click) {
        return fail("because vanilla placement would derive a different state at");
    }
    if !pick_first(n, s, p) {
        msg::debug(|| format!("Cannot pick block for {}", at(p)));
        return false;
    }
    let item = inv::stack_for(n, s, p).map(|i| i.item());
    if item.is_none() || item != fake().item || !crate::printer::pick_state(n, s, p) {
        let now = fake().item;
        let text = |i: Option<ItemKey>| i.map_or("minecraft:air".into(), |i| inv::item_text(n.host(), i));
        msg::debug(|| format!("Handling placeBlock failed due to pickBlock assertion failure{} wanted item :{} current handling : {}", at(p), text(item), text(now)));
        return false;
    }
    msg::order(|| format!("Placing {} at {} stack at hand is {}", x::desc(s), at(p), inv::stack_text(n.host(), inv::main_hand(n.host()).as_ref())));
    let ticks = fake().ticks;
    msg::debug(|| format!("Placing {} at {} facing : {}", x::desc(s), at(p), dir_text(x::facing(s))));
    msg::debug(|| format!("Player facing is set to : {} Yaw : {} Pitch : {} ticks : {ticks} for pos {}", dir_text(to), num(yaw), num(pitch), at(p)));
    if !crate::printer::click(n, click) {
        return fail("because interaction was not consumed at");
    }
    inv::used_one(n.host());
    let mut f = fake();
    f.blocks += 1;
    if !litematica::pick::creative(n.host()) && inv::last_count() <= 0 && o::PRINTER_SLEEP_STACK_EMPTIED.i() > 0 {
        f.done = true;
        crate::cache::emptied_sleep();
    }
    if f.queue.is_none() {
        f.item = None;
        f.handling = None;
    }
    drop(f);
    crate::cache::hold(p, false);
    crate::cache::placed_now(0);
    true
}
/// `pickFirst`.
fn pick_first(n: &mut dyn Native, s: St, p: P) -> bool {
    if !crate::printer::pick_state(n, s, p) {
        return false;
    }
    let item = inv::stack_for(n, s, p).map(|i| i.item());
    let mut f = fake();
    f.item = item;
    f.handling = Some(s);
    f.ticks = f.ticks.max(0);
    true
}
