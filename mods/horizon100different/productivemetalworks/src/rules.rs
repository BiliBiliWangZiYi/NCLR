//! Pure domain rules for Productive Metalworks (zero Horizon types; unit-tested in tests/logic).
//!
//! Covers exact upstream defaults from `Config`, multiblock detection, fluid tank & multi-fluid
//! alloying, energy capacitor storage, heating coil melting, tap transfer, casting table/basin
//! cooling, unit formatting, and compact state serialization.

#[path = "recipes.rs"]
pub mod recipes;

pub use recipes::MOD_ID;

/// Default config constants matching upstream `cy.jdkdigital.productivemetalworks.Config`.
pub const FOUNDRY_MAX_VOLUME: i32 = 1024;
pub const FOUNDRY_MAX_CIRCUMFERENCE: i32 = 200;
pub const FOUNDRY_MAX_HEIGHT: i32 = 20;
pub const FOUNDRY_FLUID_CAPACITY_PER_BLOCK_VOLUME: i32 = 1000;
pub const FOUNDRY_TANK_TICK_RATE: i32 = 21;
pub const FOUNDRY_COOLING_MODIFIER: f64 = 4.0;
pub const FOUNDRY_ENTITY_TICK_INTERVAL: i32 = 20;
pub const FOUNDRY_REDETECT_INTERVAL: i32 = 200;
pub const FOUNDRY_ENTITY_DAMAGE: f32 = 4.0;

/// Peripheral block entity constants matching upstream block entities.
pub const FOUNDRY_TANK_CAPACITY: i32 = 4000;
pub const FOUNDRY_CAPACITOR_CAPACITY: i32 = 40_000;
pub const FOUNDRY_TAP_RATE: i32 = 10;
pub const FOUNDRY_TAP_REDSTONE_INTERVAL: i32 = 10;
pub const CASTING_BUFFER_CAPACITY: i32 = 1000;
pub const DEFAULT_MELT_REQUIRED: f32 = 100.0;
pub const FOUNDRY_MAX_SLOTS: usize = 64;

/// Check whether an identifier string is a valid namespaced or bare Horizon ID.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Heating coil category matching `cy.jdkdigital.productivemetalworks.util.CoilType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoilType {
    #[default]
    Unknown,
    Fluid,
    Energy,
}

impl CoilType {
    pub fn as_str(self) -> &'static str {
        match self {
            CoilType::Unknown => "unknown",
            CoilType::Fluid => "fluid",
            CoilType::Energy => "energy",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "fluid" => CoilType::Fluid,
            "energy" => CoilType::Energy,
            _ => CoilType::Unknown,
        }
    }
}

/// Role of a block in a foundry multiblock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockRole {
    Air,
    FireBricks,
    Window,
    Drain,
    Tank,
    Capacitor,
    Controller,
    LiquidCoil,
    PoweredCoil,
    HighPoweredCoil,
    Other,
}

impl BlockRole {
    /// Whether this block can form part of the outer foundry walls.
    pub fn is_wall(self) -> bool {
        matches!(
            self,
            BlockRole::FireBricks
                | BlockRole::Window
                | BlockRole::Drain
                | BlockRole::Tank
                | BlockRole::Capacitor
                | BlockRole::Controller
        )
    }

    /// Whether this block is a heating coil.
    pub fn is_coil(self) -> bool {
        matches!(
            self,
            BlockRole::LiquidCoil | BlockRole::PoweredCoil | BlockRole::HighPoweredCoil
        )
    }

    /// Whether this block can form the foundry floor (interior base).
    pub fn is_floor(self) -> bool {
        self == BlockRole::FireBricks || self.is_coil()
    }

    /// Whether this block is a peripheral connected to the controller.
    pub fn is_peripheral(self) -> bool {
        matches!(
            self,
            BlockRole::Tank | BlockRole::Capacitor | BlockRole::Drain
        )
    }

    /// Coil type implied by this block, if it is a heating coil.
    pub fn coil_type(self) -> Option<CoilType> {
        match self {
            BlockRole::LiquidCoil => Some(CoilType::Fluid),
            BlockRole::PoweredCoil | BlockRole::HighPoweredCoil => Some(CoilType::Energy),
            _ => None,
        }
    }
}

