//! `config/Configs.kt` (`config/bedrock-miner.json`). Comments and shown names are translation keys.
use std::cell::RefCell;

use crate::malilib::config::ConfigFile;
use crate::malilib::json::Json;
use crate::malilib::options::{KeySettings, Kind, Opt};
use crate::{auto_miner, flow, mc};

const FILE: &str = "config/bedrock-miner.json";

const fn opt(section: &'static str, name: &'static str, pretty: &'static str, comment: &'static str, kind: Kind) -> Opt {
    Opt { name, display: name, comment, pretty, section, hotkey_section: "", kind }
}
const fn toggle(section: &'static str, name: &'static str, pretty: &'static str, comment: &'static str, keys: &'static str) -> Opt {
    opt(section, name, pretty, comment, Kind::Nested { def: false, keys, settings: KeySettings::DEFAULT })
}

macro_rules! options {
    ($($id:ident = $e:expr;)*) => { $(pub static $id: Opt = $e;)* };
}

options! {
    ENABLED = toggle("Generic", "toggleEnabled", "Toggle Enabled", "bedrockminer.config.toggle_enabled.comment", "LEFT_ALT,B,M");
    APPROACH_MODE = opt("Generic", "approachMode", "Approach Mode", "bedrockminer.config.approach.comment", Kind::Options { def: "VANILLA_FAST", values: &[
        ("VANILLA_FAST", "bedrockminer.config.approach.vanilla_fast"),
        ("CARPET_ACCURATE", "bedrockminer.config.approach.carpet_accurate"),
        ("VANILLA_ALL_DIRECTION", "bedrockminer.config.approach.vanilla_all_direction"),
    ] });
    OPEN_CONFIG = opt("Generic", "openConfigGui", "Open Config Gui", "bedrockminer.config.opengui.comment", Kind::Hotkey { keys: "LEFT_ALT,B,C", settings: KeySettings::DEFAULT });
    MAX_RETRIES = opt("Generic", "maxRetries", "Max Retries", "bedrockminer.config.max_retries.comment", Kind::Int { def: 2, min: 1, max: 100, slider: false });
    REMOVE_GHOST_BLOCKS = opt("Generic", "removeGhostBlocks", "Remove Ghost Blocks", "bedrockminer.config.remove_ghost_blocks.comment", Kind::Bool(true));
    SKIP_INSTANT_MINE_CHECK = opt("Generic", "skipInstantMineCheck", "Skip Instant Mine Check", "bedrockminer.config.skip_instant_mine_check.comment", Kind::Bool(false));
    WAIT_TICKS = opt("Generic", "waitTicks", "Wait Ticks", "bedrockminer.config.wait_ticks.comment", Kind::Int { def: 20, min: 1, max: 200, slider: false });
    TOOL_PROTECT = opt("Generic", "toolBreakProtection", "Tool Break Protection", "bedrockminer.config.tool_protect.comment", Kind::Bool(true));
    AUTO_EAT = opt("Generic", "autoEat", "Auto Eat", "bedrockminer.config.auto_eat.comment", Kind::Bool(true));
    TOOL_PROTECT_THRESHOLD = opt("Generic", "toolProtectMinDurability", "Tool Protect Min Durability", "bedrockminer.config.tool_protect_threshold.comment", Kind::Int { def: 150, min: 25, max: 600, slider: true });
    SUPPORT_BLOCK = opt("Generic", "supportBlock", "Support Block", "bedrockminer.config.support_block.comment", Kind::State("minecraft:slime_block"));

    BLOCK_LIST = opt("Client", "blockList", "Block List", "bedrockminer.config.blockList.comment", Kind::StringList(&[]));
    // `defaultBedrockName`: the name in the game's language; "Bedrock" in English.
    ALLOW_LIST = opt("Client", "allowList", "Allow List", "bedrockminer.config.allowList.comment", Kind::StringList(&["Bedrock"]));
    LIST_MODE = opt("Client", "blockListMode", "Block List Mode", "bedrockminer.config.alloworblockmode.comment", Kind::Options { def: "BLOCKED", values: MODES });

    SERVER_BLOCK_LIST = opt("Server", "blockList", "Block List", "bedrockminer.config.server.blockList.comment", Kind::StringList(&[]));
    SERVER_ALLOW_LIST = opt("Server", "allowList", "Allow List", "bedrockminer.config.server.allowList.comment", Kind::StringList(&[]));
    SERVER_LIST_MODE = opt("Server", "blockListMode", "Block List Mode", "bedrockminer.config.server.alloworblockmode.comment", Kind::Options { def: "BLOCKED", values: MODES });
    WAIT_LOOK_TICKS = opt("Server", "waitServerTickPlayerEntityTicks", "Wait Server Tick Player Entity Ticks", "bedrockminer.config.server.waitServerTickPlayerEntityTicks.comment", Kind::Int { def: 2, min: 0, max: 100, slider: false });
    NOTE = opt("", "bedrockminer.config.server.note", "", "", Kind::Note);
    NOTE2 = opt("", "bedrockminer.config.server.note2", "", "", Kind::Note);

    AREA_ENABLED = opt("Area", "areaRestrictionEnabled", "Area Restriction Enabled", "bedrockminer.config.area.area_restriction_enabled.comment", Kind::Bool(false));
    AREAS = opt("Area", "restrictMiningArea", "Restrict Mining Area", "bedrockminer.config.area.restrict_mining_area.comment", Kind::StringList(&[]));
    AREA_COLOR = opt("Area", "areaBoxColor", "Area Box Color", "bedrockminer.config.area.area_box_color.comment", Kind::Color("#FF40FF78"));
    AREA_HIDE = opt("Area", "hideAreaBoxBehindBlocks", "Hide Area Box Behind Blocks", "bedrockminer.config.area.hide_area_box_behind_blocks.comment", Kind::Bool(false));
    AREA_LINE_WIDTH = opt("Area", "areaBoxLineWidth", "Area Box Line Width", "bedrockminer.config.area.area_box_line_width.comment", Kind::Float { def: 2.0, min: 0.5, max: 8.0 });

    AUTO_MINE = toggle("AutoMine", "autoMineEnabled", "Auto Mine Enabled", "bedrockminer.config.automine.enabled.comment", "LEFT_ALT,B,A");
    POS1 = opt("AutoMine", "autoMinePos1", "Auto Mine Pos 1", "bedrockminer.config.automine.pos1.comment", Kind::Str(""));
    POS2 = opt("AutoMine", "autoMinePos2", "Auto Mine Pos 2", "bedrockminer.config.automine.pos2.comment", Kind::Str(""));
    TARGET_BLOCKS = opt("AutoMine", "autoMineTargetBlocks", "Auto Mine Target Blocks", "bedrockminer.config.automine.target_blocks.comment", Kind::StringList(&["minecraft:bedrock"]));
    CLEAR_ALL_BLOCKS = opt("AutoMine", "autoMineClearNonTargets", "Auto Mine Clear Non Targets", "bedrockminer.config.automine.clear_all_blocks.comment", Kind::Bool(true));
    SKIP_TOUCHING = opt("AutoMine", "autoMineSkipBlocksTouchingPlayer", "Auto Mine Skip Blocks Touching Player", "bedrockminer.config.automine.skip_blocks_touching_player.comment", Kind::Bool(true));
    SCAN_INTERVAL = opt("AutoMine", "autoMineScanIntervalTicks", "Auto Mine Scan Interval Ticks", "bedrockminer.config.automine.scan_interval.comment", Kind::Int { def: 10, min: 1, max: 200, slider: false });
    MAX_CONCURRENT = opt("AutoMine", "autoMineMaxConcurrent", "Auto Mine Max Concurrent", "bedrockminer.config.automine.max_concurrent.comment", Kind::Int { def: 1, min: 1, max: 20, slider: true });
    LAUNCH_DELAY = opt("AutoMine", "autoMineLaunchDelayTicks", "Auto Mine Launch Delay Ticks", "bedrockminer.config.automine.launch_delay.comment", Kind::Int { def: 2, min: 0, max: 40, slider: true });
    MAX_RANGE = opt("AutoMine", "autoMineMaxRange", "Auto Mine Max Range", "bedrockminer.config.automine.max_range.comment", Kind::Float { def: 3.5, min: 1.0, max: 4.5 });
    FAIL_COOLDOWN = opt("AutoMine", "autoMineFailCooldownTicks", "Auto Mine Fail Cooldown Ticks", "bedrockminer.config.automine.fail_cooldown.comment", Kind::Int { def: 100, min: 1, max: 6000, slider: false });
    SHOW_BOX = opt("AutoMine", "autoMineShowBox", "Auto Mine Show Box", "bedrockminer.config.automine.show_box.comment", Kind::Bool(true));
    BOX_COLOR = opt("AutoMine", "autoMineBoxColor", "Auto Mine Box Color", "bedrockminer.config.automine.box_color.comment", Kind::Color("#FFFF9A1F"));
    BOX_FILL_COLOR = opt("AutoMine", "autoMineBoxFillColor", "Auto Mine Box Fill Color", "bedrockminer.config.automine.box_fill_color.comment", Kind::Color("#30FF9A1F"));
    OVERLAY_WIDTH = opt("AutoMine", "overlayBeamWidth", "Overlay Beam Width", "bedrockminer.config.automine.overlay_line_width.comment", Kind::Float { def: 3.0, min: 1.0, max: 10.0 });
}

