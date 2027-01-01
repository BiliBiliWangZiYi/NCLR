//! Slice 18: the thermal compressor's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `heat.rs` slice 16's and
//! `vortex.rs` slice 17's; each slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `ThermalCompressorBlockEntity`, `ThermalCompressorBlock`,
//! `HeatExchangerLogicTicking`, read 2026-12-21):
//!
//! * the thermal compressor is an air handler of 5,000 mL at
//!   `PressureTier.TIER_ONE_HALF` (danger 10, critical 12) that connects air only on
//!   the Y axis (`canConnectPneumatic(side) { side.getAxis() == Axis.Y }`);
//! * four hull exchangers, thermal capacity 2, one per horizontal side, indexed by
//!   `side.get2DDataValue()` (south 0, west 1, north 2, east 3);
//! * two connectors, thermal resistance 200: the first joins north and south, the
//!   second east and west; each hull exchanger is connected to its connector;
//! * every tick the four hull exchangers tick, then the two connectors, then each
//!   opposing pair (north/south first, then east/west) turns its temperature
//!   difference into air - `diff < 10 ? 0 : diff * 0.05` mL - and equalises by a
//!   fifth of that air as heat, the hotter side losing what the colder gains;
//! * the air is kept in a per-axis `double` accumulator and added to the handler a
//!   whole millilitre at a time (`if (airGenerated > 1.0)`).
//!
//! The two pairs are upstream's `equaliseHeat(NORTH, generatePressure(NORTH))` and
//! the same for `EAST`; the argument is evaluated first, so a pair generates before
//! it equalises, and the north pair does both before the east pair is read.

use crate::heat::{self, Exchanger};
use crate::tubes::Side;

/// The air handler's volume (`PneumaticValues.VOLUME_THERMAL_COMPRESSOR`).
pub const VOLUME: i32 = 5_000;
/// `PressureTier.TIER_ONE_HALF.getDangerPressure`.
pub const DANGER_PRESSURE: f32 = 10.0;
/// `PressureTier.TIER_ONE_HALF.getCriticalPressure`.
pub const CRITICAL_PRESSURE: f32 = 12.0;
/// Every hull exchanger's thermal capacity (`setThermalCapacity(2)`).
pub const EXCHANGER_CAPACITY: f64 = 2.0;
/// Each connector's thermal resistance (`connector.setThermalResistance(200)`).
pub const CONNECTOR_RESISTANCE: f64 = 200.0;
/// `ThermalCompressorBlockEntity.AIR_GEN_MULTIPLIER`: mL per degree of difference.
pub const AIR_GEN_MULTIPLIER: f64 = 0.05;
/// The smallest difference that makes air (`diff < 10 ? 0`).
pub const MIN_DIFFERENCE: f64 = 10.0;
/// `heatToAdd = airProduced / 5.0`: a fifth of the air, in kelvin of exchange.
pub const HEAT_PER_AIR: f64 = 5.0;

/// The four hull exchangers in upstream's array order (`get2DDataValue`): south,
/// west, north, east.
pub const HULL_SIDES: [Side; 4] = [Side::South, Side::West, Side::North, Side::East];

/// Whether the air handler accepts a pressure connection on `side`
/// (`canConnectPneumatic`: the Y axis only).
#[must_use]
pub fn connects(side: Side) -> bool {
    matches!(side, Side::Up | Side::Down)
}

/// The pair a side belongs to, as its `airGenerated` index: north/south is the Z
/// pair (1), east/west the X pair (0) - `side.getAxis() == Axis.Z ? 1 : 0`.
#[must_use]
pub fn pair_axis(side: Side) -> Option<usize> {
    match side {
        Side::North | Side::South => Some(1),
        Side::East | Side::West => Some(0),
        Side::Up | Side::Down => None,
    }
}

/// The air one tick makes from a pair's two temperatures:
/// `|t1 - t2| < 10 ? 0 : |t1 - t2| * 0.05`.
#[must_use]
pub fn air_produced(t1: f64, t2: f64) -> f64 {
    let difference = (t1 - t2).abs();
    if difference < MIN_DIFFERENCE {
        0.0
    } else {
        difference * AIR_GEN_MULTIPLIER
    }
}

/// The heat a produced amount equalises with: `airProduced / 5.0`.
#[must_use]
pub fn heat_moved(air_produced: f64) -> f64 {
    air_produced / HEAT_PER_AIR
}

