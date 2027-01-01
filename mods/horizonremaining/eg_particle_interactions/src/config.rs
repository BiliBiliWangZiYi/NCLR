//! `config/ConfigOptions` and `config/categories`: `config/eg_particle_interactions.json`. A value at
//! its default is left out of the file, as `ConfigOptions.saveConfig` does.

use std::sync::Mutex;

use mod_api::{ClientHost, ConfigPath};
use serde_json::{Map, Value};

pub const CONFIG_VERSION: i64 = 2;
const FILE: &str = "eg_particle_interactions.json";

macro_rules! kind {
    (bool) => { bool };
    (int) => { i32 };
    (text) => { &'static str };
    (list) => { Vec<String> };
}

macro_rules! default {
    (list, $v:expr) => { $v.iter().map(|s| (*s).to_owned()).collect() };
    ($k:ident, $v:expr) => { $v };
}

macro_rules! read {
    (bool, $v:expr, $out:expr, $choices:expr) => {
        if let Some(b) = $v.as_bool() { $out = b; }
    };
    (int, $v:expr, $out:expr, $choices:expr) => {
        if let Some(n) = $v.as_i64() { $out = n as i32; }
    };
    (text, $v:expr, $out:expr, $choices:expr) => {
        if let Some(c) = $v.as_str().and_then(|s| $choices.iter().find(|c| **c == s)) { $out = *c; }
    };
    (list, $v:expr, $out:expr, $choices:expr) => {
        if let Some(a) = $v.as_array() {
            $out = a.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        }
    };
}

macro_rules! category {
    ($name:ident, $id:literal, { $($field:ident: $kind:ident = $key:literal, $value:expr $(, [$($choice:literal),*])?;)* }) => {
        #[derive(Clone, PartialEq, Debug)]
        pub struct $name {
            $(pub $field: kind!($kind),)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: default!($kind, $value),)* }
            }
        }

        impl $name {
            pub const ID: &'static str = $id;

            fn read(&mut self, map: &Map<String, Value>) {
                $(if let Some(v) = map.get($key) {
                    read!($kind, v, self.$field, [$($($choice),*)?] as [&'static str; _]);
                })*
            }

            /// The values that differ from their defaults, in declaration order.
            fn write(&self) -> Vec<(&'static str, Value)> {
                let default = Self::default();
                let mut out = Vec::new();
                $(if self.$field != default.$field && !$key.is_empty() {
                    out.push(($key, Value::from(self.$field.clone())));
                })*
                out
            }
        }
    };
}

category!(General, "general", {
    pixel_consistent_terrain_particles: bool = "pixel_consistent_terrain_particles", true;
    z_fighting_fix: bool = "particle_z_fighting_fixes", true;
    projectile_velocity_fix: bool = "projectile_breaking_particle_velocity_fix", true;
    auto_collapse_config_lists: bool = "auto_collapse_config_lists", true;
    firefly_fixes: bool = "firefly_fixes", true;
    show_button_in_options_screen: bool = "show_button_in_options_screen", true;
    interaction_render_distance: int = "interaction_render_distance", 6;
    block_render_distance: int = "block_render_distance", 6;
    ambient_render_distance: int = "ambient_render_distance", 3;
    bounce_physics: bool = "particle_bounce_physics", true;
    fluid_reactivity: bool = "fluid_reactivity", true;
    allow_emissions: bool = "particle_allow_emissions", true;
    debug_emitter_bounds: bool = "", false;
    debug_tick_bounding_boxes: bool = "", false;
    debug_render_bounding_boxes: bool = "", false;
    debug_packet_errors: bool = "", false;
    debug_texture_logging: bool = "", false;
});

category!(Blocks, "block_interactions", {
    max_on_place: int = "block_max_on_place", 3;
    max_on_break: int = "block_max_on_break", 4;
    underwater_bubbles_on_place: int = "underwater_bubbles_max_on_place", 12;
    underwater_bubbles_on_break: int = "underwater_bubbles_max_on_break", 6;
    campfire_spark_enabled: bool = "campfire_spark_enabled", true;
    campfire_spark_chance: int = "campfire_spark_spawn_chance", 20;
    campfire_ember_enabled: bool = "campfire_ember_enabled", true;
    campfire_ember_chance: int = "campfire_ember_spawn_chance", 45;
    fire_spark_enabled: bool = "fire_spark_enabled", true;
    fire_spark_chance: int = "fire_spark_spawn_chance", 25;
    fire_ember_enabled: bool = "fire_ember_enabled", true;
    fire_ember_chance: int = "fire_ember_spawn_chance", 45;
    rustle_enabled: bool = "block_rustle_enabled", true;
    rustle_blocks: list = "block_rustle_blocks", RUSTLE_BLOCKS;
    anvil_sparks_enabled: bool = "anvil_use_sparks_enabled", true;
    anvil_sparks_max: int = "anvil_use_sparks_max_on_use", 18;
    grindstone_sparks_enabled: bool = "grindstone_use_sparks_enabled", true;
    grindstone_sparks_max: int = "grindstone_use_sparks_max_on_use", 12;
    falling_effect_enabled: bool = "block_falling_effect_enabled", true;
    falling_effect_render_distance: int = "block_falling_effect_render_distance", 64;
    redstone_dust_enabled: bool = "redstone_interaction_dust_enabled", true;
    redstone_dust_amount: int = "redstone_interaction_dust_amount", 6;
    smoker_smoke_enabled: bool = "smoker_smoke_enabled", true;
    furnace_embers_enabled: bool = "furnace_embers_enabled", true;
    vanilla_furnace_particles_enabled: bool = "vanilla_furnace_particles_enabled", false;
    blast_furnace_sparks_enabled: bool = "blast_furnace_sparks_enabled", true;
    leaves: text = "leaves_particle_behaviour", "custom_or_vanilla", ["custom_or_vanilla", "vanilla_only", "none"];
});