const MODES: &[(&str, &str)] =
    &[("BLOCKED", "bedrockminer.config.alloworblockmode.blocked"), ("ALLOWED", "bedrockminer.config.alloworblockmode.allowed")];

pub static GENERIC: [&Opt; 11] = [
    &ENABLED, &APPROACH_MODE, &OPEN_CONFIG, &MAX_RETRIES, &WAIT_TICKS, &SUPPORT_BLOCK, &TOOL_PROTECT, &TOOL_PROTECT_THRESHOLD, &AUTO_EAT,
    &REMOVE_GHOST_BLOCKS, &SKIP_INSTANT_MINE_CHECK,
];
pub static CLIENT: [&Opt; 3] = [&BLOCK_LIST, &ALLOW_LIST, &LIST_MODE];
pub static SERVER_ROWS: [&Opt; 6] = [&WAIT_LOOK_TICKS, &NOTE, &NOTE2, &SERVER_BLOCK_LIST, &SERVER_ALLOW_LIST, &SERVER_LIST_MODE];
pub static AREA: [&Opt; 5] = [&AREA_ENABLED, &AREAS, &AREA_COLOR, &AREA_HIDE, &AREA_LINE_WIDTH];
pub static AUTO: [&Opt; 15] = [
    &AUTO_MINE, &POS1, &POS2, &TARGET_BLOCKS, &CLEAR_ALL_BLOCKS, &SKIP_TOUCHING, &MAX_RANGE, &SCAN_INTERVAL, &MAX_CONCURRENT, &LAUNCH_DELAY,
    &FAIL_COOLDOWN, &SHOW_BOX, &BOX_COLOR, &BOX_FILL_COLOR, &OVERLAY_WIDTH,
];
/// The options with a keybind.
pub static HOTKEYS: [&Opt; 3] = [&ENABLED, &AUTO_MINE, &OPEN_CONFIG];

