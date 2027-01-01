// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Held Item Tooltips for Horizon: Fuzss's Held Item Tooltips (github.com/Fuzss/held-item-tooltips,
// tag v26.3.0-mc26.3.x, MPL-2.0). This crate holds `ClientConfig` and the config screen;
// `SelectedItemHandler` and the tooltip components are in `game.rs`, a module of the game crate,
// because they call the game's own tooltip functions.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use configscreen::{ConfigScreen, ModScreen, Server};
use mod_api::{
    ClientHost, ClientPlayerLoggingOutEvent, ClientTickPostEvent, Flow, Hooks, Registrar, RegistrationContext,
    ServerHost, ServerTickEvent, SettingSpec,
};
use puzzleslib::config::{ConfigDataSet, ConfigHolder, ConfigSpec, ConfigType, Entry, INT_ANY, Kind, Value};

pub const MODID: &str = "helditemtooltips";

/// `DyeColor` constants in declaration order, with `getTextColor()`.
pub const DYE_COLORS: [(&str, u32); 16] = [
    ("WHITE", 0xFFFFFF),
    ("ORANGE", 0xFF681F),
    ("MAGENTA", 0xFF00FF),
    ("LIGHT_BLUE", 0x9AC0CD),
    ("YELLOW", 0xFFFF00),
    ("LIME", 0xBFFF00),
    ("PINK", 0xFF69B4),
    ("GRAY", 0x808080),
    ("LIGHT_GRAY", 0xD3D3D3),
    ("CYAN", 0x00FFFF),
    ("PURPLE", 0xA020F0),
    ("BLUE", 0x0000FF),
    ("BROWN", 0x8B4513),
    ("GREEN", 0x00FF00),
    ("RED", 0xFF0000),
    ("BLACK", 0x000000),
];
const DYE_NAMES: [&str; 16] = [
    "WHITE", "ORANGE", "MAGENTA", "LIGHT_BLUE", "YELLOW", "LIME", "PINK", "GRAY", "LIGHT_GRAY", "CYAN", "PURPLE",
    "BLUE", "BROWN", "GREEN", "RED", "BLACK",
];
/// `HoverTextBackground`.
const BACKGROUNDS: [&str; 3] = ["NONE", "RECTANGLE", "ADAPTIVE"];

const DATA_SET_DESCRIPTION: &str = "Format for every entry is \"<namespace>:<path>\". Tags are supported, must be in the format of \"#<namespace>:<path>\". Namespace may be omitted to use \"minecraft\" by default. May use asterisk as wildcard parameter via pattern matching, e.g. \"minecraft:*_shulker_box\" to match all shulker boxes no matter of color. Begin an entry with \"!\" to make sure it is excluded, useful e.g. when it has already been matched by another pattern.";

macro_rules! top {
    ($key:literal, $comment:literal, $kind:expr, $default:expr) => {
        Entry::new($key, &[$comment], $kind, $default)
    };
}
/// A `TooltipComponentConfig` value, in Puzzles Lib's definition order (the order of Java's
/// `HashSet<Field>`, which is also the order of the file and of the screen).
macro_rules! part {
    ($entries:ident, $part:literal, $include:literal, $ordering:literal, $priority:literal, $advanced:literal $(, $combine:literal)?) => {{
        let int = Kind::Int { min: INT_ANY.0, max: INT_ANY.1 };
        macro_rules! e {
            ($key:literal, $comment:literal, $kind:expr, $default:expr) => {
                $entries.push(Entry::new(concat!("tooltip_lines.", $part, ".", $key), &[$comment], $kind, $default))
            };
        }
        e!("priority", "Priority for rendering this tooltip. When not enough lines are available (like an item with enchantments), components with a low priority will be skipped.", int.clone(), Value::Int($priority));
        e!("advanced", "Represent information for this component as if advanced tooltips were enabled independently of the actual setting.", Kind::Bool, Value::Bool($advanced));
        e!("ordering", "The order in which this tooltip component appears in relation to other components. Smaller values appear first.", int.clone(), Value::Int($ordering));
        e!("formatting.bold", "Should the text in this component appear bold.", Kind::Bool, Value::Bool(false));
        e!("formatting.strikethrough", "Should the text in this component appear struck-through.", Kind::Bool, Value::Bool(false));
        e!("formatting.use_text_color", "Should the text in this component appear with a custom color.", Kind::Bool, Value::Bool(false));
        e!("formatting.text_color", "The color of this component's text if enabled.", Kind::Enum { names: &DYE_NAMES }, Value::Enum(0));
        e!("formatting.obfuscated", "Should the text in this component be replaced by random characters.", Kind::Bool, Value::Bool(false));
        e!("formatting.italic", "Should the text in this component appear italic.", Kind::Bool, Value::Bool(false));
        e!("formatting.underline", "Should the text in this component appear with an underline.", Kind::Bool, Value::Bool(false));
        e!("include", "Should this tooltip component be included when rendering held item tooltips.", Kind::Bool, Value::Bool($include));
        $(e!("combine_container_contents", "Merge entries for the same items in container items like shulker boxes.", Kind::Bool, Value::Bool($combine));)?
    }};
}

