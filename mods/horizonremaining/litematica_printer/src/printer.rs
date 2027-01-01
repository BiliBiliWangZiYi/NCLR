//! `Printer.doPrinterAction` and what it calls: the walk over the blocks in range.
use litematica::native_api::{Click, Native, Used, is_container};
use litematica::pick;
use litematica::pos::{Axis, Dir, P, SelBox, step};
use litematica::st::St;
use mod_api::{ClientHost, ItemStack};

use crate::cache::{self as c, blame, hold, hold_for};
use crate::fake::{self, Placed};
use crate::opt::{Get, o};
use crate::redstone as red;
use crate::states::{self as x, at, cli, desc, dir, one_of, same, sch};
use crate::{bedrock, breaker, inv, msg};

// ---- small steps
/// `interactBlockConsumed`.
pub fn click(n: &mut dyn Native, k: Click) -> bool {
    let done = inv::interact(n, k) == Used::Success;
    if done {
        c::placed_now(0);
    }
    done
}
fn on_top(p: P) -> Click {
    Click { pos: p, side: Dir::Up, at: x::center(p) }
}
/// `doSchematicWorldPickBlock` of a stack.
pub fn pick_stack(n: &mut dyn Native, s: Option<&ItemStack>) -> bool {
    let Some(s) = s else { return false };
    if !fake::can_handle(Some(s.item())) {
        msg::order(|| format!("Cannot handle block {}, handling other", inv::hover(n.host(), s)));
        return false;
    }
    if o::USE_INVENTORY_CACHE.on() {
        return inv::swap_to(n, s);
    }
    let all = inv::stacks(n.host());
    pick::to_hand(n, pick::find_slot(&all, s), s);
    let hand = inv::main_hand(n.host());
    inv::exact(n.host(), hand.as_ref(), Some(s))
}
/// `doSchematicWorldPickBlock` of a state.
pub fn pick_state(n: &mut dyn Native, s: St, p: P) -> bool {
    let Some(stack) = inv::stack_for(n, s, p) else { return false };
    if !fake::can_handle(Some(stack.item())) {
        msg::order(|| format!("Cannot handle block {}, handling other", inv::hover(n.host(), &stack)));
        return false;
    }
    if o::USE_INVENTORY_CACHE.on() {
        let ok = inv::swap_to(n, &stack);
        msg::debug(|| format!("Swapped to {} at {} with result {ok}", inv::hover(n.host(), &stack), at(p)));
        return ok;
    }
    pick::pick_from_schematic(n, Some(&stack), p);
    let hand = inv::main_hand(n.host());
    inv::exact(n.host(), hand.as_ref(), Some(&stack))
}
/// `canPickBlock`.
fn can_pick(n: &mut dyn Native, s: St, p: P) -> bool {
    let Some(stack) = inv::stack_for(n, s, p) else {
        msg::debug(|| format!("Cannot pick block {} at {} because no stack", x::name_text(s), at(p)));
        return false;
    };
    if o::USE_INVENTORY_CACHE.on() && !inv::inv().items.is_empty() {
        return inv::swap_to(n, &stack);
    }
    let ok = inv::can_pick_item(n.host(), Some(&stack));
    if !ok {
        let why = if inv::slot_of(n.host(), &stack).is_some() { "not in hotbar" } else { "no slot" };
        msg::debug(|| format!("Cannot pick block {} at {} because {why}", x::name_text(s), at(p)));
    }
    ok
}
fn one(h: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    pick::stack_of(h, &format!("minecraft:{id}"), 1)
}
fn pick_tool(n: &mut dyn Native, kind: &str) -> bool {
    let s = if pick::creative(n.host()) { one(n.host(), &format!("iron{kind}")) } else { inv::find_tool(n.host(), kind) };
    pick_stack(n, s.as_ref())
}
/// After a click that used one: counted, held back, and slept over when the stack is empty.
fn used(n: &dyn Native, p: P, clicked: bool, ms: Option<u64>) {
    inv::used_one(n.host());
    match ms {
        Some(ms) => hold_for(p, clicked, ms),
        None => hold(p, clicked),
    }
    c::sleep_if_emptied();
}
/// Picks the state's item, clicks and counts it.
fn place(n: &mut dyn Native, s: St, p: P, k: Click) -> bool {
    pick_state(n, s, p) && click(n, k) && {
        used(n, p, false, None);
        true
    }
}
fn eye(h: &dyn ClientHost) -> Option<[f64; 3]> {
    litematica::trace::View::of(h).map(|v| v.eye)
}
fn box_distance(p: P, e: [f64; 3]) -> f64 {
    (0..3).map(|i| (f64::from(p[i]) - e[i]).max(e[i] - f64::from(p[i]) - 1.0).max(0.0).powi(2)).sum()
}
fn reach2(h: &dyn ClientHost, margin: f64) -> f64 {
    (pick::reach(h) + 1.0 - margin).powi(2)
}
/// `isWithinServerReach`.
pub fn in_reach(n: &dyn Native, p: P, margin: f64) -> bool {
    eye(n.host()).is_some_and(|e| box_distance(p, e) < reach2(n.host(), margin))
}

