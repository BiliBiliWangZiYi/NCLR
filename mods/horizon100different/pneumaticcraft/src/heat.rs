//! Upstream's heat exchanger network (`HeatExchangerLogicTicking`): one node's
//! temperature, thermal capacity and resistance, and the pairwise exchange a
//! heat pipe, a heat sink and every machine's exchanger run each tick.
//!
//! The rule is upstream's `exchange(logic, logic2, dispersionDivider)`:
//! `delta = (T1 - T2) / divider / (R1 + R2)`, capped so the pair never passes
//! the temperature at which their stored heat is equal, then
//! `T2 += delta / C2` and `T1 -= delta / C1`. The divider is
//! `getTickingHeatExchangers()`: one for the node itself plus every connected
//! exchanger that ticks, so a node's total dispersal is constant whatever its
//! number of neighbours.

use crate::runtime::{AIR_THERMAL_RESISTANCE, AMBIENT_TEMPERATURE, HEAT_MAX, heat_efficiency};

/// `HeatPipeBlockEntity`'s hull exchanger keeps the registry defaults.
pub const PIPE_CAPACITY: f64 = 1.0;
/// `HeatExchangerLogicTicking`'s default thermal resistance.
pub const DEFAULT_RESISTANCE: f64 = 1.0;
/// `HeatSinkBlockEntity`: its hull exchanger's thermal capacity.
pub const SINK_CAPACITY: f64 = 5.0;
/// `BlockEntityConstants.HEAT_SINK_THERMAL_RESISTANCE`: the sink's air exchanger.
pub const SINK_AIR_RESISTANCE: f64 = 14.0;

/// One heat exchanger: the part of a node an exchange reads and writes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Exchanger {
    /// `setThermalCapacity`; the registry default is 1.
    pub capacity: f64,
    /// `setThermalResistance`; the registry default is 1.
    pub resistance: f64,
    /// Degrees kelvin.
    pub temperature: f64,
}

impl Exchanger {
    #[must_use]
    pub fn new(capacity: f64, resistance: f64, temperature: f64) -> Self {
        Self {
            capacity,
            resistance,
            temperature,
        }
    }

    /// `addHeat`: `T += amount / C`, clamped to upstream's 0..2273 range. A
    /// capacity under 0.1 is upstream's ambient reset, not a division.
    pub fn add_heat(&mut self, amount: f64) {
        if self.capacity < 0.1 {
            self.temperature = AMBIENT_TEMPERATURE;
            return;
        }
        self.temperature = (self.temperature + amount / self.capacity).clamp(0.0, HEAT_MAX);
    }

    /// `HeatUtil.getEfficiency` on this node's temperature.
    #[must_use]
    pub fn efficiency(&self) -> i32 {
        heat_efficiency(self.temperature)
    }
}

/// `getTickingHeatExchangers()`: this node plus every connected exchanger
/// that ticks.
#[must_use]
pub fn divider(ticking_neighbours: usize) -> f64 {
    1.0 + ticking_neighbours as f64
}

/// One pairwise exchange, upstream's static `exchange`: the heat `to`
/// receives. `from` loses the same amount; the caller applies both.
///
/// Both capacities are at least 0.1 here: the port has no exchanger upstream
/// would reset to ambient for being thinner (that branch answers 0 for `to`).
#[must_use]
pub fn exchange(from: &Exchanger, to: &Exchanger, divider: f64) -> f64 {
    if from.capacity < 0.1 {
        return 0.0;
    }
    let mut delta =
        (from.temperature - to.temperature) / divider / (from.resistance + to.resistance);
    // No pair may pass the temperature at which their stored heat is equal.
    let max_delta = (from.temperature * from.capacity - to.temperature * to.capacity) / 2.0;
    if (max_delta >= 0.0 && delta > max_delta) || (max_delta <= 0.0 && delta < max_delta) {
        delta = max_delta;
    }
    delta
}

/// One node's exchanger tick: exchange with each connected exchanger in order,
/// answering the heat each of them receives (the caller applies it).
///
/// The node's own temperature moves between exchanges, as upstream's live
/// objects do, so the next neighbour sees the updated temperature.
#[must_use]
pub fn node_tick(own: &mut Exchanger, neighbours: &[Exchanger]) -> Vec<f64> {
    let dispersion = divider(neighbours.len());
    neighbours
        .iter()
        .map(|neighbour| {
            let delta = exchange(neighbour, own, dispersion);
            own.add_heat(delta);
            -delta
        })
        .collect()
}

/// The ambient air node a machine loses heat to: a constant 300 K at the
/// config's air resistance, with `HeatExchangerLogicConstant`'s capacity.
#[must_use]
pub fn ambient_air() -> Exchanger {
    Exchanger::new(1000.0, AIR_THERMAL_RESISTANCE, AMBIENT_TEMPERATURE)
}

/// The heat sink's own air exchanger: a constant 300 K at the sink's
/// resistance (`HeatSinkBlockEntity` sets 14 on it).
#[must_use]
pub fn sink_air() -> Exchanger {
    Exchanger::new(1.0, SINK_AIR_RESISTANCE, AMBIENT_TEMPERATURE)
}

