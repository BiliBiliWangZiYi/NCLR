//! `ChestTrackerConfig` and `WhereIsItConfig`: YACL's `GsonConfigSerializer` files
//! `config/chesttracker.json5` and `config/whereisit.json5`.
use crate::json::J;
use std::path::Path;
use std::sync::{Arc, RwLock};

/// A `@SerialEntry` value.
pub trait Entry: Sized {
    fn save(&self) -> J;
    /// Takes the value from the file; `false` when it is missing or cannot be used, which keeps
    /// the default and has the file written again.
    fn load(&mut self, j: Option<&J>) -> bool;
}

impl Entry for bool {
    fn save(&self) -> J {
        J::Bool(*self)
    }
    fn load(&mut self, j: Option<&J>) -> bool {
        j.and_then(J::bool).map(|v| *self = v).is_some()
    }
}
impl Entry for i32 {
    fn save(&self) -> J {
        J::int(*self)
    }
    fn load(&mut self, j: Option<&J>) -> bool {
        j.and_then(J::i32).map(|v| *self = v).is_some()
    }
}
impl Entry for f32 {
    fn save(&self) -> J {
        J::float(*self)
    }
    fn load(&mut self, j: Option<&J>) -> bool {
        j.and_then(J::f32).map(|v| *self = v).is_some()
    }
}
impl Entry for Vec<String> {
    fn save(&self) -> J {
        J::Arr(self.iter().map(J::s).collect())
    }
    fn load(&mut self, j: Option<&J>) -> bool {
        let Some(list) = j.and_then(J::arr) else { return false };
        *self = list.iter().filter_map(|v| v.str().map(str::to_owned)).collect();
        true
    }
}

macro_rules! entries {
    ($($(#[$doc:meta])* $name:ident { $($field:ident: $ty:ty = $default:expr,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $(pub $field: $ty,)* }
        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }
        impl Entry for $name {
            fn save(&self) -> J {
                J::Obj(vec![$((stringify!($field).to_owned(), self.$field.save()),)*])
            }
            fn load(&mut self, j: Option<&J>) -> bool {
                let mut all = true;
                $(all &= self.$field.load(j.and_then(|j| j.get(stringify!($field))));)*
                all
            }
        }
    )*};
}

macro_rules! constants {
    ($($(#[$doc:meta])* $name:ident { $($variant:ident $text:literal,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant,)* }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];
            /// `Enum.name`.
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $text,)* }
            }
        }
        impl Entry for $name {
            fn save(&self) -> J {
                J::s(self.name())
            }
            fn load(&mut self, j: Option<&J>) -> bool {
                let found = j.and_then(J::str).and_then(|s| Self::ALL.iter().find(|v| v.name() == s));
                found.map(|v| *self = *v).is_some()
            }
        }
    )*};
}

constants! {
    /// `Storage.Type`.
    Backend { Json "JSON", Nbt "NBT", Memory "MEMORY", }
    ColourScheme {
        Solid "SOLID", Flashing "FLASHING", Pride "PRIDE", Gay "GAY", Lesbian "LESBIAN", Bisexual "BISEXUAL",
        Pansexual "PANSEXUAL", Intersex "INTERSEX", Nonbinary "NONBINARY", Trans "TRANS", Ace "ACE", Aro "ARO",
        British "BRITISH",
    }
}

/// `GuiConstants`.
pub const MIN_GRID_COLUMNS: i32 = 9;
pub const MIN_GRID_ROWS: i32 = 6;
pub const MAX_GRID_WIDTH: i32 = 18;
pub const MAX_GRID_HEIGHT: i32 = 12;

