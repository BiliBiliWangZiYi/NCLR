//! `ItemInputs`: fills the open container with what the schematic has in it.
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};

use litematica::native_api::{Menu, Native, is_container};
use litematica::pick;
use litematica::pos::P;
use mod_api::ItemStack;

use crate::cache::millis;
use crate::inv;
use crate::msg;
use crate::opt::{Get, o};
use crate::states::{at, cli, same, sch};

#[derive(Default)]
struct Inputs {
    last: u64,
    handled: Option<HashSet<P>>,
    /// The container that is about to be filled, and from when.
    next: Option<(P, u64)>,
    clicked: Option<P>,
}
static INPUTS: Mutex<Inputs> = Mutex::new(Inputs { last: 0, handled: None, next: None, clicked: None });
fn lock() -> MutexGuard<'static, Inputs> {
    INPUTS.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn clear() {
    lock().handled = None;
}
/// `MinecraftClientMixin.getIfBlockEntity`: the block entity a click goes to.
pub fn clicked(p: Option<P>) {
    lock().clicked = p;
}
type Stack = Option<ItemStack>;

/// `rayCast`.
fn aimed(n: &dyn Native) -> Option<P> {
    let Some(p) = lock().clicked else {
        msg::unique_bar("Current raycast is set to null");
        return None;
    };
    msg::unique_bar(&format!("Current raycast is set to {}", at(p)));
    let (s, c) = (sch(p), cli(n, p));
    (is_container(c) && (is_container(s) || same(s, c))).then_some(p)
}
/// `getRequiredStackInSchematic`, both halves of a large chest.
fn wanted(n: &dyn Native, p: P, count: usize) -> Vec<Stack> {
    let a = litematica::app::lock();
    let read = |p: P| a.manager.world.tile(p).map(|t| litematica::inv::items(n.host(), t, 27));
    let s = a.manager.world.get(p);
    if let Some((q, first)) = litematica::inv::other_half(s, p) {
        let other = a.manager.world.get(q);
        if other.same_block(s) && other.get("type") != Some("single") {
            let (x, y) = if first { (p, q) } else { (q, p) };
            let mut l = read(x).unwrap_or_else(|| vec![None; 27]);
            l.extend(read(y).unwrap_or_else(|| vec![None; 27]));
            if l.len() == count {
                return l;
            }
        }
    }
    match a.manager.world.tile(p) {
        Some(t) if is_container(s) => litematica::inv::items(n.host(), t, litematica::inv::size(s)),
        Some(_) => vec![],
        None => vec![None; count],
    }
}
fn count(s: &Stack) -> u32 {
    s.as_ref().map_or(0, |s| s.count())
}
fn alike(n: &dyn Native, a: &Stack, b: &Stack, named: bool) -> bool {
    if named { inv::exact_named(n.host(), a.as_ref(), b.as_ref()) } else { inv::exact(n.host(), a.as_ref(), b.as_ref()) }
}
fn exact(n: &dyn Native, have: &Stack, want: &Stack, named: bool) -> bool {
    inv::exact_count(n.host(), have.as_ref(), want.as_ref(), named)
}
/// `matchStacks`: whether the player and what is wrong in the container make up for everything.
fn enough(n: &dyn Native, want: &[Stack], have: &[Stack], named: bool) -> bool {
    let fits = |i: usize| have[i].is_some() && want[i].is_some() && alike(n, &want[i], &have[i], named) && count(&have[i]) <= count(&want[i]);
    let mut pool: Vec<(Stack, u32)> = inv::stacks(n.host()).into_iter().filter(|s| s.is_some()).map(|s| (s.clone(), count(&s))).collect();
    pool.extend((0..have.len()).filter(|i| have[*i].is_some() && !fits(*i)).map(|i| (have[i].clone(), count(&have[i]))));
    (0..want.len()).filter(|i| want[*i].is_some()).all(|i| {
        let mut need = count(&want[i]) - if fits(i) { count(&have[i]) } else { 0 };
        for (s, left) in &mut pool {
            if need == 0 {
                break;
            }
            if *left > 0 && alike(n, &want[i], s, named) {
                let k = need.min(*left);
                need -= k;
                *left -= k;
            }
        }
        need == 0
    })
}

