//! Slices 12-14: the charging station, the item-air chain and its upgrade slot's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `wrench.rs` slice 4's,
//! `overpressure.rs` slice 5's, `safety_valve.rs` slice 6's, `gauge.rs` slice 7's,
//! `regulator.rs` slice 8's, `flow.rs` slice 9's, `junction.rs` slice 10's and
//! `manometer.rs` slice 11's; each slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `ChargingStationBlockEntity.tickServer`, `PressurizableItem`, `AirCanisterItem`,
//! `PneumaticWrenchItem.onItemUseFirst`, `ManometerItem.onItemUseFirst` and
//! `lib/PneumaticValues`, read 2026-12-17):
//!
//! * a pressurizable item is an air handler: the manometer, the basic air canister and
//!   the pneumatic wrench are all 30,000 mL over 3,000 mL (`AIR_CANISTER_MAX_AIR` /
//!   `AIR_CANISTER_VOLUME` and `PNEUMATIC_WRENCH_MAX_AIR` / `PNEUMATIC_WRENCH_VOLUME`),
//!   so all three are full at 10 bar;
//! * the charging station is a tier-two handler of 1,000 mL that moves at most
//!   `CHARGING_STATION_CHARGE_RATE` (10 mL) a tick between itself and the single item in
//!   its slot, in whichever direction the pressures say, sharing by half the pressure
//!   difference times the receiving handler's volume;
//! * the manometer spends `USAGE_ITEM_MANOMETER` (30 mL) a measured use outside
//!   creative, and below that it refuses with its "out of air" message;
//! * the wrench runs its mod action only above 0.1 bar and spends
//!   `USAGE_PNEUMATIC_WRENCH` (50 mL) a successful action outside creative;
//! * the air canister carries a `ChargeMode` (none, armor, held, held_armor, all),
//!   cycled by a right-click in air, and every `ARMOR_CHARGER_INTERVAL` (20) ticks at
//!   phase 15 it charges the mode's stacks from its own air, equalizing them towards
//!   half the pressure difference, capped by the type's transfer (1,000 mL basic).

use crate::runtime::pressure;

/// The air handler of one pressurizable item: its capacity and volume, in mL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirItem {
    /// The most air it holds (`maxAir`).
    pub max_air: i32,
    /// Its volume, mL (`getBaseVolume`).
    pub volume: i32,
}

impl AirItem {
    /// `maxAir / volume`: the pressure at which the handler is full.
    #[must_use]
    pub fn max_pressure(self) -> f32 {
        pressure(self.max_air, self.volume)
    }
}

/// The manometer's handler (`ManometerItem`'s constructor).
pub const MANOMETER: AirItem = AirItem {
    max_air: 30_000,
    volume: 3_000,
};

/// The basic air canister's handler (`AirCanisterItem.CanisterType.BASIC`).
pub const AIR_CANISTER: AirItem = AirItem {
    max_air: 30_000,
    volume: 3_000,
};

/// `PneumaticValues.VOLUME_CHARGING_STATION`: the station's own handler volume.
pub const CHARGING_STATION_VOLUME: i32 = 1_000;

/// `PneumaticValues.CHARGING_STATION_CHARGE_RATE`: mL moved a tick before upgrades.
pub const CHARGE_RATE: i32 = 10;

/// `PneumaticValues.DEF_SPEED_UPGRADE_MULTIPLIER` (the config default
/// `speed_upgrade_speed_multiplier`): each speed upgrade multiplies a machine's speed by it.
pub const SPEED_UPGRADE_MULTIPLIER: f32 = 1.5;

/// The most speed upgrades the multiplier counts (`Math.min(10, getUpgrades(SPEED))`
/// upstream, even though a machine has four upgrade slots).
pub const MAX_SPEED_UPGRADES: u32 = 10;

/// `AbstractPneumaticCraftBlockEntity.getSpeedMultiplierFromUpgrades`: the per-upgrade
/// multiplier to the power of the installed speed upgrades, capped at ten.
#[must_use]
pub fn speed_multiplier(speed_upgrades: u32) -> f32 {
    SPEED_UPGRADE_MULTIPLIER.powi(speed_upgrades.min(MAX_SPEED_UPGRADES) as i32)
}

