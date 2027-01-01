//! Pure domain rules for Mahou Tsukai (`mahoutsukai`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic/`.
//! Numeric defaults match ATM10 Aeronautics `mahoutsukai-1.21.1-v1.36.29.jar` (`MTConfig$Server`).

pub const MOD_ID: &str = "mahoutsukai";

// ── Core Mana Constants (MTConfig$Server) ──────────────────────────────────
pub const MAX_MANA_CAP: i64 = 200_000;
pub const INITIAL_MAX_MANA: i64 = 100;
pub const MANA_REGEN_PER_TICK: i64 = 1;
pub const MANA_REGEN_HUNGER_FACTOR: f64 = 1.0;
pub const MANA_REGEN_PER_GEAS: f64 = 3.0;
pub const GEAS_MAX_MANA_REGEN: f64 = 10_000_000.0;
pub const MANA_INCREASE: i64 = 1;
pub const MANA_UP_COUNTER_MAX: i64 = 100;
pub const MANA_RECOVERY_SLEEP: f64 = 0.5;
pub const CREATIVE_IGNORES_MANA_COSTS: bool = true;

// ── Mana Circuit Constants ─────────────────────────────────────────────────
pub const MANA_CIRCUIT_CAPACITY: i64 = 100_000;
pub const MANA_CIRCUIT_MAGITECH_CAPACITY: i64 = 100_000;
pub const MANA_CIRCUIT_RANGE: i32 = 10;

// ── Boundary Constants ─────────────────────────────────────────────────────
pub const ALARM_BARRIER_MANA_COST: i64 = 1;
pub const ALARM_BARRIER_MANA_CYCLE: u32 = 10;
pub const ALARM_BARRIER_RADIUS: i32 = 10;
pub const ALARM_BARRIER_CYCLE: u32 = 20;

pub const DISPLACEMENT_BARRIER_MANA_COST: i64 = 1;
pub const DISPLACEMENT_BARRIER_MANA_CYCLE: u32 = 5;
pub const DISPLACEMENT_BARRIER_RADIUS: i32 = 11;
pub const DISPLACEMENT_BARRIER_CYCLE: u32 = 4;

pub const DRAIN_LIFE_BARRIER_MANA_COST: i64 = 5;
pub const DRAIN_LIFE_BARRIER_MANA_CYCLE: u32 = 1;
pub const DRAIN_LIFE_BARRIER_RADIUS: i32 = 10;
pub const DRAIN_LIFE_BARRIER_CYCLE: u32 = 20;
pub const DRAIN_LIFE_DAMAGE: f64 = 2.0;
pub const DRAIN_LIFE_HEAL_FACTOR: f64 = 0.5;
pub const DRAIN_LIFE_MANA_REGEN: i64 = 1;
pub const DRAIN_LIFE_PUNISH_RESIST: f64 = 1.8;

pub const GRAVITY_BARRIER_MANA_COST: i64 = 1;
pub const GRAVITY_BARRIER_MANA_CYCLE: u32 = 2;
pub const GRAVITY_BARRIER_RADIUS: i32 = 10;
pub const GRAVITY_BARRIER_CYCLE: u32 = 1;
pub const GRAVITY_BARRIER_FACTOR: f64 = 1.4;

pub const ENCLOSURE_BARRIER_MANA_COST: i64 = 20;
pub const ENCLOSURE_BARRIER_RADIUS: i32 = 5;
pub const ENCLOSURE_BARRIER_CYCLE: u32 = 20;

pub const TANGIBLE_BARRIER_MANA_COST: i64 = 1;
pub const TANGIBLE_BARRIER_MANA_CYCLE: u32 = 3;
pub const TANGIBLE_BARRIER_RADIUS: i32 = 10;
pub const TANGIBLE_BARRIER_CYCLE: u32 = 20;

// ── Weapon & Secret Spell Constants ────────────────────────────────────────
pub const CALIBURN_MORGAN_ABILITY_MANA_COST: i64 = 300;
pub const MORGAN_ADULT_INCREASE: f64 = 0.2;
pub const MORGAN_CHILD_INCREASE: f64 = 1.0;
pub const MORGAN_RAGE_TIME: u32 = 120;
pub const MORGAN_HEAL_FACTOR: i64 = 30;
pub const MORGAN_UPGRADE_MANA_COST: i64 = 400;
pub const POWER_CONSOLIDATION_ATTACK_CAP: i64 = 5_000_000;
pub const POWER_CONSOLIDATION_LAKE_THRESHOLD: i64 = 150;
pub const POWER_CONSOLIDATION_LAKE_RADIUS: i32 = 12;
pub const POWER_CONSOLIDATION_SWORD_MANA_COST: i64 = 5_000;

pub const CLARENT_ATTACK_CAP: i64 = 500_000;
pub const CLARENT_STORED_FACTOR: f64 = 0.5;
pub const CLARENT_DECREASE_PER_BLOCKING_TICK: f64 = 0.02;
pub const CLARENT_MANA_PER_DAMAGE: f64 = 0.02;
pub const CLARENT_WOUND_DAMAGE: f64 = 0.2;
pub const CLARENT_WOUND_DAMAGE_HITS: u32 = 3;
pub const CLARENT_WOUND_TICKS: u32 = 600;

pub const STRENGTHENING_CAP: u32 = 50;
pub const STRENGTHENING_MANA_COST: i64 = 50;
pub const RULE_BREAKER_MANA_COST: i64 = 5_000;
pub const RHONGOMYNIAD_MANA_COST: i64 = 300;
pub const REPLICA_ATTACK_MANA_COST: i64 = 30;
pub const REPLICA_TELEPORT_MANA_COST: i64 = 300;
pub const RIPPER_MANA_COST: i64 = 800;
pub const RIPPER_FOG_MANA_COST: i64 = 200;

pub const MYSTIC_STAFF_SUMMON_MANA_COST: i64 = 100;
pub const MYSTIC_STAFF_AOE_MANA_COST: i64 = 600;
pub const MYSTIC_STAFF_AOE_FACTOR: f64 = 0.004;
pub const MYSTIC_STAFF_BIG_MANA_COST: i64 = 5_000;
pub const MYSTIC_STAFF_BIG_FACTOR: f64 = 0.012;
pub const MYSTIC_STAFF_BIG_SIZE: i32 = 30;
pub const MYSTIC_STAFF_BEAM_MANA_PER_TICK: i64 = 500;
pub const MYSTIC_STAFF_BEAM_DAMAGE_FACTOR: f64 = 0.001;
pub const MYSTIC_STAFF_BEAM_DAMAGE_ACCEL: f64 = 1.5;

pub const GANDR_MANA_COST_FACTOR: f64 = 0.05;
pub const FALLEN_DOWN_MANA_PER_TICK: i64 = 2_000;

pub const SPATIAL_DISORIENTATION_MANA_COST: i64 = 100;
pub const SPATIAL_DISORIENTATION_MANA_COST_AOE: i64 = 20;
pub const SPATIAL_DISORIENTATION_MANA_COST_ST: i64 = 200;
pub const SPATIAL_DISORIENTATION_SPEED: f64 = 7.0;

pub const TREASURY_PROJECTION_GAUNTLET_MANA_COST: i64 = 120;
pub const TREASURY_PROJECTION_CHAINS_MANA_COST: i64 = 120;
pub const TREASURY_PROJECTION_AOE_MANA_COST: i64 = 120;

pub const KODOKU_LOOT_DIVISOR: i64 = 10;
pub const KODOKU_TOOL_BREAK_DIVISOR: i64 = 10;
pub const KODOKU_HEALTH_FACTOR: f64 = 0.1;

pub const DAMAGE_EXCHANGE_MANA_GAIN: i64 = 20;
pub const CHRONAL_EXCHANGE_MANA_GAIN_LOSS: i64 = 10;
pub const DURABILITY_EXCHANGE_MANA_GAIN_CAP: i64 = 10;

