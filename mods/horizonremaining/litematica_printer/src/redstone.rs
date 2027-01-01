//! `Printer`'s redstone rules: quasi-connectivity, pistons and the order of observers.
use std::collections::HashSet;

use litematica::native_api::Native;
use litematica::pos::{Axis, Dir, P, SelBox, step};
use litematica::st::St;

use crate::cache::hold_for;
use crate::msg;
use crate::opt::{Get, o};
use crate::states::{self as x, at, cli, dir, one_of, same, sch};

pub fn in_box(b: Option<&SelBox>, p: P) -> bool {
    b.and_then(|b| b.bb()).is_none_or(|b| b.contains(p))
}
fn note_error(n: &dyn Native, p: P) -> bool {
    let (a, b, q) = (sch(p), cli(n, p), step(p, Dir::Down, 1));
    a.id() == "note_block" && b.id() == "note_block" && a.get("powered") == b.get("powered") && x::replaceable(sch(q)) == x::replaceable(cli(n, q))
}
fn hinge_error(n: &dyn Native, p: P) -> bool {
    let (a, b) = (sch(p), cli(n, p));
    a.has("hinge") && b.has("hinge") && ["powered", "facing", "open", "half"].iter().all(|k| a.get(k) == b.get(k))
}
/// `hasNoUpdatableStatePos`: a neighbour that is not yet as wanted.
fn unsettled(n: &dyn Native, b: Option<&SelBox>, p: P) -> Option<P> {
    Dir::ALL.into_iter().map(|d| step(p, d, 1)).find(|q| {
        let (s, c) = (sch(*q), cli(n, *q));
        !same(s, c) && !note_error(n, *q) && !hinge_error(n, *q) && in_box(b, *q) && !(s.is_air() && c.is_air())
    })
}
/// `isQCable` and `isQCablePos`: what a redstone block here would power too early. The inner `None` is a
/// piston that waits for nothing nameable.
pub fn qc(n: &dyn Native, b: Option<&SelBox>, p: P) -> Option<Option<P>> {
    let down = step(p, Dir::Down, 1);
    for d in [Dir::East, Dir::West, Dir::North, Dir::South] {
        let q = step(down, d, 1);
        let (c, s) = (cli(n, q), sch(q));
        if !x::piston_base(s) || s.flag("extended") {
            continue;
        }
        if c.is_air() {
            return Some(Some(q));
        }
        if let Some(u) = unsettled(n, b, q) {
            return Some(Some(u));
        }
        if x::piston_base(c) && dir(s, "facing") == Some(Dir::Up) {
            let up = step(q, Dir::Up, 1);
            if !sch(up).same_block(cli(n, up)) {
                return Some(Some(q));
            }
        }
    }
    let below = sch(step(down, Dir::Down, 1));
    (in_box(b, down) && x::piston_base(below) && !below.flag("extended") && !sch(down).same_block(cli(n, down))).then_some(Some(down))
}
fn dust_right(n: &dyn Native, p: P) -> bool {
    let (c, s) = (cli(n, p), sch(p));
    s.id() != "redstone_wire"
        || c.id() == "redstone_wire" && ["east", "west", "south", "north"].iter().all(|k| s.get(k) == c.get(k)) && (s.int("power") == 0) == (c.int("power") == 0)
}
/// `hasNearbyRedirectDustPos`.
pub fn redirect_dust(n: &dyn Native, b: Option<&SelBox>, p: P) -> Option<P> {
    for d in Dir::ALL {
        let one = step(p, d, 1);
        if !in_box(b, one) {
            continue;
        }
        let up = |q: P| step(q, Dir::Up, 1);
        let two = step(p, d, 2);
        let list = if d.axis() == Axis::Y { vec![one, up(one)] } else { vec![one, up(one), two, up(two)] };
        if let Some(q) = list.into_iter().find(|q| !dust_right(n, *q)) {
            return Some(q);
        }
    }
    None
}
/// `willExtendInWorld`.
pub fn extends(n: &mut dyn Native, schematic: bool, p: P, face: Dir) -> bool {
    let world = |n: &dyn Native, q: P| if schematic { sch(q) } else { cli(n, q) };
    let watching = |s: St| s.id() == "observer" && s.flag("powered");
    for d in Dir::ALL {
        let q = step(p, d, 1);
        if d == face || !n.signal(schematic, q, d) {
            continue;
        }
        if watching(world(n, q)) || Dir::ALL.into_iter().any(|e| watching(world(n, step(q, e, 1)))) {
            continue;
        }
        return true;
    }
    if n.signal(schematic, p, Dir::Down) {
        return true;
    }
    let above = step(p, Dir::Up, 1);
    Dir::ALL.into_iter().filter(|d| *d != Dir::Down).any(|d| {
        let q = step(above, d, 1);
        n.signal(schematic, q, d) && {
            let s = world(n, q);
            !(watching(s) && dir(s, "facing") == Some(d))
        }
    })
}
pub fn directly_powered(p: P, face: Dir) -> bool {
    Dir::ALL.into_iter().filter(|d| *d != face).any(|d| sch(step(p, d, 1)).id() == "redstone_block")
}
/// `hasWrongStateNearbyPos`.
pub fn wrong_nearby(n: &dyn Native, p: P) -> Option<P> {
    Dir::ALL.into_iter().map(|d| step(p, d, 1)).find(|q| {
        let s = sch(*q);
        x::power_related(s) && !same(s, cli(n, *q))
    })
}
pub fn wrong_reason(n: &dyn Native, p: P) -> String {
    format!("!{} STATE {} does not match with current state : {}!", at(p), x::state_text(sch(p)), x::state_text(cli(n, p)))
}
fn qc_block(s: St) -> bool {
    x::piston_base(s) || !o::PRINTER_AVOID_CHECK_ONLY_PISTONS.on() && x::dispenser(s)
}