/// Classify a block ID (full `productivemetalworks:*` or bare path) into its foundry role.
pub fn classify_block(block_id: &str) -> BlockRole {
    if block_id == "minecraft:air" || block_id == "minecraft:cave_air" || block_id == "minecraft:void_air" {
        return BlockRole::Air;
    }
    let Some(path) = block_id.strip_prefix("productivemetalworks:") else {
        return BlockRole::Other;
    };
    match path {
        "liquid_heating_coil" => return BlockRole::LiquidCoil,
        "powered_heating_coil" => return BlockRole::PoweredCoil,
        "high_powered_heating_coil" => return BlockRole::HighPoweredCoil,
        _ => {}
    }
    if path.ends_with("_fire_bricks") {
        BlockRole::FireBricks
    } else if path.ends_with("_foundry_window") {
        BlockRole::Window
    } else if path.ends_with("_foundry_drain") {
        BlockRole::Drain
    } else if path.ends_with("_foundry_tank") {
        BlockRole::Tank
    } else if path.ends_with("_foundry_capacitor") {
        BlockRole::Capacitor
    } else if path.ends_with("_foundry_controller") {
        BlockRole::Controller
    } else {
        BlockRole::Other
    }
}

/// Return true if a block ID is a valid casting table or basin.
pub fn is_casting_block(block_id: &str) -> Option<bool> {
    let path = block_id.strip_prefix("productivemetalworks:")?;
    match path {
        "casting_table" => Some(false),
        "casting_basin" => Some(true),
        _ => None,
    }
}

/// All 16-color block IDs for a suffix (e.g. `"foundry_controller"`).
pub fn colored_block_ids(suffix: &str) -> Vec<String> {
    recipes::COLORS
        .iter()
        .map(|c| format!("{MOD_ID}:{c}_{suffix}"))
        .collect()
}

/// Detected foundry multiblock bounds and connected peripherals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundryMultiblock {
    /// Minimum interior coordinates `[x, y, z]` (lowest air layer inside the foundry).
    pub min_interior: [i32; 3],
    /// Maximum interior coordinates `[x, y, z]` (inclusive).
    pub max_interior: [i32; 3],
    /// Interior volume in blocks (`width * depth * height`).
    pub volume: i32,
    /// Height of the interior cavity in blocks.
    pub height: i32,
    /// Outer circumference `2 * (outer_w + outer_d)`.
    pub circumference: i32,
    /// Detected uniform heating coil type.
    pub coil_type: CoilType,
    /// Optional power coil block ID if energy-powered.
    pub power_coil_block: Option<String>,
    /// Positions of connected tanks.
    pub tanks: Vec<[i32; 3]>,
    /// Positions of connected capacitors.
    pub capacitors: Vec<[i32; 3]>,
    /// Positions of connected drains.
    pub drains: Vec<[i32; 3]>,
}

impl FoundryMultiblock {
    /// Total internal fluid capacity in mB (`volume * 1000`).
    pub fn capacity_mb(&self) -> i32 {
        self.volume.saturating_mul(FOUNDRY_FLUID_CAPACITY_PER_BLOCK_VOLUME)
    }

    /// Number of melting slots available (`volume`, clamped to `[1, FOUNDRY_MAX_SLOTS]`).
    pub fn slot_count(&self) -> usize {
        (self.volume as usize).clamp(1, FOUNDRY_MAX_SLOTS)
    }
}

/// Error returned when a foundry structure fails validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MultiblockError {
    NotController,
    NoInteriorFound,
    TooLargeVolume(i32),
    TooLargeCircumference(i32),
    TooTall(i32),
    InvalidFloor([i32; 3]),
    InvalidWall([i32; 3]),
    MultipleControllers([i32; 3]),
    NonAirInterior([i32; 3]),
    MixedCoils,
    NoCoils,
}

impl MultiblockError {
    pub fn message(&self) -> String {
        match self {
            Self::NotController => "block is not a foundry controller".into(),
            Self::NoInteriorFound => "no enclosed air interior adjacent to controller".into(),
            Self::TooLargeVolume(v) => format!("interior volume {v} exceeds max {FOUNDRY_MAX_VOLUME}"),
            Self::TooLargeCircumference(c) => format!("circumference {c} exceeds max {FOUNDRY_MAX_CIRCUMFERENCE}"),
            Self::TooTall(h) => format!("height {h} exceeds max {FOUNDRY_MAX_HEIGHT}"),
            Self::InvalidFloor(p) => format!("invalid floor block at {},{},{}", p[0], p[1], p[2]),
            Self::InvalidWall(p) => format!("invalid wall block at {},{},{}", p[0], p[1], p[2]),
            Self::MultipleControllers(p) => format!("duplicate controller at {},{},{}", p[0], p[1], p[2]),
            Self::NonAirInterior(p) => format!("obstructed interior at {},{},{}", p[0], p[1], p[2]),
            Self::MixedCoils => "cannot mix liquid and energy heating coils".into(),
            Self::NoCoils => "foundry floor must include at least one heating coil".into(),
        }
    }
}