/// Check whether an identifier uses valid Horizon namespace characters.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

// ── Player Mana State Machine ──────────────────────────────────────────────

/// Per-player Mahou Tsukai state (pure data; serializable to/from attachments or memory).
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerMahou {
    pub mana: i64,
    pub max_mana: i64,
    pub mana_up_counter: i64,
    pub kodoku: i64,
    pub geas_count: u32,
    pub mahou_visible: bool,
    pub souls: i64,
    pub caliburn_damage: f64,
    pub caliburn_cap: f64,
    pub morgan_damage: f64,
    pub morgan_cap: f64,
    pub clarent_damage: f64,
    pub clarent_stored: f64,
    pub rule_breaker_d: f64,
    pub rule_breaker_m: f64,
    pub rhongomyniad_damage: f64,
    pub rhongomyniad_weight: f64,
    pub strengthening_level: u32,
    pub damage_exchange_active: bool,
}

impl Default for PlayerMahou {
    fn default() -> Self {
        Self {
            mana: INITIAL_MAX_MANA,
            max_mana: INITIAL_MAX_MANA,
            mana_up_counter: 0,
            kodoku: 0,
            geas_count: 0,
            mahou_visible: true,
            souls: 0,
            caliburn_damage: 5.0,
            caliburn_cap: 60.0,
            morgan_damage: 5.0,
            morgan_cap: 60.0,
            clarent_damage: 5.0,
            clarent_stored: 0.0,
            rule_breaker_d: 1.0,
            rule_breaker_m: 1.0,
            rhongomyniad_damage: 9.0,
            rhongomyniad_weight: 1.0,
            strengthening_level: 0,
            damage_exchange_active: false,
        }
    }
}

/// Outcome of attempting to spend mana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpendResult {
    pub succeeded: bool,
    pub from_circuits: i64,
    pub from_player: i64,
    pub deficit: i64,
    pub max_mana_gained: i64,
}

impl PlayerMahou {
    /// Add or subtract current mana, clamped to `[0, max_mana]`.
    pub fn add_mana(&mut self, delta: i64) {
        self.mana = self.mana.saturating_add(delta).clamp(0, self.max_mana);
    }

    /// Add to max mana, clamped to `[0, MAX_MANA_CAP]`.
    pub fn add_max_mana(&mut self, delta: i64) {
        self.max_mana = self.max_mana.saturating_add(delta).clamp(0, MAX_MANA_CAP);
        if self.mana > self.max_mana {
            self.mana = self.max_mana;
        }
    }

    /// Set max mana explicitly, clamped to `[0, MAX_MANA_CAP]`.
    pub fn set_max_mana(&mut self, value: i64) {
        self.max_mana = value.clamp(0, MAX_MANA_CAP);
        if self.mana > self.max_mana {
            self.mana = self.max_mana;
        }
    }

    /// Compute passive mana regeneration per tick from hunger ratio (`0.0..=1.0`), geas count, and William factor.
    pub fn regen_amount(&self, hunger_ratio: f64, holding_william: bool) -> i64 {
        let clamped_hunger = hunger_ratio.clamp(0.0, 1.0);
        let base = if clamped_hunger <= 0.0 {
            0
        } else {
            ((MANA_REGEN_PER_TICK as f64) * clamped_hunger * MANA_REGEN_HUNGER_FACTOR).ceil() as i64
        };
        let geas = (f64::from(self.geas_count) * MANA_REGEN_PER_GEAS).min(GEAS_MAX_MANA_REGEN) as i64;
        let william = if holding_william {
            (self.max_mana as f64 * 0.01) as i64
        } else {
            0
        };
        base.saturating_add(geas).saturating_add(william).max(0)
    }

    /// Apply one tick of natural mana regeneration. Returns the amount actually gained.
    pub fn regen_tick(&mut self, hunger_ratio: f64, holding_william: bool) -> i64 {
        let before = self.mana;
        let gain = self.regen_amount(hunger_ratio, holding_william);
        self.add_mana(gain);
        self.mana - before
    }

    /// Restore mana on sleep (`MANA_RECOVERY_SLEEP = 0.5`). Returns amount gained.
    pub fn on_sleep_recovery(&mut self) -> i64 {
        let before = self.mana;
        let gain = (self.max_mana as f64 * MANA_RECOVERY_SLEEP) as i64;
        self.add_mana(gain);
        self.mana - before
    }

    /// Advance `mana_up_counter` by `spent` and return how much `max_mana` increased.
    pub fn advance_mana_counter(&mut self, spent: i64) -> i64 {
        if spent <= 0 || self.max_mana >= MAX_MANA_CAP {
            return 0;
        }
        self.mana_up_counter = self.mana_up_counter.saturating_add(spent);
        let steps = self.mana_up_counter / MANA_UP_COUNTER_MAX;
        self.mana_up_counter %= MANA_UP_COUNTER_MAX;
        if steps <= 0 {
            return 0;
        }
        let before = self.max_mana;
        let gain = steps.saturating_mul(MANA_INCREASE);
        self.add_max_mana(gain);
        self.max_mana - before
    }

    /// Spend mana directly from the player's own pool (or ignore if creative).
    pub fn spend(&mut self, cost: i64, creative: bool) -> SpendResult {
        if cost <= 0 || (creative && CREATIVE_IGNORES_MANA_COSTS) {
            return SpendResult {
                succeeded: true,
                from_circuits: 0,
                from_player: 0,
                deficit: 0,
                max_mana_gained: 0,
            };
        }
        if self.mana < cost {
            return SpendResult {
                succeeded: false,
                from_circuits: 0,
                from_player: 0,
                deficit: cost - self.mana,
                max_mana_gained: 0,
            };
        }
        self.mana -= cost;
        let max_mana_gained = self.advance_mana_counter(cost);
        SpendResult {
            succeeded: true,
            from_circuits: 0,
            from_player: cost,
            deficit: 0,
            max_mana_gained,
        }
    }

    /// Spend mana drawing from nearby `ManaCircuit` reserves first, then personal pool.
    pub fn spend_with_circuits(&mut self, cost: i64, creative: bool, circuits: &mut [ManaCircuit]) -> SpendResult {
        if cost <= 0 || (creative && CREATIVE_IGNORES_MANA_COSTS) {
            return SpendResult {
                succeeded: true,
                from_circuits: 0,
                from_player: 0,
                deficit: 0,
                max_mana_gained: 0,
            };
        }
        let available_circuit: i64 = circuits.iter().map(|c| c.stored).fold(0i64, i64::saturating_add);
        if available_circuit.saturating_add(self.mana) < cost {
            return SpendResult {
                succeeded: false,
                from_circuits: 0,
                from_player: 0,
                deficit: cost - available_circuit.saturating_add(self.mana),
                max_mana_gained: 0,
            };
        }
        let mut remaining = cost;
        let mut from_circuits = 0i64;
        for c in circuits.iter_mut() {
            if remaining <= 0 {
                break;
            }
            let drawn = c.draw(remaining);
            from_circuits = from_circuits.saturating_add(drawn);
            remaining -= drawn;
        }
        self.mana -= remaining;
        let max_mana_gained = self.advance_mana_counter(cost);
        SpendResult {
            succeeded: true,
            from_circuits,
            from_player: remaining,
            deficit: 0,
            max_mana_gained,
        }
    }

    /// Apply kodoku value (clamped `>= 0`).
    pub fn set_kodoku(&mut self, value: i64) {
        self.kodoku = value.max(0);
    }

    /// Increment kodoku when killing an entity with `max_health`.
    pub fn record_kodoku_kill(&mut self, max_health: f64) -> i64 {
        let gain = (max_health.max(0.0) * KODOKU_HEALTH_FACTOR).floor() as i64;
        self.kodoku = self.kodoku.saturating_add(gain);
        gain
    }

