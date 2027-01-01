//! Click planner for inventory stack sorting: computes a sequence of ordinary left-pickup
//! clicks starting and ending with an empty hand so any vanilla server accepts them.
//! Partial stacks of matching items merge first, then stacks are arranged in rank order
//! (full stacks before partial stacks, empty slots last).

use mod_api::{ItemResource, ItemStack};

/// Sort order key for a stack: registry/order index, then display/item name.
pub type Rank = (usize, String);

/// Whether two stacks can merge into one stack (same item id and identical components).
pub fn same_stack_kind(a: &ItemStack, b: &ItemStack) -> bool {
    ItemResource::of(a).matches(b)
}

/// Hand + slots simulator under vanilla `AbstractContainerMenu.doClick` left `PICKUP`.
struct Sim<'a> {
    slots: Vec<Option<ItemStack>>,
    hand: Option<ItemStack>,
    max: &'a dyn Fn(&ItemStack) -> u32,
    clicks: Vec<usize>,
}

impl Sim<'_> {
    fn click(&mut self, i: usize) {
        self.clicks.push(i);
        let slot = self.slots[i].take();
        match (self.hand.take(), slot) {
            (None, s) => self.hand = s,
            (Some(h), None) => self.slots[i] = Some(h),
            (Some(h), Some(mut s)) if same_stack_kind(&s, &h) => {
                let n = (self.max)(&s).saturating_sub(s.count()).min(h.count());
                if n > 0 {
                    let _ = s.grow(n);
                }
                self.slots[i] = Some(s);
                self.hand = h.shrink(n);
            }
            (Some(h), Some(s)) => {
                self.slots[i] = Some(h);
                self.hand = Some(s);
            }
        }
    }

    fn partial(&self, i: usize) -> Option<&ItemStack> {
        self.slots[i].as_ref().filter(|s| s.count() < (self.max)(s))
    }
}

/// Indices into `slots` to left-click in order to merge and sort them.
/// Returns an empty list if already sorted or if stacks exceed their max stack size.
pub fn plan(
    slots: &[Option<ItemStack>],
    rank: &dyn Fn(&ItemStack) -> Rank,
    max: &dyn Fn(&ItemStack) -> u32,
) -> Vec<usize> {
    let n = slots.len();
    let mut sim = Sim {
        slots: slots.to_vec(),
        hand: None,
        max,
        clicks: Vec::new(),
    };
    for i in 0..n {
        for j in i + 1..n {
            let Some(s) = sim.partial(i) else {
                break;
            };
            if !sim.partial(j).is_some_and(|t| same_stack_kind(t, s)) {
                continue;
            }
            sim.click(j);
            sim.click(i);
            if sim.hand.is_some() {
                sim.click(j);
            }
        }
    }
    let stacks: Vec<ItemStack> = sim.slots.iter().flatten().cloned().collect();
    let ranks: Vec<Rank> = stacks.iter().map(rank).collect();
    let mut order: Vec<usize> = (0..stacks.len()).collect();
    order.sort_by(|&a, &b| {
        ranks[a]
            .cmp(&ranks[b])
            .then(stacks[b].count().cmp(&stacks[a].count()))
    });
    let target: Vec<Option<ItemStack>> = order
        .iter()
        .map(|&i| Some(stacks[i].clone()))
        .chain(std::iter::repeat(None))
        .take(n)
        .collect();
    for i in 0..n {
        if sim.slots[i] == target[i] {
            continue;
        }
        let Some(j) = (i + 1..n).find(|&j| sim.slots[j] == target[i]) else {
            return Vec::new();
        };
        sim.click(j);
        sim.click(i);
        if sim.hand.is_some() {
            sim.click(j);
        }
    }
    if sim.hand.is_some() || sim.slots != target {
        return Vec::new();
    }
    sim.clicks
}