/// Detect and validate a rectangular hollow foundry multiblock from its controller position.
///
/// `get_block` returns the block ID string at `[x, y, z]`.
pub fn detect_multiblock<F>(controller: [i32; 3], mut get_block: F) -> Result<FoundryMultiblock, MultiblockError>
where
    F: FnMut([i32; 3]) -> String,
{
    if classify_block(&get_block(controller)) != BlockRole::Controller {
        return Err(MultiblockError::NotController);
    }

    // Find an adjacent air block horizontally inside the foundry cavity.
    let dirs = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
    let mut seed = None;
    for d in dirs {
        let p = [controller[0] + d[0], controller[1], controller[2] + d[2]];
        if classify_block(&get_block(p)) == BlockRole::Air {
            seed = Some(p);
            break;
        }
    }
    let seed = seed.ok_or(MultiblockError::NoInteriorFound)?;

    // Expand horizontally to find interior X/Z bounds (capped to keep search bounded).
    let max_span = FOUNDRY_MAX_CIRCUMFERENCE / 2;
    let expand = |start: [i32; 3], step: [i32; 3], gb: &mut F| -> i32 {
        let mut cur = start;
        for i in 0..max_span {
            let next = [cur[0] + step[0], cur[1] + step[1], cur[2] + step[2]];
            if classify_block(&gb(next)) != BlockRole::Air {
                return i;
            }
            cur = next;
        }
        max_span
    };

    let min_x = seed[0] - expand(seed, [-1, 0, 0], &mut get_block);
    let max_x = seed[0] + expand(seed, [1, 0, 0], &mut get_block);
    let min_z = seed[2] - expand(seed, [0, 0, -1], &mut get_block);
    let max_z = seed[2] + expand(seed, [0, 0, 1], &mut get_block);

    let outer_w = (max_x - min_x) + 3;
    let outer_d = (max_z - min_z) + 3;
    let circumference = 2 * (outer_w + outer_d);
    if circumference > FOUNDRY_MAX_CIRCUMFERENCE {
        return Err(MultiblockError::TooLargeCircumference(circumference));
    }

    // Find floor Y by scanning downward from controller.y
    let mut min_y = controller[1];
    for _ in 0..FOUNDRY_MAX_HEIGHT {
        let below = [seed[0], min_y - 1, seed[2]];
        if classify_block(&get_block(below)) == BlockRole::Air {
            min_y -= 1;
        } else {
            break;
        }
    }

    // Validate floor layer at min_y - 1 (must be fire bricks or heating coils of one CoilType)
    let floor_y = min_y - 1;
    let mut coil_type = CoilType::Unknown;
    let mut power_coil_block = None;
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            let p = [x, floor_y, z];
            let id = get_block(p);
            let role = classify_block(&id);
            if !role.is_floor() {
                return Err(MultiblockError::InvalidFloor(p));
            }
            if let Some(ct) = role.coil_type() {
                if coil_type == CoilType::Unknown {
                    coil_type = ct;
                } else if coil_type != ct {
                    return Err(MultiblockError::MixedCoils);
                }
                if ct == CoilType::Energy && power_coil_block.is_none() {
                    power_coil_block = Some(id);
                }
            }
        }
    }
    if coil_type == CoilType::Unknown {
        return Err(MultiblockError::NoCoils);
    }

    // Walk upward layer by layer while perimeter walls are valid and interior is air.
    let mut tanks = Vec::new();
    let mut capacitors = Vec::new();
    let mut drains = Vec::new();
    let mut max_y = min_y - 1;

    for y in min_y..(min_y + FOUNDRY_MAX_HEIGHT + 1) {
        let mut layer_ok = true;
        let mut layer_tanks = Vec::new();
        let mut layer_caps = Vec::new();
        let mut layer_drains = Vec::new();
        let mut wall_err = None;

        for x in (min_x - 1)..=(max_x + 1) {
            for z in (min_z - 1)..=(max_z + 1) {
                let on_x_edge = x == min_x - 1 || x == max_x + 1;
                let on_z_edge = z == min_z - 1 || z == max_z + 1;
                let is_corner = on_x_edge && on_z_edge;
                if is_corner {
                    continue; // corners are optional in Productive Metalworks
                }
                let p = [x, y, z];
                let id = get_block(p);
                let role = classify_block(&id);
                if on_x_edge || on_z_edge {
                    if !role.is_wall() {
                        layer_ok = false;
                        wall_err = Some(MultiblockError::InvalidWall(p));
                        break;
                    }
                    if role == BlockRole::Controller && p != controller {
                        return Err(MultiblockError::MultipleControllers(p));
                    }
                    match role {
                        BlockRole::Tank => layer_tanks.push(p),
                        BlockRole::Capacitor => layer_caps.push(p),
                        BlockRole::Drain => layer_drains.push(p),
                        _ => {}
                    }
                } else if role != BlockRole::Air {
                    return Err(MultiblockError::NonAirInterior(p));
                }
            }
            if !layer_ok {
                break;
            }
        }

        if !layer_ok {
            if y < controller[1] + 1 && y == min_y {
                return Err(wall_err.unwrap_or(MultiblockError::NoInteriorFound));
            }
            break;
        }
        if y - min_y + 1 > FOUNDRY_MAX_HEIGHT {
            return Err(MultiblockError::TooTall(y - min_y + 1));
        }
        max_y = y;
        tanks.extend(layer_tanks);
        capacitors.extend(layer_caps);
        drains.extend(layer_drains);
    }

    if max_y < min_y {
        return Err(MultiblockError::NoInteriorFound);
    }

    let height = max_y - min_y + 1;
    let width = max_x - min_x + 1;
    let depth = max_z - min_z + 1;
    let volume = width * depth * height;
    if volume > FOUNDRY_MAX_VOLUME {
        return Err(MultiblockError::TooLargeVolume(volume));
    }

    Ok(FoundryMultiblock {
        min_interior: [min_x, min_y, min_z],
        max_interior: [max_x, max_y, max_z],
        volume,
        height,
        circumference,
        coil_type,
        power_coil_block,
        tanks,
        capacitors,
        drains,
    })
}

