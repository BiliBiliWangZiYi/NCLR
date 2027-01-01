//! Slice 17: the vortex tube's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `heat.rs` slice 16's; each
//! slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `VortexTubeBlockEntity`, `VortexTubeBlock`, `HeatExchangerLogicTicking`, read
//! 2026-12-21):
//!
//! * the vortex tube is an air handler of 2,000 mL at `PressureTier.TIER_TWO` (danger 20,
//!   critical 25) that connects on every side but the two ends of its `facing` axis;
//! * each tick it spends `(int)(pressure * 10)` mL and turns that into heat
//!   (`usedAir / 10`), half added to a hot exchanger and half removed from a cold one;
//! * the hot exchanger is the block's default one, reached from the back
//!   (`facing.opposite`); the cold one from the front (`facing`); both have thermal
//!   resistance 0.01;
//! * a third "connecting" exchanger (resistance 100) sits between them and exchanges
//!   with both every tick, weakly equalising the two sides.

use crate::heat::{self, Exchanger};
use crate::tubes::Side;

/// The air handler's volume (`new MachineAirHandler(TIER_TWO, 2000)`).
pub const VOLUME: i32 = 2_000;
/// `PressureTier.TIER_TWO.getDangerPressure`.
pub const DANGER_PRESSURE: f32 = 20.0;
/// `coldHeatExchanger.setThermalResistance(0.01)` (the hot one too).
pub const EXCHANGER_RESISTANCE: f64 = 0.01;
/// `connectingExchanger.setThermalResistance(100)`.
pub const CONNECTING_RESISTANCE: f64 = 100.0;
/// Every exchanger's thermal capacity: the registry default 1.
pub const EXCHANGER_CAPACITY: f64 = 1.0;

/// Whether the vortex accepts a pressure connection on `side`
/// (`canConnectPneumatic`: not the facing side, not the one opposite it).
#[must_use]
pub fn connects(facing: Side, side: Side) -> bool {
    side != facing && side != facing.opposite()
}

/// Which hull exchanger a side reaches (`getHeatExchanger`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hull {
    /// The default exchanger, on the side opposite `facing`.
    Hot,
    /// The second hull exchanger, on the `facing` side.
    Cold,
}

/// The exchanger a side reaches: the hot one on the back, the cold one on the front,
/// nothing on the four connecting sides.
#[must_use]
pub fn hull(facing: Side, side: Side) -> Option<Hull> {
    if side == facing.opposite() {
        Some(Hull::Hot)
    } else if side == facing {
        Some(Hull::Cold)
    } else {
        None
    }
}

/// The air one tick spends: `(int)(getPressure() * 10)`.
#[must_use]
pub fn used_air(air: i32) -> i32 {
    (crate::runtime::pressure(air, VOLUME) * 10.0) as i32
}

/// The heat that air use makes: `usedAir / 10`, added to the hot side and taken from
/// the cold one.
#[must_use]
pub fn generated_heat(used_air: i32) -> f64 {
    f64::from(used_air) / 10.0
}

/// The vortex's three heat exchangers, in the order upstream ticks them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exchangers {
    /// The block's default exchanger (`getHeatExchanger()`), the hot side.
    pub hot: Exchanger,
    /// `coldHeatExchanger`.
    pub cold: Exchanger,
    /// `connectingExchanger`, connected to both.
    pub connector: Exchanger,
}

/// The heat each connected hull exchanger receives in one tick, in the order asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exchange {
    pub hot_links: Vec<f64>,
    pub cold_links: Vec<f64>,
}

impl Exchangers {
    /// The three exchangers, all at `temperature`.
    #[must_use]
    pub fn at(temperature: f64) -> Self {
        let exchanger = || Exchanger::new(EXCHANGER_CAPACITY, EXCHANGER_RESISTANCE, temperature);
        Self {
            hot: exchanger(),
            cold: exchanger(),
            connector: Exchanger::new(EXCHANGER_CAPACITY, CONNECTING_RESISTANCE, temperature),
        }
    }

