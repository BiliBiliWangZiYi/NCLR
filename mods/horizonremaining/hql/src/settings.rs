//! The settings' window: the categories on the left, those with others under them unfold; on the
//! right what the chosen one holds, a block for each option, in groups that unfold too.

use crate::hollows::SHOWN;
use crate::blasts;
use crate::coords::STAYS;
use crate::board::Change;
use crate::calendar::EVENTS;
use crate::field::Field;
use crate::hud::{Hud, Move, NOTICES};
use crate::shortcuts::{self, Edit};
use crate::mytho::Span;
use crate::paint::{self, PRESETS, Painter, Rect, overlaps};
use crate::ui::{Action, Options, Place, World};
use crate::zones;

/// The left column: a name, the section it opens, and whether it is under the one before.
const SECTIONS: [(&str, usize, bool); 64] = [
    ("hql.set.hud", HUD, false),
    ("hql.set.scoreboard", SCOREBOARD, true),
    ("hql.set.pet", PET, true),
    ("hql.set.notif", NOTIF, true),
    ("hql.set.event", DIANA, false),
    ("hql.set.diana", DIANA, true),
    ("hql.set.fiesta", SOON, true),
    ("hql.set.festival", SOON + 1, true),
    ("hql.set.carnival", SOON + 2, true),
    ("hql.set.feast", SOON + 3, true),
    ("hql.set.jerry", SOON + 4, true),
    ("hql.set.spooky", SOON + 5, true),
    ("hql.set.bingo", SOON + 6, true),
    ("hql.set.misc", POPUP, true),
    ("hql.set.slayer", SLAYER, false),
    ("hql.set.general", SLAYER, true),
    ("hql.set.revenant", SOON + 7, true),
    ("hql.set.tarantula", SOON + 8, true),
    ("hql.set.sven", SOON + 9, true),
    ("hql.set.vampire", SOON + 10, true),
    ("hql.set.voidgloom", SOON + 11, true),
    ("hql.set.inferno", SOON + 12, true),
    ("hql.set.fight", FIGHT, false),
    ("hql.set.general", FIGHT, true),
    ("hql.set.end", END, true),
    ("hql.set.crimson", CRIMSON, true),
    ("hql.set.kuudra", KUUDRA, true),
    ("hql.set.mining", FORGE, false),
    ("hql.set.forge", FORGE, true),
    ("hql.set.dwarven", MINES, true),
    ("hql.set.hollows", HOLLOWS, true),
    ("hql.set.glacite", GLACITE, true),
    ("hql.set.misc", TOOLS, true),
    ("hql.set.farming", FARM, false),
    ("hql.set.general", FARM, true),
    ("hql.set.garden", GARDEN, true),
    ("hql.set.pests", PESTS, true),
    ("hql.set.visitors", VISITORS, true),
    ("hql.set.jacob", JACOB, true),
    ("hql.set.green", GREEN, true),
    ("hql.set.compost", COMPOST, true),
    ("hql.set.foraging", GALATEA, false),
    ("hql.set.galatea", GALATEA, true),
    ("hql.set.torrhus", TORRHUS, true),
    ("hql.set.hunt", HUNT, true),
    ("hql.set.safari", SAFARI, true),
    ("hql.set.misc", WOODS, true),
    ("hql.set.fishing", FISHING, false),
    ("hql.set.general", FISHING, true),
    ("hql.set.creatures", CREATURES, true),
    ("hql.set.trophy", TROPHY, true),
    ("hql.set.enchanting", ENCHANTING, false),
    ("hql.set.rift", RIFT, false),
    ("hql.set.miscellaneous", INVENTORY, false),
    ("hql.set.inventory", INVENTORY, true),
    ("hql.set.effects", EFFECTS, true),
    ("hql.set.tooltip", TIPS, true),
    ("hql.set.money", MONEY, true),
    ("hql.set.choc", CHOC, true),
    ("hql.set.chat", CHAT, true),
    ("hql.set.short", SHORT, true),
    ("hql.set.sound", SOUND, true),
    ("hql.set.others", OTHERS, true),
    ("hql.set.theme", THEME, true),
];
pub const INVENTORY: usize = 0;
pub const HUD: usize = 1;
pub const OTHERS: usize = 2;
/// The events' popups.
pub const POPUP: usize = 3;
pub const ENCHANTING: usize = 4;
pub const FISHING: usize = 5;
pub const THEME: usize = 6;
pub const SCOREBOARD: usize = 7;
pub const CHAT: usize = 8;
pub const PET: usize = 9;
pub const DIANA: usize = 10;
pub const HOLLOWS: usize = 11;
pub const MINES: usize = 12;
pub const GLACITE: usize = 13;
/// What serves in all the mines.
pub const TOOLS: usize = 14;
pub const FORGE: usize = 15;
/// What serves in all the forests.
pub const WOODS: usize = 16;
pub const GALATEA: usize = 17;
pub const TORRHUS: usize = 18;
pub const HUNT: usize = 19;
pub const SAFARI: usize = 20;
pub const SOUND: usize = 21;
/// The look of the popups, and which show.
pub const NOTIF: usize = 22;
/// The player's own shortcuts.
pub const SHORT: usize = 23;
/// All that is written in the tooltips.
pub const TIPS: usize = 24;
/// The farming: what serves with every crop, the Garden, its pests, its visitors, Jacob's
/// contests, the Greenhouse and the Composter.
pub const FARM: usize = 25;
pub const GARDEN: usize = 26;
pub const PESTS: usize = 27;
pub const VISITORS: usize = 28;
pub const JACOB: usize = 29;
pub const GREEN: usize = 30;
pub const COMPOST: usize = 31;
/// The events but Diana's, then the slayers, from this one on.
pub const SOON: usize = 32;
/// The slayers: what serves with all, then each boss, from `SOON + 7` on.
pub const SLAYER: usize = SOON + 14;
/// The sea creatures, and the trophy fish.
pub const CREATURES: usize = SOON + 13;
pub const TROPHY: usize = SOON + 15;
/// The fights: what serves everywhere, The End, the Crimson Isle and Kuudra.
pub const FIGHT: usize = SOON + 16;
pub const END: usize = SOON + 17;
pub const CRIMSON: usize = SOON + 18;
pub const KUUDRA: usize = SOON + 19;
pub const RIFT: usize = SOON + 20;
pub const CHOC: usize = SOON + 21;
/// The Bazaar, the Auction House, and all that is worth coins.
pub const MONEY: usize = SOON + 22;
/// The visual effects that can be left out.
pub const EFFECTS: usize = SOON + 23;
pub const SECTION_COUNT: usize = SOON + 24;
/// The key of Diana's warps, among the keys.
pub const WARP: usize = 5;
/// The one that warps the party to a Mineshaft. It may be the same: they never serve in one place.
pub const SHAFT: usize = 6;
/// Those that fuse again and confirm it.
pub const FUSE: usize = 7;
pub const CONFIRM: usize = 8;
/// The one that brings the view nearer as long as it is held.
pub const ZOOM: usize = 9;
/// The one, a button of the mouse at first, that copies a message of the chat.
pub const COPY: usize = 10;
/// The one that opens Maddox's menu.
pub const MADDOX: usize = 11;
/// The one that holds the view still while farming, and the one to the nearest plot with pests.
pub const FARMLOCK: usize = 12;
pub const PEST: usize = 13;
/// The numbers the player chooses among four: the setting, its name, the values, what they are
/// called, and the one it starts at.
pub const PICKS: [(&str, &str, [f64; 4], [&str; 4], usize); 7] = [
    ("slay_soon_at", "hql.pick.soon", [80.0, 85.0, 90.0, 95.0], ["hql.pick.80", "hql.pick.85", "hql.pick.90", "hql.pick.95"], 2),
    ("slay_frenzy_at", "hql.pick.frenzy", [1.0, 3.0, 5.0, 8.0], ["hql.pick.x1", "hql.pick.x3", "hql.pick.x5", "hql.pick.x8"], 2),
    ("slay_loot_min", "hql.pick.loot", [0.0, 10_000.0, 100_000.0, 1_000_000.0], ["hql.pick.all", "hql.pick.10k", "hql.pick.100k", "hql.pick.1m"], 1),
    ("slay_melon_at", "hql.pick.melon", [30.0, 40.0, 50.0, 60.0], ["hql.pick.30", "hql.pick.40", "hql.pick.50", "hql.pick.60"], 1),
    ("guest_dear", "hql.pick.dear", [2000.0, 4000.0, 6000.0, 10_000.0], ["hql.pick.2k", "hql.pick.4k", "hql.pick.6k", "hql.pick.10k"], 1),
    ("sea_count_at", "hql.pick.sea_count", [3.0, 5.0, 10.0, 20.0], ["hql.pick.n3", "hql.pick.n5", "hql.pick.n10", "hql.pick.n20"], 2),
    ("sea_time_at", "hql.pick.sea_time", [120.0, 180.0, 240.0, 300.0], ["hql.pick.m2", "hql.pick.m3", "hql.pick.m4", "hql.pick.m5"], 3),
];
pub const SOON_AT: usize = 0;
pub const SEA_COUNT: usize = 5;
pub const SEA_TIME: usize = 6;
pub const FRENZY_AT: usize = 1;
pub const LOOT_FROM: usize = 2;
pub const MELON_AT: usize = 3;
pub const DEAR_AT: usize = 4;
/// The place of the one chosen.
pub fn picked(host: &dyn mod_api::ClientHost, n: usize) -> usize {
    host.setting_choice(PICKS[n].0).map_or(PICKS[n].4, |v| (v as usize).min(3))
}
/// Every switch and what it starts as, those of the events' popups left out.
pub const SWITCHES: [(&str, bool); 547] = [
    ("rift_souls", true),
    ("rift_soulline", true),
    ("rift_ways", true),
    ("rift_dance", true),
    ("rift_metal", true),
    ("rift_snakes", true),
    ("rift_shields", true),
    ("rift_vermin", true),
    ("rift_shy", true),
    ("rift_odonata", true),
    ("rift_volts", true),
    ("rift_larvae", true),
    ("rift_berberis", true),
    ("rift_buttons", true),
    ("rift_kloon", true),
    ("rift_gecko", true),
    ("rift_motes", true),
    ("isle_marks", true),
    ("isle_bosses", true),
    ("isle_volcano", false),
    ("isle_ashfang", false),
    ("isle_matriarch", false),
    ("isle_skitter", false),
    ("isle_vanqshare", false),
    ("dojo_help", true),
    ("dojo_points", true),
    ("kuudra_supplies", true),
    ("kuudra_piles", true),
    ("kuudra_spots", true),
    ("kuudra_chest", true),
    ("mob_bars", false),
    ("end_nodes", true),
    ("end_protector", true),
    ("end_weight", true),
    ("cool_items", true),
    ("orb_range", true),
    ("short_damage", true),
    ("zone_total", false),
    ("egg_beacons", true),
    ("choc_best", true),
    ("choc_shop", true),
    ("stray_marks", true),
    ("rabbit_marks", true),
    ("order_marks", true),
    ("kat_profit", true),
    ("craft_profit", true),
    ("minion_day", true),
    ("minion_next", true),
    ("bits_worth", true),
    ("ah_copy", true),
    ("guard_value", false),
    ("dye_hex", true),
    ("npc_players", true),
    ("old_hands", true),
    ("tia_all", true),
    ("tia_next", true),
    ("tia_help", true),
    ("trapper", true),
    ("harp_help", true),
    ("pop_rifttime", true),
    ("pop_riftlife", true),
    ("pop_ubik", true),
    ("pop_volt", true),
    ("pop_shy", true),
    ("pop_dragon", true),
    ("pop_protector", true),
    ("pop_zealot", true),
    ("pop_brood", true),
    ("pop_orb", true),
    ("pop_arrows", false),
    ("pop_miniboss", true),
    ("pop_vanquisher", false),
    ("pop_kuudra", true),
    ("pop_danger", true),
    ("pop_poison", true),
    ("pop_trapper", true),
    ("pop_stray", true),
    ("pop_tower", true),
    ("pop_choc", true),
    ("pop_order", false),
    ("pop_badsell", false),
    ("pop_lowbin", false),
    ("pop_outbid", false),
    ("notifs_rift", true),
    ("notifs_combat", true),
    ("notifs_factory", true),
    ("notifs_market", true),
    ("dig_marks", true),
    ("fish_marks", true),
    ("token_shop", true),
    ("carnival_again", false),
    ("gift_marks", true),
    ("pop_workshop", true),
    ("bingo_tips", true),
    ("jerry_marks", true),
    ("pop_hidden", true),
    ("pop_hiddenready", true),
    ("city_list", true),
    ("pop_city", true),
    ("stonk_help", true),
    ("pop_stonk", true),
    ("egg_guess", true),
    ("egg_short", true),
    ("pop_egg", true),
    ("pop_hopcall", true),
    ("pop_hopshop", true),
    ("seal_ball", true),
    ("seal_shop", true),
    ("pig_lines", true),
    ("pop_pig", true),
    ("witch_list", true),
    ("cake_marks", true),
    ("party_marks", true),
    ("ice_hide", false),
    ("sea_marks", true),
    ("sea_short", true),
    ("sea_radar", true),
    ("trophy_chat", true),
    ("trophy_missing", true),
    ("notifs_fishing", true),
    ("pop_sea_rare", true),
    ("pop_sea_other", true),
    ("pop_sea_cap", true),
    ("pop_sea_time", true),
    ("pop_trophy", true),
    ("pop_gold", true),
    ("pop_goldrod", true),
    ("pop_totem", true),
    ("pop_nobait", true),
    ("pop_bait", true),
    ("pop_hotspot", true),
    ("exp_rare", true),
    ("exp_guardian", true),
    ("pop_ticket", true),
    ("pop_reindrake", true),
    ("pop_cake", true),
    ("pop_chest", true),
    ("shoot_marks", true),
    ("shoot_timer", true),
    ("shoot_lamp", true),
    ("ice_marks", true),
    ("shoot_best", false),
    ("sea_total", false),
    ("fest_total", false),
    ("trophy_hide", false),
    ("farm_speed", true),
    ("farm_money", true),
    ("farm_milestone", true),
    ("farm_fortune", true),
    ("farm_hoe", true),
    ("farm_walk", true),
    ("farm_angle", true),
    ("farm_mooshroom", true),
    ("farm_wrong_stop", false),
    ("farm_glow", true),
    ("farm_level", true),
    ("farm_weight", false),
    ("farm_filter", true),
    ("farm_map", true),
    ("farm_plotmenu", true),
    ("farm_plotprice", true),
    ("farm_numbers", true),
    ("farm_skymart", true),
    ("farm_tooltip", true),
    ("pest_cool", true),
    ("pest_bonus", true),
    ("pest_spray", true),
    ("pest_traps", true),
    ("pest_vinyl", true),
    ("pest_phillip", true),
    ("pest_mantid", true),
    ("pest_plots", true),
    ("pest_guess", true),
    ("pest_marks", true),
    ("pest_lines", true),
    ("pest_baits", true),
    ("pest_shop", true),
    ("guest_bazaar", true),
    ("guest_offer", true),
    ("guest_rare", true),
    ("guest_short", true),
    ("jacob_medal", true),
    ("jacob_menu", true),
    ("jacob_sum", true),
    ("jacob_c_0", true),
    ("jacob_c_1", true),
    ("jacob_c_2", true),
    ("jacob_c_3", true),
    ("jacob_c_4", true),
    ("jacob_c_5", true),
    ("jacob_c_6", true),
    ("jacob_c_7", true),
    ("jacob_c_8", true),
    ("jacob_c_9", true),
    ("jacob_c_10", true),
    ("jacob_c_11", true),
    ("jacob_c_12", true),
    ("green_leaf", true),
    ("green_dna", true),
    ("green_paste", true),
    ("compost_cost", true),
    ("notifs_farming", true),
    ("pop_pest", true),
    ("pop_pestready", true),
    ("pop_spray", true),
    ("pop_trap", true),
    ("pop_phillip", true),
    ("pop_visitor", true),
    ("pop_rareguest", true),
    ("pop_crop", true),
    ("pop_compost", true),
    ("pop_spores", true),
    ("pop_speed", true),
    ("pop_wrong", true),
    ("pop_green", true),
    ("farm_presets", false),
    ("farm_slow", false),
    ("farm_keys", false),
    ("farm_start", false),
    ("farm_rare_hide", false),
    ("farm_total", false),
    ("farm_armour", false),
    ("farm_borders", false),
    ("guest_block", false),
    ("anita_shop", false),
    ("anita_cape", false),
    ("pop_row", false),
    ("slay_mark_rev", true),
    ("slay_mark_tara", true),
    ("slay_mark_sven", true),
    ("slay_mark_vamp", true),
    ("slay_mark_void", true),
    ("slay_mark_blaze", true),
    ("slay_spawn_rev", true),
    ("slay_spawn_tara", true),
    ("slay_spawn_sven", true),
    ("slay_spawn_vamp", true),
    ("slay_spawn_void", true),
    ("slay_spawn_blaze", true),
    ("slay_dps_rev", true),
    ("slay_dps_tara", true),
    ("slay_dps_sven", true),
    ("slay_dps_vamp", true),
    ("slay_dps_void", true),
    ("slay_dps_blaze", true),
    ("slay_cocoon_rev", true),
    ("slay_cocoon_tara", true),
    ("slay_cocoon_sven", true),
    ("slay_cocoon_vamp", true),
    ("slay_cocoon_void", true),
    ("slay_cocoon_blaze", true),
    ("slay_puffs_rev", true),
    ("slay_puffs_tara", true),
    ("slay_puffs_sven", true),
    ("slay_puffs_vamp", true),
    ("slay_puffs_void", true),
    ("slay_puffs_blaze", true),
    ("slay_soon_rev", false),
    ("slay_soon_tara", false),
    ("slay_soon_sven", false),
    ("slay_soon_vamp", false),
    ("slay_soon_void", false),
    ("slay_soon_blaze", false),
    ("slay_health_rev", false),
    ("slay_health_tara", false),
    ("slay_health_sven", false),
    ("slay_health_vamp", false),
    ("slay_health_void", false),
    ("slay_health_blaze", false),
    ("slay_fade_rev", false),
    ("slay_fade_tara", false),
    ("slay_fade_sven", false),
    ("slay_fade_vamp", false),
    ("slay_fade_void", false),
    ("slay_fade_blaze", false),
    ("slay_damage_rev", false),
    ("slay_damage_tara", false),
    ("slay_damage_sven", false),
    ("slay_damage_vamp", false),
    ("slay_damage_void", false),
    ("slay_damage_blaze", false),
    ("slay_mini_rev", true),
    ("slay_mini_tara", true),
    ("slay_mini_sven", true),
    ("slay_mini_void", true),
    ("slay_mini_blaze", true),
    ("slay_minipop_rev", true),
    ("slay_minipop_tara", true),
    ("slay_minipop_sven", true),
    ("slay_minipop_void", true),
    ("slay_minipop_blaze", true),
    ("slay_names_rev", true),
    ("slay_names_tara", true),
    ("slay_names_sven", true),
    ("slay_names_void", true),
    ("slay_names_blaze", true),
    ("slay_miniline_rev", false),
    ("slay_miniline_tara", false),
    ("slay_miniline_sven", false),
    ("slay_miniline_void", false),
    ("slay_miniline_blaze", false),
    ("slay_minichat_rev", false),
    ("slay_minichat_tara", false),
    ("slay_minichat_sven", false),
    ("slay_minichat_void", false),
    ("slay_minichat_blaze", false),
    ("slay_line_tara", false),
    ("slay_line_void", false),
    ("slay_mute_tara", false),
    ("slay_total", false),
    ("slay_shield", true),
    ("slay_eggs", true),
    ("slay_soul", true),
    ("slay_pups", true),
    ("slay_mute_sven", true),
    ("slay_beacon", true),
    ("slay_heads", true),
    ("slay_laser", true),
    ("slay_phase_void", true),
    ("slay_attune", true),
    ("slay_pillar", true),
    ("slay_phase_blaze", true),
    ("slay_fireballs", true),
    ("slay_strikes", true),
    ("slay_mute_blaze", true),
    ("slay_mania", true),
    ("slay_ichor", true),
    ("slay_spring", true),
    ("slay_effigies", true),
    ("slay_kills", true),
    ("slay_times", true),
    ("slay_block", false),
    ("slay_call", true),
    ("slay_rewards", true),
    ("slay_loot", true),
    ("slay_meterchat", true),
    ("slay_shuriken", true),
    ("slay_spawn", true),
    ("slay_soon", true),
    ("slay_minipop", true),
    ("slay_cocoon", true),
    ("slay_wrong", true),
    ("slay_drop", true),
    ("slay_goal", true),
    ("slay_boom", true),
    ("slay_bear", true),
    ("slay_frenzy", true),
    ("slay_glyph", true),
    ("slay_firepit", true),
    ("slay_steak", true),
    ("slay_claws", true),
    ("slay_melon", true),
    ("notifs_slayer", true),
    ("market_search", true),
    ("bag_missing", true),
    ("museum_missing", true),
    ("museum_tip", true),
    ("bag_tip", true),
    ("chat_copy", true),
    ("notifs_events", true),
    ("notifs_mining", true),
    ("notifs_foraging", true),
    ("notifs_hunt", true),
    ("pop_shaft", true),
    ("pop_goblin", false),
    ("pop_comb", true),
    ("pop_sparkling", true),
    ("pop_goal", true),
    ("gift_short", true),
    ("gift_hide", false),
    ("sweep_logs", true),
    ("sweep_throw", true),
    ("sweep_chat", true),
    ("tree_axe", true),
    ("tree_compact", false),
    ("tree_title", true),
    ("tree_blocks", true),
    ("wood_total", false),
    ("hotf_help", true),
    ("hotf_tip", true),
    ("beacon_solver", true),
    ("beacon_alert", true),
    ("beacon_ray", true),
    ("temple_forest", true),
    ("temple_desert", true),
    ("gal_lumies", true),
    ("gal_lilacs", true),
    ("gal_veilshrooms", true),
    ("gal_hives", true),
    ("hive_remind", true),
    ("comb_timer", true),
    ("starlyn_shop", true),
    ("contest_chat", true),
    ("unlock_guide", true),
    ("water_fog", true),
    ("fx_weather", false),
    ("fx_fire", false),
    ("fx_underwater", false),
    ("fx_portal", false),
    ("fx_vignette", false),
    ("fx_pumpkin", false),
    ("fx_rain", false),
    ("fx_drips", false),
    ("fx_water_bits", false),
    ("fx_lava", false),
    ("fx_flames", false),
    ("fx_smoke", false),
    ("fx_potions", false),
    ("fx_hits", false),
    ("fx_blocks", false),
    ("fx_ambient", false),
    ("lasso_alert", true),
    ("mob_marks", true),
    ("shulker_route", false),
    ("fusion_keys", false),
    ("shards_ready", true),
    ("misclick", false),
    ("safari_names", true),
    ("hideyho", true),
    ("sparkling", true),
    ("safari_mobs", true),
    ("safari_party", false),
    ("safari_cold", true),
    ("safari_coins", true),
    ("shaft_warp", false),
    ("see_temple", true),
    ("see_divan", true),
    ("see_queen", true),
    ("see_city", true),
    ("see_khazad", true),
    ("see_grotto", true),
    ("see_dragon", true),
    ("see_corleone", true),
    ("see_king", true),
    ("see_odawa", true),
    ("see_guardian", true),
    ("see_xalx", true),
    ("golem_levers", true),
    ("golem_rocks", true),
    ("golem_cats", true),
    ("deep_guide", true),
    ("ch_waypoints", true),
    ("ch_share", false),
    ("ch_online", false),
    ("share_temple", true),
    ("share_divan", true),
    ("share_queen", true),
    ("share_city", true),
    ("share_khazad", true),
    ("share_grotto", true),
    ("share_dragon", true),
    ("share_corleone", true),
    ("share_king", true),
    ("share_odawa", true),
    ("share_guardian", true),
    ("share_xalx", true),
    ("ch_chests", true),
    ("ch_compass", true),
    ("ch_detector", true),
    ("ch_walls", false),
    ("ch_nucleus", false),
    ("ch_barriers", true),
    ("ch_goblin", false),
    ("ch_filter", true),
    ("ch_heat", true),
    ("comm_waypoints", false),
    ("comm_targets", false),
    ("comm_done", true),
    ("fetchur", true),
    ("puzzler", true),
    ("monolith_marks", false),
    ("corpse_marks", true),
    ("corpse_share", false),
    ("corpse_profit", true),
    ("fossil_solver", true),
    ("cold_screen", true),
    ("cold_alert", true),
    ("shaft_marks", true),
    ("tunnel_paths", false),
    ("hotm_help", true),
    ("hotm_tip", true),
    ("precision", true),
    ("break_anim", true),
    ("routes", false),
    ("mine_total", false),
    ("chat_coords", true),
    ("chest_value", true),
    ("fairy_souls", false),
    ("fairy_track", false),
    ("boss_inq", true),
    ("boss_king", true),
    ("boss_manti", true),
    ("boss_sphinx", true),
    ("diana_boss", true),
    ("diana_share", false),
    ("diana_warp", false),
    ("warp_castle", true),
    ("warp_wizard", true),
    ("warp_da", true),
    ("warp_stonks", false),
    ("warp_taylor", false),
    ("warp_museum", false),
    ("warp_crypt", false),
    ("party_warp", false),
    ("party_transfer", false),
    ("party_allinvite", false),
    ("party_invite", false),
    ("party_kuudra", false),
    ("diana_burrows", true),
    ("diana_line", true),
    ("diana_guess", true),
    ("diana_names", true),
    ("diana_answers", false),
    ("bind_lines", true),
    ("sack_panel", true),
    ("pet_name", true),
    ("pet_level", true),
    ("pet_xp", false),
    ("pet_item", false),
    ("chat_stack", true),
    ("chat_keep", true),
    ("etherwarp", true),
    ("essence_shop", true),
    ("shard_prices", true),
    ("board_back", true),
    ("board_24h", false),
    ("board_short", false),
    ("board_perks", true),
    ("chat_tabs", true),
    ("chat_prefix", true),
    ("enchant_colors", true),
    ("enchant_missing", true),
    ("enabled", true),
    ("storage", true),
    ("item_prices", true),
    ("rarity_colors", true),
    ("equipment", true),
    ("next_event", true),
    ("buttons_everywhere", false),
    ("trade_value", true),
    ("minion_xp", true),
    ("pop_mines", true),
    ("exp_help", true),
    ("exp_guard", false),
    ("exp_prize", true),
    ("fishing", true),
    ("fishing_sound", true),
];

