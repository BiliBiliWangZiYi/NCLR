//! `MiscTweaks` and the callbacks of the tweaks that act on the player each tick.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use mod_api::{ClientHost, CrosshairTarget, EffectCategory, GameMode, Hand, Text};

use crate::flags;
use crate::options::tw;

/// `MiscTweaks.KeybindState`.
#[derive(Default)]
struct Periodic {
    state: bool,
    duration: i32,
    interval: i32,
}

impl Periodic {
    fn run(&mut self, host: &mut dyn ClientHost, key: &str, hold: Option<(i32, i32)>, click: Option<i32>) {
        if let Some((interval, hold_for)) = hold {
            if self.state {
                self.duration += 1;
                if self.duration >= hold_for {
                    self.state = false;
                    let _ = host.set_mapping_down(key, false);
                    self.duration = 0;
                }
            } else {
                self.interval += 1;
                if self.interval >= interval {
                    self.state = true;
                    let _ = host.set_mapping_down(key, true);
                    let _ = host.click_mapping(key);
                    self.interval = 0;
                    self.duration = 0;
                }
            }
        } else if let Some(interval) = click {
            self.interval += 1;
            if self.interval >= interval {
                let _ = host.click_mapping(key);
                self.interval = 0;
                self.duration = 0;
            }
        } else {
            *self = Self::default();
        }
    }
}

#[derive(Default)]
pub struct Ticker {
    fast: Option<bool>,
    attack: Periodic,
    use_: Periodic,
    /// The values of `tweakHoldAttack` and `tweakHoldUse` last acted on.
    hold: [bool; 2],
    potion_timer: i32,
}

/// Set when the death screen opens (`MixinClientPacketListener`, on the combat kill packet).
pub static DIED: AtomicBool = AtomicBool::new(false);

impl Ticker {
    /// `MiscTweaks.onTick`, and `Callbacks.FeatureCallbackHold`.
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        // `placementRestrictionTiedToFast`: however fast placement was changed.
        let fast = flags::tweak(tw::FAST_BLOCK_PLACEMENT);
        if self.fast.replace(fast).is_some_and(|was| was != fast) && flags::bool("placementRestrictionTiedToFast") {
            flags::set_tweak(tw::PLACEMENT_RESTRICTION, fast);
        }
        if host.local_player().is_none() {
            self.attack = Periodic::default();
            self.use_ = Periodic::default();
            self.hold = [false; 2];
            return;
        }
        for (i, (tweak, key)) in [(tw::HOLD_ATTACK, "key.attack"), (tw::HOLD_USE, "key.use")].into_iter().enumerate() {
            let on = flags::tweak(tweak);
            // `MixinMinecraft.handleKeybinds`: held every tick in the game, as a screen lets it go.
            let changed = on != self.hold[i];
            if (on || changed) && host.current_screen().is_none() {
                self.hold[i] = on;
                let _ = host.set_mapping_down(key, on);
                if on && changed {
                    let _ = host.click_mapping(key);
                }
            }
        }
        if host.current_screen().is_none() {
            let int = |name| flags::int(name) as i32;
            let hold = |on, interval, duration| flags::tweak(on).then(|| (int(interval), int(duration)));
            let click = |on, interval| flags::tweak(on).then(|| int(interval));
            let attack_hold = hold(tw::PERIODIC_HOLD_ATTACK, "periodicHoldAttackInterval", "periodicHoldAttackDuration");
            self.attack.run(host, "key.attack", attack_hold, click(tw::PERIODIC_ATTACK, "periodicAttackInterval"));
            let use_hold = hold(tw::PERIODIC_HOLD_USE, "periodicHoldUseInterval", "periodicHoldUseDuration");
            self.use_.run(host, "key.use", use_hold, click(tw::PERIODIC_USE, "periodicUseInterval"));
        } else {
            self.attack = Periodic::default();
            self.use_ = Periodic::default();
        }
        self.potion_warning(host);
        if DIED.swap(false, Ordering::Relaxed) && flags::tweak(tw::PRINT_DEATH_COORDINATES) {
            death_coordinates(host);
        }
    }

    /// `MiscTweaks.doPotionWarnings`.
    fn potion_warning(&mut self, host: &mut dyn ClientHost) {
        if !flags::tweak(tw::POTION_WARNING) {
            return;
        }
        self.potion_timer += 1;
        if self.potion_timer < 100 {
            return;
        }
        self.potion_timer = 0;
        let Some(player) = host.local_player() else { return };
        let effects = host.living(player.entity()).and_then(|l| l.effects(host)).unwrap_or_default();
        let beneficial_only = flags::bool("potionWarningBeneficialOnly");
        let threshold = flags::int("potionWarningThreshold") as i32;
        let mut min = -1;
        let mut count = 0;
        for effect in effects {
            let id = effect.id.id(host);
            let allowed = allowed("potionWarningListType", "potionWarningBlackList", "potionWarningWhiteList", &id);
            let good = !beneficial_only || matches!(effect.id.category(host), Some(EffectCategory::Beneficial));
            if !effect.ambient && good && effect.duration <= threshold && effect.duration >= 0 && allowed {
                count += 1;
                if effect.duration < min || min < 0 {
                    min = effect.duration;
                }
            }
        }
        if count > 0 {
            flags::message(format!(
                "§6!! WARNING - {count} potion effect(s) about to run out in {} seconds !!§r",
                min / 20
            ));
        }
    }
}

