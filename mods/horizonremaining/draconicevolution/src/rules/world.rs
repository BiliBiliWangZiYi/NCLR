//! Pure-Rust world mechanics for Draconic Evolution:
//! Dislocators, Chaos Guardian fight state, Mob Grinder, Reaper soul drops, Portals, Kaboom math.

/// Default `DEConfig.dislocatorBlinkRange`.
pub const DISLOCATOR_BLINK_RANGE: i32 = 32;

/// Default `DEConfig.dislocatorBlinksPerPearl`.
pub const DISLOCATOR_BLINKS_PER_PEARL: i32 = 4;

/// Default `DEConfig.dislocatorMaxFuel`.
pub const DISLOCATOR_MAX_FUEL: i32 = 1024;

/// Default `DEConfig.dislocatorBlinkCooldown` (ticks).
pub const DISLOCATOR_BLINK_COOLDOWN: u32 = 5;

/// Default `DEConfig.portalMaxArea` (256x256).
pub const PORTAL_MAX_AREA: i64 = 65_536;

/// Default `DEConfig.grinderEnergyPerHeart`.
pub const GRINDER_ENERGY_PER_HEART: i64 = 80;

/// Default `DEConfig.soulDropChance` (1 in N for hostile mobs with Reaper).
pub const HOSTILE_SOUL_DROP_DENOM: u32 = 1000;

/// Default `DEConfig.passiveSoulDropChance` (1 in N for passive mobs with Reaper).
pub const PASSIVE_SOUL_DROP_DENOM: u32 = 800;

/// Default Chaos Guardian fight numbers from `DEConfig`.
pub const GUARDIAN_CRYSTAL_SHIELD: f64 = 512.0;
pub const GUARDIAN_CRYSTAL_UNSTABLE_TICKS: u32 = 200;
pub const GUARDIAN_BASE_HEALTH: f64 = 1000.0;
pub const GUARDIAN_SHIELD_CAPACITY: f64 = 16_000.0;
pub const CHAOS_SHARD_DROP_COUNT: u32 = 5;

/// Default `CommandKaboom` radius bounds.
pub const KABOOM_MIN_RADIUS: i32 = 10;
pub const KABOOM_MAX_RADIUS: i32 = 50_000;

/// Saved waypoint in an Advanced Dislocator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DislocatorTarget {
    pub name: String,
    pub dimension: String,
    pub pos: [i32; 3],
}

/// Fuel & cooldown state for an Advanced Dislocator.
#[derive(Debug, Clone)]
pub struct DislocatorState {
    pub fuel: i32,
    pub cooldown_ticks: u32,
    pub targets: Vec<DislocatorTarget>,
}

impl Default for DislocatorState {
    fn default() -> Self {
        Self {
            fuel: 0,
            cooldown_ticks: 0,
            targets: Vec::new(),
        }
    }
}

impl DislocatorState {
    /// Adds ender pearls as fuel (`1 pearl = 4 blinks`, capped at `1024`).
    /// Returns the number of pearls actually consumed.
    pub fn add_pearls(&mut self, pearls: i32) -> i32 {
        if pearls <= 0 {
            return 0;
        }
        let max_pearls = (DISLOCATOR_MAX_FUEL - self.fuel).max(0) / DISLOCATOR_BLINKS_PER_PEARL;
        let used = pearls.min(max_pearls);
        self.fuel += used * DISLOCATOR_BLINKS_PER_PEARL;
        used
    }

    /// Computes a clamped blink attempt (`1..=DISLOCATOR_BLINK_RANGE`).
    pub fn try_blink(&mut self, requested_distance: i32) -> Option<i32> {
        if self.cooldown_ticks > 0 || self.fuel <= 0 {
            return None;
        }
        let dist = requested_distance.clamp(1, DISLOCATOR_BLINK_RANGE);
        self.fuel -= 1;
        self.cooldown_ticks = DISLOCATOR_BLINK_COOLDOWN;
        Some(dist)
    }

    pub fn tick(&mut self) {
        self.cooldown_ticks = self.cooldown_ticks.saturating_sub(1);
    }
}

/// State of a Chaos Island Guardian boss encounter.
#[derive(Debug, Clone)]
pub struct GuardianFightState {
    pub arena_origin: [i32; 3],
    pub active_crystals: u32,
    pub crystal_unstable_ticks: u32,
    pub guardian_shield: f64,
    pub guardian_health: f64,
    pub defeated: bool,
    pub chaotic_bypass_crystal_shield: bool,
}

impl Default for GuardianFightState {
    fn default() -> Self {
        Self::new([10_000, 80, 10_000])
    }
}