/// The charging station's per-tick transfer: upstream's
/// `(int)(CHARGING_STATION_CHARGE_RATE * getSpeedMultiplierFromUpgrades())`.
#[must_use]
pub fn charge_rate(speed_upgrades: u32) -> i32 {
    (CHARGE_RATE as f32 * speed_multiplier(speed_upgrades)) as i32
}

/// `PneumaticValues.USAGE_ITEM_MANOMETER`: mL a measured use costs.
pub const MANOMETER_USAGE: i32 = 30;

/// The pneumatic wrench's handler (`PNEUMATIC_WRENCH_MAX_AIR` /
/// `PNEUMATIC_WRENCH_VOLUME`).
pub const WRENCH: AirItem = AirItem {
    max_air: 30_000,
    volume: 3_000,
};

/// `PneumaticValues.USAGE_PNEUMATIC_WRENCH`: mL a successful mod wrench action costs.
pub const WRENCH_USAGE: i32 = 50;

/// `PneumaticValues.ARMOR_CHARGER_INTERVAL`: ticks between air-canister charges.
pub const CHARGE_INTERVAL: i64 = 20;

/// The interval's phase: `AirCanisterItem.inventoryTick` runs at `gameTime % 20 == 15`.
pub const CHARGE_PHASE: i64 = 15;

/// `AirCanisterItem.CanisterType.BASIC.maxTransfer`: mL one charge moves at most.
pub const CANISTER_MAX_TRANSFER: i32 = 1_000;

/// What a wrench click may do with the wrench's own air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrenchUse {
    /// The mod action does not run: upstream falls back to a vanilla rotation.
    Refused,
    /// The mod action runs and this much air is spent (0 in creative).
    Allowed {
        /// mL to take from the wrench.
        spend: i32,
    },
}

/// `PneumaticWrenchItem.onItemUseFirst`'s air gate: the mod wrench action needs more
/// than 0.1 bar of pressure, and a successful one spends [`WRENCH_USAGE`] mL outside
/// creative. Creative still needs the pressure: the gate is before the creative test.
#[must_use]
pub fn wrench_use(item_air: i32, creative: bool) -> WrenchUse {
    if pressure(item_air, WRENCH.volume) > 0.1 {
        WrenchUse::Allowed {
            spend: if creative { 0 } else { WRENCH_USAGE },
        }
    } else {
        WrenchUse::Refused
    }
}

/// `AirCanisterItem.ChargeMode`: which carried stacks a canister charges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChargeMode {
    /// Charges nothing.
    #[default]
    None,
    /// Head, legs and feet.
    Armor,
    /// Main and off hand.
    Held,
    /// Both of the above.
    HeldAndArmor,
    /// Both, plus the whole inventory.
    All,
}

impl ChargeMode {
    /// The cycle order, as `ChargeMode.values()`.
    pub const ALL: [ChargeMode; 5] = [
        ChargeMode::None,
        ChargeMode::Armor,
        ChargeMode::Held,
        ChargeMode::HeldAndArmor,
        ChargeMode::All,
    ];

    /// `nextMode`: the next value in the cycle, wrapping.
    #[must_use]
    pub fn next(self) -> ChargeMode {
        let index = Self::ALL
            .into_iter()
            .position(|mode| mode == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    /// The name in the item's saved data (`StringRepresentable.getSerializedName`).
    #[must_use]
    pub fn serialized(self) -> &'static str {
        match self {
            ChargeMode::None => "none",
            ChargeMode::Armor => "armor",
            ChargeMode::Held => "held",
            ChargeMode::HeldAndArmor => "held_armor",
            ChargeMode::All => "all",
        }
    }

    /// The mode a saved name reads back as; `None` for an unknown name (upstream's
    /// codec would refuse the whole stack, this port reads its default instead).
    #[must_use]
    pub fn from_serialized(name: &str) -> Option<ChargeMode> {
        Self::ALL.into_iter().find(|mode| mode.serialized() == name)
    }

    /// `shouldChargeArmor`.
    #[must_use]
    pub fn charges_armor(self) -> bool {
        matches!(
            self,
            ChargeMode::Armor | ChargeMode::HeldAndArmor | ChargeMode::All
        )
    }

    /// `shouldChargeHeldItem`.
    #[must_use]
    pub fn charges_held(self) -> bool {
        matches!(
            self,
            ChargeMode::Held | ChargeMode::HeldAndArmor | ChargeMode::All
        )
    }

    /// Whether the whole inventory is charged too (`ChargeMode.ALL`).
    #[must_use]
    pub fn charges_all(self) -> bool {
        self == ChargeMode::All
    }
}

/// What one charging-station tick did to the item in its slot and to its own air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charge {
    /// The air the item holds after the tick.
    pub item_air: i32,
    /// The air the station holds after the tick.
    pub station_air: i32,
    /// Whether the station sent air into the item.
    pub charging: bool,
    /// Whether the item sent air into the station.
    pub discharging: bool,
}

