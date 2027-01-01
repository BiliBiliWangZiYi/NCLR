//! Thin glue between pure rules in `rules.rs` and Horizon host traits.

use crate::rules::{
    self, ClientClickStep, FUEL_SLOT_INDEX, FuelRoutePlan, FurnaceContext, StackView,
};
use mod_api::*;

/// Check whether `item` is a valid cooking fuel (positive burn duration).
pub fn is_fuel(host: &dyn Host, item: ItemKey) -> bool {
    host.item_burn_time(item).is_some_and(|ticks| ticks > 0)
}

/// Check whether `#fuelgoeshere:forced_fuels` is explicitly bound in the current tag snapshot.
///
/// Using `item_tag_names()` distinguishes an intentionally empty bound tag
/// (e.g. a datapack setting `{"replace": true, "values": []}`) from an unbound
/// tag (e.g. client joined a vanilla server without the mod's tag, or `FakeHost`).
fn forced_fuels_tag_bound(host: &dyn Host, tag_id: &Identifier) -> bool {
    host.tags()
        .item_tag_names()
        .is_some_and(|names| names.iter().any(|name| name == tag_id))
}

/// Check whether `item` belongs to `#fuelgoeshere:forced_fuels`.
///
/// Respects live merged tags (including datapack additions, removals, or an
/// explicitly empty tag). Falls back to the default list (`minecraft:coal`,
/// `minecraft:charcoal`) only when the tag is not bound in the current snapshot.
pub fn is_forced_fuel(host: &dyn Host, item: ItemKey, item_id: &str) -> bool {
    if let Ok(tag_id) = Identifier::parse(rules::FORCED_FUELS_TAG)
        && forced_fuels_tag_bound(host, &tag_id)
        && let Some(tag_key) = host.tags().key(&tag_id)
        && let Some(in_tag) = host.tags().is_in_tag(item, tag_key)
    {
        return in_tag;
    }
    rules::is_default_forced_fuel(item_id)
}

/// Return the currently resolved `#fuelgoeshere:forced_fuels` members for diagnostics.
///
/// Returns `(tag_bound, item_ids)`.
pub fn forced_fuel_members(host: &dyn Host) -> (bool, Vec<String>) {
    if let Ok(tag_id) = Identifier::parse(rules::FORCED_FUELS_TAG)
        && forced_fuels_tag_bound(host, &tag_id)
        && let Some(tag_key) = host.tags().key(&tag_id)
        && let Some(items) = host.tags().items(tag_key)
    {
        let mut names: Vec<String> = items.into_iter().map(|key| key.id(host)).collect();
        names.sort();
        return (true, names);
    }
    (
        false,
        rules::DEFAULT_FORCED_FUELS
            .iter()
            .map(|id| (*id).to_owned())
            .collect(),
    )
}

/// Compute the effective max stack size for `stack` inside `menu`'s fuel slot.
fn effective_fuel_max_stack(host: &dyn Host, menu: MenuRef, stack: &ItemStack) -> u32 {
    if let Some(limit) = menu.slot_holds(host, FUEL_SLOT_INDEX, stack) {
        return limit;
    }
    host.max_stack_size(stack.item()).unwrap_or(0)
}

/// Build the `FuelRoutePlan` for moving `src_stack` into `fuel_stack` of `menu`.
fn compute_route_plan(
    host: &dyn Host,
    menu: MenuRef,
    src_stack: &ItemStack,
    fuel_stack: Option<&ItemStack>,
) -> FuelRoutePlan {
    let item = src_stack.item();
    let item_id = item.id(host);
    let fuel_ok = is_fuel(host, item);
    let forced = fuel_ok && is_forced_fuel(host, item, &item_id);
    if !forced {
        return FuelRoutePlan::Default;
    }
    let src_max = effective_fuel_max_stack(host, menu, src_stack);
    let src_view = StackView::new(src_stack.count(), src_max);
    let (fuel_view, same_stackable) = match fuel_stack {
        Some(existing) if existing.count() > 0 => {
            let max = effective_fuel_max_stack(host, menu, existing);
            (
                Some(StackView::new(existing.count(), max)),
                existing.is_stackable_with(src_stack),
            )
        }
        _ => (None, false),
    };
    rules::plan_fuel_route(
        fuel_ok,
        forced,
        FurnaceContext::vanilla(),
        src_view,
        fuel_view,
        same_stackable,
    )
}

/// Convert pure click steps into Horizon `MenuClick` operations.
fn to_menu_clicks(steps: &[ClientClickStep]) -> Vec<MenuClick> {
    steps
        .iter()
        .map(|step| match *step {
            ClientClickStep::PickupLeft { slot } => MenuClick::Pickup {
                slot: Some(slot),
                button: MouseButton::Left,
            },
        })
        .collect()
}