/// The place after the presets: a colour of the player's own.
pub const CUSTOM: usize = PRESETS.len();
/// How many hues and strengths there are to choose from.
const HUES: usize = 36;
const STRENGTHS: usize = 9;
fn mixed(hue: usize, strength: usize) -> u32 {
    paint::from_hsl([hue as f32 / HUES as f32, strength as f32 / (STRENGTHS - 1) as f32, 0.55])
}

enum Row {
    Switch(&'static str),
    Place,
    /// One of the keys.
    Key(usize, &'static str),
    /// One of the blocks over the world.
    Panel(usize),
    Open(&'static str, Action),
    /// The same, larger.
    Big(&'static str, Action),
    /// Where a group ends, and what follows is in none.
    End,
    Title(&'static str),
    Presets,
    Mixer,
    /// The lines the scoreboard leaves out, to be added: a list that unfolds.
    Missing,
    /// The lines of the scoreboard, in their order.
    Lines,
    /// Which of Diana's counts show.
    Spans,
    /// How long the marks of the chat stay.
    Stays,
    /// Which explosions are left out.
    Blasts,
    /// Switches in a list to tick, that unfolds, under its name.
    Ticks(&'static str, Vec<&'static str>),
    /// How the popups look: a list to choose from that unfolds, and an example under it.
    Style,
    /// The sounds heard, each with its switch.
    Heard,
    /// The player's own shortcuts, to be written there.
    Shortcuts,
    /// A popup, with its switch and how long it stays.
    Notice(usize),
    /// One of PICKS.
    Pick(usize),
}
/// What there is for one slayer: its boss, its minibosses, what is its own, and what shows or not.
fn slayer(boss: [&'static str; 6], minis: &[&'static str], own: Vec<Row>, view: &[&'static str]) -> Vec<Row> {
    let mut all = vec![Row::Title("hql.slay.g.boss")];
    all.extend(boss.map(Row::Switch));
    if !own.is_empty() {
        all.push(Row::Title("hql.slay.g.own"));
        all.extend(own);
    }
    if !minis.is_empty() {
        all.push(Row::Title("hql.slay.g.mini"));
        all.extend(minis.iter().map(|k| Row::Switch(k)));
    }
    all.push(Row::Title("hql.slay.g.view"));
    all.extend(view.iter().map(|k| Row::Switch(k)));
    all
}
const FIESTA: usize = SOON;
const FESTIVAL: usize = SOON + 1;
const CARNIVAL: usize = SOON + 2;
const FEAST: usize = SOON + 3;
const JERRY: usize = SOON + 4;
const SPOOKY: usize = SOON + 5;
const BINGO: usize = SOON + 6;
const REVENANT: usize = SOON + 7;
const TARANTULA: usize = SOON + 8;
const SVEN: usize = SOON + 9;
const VAMPIRE: usize = SOON + 10;
const VOIDGLOOM: usize = SOON + 11;
const INFERNO: usize = SOON + 12;
fn rows(section: usize) -> Vec<Row> {
    let slay = |n: usize| Row::Panel(crate::hud::SLAY_AT + n);
    let farm = |n: usize| Row::Panel(crate::hud::FARM_AT + n);
    let sea = |n: usize| Row::Panel(crate::hud::SEA_AT + n);
    let fest = |n: usize| Row::Panel(crate::hud::FEST_AT + n);
    let switches = |keys: &[&'static str]| keys.iter().map(|k| Row::Switch(k)).collect::<Vec<_>>();
    let zone = |n: usize| Row::Panel(crate::hud::ZONE_AT + n);
    // A block of text of the mines.
    let mine = |n: usize| Row::Panel(crate::hud::MINES_AT + n);
    let wood = |n: usize| Row::Panel(crate::hud::WOODS_AT + n);
    let plants = |isle: &'static str| crate::isles::PLANTS.into_iter().filter(move |p| p.3 == isle).map(|p| Row::Switch(p.0));
    match section {
        INVENTORY => {
            let mut all = vec![Row::Big("hql.buttons", Action::Buttons), Row::Place];
            all.extend(switches(&["storage", "market_search", "bag_missing", "museum_missing", "chest_value", "rarity_colors", "equipment", "next_event", "bind_lines", "buttons_everywhere"]));
            all
        }
        HUD => {
            let mut all = vec![Row::Big("hql.set.edit", Action::Layout), Row::Title("hql.hud.perf")];
            all.extend((0..3).map(Row::Panel));
            all.push(Row::Title("hql.hud.bars"));
            all.extend((6..12).map(Row::Panel));
            all.extend([Row::End, Row::Panel(3), Row::Panel(12), Row::Panel(crate::hud::INVENTORY)]);
            all
        }
        OTHERS => {
            let mut all = vec![Row::Title("hql.keys")];
            all.extend(KEY_NAMES.into_iter().enumerate().map(|(n, name)| Row::Key(n, name)));
            all.push(Row::Key(ZOOM, "key.hql.zoom"));
            all.push(Row::Title("hql.set.more"));
            all.extend(switches(&["etherwarp", "essence_shop", "sack_panel", "shard_prices", "trade_value"]));
            all.push(Row::Panel(SOULFLOW));
            all.push(Row::Title("hql.souls"));
            all.extend(switches(&["fairy_souls", "fairy_track"]));
            all.extend([Row::Title("hql.zone.g.npc"), Row::Switch("npc_players"), zone(zones::RELAY), Row::Title("hql.zone.g.quests")]);
            all.extend(switches(&["tia_next", "tia_all", "tia_help", "trapper", "pop_trapper", "harp_help"]));
            all.extend([Row::Title("hql.coords"), Row::Stays]);
            all.push(Row::Title("hql.party"));
            all.extend(switches(&["party_warp", "party_transfer", "party_allinvite", "party_invite", "party_kuudra"]));
            all
        }
        TIPS => switches(&["item_prices", "museum_tip", "bag_tip", "enchant_colors", "enchant_missing", "hotm_tip", "hotf_tip", "minion_xp"]),
        POPUP => {
            let mut all: Vec<_> = EVENTS.iter().map(|e| Row::Switch(e.key)).chain([Row::Switch("pop_mines"), fest(1)]).collect();
            all.extend([Row::Title("hql.year.g.jerry"), fest(11)]);
            all.extend(switches(&["jerry_marks", "pop_hidden", "pop_hiddenready"]));
            all.extend([Row::Title("hql.year.g.city"), fest(12)]);
            all.extend(switches(&["city_list", "pop_city"]));
            all.extend([Row::Title("hql.year.g.stonks"), fest(13)]);
            all.extend(switches(&["stonk_help", "pop_stonk"]));
            all.extend([Row::Title("hql.year.g.eggs"), fest(14)]);
            all.extend(switches(&["egg_beacons", "egg_guess", "egg_short", "pop_egg", "pop_hopcall", "pop_hopshop"]));
            all.extend([Row::Title("hql.year.g.zodiac"), fest(15), Row::Open("hql.mine.restart", Action::Fest)]);
            all.extend(switches(&["seal_ball", "seal_shop", "pig_lines", "pop_pig", "witch_list"]));
            all.push(Row::Title("hql.year.g.century"));
            all.extend(switches(&["cake_marks", "party_marks"]));
            all.push(Row::Open("hql.set.move", Action::Layout));
            all
        }
        ENCHANTING => {
            let mut all = vec![Row::Title("hql.fest.g.table")];
            all.extend(switches(&["exp_help", "exp_guard", "exp_prize", "exp_rare", "exp_guardian"]));
            all.extend([Row::Title("hql.mine.trackers"), fest(0), Row::Switch("fest_total"), Row::Open("hql.mine.restart", Action::Fest), Row::Open("hql.set.move", Action::Layout)]);
            all
        }
        FISHING => {
            let mut all = vec![Row::Title("hql.sea.g.line")];
            all.extend(switches(&["fishing", "fishing_sound"]));
            all.extend([sea(0), Row::Title("hql.sea.g.bait"), Row::Panel(crate::hud::BAIT)]);
            all.extend(switches(&["pop_nobait", "pop_bait"]));
            all.push(Row::Title("hql.sea.g.spots"));
            all.extend(switches(&["sea_radar", "pop_hotspot"]));
            all.extend([sea(6), Row::Switch("pop_totem"), Row::Title("hql.mine.trackers"), sea(3), Row::Switch("sea_total"), Row::Open("hql.mine.restart", Action::Sea), Row::Open("hql.set.move", Action::Layout)]);
            all
        }
        CREATURES => {
            let mut all = vec![Row::Title("hql.sea.g.near"), sea(1), Row::Switch("pop_sea_cap"), Row::Pick(SEA_COUNT), Row::Switch("pop_sea_time"), Row::Pick(SEA_TIME), Row::Title("hql.sea.g.rare")];
            all.extend(switches(&["pop_sea_rare", "pop_sea_other", "sea_marks"]));
            all.extend([Row::Title("hql.sea.g.chat"), Row::Switch("sea_short"), Row::Title("hql.mine.trackers"), sea(2), Row::Open("hql.mine.restart", Action::Sea), Row::Open("hql.set.move", Action::Layout)]);
            all
        }
        TROPHY => {
            let mut all = vec![Row::Title("hql.sea.g.trophy"), sea(4)];
            all.extend(switches(&["trophy_missing", "trophy_chat", "trophy_hide", "pop_trophy"]));
            all.extend([Row::Title("hql.sea.g.golden"), sea(5)]);
            all.extend(switches(&["pop_gold", "pop_goldrod"]));
            all
        }
        FIESTA => vec![fest(2), Row::Open("hql.mine.restart", Action::Fest), Row::Open("hql.set.move", Action::Layout)],
        FESTIVAL => vec![sea(7), sea(8), Row::Switch("sea_total"), Row::Open("hql.mine.restart", Action::Sea), Row::Open("hql.set.move", Action::Layout)],
        CARNIVAL => {
            let mut all = switches(&["pop_ticket", "carnival_again", "token_shop"]);
            all.extend([fest(9), Row::Title("hql.carn.g.dig"), fest(8), Row::Switch("dig_marks"), Row::Title("hql.carn.g.fish"), Row::Switch("fish_marks"), Row::Title("hql.fest.g.shoot")]);
            all.extend(switches(&["shoot_marks", "shoot_best", "shoot_timer", "shoot_lamp"]));
            all.push(Row::Open("hql.set.move", Action::Layout));
            all
        }
        FEAST => vec![fest(6), Row::Open("hql.set.move", Action::Layout)],
        JERRY => {
            let mut all = vec![fest(10), Row::Switch("pop_workshop"), Row::Title("hql.fest.g.ice"), Row::Switch("ice_marks"), Row::Switch("ice_hide"), fest(3), Row::Open("hql.mine.restart", Action::Fest), Row::Title("hql.fest.g.gifts"), Row::Switch("gift_marks"), fest(4), fest(5)];
            all.extend(switches(&["pop_reindrake", "pop_cake"]));
            all.push(Row::Open("hql.set.move", Action::Layout));
            all
        }
        SPOOKY => switches(&["pop_chest"]),
        BINGO => vec![fest(7), Row::Switch("bingo_tips"), Row::Open("hql.set.move", Action::Layout)],
        PET => {
            let mut all = vec![Row::Panel(crate::hud::PET), Row::Open("hql.set.move", Action::Layout)];
            all.extend(switches(&["pet_name", "pet_level", "pet_xp", "pet_item"]));
            all
        }
        SCOREBOARD => {
            let mut all = vec![Row::Panel(crate::hud::BOARD), Row::Open("hql.set.move", Action::Layout)];
            all.extend(switches(&["board_back", "board_24h", "board_short", "board_perks"]));
            all.extend([Row::Title("hql.board.order"), Row::Missing, Row::Lines, Row::Open("hql.board.add", Action::Board(Change::Gap)), Row::Open("hql.board.reset", Action::Board(Change::Reset))]);
            all
        }
        DIANA => {
            let mut all = vec![Row::Title("hql.diana.burrows")];
            all.extend(switches(&["diana_burrows", "diana_line", "diana_guess", "diana_names"]));
            all.extend([Row::Title("hql.diana.warps"), Row::Switch("diana_warp"), Row::Key(WARP, "hql.diana.warp_key")]);
            all.push(Row::Ticks("hql.diana.where", crate::diana::WARPS[1..].iter().map(|w| w.key).collect()));
            all.push(Row::Title("hql.diana.bosses"));
            all.push(Row::Switch("diana_boss"));
            all.extend(crate::boss::SWITCHES.map(|s| Row::Switch(s.1)));
            all.push(Row::Switch("diana_share"));
            all.push(Row::Title("hql.diana.trackers"));
            all.extend(crate::hud::DIANA.map(Row::Panel));
            all.extend([Row::Spans, Row::Open("hql.diana.restart", Action::Restart), Row::Open("hql.set.move", Action::Layout)]);
            all.extend(switches(&["diana_answers"]));
            all
        }
        HOLLOWS => {
            let mut all = vec![Row::Title("hql.ch.map"), Row::Panel(crate::hud::MAP), mine(0)];
            all.extend([Row::Ticks("hql.ch.structures", SHOWN.into()), Row::Switch("ch_waypoints")]);
            all.extend(switches(&["ch_walls", "ch_nucleus", "ch_barriers"]));
            all.push(Row::Title("hql.ch.share"));
            all.extend(switches(&["ch_share", "ch_online"]));
            all.extend(crate::hollows::PLACES.iter().map(|p| Row::Switch(p.share)));
            all.push(Row::Title("hql.ch.solvers"));
            all.extend(switches(&["ch_compass", "ch_detector", "ch_chests", "ch_goblin"]));
            all.push(Row::Title("hql.ch.chat"));
            all.extend(switches(&["ch_filter", "ch_heat"]));
            all.push(Row::Title("hql.mine.trackers"));
            all.extend([mine(1), mine(2), Row::Switch("mine_total"), Row::Open("hql.mine.restart", Action::Dig), Row::Open("hql.set.move", Action::Layout)]);
            all
        }
        MINES => {
            let mut all = vec![Row::Title("hql.commissions"), mine(3)];
            all.extend(switches(&["comm_done", "comm_waypoints", "comm_targets"]));
            all.push(Row::Title("hql.dm.solvers"));
            all.extend(switches(&["fetchur", "puzzler"]));
            all.push(Row::Title("hql.dm.more"));
            all.extend([mine(14), mine(12), Row::Switch("monolith_marks"), mine(13)]);
            all
        }
        FORGE => switches(&["golem_levers", "golem_rocks", "golem_cats"]).into_iter().collect(),
        GLACITE => {
            let mut all = vec![Row::Title("hql.gl.shaft"), mine(4), Row::Key(SHAFT, "hql.shaft.warp_key")];
            all.extend(switches(&["shaft_warp", "shaft_marks", "corpse_marks", "corpse_share", "corpse_profit"]));
            all.push(mine(6));
            all.push(Row::Title("hql.gl.fossils"));
            all.extend([Row::Switch("fossil_solver"), mine(5)]);
            all.push(Row::Title("hql.gl.cold"));
            all.push(mine(7));
            all.extend(switches(&["cold_screen", "cold_alert"]));
            all.push(Row::Title("hql.gl.paths"));
            all.push(Row::Switch("tunnel_paths"));
            all
        }
        TOOLS => {
            let mut all = vec![Row::Switch("deep_guide"), mine(9), mine(10), mine(11), mine(8)];
            all.extend(switches(&["hotm_help", "precision", "break_anim", "routes"]));
            all
        }
        WOODS => {
            let mut all = vec![Row::Title("hql.wood.tree"), wood(0)];
            all.extend(switches(&["tree_axe", "tree_compact", "tree_title", "tree_blocks"]));
            all.push(Row::Title("hql.wood.sweep"));
            all.extend(switches(&["sweep_logs", "sweep_throw", "sweep_chat"]));
            all.push(wood(1));
            all.push(Row::Title("hql.wood.gifts"));
            all.extend(switches(&["gift_short", "gift_hide"]));
            all.push(Row::Title("hql.mine.trackers"));
            all.extend([wood(2), Row::Switch("wood_total"), Row::Open("hql.mine.restart", Action::Chop), Row::Open("hql.set.move", Action::Layout)]);
            all.push(Row::Title("hql.set.hotf"));
            all.extend(switches(&["hotf_help"]));
            all.push(wood(3));
            all.push(Row::Title("hql.isle.more"));
            all.extend(switches(&["starlyn_shop", "contest_chat", "unlock_guide"]));
            all
        }
        EFFECTS => {
            let mut all = vec![Row::Blasts, Row::Title("hql.fx.screen")];
            all.extend(switches(&crate::effects::SCREEN));
            all.push(Row::Ticks("hql.fx.particles", crate::effects::FAMILIES.map(|family| family.0).into()));
            all
        }
        GALATEA => {
            let mut all = vec![Row::Title("hql.isle.beacon")];
            all.extend(switches(&["beacon_solver", "beacon_alert", "beacon_ray"]));
            all.push(Row::Title("hql.isle.plants"));
            all.extend(plants(crate::isles::GALATEA));
            all.push(Row::Title("hql.isle.more"));
            all.extend(switches(&["temple_forest", "water_fog"]));
            all
        }
        TORRHUS => {
            let mut all = vec![Row::Title("hql.isle.honey")];
            all.extend(switches(&["hive_remind", "comb_timer"]));
            all.push(wood(4));
            all.push(Row::Title("hql.isle.plants"));
            all.extend(plants(crate::isles::TORRHUS));
            all.push(Row::Title("hql.isle.more"));
            all.extend(switches(&["temple_desert"]));
            all
        }        HUNT => {
            let mut all = vec![Row::Title("hql.hunt.mobs")];
            all.extend(switches(&["mob_marks", "lasso_alert", "shulker_route", "misclick"]));
            all.push(Row::Title("hql.hunt.shards"));
            all.extend([Row::Switch("shards_ready"), wood(5), wood(6)]);
            all.push(Row::Title("hql.hunt.fusion"));
            all.extend([wood(7), Row::Switch("fusion_keys"), Row::Key(FUSE, "hql.fuse.again"), Row::Key(CONFIRM, "hql.fuse.confirm"), Row::Open("hql.mine.restart", Action::Chop), Row::Open("hql.set.move", Action::Layout)]);
            all
        }
        SAFARI => {
            let mut all = vec![wood(8)];
            all.extend(switches(&["safari_names", "sparkling", "safari_mobs", "hideyho", "safari_party", "safari_cold", "safari_coins"]));
            all
        }
        NOTIF => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Style, Row::Panel(crate::hud::ALERT)];
            for (n, (_, group)) in NOTICES.iter().enumerate() {
                if n == 0 || NOTICES[n - 1].1 != *group {
                    all.push(Row::Title(group));
                }
                all.push(Row::Notice(n));
            }
            all
        }
        FIGHT => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Title("hql.zone.g.show")];
            all.extend(switches(&["short_damage", "cool_items", "orb_range", "mob_bars", "old_hands"]));
            all.extend([zones::ORBS, zones::ARROWS, zones::BEASTS, zones::DEN].map(zone));
            all.extend([Row::Title("hql.zone.g.track"), zone(zones::HUNTED), zone(zones::GHOSTS), Row::Switch("zone_total"), Row::Open("hql.mine.restart", Action::Zone)]);
            all.push(Row::Title("hql.zone.g.alert"));
            all.extend(switches(&["pop_orb", "pop_arrows", "pop_brood"]));
            all
        }
        END => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Title("hql.zone.g.help")];
            all.extend(switches(&["end_nodes", "end_protector", "end_weight"]));
            all.extend([Row::Title("hql.zone.g.track"), zone(zones::DRAGON), zone(zones::EYES_AT), zone(zones::NODES), Row::Switch("zone_total"), Row::Open("hql.mine.restart", Action::Zone)]);
            all.push(Row::Title("hql.zone.g.alert"));
            all.extend(switches(&["pop_dragon", "pop_protector", "pop_zealot"]));
            all
        }
        CRIMSON => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Title("hql.zone.g.show")];
            all.extend([zones::QUESTS, zones::BOSSES, zones::DOJO, zones::TASK].map(zone));
            all.push(Row::Title("hql.zone.g.help"));
            all.extend(switches(&["isle_marks", "isle_bosses", "dojo_help", "dojo_points", "isle_ashfang", "isle_matriarch", "isle_skitter"]));
            all.push(Row::Title("hql.zone.g.alert"));
            all.extend(switches(&["pop_miniboss", "isle_volcano", "pop_vanquisher", "isle_vanqshare"]));
            all
        }
        KUUDRA => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Title("hql.zone.g.show"), zone(zones::KUUDRA), Row::Title("hql.zone.g.help")];
            all.extend(switches(&["kuudra_supplies", "kuudra_piles", "kuudra_spots", "kuudra_chest"]));
            all.push(Row::Title("hql.zone.g.alert"));
            all.extend(switches(&["pop_kuudra", "pop_danger", "pop_poison"]));
            all
        }
        RIFT => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Title("hql.zone.g.show")];
            all.extend([zones::RIFT, zones::TASK, zones::VERMIN].map(zone));
            all.push(Row::Switch("rift_motes"));
            all.push(Row::Title("hql.zone.g.help"));
            all.extend(switches(&["rift_souls", "rift_soulline", "rift_ways", "rift_dance", "rift_metal", "rift_snakes", "rift_shields", "rift_vermin", "rift_shy", "rift_odonata", "rift_volts", "rift_larvae", "rift_berberis", "rift_buttons", "rift_kloon", "rift_gecko"]));
            all.push(Row::Title("hql.zone.g.alert"));
            all.extend(switches(&["pop_rifttime", "pop_riftlife", "pop_ubik", "pop_volt", "pop_shy"]));
            all
        }
        CHOC => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Title("hql.zone.g.show"), zone(zones::CHOCO), zone(zones::STRAYS), Row::Title("hql.zone.g.help")];
            all.extend(switches(&["choc_best", "stray_marks", "choc_shop", "rabbit_marks"]));
            all.push(Row::Title("hql.zone.g.alert"));
            all.extend(switches(&["pop_stray", "pop_tower", "pop_choc"]));
            all
        }
        MONEY => {
            let mut all = vec![Row::Open("hql.set.move", Action::Layout), Row::Title("hql.zone.g.show")];
            all.extend([zones::ORDERS, zones::LIMIT, zones::PURSE].map(zone));
            all.push(Row::Title("hql.zone.g.help"));
            all.extend(switches(&["order_marks", "ah_copy", "craft_profit", "kat_profit", "bits_worth"]));
            all.push(Row::Title("hql.zone.g.minions"));
            all.extend(switches(&["minion_day", "minion_next"]));
            all.push(Row::Title("hql.zone.g.items"));
            all.extend(switches(&["guard_value", "dye_hex"]));
            all.push(Row::Title("hql.zone.g.alert"));
            all.extend(switches(&["pop_order", "pop_badsell", "pop_lowbin", "pop_outbid"]));
            all
        }
        SLAYER => {
            let mut all = vec![Row::Key(MADDOX, "key.hql.maddox"), Row::Open("hql.set.move", Action::Layout), Row::Title("hql.slay.g.quest"), slay(0)];
            all.extend(switches(&["slay_kills", "slay_times", "slay_block", "slay_call", "slay_rewards"]));
            all.extend([Row::Pick(SOON_AT), Row::Title("hql.slay.g.fight"), slay(1), Row::Switch("slay_shuriken")]);
            all.extend([Row::Title("hql.slay.g.loot"), slay(2), Row::Switch("slay_total"), Row::Open("hql.mine.restart", Action::Slay), slay(3), Row::Switch("slay_meterchat"), slay(4), Row::Switch("slay_loot"), Row::Pick(LOOT_FROM)]);
            all
        }
        REVENANT => slayer(["slay_mark_rev", "slay_spawn_rev", "slay_soon_rev", "slay_health_rev", "slay_dps_rev", "slay_cocoon_rev"], &["slay_mini_rev", "slay_minipop_rev", "slay_miniline_rev", "slay_minichat_rev"], Vec::new(), &["slay_puffs_rev", "slay_names_rev", "slay_fade_rev", "slay_damage_rev"]),
        TARANTULA => slayer(["slay_mark_tara", "slay_spawn_tara", "slay_soon_tara", "slay_health_tara", "slay_dps_tara", "slay_cocoon_tara"], &["slay_mini_tara", "slay_minipop_tara", "slay_miniline_tara", "slay_minichat_tara"], switches(&["slay_line_tara", "slay_shield", "slay_eggs"]), &["slay_puffs_tara", "slay_names_tara", "slay_fade_tara", "slay_damage_tara", "slay_mute_tara"]),
        SVEN => {
            let mut own = switches(&["slay_soul"]);
            own.push(Row::Pick(FRENZY_AT));
            slayer(["slay_mark_sven", "slay_spawn_sven", "slay_soon_sven", "slay_health_sven", "slay_dps_sven", "slay_cocoon_sven"], &["slay_mini_sven", "slay_minipop_sven", "slay_miniline_sven", "slay_minichat_sven"], own, &["slay_puffs_sven", "slay_names_sven", "slay_pups", "slay_fade_sven", "slay_damage_sven", "slay_mute_sven"])
        }
        VAMPIRE => {
            let mut own = switches(&["slay_mania", "slay_ichor", "slay_spring", "slay_effigies"]);
            own.push(Row::Pick(MELON_AT));
            slayer(["slay_mark_vamp", "slay_spawn_vamp", "slay_soon_vamp", "slay_health_vamp", "slay_dps_vamp", "slay_cocoon_vamp"], &[], own, &["slay_puffs_vamp", "slay_fade_vamp", "slay_damage_vamp"])
        }
        VOIDGLOOM => slayer(["slay_mark_void", "slay_spawn_void", "slay_soon_void", "slay_health_void", "slay_dps_void", "slay_cocoon_void"], &["slay_mini_void", "slay_minipop_void", "slay_miniline_void", "slay_minichat_void"], switches(&["slay_line_void", "slay_beacon", "slay_heads", "slay_laser", "slay_phase_void"]), &["slay_puffs_void", "slay_names_void", "slay_fade_void", "slay_damage_void"]),
        INFERNO => {
            let mut own = vec![Row::Switch("slay_attune"), slay(5)];
            own.extend(switches(&["slay_pillar", "slay_phase_blaze"]));
            slayer(["slay_mark_blaze", "slay_spawn_blaze", "slay_soon_blaze", "slay_health_blaze", "slay_dps_blaze", "slay_cocoon_blaze"], &["slay_mini_blaze", "slay_minipop_blaze", "slay_miniline_blaze", "slay_minichat_blaze"], own, &["slay_puffs_blaze", "slay_fireballs", "slay_strikes", "slay_names_blaze", "slay_fade_blaze", "slay_damage_blaze", "slay_mute_blaze"])
        }
        FARM => {
            let mut all = vec![Row::Title("hql.farm.g.hud"), farm(0)];
            all.extend(switches(&["farm_speed", "farm_money", "farm_milestone"]));
            all.extend([farm(1), farm(2)]);
            all.extend(switches(&["farm_fortune", "farm_hoe", "farm_walk", "farm_angle", "farm_mooshroom"]));
            all.extend([Row::Title("hql.farm.g.comfort"), Row::Key(FARMLOCK, "key.hql.farmlock")]);
            all.extend(switches(&["farm_wrong_stop", "farm_glow", "farm_slow", "farm_keys", "farm_presets", "farm_start"]));
            all.extend([farm(3), Row::Title("hql.mine.trackers"), farm(4), farm(5)]);
            all.extend(switches(&["farm_rare_hide", "farm_total"]));
            all.extend([Row::Open("hql.mine.restart", Action::Farm), Row::Open("hql.set.move", Action::Layout)]);
            all
        }
        GARDEN => {
            let mut all = vec![Row::Title("hql.farm.g.hud"), farm(6)];
            all.extend(switches(&["farm_level", "farm_weight", "farm_filter", "farm_armour"]));
            all.push(Row::Title("hql.farm.g.menus"));
            all.extend(switches(&["farm_map", "farm_plotmenu", "farm_plotprice", "farm_numbers", "farm_skymart", "farm_tooltip", "farm_borders"]));
            all
        }
        PESTS => {
            let mut all = vec![Row::Title("hql.farm.g.hud"), farm(7)];
            all.extend(switches(&["pest_plots", "pest_cool", "pest_bonus", "pest_spray", "pest_traps", "pest_vinyl", "pest_phillip", "pest_mantid"]));
            all.extend([Row::Title("hql.farm.g.find"), Row::Key(PEST, "key.hql.pest")]);
            all.extend(switches(&["pest_marks", "pest_lines", "pest_guess"]));
            all.extend([Row::Title("hql.mine.trackers"), farm(8), Row::Open("hql.mine.restart", Action::Farm), Row::Open("hql.set.move", Action::Layout), Row::Title("hql.farm.g.menus")]);
            all.extend(switches(&["pest_baits", "pest_shop"]));
            all
        }
        VISITORS => {
            let mut all = vec![farm(9), farm(10)];
            all.extend(switches(&["guest_bazaar", "guest_offer", "guest_rare", "guest_block"]));
            all.push(Row::Pick(DEAR_AT));
            all.extend(switches(&["guest_short"]));
            all.push(farm(13));
            all
        }
        JACOB => {
            let mut all = vec![farm(11)];
            all.extend(switches(&["jacob_medal", "jacob_sum"]));
            all.push(Row::Ticks("hql.jacob.crops", crate::farm::WANTED.into()));
            all.extend(switches(&["jacob_menu", "anita_shop", "anita_cape"]));
            all
        }
        GREEN => {
            let mut all = vec![farm(12)];
            all.extend(switches(&["green_leaf", "green_dna", "green_paste"]));
            all
        }
        COMPOST => vec![farm(14), Row::Switch("compost_cost")],
        SHORT => vec![Row::Shortcuts],
        SOUND => {
            let of = |n: usize| crate::sounds::SOUNDS.iter().filter(|s| s.1 == n).map(|s| s.0).collect();
            let mut all: Vec<_> = crate::sounds::GROUPS.into_iter().enumerate().map(|(n, name)| Row::Ticks(name, of(n))).collect();
            all.push(Row::Heard);
            all
        }
        CHAT => {
            let mut all = switches(&["chat_tabs", "chat_prefix", "chat_keep", "chat_stack", "chat_coords", "chat_copy"]);
            all.push(Row::Key(COPY, "key.hql.copy"));
            all
        }
        THEME => vec![Row::Title("hql.set.presets"), Row::Presets, Row::Title("hql.set.own"), Row::Mixer],
        _ => Vec::new(),    }
}