thread_local! {
    static CONFIG: RefCell<Option<ConfigFile>> = const { RefCell::new(None) };
    /// The values the callbacks last saw (`getLastStringListValue` and so on).
    static SEEN: RefCell<Option<Json>> = const { RefCell::new(None) };
}

/// `f` on the config, read from the file the first time.
pub fn with<R>(f: impl FnOnce(&mut ConfigFile) -> R) -> R {
    CONFIG.with_borrow_mut(|c| f(c.get_or_insert_with(|| ConfigFile::load(FILE))))
}

/// `Configs.load`, whose value callbacks turn on what the file has on (without a world to say so in).
pub fn load() {
    if SEEN.with_borrow(Option::is_some) {
        return;
    }
    let root = with(|c| c.root.clone());
    SEEN.set(Some(root));
    if ENABLED.get() {
        flow::set_enabled();
    } else if AUTO_MINE.get() {
        ENABLED.put(true);
    }
    // There is nobody to tell yet.
    mc::take_messages();
}

impl Opt {
    pub fn get(&'static self) -> bool {
        with(|c| self.bool(c))
    }
    pub fn num(&'static self) -> i64 {
        with(|c| self.int(c))
    }
    pub fn float(&'static self) -> f32 {
        with(|c| self.double(c)) as f32
    }
    pub fn strings(&'static self) -> Vec<String> {
        with(|c| self.list(c))
    }
    pub fn value(&'static self) -> String {
        with(|c| self.string(c).to_string())
    }
    pub fn argb(&'static self) -> u32 {
        with(|c| self.color(c))
    }
    /// `setBooleanValue`.
    pub fn put(&'static self, value: bool) {
        with(|c| self.set_bool(c, value));
        changed();
    }
}

