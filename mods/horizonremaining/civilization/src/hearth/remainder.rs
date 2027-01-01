//! On keyboard close, drop the outstanding result and leave the freed cord
//! for vanilla to return. Moving the bundle cancels the drop.
use super::{KEYS, bundling::STACK};
use mod_api::*;
use std::cell::Cell;

thread_local! {
    static CLOSING: Cell<Option<MenuRef>> = const { Cell::new(None) };
}

pub fn reset() {
    CLOSING.set(None);
}

fn outstanding(h: &dyn ClientHost, menu: MenuRef) -> bool {
    let Some(k) = KEYS.get() else { return false };
    let end = match None::<&'static str> {
        Some("inventory") => 4,
        Some("minecraft:crafting") => 9,
        _ => return false,
    };
    menu.slot(h, 0)
        .flatten()
        .is_some_and(|s| s.item() == k.wood && s.count() == STACK)
        && (1..=end).any(|i| {
            menu.slot(h, i)
                .flatten()
                .is_some_and(|s| s.item() == k.bundle && super::bundling::groups(&s) == 1)
        })
}

pub fn close_key(h: &dyn ClientHost, key: &str) -> bool {
    let Some(menu) = h.screen_menu() else {
        return false;
    };
    if !outstanding(h, menu)
        || !(key == "key.keyboard.escape"
            || h.all_keybinds()
                .iter()
                .any(|k| k.id == "key.inventory" && k.key == key))
    {
        return false;
    }
    CLOSING.set(Some(menu));
    true
}

pub fn frame(h: &mut dyn ClientHost) {
    let Some(menu) = CLOSING.take() else { return };
    if Some(menu) != h.screen_menu() {
        return;
    }
    if outstanding(h, menu) {
        let drop = MenuClick::Throw {
            slot: 0,
            whole_stack: true,
        };
        if menu.carried(h) == Some(None) {
            menu.click(h, &[drop]);
        } else if let Some(slot) = (10..45).find(|&slot| menu.slot(h, slot) == Some(None)) {
            // Parking in the crafting grid would invalidate the result.
            let park = MenuClick::Pickup {
                slot: Some(slot),
                button: MouseButton::Left,
            };
            menu.click(h, &[park.clone(), drop, park]);
        } else if menu
            .carried(h)
            .flatten()
            .is_some_and(|s| s.item().id(h) == super::WOOD && s.count() == STACK)
        {
            // With no parking space, the two full stacks are interchangeable.
            menu.click(
                h,
                &[
                    MenuClick::Pickup {
                        slot: None,
                        button: MouseButton::Left,
                    },
                    MenuClick::Pickup {
                        slot: Some(0),
                        button: MouseButton::Left,
                    },
                ],
            );
        }
    }
    menu.close(h);
}
