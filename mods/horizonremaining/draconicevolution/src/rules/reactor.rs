//! Pure-Rust Draconic Reactor simulation matching `TileReactorCore` equations in DE 3.1.4.633.

/// Maximum temperature before critical meltdown (`TileReactorCore.MAX_TEMPERATURE`).
pub const MAX_TEMPERATURE: f64 = 10_000.0;

/// Maximum distance from Reactor Core to stabilizers/injectors (`COMPONENT_MAX_DISTANCE`).
pub const COMPONENT_MAX_DISTANCE: i32 = 8;

/// Fuel-to-capacity constant from `TileReactorCore.initializeStartup`.
pub const FUEL_CAPACITY_CONST: f64 = 96.45061728395062;

/// Temperature resistance offset from `TileReactorCore.updateOnlineState`.
pub const TEMP_OFFSET: f64 = 444.7;

/// Minimum temperature needed to transition from WarmingUp -> Running.
pub const ACTIVATION_TEMP: f64 = 2_000.0;

/// Reactor lifecycle states matching `TileReactorCore.ReactorState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactorState {
    Cold,
    WarmingUp,
    Running,
    Stopping,
    Cooling,
    BeyondHope,
}

impl ReactorState {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::WarmingUp => "warming_up",
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Cooling => "cooling",
            Self::BeyondHope => "beyond_hope",
        }
    }
}

/// Pure simulation state of a Draconic Reactor core.
#[derive(Debug, Clone)]
pub struct ReactorSim {
    pub state: ReactorState,
    pub reactable_fuel: f64,
    pub converted_fuel: f64,
    pub temperature: f64,
    pub shield_charge: f64,
    pub max_shield_charge: f64,
    pub saturation: i64,
    pub max_saturation: i64,
    pub generation_rate: f64,
    pub field_drain: i32,
    pub field_input_rate: f64,
    pub fuel_use_rate: f64,
    pub fail_safe_mode: bool,
    pub startup_initialized: bool,
    pub output_multiplier: f64,
    pub fuel_usage_multiplier: f64,
    pub explosion_countdown: i32,
}

impl Default for ReactorSim {
    fn default() -> Self {
        Self::new(10368.0) // 8 awakened draconium blocks = 8 * 1296
    }
}

impl ReactorSim {
    pub fn new(initial_fuel: f64) -> Self {
        let mut s = Self {
            state: ReactorState::Cold,
            reactable_fuel: initial_fuel.max(0.0),
            converted_fuel: 0.0,
            temperature: 20.0,
            shield_charge: 0.0,
            max_shield_charge: 0.0,
            saturation: 0,
            max_saturation: 0,
            generation_rate: 0.0,
            field_drain: 0,
            field_input_rate: 0.0,
            fuel_use_rate: 0.0,
            fail_safe_mode: true,
            startup_initialized: false,
            output_multiplier: 1.0,
            fuel_usage_multiplier: 1.0,
            explosion_countdown: 0,
        };
        s.initialize_startup();
        s
    }

    pub fn total_fuel(&self) -> f64 {
        self.reactable_fuel + self.converted_fuel
    }

    /// Computes `max_shield_charge` and `max_saturation` from total fuel (exact DE formula).
    pub fn initialize_startup(&mut self) {
        let total = self.total_fuel();
        self.max_shield_charge = total * FUEL_CAPACITY_CONST * 100.0;
        self.max_saturation = (total * FUEL_CAPACITY_CONST * 1000.0) as i64;
        if self.saturation > self.max_saturation {
            self.saturation = self.max_saturation;
        }
        if self.shield_charge > self.max_shield_charge {
            self.shield_charge = self.max_shield_charge;
        }
        self.startup_initialized = true;
    }

    pub fn can_charge(&self) -> bool {
        matches!(self.state, ReactorState::Cold | ReactorState::Cooling) && self.total_fuel() > 0.0
    }

    pub fn can_activate(&self) -> bool {
        self.state == ReactorState::WarmingUp && self.temperature >= ACTIVATION_TEMP && self.shield_charge >= self.max_shield_charge * 0.5
    }

    pub fn can_stop(&self) -> bool {
        matches!(self.state, ReactorState::WarmingUp | ReactorState::Running)
    }

    pub fn charge(&mut self) -> bool {
        if !self.can_charge() {
            return false;
        }
        self.initialize_startup();
        self.state = ReactorState::WarmingUp;
        true
    }

    pub fn activate(&mut self) -> bool {
        if !self.can_activate() {
            return false;
        }
        self.state = ReactorState::Running;
        true
    }

    pub fn shutdown(&mut self) -> bool {
        if !self.can_stop() {
            return false;
        }
        self.state = ReactorState::Stopping;
        true
    }

    /// Injects RF/OP into the reactor containment field during startup or operation.
    pub fn inject_field_energy(&mut self, amount: i64) -> i64 {
        if amount <= 0 || self.max_shield_charge <= 0.0 {
            return 0;
        }
        let room = (self.max_shield_charge - self.shield_charge).max(0.0);
        let inc = (amount as f64).min(room);
        self.shield_charge += inc;
        self.field_input_rate = inc;
        inc.round() as i64
    }

    /// Extracts generated saturation energy (OP).
    pub fn extract_energy(&mut self, max_extract: i64) -> i64 {
        if max_extract <= 0 {
            return 0;
        }
        let take = max_extract.min(self.saturation.max(0));
        self.saturation -= take;
        take
    }