    /// Extra looting bonus derived from kodoku (`kodoku / KODOKU_LOOT_DIVISOR`).
    pub fn kodoku_loot_bonus(&self) -> i64 {
        self.kodoku / KODOKU_LOOT_DIVISOR
    }

    /// Record a Morgan soul kill (`is_child = true` grants `1.0`, adult grants `0.2`), capped at `morgan_cap`.
    pub fn record_morgan_kill(&mut self, is_child: bool) -> f64 {
        self.souls = self.souls.saturating_add(1);
        let inc = if is_child {
            MORGAN_CHILD_INCREASE
        } else {
            MORGAN_ADULT_INCREASE
        };
        let before = self.morgan_damage;
        self.morgan_damage = (self.morgan_damage + inc).min(self.morgan_cap);
        self.morgan_damage - before
    }

    /// Compute Gandr spell mana cost (scales with `max_mana` by `GANDR_MANA_COST_FACTOR = 0.05`).
    pub fn gandr_mana_cost(&self) -> i64 {
        ((self.max_mana as f64) * GANDR_MANA_COST_FACTOR).round().max(1.0) as i64
    }

    /// Compute Mystic Staff AOE damage scaled by `max_mana`.
    pub fn mystic_staff_aoe_damage(&self) -> f64 {
        ((self.max_mana as f64) * MYSTIC_STAFF_AOE_FACTOR).max(4.0)
    }

    /// Compute Mystic Staff Big/Bakuretsu damage scaled by `max_mana`.
    pub fn mystic_staff_big_damage(&self) -> f64 {
        ((self.max_mana as f64) * MYSTIC_STAFF_BIG_FACTOR).max(12.0)
    }

    /// Compute Mystic Staff Beam tick damage scaled by `max_mana` and elapsed ticks.
    pub fn mystic_staff_beam_damage(&self, ticks_active: u32) -> f64 {
        let base = ((self.max_mana as f64) * MYSTIC_STAFF_BEAM_DAMAGE_FACTOR).max(2.0);
        base * (1.0 + f64::from(ticks_active) * 0.05).powf(MYSTIC_STAFF_BEAM_DAMAGE_ACCEL)
    }

    /// Store blocked damage on Clarent (`CLARENT_STORED_FACTOR = 0.5`).
    pub fn clarent_absorb_hit(&mut self, incoming: f64) -> f64 {
        let gain = incoming.max(0.0) * CLARENT_STORED_FACTOR;
        self.clarent_stored = (self.clarent_stored + gain).min(CLARENT_ATTACK_CAP as f64);
        gain
    }

    /// Decay Clarent stored damage while blocking (`CLARENT_DECREASE_PER_BLOCKING_TICK = 0.02`).
    pub fn clarent_decay_block(&mut self) {
        self.clarent_stored = (self.clarent_stored - CLARENT_DECREASE_PER_BLOCKING_TICK).max(0.0);
    }

    /// Consume Clarent stored damage on attack.
    pub fn clarent_release_bonus(&mut self) -> f64 {
        let bonus = self.clarent_stored;
        self.clarent_stored = 0.0;
        bonus
    }

    /// Upgrade strengthening level up to `STRENGTHENING_CAP = 50`.
    pub fn strengthen_once(&mut self, creative: bool) -> bool {
        if self.strengthening_level >= STRENGTHENING_CAP {
            return false;
        }
        if !self.spend(STRENGTHENING_MANA_COST, creative).succeeded {
            return false;
        }
        self.strengthening_level += 1;
        true
    }

    /// Compute magic damage converted to mana by Damage Exchange (`DAMAGE_EXCHANGE_MANA_GAIN = 20`).
    pub fn exchange_damage_to_mana(&mut self, incoming_damage: f32) -> i64 {
        if !self.damage_exchange_active || incoming_damage <= 0.0 {
            return 0;
        }
        let gain = (f64::from(incoming_damage) * (DAMAGE_EXCHANGE_MANA_GAIN as f64)).round() as i64;
        let before = self.mana;
        self.add_mana(gain);
        self.mana - before
    }
}

// ── Mana Circuit Storage Block ─────────────────────────────────────────────

/// Logic for `mahoutsukai:mana_circuit` and `mahoutsukai:mana_circuit_magitech`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManaCircuit {
    pub magitech: bool,
    pub stored: i64,
    pub capacity: i64,
    pub range: i32,
}

impl ManaCircuit {
    pub fn new(magitech: bool) -> Self {
        Self {
            magitech,
            stored: 0,
            capacity: if magitech {
                MANA_CIRCUIT_MAGITECH_CAPACITY
            } else {
                MANA_CIRCUIT_CAPACITY
            },
            range: MANA_CIRCUIT_RANGE,
        }
    }

    /// Store mana into this circuit; returns actual amount accepted.
    pub fn store(&mut self, amount: i64) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let space = self.capacity - self.stored;
        let accepted = amount.min(space).max(0);
        self.stored += accepted;
        accepted
    }

    /// Draw mana out of this circuit; returns actual amount drawn.
    pub fn draw(&mut self, amount: i64) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let drawn = amount.min(self.stored).max(0);
        self.stored -= drawn;
        drawn
    }

    /// Fill fraction (`0.0..=1.0`).
    pub fn fill_ratio(&self) -> f64 {
        if self.capacity <= 0 {
            0.0
        } else {
            (self.stored as f64 / self.capacity as f64).clamp(0.0, 1.0)
        }
    }

    /// Whether block position `target` is inside this circuit's `range` cube relative to `origin`.
    pub fn in_range(&self, origin: [i32; 3], target: [i32; 3]) -> bool {
        let dx = (origin[0] - target[0]).abs();
        let dy = (origin[1] - target[1]).abs();
        let dz = (origin[2] - target[2]).abs();
        dx <= self.range && dy <= self.range && dz <= self.range
    }
}

// ── Catalyst & Mahoujin Transmutation Table ────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Catalyst {
    Iron,
    Gold,
    Diamond,
    Emerald,
    Quartz,
    Ender,
    Eye,
}

impl Catalyst {
    pub fn from_item_id(id: &str) -> Option<Self> {
        match id {
            "mahoutsukai:powdered_iron" => Some(Self::Iron),
            "mahoutsukai:powdered_gold" => Some(Self::Gold),
            "mahoutsukai:powdered_diamond" => Some(Self::Diamond),
            "mahoutsukai:powdered_emerald" => Some(Self::Emerald),
            "mahoutsukai:powdered_quartz" => Some(Self::Quartz),
            "mahoutsukai:powdered_ender" => Some(Self::Ender),
            "mahoutsukai:powdered_eye" => Some(Self::Eye),
            _ => None,
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Iron => "mahoutsukai:powdered_iron",
            Self::Gold => "mahoutsukai:powdered_gold",
            Self::Diamond => "mahoutsukai:powdered_diamond",
            Self::Emerald => "mahoutsukai:powdered_emerald",
            Self::Quartz => "mahoutsukai:powdered_quartz",
            Self::Ender => "mahoutsukai:powdered_ender",
            Self::Eye => "mahoutsukai:powdered_eye",
        }
    }
}

/// Normalize a 3-catalyst sequence into sorted canonical order.
pub fn sort_catalysts(mut c: [Catalyst; 3]) -> [Catalyst; 3] {
    c.sort();
    c
}