/// Fluid amount stored in a tank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FluidStack {
    pub fluid: String,
    pub amount: i32,
}

impl FluidStack {
    pub fn new(fluid: impl Into<String>, amount: i32) -> Self {
        Self {
            fluid: fluid.into(),
            amount,
        }
    }
}

/// Multi-fluid tank used inside the Foundry Controller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MultiFluidTank {
    pub capacity: i32,
    pub fluids: Vec<FluidStack>,
}

impl MultiFluidTank {
    pub fn new(capacity: i32) -> Self {
        Self {
            capacity: capacity.max(0),
            fluids: Vec::new(),
        }
    }

    pub fn total_amount(&self) -> i32 {
        self.fluids.iter().map(|f| f.amount).sum()
    }

    pub fn space(&self) -> i32 {
        (self.capacity - self.total_amount()).max(0)
    }

    pub fn amount_of(&self, fluid: &str) -> i32 {
        self.fluids
            .iter()
            .find(|f| f.fluid == fluid)
            .map_or(0, |f| f.amount)
    }

    /// Insert up to `amount` mB of `fluid`, returning how many mB were accepted.
    pub fn fill(&mut self, fluid: &str, amount: i32) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let add = amount.min(self.space());
        if add == 0 {
            return 0;
        }
        if let Some(existing) = self.fluids.iter_mut().find(|f| f.fluid == fluid) {
            existing.amount += add;
        } else {
            self.fluids.push(FluidStack::new(fluid, add));
        }
        add
    }

    /// Drain up to `max_amount` mB of `fluid`.
    pub fn drain_fluid(&mut self, fluid: &str, max_amount: i32) -> i32 {
        if max_amount <= 0 {
            return 0;
        }
        if let Some(idx) = self.fluids.iter().position(|f| f.fluid == fluid) {
            let take = self.fluids[idx].amount.min(max_amount);
            self.fluids[idx].amount -= take;
            if self.fluids[idx].amount <= 0 {
                self.fluids.remove(idx);
            }
            take
        } else {
            0
        }
    }

    /// Drain up to `max_amount` mB from the first (primary) fluid slot.
    pub fn drain_first(&mut self, max_amount: i32) -> Option<FluidStack> {
        if max_amount <= 0 || self.fluids.is_empty() {
            return None;
        }
        let take = self.fluids[0].amount.min(max_amount);
        let id = self.fluids[0].fluid.clone();
        self.fluids[0].amount -= take;
        if self.fluids[0].amount <= 0 {
            self.fluids.remove(0);
        }
        Some(FluidStack::new(id, take))
    }

    /// Move the fluid at `index` to slot 0 (matches `FoundryControllerBlockEntity.moveTankFirst`).
    pub fn move_first(&mut self, index: usize) -> bool {
        if index < self.fluids.len() && index > 0 {
            let item = self.fluids.remove(index);
            self.fluids.insert(0, item);
            true
        } else {
            false
        }
    }

    /// Run one alloying pass over all 14 base alloy recipes. Returns total output mB produced.
    pub fn run_alloying(&mut self) -> i32 {
        let mut produced_total = 0;
        for recipe in recipes::ALLOY_RECIPES {
            let mut max_batches = i32::MAX;
            for req in recipe.inputs {
                let avail = self.amount_of(req.fluid);
                if avail < req.amount {
                    max_batches = 0;
                    break;
                }
                max_batches = max_batches.min(avail / req.amount);
            }
            if max_batches == 0 {
                continue;
            }
            let mut batches = max_batches.min(recipe.speed);
            let input_sum: i32 = recipe.inputs.iter().map(|i| i.amount).sum();
            let net_gain = recipe.output.amount - input_sum;
            if net_gain > 0 {
                let fit = self.space() / net_gain;
                batches = batches.min(fit);
            }
            if batches <= 0 {
                continue;
            }
            for req in recipe.inputs {
                self.drain_fluid(req.fluid, req.amount * batches);
            }
            let out_amt = recipe.output.amount * batches;
            let inserted = self.fill(recipe.output.fluid, out_amt);
            produced_total += inserted;
        }
        produced_total
    }
}

