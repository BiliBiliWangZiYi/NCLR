//! `com.redlimerl.detailab.data.ArmorBarLoader`: a `SimpleJsonResourceReloadListener` over the
//! client assets' `armor_bar/` folder, registered as `detailab:armor`. Horizon's counterpart is a
//! `ClientReloadListener` with `FileToIdConverter::json("armor_bar")`.

use std::sync::{Arc, Mutex};

use mod_api::serde_json::{self, Value};
use mod_api::{ClientReloadContext, ClientReloadListener, ReloadApply, ReloadResourceError};

use crate::api::detail_armor_bar_api::{self, BarMap};
use crate::api::render::armor_bar_render_manager::ArmorBarRenderManager;
use crate::api::render::custom_armor_bar::CustomArmorBar;
use crate::api::render::item_bar_render_manager::ItemBarRenderManager;
use crate::render::armor_trim_handler;

#[derive(Default)]
pub struct ArmorBarLoader {
    armor_list: Mutex<Option<BarMap>>,
    item_list: Mutex<Option<BarMap>>,
}

impl ArmorBarLoader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_armor_list(&self) -> BarMap {
        self.armor_list.lock().unwrap().clone().unwrap_or_default()
    }

    pub fn get_item_list(&self) -> BarMap {
        self.item_list.lock().unwrap().clone().unwrap_or_default()
    }

    pub fn is_loaded(&self) -> bool {
        self.armor_list.lock().unwrap().is_some() && self.item_list.lock().unwrap().is_some()
    }

    /// `apply(prepared, …)`: the static lists, then every definition (last wins).
    fn apply(prepared: Vec<(String, Value)>) -> (BarMap, BarMap) {
        let mut armor_builder = detail_armor_bar_api::get_static_armor_bar_list();
        let mut item_bar_builder = detail_armor_bar_api::get_static_item_bar_list();
        for (id, json) in prepared {
            let result: Result<(), String> = (|| {
                let root = json.as_object().ok_or("Not a JSON object")?;
                let items_json = root.get("items").cloned().unwrap_or(Value::Null);
                let renderer_json = root.get("render").cloned().unwrap_or(Value::Null);
                let ty = root.get("type").and_then(Value::as_str).ok_or("Missing type")?.to_string();
                if !items_json.is_array() {
                    eprintln!("[DetailArmorBar] Missing or broken item list in armor definition {id}");
                    return Ok(());
                } else if !renderer_json.is_object() {
                    eprintln!("[DetailArmorBar] Missing or broken renderer in armor definition {id}");
                    return Ok(());
                }
                let items: Option<Vec<String>> = items_json
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().filter(|s| mod_api::Identifier::parse(s).is_ok()).map(|s| {
                        if s.contains(':') { s.to_string() } else { format!("minecraft:{s}") }
                    }))
                    .collect();
                if ty == "armor" {
                    let renderer = match ArmorBarRenderManager::decode(&renderer_json) {
                        Ok(r) => Some(Arc::new(r)),
                        Err(err) => {
                            eprintln!("[DetailArmorBar] Failed to load render manager [{id}]: {err}");
                            None
                        }
                    };
                    match (items, renderer) {
                        (Some(list), Some(r)) => {
                            let bar = Arc::new(CustomArmorBar::new(Box::new(move |_| Box::new(r.as_ref().clone()))));
                            for item in list {
                                armor_builder.insert(item, bar.clone());
                            }
                        }
                        (Some(_), None) => eprintln!("[DetailArmorBar] Armor definition {id} is missing a renderer!"),
                        (None, _) => eprintln!("[DetailArmorBar] Invalid or empty item list in armor definition {id}"),
                    }
                } else if ty == "item" {
                    let renderer = match ItemBarRenderManager::decode(&renderer_json) {
                        Ok(r) => Some(Arc::new(r)),
                        Err(err) => {
                            eprintln!("[DetailArmorBar] Failed to load item render manager [{id}]: {err}");
                            None
                        }
                    };
                    match (items, renderer) {
                        (Some(list), Some(r)) => {
                            let bar = Arc::new(CustomArmorBar::new(Box::new(move |_| Box::new(r.as_ref().clone()))));
                            for item in list {
                                item_bar_builder.insert(item, bar.clone());
                            }
                        }
                        (Some(_), None) => eprintln!("[DetailArmorBar] Item definition {id} is missing a renderer!"),
                        (None, _) => eprintln!("[DetailArmorBar] Invalid or empty item list in item definition {id}"),
                    }
                } else {
                    return Err(format!("Invalid type {ty}"));
                }
                Ok(())
            })();
            if let Err(ex) = result {
                eprintln!("[DetailArmorBar] Failed to load armor definition [{id}]: {ex}");
            }
        }
        (armor_builder, item_bar_builder)
    }
}

impl ClientReloadListener for ArmorBarLoader {
    fn prepare(&self, context: &ClientReloadContext) -> Result<Box<dyn ReloadApply>, ReloadResourceError> {
        // `SimpleJsonResourceReloadListener.scanDirectory`: a file that won't parse is logged and skipped.
        let mut prepared = Vec::new();
        for id in context.list() {
            let Some(bytes) = context.read(id) else { continue };
            match serde_json::from_slice::<Value>(bytes) {
                Ok(json) => prepared.push((id.to_string(), json)),
                Err(e) => eprintln!("[DetailArmorBar] Couldn't parse data file '{id}': {e}"),
            }
        }
        Ok(<dyn ReloadApply>::new(move || {
            let (armor, item) = ArmorBarLoader::apply(prepared);
            let loader = &detail_armor_bar_api::LOADER;
            *loader.armor_list.lock().unwrap() = Some(armor);
            *loader.item_list.lock().unwrap() = Some(item);
            armor_trim_handler::clear_cache();
            println!("[DetailArmorBar] Resource pack reloaded - cleared armor trim texture cache");
        }))
    }
}
