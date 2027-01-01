//! `com.redlimerl.detailab.api.DetailArmorBarAPI`. `Map<Item, CustomArmorBar>` is keyed by item id.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use super::armor_bar_builder::ArmorBarBuilder;
use super::item_bar_builder::ItemBarBuilder;
use super::render::custom_armor_bar::CustomArmorBar;
use crate::data::armor_bar_loader::ArmorBarLoader;

pub type BarMap = HashMap<String, Arc<CustomArmorBar>>;

pub fn custom_armor_bar_builder() -> ArmorBarBuilder {
    ArmorBarBuilder::default()
}

pub fn custom_item_bar_builder() -> ItemBarBuilder {
    ItemBarBuilder::default()
}

pub static LOADER: LazyLock<Arc<ArmorBarLoader>> = LazyLock::new(|| Arc::new(ArmorBarLoader::new()));

pub(crate) static STATIC_ARMOR_LIST: LazyLock<Mutex<BarMap>> = LazyLock::new(Default::default);
pub(crate) static STATIC_ITEM_LIST: LazyLock<Mutex<BarMap>> = LazyLock::new(Default::default);

pub fn get_armor_bar_list() -> BarMap {
    if LOADER.is_loaded() { LOADER.get_armor_list() } else { get_static_armor_bar_list() }
}

pub fn get_item_bar_list() -> BarMap {
    if LOADER.is_loaded() { LOADER.get_item_list() } else { get_static_item_bar_list() }
}

pub fn get_static_armor_bar_list() -> BarMap {
    STATIC_ARMOR_LIST.lock().unwrap().clone()
}

pub fn get_static_item_bar_list() -> BarMap {
    STATIC_ITEM_LIST.lock().unwrap().clone()
}
