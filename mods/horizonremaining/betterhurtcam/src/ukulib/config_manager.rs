//! ukulib's `ConfigManager` (MPL-2.0, uku3lig/ukulib 2.2.1).
//!
//! Java builds the manager in a static initialiser and reads the file then. Horizon lets a
//! mod reach its config folder only from a hook in the game, so [`ConfigManager::get`]
//! reads the file the first time a hook asks for the config.

use super::toml_config_serializer::{TomlConfigSerializer, TomlFields};
use mod_api::ClientHost;

pub struct ConfigManager<T: TomlFields> {
    serializer: TomlConfigSerializer,
    config: Option<T>,
}

impl<T: TomlFields> ConfigManager<T> {
    /// `ConfigManager.createDefault(configClass, name)`.
    pub fn create_default(name: &str) -> Self {
        Self { serializer: TomlConfigSerializer::new(name), config: None }
    }

    /// `getConfig()`.
    pub fn get_config(&mut self, host: &dyn ClientHost) -> &mut T {
        if self.config.is_none() {
            self.config = Some(self.serializer.deserialize(host));
        }
        self.config.as_mut().expect("loaded above")
    }

    /// `saveConfig()`.
    pub fn save_config(&mut self, host: &dyn ClientHost) {
        if let Some(config) = &self.config {
            self.serializer.serialize(host, config);
        }
    }

    /// `replaceConfig(newConfig)`.
    pub fn replace_config(&mut self, host: &dyn ClientHost, new_config: T) {
        self.serializer.serialize(host, &new_config);
        self.config = Some(new_config);
    }

    /// `resetConfig()`.
    pub fn reset_config(&mut self, host: &dyn ClientHost) {
        let default = self.serializer.make_default();
        self.replace_config(host, default);
    }
}