/// Resolve a 3-catalyst Mahoujin blood-circle recipe into its resulting spell id.
pub fn resolve_circle_recipe(catalysts: [Catalyst; 3]) -> Option<&'static str> {
    use Catalyst::*;
    let key = sort_catalysts(catalysts);
    const RECIPES: &[([Catalyst; 3], &str)] = &[
        // Boundary
        ([Iron, Iron, Gold], "boundary_alarm"),
        ([Iron, Iron, Ender], "boundary_displacement"),
        ([Iron, Iron, Diamond], "boundary_drain_life"),
        ([Iron, Iron, Quartz], "boundary_gravity"),
        ([Iron, Iron, Emerald], "boundary_raise_enclosure"),
        ([Iron, Iron, Eye], "boundary_tangible"),
        // Displacement
        ([Ender, Ender, Quartz], "ascension"),
        ([Ender, Ender, Iron], "equivalent_displacement"),
        ([Ender, Ender, Eye], "mental_displacement"),
        ([Ender, Ender, Gold], "ordered_displacement"),
        ([Ender, Ender, Diamond], "projectile_displacement"),
        ([Ender, Ender, Emerald], "protective_displacement"),
        ([Ender, Eye, Quartz], "scrying"),
        // Exchange
        ([Emerald, Emerald, Iron], "damage_exchange"),
        ([Emerald, Emerald, Gold], "chronal_exchange"),
        ([Emerald, Emerald, Diamond], "immunity_exchange"),
        ([Emerald, Emerald, Quartz], "durability_exchange"),
        ([Emerald, Emerald, Ender], "catalyst_exchange"),
        ([Emerald, Emerald, Eye], "alchemical_exchange"),
        // Eyes
        ([Eye, Eye, Iron], "mystic_eyes"),
        ([Eye, Eye, Gold], "fay_sight"),
        ([Eye, Eye, Diamond], "black_flame"),
        ([Eye, Eye, Emerald], "insight"),
        ([Eye, Eye, Quartz], "reversion_eyes"),
        ([Eye, Eye, Ender], "death_collection"),
        // Familiar
        ([Gold, Gold, Iron], "summon_familiar"),
        ([Gold, Gold, Ender], "recall_familiar"),
        ([Gold, Gold, Quartz], "swap_familiar"),
        ([Gold, Gold, Emerald], "familiars_garden"),
        ([Gold, Gold, Eye], "possess_entity"),
        ([Gold, Gold, Diamond], "butterfly_effect"),
        // Mystic
        ([Diamond, Diamond, Iron], "borrowed_authority"),
        ([Diamond, Diamond, Gold], "cup_of_heaven"),
        ([Diamond, Diamond, Emerald], "damage_replication"),
        ([Diamond, Diamond, Quartz], "rho_aias"),
        ([Diamond, Diamond, Ender], "spatial_disorientation"),
        ([Diamond, Diamond, Eye], "mystic_staff"),
        // Projection
        ([Quartz, Quartz, Iron], "projection"),
        ([Quartz, Quartz, Gold], "strengthening"),
        ([Quartz, Quartz, Diamond], "weapon_shooter"),
        ([Quartz, Quartz, Emerald], "proximity_projection"),
        ([Quartz, Quartz, Ender], "reality_marble"),
        ([Quartz, Quartz, Eye], "treasury_projection"),
        // Secret
        ([Diamond, Emerald, Eye], "fallen_down"),
        ([Diamond, Ender, Eye], "gandr"),
        ([Gold, Emerald, Eye], "geas"),
        ([Gold, Ender, Eye], "presence_concealment"),
        ([Quartz, Emerald, Eye], "probability_alter"),
        ([Iron, Diamond, Eye], "retribution"),
        ([Iron, Ender, Eye], "selective_displacement"),
        ([Iron, Gold, Diamond], "prediction"),
    ];
    RECIPES
        .iter()
        .find(|(recipe, _)| sort_catalysts(*recipe) == key)
        .map(|(_, spell)| *spell)
}

