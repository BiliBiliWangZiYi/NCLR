//! The three-way slot merge: what one body changed since it was last in step, applied to the
//! shared slots. Items are moved, never copied: whatever a body gained is added once, whatever it
//! lost is taken once, even when another body touched the same slot in the meantime.
use std::ops::Range;

/// A nonempty item stack, as far as merging needs to know it.
pub trait Stack: Clone + PartialEq {
    fn count(&self) -> u32;
    /// The same stack with `count` items; `count` is at least 1.
    fn with_count(&self, count: u32) -> Self;
    fn same_item(&self, other: &Self) -> bool;
    /// Same item and components, damage included.
    fn stacks_with(&self, other: &Self) -> bool;
    fn damage(&self) -> u32;
    fn with_damage(&self, damage: u32) -> Self;
    /// Same item and components, damage aside.
    fn same_but_damage(&self, other: &Self) -> bool;
}

pub type Slots<S> = Vec<Option<S>>;

/// The item limits the merge respects.
pub trait Limits<S> {
    fn max_stack(&self, stack: &S) -> u32;
    fn max_damage(&self, stack: &S) -> u32;
}

/// Applies the changes from `base` to `cur` to `shared`. Items that no longer fit in `free` (the
/// slots any item may go to) are returned, to be dropped in the world.
pub fn merge<S: Stack>(
    shared: &mut Slots<S>,
    base: &Slots<S>,
    cur: &Slots<S>,
    free: Range<usize>,
    limits: &dyn Limits<S>,
) -> Merged<S> {
    let mut merged = Merged {
        changed: false,
        overflow: Vec::new(),
    };
    let mut removals: Vec<(usize, S)> = Vec::new();
    let mut insertions: Vec<(usize, S)> = Vec::new();
    for i in 0..shared.len() {
        if cur[i] == base[i] {
            continue;
        }
        merged.changed = true;
        // Nobody else touched the slot: take the body's as it is.
        if shared[i] == base[i] {
            shared[i] = cur[i].clone();
            continue;
        }
        if let (Some(was), Some(now)) = (&base[i], &cur[i]) {
            if was.stacks_with(now) {
                if now.count() > was.count() {
                    insertions.push((i, now.with_count(now.count() - was.count())));
                } else {
                    removals.push((i, now.with_count(was.count() - now.count())));
                }
                continue;
            }
            if let Some(held) = shared[i].as_mut().filter(|held| held.same_item(was)) {
                if was.count() == now.count() && was.same_but_damage(now) {
                    // The same tool worn by two bodies: both wears count.
                    let damage = i64::from(held.damage()) + i64::from(now.damage())
                        - i64::from(was.damage());
                    let most = i64::from(limits.max_damage(held).saturating_sub(1));
                    *held = held.with_damage(damage.clamp(0, most) as u32);
                    continue;
                }
                if now.same_item(was) {
                    // Renamed, enchanted, filled...: the newest components stay.
                    let count =
                        i64::from(held.count()) + i64::from(now.count()) - i64::from(was.count());
                    shared[i] = (count > 0).then(|| now.with_count(count as u32));
                    continue;
                }
            }
        }
        removals.extend(base[i].clone().map(|stack| (i, stack)));
        insertions.extend(cur[i].clone().map(|stack| (i, stack)));
    }

    // What a body lost leaves first. A loss nobody can pay any more (two bodies used up the same
    // item) is held against the items the same body put elsewhere, so a move is never a copy.
    let mut debts: Vec<(S, u32)> = Vec::new();
    for (i, stack) in removals {
        let left = remove(shared, i, &stack);
        if left > 0 {
            debts.push((stack, left));
        }
    }
    for (i, stack) in insertions {
        let mut count = stack.count();
        for (owed, left) in &mut debts {
            if owed.stacks_with(&stack) {
                let paid = count.min(*left);
                count -= paid;
                *left -= paid;
            }
        }
        if count > 0 {
            let left = insert(shared, i, &stack.with_count(count), free.clone(), limits);
            if left > 0 {
                merged.overflow.push(stack.with_count(left));
            }
        }
    }
    merged
}
/// What a merge did.
pub struct Merged<S> {
    pub changed: bool,
    /// Items with no room left in the shared slots.
    pub overflow: Vec<S>,
}

/// Takes `stack` out of `shared`, from slot `at` first. How many could not be found.
fn remove<S: Stack>(shared: &mut Slots<S>, at: usize, stack: &S) -> u32 {
    let mut left = stack.count();
    let mut take = |slot: &mut Option<S>| {
        if let Some(held) = slot {
            let taken = left.min(held.count());
            left -= taken;
            *slot = (held.count() > taken).then(|| held.with_count(held.count() - taken));
        }
        left
    };
    // The body's own slot may have been worn or renamed since: it is still that item.
    if shared[at]
        .as_ref()
        .is_some_and(|held| held.same_item(stack))
        && take(&mut shared[at]) == 0
    {
        return 0;
    }
    for exact in [true, false] {
        for slot in shared.iter_mut() {
            let matches = slot.as_ref().is_some_and(|held| match exact {
                true => held.stacks_with(stack),
                false => held.same_but_damage(stack),
            });
            if matches && take(slot) == 0 {
                return 0;
            }
        }
    }
    left
}

/// Puts `stack` into `shared`: slot `at` if it is empty or holds the same, then matching stacks,
/// then empty slots of `free`. How many did not fit.
pub fn insert<S: Stack>(
    shared: &mut Slots<S>,
    at: usize,
    stack: &S,
    free: Range<usize>,
    limits: &dyn Limits<S>,
) -> u32 {
    let max = limits.max_stack(stack).max(1);
    let mut left = stack.count();
    let put = |slot: &mut Option<S>, left: &mut u32, empty: bool| {
        let held = match slot {
            Some(held) if held.stacks_with(stack) => held.count(),
            None if empty => 0,
            _ => return,
        };
        let moved = (*left).min(max.saturating_sub(held));
        if moved > 0 {
            *slot = Some(stack.with_count(held + moved));
            *left -= moved;
        }
    };
    put(&mut shared[at], &mut left, true);
    for empty in [false, true] {
        // The hotbar last: a stray item should not land in someone's hand.
        let hotbar = free.start..(free.start + 9).min(free.end);
        for i in (hotbar.end..free.end).chain(hotbar) {
            if left == 0 {
                return 0;
            }
            put(&mut shared[i], &mut left, empty);
        }
    }
    left
}