// ---- shelves and bookshelves
fn slots(n: &dyn Native, p: P, schematic: bool, count: usize) -> Option<Vec<Option<ItemStack>>> {
    let t = if schematic { litematica::app::lock().manager.world.tile(p).cloned() } else { n.tile(p) }?;
    Some(litematica::inv::items(n.host(), &t, count))
}
fn matches(a: Option<&ItemStack>, b: Option<&ItemStack>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.same_item(b) && a.count() == b.count() && a.same_components(b),
        _ => false,
    }
}
fn shelf_size(s: St, cl: St) -> Option<usize> {
    if !same(s, cl) {
        return None;
    }
    if x::chiseled_bookshelf(s) { Some(6) } else { x::shelf(s).then_some(3) }
}
/// The first slot that differs, with what is wanted and what is there.
fn shelf_differs(n: &dyn Native, p: P, s: St, cl: St) -> Option<(usize, Option<ItemStack>, Option<ItemStack>)> {
    let count = shelf_size(s, cl)?;
    let want = slots(n, p, true, count).unwrap_or_else(|| vec![None; count]);
    let have = slots(n, p, false, count);
    let have = have.unwrap_or_else(|| vec![None; count]);
    (0..count).find(|i| !matches(want[*i].as_ref(), have[*i].as_ref())).map(|i| (i, want[i].clone(), have[i].clone()))
}
fn satisfied(n: &dyn Native, p: P, s: St, cl: St) -> bool {
    same(s, cl) && shelf_differs(n, p, s, cl).is_none()
}
fn slot_point(p: P, face: Dir, rows: usize, columns: usize, slot: usize) -> [f64; 3] {
    let x0 = ((slot % columns) as f64 + 0.5) / columns as f64;
    let y0 = 1.0 - ((slot / columns) as f64 + 0.5) / rows as f64;
    let [a, b, d] = p.map(f64::from);
    match face {
        Dir::North => [a + 1.0 - x0, b + y0, d],
        Dir::South => [a + x0, b + y0, d + 1.0],
        Dir::West => [a, b + y0, d + x0],
        Dir::East => [a + 1.0, b + y0, d + 1.0 - x0],
        _ => x::center(p),
    }
}
fn empty_hand(n: &mut dyn Native) -> bool {
    let all = inv::stacks(n.host());
    let now = inv::selected(n.host());
    let empty = |i: &usize| all.get(*i).is_none_or(|s| s.is_none());
    if !empty(&now) {
        if let Some(s) = (0..9).find(empty) {
            n.select_slot(s);
        } else if let Some(s) = (9..all.len()).find(empty).filter(|_| n.own_menu()) {
            n.swap_slots(s, now);
        } else {
            return false;
        }
    }
    inv::clear();
    inv::main_hand(n.host()).is_none()
}
fn exact_hand(n: &mut dyn Native, want: &ItemStack) -> bool {
    if pick::creative(n.host()) {
        return pick_stack(n, Some(want)) && matches(inv::main_hand(n.host()).as_ref(), Some(want));
    }
    let all = inv::stacks(n.host());
    let now = inv::selected(n.host());
    let has = |i: &usize| matches(all.get(*i).and_then(|s| s.as_ref()), Some(want));
    if !has(&now) {
        if let Some(s) = (0..9).find(has) {
            n.select_slot(s);
        } else if let Some(s) = (9..all.len()).find(has).filter(|_| n.own_menu()) {
            let to = (0..9).find(|i| all.get(*i).is_none_or(|s| s.is_none())).unwrap_or(now);
            n.swap_slots(s, to);
            n.select_slot(to);
        } else {
            return false;
        }
    }
    inv::clear();
    matches(inv::main_hand(n.host()).as_ref(), Some(want))
}
fn in_tag(h: &dyn ClientHost, i: mod_api::ItemKey, tag: &str) -> bool {
    let tags = h.tags();
    mod_api::Identifier::parse(tag).ok().and_then(|t| tags.key(&t)).and_then(|t| tags.is_in_tag(i, t)) == Some(true)
}
/// `tryFixChiseledBookshelf` and `tryFixShelf`.
fn fix_shelf(n: &mut dyn Native, p: P, s: St, cl: St) -> bool {
    let Some((slot, want, have)) = shelf_differs(n, p, s, cl) else { return false };
    let books = x::chiseled_bookshelf(s);
    let name = |i: &ItemStack, h: &dyn ClientHost| h.hover_name(i);
    if !books && cl.flag("powered") {
        blame(p, format!("{} at {} requires an unpowered shelf for safe slot update", desc(s), at(p)), p);
        return false;
    }
    if n.tile(p).is_none() {
        return false;
    }
    let face = dir(cl, "facing").unwrap_or(Dir::North);
    let k = Click { pos: p, side: face, at: if books { slot_point(p, face, 2, 3, slot) } else { slot_point(p, face, 1, 3, slot) } };
    let after = || {
        inv::clear();
        hold_for(p, true, 400);
        c::sleep_if_emptied();
        c::placed_now(200);
    };
    if have.is_some() && (books || want.is_none()) {
        if !empty_hand(n) {
            let what = if books { "remove a book" } else { "remove shelf item" };
            blame(p, format!("{} at {} requires an empty hotbar slot to {what}", desc(s), at(p)), p);
            return false;
        }
        let r = inv::interact(n, k);
        let done = r == Used::Success || !books && r != Used::Fail;
        if done {
            after();
        }
        return done;
    }
    let Some(want) = want else { return false };
    if books {
        let book = in_tag(n.host(), want.item(), "minecraft:bookshelf_books");
        if !book || !pick_stack(n, Some(&want)) {
            blame(p, format!("{} at {} requires {}", desc(s), at(p), name(&want, n.host())), p);
            return false;
        }
        if !click(n, k) {
            return false;
        }
        used(n, p, true, Some(400));
        c::placed_now(200);
        return true;
    }
    if !exact_hand(n, &want) {
        blame(p, format!("{} at {} requires exact shelf stack {} x{}", desc(s), at(p), name(&want, n.host()), want.count()), p);
        return false;
    }
    let done = inv::interact(n, k) == Used::Success;
    if done {
        after();
    }
    done
}

// ---- candles and fires
fn light_differs(cl: St, s: St) -> bool {
    (x::campfire(cl) || x::candle(cl) || x::candle_cake(cl)) && cl.has("lit") && s.has("lit") && cl.get("lit") != s.get("lit")
}
fn fix_light(n: &mut dyn Native, cl: St, s: St, p: P) -> bool {
    if !light_differs(cl, s) {
        return false;
    }
    if s.flag("lit") {
        if cl.flag("waterlogged") || cl.flag("lit") {
            return false;
        }
        let steel = one(n.host(), "flint_and_steel");
        let charge = one(n.host(), "fire_charge");
        let has = |s: &Option<ItemStack>| s.as_ref().is_some_and(|s| inv::slot_of(n.host(), s).is_some());
        let light = if pick::creative(n.host()) || has(&steel) { steel } else if has(&charge) { charge } else { None };
        if !pick_stack(n, light.as_ref()) || !click(n, on_top(p)) {
            return false;
        }
        used(n, p, true, Some(400));
    } else {
        let mut k = on_top(p);
        if x::campfire(cl) {
            if !pick_tool(n, "_shovel") {
                return false;
            }
        } else {
            if inv::main_hand(n.host()).is_some() {
                return false;
            }
            if x::candle_cake(cl) {
                k.at[1] = f64::from(p[1]) + 0.75;
            }
        }
        if !click(n, k) {
            return false;
        }
        hold_for(p, true, 400);
        if x::campfire(cl) {
            c::sleep_if_emptied();
        }
    }
    c::placed_now(200);
    true
}
fn candle_on_cake(n: &mut dyn Native, s: St, cl: St, p: P) -> bool {
    if cl.int("bites") != 0 {
        return false;
    }
    let candle = one(n.host(), &s.id().replace("_cake", ""));
    if !pick_stack(n, candle.as_ref()) || !click(n, on_top(p)) {
        return false;
    }
    used(n, p, true, Some(400));
    c::placed_now(200);
    true
}

/// `updateSignText`: the schematic's text, sent as the front's.
fn sign_text(n: &mut dyn Native, p: P) {
    let s = sch(p);
    if !(x::wall_sign(s) || x::standing_sign(s)) || c::held(p, false) || c::cache().signs.contains(&p) || n.host().current_screen().is_some() {
        return;
    }
    let Some(want) = litematica::app::lock().manager.world.tile(p).cloned() else { return };
    let Some(have) = n.tile(p) else { return };
    let lines = |n: &dyn Native, t: &litematica::nbt::Compound| -> Vec<String> {
        let l: Vec<String> = t.compound("back_text").list("messages").iter().map(|m| litematica::pm::component_text(n.host(), m)).collect();
        (0..4).map(|i| l.get(i).cloned().unwrap_or_default()).collect()
    };
    c::cache().signs.insert(p);
    if lines(n, &have).iter().any(|l| !l.is_empty()) {
        return msg::debug(|| format!("Text already exists in {}", at(p)));
    }
    msg::debug(|| format!("Tries to copy sign text in {}", at(p)));
    let text = lines(n, &want);
    n.sign_text(p, true, [&text[0], &text[1], &text[2], &text[3]]);
}

