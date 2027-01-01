//! The client config the jar's `Configs$Client` reads, backed by the SDK's
//! **client-side** `ConfigFiles` service (gated at the campaign pin).
//!
//! `register_configs` registers `config/overloadedarmorbar-client.toml` as a
//! `Client` config, so the window writes the default text at startup and
//! `config_loading` hands its text to the client. The port's own `/oab config`
//! probe writes new text through `ConfigFiles::write` and reads it straight
//! back through `ConfigFiles::read`, so the parsed result is what the next HUD
//! frame uses — no reliance on the game's once-a-second mtime poll.

use std::sync::{Mutex, MutexGuard};

use mod_api::{ConfigPath, Host};

use crate::runtime;

/// The registered config's path, relative to the game's `config/` folder.
pub const CONFIG_FILE: &str = "overloadedarmorbar-client.toml";

struct Cached {
    config: runtime::Config,
    /// File mtime in milliseconds when last looked at; `None` after a load so
    /// the first world-phase look re-reads once.
    modified_millis: Option<u64>,
}

static CONFIG: Mutex<Option<Cached>> = Mutex::new(None);

fn cached() -> MutexGuard<'static, Option<Cached>> {
    CONFIG
        .lock()
        .expect("the overloadedarmorbar config lock is held for one short read")
}

/// Store the text the game loaded (`config_loading` / `config_reloading`).
pub fn loaded(text: &str) {
    *cached() = Some(Cached {
        config: runtime::parse_config(text),
        modified_millis: None,
    });
}

/// The config in force, re-read from disk when the file's mtime changed.
pub fn current(host: &dyn Host) -> runtime::Config {
    let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
        return runtime::Config::default();
    };
    let mut guard = cached();
    let Some(state) = guard.as_mut() else {
        return runtime::Config::default();
    };
    let modified = modified(host, &path);
    if modified != state.modified_millis {
        if let Ok(bytes) = host.config_files().read(&path) {
            state.config = runtime::parse_config(&String::from_utf8_lossy(&bytes));
        }
        state.modified_millis = modified;
    }
    state.config.clone()
}

/// A cache-only read for the render hook, which needs no file access.
pub fn snapshot() -> runtime::Config {
    cached()
        .as_ref()
        .map(|state| state.config.clone())
        .unwrap_or_default()
}

/// Write the config text and read it back through the client's config files,
/// so a probe takes effect on the very next frame.
pub fn write(host: &dyn Host, text: &str) -> Result<(), String> {
    let path = ConfigPath::new(CONFIG_FILE).map_err(|e| e.to_string())?;
    host.config_files()
        .write(&path, text.as_bytes())
        .map_err(|e| e.to_string())?;
    let bytes = host.config_files().read(&path).map_err(|e| e.to_string())?;
    loaded(&String::from_utf8_lossy(&bytes));
    Ok(())
}

fn modified(host: &dyn Host, path: &ConfigPath) -> Option<u64> {
    host.config_files()
        .stat(path)
        .ok()
        .flatten()
        .map(|stat| stat.modified_millis)
}