entries! {
    ChestTrackerConfig {
        gui: Gui = Gui::default(),
        rendering: Rendering = Rendering::default(),
        debug: Debug = Debug::default(),
        storage: Storage = Storage::default(),
        compatibility: Compatibility = Compatibility::default(),
    }
    Gui {
        autofocus_search_bar: bool = false,
        show_autocomplete: bool = true,
        autocomplete_shows_regular_names: bool = true,
        show_resize_widget: bool = true,
        grid_width: i32 = MIN_GRID_COLUMNS,
        grid_height: i32 = MIN_GRID_ROWS,
        hide_memory_ids: bool = true,
        item_list_text_scale: i32 = 0,
        use_custom_name_in_g_u_is: bool = true,
        inventory_button: InventoryButton = InventoryButton::default(),
    }
    InventoryButton {
        enabled: bool = true,
        show_extra: bool = true,
        always_show_extra: bool = false,
        show_export: bool = false,
    }
    Rendering { name_range: i32 = 12, }
    Debug { show_dev_hud: bool = false, disable_container_names: bool = false, }
    Storage {
        async_saving: bool = false,
        entity_memories: bool = true,
        readable_json_memories: bool = false,
        storage_backend: Backend = Backend::Nbt,
    }
    Compatibility {
        shulker_box_tooltip_integration: bool = true,
        wthit_integration: bool = true,
        litematica: Litematica = Litematica::default(),
    }
    Litematica {
        material_list_search_buttons: bool = true,
        count_ender_chest_materials: bool = true,
        count_nearby_materials: bool = false,
    }

    WhereIsItConfig {
        client: Client = Client::default(),
        common: Common = Common::default(),
        server: Server = Server::default(),
    }
    Client {
        search_using_item_in_hand: bool = false,
        play_sound_on_request: bool = false,
        close_gui_on_found_results: bool = true,
        show_slot_highlights: bool = true,
        slot_highlight_mouse_factor: f32 = 1.0,
        slot_highlight_x_factor: f32 = 1.0,
        render_highlight_above_items: bool = false,
        highlight_opacity: i32 = 102,
        highlight_time_factor: f32 = 1.0,
        show_container_names_in_results: bool = true,
        container_name_label_scale: f32 = 1.0,
        ypositiontext: f32 = 0.0,
        blocked_container_label_names: Vec<String> = Vec::new(),
        random_scheme: bool = true,
        colour_scheme: ColourScheme = ColourScheme::Pride,
        solid_colour: i32 = 0xFFBA_DA55_u32 as i32,
        compatibility: ClientCompatibility = ClientCompatibility::default(),
        debug: ClientDebug = ClientDebug::default(),
    }
    ClientCompatibility {
        recipe_book_support: bool = true,
        jei_support: bool = true,
        rei_support: bool = true,
        emi_support: bool = true,
        disable_own_container_name_labels_when_chest_tracker_loaded: bool = true,
    }
    ClientDebug { print_search_requests_in_chat: bool = false, }
    Common {
        search_range_blocks: i32 = 8,
        do_nested_search: bool = true,
        command_aliases: Vec<String> = vec!["whereis".into()],
        fadeout_time_ticks: i32 = 15 * 20,
        debug: CommonDebug = CommonDebug::default(),
    }
    CommonDebug {
        enable_default_searchers: bool = true,
        print_search_time: bool = false,
        force_server_side_highlights_only: bool = false,
        labels_are_see_through: bool = false,
    }
    Server { rate_limit: bool = true, }
}

impl ChestTrackerConfig {
    pub fn validate(&mut self) {
        let gui = &mut self.gui;
        gui.grid_width = gui.grid_width.clamp(MIN_GRID_COLUMNS, MAX_GRID_WIDTH);
        gui.grid_height = gui.grid_height.clamp(MIN_GRID_ROWS, MAX_GRID_HEIGHT);
        gui.item_list_text_scale = gui.item_list_text_scale.clamp(-6, 0);
        self.rendering.name_range = self.rendering.name_range.clamp(4, 24);
    }
}

impl Litematica {
}

impl WhereIsItConfig {
    pub fn validate(&mut self) {
        let c = &mut self.client;
        c.slot_highlight_mouse_factor = c.slot_highlight_mouse_factor.clamp(0.0, 4.0);
        c.slot_highlight_x_factor = c.slot_highlight_x_factor.clamp(0.0, 4.0);
        c.highlight_time_factor = c.highlight_time_factor.clamp(0.1, 4.0);
        c.highlight_opacity = c.highlight_opacity.clamp(0, 255);
        c.solid_colour |= 0xFF00_0000_u32 as i32;
        c.container_name_label_scale = c.container_name_label_scale.clamp(0.25, 2.0);
        c.blocked_container_label_names.retain(|e| !e.trim().is_empty());
        self.common.search_range_blocks = self.common.search_range_blocks.clamp(4, 24);
        self.common.fadeout_time_ticks = self.common.fadeout_time_ticks.clamp(5 * 20, 30 * 20);
    }
}