/// `ClientConfig`.
fn spec() -> ConfigSpec {
    let any = Kind::Int { min: INT_ANY.0, max: INT_ANY.1 };
    let from = |min: i64| Kind::Int { min, max: INT_ANY.1 };
    let mut entries = vec![
        Entry::new("item_blacklist", &["Disables held item tooltips for specified items, mainly to prevent custom tooltips from overlapping.", DATA_SET_DESCRIPTION], Kind::List, Value::List(Vec::new())),
        top!("display_scale", "Scale of held item tooltips. Works together with \"GUI Scale\" option in \"Video Settings\". A smaller scale might make room for more rows.", Kind::Int { min: 1, max: 24 }, Value::Int(6)),
        top!("max_lines", "Maximum amount of rows to be displayed for held item tooltips.", Kind::Int { min: 1, max: 12 }, Value::Int(4)),
    ];
    // The `tooltipLines` category.
    part!(entries, "attribute_modifiers", false, 50, 50, false);
    part!(entries, "disabled", true, 100, 10, false);
    part!(entries, "additional", true, 20, 80, true);
    part!(entries, "durability", true, 70, 90, false);
    part!(entries, "item_name", true, 10, 100, false);
    part!(entries, "components", true, 30, 70, false, true);
    part!(entries, "component_count", false, 90, 20, false);
    part!(entries, "identifier", false, 80, 30, false);
    entries.extend([
        top!("respect_tooltip_display", "Should the tooltip or individual components on the tooltip be hidden when the \"minecraft:tooltip_display\" component is configured.", Kind::Bool, Value::Bool(true)),
        top!("last_line", "Show how many more lines there are that currently don't fit the tooltip, just like the vanilla shulker box tooltip.", Kind::Bool, Value::Bool(true)),
        top!("background", "Show black chat background behind tooltip lines for better visibility.", Kind::Enum { names: &BACKGROUNDS }, Value::Enum(1)),
        top!("offset_x", "Offset on x-axis from screen center.", any, Value::Int(0)),
        top!("additional_tooltip_lines", "Allow other mods to modify held item tooltip contents. Lines could be both added or changed.", Kind::Bool, Value::Bool(false)),
        top!("display_time", "Amount of ticks the held item tooltip will be displayed for. Set to 0 to always display the tooltip as long as an item is being held.", from(0), Value::Int(40)).slider(0.0, 400.0),
        top!("offset_y", "Offset on y-axis from screen center.", from(0), Value::Int(59)).slider(0.0, 200.0),
        top!("update_interval", "Interval in ticks after which the tooltip will be rebuilt. Some stats such as durability are rebuilt every tick regardless of this setting.", from(1), Value::Int(20)).slider(1.0, 100.0),
    ]);
    ConfigSpec { config_type: ConfigType::Client, entries }
}

macro_rules! formatting_comment {
    ($part:literal) => {
        (concat!("tooltip_lines.", $part, ".formatting"), "Text formatting settings for this component's text appearance.")
    };
}
const SECTION_COMMENTS: &[(&str, &str)] = &[
    ("tooltip_lines", "Options for individual tooltip display entries."),
    ("tooltip_lines.attribute_modifiers", "Attributes the held item provides when used or equipped, like attack damage and armor protection."),
    ("tooltip_lines.disabled", "A warning shown for an unavailable experimental held item."),
    ("tooltip_lines.additional", "Additional information added by individual items such as painting and smithing template information."),
    ("tooltip_lines.durability", "Durability of the held item. Only shown if the item is damageable and has been used."),
    ("tooltip_lines.item_name", "Display name of the held item."),
    ("tooltip_lines.components", "Custom information added by item components present on the held item."),
    ("tooltip_lines.component_count", "Amount of components on the held item."),
    ("tooltip_lines.identifier", "Internal identifier of the held item."),
    formatting_comment!("attribute_modifiers"),
    formatting_comment!("disabled"),
    formatting_comment!("additional"),
    formatting_comment!("durability"),
    formatting_comment!("item_name"),
    formatting_comment!("components"),
    formatting_comment!("component_count"),
    formatting_comment!("identifier"),
];

static CONFIG: LazyLock<ConfigHolder> = LazyLock::new(|| {
    ConfigHolder::new(MODID, vec![spec()]).with_own_screen().with_section_comments(SECTION_COMMENTS)
});

/// `TooltipComponentConfig`.
#[derive(Clone, Copy)]
pub struct Part {
    pub include: bool,
    pub ordering: i32,
    pub priority: i32,
    pub advanced: bool,
    /// `composeStyle()`.
    pub color: Option<u32>,
    pub obfuscated: bool,
    pub bold: bool,
    pub strikethrough: bool,
    pub underline: bool,
    pub italic: bool,
}

/// The values `SelectedItemHandler` and `HoverTextManager` read.
pub struct Settings {
    pub display_scale: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub display_time: i32,
    pub max_lines: i32,
    pub update_interval: i32,
    pub last_line: bool,
    /// 0 none, 1 rectangle, 2 adaptive.
    pub background: usize,
    pub additional_tooltip_lines: bool,
    pub respect_tooltip_display: bool,
    pub combine_container_contents: bool,
    /// In `HoverTextManager`'s registration order.
    pub parts: [Part; 8],
}