// ---- where to print
fn bounds(b: &SelBox) -> Option<(P, P)> {
    b.bb().map(|b| (b.min, b.max))
}
fn enabled_boxes(p: P, near: impl Fn(&litematica::manager::Part) -> bool) -> Vec<SelBox> {
    let a = litematica::app::lock();
    let parts = a.manager.parts_in(litematica::pos::chunk(p)).iter().filter(|q| near(q));
    parts.filter_map(|q| a.manager.get(q.placement)).flat_map(|pl| pl.boxes(litematica::placement::Req::Placement)).map(|b| b.1).collect()
}
/// `findEnabledBoxContaining`.
fn box_at(p: P) -> Option<SelBox> {
    enabled_boxes(p, |q| q.bb.contains(p)).into_iter().find(|b| b.bb().is_some_and(|b| b.contains(p)))
}
/// `collectAutoPrintBoxes`: the aimed box, the one stood in, then the others by distance.
fn auto_boxes(aim: P, feet: P, eye: [f64; 3], range: P) -> Vec<SelBox> {
    let mut out: Vec<SelBox> = vec![];
    let add = |out: &mut Vec<SelBox>, b: SelBox| {
        let Some((lo, hi)) = bounds(&b) else { return };
        let near = (0..3).all(|i| hi[i] >= feet[i] - range[i] && lo[i] <= feet[i] + range[i]);
        if near && !out.iter().any(|o| o.pos1 == b.pos1 && o.pos2 == b.pos2) {
            out.push(b);
        }
    };
    for b in [box_at(aim), box_at(feet)].into_iter().flatten() {
        add(&mut out, b);
    }
    let fixed = out.len();
    for cx in (feet[0] - range[0]) >> 4..=(feet[0] + range[0]) >> 4 {
        for cz in (feet[2] - range[2]) >> 4..=(feet[2] + range[2]) >> 4 {
            for b in enabled_boxes([cx << 4, 0, cz << 4], |_| true) {
                add(&mut out, b);
            }
        }
    }
    let far = |b: &SelBox| bounds(b).map_or(f64::MAX, |(lo, hi)| (0..3).map(|i| (eye[i] - eye[i].clamp(f64::from(lo[i]), f64::from(hi[i]) + 1.0)).powi(2)).sum());
    out[fixed..].sort_by(|a, b| far(a).total_cmp(&far(b)));
    out
}

/// `doEasyPlaceNormally`, for ranges of zero: only the block looked at.
fn aimed_only(n: &mut dyn Native, fake_only: bool) -> Used {
    let Some(v) = x::view(n) else { return Used::Pass };
    let hit = litematica::trace::generic(n.host(), &litematica::app::lock(), &v, 6.0, true, false, None);
    let (p, side) = match hit {
        Some(litematica::trace::Target::Schematic(h) | litematica::trace::Target::Vanilla(h)) => (h.pos, h.side),
        _ => return Used::Pass,
    };
    if fake_only && c::held(p, false) {
        msg::debug(|| format!("Passed because position {} is cached", at(p)));
        return Used::Pass;
    }
    let (s, cl) = (sch(p), cli(n, p));
    if fix_shelf(n, p, s, cl) {
        return Used::Success;
    }
    if shelf_size(s, cl).is_some() && shelf_differs(n, p, s, cl).is_some() {
        shelf_waits(p, s);
        return Used::Fail;
    }
    if satisfied(n, p, s, cl) || s.is_air() {
        if fake_only {
            msg::debug(|| format!("Passed because position {} is satisfied", at(p)));
        }
        return Used::Fail;
    }
    let ask = |n: &mut dyn Native| if fake::request(n, s, p) != Placed::None { Used::Success } else { Used::Fail };
    if fake_only {
        let item = pick::as_item(n.host(), s).map(|i| i.item());
        if fake::can_handle(item) && can_pick(n, s, p) {
            msg::order(|| format!("Requested {} at {}", x::state_text(s), at(p)));
            return ask(n);
        }
        msg::debug(|| format!("Passed because position {} cannot pick block or cannot handle other, handling {}", at(p), fake::handling(n)));
        return Used::Fail;
    }
    let flat = x::looking(n);
    if x::upper_half(s) || !n.survives(p, s) && !x::stem_as_leaf(n, p, s, Some(flat)) {
        return Used::Fail;
    }
    let Some(stack) = pick::material_item(n.host(), s) else { return Used::Fail };
    pick::pick_from_schematic(n, Some(&stack), p);
    if pick::used_hand(n.host(), &stack).is_none() {
        return Used::Fail;
    }
    let exact = o::PRINTER_ACCURATE_BLOCK_PLACEMENT.on();
    if o::PRINTER_FAKE_ROTATION.on() && !exact {
        return ask(n);
    }
    let sneak = x::sneaking(n);
    let yaw = x::yaw(n);
    let vertical = x::vertical(n);
    if x::rotation16(s) && !x::can_rotation16(s, yaw)
        || !x::can_segments(n, p, s, Some(flat), sneak)
        || x::dripleaf(s) && !x::can_dripleaf(n, p, s, flat)
        || x::speleothem(s) && !x::can_speleothem(n, p, s, vertical, sneak)
        || !x::can_moss(n, p, s)
        || !x::can_lantern(n, p, s)
    {
        return Used::Fail;
    }
    let order = x::order_of(n);
    let k = if exact {
        Click { pos: p, side: x::click_side(s, side, cl), at: protocol_hit(p, s) }
    } else {
        if x::wall_hanging_sign(s) && !x::can_wall_hanging(s, &order, x::hanging_side(n, p, s))
            || x::ceiling_hanging_sign(s) && !x::can_ceiling_hanging(n, p, s, yaw, sneak)
            || x::faces(s) && x::face_look(n, p, s, Some(order)).is_none()
        {
            return Used::Fail;
        }
        let Some(k) = x::vanilla_click(n, p, s, cl, side, sneak, order) else { return Used::Fail };
        k
    };
    if !x::can_derive(n, s, k) || !click(n, k) {
        return Used::Fail;
    }
    used(n, p, false, None);
    Used::Success
}
/// `doEasyPlaceFakeRotation` (easyPlaceMode++).
pub fn fake_only(n: &mut dyn Native) -> Used {
    if fake::busy() {
        msg::debug(|| "Passed because already handling something".into());
        return Used::Pass;
    }
    fake::keep_ticks();
    aimed_only(n, true)
}
fn shelf_waits(p: P, s: St) {
    if !c::has_cause(p) {
        let what = if x::chiseled_bookshelf(s) { "bookshelf" } else { "shelf" };
        c::cause(p, format!("{} at {} requires {what} contents update", desc(s), at(p)), Some(p));
    }
    msg::unique(|| c::reason_of(p));
}
/// `applyCarpetProtocolHitVec`.
fn protocol_hit(p: P, s: St) -> [f64; 3] {
    if o::EASY_PLACE_PROTOCOL.s() == "v3" { litematica::easy::hit_v3(p, s, x::corner(p)) } else { litematica::easy::hit_v2(p, s, x::corner(p)) }
}

/// What became of one position.
enum Step {
    Next,
    /// Clicks made here.
    Did(i32),
    /// The whole pass is over.
    End,
}
use Step::{Did, End, Next};

/// Everything the walk keeps the same.
struct Pass {
    clear: bool,
    cobble: bool,
    snow: bool,
    protocol: bool,
    breaks: bool,
    flips: bool,
    smart: bool,
    bedrock: bool,
    creative: bool,
    max: i32,
    order: [Dir; 6],
    primary: Dir,
    flat: Dir,
    area: Option<SelBox>,
}

