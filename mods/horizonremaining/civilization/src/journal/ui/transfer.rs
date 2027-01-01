//! Prepare a single craft with normal inventory clicks. Neither the result,
//! equipment nor the offhand is a source or destination.
use super::*;
use crate::hearth::bundling;
use mod_api::{MenuClick, MenuRef, MouseButton};

pub(super) struct Request {
    pub menu: MenuRef,
    pub method: &'static Method,
    pub alternatives: [usize; 4],
}

// Button callbacks have a read-only host. Submit on the next frame, without
// holding the journal mutex while inventory callbacks may fire.
pub(crate) fn frame(h: &mut dyn ClientHost) {
    let Some(request) = with(|s| s.pending.take()) else {
        return;
    };
    match request.submit(h) {
        Ok(()) => close(),
        Err(reason) => with(|s| s.error = Some(reason)),
    }
}

const BAG: std::ops::Range<usize> = 9..45;
const INVALID: &str = "fill.invalid";
const MISSING: &str = "fill.missing";

fn pickup(slot: usize, button: MouseButton) -> MenuClick {
    MenuClick::Pickup {
        slot: Some(slot),
        button,
    }
}

impl Request {
    fn submit(&self, h: &mut dyn ClientHost) -> Result<(), &'static str> {
        let menu = self.menu;
        if h.screen_menu() != Some(menu) {
            return Err(INVALID);
        }
        if menu.carried(h) != Some(None) {
            return Err("fill.cursor");
        }
        let mut slots = vec![None; BAG.end];
        for i in (1..=4).chain(BAG) {
            slots[i] = menu.slot(h, i).ok_or(INVALID)?;
        }
        let mut clicks = vec![];
        let grid = self.method.grid();
        // Keep exact matches. Park other stacks in a compatible stack or a
        // free slot, making them available again to the rest of the recipe.
        let mut needs = [const { None }; 4];
        for (i, cell) in grid.into_iter().enumerate() {
            let square = i + 1;
            if let Some((group, count)) = cell {
                let need = Need::choose(
                    &self.method.inputs[group],
                    self.alternatives[group],
                    count,
                    self.method.action == "pack",
                    &slots,
                    |id| icon(h, id),
                )
                .ok_or(MISSING)?;
                if slots[square]
                    .as_ref()
                    .is_some_and(|s| need.matches(s) && s.count() == count)
                {
                    continue;
                }
                needs[i] = Some(need);
            }
            let Some(stack) = slots[square].take() else {
                continue;
            };
            let target = BAG
                .clone()
                .find(|&j| {
                    slots[j].as_ref().is_some_and(|s| {
                        s.is_stackable_with(&stack)
                            && menu
                                .slot_holds(h, j, &stack)
                                .is_some_and(|cap| cap >= s.count() + stack.count())
                    })
                })
                .or_else(|| {
                    BAG.clone().find(|&j| {
                        slots[j].is_none()
                            && menu
                                .slot_holds(h, j, &stack)
                                .is_some_and(|cap| cap >= stack.count())
                    })
                })
                .ok_or("fill.space")?;
            clicks.push(pickup(square, MouseButton::Left));
            clicks.push(pickup(target, MouseButton::Left));
            if let Some(other) = slots[target].as_mut() {
                other.grow(stack.count()).map_err(|_| INVALID)?;
            } else {
                slots[target] = Some(stack);
            }
        }
        for (i, need) in needs.into_iter().enumerate() {
            if let Some(need) = need {
                let square = i + 1;
                need.place(square, &mut slots, &mut clicks, |s| {
                    menu.slot_holds(h, square, s).unwrap_or(0)
                })?;
            }
        }
        if clicks.is_empty() || menu.click(h, &clicks) {
            Ok(())
        } else {
            Err(INVALID)
        }
    }
}

struct Need {
    key: ItemKey,
    count: u32,
    partial: bool,
}
impl Need {
    // Prefer the displayed ingredient (including a right-click choice), then
    // try the recipe's other members in catalogue order. Include the grid so
    // a matching tool already in place need not move through a full bag.
    fn choose(
        input: &Slot,
        preferred: usize,
        count: u32,
        packing: bool,
        slots: &[Option<ItemStack>],
        key: impl Fn(&str) -> Option<ItemKey>,
    ) -> Option<Self> {
        let preferred = preferred % input.ids.len();
        std::iter::once(preferred)
            .chain((0..input.ids.len()).filter(|&i| i != preferred))
            .find_map(|i| {
                let id = &input.ids[i];
                let need = Self {
                    key: key(id)?,
                    count,
                    partial: packing && id == "civilization:firewood_bundle",
                };
                // Every interchangeable ingredient uses one item. The placement
                // pass checks the exact counts, including split firewood stacks.
                (input.ids.len() == 1
                    || (1..=4)
                        .chain(BAG)
                        .any(|j| slots[j].as_ref().is_some_and(|s| need.matches(s))))
                .then_some(need)
            })
    }

    fn matches(&self, stack: &ItemStack) -> bool {
        stack.item() == self.key && (!self.partial || bundling::groups(stack) < bundling::MAX)
    }