/// One item slot currently being melted inside a Foundry.
#[derive(Clone, Debug, PartialEq)]
pub struct MeltingSlot {
    pub item: String,
    pub progress: f32,
    pub required: f32,
}

impl MeltingSlot {
    pub fn new(item: impl Into<String>) -> Self {
        Self {
            item: item.into(),
            progress: 0.0,
            required: DEFAULT_MELT_REQUIRED,
        }
    }
}

/// Pure simulation state for a Foundry Controller.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundryState {
    pub formed: bool,
    pub coil_type: CoilType,
    pub volume: i32,
    pub tanks: MultiFluidTank,
    pub fuel_fluid: String,
    pub fuel_amount: i32,
    pub fuel_remainder: f32,
    pub energy: i32,
    pub energy_max: i32,
    pub slots: Vec<MeltingSlot>,
    pub tick_counter: i32,
    pub power_coil_block: String,
}

impl Default for FoundryState {
    fn default() -> Self {
        Self {
            formed: false,
            coil_type: CoilType::Unknown,
            volume: 0,
            tanks: MultiFluidTank::new(0),
            fuel_fluid: "minecraft:lava".into(),
            fuel_amount: 0,
            fuel_remainder: 0.0,
            energy: 0,
            energy_max: FOUNDRY_CAPACITOR_CAPACITY,
            slots: Vec::new(),
            tick_counter: 0,
            power_coil_block: "productivemetalworks:powered_heating_coil".into(),
        }
    }
}

impl FoundryState {
    /// Configure the controller from a newly detected multiblock.
    pub fn apply_multiblock(&mut self, mb: &FoundryMultiblock) {
        self.formed = true;
        self.coil_type = mb.coil_type;
        self.volume = mb.volume;
        self.tanks.capacity = mb.capacity_mb();
        self.energy_max = (mb.capacitors.len().max(1) as i32) * FOUNDRY_CAPACITOR_CAPACITY;
        if self.energy > self.energy_max {
            self.energy = self.energy_max;
        }
        if let Some(coil) = &mb.power_coil_block {
            self.power_coil_block = coil.clone();
        }
    }

    /// Clear multiblock state when the structure breaks.
    pub fn clear_multiblock(&mut self) {
        self.formed = false;
        self.coil_type = CoilType::Unknown;
        self.volume = 0;
    }

    /// Max melting slots allowed by current interior volume.
    pub fn max_slots(&self) -> usize {
        if self.volume <= 0 {
            0
        } else {
            (self.volume as usize).clamp(1, FOUNDRY_MAX_SLOTS)
        }
    }

