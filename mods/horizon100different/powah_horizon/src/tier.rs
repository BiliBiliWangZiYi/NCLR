//! Upstream's `Tier` and the default energy numbers (`DefaultEnergies`,
//! `PowahConfig`): every value is a per-tier scale times a factor.
//!
//! Upstream keeps them as `long`. Every default fits an `i32` (the biggest is
//! the Nitro battery's 2,000,000,000 FE); the creative tier's `Energy.MAX`
//! stands as [`CREATIVE`].

/// `Tier.values()`, in order, by the block id suffix.
pub(crate) const TIERS: [&str; 8] = ["starter", "basic", "hardened", "blazing", "niotic", "spirited", "nitro", "creative"];

/// `Tier.getNormalVariants()`: every tier but creative.
pub(crate) const NORMAL: usize = 7;

pub(crate) const CREATIVE_TIER: usize = 7;

/// `Energy.MAX` for the creative tier: unlimited.
pub(crate) const CREATIVE: i64 = 9_000_000_000_000_000_000;

/// `Tier.getColor()`.
pub(crate) const COLORS: [u32; 8] = [0xA7A7A7, 0xA3AB9F, 0xBBA993, 0xE4B040, 0x13EED2, 0xAFE241, 0xD7746C, 0x8D29AD];

/// `baseScaling()`.
const BASE: [i64; 7] = [1, 4, 10, 40, 100, 400, 2000];
/// `baseSlowScaling()`.
const BASE_SLOW: [i64; 7] = [1, 3, 5, 10, 20, 40, 100];

/// A `TieredEnergyValues`: one value per normal tier, `CREATIVE` for creative.
#[derive(Clone, Copy)]
pub(crate) struct Tiered([i64; 7]);

impl Tiered {
    const fn scaled(base: [i64; 7], factor: i64) -> Self {
        let mut out = [0; 7];
        let mut i = 0;
        while i < 7 {
            out[i] = base[i] * factor;
            i += 1;
        }
        Tiered(out)
    }

    const fn copy(self, factor: i64) -> Self {
        Self::scaled(self.0, factor)
    }

    pub(crate) const fn get(self, tier: usize) -> i64 {
        if tier >= NORMAL { CREATIVE } else { self.0[tier] }
    }
}

// SOURCE VALUES
pub(crate) const PASSIVE_PRODUCTION: Tiered = Tiered::scaled(BASE_SLOW, 20);
pub(crate) const ACTIVE_PRODUCTION: Tiered = Tiered::scaled(BASE, 20);
pub(crate) const REACTOR_PRODUCTION: Tiered = Tiered::scaled(BASE, 250);
pub(crate) const ENERGIZING_TRANSFER: Tiered = Tiered::scaled(BASE, 100);

// DERIVED VALUES
pub(crate) const GENERATOR_CAPACITY: Tiered = ACTIVE_PRODUCTION.copy(1000);
pub(crate) const REACTOR_CAPACITY: Tiered = REACTOR_PRODUCTION.copy(1000);
pub(crate) const GENERATOR_TRANSFER: Tiered = ACTIVE_PRODUCTION.copy(4);
pub(crate) const REACTOR_TRANSFER: Tiered = REACTOR_PRODUCTION.copy(4);

// DEVICES
pub(crate) const CABLE_TRANSFER: Tiered = REACTOR_PRODUCTION.copy(2);
pub(crate) const BATTERY_CAPACITY: Tiered = REACTOR_PRODUCTION.copy(4000);
pub(crate) const BATTERY_TRANSFER: Tiered = CABLE_TRANSFER.copy(2);
pub(crate) const CHARGING_TRANSFER: Tiered = CABLE_TRANSFER;
pub(crate) const ENERGIZING_CAPACITY: Tiered = ENERGIZING_TRANSFER.copy(100);

/// `PowahConfig.devices.energy_cells`.
pub(crate) const ENERGY_CELL_CAPACITY: Tiered = BATTERY_CAPACITY;
pub(crate) const ENERGY_CELL_TRANSFER: Tiered = BATTERY_TRANSFER;

/// The tier of a block or item id ending in `_<tier>`.
pub(crate) fn tier_of(id: &str) -> Option<usize> {
    let suffix = id.rsplit('_').next()?;
    TIERS.iter().position(|t| *t == suffix)
}
