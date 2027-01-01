//! `com.redlimerl.detailab.api.ArmorBarBuilder`. Items are named by id (`minecraft:iron_helmet`).

use std::sync::Arc;

use mod_api::ItemStack;

use super::detail_armor_bar_api;
use super::render::armor_bar_render_manager::ArmorBarRenderManager;
use super::render::custom_armor_bar::CustomArmorBar;

type RenderFn = dyn Fn(Option<&ItemStack>) -> ArmorBarRenderManager + Send + Sync;

#[derive(Default)]
pub struct ArmorBarBuilder {
    armor: Vec<&'static str>,
    predicate: Option<Arc<RenderFn>>,
}

impl ArmorBarBuilder {
    /// Specifies the items on which the armor bar will appear when equipped.
    pub fn armor(mut self, armor_item: &[&'static str]) -> Self {
        self.armor = armor_item.to_vec();
        self
    }

    /// Specifies the render options for the Armor Bar.
    pub fn render(mut self, render_manager: impl Fn(Option<&ItemStack>) -> ArmorBarRenderManager + Send + Sync + 'static) -> Self {
        self.predicate = Some(Arc::new(render_manager));
        self
    }

    /// Registers the Custom Armor Bar so that it can be displayed.
    pub fn register(self) {
        let predicate = self.predicate.expect("Not all items have been initialized");
        let armor_bar = Arc::new(CustomArmorBar::new(Box::new(move |stack| Box::new(predicate(stack)))));
        let mut list = detail_armor_bar_api::STATIC_ARMOR_LIST.lock().unwrap();
        for armor_item in &self.armor {
            list.insert((*armor_item).to_string(), armor_bar.clone());
        }
        if !self.armor.is_empty() {
            let more = if self.armor.len() > 1 { format!("' and {} more items", self.armor.len() - 1) } else { "'".to_string() };
            println!("[DetailArmorBar] Successfully registered '{}{more}!", self.armor[0]);
        }
    }
}
