//! `com.redlimerl.detailab.events.DurabilityNotificationHandler`: watches the worn armor's
//! durability each client tick and warns (sound, toast, visual queue) when it crosses a threshold.

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, EquipmentSlot, ItemStack, ModToast, SoundPlay, SoundSource, Text};

use crate::config::config_enum_type::DurabilityThreshold;
use crate::detail_armor_bar::{self, get_config};
use crate::loaders::platform;
use crate::mc::{self, Player};

#[derive(Clone, Copy, Debug)]
pub struct VisualWarning {
    slot: EquipmentSlot,
    threshold: DurabilityThreshold,
    sequence: i64,
}

impl VisualWarning {
    pub fn get_slot(&self) -> EquipmentSlot {
        self.slot
    }
    pub fn get_threshold(&self) -> DurabilityThreshold {
        self.threshold
    }
    pub fn get_sequence(&self) -> i64 {
        self.sequence
    }
}

const ARMOR_SLOTS: [EquipmentSlot; 4] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];

struct State {
    triggered_thresholds: HashMap<EquipmentSlot, HashMap<DurabilityThreshold, bool>>,
    last_slot_warning_times: HashMap<EquipmentSlot, HashMap<DurabilityThreshold, i64>>,
    last_known_items: HashMap<EquipmentSlot, Option<ItemStack>>,
    last_warning_times: HashMap<DurabilityThreshold, i64>,
    pending_visual_warnings: VecDeque<VisualWarning>,
    current_warning_level: Option<DurabilityThreshold>,
    current_warning_slot: Option<EquipmentSlot>,
    warning_sequence: i64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    let mut s = State {
        triggered_thresholds: HashMap::new(),
        last_slot_warning_times: HashMap::new(),
        last_known_items: HashMap::new(),
        last_warning_times: HashMap::new(),
        pending_visual_warnings: VecDeque::new(),
        current_warning_level: None,
        current_warning_slot: None,
        warning_sequence: 0,
    };
    for slot in ARMOR_SLOTS {
        s.triggered_thresholds.insert(slot, HashMap::new());
        s.last_slot_warning_times.insert(slot, HashMap::new());
        s.last_known_items.insert(slot, None);
    }
    for threshold in DurabilityThreshold::VALUES {
        s.last_warning_times.insert(threshold, 0);
    }
    Mutex::new(s)
});

pub fn register() {
    platform::register_client_tick(|client| {
        if !get_config().get_options().toggle_durability_notifications {
            return;
        }
        let Some(player) = Player::local(client) else { return };
        check_armor_durability(&player, client);
    });
}

fn check_armor_durability(player: &Player, client: &dyn ClientHost) {
    for slot in ARMOR_SLOTS {
        let current_item = player.get_item_by_slot(slot);
        {
            let mut s = STATE.lock().unwrap();
            let last_item = s.last_known_items.get(&slot).cloned().flatten();
            if !mc::is_same_item(current_item.as_ref(), last_item.as_ref()) || current_item.is_none() != last_item.is_none() {
                reset_thresholds_for_slot(&mut s, slot);
                s.last_known_items.insert(slot, current_item.clone());
            }
        }
        let Some(item) = current_item else { continue };
        let max_damage = mc::max_damage(client, &item);
        if max_damage == 0 {
            continue;
        }
        let mut durability_percent = 1.0 - mc::damage_value(&item) as f32 / max_damage as f32;
        durability_percent *= 100.0;
        let active_threshold = get_most_severe_enabled_threshold(durability_percent);
        reset_recovered_thresholds(slot, durability_percent);
        if let Some(threshold) = active_threshold {
            check_threshold(slot, &item, durability_percent, threshold, client);
        }
    }
}

fn check_threshold(slot: EquipmentSlot, item: &ItemStack, durability_percent: f32, threshold: DurabilityThreshold, client: &dyn ClientHost) {
    let repeated = get_config().get_options().toggle_repeated_durability_notifications;
    let already_triggered = STATE.lock().unwrap().triggered_thresholds[&slot].get(&threshold).copied().unwrap_or(false);
    if !already_triggered || repeated {
        if already_triggered && repeated {
            let last_notification = get_last_warning_time_for_slot(slot, threshold);
            if detail_armor_bar::get_ticks() - last_notification < 100 {
                return;
            }
        }
        trigger_notification(slot, item, threshold, durability_percent, client);
        STATE.lock().unwrap().triggered_thresholds.get_mut(&slot).unwrap().insert(threshold, true);
    }
}

fn get_most_severe_enabled_threshold(durability_percent: f32) -> Option<DurabilityThreshold> {
    let mut result = None;
    for threshold in DurabilityThreshold::VALUES {
        if is_threshold_enabled(threshold) && durability_percent <= threshold.get_percentage() as f32 {
            result = Some(threshold);
        }
    }
    result
}

fn reset_recovered_thresholds(slot: EquipmentSlot, durability_percent: f32) {
    let mut s = STATE.lock().unwrap();
    let slot_thresholds = s.triggered_thresholds.get_mut(&slot).unwrap();
    for threshold in DurabilityThreshold::VALUES {
        if durability_percent > threshold.get_percentage() as f32 && slot_thresholds.get(&threshold).copied().unwrap_or(false) {
            slot_thresholds.insert(threshold, false);
        }
    }
}