// ── Spell Catalog (All 44 Scrolls + Core Circle Effects) ───────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpellSchool {
    Boundary,
    Displacement,
    Exchange,
    Eyes,
    Familiar,
    Mystic,
    Projection,
    Secret,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpellAction {
    /// Apply a Horizon mob effect to the caster.
    SelfEffect { effect: &'static str, duration: i32, amplifier: i32 },
    /// Place a boundary mahoujin block at the caster's feet.
    PlaceBoundary { block: &'static str, radius: i32, cycle: u32, cost_per_cycle: i64 },
    /// Toggle Damage Exchange mode on the caster.
    ToggleDamageExchange,
    /// Advance caster's Strengthening level.
    Strengthen,
    /// Grant an iconic Mahou Tsukai item/weapon directly (e.g., Mystic Staff, Spatial Staff, Gauntlet).
    GrantItem { item: &'static str },
    /// Heal or restore player vitality / drain-life pulse.
    PulseHeal { hearts: f32 },
    /// Summon a Mahou Tsukai entity (`familiar_entity`, `butterfly`, etc.).
    SummonEntity { entity: &'static str },
    /// Instant teleport forward or upward.
    BlinkUp { blocks: i32 },
    /// Clear harmful status effects (Reversion / Retribution / Cup of Heaven).
    Cleanse,
    /// Trigger an AOE/beam offensive cast (Gandr, Fallen Down, etc.).
    BurstDamage { radius: f64, base_damage: f32 },
}

#[derive(Clone, Copy, Debug)]
pub struct SpellDef {
    pub id: &'static str,
    pub scroll_item: &'static str,
    pub school: SpellSchool,
    pub mana_cost: i64,
    pub action: SpellAction,
}

pub const SPELLS: &[SpellDef] = &[
    // Boundary (6)
    SpellDef { id: "boundary_alarm", scroll_item: "mahoutsukai:scroll_boundary_alarm", school: SpellSchool::Boundary, mana_cost: 20, action: SpellAction::PlaceBoundary { block: "mahoutsukai:mahoujin_alarm_barrier", radius: ALARM_BARRIER_RADIUS, cycle: ALARM_BARRIER_CYCLE, cost_per_cycle: ALARM_BARRIER_MANA_COST } },
    SpellDef { id: "boundary_displacement", scroll_item: "mahoutsukai:scroll_boundary_displacement", school: SpellSchool::Boundary, mana_cost: 20, action: SpellAction::PlaceBoundary { block: "mahoutsukai:mahoujin_displacement_barrier", radius: DISPLACEMENT_BARRIER_RADIUS, cycle: DISPLACEMENT_BARRIER_CYCLE, cost_per_cycle: DISPLACEMENT_BARRIER_MANA_COST } },
    SpellDef { id: "boundary_drain_life", scroll_item: "mahoutsukai:scroll_boundary_drain_life", school: SpellSchool::Boundary, mana_cost: 30, action: SpellAction::PlaceBoundary { block: "mahoutsukai:mahoujin_drain_life_barrier", radius: DRAIN_LIFE_BARRIER_RADIUS, cycle: DRAIN_LIFE_BARRIER_CYCLE, cost_per_cycle: DRAIN_LIFE_BARRIER_MANA_COST } },
    SpellDef { id: "boundary_gravity", scroll_item: "mahoutsukai:scroll_boundary_gravity", school: SpellSchool::Boundary, mana_cost: 20, action: SpellAction::PlaceBoundary { block: "mahoutsukai:mahoujin_gravity_barrier", radius: GRAVITY_BARRIER_RADIUS, cycle: GRAVITY_BARRIER_CYCLE, cost_per_cycle: GRAVITY_BARRIER_MANA_COST } },
    SpellDef { id: "boundary_raise_enclosure", scroll_item: "mahoutsukai:scroll_boundary_raise_enclosure", school: SpellSchool::Boundary, mana_cost: ENCLOSURE_BARRIER_MANA_COST, action: SpellAction::PlaceBoundary { block: "mahoutsukai:mahoujin_raise_enclosure", radius: ENCLOSURE_BARRIER_RADIUS, cycle: ENCLOSURE_BARRIER_CYCLE, cost_per_cycle: ENCLOSURE_BARRIER_MANA_COST } },
    SpellDef { id: "boundary_tangible", scroll_item: "mahoutsukai:scroll_boundary_tangible", school: SpellSchool::Boundary, mana_cost: 20, action: SpellAction::PlaceBoundary { block: "mahoutsukai:mahoujin_tangible_barrier", radius: TANGIBLE_BARRIER_RADIUS, cycle: TANGIBLE_BARRIER_CYCLE, cost_per_cycle: TANGIBLE_BARRIER_MANA_COST } },
    // Displacement (4 scrolls)
    SpellDef { id: "ascension", scroll_item: "mahoutsukai:scroll_ascension", school: SpellSchool::Displacement, mana_cost: 30, action: SpellAction::BlinkUp { blocks: 12 } },
    SpellDef { id: "mental_displacement", scroll_item: "mahoutsukai:scroll_mental_displacement", school: SpellSchool::Displacement, mana_cost: 300, action: SpellAction::SelfEffect { effect: "mahoutsukai:foresight", duration: 600, amplifier: 0 } },
    SpellDef { id: "projectile_displacement", scroll_item: "mahoutsukai:scroll_projectile_displacement", school: SpellSchool::Displacement, mana_cost: 50, action: SpellAction::SelfEffect { effect: "mahoutsukai:probability_alter", duration: 400, amplifier: 0 } },
    SpellDef { id: "protective_displacement", scroll_item: "mahoutsukai:scroll_protective_displacement", school: SpellSchool::Displacement, mana_cost: 50, action: SpellAction::SelfEffect { effect: "mahoutsukai:borrowed_authority", duration: 300, amplifier: 0 } },
    // Exchange (2 scrolls)
    SpellDef { id: "damage_exchange", scroll_item: "mahoutsukai:scroll_damage_exchange", school: SpellSchool::Exchange, mana_cost: 40, action: SpellAction::ToggleDamageExchange },
    SpellDef { id: "immunity_exchange", scroll_item: "mahoutsukai:scroll_immunity_exchange", school: SpellSchool::Exchange, mana_cost: 400, action: SpellAction::SelfEffect { effect: "mahoutsukai:immunity_exchange", duration: 1200, amplifier: 0 } },
    // Eyes (6 scrolls)
    SpellDef { id: "black_flame", scroll_item: "mahoutsukai:scroll_black_flame", school: SpellSchool::Eyes, mana_cost: 300, action: SpellAction::SelfEffect { effect: "mahoutsukai:black_flame_eyes", duration: 1200, amplifier: 0 } },
    SpellDef { id: "death_collection", scroll_item: "mahoutsukai:scroll_death_collection", school: SpellSchool::Eyes, mana_cost: 400, action: SpellAction::SelfEffect { effect: "mahoutsukai:death_collection_eyes", duration: 1200, amplifier: 0 } },
    SpellDef { id: "fay_sight", scroll_item: "mahoutsukai:scroll_fay_sight", school: SpellSchool::Eyes, mana_cost: 100, action: SpellAction::SelfEffect { effect: "mahoutsukai:fay_sight_eyes", duration: 1200, amplifier: 0 } },
    SpellDef { id: "insight", scroll_item: "mahoutsukai:scroll_insight", school: SpellSchool::Eyes, mana_cost: 320, action: SpellAction::SelfEffect { effect: "mahoutsukai:insight_eyes", duration: 1200, amplifier: 0 } },
    SpellDef { id: "mystic_eyes", scroll_item: "mahoutsukai:scroll_mystic_eyes", school: SpellSchool::Eyes, mana_cost: 320, action: SpellAction::SelfEffect { effect: "mahoutsukai:binding_eyes", duration: 1200, amplifier: 0 } },
    SpellDef { id: "reversion_eyes", scroll_item: "mahoutsukai:scroll_reversion_eyes", school: SpellSchool::Eyes, mana_cost: 410, action: SpellAction::SelfEffect { effect: "mahoutsukai:reversion_eyes", duration: 1200, amplifier: 0 } },
    // Familiar (6 scrolls)
    SpellDef { id: "butterfly_effect", scroll_item: "mahoutsukai:scroll_butterfly_effect", school: SpellSchool::Familiar, mana_cost: 100, action: SpellAction::SummonEntity { entity: "mahoutsukai:butterfly" } },
    SpellDef { id: "familiars_garden", scroll_item: "mahoutsukai:scroll_familiars_garden", school: SpellSchool::Familiar, mana_cost: 200, action: SpellAction::SelfEffect { effect: "mahoutsukai:peaceful_garden", duration: 1200, amplifier: 0 } },
    SpellDef { id: "possess_entity", scroll_item: "mahoutsukai:scroll_possess_entity", school: SpellSchool::Familiar, mana_cost: 200, action: SpellAction::SelfEffect { effect: "mahoutsukai:acting", duration: 600, amplifier: 0 } },
    SpellDef { id: "recall_familiar", scroll_item: "mahoutsukai:scroll_recall_familiar", school: SpellSchool::Familiar, mana_cost: 20, action: SpellAction::SummonEntity { entity: "mahoutsukai:familiar_entity" } },
    SpellDef { id: "summon_familiar", scroll_item: "mahoutsukai:scroll_summon_familiar", school: SpellSchool::Familiar, mana_cost: 200, action: SpellAction::SummonEntity { entity: "mahoutsukai:familiar_entity" } },
    SpellDef { id: "swap_familiar", scroll_item: "mahoutsukai:scroll_swap_familiar", school: SpellSchool::Familiar, mana_cost: 40, action: SpellAction::SelfEffect { effect: "mahoutsukai:selective_displacement", duration: 200, amplifier: 0 } },
    // Mystic (6 scrolls)
    SpellDef { id: "borrowed_authority", scroll_item: "mahoutsukai:scroll_borrowed_authority", school: SpellSchool::Mystic, mana_cost: 900, action: SpellAction::SelfEffect { effect: "mahoutsukai:borrowed_authority", duration: 1200, amplifier: 0 } },
    SpellDef { id: "cup_of_heaven", scroll_item: "mahoutsukai:scroll_cup_of_heaven", school: SpellSchool::Mystic, mana_cost: 2, action: SpellAction::PulseHeal { hearts: 4.0 } },
    SpellDef { id: "damage_replication", scroll_item: "mahoutsukai:scroll_damage_replication", school: SpellSchool::Mystic, mana_cost: 160, action: SpellAction::SelfEffect { effect: "mahoutsukai:rage", duration: 600, amplifier: 0 } },
    SpellDef { id: "mystic_staff", scroll_item: "mahoutsukai:scroll_mystic_staff", school: SpellSchool::Mystic, mana_cost: MYSTIC_STAFF_SUMMON_MANA_COST, action: SpellAction::GrantItem { item: "mahoutsukai:mystic_staff" } },
    SpellDef { id: "rho_aias", scroll_item: "mahoutsukai:scroll_rho_aias", school: SpellSchool::Mystic, mana_cost: 300, action: SpellAction::SelfEffect { effect: "mahoutsukai:wall_stick", duration: 600, amplifier: 0 } },
    SpellDef { id: "spatial_disorientation", scroll_item: "mahoutsukai:scroll_spatial_disorientation", school: SpellSchool::Mystic, mana_cost: SPATIAL_DISORIENTATION_MANA_COST, action: SpellAction::GrantItem { item: "mahoutsukai:spatial_disorientation_staff" } },
    // Projection (6 scrolls)
    SpellDef { id: "projection", scroll_item: "mahoutsukai:scroll_projection", school: SpellSchool::Projection, mana_cost: 1_000, action: SpellAction::GrantItem { item: "mahoutsukai:replica" } },
    SpellDef { id: "proximity_projection", scroll_item: "mahoutsukai:scroll_proximity_projection", school: SpellSchool::Projection, mana_cost: 160, action: SpellAction::GrantItem { item: "mahoutsukai:proximity_projection_keys" } },
    SpellDef { id: "reality_marble", scroll_item: "mahoutsukai:scroll_reality_marble", school: SpellSchool::Projection, mana_cost: 4_000, action: SpellAction::SelfEffect { effect: "mahoutsukai:clairvoyance_eyes", duration: 1200, amplifier: 0 } },
    SpellDef { id: "strengthening", scroll_item: "mahoutsukai:scroll_strengthening", school: SpellSchool::Projection, mana_cost: STRENGTHENING_MANA_COST, action: SpellAction::Strengthen },
    SpellDef { id: "treasury_projection", scroll_item: "mahoutsukai:scroll_treasury_projection", school: SpellSchool::Projection, mana_cost: 1_000, action: SpellAction::GrantItem { item: "mahoutsukai:treasury_projection_gauntlet" } },
    SpellDef { id: "weapon_shooter", scroll_item: "mahoutsukai:scroll_weapon_shooter", school: SpellSchool::Projection, mana_cost: 100, action: SpellAction::GrantItem { item: "mahoutsukai:weapon_projectile_bow" } },
    // Secret (8 scrolls)
    SpellDef { id: "fallen_down", scroll_item: "mahoutsukai:scroll_fallen_down", school: SpellSchool::Secret, mana_cost: FALLEN_DOWN_MANA_PER_TICK, action: SpellAction::BurstDamage { radius: 12.0, base_damage: 30.0 } },
    SpellDef { id: "gandr", scroll_item: "mahoutsukai:scroll_gandr", school: SpellSchool::Secret, mana_cost: 50, action: SpellAction::BurstDamage { radius: 6.0, base_damage: 14.0 } },
    SpellDef { id: "geas", scroll_item: "mahoutsukai:scroll_geas", school: SpellSchool::Secret, mana_cost: 30, action: SpellAction::SelfEffect { effect: "mahoutsukai:acting", duration: 1200, amplifier: 0 } },
    SpellDef { id: "prediction", scroll_item: "mahoutsukai:scroll_prediction", school: SpellSchool::Secret, mana_cost: 120, action: SpellAction::SelfEffect { effect: "mahoutsukai:foresight", duration: 1200, amplifier: 0 } },
    SpellDef { id: "presence_concealment", scroll_item: "mahoutsukai:scroll_presence_concealment", school: SpellSchool::Secret, mana_cost: 200, action: SpellAction::SelfEffect { effect: "mahoutsukai:ripper_invis", duration: 800, amplifier: 0 } },
    SpellDef { id: "probability_alter", scroll_item: "mahoutsukai:scroll_probability_alter", school: SpellSchool::Secret, mana_cost: 150, action: SpellAction::SelfEffect { effect: "mahoutsukai:probability_alter", duration: 1200, amplifier: 0 } },
    SpellDef { id: "retribution", scroll_item: "mahoutsukai:scroll_retribution", school: SpellSchool::Secret, mana_cost: 40, action: SpellAction::Cleanse },
    SpellDef { id: "selective_displacement", scroll_item: "mahoutsukai:scroll_selective_displacement", school: SpellSchool::Secret, mana_cost: 900, action: SpellAction::SelfEffect { effect: "mahoutsukai:selective_displacement", duration: 1200, amplifier: 0 } },
];

pub fn spell_by_scroll(item_id: &str) -> Option<&'static SpellDef> {
    SPELLS.iter().find(|s| s.scroll_item == item_id)
}

pub fn spell_by_id(id: &str) -> Option<&'static SpellDef> {
    SPELLS.iter().find(|s| s.id == id)
}

// ── Active Boundary Tracking ───────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveBoundary {
    pub dimension: String,
    pub pos: [i32; 3],
    pub owner: u128,
    pub block_id: String,
    pub radius: i32,
    pub cycle: u32,
    pub cost_per_cycle: i64,
    pub tick_acc: u32,
}

impl ActiveBoundary {
    /// Advance boundary timer by 1 tick. Returns `true` when its effect cycle fires.
    pub fn tick(&mut self) -> bool {
        let cycle = self.cycle.max(1);
        self.tick_acc += 1;
        if self.tick_acc >= cycle {
            self.tick_acc = 0;
            true
        } else {
            false
        }
    }
}

/// Pure drain-life damage & heal calculation from `MTConfig$Server`.
pub fn drain_life_pulse(target_resistance_level: i32) -> (f64, f64, i64) {
    let dmg = if target_resistance_level > 0 {
        DRAIN_LIFE_DAMAGE * DRAIN_LIFE_PUNISH_RESIST.powi(target_resistance_level)
    } else {
        DRAIN_LIFE_DAMAGE
    };
    let heal = dmg * DRAIN_LIFE_HEAL_FACTOR;
    (dmg, heal, DRAIN_LIFE_MANA_REGEN)
}

/// Mana cost for Clarent's bonus damage (`CLARENT_MANA_PER_DAMAGE = 0.02`).
pub fn clarent_mana_cost(damage: f64) -> i64 {
    (damage.max(0.0) * CLARENT_MANA_PER_DAMAGE).ceil() as i64
}

/// Kodoku tool-break bonus divisor (`kodoku / KODOKU_TOOL_BREAK_DIVISOR`).
pub fn kodoku_tool_break_bonus(kodoku: i64) -> i64 {
    kodoku.max(0) / KODOKU_TOOL_BREAK_DIVISOR
}

/// Apply Morgan upgrade increase (+5.0 up to cap, capped at `POWER_CONSOLIDATION_ATTACK_CAP`).
pub fn morgan_upgrade_cap(current_cap: f64) -> f64 {
    (current_cap + 5.0).min(POWER_CONSOLIDATION_ATTACK_CAP as f64)
}

/// Map a spell id (from `resolve_circle_recipe`) to its mahoujin block id.
pub fn mahoujin_block_for_spell(spell_id: &str) -> String {
    match spell_id {
        "boundary_alarm" => "mahoutsukai:mahoujin_alarm_barrier".into(),
        "boundary_displacement" => "mahoutsukai:mahoujin_displacement_barrier".into(),
        "boundary_drain_life" => "mahoutsukai:mahoujin_drain_life_barrier".into(),
        "boundary_gravity" => "mahoutsukai:mahoujin_gravity_barrier".into(),
        "boundary_raise_enclosure" => "mahoutsukai:mahoujin_raise_enclosure".into(),
        "boundary_tangible" => "mahoutsukai:mahoujin_tangible_barrier".into(),
        other => format!("mahoutsukai:mahoujin_{other}"),
    }
}

/// Map a specialized `mahoutsukai:mahoujin_*` block id back to its spell id.
pub fn spell_id_from_mahoujin_block(block_id: &str) -> Option<&'static str> {
    let spell = match block_id {
        "mahoutsukai:mahoujin_alarm_barrier" => "boundary_alarm",
        "mahoutsukai:mahoujin_displacement_barrier" => "boundary_displacement",
        "mahoutsukai:mahoujin_drain_life_barrier" => "boundary_drain_life",
        "mahoutsukai:mahoujin_gravity_barrier" => "boundary_gravity",
        "mahoutsukai:mahoujin_raise_enclosure" => "boundary_raise_enclosure",
        "mahoutsukai:mahoujin_tangible_barrier" => "boundary_tangible",
        "mahoutsukai:mahoujin_alchemical_exchange" => "alchemical_exchange",
        "mahoutsukai:mahoujin_ascension" => "ascension",
        "mahoutsukai:mahoujin_black_flame" => "black_flame",
        "mahoutsukai:mahoujin_borrowed_authority" => "borrowed_authority",
        "mahoutsukai:mahoujin_butterfly_effect" => "butterfly_effect",
        "mahoutsukai:mahoujin_catalyst_exchange" => "catalyst_exchange",
        "mahoutsukai:mahoujin_chronal_exchange" => "chronal_exchange",
        "mahoutsukai:mahoujin_contract" => "contract",
        "mahoutsukai:mahoujin_cup_of_heaven" => "cup_of_heaven",
        "mahoutsukai:mahoujin_damage_exchange" => "damage_exchange",
        "mahoutsukai:mahoujin_damage_replication" => "damage_replication",
        "mahoutsukai:mahoujin_death_collection" => "death_collection",
        "mahoutsukai:mahoujin_durability_exchange" => "durability_exchange",
        "mahoutsukai:mahoujin_equivalent_displacement" => "equivalent_displacement",
        "mahoutsukai:mahoujin_fallen_down" => "fallen_down",
        "mahoutsukai:mahoujin_familiars_garden" => "familiars_garden",
        "mahoutsukai:mahoujin_fay_sight" => "fay_sight",
        "mahoutsukai:mahoujin_gandr" => "gandr",
        "mahoutsukai:mahoujin_geas" => "geas",
        "mahoutsukai:mahoujin_immunity_exchange" => "immunity_exchange",
        "mahoutsukai:mahoujin_insight" => "insight",
        "mahoutsukai:mahoujin_mental_displacement" => "mental_displacement",
        "mahoutsukai:mahoujin_mystic_eyes" => "mystic_eyes",
        "mahoutsukai:mahoujin_mystic_staff" => "mystic_staff",
        "mahoutsukai:mahoujin_ordered_displacement" => "ordered_displacement",
        "mahoutsukai:mahoujin_possess_entity" => "possess_entity",
        "mahoutsukai:mahoujin_power_consolidation" => "power_consolidation",
        "mahoutsukai:mahoujin_prediction" => "prediction",
        "mahoutsukai:mahoujin_presence_concealment" => "presence_concealment",
        "mahoutsukai:mahoujin_probability_alter" => "probability_alter",
        "mahoutsukai:mahoujin_projectile_displacement" => "projectile_displacement",
        "mahoutsukai:mahoujin_projection" => "projection",
        "mahoutsukai:mahoujin_protective_displacement" => "protective_displacement",
        "mahoutsukai:mahoujin_proximity_projection" => "proximity_projection",
        "mahoutsukai:mahoujin_reality_marble" => "reality_marble",
        "mahoutsukai:mahoujin_recall_familiar" => "recall_familiar",
        "mahoutsukai:mahoujin_retribution" => "retribution",
        "mahoutsukai:mahoujin_reversion_eyes" => "reversion_eyes",
        "mahoutsukai:mahoujin_rho_aias" => "rho_aias",
        "mahoutsukai:mahoujin_scrying" => "scrying",
        "mahoutsukai:mahoujin_selective_displacement" => "selective_displacement",
        "mahoutsukai:mahoujin_spatial_disorientation" => "spatial_disorientation",
        "mahoutsukai:mahoujin_strengthening" => "strengthening",
        "mahoutsukai:mahoujin_summon_familiar" => "summon_familiar",
        "mahoutsukai:mahoujin_swap_familiar" => "swap_familiar",
        "mahoutsukai:mahoujin_treasury_projection" => "treasury_projection",
        "mahoutsukai:mahoujin_weapon_shooter" => "weapon_shooter",
        _ => return None,
    };
    Some(spell)
}

