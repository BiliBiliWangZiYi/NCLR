//! `com.redlimerl.detailab.loaders.Platform`: the loader services the mod uses, over Horizon's.

use std::sync::{Arc, Mutex};

use mod_api::{ClientHost, ClientReloadListener};

type TickHandler = fn(&dyn ClientHost);

static CLIENT_TICK_HANDLERS: Mutex<Vec<TickHandler>> = Mutex::new(Vec::new());
static RELOAD_LISTENERS: Mutex<Vec<Arc<dyn ClientReloadListener>>> = Mutex::new(Vec::new());

/// `getConfigDir()`: `config/` in the game folder (the working directory).
pub fn get_config_dir() -> std::path::PathBuf {
    std::path::PathBuf::from("config")
}

/// `isModLoaded(modId)`: a Horizon mod with that id was loaded at startup.
pub fn is_mod_loaded(host: &dyn ClientHost, mod_id: &str) -> bool {
    host.loaded_mod_ids().iter().any(|id| id == mod_id)
}

/// `registerResourceReloadListener`: kept until `add_client_reload_listeners` adds it as
/// `detailab:armor` (Fabric's `ResourceManagerHelper.registerReloadListener`).
pub fn register_resource_reload_listener(listener: Arc<dyn ClientReloadListener>) {
    RELOAD_LISTENERS.lock().unwrap().push(listener);
}

pub fn reload_listeners() -> Vec<Arc<dyn ClientReloadListener>> {
    RELOAD_LISTENERS.lock().unwrap().clone()
}

/// `registerClientTick`: run at the end of each client tick (`ClientTickEvents.END_CLIENT_TICK`,
/// Horizon's `client_tick_post`).
pub fn register_client_tick(handler: TickHandler) {
    CLIENT_TICK_HANDLERS.lock().unwrap().push(handler);
}

pub fn run_client_tick(client: &dyn ClientHost) {
    let handlers = CLIENT_TICK_HANDLERS.lock().unwrap().clone();
    for handler in handlers {
        handler(client);
    }
}