/// `doPrinterAction`.
pub fn action(n: &mut dyn Native) -> Used {
    inv::inv().changes = 0;
    if !o::DEBUG_MESSAGE.on() {
        c::clear_causes();
    }
    let bedrock = o::PRINTER_BEDROCK_BREAKING.on();
    if !bedrock {
        bedrock::clear();
    }
    let max = o::PRINTER_MAX_BLOCKS.i();
    fake::keep_ticks();
    if breaker::busy() {
        msg::bar("Handling breakBlock!");
        return Used::Success;
    }
    if o::PRINTER_ALLOW_INVENTORY_OPERATIONS.on() {
        crate::inputs::execute(n);
        msg::bar("Handling inventory operation!");
        return Used::Pass;
    }
    crate::inputs::clear();
    if c::delayed() {
        msg::bar("Handling delay");
        return Used::Pass;
    }
    c::cache().sleeping = false;
    let Some(v) = x::view(n) else { return Used::Pass };
    let feet3 = n.host().local_player().and_then(|p| p.entity().position(n.host())).unwrap_or(v.at);
    let feet = feet3.map(|v| v.floor() as i32);
    let hit = litematica::trace::generic(n.host(), &litematica::app::lock(), &v, 6.0, true, false, None);
    let mut aim = match hit {
        Some(litematica::trace::Target::Schematic(h) | litematica::trace::Target::Vanilla(h)) => h.pos,
        _ => feet,
    };
    let range = [o::EASY_PLACE_MODE_RANGE_X.i(), o::EASY_PLACE_MODE_RANGE_Y.i(), o::EASY_PLACE_MODE_RANGE_Z.i()];
    let clear = o::PRINTER_CLEAR_FLUIDS.on();
    let mut auto = None;
    if !clear && crate::auto_enabled(n) {
        let mut l = auto_boxes(aim, feet, feet3, range);
        if !l.is_empty() {
            let b = l.swap_remove(c::cache().box_cursor % l.len());
            if let Some((lo, hi)) = bounds(&b) {
                aim = std::array::from_fn(|i| feet[i].clamp(lo[i], hi[i]));
            }
            auto = Some(b);
        }
    }
    let just_bedrock = |n: &mut dyn Native| if bedrock && bedrock_run(n, None, max) > 0 { Used::Success } else { Used::Pass };
    if !clear && litematica::app::lock().manager.parts_in(litematica::pos::chunk(aim)).is_empty() {
        return just_bedrock(n);
    }
    if range == [0; 3] && hit.is_some() {
        return aimed_only(n, false);
    }
    let is_auto = auto.is_some();
    let area = if clear { None } else { auto.or_else(|| box_at(aim)) };
    let (lo, hi) = match &area {
        Some(b) => bounds(b).unwrap_or((aim, aim)),
        None if clear => (std::array::from_fn(|i| aim[i] - range[i]), std::array::from_fn(|i| aim[i] + range[i])),
        None => return just_bedrock(n),
    };
    let order = x::order_of(n);
    let g = Pass {
        clear,
        cobble: o::PRINTER_CLEAR_FLUIDS_USE_COBBLESTONE.on(),
        snow: o::PRINTER_CLEAR_SNOW_LAYER.on(),
        protocol: o::PRINTER_ACCURATE_BLOCK_PLACEMENT.on(),
        breaks: o::PRINTER_BREAK_BLOCKS.on(),
        flips: o::PRINTER_FLIPPINCACTUS.on() && inv::main_hand(n.host()).is_some_and(|s| inv::item_text(n.host(), s.item()) == "minecraft:cactus"),
        smart: o::PRINTER_SMART_REDSTONE_AVOID.on(),
        bedrock,
        creative: pick::creative(n.host()),
        max,
        order,
        primary: order[0],
        flat: order.into_iter().find(|d| d.axis() != Axis::Y).unwrap_or(Dir::North),
        area,
    };
    let height = litematica::app::world_y();
    let from: P = std::array::from_fn(|i| (aim[i] - range[i]).max(lo[i]).max(feet3[i] as i32 - range[i]));
    let to: P = std::array::from_fn(|i| (aim[i] + range[i]).min(hi[i]).min(feet3[i] as i32 + range[i]));
    // `worldTopY - 1`: the highest layer is left out, as in the Java.
    let (y0, y1) = (from[1].clamp(height.0, height.1 - 1), to[1].clamp(height.0, height.1 - 1));
    let far = f64::from(range.into_iter().max().unwrap_or(0)).powi(2);
    let near = reach2(n.host(), 0.1);
    let layers = litematica::app::lock().range.clone();
    let mut done = 0;
    let mut rejected: Option<P> = None;
    let flush = |r: &mut Option<P>| {
        if bedrock::take_rejected()
            && let Some(p) = r.take()
        {
            hold_for(p, false, 500);
        }
        *r = None;
    };
    let over = |done: i32| {
        if done > 0 {
            c::placed_now(0);
        }
        Used::Success
    };
    for y in y0..=y1 {
        for px in from[0]..=to[0] {
            for z in from[2]..=to[2] {
                flush(&mut rejected);
                if done >= max {
                    return over(done);
                }
                if fake::from_queue(n) {
                    done += 1;
                }
                bedrock::take_rejected();
                if fake::take_done() {
                    return Used::Success;
                }
                if done >= max {
                    return over(done);
                }
                let p = [px, y, z];
                let d: f64 = (0..3).map(|i| (feet3[i] - f64::from(p[i]) - 0.5).powi(2)).sum();
                if d > far || !clear && !layers.has(p) || box_distance(p, v.eye) >= near {
                    continue;
                }
                rejected = Some(p);
                let low = (feet3[0] - f64::from(px) - 0.5).powi(2) + (feet3[1] - f64::from(y) + 1.0).powi(2) + (feet3[2] - f64::from(z) - 0.5).powi(2) <= far;
                match one_block(n, &g, p, done, low) {
                    Next => {}
                    Did(k) => done += k,
                    End => return over(done),
                }
            }
        }
    }
    flush(&mut rejected);
    if done > 0 {
        return over(done);
    }
    if is_auto {
        c::cache().box_cursor += 1;
    }
    let block = |s: Option<ItemStack>| s.is_some_and(|s| pick::item_block(n.host(), &s).is_some());
    if block(inv::main_hand(n.host())) || block(pick::held(n.host(), true)) { Used::Fail } else { Used::Pass }
}
fn bedrock_run(n: &mut dyn Native, p: Option<P>, max: i32) -> i32 {
    let k = bedrock::run(n, p, max);
    if k > 0 {
        c::placed_now(0);
    }
    k
}
/// Breaks a block that is not wanted as it is: at once in creative, else over the next ticks.
fn remove(n: &mut dyn Native, g: &Pass, p: P) -> Option<Step> {
    if g.creative {
        return n.start_destroy(p, Dir::Down).then_some(Did(1));
    }
    match take_down(n, p) {
        End => Some(End),
        _ => None,
    }
}
fn take_down(n: &mut dyn Native, p: P) -> Step {
    broke(breaker::start(n, p))
}
/// `updateLastPlacedAfterInteraction` after a survival break, which ends the pass.
fn broke(done: bool) -> Step {
    if !done {
        return Next;
    }
    c::placed_now(0);
    End
}

fn one_block(n: &mut dyn Native, g: &Pass, p: P, done: i32, low: bool) -> Step {
    let mut broken = 0;
    match block_step(n, g, p, done, low, &mut broken) {
        Next if broken > 0 => Did(broken),
        Did(k) => Did(k + broken),
        step => step,
    }
}
fn block_step(n: &mut dyn Native, g: &Pass, p: P, done: i32, low: bool, broken: &mut i32) -> Step {
    let (s, cl) = (sch(p), cli(n, p));
    sign_text(n, p);
    if !g.clear && !g.flips && shelf_size(s, cl).is_some() {
        if fix_shelf(n, p, s, cl) {
            return End;
        }
        if shelf_differs(n, p, s, cl).is_some() {
            shelf_waits(p, s);
            return Next;
        }
    }
    if !g.breaks && !g.clear && !g.flips && !g.bedrock {
        if s.is_air() {
            return Next;
        }
        if satisfied(n, p, s, cl) {
            c::uncause(p);
            return Next;
        }
    }
    if g.breaks && o::PRINTER_BREAK_IGNORE_EXTRA.on() && s.is_air() {
        return Next;
    }
    if !g.clear {
        let bamboo = x::bamboo_waiting(n, p, s, cl);
        if g.breaks && cl.id() != "snow" && !bamboo && !cl.is_air() && !one_of(cl, &["water", "lava", "bubble_column", "piston_head", "moving_piston"]) {
            let slabs = x::slab(cl) && x::slab(s) && cl.get("type") != s.get("type") && low;
            if !cl.same_block(s) || slabs {
                if !g.creative {
                    return wrong_block(n, g, p, cl, done);
                }
                // Broken at once; what comes after still goes by the block that was there.
                *broken = i32::from(n.start_destroy(p, Dir::Down));
                if done + *broken >= g.max {
                    return Next;
                }
            }
        }
        if !g.flips && bamboo {
            return Next;
        }
        if g.flips || x::more_action(s, cl) {
            if g.flips {
                return flip(n, g, p, s, cl);
            }
            return adjust(n, g, p, s, cl, done);
        }
    }
    if !g.clear && g.flips {
        msg::bar("Handling printerFlippinCactus!");
        return Next;
    }
    if c::held(p, false) || g.bedrock || s.id() != "nether_portal" && s.is_air() && !g.clear {
        return Next;
    }
    if g.clear {
        return clear_fluid(n, g, p, cl);
    }
    put(n, g, p, s, cl, done)
}

