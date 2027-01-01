//! Pure domain rules for reliquified_artifacts (zero Horizon types; unit-tested in tests/logic).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "reliquified_artifacts";

/// The sole registered item in the `reliquified_artifacts` namespace.
pub const MIMI_DUST_ID: &str = "reliquified_artifacts:mimi_dust";

/// Tag IDs mirroring upstream `data/reliquified_artifacts/tags/item/*.json`.
pub const TAG_MIMIC_LOOT: &str = "reliquified_artifacts:mimic_loot";
pub const TAG_MIMIFICABLE: &str = "reliquified_artifacts:mimificable";
pub const TAG_ANGLERS_VALUABLES: &str = "reliquified_artifacts:anglers_hat_valuables";

/// Upstream entity ID for the Artifacts mimic (used when the parent mod is loaded).
pub const ARTIFACTS_MIMIC_ENTITY: &str = "artifacts:mimic";

/// Fallback vanilla hostile entity when `artifacts:mimic` is not registered.
pub const FALLBACK_MIMIC_ENTITY: &str = "minecraft:evoker";

/// Exact chest-transform sound from `MimiDustItem.useOn`.
pub const MIMI_DUST_SOUND: &str = "minecraft:entity.allay.ambient_without_item";

/// Permanent attribute modifier IDs applied when `MimiDustItem.useOn` awakens a mimic.
pub const MIMIC_BONUS_HEALTH_MODIFIER: &str = "reliquified_artifacts:mimic_bonus_health";
pub const MIMIC_BONUS_ATTACK_MODIFIER: &str = "reliquified_artifacts:mimic_bonus_attack";

/// Return true if `block_id` matches the chest block `MimiDustItem.useOn` transforms.
/// Upstream checks `state.getBlock() == Blocks.CHEST`.
pub fn is_chest_block(block_id: &str) -> bool {
    block_id == "minecraft:chest"
}

/// Number of relic drops rolled by `MimicHandler.onLivingDrops` for a mimic with `relic_count`.
/// Upstream drops `relicCount == 0 ? 1 : relicCount`.
pub const fn mimic_drop_count(relic_count: u32) -> u32 {
    if relic_count == 0 { 1 } else { relic_count }
}

/// Clean-room tooltip key shown on `reliquified_artifacts:mimi_dust`.
pub const MIMI_DUST_TOOLTIP_KEY: &str = "tooltip.reliquified_artifacts.mimi_dust";
pub const MIMI_DUST_TOOLTIP_FALLBACK: &str =
    "Use on a chest containing relics to awaken a mimic scaled by relic count.";

/// Clean-room tooltip suffix matching `TooltipHandler.onTooltip` for wearable reliquified artifacts.
pub const MODIFIED_TOOLTIP_KEY: &str = "tooltip.reliquified_artifacts.modified";
pub const MODIFIED_TOOLTIP_FALLBACK: &str = "Modified by [Reliquified Artifacts]";

/// Validate a Horizon identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Stat scaling derived when `MimiDustItem.useOn` awakens a chest mimic.
///
/// Exact upstream formula: `bonus = (relic_count as f64).powf(1.7) as f32` added to both
/// `MAX_HEALTH` and `ATTACK_DAMAGE`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MimicStats {
    pub relic_count: u32,
    pub max_health_bonus: f32,
    pub attack_damage_bonus: f32,
}

/// Compute mimic attribute bonuses for `relic_count` transformed items.
/// Returns `None` if `relic_count == 0` (upstream fails without consuming dust).
pub fn compute_mimic_stats(relic_count: u32) -> Option<MimicStats> {
    if relic_count == 0 {
        return None;
    }
    let bonus = (relic_count as f64).powf(1.7) as f32;
    Some(MimicStats {
        relic_count,
        max_health_bonus: bonus,
        attack_damage_bonus: bonus,
    })
}

/// Spark particle RGB for `MimiDustItem.useOn`: `(200 + r%50, 50 + g%50, 200 + b%50)`.
pub fn mimi_dust_spark_rgb(r: u32, g: u32, b: u32) -> [u8; 3] {
    [
        (200 + (r % 50)) as u8,
        (50 + (g % 50)) as u8,
        (200 + (b % 50)) as u8,
    ]
}

/// Spawn pitch for `MimiDustItem.useOn`: `0.75 + rand_unit` (clamped to `[0.0, 1.0]`).
pub fn mimi_dust_spawn_pitch(rand_unit: f32) -> f32 {
    0.75 + rand_unit.clamp(0.0, 1.0)
}

/// Exact `KnockbackHelper.applyKnockback` velocity delta math.
///
/// Subtracts `direction.normalize() * strength` from `velocity` when `strength > 0`
/// and `direction.length_sqr() > 1e-6`.
pub fn compute_knockback_delta(velocity: [f64; 3], direction: [f64; 3], strength: f64) -> [f64; 3] {
    if strength <= 0.0 {
        return velocity;
    }
    let len_sq = direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
    if len_sq <= 1.0e-6 {
        return velocity;
    }
    let inv_len = strength / len_sq.sqrt();
    [
        velocity[0] - direction[0] * inv_len,
        velocity[1] - direction[1] * inv_len,
        velocity[2] - direction[2] * inv_len,
    ]
}

