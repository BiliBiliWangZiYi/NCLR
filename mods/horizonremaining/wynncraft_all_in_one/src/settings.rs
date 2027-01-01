//! Every setting and key once: registered from here and listed from here in the menu.
use mod_api::{ClientHost, KeyConflictContext, KeyRegistration, Registrar, SettingSpec};

pub enum Setting {
    Toggle { key: &'static str, default: bool },
    Choice { key: &'static str, options: &'static [&'static str], default: usize },
    Range { key: &'static str, min: f64, max: f64, step: f64, default: f64 },
    Key { id: &'static str, default: &'static str },
}
use crate::bag::{FAVOURITE_KEY, LOCK_KEY, MARKET_KEY};
use crate::tooltip::{CHANCE_KEY, COMPARE_KEY, RANGE_KEY, SELECT_KEY};
use Setting::{Choice, Key, Range, Toggle};

pub const MENU_KEY: &str = "menu";
pub const PARTY_KEY: &str = "party_menu";
pub const WATCH_KEY: &str = "stopwatch";
pub const WATCH_RESET_KEY: &str = "stopwatch_reset";
pub const SILENCE_KEY: &str = "silence";
pub const GUILD_KEY: &str = "guild_menu";
pub const TAB_KEY: &str = "chat_tab";
pub const PEEK_KEY: &str = "chat_peek";
pub const BOMB_KEYS: [(&str, &str); 2] = [("bomb_party", "p"), ("bomb_guild", "g")];
pub const SHARE_KEY: &str = "share_item";
pub const COPY_KEY: &str = "copy_item";
pub const POUCH_KEY: &str = "emerald_pouch";
pub const INGREDIENTS_KEY: &str = "ingredient_pouch";
pub const GUILD_BANK_KEY: &str = "guild_bank";
pub const WHEEL_KEY: &str = "command_wheel";
pub const PLACE_KEY: &str = "share_place";
pub const ZOOM_KEY: &str = "zoom";
pub const WAYPOINT_KEY: &str = "new_waypoint";

pub const GROUPS: [(&str, &[Setting]); 14] = [
    (
        "hud",
        &[
            Toggle { key: "bars", default: true },
            Toggle { key: "effects", default: true },
            Range { key: "hud_y", min: 0.0, max: 100.0, step: 5.0, default: 35.0 },
        ],
    ),
    (
        "overlays",
        &[
            Toggle { key: "ability_bars", default: true },
            Toggle { key: "xp_bar", default: true },
            Toggle { key: "tower", default: true },
            Toggle { key: "totems", default: true },
            Toggle { key: "bombs", default: true },
            Range { key: "bombs_most", min: 1.0, max: 12.0, step: 1.0, default: 4.0 },
            Toggle { key: "combat_xp", default: false },
            Toggle { key: "trackers", default: true },
            Toggle { key: "damage", default: false },
            Toggle { key: "lootrun", default: true },
            Toggle { key: "work", default: true },
            Toggle { key: "mounts", default: true },
            Range { key: "mount_food", min: 0.0, max: 115.0, step: 5.0, default: 0.0 },
            Toggle { key: "tokens", default: true },
            Toggle { key: "rings", default: true },
            Toggle { key: "cast_edge", default: true },
            Toggle { key: "info", default: false },
            Toggle { key: "todo", default: true },
            Toggle { key: "clock", default: false },
            Toggle { key: "speed", default: false },
            Toggle { key: "purse", default: false },
            Range { key: "bag_full", min: 0.0, max: 10.0, step: 1.0, default: 0.0 },
            Range { key: "middle_y", min: 50.0, max: 220.0, step: 5.0, default: 105.0 },
            Toggle { key: "cast_message", default: false },
            Toggle { key: "streamer", default: false },
            Toggle { key: "place_banner", default: true },
            Toggle { key: "gear_wear", default: false },
            Toggle { key: "totem_warning", default: false },
            Choice { key: "hide_hits", options: &["none", "damage", "kills", "both"], default: 0 },
            Toggle { key: "cutscene_cross", default: true },
            Toggle { key: "jump_bar", default: true },
            Toggle { key: "held_cooldown", default: false },
            Toggle { key: "tracker", default: true },
            Toggle { key: "tracker_sound", default: true },
            Toggle { key: "goals", default: true },
            Toggle { key: "title_support", default: true },
            Toggle { key: "party_bars", default: true },
            Toggle { key: "party_mana", default: true },
            Toggle { key: "party_beacon", default: true },
            Toggle { key: "guild_beacon", default: true },
            Toggle { key: "hide_sidebar", default: false },
            Range { key: "low_mana_at", min: 0.0, max: 50.0, step: 5.0, default: 0.0 },
            Range { key: "low_health_at", min: 0.0, max: 80.0, step: 5.0, default: 25.0 },
            Toggle { key: "potion_guard", default: false },
            Range { key: "potion_guard_at", min: 50.0, max: 100.0, step: 5.0, default: 95.0 },
            Toggle { key: "trade_guard", default: false },
            Choice { key: "swap_clicks", options: &["none", "bow", "all"], default: 0 },
            Key { id: WATCH_KEY, default: "key.keyboard.unknown" },
            Key { id: WATCH_RESET_KEY, default: "key.keyboard.unknown" },
            Key { id: SILENCE_KEY, default: "key.keyboard.unknown" },
        ],
    ),
    (
        "raids",
        &[
            Toggle { key: "raid_timer", default: true },
            Toggle { key: "raid_session", default: false },
            Toggle { key: "raid_times", default: true },
            Toggle { key: "raid_alerts", default: true },
            Toggle { key: "alert_sound", default: true },
            Toggle { key: "wars", default: true },
            Toggle { key: "war_marker", default: true },
            Toggle { key: "war_count", default: false },
            Toggle { key: "war_horn", default: true },
            Toggle { key: "aura", default: true },
            Toggle { key: "curse", default: true },
            Toggle { key: "sorrow", default: true },
            Range { key: "acolyte", min: 0.0, max: 3.0, step: 1.0, default: 0.0 },
            Choice { key: "hide_players", options: &["listed", "war", "all", "none"], default: 0 },
            Toggle { key: "guild_raid_guard", default: false },
            Range { key: "effect_warning", min: 0.0, max: 60.0, step: 5.0, default: 10.0 },
            Range { key: "wear_warning", min: 0.0, max: 50.0, step: 5.0, default: 10.0 },
        ],
    ),
    (
        "chat",
        &[
            Toggle { key: "voices", default: true },
            Toggle { key: "voice_from_npc", default: true },
            Toggle { key: "voice_continue", default: false },
            Range { key: "voice_volume", min: 0.0, max: 100.0, step: 5.0, default: 100.0 },
            Toggle { key: "message_sound", default: true },
            Toggle { key: "chat_places", default: true },
            Toggle { key: "mentions", default: true },
            Toggle { key: "mention_sound", default: true },
            Toggle { key: "death_place", default: true },
            Toggle { key: "notices", default: true },
            Toggle { key: "hide_greetings", default: true },
            Toggle { key: "hide_level_ups", default: false },
            Toggle { key: "hide_party_adverts", default: false },
            Toggle { key: "aliases", default: true },
            Toggle { key: "price_words", default: true },
            Toggle { key: "hide_repeats", default: false },
            Toggle { key: "chat_tabs", default: true },
            Key { id: TAB_KEY, default: "key.keyboard.unknown" },
            Key { id: PEEK_KEY, default: "key.keyboard.unknown" },
            Key { id: SHARE_KEY, default: "key.keyboard.f5" },
            Key { id: BOMB_KEYS[0].0, default: "key.keyboard.unknown" },
            Key { id: BOMB_KEYS[1].0, default: "key.keyboard.unknown" },
            Toggle { key: "chat_items", default: true },
            Toggle { key: "chat_bubbles", default: false },
            Toggle { key: "chat_copy", default: false },
            Toggle { key: "chat_unwrap", default: false },
            Choice { key: "nicknames", options: &["keep", "both", "real"], default: 0 },
            Toggle { key: "scripts", default: true },
            Toggle { key: "chat_times", default: false },
            Range { key: "clock_offset", min: -12.0, max: 14.0, step: 0.5, default: 0.0 },
        ],
    ),
    (
        "minimap",
        &[
            Toggle { key: "minimap", default: true },
            Range { key: "minimap_size", min: 60.0, max: 240.0, step: 10.0, default: 130.0 },
            Range { key: "minimap_zoom", min: 1.0, max: 100.0, step: 5.0, default: 60.0 },
            Toggle { key: "minimap_follow", default: true },
            Choice { key: "minimap_shape", options: &["square", "circle"], default: 0 },
            Choice { key: "minimap_border", options: &["wynn", "gilded", "paper"], default: 0 },
            Choice { key: "minimap_compass", options: &["all", "north", "none"], default: 0 },
            Range { key: "minimap_icons", min: 0.3, max: 2.0, step: 0.1, default: 0.6 },
            Toggle { key: "minimap_unmapped", default: true },
            Toggle { key: "coords", default: true },
            Toggle { key: "place_name", default: false },
            Toggle { key: "map_owners", default: false },
        ],
    ),
    (
        "map",
        &[
            Toggle { key: "map_walk", default: false },
            Key { id: MENU_KEY, default: "key.keyboard.m" },
            Key { id: WAYPOINT_KEY, default: "key.keyboard.n" },
            Key { id: GUILD_KEY, default: "key.keyboard.unknown" },
            Choice {
                key: "pointer",
                options: &["arrow", "cursor", "narrow", "round", "straight", "triangle"],
                default: 0,
            },
            Range { key: "map_icons", min: 0.5, max: 2.0, step: 0.1, default: 1.0 },
            Toggle { key: "map_labels", default: true },
            Toggle { key: "follow_quest", default: true },
            Toggle { key: "hide_signs", default: true },
            Choice { key: crate::map::QUESTS, options: &["none", "selected", "startable"], default: 1 },
            Toggle { key: "map_combat", default: true },
            Toggle { key: "map_cave", default: true },
            Toggle { key: "map_travel", default: true },
            Toggle { key: "map_service", default: true },
        ],
    ),
    (
        "looks",
        &[
            Toggle { key: "hand_attacks", default: true },
            Toggle { key: "hand_spells", default: true },
            Toggle { key: "hand_idle", default: true },
            Toggle { key: "still_swap", default: false },
            Toggle { key: "body_attacks", default: true },
            Toggle { key: "body_idle", default: true },
            Toggle { key: "spell_poses", default: true },
            Range { key: "hand_scale", min: 20.0, max: 200.0, step: 5.0, default: 100.0 },
            Range { key: "hand_x", min: -100.0, max: 100.0, step: 5.0, default: 0.0 },
            Range { key: "hand_y", min: -100.0, max: 100.0, step: 5.0, default: 0.0 },
            Range { key: "hand_z", min: -100.0, max: 100.0, step: 5.0, default: 0.0 },
            Range { key: "hand_pitch", min: -180.0, max: 180.0, step: 5.0, default: 0.0 },
            Range { key: "hand_yaw", min: -180.0, max: 180.0, step: 5.0, default: 0.0 },
            Range { key: "hand_roll", min: -180.0, max: 180.0, step: 5.0, default: 0.0 },
        ],
    ),
    (
        "scenery",
        &[
            Choice { key: "sky_time", options: &["server", "morning", "noon", "evening", "night"], default: 0 },
            Choice { key: "sky_weather", options: &["server", "clear", "rain", "storm", "region"], default: 0 },
            Toggle { key: "hide_names", default: false },
            Toggle { key: "own_name", default: false },
            Toggle { key: "node_boxes", default: false },
            Key { id: ZOOM_KEY, default: "key.keyboard.unknown" },
            Range { key: "zoom_by", min: 2.0, max: 10.0, step: 1.0, default: 4.0 },
            Range { key: "mount_camera", min: 1.0, max: 3.0, step: 0.25, default: 1.0 },
            Toggle { key: "flat_items", default: false },
            Choice { key: "hide_armour", options: &["none", "own", "others", "all"], default: 0 },
            Toggle { key: "wynn_smoke", default: true },
            Toggle { key: "woods_mist", default: true },
            Toggle { key: "roots_fog", default: true },
            Toggle { key: "islands_void", default: true },
        ],
    ),
    (
        "world",
        &[
            Toggle { key: "beacons", default: true },
            Toggle { key: "beams", default: true },
            Toggle { key: "beacon_names", default: true },
            Range { key: "beacon_scale", min: 0.5, max: 2.0, step: 0.1, default: 1.0 },
            Range { key: "beacon_reach", min: 0.0, max: 10000.0, step: 500.0, default: 5000.0 },
            Toggle { key: "reached", default: false },
            Range { key: "reached_at", min: 5.0, max: 100.0, step: 5.0, default: 20.0 },
            Toggle { key: "chests", default: true },
            Range { key: "chest_tier", min: 1.0, max: 4.0, step: 1.0, default: 3.0 },
        ],
    ),
    ("party", &[Key { id: PARTY_KEY, default: "key.keyboard.k" }]),
    (
        "commands",
        &[
            Key { id: PLACE_KEY, default: "key.keyboard.unknown" },
            Key { id: WHEEL_KEY, default: "key.keyboard.unknown" },
            Key { id: "command_1", default: "key.keyboard.unknown" },
            Key { id: "command_2", default: "key.keyboard.unknown" },
            Key { id: "command_3", default: "key.keyboard.unknown" },
            Key { id: "command_4", default: "key.keyboard.unknown" },
            Key { id: "command_5", default: "key.keyboard.unknown" },
            Key { id: "command_6", default: "key.keyboard.unknown" },
        ],
    ),
    (
        "bag",
        &[
            Key { id: LOCK_KEY, default: "key.keyboard.h" },
            Toggle { key: "lock_all", default: false },
            Key { id: FAVOURITE_KEY, default: "key.keyboard.j" },
            Toggle { key: "favourite_guard", default: true },
            Toggle { key: "sell_guard", default: false },
            Range { key: "valuable_roll", min: 50.0, max: 100.0, step: 5.0, default: 80.0 },
            Choice { key: "craft_marks", options: &crate::bag::CRAFTS, default: 0 },
            Toggle { key: "scroll_pages", default: false },
            Key { id: COPY_KEY, default: "key.keyboard.unknown" },
            Key { id: POUCH_KEY, default: "key.keyboard.unknown" },
            Key { id: INGREDIENTS_KEY, default: "key.keyboard.unknown" },
            Key { id: GUILD_BANK_KEY, default: "key.keyboard.unknown" },
            Toggle { key: "slot_text", default: true },
            Toggle { key: "uses", default: true },
            Toggle { key: "roll_marks", default: true },
            Toggle { key: "unidentified", default: true },
            Toggle { key: "durability_text", default: false },
            Toggle { key: "durability_bar", default: true },
            Toggle { key: "pouch_bar", default: true },
            Toggle { key: "mythic_streak", default: true },
            Toggle { key: "reward_streak", default: true },
            Key { id: MARKET_KEY, default: "key.keyboard.unknown" },
            Choice { key: "emeralds", options: &["pictures", "text", "off"], default: 0 },
            Toggle { key: "container_search", default: true },
            Toggle { key: "ship_screen", default: true },
            Toggle { key: "log_screen", default: true },
            Toggle { key: "market_screen", default: true },
            Toggle { key: "book_screen", default: true },
            Toggle { key: "trade_totals", default: true },
            Toggle { key: "craft_preview", default: true },
        ],
    ),
    (
        "items",
        &[
            Toggle { key: "item_rolls", default: true },
            Toggle { key: "item_overall", default: true },
            Toggle { key: "perfect_names", default: true },
            Toggle { key: "roll_rainbow", default: true },
            Choice { key: "roll_decimals", options: &["0", "1", "2"], default: 1 },
            Choice { key: "roll_colours", options: &["smooth", "steps", "old"], default: 0 },
            Choice { key: "roll_aqua", options: &["95", "96"], default: 0 },
            Toggle { key: "item_ranges", default: false },
            Toggle { key: "best_last", default: true },
            Key { id: RANGE_KEY, default: "key.keyboard.left.shift" },
            Key { id: CHANCE_KEY, default: "key.keyboard.left.control" },
            Choice { key: "stat_order", options: &["off", "wynntils", "wynncraft", "legacy"], default: 1 },
            Toggle { key: "stat_groups", default: true },
            Key { id: COMPARE_KEY, default: "key.keyboard.c" },
            Key { id: SELECT_KEY, default: "key.keyboard.v" },
            Range { key: "compare_most", min: 1.0, max: 8.0, step: 1.0, default: 4.0 },
            Toggle { key: "compare_tags", default: true },
            Toggle { key: "item_guess", default: true },
            Toggle { key: "guess_price", default: true },
            Toggle { key: "item_weights", default: false },
            Toggle { key: "market_notes", default: true },
            Toggle { key: "share_prices", default: true },
            Toggle { key: "pouch_sort", default: true },
            Toggle { key: "tooltip_fit", default: true },
            Toggle { key: "hide_technical", default: true },
        ],
    ),
    (
        "spells",
        &[
            Toggle { key: "spell_keys", default: false },
            Toggle { key: "spell_hold", default: true },
            Range { key: "click_ticks", min: 1.0, max: 6.0, step: 1.0, default: 2.0 },
            Key { id: "spell_1", default: "key.keyboard.z" },
            Key { id: "spell_2", default: "key.keyboard.x" },
            Key { id: "spell_3", default: "key.keyboard.v" },
            Key { id: "spell_4", default: "key.keyboard.r" },
        ],
    ),
];

fn find(wanted: &str) -> Option<&'static Setting> {
    GROUPS.iter().flat_map(|(_, list)| *list).find(|setting| match setting {
        Toggle { key, .. } | Choice { key, .. } | Range { key, .. } => *key == wanted,
        Key { .. } => false,
    })
}

pub fn on(host: &dyn ClientHost, key: &str) -> bool {
    host.setting_bool(key).unwrap_or(matches!(find(key), Some(Toggle { default: true, .. })))
}

pub fn number(host: &dyn ClientHost, key: &str) -> f64 {
    let Some(Range { min, max, default, .. }) = find(key) else { return 0.0 };
    host.setting_f64(key).unwrap_or(*default).clamp(*min, *max)
}

pub fn chosen(host: &dyn ClientHost, key: &str) -> usize {
    let Some(Choice { options, default, .. }) = find(key) else { return 0 };
    host.setting_choice(key).map_or(*default, |i| i as usize).min(options.len() - 1)
}

impl Setting {
    pub fn label(&self) -> String {
        match self {
            Key { id, .. } => key_label(id),
            Toggle { key, .. } | Range { key, .. } | Choice { key, .. } => setting_label(key),
        }
    }
}

pub fn setting_label(key: &str) -> String {
    format!("{}.setting.{key}", crate::MOD_ID)
}

pub fn option_label(key: &str, option: &str) -> String {
    format!("{}.setting.{key}.{option}", crate::MOD_ID)
}

pub fn key_label(id: &str) -> String {
    format!("{}.key.{id}", crate::MOD_ID)
}

pub fn register(r: &mut dyn Registrar) {
    let toggle = |key: &str, default| SettingSpec::toggle(key, setting_label(key), default);
    for setting in GROUPS.iter().flat_map(|(_, settings)| *settings) {
        let spec = match *setting {
            Toggle { key, default } => toggle(key, default),
            Choice { key, options, default } => {
                let options = options.iter().map(|option| option_label(key, option));
                SettingSpec::choice(key, setting_label(key), options, default)
            }
            Range { key, min, max, step, default } => {
                SettingSpec::range(key, setting_label(key), min, max, step, default)
            }
            Key { id, default } => {
                let context = if [LOCK_KEY, FAVOURITE_KEY, COMPARE_KEY, SELECT_KEY, RANGE_KEY, CHANCE_KEY, MARKET_KEY, SHARE_KEY, COPY_KEY].contains(&id) { KeyConflictContext::Gui } else { KeyConflictContext::InGame };
                r.register_key_mapping(
                    KeyRegistration::new(id, default)
                        .label(&key_label(id))
                        .context(context),
                );
                continue;
            }
        };
        let _ = r.register_setting(spec);
    }
    let _ = r.register_setting(toggle("test_anywhere", false));
}
