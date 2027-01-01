use mod_api::{item::item_stack::ItemStack, *};

pub fn shulker(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    let id = stack.item().id(host);
    id == "minecraft:shulker_box" || id.ends_with("_shulker_box")
}

pub fn grid(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    stack: &ItemStack,
    [x, y]: [f32; 2],
    mouse: Option<[f32; 2]>,
) {
    let slot = |slot_index: i32| {
        [
            x + (slot_index % 9) as f32 * 18.,
            y + (slot_index / 9) as f32 * 18.,
        ]
    };
    let mut hovered_slot = None;
    for slot_index in 0..27 {
        let [slot_x, slot_y] = slot(slot_index);
        if mouse.is_some() {
            draw.fill([slot_x, slot_y, 18., 18.], 0xffffffff);
            draw.fill([slot_x, slot_y, 17., 17.], 0xff373737);
            draw.fill([slot_x + 1., slot_y + 1., 16., 16.], 0xff8b8b8b);
        } else {
            draw.fill([slot_x, slot_y, 17., 17.], 0x604f425e);
        }
        if mouse.is_some_and(|[mx, my]| {
            (slot_x..slot_x + 18.).contains(&mx) && (slot_y..slot_y + 18.).contains(&my)
        }) {
            hovered_slot = Some(slot_index);
            draw.fill([slot_x + 1., slot_y + 1., 16., 16.], 0x80ffffff);
        }
    }
    let Some(Tag::List(items)) = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:container".into()))
    else {
        return;
    };
    let mut tooltip_item = None;
    for entry in items {
        let Some(Tag::Int(slot_index @ 0..=26)) = entry.get("slot") else {
            continue;
        };
        let Some(Tag::Compound(data)) = entry.get("item") else {
            continue;
        };
        let Some(item) = ItemStack::from_nbt(host, data) else {
            continue;
        };
        let [slot_x, slot_y] = slot(*slot_index);
        draw.item_stack(&item, [slot_x + 1., slot_y + 1.], 16.);
        if item.count() > 1 {
            let count = item.count().to_string();
            let width = draw.text_width(&count);
            draw.text(
                &count,
                [slot_x + 17. - width, slot_y + 9.],
                0xffffffff,
                true,
            );
        }
        if hovered_slot == Some(*slot_index) {
            tooltip_item = Some(item);
        }
    }
    if let (Some(item), Some(at)) = (tooltip_item, mouse) {
        let mut lines: Vec<_> = ItemResource::of(&item)
            .tooltip(host, false, false)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|t| match t {
                TooltipElement::Text(line, _) => Some(line),
                _ => None,
            })
            .collect();
        if lines.is_empty()
            && let Some(name) = item.display_name(host)
        {
            lines.push(name);
        }
        let _ = draw.gui_tooltip(&lines, at);
    }
}

pub fn panel(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>, stack: &ItemStack) {
    let draw = &mut *event.draw;
    let [width, height] = draw.size();
    let x = ((width - 176.) / 2.).floor();
    let y = ((height - 78.) / 2.).floor();
    draw.fill([0., 0., width, height], 0x99000000);
    for (offset, width, ht, color) in [
        (0., 176., 78., 0xff111111),
        (1., 174., 76., 0xffffffff),
        (3., 172., 74., 0xff555555),
        (3., 170., 72., 0xffc6c6c6),
    ] {
        draw.fill([x + offset, y + offset, width, ht], color);
    }
    let mut title = stack
        .display_name_plain(host)
        .unwrap_or_else(|| "Shulker Box".into());
    while draw.text_width(&title) > 160. && !title.is_empty() {
        title.pop();
    }
    draw.text(&title, [x + 8., y + 6.], 0xff404040, false);
    grid(
        host,
        draw,
        stack,
        [x + 7., y + 17.],
        Some(event.screen.mouse),
    );
}