/// The world has another block here than the schematic, and those are to be broken.
fn wrong_block(n: &mut dyn Native, g: &Pass, p: P, cl: St, done: i32) -> Step {
    if g.bedrock {
        msg::bar("Handling printerBedrockBreaking!");
        let target = bedrock::unbreakable(cl).then_some(p);
        return Did(bedrock_run(n, target, g.max - done));
    }
    if bedrock::own(n, p) {
        return Next;
    }
    let (soft, hard) = (x::replaceable(cl), n.hardness(p));
    if !soft && hard < 0.0 {
        return Next;
    }
    if soft || hard == 0.0 {
        return broke(n.start_destroy(p, Dir::Down));
    }
    take_down(n, p)
}

/// The right block in a wrong state: clicked, filled up, or broken.
fn adjust(n: &mut dyn Native, g: &Pass, p: P, s: St, cl: St, done: i32) -> Step {
    if cl.is_air() || x::sneaking(n) || c::held(p, true) {
        return Next;
    }
    if cl.same_block(s) {
        let id = s.id();
        let too_many = |what: &str| blame(p, format!("{} at {}{what}", desc(s), at(p)), p);
        if x::segmented(s) && x::segmented(cl) {
            if g.breaks {
                return take_down(n, p);
            }
            msg::unique(|| format!("{} at {} has incompatible segment state", desc(s), at(p)));
            return Next;
        }
        let more = |k: &str| cl.int(k) > s.int(k);
        match id {
            "sea_pickle" => {
                let water = cl.get("waterlogged") != s.get("waterlogged");
                if (more("pickles") || water) && g.breaks
                    && let Some(r) = remove(n, g, p)
                {
                    return r;
                }
                too_many(&if water { format!(" requires waterlogged state {}", s.flag("waterlogged")) } else { " has too many pickles".into() });
                return Next;
            }
            "snow" => {
                if more("layers") && g.breaks
                    && let Some(r) = remove(n, g, p)
                {
                    return r;
                }
                too_many(" has too many layers");
                return Next;
            }
            "turtle_egg" => {
                if !more("eggs") {
                    return Next;
                }
                if g.breaks
                    && let Some(r) = remove(n, g, p)
                {
                    return r;
                }
                too_many(" has too many eggs");
                return Next;
            }
            _ => {}
        }
        if x::facing(s) == x::facing(cl)
            && let Some(r) = tune(n, g, p, s, cl, done)
        {
            return r;
        }
    }
    if cl.id() == "dirt" && o::PRINTER_PRINT_DIRT_VARIANTS.on() {
        let tool = match s.id() {
            "dirt_path" => "_shovel",
            "farmland" => "_hoe",
            _ => return Next,
        };
        if pick_tool(n, tool) && click(n, on_top(p)) {
            hold(p, true);
            return Did(1);
        }
    }
    Next
}
/// Repeaters, levers, candles and the like, with the right facing. `None` goes on to the dirt variants.
fn tune(n: &mut dyn Native, g: &Pass, p: P, s: St, cl: St, done: i32) -> Option<Step> {
    let id = s.id();
    let differs = |k: &str| s.get(k) != cl.get(k);
    let wait = |what: String| {
        blame(p, format!("{} at {} {what}", desc(s), at(p)), p);
        Some(Next)
    };
    let around = |k: &str, count: i32| (s.int(k) - cl.int(k)).rem_euclid(count);
    let mut side = Dir::North;
    let mut times = 0;
    if id == "repeater" && !g.protocol {
        side = Dir::Up;
        times = around("delay", 4);
    } else if id == "comparator" && !g.protocol {
        side = Dir::Up;
        times = i32::from(differs("mode"));
    } else if id == "lever" {
        times = i32::from(differs("powered"));
        side = x::attach_side(cl);
    } else if x::trapdoor(s) {
        times = i32::from(id != "iron_trapdoor" && differs("open"));
    } else if x::fence_gate(s) {
        times = i32::from(differs("open"));
    } else if x::door(s) {
        times = i32::from(id != "iron_door" && differs("open"));
    } else if id == "daylight_detector" {
        times = i32::from(differs("inverted"));
        side = Dir::Up;
    } else if id == "note_block" {
        times = around("note", 25);
    } else if x::golem_statue(s) {
        const POSES: [&str; 4] = ["standing", "sitting", "running", "star"];
        let pose = |s: St| POSES.iter().position(|p| s.get("copper_golem_pose") == Some(p)).unwrap_or(0) as i32;
        times = (pose(s) - pose(cl)).rem_euclid(4);
        if times > 0 && !no_axe(n) {
            return wait("requires a non-axe hand item to change pose".into());
        }
    } else if x::candle(s) {
        let (have, want) = (cl.int("candles"), s.int("candles"));
        if have < want {
            if x::sneaking(n) {
                return wait("can't add candles while secondary use is active".into());
            }
            if pick_state(n, s, p) && click(n, on_top(p)) {
                used(n, p, true, Some(400));
                c::placed_now(200);
                return Some(End);
            }
            return Some(Next);
        }
        if have > want {
            if g.breaks
                && let Some(r) = remove(n, g, p)
            {
                return Some(r);
            }
            return wait("has too many candles".into());
        }
        if fix_light(n, cl, s, p) {
            return Some(End);
        }
        if light_differs(cl, s) {
            return wait("requires light state change".into());
        }
    } else if id == "cake" || one_of(s, &["beehive", "bee_nest"]) {
        let (k, what) = if id == "cake" { ("bites", "bite state") } else { ("honey_level", "honey level") };
        if differs(k) && g.breaks && s.int(k) == 0
            && let Some(r) = remove(n, g, p)
        {
            return Some(r);
        }
        return wait(format!("requires {what} {}", s.int(k)));
    } else if id == "respawn_anchor" {
        let (have, want) = (cl.int("charge"), s.int("charge"));
        if have > want {
            if g.breaks
                && let Some(r) = remove(n, g, p)
            {
                return Some(r);
            }
            return wait("has too much charge".into());
        }
        if have < want {
            let stone = one(n.host(), "glowstone");
            if !fake::can_handle(stone.as_ref().map(|s| s.item())) {
                return Some(Next);
            }
            if pick_stack(n, stone.as_ref()) && click(n, on_top(p)) {
                inv::used_one(n.host());
                hold_for(p, true, 400);
                c::placed_now(200);
                return Some(End);
            }
        }
    } else if light_differs(cl, s) {
        if fix_light(n, cl, s, p) {
            return Some(End);
        }
        return wait("requires light state change".into());
    } else if id == "composter" && o::PRINTER_PUMPKIN_PIE_FOR_COMPOSTER.on() {
        let pie = one(n.host(), "pumpkin_pie");
        if !fake::can_handle(pie.as_ref().map(|s| s.item())) {
            return Some(Next);
        }
        let (have, want) = (cl.int("level"), s.int("level"));
        if have != want && !(have == 7 && want == 8) {
            if pick_stack(n, pie.as_ref()) && click(n, Click { side, ..on_top(p) }) {
                inv::used_one(n.host());
                hold(p, false);
                c::placed_now(200);
                return Some(End);
            }
        } else {
            hold(p, true);
        }
    } else if id == "detector_rail" && !c::held(p, false) && o::PRINTER_PLACE_MINECART.on() && cart(n, s, cl, p) {
        return Some(Did(1));
    }
    let mut clicked = 0;
    for _ in 0..times {
        if done + clicked >= g.max {
            break;
        }
        clicked += i32::from(click(n, Click { side, ..on_top(p) }));
    }
    if clicked > 0 {
        hold_for(p, true, 3600);
        return Some(Did(clicked));
    }
    None
}
fn no_axe(n: &mut dyn Native) -> bool {
    let all = inv::stacks(n.host());
    let now = inv::selected(n.host());
    let axe = |h: &dyn ClientHost, i: usize| all.get(i).and_then(|s| s.as_ref()).is_some_and(|s| inv::item_text(h, s.item()).ends_with("_axe"));
    if axe(n.host(), now) {
        if let Some(i) = (0..9).find(|i| !axe(n.host(), *i)) {
            n.select_slot(i);
        } else {
            let other = (9..all.len()).find(|i| all[*i].is_some() && !axe(n.host(), *i)).or_else(|| (9..all.len()).find(|i| all[*i].is_none()));
            let Some(i) = other.filter(|_| n.own_menu()) else { return false };
            n.swap_slots(i, now);
        }
    }
    inv::clear();
    true
}
/// `placeCart`.
fn cart(n: &mut dyn Native, s: St, cl: St, p: P) -> bool {
    let below = step(p, Dir::Down, 1);
    let cart = one(n.host(), "minecart");
    let close = n.host().local_player().and_then(|e| e.entity().position(n.host())).is_some_and(|e| (0..3).map(|i| (e[i] - f64::from(p[i])).powi(2)).sum::<f64>() < 20.25);
    if Dir::ALL.into_iter().any(|d| sch(step(below, d, 1)).id() == "tnt") || s.get("powered") == cl.get("powered") || !close || !inv::can_pick_item(n.host(), cart.as_ref()) {
        return false;
    }
    let k = Click { pos: p, side: Dir::Up, at: [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.125, f64::from(p[2]) + 0.5] };
    pick_stack(n, cart.as_ref()) && click(n, k) && {
        used(n, p, false, Some(600));
        true
    }
}
/// With a cactus in the hand: rails, pistons and others are turned by clicking.
fn flip(n: &mut dyn Native, g: &Pass, p: P, s: St, cl: St) -> Step {
    if !cl.same_block(s) {
        return Next;
    }
    let (mut wrong, mut turns) = (false, false);
    if x::rail(s) {
        wrong = s.get("shape") != cl.get("shape");
        turns = wrong && (s.id() == "rail" && x::corner_rail(s) && x::corner_rail(cl) || x::straight_rail(s) && x::straight_rail(cl));
    } else if x::piston_base(s) || x::fence_gate(s) || x::trapdoor(s) || one_of(s, &["observer", "repeater", "comparator"]) {
        let (a, b) = (x::facing(s), x::facing(cl));
        wrong = a != b;
        turns = b.map(Dir::opposite) == a;
    }
    if turns {
        if click(n, on_top(p)) {
            hold(p, true);
            return Did(1);
        }
    } else if g.breaks && wrong {
        return take_down(n, p);
    }
    Next
}
/// `printerClearFluids`.
fn clear_fluid(n: &mut dyn Native, g: &Pass, p: P, cl: St) -> Step {
    msg::unique_bar("Handling printerClearArea!");
    let id = if x::water_source(cl) {
        if g.cobble { "cobblestone" } else { "sponge" }
    } else if cl.id() == "lava" && cl.int("level") == 0 {
        if g.cobble { "cobblestone" } else { "slime_block" }
    } else if g.snow && cl.id() == "snow" {
        "string"
    } else {
        return Next;
    };
    let stack = one(n.host(), id);
    let mut k = on_top(p);
    k.at[1] += 0.5;
    if pick_stack(n, stack.as_ref()) && click(n, k) {
        used(n, p, false, None);
        if x::fluid_source(cl) || cl.id() == "snow" {
            c::placed_now(200);
        }
        return Did(1);
    }
    Next
}