/// The block of the soulflow.
const SOULFLOW: usize = 4;
/// How wide the categories are, and the bar beside what goes on below.
const LEFT: f32 = 124.0;
const BAR: f32 = 4.0;
/// Between two blocks.
const GAP: f32 = 5.0;
/// The groups open from the start.
const OPEN: [&str; 70] = ["hql.fx.screen", "hql.fx.particles", "hql.zone.g.show", "hql.zone.g.help", "hql.zone.g.track", "hql.zone.g.alert", "hql.zone.g.npc", "hql.zone.g.quests", "hql.zone.g.minions", "hql.zone.g.items", "hql.notif.rift", "hql.notif.combat", "hql.notif.factory", "hql.notif.market", "hql.carn.g.dig", "hql.carn.g.fish", "hql.year.g.jerry", "hql.year.g.city", "hql.year.g.stonks", "hql.year.g.eggs", "hql.year.g.zodiac", "hql.year.g.century", "hql.notif.fishing", "hql.sea.g.line", "hql.sea.g.bait", "hql.sea.g.spots", "hql.sea.g.near", "hql.sea.g.rare", "hql.sea.g.chat", "hql.sea.g.trophy", "hql.sea.g.golden", "hql.fest.g.table", "hql.fest.g.shoot", "hql.fest.g.ice", "hql.fest.g.gifts", "hql.mine.trackers", "hql.notif.farming", "hql.farm.g.hud", "hql.farm.g.comfort", "hql.farm.g.menus", "hql.farm.g.find", "hql.notif.slayer", "hql.slay.g.boss", "hql.slay.g.mini", "hql.slay.g.own", "hql.slay.g.view", "hql.slay.g.quest", "hql.slay.g.fight", "hql.slay.g.loot", "hql.hud.perf", "hql.hud.bars", "hql.isle.honey", "hql.notif.events", "hql.notif.mining", "hql.notif.foraging", "hql.notif.hunt", "hql.wood.tree", "hql.wood.sweep", "hql.isle.beacon", "hql.hunt.mobs", "hql.ch.map", "hql.commissions", "hql.gl.shaft", "hql.coords", "hql.keys", "hql.set.more", "hql.diana.burrows", "hql.set.presets", "hql.set.own", "hql.board.order"];
/// The lists that unfold too: the lines left out, the look of the popups, the sounds heard.
const MISSING: &str = "hql.board.missing";
const STYLE: &str = "hql.notif.style";
const HEARD: &str = "hql.sound.heard";
/// The looks there are.
pub const STYLES: [&str; 2] = ["hql.notif.classic", "hql.notif.clear"];
/// Whether a category is only there for those under it.
fn hollow(n: usize) -> bool {
    !SECTIONS[n].2 && SECTIONS.get(n + 1).is_some_and(|next| next.2 && next.1 == SECTIONS[n].1)
}
/// Where the ones under category `n` are.
fn kids(n: usize) -> std::ops::Range<usize> {
    let many = SECTIONS[n + 1..].iter().take_while(|s| s.2).count();
    n + 1..n + 1 + many
}
/// The place of `section` in the column, and of the category it is under or is.
fn place(section: usize) -> (usize, usize) {
    let at = (0..SECTIONS.len()).find(|n| SECTIONS[*n].1 == section && !hollow(*n)).unwrap_or(0);
    (at, (0..=at).rfind(|n| !SECTIONS[*n].2).unwrap_or(0))
}
/// A block of its own, with its shadow.
fn card(p: &mut Painter<'_, Action>, [x, y, w, h]: Rect) {
    p.fill([x + 2.0, y + 2.0, w, h], 0x7000_0000);
    p.framed([x, y, w, h], paint::OFF_EDGE, paint::OFF);
}
/// A switch of 36 by 15: red on the left when off, green on the right when on.
fn slider(p: &mut Painter<'_, Action>, view: Rect, [x, y]: [f32; 2], on: bool, action: Action) {
    let whole = [x, y, 36.0, 15.0];
    p.framed([x, y + 3.0, 36.0, 9.0], if p.hover(whole) { paint::ORANGE } else { paint::OFF_EDGE }, paint::DEEP);
    for n in 1..4 {
        p.fill([x + n as f32 * 9.0, y + 5.0, 1.0, 5.0], paint::OFF_EDGE);
    }
    let (left, dark, colour) = if on { (x + 28.0, 0xFF1F_6B2A, 0xFF45_C95A) } else { (x, 0xFF6E_1620, 0xFFD0_3440) };
    p.draw.fill([left, y + 1.0, 8.0, 13.0], dark);
    p.draw.fill([left + 1.0, y + 2.0, 6.0, 11.0], colour);
    press(p, view, whole, action);
}
/// What the controls of an event's item do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Emblem {
    /// Lists the items for popup `n`, or puts the list away.
    Open(usize),
    Take(crate::buttons::Icon),
    /// Ours again.
    Home,
    /// The list itself: a press between two items does nothing.
    List,
}
/// The items to choose from, under the popup they are for.
struct Picker {
    which: usize,
    query: Field,
    found: Vec<crate::buttons::Icon>,
    /// Rows of items above those shown.
    above: usize,
}
/// How many rows of items show, and how far apart the items are.
const ROWS: usize = 4;
const CELL: f32 = 19.0;
/// The switch of a whole group of popups, by the group's name.
pub fn group(name: &str) -> &'static str {
    match name {
        "hql.notif.events" => "notifs_events",
        "hql.notif.mining" => "notifs_mining",
        "hql.notif.foraging" => "notifs_foraging",
        "hql.notif.hunt" => "notifs_hunt",
        "hql.notif.slayer" => "notifs_slayer",
        "hql.notif.farming" => "notifs_farming",
        "hql.notif.fishing" => "notifs_fishing",
        "hql.notif.rift" => "notifs_rift",
        "hql.notif.combat" => "notifs_combat",
        "hql.notif.factory" => "notifs_factory",
        "hql.notif.market" => "notifs_market",
        _ => "",
    }
}
/// The event of popup `n`, where it has an item to choose.
fn event(n: usize) -> Option<&'static str> {
    EVENTS.iter().find(|e| e.key == NOTICES[n].0).map(|e| e.name)
}
impl Picker {
    /// What is asked for changed.
    fn look(&mut self) {
        (self.found, self.above) = (crate::buttons::search(&crate::DATA, &self.query.text, false), 0);
    }
}
#[derive(Default)]
pub struct Menu {
    picker: Option<Picker>,
    /// Where the items are, and how many are side by side.
    grid: (Rect, usize),
    stacks: std::collections::HashMap<String, Option<mod_api::ItemStack>>,
    section: usize,
    scroll: f32,
    total: f32,
    view: Rect,
    track: Rect,
    /// The bars of the hue and of its strength, and the one held.
    mixer: [Rect; 2],
    held: Option<usize>,
    /// When the list last went on by itself, under a line being moved.
    slid: u64,
    /// What is looked for among all the options.
    query: Field,
    focused: bool,
    /// The line of the column the search keeps to, and what was looked for then.
    within: Option<(usize, String)>,
    /// What unfolds and is not as it starts.
    turned: Vec<&'static str>,
    /// The sounds listed: they stay in their order until the section is opened again.
    heard: Option<Vec<&'static str>>,
    /// The categories, where they are too many for the window: where they show, and how far down.
    column: Rect,
    down: f32,
    /// The section last brought into view.
    led: Option<usize>,
    /// The shortcut written in, with what is there, and the one that waits for its key.
    writes: Option<(usize, bool)>,
    written: Field,
    waits: Option<usize>,
    /// Whether the warps are listed, not the player's own.
    warps: bool,
}
/// How long what is looked for may be.
const LONGEST: usize = 40;
/// Small letters, without their accents.
fn plain(text: &str) -> String {
    let bare = |c: char| match c {
        'à' | 'â' | 'ä' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        '_' | '’' => ' ',
        _ => c,
    };
    text.to_lowercase().chars().map(bare).collect()
}
/// Whether a switch says it all in its name.
fn bare(key: &str) -> bool {
    key == "pop_mines" || key.starts_with("snd_") || key.starts_with("warp_") || key.starts_with("share_") || key.starts_with("boss_") || key.starts_with("jacob_c_")
}
/// What a popup is called.
fn notice(world: &dyn World, n: usize) -> String {
    let key = NOTICES[n].0;
    EVENTS.iter().find(|e| e.key == key).map_or_else(|| world.say(&format!("hql.notif.{key}")), |e| e.name.to_owned())
}
/// All that a row says, to look in; `title` is the one over it.
fn words(world: &dyn World, row: &Row, title: &str) -> String {
    let say = |key: &str| world.say(key);
    match row {
        // Its key too: it is in English, as many say these words.
        Row::Switch(key) => match EVENTS.iter().find(|e| e.key == *key) {
            Some(event) => format!("{} {key}", event.name),
            None if bare(key) => format!("{} {key}", say(&format!("option.hql.{key}"))),
            None => format!("{} {} {key}", say(&format!("option.hql.{key}")), say(&format!("tip.hql.{key}"))),
        },
        Row::Panel(n) => format!("{} {}", say(&format!("hql.hud.{}", crate::hud::name(*n))), crate::hud::name(*n)),
        Row::Open(key, _) | Row::Big(key, _) => say(key),
        Row::Key(_, name) => say("hql.keys") + " " + &say(name),
        Row::Place => ["", ".mid", ".left", ".right"].map(|end| say(&format!("option.hql.search_position{end}"))).join(" "),
        Row::Spans => say("hql.diana.span") + " " + &Span::KEYS.map(say).join(" "),
        Row::Stays => format!("{title} waypoint {} {}", say("hql.coords.time"), STAYS.map(|s| say(s.0)).join(" ")),
        Row::Blasts => format!("{title} hyperion wither impact explosion particles {} {}", say(blasts::NAME), blasts::MODES.map(say).join(" ")),
        Row::Presets => title.to_owned() + " " + &PRESETS.map(|p| say(&format!("hql.theme.{}", p.0))).join(" "),
        Row::Ticks(name, keys) => format!("{title} {} {}", say(name), keys.iter().map(|key| say(&format!("option.hql.{key}"))).collect::<Vec<_>>().join(" ")),
        Row::Mixer | Row::Lines => title.to_owned(),
        Row::Missing => format!("{title} {}", say(MISSING)),
        Row::Style => format!("notif popup {} {}", say(STYLE), STYLES.map(say).join(" ")),
        Row::Heard => say(HEARD) + " " + &say("hql.sound.help"),
        Row::Shortcuts => ["custom", "warps", "add"].map(|key| say(&format!("hql.short.{key}"))).join(" "),
        Row::Notice(n) => format!("{title} notif popup {}", notice(world, *n)),
        Row::Pick(n) => format!("{title} {} {}", say(PICKS[*n].1), PICKS[*n].3.map(say).join(" ")),
        Row::Title(_) | Row::End => String::new(),
    }
}
const KEY_NAMES: [&str; 5] = ["key.hql.recipe", "key.hql.utility", "key.hql.lock", "key.hql.search", "key.hql.bind"];
/// The rows with every word of `query`, by section: its name with the one it is under, and its number.
/// The name of the section counts as part of each of its rows.
fn find(world: &dyn World, query: &str) -> Vec<(String, usize, Vec<Row>)> {
    let query = plain(query);
    let asked: Vec<&str> = query.split_whitespace().collect();
    // A block or a button of several sections shows once.
    let (mut found, mut blocks, mut opens) = (Vec::new(), Vec::new(), Vec::new());
    let mut parent = String::new();
    for (n, (key, section, under)) in SECTIONS.into_iter().enumerate() {
        let own = world.say(key);
        let name = if under { format!("{parent} > {own}") } else { own.clone() };
        if !under {
            parent = own;
            if hollow(n) {
                continue;
            }
        }
        let mut title = String::new();
        let mut some = rows(section);
        some.retain(|row| {
            if let Row::Title(key) = row {
                title = world.say(key);
                return false;
            }
            if let Row::End = row {
                title.clear();
                return false;
            }
            let text = plain(&format!("{name} {}", words(world, row, &title)));
            if !asked.iter().all(|word| text.contains(word)) {
                return false;
            }
            match row {
                Row::Panel(n) if blocks.contains(n) => false,
                Row::Open(key, _) | Row::Big(key, _) if opens.contains(key) => false,
                Row::Panel(n) => {
                    blocks.push(*n);
                    true
                }
                Row::Open(key, _) | Row::Big(key, _) => {
                    opens.push(*key);
                    true
                }
                _ => true,
            }
        });
        if !some.is_empty() {
            found.push((name, section, some));
        }
    }
    found
}/// The top of a list that unfolds, with a word at its right.
fn head(p: &mut Painter<'_, Action>, world: &dyn World, view: Rect, [x, y, w]: [f32; 3], key: &'static str, word: &str, open: bool) {
    let rect = [x, y, w, 21.0];
    if !overlaps(rect, view) {
        return;
    }
    if key == HEARD {
        card(p, rect);
    }
    let ink = if p.hover(rect) { paint::ORANGE } else { paint::WHITE };
    let label = p.fit(&world.say(key), w - 44.0 - p.width(word));
    p.text(&label, x + 7.0, y + 7.0, ink);
    p.text(word, x + w - 24.0 - p.width(word), y + 7.0, paint::SOFT);
    p.unfold(x + w - 16.0, y + 7.0, open, ink);
    press(p, view, rect, Action::Fold(key));
}
/// A control cut to what shows of it.
fn press(p: &mut Painter<'_, Action>, view: Rect, rect: Rect, action: Action) {
    let (top, end) = (rect[1].max(view[1]), (rect[1] + rect[3]).min(view[1] + view[3]));
    if end > top {
        p.zone([rect[0], top, rect[2], end - top], action);
    }
}
fn button(p: &mut Painter<'_, Action>, view: Rect, rect: Rect, label: &str, lit: bool, action: Action) {
    p.plate(rect, lit);
    p.centred(label, rect, if lit { paint::PEACH } else { paint::WHITE });
    press(p, view, rect, action);
}

