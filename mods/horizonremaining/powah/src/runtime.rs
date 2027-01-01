// Pure machine logic for Powah slice 1 (Furnator, Energy Cell, Energy Cable).
//
// This file is both the standalone Cargo library and the injected
// `crate::game::powah` module. It has no game types: the hook glue in
// `support.rs` turns block entities, energy buffers and item stacks into the
// small values used here.
//
// Numbers are upstream's STARTER-tier defaults (`config/v2/DefaultEnergies`):
// see `FINDINGS.md` for the derivation.

/// Furnator STARTER buffer (`generatorCapacity`).
pub const FURNATOR_CAPACITY: i32 = 20_000;
/// Furnator STARTER transfer, per side and per tick (`generatorTransfer`).
pub const FURNATOR_TRANSFER: i32 = 80;
/// Furnator generation while burning (`activeProduction`).
pub const FURNATOR_GENERATION: i32 = 20;
/// `general.energy_per_fuel_tick`: one burn tick is worth this much carbon.
pub const ENERGY_PER_FUEL_TICK: i32 = 30;
/// Energy Cell STARTER buffer (`batteryCapacity`).
pub const CELL_CAPACITY: i32 = 1_000_000;
/// Energy Cell STARTER transfer, per side and per tick (`batteryTransfer`).
pub const CELL_TRANSFER: i32 = 1_000;
/// Energy Cable STARTER transfer (`cableTransfer`); the cable stores nothing.
pub const CABLE_TRANSFER: i32 = 500;

/// The tiers a non-creative Powah block has (`Tier.getNormalVariants`), in order:
/// starter, basic, hardened, blazing, niotic, spirited, nitro.
pub const CELL_TIER_COUNT: usize = 7;

/// The tiers a furnator has, in `Tier.getNormalVariants` order: starter, basic,
/// hardened, blazing, niotic, spirited, nitro.
pub const FURNATOR_TIER_COUNT: usize = 7;

/// The tiers an energy discharger has, in `Tier.getNormalVariants` order: starter, basic,
/// hardened, blazing, niotic, spirited, nitro (upstream's `Tier.getNormalVariants`, which
/// `Blcks.ENERGY_DISCHARGER` uses).
pub const DISCHARGER_TIER_COUNT: usize = 7;

/// One furnator tier's numbers: `activeProduction` (its generation while
/// burning), `generatorCapacity` and `generatorTransfer` at that tier
/// (`config/v2/DefaultEnergies`, derived from `baseScaling`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FurnatorTier {
    pub generation: i32,
    pub capacity: i32,
    pub transfer: i32,
}

/// The furnator tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
#[must_use]
pub fn furnator_tier(index: usize) -> Option<FurnatorTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; FURNATOR_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `activeProduction` = `baseScaling * 20`.
    const GENERATION_PER_SCALING: i32 = 20;
    /// `generatorCapacity` = `activeProduction * 1000`.
    const CAPACITY_PER_SCALING: i32 = 20_000;
    /// `generatorTransfer` = `activeProduction * 4`.
    const TRANSFER_PER_SCALING: i32 = 80;
    let scaling = *BASE_SCALING.get(index)?;
    Some(FurnatorTier {
        generation: scaling * GENERATION_PER_SCALING,
        capacity: scaling * CAPACITY_PER_SCALING,
        transfer: scaling * TRANSFER_PER_SCALING,
    })
}

/// The tiers a magmator has, in `Tier.getNormalVariants` order: starter,
/// basic, hardened, blazing, niotic, spirited, nitro.
pub const MAGMATOR_TIER_COUNT: usize = 7;

/// One magmator tier's numbers: `generators.magmators` is the same
/// `GeneratorConfig(generatorCapacity, generatorTransfer, activeProduction)`
/// row as the furnators (`PowahConfig.Generators`), so a magmator tier carries
/// exactly its furnator namesake's generation, capacity and transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagmatorTier {
    pub generation: i32,
    pub capacity: i32,
    pub transfer: i32,
}

/// The magmator tier at `index` (0 = starter … 6 = nitro), `None` past the
/// ladder.
#[must_use]
pub fn magmator_tier(index: usize) -> Option<MagmatorTier> {
    let furnator = furnator_tier(index)?;
    Some(MagmatorTier {
        generation: furnator.generation,
        capacity: furnator.capacity,
        transfer: furnator.transfer,
    })
}

/// The magmator tank's capacity in millibuckets: upstream's
/// `tank.setCapacity(Util.bucketAmount() * 4)` (`MagmatorTile`).
pub const MAGMATOR_TANK_CAPACITY_MB: i32 = 4_000;

/// How much lava one drain takes, in millibuckets (`MagmatorTile.postTick`'s
/// `amountPerDrain = 100`).
pub const MAGMATOR_DRAIN_MB: i32 = 100;

/// The FE one unit of magmatic fuel yields per [`MAGMATOR_DRAIN_MB`] drained:
/// the jar's `data_maps/fluid/magmator_fuel.json` (`#c:lava` ->
/// `energy_produced: 10000`), which `PowahAPI.getMagmaticFluidEnergyProduced`
/// reads. A fluid the map does not name yields 0 — the tank's validator
/// refuses it, and the tick burns nothing.
#[must_use]
pub fn magmator_fuel_energy(fluid: &str) -> i32 {
    // The jar's data map names one entry, `#c:lava` at 10,000. In a 26.3
    // world the only lava fluid the tag resolves to is vanilla's; a modded
    // lava added by another port would need its own map entry (recorded in
    // notes.md), and any other fluid yields 0, as the map's absence does.
    match fluid {
        "minecraft:lava" => 10_000,
        _ => 0,
    }
}

/// The magmator's saved state: the FE buffer and the lava buffer (FE drained
/// from the tank but not yet produced; upstream's transient `Energy buffer`
/// field, saved here under its own key so a reload mid-burn keeps it — the
/// one recorded deviation of slice 22).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Magmator {
    pub energy: i32,
    pub buffer: i32,
}

impl Magmator {
    /// The empty magmator.
    #[must_use]
    #[allow(
        dead_code,
        reason = "pure API: the glue builds the state from NBT, and the game build does not compile the tests"
    )]
    pub fn new() -> Self {
        Self::default()
    }

    /// Upstream's drain gate: the buffer is empty (`buffer.isEmpty()`), so the
    /// next tick that sees fuel in the tank drains another
    /// [`MAGMATOR_DRAIN_MB`].
    #[must_use]
    pub fn wants_fluid(&self) -> bool {
        self.buffer <= 0
    }

    /// Drain up to [`MAGMATOR_DRAIN_MB`] of `fluid` from a tank holding
    /// `tank_mb`, into the buffer at the fuel map's rate. Returns the
    /// millibuckets drained (0 when the buffer is not empty, the fluid is no
    /// magmatic fuel, or the tank is empty). Upstream *sets* the buffer to
    /// `drained * energy / amountPerDrain`, which is the same as adding here
    /// because the gate guarantees it was empty.
    pub fn drain_tank(&mut self, fluid: &str, tank_mb: i32) -> i32 {
        if !self.wants_fluid() || tank_mb <= 0 {
            return 0;
        }
        let per_drain = magmator_fuel_energy(fluid);
        if per_drain <= 0 {
            return 0;
        }
        let drained = tank_mb.min(MAGMATOR_DRAIN_MB);
        self.buffer = drained.saturating_mul(per_drain) / MAGMATOR_DRAIN_MB;
        drained
    }

    /// One server tick: produce `min(generation, buffer)` when the FE buffer
    /// has room for all of it — upstream produces nothing on a tick whose
    /// room is smaller than the step, rather than a partial amount. Returns
    /// the FE stored. A full buffer does not drain the tank either (the
    /// drain waits for its own empty-buffer tick).
    pub fn tick(&mut self, tier: MagmatorTier) -> i32 {
        let want = tier.generation.min(self.buffer.max(0));
        let space = (tier.capacity - self.energy).max(0);
        if want <= 0 || space < want {
            return 0;
        }
        self.energy += want;
        self.buffer -= want;
        want
    }
}

/// The tiers a thermo generator has, in `Tier.getNormalVariants` order: starter,
/// basic, hardened, blazing, niotic, spirited, nitro.
pub const THERMO_TIER_COUNT: usize = 7;

/// One thermo generator tier's numbers: `generators.thermo_generators` is
/// `GeneratorConfig(generatorCapacity(), generatorTransfer(), passiveProduction())`
/// (`PowahConfig.Generators`), so a thermo tier carries the solar panel's
/// generation row (the passive production) with the furnator row's capacity
/// and transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThermoTier {
    pub generation: i32,
    pub capacity: i32,
    pub transfer: i32,
}

/// The thermo generator tier at `index` (0 = starter … 6 = nitro), `None` past
/// the ladder.
#[must_use]
pub fn thermo_tier(index: usize) -> Option<ThermoTier> {
    // `passiveProduction` is the solar row's generation; capacity and transfer
    // are the generator row's, which the solar row also carries.
    let solar = solar_tier(index)?;
    Some(ThermoTier {
        generation: solar.generation,
        capacity: solar.capacity,
        transfer: solar.transfer,
    })
}

/// The thermo tank's capacity in millibuckets: upstream's
/// `tank.setCapacity(Util.bucketAmount() * 4)` (`ThermoTile`).
pub const THERMO_TANK_CAPACITY_MB: i32 = 4_000;

/// How much coolant one drain takes, in millibuckets (`ThermoTile.postTick`'s
/// `tank.drain(1, …)`), and how often: every tick whose game time is a multiple
/// of [`THERMO_DRAIN_PERIOD_TICKS`].
pub const THERMO_DRAIN_MB: i32 = 1;

/// The coolant drain period in ticks (`world.getGameTime() % 40 == 0`).
pub const THERMO_DRAIN_PERIOD_TICKS: i64 = 40;

/// The coolant temperature of `fluid`°C, as `PowahAPI.getCoolant` reads it from
/// the jar's `data_maps/fluid/fluid_coolant.json` (`#c:water` ->
/// `temperature: 0`). `None` for a fluid the map does not name — the tank's
/// validator refuses it, and the tick generates nothing.
#[must_use]
pub fn thermo_coolant_temperature(fluid: &str) -> Option<i32> {
    // The jar's map names one entry, `#c:water` at 0. In a 26.3 world the only
    // water fluid the tag resolves to is vanilla's; a modded water with its own
    // map entry would read `None` here (recorded in notes.md), as any fluid the
    // map does not name does upstream.
    match fluid {
        "minecraft:water" => Some(0),
        _ => None,
    }
}

/// The heat-source temperature of the **block** `block`, as
/// `PowahAPI.getHeatSource(Block)` reads it from the jar's
/// `data_maps/block/heat_source.json` (`magma_block` 800,
/// `blazing_crystal_block` 2800). 0 for a block the map does not name.
#[must_use]
pub fn thermo_heat_block_temperature(block: &str) -> i32 {
    match block {
        "minecraft:magma_block" => 800,
        "powah:blazing_crystal_block" => 2_800,
        _ => 0,
    }
}

/// The heat-source temperature of the **fluid** `fluid`, as
/// `PowahAPI.getHeatSource(Fluid)` reads it from the jar's
/// `data_maps/fluid/heat_source.json` (`#c:lava` -> `temperature: 1000`).
/// 0 for a fluid the map does not name.
#[must_use]
pub fn thermo_heat_fluid_temperature(fluid: &str) -> i32 {
    // The jar's map names one entry, `#c:lava` at 1000; vanilla lava is the
    // only member in a 26.3 world, as with the coolant map above.
    match fluid {
        "minecraft:lava" => 1_000,
        _ => 0,
    }
}

/// The heat of the block below a thermo generator, upstream's
/// `PowahAPI.getHeatSource(BlockState)`: the greater of the block's own heat
/// and its fluid's heat scaled by the fluid's fill
/// (`temperature * amount / AMOUNT_FULL`). `fluid` is the block's fluid as
/// `(id, amount, amount_full)`, `None` for a dry block.
#[must_use]
pub fn thermo_heat(block: &str, fluid: Option<(&str, i32, i32)>) -> i32 {
    let from_block = thermo_heat_block_temperature(block);
    let from_fluid = match fluid {
        Some((fluid, amount, amount_full)) if amount_full > 0 => {
            thermo_heat_fluid_temperature(fluid) * amount.max(0) / amount_full
        }
        _ => 0,
    };
    from_block.max(from_fluid)
}

/// The thermo generator's saved state: the FE buffer and the last tick's
/// `generating` figure, which upstream saves (`ThermoTile.writeSync`'s
/// `generating` long) and only rewrites on the ticks its generation branch
/// reaches — an empty tank leaves the stale figure standing, as upstream's
/// does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Thermo {
    pub energy: i32,
    pub generating: i32,
}

/// What one thermo tick did: the FE stored and the coolant drained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThermoTick {
    pub produced: i32,
    pub drained_mb: i32,
}

impl Thermo {
    /// The empty thermo generator.
    #[must_use]
    #[allow(
        dead_code,
        reason = "pure API: the glue builds the state from NBT, and the game build does not compile the tests"
    )]
    pub fn new() -> Self {
        Self::default()
    }

    /// One server tick of `ThermoTile.postTick`'s generation half (the caller
    /// has already applied the redstone gate): with coolant in the tank over a
    /// heat source, generate `(heat/1000) * max(1, -coolant/2) * generation`
    /// FE — water (0°C) over lava (1000) is a ratio of 1, so exactly the
    /// tier's generation — store what fits, and drain 1 mB on every fortieth
    /// tick. A full buffer or no heat reads `generating 0`; a non-coolant
    /// fluid reads 0 too; an empty tank changes nothing, as upstream's stale
    /// field does.
    pub fn tick(
        &mut self,
        tier: ThermoTier,
        coolant: Option<i32>,
        heat: i32,
        tank_mb: i32,
        game_time: i64,
    ) -> ThermoTick {
        if tank_mb <= 0 {
            // Upstream's outer branch needs a non-empty tank; outside it the
            // `generating` field is never rewritten, so the stale figure
            // stands (and nothing is made or drained).
            return ThermoTick::default();
        }
        let Some(coolant_temperature) = coolant else {
            self.generating = 0;
            return ThermoTick::default();
        };
        let full = self.energy > 0 && self.energy >= tier.capacity;
        if full || heat == 0 {
            self.generating = 0;
            return ThermoTick::default();
        }
        let heat_ratio = f64::from(heat) / 1_000.0;
        let coolant_ratio = (-f64::from(coolant_temperature) / 2.0).max(1.0);
        self.generating = (heat_ratio * coolant_ratio * f64::from(tier.generation)) as i32;
        // `Energy.produce` stores what fits of the computed figure.
        let produced = (tier.capacity - self.energy)
            .max(0)
            .min(self.generating.max(0));
        self.energy += produced;
        let drained_mb = if game_time.rem_euclid(THERMO_DRAIN_PERIOD_TICKS) == 0 {
            THERMO_DRAIN_MB
        } else {
            0
        };
        ThermoTick {
            produced,
            drained_mb,
        }
    }
}

/// The tiers a reactor has, in `Tier.getNormalVariants` order: starter,
/// basic, hardened, blazing, niotic, spirited, nitro.
pub const REACTOR_TIER_COUNT: usize = 7;

/// One reactor tier's numbers: `generators.reactors` is
/// `GeneratorConfig(reactorCapacity(), reactorTransfer(), reactorProduction())`
/// (`PowahConfig.Generators`), so generation is the `reactorProduction` row
/// (`baseScaling * 250`), capacity that row ×1000 and transfer that row ×4
/// (`DefaultEnergies`). `index` is the tier ordinal `calcConsumption` scales
/// by (`1 + ordinal * 0.25`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactorTier {
    pub generation: i32,
    pub capacity: i32,
    pub transfer: i32,
    pub index: usize,
}

/// The reactor tier at `index` (0 = starter … 6 = nitro), `None` past the
/// ladder.
#[must_use]
pub fn reactor_tier(index: usize) -> Option<ReactorTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; REACTOR_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    let scaling = *BASE_SCALING.get(index)?;
    Some(ReactorTier {
        // `reactorProduction` = `baseScaling * 250`; capacity ×1000 and
        // transfer ×4 are the config row's own derivations.
        generation: scaling * 250,
        capacity: scaling * 250_000,
        transfer: scaling * 1_000,
        index,
    })
}

/// The reactor tank's capacity in millibuckets: upstream's
/// `tank.setCapacity(Util.bucketAmount())` (`ReactorTile` — one bucket).
pub const REACTOR_TANK_CAPACITY_MB: i32 = 1_000;

/// The reactor fuel `item` burns as (`fuelAmount`, `temperature`), from the
/// jar's `data_maps/item/reactor_fuel.json`; `None` for an item the map does
/// not name (upstream's slot 1 refuses it).
#[must_use]
pub fn reactor_fuel(item: &str) -> Option<(i32, i32)> {
    // The jar's map names one entry: uraninite, 100 fuel-ticks at 700.
    match item {
        "powah:uraninite" => Some((100, 700)),
        _ => None,
    }
}

/// The solid coolant `item` loads as (`amount`, `temperature`), from the jar's
/// `data_maps/item/solid_coolant.json`; an unmapped item reads upstream's
/// default `(0, 0)`, which slot 4 refuses.
#[must_use]
pub fn reactor_solid_coolant(item: &str) -> (i32, i32) {
    // The jar's `solid_coolant.json`, six rows; anything else reads the
    // `(0, 0)` default `PowahAPI.getSolidCoolant` returns for an unmapped item.
    match item {
        "powah:dry_ice" => (712, -32),
        "minecraft:blue_ice" => (568, -17),
        "minecraft:packed_ice" => (192, -8),
        "minecraft:ice" => (48, -5),
        "minecraft:snow_block" => (48, -3),
        "minecraft:snowball" => (12, -3),
        _ => (0, 0),
    }
}

/// The coolant temperature of `fluid`°C, as `PowahAPI.getCoolant` reads it from
/// the jar's `data_maps/fluid/fluid_coolant.json` (`#c:water` -> `0`): the
/// same map slice 23 carries for the thermo generator.
#[must_use]
pub fn reactor_coolant_temperature(fluid: &str) -> Option<i32> {
    thermo_coolant_temperature(fluid)
}

/// What one reactor tick's four input slots offer, as the glue read them:
/// the fuel map row of slot 1's item, slot 2's burn time (0 when nothing
/// burnable stands there), slot 3's redstone ticker mains (18 for `redstone`,
/// 162 for `redstone_block`), and slot 4's solid-coolant map row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactorInputs {
    pub fuel: Option<(i32, i32)>,
    pub carbon_burn: i32,
    pub redstone: Option<i32>,
    pub solid: (i32, i32),
    /// The tank holds something (`Tank.isEmpty` false, upstream's gate for
    /// the coolant divisor and the solid-coolant drain).
    pub tank_nonempty: bool,
    /// The tank fluid's coolant temperature (0 for water, and for a fluid the
    /// coolant map does not name — upstream's `orElse(0)`).
    pub coolant_temperature: i32,
    /// The cadence clock: upstream reads its entity `ticks` counter
    /// (`AbstractTickableTile.ticks`, incremented after `postTick`); this
    /// port passes the world game time instead (the saved-counter form lost
    /// increments to discarded write-backs — measured in slice 25's first
    /// game run). Only the phase differs, which upstream's own counter
    /// carries as the placement offset.
    pub entity_ticks: i64,
}

/// What one reactor tick took from its slots and stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactorTick {
    pub produced: i32,
    pub fuel_taken: bool,
    pub carbon_taken: bool,
    pub redstone_taken: bool,
    pub solid_taken: bool,
}

/// The reactor's saved state: the FE buffer and `ReactorTile`'s tickers
/// (fuel, carbon, redstone, solid coolant, temperature), their maxima, the
/// three temperature contributions and the running flag — the fields
/// upstream's `readSync`/`writeSync` carry (as doubles; saved here the same).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reactor {
    pub energy: i32,
    pub fuel: f64,
    pub fuel_max: f64,
    pub carbon: f64,
    pub carbon_max: f64,
    pub redstone: f64,
    pub redstone_max: f64,
    pub solid: f64,
    pub solid_max: f64,
    pub solid_temp: i32,
    pub temp: f64,
    pub temp_max: f64,
    pub base_temp: i32,
    pub carbon_temp: i32,
    pub redstone_temp: i32,
    pub running: bool,
    /// Gen mode (`ReactorTile.genModeOn`, saved as `gen_mode`): when on, the
    /// hysteresis in [`Reactor::check_gen_mode`] stops generation at a full
    /// buffer and resumes it at or below 70%.
    pub gen_mode: bool,
    /// Whether the tick's processes run (`ReactorTile.generate`, saved as
    /// `generate`): true unless gen mode stopped the reactor at a full buffer.
    pub generate: bool,
}

impl Default for Reactor {
    fn default() -> Self {
        Reactor {
            energy: 0,
            fuel: 0.0,
            fuel_max: 1_000.0,
            carbon: 0.0,
            carbon_max: 0.0,
            redstone: 0.0,
            redstone_max: 0.0,
            solid: 0.0,
            solid_max: 0.0,
            solid_temp: 0,
            temp: 0.0,
            temp_max: 1_000.0,
            base_temp: 0,
            carbon_temp: 0,
            redstone_temp: 0,
            running: false,
            gen_mode: false,
            generate: true,
        }
    }
}

impl Reactor {
    /// The empty reactor.
    #[must_use]
    #[allow(
        dead_code,
        reason = "pure API: the glue builds the state from NBT, and the game build does not compile the tests"
    )]
    pub fn new() -> Self {
        Self::default()
    }

    /// One server tick of `ReactorTile.postTick`'s in-build half (the caller
    /// has already applied the redstone gate and the builder): the `generate`
    /// gate around the processes, then the gen-mode hysteresis.
    ///
    /// Upstream gates the four processes and production on
    /// `checkRedstone() && generate`: with `generate` false nothing runs (the
    /// fuel slot is not even loaded), and the reactor is not running.
    /// `checkGenMode` runs after that block, gate or no gate, and can reopen
    /// it for the next tick.
    pub fn tick(&mut self, tier: ReactorTier, inputs: ReactorInputs) -> ReactorTick {
        let took = if self.generate {
            self.process(tier, inputs)
        } else {
            self.running = false;
            ReactorTick::default()
        };
        self.check_gen_mode(tier);
        took
    }

    /// `ReactorTile.checkGenMode`: gen mode arms a hysteresis on the buffer.
    /// At a full buffer generation stops; it resumes only once the buffer
    /// reads at or below 70% (`Energy.getPercent`, `(long) (subSized() * 100)`
    /// over a truncated `stored / capacity`). Upstream runs this check after
    /// the gated process block, every built tick.
    pub fn check_gen_mode(&mut self, tier: ReactorTier) {
        if !self.gen_mode {
            return;
        }
        if self.energy >= tier.capacity {
            self.generate = false;
        } else if (self.energy as f32 / tier.capacity as f32 * 100.0) as i64 <= 70 {
            self.generate = true;
        }
    }

    /// The process half of [`Reactor::tick`], run only while `generate` is on:
    /// process fuel, carbon, redstone and temperature in upstream's order,
    /// then — while `generating` (buffer not full, fuel aboard) — spend fuel
    /// at `calcConsumption` and store `calcProduction` truncated.
    fn process(&mut self, tier: ReactorTier, inputs: ReactorInputs) -> ReactorTick {
        // A `Ticker`'s three moves, upstream's exact arithmetic.
        fn empty(ticks: f64) -> bool {
            ticks <= 0.0
        }
        fn add(ticks: f64, max: f64, amount: f64) -> f64 {
            (ticks + amount).clamp(0.0, max)
        }
        fn back_one(ticks: f64) -> f64 {
            if ticks > 0.0 { ticks - 1.0 } else { ticks }
        }
        fn back_amount(ticks: f64, amount: f64) -> f64 {
            if ticks > 0.0 {
                ticks - ticks.min(amount)
            } else {
                ticks
            }
        }

        let mut took = ReactorTick::default();
        let generating = self.energy < tier.capacity && !empty(self.fuel);

        // `processFuel`: load while the next item fits the cap (or the
        // ticker is empty); an empty ticker zeroes the base temperature.
        if let Some((amount, temperature)) = inputs.fuel
            && (empty(self.fuel) || self.fuel + f64::from(amount) <= self.fuel_max)
        {
            self.fuel = add(self.fuel, self.fuel_max, f64::from(amount));
            self.base_temp = temperature;
            took.fuel_taken = true;
        }
        if empty(self.fuel) {
            self.base_temp = 0;
        }

        // `processCarbon`: load a burnable only into an empty ticker; drain
        // 1 a generating tick.
        if empty(self.carbon) && inputs.carbon_burn > 0 {
            self.carbon = f64::from(inputs.carbon_burn);
            self.carbon_max = self.carbon;
            self.carbon_temp = 180;
            took.carbon_taken = true;
        }
        if !empty(self.carbon) {
            if generating {
                self.carbon = back_one(self.carbon);
                if empty(self.carbon) {
                    self.carbon_max = 0.0;
                }
            }
        } else {
            self.carbon_temp = 0;
        }

        // `processRedstone`: load dust/block mains into an empty ticker
        // (the temperature contribution stands only while one is aboard);
        // drain 1 per 40 entity ticks while generating.
        if empty(self.redstone)
            && let Some(mains) = inputs.redstone
        {
            self.redstone = f64::from(mains);
            self.redstone_max = self.redstone;
            self.redstone_temp = 120;
            took.redstone_taken = true;
        }
        if !empty(self.redstone) {
            if generating && inputs.entity_ticks.rem_euclid(40) == 0 {
                self.redstone = back_one(self.redstone);
                if empty(self.redstone) {
                    self.redstone_max = 0.0;
                }
            }
        } else {
            self.redstone_temp = 0;
        }

        // `processTemperature`: load solid coolant into an empty ticker;
        // it drains 1 per 40 entity ticks only while generating with fluid
        // aboard. The target temperature is the three contributions capped
        // at the ticker's max, divided by the coolant divisor when the
        // tank holds fluid; the temperature walks 1 a tick toward it,
        // falling only on its cadence (5/3/1 by tank and solid state).
        if empty(self.solid) {
            let (amount, temperature) = inputs.solid;
            if amount > 0 && temperature < 2 {
                self.solid = f64::from(amount);
                self.solid_max = self.solid;
                self.solid_temp = temperature;
                took.solid_taken = true;
            }
        }
        if !empty(self.solid) {
            if inputs.tank_nonempty && generating && inputs.entity_ticks.rem_euclid(40) == 0 {
                self.solid = back_one(self.solid);
                if empty(self.solid) {
                    self.solid_max = 0.0;
                }
            }
        } else {
            self.solid_temp = 0;
        }
        let mut target =
            f64::from(self.base_temp + self.carbon_temp + self.redstone_temp).min(self.temp_max);
        if inputs.tank_nonempty {
            let coldness = -inputs.coolant_temperature;
            let divisor = (coldness + self.solid_temp).abs() + 1;
            target /= f64::from(divisor);
        }
        if self.temp < target && self.temp < self.temp_max {
            self.temp += 1.0;
        }
        let fall_period = if !inputs.tank_nonempty {
            5
        } else if empty(self.solid) {
            3
        } else {
            1
        };
        if inputs.entity_ticks.rem_euclid(fall_period) == 0 && self.temp > target {
            self.temp = back_one(self.temp);
        }

        // Production: spend fuel first (at the previous tick's running
        // flag), then store the truncated figure of what remains.
        if generating {
            let calc =
                (self.temp / 1_000.0 * 0.98 / 2.0) * if empty(self.redstone) { 1.0 } else { 1.4 };
            let consumption = if self.running {
                (1.0 + tier.index as f64 * 0.25) * calc
            } else {
                0.0
            };
            self.fuel = back_amount(self.fuel, consumption);
            let carbon_divisor = if empty(self.carbon) { 1.2 } else { 1.0 };
            let redstone_divisor = if empty(self.redstone) { 1.4 } else { 1.0 };
            let made = (1.0 - calc) * (self.fuel / 1_000.0) * f64::from(tier.generation)
                / carbon_divisor
                / redstone_divisor;
            let room = (tier.capacity - self.energy).max(0);
            let stored = (made as i32).clamp(0, room);
            self.energy += stored;
            took.produced = stored;
        }
        self.running = generating;
        took
    }
}

/// The tiers an energy cable has, in `Tier.getNormalVariants` order: starter,
/// basic, hardened, blazing, niotic, spirited, nitro.
pub const CABLE_TIER_COUNT: usize = 7;

/// One energy cable tier's rate: `cableTransfer` at that tier
/// (`config/v2/DefaultEnergies`, `baseScaling * 500`). A cable stores nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CableTier {
    pub transfer: i32,
}

/// The energy cable tier at `index` (0 = starter … 6 = nitro), `None` past the
/// ladder.
#[must_use]
pub fn cable_tier(index: usize) -> Option<CableTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; CABLE_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `cableTransfer` = `reactorProduction * 2` = `baseScaling * 250 * 2`.
    const TRANSFER_PER_SCALING: i32 = 500;
    let scaling = *BASE_SCALING.get(index)?;
    Some(CableTier {
        transfer: scaling * TRANSFER_PER_SCALING,
    })
}

/// How far from an orb a rod may stand (`PowahConfig.general.energizing_range`),
/// in blocks, Chebyshev distance like upstream's `BlockPos.betweenClosed`.
pub const ENERGIZING_RANGE: i32 = 4;
/// The orb's inventory (`this.inv.set(7)`): slot 0 is the result, 1..6 the inputs.
pub const ORB_SLOTS: usize = 7;
/// The orb's result slot, the only one a hopper may take from.
pub const ORB_OUTPUT_SLOT: usize = 0;
/// The orb's six input slots, the only ones a hopper may fill.
pub const ORB_INPUT_SLOTS: usize = ORB_SLOTS - 1;
/// The orb's declared buffer: the largest energizing recipe
/// (`crystal_nitro`'s 20,000,000). A matched recipe's own energy is the cap its
/// tick enforces and its readout shows.
pub const ORB_MAX_ENERGY: i32 = 20_000_000;
/// How many ticks a rod charges before its first fill
/// (`EnergizingRodTile`'s `Ticker(20)`); it fills every tick after that.
pub const ROD_WARMUP: i32 = 20;

/// One energy cell tier's storage numbers: `batteryCapacity` and
/// `batteryTransfer` at that tier (`config/v2/DefaultEnergies`, both derived from
/// `baseScaling` — `× 1_000_000` and `× 1_000`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellTier {
    pub capacity: i32,
    pub transfer: i32,
}

/// The energy cell tier at `index` (0 = starter … 6 = nitro), `None` past the
/// ladder — the creative cell is a source, not a storage tier, and is not carried.
#[must_use]
pub fn cell_tier(index: usize) -> Option<CellTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; CELL_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `batteryCapacity` = `reactorProduction * 4000` = `baseScaling * 250 * 4000`.
    const CAPACITY_PER_SCALING: i32 = 1_000_000;
    /// `batteryTransfer` = `cableTransfer * 2` = `baseScaling * 250 * 4`.
    const TRANSFER_PER_SCALING: i32 = 1_000;
    let scaling = *BASE_SCALING.get(index)?;
    Some(CellTier {
        capacity: scaling * CAPACITY_PER_SCALING,
        transfer: scaling * TRANSFER_PER_SCALING,
    })
}

/// The tiers a battery item has (`Tier.getNormalVariants`, which
/// `Itms.BATTERY` uses), in order: starter, basic, hardened, blazing, niotic,
/// spirited, nitro.
pub const BATTERY_TIER_COUNT: usize = 7;

/// One energy battery item's storage numbers. Upstream's `BatteryItem.getConfig()`
/// is `PowahConfig.EnergyDevices.batteries = new EnergyConfig(batteryCapacity(),
/// batteryTransfer())` (`PowahConfig.java:90-92`): the battery row from
/// `DefaultEnergies.java:62-72`, `baseScaling × 1_000_000` capacity and
/// `baseScaling × 1_000` transfer. A battery is an `ITEM_ENERGY` buffer, not a
/// block, and every tier fits the SDK's `i32` energy type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatteryTier {
    pub capacity: i32,
    pub transfer: i32,
}

/// The battery tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
#[must_use]
pub fn battery_tier(index: usize) -> Option<BatteryTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; BATTERY_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `batteryCapacity` = `reactorProduction * 4000` = `baseScaling * 250 * 4000`.
    const CAPACITY_PER_SCALING: i32 = 1_000_000;
    /// `batteryTransfer` = `cableTransfer * 2` = `baseScaling * 250 * 4`.
    const TRANSFER_PER_SCALING: i32 = 1_000;
    let scaling = *BASE_SCALING.get(index)?;
    Some(BatteryTier {
        capacity: scaling * CAPACITY_PER_SCALING,
        transfer: scaling * TRANSFER_PER_SCALING,
    })
}

/// The creative energy cell's storage numbers. Upstream's
/// `TieredEnergyValues.get(Tier.CREATIVE)` answers `Energy.MAX`
/// (9,000,000,000,000,000,000) for **both** the capacity and the transfer row.
/// The SDK's `ModEnergyBuffer` is `i32`, so the port carries the largest value
/// it can express — `i32::MAX` = 2,147,483,647 FE (recorded as a deviation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreativeCellTier {
    pub capacity: i32,
    pub transfer: i32,
}

/// The creative cell's numbers: upstream's `Energy.MAX`, clamped to the SDK's
/// `i32` energy buffer. The cell is a source, not a seventh storage tier, so it
/// has its own type rather than an entry in [`cell_tier`]'s ladder.
#[must_use]
pub fn creative_cell_tier() -> CreativeCellTier {
    CreativeCellTier {
        capacity: i32::MAX,
        transfer: i32::MAX,
    }
}

/// The buffer a creative cell keeps after giving `given` FE. Upstream's
/// `EnergyCellTile.extractEnergy` passes `simulate || isCreative()` to its
/// buffer, so an extraction from a creative cell never debits it: the source's
/// own readout always shows its full capacity.
#[must_use]
pub fn creative_after_give(stored: i32, _given: i32) -> i32 {
    stored
}

/// One energy discharger tier's storage numbers: upstream's `devices.dischargers` config is the
/// battery config (`PowahConfig.EnergyDevices`), so a tier's numbers are its energy cell's —
/// `batteryCapacity` and `batteryTransfer` at that tier.
pub type DischargerTier = CellTier;

/// The energy discharger tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
#[must_use]
pub fn discharger_tier(index: usize) -> Option<DischargerTier> {
    if index >= DISCHARGER_TIER_COUNT {
        return None;
    }
    cell_tier(index)
}

/// The tiers an energy hopper has, in `Tier.getNormalVariants` order: starter, basic, hardened,
/// blazing, niotic, spirited, nitro (upstream's `Tier.getNormalVariants`, which
/// `Blcks.ENERGY_HOPPER` uses).
pub const HOPPER_TIER_COUNT: usize = 7;

/// One energy hopper tier's numbers (`PowahConfig.EnergyDevices.hoppers`, a `ChargingConfig`):
/// `batteryCapacity` and `batteryTransfer` for its buffer and its faces, and `chargingTransfer`
/// for the most it spends on one item in the container it faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HopperTier {
    /// The tier's buffer (`batteryCapacity`), the same row as the energy cell's.
    pub capacity: i32,
    /// The tier's per-side transfer (`batteryTransfer`), both ways (`Transfer.ALL`).
    pub transfer: i32,
    /// The tier's per-item charging rate (`chargingTransfer`).
    pub charging_rate: i32,
}

/// The energy hopper tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
#[must_use]
pub fn hopper_tier(index: usize) -> Option<HopperTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; HOPPER_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `batteryCapacity` = `reactorProduction * 4000` = `baseScaling * 1_000_000`.
    const CAPACITY_PER_SCALING: i32 = 1_000_000;
    /// `batteryTransfer` = `cableTransfer * 2` = `baseScaling * 1_000`.
    const TRANSFER_PER_SCALING: i32 = 1_000;
    /// `chargingTransfer` = `cableTransfer` = `baseScaling * 500`, the per-item charge rate.
    const CHARGING_PER_SCALING: i32 = 500;
    let scaling = *BASE_SCALING.get(index)?;
    Some(HopperTier {
        capacity: scaling * CAPACITY_PER_SCALING,
        transfer: scaling * TRANSFER_PER_SCALING,
        charging_rate: scaling * CHARGING_PER_SCALING,
    })
}

/// The tiers a player transmitter has, in `Tier.getNormalVariants` order: starter, basic, hardened,
/// blazing, niotic, spirited, nitro (upstream's `Tier.getNormalVariants`, which
/// `Blcks.PLAYER_TRANSMITTER` uses).
pub const TRANSMITTER_TIER_COUNT: usize = 7;

/// One player transmitter tier's numbers (`PowahConfig.EnergyDevices.player_transmitters`, a
/// `ChargingConfig`): `batteryCapacity`/`batteryTransfer` for its buffer and its faces and
/// `chargingTransfer` for the most it spends on one item of the bound player's inventory — the same
/// three rows `hoppers` reads, so a tier's transmitter and hopper are the same numbers.
pub type TransmitterTier = HopperTier;

/// The player transmitter tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
#[must_use]
pub fn transmitter_tier(index: usize) -> Option<TransmitterTier> {
    if index >= TRANSMITTER_TIER_COUNT {
        return None;
    }
    hopper_tier(index)
}

/// How many of a player's inventory slots `Player.invStacks` walks: 36 main (0..36), the armour
/// (36..40) and the off hand (40), in `Inventory`'s own numbers.
pub const PLAYER_INVENTORY_SLOTS: usize = 41;

/// The `ItemPlace::PlayerSlot` number of a slot `Inventory` numbers `slot` (`Player.invStacks`):
/// `Inventory`'s 0..36 are the same, the armour's 36..40 (feet to head) are the item place's
/// 100..=103, and the off hand's 40 is -106 — the numbering NeoForge's `ItemAccess.forPlayerSlot`
/// takes, not `Inventory`'s. `None` past the inventory.
#[must_use]
pub fn player_slot(slot: usize) -> Option<i32> {
    match slot {
        0..=35 => i32::try_from(slot).ok(),
        36..=39 => i32::try_from(100 + (slot - 36)).ok(),
        40 => Some(-106),
        _ => None,
    }
}

/// One pass over a bound player's inventory (`ChargeUtil.chargeItemsInPlayerInv(player,
/// charging_rates.get(variant), energy.getStored())`): the hopper's pass over 41 slots instead of a
/// container's — `Player.invStacks` is the main inventory, the armour and the off hand, so
/// `rooms[slot]` is one of those slots' rooms and `0` for an empty slot or an item with no energy
/// buffer.
#[must_use]
pub fn player_charges(stored: i32, charging_rate: i32, rooms: &[i32]) -> Vec<i32> {
    charge_slots(stored, charging_rate, rooms)
}

/// One pass over the container an energy hopper faces
/// (`ChargeUtil.chargeItemsInContainer(container, charging_rates.get(variant), energy.getStored())`):
/// each slot is asked for `min(the tier's charging rate, what is left of the buffer, the slot's own
/// room)`, the buffer's budget shrinking by what the pass has asked for so far. `rooms[slot]` is
/// that slot's room — `0` for an empty slot or an item with no energy buffer, which is left alone.
#[must_use]
pub fn hopper_charges(stored: i32, charging_rate: i32, rooms: &[i32]) -> Vec<i32> {
    charge_slots(stored, charging_rate, rooms)
}

/// The tiers a solar panel has, in `Tier.getNormalVariants` order: starter, basic, hardened,
/// blazing, niotic, spirited, nitro (upstream's `Tier.getNormalVariants`, which `Blcks.SOLAR_PANEL`
/// uses).
pub const SOLAR_TIER_COUNT: usize = 7;

/// One solar panel tier's numbers (`PowahConfig.Generators.solar_panels`, a `GeneratorConfig`):
/// `passiveProduction` while the panel sees the sky, the tier's `generatorCapacity` for its buffer
/// and `generatorTransfer` for the FE it gives a side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SolarTier {
    /// `passiveProduction` — the one generator row that is not `activeProduction`.
    pub generation: i32,
    /// `generatorCapacity`, the same row a furnator of this tier stores.
    pub capacity: i32,
    /// `generatorTransfer`, the same row a furnator of this tier gives a side.
    pub transfer: i32,
}

/// The solar panel tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
#[must_use]
pub fn solar_tier(index: usize) -> Option<SolarTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; SOLAR_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `DefaultEnergies.baseSlowScaling`, the row `passiveProduction` is derived from.
    const BASE_SLOW_SCALING: [i32; SOLAR_TIER_COUNT] = [1, 3, 5, 10, 20, 40, 100];
    /// `passiveProduction` = `baseSlowScaling * 20`.
    const GENERATION_PER_SCALING: i32 = 20;
    /// `generatorCapacity` = `activeProduction * 1000` = `baseScaling * 20_000`.
    const CAPACITY_PER_SCALING: i32 = 20_000;
    /// `generatorTransfer` = `activeProduction * 4` = `baseScaling * 80`.
    const TRANSFER_PER_SCALING: i32 = 80;
    let scaling = *BASE_SCALING.get(index)?;
    let passive = *BASE_SLOW_SCALING.get(index)?;
    Some(SolarTier {
        generation: passive * GENERATION_PER_SCALING,
        capacity: scaling * CAPACITY_PER_SCALING,
        transfer: scaling * TRANSFER_PER_SCALING,
    })
}

/// What a solar panel reads of the sky above it, as `SolarTile.postTick` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sky {
    /// `Misc.canBlockSeeSky(world, pos.above())`: full sky light at the block above the panel.
    pub can_see_sky: bool,
    /// `world.dimensionType().hasSkyLight()`: the Nether and the End fail this.
    pub has_skylight: bool,
    /// `world.getSkyDarken()`: 0 at noon, 11 at midnight; upstream's daylight test is `< 4`.
    pub darken: i32,
}

impl Sky {
    /// Upstream's `dimensionType().hasSkyLight() && getSkyDarken() < 4`.
    #[must_use]
    pub fn daylight(&self) -> bool {
        self.has_skylight && self.darken < SOLAR_DAY_MAX_DARKEN
    }
}

/// Upstream's `getSkyDarken()` bound: below this it is day, at or above it the panel sleeps.
pub const SOLAR_DAY_MAX_DARKEN: i32 = 4;

/// One solar panel tick's production (`SolarTile.postTick`): a buffer with room, an open sky (a
/// Lens of Ender stands in for it) and daylight in a dimension the sky lights make
/// `min(generation, room)`; anything else makes nothing.
#[must_use]
pub fn solar_production(energy: i32, tier: SolarTier, sky: Sky, lens_of_ender: bool) -> i32 {
    if !(sky.can_see_sky || lens_of_ender) || !sky.daylight() {
        return 0;
    }
    (tier.capacity - energy).max(0).min(tier.generation)
}

/// What using a Lens of Ender on a solar panel does (`LensOfEnderItem.onItemUseFirst`):
/// a panel with no lens fitted gains one — spending the held lens unless the player is
/// creative — and a panel that already has one is left alone (upstream falls through
/// and nothing is consumed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensInstall {
    /// Fit the lens and spend the held one (a non-creative player).
    InstallSpending,
    /// Fit the lens and keep the held one (a creative player).
    InstallKept,
    /// The panel already has a lens: install nothing, consume nothing.
    AlreadyFitted,
}

/// The install rule for a lens used on a solar panel that the click reached.
#[must_use]
pub fn lens_install(has_lens: bool, creative: bool) -> LensInstall {
    if has_lens {
        return LensInstall::AlreadyFitted;
    }
    if creative {
        LensInstall::InstallKept
    } else {
        LensInstall::InstallSpending
    }
}

/// What using a photoelectric pane on a living entity does
/// (`PhotoelectricPaneItem.interactLivingEntity`): with `general.lens_of_ender`
/// enabled, a pane used on an enderman or an endermite gives the player one Lens
/// of Ender and removes the target — spending the held pane unless the player is
/// creative. Any other target, or the config off, falls through untouched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneLens {
    /// Give one lens and spend the held pane (a non-creative player).
    GiveSpending,
    /// Give one lens and keep the held pane (a creative player).
    GiveKept,
    /// Not a lens source: no lens, no spend, the target lives.
    Refused,
}

/// The pane rule for a pane used on a living entity the interaction reached:
/// `enabled` is upstream's `general.lens_of_ender` (default true, carried at its
/// default by this port), `on_target` the exact EnderMan/Endermite class test.
#[must_use]
pub fn pane_lens(enabled: bool, on_target: bool, creative: bool) -> PaneLens {
    if !enabled || !on_target {
        return PaneLens::Refused;
    }
    if creative {
        PaneLens::GiveKept
    } else {
        PaneLens::GiveSpending
    }
}

/// What using a binding card on a living entity does
/// (`BindingCardItem.interactLivingEntity`): with `general.dimensional_binding_card`
/// enabled, the **plain** card used on an EnderMan or an Endermite is replaced in hand by
/// the dimensional card (the bound player copied over) and the target is removed. The
/// dimensional card itself, any other target, or the config off falls through untouched.
/// There is no creative branch upstream: the hand stack is replaced either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimCardConversion {
    /// Replace the held plain card with the dimensional card and remove the target.
    Convert,
    /// Not a conversion: the card and the target are untouched.
    Refused,
}

/// The conversion rule for a binding card used on a living entity the interaction
/// reached: `enabled` is upstream's `general.dimensional_binding_card` (default true,
/// carried at its default by this port), `on_target` the exact EnderMan/Endermite class
/// test, `is_plain` the held stack being `powah:binding_card` rather than the dim card.
#[must_use]
pub fn dim_card_conversion(enabled: bool, on_target: bool, is_plain: bool) -> DimCardConversion {
    if enabled && on_target && is_plain {
        DimCardConversion::Convert
    } else {
        DimCardConversion::Refused
    }
}

/// Whether a transmitter's card may charge its bound player
/// (`PlayerTransmitterTile.postTick`): `card.isMultiDim(stack) || same dimension`.
/// `multi_dim` is the held card being `powah:binding_card_dim` (upstream's constructor
/// flag, item identity rather than a stack component).
#[must_use]
pub fn card_reaches_player(multi_dim: bool, same_level: bool) -> bool {
    multi_dim || same_level
}

/// The item model property a binding card's look switches on
/// (`ItemModelProperties.register(..., Powah.id("bound"), renderBindingCard)`, registered
/// for both card items): the bound variant's model override reads `powah:bound: 1.00`.
pub const BOUND_LOOK_PROPERTY: &str = "powah:bound";

/// Whether a stack draws with its bound look
/// (`ItemModelProperties.renderBindingCard`): 1.0 exactly when the stack carries
/// `powah:bound_player`, 0.0 otherwise — and only for this mod's own property; another
/// mod's property asked of the same stack is never answered here.
#[must_use]
pub fn bound_look(property: &str, has_bound_player: bool) -> bool {
    property == BOUND_LOOK_PROPERTY && has_bound_player
}

/// The chat line a card bound to another player answers with
/// (`Component.translatable("chat.powah.no.binding", boundPlayer.name())`):
/// `This Card is already bound to %s!` in the jar's `en_us.json`.
pub const NO_BINDING_CHAT_KEY: &str = "chat.powah.no.binding";

/// What using a binding card does (`BindingCardItem.use`): an unbound card binds
/// to the player who clicked it; a card bound to someone else refuses with the
/// `chat.powah.no.binding` line and `FAIL` (the component is kept); a card bound
/// to the clicking player themself falls through with `PASS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardUse {
    /// Bind the unbound card to the clicking player.
    Bind,
    /// A card bound to another player: refuse, keep the component, name them.
    RefuseOtherPlayer,
    /// A card bound to the clicking player: nothing happens.
    PassBoundSelf,
}

/// The use rule for a binding card: `has_bound_player` is whether the stack
/// carries `powah:bound_player` at all; `bound_to_actor` is whether that bound
/// player's UUID is the clicking player's (upstream's
/// `playerIn.getUUID().equals(boundPlayer.gameProfileId())`).
#[must_use]
pub fn card_use(has_bound_player: bool, bound_to_actor: bool) -> CardUse {
    if !has_bound_player {
        CardUse::Bind
    } else if bound_to_actor {
        CardUse::PassBoundSelf
    } else {
        CardUse::RefuseOtherPlayer
    }
}

/// The hover line a binding card shows (`BindingCardItem.appendHoverText`): an
/// unbound card adds the refusal-to-bind hint, a bound card names its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardTooltip {
    /// No `powah:bound_player`: `info.powah.click.to.bind`.
    Unbound,
    /// A bound player is carried: `info.lollipop.owner` naming them.
    Bound,
}

/// The unbound card's hover key (`Right click to bind.` in the jar's lang).
pub const CARD_TOOLTIP_UNBOUND_KEY: &str = "info.powah.click.to.bind";

/// The bound card's hover key (`Owner: %s` in the jar's lollipop lang).
pub const CARD_TOOLTIP_OWNER_KEY: &str = "info.lollipop.owner";

/// The hover rule for a binding card: bound exactly when the stack carries a
/// decodable `powah:bound_player` (upstream's `stack.get(...) == null` test).
#[must_use]
pub fn card_tooltip(has_bound_player: bool) -> CardTooltip {
    if has_bound_player {
        CardTooltip::Bound
    } else {
        CardTooltip::Unbound
    }
}

/// The channels one owner's ender network has at most (`EnderNetwork.MAX_CHANNELS`): a channel
/// index is 0 ..= 11, and a tier's own count (below) is what its GUI offers.
pub const MAX_CHANNELS: i32 = 12;

/// The tiers an ender cell and an ender gate have, in `Tier.getNormalVariants` order: starter,
/// basic, hardened, blazing, niotic, spirited, nitro (`Blcks.ENDER_CELL` / `Blcks.ENDER_GATE`).
pub const ENDER_TIER_COUNT: usize = 7;

/// One ender cell or gate tier's numbers (`PowahConfig.EnergyDevices.ender_cells` /
/// `ender_gates`, an `EnderConfig`): the FE one call moves through the channel
/// (`EnderConfig.getTransfer`) and the channels the tier offers
/// (`EnderConfig.channels`, a `TieredChannelValues`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnderTier {
    /// The most one insert or extract moves for this tier (`batteryTransfer` for a cell,
    /// `cableTransfer` for a gate).
    pub transfer: i32,
    /// How many channels the tier offers: the saved index is 0 ..= `channels - 1`
    /// (`TieredChannelValues.getDefault()` = 1, 2, 3, 5, 7, 9, 12).
    pub channels: i32,
}

/// `TieredChannelValues.getDefault()`, in `Tier.getNormalVariants` order.
const ENDER_CHANNELS: [i32; ENDER_TIER_COUNT] = [1, 2, 3, 5, 7, 9, 12];

/// The ender cell tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
///
/// Its transfer is `batteryTransfer()` = `reactorProduction * 2 * 2` = `baseScaling * 1_000`:
/// the energy cell's per-side row, which `PowahConfig` hands the cell's `EnderConfig`.
#[must_use]
pub fn ender_cell_tier(index: usize) -> Option<EnderTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; ENDER_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `batteryTransfer` = `reactorProduction * 4` = `baseScaling * 250 * 4`.
    const TRANSFER_PER_SCALING: i32 = 1_000;
    let scaling = *BASE_SCALING.get(index)?;
    Some(EnderTier {
        transfer: scaling * TRANSFER_PER_SCALING,
        channels: *ENDER_CHANNELS.get(index)?,
    })
}

/// The ender gate tier at `index` (0 = starter … 6 = nitro), `None` past the ladder.
///
/// Its transfer is `cableTransfer()` = `reactorProduction * 2` = `baseScaling * 500`: the cable's
/// rate, which `PowahConfig` hands the gate's `EnderConfig` — a gate is a tap, so it moves at the
/// cable's rate, and it cannot extend the network.
#[must_use]
pub fn ender_gate_tier(index: usize) -> Option<EnderTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; ENDER_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `cableTransfer` = `reactorProduction * 2` = `baseScaling * 250 * 2`.
    const TRANSFER_PER_SCALING: i32 = 500;
    let scaling = *BASE_SCALING.get(index)?;
    Some(EnderTier {
        transfer: scaling * TRANSFER_PER_SCALING,
        channels: *ENDER_CHANNELS.get(index)?,
    })
}

/// The channel a tier offers at `channel`.
///
/// Upstream saves the index on the tile as a `RangedInt(12)` (0..11) and gates the *buttons* it
/// shows with `getMaxChannels()`; the port has no GUI, so its `/powah channel` is that gate and a
/// value past the tier's count never reaches the tile.
#[must_use]
pub fn channel_clamped(channel: i32, channels: i32) -> i32 {
    channel.clamp(0, (channels - 1).max(0))
}

/// One channel of an owner's ender network: what it holds and what it can hold
/// (`EnderNetwork`'s shared `Energy`). Its capacity is 0 until an extender item is inserted, so a
/// fresh channel stores nothing — upstream's own empty network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Channel {
    /// The FE the channel holds.
    pub stored: i32,
    /// The FE the channel can hold.
    pub capacity: i32,
}

impl Channel {
    /// `Energy.receiveEnergy`: at most the room, the tier's transfer and what was offered.
    #[must_use]
    pub fn insert(self, amount: i32, transfer: i32) -> (Channel, i32) {
        let moved = (self.capacity - self.stored)
            .max(0)
            .min(transfer.max(0))
            .min(amount.max(0));
        (
            Channel {
                stored: self.stored + moved,
                ..self
            },
            moved,
        )
    }

    /// `Energy.extractEnergy`: at most what the channel holds and the tier's transfer.
    #[must_use]
    pub fn extract(self, amount: i32, transfer: i32) -> (Channel, i32) {
        let moved = self.stored.max(0).min(transfer.max(0)).min(amount.max(0));
        (
            Channel {
                stored: self.stored - moved,
                ..self
            },
            moved,
        )
    }

    /// `AbstractEnderTile.onSlotChanged`: an extender item's capacity joins the channel and the
    /// item's own charge is spent into it, clamped to the new capacity (upstream runs
    /// `energy.setCapacity(newCap)` then `energy.setStored(stored + extended)`, whose setters clamp).
    #[must_use]
    pub fn extended(self, capacity: i32, stored: i32) -> Channel {
        let capacity = self.capacity.saturating_add(capacity.max(0));
        Channel {
            stored: clamp_energy(self.stored.saturating_add(stored.max(0)), capacity),
            capacity,
        }
    }
}

/// One pass's worth of charge steps over a machine's slots
/// (`ChargeUtil.transferSlotList` with `min(maxPerStack, maxTotal - charged)`): each slot takes
/// `min(per_slot, what is left of the budget, the slot's own room)`, the budget shrinking by what
/// the pass has taken so far. `rooms[slot]` is that slot's room — `0` for an empty slot or an item
/// with no energy buffer, which is left alone.
#[must_use]
pub fn charge_slots(stored: i32, per_slot: i32, rooms: &[i32]) -> Vec<i32> {
    let mut budget = stored.max(0);
    let mut planned = Vec::with_capacity(rooms.len());
    for room in rooms {
        let asked = charge_step(budget, per_slot, *room);
        budget -= asked;
        planned.push(asked);
    }
    planned
}

/// Energy clamped into a buffer.
#[must_use]
pub fn clamp_energy(energy: i32, capacity: i32) -> i32 {
    energy.clamp(0, capacity.max(0))
}

/// `floor(energy / capacity * 15)`, as upstream's `getComparatorStrength`.
#[must_use]
pub fn comparator_strength(energy: i32, capacity: i32) -> i32 {
    if capacity <= 0 {
        return 0;
    }
    let strength = (i64::from(energy.max(0)) * 15 / i64::from(capacity)) as i32;
    strength.clamp(0, 15)
}

/// Upstream `EnergizingOrbBlock.getAnalogOutputSignal`: the count of non-empty stacks in the orb's
/// inventory, capped at 15. The orb has seven slots upstream, so the cap is a guard rather than a
/// reachable value; the rule is a count, not a fraction of the buffer.
#[must_use]
pub fn stack_comparator(non_empty_stacks: usize) -> i32 {
    non_empty_stacks.min(15) as i32
}

/// Upstream's `extractFromSides`: at most the transfer, and never more than is
/// stored.
#[must_use]
pub fn push_amount(stored: i32, transfer: i32) -> i32 {
    stored.max(0).min(transfer.max(0))
}

/// How much one charge step moves into an item (`ChargeUtil.transferSlotList`
/// with `min(maxPerStack, maxTotal - charged)` and the item's own room):
/// `min(transfer, stored, room)`, never negative.
#[must_use]
pub fn charge_step(stored: i32, transfer: i32, room: i32) -> i32 {
    stored.max(0).min(transfer.max(0)).min(room.max(0))
}

/// How much one discharge step takes out of an item (`ChargeUtil.transferSlotList` with
/// `min(maxPerStack, maxTotal - charged)`, calling the item's `extractEnergy`):
/// `min(the item's own charge, the tier's transfer, the buffer's room)`, never negative. It is
/// [`charge_step`]'s mirror — the item is the source and the machine's buffer takes.
#[must_use]
pub fn discharge_step(held: i32, transfer: i32, room: i32) -> i32 {
    held.max(0).min(transfer.max(0)).min(room.max(0))
}

/// What a broken machine's own item carries (upstream's `keepEnergy`):
/// `Some(energy)` when the buffer holds something, clamped into the tier,
/// `None` when it is empty — upstream writes the storable compound only when it
/// is not empty.
#[must_use]
pub fn carried_energy(energy: i32, capacity: i32) -> Option<i32> {
    let carried = clamp_energy(energy, capacity);
    (carried > 0).then_some(carried)
}

/// The FE a placed machine takes from its item's payload, clamped into the
/// tier's capacity so a doctored item cannot create FE.
#[must_use]
pub fn restored_energy(asked: i32, capacity: i32) -> i32 {
    clamp_energy(asked, capacity)
}

/// The Furnator's saved state: the buffer and the carbon left to burn, with
/// the carbon's own maximum (`Ticker`'s `maxTicks`: the loaded fuel's
/// `burnTime * energy_per_fuel_tick`), which the carbon gauge divides by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Furnator {
    pub energy: i32,
    pub carbon: i32,
    pub carbon_max: i32,
}

impl Furnator {
    /// The empty furnator.
    #[must_use]
    #[allow(
        dead_code,
        reason = "pure API: the glue builds the state from NBT, and the game build does not compile the tests"
    )]
    pub fn new() -> Self {
        Self::default()
    }

    /// Upstream's refuel gate: no carbon left (the buffer's room does not
    /// matter — fuel becomes carbon first and burns when there is room).
    #[must_use]
    pub fn wants_fuel(&self) -> bool {
        self.carbon <= 0
    }

    /// True while carbon is left (upstream's `!carbon.isEmpty()`).
    #[must_use]
    pub fn burning(&self) -> bool {
        self.carbon > 0
    }

    /// Take one fuel item's burn time. False when nothing was taken.
    pub fn load_fuel(&mut self, burn_time: u32) -> bool {
        if self.burning() || burn_time == 0 {
            return false;
        }
        self.carbon = i32::try_from(burn_time)
            .unwrap_or(i32::MAX)
            .saturating_mul(ENERGY_PER_FUEL_TICK);
        // `Ticker.setAll`: the ticks and the maximum together.
        self.carbon_max = self.carbon;
        true
    }

    /// One server tick: produce `min(space, generation, carbon)` at this tier.
    /// Returns the FE stored (0 when the buffer is full or nothing is burning). A
    /// full buffer does not drain carbon.
    pub fn tick(&mut self, tier: FurnatorTier) -> i32 {
        let space = (tier.capacity - self.energy).max(0);
        let produced = space.min(tier.generation).min(self.carbon.max(0));
        if produced > 0 {
            self.energy += produced;
            self.carbon -= produced;
            if self.carbon == 0 {
                // The jar's `setAll(0)` when the ticker empties.
                self.carbon_max = 0;
            }
        }
        produced
    }
}

/// A neighbour's energy buffer as one side reaches it (`native_energy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Neighbour {
    pub energy: i32,
    pub capacity: i32,
    pub max_insert: i32,
    pub max_extract: i32,
    pub can_insert: bool,
    pub can_extract: bool,
}

impl Neighbour {
    /// The room left for an insert.
    #[must_use]
    pub fn space(&self) -> i32 {
        if self.can_insert {
            (self.capacity - self.energy).max(0)
        } else {
            0
        }
    }

    /// What one move may take out of it.
    #[must_use]
    pub fn available(&self) -> i32 {
        if self.can_extract {
            self.energy.max(0).min(self.max_extract.max(0))
        } else {
            0
        }
    }
}

/// One `native_move_energy` call: `from` and `to` are neighbour indexes
/// (0 = down, as `Direction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub from: usize,
    pub to: usize,
    pub amount: i32,
}

/// The moves one cable makes in a tick, from its six sides as `native_energy`
/// presents them: from each neighbour that can give into each that can take, up
/// to the cable's transfer rate in total. `rotation` rotates the starting side so
/// two equal sources share the cable as upstream's round-robin does. A cable
/// stores nothing, so no move starts and ends at the same neighbour, and the
/// total never exceeds `transfer`.
///
/// This is [`network_moves`] on one cable's six sides; both delegate to the one
/// planner, so the single-cable plan slice 1 proved in game and the network plan
/// cannot drift apart.
#[must_use]
pub fn cable_moves(
    neighbours: &[Option<Neighbour>; 6],
    transfer: i32,
    rotation: usize,
) -> Vec<Transfer> {
    plan(neighbours, transfer, rotation)
}

/// The one planner: `sides` is every place the relay can reach, in the order the
/// caller gathered them (`None` for an unreachable place). Upstream's
/// `CableNet` walks the connected cables round-robin and pushes into each energy
/// side at most a cable's transfer; here one plan covers the whole relay, so the
/// budget is spent once across every source and sink in it.
fn plan(sides: &[Option<Neighbour>], transfer: i32, rotation: usize) -> Vec<Transfer> {
    let mut moves = Vec::new();
    let count = sides.len();
    if count == 0 {
        return moves;
    }
    let start = rotation % count;
    let mut budget = transfer.max(0);
    let mut sink = sides.to_vec();
    for step in 0..count {
        if budget == 0 {
            break;
        }
        let from = (start + step) % count;
        let Some(source) = sides[from] else {
            continue;
        };
        let mut available = source.available();
        for other in 0..count {
            if available == 0 || budget == 0 {
                break;
            }
            let to = (start + other) % count;
            if to == from {
                continue;
            }
            let Some(target) = sink[to] else {
                continue;
            };
            // A network only runs from the fuller store to the emptier one: a storage would
            // otherwise give back what it received on the next tick, because the rotation picks
            // the receiver as a source as soon as it holds a step (measured in game 2026-11-23:
            // two cells on one cable ping-ponged 500/0 for a hundred ticks). A provider — a
            // furnator, a solar panel, a discharger, whose `can_insert` is false — always gives:
            // its buffer is filled by its own tick, not by the network.
            if source.can_insert && target.can_insert && source.energy <= target.energy {
                continue;
            }
            let amount = available
                .min(target.space())
                .min(target.max_insert.max(0))
                .min(budget);
            if amount <= 0 {
                continue;
            }
            moves.push(Transfer { from, to, amount });
            available -= amount;
            budget -= amount;
            let mut after = target;
            after.energy += amount;
            sink[to] = Some(after);
        }
    }
    moves
}

/// The moves one **cable network** makes in a tick. `ports` are the network's
/// external energy sides — every neighbour that is not a cable, of every cable in
/// the network — in the order the caller gathered them; `from`/`to` index that
/// slice.
///
/// The network is one relay: it spends one cable's transfer per tick, not one per
/// cable, so a longer run carries the same rate and the readout's "moves up to
/// 500 FE/t" stays true for the whole network.
#[must_use]
pub fn network_moves(ports: &[Neighbour], transfer: i32, rotation: usize) -> Vec<Transfer> {
    let sides: Vec<Option<Neighbour>> = ports.iter().copied().map(Some).collect();
    plan(&sides, transfer, rotation)
}

/// The most ingredients one energizing recipe has (the nitro crystal's four).
pub const MAX_INGREDIENTS: usize = 6;

/// The tiers an energizing rod has, in `Tier.getNormalVariants` order: starter,
/// basic, hardened, blazing, niotic, spirited, nitro.
pub const ROD_TIER_COUNT: usize = 7;

/// One energizing rod tier's numbers: `energizingCapacity` and
/// `energizingTransfer` at that tier (`config/v2/DefaultEnergies`, both derived
/// from `baseScaling` — `× 10_000` and `× 100`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RodTier {
    pub capacity: i32,
    pub transfer: i32,
}

/// The energizing rod tier at `index` (0 = starter … 6 = nitro), `None` past the
/// ladder.
#[must_use]
pub fn rod_tier(index: usize) -> Option<RodTier> {
    /// `DefaultEnergies.baseScaling`, in `Tier.getNormalVariants` order.
    const BASE_SCALING: [i32; ROD_TIER_COUNT] = [1, 4, 10, 40, 100, 400, 2_000];
    /// `energizingTransfer` = `baseScaling * 100`.
    const TRANSFER_PER_SCALING: i32 = 100;
    /// `energizingCapacity` = `energizingTransfer * 100`.
    const CAPACITY_PER_SCALING: i32 = 10_000;
    let scaling = *BASE_SCALING.get(index)?;
    Some(RodTier {
        capacity: scaling * CAPACITY_PER_SCALING,
        transfer: scaling * TRANSFER_PER_SCALING,
    })
}

/// One energizing recipe, as the jar's `data/powah/recipe/energizing/*.json`
/// declare it: the result, the energy the orb's buffer must reach, and the
/// ingredients the six input slots must hold.
///
/// An ingredient is the list of item ids one jar ingredient accepts. The jar
/// writes most of them as NeoForge `c:` tags, which 26.3 has no equivalent of;
/// each is carried as the vanilla member(s) it resolves to (see `notes.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnergizingRecipe {
    pub output: &'static str,
    pub count: i32,
    pub energy: i32,
    pub ingredients: &'static [&'static [&'static str]],
}

/// The energizing recipes this port carries, in the jar's own order: steel, the
/// one blaze-powder and the one blaze-rod blazing crystal, niotic, spirited and
/// the nitro crystal, then the ender core slice 11's recipes are built on, then
/// slice 24's four uraninite rows (poor ore, ore, dense ore, raw uraninite), then
/// slice 29's dry-ice row, then slice 30's charged-snowball row. The jar's
/// `uraninite_from_uranium` tag row is not in this list (slice 38): its
/// members are the running game's merged tag, answered by the caller —
/// see [`uranium_energizing`].
#[must_use]
pub fn energizing() -> &'static [EnergizingRecipe] {
    /// The jar's `data/powah/recipe/energizing/*.json`. Each jar ingredient is a
    /// NeoForge `c:` tag (or an item); 26.3 has no `c:` tags, so the list is the
    /// vanilla member(s) the tag resolves to (see `notes.md`, slice 5). The
    /// `c:ores/uraninite_*` tags resolve to this port's own ore blocks.
    static RECIPES: [EnergizingRecipe; 13] = [
        EnergizingRecipe {
            output: "powah:steel_energized",
            count: 2,
            energy: 10_000,
            // `c:ingots/iron`, `c:ingots/gold`
            ingredients: &[&["minecraft:iron_ingot"], &["minecraft:gold_ingot"]],
        },
        EnergizingRecipe {
            output: "powah:crystal_blazing",
            count: 1,
            energy: 120_000,
            // four `minecraft:blaze_powder`
            ingredients: &[
                &["minecraft:blaze_powder"],
                &["minecraft:blaze_powder"],
                &["minecraft:blaze_powder"],
                &["minecraft:blaze_powder"],
            ],
        },
        EnergizingRecipe {
            output: "powah:crystal_blazing",
            count: 1,
            energy: 120_000,
            // `c:rods/blaze`
            ingredients: &[&["minecraft:blaze_rod"]],
        },
        EnergizingRecipe {
            output: "powah:crystal_niotic",
            count: 1,
            energy: 300_000,
            // `c:gems/diamond`
            ingredients: &[&["minecraft:diamond"]],
        },
        EnergizingRecipe {
            output: "powah:crystal_spirited",
            count: 1,
            energy: 1_000_000,
            // `c:gems/emerald`
            ingredients: &[&["minecraft:emerald"]],
        },
        EnergizingRecipe {
            output: "powah:crystal_nitro",
            count: 16,
            energy: 20_000_000,
            // `c:nether_stars`, two `c:storage_blocks/redstone`, a blazing crystal block
            ingredients: &[
                &["minecraft:nether_star"],
                &["minecraft:redstone_block"],
                &["minecraft:redstone_block"],
                &["powah:blazing_crystal_block"],
            ],
        },
        EnergizingRecipe {
            // `data/powah/recipe/energizing/ender_core.json`: the cell and gate ladders' core.
            output: "powah:ender_core",
            count: 1,
            energy: 50_000,
            ingredients: &[
                &["minecraft:ender_eye"],
                &["powah:dielectric_casing"],
                &["powah:capacitor_basic_tiny"],
            ],
        },
        EnergizingRecipe {
            // `uraninite_from_ore_poor.json`: one `c:ores/uraninite_poor` block → 3.
            output: "powah:uraninite",
            count: 3,
            energy: 25_000,
            ingredients: &[&[
                "powah:uraninite_ore_poor",
                "powah:deepslate_uraninite_ore_poor",
            ]],
        },
        EnergizingRecipe {
            // `uraninite_from_ore.json`: one `c:ores/uraninite_regular` block → 5.
            output: "powah:uraninite",
            count: 5,
            energy: 50_000,
            ingredients: &[&["powah:uraninite_ore", "powah:deepslate_uraninite_ore"]],
        },
        EnergizingRecipe {
            // `uraninite_from_ore_dense.json`: one `c:ores/uraninite_dense` block → 10.
            output: "powah:uraninite",
            count: 10,
            energy: 100_000,
            ingredients: &[&[
                "powah:uraninite_ore_dense",
                "powah:deepslate_uraninite_ore_dense",
            ]],
        },
        EnergizingRecipe {
            // `uraninite_from_raw.json`: one raw uraninite → 2.
            output: "powah:uraninite",
            count: 2,
            energy: 2_000,
            ingredients: &[&["powah:uraninite_raw"]],
        },
        EnergizingRecipe {
            // `dry_ice.json` (RecipeProvider.java:1910): two `c:ices/blue`
            // slots → one dry ice. `c:ices/blue` resolves to blue ice alone.
            output: "powah:dry_ice",
            count: 1,
            energy: 10_000,
            ingredients: &[&["minecraft:blue_ice"], &["minecraft:blue_ice"]],
        },
        EnergizingRecipe {
            // `charged_snowball.json` (RecipeProvider.java:1908): one
            // `minecraft:snowball` -> one charged snowball at 500,000 FE.
            output: "powah:charged_snowball",
            count: 1,
            energy: 500_000,
            ingredients: &[&["minecraft:snowball"]],
        },
    ];
    &RECIPES
}

impl EnergizingRecipe {
    /// Upstream's `EnergizingRecipe.matches`: each filled input slot takes one
    /// ingredient, in any order, and every ingredient must be used. A stack of
    /// four blaze powder in one slot is *one* filled slot, as the jar's
    /// slot-limit-1 inputs make it.
    #[must_use]
    pub fn matches(&self, inputs: &[&str]) -> bool {
        let mut used = [false; MAX_INGREDIENTS];
        if inputs.len() != self.ingredients.len() || inputs.len() > MAX_INGREDIENTS {
            return false;
        }
        for input in inputs {
            let mut taken = false;
            for (index, ingredient) in self.ingredients.iter().enumerate() {
                if !used[index] && ingredient.contains(input) {
                    used[index] = true;
                    taken = true;
                    break;
                }
            }
            if !taken {
                return false;
            }
        }
        true
    }
}

/// The recipe the orb's filled input slots match, `None` when they match none.
#[must_use]
pub fn energize(inputs: &[&str]) -> Option<&'static EnergizingRecipe> {
    energizing().iter().find(|recipe| recipe.matches(inputs))
}

/// The item tag the jar's last uraninite row reads (`ITags.Items.URANIUM_INGOTS`).
pub const URANIUM_INGOT_TAG: &str = "c:ingots/uranium";

/// The jar's `uraninite_from_uranium` row, if `inputs` are exactly one filled
/// slot whose item the game answered is in [`URANIUM_INGOT_TAG`].
///
/// The row's one ingredient is a tag, not a concrete id, so it cannot sit in
/// [`energizing`] beside the concrete rows: its member list is whatever the
/// merged tag holds in the running game (this port's Mekanism registers
/// `mekanism:ingot_uranium` there; a powah-only world registers nothing and
/// the row, like the jar's `tag_empty` condition, simply never matches). The
/// caller answers membership per input and this rule decides; fetching the
/// answer live each tick keeps a `/reload` honest with no cache to drop.
#[must_use]
pub fn uranium_energizing(
    inputs: &[&str],
    in_uranium_ingot_tag: &[bool],
) -> Option<&'static EnergizingRecipe> {
    static RECIPE: EnergizingRecipe = EnergizingRecipe {
        // `data/powah/recipe/energizing/uraninite_from_uranium.json`: one
        // `c:ingots/uranium` ingot at 30,000 FE makes one uraninite. The
        // single ingredient slot names no concrete member — the empty list
        // is the tag slot `in_uranium_ingot_tag` answers for; `matches` is
        // not this row's test.
        output: "powah:uraninite",
        count: 1,
        energy: 30_000,
        ingredients: &[&[]],
    };
    match (inputs, in_uranium_ingot_tag) {
        ([_], [true]) => Some(&RECIPE),
        _ => None,
    }
}

/// The charged snowball's thrown entity type (`entity/Entities.java:13`).
pub const CHARGED_SNOWBALL_ENTITY: &str = "powah:charged_snowball";

/// What a charged snowball's hit deals a blaze (`ChargedSnowballEntity.java:37`).
pub const CHARGED_SNOWBALL_BLAZE_DAMAGE: f32 = 3.0;

/// What one charged-snowball impact decides: `Some(damage)` for this port's
/// projectile — the jar's hurt amount for the struck entity (3 for a blaze,
/// 0 for anything else, block hits included) — and `None` for any other
/// projectile, whose hit is not ours to answer.
#[must_use]
pub fn charged_snowball_hit(kind: &str, entity_kind: &str) -> Option<f32> {
    if kind != CHARGED_SNOWBALL_ENTITY {
        return None;
    }
    Some(if entity_kind == "minecraft:blaze" {
        CHARGED_SNOWBALL_BLAZE_DAMAGE
    } else {
        0.0
    })
}

/// The point the jar's lightning strikes: `Vec3.atBottomCenterOf` the impact
/// block (`ChargedSnowballEntity.java:44`) — the hit point floored to its
/// block, centred in x/z, at the block's bottom in y.
#[must_use]
pub fn lightning_point(at: [f64; 3]) -> [f64; 3] {
    [at[0].floor() + 0.5, at[1].floor(), at[2].floor() + 0.5]
}

/// What one orb tick decides: the recipe its inputs match, the buffer it holds
/// afterwards (0 when it completes or clears) and whether the recipe is finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbStep {
    pub recipe: Option<&'static EnergizingRecipe>,
    pub energy: i32,
    pub done: bool,
}

/// The orb's rule (`EnergizingOrbTile.onSlotChanged` + `fillEnergy`): a matching
/// recipe sets the buffer's capacity to *its* energy, a different recipe clears
/// it (`onSlotChanged` zeroes the buffer), and a buffer that reached the capacity
/// produces the result. `recorded` is the recipe output the orb last matched;
/// `None` adopts the energy a rod already moved in (upstream has no such window,
/// but a rod may fill on the tick the inputs arrive, and that energy is the
/// recipe's, not another's).
///
/// A buffer above the recipe's energy is `done`, never clamped down to it: the
/// card only ever takes room up to the capacity, so a higher value can only come
/// from a harness `set`.
#[must_use]
pub fn orb_step(inputs: &[&str], energy: i32, recorded: Option<&str>) -> OrbStep {
    orb_step_for(energize(inputs), energy, recorded)
}

/// One orb tick where the game's tag answer for each input is known (the
/// `uraninite_from_uranium` row): as [`orb_step`], with the tag row added.
#[must_use]
pub fn orb_step_tagged(
    inputs: &[&str],
    energy: i32,
    recorded: Option<&str>,
    in_uranium_ingot_tag: &[bool],
) -> OrbStep {
    let recipe = energize(inputs).or_else(|| uranium_energizing(inputs, in_uranium_ingot_tag));
    orb_step_for(recipe, energy, recorded)
}

fn orb_step_for(
    recipe: Option<&'static EnergizingRecipe>,
    energy: i32,
    recorded: Option<&str>,
) -> OrbStep {
    let Some(recipe) = recipe else {
        return OrbStep {
            recipe: None,
            energy: 0,
            done: false,
        };
    };
    let changed_recipe = recorded.is_some_and(|output| output != recipe.output);
    let held = if changed_recipe {
        0
    } else {
        clamp_energy(energy, recipe.energy)
    };
    let done = held >= recipe.energy;
    OrbStep {
        recipe: Some(recipe),
        energy: if done { 0 } else { held },
        done,
    }
}

/// What one rod tick moves into its orb, from the orb's own formula
/// (`EnergizingOrbTile.fillEnergy`): the room left in the orb, capped by what the
/// rod holds and by the rod tier's transfer.
#[must_use]
pub fn orb_fill(rod_stored: i32, rod_transfer: i32, orb_stored: i32, capacity: i32) -> i32 {
    let room = (capacity.max(0) - orb_stored.max(0)).max(0);
    room.min(rod_stored.max(0).min(rod_transfer.max(0)))
}

/// One rod tick's warm-up (`EnergizingRodTile`'s `Ticker(20)`): `charging` is
/// true while the orb has a recipe *and* the rod holds energy. The counter walks
/// up to [`ROD_WARMUP`] and then stays there, which is upstream's behaviour: the
/// warm-up delays the first fill by 20 ticks, it does not throttle later ones.
#[must_use]
pub fn rod_cooldown(charging: bool, cooldown: i32) -> i32 {
    if charging {
        (cooldown.max(0) + 1).min(ROD_WARMUP)
    } else {
        (cooldown - 1).max(0)
    }
}

/// Upstream's `Redstone` (`lib/logistics/Redstone.java`): the three modes a machine's GUI button
/// cycles through, in the enum's own ordinal order, which is what the block entity saves under
/// `redstone_mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RedstoneMode {
    /// No gate: the machine always runs (upstream's default, `Redstone.IGNORE`).
    #[default]
    Ignore,
    /// The machine runs only while a neighbour powers it (`Redstone.ON`).
    On,
    /// The machine runs only while no neighbour powers it (`Redstone.OFF`).
    Off,
}

impl RedstoneMode {
    /// The three modes in `Redstone.values()` order, which is the ordinal order.
    pub const ALL: [RedstoneMode; 3] = [Self::Ignore, Self::On, Self::Off];

    /// The ordinal upstream saves (`writeSync`'s `redstone_mode`).
    #[must_use]
    pub fn ordinal(self) -> i32 {
        match self {
            Self::Ignore => 0,
            Self::On => 1,
            Self::Off => 2,
        }
    }

    /// The mode an ordinal names. Upstream indexes `Redstone.values()` directly and would throw
    /// on a doctored value; a value outside the three reads as the default here.
    #[must_use]
    pub fn from_ordinal(value: i32) -> RedstoneMode {
        Self::ALL
            .into_iter()
            .find(|mode| mode.ordinal() == value)
            .unwrap_or_default()
    }

    /// The mode's name as this port's readout spells it: upstream's lang keys are
    /// `info.lollipop.ignore`/`on`/`off`, named after `Redstone.IGNORE` and friends.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Ignore => "ignore",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    /// The word the `/powah redstone` usage uses for this mode: `ignored` for the default (upstream's
    /// enum is `IGNORE`, and a command reads as English) and the mode's own name otherwise. `ignore`
    /// is accepted beside it, because that is the spelling `name` gives the readout.
    #[must_use]
    pub fn command_word(self) -> &'static str {
        match self {
            Self::Ignore => "ignored",
            other => other.name(),
        }
    }

    /// The mode a command word names, `None` for anything else. `ignored` is accepted beside
    /// `ignore`, because the command reads better that way and both name the same mode.
    #[must_use]
    pub fn named(name: &str) -> Option<RedstoneMode> {
        match name {
            "ignore" | "ignored" => Some(Self::Ignore),
            "on" => Some(Self::On),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    /// The next mode, as the GUI button's `NextRedstoneModePacket` cycles: `IGNORE` → `ON` →
    /// `OFF` → `IGNORE`.
    #[must_use]
    pub fn next(self) -> RedstoneMode {
        match self {
            Self::Ignore => Self::On,
            Self::On => Self::Off,
            Self::Off => Self::Ignore,
        }
    }
}

/// `AbstractTileEntity.checkRedstone()`: whether the machine does its work this tick, from its
/// mode and whether any neighbour powers it (`level.getBestNeighborSignal(pos) > 0`).
#[must_use]
pub fn check_redstone(mode: RedstoneMode, powered: bool) -> bool {
    match mode {
        // Upstream returns true before it ever reads the signal: IGNORE is the cheap default.
        RedstoneMode::Ignore => true,
        RedstoneMode::On => powered,
        RedstoneMode::Off => !powered,
    }
}

/// Upstream's `owmii.powah.lib.logistics.Transfer`: the four modes a `SideConfig`
/// holds on each of a machine's six faces. The pin's `ModEnergyBuffer` only has
/// face booleans (`insert_faces`/`extract_faces`), so the four-type config is
/// carried here and saved per face in the block entity's `side_transfer_type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferType {
    /// Both directions: the machine's default as an energy *storage*.
    All,
    /// Give only (upstream's `EXTRACT`, shown as "push" in its GUI).
    Extract,
    /// Take only (upstream's `RECEIVE`, shown as "pull" in its GUI).
    Receive,
    /// Neither direction.
    None,
}

impl TransferType {
    /// Upstream's `Transfer.values()`, in ordinal order.
    pub const ALL: [Self; 4] = [Self::All, Self::Extract, Self::Receive, Self::None];

    /// The ordinal `SideConfig.write` saves (`transfer.ordinal()`).
    #[must_use]
    pub fn ordinal(self) -> i32 {
        match self {
            Self::All => 0,
            Self::Extract => 1,
            Self::Receive => 2,
            Self::None => 3,
        }
    }

    /// The type a saved ordinal names, defaulting to `NONE` for an out-of-range value
    /// (upstream indexes `Transfer.values()` directly; a corrupt save must not abort a tick).
    #[must_use]
    pub fn from_ordinal(value: i32) -> Self {
        Self::ALL
            .get(usize::try_from(value).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(Self::None)
    }

    /// The command word and readout spelling, upstream's lowercase enum name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Extract => "extract",
            Self::Receive => "receive",
            Self::None => "none",
        }
    }

    /// The type a command word names, `None` for anything else (the dispatcher cannot
    /// enumerate these words as literals, so the command body resolves them).
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Whether FE may leave through a face of this type (`Transfer.canExtract`).
    #[must_use]
    pub fn can_extract(self) -> bool {
        matches!(self, Self::All | Self::Extract)
    }

    /// Whether FE may enter through a face of this type (`Transfer.canReceive`).
    #[must_use]
    pub fn can_receive(self) -> bool {
        matches!(self, Self::All | Self::Receive)
    }

    /// `Transfer.next(default)`: with `ALL` the button cycles all→extract→receive→none→all;
    /// with `EXTRACT` or `RECEIVE` it toggles that type and `NONE`.
    #[must_use]
    pub fn next(self, default: Self) -> Self {
        match default {
            Self::All => Self::ALL[(self.ordinal() as usize + 1) % Self::ALL.len()],
            Self::Extract | Self::Receive => {
                if self == Self::None {
                    default
                } else {
                    Self::None
                }
            }
            // Upstream's `next` returns NONE for a storage whose own type is NONE.
            Self::None => Self::None,
        }
    }
}

/// The six faces a fresh machine starts with: upstream's `SideConfig.init` fills every
/// face it can present with the storage's own `getTransferType()` (before NBT is read),
/// and `setType` refuses a face `isEnergyPresent` denies, so those stay `NONE`.
#[must_use]
pub fn default_sides(default: TransferType, faces: [bool; 6]) -> [TransferType; 6] {
    std::array::from_fn(|face| {
        if faces[face] {
            default
        } else {
            TransferType::None
        }
    })
}

/// The face type the wrench's CONFIG-mode click leaves on a machine. Upstream's
/// `Transfer.next(storage.getTransferType())` is the whole rule: for a cell (an
/// energy *storage*, default `ALL`) the four types cycle
/// `all → extract → receive → none → all`; a give-only/take-only machine toggles its
/// own type and `none`; a machine whose storage type is `NONE` never changes. The
/// wrench's shift-click mode cycle is a separate client/player-inventory concern
/// (not ported); by default a fresh wrench is in `WrenchMode.CONFIG`.
#[must_use]
pub fn wrench_next_face(current: TransferType, default: TransferType) -> TransferType {
    current.next(default)
}

// ---------------------------------------------------------------------------
// The machine screens' buttons: `AbstractEnergyScreen` / `AbstractTileScreen`
// ---------------------------------------------------------------------------

/// The id of the all-sides button: upstream's `NextEnergyConfigPacket` sends
/// `6` for `SideConfig.nextTypeAll`.
pub const BUTTON_ALL_SIDES: i32 = 6;
/// The id of the redstone button. Upstream sends it as its own packet
/// (`NextRedstoneModePacket`); this port's one `menu_button` id space carries
/// both, so the redstone widget takes the id after the seven side ones.
pub const BUTTON_REDSTONE: i32 = 7;
/// The id of the reactor's gen-mode widget. Upstream sends it as its own
/// packet (`SwitchGenModePacket`); this port's one `menu_button` id space
/// carries it too, after the redstone widget.
pub const BUTTON_GEN_MODE: i32 = 8;
/// The id of the first ender cell channel button. `EnderCellScreen.init` adds
/// one `IconButton` per channel, and this port's one `menu_button` id space
/// carries them after the gen-mode widget (upstream sends `SetChannelPacket`).
pub const BUTTON_CHANNEL_FIRST: i32 = 9;
/// The id of a left click in the reactor's tank area: `menu.interactWithTank(false)`
/// (`tryEmptyContainer`, then `tryFillContainer` for an empty container). Upstream
/// sends it as its own packet (`InteractWithTankPacket`); this port's one
/// `menu_button` id space carries it after the twelve channel buttons.
pub const BUTTON_TANK_SWIPE: i32 = BUTTON_CHANNEL_FIRST + 12;
/// The id of a right click in the tank area: `menu.interactWithTank(true)`,
/// the container filled from the tank only.
pub const BUTTON_TANK_DRAIN: i32 = BUTTON_TANK_SWIPE + 1;

/// What one button press changes on a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonPress {
    /// The redstone mode the machine saves now.
    Redstone(RedstoneMode),
    /// The six face types the machine saves now.
    Sides([TransferType; 6]),
}

/// The button under a press at `at`, in GUI pixels from the screen's top left,
/// or `None` over no button.
#[must_use]
pub fn screen_button(at: [f32; 2]) -> Option<i32> {
    /// The jar's widgets as `(x, y, width, height, id)`, relative to the screen's
    /// top left: the six side buttons in `Direction` ordinal order (DOWN..EAST),
    /// the all-sides button, then the redstone button.
    const BUTTONS: [(f32, f32, f32, f32, i32); 8] = [
        (184.0, 20.0, 5.0, 5.0, 0),
        (184.0, 8.0, 5.0, 5.0, 1),
        (184.0, 14.0, 5.0, 5.0, 2),
        (190.0, 20.0, 5.0, 5.0, 3),
        (178.0, 14.0, 5.0, 5.0, 4),
        (190.0, 14.0, 5.0, 5.0, 5),
        (190.0, 8.0, 5.0, 5.0, BUTTON_ALL_SIDES),
        (178.0, 34.0, 9.0, 8.0, BUTTON_REDSTONE),
    ];
    let [x, y] = at;
    BUTTONS
        .iter()
        .find(|(bx, by, w, h, _)| x >= *bx && x < bx + w && y >= *by && y < by + h)
        .map(|(.., id)| *id)
}

/// The reactor's gen-mode widget under a press at `at`, in GUI pixels from the
/// screen's top left, or `None` over nothing. `ReactorScreen.init` adds an
/// 8 x 8 `IconButton` at `(leftPos - 11, topPos + 10)` - outside the panel - so
/// only the reactor's screen owns it; the caller decides the family.
#[must_use]
pub fn gen_mode_button(at: [f32; 2]) -> Option<i32> {
    let [x, y] = at;
    let inside = (-11.0..-3.0).contains(&x) && (10.0..18.0).contains(&y);
    inside.then_some(BUTTON_GEN_MODE)
}

/// The channel button under a press at `at`, in GUI pixels from the screen's
/// top left, or `None` over no button. `EnderCellScreen.init` adds a 12 x 12
/// `IconButton` at `(leftPos + 5 + i * 14, topPos + 55)` for each of the tile's
/// `getMaxChannels()` channels (`Textures.ENDER_CELL_BTN_0/1` are 12 x 12), so
/// the caller passes the tier's channel count.
#[must_use]
pub fn channel_button(at: [f32; 2], channels: i32) -> Option<i32> {
    let [x, y] = at;
    if !(55.0..67.0).contains(&y) {
        return None;
    }
    let mut left = 5.0;
    for index in 0..channels.max(0) {
        if (left..left + 12.0).contains(&x) {
            return Some(BUTTON_CHANNEL_FIRST + index);
        }
        left += 14.0;
    }
    None
}

/// The channel a channel-button id selects, clamped to the tier's own count -
/// the values upstream's GUI offers - or `None` for an id no channel button
/// owns. Upstream's `SetChannelPacket` sets a `RangedInt(12)` that the screen
/// gates with `getMaxChannels()`; this port clamps exactly like `/powah
/// channel`.
#[must_use]
pub fn channel_press(id: i32, channels: i32) -> Option<i32> {
    let index = id - BUTTON_CHANNEL_FIRST;
    if !(0..MAX_CHANNELS).contains(&index) {
        return None;
    }
    Some(channel_clamped(index, channels))
}

/// Upstream's `SideConfig.nextTypeAll`: when every face the machine can present
/// agrees, advance each with `Transfer.next(default)`; otherwise put every present
/// face back to `ALL`. A face `isEnergyPresent` denies keeps its saved type
/// (`setType` refuses it).
#[must_use]
pub fn next_all_sides(
    sides: [TransferType; 6],
    default: TransferType,
    faces: [bool; 6],
) -> [TransferType; 6] {
    let mut seen: Option<TransferType> = None;
    let mut agree = true;
    for face in 0..6 {
        if !faces[face] {
            continue;
        }
        match seen {
            None => seen = Some(sides[face]),
            Some(kind) if kind == sides[face] => {}
            Some(_) => {
                agree = false;
                break;
            }
        }
    }
    std::array::from_fn(|face| {
        if !faces[face] {
            sides[face]
        } else if agree {
            sides[face].next(default)
        } else {
            TransferType::All
        }
    })
}

/// What button `id` changes, given the machine's saved redstone mode and face
/// types, its own transfer type and which faces it can present
/// (`isEnergyPresent`): the jar's `NextRedstoneModePacket` / `NextEnergyConfigPacket`
/// effects without the network. `None` for an id no widget owns, and for a side
/// widget whose face the machine does not present (`SideConfig.setType` refuses it).
#[must_use]
pub fn button_press(
    id: i32,
    mode: RedstoneMode,
    sides: [TransferType; 6],
    default: TransferType,
    faces: [bool; 6],
) -> Option<ButtonPress> {
    if id == BUTTON_REDSTONE {
        return Some(ButtonPress::Redstone(mode.next()));
    }
    if id == BUTTON_ALL_SIDES {
        return Some(ButtonPress::Sides(next_all_sides(sides, default, faces)));
    }
    let face = usize::try_from(id).ok().filter(|face| *face < 6)?;
    if !faces[face] {
        return None;
    }
    let mut sides = sides;
    sides[face] = sides[face].next(default);
    Some(ButtonPress::Sides(sides))
}

/// The mode a held wrench is in. Upstream stores this on the stack as the `WRENCH_MODE`
/// component and cycles it with shift-right-click (`WrenchItem.use` → `nextWrenchMode`).
/// That input path is not stamped at this pin, so the port sets the same three modes with
/// the operator-only `/powah wrench mode <mode>` command (the GUI-button replacement). The
/// order is upstream's `WrenchMode.java`: `CONFIG, LINK, ROTATE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrenchMode {
    /// Cycle the clicked face's side-config type (upstream's default, and slice 19).
    #[default]
    Config,
    /// Link an energizing rod to an orb: the two-click rod↔orb link (slice 21).
    Link,
    /// Rotate the block's `facing` state to its next direction (slice 20).
    Rotate,
}

impl WrenchMode {
    /// The three modes in `WrenchMode.values()` order.
    pub const ALL: [Self; 3] = [Self::Config, Self::Link, Self::Rotate];

    /// The lowercase name upstream's lang keys use (`info.powah.wrench.mode.<name>`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Config => "config",
            Self::Link => "link",
            Self::Rotate => "rotate",
        }
    }

    /// The word the `/powah wrench mode` usage uses for this mode.
    #[must_use]
    pub fn command_word(self) -> &'static str {
        self.name()
    }

    /// The mode a command word names, `None` for anything else.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == name)
    }

    /// The next mode, as upstream's shift-click `nextWrenchMode` cycles it.
    #[must_use]
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

/// Upstream's `Direction.values()` order, read from `WrenchItem.DIRECTIONS` and the pin's
/// `mod_api::Direction` (both `DOWN, UP, NORTH, SOUTH, WEST, EAST`). A `facing` value is
/// named by the entry at its ordinal; the glue maps the two together.
pub const DIRECTION_COUNT: usize = 6;
pub const DIRECTION_NAMES: [&str; DIRECTION_COUNT] =
    ["down", "up", "north", "south", "west", "east"];

/// `WrenchItem.nextDirection`: the next `Direction.values()` entry, wrapping at the end.
#[must_use]
pub fn next_direction(current: usize) -> usize {
    (current + 1) % DIRECTION_COUNT
}

/// `WrenchItem.rotateState`'s loop, free of game types: step forward one direction at a time
/// until the glue's `valid` says that `facing` value exists and the rotated block would
/// survive there, giving up with `None` (no change) after a full turn back to `current`.
/// Upstream checks `possibleValues.contains(rotated) && state.setValue(...).canSurvive(...)`;
/// the pin has no `canSurvive` *query*, only a replacement hook, but every machine the
/// artefact rotates survives in all six facings, so the glue's `state_with_property`
/// acceptance check is the operative half (recorded in `notes.md`).
#[must_use]
pub fn rotate_facing(current: usize, valid: impl Fn(usize) -> bool) -> Option<usize> {
    let mut rotated = next_direction(current);
    while !valid(rotated) {
        rotated = next_direction(rotated);
        if rotated == current {
            return None;
        }
    }
    Some(rotated)
}

/// One stored LINK click: the clicked block's position and the clicked face's
/// outward normal. The face is the glue's authorization record (the server
/// re-asks `mayUseItemAt` at the stored endpoint on that face before writing);
/// upstream stores only the position on the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredClick {
    /// The clicked block's position.
    pub pos: [i32; 3],
    /// The clicked face's outward unit normal.
    pub face: [i32; 3],
}

/// The two positions the wrench's LINK mode keeps on the held stack upstream
/// (`PowahComponents.LINK_ROD_POS` and `LINK_ORB_POS`). The pin's item-use hook cannot write a
/// stack component, so the glue keeps one pair per (acting player, dimension) scope in a
/// [`ScopedLinks`] instead of process-global harness state (slice 26); the two-click state
/// machine itself is the artefact's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WrenchLink {
    /// A rod awaiting an orb click (`LINK_ROD_POS`).
    pub rod: Option<StoredClick>,
    /// An orb awaiting a rod click (`LINK_ORB_POS`).
    pub orb: Option<StoredClick>,
}

/// What one LINK click decides after the other side's stored position is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkAction {
    /// Nothing was stored: remember the clicked position, awaiting the other kind.
    Start,
    /// A stored position was consumed and the range check passed: link `rod` to `orb`.
    Link([i32; 3], [i32; 3]),
    /// A stored position was consumed but the range check failed: nothing is linked.
    Refused,
    /// The server refused the acting player at the clicked or the stored endpoint:
    /// nothing is stored, written or consumed, so the scoped selection stays inert
    /// and an authorized retry can still complete it.
    Denied,
}

impl WrenchLink {
    /// An empty pair (no first click yet).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            rod: None,
            orb: None,
        }
    }

    /// Click a rod: consume a stored orb position, or store this rod's own position.
    /// `in_range` is the glue's answer for the stored position (kind and range checked);
    /// `authorized` is the glue's server-permission answer for both endpoints, asked
    /// immediately before any write.
    pub fn click_rod(
        &mut self,
        pos: [i32; 3],
        face: [i32; 3],
        in_range: bool,
        authorized: bool,
    ) -> LinkAction {
        if !authorized {
            return LinkAction::Denied;
        }
        match self.orb.take() {
            // Upstream removes LINK_ORB_POS after either the done or the fail message.
            Some(orb) if in_range => LinkAction::Link(pos, orb.pos),
            Some(_) => LinkAction::Refused,
            None => {
                self.rod = Some(StoredClick { pos, face });
                LinkAction::Start
            }
        }
    }

    /// Click an orb: consume a stored rod position, or store this orb's own position.
    /// `in_range` is the glue's answer for the stored position (kind and range checked);
    /// `authorized` is the glue's server-permission answer for both endpoints, asked
    /// immediately before any write.
    pub fn click_orb(
        &mut self,
        pos: [i32; 3],
        face: [i32; 3],
        in_range: bool,
        authorized: bool,
    ) -> LinkAction {
        if !authorized {
            return LinkAction::Denied;
        }
        match self.rod.take() {
            // Upstream removes LINK_ROD_POS after either the done or the fail message.
            Some(rod) if in_range => LinkAction::Link(rod.pos, pos),
            Some(_) => LinkAction::Refused,
            None => {
                self.orb = Some(StoredClick { pos, face });
                LinkAction::Start
            }
        }
    }
}

/// The LINK selections, one per (acting player, dimension) scope: a click by one
/// player in one dimension can neither see nor consume another scope's stored
/// position (slice 26, PR #1850's authorization blocker). The dimension key is
/// the glue's `LevelKey`, so this file stays free of game types.
#[derive(Clone, Debug, Default)]
pub struct ScopedLinks<K> {
    links: std::collections::HashMap<(u128, K), WrenchLink>,
}

impl<K: Eq + std::hash::Hash + Clone> ScopedLinks<K> {
    /// No selections yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            links: std::collections::HashMap::new(),
        }
    }

    /// The selection stored for one scope, without creating it.
    #[must_use]
    pub fn get(&self, player: u128, dimension: &K) -> WrenchLink {
        self.links
            .get(&(player, dimension.clone()))
            .copied()
            .unwrap_or_default()
    }

    /// The selection for one scope, creating an empty one on first use.
    pub fn link_for(&mut self, player: u128, dimension: &K) -> &mut WrenchLink {
        self.links.entry((player, dimension.clone())).or_default()
    }

    /// Forget every selection: a world opened or closed.
    pub fn clear(&mut self) {
        self.links.clear();
    }
}

/// `V3d.from(a).distance(b)`: a Euclidean distance truncated to `int`, compared with
/// `general.energizing_range` (default 4) in both of upstream's `onWrench` methods. This is
/// deliberately not the Chebyshev box the rod's placement search uses.
#[must_use]
pub fn link_in_range(from: [i32; 3], to: [i32; 3], range: i32) -> bool {
    let dx = (from[0] - to[0]) as f64;
    let dy = (from[1] - to[1]) as f64;
    let dz = (from[2] - to[2]) as f64;
    ((dx * dx + dy * dy + dz * dz).sqrt() as i32) <= range
}

// --- the energy cell screen's FE gauge and machine text ----------------------
//
// `EnergyCellScreen` draws its own gauge and two text lines over the panel the
// port's `Screen` already lays out; this is the drawing half's pure rules. The
// numbers are the jar's (tag v6.2.10, commit a5a8f25):
// `Textures.ENERGY_CELL_GAUGE` is the 139 x 37 region at (0, 141) of
// `assets/powah/textures/gui/container/energy_cell.png`, drawn at the panel's
// (31, 6) scaled by `Energy.subSized()`; the text sits at (38, 13) and (38, 27)
// in a 40 %-alpha black.

/// The energy cell screen's FE gauge width in GUI pixels
/// (`Textures.ENERGY_CELL_GAUGE`, `client/screen/Textures.java:23`).
pub const CELL_GAUGE_WIDTH: i32 = 139;
/// The gauge's height in GUI pixels (the same 139 x 37 region).
pub const CELL_GAUGE_HEIGHT: i32 = 37;
/// The gauge region's top edge in the screen texture (`Textures.ENERGY_CELL_GAUGE`'s v).
pub const CELL_GAUGE_V: f32 = 141.0;
/// The gauge's left edge on the panel (`EnergyCellScreen.drawBackground`).
pub const CELL_GAUGE_X: f32 = 31.0;
/// The gauge's top edge on the panel.
pub const CELL_GAUGE_Y: f32 = 6.0;
/// The two text lines' left column (`EnergyCellScreen.drawForeground`).
pub const CELL_TEXT_X: f32 = 38.0;
/// The stored line's top.
pub const CELL_STORED_Y: f32 = 13.0;
/// The transfer line's top.
pub const CELL_TRANSFER_Y: f32 = 27.0;
/// `(int) (255.0D * 1.0D * 0.4D) << 24`: the jar's 40 %-alpha black text.
pub const CELL_TEXT_ARGB: u32 = 0x6600_0000;
/// The menu data slots the cell screen reads: stored, capacity and max extract,
/// each as a low/high pair (a menu data slot crosses the wire as a short).
pub const CELL_DATA_SLOTS: usize = 6;
/// `info.powah.unlimited`: what the creative cell prints instead of a number.
pub const UNLIMITED_TEXT: &str = "Unlimited Powah!!!";

/// The gauge's filled width in GUI pixels for a buffer of `stored` of `capacity` FE:
/// `Energy.subSized()` (stored / capacity) scaled by the gauge's width and truncated,
/// exactly as `Texture.drawScalableW` crops the gauge texture. Clamped to
/// `0..=CELL_GAUGE_WIDTH`; a non-positive capacity or buffer is an empty gauge.
#[must_use]
pub fn gauge_columns(stored: i64, capacity: i64) -> i32 {
    if capacity <= 0 || stored <= 0 {
        return 0;
    }
    if stored >= capacity {
        return CELL_GAUGE_WIDTH;
    }
    let fraction = stored as f32 / capacity as f32;
    ((fraction * CELL_GAUGE_WIDTH as f32) as i32).clamp(0, CELL_GAUGE_WIDTH)
}

/// `Util.numFormat`: a whole number under 1,000 as-is, otherwise the largest
/// suffix (k, M, B, T, P, E) with one decimal when the scaled value is under 100
/// and has a fractional part (`1.5k`, but `1k` for 1,050 because 10.5 truncates).
#[must_use]
pub fn num_format(value: i64) -> String {
    /// `Util.SUFFIXES`: the divisor and its suffix, ascending.
    const SUFFIXES: [(i64, &str); 6] = [
        (1_000, "k"),
        (1_000_000, "M"),
        (1_000_000_000, "B"),
        (1_000_000_000_000, "T"),
        (1_000_000_000_000_000, "P"),
        (1_000_000_000_000_000_000, "E"),
    ];
    if value == i64::MIN {
        // The artefact's own guard: negating MIN overflows.
        return num_format(i64::MIN + 1);
    }
    if value < 0 {
        return format!("-{}", num_format(-value));
    }
    if value < 1_000 {
        return value.to_string();
    }
    let (divide_by, suffix) = SUFFIXES
        .iter()
        .rev()
        .find(|(divisor, _)| *divisor <= value)
        .copied()
        .expect("a value of 1,000 or more has a suffix");
    let truncated = value / (divide_by / 10);
    // Java's `(truncated / 10d) != (truncated / 10)`: a non-zero last digit.
    let has_decimal = truncated < 100 && truncated % 10 != 0;
    if has_decimal {
        format!("{}{suffix}", truncated as f64 / 10.0)
    } else {
        format!("{}{suffix}", truncated / 10)
    }
}

/// `Util.addCommas` (`NumberFormat.getInstance(Locale.ROOT)`): the decimal
/// digits grouped by three with commas, a leading `-` kept.
#[must_use]
pub fn add_commas(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if value < 0 {
        out.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The cell screen's first text line: `addCommas(stored) + "/" + numFormat(capacity)
/// + " FE"`, or [`UNLIMITED_TEXT`] for the creative cell (`EnergyCellScreen.drawForeground`).
#[must_use]
pub fn cell_stored_line(stored: i64, capacity: i64, creative: bool) -> String {
    if creative {
        return UNLIMITED_TEXT.to_owned();
    }
    format!("{}/{} FE", add_commas(stored), num_format(capacity))
}

/// The cell screen's second text line: `numFormat(maxExtract) + " FE/t"`
/// (`EnergyCellScreen.drawForeground`).
#[must_use]
pub fn cell_transfer_line(max_extract: i64) -> String {
    format!("{} FE/t", num_format(max_extract))
}

/// The low and high short-carrying halves of a value, as the wire would carry them:
/// the low half is a signed 16-bit read, the high half the next 16 bits.
fn wide_slots(value: i64) -> [i32; 2] {
    [
        (value as u16) as i16 as i32,
        ((value >> 16) as u16) as i16 as i32,
    ]
}

/// One wide value back from its two slots: the 32-bit pattern, **sign-extended**
/// so a negative value (the solid coolant's temperature) reads back as itself.
fn wide_value(low: i32, high: i32) -> i64 {
    i64::from((((high as u32) & 0xFFFF) << 16 | ((low as u32) & 0xFFFF)) as i32)
}

/// The cell screen's data slots: stored, capacity and max extract as low/high pairs.
#[must_use]
pub fn cell_data(stored: i64, capacity: i64, max_extract: i64) -> [i32; CELL_DATA_SLOTS] {
    let [stored_low, stored_high] = wide_slots(stored);
    let [capacity_low, capacity_high] = wide_slots(capacity);
    let [extract_low, extract_high] = wide_slots(max_extract);
    [
        stored_low,
        stored_high,
        capacity_low,
        capacity_high,
        extract_low,
        extract_high,
    ]
}

/// The three values back from [`cell_data`]'s slots; a missing slot reads 0.
#[must_use]
pub fn cell_data_values(data: &[i32]) -> (i64, i64, i64) {
    let slot = |index: usize| data.get(index).copied().unwrap_or(0);
    let stored = wide_value(slot(0), slot(1));
    let capacity = wide_value(slot(2), slot(3));
    let max_extract = wide_value(slot(4), slot(5));
    (stored, capacity, max_extract)
}

// The furnator screen's own drawing (`FurnatorScreen.drawBackground`), from the
// same jar sheet as the panel: `assets/powah/textures/gui/container/furnator.png`.

/// The FE gauge's left edge on the panel (`Textures.FURNATOR_GAUGE` at
/// `leftPos + 5`).
pub const FURNATOR_GAUGE_X: f32 = 5.0;
/// The FE gauge's top edge on the panel.
pub const FURNATOR_GAUGE_Y: f32 = 5.0;
/// The FE gauge's size: 14 x 39, filled from the bottom.
pub const FURNATOR_GAUGE_WIDTH: i32 = 14;
pub const FURNATOR_GAUGE_HEIGHT: i32 = 39;
/// The FE gauge's region in the sheet (`u=176, v=0`).
pub const FURNATOR_GAUGE_U: f32 = 176.0;
pub const FURNATOR_GAUGE_V: f32 = 0.0;
/// The carbon gauge's left edge on the panel (`Textures.FURNATOR_CARBON_GAUGE` at
/// `leftPos + 110`).
pub const FURNATOR_CARBON_X: f32 = 110.0;
/// The carbon gauge's top edge on the panel.
pub const FURNATOR_CARBON_Y: f32 = 18.0;
/// The carbon gauge's size: 4 x 16, filled from the bottom.
pub const FURNATOR_CARBON_WIDTH: i32 = 4;
pub const FURNATOR_CARBON_HEIGHT: i32 = 16;
/// The carbon gauge's region in the sheet (`u=190, v=0`).
pub const FURNATOR_CARBON_U: f32 = 190.0;
pub const FURNATOR_CARBON_V: f32 = 0.0;
/// The burning buffer's top-left on the panel and its size
/// (`Textures.FURNATOR_BUFFER` at `leftPos + 94, topPos + 43`).
pub const FURNATOR_BUFFER_X: f32 = 94.0;
pub const FURNATOR_BUFFER_Y: f32 = 43.0;
pub const FURNATOR_BUFFER_WIDTH: i32 = 11;
pub const FURNATOR_BUFFER_HEIGHT: i32 = 18;
/// The burning buffer's region in the sheet (`u=176, v=39`).
pub const FURNATOR_BUFFER_U: f32 = 176.0;
pub const FURNATOR_BUFFER_V: f32 = 39.0;
/// The menu data slots the furnator screen reads: stored, capacity, max extract,
/// carbon and carbon max, each as a low/high pair.
pub const FURNATOR_DATA_SLOTS: usize = 10;

/// A gauge's filled extent along one axis for a buffer of `stored` of
/// `capacity`: `(int) ((stored / capacity) * extent)`, exactly as
/// `Texture.drawScalableH`/`W` crop the jar's gauge (`Energy.subSized()` x the
/// texture's height or width, truncated). Clamped to `0..=extent`; a
/// non-positive capacity or buffer is an empty gauge.
#[must_use]
pub fn gauge_rows(stored: i64, capacity: i64, extent: i32) -> i32 {
    if capacity <= 0 || stored <= 0 || extent <= 0 {
        return 0;
    }
    if stored >= capacity {
        return extent;
    }
    let fraction = stored as f32 / capacity as f32;
    ((fraction * extent as f32) as i32).clamp(0, extent)
}

/// The furnator screen's data slots: stored, capacity, max extract, carbon and
/// carbon max as low/high pairs.
#[must_use]
pub fn furnator_data(
    stored: i64,
    capacity: i64,
    max_extract: i64,
    carbon: i64,
    carbon_max: i64,
) -> [i32; FURNATOR_DATA_SLOTS] {
    let [stored_low, stored_high] = wide_slots(stored);
    let [capacity_low, capacity_high] = wide_slots(capacity);
    let [extract_low, extract_high] = wide_slots(max_extract);
    let [carbon_low, carbon_high] = wide_slots(carbon);
    let [max_low, max_high] = wide_slots(carbon_max);
    [
        stored_low,
        stored_high,
        capacity_low,
        capacity_high,
        extract_low,
        extract_high,
        carbon_low,
        carbon_high,
        max_low,
        max_high,
    ]
}

/// The five values back from [`furnator_data`]'s slots; a missing slot reads 0.
#[must_use]
pub fn furnator_data_values(data: &[i32]) -> (i64, i64, i64, i64, i64) {
    let slot = |index: usize| data.get(index).copied().unwrap_or(0);
    (
        wide_value(slot(0), slot(1)),
        wide_value(slot(2), slot(3)),
        wide_value(slot(4), slot(5)),
        wide_value(slot(6), slot(7)),
        wide_value(slot(8), slot(9)),
    )
}

/// The tooltip lines at `at` on the furnator screen: over the FE gauge the
/// jar's stored / generates / max extract lines, over the carbon gauge its
/// `Carbon` line, and none over anything else (`FurnatorScreen.renderTooltip`,
/// each texture's `isMouseOver` rectangle).
#[must_use]
pub fn furnator_tooltip(
    at: [f32; 2],
    stored: i64,
    capacity: i64,
    generation: i64,
    max_extract: i64,
) -> Vec<String> {
    let [x, y] = at;
    let over = |left: f32, top: f32, width: i32, height: i32| {
        x >= left && y >= top && x < left + width as f32 && y < top + height as f32
    };
    if over(
        FURNATOR_GAUGE_X,
        FURNATOR_GAUGE_Y,
        FURNATOR_GAUGE_WIDTH,
        FURNATOR_GAUGE_HEIGHT,
    ) {
        return vec![
            format!("Stored: {}/{} FE", add_commas(stored), num_format(capacity)),
            format!("Generates: {} FE/t", num_format(generation)),
            format!("Max Extract: {} FE/t", num_format(max_extract)),
        ];
    }
    if over(
        FURNATOR_CARBON_X,
        FURNATOR_CARBON_Y,
        FURNATOR_CARBON_WIDTH,
        FURNATOR_CARBON_HEIGHT,
    ) {
        return vec!["Carbon".to_owned()];
    }
    Vec::new()
}

// The discharger screen's own drawing (`DischargerScreen.drawBackground`), from
// the same jar sheet as its panel: `assets/powah/textures/gui/container/discharger.png`.

/// The FE gauge's left edge on the panel (`Textures.DISCHARGER_GAUGE` at
/// `leftPos + 6`).
pub const DISCHARGER_GAUGE_X: f32 = 6.0;
/// The FE gauge's top edge on the panel.
pub const DISCHARGER_GAUGE_Y: f32 = 6.0;
/// The FE gauge's width in GUI pixels (`Textures.DISCHARGER_GAUGE`, 164 x 37,
/// filled from the left by `drawScalableW`).
pub const DISCHARGER_GAUGE_WIDTH: i32 = 164;
/// The gauge's height in GUI pixels (the same 164 x 37 region).
pub const DISCHARGER_GAUGE_HEIGHT: i32 = 37;
/// The gauge region's top edge in the screen texture (`Textures.DISCHARGER_GAUGE`'s v).
pub const DISCHARGER_GAUGE_V: f32 = 166.0;
/// The two text lines' left column (`DischargerScreen.drawForeground`).
pub const DISCHARGER_TEXT_X: f32 = 12.0;
/// The stored line's top.
pub const DISCHARGER_STORED_Y: f32 = 13.0;
/// The transfer line's top.
pub const DISCHARGER_TRANSFER_Y: f32 = 27.0;
/// The menu data slots the discharger screen reads: stored, capacity and max
/// extract, each as a low/high pair (a menu data slot crosses the wire as a short).
pub const DISCHARGER_DATA_SLOTS: usize = 6;

/// The gauge's filled width in GUI pixels for a buffer of `stored` of `capacity`
/// FE: `Energy.subSized()` (stored / capacity) scaled by the discharger gauge's
/// 164 columns and truncated, exactly as `Texture.drawScalableW` crops it.
#[must_use]
pub fn discharger_gauge_columns(stored: i64, capacity: i64) -> i32 {
    gauge_rows(stored, capacity, DISCHARGER_GAUGE_WIDTH)
}

/// The two text lines every `AbstractEnergyScreen` draws (`drawForeground`):
/// `addCommas(stored)/numFormat(capacity) FE` and `numFormat(maxExtract) FE/t`.
fn energy_lines(stored: i64, capacity: i64, max_extract: i64) -> (String, String) {
    (
        format!("{}/{} FE", add_commas(stored), num_format(capacity)),
        format!("{} FE/t", num_format(max_extract)),
    )
}

/// The discharger screen's two text lines (`DischargerScreen.drawForeground`):
/// `addCommas(stored)/numFormat(capacity) FE` and `numFormat(maxExtract) FE/t`.
#[must_use]
pub fn discharger_lines(stored: i64, capacity: i64, max_extract: i64) -> (String, String) {
    energy_lines(stored, capacity, max_extract)
}

// The hopper screen's own drawing (`EnergyHopperScreen.drawBackground`), from
// `Textures.WIDE_ENERGY`: `assets/powah/textures/gui/container/wide_energy.png`,
// the 176 x 141 panel whose 164 x 37 gauge sits at v=141.

/// The FE gauge's left edge on the panel (`Textures.WIDE_ENERGY_GAUGE` at
/// `leftPos + 6`).
pub const HOPPER_GAUGE_X: f32 = 6.0;
/// The FE gauge's top edge on the panel.
pub const HOPPER_GAUGE_Y: f32 = 6.0;
/// The FE gauge's width in GUI pixels (`Textures.WIDE_ENERGY_GAUGE`, 164 x 37,
/// filled from the left by `drawScalableW`).
pub const HOPPER_GAUGE_WIDTH: i32 = 164;
/// The gauge's height in GUI pixels (the same 164 x 37 region).
pub const HOPPER_GAUGE_HEIGHT: i32 = 37;
/// The gauge region's top edge in the screen texture (`Textures.WIDE_ENERGY_GAUGE`'s v).
pub const HOPPER_GAUGE_V: f32 = 141.0;
/// The two text lines' left column (`EnergyHopperScreen.drawForeground`).
pub const HOPPER_TEXT_X: f32 = 12.0;
/// The stored line's top.
pub const HOPPER_STORED_Y: f32 = 13.0;
/// The transfer line's top.
pub const HOPPER_TRANSFER_Y: f32 = 27.0;
/// The menu data slots the hopper screen reads: stored, capacity and max
/// extract, each as a low/high pair (a menu data slot crosses the wire as a short).
pub const HOPPER_DATA_SLOTS: usize = 6;

/// The gauge's filled width in GUI pixels for a buffer of `stored` of `capacity`
/// FE: `Energy.subSized()` (stored / capacity) scaled by the hopper gauge's
/// 164 columns and truncated, exactly as `Texture.drawScalableW` crops it.
#[must_use]
pub fn hopper_gauge_columns(stored: i64, capacity: i64) -> i32 {
    gauge_rows(stored, capacity, HOPPER_GAUGE_WIDTH)
}

/// The hopper screen's two text lines (`EnergyHopperScreen.drawForeground`):
/// `addCommas(stored)/numFormat(capacity) FE` and `numFormat(maxExtract) FE/t`.
#[must_use]
pub fn hopper_lines(stored: i64, capacity: i64, max_extract: i64) -> (String, String) {
    energy_lines(stored, capacity, max_extract)
}

// The solar panel screen's own drawing (`SolarScreen.drawBackground`), from
// `Textures.WIDE_ENERGY` - the same `wide_energy.png` sheet and geometry the
// hopper screen draws: the 176 x 141 panel whose 164 x 37 gauge sits at v=141.

/// The FE gauge's left edge on the panel (`Textures.WIDE_ENERGY_GAUGE` at
/// `leftPos + 6`).
pub const SOLAR_GAUGE_X: f32 = 6.0;
/// The FE gauge's top edge on the panel.
pub const SOLAR_GAUGE_Y: f32 = 6.0;
/// The FE gauge's width in GUI pixels (`Textures.WIDE_ENERGY_GAUGE`, 164 x 37,
/// filled from the left by `drawScalableW`).
pub const SOLAR_GAUGE_WIDTH: i32 = 164;
/// The gauge's height in GUI pixels (the same 164 x 37 region).
pub const SOLAR_GAUGE_HEIGHT: i32 = 37;
/// The gauge region's top edge in the screen texture (`Textures.WIDE_ENERGY_GAUGE`'s v).
pub const SOLAR_GAUGE_V: f32 = 141.0;
/// The two text lines' left column (`SolarScreen.drawForeground`).
pub const SOLAR_TEXT_X: f32 = 12.0;
/// The stored line's top.
pub const SOLAR_STORED_Y: f32 = 13.0;
/// The transfer line's top.
pub const SOLAR_TRANSFER_Y: f32 = 27.0;
/// The menu data slots the solar screen reads: stored, capacity and max
/// extract, each as a low/high pair (a menu data slot crosses the wire as a short).
pub const SOLAR_DATA_SLOTS: usize = 6;

/// The gauge's filled width in GUI pixels for a buffer of `stored` of `capacity`
/// FE: `Energy.subSized()` (stored / capacity) scaled by the solar gauge's
/// 164 columns and truncated, exactly as `Texture.drawScalableW` crops it.
#[must_use]
pub fn solar_gauge_columns(stored: i64, capacity: i64) -> i32 {
    gauge_rows(stored, capacity, SOLAR_GAUGE_WIDTH)
}

/// The solar screen's two text lines (`SolarScreen.drawForeground`):
/// `addCommas(stored)/numFormat(capacity) FE` and `numFormat(maxExtract) FE/t`.
#[must_use]
pub fn solar_lines(stored: i64, capacity: i64, max_extract: i64) -> (String, String) {
    energy_lines(stored, capacity, max_extract)
}

// The thermo generator screen's own drawing (`ThermoScreen.drawBackground`),
// from the same jar sheet as its panel:
// `assets/powah/textures/gui/container/thermo.png`.

/// The FE gauge's left edge on the panel (`Textures.THERMO_GAUGE` at
/// `leftPos + 5`).
pub const THERMO_GAUGE_X: f32 = 5.0;
/// The FE gauge's top edge on the panel.
pub const THERMO_GAUGE_Y: f32 = 5.0;
/// The FE gauge's width in GUI pixels (`Textures.THERMO_GAUGE`, 14 x 39,
/// filled from the bottom by `drawScalableH`).
pub const THERMO_GAUGE_WIDTH: i32 = 14;
/// The FE gauge's height in GUI pixels (the same 14 x 39 region).
pub const THERMO_GAUGE_HEIGHT: i32 = 39;
/// The FE gauge's region in the sheet (`u=176, v=0`).
pub const THERMO_GAUGE_U: f32 = 176.0;
/// The gauge region's top edge in the screen texture.
pub const THERMO_GAUGE_V: f32 = 0.0;
/// The coolant tank area's left edge on the panel (`addTankArea(te::getTank,
/// 157, 5, 14, 65, "info.lollipop.coolant", …)`).
pub const THERMO_TANK_X: f32 = 157.0;
/// The coolant tank area's top edge on the panel.
pub const THERMO_TANK_Y: f32 = 5.0;
/// The coolant tank area's width in GUI pixels.
pub const THERMO_TANK_WIDTH: i32 = 14;
/// The coolant tank area's height in GUI pixels.
pub const THERMO_TANK_HEIGHT: i32 = 65;
/// The percent line's left column (`ThermoScreen.drawBackground`).
pub const THERMO_PERCENT_X: f32 = 34.0;
/// The percent line's top.
pub const THERMO_PERCENT_Y: f32 = 10.0;
/// The percent line's colour: the jar's `5592405` (`0x555555`, dark gray).
pub const THERMO_PERCENT_ARGB: u32 = 0xFF55_5555;
/// The coolant fill's colour in the tank area: vanilla water's tint, opaque.
/// Upstream draws the fluid's still texture tinted with its own colour; the
/// pin's only coolant is water and the SDK exposes no fluid tint, so the port
/// fills the measured fraction in that one colour.
pub const THERMO_COOLANT_ARGB: u32 = 0xFF3F_76E4;
/// The menu data slots the thermo screen reads: stored, capacity, generating
/// and coolant, each as a low/high pair (a menu data slot crosses the wire as
/// a short).
pub const THERMO_DATA_SLOTS: usize = 8;

/// The thermo screen's data slots: stored, capacity, generating and coolant
/// as low/high pairs.
#[must_use]
pub fn thermo_data(
    stored: i64,
    capacity: i64,
    generating: i64,
    coolant: i64,
) -> [i32; THERMO_DATA_SLOTS] {
    let [stored_low, stored_high] = wide_slots(stored);
    let [capacity_low, capacity_high] = wide_slots(capacity);
    let [generating_low, generating_high] = wide_slots(generating);
    let [coolant_low, coolant_high] = wide_slots(coolant);
    [
        stored_low,
        stored_high,
        capacity_low,
        capacity_high,
        generating_low,
        generating_high,
        coolant_low,
        coolant_high,
    ]
}

/// The FE gauge's filled rows for a buffer of `stored` of `capacity` FE:
/// `Energy.subSized()` scaled by the gauge's 39 rows and truncated, exactly as
/// `Texture.drawScalableH` crops it.
#[must_use]
pub fn thermo_gauge_rows(stored: i64, capacity: i64) -> i32 {
    gauge_rows(stored, capacity, THERMO_GAUGE_HEIGHT)
}

/// The coolant area's filled rows for `coolant` of the tank's 4,000 mB:
/// `Draw.gaugeV`'s fraction scaled by the area's 65 rows and truncated.
#[must_use]
pub fn thermo_tank_rows(coolant: i64) -> i32 {
    gauge_rows(
        coolant,
        i64::from(THERMO_TANK_CAPACITY_MB),
        THERMO_TANK_HEIGHT,
    )
}

/// The four values back from [`thermo_data`]'s slots; a missing slot reads 0.
#[must_use]
pub fn thermo_data_values(data: &[i32]) -> (i64, i64, i64, i64) {
    let slot = |index: usize| data.get(index).copied().unwrap_or(0);
    (
        wide_value(slot(0), slot(1)),
        wide_value(slot(2), slot(3)),
        wide_value(slot(4), slot(5)),
        wide_value(slot(6), slot(7)),
    )
}

/// The percent of a thermo's generation: `(100 * generating) / generation`,
/// upstream's `ThermoScreen.drawBackground` (integer division, 0 with no
/// generation).
#[must_use]
pub fn thermo_percent(generating: i64, generation: i64) -> i64 {
    if generation <= 0 {
        return 0;
    }
    (100 * generating) / generation
}

/// The percent line: `percent + "% (" + generating + " FE/t)"`.
#[must_use]
pub fn thermo_percent_line(generating: i64, generation: i64) -> String {
    format!(
        "{}% ({} FE/t)",
        thermo_percent(generating, generation),
        generating
    )
}

// The magmator screen's own drawing (`MagmatorScreen.drawBackground`): its FE
// gauge is a region of the furnator sheet (`Textures.FURNATOR_GAUGE`), its
// burning buffer and its tank backdrop regions of
// `assets/powah/textures/gui/container/magmator.png`.

/// The FE gauge's left edge on the panel (`Textures.FURNATOR_GAUGE` at
/// `leftPos + 5`).
pub const MAGMATOR_GAUGE_X: f32 = 5.0;
/// The FE gauge's top edge on the panel.
pub const MAGMATOR_GAUGE_Y: f32 = 5.0;
/// The FE gauge's width in GUI pixels (`Textures.FURNATOR_GAUGE`, 14 x 39,
/// filled from the bottom by `drawScalableH`).
pub const MAGMATOR_GAUGE_WIDTH: i32 = 14;
/// The FE gauge's height in GUI pixels (the same 14 x 39 region).
pub const MAGMATOR_GAUGE_HEIGHT: i32 = 39;
/// The FE gauge's region in the furnator sheet (`u=176, v=0`).
pub const MAGMATOR_GAUGE_U: f32 = 176.0;
/// The gauge region's top edge in the furnator sheet.
pub const MAGMATOR_GAUGE_V: f32 = 0.0;
/// The lava tank area's left edge on the panel (`addTankArea(te::getTank, 157,
/// 5, 14, 65, …)`).
pub const MAGMATOR_TANK_X: f32 = 157.0;
/// The lava tank area's top edge on the panel.
pub const MAGMATOR_TANK_Y: f32 = 5.0;
/// The lava tank area's width in GUI pixels.
pub const MAGMATOR_TANK_WIDTH: i32 = 14;
/// The lava tank area's height in GUI pixels.
pub const MAGMATOR_TANK_HEIGHT: i32 = 65;
/// The burning buffer's left edge on the panel (`Textures.MAGMATOR_BUFFER` at
/// `leftPos + 83`).
pub const MAGMATOR_BUFFER_X: f32 = 83.0;
/// The burning buffer's top edge on the panel.
pub const MAGMATOR_BUFFER_Y: f32 = 29.0;
/// The burning buffer's width in GUI pixels.
pub const MAGMATOR_BUFFER_WIDTH: i32 = 11;
/// The burning buffer's height in GUI pixels (the same 11 x 18 region).
pub const MAGMATOR_BUFFER_HEIGHT: i32 = 18;
/// The burning buffer's region in the magmator sheet (`u=176, v=39`).
pub const MAGMATOR_BUFFER_U: f32 = 176.0;
/// The burning buffer's top edge in the magmator sheet.
pub const MAGMATOR_BUFFER_V: f32 = 39.0;
/// The lava fill's colour in the tank area: lava's still texture averaged
/// (212, 90, 18), opaque. Upstream tints the fluid's still texture with its own
/// colour; the SDK exposes no fluid tint, so the port fills the measured
/// fraction in that one colour.
pub const MAGMATOR_LAVA_ARGB: u32 = 0xFFD4_5A12;
/// The menu data slots the magmator screen reads: stored, capacity, tank and
/// lava buffer, each as a low/high pair (a menu data slot crosses the wire as a
/// short).
pub const MAGMATOR_DATA_SLOTS: usize = 8;

/// The magmator screen's data slots: stored, capacity, tank and lava buffer as
/// low/high pairs.
#[must_use]
pub fn magmator_data(
    stored: i64,
    capacity: i64,
    tank: i64,
    buffer: i64,
) -> [i32; MAGMATOR_DATA_SLOTS] {
    let [stored_low, stored_high] = wide_slots(stored);
    let [capacity_low, capacity_high] = wide_slots(capacity);
    let [tank_low, tank_high] = wide_slots(tank);
    let [buffer_low, buffer_high] = wide_slots(buffer);
    [
        stored_low,
        stored_high,
        capacity_low,
        capacity_high,
        tank_low,
        tank_high,
        buffer_low,
        buffer_high,
    ]
}

/// The FE gauge's filled rows for a buffer of `stored` of `capacity` FE:
/// `Energy.subSized()` scaled by the gauge's 39 rows and truncated, exactly as
/// `Texture.drawScalableH` crops it.
#[must_use]
pub fn magmator_gauge_rows(stored: i64, capacity: i64) -> i32 {
    gauge_rows(stored, capacity, MAGMATOR_GAUGE_HEIGHT)
}

/// The lava tank area's filled rows for `tank` of the tank's 4,000 mB:
/// `Draw.gaugeV`'s fraction scaled by the area's 65 rows and truncated.
#[must_use]
pub fn magmator_tank_rows(tank: i64) -> i32 {
    gauge_rows(
        tank,
        i64::from(MAGMATOR_TANK_CAPACITY_MB),
        MAGMATOR_TANK_HEIGHT,
    )
}

/// The four values back from [`magmator_data`]'s slots; a missing slot reads 0.
#[must_use]
pub fn magmator_data_values(data: &[i32]) -> (i64, i64, i64, i64) {
    let slot = |index: usize| data.get(index).copied().unwrap_or(0);
    (
        wide_value(slot(0), slot(1)),
        wide_value(slot(2), slot(3)),
        wide_value(slot(4), slot(5)),
        wide_value(slot(6), slot(7)),
    )
}

// The player transmitter screen's own drawing (`PlayerTransmitterScreen.drawBackground`):
// its FE gauge and its card-present icon are regions of
// `assets/powah/textures/gui/container/player_transmitter.png`, the 176 x 141 panel.

/// The FE gauge's left edge on the panel (`Textures.PLAYER_TRANSMITTER_GAUGE` at
/// `leftPos + 31`).
pub const TRANSMITTER_GAUGE_X: f32 = 31.0;
/// The FE gauge's top edge on the panel.
pub const TRANSMITTER_GAUGE_Y: f32 = 6.0;
/// The FE gauge's width in GUI pixels (`Textures.PLAYER_TRANSMITTER_GAUGE`, 139 x 37,
/// filled from the left by `drawScalableW`).
pub const TRANSMITTER_GAUGE_WIDTH: i32 = 139;
/// The FE gauge's height in GUI pixels (the same 139 x 37 region).
pub const TRANSMITTER_GAUGE_HEIGHT: i32 = 37;
/// The gauge region's top edge in the screen texture
/// (`Textures.PLAYER_TRANSMITTER_GAUGE`'s v).
pub const TRANSMITTER_GAUGE_V: f32 = 141.0;
/// The card-present icon's left edge on the panel (`Textures.PLAYER_TRANSMITTER_ON` at
/// `leftPos + 9`).
pub const TRANSMITTER_ON_X: f32 = 9.0;
/// The card-present icon's top edge on the panel.
pub const TRANSMITTER_ON_Y: f32 = 5.0;
/// The card-present icon's width in GUI pixels (6 x 6).
pub const TRANSMITTER_ON_WIDTH: i32 = 6;
/// The card-present icon's height in GUI pixels.
pub const TRANSMITTER_ON_HEIGHT: i32 = 6;
/// The card-present icon's left edge in the screen texture (`u=176`).
pub const TRANSMITTER_ON_U: f32 = 176.0;
/// The card-present icon's top edge in the screen texture (`v=0`).
pub const TRANSMITTER_ON_V: f32 = 0.0;
/// The two text lines' left column (`PlayerTransmitterScreen.drawForeground`).
pub const TRANSMITTER_TEXT_X: f32 = 38.0;
/// The stored line's top.
pub const TRANSMITTER_STORED_Y: f32 = 13.0;
/// The transfer line's top.
pub const TRANSMITTER_TRANSFER_Y: f32 = 27.0;
/// The menu data slots the transmitter screen reads: stored, capacity and max
/// extract as low/high pairs, then whether the card slot holds a card (the jar
/// draws its icon when slot 0 is non-empty).
pub const TRANSMITTER_DATA_SLOTS: usize = 7;

/// The FE gauge's filled width in GUI pixels for a buffer of `stored` of
/// `capacity` FE: `Energy.subSized()` scaled by the gauge's 139 columns and
/// truncated, exactly as `Texture.drawScalableW` crops it.
#[must_use]
pub fn transmitter_gauge_columns(stored: i64, capacity: i64) -> i32 {
    gauge_rows(stored, capacity, TRANSMITTER_GAUGE_WIDTH)
}

/// The transmitter screen's two text lines (`PlayerTransmitterScreen.drawForeground`):
/// `addCommas(stored)/numFormat(capacity) FE` and `numFormat(maxExtract) FE/t`.
#[must_use]
pub fn transmitter_lines(stored: i64, capacity: i64, max_extract: i64) -> (String, String) {
    energy_lines(stored, capacity, max_extract)
}

/// The transmitter screen's data slots: stored, capacity and max extract as
/// low/high pairs, then the card-present flag.
#[must_use]
pub fn transmitter_data(
    stored: i64,
    capacity: i64,
    max_extract: i64,
    card: bool,
) -> [i32; TRANSMITTER_DATA_SLOTS] {
    let [stored_low, stored_high] = wide_slots(stored);
    let [capacity_low, capacity_high] = wide_slots(capacity);
    let [extract_low, extract_high] = wide_slots(max_extract);
    [
        stored_low,
        stored_high,
        capacity_low,
        capacity_high,
        extract_low,
        extract_high,
        i32::from(card),
    ]
}

/// The four values back from [`transmitter_data`]'s slots; a missing slot reads
/// 0 (no card).
#[must_use]
pub fn transmitter_data_values(data: &[i32]) -> (i64, i64, i64, bool) {
    let slot = |index: usize| data.get(index).copied().unwrap_or(0);
    (
        wide_value(slot(0), slot(1)),
        wide_value(slot(2), slot(3)),
        wide_value(slot(4), slot(5)),
        slot(6) != 0,
    )
}

// The ender cell screen's own drawing (`EnderCellScreen.drawBackground`/`drawForeground`):
// its FE gauge is a region of the same `assets/powah/textures/gui/container/ender_cell.png`
// sheet as its panel.

/// The FE gauge's left edge on the panel (`Textures.ENDER_CELL_GAUGE` at `leftPos + 31`).
pub const ENDER_CELL_GAUGE_X: f32 = 31.0;
/// The FE gauge's top edge on the panel.
pub const ENDER_CELL_GAUGE_Y: f32 = 6.0;
/// The FE gauge's width in GUI pixels (`Textures.ENDER_CELL_GAUGE`, 139 x 37,
/// filled from the left by `drawScalableW`).
pub const ENDER_CELL_GAUGE_WIDTH: i32 = 139;
/// The FE gauge's height in GUI pixels (the same 139 x 37 region).
pub const ENDER_CELL_GAUGE_HEIGHT: i32 = 37;
/// The gauge region's top edge in the screen texture (`Textures.ENDER_CELL_GAUGE`'s v).
pub const ENDER_CELL_GAUGE_V: f32 = 164.0;
/// The two text lines' left column (`EnderCellScreen.drawForeground`).
pub const ENDER_CELL_TEXT_X: f32 = 38.0;
/// The stored line's top.
pub const ENDER_CELL_STORED_Y: f32 = 13.0;
/// The transfer line's top.
pub const ENDER_CELL_TRANSFER_Y: f32 = 27.0;
/// `((int) (255.0D * 0.45D) << 24) + 0x4affde`: the jar's 45 %-alpha cyan text.
pub const ENDER_CELL_TEXT_ARGB: u32 = 0x724a_ffde;
/// The menu data slots the ender cell screen reads: the channel's stored,
/// capacity and max extract, each as a low/high pair (a menu data slot crosses
/// the wire as a short).
pub const ENDER_CELL_DATA_SLOTS: usize = 6;

/// The FE gauge's filled width in GUI pixels for a channel of `stored` of
/// `capacity` FE: `Energy.subSized()` scaled by the gauge's 139 columns and
/// truncated, exactly as `Texture.drawScalableW` crops it.
#[must_use]
pub fn ender_cell_gauge_columns(stored: i64, capacity: i64) -> i32 {
    gauge_rows(stored, capacity, ENDER_CELL_GAUGE_WIDTH)
}

/// The ender cell screen's two text lines (`EnderCellScreen.drawForeground`):
/// `addCommas(stored)/numFormat(capacity) FE` and `numFormat(maxExtract) FE/t`.
#[must_use]
pub fn ender_cell_lines(stored: i64, capacity: i64, max_extract: i64) -> (String, String) {
    energy_lines(stored, capacity, max_extract)
}

/// The ender cell screen's data slots: the channel's stored, capacity and max
/// extract as low/high pairs.
#[must_use]
pub fn ender_cell_data(
    stored: i64,
    capacity: i64,
    max_extract: i64,
) -> [i32; ENDER_CELL_DATA_SLOTS] {
    cell_data(stored, capacity, max_extract)
}

/// The three values back from [`ender_cell_data`]'s slots; a missing slot reads 0.
#[must_use]
pub fn ender_cell_data_values(data: &[i32]) -> (i64, i64, i64) {
    cell_data_values(data)
}

// The reactor screen's own drawing (`ReactorScreen.drawBackground`): six
// `drawScalableH` gauges, each a region of
// `assets/powah/textures/gui/container/reactor.png`.

/// One gauge the reactor screen draws: its region in the sheet and where it
/// sits on the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactorGauge {
    /// The gauge's left edge on the panel.
    pub x: f32,
    /// The gauge's top edge on the panel.
    pub y: f32,
    /// The gauge's width in GUI pixels.
    pub width: i32,
    /// The gauge's height in GUI pixels.
    pub height: i32,
    /// The region's left edge in the sheet.
    pub u: f32,
    /// The region's top edge in the sheet.
    pub v: f32,
}

/// The FE gauge (`Textures.REACTOR_GAUGE`, 14 x 39 at u=176, v=0) at (5, 5).
pub const REACTOR_GAUGE_FE: ReactorGauge = ReactorGauge {
    x: 5.0,
    y: 5.0,
    width: 14,
    height: 39,
    u: 176.0,
    v: 0.0,
};

/// The fuel window (`Textures.REACTOR_GAUGE_URN`, 5 x 48 at u=190, v=16) at
/// (103, 13).
pub const REACTOR_GAUGE_FUEL: ReactorGauge = ReactorGauge {
    x: 103.0,
    y: 13.0,
    width: 5,
    height: 48,
    u: 190.0,
    v: 16.0,
};

/// The carbon gauge (`Textures.REACTOR_GAUGE_CARBON`, 5 x 16 at u=190, v=0) at
/// (51, 6).
pub const REACTOR_GAUGE_CARBON: ReactorGauge = ReactorGauge {
    x: 51.0,
    y: 6.0,
    width: 5,
    height: 16,
    u: 190.0,
    v: 0.0,
};

/// The redstone gauge (`Textures.REACTOR_GAUGE_REDSTONE`, 5 x 16 at u=195,
/// v=0) at (51, 52).
pub const REACTOR_GAUGE_REDSTONE: ReactorGauge = ReactorGauge {
    x: 51.0,
    y: 52.0,
    width: 5,
    height: 16,
    u: 195.0,
    v: 0.0,
};

/// The solid coolant gauge (`Textures.REACTOR_GAUGE_COOLANT`, 5 x 16 at u=200,
/// v=0) at (140, 52).
pub const REACTOR_GAUGE_COOLANT: ReactorGauge = ReactorGauge {
    x: 140.0,
    y: 52.0,
    width: 5,
    height: 16,
    u: 200.0,
    v: 0.0,
};

/// The temperature gauge (`Textures.REACTOR_GAUGE_TEMP`, 4 x 18 at u=205,
/// v=0) at (114, 28).
pub const REACTOR_GAUGE_TEMP: ReactorGauge = ReactorGauge {
    x: 114.0,
    y: 28.0,
    width: 4,
    height: 18,
    u: 205.0,
    v: 0.0,
};

impl ReactorGauge {
    /// This gauge's filled rows for `value` of `max`: `drawScalableH`'s
    /// `(int) (subSized * height)` crop.
    #[must_use]
    pub fn rows(self, value: i64, max: i64) -> i32 {
        gauge_rows(value, max, self.height)
    }

    /// Whether `at` (panel-relative GUI pixels) is inside this gauge's
    /// rectangle (`Texture.isMouseOver`: the right and bottom edges exclusive).
    #[must_use]
    pub fn contains(self, at: [f32; 2]) -> bool {
        let [x, y] = at;
        x >= self.x
            && y >= self.y
            && x < self.x + self.width as f32
            && y < self.y + self.height as f32
    }
}

/// The coolant tank area's left edge on the reactor panel
/// (`addTankArea(te::getTank, 157, 5, 14, 65, ...)`).
pub const REACTOR_TANK_X: f32 = 157.0;
/// The tank area's top edge on the panel.
pub const REACTOR_TANK_Y: f32 = 5.0;
/// The tank area's width in GUI pixels (14).
pub const REACTOR_TANK_WIDTH: i32 = 14;
/// The tank area's height in GUI pixels (65).
pub const REACTOR_TANK_HEIGHT: i32 = 65;
/// The coolant fill colour: water's still-texture tint, the thermo generator
/// tank's own colour (`Draw.gaugeV` over the fluid sprite).
pub const REACTOR_COOLANT_ARGB: u32 = 0xFF3F_76E4;

/// The tank area's filled rows for `amount` of `capacity` millibuckets,
/// `Draw.gaugeV`'s `(int) (((float) cur / cap) * h)` from the bottom.
#[must_use]
pub fn reactor_tank_rows(amount: i64, capacity: i64) -> i32 {
    gauge_rows(amount, capacity, REACTOR_TANK_HEIGHT)
}

/// The button a click at `at` (panel-relative GUI pixels) inside the tank area
/// `area = [x, y, width, height]` asks for, or `None` outside it.
/// `AbstractTileScreen.mouseClicked` takes the left and right buttons over a
/// tank area and calls `menu.interactWithTank(button == 1)`; this port carries it
/// as a `menu_button` id (the screen click's own return). `TankArea.contains` is
/// `Texture.isMouseOver`: the right and bottom edges are exclusive.
fn tank_button(at: [f32; 2], area: [f32; 4], right: bool) -> Option<i32> {
    let [x, y] = at;
    let [ax, ay, width, height] = area;
    let inside = x >= ax && y >= ay && x < ax + width && y < ay + height;
    if !inside {
        return None;
    }
    Some(if right {
        BUTTON_TANK_DRAIN
    } else {
        BUTTON_TANK_SWIPE
    })
}

/// The button a click at `at` (panel-relative GUI pixels) on the reactor's tank
/// area asks for, or `None` outside it.
#[must_use]
pub fn reactor_tank_button(at: [f32; 2], right: bool) -> Option<i32> {
    tank_button(
        at,
        [
            REACTOR_TANK_X,
            REACTOR_TANK_Y,
            REACTOR_TANK_WIDTH as f32,
            REACTOR_TANK_HEIGHT as f32,
        ],
        right,
    )
}

/// The button a click at `at` (panel-relative GUI pixels) on the magmator's tank
/// area asks for, or `None` outside it. `MagmatorScreen` adds its tank area at
/// the same `(157, 5)` 14 x 65 rectangle as the reactor's, and
/// `AbstractTileScreen.mouseClicked` takes the left and right buttons over every
/// tank area of the screen.
#[must_use]
pub fn magmator_tank_button(at: [f32; 2], right: bool) -> Option<i32> {
    tank_button(
        at,
        [
            MAGMATOR_TANK_X,
            MAGMATOR_TANK_Y,
            MAGMATOR_TANK_WIDTH as f32,
            MAGMATOR_TANK_HEIGHT as f32,
        ],
        right,
    )
}

/// The button a click at `at` (panel-relative GUI pixels) on the thermo
/// generator's tank area asks for, or `None` outside it. `ThermoScreen` adds its
/// tank area at the same `(157, 5)` 14 x 65 rectangle as the reactor's, and
/// `AbstractTileScreen.mouseClicked` takes the left and right buttons over every
/// tank area of the screen.
#[must_use]
pub fn thermo_tank_button(at: [f32; 2], right: bool) -> Option<i32> {
    tank_button(
        at,
        [
            THERMO_TANK_X,
            THERMO_TANK_Y,
            THERMO_TANK_WIDTH as f32,
            THERMO_TANK_HEIGHT as f32,
        ],
        right,
    )
}

/// One tank click's move between the reactor's tank and the fluid container on
/// the cursor: the fluid that moves, how many millibuckets, and which way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TankMove {
    /// The fluid's registry id.
    pub fluid: String,
    /// How many millibuckets the click asks to move.
    pub amount: i32,
    /// True when the fluid goes from the tank into the container, false when
    /// the container empties into the tank.
    pub out: bool,
}

/// What one click at the tank moves, after `AbstractTileContainer.interactWithTank`:
/// the tank and the container as they stand (fluid id and millibuckets), the
/// tank's `capacity`, and whether the click is the right button's drain.
///
/// A drain (`tryFillContainer`) only fills the container from the tank. A swipe
/// first empties the container into the tank (`tryEmptyContainer`) and, when the
/// container holds no fluid, fills it from the tank instead. The container is
/// never mixed with another fluid and the tank never takes one over its
/// capacity; `None` when nothing can move.
#[must_use]
pub fn reactor_tank_move(
    tank: (Option<&str>, i32),
    capacity: i32,
    container: (Option<&str>, i32),
    drain: bool,
) -> Option<TankMove> {
    let (tank_fluid, tank_amount) = tank;
    let tank_amount = tank_amount.clamp(0, capacity.max(0));
    let (container_fluid, container_amount) = container;
    let out = |fluid: &str, amount: i32| {
        (amount > 0).then(|| TankMove {
            fluid: fluid.to_owned(),
            amount,
            out: true,
        })
    };
    if drain {
        // `tryFillContainer`: the container takes from the tank, never gives.
        let fluid = tank_fluid?;
        if container_fluid.is_some_and(|held| held != fluid) {
            return None;
        }
        return out(fluid, tank_amount);
    }
    // `tryEmptyContainer` first: the container gives its fluid to the tank.
    if let Some(held) = container_fluid {
        if tank_fluid.is_some_and(|in_tank| in_tank != held) {
            return None;
        }
        let amount = container_amount.min(capacity.max(0) - tank_amount);
        return (amount > 0).then(|| TankMove {
            fluid: held.to_owned(),
            amount,
            out: false,
        });
    }
    // ...then, for a container holding none, `tryFillContainer` as upstream does.
    out(tank_fluid?, tank_amount)
}

/// One fixed sprite of the reactor screen: a region of the sheet and the panel
/// position it is drawn at - the gauges' [`ReactorGauge`] without a fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactorSprite {
    /// The sprite's left edge on the panel.
    pub x: f32,
    /// The sprite's top edge on the panel.
    pub y: f32,
    /// The sprite's width in GUI pixels.
    pub width: i32,
    /// The sprite's height in GUI pixels.
    pub height: i32,
    /// The region's left edge in the sheet.
    pub u: f32,
    /// The region's top edge in the sheet.
    pub v: f32,
}

/// The gen-mode widget's background (`Textures.REACTOR_GEN_MODE_BG`, 15 x 16 at
/// u=209, v=0), drawn at the button's `(-4, -4)`: the panel's `(-15, 6)`.
pub const REACTOR_GEN_MODE_BG: ReactorSprite = ReactorSprite {
    x: -15.0,
    y: 6.0,
    width: 15,
    height: 16,
    u: 209.0,
    v: 0.0,
};

/// The widget's "off" icon (`Textures.REACTOR_GEN_MODE_OFF`, 8 x 8 at u=224,
/// v=0) over the button at `(-11, 10)`.
pub const REACTOR_GEN_MODE_OFF: ReactorSprite = ReactorSprite {
    x: -11.0,
    y: 10.0,
    width: 8,
    height: 8,
    u: 224.0,
    v: 0.0,
};

/// The widget's "on" icon (`Textures.REACTOR_GEN_MODE_ON`, 8 x 8 at u=224,
/// v=8): the same button, the row below the off icon.
pub const REACTOR_GEN_MODE_ON: ReactorSprite = ReactorSprite {
    x: -11.0,
    y: 10.0,
    width: 8,
    height: 8,
    u: 224.0,
    v: 8.0,
};

/// The icon for a saved gen mode: the jar's `REACTOR_GEN_MODE.get(genModeOn)`,
/// so any non-zero mode is the on row.
#[must_use]
pub fn reactor_gen_mode_icon(gen_mode: i64) -> ReactorSprite {
    if gen_mode != 0 {
        REACTOR_GEN_MODE_ON
    } else {
        REACTOR_GEN_MODE_OFF
    }
}

/// The menu data slots the reactor screen reads: the FE buffer, the fuel
/// window, carbon, redstone, solid coolant and the temperature, each with its
/// maximum as a low/high pair (a menu data slot crosses the wire as a short),
/// then the screen's six scalars as plain wide values.
pub const REACTOR_DATA_SLOTS: usize = 24 + 12;

/// The reactor screen's values, in the jar's draw order: the six gauges each
/// with the maximum its fraction is taken over, then the scalars the tooltips
/// read. The tickers are milli-ticks and the temperature milli-degrees, the
/// units the readout prints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactorScreenValues {
    /// The FE buffer and the tier's capacity.
    pub stored: i64,
    pub capacity: i64,
    /// The fuel window and its maximum.
    pub fuel: i64,
    pub fuel_max: i64,
    /// The carbon ticker and its maximum.
    pub carbon: i64,
    pub carbon_max: i64,
    /// The redstone ticker and its maximum.
    pub redstone: i64,
    pub redstone_max: i64,
    /// The solid coolant ticker and its maximum.
    pub solid: i64,
    pub solid_max: i64,
    /// The temperature and its maximum.
    pub temp: i64,
    pub temp_max: i64,
    /// The coolant tank and its capacity, in millibuckets.
    pub tank: i64,
    pub tank_max: i64,
    /// Auto mode (`ReactorTile.genModeOn`), the running flag and the solid
    /// coolant's temperature, as `1`/`0` and degrees.
    pub gen_mode: i64,
    pub running: i64,
    pub solid_temp: i64,
    /// The tank fluid's coolant temperature, when the coolant map names it.
    pub tank_coolant: Option<i32>,
}

/// The six gauges' filled extents in GUI pixels, in the jar's draw order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactorGaugeRows {
    pub fe: i32,
    pub fuel: i32,
    pub carbon: i32,
    pub redstone: i32,
    pub solid: i32,
    pub temp: i32,
}

/// The sentinel a data slot carries when the tank's fluid is not in the
/// coolant map: no temperature line is drawn.
const REACTOR_NO_COOLANT: i64 = i32::MIN as i64;

/// A reactor's screen values from its saved state and tier: the FE buffer over
/// the tier's capacity, every ticker in milli-ticks (the readout's own unit)
/// with its maximum, and the tank (millibuckets) with its fluid's coolant
/// temperature.
#[must_use]
pub fn reactor_screen_values(
    state: &Reactor,
    tier: ReactorTier,
    tank_mb: i64,
    tank_max_mb: i64,
    tank_coolant: Option<i32>,
) -> ReactorScreenValues {
    // `Energy.subSized()`/`Ticker.subSized()` are ratios; the millis are the
    // readout's own unit, so the in-game check can compare the two.
    let milli = |ticks: f64| (ticks * 1_000.0).round() as i64;
    ReactorScreenValues {
        stored: i64::from(state.energy),
        capacity: i64::from(tier.capacity),
        fuel: milli(state.fuel),
        fuel_max: milli(state.fuel_max),
        carbon: milli(state.carbon),
        carbon_max: milli(state.carbon_max),
        redstone: milli(state.redstone),
        redstone_max: milli(state.redstone_max),
        solid: milli(state.solid),
        solid_max: milli(state.solid_max),
        temp: milli(state.temp),
        temp_max: milli(state.temp_max),
        tank: tank_mb,
        tank_max: tank_max_mb,
        gen_mode: if state.gen_mode { 1 } else { 0 },
        running: if state.running { 1 } else { 0 },
        solid_temp: i64::from(state.solid_temp),
        tank_coolant,
    }
}

/// The reactor screen's data slots: the twelve gauge values as low/high pairs,
/// then the six scalars as plain wide values.
#[must_use]
pub fn reactor_data(values: ReactorScreenValues) -> [i32; REACTOR_DATA_SLOTS] {
    let pairs = [
        (values.stored, values.capacity),
        (values.fuel, values.fuel_max),
        (values.carbon, values.carbon_max),
        (values.redstone, values.redstone_max),
        (values.solid, values.solid_max),
        (values.temp, values.temp_max),
    ];
    let scalars = [
        values.tank,
        values.tank_max,
        values.gen_mode,
        values.running,
        values.solid_temp,
        values.tank_coolant.map_or(REACTOR_NO_COOLANT, i64::from),
    ];
    let mut data = [0; REACTOR_DATA_SLOTS];
    for (slots, (value, max)) in data[..24].as_chunks_mut::<4>().0.iter_mut().zip(pairs) {
        let [value_low, value_high] = wide_slots(value);
        let [max_low, max_high] = wide_slots(max);
        *slots = [value_low, value_high, max_low, max_high];
    }
    for (slots, value) in data[24..].as_chunks_mut::<2>().0.iter_mut().zip(scalars) {
        *slots = wide_slots(value);
    }
    data
}

/// The eighteen values back from [`reactor_data`]'s slots; a missing slot
/// reads 0, and a tank with no coolant fluid reads none.
#[must_use]
pub fn reactor_data_values(data: &[i32]) -> ReactorScreenValues {
    let pair = |index: usize| match (data.get(index * 2), data.get(index * 2 + 1)) {
        (Some(low), Some(high)) => wide_value(*low, *high),
        _ => 0,
    };
    let scalar = |index: usize| match (data.get(24 + index * 2), data.get(25 + index * 2)) {
        (Some(low), Some(high)) => wide_value(*low, *high),
        _ => 0,
    };
    let tank_coolant = match (data.get(34), data.get(35)) {
        (Some(low), Some(high)) => {
            let value = wide_value(*low, *high);
            (value != REACTOR_NO_COOLANT).then_some(value as i32)
        }
        _ => None,
    };
    ReactorScreenValues {
        stored: pair(0),
        capacity: pair(1),
        fuel: pair(2),
        fuel_max: pair(3),
        carbon: pair(4),
        carbon_max: pair(5),
        redstone: pair(6),
        redstone_max: pair(7),
        solid: pair(8),
        solid_max: pair(9),
        temp: pair(10),
        temp_max: pair(11),
        tank: scalar(0),
        tank_max: scalar(1),
        gen_mode: scalar(2),
        running: scalar(3),
        solid_temp: scalar(4),
        tank_coolant,
    }
}

/// The six gauges' filled extents for `values`: each `drawScalableH` crop,
/// `(int) (subSized * height)`.
#[must_use]
pub fn reactor_gauge_rows(values: &ReactorScreenValues) -> ReactorGaugeRows {
    ReactorGaugeRows {
        fe: REACTOR_GAUGE_FE.rows(values.stored, values.capacity),
        fuel: REACTOR_GAUGE_FUEL.rows(values.fuel, values.fuel_max),
        carbon: REACTOR_GAUGE_CARBON.rows(values.carbon, values.carbon_max),
        redstone: REACTOR_GAUGE_REDSTONE.rows(values.redstone, values.redstone_max),
        solid: REACTOR_GAUGE_COOLANT.rows(values.solid, values.solid_max),
        temp: REACTOR_GAUGE_TEMP.rows(values.temp, values.temp_max),
    }
}

/// `ReactorTile.calc()`: the temperature fraction, in the ticker's own unit.
#[must_use]
pub fn reactor_calc(values: &ReactorScreenValues) -> f64 {
    let temp = values.temp as f64 / 1_000.0;
    let redstone_factor = if values.redstone <= 0 { 1.0 } else { 1.4 };
    temp / 1_000.0 * 0.98 / 2.0 * redstone_factor
}

/// `ReactorTile.calcProduction()`, truncated as the tooltip prints it.
#[must_use]
pub fn reactor_production(values: &ReactorScreenValues, tier: ReactorTier) -> i64 {
    let calc = reactor_calc(values);
    let carbon_divisor = if values.carbon <= 0 { 1.2 } else { 1.0 };
    let redstone_divisor = if values.redstone <= 0 { 1.4 } else { 1.0 };
    let fuel = values.fuel as f64 / 1_000.0;
    let produced = (1.0 - calc) * (fuel / 1_000.0) * f64::from(tier.generation);
    (produced / carbon_divisor / redstone_divisor) as i64
}

/// `ReactorTile.calcConsumption()`: the fuel drain a tick, zero while the
/// reactor is not running.
#[must_use]
pub fn reactor_consumption(values: &ReactorScreenValues, tier: ReactorTier) -> f64 {
    if values.running == 0 {
        return 0.0;
    }
    (1.0 + tier.index as f64 * 0.25) * reactor_calc(values)
}

/// The jar's on/off word for a flag (`info.lollipop.on`/`off`).
fn on_off(flag: bool) -> &'static str {
    if flag { "On" } else { "Off" }
}

/// The tooltip lines at `at` on the reactor screen, in the jar's order:
/// `AbstractTileScreen`'s tank area first (one tooltip, and the gauge checks
/// are skipped), then `ReactorScreen.renderTooltip`'s six gauge rectangles.
#[must_use]
pub fn reactor_tooltip(
    at: [f32; 2],
    values: &ReactorScreenValues,
    tier: ReactorTier,
) -> Vec<String> {
    let [x, y] = at;
    let in_tank = x >= REACTOR_TANK_X
        && y >= REACTOR_TANK_Y
        && x < REACTOR_TANK_X + REACTOR_TANK_WIDTH as f32
        && y < REACTOR_TANK_Y + REACTOR_TANK_HEIGHT as f32;
    if in_tank {
        return reactor_tank_tooltip(values);
    }
    if REACTOR_GAUGE_FE.contains(at) {
        let stored = add_commas(values.stored);
        let capacity = num_format(values.capacity);
        let generation = i64::from(tier.generation);
        let production = reactor_production(values, tier);
        let max_extract = i64::from(tier.transfer);
        return vec![
            format!("Auto Mode: {}", on_off(values.gen_mode != 0)),
            format!("Stored: {stored}/{capacity} FE"),
            format!("Generation Factor: {} FE/t", num_format(generation)),
            format!("Generating: {} FE/t", num_format(production)),
            format!("Max Extract: {} FE/t", num_format(max_extract)),
        ];
    }
    if REACTOR_GAUGE_TEMP.contains(at) {
        return vec![format!("{:.1} C", values.temp as f64 / 1_000.0)];
    }
    if REACTOR_GAUGE_FUEL.contains(at) {
        let ticks = values.fuel as f64 / 1_000.0;
        let max = values.fuel_max as f64 / 1_000.0;
        let consumption = reactor_consumption(values, tier);
        return vec![
            "Uraninite".to_owned(),
            format!("Stored: {ticks:.0}/{max:.0} mB"),
            format!("Using: {consumption:.4} mb/t"),
        ];
    }
    if REACTOR_GAUGE_CARBON.contains(at) {
        let ticks = values.carbon as f64 / 1_000.0;
        let max = values.carbon_max as f64 / 1_000.0;
        let loaded = values.carbon > 0;
        let temperature = if loaded { "+180 C" } else { "+0 C" };
        return vec![
            "Carbon".to_owned(),
            format!("Stored: {ticks:.1}/{max:.1} mB"),
            String::new(),
            "Efficiency".to_owned(),
            temperature.to_owned(),
        ];
    }
    if REACTOR_GAUGE_REDSTONE.contains(at) {
        let ticks = values.redstone as f64 / 1_000.0;
        let max = values.redstone_max as f64 / 1_000.0;
        let loaded = values.redstone > 0;
        let temperature = if loaded { "+120 C" } else { "+0 C" };
        return vec![
            "Redstone".to_owned(),
            format!("Stored: {ticks:.1}/{max:.1} mB"),
            String::new(),
            "Production".to_owned(),
            "Fuel Consumption".to_owned(),
            temperature.to_owned(),
        ];
    }
    if REACTOR_GAUGE_COOLANT.contains(at) {
        let ticks = values.solid as f64 / 1_000.0;
        let max = values.solid_max as f64 / 1_000.0;
        return vec![
            "Solid Coolant".to_owned(),
            format!("Stored: {ticks:.1}/{max:.1} mB"),
            format!("{} C", values.solid_temp),
        ];
    }
    Vec::new()
}

/// The tank area's tooltip: `Fluid: ---` when empty, else the coolant header,
/// the stored millibuckets and - when the coolant map names the fluid - its
/// temperature.
#[must_use]
pub fn reactor_tank_tooltip(values: &ReactorScreenValues) -> Vec<String> {
    if values.tank <= 0 {
        return vec!["Fluid: ---".to_owned()];
    }
    let stored = add_commas(values.tank);
    let capacity = num_format(values.tank_max);
    let mut lines = vec![
        "Coolant".to_owned(),
        format!("Stored: {stored}/{capacity} mB"),
    ];
    if let Some(temp) = values.tank_coolant {
        lines.push(format!("Temp: {temp} C"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_redstone_modes_are_upstreams_ordinals_and_cycle_in_its_order() {
        // `Redstone.java`: IGNORE, ON, OFF — the ordinal is the saved `redstone_mode`.
        let expected = [
            (RedstoneMode::Ignore, 0, "ignore"),
            (RedstoneMode::On, 1, "on"),
            (RedstoneMode::Off, 2, "off"),
        ];
        for (mode, ordinal, name) in expected {
            assert_eq!(mode.ordinal(), ordinal, "{mode:?}'s saved ordinal");
            assert_eq!(
                RedstoneMode::from_ordinal(ordinal),
                mode,
                "ordinal {ordinal} names {mode:?}"
            );
            assert_eq!(mode.name(), name, "{mode:?}'s name");
        }
        assert_eq!(
            RedstoneMode::from_ordinal(3),
            RedstoneMode::Ignore,
            "a doctored ordinal above the three is the default, not a panic"
        );
        assert_eq!(
            RedstoneMode::from_ordinal(-1),
            RedstoneMode::Ignore,
            "a negative ordinal is the default"
        );
        // `next()`: ordinal + 1, wrapping past OFF back to IGNORE.
        assert_eq!(RedstoneMode::Ignore.next(), RedstoneMode::On);
        assert_eq!(RedstoneMode::On.next(), RedstoneMode::Off);
        assert_eq!(RedstoneMode::Off.next(), RedstoneMode::Ignore);
        // The command's words are the names, `ignored` included.
        assert_eq!(RedstoneMode::named("ignored"), Some(RedstoneMode::Ignore));
        assert_eq!(RedstoneMode::named("on"), Some(RedstoneMode::On));
        assert_eq!(RedstoneMode::named("off"), Some(RedstoneMode::Off));
        assert_eq!(RedstoneMode::named("ignore"), Some(RedstoneMode::Ignore));
        assert_eq!(RedstoneMode::named("ON"), None, "the words are lower case");
        assert_eq!(RedstoneMode::named("else"), None);
        // The usage's word is `ignored` (the command reads as English); `name` stays upstream's
        // `ignore` for the readout, and both parse.
        assert_eq!(RedstoneMode::Ignore.command_word(), "ignored");
        assert_eq!(RedstoneMode::On.command_word(), "on");
        assert_eq!(RedstoneMode::Off.command_word(), "off");
        assert_eq!(RedstoneMode::default(), RedstoneMode::Ignore);
        assert_eq!(RedstoneMode::ALL.len(), 3, "upstream has exactly three");
    }

    #[test]
    fn a_machine_runs_unless_its_mode_names_the_other_power_state() {
        // `checkRedstone`: IGNORE is always open; ON needs power; OFF needs no power.
        assert!(check_redstone(RedstoneMode::Ignore, false));
        assert!(check_redstone(RedstoneMode::Ignore, true));
        assert!(
            !check_redstone(RedstoneMode::On, false),
            "ON with no power is shut"
        );
        assert!(
            check_redstone(RedstoneMode::On, true),
            "ON with power is open"
        );
        assert!(
            !check_redstone(RedstoneMode::Off, true),
            "OFF with power is shut"
        );
        assert!(
            check_redstone(RedstoneMode::Off, false),
            "OFF with no power is open"
        );
    }

    #[test]
    fn the_four_transfer_types_are_upstreams_ordinals_flags_and_names() {
        // `Transfer.java`: ALL(true,true), EXTRACT(true,false), RECEIVE(false,true), NONE(false,false).
        let expected = [
            (TransferType::All, 0, "all", true, true),
            (TransferType::Extract, 1, "extract", true, false),
            (TransferType::Receive, 2, "receive", false, true),
            (TransferType::None, 3, "none", false, false),
        ];
        for (kind, ordinal, name, extract, receive) in expected {
            assert_eq!(kind.ordinal(), ordinal, "{name}'s saved ordinal");
            assert_eq!(
                TransferType::from_ordinal(ordinal),
                kind,
                "ordinal {ordinal}"
            );
            assert_eq!(kind.name(), name);
            assert_eq!(kind.can_extract(), extract, "{name}'s canExtract");
            assert_eq!(kind.can_receive(), receive, "{name}'s canReceive");
        }
        assert_eq!(TransferType::ALL.len(), 4, "upstream has exactly four");
        assert_eq!(
            TransferType::from_ordinal(-1),
            TransferType::None,
            "a corrupt saved ordinal must not abort a tick"
        );
        assert_eq!(TransferType::from_ordinal(9), TransferType::None);
    }

    #[test]
    fn a_face_cycles_its_type_in_upstreams_order_for_each_default() {
        // `Transfer.next(type)`: with ALL it cycles 0→1→2→3→0; with EXTRACT/RECEIVE
        // it toggles NONE and that type, as the wrench button does on a generator.
        let all = [
            TransferType::All,
            TransferType::Extract,
            TransferType::Receive,
            TransferType::None,
            TransferType::All,
        ];
        for pair in all.windows(2) {
            assert_eq!(pair[0].next(TransferType::All), pair[1]);
        }
        assert_eq!(
            TransferType::Extract.next(TransferType::Extract),
            TransferType::None
        );
        assert_eq!(
            TransferType::None.next(TransferType::Extract),
            TransferType::Extract
        );
        assert_eq!(
            TransferType::Receive.next(TransferType::Receive),
            TransferType::None
        );
        assert_eq!(
            TransferType::None.next(TransferType::Receive),
            TransferType::Receive
        );
        assert_eq!(
            TransferType::All.next(TransferType::Extract),
            TransferType::None
        );
    }

    #[test]
    fn a_fresh_machines_six_faces_all_start_at_its_own_default_type() {
        assert_eq!(
            default_sides(TransferType::All, [true; 6]),
            [TransferType::All; 6]
        );
        assert_eq!(
            default_sides(TransferType::Extract, [true; 6]),
            [TransferType::Extract; 6],
            "a furnator and a discharger default to give only on every face"
        );
        // A solar panel presents only its bottom face (`SolarTile.isEnergyPresent`):
        // `SideConfig.init` sets that one and leaves the rest NONE.
        assert_eq!(
            default_sides(
                TransferType::Extract,
                [true, false, false, false, false, false]
            ),
            [
                TransferType::Extract,
                TransferType::None,
                TransferType::None,
                TransferType::None,
                TransferType::None,
                TransferType::None,
            ],
            "a solar panel is an energy side on its bottom face only"
        );
    }

    fn buffer(energy: i32, capacity: i32, max_insert: i32, max_extract: i32) -> Neighbour {
        Neighbour {
            energy,
            capacity,
            max_insert,
            max_extract,
            can_insert: max_insert > 0,
            can_extract: max_extract > 0,
        }
    }

    fn empty() -> [Option<Neighbour>; 6] {
        [None; 6]
    }

    /// The starter tier, the one slice 1's numbers are (`FURNATOR_*`).
    fn starter_furnator() -> FurnatorTier {
        furnator_tier(0).expect("the starter tier is the first of the ladder")
    }

    #[test]
    fn every_furnator_tier_scales_upstreams_numbers() {
        // `DefaultEnergies`: activeProduction = baseScaling * 20,
        // generatorCapacity = activeProduction * 1000,
        // generatorTransfer = activeProduction * 4.
        let expected = [
            (20, 20_000, 80),
            (80, 80_000, 320),
            (200, 200_000, 800),
            (800, 800_000, 3_200),
            (2_000, 2_000_000, 8_000),
            (8_000, 8_000_000, 32_000),
            (40_000, 40_000_000, 160_000),
        ];
        for (index, (generation, capacity, transfer)) in expected.into_iter().enumerate() {
            let tier =
                furnator_tier(index).unwrap_or_else(|| panic!("tier {index} is on the ladder"));
            assert_eq!(
                (tier.generation, tier.capacity, tier.transfer),
                (generation, capacity, transfer),
                "furnator tier {index}'s numbers"
            );
        }
        assert_eq!(
            furnator_tier(FURNATOR_TIER_COUNT),
            None,
            "there is no eighth furnator tier"
        );
    }

    #[test]
    fn the_starter_furnator_keeps_slice_1_s_numbers() {
        assert_eq!(
            (FURNATOR_GENERATION, FURNATOR_CAPACITY, FURNATOR_TRANSFER),
            (20, 20_000, 80),
            "slice 1's constants are the starter tier's row"
        );
        let starter = starter_furnator();
        assert_eq!(
            (starter.generation, starter.capacity, starter.transfer),
            (FURNATOR_GENERATION, FURNATOR_CAPACITY, FURNATOR_TRANSFER)
        );
    }

    #[test]
    fn every_cable_tier_scales_upstreams_numbers() {
        // `DefaultEnergies`: cableTransfer = reactorProduction * 2 = baseScaling * 500.
        let expected = [500, 2_000, 5_000, 20_000, 50_000, 200_000, 1_000_000];
        for (index, transfer) in expected.into_iter().enumerate() {
            let tier = cable_tier(index).unwrap_or_else(|| panic!("tier {index} is on the ladder"));
            assert_eq!(tier.transfer, transfer, "cable tier {index}'s rate");
        }
        assert_eq!(
            cable_tier(CABLE_TIER_COUNT),
            None,
            "there is no eighth cable tier"
        );
        assert_eq!(
            cable_tier(0).expect("the starter cable").transfer,
            CABLE_TRANSFER,
            "slice 1's cable rate is the starter tier's row"
        );
    }

    #[test]
    fn a_nitro_furnator_burns_one_coal_in_two_ticks() {
        let nitro = furnator_tier(6).expect("the nitro tier");
        let mut furnator = Furnator::new();
        assert!(furnator.load_fuel(1_600), "one coal is 48,000 carbon");
        assert_eq!(furnator.carbon, 48_000);
        assert_eq!(
            furnator.tick(nitro),
            40_000,
            "the nitro tier generates its own 40,000 in one tick"
        );
        assert_eq!(
            furnator.carbon, 8_000,
            "and takes exactly that off the carbon"
        );
        assert_eq!(furnator.tick(nitro), 8_000, "the rest of the coal");
        assert_eq!(furnator.carbon, 0);
        assert_eq!(furnator.tick(nitro), 0, "one coal is spent in two ticks");
    }

    #[test]
    fn every_energy_cell_tier_scales_upstreams_battery_numbers() {
        // `DefaultEnergies`: baseScaling = 1, 4, 10, 40, 100, 400, 2000;
        // batteryCapacity = reactorProduction * 4000 = baseScaling * 1_000_000 and
        // batteryTransfer = cableTransfer * 2 = reactorProduction * 4 = baseScaling * 1_000.
        let expected = [
            (1_000_000, 1_000),
            (4_000_000, 4_000),
            (10_000_000, 10_000),
            (40_000_000, 40_000),
            (100_000_000, 100_000),
            (400_000_000, 400_000),
            (2_000_000_000, 2_000_000),
        ];
        for (index, (capacity, transfer)) in expected.into_iter().enumerate() {
            let tier = cell_tier(index).unwrap_or_else(|| panic!("tier {index} is on the ladder"));
            assert_eq!(
                (tier.capacity, tier.transfer),
                (capacity, transfer),
                "tier {index}'s numbers"
            );
        }
        assert_eq!(
            cell_tier(CELL_TIER_COUNT),
            None,
            "the creative tier is not a storage tier"
        );
    }

    #[test]
    fn the_starter_cell_keeps_slice_1_s_numbers() {
        let starter = cell_tier(0).expect("the starter tier is the first of the ladder");
        assert_eq!(
            (starter.capacity, starter.transfer),
            (CELL_CAPACITY, CELL_TRANSFER)
        );
    }

    #[test]
    fn every_battery_tier_is_the_battery_config_ladder() {
        // `BatteryItem.getConfig()` is `devices.batteries`, the same two
        // functions the cells use: `batteryCapacity()` = baseScaling × 1_000_000
        // and `batteryTransfer()` = baseScaling × 1_000. Read from
        // `DefaultEnergies.java:62-72` / `PowahConfig.java:90-92`, not from names.
        let expected = [
            (1_000_000, 1_000),
            (4_000_000, 4_000),
            (10_000_000, 10_000),
            (40_000_000, 40_000),
            (100_000_000, 100_000),
            (400_000_000, 400_000),
            (2_000_000_000, 2_000_000),
        ];
        for (index, (capacity, transfer)) in expected.into_iter().enumerate() {
            let tier = battery_tier(index).unwrap_or_else(|| panic!("battery tier {index} exists"));
            assert_eq!(
                (tier.capacity, tier.transfer),
                (capacity, transfer),
                "battery tier {index}'s numbers"
            );
        }
        assert_eq!(battery_tier(BATTERY_TIER_COUNT), None, "seven normal tiers");
    }

    #[test]
    fn the_battery_ladder_fits_the_sdks_i32_energy_type() {
        // The SDK's `ModEnergyBuffer` capacity/insert/extract are i32. Every
        // `BatteryTier` field is therefore already expressible; what matters is
        // that upstream's largest row (2,000,000,000) is below i32::MAX
        // (2,147,483,647), so unlike the creative cell's 9e18 no clamp is needed.
        const UPSTREAM_MAX: i64 = 9_000_000_000_000_000_000;
        const NITRO_CAPACITY: i64 = 2_000_000_000;
        assert!(
            NITRO_CAPACITY < i32::MAX as i64 && NITRO_CAPACITY < UPSTREAM_MAX,
            "the nitro row is upstream's largest that still fits the SDK"
        );
        for index in 0..BATTERY_TIER_COUNT {
            let tier = battery_tier(index).expect("a battery tier on the ladder");
            assert!(tier.capacity > 0, "tier {index}'s capacity is positive");
            assert!(tier.transfer > 0, "tier {index}'s transfer is positive");
        }
        assert_eq!(
            battery_tier(6).expect("nitro").capacity,
            2_000_000_000,
            "the nitro battery is upstream's largest row"
        );
    }

    #[test]
    fn batteries_and_cells_share_the_devices_config_row() {
        // `devices.batteries` and `devices.energy_cells` both take
        // `batteryCapacity()` / `batteryTransfer()`, so the ladders are equal.
        for index in 0..BATTERY_TIER_COUNT {
            assert_eq!(
                battery_tier(index),
                cell_tier(index).map(|cell| BatteryTier {
                    capacity: cell.capacity,
                    transfer: cell.transfer,
                }),
                "the battery and cell config rows agree at tier {index}"
            );
        }
    }

    #[test]
    fn the_creative_cell_holds_upstreams_max_in_the_sdks_i32() {
        // Upstream `TieredEnergyValues.get(CREATIVE)` is `Energy.MAX` = 9e18 for
        // both rows; the SDK's `ModEnergyBuffer` is i32, so the port carries i32::MAX.
        let tier = creative_cell_tier();
        assert_eq!(
            (tier.capacity, tier.transfer),
            (2_147_483_647, 2_147_483_647),
            "upstream Energy.MAX clamped into the SDK's i32 buffer"
        );
        assert!(
            cell_tier(CELL_TIER_COUNT).is_none(),
            "the creative cell is not a storage tier"
        );
    }

    #[test]
    fn a_creative_source_keeps_its_buffer_when_it_gives() {
        // `EnergyCellTile.extractEnergy` passes `simulate || isCreative()`, so a
        // give never debits the creative cell's own buffer.
        let full = i32::MAX;
        assert_eq!(
            creative_after_give(full, 500),
            full,
            "a creative source's readout never drops"
        );
        assert_eq!(
            creative_after_give(full, 2_147_483_647),
            full,
            "even its whole capacity can be given without a drop"
        );
    }

    #[test]
    fn energy_is_clamped_into_the_buffer() {
        assert_eq!(clamp_energy(-5, 100), 0);
        assert_eq!(clamp_energy(50, 100), 50);
        assert_eq!(clamp_energy(500, 100), 100);
        assert_eq!(clamp_energy(5, 0), 0);
    }

    #[test]
    fn the_comparator_reads_the_fraction_of_the_buffer() {
        assert_eq!(comparator_strength(0, CELL_CAPACITY), 0);
        assert_eq!(comparator_strength(CELL_CAPACITY, CELL_CAPACITY), 15);
        assert_eq!(comparator_strength(CELL_CAPACITY / 2, CELL_CAPACITY), 7);
        assert_eq!(comparator_strength(5, 0), 0);
    }

    #[test]
    fn the_orb_comparator_counts_non_empty_stacks_capped_at_15() {
        assert_eq!(stack_comparator(0), 0);
        assert_eq!(stack_comparator(3), 3);
        assert_eq!(stack_comparator(7), 7);
        assert_eq!(stack_comparator(20), 15);
    }

    #[test]
    fn a_rods_comparator_is_its_own_buffer_fraction_truncated() {
        // Upstream's rod is an `AbstractEnergyStorage`: (int)(stored / capacity * 15).
        assert_eq!(comparator_strength(5_000, 10_000), 7);
        assert_eq!(comparator_strength(10_000, 10_000), 15);
        assert_eq!(comparator_strength(0, 10_000), 0);
    }

    #[test]
    fn a_push_moves_at_most_the_transfer_and_never_more_than_is_stored() {
        assert_eq!(push_amount(10, 80), 10);
        assert_eq!(push_amount(1_000, 80), 80);
        assert_eq!(push_amount(0, 80), 0);
        assert_eq!(push_amount(-1, 80), 0);
    }

    #[test]
    fn a_furnator_with_no_fuel_makes_nothing() {
        let mut furnator = Furnator::new();
        assert_eq!(furnator.tick(starter_furnator()), 0);
        assert_eq!(furnator.energy, 0);
        assert!(!furnator.burning());
    }

    #[test]
    fn one_coal_is_thirty_per_burn_tick_of_carbon() {
        let mut furnator = Furnator::new();
        assert!(furnator.load_fuel(1_600));
        assert_eq!(furnator.carbon, 48_000);
        assert_eq!(furnator.tick(starter_furnator()), FURNATOR_GENERATION);
        assert_eq!(furnator.energy, 20);
        assert_eq!(furnator.carbon, 47_980);
    }

    #[test]
    fn one_coal_yields_forty_eight_thousand_fe_over_two_thousand_four_hundred_ticks() {
        let mut furnator = Furnator::new();
        assert!(furnator.load_fuel(1_600));
        let mut ticks = 0;
        while furnator.burning() {
            // A cell next to it keeps taking the energy, so the buffer never fills.
            furnator.energy = 0;
            assert_eq!(furnator.tick(starter_furnator()), FURNATOR_GENERATION);
            ticks += 1;
        }
        assert_eq!(ticks, 2_400, "48,000 carbon at 20 FE/t");
        assert_eq!(furnator.carbon, 0);
    }

    #[test]
    fn a_full_buffer_pauses_production_without_burning_carbon() {
        let mut furnator = Furnator {
            energy: FURNATOR_CAPACITY,
            carbon: 100,
            carbon_max: 48_000,
        };
        assert_eq!(furnator.tick(starter_furnator()), 0);
        assert_eq!(furnator.carbon, 100);
        assert_eq!(furnator.energy, FURNATOR_CAPACITY);

        let mut nearly = Furnator {
            energy: FURNATOR_CAPACITY - 5,
            carbon: 100,
            carbon_max: 48_000,
        };
        assert_eq!(nearly.tick(starter_furnator()), 5);
        assert_eq!(nearly.energy, FURNATOR_CAPACITY);
        assert_eq!(
            nearly.carbon, 95,
            "only the stored energy comes off the carbon"
        );
    }

    #[test]
    fn fuel_is_only_taken_when_no_carbon_is_left() {
        let mut furnator = Furnator::new();
        assert!(furnator.wants_fuel());
        assert!(!furnator.load_fuel(0), "not a fuel");
        assert!(furnator.load_fuel(200));
        assert!(!furnator.wants_fuel(), "still burning");
        assert!(!furnator.load_fuel(1_600), "one fuel item at a time");

        // Upstream's refuel block does not look at the buffer: fuel becomes
        // carbon and burns once there is room for the energy.
        let mut full = Furnator {
            energy: FURNATOR_CAPACITY,
            carbon: 0,
            carbon_max: 0,
        };
        assert!(full.wants_fuel(), "a full buffer still takes the next fuel");
        assert!(full.load_fuel(1_600));
        assert_eq!(full.carbon, 48_000);
        assert_eq!(
            full.tick(starter_furnator()),
            0,
            "no room, so nothing is produced"
        );
        assert_eq!(full.carbon, 48_000, "and no carbon is burnt");
    }

    #[test]
    fn a_cable_moves_energy_from_a_source_to_a_sink_up_to_its_rate() {
        let mut sides = empty();
        sides[0] = Some(buffer(10_000, 20_000, 0, 80)); // furnator below: 80 a call
        sides[1] = Some(buffer(0, 1_000_000, 1_000, 1_000)); // cell above
        assert_eq!(
            cable_moves(&sides, CABLE_TRANSFER, 0),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 80
            }],
            "the furnator gives at most its own 80 a call"
        );

        let mut cell = empty();
        cell[0] = Some(buffer(10_000, 1_000_000, 1_000, 1_000)); // a cell gives 1,000
        cell[1] = Some(buffer(0, 1_000_000, 1_000, 1_000));
        assert_eq!(
            cable_moves(&cell, CABLE_TRANSFER, 0),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 500
            }],
            "a cell can give more, so the cable's own 500 caps it"
        );
    }

    #[test]
    fn a_cable_stops_at_the_sink_room_the_source_and_the_per_call_limit() {
        let mut sides = empty();
        sides[0] = Some(buffer(10, 20_000, 0, 80)); // 10 FE only
        sides[1] = Some(buffer(999_990, 1_000_000, 1_000, 1_000)); // 10 room
        assert_eq!(
            cable_moves(&sides, CABLE_TRANSFER, 0),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 10
            }],
            "min(source 10, room 10, transfer 500)"
        );

        let mut limited = empty();
        limited[0] = Some(buffer(10_000, 20_000, 0, 40)); // 40 per call
        limited[1] = Some(buffer(0, 1_000_000, 30, 1_000)); // 30 per call
        assert_eq!(
            cable_moves(&limited, CABLE_TRANSFER, 0),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 30
            }]
        );
    }

    #[test]
    fn a_cable_with_no_source_or_no_sink_moves_nothing() {
        let mut sink_only = empty();
        sink_only[2] = Some(buffer(0, 100, 100, 0));
        assert!(cable_moves(&sink_only, CABLE_TRANSFER, 0).is_empty());

        let mut source_only = empty();
        source_only[2] = Some(buffer(100, 100, 0, 100));
        assert!(cable_moves(&source_only, CABLE_TRANSFER, 0).is_empty());

        assert!(cable_moves(&empty(), CABLE_TRANSFER, 0).is_empty());
    }

    #[test]
    fn a_move_never_starts_and_ends_at_the_same_neighbour() {
        let mut sides = empty();
        sides[0] = Some(buffer(5_000, 10_000, 500, 500)); // a full battery on one side
        let moves = cable_moves(&sides, CABLE_TRANSFER, 0);
        assert!(
            moves.is_empty(),
            "one battery cannot charge itself: {moves:?}"
        );
    }

    #[test]
    fn two_sources_share_the_cable_by_the_rotation_and_the_budget() {
        let mut sides = empty();
        sides[0] = Some(buffer(10_000, 20_000, 0, 500));
        sides[1] = Some(buffer(10_000, 20_000, 0, 500));
        sides[2] = Some(buffer(0, 1_000_000, 1_000, 0));
        let moves = cable_moves(&sides, 600, 0);
        let total: i32 = moves.iter().map(|m| m.amount).sum();
        assert_eq!(total, 600, "the cable rate caps both sources together");
        assert_eq!(moves[0].from, 0, "the first move starts at side 0");
        assert_eq!(moves[0].amount, 500);

        let rotated = cable_moves(&sides, 600, 1);
        assert_eq!(
            rotated[0].from, 1,
            "side 1 goes first when the rotation starts there"
        );
    }

    #[test]
    fn a_network_relays_across_the_cables_between_the_source_and_the_sink() {
        let ports = [
            buffer(1_000, 1_000_000, 1_000, 1_000),
            buffer(0, 1_000_000, 1_000, 1_000),
        ];
        assert_eq!(
            network_moves(&ports, CABLE_TRANSFER, 0),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: CABLE_TRANSFER
            }],
            "a source and a sink on two different cables of one network"
        );
    }

    #[test]
    fn a_network_spends_one_cable_s_rate_not_a_rate_per_cable() {
        let ports = [
            buffer(10_000, 20_000, 0, 500),
            buffer(10_000, 20_000, 0, 500),
            buffer(0, 1_000_000, 1_000, 0),
        ];
        let moves = network_moves(&ports, CABLE_TRANSFER, 0);
        let total: i32 = moves.iter().map(|m| m.amount).sum();
        assert_eq!(total, CABLE_TRANSFER, "the network is one relay");
        assert_eq!(
            moves[0],
            Transfer {
                from: 0,
                to: 2,
                amount: CABLE_TRANSFER
            },
            "the first source spends the whole budget"
        );
    }

    #[test]
    fn a_player_slot_number_is_the_item_places_not_the_inventorys() {
        // `Player.invStacks` walks `Inventory`'s numbers; `ItemPlace::PlayerSlot` takes
        // `ItemAccess.forPlayerSlot`'s: the main inventory as itself, the armour 100..=103 and the
        // off hand -106.
        assert_eq!(player_slot(0), Some(0), "hotbar slot 0 is the same number");
        assert_eq!(player_slot(8), Some(8), "hotbar slot 8 is the same number");
        assert_eq!(player_slot(9), Some(9), "the main inventory continues at 9");
        assert_eq!(player_slot(35), Some(35), "the last main slot");
        assert_eq!(
            player_slot(36),
            Some(100),
            "Inventory's 36 (feet) is the item place's 100"
        );
        assert_eq!(
            player_slot(39),
            Some(103),
            "Inventory's 39 (head) is the item place's 103"
        );
        assert_eq!(
            player_slot(40),
            Some(-106),
            "Inventory's 40 (off hand) is -106"
        );
        assert_eq!(player_slot(41), None, "there is no 42nd slot");
        assert_eq!(
            (0..PLAYER_INVENTORY_SLOTS).filter_map(player_slot).count(),
            PLAYER_INVENTORY_SLOTS,
            "every slot `Player.invStacks` walks has an item place number"
        );
    }

    #[test]
    fn a_network_equalizes_two_storages_and_never_takes_back_what_it_gave() {
        // Two energy cells on one cable are both storages: each answers an extract (1,000 a call)
        // and an insert (1,000 a call), so a plan that rotates its start lets the receiver give
        // the same 500 back on the next tick and the pair ping-pongs instead of equalizing
        // (measured 2026-11-23: the slice-3 leg read 0 or 500 depending on which tick the read
        // landed on). Upstream's tiles give through `extractFromSides` into a neighbour's
        // `receiveEnergy`, so a network only ever runs from the fuller store to the emptier one.
        let full = buffer(100_000, 1_000_000, 1_000, 1_000);
        let empty_cell = buffer(0, 1_000_000, 1_000, 1_000);
        assert_eq!(
            network_moves(&[full, empty_cell], 500, 0),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 500
            }],
            "the fuller storage gives the emptier its step"
        );
        let after = [
            buffer(99_500, 1_000_000, 1_000, 1_000),
            buffer(500, 1_000_000, 1_000, 1_000),
        ];
        assert_eq!(
            network_moves(&after, 500, 1),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 500
            }],
            "the rotation starts at the receiver, and the receiver still does not give back: \
             the fuller store is the one that moves"
        );
        assert_eq!(
            network_moves(&after, 500, 0),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 500
            }],
            "the fuller storage keeps giving until the two are level"
        );
        let level = [
            buffer(500, 1_000_000, 1_000, 1_000),
            buffer(500, 1_000_000, 1_000, 1_000),
        ];
        assert_eq!(
            network_moves(&level, 500, 0),
            Vec::new(),
            "two level storages have nothing to move"
        );
        // A generator is not a storage: its buffer is filled by its own tick, so it gives whatever
        // it holds, however little (a furnator holding 20 FE into a cell holding 500).
        let generator = buffer(20, 20_000, 0, 80);
        assert_eq!(
            network_moves(&[generator, buffer(500, 1_000_000, 1_000, 1_000)], 500, 1),
            vec![Transfer {
                from: 0,
                to: 1,
                amount: 20
            }],
            "a provider gives its whole buffer, fuller or not"
        );
    }

    #[test]
    fn one_cable_is_the_same_plan_as_its_six_sides() {
        let mut sides = empty();
        sides[0] = Some(buffer(1_000, 20_000, 0, 80));
        sides[1] = Some(buffer(0, 1_000_000, 1_000, 1_000));
        let ports = [sides[0].unwrap(), sides[1].unwrap()];
        let six = cable_moves(&sides, CABLE_TRANSFER, 0);
        let net = network_moves(&ports, CABLE_TRANSFER, 0);
        assert_eq!(six.len(), 1, "one move, as slice 1's cable made");
        assert_eq!(net.len(), 1);
        assert_eq!(six[0].amount, net[0].amount);
        assert_eq!(six[0].amount, 80, "the source's own per-call limit");

        let mut shared = empty();
        shared[0] = Some(buffer(10_000, 20_000, 0, 500));
        shared[1] = Some(buffer(10_000, 20_000, 0, 500));
        shared[2] = Some(buffer(0, 1_000_000, 1_000, 0));
        let ports = [shared[0].unwrap(), shared[1].unwrap(), shared[2].unwrap()];
        let six = cable_moves(&shared, CABLE_TRANSFER, 1);
        let net = network_moves(&ports, CABLE_TRANSFER, 1);
        assert_eq!(six[0].from, 1);
        assert_eq!(net[0].from, 1, "the rotation moves the same way");
        assert_eq!(six[0].amount, net[0].amount);
    }

    #[test]
    fn a_network_without_a_giver_or_a_taker_moves_nothing() {
        assert!(
            network_moves(&[], CABLE_TRANSFER, 0).is_empty(),
            "no port, no move"
        );
        let sink_only = [buffer(0, 100, 100, 0)];
        assert!(
            network_moves(&sink_only, CABLE_TRANSFER, 0).is_empty(),
            "nothing in the network can give"
        );
        let source_only = [buffer(100, 100, 0, 100)];
        assert!(
            network_moves(&source_only, CABLE_TRANSFER, 0).is_empty(),
            "one port cannot give to itself"
        );
        let battery = [buffer(100, 1_000, 100, 100)];
        assert!(
            network_moves(&battery, CABLE_TRANSFER, 0).is_empty(),
            "a battery cannot charge itself"
        );
    }

    #[test]
    fn every_energizing_rod_tier_scales_upstreams_numbers() {
        // `DefaultEnergies`: energizingTransfer = baseScaling * 100 and
        // energizingCapacity = energizingTransfer * 100.
        let expected = [
            (10_000, 100),
            (40_000, 400),
            (100_000, 1_000),
            (400_000, 4_000),
            (1_000_000, 10_000),
            (4_000_000, 40_000),
            (20_000_000, 200_000),
        ];
        for (index, (capacity, transfer)) in expected.into_iter().enumerate() {
            let tier = rod_tier(index).unwrap_or_else(|| panic!("tier {index} is on the ladder"));
            assert_eq!(
                (tier.capacity, tier.transfer),
                (capacity, transfer),
                "rod tier {index}'s numbers"
            );
        }
        assert_eq!(
            rod_tier(ROD_TIER_COUNT),
            None,
            "there is no eighth rod tier"
        );
    }

    #[test]
    fn every_energizing_recipe_is_the_jars_own_row() {
        let by_output: Vec<(&str, i32, i32)> = energizing()
            .iter()
            .map(|recipe| (recipe.output, recipe.count, recipe.energy))
            .collect();
        assert_eq!(
            by_output,
            vec![
                ("powah:steel_energized", 2, 10_000),
                ("powah:crystal_blazing", 1, 120_000),
                ("powah:crystal_blazing", 1, 120_000),
                ("powah:crystal_niotic", 1, 300_000),
                ("powah:crystal_spirited", 1, 1_000_000),
                ("powah:crystal_nitro", 16, 20_000_000),
                ("powah:ender_core", 1, 50_000),
                ("powah:uraninite", 3, 25_000),
                ("powah:uraninite", 5, 50_000),
                ("powah:uraninite", 10, 100_000),
                ("powah:uraninite", 2, 2_000),
                ("powah:dry_ice", 1, 10_000),
                ("powah:charged_snowball", 1, 500_000),
            ],
            "the jar's five materials, its second blazing variant (one blaze rod), the core \
             slice 11's ender recipes are built on, slice 24's four uraninite rows \
             (poor ore, ore, dense ore, raw: the jar's uraninite_from_* energizing files), \
             slice 29's dry-ice row (the jar's energizing/dry_ice file), \
             and slice 30's charged-snowball row (its energizing/charged_snowball file)"
        );
        let nitro = energizing()
            .iter()
            .find(|recipe| recipe.output == "powah:crystal_nitro")
            .expect("the nitro recipe");
        assert_eq!(
            nitro.ingredients.len(),
            4,
            "a nether star, two redstone blocks and a blazing crystal block"
        );
        // Slice 24: each uraninite row's ingredient is the jar tag's two
        // members (the grade's stone and deepslate ore blocks), and the raw
        // row's is the raw item itself.
        let uraninite_row = |energy: i32| {
            energizing()
                .iter()
                .find(|recipe| recipe.output == "powah:uraninite" && recipe.energy == energy)
                .expect("the uraninite energizing row")
        };
        assert_eq!(
            uraninite_row(25_000).ingredients,
            &[&[
                "powah:uraninite_ore_poor",
                "powah:deepslate_uraninite_ore_poor"
            ][..]],
            "c:ores/uraninite_poor is the poor grade's two blocks"
        );
        assert_eq!(
            uraninite_row(50_000).ingredients,
            &[&["powah:uraninite_ore", "powah:deepslate_uraninite_ore"][..]],
            "c:ores/uraninite_regular is the regular grade's two blocks"
        );
        assert_eq!(
            uraninite_row(100_000).ingredients,
            &[&[
                "powah:uraninite_ore_dense",
                "powah:deepslate_uraninite_ore_dense"
            ][..]],
            "c:ores/uraninite_dense is the dense grade's two blocks"
        );
        assert_eq!(
            uraninite_row(2_000).ingredients,
            &[&["powah:uraninite_raw"][..]],
            "the raw row takes raw uraninite itself"
        );
        // Slice 29: the jar's energizing/dry_ice file feeds TWO c:ices/blue
        // slots (RecipeProvider.java:1910), and c:ices/blue resolves to the
        // one vanilla member, blue ice.
        let dry_ice = energizing()
            .iter()
            .find(|recipe| recipe.output == "powah:dry_ice")
            .expect("the dry ice energizing row");
        assert_eq!(
            dry_ice.ingredients,
            &[&["minecraft:blue_ice"][..], &["minecraft:blue_ice"][..]],
            "two blue ice slots make one dry ice"
        );
        assert_eq!(
            energize(&["minecraft:blue_ice", "minecraft:blue_ice"]),
            Some(dry_ice),
            "two blue ice energize into dry ice"
        );
        assert_eq!(
            energize(&["minecraft:blue_ice"]),
            None,
            "one blue ice is half the jar's recipe"
        );
        assert_eq!(
            energize(&["minecraft:blue_ice", "minecraft:ice"]),
            None,
            "regular ice is not in c:ices/blue"
        );
        // Slice 30: the jar's energizing/charged_snowball file feeds ONE
        // minecraft:snowball slot (RecipeProvider.java:1908-1909).
        let charged = energizing()
            .iter()
            .find(|recipe| recipe.output == "powah:charged_snowball")
            .expect("the charged snowball energizing row");
        assert_eq!(
            charged.ingredients,
            &[&["minecraft:snowball"][..]],
            "one snowball slot makes one charged snowball"
        );
        assert_eq!(
            energize(&["minecraft:snowball"]),
            Some(charged),
            "one snowball energizes into a charged snowball"
        );
        assert_eq!(
            energize(&["minecraft:snowball", "minecraft:snowball"]),
            None,
            "two snowballs are not the jar's recipe"
        );
    }

    #[test]
    fn a_charged_snowball_hit_damages_only_a_blaze() {
        // ChargedSnowballEntity.java:34-40: the struck entity takes 3 when it
        // is a blaze and 0 otherwise; a block hit hurts nothing. Another
        // projectile (a vanilla snowball) is not ours to answer at all.
        assert_eq!(
            charged_snowball_hit(CHARGED_SNOWBALL_ENTITY, "minecraft:blaze"),
            Some(3.0)
        );
        assert_eq!(
            charged_snowball_hit(CHARGED_SNOWBALL_ENTITY, "minecraft:cow"),
            Some(0.0)
        );
        assert_eq!(
            charged_snowball_hit(CHARGED_SNOWBALL_ENTITY, ""),
            Some(0.0),
            "a block hit carries no entity kind and hurts nothing"
        );
        assert_eq!(
            charged_snowball_hit("minecraft:snowball", "minecraft:blaze"),
            None
        );
        // ChargedSnowballEntity.java:44: the bolt lands at the bottom centre
        // of the impact block.
        assert_eq!(lightning_point([10.2, 64.9, -3.1]), [10.5, 64.0, -3.5]);
        assert_eq!(lightning_point([0.0, 100.0, 0.0]), [0.5, 100.0, 0.5]);
    }

    #[test]
    fn an_orb_matches_its_recipe_in_any_slot_order_and_nothing_else() {
        let steel = energize(&["minecraft:iron_ingot", "minecraft:gold_ingot"])
            .expect("iron and gold are the energized steel recipe");
        assert_eq!(steel.output, "powah:steel_energized");
        assert_eq!(
            energize(&["minecraft:gold_ingot", "minecraft:iron_ingot"]),
            Some(steel),
            "the slots are a bag of ingredients, not a pattern"
        );
        assert_eq!(energize(&["minecraft:iron_ingot"]), None, "half a recipe");
        assert_eq!(
            energize(&["minecraft:iron_ingot", "minecraft:iron_ingot"]),
            None,
            "two of one, none of the other"
        );
        assert_eq!(
            energize(&["minecraft:iron_ingot", "minecraft:diamond"]),
            None,
            "one wrong ingredient"
        );
        assert_eq!(energize(&[]), None, "an empty orb has no recipe");
    }

    #[test]
    fn a_tagged_uranium_ingot_is_the_jars_last_uraninite_row() {
        // `data/powah/recipe/energizing/uraninite_from_uranium.json`: one
        // `c:ingots/uranium` ingot at 30,000 FE -> one `powah:uraninite`,
        // load-gated on the tag being non-empty. The concrete list alone
        // knows no foreign member, so the game's membership answer decides.
        let recipe = uranium_energizing(&["mekanism:ingot_uranium"], &[true])
            .expect("one ingot the game places in c:ingots/uranium");
        assert_eq!(recipe.output, "powah:uraninite");
        assert_eq!(recipe.count, 1, "the jar row makes one uraninite");
        assert_eq!(recipe.energy, 30_000, "the jar row costs 30,000 FE");
        assert_eq!(
            energize(&["mekanism:ingot_uranium"]),
            None,
            "the concrete energizing list carries no foreign tag member"
        );
        assert_eq!(
            uranium_energizing(&["mekanism:ingot_uranium"], &[false]),
            None,
            "without the tag membership (a powah-only world) the row refuses"
        );
        assert_eq!(
            uranium_energizing(&["minecraft:iron_ingot"], &[false]),
            None,
            "a wrong ingot energizes nothing"
        );
        assert_eq!(
            uranium_energizing(
                &["mekanism:ingot_uranium", "mekanism:ingot_uranium"],
                &[true, true]
            ),
            None,
            "two filled slots are not the jar's one-ingredient row"
        );
        assert_eq!(
            uranium_energizing(&[], &[]),
            None,
            "an empty orb has no tag row"
        );
        // The orb completes at exactly the row's 30,000 FE, not a tick early.
        let waiting = orb_step_tagged(&["mekanism:ingot_uranium"], 29_999, None, &[true]);
        assert_eq!(waiting.recipe, Some(recipe));
        assert_eq!(waiting.energy, 29_999);
        assert!(!waiting.done, "29,999 FE does not finish a 30,000 FE row");
        let done = orb_step_tagged(&["mekanism:ingot_uranium"], 30_000, None, &[true]);
        assert!(done.done, "30,000 FE finishes the row");
        assert_eq!(done.energy, 0, "a finished orb holds no buffer");
        let refused = orb_step_tagged(&["mekanism:ingot_uranium"], 30_000, None, &[false]);
        assert_eq!(refused.recipe, None);
        assert!(!refused.done, "an untagged ingot never energizes");
    }

    #[test]
    fn a_stack_of_blaze_powder_in_one_slot_is_one_filled_slot() {
        // Upstream's input slots hold one item each, so four blaze powder are four
        // slots; a single stack is one filled slot and matches one ingredient only.
        assert_eq!(
            energize(&["minecraft:blaze_powder"]),
            None,
            "one powder is a quarter of the blazing recipe"
        );
        let four = [
            "minecraft:blaze_powder",
            "minecraft:blaze_powder",
            "minecraft:blaze_powder",
            "minecraft:blaze_powder",
        ];
        assert_eq!(
            energize(&four).map(|recipe| recipe.output),
            Some("powah:crystal_blazing")
        );
        assert_eq!(
            energize(&["minecraft:blaze_rod"]).map(|recipe| recipe.output),
            Some("powah:crystal_blazing"),
            "the jar's second blazing recipe takes one blaze rod"
        );
    }

    #[test]
    fn the_orb_holds_the_recipes_energy_clears_a_changed_recipe_and_produces_when_full() {
        let steel = energizing()
            .iter()
            .find(|recipe| recipe.output == "powah:steel_energized")
            .expect("the steel recipe");
        let iron_gold = ["minecraft:iron_ingot", "minecraft:gold_ingot"];

        assert_eq!(
            orb_step(&iron_gold, 0, None),
            OrbStep {
                recipe: Some(steel),
                energy: 0,
                done: false
            },
            "a fresh orb holds the recipe and no energy"
        );
        assert_eq!(
            orb_step(&iron_gold, 5_000, Some("powah:steel_energized")).energy,
            5_000,
            "a rod's fill stays in a buffer under the recipe's 10,000"
        );
        assert_eq!(
            orb_step(&iron_gold, 5_000, None).energy,
            5_000,
            "energy a rod moved in before the orb recorded a recipe is adopted, not thrown away"
        );
        assert_eq!(
            orb_step(&iron_gold, 10_000, Some("powah:steel_energized")),
            OrbStep {
                recipe: Some(steel),
                energy: 0,
                done: true
            },
            "at the recipe's energy the orb produces and empties"
        );
        assert_eq!(
            orb_step(&iron_gold, 5_000, Some("powah:crystal_niotic")).energy,
            0,
            "a different recipe clears what the last one stored (onSlotChanged)"
        );
        assert!(
            orb_step(
                &["minecraft:diamond"],
                400_000,
                Some("powah:crystal_niotic")
            )
            .done,
            "a buffer above the recipe's energy is done, not clamped back"
        );
        assert_eq!(
            orb_step(&[], 5_000, None),
            OrbStep {
                recipe: None,
                energy: 0,
                done: false
            },
            "an orb with no recipe stores nothing"
        );
        assert_eq!(
            orb_step(&["minecraft:diamond"], 0, None)
                .recipe
                .map(|recipe| recipe.output),
            Some("powah:crystal_niotic"),
            "one diamond is the niotic recipe"
        );
    }

    #[test]
    fn an_orb_takes_the_room_it_has_and_the_rod_gives_no_more_than_it_holds() {
        assert_eq!(
            orb_fill(200_000, 200_000, 0, 120_000),
            120_000,
            "a nitro rod offers 200,000 into 120,000 of room: the orb takes 120,000"
        );
        assert_eq!(
            orb_fill(10_000, 100, 0, 10_000),
            100,
            "a starter rod gives its own 100 a tick"
        );
        assert_eq!(
            orb_fill(50_000, 200_000, 119_950, 120_000),
            50,
            "the last 50 FE of the recipe"
        );
        assert_eq!(
            orb_fill(0, 200_000, 0, 120_000),
            0,
            "an empty rod gives nothing"
        );
        assert_eq!(
            orb_fill(10_000, 100, 10_000, 10_000),
            0,
            "a full orb has no room"
        );
        assert_eq!(orb_fill(-5, 100, 0, 10_000), 0);
    }

    #[test]
    fn a_rod_warms_up_for_twenty_ticks_and_then_fills_every_tick() {
        let mut cooldown = 0;
        for tick in 1..=ROD_WARMUP {
            cooldown = rod_cooldown(true, cooldown);
            assert_eq!(cooldown, tick, "tick {tick} of the warm-up");
        }
        assert_eq!(
            rod_cooldown(true, cooldown),
            ROD_WARMUP,
            "the warm-up holds at 20: upstream's Ticker.ended() stays true, so a warm rod fills every tick"
        );
        assert_eq!(
            rod_cooldown(false, ROD_WARMUP),
            ROD_WARMUP - 1,
            "an idle rod cools"
        );
        assert_eq!(rod_cooldown(false, 0), 0, "and stops at zero");
    }

    #[test]
    fn the_network_rotation_starts_at_another_port() {
        let ports = [
            buffer(10_000, 20_000, 0, 500),
            buffer(10_000, 20_000, 0, 500),
            buffer(0, 1_000_000, 1_000, 0),
        ];
        assert_eq!(network_moves(&ports, CABLE_TRANSFER, 0)[0].from, 0);
        assert_eq!(network_moves(&ports, CABLE_TRANSFER, 1)[0].from, 1);
        assert_eq!(
            network_moves(&ports, CABLE_TRANSFER, 11)[0].from,
            0,
            "a rotation past the port count wraps: 11 % 3 leaves the sink first"
        );
    }

    #[test]
    fn a_cable_spreads_one_source_over_several_sinks_without_overdrawing() {
        let mut sides = empty();
        sides[0] = Some(buffer(1_000, 20_000, 0, 500));
        sides[1] = Some(buffer(0, 100, 100, 0)); // 100 room
        sides[2] = Some(buffer(0, 100, 100, 0)); // 100 room
        sides[3] = Some(buffer(0, 1_000_000, 1_000, 0));
        let moves = cable_moves(&sides, CABLE_TRANSFER, 0);
        let moved: i32 = moves.iter().map(|m| m.amount).sum();
        assert_eq!(moved, 500, "the cable carries 500 in total");
        assert_eq!(
            moves[0],
            Transfer {
                from: 0,
                to: 1,
                amount: 100
            }
        );
        assert_eq!(
            moves[1],
            Transfer {
                from: 0,
                to: 2,
                amount: 100
            }
        );
        assert_eq!(
            moves[2],
            Transfer {
                from: 0,
                to: 3,
                amount: 300
            }
        );
    }

    #[test]
    fn a_charge_step_moves_the_transfer_the_balance_or_the_room() {
        assert_eq!(
            charge_step(40, 80, 1_000_000),
            40,
            "the balance limits the step when it is below the transfer"
        );
        assert_eq!(
            charge_step(1_000, 80, 1_000_000),
            80,
            "the machine's transfer limits the step"
        );
        assert_eq!(
            charge_step(1_000, 80, 20),
            20,
            "the item's own room limits the step"
        );
        assert_eq!(
            charge_step(0, 80, 1_000),
            0,
            "an empty machine moves nothing"
        );
        assert_eq!(
            charge_step(-5, 80, 1_000),
            0,
            "a negative balance is an empty one"
        );
        assert_eq!(
            charge_step(1_000, 0, 1_000),
            0,
            "a machine with no transfer moves nothing"
        );
        assert_eq!(charge_step(1_000, 80, -1), 0, "a full item has no room");
    }

    #[test]
    fn a_discharge_step_takes_the_item_s_charge_the_transfer_or_the_room() {
        // `EnergyDischargerTile.postTick`: `dischargeItemsInInventory(inv, transfer,
        // capacity - stored)` → per slot `min(transfer, room left)`, and the item's own
        // `extractEnergy` caps it at what the item holds. The mirror of `charge_step`.
        assert_eq!(
            discharge_step(5_000, 1_000, 1_000_000),
            1_000,
            "a charged item gives one transfer a tick"
        );
        assert_eq!(
            discharge_step(300, 1_000, 1_000_000),
            300,
            "the item's own charge limits the step when it holds less than the transfer"
        );
        assert_eq!(
            discharge_step(5_000, 1_000, 20),
            20,
            "the buffer's room limits the step: 20 of room takes 20, not 1,000"
        );
        assert_eq!(
            discharge_step(0, 1_000, 1_000_000),
            0,
            "an empty item gives nothing"
        );
        assert_eq!(
            discharge_step(-5, 1_000, 1_000_000),
            0,
            "a negative charge is an empty one"
        );
        assert_eq!(
            discharge_step(5_000, 0, 1_000_000),
            0,
            "a discharger with no transfer takes nothing"
        );
        assert_eq!(
            discharge_step(5_000, 1_000, 0),
            0,
            "a full buffer has no room"
        );
    }

    #[test]
    fn the_discharger_ladder_is_the_battery_config() {
        // `PowahConfig.EnergyDevices`: `dischargers = new EnergyConfig(batteryCapacity(),
        // batteryTransfer())` — the battery numbers, so the discharger ladder is the cell
        // ladder: 1M/1k at starter, 2G/2M at nitro.
        let expected = [
            (1_000_000, 1_000),
            (4_000_000, 4_000),
            (10_000_000, 10_000),
            (40_000_000, 40_000),
            (100_000_000, 100_000),
            (400_000_000, 400_000),
            (2_000_000_000, 2_000_000),
        ];
        for (index, (capacity, transfer)) in expected.into_iter().enumerate() {
            let tier =
                discharger_tier(index).unwrap_or_else(|| panic!("tier {index} is on the ladder"));
            assert_eq!(
                (tier.capacity, tier.transfer),
                (capacity, transfer),
                "discharger tier {index}'s numbers"
            );
            assert_eq!(
                discharger_tier(index),
                cell_tier(index),
                "tier {index} is the battery config, which is the cell's row"
            );
        }
        assert_eq!(
            discharger_tier(CELL_TIER_COUNT),
            None,
            "there is no eighth discharger tier"
        );
    }

    #[test]
    fn a_broken_machine_carries_its_buffer_only_when_it_holds_one() {
        assert_eq!(carried_energy(5_000, 20_000), Some(5_000));
        assert_eq!(carried_energy(20_000, 20_000), Some(20_000));
        assert_eq!(
            carried_energy(0, 20_000),
            None,
            "an empty machine carries nothing: upstream writes the storable compound only when it is not empty"
        );
        assert_eq!(carried_energy(-1, 20_000), None, "an empty buffer is empty");
        assert_eq!(
            carried_energy(2_000_000_000, 20_000),
            Some(20_000),
            "the carried value is clamped into the tier"
        );
    }

    #[test]
    fn a_placed_machine_takes_its_item_s_buffer_clamped_to_its_tier() {
        assert_eq!(restored_energy(5_000, 20_000), 5_000);
        assert_eq!(
            restored_energy(2_000_000_000, 20_000),
            20_000,
            "the counterfactual: an item doctored to 2,000,000,000 FE places a full 20,000 FE machine, not 2,000,000,000"
        );
        assert_eq!(
            restored_energy(5_000, 1_000_000),
            5_000,
            "a bigger tier's buffer keeps what the item carried"
        );
        assert_eq!(restored_energy(-5, 20_000), 0, "nothing negative survives");
        assert_eq!(
            restored_energy(5_000, 0),
            0,
            "a buffer of capacity 0 holds nothing"
        );
    }

    #[test]
    fn the_hopper_ladder_is_the_battery_config_with_its_own_charging_rate() {
        // `PowahConfig.EnergyDevices`: `hoppers = new ChargingConfig(batteryCapacity(),
        // batteryTransfer(), chargingTransfer())` — the cell's storage row, and a charge rate of
        // `cableTransfer` (`baseScaling * 500`): 500 FE a tick at starter, 1,000,000 at nitro.
        let expected = [
            (1_000_000, 1_000, 500),
            (4_000_000, 4_000, 2_000),
            (10_000_000, 10_000, 5_000),
            (40_000_000, 40_000, 20_000),
            (100_000_000, 100_000, 50_000),
            (400_000_000, 400_000, 200_000),
            (2_000_000_000, 2_000_000, 1_000_000),
        ];
        for (index, (capacity, transfer, charging_rate)) in expected.into_iter().enumerate() {
            let tier =
                hopper_tier(index).unwrap_or_else(|| panic!("tier {index} is on the ladder"));
            assert_eq!(
                (tier.capacity, tier.transfer, tier.charging_rate),
                (capacity, transfer, charging_rate),
                "hopper tier {index}'s numbers"
            );
            assert_eq!(
                cell_tier(index).map(|cell| (cell.capacity, cell.transfer)),
                Some((capacity, transfer)),
                "tier {index} stores what the cell of that tier stores: the battery config"
            );
            assert_eq!(
                cable_tier(index).map(|cable| cable.transfer),
                Some(charging_rate),
                "tier {index} charges at its cable's transfer: `chargingTransfer`"
            );
        }
        assert_eq!(
            hopper_tier(HOPPER_TIER_COUNT),
            None,
            "there is no eighth hopper tier"
        );
    }

    #[test]
    fn a_hopper_pass_charges_each_item_at_its_rate_within_one_budget() {
        // `ChargeUtil.transferSlotList`: `min(maxPerStack, maxTotal - charged)` per slot, in slot
        // order. 500 a slot at starter, out of one 1,200 budget: two full steps and a remainder.
        assert_eq!(
            hopper_charges(1_200, 500, &[10_000, 10_000, 10_000]),
            vec![500, 500, 200],
            "the pass spends the tier's rate a slot, then only what the buffer has left"
        );
        assert_eq!(
            hopper_charges(5_000, 500, &[10_000, 10_000]),
            vec![500, 500],
            "a buffer with plenty charges every item its full rate"
        );
        assert_eq!(
            hopper_charges(1_200, 500, &[100, 10_000]),
            vec![100, 500],
            "an item with 100 of room takes 100, and the next still gets its rate"
        );
        assert_eq!(
            hopper_charges(1_200, 500, &[0, 10_000]),
            vec![0, 500],
            "an empty slot, or an item with no energy buffer, is left alone and costs no budget"
        );
        assert_eq!(
            hopper_charges(0, 500, &[10_000]),
            vec![0],
            "an empty buffer charges nothing"
        );
        assert_eq!(
            hopper_charges(5_000, 0, &[10_000]),
            vec![0],
            "a tier with no charging rate charges nothing"
        );
        assert_eq!(
            hopper_charges(-5, 500, &[10_000]),
            vec![0],
            "nothing negative is charged"
        );
        assert_eq!(
            hopper_charges(5_000, 500, &[]),
            Vec::<i32>::new(),
            "a container with no slots is a pass that does nothing"
        );
    }

    #[test]
    fn every_player_transmitter_tier_is_the_battery_config_with_its_own_charging_rate() {
        // `PowahConfig.EnergyDevices`: `player_transmitters = new ChargingConfig(batteryCapacity(),
        // batteryTransfer(), chargingTransfer())` — the cell's storage row and `cableTransfer`
        // (`baseScaling * 500`) as the per-item charge rate: 500 FE a tick at starter, 1,000,000 at
        // nitro.
        let expected = [
            (1_000_000, 1_000, 500),
            (4_000_000, 4_000, 2_000),
            (10_000_000, 10_000, 5_000),
            (40_000_000, 40_000, 20_000),
            (100_000_000, 100_000, 50_000),
            (400_000_000, 400_000, 200_000),
            (2_000_000_000, 2_000_000, 1_000_000),
        ];
        for (index, (capacity, transfer, charging_rate)) in expected.into_iter().enumerate() {
            let tier = transmitter_tier(index)
                .unwrap_or_else(|| panic!("tier {index} is on the transmitter ladder"));
            assert_eq!(
                (tier.capacity, tier.transfer, tier.charging_rate),
                (capacity, transfer, charging_rate),
                "player transmitter tier {index}'s numbers"
            );
            assert_eq!(
                cell_tier(index).map(|cell| (cell.capacity, cell.transfer)),
                Some((capacity, transfer)),
                "tier {index} stores what the cell of that tier stores: the battery config"
            );
            assert_eq!(
                hopper_tier(index).map(|hopper| hopper.charging_rate),
                Some(charging_rate),
                "tier {index} charges at the hopper's rate: upstream gives both `chargingTransfer`"
            );
        }
        assert_eq!(
            transmitter_tier(TRANSMITTER_TIER_COUNT),
            None,
            "there is no eighth player transmitter tier"
        );
    }

    #[test]
    fn a_player_pass_charges_each_inventory_item_at_its_rate_within_one_budget() {
        // `ChargeUtil.chargeItemsInPlayerInv` is the container pass over `Player.invStacks`: the
        // main inventory, the armour and the off hand, one `min(rate, budget, room)` step each.
        assert_eq!(
            player_charges(1_200, 500, &[10_000, 10_000, 10_000]),
            vec![500, 500, 200],
            "the pass spends the tier's rate a slot, then only what the buffer has left"
        );
        assert_eq!(
            player_charges(100_000, 500, &[10_000; 41]),
            vec![500; 41],
            "a full inventory of roomy items takes the rate in every one of the 41 slots"
        );
        assert_eq!(
            player_charges(1_200, 500, &[0, 10_000, 0, 100]),
            vec![0, 500, 0, 100],
            "empty slots and items with no energy buffer are left alone and cost no budget"
        );
        assert_eq!(
            player_charges(0, 500, &[10_000]),
            vec![0],
            "a transmitter with an empty buffer charges nothing"
        );
        assert_eq!(
            player_charges(-5, 500, &[10_000]),
            vec![0],
            "nothing negative is charged"
        );
    }

    #[test]
    fn every_ender_tier_is_one_of_the_ladder_with_its_own_transfer_and_channels() {
        // `PowahConfig.EnergyDevices`: cells take `batteryTransfer()` (`baseScaling * 1_000`),
        // gates `cableTransfer()` (`baseScaling * 500`) — so a cell's row is exactly twice a gate's
        // at every tier — and both take `TieredChannelValues.getDefault()` for their channels.
        let expected = [
            (1_000, 500, 1),
            (4_000, 2_000, 2),
            (10_000, 5_000, 3),
            (40_000, 20_000, 5),
            (100_000, 50_000, 7),
            (400_000, 200_000, 9),
            (2_000_000, 1_000_000, 12),
        ];
        for (index, (cell, gate, channels)) in expected.into_iter().enumerate() {
            let cell_tier =
                ender_cell_tier(index).unwrap_or_else(|| panic!("tier {index} is a cell"));
            let gate_tier =
                ender_gate_tier(index).unwrap_or_else(|| panic!("tier {index} is a gate"));
            assert_eq!(
                (cell_tier.transfer, cell_tier.channels),
                (cell, channels),
                "ender cell tier {index}'s numbers"
            );
            assert_eq!(
                (gate_tier.transfer, gate_tier.channels),
                (gate, channels),
                "ender gate tier {index}'s numbers"
            );
            assert_eq!(
                cell_tier.transfer,
                gate_tier.transfer * 2,
                "the cell row is `batteryTransfer`, twice the gate's `cableTransfer`"
            );
        }
        assert_eq!(ender_cell_tier(ENDER_TIER_COUNT), None);
        assert_eq!(ender_gate_tier(ENDER_TIER_COUNT), None);
        assert_eq!(MAX_CHANNELS, 12, "`EnderNetwork.MAX_CHANNELS`");
        assert_eq!(
            ender_cell_tier(ENDER_TIER_COUNT - 1)
                .expect("the nitro cell")
                .channels,
            MAX_CHANNELS,
            "the nitro tier is the one that offers every channel"
        );
    }

    #[test]
    fn a_channel_takes_and_gives_at_most_its_transfer() {
        // A fresh channel has capacity 0 (`EnderConfig.getCapacity` is 0 and `Energy.create(0)`
        // starts empty), so nothing can even be put into an owner's network before an extender.
        assert_eq!(
            Channel::default().insert(5_000, 1_000),
            (Channel::default(), 0),
            "an empty channel has no room, whatever is offered"
        );
        let open = Channel {
            stored: 0,
            capacity: 4_000_000,
        };
        assert_eq!(
            open.insert(5_000, 1_000),
            (
                Channel {
                    stored: 1_000,
                    capacity: 4_000_000
                },
                1_000
            ),
            "one call moves the tier's transfer, not the offer"
        );
        let full = Channel {
            stored: 4_000_000,
            capacity: 4_000_000,
        };
        assert_eq!(
            full.insert(1_000, 1_000).1,
            0,
            "a full channel takes nothing"
        );
        let near = Channel {
            stored: 3_999_500,
            capacity: 4_000_000,
        };
        assert_eq!(
            near.insert(1_000, 1_000).1,
            500,
            "only the room left goes in"
        );
        let held = Channel {
            stored: 100_000,
            capacity: 4_000_000,
        };
        assert_eq!(
            held.extract(5_000, 500),
            (
                Channel {
                    stored: 99_500,
                    capacity: 4_000_000
                },
                500
            ),
            "a gate's row moves 500 a call out of the same channel"
        );
        assert_eq!(
            Channel {
                stored: 200,
                capacity: 4_000_000
            }
            .extract(5_000, 500)
            .1,
            200,
            "a channel gives what it holds, never more"
        );
        assert_eq!(
            Channel {
                stored: 100,
                capacity: 4_000_000
            }
            .insert(-5, 1_000)
            .1,
            0,
            "nothing negative is inserted"
        );
    }

    #[test]
    fn an_extender_adds_its_capacity_and_its_own_charge() {
        // `AbstractEnderTile.onSlotChanged`: `newCap = capacity + extender capacity`, then
        // `setStored(extender stored + channel stored)` — a 4,000,000-FE basic energy cell holding
        // 500 gives the channel both.
        assert_eq!(
            Channel {
                stored: 100,
                capacity: 1_000
            }
            .extended(4_000_000, 500),
            Channel {
                stored: 600,
                capacity: 4_001_000
            },
            "the item's capacity joins the channel and its charge is spent into it"
        );
        assert_eq!(
            Channel {
                stored: 900,
                capacity: 1_000
            }
            .extended(0, 5_000),
            Channel {
                stored: 1_000,
                capacity: 1_000
            },
            "an addend beyond the capacity is clamped, as `setStored` does"
        );
        assert_eq!(
            Channel {
                stored: 0,
                capacity: 0
            }
            .extended(-5, -5),
            Channel {
                stored: 0,
                capacity: 0
            },
            "nothing negative is added"
        );
    }

    #[test]
    fn a_channel_index_is_clamped_to_the_tiers_own_offering() {
        // The saved index is a `RangedInt(12)` and `getMaxChannels()` is what the GUI offers, so a
        // starter cell has exactly one channel (index 0) and a basic one two.
        assert_eq!(channel_clamped(0, 1), 0);
        assert_eq!(
            channel_clamped(3, 1),
            0,
            "a starter cell offers channel 0 only"
        );
        assert_eq!(channel_clamped(-1, 1), 0);
        assert_eq!(channel_clamped(1, 2), 1, "a basic cell offers 0 and 1");
        assert_eq!(channel_clamped(5, 5), 4, "a blazing cell offers 0..=4");
        assert_eq!(
            channel_clamped(11, 12),
            11,
            "the nitro cell offers every channel"
        );
        assert_eq!(channel_clamped(20, 12), 11);
    }

    #[test]
    fn an_ender_pass_charges_its_two_slots_out_of_one_budget() {
        // `AbstractEnergyStorage.chargeItems(1, 3)` is slots 1 and 2 with `maxPerSlot` the tier's
        // transfer and one budget for the pass.
        assert_eq!(
            charge_slots(1_500, 1_000, &[10_000, 10_000]),
            vec![1_000, 500],
            "the pass spends the transfer a slot, then only what the channel has left"
        );
        assert_eq!(
            charge_slots(200, 1_000, &[10_000, 10_000]),
            vec![200, 0],
            "an almost empty channel charges one slot and no more"
        );
    }

    #[test]
    fn every_solar_tier_scales_upstreams_passive_numbers() {
        // `DefaultEnergies`: `passiveProduction = baseSlowScaling * 20` (1, 3, 5, 10, 20, 40, 100),
        // while `generatorCapacity` and `generatorTransfer` are the active row every generator
        // shares: `baseScaling * 20_000` and `baseScaling * 80`.
        let expected = [
            (20, 20_000, 80),
            (60, 80_000, 320),
            (100, 200_000, 800),
            (200, 800_000, 3_200),
            (400, 2_000_000, 8_000),
            (800, 8_000_000, 32_000),
            (2_000, 40_000_000, 160_000),
        ];
        for (index, (generation, capacity, transfer)) in expected.into_iter().enumerate() {
            let tier = solar_tier(index).unwrap_or_else(|| panic!("tier {index} is on the ladder"));
            assert_eq!(
                (tier.generation, tier.capacity, tier.transfer),
                (generation, capacity, transfer),
                "solar tier {index}'s numbers"
            );
            let furnator = furnator_tier(index).expect("the furnator of the same tier");
            assert_eq!(
                (tier.capacity, tier.transfer),
                (furnator.capacity, furnator.transfer),
                "tier {index} stores and gives what a furnator of its tier does"
            );
        }
        assert_eq!(
            solar_tier(SOLAR_TIER_COUNT),
            None,
            "there is no eighth solar tier"
        );
        // The one number a solar panel does not share with the furnator: upstream derives it from
        // `baseSlowScaling`, so a basic panel makes 60 FE/t where a basic furnator burns 80.
        assert_eq!(
            solar_tier(1).expect("the basic tier").generation,
            60,
            "`passiveProduction` is the slow scaling"
        );
        assert_eq!(
            furnator_tier(1).expect("the basic furnator").generation,
            80,
            "while the furnator's `activeProduction` is the fast one"
        );
    }

    #[test]
    fn the_solar_daylight_test_is_upstreams_two_reads() {
        // `dimensionType().hasSkyLight() && getSkyDarken() < 4`.
        let open = |darken| Sky {
            can_see_sky: true,
            has_skylight: true,
            darken,
        };
        assert!(open(0).daylight(), "noon");
        assert!(open(SOLAR_DAY_MAX_DARKEN - 1).daylight(), "dusk");
        assert!(!open(SOLAR_DAY_MAX_DARKEN).daylight(), "the boundary");
        assert!(!open(11).daylight(), "midnight");
        assert!(
            !Sky {
                has_skylight: false,
                ..open(0)
            }
            .daylight(),
            "the Nether and the End have no sky to light a panel"
        );
    }

    #[test]
    fn a_solar_panel_generates_only_with_sky_daylight_and_room() {
        let starter = solar_tier(0).expect("the starter tier");
        let day = Sky {
            can_see_sky: true,
            has_skylight: true,
            darken: 0,
        };
        assert_eq!(
            solar_production(0, starter, day, false),
            starter.generation,
            "a panel under an open noon sky makes its 20 FE a tick"
        );
        assert_eq!(
            solar_production(19_980, starter, day, false),
            20,
            "with exactly 20 of room it makes the whole generation"
        );
        assert_eq!(
            solar_production(19_990, starter, day, false),
            10,
            "with 10 of room it makes 10, not 20"
        );
        assert_eq!(
            solar_production(starter.capacity, starter, day, false),
            0,
            "a full buffer pauses production"
        );
        assert_eq!(
            solar_production(starter.capacity + 5, starter, day, false),
            0,
            "and a doctored buffer above the tier makes nothing"
        );
        assert_eq!(
            solar_production(
                0,
                starter,
                Sky {
                    can_see_sky: false,
                    ..day
                },
                false
            ),
            0,
            "a stone above the panel blocks it"
        );
        assert_eq!(
            solar_production(0, starter, Sky { darken: 11, ..day }, false),
            0,
            "midnight makes nothing, however open the sky"
        );
        assert_eq!(
            solar_production(
                0,
                starter,
                Sky {
                    has_skylight: false,
                    ..day
                },
                false
            ),
            0,
            "a dimension the sky does not light makes nothing"
        );
        assert_eq!(
            solar_production(
                0,
                starter,
                Sky {
                    can_see_sky: false,
                    ..day
                },
                true
            ),
            20,
            "a Lens of Ender stands in for the sky (the item itself is not ported)"
        );
        assert_eq!(
            solar_production(
                0,
                starter,
                Sky {
                    can_see_sky: false,
                    darken: 11,
                    ..day
                },
                true
            ),
            0,
            "but the lens does not make it night"
        );
        let nitro = solar_tier(6).expect("the nitro tier");
        assert_eq!(
            solar_production(0, nitro, day, false),
            2_000,
            "the nitro panel makes its 2,000 FE a tick"
        );
    }

    #[test]
    fn a_lens_installs_once_and_spends_one_unless_creative() {
        assert_eq!(
            lens_install(false, false),
            LensInstall::InstallSpending,
            "a survival player's lens is spent fitting it (stack.shrink(1))"
        );
        assert_eq!(
            lens_install(false, true),
            LensInstall::InstallKept,
            "a creative player's lens is kept (upstream's isCreative check)"
        );
        assert_eq!(
            lens_install(true, false),
            LensInstall::AlreadyFitted,
            "a panel that already has the lens consumes nothing more"
        );
        assert_eq!(
            lens_install(true, true),
            LensInstall::AlreadyFitted,
            "already fitted is already fitted in creative too"
        );
    }

    #[test]
    fn a_pane_on_an_enderman_gives_one_lens_and_spends_it_unless_creative() {
        assert_eq!(
            pane_lens(true, true, false),
            PaneLens::GiveSpending,
            "a survival pane on an enderman gives a lens and is spent (stack.shrink(1))"
        );
        assert_eq!(
            pane_lens(true, true, true),
            PaneLens::GiveKept,
            "a creative player's pane is kept (upstream's isCreative check)"
        );
        assert_eq!(
            pane_lens(true, false, false),
            PaneLens::Refused,
            "a pane on any other mob (a cow) gives nothing and spends nothing"
        );
        assert_eq!(
            pane_lens(false, true, false),
            PaneLens::Refused,
            "general.lens_of_ender off refuses even an enderman"
        );
    }

    #[test]
    fn a_plain_card_on_an_enderman_becomes_the_dimensional_card() {
        assert_eq!(
            dim_card_conversion(true, true, true),
            DimCardConversion::Convert,
            "a plain card on an enderman converts (BindingCardItem.interactLivingEntity)"
        );
        assert_eq!(
            dim_card_conversion(true, false, true),
            DimCardConversion::Refused,
            "a plain card on any other mob stays plain"
        );
        assert_eq!(
            dim_card_conversion(true, true, false),
            DimCardConversion::Refused,
            "the dimensional card itself never converts again (this == BINDING_CARD)"
        );
        assert_eq!(
            dim_card_conversion(false, true, true),
            DimCardConversion::Refused,
            "general.dimensional_binding_card off refuses even an enderman"
        );
    }

    #[test]
    fn only_the_dimensional_card_reaches_a_player_in_another_dimension() {
        assert!(
            card_reaches_player(true, false),
            "a dimensional card charges its player across dimensions (isMultiDim)"
        );
        assert!(
            card_reaches_player(true, true),
            "a dimensional card also charges in its own dimension"
        );
        assert!(
            card_reaches_player(false, true),
            "a plain card charges in the transmitter's own dimension"
        );
        assert!(
            !card_reaches_player(false, false),
            "a plain card refuses a player in another dimension (the same-level test)"
        );
    }

    #[test]
    fn a_bound_card_draws_bound_and_a_blank_card_does_not() {
        assert!(
            bound_look(BOUND_LOOK_PROPERTY, true),
            "a card carrying powah:bound_player draws its bound variant (powah:bound = 1.0)"
        );
        assert!(
            !bound_look(BOUND_LOOK_PROPERTY, false),
            "a card with no bound player draws the plain variant (powah:bound = 0.0)"
        );
        assert!(
            !bound_look("example:charged", true),
            "another mod's property is not ours to answer, bound player or not"
        );
        assert_eq!(
            BOUND_LOOK_PROPERTY, "powah:bound",
            "the property the jar's model overrides name"
        );
    }

    #[test]
    fn binding_card_use_binds_refuses_others_and_passes_self() {
        assert_eq!(
            card_use(false, false),
            CardUse::Bind,
            "an unbound card binds to the player who clicked it (BindingCardItem.use:60-64)"
        );
        assert_eq!(
            card_use(true, false),
            CardUse::RefuseOtherPlayer,
            "a card bound to someone else refuses with FAIL and the no-binding line (:65-68)"
        );
        assert_eq!(
            card_use(true, true),
            CardUse::PassBoundSelf,
            "a card bound to the clicking player falls through with PASS (:70)"
        );
        assert_eq!(
            NO_BINDING_CHAT_KEY, "chat.powah.no.binding",
            "the refusal branch's translatable key, named with the bound player's name"
        );
    }

    #[test]
    fn binding_card_tooltip_hints_unbound_and_names_a_bound_owner() {
        assert_eq!(
            card_tooltip(false),
            CardTooltip::Unbound,
            "an unbound card adds the click-to-bind line (appendHoverText:84-85)"
        );
        assert_eq!(
            card_tooltip(true),
            CardTooltip::Bound,
            "a bound card adds the owner line (appendHoverText:86-88)"
        );
        assert_eq!(
            CARD_TOOLTIP_UNBOUND_KEY, "info.powah.click.to.bind",
            "the unbound branch's translatable key (Right click to bind.)"
        );
        assert_eq!(
            CARD_TOOLTIP_OWNER_KEY, "info.lollipop.owner",
            "the bound branch's translatable key (Owner: %s)"
        );
    }

    #[test]
    fn wrench_cycles_a_cell_face_in_upstreams_real_order() {
        // `Transfer.java:next(ALL)`: the ordinal advances through
        // ALL, EXTRACT, RECEIVE, NONE and wraps back to ALL. A fresh cell's face is
        // ALL, so the first wrench click must leave EXTRACT (not an assumed RECEIVE).
        let cell = TransferType::All;
        let mut face = TransferType::All;
        for want in [
            TransferType::Extract,
            TransferType::Receive,
            TransferType::None,
            TransferType::All,
        ] {
            face = wrench_next_face(face, cell);
            assert_eq!(face, want, "one click advances the cell face in jar order");
        }
    }

    #[test]
    fn wrench_toggles_a_give_or_take_only_face_and_never_a_none_storage() {
        // `Transfer.java:next(EXTRACT)` / `next(RECEIVE)`: a face of the storage's own
        // type goes to NONE, and a NONE face goes back to that type. A storage whose
        // own type is NONE (the orb, a cable) never changes.
        for default in [TransferType::Extract, TransferType::Receive] {
            assert_eq!(wrench_next_face(default, default), TransferType::None);
            assert_eq!(wrench_next_face(TransferType::None, default), default);
            assert_eq!(
                wrench_next_face(TransferType::All, default),
                TransferType::None
            );
        }
        assert_eq!(
            wrench_next_face(TransferType::All, TransferType::None),
            TransferType::None,
            "a storage whose own type is NONE never changes a face"
        );
    }

    #[test]
    fn wrench_mode_defaults_to_config_and_cycles_in_the_jars_order() {
        // `WrenchMode.java`: CONFIG, LINK, ROTATE (BY_ID = ordinal + 1). The default
        // wrench is CONFIG, which is why slice 19's click cycled side config.
        assert_eq!(WrenchMode::default(), WrenchMode::Config);
        assert_eq!(
            WrenchMode::ALL,
            [WrenchMode::Config, WrenchMode::Link, WrenchMode::Rotate]
        );
        let mut mode = WrenchMode::Config;
        for want in [WrenchMode::Link, WrenchMode::Rotate, WrenchMode::Config] {
            mode = mode.next();
            assert_eq!(
                mode, want,
                "shift-click advances the wrench mode in jar order"
            );
        }
        assert_eq!(WrenchMode::Rotate.name(), "rotate");
        assert_eq!(WrenchMode::named("rotate"), Some(WrenchMode::Rotate));
        assert_eq!(WrenchMode::named("nope"), None);
    }

    #[test]
    fn wrench_rotate_steps_one_direction_in_the_jars_values_order() {
        // `Direction.values()` = DOWN, UP, NORTH, SOUTH, WEST, EAST and
        // `nextDirection = DIRECTIONS[(ordinal + 1) % 6]` (WrenchItem.java:38,114-116).
        for (i, name) in DIRECTION_NAMES.iter().enumerate() {
            assert_eq!(
                DIRECTION_NAMES[next_direction(i)],
                DIRECTION_NAMES[(i + 1) % DIRECTION_COUNT],
                "the step after {name} is the next values() entry"
            );
        }
        assert_eq!(
            DIRECTION_NAMES[next_direction(2)],
            "south",
            "north -> south"
        );
        assert_eq!(
            DIRECTION_NAMES[next_direction(5)],
            "down",
            "east wraps to down"
        );
    }

    #[test]
    fn wrench_rotate_skips_directions_the_block_cannot_have_and_gives_up_after_a_turn() {
        // `rotateState`: `while !possible.contains(rotated) || !canSurvive { next }`,
        // returning the unchanged state if it walks all the way back to `current`.
        let all = |_: usize| true;
        assert_eq!(
            rotate_facing(2, all),
            Some(3),
            "north -> south when all survive"
        );

        // The furnace template has only the four horizontal facings (indices 2..=5):
        // from east the loop skips down and up and lands on north.
        let horizontal = |i: usize| (2..=5).contains(&i);
        assert_eq!(
            rotate_facing(5, horizontal),
            Some(2),
            "east skips down/up to north"
        );

        // Nothing survives: a full turn reaches `current` again and the port leaves
        // the block untouched, as upstream returns the original state.
        assert_eq!(rotate_facing(3, |_: usize| false), None);
    }

    #[test]
    fn link_range_is_truncated_euclidean_not_a_chebyshev_box() {
        // `V3d.distance(BlockPos)` (V3d.java:50-55) is sqrt(dx²+dy²+dz²), and both
        // onWrench methods cast it to `int` before comparing with energizing_range = 4.
        assert!(
            link_in_range([0, 0, 0], [4, 0, 0], 4),
            "4 along an axis is in"
        );
        assert!(
            !link_in_range([0, 0, 0], [5, 0, 0], 4),
            "5 along an axis is out"
        );
        assert!(
            link_in_range([0, 0, 0], [2, 2, 2], 4),
            "sqrt(12) = 3.46 truncates to 3, in range"
        );
        assert!(
            !link_in_range([0, 0, 0], [3, 3, 3], 4),
            "Chebyshev 3 but Euclidean sqrt(27) = 5.19 truncates to 5: upstream refuses"
        );
    }

    /// The north face's outward normal, the face the LINK tests click on.
    const NORTH: [i32; 3] = [0, 0, -1];

    fn stored(pos: [i32; 3]) -> StoredClick {
        StoredClick { pos, face: NORTH }
    }

    #[test]
    fn link_clicks_a_rod_then_an_orb_and_returns_the_pair_to_link() {
        let mut link = WrenchLink::new();
        assert_eq!(link.rod, None, "a fresh wrench stores no first click");
        assert_eq!(
            link.click_rod([1, 2, 3], NORTH, false, true),
            LinkAction::Start
        );
        assert_eq!(
            link.rod,
            Some(stored([1, 2, 3])),
            "the rod position is remembered"
        );
        assert_eq!(
            link.click_orb([1, 2, 7], NORTH, true, true),
            LinkAction::Link([1, 2, 3], [1, 2, 7])
        );
        assert_eq!(link.rod, None, "the consumed click is cleared");
        assert_eq!(link.orb, None, "no second first-click was started");
    }

    #[test]
    fn link_refuses_an_out_of_range_orb_and_consumes_the_click() {
        let mut link = WrenchLink::new();
        assert_eq!(
            link.click_rod([0, 100, 60], NORTH, false, true),
            LinkAction::Start
        );
        assert_eq!(
            link.click_orb([0, 100, 66], NORTH, false, true),
            LinkAction::Refused
        );
        assert_eq!(
            link.rod, None,
            "upstream removes LINK_ROD_POS after the fail message"
        );
        assert_eq!(
            link.click_rod([0, 100, 60], NORTH, false, true),
            LinkAction::Start,
            "the next rod click starts a fresh pair"
        );
    }

    #[test]
    fn link_clicks_an_orb_then_a_rod_and_returns_the_same_pair() {
        let mut link = WrenchLink::new();
        assert_eq!(
            link.click_orb([1, 2, 7], NORTH, false, true),
            LinkAction::Start
        );
        assert_eq!(
            link.orb,
            Some(stored([1, 2, 7])),
            "the orb position is remembered"
        );
        assert_eq!(
            link.click_rod([1, 2, 3], NORTH, true, true),
            LinkAction::Link([1, 2, 3], [1, 2, 7])
        );
        assert_eq!(link.orb, None, "the consumed click is cleared");
    }

    #[test]
    fn a_permission_denied_first_click_stores_nothing() {
        let mut link = WrenchLink::new();
        assert_eq!(
            link.click_rod([1, 2, 3], NORTH, false, false),
            LinkAction::Denied,
            "an unauthorized first rod click is refused"
        );
        assert_eq!(link.rod, None, "no rod position was stored");
        assert_eq!(
            link.click_orb([1, 2, 7], NORTH, false, false),
            LinkAction::Denied,
            "an unauthorized first orb click is refused"
        );
        assert_eq!(link.orb, None, "no orb position was stored");
    }

    #[test]
    fn a_permission_denied_second_click_writes_nothing_and_keeps_the_selection() {
        let mut link = WrenchLink::new();
        assert_eq!(
            link.click_rod([1, 2, 3], NORTH, false, true),
            LinkAction::Start
        );
        assert_eq!(
            link.click_orb([1, 2, 7], NORTH, true, false),
            LinkAction::Denied,
            "an unauthorized second click links nothing, even in range"
        );
        assert_eq!(
            link.rod,
            Some(stored([1, 2, 3])),
            "the scoped selection is not consumed by a denial"
        );
        assert_eq!(
            link.click_orb([1, 2, 7], NORTH, true, true),
            LinkAction::Link([1, 2, 3], [1, 2, 7]),
            "an authorized retry completes the same pair"
        );
        assert_eq!(
            link.click_orb([1, 2, 7], NORTH, false, true),
            LinkAction::Start
        );
        assert_eq!(
            link.click_rod([1, 2, 3], NORTH, true, false),
            LinkAction::Denied,
            "the orb-first pair is denied the same way"
        );
        assert_eq!(link.orb, Some(stored([1, 2, 7])), "still stored");
    }

    #[test]
    fn link_selections_are_scoped_per_player_and_dimension() {
        // Dimension keys stand in for the glue's LevelKey (7 = overworld, 8 = nether).
        let mut scoped: ScopedLinks<i32> = ScopedLinks::new();
        let alice: u128 = 111;
        let bob: u128 = 222;
        assert_eq!(
            scoped.get(alice, &7),
            WrenchLink::new(),
            "a fresh scope stores nothing"
        );
        // Alice stores a rod in the overworld.
        assert_eq!(
            scoped
                .link_for(alice, &7)
                .click_rod([1, 2, 3], NORTH, false, true),
            LinkAction::Start
        );
        // Bob's overworld click sees no stored rod: his is a first click, not a link.
        assert_eq!(
            scoped
                .link_for(bob, &7)
                .click_orb([1, 2, 7], NORTH, true, true),
            LinkAction::Start,
            "another player's stored rod cannot complete Bob's click"
        );
        assert_eq!(
            scoped.get(alice, &7).rod,
            Some(stored([1, 2, 3])),
            "Alice's selection survives Bob's click"
        );
        // Alice in the nether likewise starts fresh; her overworld rod is untouched.
        assert_eq!(
            scoped
                .link_for(alice, &8)
                .click_orb([1, 2, 7], NORTH, true, true),
            LinkAction::Start,
            "a stale selection from another dimension is inert"
        );
        assert_eq!(
            scoped.get(alice, &7).rod,
            Some(stored([1, 2, 3])),
            "the overworld selection is not consumed across dimensions"
        );
        assert_eq!(
            scoped
                .link_for(alice, &7)
                .click_orb([1, 2, 7], NORTH, true, true),
            LinkAction::Link([1, 2, 3], [1, 2, 7]),
            "Alice's own overworld pair still links"
        );
        scoped.clear();
        assert_eq!(
            scoped.get(alice, &7),
            WrenchLink::new(),
            "a cleared store forgets every scope"
        );
    }

    #[test]
    fn every_magmator_tier_is_the_furnator_generator_row() {
        // `PowahConfig.Generators.magmators` and `.furnators` are the same
        // `GeneratorConfig(generatorCapacity(), generatorTransfer(),
        // activeProduction())` construction.
        for index in 0..MAGMATOR_TIER_COUNT {
            let magmator = magmator_tier(index).expect("a magmator tier on the ladder");
            let furnator = furnator_tier(index).expect("the furnator namesake");
            assert_eq!(
                magmator.generation, furnator.generation,
                "tier {index} generation"
            );
            assert_eq!(
                magmator.capacity, furnator.capacity,
                "tier {index} capacity"
            );
            assert_eq!(
                magmator.transfer, furnator.transfer,
                "tier {index} transfer"
            );
        }
        assert_eq!(magmator_tier(MAGMATOR_TIER_COUNT), None, "past the ladder");
        let starter = magmator_tier(0).expect("the starter tier");
        assert_eq!(
            (starter.generation, starter.capacity, starter.transfer),
            (20, 20_000, 80),
            "the starter magmator keeps slice 1's furnator numbers"
        );
        assert_eq!(
            MAGMATOR_TANK_CAPACITY_MB, 4_000,
            "four buckets, upstream's tank"
        );
    }

    #[test]
    fn lava_drains_100mb_at_a_time_only_into_an_empty_buffer() {
        let mut magmator = Magmator::new();
        assert!(magmator.wants_fluid(), "a fresh magmator wants fluid");
        assert_eq!(
            magmator.drain_tank("minecraft:lava", 1_000),
            100,
            "one drain takes upstream's amountPerDrain"
        );
        assert_eq!(
            magmator.buffer, 10_000,
            "100 mB at the fuel map's 10,000 per 100 mB"
        );
        assert!(
            !magmator.wants_fluid(),
            "a charged buffer takes no more lava"
        );
        assert_eq!(
            magmator.drain_tank("minecraft:lava", 900),
            0,
            "no second drain while the buffer is not empty"
        );
        assert_eq!(magmator.buffer, 10_000, "the refused drain changed nothing");
    }

    #[test]
    fn water_is_no_magmatic_fuel_and_drains_nothing() {
        assert_eq!(magmator_fuel_energy("minecraft:lava"), 10_000);
        assert_eq!(
            magmator_fuel_energy("minecraft:water"),
            0,
            "the data map names lava only"
        );
        let mut magmator = Magmator::new();
        assert_eq!(magmator.drain_tank("minecraft:water", 1_000), 0);
        assert_eq!(magmator.buffer, 0, "water never enters the buffer");
        assert!(magmator.wants_fluid(), "still waiting for a fuel");
        let starter = magmator_tier(0).expect("the starter tier");
        assert_eq!(magmator.tick(starter), 0, "and produces nothing");
    }

    #[test]
    fn one_bucket_of_lava_is_hundred_thousand_fe_at_the_nitro_tier() {
        // 1,000 mB in ten 100 mB drains of 10,000 FE each: 100,000 FE of
        // buffer. The starter's 20,000 FE buffer would fill and pause (the
        // previous test's case); at nitro the whole bucket burns into the
        // 40,000,000 FE buffer, 10,000 a tick.
        let nitro = magmator_tier(6).expect("the nitro tier");
        let mut magmator = Magmator::new();
        let mut tank = 1_000;
        let mut produced = 0;
        for _ in 0..100 {
            tank -= magmator.drain_tank("minecraft:lava", tank);
            produced += magmator.tick(nitro);
            if tank == 0 && magmator.buffer == 0 {
                break;
            }
        }
        assert_eq!(tank, 0, "the whole bucket drained");
        assert_eq!(magmator.buffer, 0, "and burned out");
        assert_eq!(produced, 100_000, "upstream's bucket arithmetic");
        assert_eq!(magmator.energy, 100_000, "all of it in the buffer");
    }

    #[test]
    fn a_full_energy_buffer_pauses_production_without_losing_the_buffer() {
        // Upstream: `min > 0 && energy.getEmpty() >= min` — a step that does
        // not wholly fit produces nothing that tick (not a partial step).
        let starter = magmator_tier(0).expect("the starter tier");
        let mut magmator = Magmator {
            energy: starter.capacity - 10,
            buffer: 10_000,
        };
        assert_eq!(
            magmator.tick(starter),
            0,
            "20 FE does not fit in 10 FE of room"
        );
        assert_eq!(magmator.buffer, 10_000, "the buffer is untouched");
        magmator.energy = starter.capacity - 20;
        assert_eq!(magmator.tick(starter), 20, "exactly a generation step fits");
        assert_eq!(magmator.buffer, 10_000 - 20);
    }

    #[test]
    fn every_thermo_tier_is_the_passive_generator_row() {
        // `PowahConfig.Generators.thermo_generators` is
        // `GeneratorConfig(generatorCapacity(), generatorTransfer(),
        // passiveProduction())` — the solar panels' row verbatim.
        let generations = [20, 60, 100, 200, 400, 800, 2_000];
        for (index, &expected) in generations.iter().enumerate() {
            let thermo = thermo_tier(index).expect("a thermo tier on the ladder");
            let solar = solar_tier(index).expect("the solar namesake");
            let furnator = furnator_tier(index).expect("the furnator namesake");
            assert_eq!(
                thermo.generation, expected,
                "tier {index} passive generation"
            );
            assert_eq!(
                thermo.generation, solar.generation,
                "tier {index} generation"
            );
            assert_eq!(thermo.capacity, furnator.capacity, "tier {index} capacity");
            assert_eq!(thermo.transfer, furnator.transfer, "tier {index} transfer");
        }
        assert_eq!(thermo_tier(THERMO_TIER_COUNT), None, "past the ladder");
        assert_eq!(
            THERMO_TANK_CAPACITY_MB, 4_000,
            "four buckets, upstream's tank"
        );
    }

    #[test]
    fn the_thermo_maps_carry_the_jars_values() {
        // `data_maps/fluid/fluid_coolant.json`: `#c:water` -> 0, and nothing else.
        assert_eq!(thermo_coolant_temperature("minecraft:water"), Some(0));
        assert_eq!(thermo_coolant_temperature("minecraft:lava"), None);
        assert_eq!(thermo_coolant_temperature(""), None);
        // `data_maps/fluid/heat_source.json`: `#c:lava` -> 1000, and nothing else.
        assert_eq!(thermo_heat_fluid_temperature("minecraft:lava"), 1_000);
        assert_eq!(thermo_heat_fluid_temperature("minecraft:water"), 0);
        // `data_maps/block/heat_source.json`: magma block 800, blazing crystal
        // block 2800, and nothing else (lava's heat is its fluid's, above).
        assert_eq!(thermo_heat_block_temperature("minecraft:magma_block"), 800);
        assert_eq!(
            thermo_heat_block_temperature("powah:blazing_crystal_block"),
            2_800
        );
        assert_eq!(thermo_heat_block_temperature("minecraft:lava"), 0);
        assert_eq!(thermo_heat_block_temperature("minecraft:stone"), 0);
        // `getHeatSource(BlockState)`: the greater of the block's heat and its
        // fluid's heat scaled by the fill.
        assert_eq!(
            thermo_heat("minecraft:lava", Some(("minecraft:lava", 8, 8))),
            1_000,
            "a source of lava below is heat 1000"
        );
        assert_eq!(
            thermo_heat("minecraft:lava", Some(("minecraft:lava", 4, 8))),
            500,
            "half-full flowing lava is half the heat"
        );
        assert_eq!(thermo_heat("minecraft:magma_block", None), 800);
        assert_eq!(
            thermo_heat(
                "powah:blazing_crystal_block",
                Some(("minecraft:lava", 8, 8))
            ),
            2_800,
            "the block's own heat wins the max"
        );
        assert_eq!(thermo_heat("minecraft:stone", None), 0);
    }

    #[test]
    fn water_over_lava_makes_exactly_the_generation_and_drains_one_mb_every_40_ticks() {
        let starter = thermo_tier(0).expect("the starter tier");
        let mut thermo = Thermo::new();
        let step = thermo.tick(starter, Some(0), 1_000, 1_000, 40);
        assert_eq!(
            step,
            ThermoTick {
                produced: 20,
                drained_mb: THERMO_DRAIN_MB
            },
            "water at 0C over lava at 1000 is ratio 1: exactly 20 FE, and tick 40 drains"
        );
        assert_eq!(thermo.generating, 20, "the readout's generating figure");
        assert_eq!(thermo.energy, 20);
        let step = thermo.tick(starter, Some(0), 1_000, 999, 41);
        assert_eq!(
            step,
            ThermoTick {
                produced: 20,
                drained_mb: 0
            },
            "only every fortieth tick drains"
        );
        assert_eq!(thermo.energy, 40);
        // The heat ratio scales the generation: magma (800) is 4/5, a blazing
        // crystal block (2800) is 14/5.
        let mut over_magma = Thermo::new();
        assert_eq!(
            over_magma.tick(starter, Some(0), 800, 1_000, 41).produced,
            16,
            "0.8 * 20 over magma"
        );
        let mut over_crystal = Thermo::new();
        assert_eq!(
            over_crystal
                .tick(starter, Some(0), 2_800, 1_000, 41)
                .produced,
            56,
            "2.8 * 20 over a blazing crystal block"
        );
    }

    #[test]
    fn stone_below_makes_nothing_and_reads_generating_zero() {
        let starter = thermo_tier(0).expect("the starter tier");
        let mut thermo = Thermo {
            energy: 100,
            generating: 20,
        };
        let step = thermo.tick(starter, Some(0), 0, 1_000, 40);
        assert_eq!(
            step,
            ThermoTick::default(),
            "no heat: nothing produced, nothing drained, even on a drain tick"
        );
        assert_eq!(thermo.generating, 0, "the differential reads generating 0");
        assert_eq!(thermo.energy, 100, "and gains nothing");
        // A fluid that is no coolant also generates nothing and drains nothing.
        let step = thermo.tick(starter, None, 1_000, 1_000, 40);
        assert_eq!(step, ThermoTick::default());
        assert_eq!(thermo.generating, 0);
    }

    #[test]
    fn a_full_buffer_reads_generating_zero_and_an_empty_tank_leaves_the_figure() {
        let starter = thermo_tier(0).expect("the starter tier");
        let mut thermo = Thermo {
            energy: starter.capacity,
            generating: 20,
        };
        let step = thermo.tick(starter, Some(0), 1_000, 1_000, 40);
        assert_eq!(
            step,
            ThermoTick::default(),
            "a full buffer generates nothing"
        );
        assert_eq!(thermo.generating, 0, "upstream zeroes the figure when full");
        // Upstream's `generating` is only rewritten inside its tank-non-empty
        // branch: an empty tank leaves the last figure standing (and makes
        // nothing). The port keeps that field's behaviour.
        thermo.generating = 20;
        thermo.energy = 0;
        let step = thermo.tick(starter, Some(0), 1_000, 0, 40);
        assert_eq!(step, ThermoTick::default(), "an empty tank makes nothing");
        assert_eq!(
            thermo.generating, 20,
            "the stale figure survives an empty tank, as upstream's does"
        );
    }

    #[test]
    fn every_reactor_tier_is_the_reactor_production_row() {
        // `PowahConfig.Generators.reactors` is
        // `GeneratorConfig(reactorCapacity(), reactorTransfer(), reactorProduction())`:
        // generation `baseScaling * 250`, capacity ×1000, transfer ×4.
        let generations = [250, 1_000, 2_500, 10_000, 25_000, 100_000, 500_000];
        let capacities = [
            250_000,
            1_000_000,
            2_500_000,
            10_000_000,
            25_000_000,
            100_000_000,
            500_000_000,
        ];
        let transfers = [1_000, 4_000, 10_000, 40_000, 100_000, 400_000, 2_000_000];
        for index in 0..REACTOR_TIER_COUNT {
            let tier = reactor_tier(index).expect("a reactor tier on the ladder");
            assert_eq!(
                tier.generation, generations[index],
                "tier {index} generation"
            );
            assert_eq!(tier.capacity, capacities[index], "tier {index} capacity");
            assert_eq!(tier.transfer, transfers[index], "tier {index} transfer");
            assert_eq!(tier.index, index, "tier {index} ordinal");
        }
        assert_eq!(reactor_tier(REACTOR_TIER_COUNT), None, "past the ladder");
        assert_eq!(
            REACTOR_TANK_CAPACITY_MB, 1_000,
            "one bucket, upstream's reactor tank"
        );
    }

    #[test]
    fn the_reactor_maps_carry_the_jars_rows() {
        // `data_maps/item/reactor_fuel.json` names uraninite alone.
        assert_eq!(reactor_fuel("powah:uraninite"), Some((100, 700)));
        assert_eq!(reactor_fuel("minecraft:coal"), None, "no other fuel");
        assert_eq!(
            reactor_fuel("powah:uraninite_block"),
            None,
            "the storage block is no fuel"
        );
        // `data_maps/item/solid_coolant.json`.
        assert_eq!(reactor_solid_coolant("powah:dry_ice"), (712, -32));
        assert_eq!(reactor_solid_coolant("minecraft:blue_ice"), (568, -17));
        assert_eq!(reactor_solid_coolant("minecraft:packed_ice"), (192, -8));
        assert_eq!(reactor_solid_coolant("minecraft:ice"), (48, -5));
        assert_eq!(reactor_solid_coolant("minecraft:snow_block"), (48, -3));
        assert_eq!(reactor_solid_coolant("minecraft:snowball"), (12, -3));
        assert_eq!(
            reactor_solid_coolant("minecraft:stone"),
            (0, 0),
            "an unmapped item reads upstream's default (0, 0)"
        );
        // The coolant map is slice 23's: water 0, anything else absent.
        assert_eq!(reactor_coolant_temperature("minecraft:water"), Some(0));
        assert_eq!(reactor_coolant_temperature("minecraft:lava"), None);
    }

    /// One reactor tick with a fuel slot offering `powah:uraninite` while
    /// `slot` lasts: the harness half of the glue's slot reads, counting
    /// what the tick took out of the slot.
    fn reactor_run(
        state: &mut Reactor,
        tier: ReactorTier,
        ticks: i64,
        slot: &mut i32,
        inputs: ReactorInputs,
    ) -> ReactorTick {
        let mut last = ReactorTick::default();
        for tick in 0..ticks {
            let mut offer = inputs;
            offer.entity_ticks = tick;
            offer.fuel = (*slot > 0).then_some((100, 700));
            last = state.tick(tier, offer);
            if last.fuel_taken {
                *slot -= 1;
            }
        }
        last
    }

    #[test]
    fn one_uraninite_makes_its_first_tick_exactly_14_fe() {
        // `processFuel` loads on the first tick (generating still false:
        // the gate reads the fuel ticker before the load); the second tick
        // produces `(1 - 2/1000*0.49) * (100/1000) * 250 / 1.2 / 1.4` = 14
        // (truncated), spending no fuel yet (running was false).
        let starter = reactor_tier(0).expect("the starter tier");
        let mut state = Reactor::new();
        let mut slot = 1;
        let inputs = ReactorInputs {
            entity_ticks: 0,
            ..ReactorInputs::default()
        };
        let first = state.tick(
            starter,
            ReactorInputs {
                fuel: Some((100, 700)),
                ..inputs
            },
        );
        if first.fuel_taken {
            slot -= 1;
        }
        assert!(first.fuel_taken, "the first tick loads the fuel");
        assert_eq!(first.produced, 0, "nothing is made before the load");
        assert_eq!(state.fuel, 100.0, "100 fuel-ticks aboard");
        assert_eq!(state.base_temp, 700, "uraninite's temperature");
        let second = state.tick(
            starter,
            ReactorInputs {
                entity_ticks: 1,
                ..ReactorInputs::default()
            },
        );
        assert_eq!(second.produced, 14, "the jar's second-tick figure");
        assert_eq!(state.energy, 14);
        assert_eq!(state.fuel, 100.0, "no spend while running was false");
        assert!(state.running, "and now it is running");
        assert_eq!(slot, 0, "the one item is aboard");
    }

    #[test]
    fn one_uraninite_over_501_ticks_matches_the_jar_tick_for_tick() {
        // The same run as measured off `ReactorTile`'s arithmetic: fuel
        // spends `temp/1000 * 0.49` a tick once running, the temperature
        // ramps 1 a tick toward 700, and production truncates each tick.
        let starter = reactor_tier(0).expect("the starter tier");
        let mut state = Reactor::new();
        let mut slot = 1;
        reactor_run(
            &mut state,
            starter,
            501,
            &mut slot,
            ReactorInputs::default(),
        );
        assert_eq!(slot, 0, "the one item was loaded");
        assert_eq!(state.energy, 5_017, "501 ticks of one uraninite");
        assert!(
            (state.fuel - 38.38348).abs() < 1e-6,
            "fuel left: {}",
            state.fuel
        );
        assert_eq!(state.temp, 501.0, "still ramping at one a tick");
    }

    #[test]
    fn a_fuel_stack_tops_up_to_the_cap_and_spends_exactly() {
        // With a stack in slot 1, `processFuel` adds 100 a tick until the
        // next load would pass the 1000 cap, then only as spending frees
        // room: by tick 1000 (0-based) twelve items are aboard and spent
        // from the slot, and the 100-tick window after it stored 9,330 FE
        // with no further top-up.
        let starter = reactor_tier(0).expect("the starter tier");
        let mut state = Reactor::new();
        let mut slot = 64;
        reactor_run(
            &mut state,
            starter,
            1_001,
            &mut slot,
            ReactorInputs::default(),
        );
        assert_eq!(slot, 52, "twelve items loaded by tick 1000");
        assert_eq!(state.energy, 110_569, "through tick 1000");
        assert_eq!(state.temp, 700.0, "at target temperature");
        let before = state.energy;
        let inputs = ReactorInputs {
            entity_ticks: 1_001,
            ..ReactorInputs::default()
        };
        // The window ticks run 1001..=1100 with entity_ticks continuing;
        // reactor_run restarts its own counter, so drive it by hand here.
        for tick in 1_001..1_101 {
            let mut offer = inputs;
            offer.entity_ticks = tick;
            offer.fuel = (slot > 0).then_some((100, 700));
            let step = state.tick(starter, offer);
            if step.fuel_taken {
                slot -= 1;
            }
        }
        assert_eq!(state.energy - before, 9_330, "the steady window");
        assert_eq!(slot, 52, "no top-up inside that window");
    }

    #[test]
    fn carbon_raises_production_by_removing_the_divisor() {
        // A coal's 1600 carbon-ticks (temp contribution 180) remove the
        // 1.2 divisor: through tick 600 (0-based) the run stored 87,896 FE.
        let starter = reactor_tier(0).expect("the starter tier");
        let mut state = Reactor::new();
        let mut slot = 64;
        let mut carbon_offered = true;
        for tick in 0..601 {
            let mut offer = ReactorInputs {
                entity_ticks: tick,
                fuel: (slot > 0).then_some((100, 700)),
                ..ReactorInputs::default()
            };
            if carbon_offered {
                offer.carbon_burn = 1_600;
            }
            let step = state.tick(starter, offer);
            if step.fuel_taken {
                slot -= 1;
            }
            if step.carbon_taken {
                carbon_offered = false;
            }
        }
        assert_eq!(state.energy, 87_896, "601 ticks with coal aboard");
        assert_eq!(state.carbon, 1_000.0, "carbon drains 1 a generating tick");
        assert_eq!(state.carbon_temp, 180);
    }

    #[test]
    fn packed_ice_over_water_divides_the_temperature_by_nine() {
        // Water (0C) with packed ice aboard (-8): the divisor is
        // `|0 + -8| + 1` = 9, the target 700/9, temperature settled at 77
        // (the ramp's last step below the target), and the solid drains
        // 1 per 40 generating ticks: through tick 600, 84,421 FE.
        let starter = reactor_tier(0).expect("the starter tier");
        let mut state = Reactor::new();
        let mut slot = 64;
        let mut solid_offered = true;
        for tick in 0..601 {
            let mut offer = ReactorInputs {
                entity_ticks: tick,
                fuel: (slot > 0).then_some((100, 700)),
                tank_nonempty: true,
                coolant_temperature: 0,
                ..ReactorInputs::default()
            };
            if solid_offered {
                offer.solid = (192, -8);
            }
            let step = state.tick(starter, offer);
            if step.fuel_taken {
                slot -= 1;
            }
            if step.solid_taken {
                solid_offered = false;
            }
        }
        assert_eq!(state.energy, 84_421, "601 ticks cooled by packed ice");
        assert_eq!(state.temp, 77.0, "700/9 from below");
        assert_eq!(state.solid, 177.0, "15 drains of 40 ticks spent");
    }

    #[test]
    fn a_full_buffer_pauses_production_but_fuel_still_loads() {
        // `generating` reads the full buffer first; `processFuel` runs
        // regardless, so a full reactor keeps loading its fuel slot to the
        // cap and makes nothing.
        let starter = reactor_tier(0).expect("the starter tier");
        let mut state = Reactor {
            energy: starter.capacity,
            ..Reactor::new()
        };
        let mut slot = 64;
        reactor_run(&mut state, starter, 10, &mut slot, ReactorInputs::default());
        assert_eq!(state.energy, starter.capacity, "nothing stored past full");
        assert_eq!(state.fuel, 1_000.0, "the slot still filled to the cap");
    }

    #[test]
    fn gen_mode_stops_the_tick_at_a_full_buffer_and_resumes_at_seventy_percent() {
        let starter = reactor_tier(0).expect("the starter tier");
        let fuel = ReactorInputs {
            fuel: Some((100, 700)),
            ..ReactorInputs::default()
        };
        let mut state = Reactor::new();
        state.energy = starter.capacity;
        state.gen_mode = true;
        let first = state.tick(starter, fuel);
        let second = state.tick(starter, fuel);
        assert!(
            first.fuel_taken,
            "the tick that first reads the full buffer still runs: the check lands after it"
        );
        assert!(!second.fuel_taken, "then the process block stops");
        assert!(!state.generate, "and the saved flag is off");
        // 176,000 / 250,000 = 70.4% truncates to 70: the check re-arms generation.
        state.energy = 176_000;
        let third = state.tick(starter, fuel);
        let fourth = state.tick(starter, fuel);
        assert!(!third.fuel_taken, "the tick that reads 70% is still gated");
        assert!(fourth.fuel_taken, "the one after it resumes");
        assert!(state.generate);
    }

    #[test]
    fn the_gen_mode_percentage_is_truncated_like_the_jars() {
        let starter = reactor_tier(0).expect("the starter tier");
        // `Energy.getPercent` is `(long) (subSized() * 100)`: 70.4% reads 70
        // and resumes; 72% reads 72 and stays stopped.
        for (energy, resumes) in [(176_000, true), (180_000, false)] {
            let mut state = Reactor::new();
            state.energy = energy;
            state.gen_mode = true;
            state.generate = false;
            state.check_gen_mode(starter);
            assert_eq!(state.generate, resumes, "at {energy} FE");
        }
    }

    #[test]
    fn an_empty_reactor_is_inert() {
        let starter = reactor_tier(0).expect("the starter tier");
        let mut state = Reactor::new();
        let step = state.tick(starter, ReactorInputs::default());
        assert_eq!(step, ReactorTick::default(), "nothing happens");
        assert_eq!(state, Reactor::new(), "and nothing is left behind");
    }

    #[test]
    fn the_button_rectangles_are_the_jars_widgets() {
        // `AbstractEnergyScreen.init` -> `addSideConfigButtons(0, 4)`: 5x5 buttons at
        // (176 + xOffset + 8, 4 + yOffset + 10) over the offsets
        // [(0,6),(0,-6),(0,0),(6,6),(-6,0),(6,0)] for `Direction.from3DDataValue`
        // DOWN, UP, NORTH, SOUTH, WEST, EAST; the all button at (176 + 14, 4 + 4).
        // `AbstractTileScreen.addRedstoneButton(0, 31)`: 9x8 at (176 + 2, 31 + 3).
        let centres = [
            ([186.5, 22.5], 0),
            ([186.5, 10.5], 1),
            ([186.5, 16.5], 2),
            ([192.5, 22.5], 3),
            ([180.5, 16.5], 4),
            ([192.5, 16.5], 5),
            ([192.5, 10.5], BUTTON_ALL_SIDES),
            ([182.5, 38.0], BUTTON_REDSTONE),
        ];
        for (at, id) in centres {
            assert_eq!(screen_button(at), Some(id), "the button at {at:?}");
        }
        // A hit box includes its top-left corner and excludes its far edge.
        assert_eq!(screen_button([184.0, 20.0]), Some(0));
        assert_eq!(screen_button([189.0, 20.0]), None, "5 px wide: 184..189");
        assert_eq!(screen_button([184.0, 25.0]), None, "5 px tall: 20..25");
        assert_eq!(screen_button([178.0, 34.0]), Some(BUTTON_REDSTONE));
        assert_eq!(screen_button([186.9, 34.0]), Some(BUTTON_REDSTONE));
        assert_eq!(screen_button([187.0, 34.0]), None, "9 px wide: 178..187");
        assert_eq!(screen_button([187.0, 42.0]), None, "8 px tall: 34..42");
        assert_eq!(
            screen_button([4.0, 4.0]),
            None,
            "the charge slot is not a button"
        );
        assert_eq!(screen_button([0.0, 0.0]), None);
    }

    #[test]
    fn the_gen_mode_widget_is_an_8_by_8_rectangle_outside_the_panel() {
        // `ReactorScreen.init`: `new IconButton(leftPos - 11, topPos + 10, ...)`
        // over an 8 x 8 texture (`Textures.REACTOR_GEN_MODE_OFF/ON`).
        assert_eq!(gen_mode_button([-11.0, 10.0]), Some(BUTTON_GEN_MODE));
        assert_eq!(
            gen_mode_button([-7.0, 14.0]),
            Some(BUTTON_GEN_MODE),
            "centre"
        );
        assert_eq!(gen_mode_button([-3.1, 17.9]), Some(BUTTON_GEN_MODE));
        assert_eq!(gen_mode_button([-3.0, 14.0]), None, "8 px wide: -11..-3");
        assert_eq!(gen_mode_button([-7.0, 18.0]), None, "8 px tall: 10..18");
        assert_eq!(
            gen_mode_button([178.0, 34.0]),
            None,
            "not the redstone button"
        );
        assert_eq!(
            screen_button([-7.0, 14.0]),
            None,
            "the standard table has no widget there"
        );
    }

    #[test]
    fn the_channel_buttons_are_the_jars_row_of_icon_buttons() {
        // `EnderCellScreen.init`: `new IconButton(leftPos + 5 + i * 14,
        // topPos + 55, ...)` for `i in 0..getMaxChannels()`; the
        // `Textures.ENDER_CELL_BTN_0/1` textures are 12 x 12.
        assert_eq!(
            channel_button([5.0, 55.0], 2),
            Some(BUTTON_CHANNEL_FIRST),
            "the top-left corner is inside"
        );
        assert_eq!(channel_button([16.9, 66.9], 2), Some(BUTTON_CHANNEL_FIRST));
        assert_eq!(channel_button([17.0, 61.0], 2), None, "12 px wide: 5..17");
        assert_eq!(
            channel_button([19.0, 61.0], 2),
            Some(BUTTON_CHANNEL_FIRST + 1),
            "the next starts 14 px later"
        );
        assert_eq!(channel_button([31.0, 61.0], 2), None);
        assert_eq!(channel_button([11.0, 54.9], 2), None);
        assert_eq!(channel_button([11.0, 67.0], 2), None, "12 px tall: 55..67");
        assert_eq!(
            channel_button([11.0, 61.0], 1),
            Some(BUTTON_CHANNEL_FIRST),
            "a starter cell draws one button"
        );
        assert_eq!(channel_button([25.0, 61.0], 1), None, "no second");
        assert_eq!(
            channel_button([160.0, 61.0], MAX_CHANNELS),
            Some(BUTTON_CHANNEL_FIRST + 11),
            "the nitro cell's twelfth button: 5 + 11 * 14 = 159"
        );
        assert_eq!(
            channel_button([11.0, 61.0], 0),
            None,
            "a tier with no channel answers none"
        );
    }

    #[test]
    fn a_channel_button_is_clamped_to_the_tiers_own_offering() {
        // `SetChannelPacket` sets `RangedInt(12)`; the screen only draws
        // `getMaxChannels()` buttons, and this port clamps like `/powah channel`.
        assert_eq!(channel_press(BUTTON_CHANNEL_FIRST, 1), Some(0));
        assert_eq!(channel_press(BUTTON_CHANNEL_FIRST + 1, 2), Some(1));
        assert_eq!(
            channel_press(BUTTON_CHANNEL_FIRST + 11, MAX_CHANNELS),
            Some(11)
        );
        assert_eq!(
            channel_press(BUTTON_CHANNEL_FIRST + 5, 2),
            Some(1),
            "a basic cell offers 0 and 1"
        );
        assert_eq!(
            channel_press(BUTTON_CHANNEL_FIRST - 1, 2),
            None,
            "the redstone widget is not a channel"
        );
        assert_eq!(
            channel_press(BUTTON_CHANNEL_FIRST + MAX_CHANNELS, MAX_CHANNELS),
            None
        );
    }

    #[test]
    fn the_all_button_cycles_every_face_only_when_they_agree() {
        assert_eq!(
            next_all_sides([TransferType::All; 6], TransferType::All, [true; 6]),
            [TransferType::Extract; 6],
            "all equal: every face advances"
        );
        assert_eq!(
            next_all_sides([TransferType::Extract; 6], TransferType::All, [true; 6]),
            [TransferType::Receive; 6]
        );
        // A mixed set goes back to ALL, upstream's `nextTypeAll` else branch.
        let mixed = [
            TransferType::All,
            TransferType::Extract,
            TransferType::All,
            TransferType::All,
            TransferType::All,
            TransferType::All,
        ];
        assert_eq!(
            next_all_sides(mixed, TransferType::All, [true; 6]),
            [TransferType::All; 6]
        );
        // A give-only machine toggles its own type and NONE.
        assert_eq!(
            next_all_sides([TransferType::Extract; 6], TransferType::Extract, [true; 6]),
            [TransferType::None; 6]
        );
        // A solar panel presents only its bottom face: one face always agrees
        // with itself, and the five it cannot present keep what they hold.
        let solar = [true, false, false, false, false, false];
        let fresh = default_sides(TransferType::Extract, solar);
        assert_eq!(
            next_all_sides(fresh, TransferType::Extract, solar),
            [
                TransferType::None,
                TransferType::None,
                TransferType::None,
                TransferType::None,
                TransferType::None,
                TransferType::None,
            ],
            "the one present face advances, the absent ones keep NONE"
        );
        assert_eq!(
            next_all_sides([TransferType::Extract; 6], TransferType::Extract, solar),
            [
                TransferType::None,
                TransferType::Extract,
                TransferType::Extract,
                TransferType::Extract,
                TransferType::Extract,
                TransferType::Extract,
            ],
            "only the present face is written, though the others hold EXTRACT"
        );
    }

    #[test]
    fn a_button_press_names_what_it_changes() {
        let default = TransferType::All;
        let sides = [TransferType::All; 6];
        let all_faces = [true; 6];
        assert_eq!(
            button_press(
                BUTTON_REDSTONE,
                RedstoneMode::Ignore,
                sides,
                default,
                all_faces
            ),
            Some(ButtonPress::Redstone(RedstoneMode::On))
        );
        assert_eq!(
            button_press(
                BUTTON_REDSTONE,
                RedstoneMode::Off,
                sides,
                default,
                all_faces
            ),
            Some(ButtonPress::Redstone(RedstoneMode::Ignore))
        );
        assert_eq!(
            button_press(0, RedstoneMode::Ignore, sides, default, all_faces),
            Some(ButtonPress::Sides([
                TransferType::Extract,
                TransferType::All,
                TransferType::All,
                TransferType::All,
                TransferType::All,
                TransferType::All,
            ])),
            "the down face advances alone"
        );
        assert_eq!(
            button_press(
                BUTTON_ALL_SIDES,
                RedstoneMode::Ignore,
                sides,
                default,
                all_faces
            ),
            Some(ButtonPress::Sides([TransferType::Extract; 6]))
        );
        assert_eq!(
            button_press(8, RedstoneMode::Ignore, sides, default, all_faces),
            None,
            "no widget owns id 8"
        );
        assert_eq!(
            button_press(-1, RedstoneMode::Ignore, sides, default, all_faces),
            None
        );
        // The solar's one face: a press on UP is refused, DOWN is not.
        let solar = [true, false, false, false, false, false];
        assert_eq!(
            button_press(1, RedstoneMode::Ignore, sides, TransferType::Extract, solar),
            None,
            "`SideConfig.setType` refuses a face the solar does not present"
        );
        assert_eq!(
            button_press(0, RedstoneMode::Ignore, sides, TransferType::Extract, solar),
            Some(ButtonPress::Sides([
                TransferType::None,
                TransferType::All,
                TransferType::All,
                TransferType::All,
                TransferType::All,
                TransferType::All,
            ])),
            "the down face toggles EXTRACT -> NONE, the rest are left as they were"
        );
    }

    #[test]
    fn the_cell_gauge_is_the_jars_139_columns_scaled_by_the_buffer_fraction() {
        // `Energy.subSized()` x `Textures.ENERGY_CELL_GAUGE`'s 139 columns, truncated.
        assert_eq!(gauge_columns(0, 1_000_000), 0);
        assert_eq!(
            gauge_columns(500_000, 1_000_000),
            69,
            "half of 139 is 69.5, which the artefact's int cast truncates to 69"
        );
        assert_eq!(gauge_columns(250_000, 1_000_000), 34);
        assert_eq!(gauge_columns(1_000_000, 1_000_000), CELL_GAUGE_WIDTH);
        assert_eq!(
            gauge_columns(2_000_000, 1_000_000),
            CELL_GAUGE_WIDTH,
            "a buffer over capacity is full, never wider than the texture"
        );
        assert_eq!(gauge_columns(999_999, 1_000_000), 138);
        // A sliver below one column draws none.
        assert_eq!(gauge_columns(1_234, 1_000_000), 0);
        assert_eq!(gauge_columns(-5, 1_000_000), 0);
        assert_eq!(
            gauge_columns(500_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
        // The nitro tier uses the same width at its own capacity.
        assert_eq!(gauge_columns(1_000_000_000, 2_000_000_000), 69);
    }

    #[test]
    fn the_jars_num_format_truncates_to_one_decimal_under_a_suffix() {
        // `Util.numFormat`: k, M, B, T, P, E; one decimal only under 100 units.
        assert_eq!(num_format(0), "0");
        assert_eq!(num_format(999), "999");
        assert_eq!(num_format(1_000), "1k");
        assert_eq!(
            num_format(1_050),
            "1k",
            "1050/100 = 10.5 truncates to 10 -> 1k, not 1.1k"
        );
        assert_eq!(num_format(1_500), "1.5k");
        assert_eq!(num_format(12_345), "12k");
        assert_eq!(num_format(500_000), "500k");
        assert_eq!(num_format(999_999), "999k");
        assert_eq!(num_format(1_000_000), "1M");
        assert_eq!(num_format(2_000_000_000), "2B");
        // The creative cell's transfer.
        assert_eq!(num_format(2_147_483_647), "2.1B");
        assert_eq!(num_format(-1_500), "-1.5k");
        assert_eq!(
            num_format(i64::MIN),
            num_format(i64::MIN + 1),
            "the artefact's own guard against negating MIN"
        );
    }

    #[test]
    fn the_jars_add_commas_groups_by_three() {
        // `Util.addCommas`, `NumberFormat.getInstance(Locale.ROOT)`.
        assert_eq!(add_commas(0), "0");
        assert_eq!(add_commas(999), "999");
        assert_eq!(add_commas(1_000), "1,000");
        assert_eq!(add_commas(500_000), "500,000");
        assert_eq!(add_commas(2_000_000_000), "2,000,000,000");
        assert_eq!(add_commas(-1_234_567), "-1,234,567");
        assert_eq!(add_commas(i64::MIN), "-9,223,372,036,854,775,808");
    }

    #[test]
    fn the_cell_screens_two_lines_are_the_jars_text() {
        assert_eq!(cell_stored_line(500_000, 1_000_000, false), "500,000/1M FE");
        assert_eq!(cell_stored_line(0, 1_000_000, false), "0/1M FE");
        assert_eq!(
            cell_stored_line(1_000_000, 1_000_000, true),
            UNLIMITED_TEXT,
            "the creative cell says so instead of a number"
        );
        assert_eq!(cell_transfer_line(1_000), "1k FE/t");
        assert_eq!(cell_transfer_line(2_147_483_647), "2.1B FE/t");
    }

    #[test]
    fn the_cell_data_slots_survive_the_shorts_the_wire_carries() {
        // A menu data slot crosses the wire as a short (`ContainerSetData`), so
        // the wide FE values ride as low/high pairs and read back exactly.
        for (stored, capacity, transfer) in [
            (0_i64, 1_000_000_i64, 1_000_i64),
            (500_000, 1_000_000, 1_000),
            (2_000_000_000, 2_000_000_000, 2_000_000_000),
            (i32::MAX as i64, i32::MAX as i64, i32::MAX as i64),
        ] {
            let data = cell_data(stored, capacity, transfer);
            assert_eq!(
                cell_data_values(&data),
                (stored, capacity, transfer),
                "{stored}/{capacity} {transfer}"
            );
            for value in data {
                assert!(
                    (-32_768..=32_767).contains(&value),
                    "slot {value} is not a short"
                );
            }
        }
        assert_eq!(cell_data_values(&[]), (0, 0, 0), "a missing slot reads 0");
        // 500,000 is 7 high and -24,288 low: the wire's short is signed.
        assert_eq!(cell_data(500_000, 1_000_000, 1_000)[0], -24_288);
        assert_eq!(cell_data(500_000, 1_000_000, 1_000)[1], 7);
    }

    #[test]
    fn the_furnators_gauges_fill_from_the_bottom() {
        // `Texture.drawScalableH`: `(int)(subSized * height)` rows, from the bottom.
        assert_eq!(
            gauge_rows(5_000, 20_000, FURNATOR_GAUGE_HEIGHT),
            9,
            "the brief's (int)(0.25 * 39) = 9"
        );
        assert_eq!(gauge_rows(0, 20_000, FURNATOR_GAUGE_HEIGHT), 0);
        assert_eq!(
            gauge_rows(20_000, 20_000, FURNATOR_GAUGE_HEIGHT),
            FURNATOR_GAUGE_HEIGHT,
            "a full buffer fills the whole gauge"
        );
        assert_eq!(
            gauge_rows(40_000, 20_000, FURNATOR_GAUGE_HEIGHT),
            FURNATOR_GAUGE_HEIGHT,
            "a buffer over capacity is full, never taller than the texture"
        );
        assert_eq!(gauge_rows(-5, 20_000, FURNATOR_GAUGE_HEIGHT), 0);
        assert_eq!(
            gauge_rows(5_000, 0, FURNATOR_GAUGE_HEIGHT),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
        // The truncation edge: 20,000 * 10 / 39 is 5,128.2...
        assert_eq!(gauge_rows(5_127, 20_000, 39), 9);
        assert_eq!(gauge_rows(5_129, 20_000, 39), 10);
        // The carbon gauge: 16 rows over a coal's 48,000.
        assert_eq!(gauge_rows(24_000, 48_000, FURNATOR_CARBON_HEIGHT), 8);
        assert_eq!(
            gauge_rows(48_000, 48_000, FURNATOR_CARBON_HEIGHT),
            FURNATOR_CARBON_HEIGHT
        );
        assert_eq!(gauge_rows(1_000, 48_000, FURNATOR_CARBON_HEIGHT), 0);
    }

    #[test]
    fn the_dischargers_gauge_is_the_jars_164_columns_scaled_by_the_buffer_fraction() {
        // `Energy.subSized()` x `Textures.DISCHARGER_GAUGE`'s 164 columns, truncated.
        assert_eq!(discharger_gauge_columns(0, 1_000_000), 0);
        assert_eq!(
            discharger_gauge_columns(500_000, 1_000_000),
            82,
            "the brief's (int)(0.5 * 164) = 82"
        );
        assert_eq!(discharger_gauge_columns(250_000, 1_000_000), 41);
        assert_eq!(
            discharger_gauge_columns(1_000_000, 1_000_000),
            DISCHARGER_GAUGE_WIDTH
        );
        assert_eq!(
            discharger_gauge_columns(2_000_000, 1_000_000),
            DISCHARGER_GAUGE_WIDTH,
            "a buffer over capacity is full, never wider than the texture"
        );
        assert_eq!(discharger_gauge_columns(999_999, 1_000_000), 163);
        // A sliver below one column draws none.
        assert_eq!(discharger_gauge_columns(1_234, 1_000_000), 0);
        assert_eq!(discharger_gauge_columns(-5, 1_000_000), 0);
        assert_eq!(
            discharger_gauge_columns(500_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
    }

    #[test]
    fn the_dischargers_two_lines_are_the_jars_text() {
        assert_eq!(
            discharger_lines(500_000, 1_000_000, 1_000),
            ("500,000/1M FE".to_owned(), "1k FE/t".to_owned()),
            "the brief's exact lines at 500,000/1M FE and 1k FE/t"
        );
        assert_eq!(
            discharger_lines(0, 1_000_000, 2_147_483_647),
            ("0/1M FE".to_owned(), "2.1B FE/t".to_owned())
        );
    }

    #[test]
    fn the_hoppers_gauge_is_the_jars_164_columns_scaled_by_the_buffer_fraction() {
        // `Energy.subSized()` x `Textures.WIDE_ENERGY_GAUGE`'s 164 columns, truncated.
        assert_eq!(hopper_gauge_columns(0, 1_000_000), 0);
        assert_eq!(
            hopper_gauge_columns(500_000, 1_000_000),
            82,
            "the brief's (int)(0.5 * 164) = 82"
        );
        assert_eq!(hopper_gauge_columns(250_000, 1_000_000), 41);
        assert_eq!(
            hopper_gauge_columns(1_000_000, 1_000_000),
            HOPPER_GAUGE_WIDTH
        );
        assert_eq!(
            hopper_gauge_columns(2_000_000, 1_000_000),
            HOPPER_GAUGE_WIDTH,
            "a buffer over capacity is full, never wider than the texture"
        );
        assert_eq!(hopper_gauge_columns(999_999, 1_000_000), 163);
        // A sliver below one column draws none.
        assert_eq!(hopper_gauge_columns(1_234, 1_000_000), 0);
        assert_eq!(hopper_gauge_columns(-5, 1_000_000), 0);
        assert_eq!(
            hopper_gauge_columns(500_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
    }

    #[test]
    fn the_hoppers_two_lines_are_the_jars_text() {
        assert_eq!(
            hopper_lines(500_000, 1_000_000, 1_000),
            ("500,000/1M FE".to_owned(), "1k FE/t".to_owned()),
            "the brief's exact lines at 500,000/1M FE and 1k FE/t"
        );
        assert_eq!(
            hopper_lines(0, 1_000_000, 2_147_483_647),
            ("0/1M FE".to_owned(), "2.1B FE/t".to_owned())
        );
    }

    #[test]
    fn the_solars_gauge_is_the_jars_164_columns_scaled_by_the_buffer_fraction() {
        // `Energy.subSized()` x `Textures.WIDE_ENERGY_GAUGE`'s 164 columns, truncated.
        // A starter solar panel is a generator: 20,000 FE capacity, so half is 10,000.
        assert_eq!(solar_gauge_columns(0, 20_000), 0);
        assert_eq!(
            solar_gauge_columns(10_000, 20_000),
            82,
            "a half-full starter solar panel: (int)(0.5 * 164) = 82"
        );
        assert_eq!(solar_gauge_columns(5_000, 20_000), 41);
        assert_eq!(solar_gauge_columns(20_000, 20_000), SOLAR_GAUGE_WIDTH);
        assert_eq!(
            solar_gauge_columns(40_000, 20_000),
            SOLAR_GAUGE_WIDTH,
            "a buffer over capacity is full, never wider than the texture"
        );
        assert_eq!(solar_gauge_columns(19_999, 20_000), 163);
        // A sliver below one column draws none.
        assert_eq!(solar_gauge_columns(121, 20_000), 0);
        assert_eq!(solar_gauge_columns(-5, 20_000), 0);
        assert_eq!(
            solar_gauge_columns(10_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
    }

    #[test]
    fn the_solars_two_lines_are_the_jars_text() {
        assert_eq!(
            solar_lines(10_000, 20_000, 80),
            ("10,000/20k FE".to_owned(), "80 FE/t".to_owned()),
            "a half-full starter solar panel's exact lines"
        );
        assert_eq!(
            solar_lines(0, 20_000, 2_147_483_647),
            ("0/20k FE".to_owned(), "2.1B FE/t".to_owned())
        );
    }

    #[test]
    fn the_furnator_screens_data_slots_are_the_short_pairs() {
        // The same wire contract as the cell's: a data slot is a short, so
        // stored/capacity/extract/carbon/carbon-max ride as low/high pairs.
        for (stored, capacity, extract, carbon, carbon_max) in [
            (0_i64, 20_000_i64, 80_i64, 0_i64, 0_i64),
            (5_000, 20_000, 80, 47_480, 48_000),
            (40_000_000, 40_000_000, 160_000, 600_000, 600_000),
            (
                i32::MAX as i64,
                i32::MAX as i64,
                i32::MAX as i64,
                i32::MAX as i64,
                i32::MAX as i64,
            ),
        ] {
            let data = furnator_data(stored, capacity, extract, carbon, carbon_max);
            assert_eq!(
                furnator_data_values(&data),
                (stored, capacity, extract, carbon, carbon_max),
                "{stored}/{capacity} extract {extract} carbon {carbon}/{carbon_max}"
            );
            for value in data {
                assert!(
                    (-32_768..=32_767).contains(&value),
                    "slot {value} is not a short"
                );
            }
        }
        assert_eq!(
            furnator_data_values(&[]),
            (0, 0, 0, 0, 0),
            "a missing slot reads 0"
        );
    }

    #[test]
    fn the_furnator_tooltips_are_the_jars_lines() {
        // `FurnatorScreen.renderTooltip`: the FE gauge's three lines, the carbon
        // gauge's one, each inside its texture's `isMouseOver` rectangle.
        let fe = vec![
            "Stored: 5,000/20k FE".to_owned(),
            "Generates: 20 FE/t".to_owned(),
            "Max Extract: 80 FE/t".to_owned(),
        ];
        assert_eq!(furnator_tooltip([5.0, 5.0], 5_000, 20_000, 20, 80), fe);
        assert_eq!(
            furnator_tooltip([18.0, 43.0], 5_000, 20_000, 20, 80),
            fe,
            "the rectangle is x <= mouse < x + width"
        );
        assert_eq!(
            furnator_tooltip([19.0, 5.0], 5_000, 20_000, 20, 80),
            Vec::<String>::new(),
            "the right edge is exclusive"
        );
        assert_eq!(
            furnator_tooltip([110.0, 18.0], 5_000, 20_000, 20, 80),
            vec!["Carbon".to_owned()]
        );
        assert_eq!(
            furnator_tooltip([114.0, 18.0], 5_000, 20_000, 20, 80),
            Vec::<String>::new(),
            "the carbon gauge is 4 wide"
        );
        assert_eq!(
            furnator_tooltip([80.0, 80.0], 5_000, 20_000, 20, 80),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_furnators_carbon_max_is_the_loaded_fuels_ticker() {
        // `FurnatorTile`: `carbon.setAll(burnTime * energy_per_fuel_tick)` on
        // refuel, `carbon.back(toProduce)` while burning, `setAll(0)` when spent.
        let mut furnator = Furnator::new();
        assert!(furnator.load_fuel(1_600), "one coal is 48,000 carbon");
        assert_eq!((furnator.carbon, furnator.carbon_max), (48_000, 48_000));
        furnator.tick(starter_furnator());
        assert_eq!(
            furnator.carbon_max, 48_000,
            "burning lowers the ticks, not the max"
        );
        // Burn the rest out: the jar's `setAll(0)` empties the max too.
        furnator.carbon = 10;
        furnator.tick(starter_furnator());
        assert_eq!((furnator.carbon, furnator.carbon_max), (0, 0));
        // A shorter fuel after it resets both.
        assert!(furnator.load_fuel(300), "a plank is 9,000 carbon");
        assert_eq!((furnator.carbon, furnator.carbon_max), (9_000, 9_000));
    }

    #[test]
    fn the_thermos_gauges_fill_from_the_bottom() {
        // `Texture.drawScalableH`: `(int)(subSized * height)` rows, from the bottom.
        assert_eq!(
            thermo_gauge_rows(10_000, 20_000),
            19,
            "the brief's (int)(0.5 * 39) = 19"
        );
        assert_eq!(thermo_gauge_rows(0, 20_000), 0);
        assert_eq!(
            thermo_gauge_rows(20_000, 20_000),
            THERMO_GAUGE_HEIGHT,
            "a full buffer fills the whole gauge"
        );
        assert_eq!(
            thermo_gauge_rows(40_000, 20_000),
            THERMO_GAUGE_HEIGHT,
            "a buffer over capacity is full, never taller than the texture"
        );
        assert_eq!(thermo_gauge_rows(-5, 20_000), 0);
        assert_eq!(
            thermo_gauge_rows(10_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
        // The coolant area: 65 rows over the tank's 4,000 mB.
        assert_eq!(
            thermo_tank_rows(1_000),
            16,
            "a quarter tank is (int)(0.25 * 65) = 16 rows"
        );
        assert_eq!(thermo_tank_rows(2_000), 32);
        assert_eq!(thermo_tank_rows(4_000), THERMO_TANK_HEIGHT);
        assert_eq!(thermo_tank_rows(0), 0);
    }

    #[test]
    fn the_thermos_percent_is_the_jars_integer_division() {
        // `ThermoScreen.drawBackground`: `(100 * generating) / getGeneration()`.
        assert_eq!(thermo_percent(20, 20), 100);
        assert_eq!(
            thermo_percent(16, 20),
            80,
            "a magma block's 800 heat is 16 of 20 FE/t"
        );
        assert_eq!(thermo_percent(1, 20), 5, "integer division truncates");
        assert_eq!(thermo_percent(0, 20), 0);
        assert_eq!(
            thermo_percent(20, 0),
            0,
            "no generation is 0 %, not a division by zero"
        );
        assert_eq!(thermo_percent_line(16, 20), "80% (16 FE/t)");
        assert_eq!(thermo_percent_line(20, 20), "100% (20 FE/t)");
        assert_eq!(thermo_percent_line(0, 0), "0% (0 FE/t)");
    }

    #[test]
    fn the_thermo_screens_data_slots_are_the_short_pairs() {
        // The same wire contract as the cell's: a data slot is a short, so
        // stored/capacity/generating/coolant ride as low/high pairs.
        for (stored, capacity, generating, coolant) in [
            (0_i64, 20_000_i64, 0_i64, 0_i64),
            (10_000, 20_000, 16, 1_000),
            (40_000_000, 40_000_000, 2_000_000, 4_000),
            (
                i32::MAX as i64,
                i32::MAX as i64,
                i32::MAX as i64,
                i32::MAX as i64,
            ),
        ] {
            let data = thermo_data(stored, capacity, generating, coolant);
            assert_eq!(
                thermo_data_values(&data),
                (stored, capacity, generating, coolant),
                "{stored}/{capacity} generating {generating} coolant {coolant}"
            );
            for value in data {
                assert!(
                    (-32_768..=32_767).contains(&value),
                    "slot {value} is not a short"
                );
            }
        }
        assert_eq!(
            thermo_data_values(&[]),
            (0, 0, 0, 0),
            "a missing slot reads 0"
        );
    }

    #[test]
    fn the_magmators_gauges_fill_from_the_bottom() {
        // `Texture.drawScalableH` over FURNATOR_GAUGE: `(int)(subSized * 39)`.
        assert_eq!(
            magmator_gauge_rows(5_000, 20_000),
            9,
            "the brief's (int)(0.25 * 39) = 9"
        );
        assert_eq!(magmator_gauge_rows(0, 20_000), 0);
        assert_eq!(
            magmator_gauge_rows(20_000, 20_000),
            MAGMATOR_GAUGE_HEIGHT,
            "a full buffer fills the whole gauge"
        );
        assert_eq!(magmator_gauge_rows(-5, 20_000), 0);
        assert_eq!(
            magmator_gauge_rows(5_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
        // The lava area: 65 rows over the tank's 4,000 mB (`Draw.gaugeV`).
        assert_eq!(
            magmator_tank_rows(1_000),
            16,
            "a quarter tank is (int)(0.25 * 65) = 16 rows"
        );
        assert_eq!(magmator_tank_rows(900), 14);
        assert_eq!(magmator_tank_rows(4_000), MAGMATOR_TANK_HEIGHT);
        assert_eq!(magmator_tank_rows(0), 0);
    }

    #[test]
    fn the_magmator_screens_data_slots_are_the_short_pairs() {
        // The same wire contract as the thermo's: a data slot is a short, so
        // stored/capacity/tank/buffer ride as low/high pairs.
        for (stored, capacity, tank, buffer) in [
            (0_i64, 20_000_i64, 0_i64, 0_i64),
            (5_000, 20_000, 900, 9_800),
            (40_000_000, 40_000_000, 4_000, 10_000),
            (
                i32::MAX as i64,
                i32::MAX as i64,
                i32::MAX as i64,
                i32::MAX as i64,
            ),
        ] {
            let data = magmator_data(stored, capacity, tank, buffer);
            assert_eq!(
                magmator_data_values(&data),
                (stored, capacity, tank, buffer),
                "{stored}/{capacity} tank {tank} buffer {buffer}"
            );
            for value in data {
                assert!(
                    (-32_768..=32_767).contains(&value),
                    "slot {value} is not a short"
                );
            }
        }
        assert_eq!(
            magmator_data_values(&[]),
            (0, 0, 0, 0),
            "a missing slot reads 0"
        );
    }

    #[test]
    fn the_transmitters_gauge_is_the_jars_139_columns_scaled_by_the_buffer_fraction() {
        // `Texture.drawScalableW` over PLAYER_TRANSMITTER_GAUGE: `(int)(subSized * 139)`.
        // A starter transmitter is a 1,000,000 FE battery, so half is 500,000 FE.
        assert_eq!(
            transmitter_gauge_columns(500_000, 1_000_000),
            69,
            "half is (int)(0.5 * 139) = 69"
        );
        assert_eq!(transmitter_gauge_columns(0, 1_000_000), 0);
        assert_eq!(
            transmitter_gauge_columns(1_000_000, 1_000_000),
            TRANSMITTER_GAUGE_WIDTH,
            "a full buffer fills the whole gauge"
        );
        assert_eq!(
            transmitter_gauge_columns(2_000_000, 1_000_000),
            TRANSMITTER_GAUGE_WIDTH,
            "a doctored buffer above capacity is a full gauge, not an overflow"
        );
        assert_eq!(
            transmitter_gauge_columns(999_999, 1_000_000),
            138,
            "one FE short is one column short"
        );
        assert_eq!(transmitter_gauge_columns(1_234, 1_000_000), 0);
        assert_eq!(transmitter_gauge_columns(-5, 1_000_000), 0);
        assert_eq!(
            transmitter_gauge_columns(500_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
    }

    #[test]
    fn the_transmitters_two_lines_are_the_jars_text() {
        // `drawForeground`: `addCommas(stored)/numFormat(capacity) FE` and
        // `numFormat(maxExtract) FE/t`; a starter transmitter gives 1,000 FE/t a side.
        assert_eq!(
            transmitter_lines(500_000, 1_000_000, 1_000),
            ("500,000/1M FE".to_owned(), "1k FE/t".to_owned())
        );
        assert_eq!(
            transmitter_lines(0, 1_000_000, 1_000),
            ("0/1M FE".to_owned(), "1k FE/t".to_owned())
        );
        assert_eq!(
            transmitter_lines(999_999, 1_000_000, 1_000),
            ("999,999/1M FE".to_owned(), "1k FE/t".to_owned())
        );
        // A nitro transmitter: 2G FE capacity, 2,000,000 FE/t a side.
        assert_eq!(
            transmitter_lines(1_000_000_000, 2_000_000_000, 2_000_000),
            ("1,000,000,000/2B FE".to_owned(), "2M FE/t".to_owned())
        );
    }

    #[test]
    fn the_transmitter_screens_data_slots_are_the_short_pairs_and_the_card_flag() {
        // A menu data slot crosses the wire as a short: stored/capacity/max extract
        // ride as low/high pairs, and the card-present flag is the seventh slot.
        for (stored, capacity, max_extract) in [
            (0_i64, 1_000_000_i64, 1_000_i64),
            (500_000, 1_000_000, 1_000),
            (2_000_000_000, 2_000_000_000, 2_000_000),
        ] {
            for card in [false, true] {
                let data = transmitter_data(stored, capacity, max_extract, card);
                assert_eq!(data.len(), TRANSMITTER_DATA_SLOTS);
                assert_eq!(
                    transmitter_data_values(&data),
                    (stored, capacity, max_extract, card),
                    "{stored}/{capacity} extract {max_extract} card {card}"
                );
                for value in &data[..6] {
                    assert!(
                        (-32_768..=32_767).contains(value),
                        "slot {value} is not a short"
                    );
                }
                assert_eq!(data[6], i32::from(card), "the card flag is one slot");
            }
        }
        assert_eq!(
            transmitter_data_values(&[]),
            (0, 0, 0, false),
            "a missing slot reads 0, and no card"
        );
    }

    #[test]
    fn the_ender_cells_gauge_is_the_jars_139_columns_scaled_by_the_channel_fraction() {
        // `Texture.drawScalableW` over ENDER_CELL_GAUGE: `(int)(subSized * 139)`.
        // A channel at half its capacity draws half the gauge whatever the capacity is.
        assert_eq!(
            ender_cell_gauge_columns(2_500_000, 5_000_000),
            69,
            "half is (int)(0.5 * 139) = 69"
        );
        assert_eq!(ender_cell_gauge_columns(0, 5_000_000), 0);
        assert_eq!(
            ender_cell_gauge_columns(5_000_000, 5_000_000),
            ENDER_CELL_GAUGE_WIDTH,
            "a full channel fills the whole gauge"
        );
        assert_eq!(
            ender_cell_gauge_columns(9_999_999, 5_000_000),
            ENDER_CELL_GAUGE_WIDTH,
            "a doctored channel above capacity is a full gauge, not an overflow"
        );
        assert_eq!(
            ender_cell_gauge_columns(4_999_999, 5_000_000),
            138,
            "one FE short is one column short"
        );
        assert_eq!(ender_cell_gauge_columns(1_234, 5_000_000), 0);
        assert_eq!(ender_cell_gauge_columns(-5, 5_000_000), 0);
        assert_eq!(
            ender_cell_gauge_columns(500_000, 0),
            0,
            "no capacity is an empty gauge, not a division by zero"
        );
    }

    #[test]
    fn the_ender_cells_two_lines_are_the_jars_text() {
        // `drawForeground`: `addCommas(stored)/numFormat(capacity) FE` and
        // `numFormat(maxExtract) FE/t`; a starter ender cell moves 1,000 FE/t a side.
        assert_eq!(
            ender_cell_lines(2_500_000, 5_000_000, 1_000),
            ("2,500,000/5M FE".to_owned(), "1k FE/t".to_owned())
        );
        assert_eq!(
            ender_cell_lines(0, 0, 1_000),
            ("0/0 FE".to_owned(), "1k FE/t".to_owned()),
            "a fresh channel draws 0/0 with its transfer"
        );
        assert_eq!(
            ender_cell_lines(0, 4_000_000, 4_000),
            ("0/4M FE".to_owned(), "4k FE/t".to_owned())
        );
        // A nitro ender cell: 2G FE of channel capacity, 2,000,000 FE/t a side.
        assert_eq!(
            ender_cell_lines(1_000_000_000, 2_000_000_000, 2_000_000),
            ("1,000,000,000/2B FE".to_owned(), "2M FE/t".to_owned())
        );
    }

    #[test]
    fn the_ender_cell_screens_data_slots_are_the_channel_and_its_transfer() {
        // A menu data slot crosses the wire as a short: stored, capacity and max
        // extract ride as low/high pairs, read back by the screen's own helpers.
        for (stored, capacity, max_extract) in [
            (0_i64, 0_i64, 1_000_i64),
            (2_500_000, 5_000_000, 1_000),
            (2_000_000_000, 2_000_000_000, 2_000_000),
        ] {
            let data = ender_cell_data(stored, capacity, max_extract);
            assert_eq!(data.len(), ENDER_CELL_DATA_SLOTS);
            assert_eq!(
                ender_cell_data_values(&data),
                (stored, capacity, max_extract),
                "{stored}/{capacity} extract {max_extract}"
            );
            for value in data {
                assert!(
                    (-32_768..=32_767).contains(&value),
                    "slot {value} is not a short"
                );
            }
        }
        assert_eq!(
            ender_cell_data_values(&[]),
            (0, 0, 0),
            "a missing slot reads 0"
        );
    }

    #[test]
    fn the_reactors_six_gauges_crop_their_regions_by_their_fractions() {
        // `ReactorScreen.drawBackground` draws each gauge with
        // `Texture.drawScalableH`: `(int) (subSized() * height)` rows, from the
        // bottom.
        let values = ReactorScreenValues {
            stored: 125_000,
            capacity: 250_000,
            fuel: 250_000,
            fuel_max: 1_000_000,
            carbon: 800_000,
            carbon_max: 1_600_000,
            redstone: 18_000,
            redstone_max: 18_000,
            solid: 24_000,
            solid_max: 48_000,
            temp: 500_000,
            temp_max: 1_000_000,
            ..ReactorScreenValues::default()
        };
        let rows = reactor_gauge_rows(&values);
        assert_eq!(rows.fe, 19, "the FE gauge is (int) (0.5 x 39)");
        assert_eq!(rows.fuel, 12, "the fuel window is (int) (0.25 x 48)");
        assert_eq!(rows.carbon, 8, "the carbon gauge is (int) (0.5 x 16)");
        assert_eq!(
            rows.redstone, 16,
            "a full redstone ticker fills its 16 rows"
        );
        assert_eq!(rows.solid, 8, "the solid coolant gauge is (int) (0.5 x 16)");
        assert_eq!(rows.temp, 9, "the temperature gauge is (int) (0.5 x 18)");
        // An empty reactor draws nothing.
        let empty = reactor_gauge_rows(&ReactorScreenValues::default());
        assert_eq!(empty.fe, 0);
        assert_eq!(empty.fuel, 0);
        assert_eq!(empty.carbon, 0);
        assert_eq!(empty.redstone, 0);
        assert_eq!(empty.solid, 0);
        assert_eq!(empty.temp, 0);
        // An overfull buffer clamps at the gauge's own extent.
        let overfull = reactor_gauge_rows(&ReactorScreenValues {
            stored: 999_999,
            capacity: 250_000,
            fuel: 2_000_000,
            fuel_max: 1_000_000,
            ..values
        });
        assert_eq!(overfull.fe, 39, "an overfull FE buffer clamps");
        assert_eq!(overfull.fuel, 48, "an overfull fuel window clamps");
        // A zero maximum is an empty gauge, never a division.
        let no_fuel_max = reactor_gauge_rows(&ReactorScreenValues {
            fuel_max: 0,
            ..values
        });
        assert_eq!(no_fuel_max.fuel, 0);
    }

    #[test]
    fn the_reactors_tank_area_fills_its_65_rows_from_the_bottom() {
        // `Draw.gaugeV`: `(int) (((float) cur / cap) * h)` of the 14 x 65 area.
        assert_eq!(REACTOR_TANK_HEIGHT, 65);
        assert_eq!(reactor_tank_rows(0, 1_000), 0);
        assert_eq!(reactor_tank_rows(250, 1_000), 16, "(int) (0.25 x 65)");
        assert_eq!(reactor_tank_rows(500, 1_000), 32, "(int) (0.5 x 65)");
        assert_eq!(reactor_tank_rows(1_000, 1_000), 65, "a full tank");
        assert_eq!(
            reactor_tank_rows(2_000, 1_000),
            65,
            "an overfull tank clamps"
        );
        assert_eq!(reactor_tank_rows(500, 0), 0, "a zero capacity is empty");
    }

    #[test]
    fn the_reactor_screens_data_slots_are_the_six_gauges_and_their_maxima() {
        // A menu data slot crosses the wire as a short: the twelve values ride
        // as low/high pairs and the six scalars as plain wide values, read
        // back by the screen's own helpers.
        let values = ReactorScreenValues {
            stored: 125_000,
            capacity: 250_000,
            fuel: 250_000,
            fuel_max: 1_000_000,
            carbon: 800_000,
            carbon_max: 1_600_000,
            redstone: 18_000,
            redstone_max: 18_000,
            solid: 24_000,
            solid_max: 48_000,
            temp: 123_456,
            temp_max: 1_000_000,
            tank: 1_000,
            tank_max: 1_000,
            gen_mode: 1,
            running: 1,
            solid_temp: -5,
            tank_coolant: Some(0),
        };
        let data = reactor_data(values);
        assert_eq!(data.len(), REACTOR_DATA_SLOTS);
        assert_eq!(
            reactor_data_values(&data),
            values,
            "the eighteen values round-trip"
        );
        for slot in data {
            assert!(
                (-32_768..=32_767).contains(&slot),
                "slot {slot} is not a short"
            );
        }
        // A value above i16::MAX rides its sign-extended halves.
        let wide = ReactorScreenValues {
            stored: 2_000_000_000,
            capacity: 500_000_000,
            ..values
        };
        assert_eq!(reactor_data_values(&reactor_data(wide)), wide);
        // A missing slot reads 0, and no tank coolant stays none.
        assert_eq!(reactor_data_values(&[]), ReactorScreenValues::default());
        assert!(
            reactor_data_values(&reactor_data(ReactorScreenValues::default()))
                .tank_coolant
                .is_none(),
            "an empty tank has no coolant temperature"
        );
    }

    #[test]
    fn the_reactors_gauge_values_are_its_state_in_milli_ticks() {
        // The readout prints the same milli-ticks (`reactor_line`), so the
        // in-game check can compare the frame against it.
        let starter = reactor_tier(0).expect("the starter tier");
        let state = Reactor {
            energy: 123_456,
            fuel: 300.0,
            fuel_max: 1_000.0,
            carbon: 900.0,
            carbon_max: 1_600.0,
            redstone: 18.0,
            redstone_max: 18.0,
            solid: 48.0,
            solid_max: 48.0,
            temp: 123.4,
            temp_max: 1_000.0,
            solid_temp: -5,
            running: true,
            gen_mode: true,
            ..Reactor::default()
        };
        let values = reactor_screen_values(&state, starter, 500, 1_000, Some(0));
        assert_eq!(values.stored, 123_456, "the FE buffer");
        assert_eq!(
            values.capacity,
            i64::from(starter.capacity),
            "the tier's capacity"
        );
        assert_eq!((values.fuel, values.fuel_max), (300_000, 1_000_000));
        assert_eq!((values.carbon, values.carbon_max), (900_000, 1_600_000));
        assert_eq!((values.redstone, values.redstone_max), (18_000, 18_000));
        assert_eq!((values.solid, values.solid_max), (48_000, 48_000));
        assert_eq!((values.temp, values.temp_max), (123_400, 1_000_000));
        assert_eq!((values.tank, values.tank_max), (500, 1_000));
        assert_eq!((values.gen_mode, values.running), (1, 1));
        assert_eq!(values.solid_temp, -5);
        assert_eq!(values.tank_coolant, Some(0));
        let no_coolant = reactor_screen_values(&state, starter, 0, 1_000, None);
        assert!(no_coolant.tank_coolant.is_none());
    }

    #[test]
    fn the_reactors_tooltips_are_the_jars_lines() {
        // `ReactorScreen.renderTooltip`: each gauge's `isMouseOver` rectangle
        // with the jar's own lines; the tank area (checked first) with the
        // tank's.
        let starter = reactor_tier(0).expect("the starter tier");
        let values = ReactorScreenValues {
            stored: 125_000,
            capacity: 250_000,
            fuel: 250_000,
            fuel_max: 1_000_000,
            carbon: 800_000,
            carbon_max: 1_600_000,
            redstone: 18_000,
            redstone_max: 18_000,
            solid: 24_000,
            solid_max: 48_000,
            temp: 500_000,
            temp_max: 1_000_000,
            tank: 500,
            tank_max: 1_000,
            gen_mode: 1,
            running: 1,
            solid_temp: -5,
            tank_coolant: Some(0),
        };
        // calc = (500/1000) * 0.98 / 2 * 1.4 = 0.343; production =
        // (1 - 0.343) * (250/1000) * 250 = 41.0625 -> 41; consumption 0.343.
        assert_eq!(
            reactor_tooltip([5.0, 5.0], &values, starter),
            vec![
                "Auto Mode: On".to_owned(),
                "Stored: 125,000/250k FE".to_owned(),
                "Generation Factor: 250 FE/t".to_owned(),
                "Generating: 41 FE/t".to_owned(),
                "Max Extract: 1k FE/t".to_owned(),
            ]
        );
        assert_eq!(
            reactor_tooltip([115.0, 30.0], &values, starter),
            vec!["500.0 C".to_owned()]
        );
        assert_eq!(
            reactor_tooltip([104.0, 14.0], &values, starter),
            vec![
                "Uraninite".to_owned(),
                "Stored: 250/1000 mB".to_owned(),
                "Using: 0.3430 mb/t".to_owned(),
            ]
        );
        assert_eq!(
            reactor_tooltip([52.0, 7.0], &values, starter),
            vec![
                "Carbon".to_owned(),
                "Stored: 800.0/1600.0 mB".to_owned(),
                String::new(),
                "Efficiency".to_owned(),
                "+180 C".to_owned(),
            ]
        );
        assert_eq!(
            reactor_tooltip([52.0, 53.0], &values, starter),
            vec![
                "Redstone".to_owned(),
                "Stored: 18.0/18.0 mB".to_owned(),
                String::new(),
                "Production".to_owned(),
                "Fuel Consumption".to_owned(),
                "+120 C".to_owned(),
            ]
        );
        assert_eq!(
            reactor_tooltip([141.0, 53.0], &values, starter),
            vec![
                "Solid Coolant".to_owned(),
                "Stored: 24.0/48.0 mB".to_owned(),
                "-5 C".to_owned(),
            ]
        );
        assert_eq!(
            reactor_tooltip([158.0, 6.0], &values, starter),
            vec![
                "Coolant".to_owned(),
                "Stored: 500/1k mB".to_owned(),
                "Temp: 0 C".to_owned(),
            ],
            "the tank area's tooltip, checked before the gauges"
        );
        // Nothing off the rectangles.
        assert_eq!(
            reactor_tooltip([80.0, 80.0], &values, starter),
            Vec::<String>::new()
        );
        // An empty reactor: the empty gauges read their zero lines and the
        // tank reads the jar's empty line.
        let empty = ReactorScreenValues {
            capacity: i64::from(starter.capacity),
            ..ReactorScreenValues::default()
        };
        assert_eq!(
            reactor_tooltip([158.0, 6.0], &empty, starter),
            vec!["Fluid: ---".to_owned()]
        );
        assert_eq!(
            reactor_tooltip([52.0, 7.0], &empty, starter),
            vec![
                "Carbon".to_owned(),
                "Stored: 0.0/0.0 mB".to_owned(),
                String::new(),
                "Efficiency".to_owned(),
                "+0 C".to_owned(),
            ]
        );
        assert_eq!(
            reactor_tooltip([52.0, 53.0], &empty, starter),
            vec![
                "Redstone".to_owned(),
                "Stored: 0.0/0.0 mB".to_owned(),
                String::new(),
                "Production".to_owned(),
                "Fuel Consumption".to_owned(),
                "+0 C".to_owned(),
            ]
        );
        // Auto mode off, and a tank fluid the coolant map does not name.
        let off = ReactorScreenValues {
            gen_mode: 0,
            tank_coolant: None,
            ..values
        };
        assert_eq!(
            reactor_tooltip([5.0, 5.0], &off, starter)[0],
            "Auto Mode: Off",
            "auto mode is its own flag"
        );
        assert_eq!(
            reactor_tooltip([158.0, 6.0], &off, starter),
            vec!["Coolant".to_owned(), "Stored: 500/1k mB".to_owned()],
            "no temperature line for a fluid outside the coolant map"
        );
    }

    #[test]
    fn the_reactors_gen_mode_widget_is_the_jars_background_and_its_icon() {
        // Textures.REACTOR_GEN_MODE_BG is 15 x 16 at (209, 0), drawn at the
        // button's (-4, -4); the button is at (leftPos - 11, topPos + 10).
        assert_eq!(
            REACTOR_GEN_MODE_BG,
            ReactorSprite {
                x: -15.0,
                y: 6.0,
                width: 15,
                height: 16,
                u: 209.0,
                v: 0.0
            }
        );
        // The OFF and ON rows are 8 x 8 at u=224, v=0 and v=8, over the button.
        assert_eq!(
            REACTOR_GEN_MODE_OFF,
            ReactorSprite {
                x: -11.0,
                y: 10.0,
                width: 8,
                height: 8,
                u: 224.0,
                v: 0.0
            }
        );
        assert_eq!(
            REACTOR_GEN_MODE_ON,
            ReactorSprite {
                x: -11.0,
                y: 10.0,
                width: 8,
                height: 8,
                u: 224.0,
                v: 8.0
            }
        );
        // The background frames the icon: four pixels on the left and top.
        assert_eq!(REACTOR_GEN_MODE_OFF.x - REACTOR_GEN_MODE_BG.x, 4.0);
        assert_eq!(REACTOR_GEN_MODE_OFF.y - REACTOR_GEN_MODE_BG.y, 4.0);
        assert_eq!(REACTOR_GEN_MODE_BG.width - REACTOR_GEN_MODE_OFF.width, 7);
        assert_eq!(REACTOR_GEN_MODE_BG.height - REACTOR_GEN_MODE_OFF.height, 8);
    }

    #[test]
    fn the_gen_mode_icon_is_the_second_row_while_the_mode_is_on() {
        assert_eq!(reactor_gen_mode_icon(0), REACTOR_GEN_MODE_OFF);
        assert_eq!(reactor_gen_mode_icon(1), REACTOR_GEN_MODE_ON);
        assert_eq!(
            reactor_gen_mode_icon(-3),
            REACTOR_GEN_MODE_ON,
            "any non-zero mode is on, as ReactorTile.genModeOn"
        );
    }

    #[test]
    fn the_reactors_tank_area_answers_a_click_with_the_tanks_button() {
        // addTankArea(te::getTank, 157, 5, 14, 65, ...); Texture.isMouseOver's
        // right and bottom edges are exclusive. The left button swipes, the
        // right one drains (interactWithTank(button == 1)).
        assert_eq!(
            reactor_tank_button([164.0, 37.0], false),
            Some(BUTTON_TANK_SWIPE)
        );
        assert_eq!(
            reactor_tank_button([164.0, 37.0], true),
            Some(BUTTON_TANK_DRAIN)
        );
        assert_eq!(
            reactor_tank_button([157.0, 5.0], false),
            Some(BUTTON_TANK_SWIPE)
        );
        assert_eq!(
            reactor_tank_button([170.9, 69.9], false),
            Some(BUTTON_TANK_SWIPE)
        );
        for outside in [[156.9, 37.0], [171.0, 37.0], [164.0, 4.9], [164.0, 70.0]] {
            assert_eq!(reactor_tank_button(outside, false), None, "{outside:?}");
        }
        // The FE gauge is not the tank.
        assert_eq!(reactor_tank_button([12.0, 25.0], false), None);
        // The ids are above the twelve channel buttons (9..=20).
        assert_eq!(BUTTON_TANK_SWIPE, BUTTON_CHANNEL_FIRST + 12);
        assert_eq!(BUTTON_TANK_DRAIN, BUTTON_TANK_SWIPE + 1);
    }

    #[test]
    fn the_magmators_tank_area_answers_a_click_with_the_tanks_button() {
        // addTankArea(te::getTank, 157, 5, 14, 65, ...); Texture.isMouseOver's
        // right and bottom edges are exclusive. The left button swipes, the
        // right one drains (interactWithTank(button == 1)).
        assert_eq!(
            magmator_tank_button([164.0, 37.0], false),
            Some(BUTTON_TANK_SWIPE)
        );
        assert_eq!(
            magmator_tank_button([164.0, 37.0], true),
            Some(BUTTON_TANK_DRAIN)
        );
        assert_eq!(
            magmator_tank_button([157.0, 5.0], false),
            Some(BUTTON_TANK_SWIPE)
        );
        assert_eq!(
            magmator_tank_button([170.9, 69.9], false),
            Some(BUTTON_TANK_SWIPE)
        );
        for outside in [[156.9, 37.0], [171.0, 37.0], [164.0, 4.9], [164.0, 70.0]] {
            assert_eq!(magmator_tank_button(outside, false), None, "{outside:?}");
        }
        // The FE gauge is not the tank.
        assert_eq!(magmator_tank_button([12.0, 25.0], false), None);
    }

    #[test]
    fn the_thermo_generators_tank_area_answers_a_click_with_the_tanks_button() {
        // ThermoScreen's addTankArea is the same (157, 5) 14 x 65 rectangle.
        assert_eq!(
            thermo_tank_button([164.0, 37.0], false),
            Some(BUTTON_TANK_SWIPE)
        );
        assert_eq!(
            thermo_tank_button([164.0, 37.0], true),
            Some(BUTTON_TANK_DRAIN)
        );
        assert_eq!(
            thermo_tank_button([157.0, 5.0], false),
            Some(BUTTON_TANK_SWIPE)
        );
        assert_eq!(
            thermo_tank_button([170.9, 69.9], false),
            Some(BUTTON_TANK_SWIPE)
        );
        for outside in [[156.9, 37.0], [171.0, 37.0], [164.0, 4.9], [164.0, 70.0]] {
            assert_eq!(thermo_tank_button(outside, false), None, "{outside:?}");
        }
        // The FE gauge is not the tank.
        assert_eq!(thermo_tank_button([12.0, 25.0], false), None);
    }

    #[test]
    fn a_tank_click_moves_one_container_at_a_time() {
        let water = Some("minecraft:water");
        let lava = Some("minecraft:lava");
        let move_of =
            |tank, capacity, container, drain| reactor_tank_move(tank, capacity, container, drain);
        // A water bucket into an empty tank: all 1000.
        assert_eq!(
            move_of((None, 0), 1000, (water, 1000), false),
            Some(TankMove {
                fluid: "minecraft:water".into(),
                amount: 1000,
                out: false
            })
        );
        // Into a tank already holding 400: only the 600 room.
        assert_eq!(
            move_of((water, 400), 1000, (water, 1000), false),
            Some(TankMove {
                fluid: "minecraft:water".into(),
                amount: 600,
                out: false
            })
        );
        // Another fluid never mixes, and a full tank takes nothing.
        assert_eq!(move_of((lava, 500), 1000, (water, 1000), false), None);
        assert_eq!(move_of((water, 1000), 1000, (water, 1000), false), None);
        // An empty bucket swipes the tank out: 700.
        assert_eq!(
            move_of((water, 700), 1000, (None, 0), false),
            Some(TankMove {
                fluid: "minecraft:water".into(),
                amount: 700,
                out: true
            })
        );
        // The right button only drains; a water bucket on it fills nothing.
        assert_eq!(
            move_of((water, 700), 1000, (None, 0), true),
            Some(TankMove {
                fluid: "minecraft:water".into(),
                amount: 700,
                out: true
            })
        );
        assert_eq!(move_of((None, 0), 1000, (water, 1000), true), None);
        // An overfull tank is clamped to its capacity before the move.
        assert_eq!(
            move_of((water, 5000), 1000, (None, 0), true),
            Some(TankMove {
                fluid: "minecraft:water".into(),
                amount: 1000,
                out: true
            })
        );
    }
}