macro_rules! read_part {
    ($name:literal) => {{
        macro_rules! p {
            ($key:literal) => {
                concat!("tooltip_lines.", $name, ".", $key)
            };
        }
        Part {
            include: CONFIG.get_bool(p!("include")),
            ordering: CONFIG.get_int(p!("ordering")) as i32,
            priority: CONFIG.get_int(p!("priority")) as i32,
            advanced: CONFIG.get_bool(p!("advanced")),
            color: CONFIG
                .get_bool(p!("formatting.use_text_color"))
                .then(|| DYE_COLORS[CONFIG.get_enum(p!("formatting.text_color")).min(15)].1),
            obfuscated: CONFIG.get_bool(p!("formatting.obfuscated")),
            bold: CONFIG.get_bool(p!("formatting.bold")),
            strikethrough: CONFIG.get_bool(p!("formatting.strikethrough")),
            underline: CONFIG.get_bool(p!("formatting.underline")),
            italic: CONFIG.get_bool(p!("formatting.italic")),
        }
    }};
}

pub fn settings() -> Settings {
    Settings {
        display_scale: CONFIG.get_int("display_scale") as i32,
        offset_x: CONFIG.get_int("offset_x") as i32,
        offset_y: CONFIG.get_int("offset_y") as i32,
        display_time: CONFIG.get_int("display_time") as i32,
        max_lines: CONFIG.get_int("max_lines") as i32,
        update_interval: (CONFIG.get_int("update_interval") as i32).max(1),
        last_line: CONFIG.get_bool("last_line"),
        background: CONFIG.get_enum("background"),
        additional_tooltip_lines: CONFIG.get_bool("additional_tooltip_lines"),
        respect_tooltip_display: CONFIG.get_bool("respect_tooltip_display"),
        combine_container_contents: CONFIG.get_bool("tooltip_lines.components.combine_container_contents"),
        parts: [
            read_part!("item_name"),
            read_part!("additional"),
            read_part!("components"),
            read_part!("attribute_modifiers"),
            read_part!("disabled"),
            read_part!("durability"),
            read_part!("identifier"),
            read_part!("component_count"),
        ],
    }
}

/// The held item's id, told by the game module, and the one found in `item_blacklist`.
static HELD: Mutex<Option<String>> = Mutex::new(None);
static BLACKLISTED: Mutex<Option<String>> = Mutex::new(None);

pub fn set_held_item(item: Option<&str>) {
    let mut held = HELD.lock().unwrap();
    if held.as_deref() != item {
        *held = item.map(str::to_owned);
    }
}

/// `ClientConfig.itemBlacklist.contains(item)`.
pub fn blacklisted(item: &str) -> bool {
    BLACKLISTED.lock().unwrap().as_deref() == Some(item)
}

/// An integrated server ticked since the last leave: the server config is this game's own.
static SERVER_SEEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new(MODID)) };
}

pub fn opened_from_mods_page() {
    configscreen::opened_from_mods_page(&SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    configscreen::take_opened_from_mods_page(&SCREEN)
}

/// Mod Menu's config screen factory: `new FabricConfigurationScreen(MOD_ID, parent)`.
fn create_screen(host: &dyn ClientHost) -> ConfigScreen {
    let server = if host.local_player().is_none() {
        Server::NotLoaded
    } else if SERVER_SEEN.load(Ordering::Relaxed) {
        Server::Editable
    } else {
        Server::Online
    };
    ConfigScreen::new(&CONFIG, "Held Item Tooltips", server)
}

fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen)) -> Flow {
    configscreen::input(&SCREEN, host, create_screen, f)
}

#[derive(Default)]
struct HeldItemTooltips;

#[mod_api::horizon_mod]
impl Hooks for HeldItemTooltips {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        CONFIG.register(r);
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        let spec = SettingSpec::toggle("config_screen", "helditemtooltips.config.config_screen", true);
        if let Err(e) = r.register_setting(spec) {
            eprintln!("[{MODID}] config button refused: {e}");
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _event: &mut ServerTickEvent<'_>) {
        SERVER_SEEN.store(true, Ordering::Relaxed);
        CONFIG.sync(&*host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        CONFIG.sync(&*host);
        let held = HELD.lock().unwrap().clone();
        let list = CONFIG.get_list("item_blacklist");
        let found = held.filter(|item| {
            !list.is_empty() && ConfigDataSet::from(&list).contains(&*host, "minecraft:item", item)
        });
        *BLACKLISTED.lock().unwrap() = found;
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        SERVER_SEEN.store(false, Ordering::Relaxed);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        // A changed config whose screen closed: `ModConfigSpec.save()`, then the screen goes.
        configscreen::apply(&SCREEN, host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        configscreen::render(&SCREEN, host, event, create_screen);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_released())
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        input(host, |s| s.mouse_scrolled(x as f64, y as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        configscreen::closed(&SCREEN);
    }
}