/// One tick of `ChargingStationBlockEntity.tickServer`'s charge loop, on the item in the
/// station's slot: the new item air, the new station air, and which way the air moved.
///
/// The branch order and every cap are upstream's: the near-empty station drains the item
/// (the last rounding bit is lost, not stored); a higher-pressure item discharges into the
/// station, capped by half the pressure difference over the **station's** volume; a
/// lower-pressure item charges from it, capped by half the difference over the **item's**
/// volume and boosted above 15 bar.
#[must_use]
pub fn charge(station_air: i32, item_air: i32, item: AirItem, transfer: i32) -> Charge {
    let station_pressure = pressure(station_air, CHARGING_STATION_VOLUME);
    let item_pressure = pressure(item_air, item.volume);
    let delta = (station_pressure - item_pressure).abs() / 2.0;
    let mut tick = Charge {
        item_air,
        station_air,
        charging: false,
        discharging: false,
    };
    // `PneumaticCraftUtils.epsilonEquals(f, 0)`: |f| < 0.0001.
    if station_pressure.abs() < 0.0001 && delta < 0.1 {
        // The rounding kludge: the last tiny bit leaves the item and is lost.
        tick.item_air = 0;
    } else if item_pressure > station_pressure + 0.01 && item_pressure > 0.0 {
        let share = (delta * CHARGING_STATION_VOLUME as f32) as i32;
        let moved = transfer.min(item_air).min(share);
        tick.item_air -= moved;
        tick.station_air += moved;
        tick.discharging = true;
    } else if item_pressure < station_pressure - 0.01 && item_pressure < item.max_pressure() {
        let boost = if station_pressure < 15.0 {
            1.0
        } else {
            1.0 + (station_pressure - 15.0) / 5.0
        };
        let rate = (transfer as f32 * boost) as i32;
        let room = item.max_air - item_air;
        let share = (delta * item.volume as f32) as i32;
        let moved = rate.min(station_air).min(room).min(share);
        tick.item_air += moved;
        tick.station_air -= moved;
        tick.charging = true;
    }
    tick
}

/// One `AirCanisterItem.tryChargeItem` step: the canister `src` charges `dest`.
///
/// Only when `dest` is below its max pressure and at least 0.01 bar below `src`: the
/// destination is equalized towards half the pressure difference (never past its max),
/// moving at most `max_transfer`, and never more than the source holds (a handler
/// clamps at zero; this rule must not create air). Returns `(src_air, dest_air)`.
#[must_use]
pub fn try_charge(
    src_air: i32,
    src: AirItem,
    dest_air: i32,
    dest: AirItem,
    max_transfer: i32,
) -> (i32, i32) {
    let src_pressure = pressure(src_air, src.volume);
    let dest_pressure = pressure(dest_air, dest.volume);
    if dest_pressure >= dest.max_pressure() || dest_pressure - src_pressure >= -0.01 {
        return (src_air, dest_air);
    }
    let target_pressure = ((src_pressure + dest_pressure) / 2.0).min(dest.max_pressure());
    let target_air = (target_pressure * dest.volume as f32) as i32;
    // The handler clamps at zero, so the source gives only what it has: no air is made.
    let moved = (target_air - dest_air)
        .clamp(0, max_transfer)
        .min(src_air.max(0));
    (src_air - moved, dest_air + moved)
}

