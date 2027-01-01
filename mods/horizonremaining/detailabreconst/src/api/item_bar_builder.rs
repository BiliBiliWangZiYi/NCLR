//! `com.redlimerl.detailab.api.ItemBarBuilder`. The item is named by id (`minecraft:elytra`).

use std::sync::Arc;

use mod_api::ItemStack;

use super::detail_armor_bar_api;
use super::render::custom_armor_bar::CustomArmorBar;
use super::render::item_bar_render_manager::ItemBarRenderManager;

type RenderFn = dyn Fn(Option<&ItemStack>) -> ItemBarRenderManager + Send + Sync;

#[derive(Default)]
pub struct ItemBarBuilder {
    item: Option<&'static str>,
    predicate: Option<Arc<RenderFn>>,
}

impl ItemBarBuilder {
    pub fn item(mut self, item: &'static str) -> Self {
        self.item = Some(item);
        self
    }

    pub fn render(mut self, render_manager: impl Fn(Option<&ItemStack>) -> ItemBarRenderManager + Send + Sync + 'static) -> Self {
        self.predicate = Some(Arc::new(render_manager));
        self
    }

    pub fn register(self) {
        let (Some(item), Some(predicate)) = (self.item, self.predicate) else {
            panic!("Not all items have been initialized");
        };
        let bar = Arc::new(CustomArmorBar::new(Box::new(move |stack| Box::new(predicate(stack)))));
        detail_armor_bar_api::STATIC_ITEM_LIST.lock().unwrap().insert(item.to_string(), bar);
        println!("[DetailArmorBar] Successfully registered '{item}'!");
    }
}