category!(Items, "item_interactions", {
    brush: text = "brush_particle_behaviour", "block_override_or_dust", ["block_override_or_vanilla", "block_override_or_dust", "none"];
    flint_sparks_enabled: bool = "flint_and_steel_sparks_enabled", true;
    flint_sparks_amount: int = "flint_and_steel_sparks_amount", 12;
    fire_charge_enabled: bool = "fire_charge_particles_enabled", true;
    fire_charge_amount: int = "fire_charge_particles_amount", 12;
    axe_strip_enabled: bool = "axe_strip_enabled", true;
    axe_strip_amount: int = "axe_strip_amount", 12;
    hoe_till_enabled: bool = "hoe_till_enabled", true;
    hoe_till_amount: int = "hoe_till_amount", 12;
    shovel_flatten_enabled: bool = "shovel_flatten_enabled", true;
    shovel_flatten_amount: int = "shovel_flatten_amount", 12;
    honey_enabled: bool = "honey_collection_enabled", true;
    honey_amount: int = "honey_collection_amount", 12;
    honey_replace_vanilla: bool = "honey_collection_replace_vanilla", true;
    accurate_mace_smash: bool = "accurate_mace_smash", true;
});

category!(Entity, "entity", {
    minecart_sparks_enabled: bool = "minecart_sparks_enabled", true;
    minecart_sparks_chance: int = "minecart_sparks_spawn_chance", 50;
    minecart_sparks_only_with_passenger: bool = "minecart_sparks_only_with_passenger", true;
    lightning_enabled: bool = "lightning_strike_enabled", true;
    lightning_arcs: int = "lightning_strike_amount_of_arcs", 3;
    lightning_sparks: int = "lightning_strike_amount_of_sparks", 18;
    item_frame_enabled: bool = "item_frame_interaction_enabled", true;
    item_frame_amount: int = "item_frame_interaction_amount", 4;
    sulfur_cube_amount: int = "sulfer_cube_amount_on_consume", 4;
});

category!(Fluids, "fluid_ambient", {
    amount_on_place: int = "amount_on_place", 15;
    lava_pop_enabled: bool = "lava_bubble_pop_enabled", true;
    lava_pop_chance: int = "lava_bubble_pop_spawn_chance", 20;
    bubble_stream_blocks: list = "underwater_bubble_stream_blocks", BUBBLE_STREAM_BLOCKS;
    bubble_stream_enabled: bool = "underwater_bubble_stream_enabled", true;
    bubble_stream_chance: int = "underwater_bubble_stream_spawn_chance", 12;
});

pub const BUBBLE_STREAM_BLOCKS: [&str; 2] = ["minecraft:seagrass", "minecraft:tall_seagrass"];
pub const RUSTLE_BLOCKS: [&str; 33] = [
    "minecraft:sugar_cane",
    "minecraft:firefly_bush",
    "minecraft:bush",
    "minecraft:short_dry_grass",
    "minecraft:tall_dry_grass",
    "minecraft:leaf_litter",
    "minecraft:vine",
    "minecraft:pale_hanging_moss",
    "minecraft:short_grass",
    "minecraft:tall_grass",
    "minecraft:fern",
    "minecraft:large_fern",
    "minecraft:sweet_berry_bush",
    "minecraft:dead_bush",
    "minecraft:seagrass",
    "minecraft:tall_seagrass",
    "minecraft:warped_roots",
    "minecraft:twisting_vines",
    "minecraft:twisting_vines_plant",
    "minecraft:nether_sprouts",
    "minecraft:crimson_roots",
    "minecraft:weeping_vines",
    "minecraft:weeping_vines_plant",
    "minecraft:hanging_roots",
    "minecraft:cobweb",
    "minecraft:snow",
    "minecraft:redstone_wire",
    "#minecraft:cave_vines",
    "#minecraft:flowers",
    "#c:flowers",
    "#c:flowers/small",
    "#c:flowers/tall",
    "#minecraft:crops",
];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Config {
    pub general: General,
    pub blocks: Blocks,
    pub items: Items,
    pub entity: Entity,
    pub fluids: Fluids,
}