/// `clearCursor`: what the cursor holds goes back to the player.
fn drop_carried(n: &mut dyn Native) -> bool {
    for matching in [true, false] {
        let Some(m) = n.menu() else { return true };
        for i in 0..m.slots.len() {
            let Some(m) = n.menu() else { return true };
            let Some(c) = m.carried else { return true };
            let (slot, mine) = &m.slots[i];
            let room = match slot {
                Some(s) => matching && s.same_item(&c) && s.same_components(&c) && (s.count() as i32) < pick::max_stack(n.host(), &c),
                None => !matching,
            };
            if *mine && room {
                n.menu_click(i, 0);
            }
        }
    }
    let empty = n.menu().is_none_or(|m| m.carried.is_none());
    if !empty {
        msg::unchecked("Could not clear carried stack safely; inventory operation paused");
    }
    empty
}
fn slot(n: &mut dyn Native, i: usize) -> Stack {
    n.menu().and_then(|m| m.slots.get(i).cloned()).and_then(|s| s.0)
}
fn ready(n: &dyn Native, have: &Stack, want: &Stack, named: bool) -> bool {
    have.is_none() || want.is_some() && alike(n, have, want, named) && count(have) <= count(want)
}
/// `sendItem`.
fn fill(n: &mut dyn Native, i: usize, want: &Stack, named: bool) -> bool {
    if !drop_carried(n) {
        return false;
    }
    let have = slot(n, i);
    if !ready(n, &have, want, named) {
        n.menu_click(i, 0);
        let gone = drop_carried(n);
        let have = slot(n, i);
        if !gone {
            if have.is_none() {
                n.menu_click(i, 0);
            }
            drop_carried(n);
            return false;
        }
        if !ready(n, &have, want, named) {
            return false;
        }
    }
    let mut last = -1;
    loop {
        let have = slot(n, i);
        if !ready(n, &have, want, named) {
            return false;
        }
        let need = count(want) - count(&have);
        if need == 0 {
            break;
        }
        let Some(m) = n.menu() else { return false };
        // `getPreference`: the first stack that is enough, else the largest.
        let mine: Vec<(usize, u32)> = m.slots.iter().enumerate().filter(|(_, s)| s.1 && s.0.is_some() && alike(n, want, &s.0, named)).map(|(i, s)| (i, count(&s.0))).collect();
        let mut from = mine.iter().find(|s| s.1 >= need).copied();
        if from.is_none() {
            for s in &mine {
                if from.is_none_or(|f| s.1 > f.1) {
                    from = Some(*s);
                }
            }
        }
        let Some((from, _)) = from else { return false };
        last = from as i32;
        n.menu_click(from, 0);
        for _ in 0..need {
            if n.menu().is_none_or(|m| m.carried.is_none()) {
                break;
            }
            n.menu_click(i, 1);
        }
        n.menu_click(from, 0);
        if !drop_carried(n) || count(&slot(n, i)) <= count(&have) {
            return false;
        }
    }
    if last >= 0 {
        msg::unique_debug(|| format!("Sent item from {last} to {i}"));
    }
    let have = slot(n, i);
    exact(n, &have, want, named)
}

/// `execute`.
pub fn execute(n: &mut dyn Native) {
    let wait = o::PRINTER_INVENTORY_SCREEN_WAIT.i().max(0) as u64;
    let now = millis();
    {
        let mut l = lock();
        if now <= l.last + wait {
            drop(l);
            return msg::unique_bar("Cooldown....");
        }
        l.last = now;
    }
    let named = o::PRINTER_INVENTORY_OPERATION_ALLOW_ALL_NAMED.on();
    let Some(p) = aimed(n) else { return msg::unique_bar("Failed to raycast") };
    if lock().handled.as_ref().is_some_and(|h| h.contains(&p)) {
        msg::unique_bar("Position is already handled");
        lock().clicked = None;
        return n.close_menu();
    }
    let Some(Menu { own: false, .. }) = n.menu() else { return msg::unique_bar("Screen is not extra screen") };
    if !drop_carried(n) {
        return;
    }
    let Some(m) = n.menu() else { return };
    let theirs: Vec<usize> = (0..m.slots.len()).filter(|i| !m.slots[*i].1).collect();
    let want = wanted(n, p, theirs.len());
    if want.is_empty() {
        msg::unique_debug(|| format!("required stacks were empty for {}", at(p)));
        return n.close_menu();
    }
    msg::unique_debug(|| format!("Handled pos {}", at(p)));
    if want.len() != theirs.len() {
        return msg::unchecked(&format!("Sizes differ as {} but non-player slot size : {}", want.len(), theirs.len()));
    }
    let have: Vec<Stack> = theirs.iter().map(|i| m.slots[*i].0.clone()).collect();
    let close = o::PRINTER_INVENTORY_OPERATIONS_CLOSE_SCREEN.on();
    if !enough(n, &want, &have, named) {
        msg::unique_debug(|| format!("Does not have enough item for {}!", at(p)));
        if close {
            n.close_menu();
        }
        return;
    }
    {
        let mut l = lock();
        match l.next {
            Some((q, t)) if q == p => {
                if t > now {
                    return;
                }
                l.next = None;
            }
            _ => {
                l.next = Some((p, now + wait));
                return;
            }
        }
    }
    let mut right = false;
    for _ in 0..o::PRINTER_INVENTORY_OPERATIONS_RETRY.i().max(1) {
        right = true;
        for (i, want) in theirs.iter().zip(&want) {
            let have = slot(n, *i);
            if !exact(n, &have, want, named) && !fill(n, *i, want, named) {
                right = false;
                break;
            }
        }
        if right {
            break;
        }
        if n.menu().is_none_or(|m| m.own) {
            return;
        }
    }
    if right {
        lock().handled.get_or_insert_default().insert(p);
        msg::unique_debug(|| format!("Successfully done operation at {}", at(p)));
        if close {
            n.close_menu();
        }
    } else {
        msg::unique_debug(|| format!("Partially failed to send all items at {}, will retry", at(p)));
    }
}