/// The pair equalisation (`equaliseHeat`): the hotter side loses the moved heat, the
/// colder gains it; answers the heat moved per side.
pub fn equalise(h1: &mut Exchanger, h2: &mut Exchanger, air_produced: f64) -> f64 {
    let heat = heat_moved(air_produced);
    if h1.temperature > h2.temperature {
        h1.add_heat(-heat);
        h2.add_heat(heat);
    } else {
        h1.add_heat(heat);
        h2.add_heat(-heat);
    }
    heat
}

/// The per-axis air accumulators (`airGenerated[2]`): a double per pair, carrying the
/// fraction under one millilitre between ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AirGenerated([f64; 2]);

impl AirGenerated {
    /// Two empty accumulators.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The two carried fractions, X then Z, as a saved compound keeps them.
    #[must_use]
    pub fn from_parts(x: f64, z: f64) -> Self {
        Self([x, z])
    }

    /// The two carried fractions, X then Z.
    #[must_use]
    pub fn parts(self) -> [f64; 2] {
        self.0
    }

    /// The fraction carried for `side`'s pair.
    #[must_use]
    pub fn get(self, side: Side) -> f64 {
        pair_axis(side).map_or(0.0, |axis| self.0[axis])
    }

    /// `generatePressure`'s accumulator half: add `produced` to the side's pair and
    /// answer the whole millilitres to give the handler (only above one mL).
    pub fn add(&mut self, side: Side, produced: f64) -> i32 {
        let Some(axis) = pair_axis(side) else {
            return 0;
        };
        self.0[axis] += produced;
        if self.0[axis] > 1.0 {
            let whole = self.0[axis] as i32;
            self.0[axis] -= f64::from(whole);
            return whole;
        }
        0
    }
}

/// The four hull exchangers and the two connectors, in upstream's tick order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exchangers {
    /// The hull exchangers in [`HULL_SIDES`] order.
    pub hull: [Exchanger; 4],
    /// The north/south connector.
    pub connector_ns: Exchanger,
    /// The east/west connector.
    pub connector_ew: Exchanger,
}

/// What one exchange tick answers: the heat each connected hull neighbour receives,
/// per hull side in [`HULL_SIDES`] order, and the air the handler gains.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exchange {
    /// One entry per hull side: the heat queued to each of its neighbours.
    pub links: [Vec<f64>; 4],
    /// The whole millilitres the handler gains this tick.
    pub air: i32,
}

impl Exchangers {
    /// The thermal compressor's exchangers, all at `temperature`.
    #[must_use]
    pub fn at(temperature: f64) -> Self {
        let hull = || Exchanger::new(EXCHANGER_CAPACITY, heat::DEFAULT_RESISTANCE, temperature);
        Self {
            hull: [hull(), hull(), hull(), hull()],
            connector_ns: Exchanger::new(1.0, CONNECTOR_RESISTANCE, temperature),
            connector_ew: Exchanger::new(1.0, CONNECTOR_RESISTANCE, temperature),
        }
    }

    /// The hull exchanger of a horizontal side (`getHeatExchanger`).
    #[must_use]
    pub fn hull(&self, side: Side) -> Option<Exchanger> {
        HULL_SIDES
            .into_iter()
            .position(|hull| hull == side)
            .map(|index| self.hull[index])
    }

