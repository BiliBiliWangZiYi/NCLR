//! `com.redlimerl.detailab.DetailArmorBar`.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, Identifier, ItemStack};

use crate::api::detail_armor_bar_api;
use crate::api::render::armor_bar_render_manager::ArmorBarRenderManager;
use crate::api::render::item_bar_render_manager::ItemBarRenderManager;
use crate::api::render::texture_offset::TextureOffset;
use crate::compat::mod_compatibility;
use crate::config::detail_armor_bar_config::{DetailArmorBarConfig, Options};
use crate::events::{damage_event_handler, durability_notification_handler};
use crate::java_awt_color::Color;
use crate::loaders::platform;
use crate::mc;

pub const MOD_CONTAINER_ID: &str = "detailabreconst";
pub const MOD_ID: &str = "detailab";

pub fn gui_armor_bar() -> Identifier {
    static ID: LazyLock<Identifier> = LazyLock::new(|| Identifier::parse("detailab:textures/armor_bar.png").unwrap());
    ID.clone()
}

const COMPATIBILITY_MODS: [&str; 2] = ["healthoverlay", "overflowingbars"];

pub(crate) static CONFIG: LazyLock<Mutex<DetailArmorBarConfig>> =
    LazyLock::new(|| Mutex::new(DetailArmorBarConfig::new("detailarmorbar.json")));
static CONFIG_LOADED: Mutex<bool> = Mutex::new(false);

/// A copy of the options as `getConfig()` hands them out (reads only).
pub struct ConfigView(Options);

impl ConfigView {
    pub fn get_options(&self) -> &Options {
        &self.0
    }
}

pub fn get_config() -> ConfigView {
    ConfigView(CONFIG.lock().unwrap().get_options().clone())
}

/// `loadConfig()`, run on first use with a host (the config file is read through it).
pub fn load_config(host: &dyn ClientHost) {
    let mut loaded = CONFIG_LOADED.lock().unwrap();
    if *loaded {
        return;
    }
    CONFIG.lock().unwrap().load(&platform::get_config_dir());
    *loaded = true;
    drop(loaded);
    // The tail of `initializeClient`, which needs the loaded options and the mod list.
    for compatibility_mod in COMPATIBILITY_MODS {
        if platform::is_mod_loaded(host, compatibility_mod) {
            CONFIG.lock().unwrap().get_options_mut().toggle_compatible_heart_mod = true;
        }
    }
    if mod_compatibility::is_overflowing_bars_loaded(host) {
        println!("[DetailArmorBar] OverflowingBars detected - using compatible rendering mode");
    }
}

static MILLIS: AtomicI64 = AtomicI64::new(0);

/// Called from each hook with the game's clock, which `getTicks` reads.
pub fn set_millis(millis: i64) {
    MILLIS.store(millis, Ordering::Relaxed);
}

/// `getTicks()`: `System.currentTimeMillis() / 50`. A wasm mod has no wall clock; the game's
/// own millisecond clock (`Util.getMillis`) advances at the same rate.
pub fn get_ticks() -> i64 {
    MILLIS.load(Ordering::Relaxed) / 50
}

pub fn initialize_client() {
    platform::register_resource_reload_listener(detail_armor_bar_api::LOADER.clone());

    let outline = TextureOffset::new(9, 0);
    let outline_half = TextureOffset::new(27, 0);
    let bar = move |full: (i32, i32), half: (i32, i32)| {
        move |_: Option<&ItemStack>| {
            ArmorBarRenderManager::new(
                gui_armor_bar(),
                128,
                128,
                TextureOffset::new(full.0, full.1 + is_vanilla_texture()),
                TextureOffset::new(half.0, half.1 + is_vanilla_texture()),
                outline,
                outline_half,
            )
        }
    };
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:netherite_chestplate", "minecraft:netherite_helmet", "minecraft:netherite_leggings", "minecraft:netherite_boots"])
        .render(bar((9, 9), (0, 9)))
        .register();
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:diamond_helmet", "minecraft:diamond_leggings", "minecraft:diamond_chestplate", "minecraft:diamond_boots"])
        .render(bar((27, 9), (18, 9)))
        .register();
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:turtle_helmet"])
        .render(bar((45, 9), (36, 9)))
        .register();
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:iron_helmet", "minecraft:iron_leggings", "minecraft:iron_chestplate", "minecraft:iron_boots"])
        .render(bar((63, 9), (54, 9)))
        .register();
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:chainmail_helmet", "minecraft:chainmail_leggings", "minecraft:chainmail_chestplate", "minecraft:chainmail_boots"])
        .render(bar((81, 9), (72, 9)))
        .register();
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:golden_helmet", "minecraft:golden_leggings", "minecraft:golden_chestplate", "minecraft:golden_boots"])
        .render(bar((99, 9), (90, 9)))
        .register();
    // Shifted it down to match the portion in armor_bar.png.
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:copper_helmet", "minecraft:copper_leggings", "minecraft:copper_chestplate", "minecraft:copper_boots"])
        .render(bar((9, 74), (0, 74)))
        .register();
    detail_armor_bar_api::custom_armor_bar_builder()
        .armor(&["minecraft:leather_helmet", "minecraft:leather_leggings", "minecraft:leather_chestplate", "minecraft:leather_boots"])
        .render(move |item_stack: Option<&ItemStack>| {
            // `DyedItemColor.getOrDefault(itemStack, -6265536)`.
            let leather_armor = item_stack
                .and_then(|s| mc::patch_get(s, "minecraft:dyed_color"))
                .and_then(|tag| mc::field(tag, "rgb").and_then(mc::tag_num).or_else(|| mc::tag_num(tag)))
                .map(|v| v as i64 as i32)
                .unwrap_or(-6265536);
            let color = Color::from_rgb(leather_armor);
            ArmorBarRenderManager::new_colored(
                gui_armor_bar(),
                128,
                128,
                TextureOffset::new(117, 9 + is_vanilla_texture()),
                TextureOffset::new(108, 9 + is_vanilla_texture()),
                outline,
                outline_half,
                color,
            )
        })
        .register();
    detail_armor_bar_api::custom_item_bar_builder()
        .item("minecraft:elytra")
        .render(|_| ItemBarRenderManager::new(gui_armor_bar(), 128, 128, TextureOffset::new(36, 0), TextureOffset::new(54, 0), true))
        .register();

    damage_event_handler::register();
    durability_notification_handler::register();
}

pub fn is_vanilla_texture() -> i32 {
    if get_config().get_options().toggle_vanilla_texture { 45 } else { 0 }
}