/// `hasDustOrAscendingRails`.
fn climbs(watching: Dir, observer: P) -> bool {
    let s = sch(step(observer, watching, 1));
    let back = watching.opposite().name();
    if s.id() == "redstone_wire" {
        return s.get(back) == Some("up");
    }
    x::powered_rail(s) && watching.axis() != Axis::Y && s.get("shape") == Some(format!("ascending_{back}").as_str())
}
/// `ObserverCantAvoid`: whether the block an observer watches changes by itself when it is placed.
fn cant_avoid(n: &dyn Native, watching: Dir, p: P) -> bool {
    let q = step(p, watching, 1);
    let s = sch(q);
    if s.id() == "note_block" && note_error(n, q) {
        return true;
    }
    match watching {
        Dir::Up => {
            x::wall(s) || x::door(s) || x::falling(s) || x::rail(s) || one_of(s, &["comparator", "repeater", "note_block", "bubble_column", "redstone_wire"]) || x::face_attached(s) && s.get("face") == Some("floor")
        }
        Dir::Down => x::wall(s) || x::face_attached(s) && s.get("face") == Some("ceiling"),
        _ => x::wall(s) || x::bars(s) || x::fence(s) || x::face_attached(s) && s.get("face") == Some("wall") && dir(s, "facing") == Some(watching) || climbs(watching, p),
    }
}
fn power_error(n: &mut dyn Native, c: St, s: St, p: P) -> bool {
    if !c.same_block(s) {
        return false;
    }
    let up = step(p, Dir::Up, 1);
    let (key, want) = match s.id() {
        "dropper" | "dispenser" => ("triggered", n.neighbor_signal(p) || n.neighbor_signal(up)),
        "crafter" => ("triggered", n.neighbor_signal(p)),
        "note_block" => ("powered", n.neighbor_signal(p)),
        "hopper" => ("enabled", !n.neighbor_signal(p)),
        _ => return false,
    };
    if s.get(key) == c.get(key) {
        return false;
    }
    if c.flag(key) != want {
        n.set_client_block(p, c.with_flag(key, want));
    }
    if s.id() == "note_block" { note_error(n, p) } else { same(cli(n, p), s) }
}
/// `isWatchingCorrectState`: whether what the observers from here on watch is as wanted, and which is not.
pub fn watching_right(n: &mut dyn Native, p: P, allow_first: bool) -> (bool, P) {
    let (mut q, mut seen, mut last) = (p, HashSet::new(), None);
    loop {
        if seen.contains(&q) {
            return (true, q);
        }
        let (c, s) = (cli(n, q), sch(q));
        if s.id() == "observer" {
            let f = dir(s, "facing").unwrap_or(Dir::North);
            seen.insert(q);
            if allow_first && cant_avoid(n, f, q) {
                return (true, q);
            }
            last.get_or_insert(q);
            q = step(q, f, 1);
            continue;
        }
        let right = s.is_air() || s.id() == "barrier" || same(c, s) || note_error(n, q) || hinge_error(n, q) || power_error(n, c, s, q);
        return (right, if right { q } else { last.unwrap_or(q) });
    }
}
/// `isObserverCantAvoidOutput`: an observer whose pulse would reach this place and that still waits.
pub fn output_waits(n: &mut dyn Native, p: P) -> Option<P> {
    let center = qc_block(sch(p));
    let observer = |s: St, d: Dir| s.id() == "observer" && dir(s, "facing") == Some(d);
    if center {
        let (two, three) = (step(p, Dir::Up, 2), step(p, Dir::Up, 3));
        if observer(sch(two), Dir::Up) && (!same(cli(n, three), sch(three)) || cli(n, two).flag("powered")) {
            msg::debug(|| format!("Position at {} has observer that will QC, but not watching correct state", at(p)));
            return Some(three);
        }
    }
    for d in Dir::ALL {
        let q = step(p, d, 1);
        if observer(sch(q), d) && !watching_right(n, q, false).0 {
            return Some(q);
        }
        if d.axis() == Axis::Y || !center {
            continue;
        }
        let mut up = step(q, Dir::Up, 1);
        let s = sch(up);
        let waits = |n: &mut dyn Native, up: P| observer(sch(up), d) && cli(n, up).id() != "observer" && !watching_right(n, up, false).0;
        if observer(s, d) && cli(n, up).id() != "observer" {
            if waits(n, up) {
                return Some(q);
            }
        } else if n.conductor(s) {
            up = step(up, d, 1);
            if waits(n, up) {
                return Some(q);
            }
        }
    }
    None
}
/// `ObserverUpdateOrderPos`: what must stand before this observer.
pub fn observer_waits(n: &mut dyn Native, b: Option<&SelBox>, p: P) -> Option<P> {
    let s = sch(p);
    let f = dir(s, "facing")?;
    if s.flag("powered") || cant_avoid(n, f, p) {
        return None;
    }
    let q = step(p, f, 1);
    if !in_box(b, q) {
        return None;
    }
    let (w, c) = (sch(q), cli(n, q));
    if w.id() == "barrier"
        || w.id() == "observer" && dir(w, "facing") == Some(f.opposite())
        || x::door(w) && x::door(c) && w.get("powered") == c.get("powered") && w.get("facing") == c.get("facing")
    {
        return None;
    }
    if o::PRINTER_OBSERVER_AVOID_ALL.on() {
        if w.is_air() && c.is_air() || w.id() == "void_air" {
            return None;
        }
        if !same(w, c) {
            return (!power_error(n, c, w, q)).then_some(q);
        }
    }
    (!c.same_block(w)).then_some(q)
}
/// `canBypass`: behind it is nothing a pulse would hurt.
pub fn bypass(n: &dyn Native, p: P) -> bool {
    let Some(f) = dir(sch(p), "facing") else { return false };
    let q = step(p, f.opposite(), 1);
    let (s, c) = (sch(q), cli(n, q));
    s.is_air() || !x::power_related(c) && c.same_block(s)
}
pub fn outputs_free(n: &dyn Native, p: P) -> bool {
    let Some(f) = dir(sch(p), "facing") else { return false };
    let q = step(p, f.opposite(), 1);
    let (a, b) = (cli(n, q), cli(n, step(q, Dir::Down, 1)));
    a.is_air() && b.is_air() || n.lets_sky_through(a) && !x::piston_base(b)
}
pub fn hold_outputs(p: P) {
    let Some(f) = dir(sch(p), "facing") else { return };
    let q = step(p, f, 1);
    hold_for(q, false, 400);
    hold_for(step(q, Dir::Down, 1), false, 400);
}