    fn place(
        &self,
        square: usize,
        slots: &mut [Option<ItemStack>],
        clicks: &mut Vec<MenuClick>,
        capacity: impl Fn(&ItemStack) -> u32,
    ) -> Result<(), &'static str> {
        // A cell containing eight firewood can draw from multiple stacks,
        // but only stacks with identical components can share that cell.
        let sample = slots[BAG]
            .iter()
            .flatten()
            .find(|s| {
                self.matches(s)
                    && capacity(s) >= self.count
                    && slots[BAG]
                        .iter()
                        .flatten()
                        .filter(|v| v.is_stackable_with(s))
                        .map(ItemStack::count)
                        .sum::<u32>()
                        >= self.count
            })
            .ok_or(MISSING)?
            .clone();
        let mut left = self.count;
        for i in BAG {
            let Some(s) = &slots[i] else { continue };
            if !s.is_stackable_with(&sample) {
                continue;
            }
            clicks.push(pickup(i, MouseButton::Left));
            if s.count() <= left {
                left -= s.count();
                clicks.push(pickup(square, MouseButton::Left));
                slots[i] = None;
            } else {
                for _ in 0..left {
                    clicks.push(pickup(square, MouseButton::Right));
                }
                clicks.push(pickup(i, MouseButton::Left));
                slots[i] = slots[i].take().unwrap().shrink(left);
                left = 0;
            }
            if left == 0 {
                return Ok(());
            }
        }
        Err(MISSING)
    }
}

#[cfg(all(test, horizon_testing))]
mod tests {
    use super::*;
    use mod_api::{prelude::ItemsHost, testing::FakeHost};

    #[test]
    fn interchangeable_ingredients_prefer_the_selection_and_fall_back_to_available_items() {
        let mut host = FakeHost::new();
        let choices: Vec<_> = methods()
            .iter()
            .filter(|m| m.crafting())
            .flat_map(|m| &m.inputs)
            .filter(|input| input.ids.len() > 1)
            .collect();
        let ids = choices
            .iter()
            .flat_map(|g| &g.ids)
            .collect::<std::collections::BTreeSet<_>>();
        host.registries
            .resolve_items(ids.into_iter().map(|id| Identifier::parse(id).unwrap()))
            .unwrap();
        let key = |id: &str| host.item_key(&Identifier::parse(id).unwrap());
        for group in choices {
            assert_eq!(group.count, 1);
            let mut slots = vec![None; BAG.end];
            let select = |preferred, slots: &[Option<ItemStack>]| {
                Need::choose(group, preferred, 1, true, slots, key).map(|need| need.key)
            };
            let first = key(&group.ids[0]).unwrap();
            let second = key(&group.ids[1]).unwrap();
            slots[5] = Some(ItemStack::of(first)); // Never use equipment.
            assert_eq!(select(0, &slots), None);
            slots[44] = Some(ItemStack::of(second));
            assert_eq!(select(0, &slots), Some(second));
            slots[9] = Some(ItemStack::of(first));
            assert_eq!(select(0, &slots), Some(first));
            assert_eq!(select(1, &slots), Some(second));
            slots[2] = slots[44].take();
            assert_eq!(select(1, &slots), Some(second));
            if group.has("civilization:firewood_bundle") {
                slots[2] = bundling::bundle(second, bundling::MAX);
                assert_eq!(select(1, &slots), Some(first));
                slots[9] = None;
                assert_eq!(select(0, &slots), None);
            }
        }
    }

    #[test]
    fn only_compatible_stacks_can_share_a_cell() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("civilization:firewood").unwrap();
        host.registries.resolve_items([id.clone()]).unwrap();
        let key = host.item_key(&id).unwrap();
        let mut slots = vec![None; BAG.end];
        slots[9] = ItemStack::new(key, 3);
        slots[10] = ItemStack::new(key, 6);
        slots[10].as_mut().unwrap().set_damage(1);
        let mut clicks = vec![];
        let need = Need {
            key,
            count: 8,
            partial: false,
        };
        assert_eq!(need.place(2, &mut slots, &mut clicks, |_| 8), Err(MISSING));
        slots[10] = ItemStack::new(key, 6);
        assert_eq!(need.place(2, &mut slots, &mut clicks, |_| 7), Err(MISSING));
        assert!(clicks.is_empty());
        need.place(2, &mut slots, &mut clicks, |_| 8).unwrap();
        assert!(slots[9].is_none());
        assert_eq!(slots[10].as_ref().unwrap().count(), 1);
        assert!(clicks.iter().all(|c| matches!(
            c,
            MenuClick::Pickup {
                slot: Some(2 | 9 | 10),
                ..
            }
        )));
    }

    #[test]
    fn a_full_bundle_can_only_be_unpacked() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("civilization:firewood_bundle").unwrap();
        host.registries.resolve_items([id.clone()]).unwrap();
        let key = host.item_key(&id).unwrap();
        let need = Need {
            key,
            count: 1,
            partial: true,
        };
        let full = bundling::bundle(key, bundling::MAX).unwrap();
        assert!(!need.matches(&full));
        assert!(need.matches(&bundling::bundle(key, bundling::MAX - 1).unwrap()));
        assert!(
            Need {
                partial: false,
                ..need
            }
            .matches(&full)
        );
    }
}
