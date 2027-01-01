//! Which inventory slots pay for a build, in survival.
//!
//! Slots use Horizon's `NativeInventoryKind::Player` numbering: 0..9 the hotbar, 9..36 the rest,
//! 36..40 the armour, 40 the off hand. Like Horizon's own item helpers (`native_take_items`), only
//! plain stacks count (no damage, no components), and they are taken in `Inventory.add`'s order:
//! the selected slot, the off hand, the hotbar, then the rest.

/// The off hand's slot.
pub const OFFHAND: usize = 40;

/// What a slot holds, as far as paying is concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub item: String,
    pub count: u32,
    /// No damage and no components.
    pub plain: bool,
}

/// One slot to shrink: its number, what it holds now, and how many to take from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Take {
    pub slot: usize,
    pub had: u32,
    pub take: u32,
}

/// The order slots are paid from.
pub fn order(selected: usize) -> Vec<usize> {
    let mut v = vec![selected.min(8), OFFHAND];
    v.extend((0..36).filter(|&i| i != selected.min(8)));
    v
}

/// How many of plain `item` the slots hold. `slots[i]` is slot `i` (41 long, or 36 with the off
/// hand passed apart as `offhand`).
pub fn count(slots: &[Option<Held>], offhand: Option<&Held>, item: &str) -> u32 {
    let main: u32 = slots.iter().take(36).flatten().filter(|h| h.plain && h.item == item).map(|h| h.count).sum();
    main + offhand.filter(|h| h.plain && h.item == item).map_or(0, |h| h.count)
}

/// The slots to take up to `need` of plain `item` from: as many as there are, in order.
pub fn plan(slots: &[Option<Held>], offhand: Option<&Held>, selected: usize, item: &str, need: u32) -> Vec<Take> {
    let mut left = need;
    let mut out = Vec::new();
    for slot in order(selected) {
        if left == 0 {
            break;
        }
        let held = if slot == OFFHAND { offhand } else { slots.get(slot).and_then(Option::as_ref) };
        let Some(h) = held else { continue };
        if !h.plain || h.item != item || h.count == 0 {
            continue;
        }
        let take = h.count.min(left);
        left -= take;
        out.push(Take { slot, had: h.count, take });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(item: &str, count: u32) -> Option<Held> {
        Some(Held { item: item.into(), count, plain: true })
    }

    #[test]
    fn takes_selected_then_offhand_then_rest() {
        let mut slots = vec![None; 36];
        slots[0] = h("minecraft:stone", 10);
        slots[3] = h("minecraft:stone", 5);
        slots[20] = h("minecraft:stone", 64);
        slots[4] = Some(Held { item: "minecraft:stone".into(), count: 64, plain: false });
        let off = Held { item: "minecraft:stone".into(), count: 2, plain: true };
        assert_eq!(count(&slots, Some(&off), "minecraft:stone"), 81);
        let p = plan(&slots, Some(&off), 3, "minecraft:stone", 20);
        assert_eq!(
            p,
            vec![
                Take { slot: 3, had: 5, take: 5 },
                Take { slot: OFFHAND, had: 2, take: 2 },
                Take { slot: 0, had: 10, take: 10 },
                Take { slot: 20, had: 64, take: 3 },
            ]
        );
        assert_eq!(p.iter().map(|t| t.take).sum::<u32>(), 20);
    }

    #[test]
    fn short_of_items_takes_what_there_is() {
        let mut slots = vec![None; 36];
        slots[8] = h("minecraft:oak_planks", 3);
        let p = plan(&slots, None, 0, "minecraft:oak_planks", 10);
        assert_eq!(p, vec![Take { slot: 8, had: 3, take: 3 }]);
        assert!(plan(&slots, None, 0, "minecraft:dirt", 10).is_empty());
        assert!(plan(&slots, None, 0, "minecraft:oak_planks", 0).is_empty());
    }

    #[test]
    fn order_has_every_slot_once() {
        let o = order(4);
        assert_eq!(o.len(), 37);
        assert_eq!(&o[..3], &[4, OFFHAND, 0]);
        let mut s = o.clone();
        s.sort();
        s.dedup();
        assert_eq!(s.len(), 37);
    }
}