/// All 53 specialized mahoujin circle block ids.
pub const SPECIALIZED_MAHOUJIN_BLOCKS: &[&str] = &[
    "mahoutsukai:mahoujin_alarm_barrier",
    "mahoutsukai:mahoujin_alchemical_exchange",
    "mahoutsukai:mahoujin_ascension",
    "mahoutsukai:mahoujin_black_flame",
    "mahoutsukai:mahoujin_borrowed_authority",
    "mahoutsukai:mahoujin_butterfly_effect",
    "mahoutsukai:mahoujin_catalyst_exchange",
    "mahoutsukai:mahoujin_chronal_exchange",
    "mahoutsukai:mahoujin_contract",
    "mahoutsukai:mahoujin_cup_of_heaven",
    "mahoutsukai:mahoujin_damage_exchange",
    "mahoutsukai:mahoujin_damage_replication",
    "mahoutsukai:mahoujin_death_collection",
    "mahoutsukai:mahoujin_displacement_barrier",
    "mahoutsukai:mahoujin_drain_life_barrier",
    "mahoutsukai:mahoujin_durability_exchange",
    "mahoutsukai:mahoujin_equivalent_displacement",
    "mahoutsukai:mahoujin_fallen_down",
    "mahoutsukai:mahoujin_familiars_garden",
    "mahoutsukai:mahoujin_fay_sight",
    "mahoutsukai:mahoujin_gandr",
    "mahoutsukai:mahoujin_geas",
    "mahoutsukai:mahoujin_gravity_barrier",
    "mahoutsukai:mahoujin_immunity_exchange",
    "mahoutsukai:mahoujin_insight",
    "mahoutsukai:mahoujin_mental_displacement",
    "mahoutsukai:mahoujin_mystic_eyes",
    "mahoutsukai:mahoujin_mystic_staff",
    "mahoutsukai:mahoujin_ordered_displacement",
    "mahoutsukai:mahoujin_possess_entity",
    "mahoutsukai:mahoujin_power_consolidation",
    "mahoutsukai:mahoujin_prediction",
    "mahoutsukai:mahoujin_presence_concealment",
    "mahoutsukai:mahoujin_probability_alter",
    "mahoutsukai:mahoujin_projectile_displacement",
    "mahoutsukai:mahoujin_projection",
    "mahoutsukai:mahoujin_protective_displacement",
    "mahoutsukai:mahoujin_proximity_projection",
    "mahoutsukai:mahoujin_raise_enclosure",
    "mahoutsukai:mahoujin_reality_marble",
    "mahoutsukai:mahoujin_recall_familiar",
    "mahoutsukai:mahoujin_retribution",
    "mahoutsukai:mahoujin_reversion_eyes",
    "mahoutsukai:mahoujin_rho_aias",
    "mahoutsukai:mahoujin_scrying",
    "mahoutsukai:mahoujin_selective_displacement",
    "mahoutsukai:mahoujin_spatial_disorientation",
    "mahoutsukai:mahoujin_strengthening",
    "mahoutsukai:mahoujin_summon_familiar",
    "mahoutsukai:mahoujin_swap_familiar",
    "mahoutsukai:mahoujin_tangible_barrier",
    "mahoutsukai:mahoujin_treasury_projection",
    "mahoutsukai:mahoujin_weapon_shooter",
];