    /// Active fuel spec based on coil type and stored fuel/energy.
    pub fn active_fuel(&self) -> Option<recipes::FuelSpec> {
        match self.coil_type {
            CoilType::Fluid if self.fuel_amount > 0 => recipes::liquid_fuel_spec(&self.fuel_fluid),
            CoilType::Energy if self.energy > 0 => recipes::power_coil_spec(&self.power_coil_block),
            _ => None,
        }
    }

    /// Insert one meltable item into the controller's internal slots.
    pub fn insert_item(&mut self, item_id: &str) -> bool {
        if self.slots.len() >= self.max_slots() {
            return false;
        }
        self.slots.push(MeltingSlot::new(item_id));
        true
    }

    /// Advance the foundry simulation by one server tick. Returns `true` if state changed.
    pub fn tick(&mut self) -> bool {
        if !self.formed {
            return false;
        }
        let mut changed = false;
        self.tick_counter = (self.tick_counter + 1) % FOUNDRY_REDETECT_INTERVAL;

        if let Some(fuel) = self.active_fuel() {
            let mut active_slots = 0usize;
            let mut completed = Vec::new();
            for (idx, slot) in self.slots.iter_mut().enumerate() {
                let Some(recipe) = recipes::find_melting_recipe(&slot.item, fuel.temperature) else {
                    continue;
                };
                let needed_space: i32 = recipe.results.iter().map(|r| r.amount).sum();
                if self.tanks.space() < needed_space {
                    continue;
                }
                active_slots += 1;
                slot.progress += fuel.speed;
                changed = true;
                if slot.progress >= slot.required {
                    completed.push((idx, recipe));
                }
            }

            if active_slots > 0 {
                match self.coil_type {
                    CoilType::Fluid => {
                        self.fuel_remainder += fuel.consumption * active_slots as f32;
                        let drain = self.fuel_remainder.floor() as i32;
                        if drain > 0 {
                            self.fuel_remainder -= drain as f32;
                            self.fuel_amount = (self.fuel_amount - drain).max(0);
                        }
                    }
                    CoilType::Energy => {
                        let cost = (fuel.consumption * active_slots as f32).ceil() as i32;
                        self.energy = (self.energy - cost).max(0);
                    }
                    CoilType::Unknown => {}
                }
            }

            // Apply completed melts in reverse order so indices stay valid.
            for (idx, recipe) in completed.into_iter().rev() {
                let needed_space: i32 = recipe.results.iter().map(|r| r.amount).sum();
                if self.tanks.space() >= needed_space {
                    for out in recipe.results {
                        self.tanks.fill(out.fluid, out.amount);
                    }
                    self.slots.remove(idx);
                    changed = true;
                }
            }
        }

        if self.tick_counter % FOUNDRY_TANK_TICK_RATE == 0 && self.tanks.run_alloying() > 0 {
            changed = true;
        }

        changed
    }

    /// Encode fluids as `"fluid=amt;fluid=amt"` for compact NBT persistence.
    pub fn encode_fluids(&self) -> String {
        self.tanks
            .fluids
            .iter()
            .map(|f| format!("{}={}", f.fluid, f.amount))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// Decode fluids from `"fluid=amt;fluid=amt"`.
    pub fn decode_fluids(s: &str) -> Vec<FluidStack> {
        s.split(';')
            .filter_map(|pair| {
                let (id, amt) = pair.split_once('=')?;
                let amount = amt.parse::<i32>().ok()?;
                (amount > 0 && !id.is_empty()).then(|| FluidStack::new(id, amount))
            })
            .collect()
    }

    /// Encode melting slots as `"item@prog;item@prog"`.
    pub fn encode_slots(&self) -> String {
        self.slots
            .iter()
            .map(|s| format!("{}@{:.2}", s.item, s.progress))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// Decode melting slots from `"item@prog;item@prog"`.
    pub fn decode_slots(s: &str) -> Vec<MeltingSlot> {
        s.split(';')
            .filter_map(|pair| {
                let (id, prog) = pair.split_once('@')?;
                let progress = prog.parse::<f32>().ok()?;
                (!id.is_empty()).then(|| MeltingSlot {
                    item: id.to_string(),
                    progress,
                    required: DEFAULT_MELT_REQUIRED,
                })
            })
            .collect()
    }
}

/// Single-fluid Foundry Tank (4,000 mB capacity).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TankState {
    pub fluid: String,
    pub amount: i32,
    pub capacity: i32,
    pub tick_counter: i32,
}

impl Default for TankState {
    fn default() -> Self {
        Self {
            fluid: String::new(),
            amount: 0,
            capacity: FOUNDRY_TANK_CAPACITY,
            tick_counter: 0,
        }
    }
}

impl TankState {
    pub fn space(&self) -> i32 {
        (self.capacity - self.amount).max(0)
    }