/// Where `add_heat` clamps, re-exported for the callers that write a temperature.
pub const MAX_TEMPERATURE: f64 = HEAT_MAX;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_equal_exchangers_meet_in_the_middle() {
        let hot = Exchanger::new(1.0, 1.0, 400.0);
        let cold = Exchanger::new(1.0, 1.0, 300.0);
        // (400 - 300) / 2 / (1 + 1) = 25 K.
        assert_eq!(exchange(&hot, &cold, 2.0), 25.0);
    }

    #[test]
    fn the_divider_is_the_ticking_neighbours_plus_one() {
        assert_eq!(divider(0), 1.0, "a lone exchanger");
        assert_eq!(divider(2), 3.0, "itself and two ticking neighbours");
    }

    #[test]
    fn a_thin_exchange_is_capped_at_equalisation() {
        // Resistances 0.5 + 0.5 = 1 and divider 1 would move 1,000 K, but the
        // pair's stored heat is equal at (1000*1 - 0*1)/2 = 500 K.
        let hot = Exchanger::new(1.0, 0.5, 1000.0);
        let cold = Exchanger::new(1.0, 0.5, 0.0);
        assert_eq!(exchange(&hot, &cold, 1.0), 500.0);
    }

    #[test]
    fn add_heat_divides_by_capacity_and_clamps() {
        let mut exchanger = Exchanger::new(5.0, 1.0, 300.0);
        exchanger.add_heat(10.0);
        assert_eq!(exchanger.temperature, 302.0);
        exchanger.add_heat(-1_000_000.0);
        assert_eq!(exchanger.temperature, 0.0);
        let mut hot = Exchanger::new(1.0, 1.0, 2_000.0);
        hot.add_heat(1_000.0);
        assert_eq!(hot.temperature, MAX_TEMPERATURE);
    }

    #[test]
    fn a_heat_sink_vents_through_its_air_exchanger() {
        // The sink at 400 K with one ticking neighbour: divider 2. The air node is
        // the constant 300 K at resistance 14, so the hull exchange is
        // (300 - 400) / 2 / (14 + 1) = -3.3333 K, over the sink's capacity 5.
        let mut sink = Exchanger::new(SINK_CAPACITY, DEFAULT_RESISTANCE, 400.0);
        let air = sink_air();
        sink.add_heat(exchange(&air, &sink, divider(1)));
        assert!(
            (sink.temperature - 399.333_333_333_333_3).abs() < 1e-9,
            "{}",
            sink.temperature
        );
    }

    #[test]
    fn one_node_exchanges_with_each_neighbour_in_turn() {
        let mut own = Exchanger::new(1.0, 1.0, 300.0);
        let warm = Exchanger::new(1.0, 1.0, 400.0);
        let received = node_tick(&mut own, &[warm, warm]);
        // divider 3: (400-300)/3/2 = 16.6667, then own is 316.6667 and the
        // second exchange moves (400-316.6667)/6 = 13.8889.
        assert!(
            (received[0] + 16.666_666_666_666_668).abs() < 1e-9,
            "{}",
            received[0]
        );
        assert!(
            (received[1] + 13.888_888_888_888_89).abs() < 1e-9,
            "{}",
            received[1]
        );
        assert!(
            (own.temperature - 330.555_555_555_555_54).abs() < 1e-9,
            "{}",
            own.temperature
        );
    }

    #[test]
    fn the_efficiency_follows_the_temperature() {
        assert_eq!(Exchanger::new(1.0, 1.0, 400.0).efficiency(), 75);
        assert_eq!(Exchanger::new(1.0, 1.0, 300.0).efficiency(), 100);
    }

    #[test]
    fn a_pipe_and_a_sink_pull_a_machine_down() {
        // The in-game assertion in miniature: the same machine (capacity 1, one
        // side of 300 K air, 1 K of heat a tick while it runs) settles strictly
        // cooler with a heat pipe and a heat sink beside it than alone.
        fn settle(connected: bool) -> f64 {
            let mut machine = Exchanger::new(1.0, DEFAULT_RESISTANCE, AMBIENT_TEMPERATURE);
            let mut pipe = Exchanger::new(PIPE_CAPACITY, DEFAULT_RESISTANCE, AMBIENT_TEMPERATURE);
            let mut sink = Exchanger::new(SINK_CAPACITY, DEFAULT_RESISTANCE, AMBIENT_TEMPERATURE);
            for _ in 0..600 {
                // The hull exchanger ticks first, then the running machine adds heat.
                let air = ambient_air();
                machine.add_heat(exchange(&air, &machine, divider(0)));
                machine.add_heat(1.0);
                if connected {
                    let received = node_tick(&mut machine, &[pipe]);
                    pipe.add_heat(received[0]);
                    let received = node_tick(&mut pipe, &[machine, sink]);
                    machine.add_heat(received[0]);
                    sink.add_heat(received[1]);
                    let received = node_tick(&mut sink, &[pipe]);
                    pipe.add_heat(received[0]);
                    // The sink's air exchanger: the hull exchange, then the air
                    // exchanger's own tick, which resets it to 300 K after.
                    let mut air = sink_air();
                    let delta = exchange(&air, &sink, divider(1));
                    sink.add_heat(delta);
                    air.add_heat(-delta);
                    let back = exchange(&sink, &air, divider(1));
                    sink.add_heat(-back);
                }
            }
            machine.temperature
        }
        let alone = settle(false);
        let connected = settle(true);
        assert!(
            connected < alone - 1.0,
            "connected {connected} K, alone {alone} K"
        );
    }
}