impl Menu {
    pub fn pick(&mut self, section: usize) {
        self.forget();
        self.go(section);
    }
    /// A click on a section. What is looked for stays, and only what the section has of it shows;
    /// a second click shows all that was found again.
    pub fn visit(&mut self, section: usize) {
        if self.query.text.trim().is_empty() {
            self.pick(section);
        } else {
            self.keep_to(place(section).0);
        }
    }
    fn keep_to(&mut self, n: usize) {
        self.within = if self.kept() == Some(n) { None } else { Some((n, self.query.text.clone())) };
        self.go(SECTIONS[n].1);
    }
    /// The line of the column the search keeps to, until something else is looked for.
    fn kept(&self) -> Option<usize> {
        self.within.as_ref().filter(|w| w.1 == self.query.text).map(|w| w.0)
    }
    fn go(&mut self, section: usize) {
        (self.section, self.scroll, self.heard) = (section.min(SECTION_COUNT - 1), 0.0, None);
        let (_, over) = place(self.section);
        if !self.opened(SECTIONS[over].0) {
            self.fold(SECTIONS[over].0);
        }
    }
    fn opened(&self, key: &str) -> bool {
        OPEN.contains(&key) != self.turned.iter().any(|t| *t == key)
    }
    /// Folds or unfolds a category or a group.
    pub fn fold(&mut self, key: &'static str) {
        if self.turned.contains(&key) {
            self.turned.retain(|t| *t != key);
        } else {
            self.turned.push(key);
        }
    }
    /// A click on a category with others under it: opens it, and folds it when it is the one shown.
    pub fn category(&mut self, n: usize) {
        if !self.query.text.trim().is_empty() {
            return self.keep_to(n);
        }
        let (at, over) = place(self.section);
        let shown = if hollow(n) { over == n } else { at == n };
        if shown {
            self.fold(SECTIONS[n].0);
        } else {
            self.pick(SECTIONS[n].1);
        }
    }
    #[cfg(test)]
    pub fn unfold(&mut self) {
        let titles = (0..SECTION_COUNT).flat_map(rows).filter_map(|row| if let Row::Title(key) | Row::Ticks(key, _) = row { Some(key) } else { None });
        for key in titles.chain(SECTIONS.map(|s| s.0)).chain([MISSING, STYLE, HEARD]) {
            if !self.opened(key) {
                self.fold(key);
            }
        }
    }
    /// Looks for `text`, as if it was written in the box; for nothing any more when it is empty.
    pub fn seek(&mut self, text: &str) {
        self.forget();
        if !text.is_empty() {
            self.query.set(text.chars().take(LONGEST).collect());
            self.query.to_end();
            (self.focused, self.scroll) = (true, 0.0);
        }
    }
    /// Nothing is looked for any more.
    pub fn forget(&mut self) {
        self.focused = false;
        self.picker = None;
        (self.writes, self.waits) = (None, None);
        if !self.query.text.is_empty() {
            self.query.set(String::new());
            self.scroll = 0.0;
        }
    }
    /// A press, on the search box or elsewhere; the right button empties it.
    pub fn focus(&mut self, on: bool, right: bool) {
        (self.writes, self.waits) = (None, None);
        if on && right {
            self.forget();
        }
        if on && !self.focused {
            self.query.to_end();
        }
        self.focused = on;
    }
    /// A press on one of the controls of the shortcuts; the right button takes a key away.
    pub fn shorten(&mut self, what: Edit, right: bool) {
        match what {
            Edit::Warps(on) => (self.warps, self.scroll) = (on, 0.0),
            Edit::Add => {
                if shortcuts::add() {
                    self.write(0, false);
                    self.scroll = 0.0;
                }
            }
            Edit::Remove(n) => shortcuts::remove(n),
            Edit::Write(n, alias) => self.write(n, alias),
            Edit::Key(n) if right => shortcuts::bind(n, "", 0),
            Edit::Key(n) => self.waits = Some(n),
        }
    }
    /// A press on one of the controls of an event's item.
    pub fn emblem(&mut self, world: &dyn World, hud: &mut Hud, what: Emblem) {
        let which = self.picker.as_ref().map(|p| p.which);
        match what {
            Emblem::Open(n) if which == Some(n) => self.picker = None,
            Emblem::Open(n) => {
                self.picker = Some(Picker { which: n, query: Field::default(), found: crate::buttons::search(&crate::DATA, "", false), above: 0 });
            }
            Emblem::Take(icon) => {
                if let Some(name) = which.and_then(event) {
                    hud.choose(world, name, Some(crate::buttons::name(&crate::DATA, icon)));
                }
                self.picker = None;
            }
            Emblem::Home => {
                if let Some(name) = which.and_then(event) {
                    hud.choose(world, name, None);
                }
                self.picker = None;
            }
            Emblem::List => {}
        }
    }
    fn write(&mut self, n: usize, alias: bool) {
        if let Some(one) = shortcuts::all().get(n) {
            self.written.set(if alias { one.alias.clone() } else { one.command.clone() });
            self.writes = Some((n, alias));
        }
    }
    /// A key for the shortcut that waits for one: true when it was for that.
    pub fn catch(&mut self, name: &str, held: u32, repeat: bool) -> bool {
        let Some(n) = self.waits else { return false };
        let key = name.strip_prefix("key.keyboard.").unwrap_or(name);
        // Shift, control and alt go with a key, they aren't one.
        if repeat || ["shift", "control", "alt"].iter().any(|k| key.ends_with(&format!(".{k}"))) {
            return true;
        }
        match key {
            "escape" => {}
            "delete" | "backspace" => shortcuts::bind(n, "", 0),
            _ => shortcuts::bind(n, name, held & 7),
        }
        self.waits = None;
        true
    }
    /// A letter: true when the search box takes it.
    pub fn typed(&mut self, c: char) -> bool {
        if let Some((n, alias)) = self.writes {
            // The slash is there already.
            if !(self.written.text.is_empty() && c == '/') && !(alias && (c == '/' || c.is_whitespace())) {
                self.written.insert(c.encode_utf8(&mut [0; 4]), shortcuts::LONGEST);
                shortcuts::put(n, alias, &self.written.text);
            }
            return true;
        }
        if self.focused {
            self.query.insert(c.encode_utf8(&mut [0; 4]), LONGEST);
            self.scroll = 0.0;
        } else if let Some(picker) = &mut self.picker {
            picker.query.insert(c.encode_utf8(&mut [0; 4]), LONGEST);
            picker.look();
            return true;
        }
        self.focused
    }
    /// A key: true when the window stays open.
    pub fn key(&mut self, key: &str, control: bool, paste: impl FnOnce() -> Option<String>) -> bool {
        if let Some((n, alias)) = self.writes {
            match key {
                "enter" | "keypad.enter" | "escape" => self.writes = None,
                "tab" => self.write(n, !alias),
                _ => {
                    if self.written.edit(key, control, paste, shortcuts::LONGEST) {
                        shortcuts::put(n, alias, &self.written.text);
                    }
                }
            }
            return true;
        }
        match key {
            "f" if control => self.focus(true, false),
            "escape" if self.focused => self.forget(),
            "enter" | "keypad.enter" | "tab" => self.focused = false,
            _ if self.focused => {
                if self.query.edit(key, control, paste, LONGEST) {
                    self.scroll = 0.0;
                }
            }
            "escape" if self.picker.is_some() => self.picker = None,
            _ if self.picker.is_some() => {
                if let Some(picker) = self.picker.as_mut()
                    && picker.query.edit(key, control, paste, LONGEST)
                {
                    picker.look();
                }
            }
            "escape" | "e" => return false,
            _ => {}
        }
        true
    }
    pub fn wheel(&mut self, mouse: [f32; 2], up: f32) {
        if paint::inside(self.column, mouse) {
            self.down = (self.down - up * 24.0).max(0.0);
            return;
        }
        let (grid, across) = self.grid;
        if let Some(picker) = self.picker.as_mut().filter(|_| paint::inside(grid, mouse) && paint::inside(self.view, mouse)) {
            let last = picker.found.len().div_ceil(across.max(1)).saturating_sub(ROWS);
            picker.above = if up > 0.0 { picker.above.saturating_sub(1) } else { (picker.above + 1).min(last) };
            return;
        }
        self.scroll = (self.scroll - up * 24.0).max(0.0);
    }
    /// A press on one of the bars that mix a colour.
    pub fn hold(&mut self, world: &dyn World, options: &Options, which: usize, mouse: [f32; 2]) {
        self.held = Some(which);
        self.drag(world, options, mouse);
    }
    pub fn release(&mut self) {
        self.held = None;
    }
    /// The pointer moved with the button down: true when a bar follows it.
    pub fn drag(&mut self, world: &dyn World, options: &Options, mouse: [f32; 2]) -> bool {
        let Some(which) = self.held else { return false };
        let bar = self.mixer[which];
        let steps = [HUES, STRENGTHS][which];
        let at = (((mouse[0] - bar[0]) / bar[2] * steps as f32).max(0.0) as usize).min(steps - 1);
        let mut now = Self::mix(options);
        now[which] = at;
        // From a grey one, every hue would stay grey.
        if which == 0 && now[1] == 0 {
            now[1] = STRENGTHS - 1;
        }
        let colour = mixed(now[0], now[1]) & 0xFF_FFFF;
        if options.theme != CUSTOM || options.accent != colour {
            world.set("theme_color", &format!("#{colour:06x}"));
            if options.theme != CUSTOM {
                world.set("theme", &CUSTOM.to_string());
            }
        }
        true
    }
    /// The place on the two bars of the colour chosen: a preset's, or the player's own.
    pub fn mix(options: &Options) -> [usize; 2] {
        let [h, s, _] = paint::hsl(PRESETS.get(options.theme).map_or(options.accent, |p| p.2));
        [(h * HUES as f32).round() as usize % HUES, ((s * (STRENGTHS - 1) as f32).round() as usize).min(STRENGTHS - 1)]
    }

