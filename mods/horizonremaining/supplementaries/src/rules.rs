//! Pure domain rules for Supplementaries (`supplementaries`).
//!
//! Zero Horizon types; unit-tested standalone in `tests/logic`.
//! Constants match Supplementaries `1.21.1-4.0.2-neoforge.jar` (`CommonConfigs`,
//! `BambooSpikesBlockTile`, `hourglass_dusts/*.json`, `flute_songs/*.json`).

use std::f64::consts::PI;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "supplementaries";

/// Port version reported by `/supplementaries info`.
pub const PORT_VERSION: &str = "0.1.0-alpha.1";

// ── Exact Supplementaries 1.21.1-4.0.2 Constants ─────────────────────────────

pub const BELLOWS_BASE_PERIOD: i32 = 78;
pub const BELLOWS_POWER_SCALING: i32 = 3;
pub const BELLOWS_BASE_VEL_SCALING: f64 = 5.0;
pub const BELLOWS_MAX_VEL: f64 = 2.0;
pub const BELLOWS_RANGE: i32 = 5;

pub const SPRING_LAUNCHER_VEL: f64 = 1.5;
pub const SPRING_LAUNCHER_FALL_HEIGHT: f64 = 5.0;

pub const SPIKES_MAX_CHARGES: u32 = 16;
pub const SPIKES_POTION_MULTIPLIER: f32 = 0.1;
pub const SPIKES_COOLDOWN_TICKS: u64 = 20;

pub const SPEAKER_RANGE: i32 = 64;
pub const SPEAKER_MAX_TEXT: usize = 32;

pub const ENDERMAN_HEAD_TICKS_PER_POWER: u32 = 15;
pub const PULLEY_PULL_INTERVAL: u32 = 4;
pub const ROPE_ARROW_CAPACITY: u32 = 32;

pub const BOMB_RADIUS: f32 = 2.0;
pub const BOMB_BLUE_RADIUS: f32 = 3.0;
pub const BOMB_BLUE_SPLIT_COUNT: usize = 5;
pub const BOMB_BLUE_BABY_RADIUS: f32 = 1.2;
pub const BOMB_BLUE_BABY_FIRE_SECS: u32 = 5;
pub const BOMB_COOLDOWN_TICKS: u32 = 20;

pub const BUBBLE_BLOWER_MAX_CHARGES: u32 = 200;
pub const BUBBLE_BLOWER_STASIS_COST: u32 = 5;
pub const BUBBLE_LIFETIME_TICKS: u64 = 1200;

pub const FLUTE_RADIUS: i32 = 64;
pub const FLUTE_BOUND_DISTANCE: i32 = 64;
pub const FLUTE_SONG_COUNT: usize = 36;

pub const QUIVER_SLOTS: usize = 6;
pub const LUNCH_BASKET_SLOTS: usize = 6;

pub const SLINGSHOT_CHARGE_TICKS: u32 = 20;
pub const SLINGSHOT_RANGE_MULT: f64 = 1.0;
pub const SLINGSHOT_STASIS_DECEL: f64 = 0.9625;

pub const DEFAULT_GLOBE_SEED: u64 = 0x5EED_C0DE_5099_1E47;

/// Check whether `id` is a valid lowercase namespaced/path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

// ── Hourglass ────────────────────────────────────────────────────────────────

/// An hourglass dust profile matching `data/supplementaries/hourglass_dusts/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HourglassDust {
    pub id: &'static str,
    pub duration_ticks: u32,
    pub light_level: u8,
}