/// Deterministic xorshift64 PRNG for headless/server loot rolls and tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub const fn new(seed: u64) -> Self {
        Self { state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed } }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    pub fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 { 0 } else { (self.next_u64() as usize) % bound }
    }

    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

/// Pick `count` random items from `pool` with replacement using a deterministic seed.
pub fn pick_mimic_loot<'a>(pool: &[&'a str], count: usize, seed: u64) -> Vec<&'a str> {
    if pool.is_empty() || count == 0 {
        return Vec::new();
    }
    let mut rng = Rng::new(seed);
    (0..count).map(|_| pool[rng.next_usize(pool.len())]).collect()
}

/// Ability leveling progress tracker (clean-room model of Relics leveling).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbilityProgress {
    pub level: u32,
    pub max_level: u32,
    pub xp: u32,
}

impl AbilityProgress {
    pub const fn new(max_level: u32) -> Self {
        Self { level: 0, max_level, xp: 0 }
    }

    /// XP required to advance from `level` to `level + 1`: `100 + level * 50`.
    pub const fn xp_for_next(&self) -> u32 {
        if self.level >= self.max_level {
            return 0;
        }
        100 + self.level * 50
    }

    /// Add `amount` XP and return how many levels were gained.
    pub fn add_xp(&mut self, amount: u32) -> u32 {
        let mut gained = 0;
        self.xp = self.xp.saturating_add(amount);
        while self.level < self.max_level {
            let need = self.xp_for_next();
            if self.xp < need {
                break;
            }
            self.xp -= need;
            self.level += 1;
            gained += 1;
        }
        if self.level >= self.max_level {
            self.xp = 0;
        }
        gained
    }
}

/// Vampiric Glove heal calculation: `damage * (lifesteal + streak_count * streak_bonus)`.
pub fn vampiric_lifesteal(damage: f32, lifesteal: f32, streak_count: u32, streak_bonus: f32, max_streak: u32) -> f32 {
    if damage <= 0.0 || lifesteal <= 0.0 {
        return 0.0;
    }
    let stacks = streak_count.min(max_streak) as f32;
    damage * (lifesteal + stacks * streak_bonus.max(0.0))
}

/// Thorn Pendant reflected damage: `incoming * reflect_pct.clamp(0.0, 1.0)`.
pub fn thorn_reflect_damage(incoming: f32, reflect_pct: f32) -> f32 {
    if incoming <= 0.0 {
        return 0.0;
    }
    incoming * reflect_pct.clamp(0.0, 1.0)
}

/// Crystal Heart full-health damage multiplier (`1.0 - resistance` capped to `[0.0, 1.0]`).
pub fn crystal_heart_damage_after(incoming: f32, full_health: bool, resistance_pct: f32) -> f32 {
    if incoming <= 0.0 || !full_health {
        return incoming.max(0.0);
    }
    incoming * (1.0 - resistance_pct.clamp(0.0, 0.9))
}

/// Kitty Slippers reduced fall damage.
pub fn kitty_fall_damage_after(incoming: f32, reduction_pct: f32) -> f32 {
    if incoming <= 0.0 {
        return 0.0;
    }
    incoming * (1.0 - reduction_pct.clamp(0.0, 1.0))
}

/// Antidote Vessel reduced negative effect duration (in ticks, min 1 when input > 0).
pub fn antidote_duration_ticks(ticks: u32, reduction_pct: f32) -> u32 {
    if ticks == 0 {
        return 0;
    }
    let keep = (1.0 - reduction_pct.clamp(0.0, 0.95)).max(0.05);
    ((ticks as f32) * keep).round().max(1.0) as u32
}

/// Villager Hat Golem Guard damage reduction capped by `max_reduction`.
pub fn golem_guard_reduction(golem_count: u32, per_golem: f32, max_reduction: f32) -> f32 {
    ((golem_count as f32) * per_golem.max(0.0)).min(max_reduction.clamp(0.0, 0.95))
}

/// Everlasting Beef / Eternal Steak regeneration cooldown in ticks (20 ticks/s).
pub fn everlasting_food_cooldown_ticks(regen_seconds: f64) -> u32 {
    (regen_seconds.max(1.0) * 20.0).round() as u32
}

/// Running Shoes acceleration speed bonus ramping smoothly over sprint ticks.
pub fn running_shoes_speed_bonus(sprint_ticks: u32, ramp_ticks: u32, max_bonus: f32) -> f32 {
    if ramp_ticks == 0 || max_bonus <= 0.0 {
        return 0.0;
    }
    let t = (sprint_ticks.min(ramp_ticks) as f32) / (ramp_ticks as f32);
    max_bonus * t
}

/// Compute remaining mimic bonus drops tracked for an awakened mimic entity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AwakenedMimic {
    pub relic_count: u32,
    pub loot_ids: Vec<String>,
    pub used_fallback_entity: bool,
}
