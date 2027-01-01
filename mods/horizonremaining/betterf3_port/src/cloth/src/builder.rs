//! `api/ConfigBuilder`, `api/ConfigCategory` and `api/ConfigEntryBuilder`, so a mod's screen class
//! translates line by line. Java's `build()` on an entry has no counterpart: the entry is the
//! builder.

use mod_api::{ClientHost, Text};

use crate::entries::ConfigEntry;
use crate::screen::ClothScreen;

pub type SavingRunnable = Box<dyn FnMut(&mut dyn ClientHost)>;

pub struct ConfigCategory {
    pub name: Text,
    /// The tab's tooltip.
    pub description: Vec<Text>,
    pub entries: Vec<Box<dyn ConfigEntry>>,
}

impl ConfigCategory {
    pub fn add_entry(&mut self, entry: impl ConfigEntry + 'static) {
        self.entries.push(Box::new(entry));
    }
    pub fn set_description(&mut self, lines: impl IntoIterator<Item = Text>) {
        self.description = lines.into_iter().collect();
    }
}

pub struct ConfigBuilder {
    title: Text,
    categories: Vec<ConfigCategory>,
    saving: Option<SavingRunnable>,
    transparent: bool,
    confirm_save: bool,
    editable: bool,
    always_show_tabs: bool,
}

impl ConfigBuilder {
    /// `ConfigBuilder.create().setTitle(title)`; the defaults are `ConfigBuilderImpl`'s.
    pub fn create(title: Text) -> Self {
        ConfigBuilder {
            title,
            categories: Vec::new(),
            saving: None,
            transparent: true,
            confirm_save: true,
            editable: true,
            always_show_tabs: false,
        }
    }
    pub fn set_saving_runnable(&mut self, f: impl FnMut(&mut dyn ClientHost) + 'static) {
        self.saving = Some(Box::new(f));
    }
    pub fn set_transparent_background(&mut self, transparent: bool) {
        self.transparent = transparent;
    }
    pub fn set_does_confirm_save(&mut self, confirm: bool) {
        self.confirm_save = confirm;
    }
    pub fn set_editable(&mut self, editable: bool) {
        self.editable = editable;
    }
    pub fn set_always_show_tabs(&mut self, always: bool) {
        self.always_show_tabs = always;
    }
    /// The category of this name, made if it is new; the index is for [`Self::category`].
    pub fn get_or_create_category(&mut self, name: Text) -> usize {
        match self.categories.iter().position(|c| c.name == name) {
            Some(i) => i,
            None => {
                self.categories.push(ConfigCategory { name, description: Vec::new(), entries: Vec::new() });
                self.categories.len() - 1
            }
        }
    }
    pub fn category(&mut self, index: usize) -> &mut ConfigCategory {
        &mut self.categories[index]
    }
    pub fn build(self) -> ClothScreen {
        ClothScreen::new(
            self.title,
            self.categories,
            self.saving,
            self.transparent,
            self.confirm_save,
            self.editable,
            self.always_show_tabs,
        )
    }
}