/// Return `(radius, cycle, cost_per_cycle)` for a boundary block id.
pub fn boundary_spec_for_block(block_id: &str) -> Option<(i32, u32, i64)> {
    match block_id {
        "mahoutsukai:mahoujin_alarm_barrier" => Some((ALARM_BARRIER_RADIUS, ALARM_BARRIER_CYCLE, ALARM_BARRIER_MANA_COST)),
        "mahoutsukai:mahoujin_displacement_barrier" => Some((DISPLACEMENT_BARRIER_RADIUS, DISPLACEMENT_BARRIER_CYCLE, DISPLACEMENT_BARRIER_MANA_COST)),
        "mahoutsukai:mahoujin_drain_life_barrier" => Some((DRAIN_LIFE_BARRIER_RADIUS, DRAIN_LIFE_BARRIER_CYCLE, DRAIN_LIFE_BARRIER_MANA_COST)),
        "mahoutsukai:mahoujin_gravity_barrier" => Some((GRAVITY_BARRIER_RADIUS, GRAVITY_BARRIER_CYCLE, GRAVITY_BARRIER_MANA_COST)),
        "mahoutsukai:mahoujin_raise_enclosure" => Some((ENCLOSURE_BARRIER_RADIUS, ENCLOSURE_BARRIER_CYCLE, ENCLOSURE_BARRIER_MANA_COST)),
        "mahoutsukai:mahoujin_tangible_barrier" => Some((TANGIBLE_BARRIER_RADIUS, TANGIBLE_BARRIER_CYCLE, TANGIBLE_BARRIER_MANA_COST)),
        _ => None,
    }
}