/// Complete catalog of Supplementaries' 12 hourglass dust entries.
pub const HOURGLASS_DUSTS: &[HourglassDust] = &[
    HourglassDust { id: "minecraft:sugar", duration_ticks: 40, light_level: 0 },
    HourglassDust { id: "supplementaries:sugar_cube", duration_ticks: 40, light_level: 0 },
    HourglassDust { id: "minecraft:sand", duration_ticks: 70, light_level: 0 },
    HourglassDust { id: "minecraft:red_sand", duration_ticks: 70, light_level: 0 },
    HourglassDust { id: "supplementaries:ash", duration_ticks: 95, light_level: 0 },
    HourglassDust { id: "minecraft:white_concrete_powder", duration_ticks: 105, light_level: 0 },
    HourglassDust { id: "minecraft:gunpowder", duration_ticks: 150, light_level: 0 },
    HourglassDust { id: "minecraft:glowstone_dust", duration_ticks: 190, light_level: 10 },
    HourglassDust { id: "minecraft:soul_sand", duration_ticks: 211, light_level: 0 },
    HourglassDust { id: "minecraft:blaze_powder", duration_ticks: 277, light_level: 6 },
    HourglassDust { id: "minecraft:redstone", duration_ticks: 400, light_level: 4 },
    HourglassDust { id: "minecraft:slime_ball", duration_ticks: 1750, light_level: 0 },
    HourglassDust { id: "minecraft:slime_block", duration_ticks: 1750, light_level: 0 },
    HourglassDust { id: "minecraft:honey_block", duration_ticks: 2000, light_level: 0 },
];

/// Look up an hourglass dust entry by exact item ID (or concrete powder suffix).
pub fn lookup_hourglass_dust(item_id: &str) -> Option<HourglassDust> {
    if let Some(d) = HOURGLASS_DUSTS.iter().copied().find(|d| d.id == item_id) {
        return Some(d);
    }
    if item_id.ends_with("_concrete_powder") {
        return Some(HourglassDust {
            id: "minecraft:white_concrete_powder",
            duration_ticks: 105,
            light_level: 0,
        });
    }
    None
}

/// Stateful hourglass simulation (matches `HourGlassBlockTile`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HourglassState {
    pub dust_id: Option<&'static str>,
    pub total_ticks: u32,
    pub remaining_ticks: u32,
    pub light_level: u8,
    pub inverted: bool,
}

impl Default for HourglassState {
    fn default() -> Self {
        Self {
            dust_id: None,
            total_ticks: 0,
            remaining_ticks: 0,
            light_level: 0,
            inverted: false,
        }
    }
}

impl HourglassState {
    /// Fill the hourglass with a valid dust item. Returns `false` for invalid dust.
    pub fn fill(&mut self, item_id: &str) -> bool {
        let Some(dust) = lookup_hourglass_dust(item_id) else {
            return false;
        };
        self.dust_id = Some(dust.id);
        self.total_ticks = dust.duration_ticks;
        self.remaining_ticks = dust.duration_ticks;
        self.light_level = dust.light_level;
        true
    }

    /// Empty the hourglass and return the previous dust ID, if any.
    pub fn clear(&mut self) -> Option<&'static str> {
        let prev = self.dust_id.take();
        self.total_ticks = 0;
        self.remaining_ticks = 0;
        self.light_level = 0;
        prev
    }

    /// Flip the hourglass so elapsed sand becomes remaining sand.
    pub fn flip(&mut self) {
        self.inverted = !self.inverted;
        if self.total_ticks > 0 {
            self.remaining_ticks = self.total_ticks.saturating_sub(self.remaining_ticks);
        }
    }

    /// Advance by one server tick. Returns `true` on the exact tick the sand finishes draining.
    pub fn tick(&mut self) -> bool {
        if self.total_ticks == 0 || self.remaining_ticks == 0 {
            return false;
        }
        self.remaining_ticks -= 1;
        self.remaining_ticks == 0
    }

    /// Progress from 0.0 (full) to 1.0 (empty).
    pub fn progress(&self) -> f32 {
        if self.total_ticks == 0 {
            return 0.0;
        }
        1.0 - (self.remaining_ticks as f32 / self.total_ticks as f32)
    }

    /// Comparator redstone signal (0..=15) proportional to remaining dust.
    pub fn comparator_output(&self) -> u8 {
        if self.total_ticks == 0 {
            return 0;
        }
        let ratio = self.remaining_ticks as f32 / self.total_ticks as f32;
        (ratio * 15.0).round().clamp(0.0, 15.0) as u8
    }
}