/// `MiscUtils.printDeathCoordinates`.
fn death_coordinates(host: &mut dyn ClientHost) {
    let Some(cam) = host.camera_entity() else { return };
    let Some([x, y, z]) = cam.position(host) else { return };
    let dimension = host.dimension();
    let line = format!(
        "§6You died§r @ [§b{}, {}, {}§r] in §a{dimension}",
        x.floor() as i32,
        y.floor() as i32,
        z.floor() as i32
    );
    let coords = format!("{} {} {}", x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let mut text = Text::literal(line);
    text.style.click = Some(mod_api::text::TextClick::SuggestCommand(coords.clone()));
    text.style.hover = Some(mod_api::text::TextHover::Text(Box::new(Text::literal(coords))));
    let _ = host.chat_line(text);
}

/// `UsageRestriction.isAllowed` over a list type and its two lists.
pub fn allowed(list_type: &str, black: &str, white: &str, id: &str) -> bool {
    let listed = |list: std::sync::Arc<Vec<String>>| list.iter().any(|e| e == id || format!("minecraft:{e}") == id);
    match flags::string(list_type).to_lowercase().as_str() {
        "blacklist" => !listed(flags::list(black)),
        "whitelist" => listed(flags::list(white)),
        _ => true,
    }
}

/// The clicks queued since the last client tick. The game takes at most 64 a tick from the queue,
/// and one left in it would act after the key is let go.
static QUEUED: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

pub fn new_tick() {
    QUEUED.iter().for_each(|q| q.store(0, Ordering::Relaxed));
}

fn click(host: &mut dyn ClientHost, which: usize, key: &str, count: i64) {
    for _ in 0..count {
        if QUEUED[which].fetch_add(1, Ordering::Relaxed) >= 64 {
            return;
        }
        let _ = host.click_mapping(key);
    }
}

fn down(host: &dyn ClientHost, key: &str) -> bool {
    matches!(host.mapping(key), Ok(Some(m)) if m.down)
}

/// `EquipmentUtils.isAnyTool`.
fn is_tool(id: &str) -> bool {
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    ["_pickaxe", "_axe", "_hoe", "_shovel"].iter().any(|t| path.contains(t))
        || matches!(path, "shears" | "flint_and_steel" | "fishing_rod" | "brush")
}

fn held_id(host: &dyn ClientHost, hand: Hand) -> Option<String> {
    host.local_held_stack(hand).map(|s| s.item().id(host))
}

/// `PlacementTweaks.canUseFastRightClick`.
fn can_use_fast_right_click(host: &dyn ClientHost) -> bool {
    let item_allowed = |id: Option<String>| {
        id.is_none_or(|id| {
            allowed("fastRightClickListType", "fastRightClickBlackList", "fastRightClickWhiteList", &id)
        })
    };
    if !item_allowed(held_id(host, Hand::Main)) || !item_allowed(held_id(host, Hand::Off)) {
        return false;
    }
    let block = match host.crosshair_target() {
        Some(CrosshairTarget::Block { state, .. }) => host
            .block_state_string(state)
            .map(|s| s.split('[').next().unwrap_or_default().to_string())
            .unwrap_or_else(|| "minecraft:air".into()),
        _ => "minecraft:air".into(),
    };
    allowed("fastRightClickBlockListType", "fastRightClickBlockBlackList", "fastRightClickBlockWhiteList", &block)
}

/// `PlacementTweaks.onTick`, run from the game loop: the fast left and right clicks.
pub fn frame(host: &mut dyn ClientHost) {
    if host.current_screen().is_some() || host.local_player().is_none() || flags::tweak(tw::AREA_SELECTOR) {
        return;
    }
    if flags::tweak(tw::FAST_RIGHT_CLICK) && down(host, "key.use") && can_use_fast_right_click(host) {
        click(host, 1, "key.use", flags::int("fastRightClickCount"));
    }
    if flags::tweak(tw::FAST_LEFT_CLICK) && down(host, "key.attack") {
        let creative = host.local_player().and_then(|p| p.game_mode(host)) == Some(GameMode::Creative);
        if creative
            || flags::bool("fastLeftClickAllowTools")
            || !held_id(host, Hand::Main).is_some_and(|id| is_tool(&id))
        {
            click(host, 0, "key.attack", flags::int("fastLeftClickCount"));
        }
    }
}

/// `InfoUtils` for a restriction's `...Warn` setting.
fn warn(option: &str, message: &str) {
    match flags::string(option).to_lowercase().as_str() {
        "disabled" => {}
        _ => flags::message(message.to_string()),
    }
}

/// `MiscTweaks.isEntityAllowedByAttackingRestriction`.
pub fn entity_allowed(host: &dyn ClientHost, entity: mod_api::EntityRef) -> bool {
    if !flags::tweak(tw::ENTITY_TYPE_ATTACK_RESTRICTION) {
        return true;
    }
    let Some(id) = entity.kind(host).map(|k| k.id(host)) else { return true };
    let ok = allowed(
        "entityTypeAttackRestrictionListType",
        "entityTypeAttackRestrictionBlackList",
        "entityTypeAttackRestrictionWhiteList",
        &id,
    );
    if !ok {
        warn("entityTypeAttackRestrictionWarn", "§6Entity attack prevented by Entity Type Attack Restriction tweak");
    }
    ok
}

/// `PlacementTweaks.isPositionAllowedByBreakingRestriction`, its block type part.
pub fn block_break_allowed(host: &dyn ClientHost) -> bool {
    if !flags::tweak(tw::BLOCK_TYPE_BREAK_RESTRICTION) {
        return true;
    }
    let Some(CrosshairTarget::Block { state, .. }) = host.crosshair_target() else { return true };
    let Some(state) = host.block_state_string(state) else { return true };
    let ok = allowed(
        "blockTypeBreakRestrictionListType",
        "blockTypeBreakRestrictionBlackList",
        "blockTypeBreakRestrictionWhiteList",
        state.split('[').next().unwrap_or_default(),
    );
    if !ok {
        warn("blockTypeBreakRestrictionWarn", "§6Block breaking prevented by Block Type Break Restriction tweak");
    }
    ok
}