/// The box of the block above `pos`, where a dispenser-upgraded station charges its pad
/// (`ChargingStationBlockEntity.findChargeable`'s `new AABB(getBlockPos().above())`):
/// `[min, max]`, in blocks.
#[must_use]
pub fn pad_box(pos: [i32; 3]) -> [[f64; 3]; 2] {
    let [x, y, z] = pos.map(f64::from);
    [[x, y + 1.0, z], [x + 1.0, y + 2.0, z + 1.0]]
}

/// Whether an entity's bounding box meets the pad (`AABB.intersects`): a player standing on
/// the station and an item dropped on it do; strict on every axis, as vanilla's is.
#[must_use]
pub fn on_pad(pos: [i32; 3], entity: [[f64; 3]; 2]) -> bool {
    let [pad_min, pad_max] = pad_box(pos);
    let [min, max] = entity;
    (0..3).all(|axis| pad_min[axis] < max[axis] && pad_max[axis] > min[axis])
}

/// The station's charge loop over several handlers (`tickServer`'s for-loop over
/// `findChargeable`): each handler is charged against the station's air as the handlers
/// before it left it. Returns the station's air and each handler's air, in order.
#[must_use]
pub fn charge_all(station_air: i32, handlers: &[(i32, AirItem)], transfer: i32) -> (i32, Vec<i32>) {
    let mut station = station_air;
    let mut airs = Vec::with_capacity(handlers.len());
    for &(item_air, item) in handlers {
        let tick = charge(station, item_air, item, transfer);
        station = tick.station_air;
        airs.push(tick.item_air);
    }
    (station, airs)
}

/// What a manometer click may do with the item's own air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// The readout runs and this much air (outside creative) is spent.
    Allowed {
        /// mL to take from the item; 0 in creative.
        spend: i32,
    },
    /// Below one use: upstream prints its out-of-air message and fails the click.
    OutOfAir,
}