// ── Bellows ──────────────────────────────────────────────────────────────────

/// Compute bellows oscillation period in ticks for redstone power `1..=15`.
/// Power 0 means unpowered (`None`).
pub fn bellows_period(redstone_power: u8) -> Option<i32> {
    if redstone_power == 0 {
        return None;
    }
    let p = redstone_power.min(15) as i32;
    Some((BELLOWS_BASE_PERIOD - (p - 1) * BELLOWS_POWER_SCALING).max(1))
}

/// Whether the bellows is currently on its air-pushing half-cycle.
/// Matches `sin(2 * PI * ticks / period) < 0`.
pub fn bellows_is_pushing_air(ticks: u64, redstone_power: u8) -> bool {
    let Some(period) = bellows_period(redstone_power) else {
        return false;
    };
    let phase = (2.0 * PI * (ticks as f64)) / (period as f64);
    phase.sin() < 0.0
}

/// Compute entity push velocity at `distance` blocks in front of the bellows.
pub fn bellows_push_velocity(distance: f64, redstone_power: u8) -> f64 {
    let Some(period) = bellows_period(redstone_power) else {
        return 0.0;
    };
    let range = BELLOWS_RANGE as f64;
    if distance < 0.0 || distance >= range {
        return 0.0;
    }
    let base_vel = BELLOWS_BASE_VEL_SCALING / (period as f64);
    (base_vel * ((range - distance) / range)).clamp(0.0, BELLOWS_MAX_VEL)
}

/// Extra furnace cook ticks granted per bellows pulse based on redstone power.
pub fn bellows_furnace_speed_bonus(redstone_power: u8) -> u32 {
    if redstone_power == 0 {
        0
    } else {
        1 + (redstone_power.min(15) as u32 / 3)
    }
}

// ── Spring Launcher ──────────────────────────────────────────────────────────

/// Launch velocity vector for a facing direction (default upward).
pub fn spring_launcher_velocity(facing: Facing) -> [f64; 3] {
    match facing {
        Facing::Up => [0.0, SPRING_LAUNCHER_VEL, 0.0],
        Facing::Down => [0.0, -SPRING_LAUNCHER_VEL, 0.0],
        Facing::North => [0.0, 0.35, -SPRING_LAUNCHER_VEL],
        Facing::South => [0.0, 0.35, SPRING_LAUNCHER_VEL],
        Facing::West => [-SPRING_LAUNCHER_VEL, 0.35, 0.0],
        Facing::East => [SPRING_LAUNCHER_VEL, 0.35, 0.0],
    }
}

/// Whether a falling entity triggers automatic spring launch.
pub fn spring_should_auto_launch(fall_distance: f64) -> bool {
    fall_distance >= SPRING_LAUNCHER_FALL_HEIGHT
}

// ── Bamboo Spikes ────────────────────────────────────────────────────────────

/// Persistent state of a Bamboo Spikes block entity.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BambooSpikesState {
    pub potion_id: Option<String>,
    pub charges: u32,
    pub last_ticked: u64,
}

impl BambooSpikesState {
    pub fn is_tipped(&self) -> bool {
        self.potion_id.is_some() && self.charges > 0
    }

    pub fn is_on_cooldown(&self, game_time: u64) -> bool {
        self.last_ticked != 0 && game_time.saturating_sub(self.last_ticked) < SPIKES_COOLDOWN_TICKS
    }

    /// Dip a potion onto the spikes; fills to `SPIKES_MAX_CHARGES` (16).
    pub fn apply_potion(&mut self, potion_id: impl Into<String>) -> bool {
        let id = potion_id.into();
        if id.is_empty() {
            return false;
        }
        self.potion_id = Some(id);
        self.charges = SPIKES_MAX_CHARGES;
        true
    }