impl Config {
    pub fn parse(json: &Value) -> Self {
        let mut root = json.as_object().cloned().unwrap_or_default();
        if root.get("config_version").and_then(Value::as_i64).unwrap_or(CONFIG_VERSION) < 2 {
            upgrade_underwater_bubbles(&mut root);
        }
        let mut config = Self::default();
        let section = |id: &str| root.get(id).and_then(Value::as_object);
        if let Some(m) = section(General::ID) {
            config.general.read(m);
        }
        if let Some(m) = section(Blocks::ID) {
            config.blocks.read(m);
        }
        if let Some(m) = section(Items::ID) {
            config.items.read(m);
        }
        if let Some(m) = section(Entity::ID) {
            config.entity.read(m);
        }
        if let Some(m) = section(Fluids::ID) {
            config.fluids.read(m);
        }
        config
    }

    /// The file's text, with the sections in the order of `order` (the file read).
    pub fn write(&self, order: &[String]) -> String {
        let mut sections = vec![
            (Fluids::ID, self.fluids.write()),
            (General::ID, self.general.write()),
            (Entity::ID, self.entity.write()),
            (Blocks::ID, self.blocks.write()),
            (Items::ID, self.items.write()),
        ];
        sections.sort_by_key(|(id, _)| order.iter().position(|o| o == id).unwrap_or(order.len()));
        // Gson's pretty printing, the keys in the order they were registered.
        let mut out = format!("{{\n  \"config_version\": {CONFIG_VERSION}");
        for (id, entries) in sections {
            out.push_str(&format!(",\n  \"{id}\": {{"));
            for (i, (key, value)) in entries.iter().enumerate() {
                let value = serde_json::to_string_pretty(value).unwrap_or_default().replace('\n', "\n    ");
                out.push_str(&format!("{}\n    \"{key}\": {value}", if i > 0 { "," } else { "" }));
            }
            out.push_str(if entries.is_empty() { "}" } else { "\n  }" });
        }
        out.push_str("\n}");
        out
    }
}

/// `UnderwaterBubble1to2Upgrade`
fn upgrade_underwater_bubbles(root: &mut Map<String, Value>) {
    let Some(map) = root.get_mut(Blocks::ID).and_then(Value::as_object_mut) else { return };
    for (enabled, max) in [
        ("underwater_bubbles_on_place_enabled", "underwater_bubbles_max_on_place"),
        ("underwater_bubbles_on_break_enabled", "underwater_bubbles_max_on_break"),
    ] {
        if map.get(enabled).and_then(Value::as_bool) == Some(false) {
            map.remove(enabled);
            map.insert(max.to_owned(), Value::from(0));
        }
    }
}

struct Stored {
    config: Option<Config>,
    order: Vec<String>,
}

static STORED: Mutex<Stored> = Mutex::new(Stored { config: None, order: Vec::new() });

pub fn with<T>(f: impl FnOnce(&mut Config) -> T) -> T {
    let mut stored = STORED.lock().unwrap_or_else(|e| e.into_inner());
    f(stored.config.get_or_insert_with(Config::default))
}

fn path() -> Option<ConfigPath> {
    ConfigPath::new(FILE).ok()
}

pub fn save(host: &mut dyn ClientHost) {
    let Some(path) = path() else { return };
    let order = STORED.lock().unwrap_or_else(|e| e.into_inner()).order.clone();
    let text = with(|c| c.write(&order));
    if let Err(e) = host.config_files().write(&path, text.as_bytes()) {
        eprintln!("[eg_particle_interactions] error saving the configuration: {e:?}");
    }
}

/// `ConfigOptions.readConfig`: read the file, or write the defaults when there is none.
pub fn load(host: &mut dyn ClientHost) {
    let Some(path) = path() else { return };
    let read = host.config_files().read(&path);
    match read {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(json) => {
                let config = Config::parse(&json);
                // The order the file has its sections in.
                let text = String::from_utf8_lossy(&bytes);
                let mut order: Vec<(usize, String)> = json
                    .as_object()
                    .into_iter()
                    .flat_map(Map::keys)
                    .map(|key| (text.find(&format!("\"{key}\"")).unwrap_or(usize::MAX), key.clone()))
                    .collect();
                order.sort();
                let mut stored = STORED.lock().unwrap_or_else(|e| e.into_inner());
                stored.config = Some(config);
                stored.order = order.into_iter().map(|(_, key)| key).collect();
            }
            Err(e) => eprintln!("[eg_particle_interactions] the config is not JSON, keeping the defaults: {e}"),
        },
        Err(_) => save(host),
    }
}