/// Whether the redstone around says to wait; `Err` says so, `Ok(true)` lets an observer go first.
fn redstone(n: &mut dyn Native, g: &Pass, p: P, s: &mut St) -> Result<bool, ()> {
    let area = g.area.as_ref();
    let mut first = false;
    let here = |what: &str| format!("{} at {}{what}", desc(sch(p)), at(p));
    if s.id() == "redstone_block" {
        if let Some(q) = red::qc(n, area, p) {
            blame(p, here("will QC, waiting other block at "), q.unwrap_or(p));
            return Err(());
        }
    } else if s.id() == "tnt" {
        if n.neighbor_signal(p) {
            blame(p, here(" is now receiving power!"), p);
            return Err(());
        }
    } else if x::piston_base(*s) {
        let (face, out) = (dir(*s, "facing").unwrap_or(Dir::North), s.flag("extended"));
        let now = red::extends(n, false, p, face);
        if now != out {
            blame(p, here(" is QC"), p);
            return Err(());
        }
        if let Some(q) = red::redirect_dust(n, area, p) {
            blame(p, here(&format!(" has redirectable dust nearby at {}", at(q))), q);
            return Err(());
        }
        let wanted = red::extends(n, true, p, face);
        if wanted
            && !out
            && let Some(q) = red::wrong_nearby(n, p)
        {
            blame(p, format!("{} at  is BUD but has wrong state nearby \n{}", desc(*s), red::wrong_reason(n, q)), q);
            return Err(());
        }
        if wanted != out && red::directly_powered(p, face) {
            if o::PRINTER_SUPPRESS_PUSH_LIMIT.on() {
                blame(p, here(" should respect push limit because its directly powered"), p);
                return Err(());
            }
            msg::unique(|| format!("{} at  is placed ignoring push limit checks, check printerSuppressPushLimitPistons option.", desc(*s)));
        }
    } else if s.id() == "observer"
        && let Some(q) = red::observer_waits(n, area, p)
    {
        if o::PRINTER_FLIPPINCACTUS.on() && red::bypass(n, p) {
            *s = s.with("facing", dir(*s, "facing").unwrap_or(Dir::North).opposite().name());
        } else {
            if q == p {
                msg::unique(|| format!("Observer at {} is causing self-blocking, check manually", at(p)));
            }
            let circle = c::leads_to(q, p);
            if circle {
                msg::unique(|| format!("Observer at {} is causing self-blocking, checking if it can be placed", at(p)));
            }
            if circle && red::outputs_free(n, p) {
                msg::unique(|| format!("Observer at {} can be placed, placing it", at(p)));
                red::hold_outputs(p);
                first = true;
            } else {
                blame(p, here(" is waiting for "), q);
                return Err(());
            }
        }
    }
    if o::PRINTER_OBSERVER_AVOID_ALL.on() {
        if let Some(q) = red::output_waits(n, p) {
            blame(p, here(&format!(" is waiting for preceded observer at {}", at(q))), q);
            hold_for(p, false, 400);
            return Err(());
        }
        if s.id() == "observer" && !first {
            let (right, q) = red::watching_right(n, p, true);
            if !right {
                blame(p, here(&format!(" can't be placed due to {}", at(q))), q);
                return Err(());
            }
        }
    }
    Ok(first)
}