    /// Attempt to consume one potion charge if off cooldown.
    pub fn consume_charge(&mut self, game_time: u64) -> bool {
        if !self.is_tipped() || self.is_on_cooldown(game_time) {
            return false;
        }
        self.last_ticked = game_time;
        self.charges = self.charges.saturating_sub(1);
        if self.charges == 0 {
            self.potion_id = None;
        }
        true
    }

    /// Damage dealt by spikes: base 1.0 when walking, 3.0 when falling fast or hurt-triggering.
    pub fn damage_amount(is_falling: bool, is_sneaking: bool) -> f32 {
        if is_falling {
            3.0
        } else if is_sneaking {
            0.0
        } else {
            1.0
        }
    }

    /// Tipped potion duration scaled by `POTION_MULTIPLIER` (0.1).
    pub fn scaled_effect_duration(base_ticks: u32) -> u32 {
        ((base_ticks as f32) * SPIKES_POTION_MULTIPLIER).round().max(1.0) as u32
    }
}

// ── Clock Block ──────────────────────────────────────────────────────────────

/// Decoded Minecraft wall-clock time from `day_time`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockReading {
    pub day_ticks: u64,
    pub hour: u8,
    pub minute: u8,
    pub comparator: u8,
    pub is_chime_tick: bool,
}

/// Convert Minecraft `day_time` (where 0 = 06:00, 24000 = full day) to a `ClockReading`.
pub fn read_clock(day_time: u64) -> ClockReading {
    let day_ticks = day_time % 24_000;
    let shifted = (day_ticks + 6_000) % 24_000;
    let hour = (shifted / 1_000) as u8;
    let minute = (((shifted % 1_000) * 60) / 1_000) as u8;
    // Matches ClockBlockTile.java: Mth.clamp(dayTime / 1500, 0, 15)
    let comparator = (day_ticks / 1_500).min(15) as u8;
    let is_chime_tick = day_ticks % 1_000 == 0;
    ClockReading { day_ticks, hour, minute, comparator, is_chime_tick }
}

/// Format a `ClockReading` as `"HH:MM"`.
pub fn format_clock(reading: ClockReading) -> String {
    format!("{:02}:{:02}", reading.hour, reading.minute)
}

// ── Speaker Block ────────────────────────────────────────────────────────────

/// Clamp and sanitize a speaker block message to `SPEAKER_MAX_TEXT` (32) chars.
pub fn sanitize_speaker_message(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Hello!".to_string();
    }
    trimmed.chars().take(SPEAKER_MAX_TEXT).collect()
}

/// Check whether a listener at `listener` is within `range` blocks of `speaker`.
pub fn speaker_in_range(speaker: [i32; 3], listener: [f64; 3], range: i32) -> bool {
    let dx = listener[0] - (speaker[0] as f64 + 0.5);
    let dy = listener[1] - (speaker[1] as f64 + 0.5);
    let dz = listener[2] - (speaker[2] as f64 + 0.5);
    let r = range.max(0) as f64;
    dx * dx + dy * dy + dz * dz <= r * r
}

// ── Facing / Turn Table / Wrench ─────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Facing {
    North,
    East,
    South,
    West,
    Up,
    Down,
}

impl Facing {
    pub fn rotate_cw(self) -> Self {
        match self {
            Facing::North => Facing::East,
            Facing::East => Facing::South,
            Facing::South => Facing::West,
            Facing::West => Facing::North,
            other => other,
        }
    }

    pub fn rotate_ccw(self) -> Self {
        match self {
            Facing::North => Facing::West,
            Facing::West => Facing::South,
            Facing::South => Facing::East,
            Facing::East => Facing::North,
            other => other,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            Facing::East => Facing::West,
            Facing::West => Facing::East,
            Facing::Up => Facing::Down,
            Facing::Down => Facing::Up,
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "north" => Some(Facing::North),
            "east" => Some(Facing::East),
            "south" => Some(Facing::South),
            "west" => Some(Facing::West),
            "up" => Some(Facing::Up),
            "down" => Some(Facing::Down),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Facing::North => "north",
            Facing::East => "east",
            Facing::South => "south",
            Facing::West => "west",
            Facing::Up => "up",
            Facing::Down => "down",
        }
    }
}

