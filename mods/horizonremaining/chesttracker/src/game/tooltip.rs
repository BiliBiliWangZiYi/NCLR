// The tooltip of an item in Chest Tracker's list: `ItemListWidget` puts the image first, then the
// item's lines and the full count, and no mod is asked for more parts.

use super::*;

pub(in crate::game) fn draw(game: &mut Game<'_>, batch: &mut HudBatch) {
    let Some(pending) = mod_chesttracker::take_tooltip() else { return };
    let Ok(stack) = pending.stack.try_into_engine(game.items()) else { return };
    let mut elements = Vec::new();
    let bundle =
        horizon_client::item_tooltip::bundle_tooltip(game.items(), &stack, 0.0, 0.0, 96.0, game.bundle_description_lines());
    if let (Some(layout), Ok(api)) = (bundle, (&stack).try_into_api()) {
        let source = mod_api::TooltipImageSource::Bundle(api);
        elements.push(Element::Image(TooltipImage { source, size: [96.0, layout.height] }));
    }
    let mut component = None;
    game.native_tooltip_component(&stack, &mut component);
    if let Some(size) = tooltip_component_size(component) {
        if let Ok(api) = (&stack).try_into_api() {
            elements.push(Element::Image(TooltipImage { source: mod_api::TooltipImageSource::ItemPart(api), size }));
        }
    }
    let lines = game.stack_tooltip_lines(&stack, false, false);
    elements.extend(lines.into_iter().map(|(t, c)| Element::Text(t.resolve_legacy(), c)));
    if let Some(Ok(count)) = pending.count.map(|t| t.try_into_engine(&())) {
        elements.push(Element::Text(count, 0xFFFF_FFFF));
    }
    if elements.is_empty() {
        return;
    }
    let sizes: Vec<_> = elements
        .iter()
        .map(|e| match e {
            Element::Text(t, _) => [game.gui.atlas.font.width_text(t), 10.0],
            Element::Image(i) => i.size,
        })
        .collect();
    let (size, offsets) = layout(&sizes, true);
    let (w, h) = (size[0].ceil(), size[1].ceil());
    let (x, y) = tooltip_position((pending.at[0], pending.at[1]), (batch.width, batch.height), (w, h));
    game.tooltip_box(batch, Some(&stack), x, y, w, h);
    passes(&elements, &offsets, [x, y], [w, h], |element, image_pass, origin, size| match (element, image_pass) {
        (Element::Text(text, color), false) => {
            batch.text_styled(&game.gui.atlas, text, origin[0], origin[1], *color, true);
        }
        (Element::Image(image), true) => game.draw_tooltip_image(batch, image, origin, size),
        _ => {}
    });
}