/// `ObserverCantAvoidPos`: where nothing is to be placed until the pulse of this block is over.
fn pulse(n: &dyn Native, p: P) -> HashSet<P> {
    let s = sch(p);
    let mut out = HashSet::new();
    let around = |out: &mut HashSet<P>, d: Dir| out.extend(Dir::ALL.into_iter().filter(|e| *e != d.opposite()).map(|e| step(p, e, 1)));
    let piston = |out: &mut HashSet<P>, q: P| {
        if x::piston_base(sch(q)) {
            out.insert(q);
        }
    };
    let below = |out: &mut HashSet<P>| {
        out.insert(step(p, Dir::Down, 2));
        around(out, Dir::Down);
        piston(out, step(p, Dir::Down, 3));
    };
    let under = sch(step(p, Dir::Down, 1));
    let updates = x::falling(s) || x::rail(s) || x::door(s) || one_of(s, &["comparator", "repeater", "redstone_wire"]) || x::face_attached(s) && s.get("face") == Some("floor");
    if updates && under.id() == "observer" && dir(under, "facing") == Some(Dir::Up) || s.id() == "note_block" && !note_error(n, p) || x::door(s) && !hinge_error(n, p) {
        below(&mut out);
        return out;
    }
    for d in Dir::ALL {
        let w = sch(step(p, d, 1));
        if w.id() != "observer" || dir(w, "facing") != Some(d.opposite()) {
            continue;
        }
        let two = step(p, d, 2);
        let hangs = x::face_attached(s)
            && match s.get("face") {
                Some("ceiling") => d == Dir::Up,
                Some("floor") => d == Dir::Down,
                _ => dir(s, "facing") == Some(d.opposite()),
            };
        if x::wall(s) || hangs {
            out.insert(two);
            around(&mut out, d);
            piston(&mut out, step(two, Dir::Down, 1));
        } else if (x::powered_rail(s) || s.id() == "redstone_wire") && climbs(d.opposite(), p) {
            out.insert(two);
            around(&mut out, d);
        }
    }
    out
}
/// `cacheSmartRedstoneAfterPlacement`.
pub fn after(n: &dyn Native, s: St, p: P) {
    if s.get("lit") == Some("false") {
        hold_for(step(p, Dir::Up, 1), false, 700);
    }
    for q in pulse(n, p) {
        msg::debug(|| format!("Caching position {} because observer can't avoid ", at(q)));
        let d: i32 = (0..3).map(|i| (q[i] - p[i]).pow(2)).sum();
        hold_for(q, true, (f64::from(d).sqrt() * 100.0).ceil() as u64);
    }
}