    /// Core DE reactor temperature delta equation from `TileReactorCore.updateOnlineState`.
    pub fn compute_temp_delta(&self) -> f64 {
        if self.max_saturation <= 0 || self.total_fuel() <= 0.0 {
            return 0.0;
        }
        let sat_frac = (self.saturation as f64 / self.max_saturation as f64).clamp(0.0, 1.0);
        let neg_cs_rat = (1.0 - sat_frac) * 99.0;
        let temp_50 = (self.temperature / MAX_TEMPERATURE * 50.0).clamp(0.0, 99.0);
        let conv_lvl = (self.converted_fuel / self.total_fuel()) * 1.3 - 0.3;

        let temp_rise_resist = (neg_cs_rat * neg_cs_rat * neg_cs_rat) / (100.0 - neg_cs_rat) + TEMP_OFFSET;
        let rise_amount = (temp_50 * temp_50 * temp_50 * temp_50) / (100.0 - temp_50);
        (temp_rise_resist - rise_amount * (1.0 - conv_lvl) + conv_lvl * 1000.0) / 10_000.0
    }

    /// Advances the reactor simulation by one tick.
    pub fn tick(&mut self) -> ReactorState {
        match self.state {
            ReactorState::Cold => {
                self.generation_rate = 0.0;
                self.field_drain = 0;
            }
            ReactorState::WarmingUp => {
                if self.shield_charge < self.max_shield_charge {
                    self.shield_charge = (self.shield_charge + self.max_shield_charge * 0.02).min(self.max_shield_charge);
                }
                if self.saturation < self.max_saturation / 2 {
                    self.saturation = (self.saturation + self.max_saturation / 100).min(self.max_saturation / 2);
                }
                self.temperature = (self.temperature + 10.0).min(ACTIVATION_TEMP);
            }
            ReactorState::Running | ReactorState::Stopping => {
                if self.temperature >= MAX_TEMPERATURE || self.shield_charge <= 0.0 {
                    self.state = ReactorState::BeyondHope;
                    self.explosion_countdown = 100;
                    return self.state;
                }
                let total = self.total_fuel().max(1.0);
                let conv_lvl = (self.converted_fuel / total) * 1.3 - 0.3;
                let temp_change = self.compute_temp_delta();

                if self.state == ReactorState::Stopping && conv_lvl < 1.0 && self.temperature <= 2001.0 {
                    self.state = ReactorState::Cooling;
                    self.startup_initialized = false;
                    self.generation_rate = 0.0;
                    self.field_drain = 0;
                    return self.state;
                }

                if self.state == ReactorState::Stopping
                    && (self.saturation as f64) >= (self.max_saturation as f64 * 0.99)
                    && self.reactable_fuel > 0.0
                {
                    self.temperature = (self.temperature - (1.0 - conv_lvl).max(0.1)).max(20.0);
                } else {
                    self.temperature = (self.temperature + temp_change * 10.0).max(20.0);
                }

                // Generation scales with saturation headroom and base output multiplier.
                let base_max_rf_t = (self.max_saturation as f64 / 1000.0) * self.output_multiplier * 1.5;
                let sat_frac = if self.max_saturation > 0 {
                    (self.saturation as f64 / self.max_saturation as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.generation_rate = (1.0 - sat_frac) * base_max_rf_t;
                let gen_i64 = self.generation_rate.max(0.0).round() as i64;
                self.saturation = (self.saturation + gen_i64).min(self.max_saturation);

                // Field drain rises steeply with temperature.
                let drain = (self.temperature / MAX_TEMPERATURE) * self.max_shield_charge * 0.005;
                self.field_drain = drain.max(0.0).round() as i32;
                self.shield_charge = (self.shield_charge - drain).max(0.0);

                // Fuel conversion.
                let used = (self.generation_rate / 1_000_000.0) * self.fuel_usage_multiplier * 0.01;
                let used = used.min(self.reactable_fuel);
                self.reactable_fuel -= used;
                self.converted_fuel += used;
                self.fuel_use_rate = used;

                // Fail-safe auto-shutdown at low shield charge.
                if self.fail_safe_mode && self.state == ReactorState::Running && self.shield_charge < self.max_shield_charge * 0.1 {
                    self.state = ReactorState::Stopping;
                }

                if self.temperature >= MAX_TEMPERATURE || self.shield_charge <= 0.0 {
                    self.state = ReactorState::BeyondHope;
                    self.explosion_countdown = 100;
                }
            }
            ReactorState::Cooling => {
                self.temperature = (self.temperature - 5.0).max(20.0);
                self.shield_charge = (self.shield_charge - self.max_shield_charge * 0.01).max(0.0);
                if self.temperature <= 25.0 {
                    self.state = ReactorState::Cold;
                }
            }
            ReactorState::BeyondHope => {
                self.explosion_countdown = (self.explosion_countdown - 1).max(0);
            }
        }
        self.state
    }

    /// Computes estimated meltdown blast radius scaled by fuel and `explosion_scale`.
    pub fn explosion_radius(&self, explosion_scale: f64) -> f64 {
        let fuel_factor = (self.total_fuel() / 1000.0).clamp(0.5, 20.0);
        (30.0 + fuel_factor * 12.0) * explosion_scale.max(0.0)
    }

    /// Validates that a reactor component offset lies on a cardinal axis within `1..=8`.
    pub fn valid_component_offset(core: [i32; 3], component: [i32; 3]) -> bool {
        let dx = (core[0] - component[0]).abs();
        let dy = (core[1] - component[1]).abs();
        let dz = (core[2] - component[2]).abs();
        let non_zero = (dx > 0) as u8 + (dy > 0) as u8 + (dz > 0) as u8;
        let dist = dx.max(dy).max(dz);
        non_zero == 1 && dist >= 1 && dist <= COMPONENT_MAX_DISTANCE
    }
}