/// Rotate a facing string inside a Minecraft block state ID if it contains `facing=<dir>`.
pub fn rotate_block_state_facing(state_str: &str, ccw: bool) -> Option<String> {
    for dir in ["north", "east", "south", "west"] {
        let needle = format!("facing={dir}");
        if state_str.contains(&needle) {
            let f = Facing::from_name(dir)?;
            let next = if ccw { f.rotate_ccw() } else { f.rotate_cw() };
            return Some(state_str.replace(&needle, &format!("facing={}", next.as_str())));
        }
    }
    None
}

/// Replace `key=<old>` inside a serialized Minecraft block state string (`ns:id[k=v,...]`).
/// Returns `None` if `state_str` has no bracketed property list or does not contain `key`.
pub fn with_state_property(state_str: &str, key: &str, new_value: &str) -> Option<String> {
    let open = state_str.find('[')?;
    let close = state_str.rfind(']')?;
    if close <= open {
        return None;
    }
    let prefix = &state_str[..=open];
    let suffix = &state_str[close..];
    let inner = &state_str[open + 1..close];
    let mut found = false;
    let parts: Vec<String> = inner
        .split(',')
        .map(|pair| {
            if let Some((k, _)) = pair.split_once('=')
                && k.trim() == key
            {
                found = true;
                format!("{key}={new_value}")
            } else {
                pair.to_string()
            }
        })
        .collect();
    if !found {
        return None;
    }
    Some(format!("{prefix}{}{suffix}", parts.join(",")))
}

/// Check whether a block ID represents replaceable air (`air`, `cave_air`, or `void_air`).
pub fn is_air_block_id(id: &str) -> bool {
    matches!(id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

// ── Soap Cleaning ────────────────────────────────────────────────────────────

/// Clean oxidized/waxed copper blocks or dirty Supplementaries blocks with soap.
pub fn soap_clean_target(block_id: &str) -> Option<&'static str> {
    match block_id {
        "minecraft:waxed_copper_block" => Some("minecraft:copper_block"),
        "minecraft:waxed_exposed_copper" => Some("minecraft:exposed_copper"),
        "minecraft:waxed_weathered_copper" => Some("minecraft:weathered_copper"),
        "minecraft:waxed_oxidized_copper" => Some("minecraft:oxidized_copper"),
        "minecraft:oxidized_copper" => Some("minecraft:weathered_copper"),
        "minecraft:weathered_copper" => Some("minecraft:exposed_copper"),
        "minecraft:exposed_copper" => Some("minecraft:copper_block"),
        "minecraft:oxidized_cut_copper" => Some("minecraft:weathered_cut_copper"),
        "minecraft:weathered_cut_copper" => Some("minecraft:exposed_cut_copper"),
        "minecraft:exposed_cut_copper" => Some("minecraft:cut_copper"),
        "supplementaries:ash" => Some("minecraft:air"),
        "supplementaries:globe_sepia" => Some("supplementaries:globe"),
        _ => None,
    }
}

// ── Bomb & Blue Bomb ─────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BombKind {
    Normal,
    Blue,
}

impl BombKind {
    pub fn radius(self) -> f32 {
        match self {
            BombKind::Normal => BOMB_RADIUS,
            BombKind::Blue => BOMB_BLUE_RADIUS,
        }
    }

    pub fn split_count(self) -> usize {
        match self {
            BombKind::Normal => 0,
            BombKind::Blue => BOMB_BLUE_SPLIT_COUNT,
        }
    }