    /// One tick of upstream's `tickServer` heat order: the four hull exchangers, then
    /// the two connectors, then the two pairs (north/south, east/west), each
    /// generating air and equalising its heat.
    pub fn exchange(
        &mut self,
        links: &[Vec<Exchanger>; 4],
        generated: &mut AirGenerated,
    ) -> Exchange {
        let mut exchange = Exchange::default();
        // 1. The four hull exchangers, in upstream's array order. Each is connected to
        //    its pair's connector and to whatever stands beside that side, then the
        //    ambient behaviour ticks: the same one-sided 300 K node the other machines
        //    use (deviations 4 and 78).
        for (index, hull_links) in links.iter().enumerate() {
            let north_south = matches!(HULL_SIDES[index], Side::North | Side::South);
            let connector = if north_south {
                self.connector_ns
            } else {
                self.connector_ew
            };
            let mut neighbours = hull_links.clone();
            neighbours.push(connector);
            let received = heat::node_tick(&mut self.hull[index], &neighbours);
            let (link_received, connector_received) = received.split_at(hull_links.len());
            if let Some(delta) = connector_received.first() {
                if north_south {
                    self.connector_ns.add_heat(*delta);
                } else {
                    self.connector_ew.add_heat(*delta);
                }
            }
            let ambient = heat::ambient_air();
            let dispersion = heat::divider(neighbours.len());
            let delta = heat::exchange(&ambient, &self.hull[index], dispersion);
            self.hull[index].add_heat(delta);
            exchange.links[index] = link_received.to_vec();
        }
        // 2. The two connectors, north/south first: each exchanges with its two hulls.
        let (south, north) = (self.hull[0], self.hull[2]);
        let received = heat::node_tick(&mut self.connector_ns, &[north, south]);
        self.hull[2].add_heat(received[0]);
        self.hull[0].add_heat(received[1]);
        let (west, east) = (self.hull[1], self.hull[3]);
        let received = heat::node_tick(&mut self.connector_ew, &[east, west]);
        self.hull[3].add_heat(received[0]);
        self.hull[1].add_heat(received[1]);
        // 3. Each pair makes its air and equalises: north/south, then east/west, in
        //    upstream's argument order.
        for (index, opposite, side) in [(2, 0, Side::North), (3, 1, Side::East)] {
            let mut first = self.hull[index];
            let mut second = self.hull[opposite];
            let produced = air_produced(first.temperature, second.temperature);
            exchange.air += generated.add(side, produced);
            equalise(&mut first, &mut second, produced);
            self.hull[index] = first;
            self.hull[opposite] = second;
        }
        exchange
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::AMBIENT_TEMPERATURE;

    #[test]
    fn the_thermal_compressor_connects_air_only_up_and_down() {
        assert!(connects(Side::Up), "the handler's faces are the Y axis");
        assert!(connects(Side::Down));
        assert!(!connects(Side::North));
        assert!(!connects(Side::South));
        assert!(!connects(Side::East));
        assert!(!connects(Side::West));
    }

    #[test]
    fn the_four_hull_exchangers_are_upstreams_sides() {
        assert_eq!(
            HULL_SIDES,
            [Side::South, Side::West, Side::North, Side::East],
            "get2DDataValue order"
        );
        assert_eq!(pair_axis(Side::North), Some(1), "north/south is the Z pair");
        assert_eq!(pair_axis(Side::South), Some(1));
        assert_eq!(pair_axis(Side::East), Some(0), "east/west is the X pair");
        assert_eq!(pair_axis(Side::West), Some(0));
        assert_eq!(pair_axis(Side::Up), None, "no exchanger on the Y axis");
    }

    #[test]
    fn air_is_made_from_a_difference_of_ten_degrees_or_more() {
        assert_eq!(air_produced(300.0, 300.0), 0.0);
        assert_eq!(air_produced(300.0, 309.9), 0.0, "under ten degrees");
        assert_eq!(air_produced(300.0, 310.0), 0.5, "exactly ten degrees");
        assert!(
            (air_produced(400.0, 300.0) - 5.0).abs() < 1e-12,
            "the difference is absolute: {}",
            air_produced(400.0, 300.0)
        );
        assert!(
            (air_produced(300.0, 400.0) - 5.0).abs() < 1e-12,
            "either side may be the hot one"
        );
    }

    #[test]
    fn a_pair_equalises_a_fifth_of_the_air_it_makes() {
        assert_eq!(heat_moved(5.0), 1.0);
        assert_eq!(heat_moved(0.0), 0.0);
        // Capacity 2: 1 K of heat moves the temperature by 0.5 K.
        let mut hot = Exchanger::new(EXCHANGER_CAPACITY, heat::DEFAULT_RESISTANCE, 400.0);
        let mut cold = Exchanger::new(EXCHANGER_CAPACITY, heat::DEFAULT_RESISTANCE, 300.0);
        assert_eq!(equalise(&mut hot, &mut cold, 5.0), 1.0);
        assert_eq!(hot.temperature, 399.5, "the hotter side loses");
        assert_eq!(cold.temperature, 300.5, "the colder side gains");
        // The direction follows the temperatures, not the argument order.
        assert_eq!(equalise(&mut cold, &mut hot, 5.0), 1.0);
        assert_eq!(cold.temperature, 301.0);
        assert_eq!(hot.temperature, 399.0);
    }

    #[test]
    fn the_air_accumulator_keeps_the_fraction_under_one_millilitre() {
        let mut generated = AirGenerated::new();
        assert_eq!(generated.add(Side::North, 0.75), 0, "under one mL");
        assert_eq!(generated.add(Side::South, 0.5), 1, "1.25 mL: one whole");
        assert_eq!(generated.get(Side::North), 0.25, "the fraction carries");
        // Upstream's test is `> 1.0`, so exactly one adds nothing.
        let mut generated = AirGenerated::new();
        assert_eq!(generated.add(Side::East, 1.0), 0);
        assert_eq!(generated.add(Side::East, 0.25), 1);
        assert_eq!(generated.get(Side::East), 0.25);
        // The two pairs are independent.
        let mut generated = AirGenerated::new();
        assert_eq!(generated.add(Side::North, 0.75), 0);
        assert_eq!(generated.add(Side::East, 0.75), 0);
        assert_eq!(generated.get(Side::North), 0.75);
        assert_eq!(generated.get(Side::East), 0.75);
        // A side with no exchanger has no pair to feed.
        assert_eq!(generated.add(Side::Up, 5.0), 0);
    }

    #[test]
    fn a_hot_pair_makes_air_and_equalises_itself() {
        let mut exchangers = Exchangers::at(AMBIENT_TEMPERATURE);
        assert_eq!(
            exchangers.hull(Side::North).unwrap().capacity,
            EXCHANGER_CAPACITY
        );
        assert_eq!(exchangers.connector_ns.resistance, CONNECTOR_RESISTANCE);
        assert_eq!(
            exchangers.hull(Side::Up),
            None,
            "no exchanger on the Y axis"
        );
        exchangers.hull[2] = Exchanger::new(EXCHANGER_CAPACITY, heat::DEFAULT_RESISTANCE, 500.0);
        let mut generated = AirGenerated::new();
        let mut air = 0;
        for _ in 0..200 {
            let exchange = exchangers.exchange(
                &[Vec::new(), Vec::new(), Vec::new(), Vec::new()],
                &mut generated,
            );
            air += exchange.air;
        }
        assert!(air > 0, "a 200 K difference made no air");
        assert!(
            exchangers.hull[2].temperature < 500.0,
            "the hot side did not cool: {}",
            exchangers.hull[2].temperature
        );
        assert!(
            exchangers.hull[0].temperature > AMBIENT_TEMPERATURE,
            "the cold side did not warm: {}",
            exchangers.hull[0].temperature
        );
        assert!(
            exchangers.connector_ns.temperature > AMBIENT_TEMPERATURE,
            "the connector between the pair never carried heat: {}",
            exchangers.connector_ns.temperature
        );
    }

    #[test]
    fn no_difference_makes_no_air_and_moves_no_heat() {
        let mut exchangers = Exchangers::at(AMBIENT_TEMPERATURE);
        let mut generated = AirGenerated::new();
        for _ in 0..100 {
            let exchange = exchangers.exchange(
                &[Vec::new(), Vec::new(), Vec::new(), Vec::new()],
                &mut generated,
            );
            assert_eq!(exchange.air, 0);
        }
        assert_eq!(exchangers.hull[0].temperature, AMBIENT_TEMPERATURE);
        assert_eq!(exchangers.hull[2].temperature, AMBIENT_TEMPERATURE);
        assert_eq!(exchangers.connector_ns.temperature, AMBIENT_TEMPERATURE);
    }

    #[test]
    fn a_heat_pipe_beside_a_hull_takes_its_heat() {
        // The same 40 ticks, with and without one connected exchanger at ambient.
        fn north_after(connected: bool) -> f64 {
            let mut exchangers = Exchangers::at(AMBIENT_TEMPERATURE);
            exchangers.hull[2] =
                Exchanger::new(EXCHANGER_CAPACITY, heat::DEFAULT_RESISTANCE, 500.0);
            let pipe = Exchanger::new(
                heat::PIPE_CAPACITY,
                heat::DEFAULT_RESISTANCE,
                AMBIENT_TEMPERATURE,
            );
            let mut generated = AirGenerated::new();
            for _ in 0..40 {
                let links = [
                    Vec::new(),
                    Vec::new(),
                    if connected { vec![pipe] } else { Vec::new() },
                    Vec::new(),
                ];
                let _ = exchangers.exchange(&links, &mut generated);
            }
            exchangers.hull[2].temperature
        }
        assert!(north_after(true) < north_after(false));
    }
}