/// `ManometerItem.onItemUseFirst`'s air gate: 30 mL are needed to measure, and creative
/// spends none - but the air check comes **first** upstream, so an empty manometer refuses
/// even in creative.
#[must_use]
pub fn measure(item_air: i32, creative: bool) -> Measure {
    if item_air < MANOMETER_USAGE {
        Measure::OutOfAir
    } else if creative {
        Measure::Allowed { spend: 0 }
    } else {
        Measure::Allowed {
            spend: MANOMETER_USAGE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manometer_and_the_canister_are_thirty_thousand_over_three_thousand() {
        assert_eq!(MANOMETER.max_air, 30_000);
        assert_eq!(MANOMETER.volume, 3_000);
        assert_eq!(MANOMETER.max_pressure(), 10.0);
        assert_eq!(AIR_CANISTER, MANOMETER);
    }

    #[test]
    fn the_station_charges_an_empty_item_and_keeps_what_it_gave() {
        let tick = charge(19_000, 0, MANOMETER, CHARGE_RATE);
        assert!(tick.charging, "an empty item is charged");
        assert!(!tick.discharging);
        assert!(tick.item_air > 0);
        // Nothing is created: what the item gained the station lost.
        assert_eq!(tick.item_air + tick.station_air, 19_000);
    }

    #[test]
    fn the_charge_stops_at_the_items_max() {
        let (mut station, mut air) = (50_000, 0);
        for _ in 0..10_000 {
            let tick = charge(station, air, MANOMETER, CHARGE_RATE);
            station = tick.station_air;
            air = tick.item_air;
        }
        assert_eq!(air, 30_000, "the manometer stops full");
        assert_eq!(station, 20_000, "and the station keeps the rest");
    }

    #[test]
    fn a_full_item_discharges_into_an_empty_station() {
        let tick = charge(0, 30_000, MANOMETER, CHARGE_RATE);
        assert!(tick.discharging, "a fuller item gives");
        assert!(!tick.charging);
        assert!(tick.item_air < 30_000);
        assert_eq!(tick.item_air + tick.station_air, 30_000);
    }

    #[test]
    fn the_rate_is_boosted_above_fifteen_bar() {
        // Both are capped by half the pressure difference over the item's volume at these
        // pressures, so the boost shows as exactly twice the air.
        let low = charge(10_000, 0, MANOMETER, CHARGE_RATE);
        let high = charge(20_000, 0, MANOMETER, CHARGE_RATE);
        assert_eq!(low.item_air, 10);
        assert_eq!(high.item_air, 20);
    }

    #[test]
    fn a_nearly_empty_station_drains_the_item() {
        // The station at 0 bar and the item at 0.05 bar: the rounding kludge empties it.
        let tick = charge(0, 150, MANOMETER, CHARGE_RATE);
        assert_eq!(tick.item_air, 0);
        assert!(!tick.charging && !tick.discharging);
    }

    #[test]
    fn the_manometer_needs_thirty_to_measure_and_never_spends_in_creative() {
        assert_eq!(measure(0, false), Measure::OutOfAir);
        assert_eq!(measure(29, false), Measure::OutOfAir);
        assert_eq!(measure(30, false), Measure::Allowed { spend: 30 });
        assert_eq!(measure(30_000, true), Measure::Allowed { spend: 0 });
        // Upstream checks the air before the creative test: empty refuses either way.
        assert_eq!(measure(0, true), Measure::OutOfAir);
    }

    #[test]
    fn the_wrench_is_the_same_handler_and_needs_more_than_a_tenth_of_a_bar() {
        assert_eq!(WRENCH, MANOMETER);
        assert_eq!(WRENCH.max_pressure(), 10.0);
        assert_eq!(wrench_use(0, false), WrenchUse::Refused);
        // 300 mL over 3,000 is exactly 0.1 bar: not more than 0.1, so refused.
        assert_eq!(wrench_use(300, false), WrenchUse::Refused);
        assert_eq!(
            wrench_use(301, false),
            WrenchUse::Allowed {
                spend: WRENCH_USAGE
            }
        );
        // Creative needs the pressure too, but spends nothing.
        assert_eq!(wrench_use(301, true), WrenchUse::Allowed { spend: 0 });
        assert_eq!(wrench_use(0, true), WrenchUse::Refused);
    }

    #[test]
    fn the_canister_modes_cycle_through_all_five_and_read_back() {
        let mut mode = ChargeMode::None;
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(mode);
            mode = mode.next();
        }
        assert_eq!(seen, ChargeMode::ALL);
        assert_eq!(mode, ChargeMode::None, "the cycle wraps");
        for mode in ChargeMode::ALL {
            assert_eq!(ChargeMode::from_serialized(mode.serialized()), Some(mode));
        }
        assert_eq!(
            ChargeMode::from_serialized("held_armor"),
            Some(ChargeMode::HeldAndArmor)
        );
        assert_eq!(ChargeMode::from_serialized("bogus"), None);
        assert_eq!(ChargeMode::default(), ChargeMode::None);
    }

    #[test]
    fn the_mode_decides_what_is_charged() {
        let armor: Vec<bool> = ChargeMode::ALL.iter().map(|m| m.charges_armor()).collect();
        assert_eq!(armor, [false, true, false, true, true]);
        let held: Vec<bool> = ChargeMode::ALL.iter().map(|m| m.charges_held()).collect();
        assert_eq!(held, [false, false, true, true, true]);
        let all: Vec<bool> = ChargeMode::ALL.iter().map(|m| m.charges_all()).collect();
        assert_eq!(all, [false, false, false, false, true]);
    }

    #[test]
    fn a_canister_charge_moves_up_to_its_transfer_and_conserves_air() {
        // The basic canister into an empty manometer: half the pressure difference is
        // 5,000 mL, over the 1,000 mL transfer cap.
        let (src, dest) = try_charge(10_000, AIR_CANISTER, 0, MANOMETER, CANISTER_MAX_TRANSFER);
        assert_eq!((src, dest), (9_000, 1_000));
        // Below the cap the move is the exact half-difference (500 mL each way).
        let (src, dest) = try_charge(1_000, AIR_CANISTER, 0, MANOMETER, CANISTER_MAX_TRANSFER);
        assert_eq!((src, dest), (500, 500));
        assert_eq!(src + dest, 1_000, "no air is created or lost");
    }

    #[test]
    fn a_canister_charge_stops_at_the_destinations_max_and_its_own_pressure() {
        // A full destination takes nothing.
        assert_eq!(
            try_charge(
                30_000,
                AIR_CANISTER,
                30_000,
                MANOMETER,
                CANISTER_MAX_TRANSFER
            ),
            (30_000, 30_000)
        );
        // Within 0.01 bar the rule does nothing (upstream's pressure epsilon).
        assert_eq!(
            try_charge(1_000, AIR_CANISTER, 990, MANOMETER, CANISTER_MAX_TRANSFER),
            (1_000, 990)
        );
        // A larger destination would target more air than the source holds: the source
        // gives only what it has and never goes negative (no air is created).
        let big = AirItem {
            max_air: 120_000,
            volume: 12_000,
        };
        let (src, dest) = try_charge(100, AIR_CANISTER, 0, big, CANISTER_MAX_TRANSFER);
        assert_eq!((src, dest), (0, 100));
    }

    #[test]
    fn the_canister_charges_on_upstreams_interval_phase() {
        assert_eq!(CHARGE_INTERVAL, 20);
        assert_eq!(CHARGE_PHASE, 15);
    }

    #[test]
    fn a_speed_upgrade_multiplies_the_charge_rate_by_one_and_a_half() {
        assert_eq!(speed_multiplier(0), 1.0);
        assert_eq!(charge_rate(0), CHARGE_RATE);
        assert_eq!(speed_multiplier(1), 1.5);
        assert_eq!(charge_rate(1), 15);
        // Two upgrades: 10 * 2.25 = 22.5, truncated as upstream's `(int)` cast does.
        assert_eq!(speed_multiplier(2), 2.25);
        assert_eq!(charge_rate(2), 22);
        // The station's four upgrade slots at most: 10 * 5.0625 = 50.625 -> 50.
        assert_eq!(speed_multiplier(4), 5.0625);
        assert_eq!(charge_rate(4), 50);
    }

    #[test]
    fn the_speed_multiplier_is_capped_at_ten_upgrades() {
        assert_eq!(MAX_SPEED_UPGRADES, 10);
        assert!(speed_multiplier(9) < speed_multiplier(10));
        assert_eq!(speed_multiplier(11), speed_multiplier(10));
        assert_eq!(speed_multiplier(100), speed_multiplier(10));
    }

    #[test]
    fn the_pad_is_the_block_above_the_station() {
        assert_eq!(
            pad_box([10, 64, -3]),
            [[10.0, 65.0, -3.0], [11.0, 66.0, -2.0]],
            "new AABB(pos.above()): one block, one block up"
        );
    }

    #[test]
    fn a_handler_standing_or_dropped_on_the_station_is_on_the_pad() {
        let station = [10, 64, -3];
        // A player: 0.6 wide and 1.8 tall, feet on the station's top face.
        assert!(on_pad(station, [[10.2, 65.0, -2.8], [10.8, 66.8, -2.2]]));
        // A dropped item: a small box just above the same face.
        assert!(on_pad(
            station,
            [[10.25, 65.0, -2.75], [10.75, 65.25, -2.25]]
        ));
        // Beside the station, and under it: neither is on the pad.
        assert!(!on_pad(station, [[11.2, 65.0, -2.8], [11.8, 66.8, -2.2]]));
        assert!(!on_pad(station, [[10.2, 63.0, -2.8], [10.8, 64.8, -2.2]]));
        // AABB.intersects is strict: a box that only touches the pad's boundary misses it.
        assert!(!on_pad(station, [[10.0, 66.0, -3.0], [11.0, 67.0, -2.0]]));
    }

    #[test]
    fn the_station_charges_every_handler_from_what_is_left() {
        let (station, airs) = charge_all(19_000, &[(0, MANOMETER), (0, MANOMETER)], CHARGE_RATE);
        assert_eq!(airs.len(), 2);
        assert!(airs[0] > 0 && airs[1] > 0, "both are charged: {airs:?}");
        // No air is made: the station keeps what the two items did not take.
        assert_eq!(station + airs[0] + airs[1], 19_000);
        // The second is charged against the station the first left: less pressure, less air.
        assert!(airs[1] < airs[0], "the second got {airs:?}");
        let first = charge(19_000, 0, MANOMETER, CHARGE_RATE);
        let second = charge(first.station_air, 0, MANOMETER, CHARGE_RATE);
        assert_eq!(airs, [first.item_air, second.item_air]);
        // Nothing to give: an empty station charges nothing.
        assert_eq!(
            charge_all(0, &[(0, MANOMETER), (0, MANOMETER)], CHARGE_RATE),
            (0, vec![0, 0])
        );
    }
}