    pub fn draw(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, options: &Options, binding: Option<usize>, hud: &Hud) {
        let [sw, sh] = p.draw.size();
        let (w, h) = ((sw - 12.0).min(440.0), (sh - 16.0).min(300.0));
        let (x, y) = (((sw - w) / 2.0).floor(), ((sh - h) / 2.0).floor());
        p.zone([x, y, w, h], Action::Window);
        p.framed([x, y, LEFT, h], paint::EDGE, paint::WINDOW);
        p.centred(&world.say("hql.set.categories"), [x, y + 4.0, LEFT, 12.0], paint::ORANGE);
        p.framed([x + 4.0, y + 18.0, LEFT - 8.0, h - 22.0], paint::OFF_EDGE, paint::DEEP);
        let (right, wide) = (x + LEFT + 4.0, w - LEFT - 4.0);
        p.framed([right, y, wide, h], paint::EDGE, paint::WINDOW);
        p.text("Hypixel Quality Life", right + 8.0, y + 6.0, paint::ORANGE);
        p.button([right + wide - 17.0, y + 3.0, 13.0, 13.0], "x", false, Action::Close);
        p.framed([right + 4.0, y + 18.0, wide - 8.0, h - 22.0], paint::OFF_EDGE, paint::DEEP);
        let looks = !self.query.text.trim().is_empty();
        let found = if looks { find(world, &self.query.text) } else { Vec::new() };
        let rect = [x + 7.0, y + 21.0, LEFT - 14.0, 14.0];
        p.framed(rect, if self.focused || p.hover(rect) { paint::ORANGE } else { paint::EDGE }, paint::WELL);
        p.zone(rect, Action::Look);
        p.glass(rect[0] + 3.0, rect[1] + 3.0, if self.focused { paint::ORANGE } else { paint::FAINT });
        let (left, room) = (rect[0] + 14.0, rect[2] - 18.0);
        if self.query.text.is_empty() && !self.focused {
            let hint = p.fit(&world.say("hql.set.search"), room);
            p.text(&hint, left, rect[1] + 3.0, paint::FAINT);
        } else {
            let colour = if looks && found.is_empty() { paint::RED } else { paint::WHITE };
            self.query.draw(p, [left, rect[1] + 3.0], room, colour, self.focused, world.millis());
        }

        let (at, over) = place(self.section);
        if !looks {
            // Where one is, beside the title.
            let own = world.say(SECTIONS[at].0);
            let path = if at == over { own } else { format!("{} > {own}", world.say(SECTIONS[over].0)) };
            let path = p.fit(&path, wide - 40.0 - p.width("Hypixel Quality Life"));
            p.text(&path, right + wide - 23.0 - p.width(&path), y + 6.0, paint::SOFT);
        }
        let mut top = y + 39.0;
        // Closer where the window is low, for all of them to fit once unfolded.
        // While something is looked for, only those that hold it, each under its category.
        let has = |n: usize| found.iter().any(|f| f.1 == SECTIONS[n].1);
        let shown = (0..SECTIONS.len()).filter(|&n| match (looks, SECTIONS[n].2) {
            (true, true) => has(n),
            (true, false) => has(n) || kids(n).any(has),
            (false, true) => self.opened(SECTIONS[(0..=n).rfind(|n| !SECTIONS[*n].2).unwrap_or(0)].0),
            (false, false) => true,
        }).collect::<Vec<_>>();
        let column = [x + 5.0, y + 38.0, LEFT - 10.0, h - 43.0];
        let step = ((column[3] - 2.0) / shown.len() as f32).floor().clamp(11.0, 15.0);
        let most = (shown.len() as f32 * step + 2.0 - column[3]).max(0.0);
        // The one chosen comes into view, once.
        if self.led != Some(self.section) {
            self.led = Some(self.section);
            let line = shown.iter().position(|n| *n == at).unwrap_or(0) as f32 * step;
            self.down = self.down.clamp(line + step + 2.0 - column[3], line.max(0.0));
        }
        self.down = self.down.clamp(0.0, most);
        self.column = column;
        top -= self.down;
        let cut = p.draw.push_clip(column).is_ok();
        for &n in &shown {
            let (key, section, under) = SECTIONS[n];
            let parent = (0..=n).rfind(|n| !SECTIONS[*n].2).unwrap_or(0);
            let open = looks || self.opened(SECTIONS[parent].0);
            let (rect, many) = ([x + 6.0, top, LEFT - 12.0, step], kids(n).filter(|k| shown.contains(k)).count());
            let folds = !under && !kids(n).is_empty();
            // One that hides the chosen one is lit for it.
            let on = if looks { self.kept() == Some(n) } else if folds && !open { over == n } else { at == n };
            let hovered = p.hover(rect) && paint::inside(column, p.mouse);
            let colour = if on { paint::ORANGE } else if hovered { paint::WHITE } else if under { paint::FAINT } else { paint::SOFT };
            let line = top + ((step - 8.0) / 2.0).floor();
            // All from the left: a category beside its arrow, those under it a little further.
            let start = if under { 22.0 } else { 19.0 };
            let label = p.fit(&world.say(key), LEFT - start - 6.0);
            let left = x + start;
            p.text(&label, left, line, colour);
            if on {
                p.fill([left, line + 9.0, p.width(&label) - 1.0, 1.0], colour);
            }
            if folds {
                press(p, column, rect, Action::Category(n));
                p.unfold(x + 9.0, line, open && many > 0, if hovered { paint::ORANGE } else { paint::WHITE });
                if !looks {
                    press(p, column, [rect[0], top, 13.0, step], Action::Fold(key));
                }
                if open && many > 0 {
                    p.fill([x + 12.0, top + step, 1.0, many as f32 * step - 2.0], paint::EDGE);
                }
            } else {
                press(p, column, rect, Action::Section(section));
            }
            top += step;
        }
        if cut {
            let _ = p.draw.pop_clip();
        }
        if most > 0.0 {
            let knob = (column[3] * column[3] / (column[3] + most)).round();
            p.fill([x + LEFT - 7.0, column[1] + ((column[3] - knob) * (self.down / most)).round(), 2.0, knob], paint::ORANGE);
        }

        let view = [right + 7.0, y + 21.0, wide - 14.0, h - 28.0];
        self.view = view;
        // A line held at an end of what shows takes the list along.
        let past = world.millis().saturating_sub(self.slid);
        if !hud.board.holds() || past > 200 {
            self.slid = world.millis();
        } else if past >= 15 {
            self.slid = world.millis();
            let by = (past as f32 * 0.15).round();
            if p.mouse[1] < view[1] + 14.0 {
                self.scroll -= by;
            } else if p.mouse[1] > view[1] + view[3] - 14.0 {
                self.scroll += by;
            }
        }
        let most = (self.total - view[3]).max(0.0);
        self.scroll = self.scroll.clamp(0.0, most).round();
        let room = view[2] - if most > 0.0 { BAR + 3.0 } else { 0.0 };
        let clipped = p.draw.push_clip(view).is_ok();
        let mut top = view[1] - self.scroll;
        if !looks {
            // What is under a title is set in, and hidden with it.
            let (mut open, mut left) = (true, 0.0);
            let rows = rows(self.section);
            if rows.is_empty() {
                p.centred(&world.say("hql.set.soon"), [view[0], view[1] + 20.0, view[2], 12.0], paint::FAINT);
            }
            for row in rows {
                if let Row::Title(key) = row {
                    (open, left) = (self.opened(key), 6.0);
                    let rect = [view[0], top, room - 2.0, 17.0];
                    if overlaps(rect, view) {
                        card(p, rect);
                        let lit = p.hover(rect);
                        p.unfold(rect[0] + 6.0, top + 5.0, open, if lit { paint::ORANGE } else { paint::WHITE });
                        p.text(&world.say(key), rect[0] + 18.0, top + 5.0, if lit { paint::ORANGE } else { paint::PEACH });
                        press(p, view, rect, Action::Fold(key));
                        let all = group(key);
                        if !all.is_empty() {
                            let on = world.is(all);
                            slider(p, view, [rect[0] + rect[2] - 42.0, top + 1.0], on, Action::Set(all, if on { "false" } else { "true" }));
                        }
                    }
                    top += 17.0 + GAP;
                } else if let Row::End = row {
                    (open, left) = (true, 0.0);
                } else if open {
                    top = self.row(p, world, options, binding, hud, &row, [view[0] + left, top, room - left - 2.0]);
                }
            }
        } else if found.is_empty() {
            for line in p.wrap(&world.say("hql.set.nothing"), room - 4.0) {
                p.text(&line, view[0] + 1.0, top + 3.0, paint::FAINT);
                top += 10.0;
            }
        }
        let kept = self.kept();
        let within = |section: usize| kept.is_none_or(|n| SECTIONS[n].1 == section && !hollow(n) || !SECTIONS[n].2 && kids(n).any(|k| SECTIONS[k].1 == section));
        for (name, section, rows) in found.iter().filter(|f| within(f.1)) {
            // Its name opens it.
            let rect = [view[0], top, room, 13.0];
            let lit = p.hover(rect) && overlaps(rect, view);
            p.text(name, view[0] + 1.0, top + 3.0, if lit { paint::ORANGE } else { paint::PEACH });
            press(p, view, rect, Action::Section(*section));
            top += 14.0;
            for row in rows {
                top = self.row(p, world, options, binding, hud, row, [view[0], top, room - 2.0]);
            }
            top += 3.0;
        }
        self.total = top + self.scroll - view[1];
        if clipped {
            let _ = p.draw.pop_clip();
        }
        // As it is now: what is looked for may have made it shorter.
        let most = (self.total - view[3]).max(0.0);
        if most > 0.0 {
            let track = [view[0] + view[2] - BAR, view[1], BAR, view[3]];
            let knob = (view[3] * view[3] / self.total).round().max(12.0);
            p.fill(track, 0x40FF_FFFF);
            p.fill([track[0], track[1] + ((track[3] - knob) * (self.scroll / most).min(1.0)).round(), BAR, knob], paint::ORANGE);
            self.track = track;
        }
    }