impl GuardianFightState {
    pub fn new(arena_origin: [i32; 3]) -> Self {
        Self {
            arena_origin,
            active_crystals: 14,
            crystal_unstable_ticks: 0,
            guardian_shield: GUARDIAN_SHIELD_CAPACITY,
            guardian_health: GUARDIAN_BASE_HEALTH,
            defeated: false,
            chaotic_bypass_crystal_shield: true,
        }
    }

    /// Applies damage to the guardian respecting crystal shields and its shield pool.
    pub fn damage_guardian(&mut self, amount: f64, is_chaotic_weapon: bool) -> f64 {
        if self.defeated || amount <= 0.0 {
            return 0.0;
        }
        if self.active_crystals > 0 && !(is_chaotic_weapon && self.chaotic_bypass_crystal_shield) {
            return 0.0;
        }
        if self.guardian_shield > 0.0 {
            let absorbed = amount.min(self.guardian_shield);
            self.guardian_shield -= absorbed;
            let overflow = amount - absorbed;
            if overflow > 0.0 {
                self.guardian_health = (self.guardian_health - overflow).max(0.0);
            }
        } else {
            self.guardian_health = (self.guardian_health - amount).max(0.0);
        }
        if self.guardian_health <= 0.0 {
            self.defeated = true;
        }
        amount
    }

    /// Destabilizes a crystal shield (either via guardian laser or chaotic bypass).
    pub fn destabilize_crystal(&mut self) {
        self.crystal_unstable_ticks = GUARDIAN_CRYSTAL_UNSTABLE_TICKS;
    }

    /// Resets the fight (`CommandRespawnGuardian`).
    pub fn respawn(&mut self) {
        *self = Self::new(self.arena_origin);
    }

    pub fn tick(&mut self) {
        self.crystal_unstable_ticks = self.crystal_unstable_ticks.saturating_sub(1);
    }
}

/// Computes Mob Grinder energy cost for damaging an entity by `hp`.
pub fn grinder_energy_cost(hp: f64) -> i64 {
    if hp <= 0.0 {
        0
    } else {
        (hp * GRINDER_ENERGY_PER_HEART as f64).ceil() as i64
    }
}

/// Computes Reaper enchantment soul drop denominator (`1 / denom`).
/// Higher Reaper levels scale down the denominator cleanly and never reach 0.
pub fn soul_drop_denominator(reaper_level: u8, passive: bool) -> u32 {
    if reaper_level == 0 {
        return 0; // no drop without Reaper
    }
    let base = if passive { PASSIVE_SOUL_DROP_DENOM } else { HOSTILE_SOUL_DROP_DENOM };
    (base / (u32::from(reaper_level) + 1)).max(1)
}

/// Deterministic Reaper soul drop roll given a uniform `u32` draw.
pub fn should_drop_soul(reaper_level: u8, passive: bool, roll: u32) -> bool {
    let denom = soul_drop_denominator(reaper_level, passive);
    denom > 0 && roll.is_multiple_of(denom)
}

/// Validates a DE portal frame area against `DEConfig.portalMaxArea`.
pub fn valid_portal_area(width: i32, height: i32) -> bool {
    if width <= 0 || height <= 0 {
        return false;
    }
    let area = i64::from(width) * i64::from(height);
    area <= PORTAL_MAX_AREA
}

/// Weather/time actions for the Celestial Manipulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CelestialAction {
    StopRain,
    StartRain,
    StartStorm,
    SetSunrise,
    SetNoon,
    SetSunset,
    SetMidnight,
}

impl CelestialAction {
    pub const fn energy_cost(self) -> i64 {
        match self {
            Self::StopRain | Self::StartRain => 256_000,
            Self::StartStorm => 512_000,
            Self::SetSunrise | Self::SetNoon | Self::SetSunset | Self::SetMidnight => 1_024_000,
        }
    }

    pub const fn target_time(self) -> Option<i64> {
        match self {
            Self::SetSunrise => Some(0),
            Self::SetNoon => Some(6_000),
            Self::SetSunset => Some(12_000),
            Self::SetMidnight => Some(18_000),
            _ => None,
        }
    }
}

/// Estimates spherical blast volume and FE equivalent for `/de_kaboom <radius>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KaboomEstimate {
    pub clamped_radius: i32,
    pub approx_blocks: u64,
    pub equivalent_fe: u128,
}

pub fn estimate_kaboom(radius: i32) -> KaboomEstimate {
    let r = radius.clamp(KABOOM_MIN_RADIUS, KABOOM_MAX_RADIUS);
    let rf = r as f64;
    let vol = (4.0 / 3.0 * std::f64::consts::PI * rf * rf * rf).round() as u64;
    let eq_fe = (vol as u128).saturating_mul(1_000);
    KaboomEstimate {
        clamped_radius: r,
        approx_blocks: vol,
        equivalent_fe: eq_fe,
    }
}