pub fn support_block() -> String {
    with(|c| SUPPORT_BLOCK.state(c).0)
}

/// Runs the value callbacks of the options changed since the last call.
pub fn changed() {
    let Some(seen) = SEEN.with_borrow(Clone::clone) else { return };
    let now = with(|c| (c.root != seen).then(|| c.root.clone()));
    let Some(now) = now else { return };
    let old = ConfigFile::of(seen);
    SEEN.set(Some(now));
    for o in [&BLOCK_LIST, &ALLOW_LIST, &TARGET_BLOCKS] {
        check_list(o, &old, |s| mc::block_from_name(s).is_some(), "bedrockminer.message.invalid_block_name");
    }
    check_list(&AREAS, &old, |s| crate::area::parse(s).is_some(), "bedrockminer.message.invalid_area");
    for o in [&POS1, &POS2] {
        let value = o.value();
        if value != o.string(&old) && !auto_miner::valid_pos(&value) {
            mc::action_bar(mc::tr("bedrockminer.message.automine.invalid_pos", &[&value]));
            with(|c| c.set(o.section, o.name, Json::Str(String::new())));
        }
    }
    let block = support_block();
    let was = SUPPORT_BLOCK.state(&old);
    if block != was.0 && mc::sturdy(&block) == Some(false) {
        with(|c| SUPPORT_BLOCK.set_state(c, &was.0, &was.1));
        mc::action_bar(mc::tr("bedrockminer.message.invalid_support_block", &[]));
    }
    SEEN.set(Some(with(|c| c.root.clone())));
    // `disable` turns Auto Mine off and `onToggled` the mod on: those run their own callbacks.
    let (on, auto) = (ENABLED.get(), AUTO_MINE.get());
    if on != ENABLED.bool(&old) {
        if on { flow::enable() } else { flow::disable() }
    }
    if auto != AUTO_MINE.bool(&old) {
        auto_miner::on_toggled(auto);
    }
}

fn check_list(o: &'static Opt, old: &ConfigFile, valid: impl Fn(&str) -> bool, message: &str) {
    let list = o.strings();
    let was = o.list(old);
    if list != was
        && let Some(bad) = list.iter().find(|s| !s.is_empty() && !valid(s))
    {
        mc::action_bar(mc::tr(message, &[bad]));
        with(|c| o.set_list(c, &was));
    }
}

pub fn save() {
    with(ConfigFile::save_if_dirty);
}