/// YACL's JSON5 writer: tabs, and names without quotes.
pub fn json5(j: &J, out: &mut String, depth: usize) {
    let line = |out: &mut String, depth: usize| {
        out.push('\n');
        out.push_str(&"\t".repeat(depth));
    };
    let (open, close, len) = match j {
        J::Arr(a) => ('[', ']', a.len()),
        J::Obj(o) => ('{', '}', o.len()),
        // The plain values are the same as in JSON.
        _ => return out.push_str(&j.pretty()),
    };
    out.push(open);
    for i in 0..len {
        if i > 0 {
            out.push(',');
        }
        line(out, depth + 1);
        match j {
            J::Arr(a) => json5(&a[i], out, depth + 1),
            J::Obj(o) => {
                out.push_str(&o[i].0);
                out.push_str(": ");
                json5(&o[i].1, out, depth + 1);
            }
            _ => {}
        }
    }
    if len > 0 {
        line(out, depth);
    }
    out.push(close);
}

pub fn text(config: &impl Entry) -> String {
    let mut out = String::new();
    json5(&config.save(), &mut out, 0);
    out
}

const CT_FILE: &str = "config/chesttracker.json5";
const WII_FILE: &str = "config/whereisit.json5";
static CT: RwLock<Option<Arc<ChestTrackerConfig>>> = RwLock::new(None);
static WII: RwLock<Option<Arc<WhereIsItConfig>>> = RwLock::new(None);

fn write(path: &str, config: &impl Entry) {
    let result = std::fs::create_dir_all("config").and_then(|()| std::fs::write(path, text(config)));
    if let Err(e) = result {
        log::error!("Failed to save {path}: {e}");
    }
}

/// Reads a file into the defaults: the value and whether every entry was there.
fn read<T: Entry + Default>(path: &str) -> Result<(T, bool), String> {
    let mut config = T::default();
    if !Path::new(path).exists() {
        return Ok((config, false));
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let j = J::parse(&text)?;
    if j.obj().is_none() {
        return Err("not an object".into());
    }
    let whole = config.load(Some(&j));
    Ok((config, whole))
}

/// `ChestTrackerConfig.INSTANCE.instance()`.
pub fn ct() -> Arc<ChestTrackerConfig> {
    if let Some(c) = &*CT.read().unwrap_or_else(|e| e.into_inner()) {
        return c.clone();
    }
    let mut config = match read::<ChestTrackerConfig>(CT_FILE) {
        Ok((config, _)) => config,
        Err(e) => {
            log::error!("Error loading Chest Tracker config, backing it up and restoring default: {e}");
            if let Err(e) = std::fs::rename(CT_FILE, format!("{CT_FILE}.errored")) {
                log::error!("Error backing up errored config: {e}");
            }
            ChestTrackerConfig::default()
        }
    };
    config.validate();
    write(CT_FILE, &config);
    let config = Arc::new(config);
    *CT.write().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());
    config
}

/// `WhereIsItConfig.INSTANCE.instance()`.
pub fn wii() -> Arc<WhereIsItConfig> {
    if let Some(c) = &*WII.read().unwrap_or_else(|e| e.into_inner()) {
        return c.clone();
    }
    let (mut config, whole) = read::<WhereIsItConfig>(WII_FILE).unwrap_or_else(|e| {
        log::error!("Error loading WhereIsIt config, restoring default: {e}");
        (WhereIsItConfig::default(), false)
    });
    if !whole {
        write(WII_FILE, &config);
    }
    config.validate();
    let config = Arc::new(config);
    *WII.write().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());
    config
}

/// Changes the instance without writing the file.
pub fn edit_ct(f: impl FnOnce(&mut ChestTrackerConfig)) {
    let mut config = (*ct()).clone();
    f(&mut config);
    *CT.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(config));
}
pub fn edit_wii(f: impl FnOnce(&mut WhereIsItConfig)) {
    let mut config = (*wii()).clone();
    f(&mut config);
    *WII.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(config));
}
/// `INSTANCE.save()`.
pub fn save_ct() {
    write(CT_FILE, &*ct());
}
pub fn save_wii() {
    write(WII_FILE, &*wii());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round<T: Entry + Default>(path: &str) {
        let Ok(dir) = std::env::var("CT_TEST_CONFIG") else { return };
        let text_in = std::fs::read_to_string(format!("{dir}/{path}")).unwrap();
        let mut c = T::default();
        assert!(c.load(Some(&J::parse(&text_in).unwrap())), "an entry is missing");
        assert_eq!(text(&c), text_in);
    }

    #[test]
    fn the_users_files_come_back_the_same() {
        round::<ChestTrackerConfig>("chesttracker.json5");
        round::<WhereIsItConfig>("whereisit.json5");
    }
}