/// A position that is empty, or replaceable, in the world: the block goes there.
fn put(n: &mut dyn Native, g: &Pass, p: P, s: St, cl: St, done: i32) -> Step {
    let mut s = s;
    if satisfied(n, p, s, cl) {
        c::uncause(p);
        return Next;
    }
    if one_of(s, &["piston_head", "moving_piston"]) || x::upper_half(s) {
        return Next;
    }
    if x::candle_cake(s) && cl.id() == "cake" {
        if candle_on_cake(n, s, cl, p) {
            return End;
        }
        blame(p, format!("{} at {} requires matching candle on an uneaten cake", desc(s), at(p)), p);
        return Next;
    }
    if !fake::can_place(n, s, p) {
        return Next;
    }
    if !cl.same_block(s) && !x::replaceable(cl) {
        msg::unique(|| format!("{} at {} is blocking placement of {}!!", desc(s), at(p), desc(cl)));
        return Next;
    }
    let ice = o::PRINTER_PLACE_ICE.on();
    let below = step(p, Dir::Down, 1);
    let name = desc(s);
    let why = |what: &str| format!("{name} at {}{what}", at(p));
    if s.id() == "scaffolding" && !n.survives(p, s) {
        blame(p, why(" is Falling block"), below);
        return Next;
    }
    if !ice && one_of(s, &["water", "lava"]) {
        blame(p, why(if s.id() == "water" { " is water" } else { " is lava" }), p);
        return Next;
    }
    if o::PRINTER_AVOID_BLOCKING_BEACONS.on() && blocks_beacon(n, s, p) {
        blame(p, why(" is above beacon"), p);
        return Next;
    }
    if x::falling(s) {
        let under = cli(n, below);
        if under.is_air() || g.breaks && !under.same_block(sch(below)) {
            blame(p, why(" is Falling block"), below);
            return Next;
        }
    }
    if !can_pick(n, s, p) {
        msg::unique(|| format!("{name} can't be picked !!"));
        return Next;
    }
    if g.smart && redstone(n, g, p, &mut s).is_err() {
        return Next;
    }
    if s.id() == "nether_portal" && !cl.same_block(s) && n.portal_fits(p) {
        let under = cli(n, below);
        let has = |i: &Option<ItemStack>| i.as_ref().is_some_and(|i| inv::slot_of(n.host(), i).is_some());
        let light = [one(n.host(), "fire_charge"), one(n.host(), "flint_and_steel")].into_iter().find(has).flatten();
        if light.is_none() || under.is_air() || !under.same_block(sch(below)) {
            return Next;
        }
        if pick_stack(n, light.as_ref()) && click(n, Click { pos: below, side: Dir::Up, at: x::on_side(below, Dir::Up) }) {
            hold(p, false);
            c::sleep_if_emptied();
            c::placed_now(200);
            return End;
        }
    }
    let turns = o::PRINTER_FAKE_ROTATION.on();
    let manual = !(g.protocol && x::carpet(s)) && !turns;
    let sneak = x::sneaking(n);
    let yaw = x::yaw(n);
    if manual {
        if x::front_and_top(s) && !x::can_front_top(s, Some(g.primary), g.flat)
            || x::wall_hanging_sign(s) && !x::can_wall_hanging(s, &g.order, x::hanging_side(n, p, s))
            || x::ceiling_hanging_sign(s) && !x::can_ceiling_hanging(n, p, s, yaw, sneak)
            || !x::can_segments(n, p, s, Some(g.flat), sneak)
            || x::dripleaf(s) && !x::can_dripleaf(n, p, s, g.flat)
            || x::speleothem(s) && !x::can_speleothem(n, p, s, x::vertical(n), sneak)
        {
            return Next;
        }
        if !x::can_lantern(n, p, s) {
            blame(p, why(" can't be placed with the requested hanging state"), p);
            return Next;
        }
        if x::faces(s) && x::face_look(n, p, s, Some(g.order)).is_none() {
            blame(p, why(" can't place a requested face from the current look direction"), p);
            return Next;
        }
    }
    if !x::can_moss(n, p, s) {
        blame(p, why(" can't be placed as the requested moss carpet derived state"), p);
        return Next;
    }
    let data = x::facing_data(s);
    if x::facing(s).is_some() || x::rail(s) {
        if data.is_none() && !x::dripleaf(s) && !x::speleothem(s) && !x::simulated(n, s, p) {
            msg::unchecked(&format!("{} does not have facing data, please add this!", x::block_text(s)));
            if o::PRINTER_SKIP_UNKNOWN_BLOCKSTATE.on() {
                return Next;
            }
        }
        let free = (x::trapdoor(s) || x::segmented(s)) && !g.protocol && !turns;
        if manual && !free && !x::can_face(data, s, g.primary, g.flat) || x::bed(s) && s.get("part") == Some("head") {
            return Next;
        }
    }
    if x::rotation16(s) && !turns && !x::can_rotation16(s, yaw) {
        return Next;
    }
    let mut side = x::click_side(s, Dir::North, cl);
    if x::wall_hanging_sign(s) {
        side = x::hanging_side(n, p, s);
    } else if x::faces(s) {
        let Some(f) = x::face_look(n, p, s, Some(g.order)) else { return Next };
        side = f.opposite();
    }
    if ice && (x::water_source(s) && x::replaceable(cl) && !x::water_source(cl) && cl.id() != "lava" || o::PRINTER_WATERLOGGED_WATER_FIRST.on() && x::replaceable(cl) && s.flag("waterlogged")) {
        let block = one(n.host(), "ice");
        if !fake::can_handle(block.as_ref().map(|s| s.item())) {
            return Next;
        }
        if pick_stack(n, block.as_ref()) {
            if click(n, Click { pos: p, side: Dir::Down, at: x::corner(p) }) {
                used(n, p, false, None);
                return Did(1);
            }
        } else {
            c::cause(p, format!("Can't pick item block.minecraft.ice at {}", at(p)), Some(p));
        }
        return Next;
    }
    if !n.survives(p, s) && !x::stem_as_leaf(n, p, s, Some(g.flat)) {
        c::cause(p, format!("{}({}, can't be placed)", x::block_text(s), at(p)), Some(p));
        msg::unique(|| format!("{name} can't be placed at {}", at(p)));
        return Next;
    }
    let ask = |n: &mut dyn Native| match fake::request(n, s, p) {
        Placed::Queued => End,
        Placed::Placed => Did(1),
        Placed::None => Next,
    };
    if s.id() == "grindstone" {
        return if turns { ask(n) } else { grindstone(n, s, p) };
    }
    if x::trapdoor(s) && manual_only(g, turns) {
        return if trapdoor(n, s, p) { Did(1) } else { Next };
    }
    let mut to = p;
    let hangs = x::face_attached(s)
        || x::torch(s)
        || x::wall_skull(s)
        || x::wall_sign(s)
        || x::wall_banner(s)
        || x::ends(s, "_hanging_sign")
        || x::coral_fan(s)
        || x::amethyst_cluster(s)
        || x::lantern(s)
        || x::faces(s)
        || x::dripleaf(s)
        || x::speleothem(s)
        || one_of(s, &["bell", "ladder", "tripwire_hook", "end_rod", "cocoa"]);
    if hangs {
        to = if x::face_attached(s) {
            x::attach_pos(p, s)
        } else if s.id() == "bell" {
            x::bell_pos(p, s)
        } else if x::ceiling_hanging_sign(s) {
            side = Dir::Down;
            step(p, Dir::Up, 1)
        } else if x::wall_torch(s) || x::coral_wall_fan(s) {
            step(p, dir(s, "facing").unwrap_or(Dir::North).opposite(), 1)
        } else if x::torch(s) || x::coral_fan(s) {
            below
        } else {
            step(p, side.opposite(), 1)
        };
        let support = cli(n, to);
        let gui = !sneak && x::has_gui(support);
        if x::torch(s) && gui || !x::replaceable(support) && gui && !x::hanging_chain(s, support, side) {
            if turns && done < g.max {
                return ask(n);
            }
            if x::torch(s) {
                let text = format!("Torch at {} can't be placed due to {}at {} has GUI", at(p), desc(support), at(to));
                c::cause(p, text.clone(), Some(to));
                msg::unique(|| text);
            } else {
                blame(p, format!("{name} can't be placed at {}because {} has GUI", at(p), at(to)), to);
            }
            return Next;
        }
        if !x::replaceable(support) {
            if x::rod_reversed(s, support) {
                blame(p, format!("End rod at {} would be reversed by end rod support at {}", at(p), at(to)), to);
                return Next;
            }
            let face = if x::wall_torch(s) {
                dir(s, "facing")
            } else if x::torch(s) {
                Some(Dir::Up)
            } else if x::wall_hanging_sign(s) {
                x::can_wall_hanging(s, &g.order, side).then_some(side)
            } else if x::ceiling_hanging_sign(s) {
                x::can_ceiling_hanging(n, p, s, yaw, sneak).then_some(side)
            } else {
                x::can_face(data, s, g.primary, g.flat).then(|| x::click_side(s, x::facing(s).unwrap_or(side), cl))
            };
            if let Some(face) = face {
                if x::wall_torch(s) {
                    msg::debug(|| format!("placing wall torch clicking {} torch facing : {}", at(to), face.name()));
                } else if x::torch(s) && pick_state(n, s, p) {
                    let v = x::on_side(to, face);
                    msg::debug(|| format!("Placing torch clicking {}", at(to)));
                    msg::debug(|| format!("\t Wanted torch pos : {}", at(p)));
                    msg::debug(|| format!("\t HitVec applied : ({:?}, {:?}, {:?})", v[0], v[1], v[2]));
                    msg::debug(|| "\t Side applied : up".into());
                }
                let ok = place(n, s, p, Click { pos: to, side: face, at: x::on_side(to, face) });
                if ok && s.get("lit") == Some("false") {
                    let ms = if x::torch(s) { o::EASY_PLACE_CACHE_TIME.i().max(0) as u64 } else { 700 };
                    hold_for(step(p, Dir::Up, 1), false, ms);
                }
                return if ok { Did(1) } else { Next };
            }
        } else {
            if s.id() == "end_rod" && place(n, s, p, Click { pos: p, side: dir(s, "facing").unwrap_or(Dir::Up), at: x::center(p) }) {
                return Did(1);
            }
            return Next;
        }
    }
    let k = Click { pos: to, side, at: if g.protocol && x::carpet(s) { protocol_hit(to, s) } else { x::hit_vec(to, s, side) } };
    if s.id() == "snow" {
        let there = cli(n, to);
        if there.is_air() || there.id() == "snow" && there.int("layers") < s.int("layers") {
            return if place(n, s, p, Click { pos: to, side: Dir::Up, at: x::on_side(to, Dir::Up) }) { Did(1) } else { Next };
        }
        return Next;
    }
    if !turns || g.protocol {
        if pick_state(n, s, p) {
            msg::order(|| format!("Places block {} at {}", x::block_text(s), at(p)));
            if !x::can_derive(n, s, k) {
                blame(p, why(" can't be placed as the requested source placement state"), p);
                return Next;
            }
            if click(n, k) {
                inv::used_one(n.host());
                hold(p, false);
                if g.smart {
                    red::after(n, s, p);
                }
                c::sleep_if_emptied();
                return Did(1);
            }
        }
        return Next;
    }
    if !one_of(s, &["water", "lava"]) && done < g.max {
        match fake::request(n, s, p) {
            Placed::Queued => return End,
            Placed::Placed => {
                if g.smart {
                    red::after(n, s, p);
                }
                return Did(1);
            }
            Placed::None => {}
        }
    }
    // One more slab, pickle or egg on the same place.
    let there = cli(n, to);
    let adds = |k: &str| there.same_block(s) && there.int(k) < s.int(k);
    let (more, what) = match s.id() {
        "sea_pickle" => (adds("pickles"), "pickles"),
        "turtle_egg" => (adds("eggs"), "eggs"),
        _ => (x::double_slab(s) && x::slab(there) && !x::double_slab(there), ""),
    };
    if more {
        if !what.is_empty() && sneak {
            blame(p, why(&format!(" can't add {what} while secondary use is active")), p);
            return Next;
        }
        let side = if s.id() == "turtle_egg" { Dir::Up } else { x::click_side(s, Dir::North, there) };
        if place(n, s, p, Click { pos: to, side, at: x::on_side(to, side) }) {
            return Did(1);
        }
    }
    Next
}
fn manual_only(g: &Pass, turns: bool) -> bool {
    !g.protocol && !turns
}
/// `isBlockingBeacon`.
fn blocks_beacon(n: &dyn Native, s: St, p: P) -> bool {
    if n.lets_sky_through(s) {
        return false;
    }
    (litematica::app::world_y().0..p[1]).map(|y| [p[0], y, p[2]]).any(|q| cli(n, q).id() == "beacon" && n.beacon_shines(q))
}
/// `placeGrindStone`, without faked looks.
fn grindstone(n: &mut dyn Native, s: St, p: P) -> Step {
    let to = x::attach_pos(p, s);
    let support = cli(n, to);
    let flat = x::looking(n);
    let attach = !x::replaceable(support) && x::can_attach_support(s, flat) && (!x::has_gui(support) || x::sneaking(n));
    let first = x::order_of(n)[0];
    let side = x::attach_side(s);
    let k = if attach {
        Click { pos: to, side, at: x::on_side(to, side) }
    } else if x::can_attach_player(s, first, flat) {
        Click { pos: p, side, at: x::center(p) }
    } else {
        return Next;
    };
    if place(n, s, p, k) { Did(1) } else { Next }
}
/// `placeTrapDoor`.
fn trapdoor(n: &mut dyn Native, s: St, p: P) -> bool {
    let f = dir(s, "facing").unwrap_or(Dir::North);
    let top = s.get("half") == Some("top");
    let to = step(p, f.opposite(), 1);
    let k = if x::replaceable(cli(n, to)) {
        if x::looking(n).opposite() != f {
            return false;
        }
        Click { pos: p, side: if top { Dir::Down } else { Dir::Up }, at: x::center(p) }
    } else {
        let mut at = x::on_side(to, f);
        at[1] = f64::from(to[1]) + if top { 0.75 } else { 0.25 };
        Click { pos: to, side: f, at }
    };
    place(n, s, p, k)
}

/// `SchematicVerifierMixin.hasMismatchingContainerItems`: the verifier takes other contents for a wrong state.
pub fn contents_differ(h: &dyn ClientHost, a: &litematica::app::App, p: P, s: St, cl: St) -> bool {
    if !o::VERIFY_INVENTORY.on() || !same(s, cl) || !is_container(s) && !is_container(cl) {
        return false;
    }
    let size = litematica::inv::size(s);
    let read = |t: Option<litematica::nbt::Compound>| t.map_or_else(|| vec![None; size], |t| litematica::inv::items(h, &t, size));
    read(a.manager.world.tile(p).cloned()).iter().zip(&read(litematica::inv::client_tile(h, p))).any(|(a, b)| !matches(a.as_ref(), b.as_ref()))
}