    pub fn fill(&mut self, fluid: &str, amount: i32) -> i32 {
        if amount <= 0 || (!self.fluid.is_empty() && self.amount > 0 && self.fluid != fluid) {
            return 0;
        }
        let add = amount.min(self.space());
        if add > 0 {
            self.fluid = fluid.to_string();
            self.amount += add;
        }
        add
    }

    pub fn drain(&mut self, max_amount: i32) -> Option<FluidStack> {
        if max_amount <= 0 || self.amount <= 0 || self.fluid.is_empty() {
            return None;
        }
        let take = self.amount.min(max_amount);
        let id = self.fluid.clone();
        self.amount -= take;
        if self.amount == 0 {
            self.fluid.clear();
        }
        Some(FluidStack::new(id, take))
    }

    /// Transfer up to full capacity into `below` if fluids match. Returns amount moved.
    pub fn drain_into(&mut self, below: &mut TankState) -> i32 {
        if self.amount <= 0 || self.fluid.is_empty() {
            return 0;
        }
        let moved = below.fill(&self.fluid, self.amount);
        self.amount -= moved;
        if self.amount == 0 {
            self.fluid.clear();
        }
        moved
    }
}

/// Foundry Capacitor energy storage (40,000 FE capacity).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacitorState {
    pub energy: i32,
    pub capacity: i32,
}

impl Default for CapacitorState {
    fn default() -> Self {
        Self {
            energy: 0,
            capacity: FOUNDRY_CAPACITOR_CAPACITY,
        }
    }
}

impl CapacitorState {
    pub fn receive(&mut self, amount: i32) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let add = amount.min((self.capacity - self.energy).max(0));
        self.energy += add;
        add
    }

    pub fn extract(&mut self, max_amount: i32) -> i32 {
        if max_amount <= 0 {
            return 0;
        }
        let take = max_amount.min(self.energy);
        self.energy -= take;
        take
    }
}

/// Foundry Tap state matching `FoundryTapBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TapState {
    pub is_active: bool,
    pub last_fluid: String,
    pub activation_counter: i32,
}

impl TapState {
    pub fn toggle(&mut self) {
        self.is_active = !self.is_active;
    }

    /// Periodic redstone check (every 10 ticks).
    pub fn poll_redstone(&mut self, powered: bool) -> bool {
        if self.is_active {
            return false;
        }
        self.activation_counter = (self.activation_counter + 1) % FOUNDRY_TAP_REDSTONE_INTERVAL;
        if self.activation_counter == 0 && powered {
            self.is_active = true;
            return true;
        }
        false
    }
}

/// Compute casting cooling time in ticks (`ceil(amount_mb / FOUNDRY_COOLING_MODIFIER)`).
pub fn cooling_ticks(amount_mb: i32) -> i32 {
    if amount_mb <= 0 {
        return 0;
    }
    ((amount_mb as f64) / FOUNDRY_COOLING_MODIFIER).ceil() as i32
}

/// Casting Table (`is_basin = false`) or Casting Basin (`is_basin = true`) state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastingState {
    pub is_basin: bool,
    pub cast_item: String,
    pub output_item: String,
    pub fluid: String,
    pub fluid_amount: i32,
    pub capacity: i32,
    pub cooling_time: i32,
    pub max_cooling_time: i32,
}

impl CastingState {
    pub fn new(is_basin: bool) -> Self {
        Self {
            is_basin,
            cast_item: String::new(),
            output_item: String::new(),
            fluid: String::new(),
            fluid_amount: 0,
            capacity: CASTING_BUFFER_CAPACITY,
            cooling_time: 0,
            max_cooling_time: 0,
        }
    }

    pub fn is_cooling(&self) -> bool {
        self.cooling_time > 0
    }

    pub fn can_accept_cast(&self) -> bool {
        self.cast_item.is_empty() && self.output_item.is_empty() && self.fluid_amount == 0
    }