    /// One tick of upstream's `tickServer` heat order: the hot (default) exchanger,
    /// then the connecting one, then the cold one. Answers the heat each hull
    /// neighbour receives (the caller queues it to that block).
    pub fn exchange(&mut self, hot_links: &[Exchanger], cold_links: &[Exchanger]) -> Exchange {
        // 1. The hot (default) hull exchanger exchanges with its hull neighbours and the
        //    connecting exchanger, then with the air it stands in. Upstream's divider is
        //    the node itself plus every *ticking* connected exchanger: both hull
        //    neighbours and the connector are, the ambient air node is not counted.
        let mut hot_neighbours = hot_links.to_vec();
        hot_neighbours.push(self.connector);
        let received = heat::node_tick(&mut self.hot, &hot_neighbours);
        let (hot_received, connector_received) = received.split_at(hot_links.len());
        if let Some(delta) = connector_received.first() {
            self.connector.add_heat(*delta);
        }
        let ambient = heat::ambient_air();
        let delta = heat::exchange(&ambient, &self.hot, heat::divider(hot_neighbours.len()));
        self.hot.add_heat(delta);
        // 2. The connecting exchanger ticks: it is connected to both hull exchangers, so
        //    its divider is itself plus the two of them.
        let (cold, hot) = (self.cold, self.hot);
        let received = heat::node_tick(&mut self.connector, &[cold, hot]);
        self.cold.add_heat(received[0]);
        self.hot.add_heat(received[1]);
        // 3. The cold hull exchanger, as the hot one.
        let mut cold_neighbours = cold_links.to_vec();
        cold_neighbours.push(self.connector);
        let received = heat::node_tick(&mut self.cold, &cold_neighbours);
        let (cold_received, connector_received) = received.split_at(cold_links.len());
        if let Some(delta) = connector_received.first() {
            self.connector.add_heat(*delta);
        }
        let delta = heat::exchange(&ambient, &self.cold, heat::divider(cold_neighbours.len()));
        self.cold.add_heat(delta);
        Exchange {
            hot_links: hot_received.to_vec(),
            cold_links: cold_received.to_vec(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::AMBIENT_TEMPERATURE;

    #[test]
    fn the_vortex_connects_on_four_sides_only() {
        assert!(
            connects(Side::North, Side::East),
            "a side off the facing axis"
        );
        assert!(connects(Side::North, Side::Down));
        assert!(
            !connects(Side::North, Side::North),
            "the facing side is the cold end"
        );
        assert!(
            !connects(Side::North, Side::South),
            "the opposite side is the hot end"
        );
    }

    #[test]
    fn the_cold_side_is_the_facing_one_and_the_hot_the_other() {
        assert_eq!(hull(Side::North, Side::North), Some(Hull::Cold));
        assert_eq!(hull(Side::North, Side::South), Some(Hull::Hot));
        assert_eq!(hull(Side::North, Side::East), None);
        assert_eq!(hull(Side::North, Side::Up), None);
    }

    #[test]
    fn the_air_use_is_ten_per_bar_and_its_heat_a_tenth() {
        // 20,000 mL over 2,000 is 10 bar: 100 mL spent, 10 K of heat.
        assert_eq!(used_air(20_000), 100);
        assert_eq!(used_air(2_000), 10);
        assert_eq!(used_air(0), 0);
        assert_eq!(generated_heat(100), 10.0);
        assert_eq!(generated_heat(0), 0.0);
    }

    #[test]
    fn air_use_warms_the_hot_side_and_cools_the_cold_one() {
        let mut exchangers = Exchangers::at(AMBIENT_TEMPERATURE);
        for _ in 0..100 {
            let _ = exchangers.exchange(&[], &[]);
            let generated = generated_heat(used_air(20_000));
            exchangers.hot.add_heat(generated);
            exchangers.cold.add_heat(-generated);
        }
        assert!(
            exchangers.hot.temperature > AMBIENT_TEMPERATURE,
            "hot {}",
            exchangers.hot.temperature
        );
        assert!(
            exchangers.cold.temperature < AMBIENT_TEMPERATURE,
            "cold {}",
            exchangers.cold.temperature
        );
    }

    #[test]
    fn no_air_leaves_both_sides_ambient() {
        let mut exchangers = Exchangers::at(AMBIENT_TEMPERATURE);
        for _ in 0..100 {
            let _ = exchangers.exchange(&[], &[]);
            let generated = generated_heat(used_air(0));
            exchangers.hot.add_heat(generated);
            exchangers.cold.add_heat(-generated);
        }
        assert_eq!(exchangers.hot.temperature, AMBIENT_TEMPERATURE);
        assert_eq!(exchangers.cold.temperature, AMBIENT_TEMPERATURE);
    }

    #[test]
    fn a_heat_pipe_on_the_hot_side_takes_heat_from_it() {
        // The same 20 ticks, with and without one connected exchanger at ambient.
        fn hot_after(connected: bool) -> f64 {
            let mut exchangers = Exchangers::at(AMBIENT_TEMPERATURE);
            let pipe = Exchanger::new(
                heat::PIPE_CAPACITY,
                heat::DEFAULT_RESISTANCE,
                AMBIENT_TEMPERATURE,
            );
            for _ in 0..20 {
                let links = if connected { vec![pipe] } else { Vec::new() };
                let _ = exchangers.exchange(&links, &[]);
                let generated = generated_heat(used_air(20_000));
                exchangers.hot.add_heat(generated);
                exchangers.cold.add_heat(-generated);
            }
            exchangers.hot.temperature
        }
        assert!(hot_after(true) < hot_after(false));
    }
}