    pub fn baby_radius(self) -> f32 {
        match self {
            BombKind::Normal => 0.0,
            BombKind::Blue => BOMB_BLUE_BABY_RADIUS,
        }
    }
}

/// Deterministic radial scatter offsets for a blue bomb's `BOMB_BLUE_SPLIT_COUNT` baby bombs.
pub fn blue_bomb_scatter_offsets(spread: f64) -> Vec<[f64; 3]> {
    (0..BOMB_BLUE_SPLIT_COUNT)
        .map(|i| {
            let angle = (2.0 * PI * i as f64) / (BOMB_BLUE_SPLIT_COUNT as f64);
            [angle.cos() * spread, 0.35, angle.sin() * spread]
        })
        .collect()
}

// ── Pulley & Rope ────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PulleyState {
    pub rope_count: u32,
}

impl PulleyState {
    pub const MAX_ROPE: u32 = 64;

    pub fn add_rope(&mut self, amount: u32) -> u32 {
        let space = Self::MAX_ROPE.saturating_sub(self.rope_count);
        let added = amount.min(space);
        self.rope_count += added;
        added
    }

    pub fn take_rope(&mut self) -> bool {
        if self.rope_count == 0 {
            return false;
        }
        self.rope_count -= 1;
        true
    }
}

// ── Lock Block / Key / Safe ──────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockState {
    pub key_name: Option<String>,
    pub unlocked: bool,
}

impl LockState {
    /// Attempt to unlock using a key named `key_label`.
    /// Empty lock accepts and binds the first non-empty key.
    pub fn interact_with_key(&mut self, key_label: &str) -> bool {
        if key_label.is_empty() {
            return false;
        }
        match &self.key_name {
            None => {
                self.key_name = Some(key_label.to_string());
                self.unlocked = false;
                true
            }
            Some(bound) if bound == key_label => {
                self.unlocked = !self.unlocked;
                true
            }
            Some(_) => false,
        }
    }

    pub fn comparator_output(&self) -> u8 {
        if self.unlocked { 15 } else { 0 }
    }
}

// ── Quiver & Lunch Basket ────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlottedPouch {
    pub slots: Vec<Option<(String, u32)>>,
    pub selected: usize,
}

impl SlottedPouch {
    pub fn new(slot_count: usize) -> Self {
        Self { slots: vec![None; slot_count.max(1)], selected: 0 }
    }

    pub fn new_quiver() -> Self {
        Self::new(QUIVER_SLOTS)
    }

    pub fn new_lunch_basket() -> Self {
        Self::new(LUNCH_BASKET_SLOTS)
    }

    pub fn cycle_next(&mut self) {
        self.selected = (self.selected + 1) % self.slots.len();
    }

    pub fn cycle_prev(&mut self) {
        self.selected = (self.selected + self.slots.len() - 1) % self.slots.len();
    }

    pub fn total_count(&self) -> u32 {
        self.slots.iter().filter_map(|s| s.as_ref().map(|(_, c)| *c)).sum()
    }

    pub fn insert(&mut self, item_id: &str, mut count: u32) -> u32 {
        // Stack into existing matching slots first (max 64)
        for slot in &mut self.slots {
            if count == 0 {
                break;
            }
            if let Some((id, existing)) = slot
                && id == item_id
                && *existing < 64
            {
                let add = count.min(64 - *existing);
                *existing += add;
                count -= add;
            }
        }
        // Then fill empty slots
        for slot in &mut self.slots {
            if count == 0 {
                break;
            }
            if slot.is_none() {
                let add = count.min(64);
                *slot = Some((item_id.to_string(), add));
                count -= add;
            }
        }
        count
    }
}

// ── Speedometer & Slingshot & Enderman Head & Globe Seed ─────────────────────

/// Convert horizontal velocity in blocks/tick to (blocks_per_sec, km_per_hour, dial_frame_0_9).
pub fn speedometer_metrics(blocks_per_tick: f64) -> (f64, f64, u8) {
    let v = blocks_per_tick.abs();
    let bps = v * 20.0;
    let kmh = bps * 3.6;
    let frame = (bps / 2.5).floor().clamp(0.0, 9.0) as u8;
    (bps, kmh, frame)
}