    /// One row at `x`, `y`, as wide as `w`; where the next one starts.
    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, options: &Options, binding: Option<usize>, hud: &Hud, row: &Row, [x, y, w]: [f32; 3]) -> f32 {
        let view = self.view;
        // Its name and the switch under it on the left, what it does on the right; without a word
        // on it, all on one line.
        let switch = |p: &mut Painter<'_, Action>, label: &str, about: Option<String>, on: bool, action: Action| {
            let Some(about) = about else {
                if overlaps([x, y, w, 21.0], view) {
                    card(p, [x, y, w, 21.0]);
                    let label = p.fit(label, w - 54.0);
                    p.text(&label, x + 7.0, y + 7.0, paint::WHITE);
                    slider(p, view, [x + w - 42.0, y + 3.0], on, action);
                }
                return y + 21.0 + GAP;
            };
            let side = (w * 0.42).floor();
            let (names, lines) = (p.wrap(label, side - 10.0), p.wrap(&about, w - side - 10.0));
            let tall = (names.len() as f32 * 10.0 + 27.0).max(lines.len() as f32 * 10.0 + 11.0);
            if overlaps([x, y, w, tall], view) {
                card(p, [x, y, w, tall]);
                for (n, name) in names.iter().enumerate() {
                    p.centred(name, [x + 3.0, y + 6.0 + n as f32 * 10.0, side - 6.0, 8.0], paint::WHITE);
                }
                slider(p, view, [x + ((side - 36.0) / 2.0).floor(), y + 7.0 + names.len() as f32 * 10.0], on, action);
                for (n, line) in lines.iter().enumerate() {
                    p.text(line, x + side + 3.0, y + 6.0 + n as f32 * 10.0, paint::SOFT);
                }
            }
            y + tall + GAP
        };
        // One of several, three side by side.
        let choice = |p: &mut Painter<'_, Action>, label: &str, key: &'static str, all: Vec<(String, &'static str, bool)>| {
            let tall = 22.0 + all.len().div_ceil(3) as f32 * 16.0;
            card(p, [x, y, w, tall]);
            p.text(&world.say(label), x + 7.0, y + 6.0, paint::WHITE);
            let wide = ((w - 12.0) / 3.0).floor();
            for (n, (name, value, on)) in all.into_iter().enumerate() {
                button(p, view, [x + 6.0 + (n % 3) as f32 * wide, y + 18.0 + (n / 3) as f32 * 16.0, wide - 1.0, 15.0], &world.say(&name), on, Action::Set(key, value));
            }
            y + tall + GAP
        };
        match row {
            Row::Switch(key) => {
                let event = EVENTS.iter().find(|e| e.key == *key);
                let label = event.map_or_else(|| world.say(&format!("option.hql.{key}")), |e| e.name.to_owned());
                let about = (event.is_none() && !bare(key)).then(|| world.say(&format!("tip.hql.{key}")));
                let on = world.is(key);
                switch(p, &label, about, on, Action::Set(key, if on { "false" } else { "true" }))
            }
            Row::Panel(n) => switch(p, &world.say(&format!("hql.hud.{}", crate::hud::name(*n))), None, hud.has(*n), Action::Hud(Move::Flip(*n))),
            // Drawn with the group it opens.
            Row::Title(_) | Row::End => y,
            Row::Big(key, action) => {
                button(p, view, [x, y, w, 26.0], &world.say(key), false, *action);
                y + 26.0 + GAP
            }
            Row::Open(key, action) => {
                button(p, view, [x, y, w, 17.0], &world.say(key), false, *action);
                y + 17.0 + GAP
            }
            Row::Place => {
                let all = [(Place::Mid, "mid", "0"), (Place::Left, "left", "1"), (Place::Right, "right", "2")];
                let all = all.map(|(place, name, value)| (format!("option.hql.search_position.{name}"), value, options.place == place));
                choice(p, "option.hql.search_position", "search_position", all.into())
            }
            Row::Spans => {
                let mut n = 0;
                let all = Span::KEYS.map(|key| {
                    n += 1;
                    (key.to_owned(), ["0", "1", "2"][n - 1], options.span as usize == n - 1)
                });
                choice(p, "hql.diana.span", "diana_span", all.into())
            }
            Row::Stays => {
                let all = STAYS.iter().zip(["0", "1", "2", "3", "4", "5"]).enumerate();
                let all = all.map(|(n, (stay, value))| (stay.0.to_owned(), value, options.stays == n)).collect();
                choice(p, "hql.coords.time", "waypoint_time", all)
            }
            Row::Blasts => {
                let all = blasts::MODES.into_iter().zip(["0", "1", "2"]).enumerate();
                choice(p, blasts::NAME, blasts::KEY, all.map(|(n, (name, value))| (name.to_owned(), value, options.blasts == n)).collect())
            }
            Row::Pick(n) => {
                let (key, name, _, names, _) = PICKS[*n];
                let all = names.into_iter().zip(["0", "1", "2", "3"]).enumerate().map(|(i, (name, value))| (name.to_owned(), value, options.picks[*n] == i)).collect();
                choice(p, name, key, all)
            }
            Row::Key(n, name) => {
                card(p, [x, y, w, 21.0]);
                p.text(&world.say(name), x + 7.0, y + 7.0, paint::WHITE);
                let waits = binding == Some(*n);
                let label = p.fit(if waits { "> ... <" } else { &options.keys[*n].label }, 76.0);
                button(p, view, [x + w - 86.0, y + 3.0, 80.0, 15.0], &label, waits, Action::Bind(*n));
                y + 21.0 + GAP
            }
            Row::Notice(n) => {
                if overlaps([x, y, w, 21.0], view) {
                    card(p, [x, y, w, 21.0]);
                    let label = p.fit(&notice(world, *n), w - 144.0);
                    p.text(&label, x + 7.0, y + 7.0, paint::WHITE);
                    if let Some(name) = event(*n) {
                        let rect = [x + w - 132.0, y + 1.0, 19.0, 19.0];
                        let open = self.picker.as_ref().is_some_and(|p| p.which == *n);
                        p.framed(rect, if open || p.hover(rect) { paint::ORANGE } else { paint::EDGE }, paint::WELL);
                        if let Some(stack) = hud.icon(name) {
                            p.draw.item_stack(stack, [rect[0] + 1.5, rect[1] + 1.5], 16.0);
                        }
                        press(p, view, rect, Action::Emblem(Emblem::Open(*n)));
                    }
                    // Less, how long, more; then the switch.
                    let left = x + w - 109.0;
                    button(p, view, [left, y + 3.0, 14.0, 15.0], "-", false, Action::Stretch(*n, false));
                    p.centred(&format!("{} s", hud.stay(*n)), [left + 14.0, y + 3.0, 30.0, 15.0], paint::WHITE);
                    button(p, view, [left + 44.0, y + 3.0, 14.0, 15.0], "+", false, Action::Stretch(*n, true));
                    let key = NOTICES[*n].0;
                    let on = world.is(key);
                    slider(p, view, [x + w - 42.0, y + 3.0], on, Action::Set(key, if on { "false" } else { "true" }));
                    // Its whole group is off: it is as it was left, and waits.
                    if !world.is(group(NOTICES[*n].1)) {
                        p.draw.fill([x, y, w, 21.0], 0xB020_2020);
                        press(p, view, [x, y, w, 21.0], Action::Window);
                    }
                }
                let y = y + 21.0 + GAP;
                let Some(picker) = self.picker.as_ref().filter(|p| p.which == *n) else { return y };
                // The items, under it: what is looked for, ours again, and those found.
                let across = ((w - 12.0) / CELL).floor();
                let tall = 27.0 + ROWS as f32 * CELL;
                let whole = [x, y - GAP, w, tall];
                self.grid = (whole, across as usize);
                if overlaps(whole, view) {
                    card(p, whole);
                    press(p, view, whole, Action::Emblem(Emblem::List));
                    let y = y - GAP;
                    let rect = [x + 6.0, y + 5.0, w - 82.0, 15.0];
                    p.framed(rect, if self.focused { paint::EDGE } else { paint::ORANGE }, paint::WELL);
                    p.glass(rect[0] + 3.0, rect[1] + 3.0, paint::FAINT);
                    picker.query.draw(p, [rect[0] + 14.0, rect[1] + 4.0], rect[2] - 18.0, paint::WHITE, !self.focused, world.millis());
                    button(p, view, [x + w - 72.0, y + 5.0, 66.0, 15.0], &world.say("hql.notif.home"), false, Action::Emblem(Emblem::Home));
                    let now = event(*n).map_or("", |name| hud.emblem(name));
                    for (i, icon) in picker.found.iter().copied().skip(picker.above * across as usize).take(ROWS * across as usize).enumerate() {
                        let rect = [x + 6.0 + (i as f32 % across) * CELL, y + 24.0 + (i as f32 / across).floor() * CELL, 18.0, 18.0];
                        if !overlaps(rect, view) {
                            continue;
                        }
                        let id = crate::buttons::name(&crate::DATA, icon);
                        p.framed(rect, if id == now || p.hover(rect) { paint::ORANGE } else { paint::EDGE }, paint::WELL);
                        if let Some(stack) = crate::buttons::stack(&mut self.stacks, world, &crate::DATA, &id) {
                            p.draw.item_stack(stack, [rect[0] + 1.0, rect[1] + 1.0], 16.0);
                        }
                        press(p, view, rect, Action::Emblem(Emblem::Take(icon)));
                    }
                }
                y - GAP + tall + GAP
            }
            Row::Shortcuts => {
                let half = ((w - 4.0) / 2.0).floor();
                for (n, (warps, key)) in [(false, "hql.short.custom"), (true, "hql.short.warps")].into_iter().enumerate() {
                    button(p, view, [x + n as f32 * (half + 4.0), y, half, 22.0], &world.say(key), self.warps == warps, Action::Short(Edit::Warps(warps)));
                }
                let mut y = y + 22.0 + GAP;
                if !self.warps {
                    button(p, view, [x, y, w, 17.0], &world.say("hql.short.add"), false, Action::Short(Edit::Add));
                    y += 17.0 + GAP;
                }
                if self.warps {
                    let short = crate::SHORT.iter().map(|(name, command)| (*name, (*command).to_owned()));
                    for (n, (name, command)) in short.chain(crate::WARPS.iter().map(|name| (*name, format!("warp {name}")))).enumerate() {
                        let rect = [x, y, w, 13.0];
                        if overlaps(rect, view) {
                            p.fill(rect, if n % 2 == 0 { paint::OFF } else { paint::DEEP });
                            p.text(&format!("/{name}"), x + 7.0, y + 3.0, paint::WHITE);
                            let command = p.fit(&format!("/{command}"), w - half - 8.0);
                            p.text(&command, x + half + 4.0, y + 3.0, paint::SOFT);
                        }
                        y += 13.0;
                    }
                    return y + GAP;
                }
                for (n, one) in shortcuts::all().iter().enumerate() {
                    if overlaps([x, y, w, 43.0], view) {
                        card(p, [x, y, w, 43.0]);
                        let half = ((w - 16.0) / 2.0).floor();
                        for (alias, rect, text, hint) in [
                            (false, [x + 6.0, y + 5.0, w - 31.0, 15.0], &one.command, "hql.short.command"),
                            (true, [x + 6.0, y + 23.0, half, 15.0], &one.alias, "hql.short.alias"),
                        ] {
                            let on = self.writes == Some((n, alias));
                            let lit = p.hover(rect) && overlaps(rect, view);
                            p.framed(rect, if on || lit { paint::ORANGE } else { paint::EDGE }, paint::WELL);
                            p.text("/", rect[0] + 4.0, rect[1] + 4.0, paint::FAINT);
                            let (left, room) = (rect[0] + 11.0, rect[2] - 15.0);
                            if on {
                                self.written.draw(p, [left, rect[1] + 4.0], room, paint::WHITE, true, world.millis());
                            } else {
                                let said = if text.is_empty() { p.fit(&world.say(hint), room) } else { p.fit(text, room) };
                                p.text(&said, left, rect[1] + 4.0, if text.is_empty() { paint::FAINT } else { paint::WHITE });
                            }
                            press(p, view, rect, Action::Short(Edit::Write(n, alias)));
                        }
                        button(p, view, [x + w - 21.0, y + 5.0, 15.0, 15.0], "x", false, Action::Short(Edit::Remove(n)));
                        let waits = self.waits == Some(n);
                        let label = if waits { "> ... <".to_owned() } else { format!("{} : {}", world.say("hql.short.key"), if one.key.is_empty() { "-" } else { &one.label }) };
                        let label = p.fit(&label, half - 6.0);
                        button(p, view, [x + 10.0 + half, y + 23.0, half, 15.0], &label, waits, Action::Short(Edit::Key(n)));
                    }
                    y += 43.0 + GAP;
                }
                y
            }
            Row::Heard => {
                let open = self.opened(HEARD);
                head(p, world, view, [x, y, w], HEARD, "", open);
                let mut y = y + 21.0 + GAP;
                if !open {
                    return y;
                }
                for line in p.wrap(&world.say("hql.sound.help"), w - 4.0) {
                    p.text(&line, x + 1.0, y, paint::SOFT);
                    y += 10.0;
                }
                y += 4.0;
                let heard = self.heard.get_or_insert_with(|| crate::sounds::list(world)).clone();
                for id in heard {
                    let rect = [x, y, w, 21.0];
                    if overlaps(rect, view) {
                        card(p, rect);
                        // Its subtitle says what it is, when it has one.
                        let key = format!("subtitles.{id}");
                        let name = Some(world.say(&key)).filter(|said| *said != key);
                        let label = p.fit(&name.map_or_else(|| id.to_owned(), |name| format!("{name} ({id})")), w - 54.0);
                        p.text(&label, x + 7.0, y + 7.0, paint::WHITE);
                        slider(p, view, [x + w - 42.0, y + 3.0], !crate::sounds::hushed(id), Action::Hush(id));
                    }
                    y += 21.0 + GAP;
                }
                y
            }
            Row::Ticks(title, keys) => {
                let open = self.opened(title);
                let tall = if open { 25.0 + keys.len().div_ceil(2) as f32 * 16.0 } else { 21.0 };
                if overlaps([x, y, w, tall], view) {
                    let count = format!("{}/{}", keys.iter().filter(|key| world.is(key)).count(), keys.len());
                    card(p, [x, y, w, tall]);
                    head(p, world, view, [x, y, w], title, &count, open);
                    let wide = ((w - 10.0) / 2.0).floor();
                    for (n, key) in keys.iter().copied().enumerate().filter(|_| open) {
                        let rect = [x + 5.0 + (n % 2) as f32 * wide, y + 21.0 + (n / 2) as f32 * 16.0, wide, 15.0];
                        if !overlaps(rect, view) {
                            continue;
                        }
                        let (on, lit) = (world.is(key), p.hover(rect));
                        p.framed([rect[0] + 3.0, rect[1] + 3.0, 9.0, 9.0], if lit { paint::ORANGE } else { paint::OFF_EDGE }, paint::DEEP);
                        if on {
                            p.draw.fill([rect[0] + 5.0, rect[1] + 5.0, 5.0, 5.0], 0xFF45_C95A);
                        }
                        let label = p.fit(&world.say(&format!("option.hql.{key}")), wide - 20.0);
                        p.text(&label, rect[0] + 16.0, rect[1] + 4.0, if on { paint::WHITE } else { paint::FAINT });
                        press(p, view, rect, Action::Set(key, if on { "false" } else { "true" }));
                    }
                }
                y + tall + GAP
            }
            Row::Missing => {
                let open = self.opened(MISSING);
                let left: Vec<_> = hud.board.entries().enumerate().filter(|(_, e)| !e.1).map(|(n, e)| (n, e.0)).collect();
                let tall = if open && !left.is_empty() { 25.0 + left.len().div_ceil(2) as f32 * 16.0 } else { 21.0 };
                if overlaps([x, y, w, tall], view) {
                    card(p, [x, y, w, tall]);
                    head(p, world, view, [x, y, w], MISSING, &left.len().to_string(), open);
                    let wide = ((w - 10.0) / 2.0).floor();
                    for (at, (n, id)) in left.into_iter().enumerate().filter(|_| open) {
                        let rect = [x + 5.0 + (at % 2) as f32 * wide, y + 21.0 + (at / 2) as f32 * 16.0, wide, 15.0];
                        let ink = if p.hover(rect) { paint::ORANGE } else { paint::WHITE };
                        p.text("+", rect[0] + 5.0, rect[1] + 4.0, 0xFF45_C95A);
                        let label = p.fit(&world.say(&format!("hql.board.{id}")), wide - 20.0);
                        p.text(&label, rect[0] + 16.0, rect[1] + 4.0, ink);
                        press(p, view, rect, Action::Board(Change::Flip(n)));
                    }
                }
                y + tall + GAP
            }
            Row::Style => {
                let open = self.opened(STYLE);
                let now = usize::from(hud.clear);
                let tall = if open { 21.0 + STYLES.len() as f32 * 16.0 + 4.0 } else { 21.0 };
                card(p, [x, y, w, tall]);
                head(p, world, view, [x, y, w], STYLE, &world.say(STYLES[now]), open);
                for (n, name) in STYLES.iter().enumerate().filter(|_| open) {
                    button(p, view, [x + 6.0, y + 21.0 + n as f32 * 16.0, w - 12.0, 15.0], &world.say(name), n == now, Action::Set("notif_style", ["0", "1"][n]));
                }
                let y = y + tall + GAP;
                // A bit of world behind the example, for what shows through it.
                let back = [x, y, w, 46.0];
                if overlaps(back, view) {
                    p.draw.fill([x, y, w, 28.0], 0xFF78_A7FF);
                    p.draw.fill([x, y + 28.0, w, 18.0], 0xFF5F_9E3F);
                    p.draw.fill([x, y + 34.0, w, 12.0], 0xFF86_6043);
                    let size = [196.0_f32.min(w - 8.0), 28.0];
                    hud.draw_popup(p.draw, [x + ((w - size[0]) / 2.0).floor(), y + 9.0], size, "Dark Auction", "Dark Auction", &world.say("hql.hud.auction").replace("{}", "05:00"));
                }
                // And a line between that and the popups.
                p.fill([x, y + 53.0, w, 1.0], paint::EDGE);
                y + 61.0
            }            Row::Lines => {
                let control = |p: &mut Painter<'_, Action>, rect: Rect, label: &str, lit: bool, action: Action| button(p, view, rect, label, lit, action);
                crate::board::draw_list(p, world, &hud.board, [x, y, w], &control, &|p, rect, action| press(p, view, rect, action), &|top| overlaps([x, top, w, 16.0], view)) + 2.0
            }
            Row::Presets => {
                let wide = ((w - 4.0) / 3.0).floor();
                for (n, (name, colour)) in PRESETS.iter().map(|(name, _, colour)| (*name, *colour)).chain([("own", options.accent | 0xFF00_0000)]).enumerate() {
                    // The default one comes first; what is kept is its place in the list.
                    let place = if n == paint::VANILLA { 0 } else if n < paint::VANILLA { n + 1 } else { n };
                    let rect = [x + (place % 3) as f32 * (wide + 2.0), y + (place / 3) as f32 * 19.0, wide, 17.0];
                    p.plate(rect, options.theme == n);
                    // Its own colour, whatever the theme is.
                    p.draw.fill([rect[0] + 4.0, rect[1] + 4.0, 9.0, 9.0], colour);
                    let label = p.fit(&world.say(&format!("hql.theme.{name}")), wide - 20.0);
                    p.text(&label, rect[0] + 17.0, rect[1] + 5.0, if options.theme == n { paint::PEACH } else { paint::WHITE });
                    press(p, view, rect, Action::Theme(n));
                }
                y + 19.0 * (PRESETS.len() + 1).div_ceil(3) as f32 + 3.0
            }
            Row::Mixer => {
                let now = Self::mix(options);
                for (which, steps) in [HUES, STRENGTHS].into_iter().enumerate() {
                    let bar = [x + 2.0, y + 3.0 + which as f32 * 20.0, w - 4.0, 12.0];
                    self.mixer[which] = bar;
                    let each = bar[2] / steps as f32;
                    for n in 0..steps {
                        let colour = if which == 0 { mixed(n, STRENGTHS - 1) } else { mixed(now[0], n) };
                        let (from, to) = ((n as f32 * each).floor(), ((n + 1) as f32 * each).floor());
                        p.draw.fill([bar[0] + from, bar[1], to - from, bar[3]], colour);
                    }
                    let at = bar[0] + ((now[which] as f32 + 0.5) * each).floor() - 2.0;
                    p.draw.fill([at, bar[1] - 2.0, 4.0, bar[3] + 4.0], 0xFF00_0000);
                    p.draw.fill([at + 1.0, bar[1] - 1.0, 2.0, bar[3] + 2.0], paint::WHITE);
                    press(p, view, bar, Action::Mixer(which));
                }
                y + 42.0
            }
        }
    }
}
