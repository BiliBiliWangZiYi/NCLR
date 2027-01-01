use super::*;

// Only click slots in your own inventory
// Don't close it with anything on the cursor
fn refill(host: &mut dyn ClientHost, index: usize, id: &str) -> bool {
    let Some(player) = host.local_player() else {
        return false;
    };
    if !host.playing()
        || player.is_creative(host) != Some(false)
        || player.is_spectator(host) != Some(false)
        || player.entity().is_passenger(host) == Some(true)
    {
        return false;
    }
    if !host.open_inventory() {
        return false;
    }
    let Some(menu) = host.screen_menu() else {
        host.close_screen();
        return false;
    };
    const INVENTORY_SLOTS: usize = 46;
    const HOTBAR_START: usize = 36;
    const STORAGE: std::ops::Range<usize> = 9..45;
    let swapped = (|| {
        if menu.carried(host)?.is_some() {
            return None;
        }
        let slots = menu.slot_count(host)?;
        if slots != INVENTORY_SLOTS {
            return None;
        }

        if index > 8
            || player.selected_slot(host) != Some(index)
            || menu.slot(host, HOTBAR_START + index)?.is_some()
        {
            return None;
        }
        let from = STORAGE.into_iter().find(|&i| {
            menu.slot(host, i)
                .flatten()
                .is_some_and(|v| v.item().id(host) == id)
        })?;
        Some(menu.click(
            host,
            &[MenuClick::Swap {
                slot: from,
                with: SwapWith::Hotbar(index as u8),
            }],
        ))
    })()
    .unwrap_or(false);
    if menu.carried(host).is_some_and(|v| v.is_none()) {
        host.close_screen();
    }
    swapped
}

pub fn tick(host: &mut dyn ClientHost) {
    let playing = host.playing();
    let Some(player) = host.local_player() else {
        return;
    };
    if on(Refill) && playing && !Mod.state().freecam_enabled {
        let index = player.selected_slot(host);
        let current = host.local_held_stack(Hand::Main).map(|v| v.item().id(host));
        let previous = std::mem::replace(&mut data().previous_slot, index.zip(current.clone()));
        if current.is_none()
            && let Some((i, id)) = previous
            && index == Some(i)
            && player
                .inventory(host)
                .is_some_and(|items| items.iter().any(|v| v.item().id(host) == id))
        {
            refill(host, i, &id);
        }
    } else {
        data().previous_slot = None;
    }
}

pub fn search(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let search_text = data().inventory_query.clone();
    let (Some(search_text), Some(menu)) = (search_text, host.screen_menu()) else {
        return;
    };
    let draw = &mut *event.draw;
    let [width, _] = draw.size();
    let mut hits = 0;
    if !search_text.is_empty()
        && let Some(boxes) = menu.slot_boxes(host)
    {
        let query = search_text.to_lowercase();
        for (i, bounds) in boxes.into_iter().enumerate() {
            if let Some([x, y, width, height]) = bounds
                && let Some(v) = menu.slot(host, i).flatten()
            {
                if v.item().id(host).contains(&query)
                    || v.display_name_plain(host)
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&query)
                {
                    hits += 1;
                    draw.fill([x, y, width, height], 0x60ffb000);
                } else {
                    draw.fill([x, y, width, height], 0xb0000000);
                }
            }
        }
    }
    draw.fill([width / 2. - 90., 2., 180., 14.], 0xf11b161a);
    draw.text(
        &format!("Find  {search_text}_  ({hits})"),
        [width / 2. - 86., 5.],
        0xffffffff,
        false,
    );
}