fn is_threshold_enabled(threshold: DurabilityThreshold) -> bool {
    let o = get_config();
    let o = o.get_options();
    match threshold {
        DurabilityThreshold::Half => o.toggle_threshold50,
        DurabilityThreshold::Quarter => o.toggle_threshold25,
        DurabilityThreshold::Low => o.toggle_threshold10,
        DurabilityThreshold::Critical => o.toggle_threshold5,
    }
}

pub fn get_last_warning_time(threshold: DurabilityThreshold) -> i64 {
    STATE.lock().unwrap().last_warning_times.get(&threshold).copied().unwrap_or(0)
}

pub fn get_last_warning_time_for_slot(slot: EquipmentSlot, threshold: DurabilityThreshold) -> i64 {
    let s = STATE.lock().unwrap();
    s.last_slot_warning_times.get(&slot).and_then(|m| m.get(&threshold)).copied().unwrap_or(0)
}

pub fn poll_visual_warning() -> Option<VisualWarning> {
    STATE.lock().unwrap().pending_visual_warnings.pop_front()
}

pub fn get_current_warning_level() -> Option<DurabilityThreshold> {
    STATE.lock().unwrap().current_warning_level
}

pub fn get_current_warning_slot() -> Option<EquipmentSlot> {
    STATE.lock().unwrap().current_warning_slot
}

pub fn clear_current_warning_level() {
    let mut s = STATE.lock().unwrap();
    s.current_warning_level = None;
    s.current_warning_slot = None;
}

fn trigger_notification(slot: EquipmentSlot, item: &ItemStack, threshold: DurabilityThreshold, durability_percent: f32, client: &dyn ClientHost) {
    let current_tick = detail_armor_bar::get_ticks();
    {
        let mut s = STATE.lock().unwrap();
        s.last_warning_times.insert(threshold, current_tick);
        s.last_slot_warning_times.get_mut(&slot).unwrap().insert(threshold, current_tick);
        s.current_warning_level = Some(threshold);
        s.current_warning_slot = Some(slot);
        s.warning_sequence += 1;
        let sequence = s.warning_sequence;
        s.pending_visual_warnings.push_back(VisualWarning { slot, threshold, sequence });
    }
    let options = get_config().get_options().clone();
    if options.toggle_durability_sound_notification {
        if let Some(pos) = client.local_player().and_then(|p| p.entity().position(client)) {
            let sound = match threshold {
                DurabilityThreshold::Critical => "minecraft:block.anvil.land",
                DurabilityThreshold::Low => "minecraft:block.note_block.bass",
                DurabilityThreshold::Quarter => "minecraft:block.note_block.pling",
                DurabilityThreshold::Half => "minecraft:block.note_block.hat",
            };
            let volume = match threshold {
                DurabilityThreshold::Critical => 0.5,
                DurabilityThreshold::Low => 0.4,
                DurabilityThreshold::Quarter => 0.3,
                DurabilityThreshold::Half => 0.2,
            };
            // `client.level.playSound(player, player.blockPosition(), sound, PLAYERS, volume, 1.0f)`:
            // at the centre of the player's block.
            let block = [pos[0].floor() + 0.5, pos[1].floor() + 0.5, pos[2].floor() + 0.5];
            let mut play = SoundPlay::at(sound, SoundSource::Players, block);
            play.volume = volume;
            play.pitch = 1.0;
            let _ = client.play_local_sound(&play, 0);
        }
    }
    if options.toggle_durability_toast_notification {
        let item_name = mc::hover_name(client, item);
        let durability_remaining = durability_percent as i32;
        let title = match threshold {
            DurabilityThreshold::Critical => Text::translate("notification.detailarmorbar.durability.critical.title", Vec::new()),
            DurabilityThreshold::Low => Text::translate("notification.detailarmorbar.durability.low.title", Vec::new()),
            DurabilityThreshold::Quarter => Text::translate("notification.detailarmorbar.durability.quarter.title", Vec::new()),
            DurabilityThreshold::Half => Text::translate("notification.detailarmorbar.durability.half.title", Vec::new()),
        };
        let description = Text::translate(
            "notification.detailarmorbar.durability.description",
            vec![item_name, Text::literal(durability_remaining.to_string())],
        );
        // `SystemToast.addOrUpdate(toastManager, SystemToastId.PERIODIC_NOTIFICATION, title, description)`:
        // PERIODIC_NOTIFICATION shows for 10000 ms and is updated in place.
        let toast = ModToast::new(title).description(description).display_time(10_000).token("periodic_notification");
        let _ = client.add_toast(toast);
    }
}

fn reset_thresholds_for_slot(s: &mut State, slot: EquipmentSlot) {
    if let Some(slot_thresholds) = s.triggered_thresholds.get_mut(&slot) {
        slot_thresholds.clear();
    }
}

pub fn reset_all() {
    let mut s = STATE.lock().unwrap();
    for slot in ARMOR_SLOTS {
        reset_thresholds_for_slot(&mut s, slot);
        s.last_slot_warning_times.get_mut(&slot).unwrap().clear();
        s.last_known_items.insert(slot, None);
    }
    for threshold in DurabilityThreshold::VALUES {
        s.last_warning_times.insert(threshold, 0);
    }
    s.current_warning_level = None;
    s.current_warning_slot = None;
    s.pending_visual_warnings.clear();
    s.warning_sequence = 0;
}