/// Client-side handler for `container_mouse_input_pre`.
///
/// Intercepts shift-clicks from player inventory slots in vanilla furnaces when
/// the clicked stack is a forced fuel that fits (fully or partially) into the
/// fuel slot, substituting normal predicted `Pickup` clicks so the stack goes
/// straight to slot 1 even if it also has a smelting recipe.
pub fn handle_client_mouse_input_pre(
    host: &mut dyn ClientHost,
    event: &mut ContainerMouseInputPreEvent,
) -> Flow {
    let ContainerMouseInput::Button { button, pressed } = event.input else {
        return Flow::Continue;
    };
    let menu = event.menu;
    let menu_kind = menu.kind(host).flatten();
    let hovered_slot = menu.hovered_slot(host);
    let has_carried = menu
        .carried(host)
        .is_some_and(|c| c.is_some_and(|stack| stack.count() > 0));

    if !rules::should_intercept_client_mouse(
        menu_kind.as_deref(),
        button,
        pressed,
        event.modifiers,
        hovered_slot,
        has_carried,
    ) {
        return Flow::Continue;
    }

    let Some(src_slot) = hovered_slot else {
        return Flow::Continue;
    };
    let Some(Some(src_stack)) = menu.slot(host, src_slot) else {
        return Flow::Continue;
    };
    let Some(fuel_opt) = menu.slot(host, FUEL_SLOT_INDEX) else {
        return Flow::Continue;
    };

    let plan = compute_route_plan(host, menu, &src_stack, fuel_opt.as_ref());
    let steps = rules::plan_client_clicks(src_slot, FUEL_SLOT_INDEX, plan);
    if steps.is_empty() {
        return Flow::Continue;
    }

    let clicks = to_menu_clicks(&steps);
    if menu.click(host, &clicks) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

/// Locate the `ITEMS` capability slot index corresponding to furnace fuel slot 1.
fn find_fuel_capability_index(
    host: &mut dyn ServerHost,
    items: &dyn ResourceHandler<ItemResource>,
    level: LevelRef,
    pos: [i32; 3],
    target_slot: usize,
) -> Option<usize> {
    let size = items.size(host);
    let wanted = StorageSlot::new(level, pos, target_slot);
    for idx in 0..size {
        if items.backing(host, idx) == Some(wanted) {
            return Some(idx);
        }
    }
    (size == rules::FIRST_PLAYER_SLOT_INDEX && target_slot < size).then_some(target_slot)
}

/// Server-side handler for `container_click`.
///
/// Handles `ClickType.QUICK_MOVE` sent directly to a furnace menu (e.g., from a
/// vanilla client without this client hook, or a shift-click while holding an
/// item on the cursor). Performs a transactional transfer into the furnace's
/// fuel slot through `ITEMS` and cancels the original quick-move so Horizon
/// resends the synchronized menu and cursor to the client.
pub fn handle_server_container_click(
    host: &mut dyn ServerHost,
    event: &mut ContainerClickEvent<'_>,
) -> Flow {
    if event.cancelled
        || !rules::should_intercept_server_click(event.window, event.mode, event.button, event.slot)
    {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.player) else {
        return Flow::Continue;
    };
    let Some(menu) = player.container_menu(host) else {
        return Flow::Continue;
    };
    let Some(Some(kind)) = menu.kind(host) else {
        return Flow::Continue;
    };
    if !rules::is_furnace_menu_kind(&kind) {
        return Flow::Continue;
    }

    let Ok(src_slot) = usize::try_from(event.slot) else {
        return Flow::Continue;
    };
    let Some(Some(src_stack)) = menu.slot(host, src_slot) else {
        return Flow::Continue;
    };
    let Some(fuel_opt) = menu.slot(host, FUEL_SLOT_INDEX) else {
        return Flow::Continue;
    };

    let plan = compute_route_plan(host, menu, &src_stack, fuel_opt.as_ref());
    if !matches!(plan, FuelRoutePlan::MoveToFuel { .. }) {
        return Flow::Continue;
    }

    let Some(MenuSlotBacking::Player(inv_slot)) = menu.slot_backing(host, src_slot) else {
        return Flow::Continue;
    };
    let Ok(inv_slot_u32) = u32::try_from(inv_slot) else {
        return Flow::Continue;
    };
    let Some(MenuSlotBacking::BlockEntity {
        level,
        pos,
        slot: fuel_be_slot,
    }) = menu.slot_backing(host, FUEL_SLOT_INDEX)
    else {
        return Flow::Continue;
    };
    let Some(items) = level.capability(host, &ITEMS, pos, None) else {
        return Flow::Continue;
    };
    let Some(cap_idx) = find_fuel_capability_index(host, &*items, level, pos, fuel_be_slot)
    else {
        return Flow::Continue;
    };

    let resource = ItemResource::of(&src_stack);
    let src_count = src_stack.count();
    let moved = host.transaction(|host, tx| {
        let inserted = items.insert(host, tx, cap_idx, &resource, src_count);
        if inserted == 0 {
            return Err(());
        }
        let Some(new_count) = src_count.checked_sub(inserted) else {
            return Err(());
        };
        let remainder = if new_count > 0 {
            let mut left = src_stack.clone();
            if left.set_count(new_count).is_err() {
                return Err(());
            }
            Some(left)
        } else {
            None
        };
        if player
            .set_inventory_slot(host, inv_slot_u32, remainder)
            .is_err()
        {
            return Err(());
        }
        Ok(inserted)
    });

    if matches!(moved, Ok(n) if n > 0) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

/// Handle the `/fuelgoeshere` diagnostic command from its literal path.
pub fn handle_command_literals(host: &mut dyn ServerHost, literals: &[String]) -> Flow {
    if literals.first().map(String::as_str) != Some(rules::COMMAND_NAME) {
        return Flow::Continue;
    }
    let (tag_bound, members) = forced_fuel_members(host);
    let msg = rules::format_status_message(tag_bound, &members);
    let _ = host.commands().feedback(Text::literal(msg));
    Flow::Cancel
}

/// Handle the `/fuelgoeshere` diagnostic command.
pub fn handle_command(host: &mut dyn ServerHost, command: &CommandInvocation) -> Flow {
    handle_command_literals(host, &command.literals)
}