/// Compute a normalized push velocity vector away from (or toward) `center`.
pub fn boundary_push_vector(center: [f64; 3], target: [f64; 3], strength: f64) -> [f64; 3] {
    let dx = target[0] - center[0];
    let dz = target[2] - center[2];
    let horiz = (dx * dx + dz * dz).sqrt();
    if horiz < 1e-4 {
        [strength, 0.15, 0.0]
    } else {
        [(dx / horiz) * strength, 0.15, (dz / horiz) * strength]
    }
}

/// Compute the 3D ring coordinates for `mahoujin_raise_enclosure` around `center` at height `0..height`.
pub fn enclosure_ring_positions(center: [i32; 3], radius: i32, height: i32) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    let r = radius.max(1);
    for dy in 0..height.max(1) {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs() == r || dz.abs() == r {
                    out.push([center[0] + dx, center[1] + dy, center[2] + dz]);
                }
            }
        }
    }
    out
}

/// Outcome of adding a catalyst to a blank `mahoutsukai:mahoujin` circle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CircleCatalystOutcome {
    /// Need more catalysts (`count` of 3 placed).
    Added { count: usize },
    /// Matched a recipe; replace block with `block_id` for `spell_id`.
    Transmuted { spell_id: &'static str, block_id: String },
    /// 3 catalysts placed but no matching recipe; sequence cleared.
    NoMatch,
}

/// Deterministic world-level Mahou Tsukai state (pure Rust; zero Horizon types).
#[derive(Clone, Debug, Default)]
pub struct MahouWorldState {
    pub players: std::collections::BTreeMap<u128, PlayerMahou>,
    pub player_entity_ids: std::collections::BTreeMap<u32, u128>,
    pub circuits: std::collections::BTreeMap<(String, [i32; 3]), ManaCircuit>,
    pub boundaries: std::collections::BTreeMap<(String, [i32; 3]), ActiveBoundary>,
    pub pending_circles: std::collections::BTreeMap<(String, [i32; 3]), Vec<Catalyst>>,
    pub sleeping_players: std::collections::BTreeSet<u128>,
    pub tick_counter: u64,
}

impl MahouWorldState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn player(&self, uuid: u128) -> PlayerMahou {
        self.players.get(&uuid).cloned().unwrap_or_default()
    }

    pub fn player_mut(&mut self, uuid: u128) -> &mut PlayerMahou {
        self.players.entry(uuid).or_default()
    }

    pub fn bind_player_entity(&mut self, entity_id: u32, uuid: u128) {
        self.player_entity_ids.insert(entity_id, uuid);
    }

    pub fn player_uuid_by_entity(&self, entity_id: u32) -> Option<u128> {
        self.player_entity_ids.get(&entity_id).copied()
    }

    pub fn register_circuit(&mut self, dimension: impl Into<String>, pos: [i32; 3], magitech: bool) {
        let key = (dimension.into(), pos);
        self.circuits.entry(key).or_insert_with(|| ManaCircuit::new(magitech));
    }

    pub fn remove_at(&mut self, dimension: &str, pos: [i32; 3]) {
        let key = (dimension.to_owned(), pos);
        self.circuits.remove(&key);
        self.boundaries.remove(&key);
        self.pending_circles.remove(&key);
    }

    /// Spend mana for `player`, draining any `ManaCircuit` in range of `origin` first.
    pub fn spend_for_player(
        &mut self,
        player: u128,
        dimension: &str,
        origin: [i32; 3],
        cost: i64,
        creative: bool,
    ) -> SpendResult {
        if cost <= 0 || (creative && CREATIVE_IGNORES_MANA_COSTS) {
            return SpendResult {
                succeeded: true,
                from_circuits: 0,
                from_player: 0,
                deficit: 0,
                max_mana_gained: 0,
            };
        }
        let matching_keys: Vec<(String, [i32; 3])> = self
            .circuits
            .iter()
            .filter(|((dim, pos), c)| dim == dimension && c.in_range(*pos, origin) && c.stored > 0)
            .map(|(k, _)| k.clone())
            .collect();
        let available_circuits: i64 = matching_keys
            .iter()
            .filter_map(|k| self.circuits.get(k))
            .map(|c| c.stored)
            .fold(0i64, i64::saturating_add);
        let p = self.players.entry(player).or_default();
        if available_circuits.saturating_add(p.mana) < cost {
            return SpendResult {
                succeeded: false,
                from_circuits: 0,
                from_player: 0,
                deficit: cost - available_circuits.saturating_add(p.mana),
                max_mana_gained: 0,
            };
        }
        let mut remaining = cost;
        let mut from_circuits = 0i64;
        for key in matching_keys {
            if remaining <= 0 {
                break;
            }
            if let Some(c) = self.circuits.get_mut(&key) {
                let drawn = c.draw(remaining);
                from_circuits = from_circuits.saturating_add(drawn);
                remaining -= drawn;
            }
        }
        p.mana -= remaining;
        let max_mana_gained = p.advance_mana_counter(cost);
        SpendResult {
            succeeded: true,
            from_circuits,
            from_player: remaining,
            deficit: 0,
            max_mana_gained,
        }
    }

    /// Add a catalyst to a blank `mahoutsukai:mahoujin` circle at `(dimension, pos)`.
    pub fn add_circle_catalyst(&mut self, dimension: &str, pos: [i32; 3], catalyst: Catalyst) -> CircleCatalystOutcome {
        let key = (dimension.to_owned(), pos);
        let seq = self.pending_circles.entry(key.clone()).or_default();
        seq.push(catalyst);
        if seq.len() < 3 {
            return CircleCatalystOutcome::Added { count: seq.len() };
        }
        let triple = [seq[0], seq[1], seq[2]];
        self.pending_circles.remove(&key);
        match resolve_circle_recipe(triple) {
            Some(spell_id) => CircleCatalystOutcome::Transmuted {
                spell_id,
                block_id: mahoujin_block_for_spell(spell_id),
            },
            None => CircleCatalystOutcome::NoMatch,
        }
    }

    /// Activate or replace a boundary circle at `(dimension, pos)`.
    pub fn activate_boundary(
        &mut self,
        dimension: impl Into<String>,
        pos: [i32; 3],
        owner: u128,
        block_id: &str,
    ) -> bool {
        let Some((radius, cycle, cost_per_cycle)) = boundary_spec_for_block(block_id) else {
            return false;
        };
        let dim = dimension.into();
        self.boundaries.insert(
            (dim.clone(), pos),
            ActiveBoundary {
                dimension: dim,
                pos,
                owner,
                block_id: block_id.to_owned(),
                radius,
                cycle,
                cost_per_cycle,
                tick_acc: 0,
            },
        );
        true
    }

    /// Cancel all active boundaries (for `/mahoucancel`). Returns number removed.
    pub fn cancel_all_boundaries(&mut self) -> usize {
        let n = self.boundaries.len();
        self.boundaries.clear();
        n
    }

    /// Cancel all active boundaries owned by `owner`. Returns number removed.
    pub fn cancel_player_boundaries(&mut self, owner: u128) -> usize {
        let before = self.boundaries.len();
        self.boundaries.retain(|_, b| b.owner != owner);
        before - self.boundaries.len()
    }

    /// Advance all active boundaries by 1 tick; return clones of those whose cycle fired.
    pub fn tick_boundaries(&mut self) -> Vec<ActiveBoundary> {
        let mut fired = Vec::new();
        for b in self.boundaries.values_mut() {
            if b.tick() {
                fired.push(b.clone());
            }
        }
        fired
    }

    /// Handle sleep transition for a player; applies `on_sleep_recovery()` once per sleep.
    pub fn update_sleep(&mut self, uuid: u128, is_sleeping: bool) -> i64 {
        if is_sleeping {
            if self.sleeping_players.insert(uuid) {
                return self.player_mut(uuid).on_sleep_recovery();
            }
        } else {
            self.sleeping_players.remove(&uuid);
        }
        0
    }
}