    /// Pour up to `amount` mB of `fluid` into the casting buffer. Returns accepted mB.
    pub fn fill(&mut self, fluid: &str, amount: i32) -> i32 {
        if amount <= 0 || !self.output_item.is_empty() || self.is_cooling() {
            return 0;
        }
        if !self.fluid.is_empty() && self.fluid_amount > 0 && self.fluid != fluid {
            return 0;
        }
        let add = amount.min((self.capacity - self.fluid_amount).max(0));
        if add > 0 {
            self.fluid = fluid.to_string();
            self.fluid_amount += add;
        }
        add
    }

    /// Advance casting simulation by one tick. Returns `Some(completed_item_id)` on finish.
    pub fn tick(&mut self) -> Option<String> {
        let cast_opt = (!self.cast_item.is_empty()).then_some(self.cast_item.as_str());

        if self.is_cooling() {
            self.cooling_time -= 1;
            if self.cooling_time == 0 {
                let outcome = recipes::find_casting_recipe(self.is_basin, cast_opt, &self.fluid)?;
                if self.fluid_amount >= outcome.fluid_amount {
                    self.fluid_amount -= outcome.fluid_amount;
                    if self.fluid_amount == 0 {
                        self.fluid.clear();
                    }
                    if outcome.consume_cast {
                        self.cast_item.clear();
                    }
                    self.output_item = outcome.result.clone();
                    self.max_cooling_time = 0;
                    return Some(outcome.result);
                }
            }
            return None;
        }

        if self.output_item.is_empty() && self.fluid_amount > 0 {
            if let Some(outcome) = recipes::find_casting_recipe(self.is_basin, cast_opt, &self.fluid)
                && self.fluid_amount >= outcome.fluid_amount
            {
                let ticks = cooling_ticks(outcome.fluid_amount).max(1);
                self.cooling_time = ticks;
                self.max_cooling_time = ticks;
            }
        }
        None
    }

    /// Take the finished cast output item, if present.
    pub fn take_output(&mut self) -> Option<String> {
        if self.output_item.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut self.output_item))
        }
    }
}

/// Format a fluid quantity in mB using upstream `unit_map.json` units.
///
/// Example: `format_fluid_units("productivemetalworks:molten_iron", 920)` -> `"1 block, 1 ingot, 2 nugget (920 mB)"`.
pub fn format_fluid_units(fluid_id: &str, mut amount: i32) -> String {
    if amount <= 0 {
        return "0 mB".into();
    }
    let orig = amount;
    let units = recipes::fluid_units(fluid_id);
    if units.is_empty() {
        return format!("{orig} mB");
    }
    let mut parts = Vec::new();
    for entry in units.iter().rev() {
        let count = amount / entry.amount;
        if count > 0 {
            parts.push(format!("{count} {}", entry.unit));
            amount %= entry.amount;
        }
    }
    if amount > 0 {
        parts.push(format!("{amount} mB"));
    }
    format!("{} ({orig} mB)", parts.join(", "))
}

/// Parsed `/pmw` subcommand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PmwCommand {
    Info,
    Alloys,
    Unit { fluid: String, amount: i32 },
    Cooling { amount: i32 },
    Recipe { item: String },
    Help,
}

/// Parse a `/pmw ...` command line (with or without leading slash).
pub fn parse_pmw_command(raw: &str) -> Option<PmwCommand> {
    let trimmed = raw.trim().trim_start_matches('/');
    let mut parts = trimmed.split_whitespace();
    let root = parts.next()?;
    if root != "pmw" && root != "metalworks" {
        return None;
    }
    Some(match parts.next() {
        None | Some("info") => PmwCommand::Info,
        Some("alloys") => PmwCommand::Alloys,
        Some("unit") => {
            let fluid = parts.next()?.to_string();
            let amount = parts.next()?.parse::<i32>().ok()?;
            PmwCommand::Unit { fluid, amount }
        }
        Some("cooling") => {
            let amount = parts.next()?.parse::<i32>().ok()?;
            PmwCommand::Cooling { amount }
        }
        Some("recipe") => {
            let item = parts.next()?.to_string();
            PmwCommand::Recipe { item }
        }
        _ => PmwCommand::Help,
    })
}

/// Compute horizontal block offset behind a facing direction (`north|south|east|west`).
pub fn opposite_facing_offset(facing: &str) -> [i32; 3] {
    match facing {
        "north" => [0, 0, 1],
        "south" => [0, 0, -1],
        "east" => [-1, 0, 0],
        "west" => [1, 0, 0],
        _ => [0, 0, 1],
    }
}