/// Compute horizontal speed metrics from two world positions and elapsed server ticks.
pub fn speedometer_from_delta(prev: [f64; 3], cur: [f64; 3], elapsed_ticks: u64) -> (f64, f64, u8) {
    if elapsed_ticks == 0 {
        return speedometer_metrics(0.0);
    }
    let dx = cur[0] - prev[0];
    let dz = cur[2] - prev[2];
    let dist = (dx * dx + dz * dz).sqrt();
    speedometer_metrics(dist / elapsed_ticks as f64)
}

/// Decode altitude for the altimeter (block Y and normalized dial frame `0..=15` across `-64..=320`).
pub fn altimeter_reading(y: f64) -> (i32, u8) {
    let block_y = y.floor() as i32;
    let norm = ((y + 64.0) / 384.0).clamp(0.0, 1.0);
    let frame = (norm * 15.0).round() as u8;
    (block_y, frame)
}

/// Redstone / comparator signal emitted by a wind vane based on weather (clear=0, rain=1, thunder=2).
pub fn wind_vane_power(raining: bool, thundering: bool) -> u8 {
    if thundering {
        2
    } else if raining {
        1
    } else {
        0
    }
}

/// Light level emitted by Redstone Illuminator (inverted redstone lamp: `15 - power`).
pub fn illuminator_light(neighbor_power: u8) -> u8 {
    15u8.saturating_sub(neighbor_power.min(15))
}

/// Cycle Crank power `0..=15` (forward = +1 mod 16, reverse = -1 mod 16).
pub fn crank_next_power(current: u8, reverse: bool) -> u8 {
    let c = current & 15;
    if reverse {
        (c + 15) & 15
    } else {
        (c + 1) & 15
    }
}

/// Sconce lever redstone output (`15` when on/lit, `0` when off).
pub fn sconce_lever_power(powered: bool) -> u8 {
    if powered { 15 } else { 0 }
}

/// Slingshot charge ratio `0.0..=1.0` and initial projectile speed multiplier.
pub fn slingshot_launch_speed(charge_ticks: u32) -> (f64, f64) {
    let ratio = (charge_ticks as f64 / SLINGSHOT_CHARGE_TICKS as f64).clamp(0.0, 1.0);
    let speed = ratio * 2.0 * SLINGSHOT_RANGE_MULT;
    (ratio, speed)
}

/// Enderman head redstone power ramp (`0..=15`) while being looked at.
pub fn enderman_head_power(watched_ticks: u32) -> u8 {
    (watched_ticks / ENDERMAN_HEAD_TICKS_PER_POWER).min(15) as u8
}

/// Deterministic xorshift64 step for `/supplementaries globe newseed`.
pub fn next_globe_seed(current: u64) -> u64 {
    let mut x = if current == 0 { DEFAULT_GLOBE_SEED } else { current };
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// Exact catalog of all 36 flute songs present in `data/supplementaries/flute_songs/*.json`.
pub const FLUTE_SONGS: &[&str] = &[
    "alia",
    "allstars",
    "amongus_drip",
    "aot2",
    "aria_math",
    "calm_4",
    "carol",
    "cat",
    "despacito",
    "disassembly_required",
    "fallen_kingdom",
    "got",
    "graze_the_roof",
    "greendays",
    "illuminati",
    "jingle_bells",
    "lava_chicken",
    "megalovania",
    "merry_xmas",
    "mozart",
    "naruto",
    "number_one",
    "portal2",
    "revenge",
    "revenge_full",
    "rickroll",
    "shire",
    "shooting_stars",
    "skibidi",
    "skyrim",
    "spooky",
    "still_alive",
    "sweden",
    "terraria_day",
    "titanic",
    "wet_hands",
];
