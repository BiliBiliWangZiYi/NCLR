use mod_api::{item::item_stack::ItemStack, *};

fn food_values(host: &dyn ClientHost, stack: &ItemStack) -> Option<(i32, f32)> {
    let tag = ItemResource::of(stack).value(host, &ComponentId::new("minecraft:food")?)?;
    let hunger = match tag.get("nutrition")? {
        Tag::Int(n) => *n,
        Tag::Byte(n) => i32::from(*n),
        Tag::Short(n) => i32::from(*n),
        _ => return None,
    };
    let saturation = match tag.get("saturation") {
        Some(Tag::Float(n)) => f32::from_bits(*n),
        Some(Tag::Double(n)) => f64::from_bits(*n) as f32,
        _ => 0.,
    };
    Some((hunger, saturation))
}

pub fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    if let Some((nutrition, saturation)) = food_values(host, event.stack) {
        let mut line = Text::literal(format!(
            "Hunger {nutrition:+}   Saturation {saturation:+.1}"
        ));
        line.style.color = Some("#FFD16B".into());
        event.lines.push((line, u32::MAX));
    }
}

pub fn hud(host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
    if event.layer != "minecraft:player_health" || !host.playing() || host.is_paused() {
        return;
    }
    let Some(player) = host.local_player() else {
        return;
    };
    if player.is_creative(host) != Some(false)
        || player.is_spectator(host) != Some(false)
        || player.entity().is_passenger(host) == Some(true)
    {
        return;
    }
    let Some(food) = player.food(host) else {
        return;
    };
    let [width, height] = event.draw.size();
    let right = (width * 0.5).floor() + 91.;

    // Just the outline of the 9x9 drumstick
    const OUTLINE: [&[u8]; 9] = [
        &[2, 3],
        &[1, 4],
        &[0, 5],
        &[0, 6],
        &[1, 6],
        &[2, 6],
        &[3, 4, 5, 7, 8],
        &[6, 8],
        &[6, 7],
    ];
    let y = height - 39.;
    let (nutrition, saturation) = host
        .local_held_stack(Hand::Main)
        .and_then(|stack| food_values(host, &stack))
        .unwrap_or_default();
    let after = (food.level + nutrition).clamp(0, 20);
    let predicted = (food.saturation + saturation).min(after as f32);
    for i in 0..10 {
        let x = right - 9. - 8. * i as f32;
        let part = |v: f32| ((v - 2. * i as f32) * 4.5).ceil().clamp(0., 9.) as u8;
        let filled = part(food.saturation);
        let potential = part(predicted);
        let gain = part(after as f32) > part(food.level as f32);
        if potential == 0 && !gain {
            continue;
        }
        for (row, cols) in OUTLINE.iter().enumerate() {
            for &col in *cols {
                let color = if col + filled >= 9 {
                    0xffffdc29
                } else if col + potential >= 9 {
                    0xbbea9c31
                } else if gain {
                    0xbb83ef89
                } else {
                    continue;
                };
                event
                    .draw
                    .fill([x + col as f32, y + row as f32, 1., 1.], color);
            }
        }
    }
}
