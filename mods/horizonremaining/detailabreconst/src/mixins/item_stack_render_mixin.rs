//! `com.redlimerl.detailab.mixins.ItemStackRenderMixin`: `@Inject(itemDecorations, RETURN)` on
//! `GuiGraphicsExtractor`, which draws the overlay after an item's decorations. Horizon's
//! counterpart is the `item_decorations` item hook ("after its default bar, cooldown and
//! count"). It is an item part, so it is attached to the items that can carry protection and
//! thorns (`#minecraft:enchantable/armor`); the Java mixin runs for every item.

use mod_api::{ClientHost, ItemDecorationsEvent, ItemPart};

use crate::render::inventory_armor_overlay_renderer;

pub struct ItemStackRenderMixin;

#[mod_api::horizon_part]
impl ItemPart for ItemStackRenderMixin {
    fn item_decorations(&self, _host: &dyn ClientHost, event: &mut ItemDecorationsEvent<'_>) {
        inventory_armor_overlay_renderer::render_overlay(&mut *event.draw, event.stack, event.x as i32, event.y as i32);
    }
}
