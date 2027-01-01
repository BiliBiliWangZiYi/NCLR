//! Pure domain rules, constants, math, and state machines for ExtendedAE.
//!
//! Zero Horizon types — unit-tested standalone in `tests/logic/`.

pub const MOD_ID: &str = "extendedae";

// --- Exact EAEConfig defaults & bounds (from EAEConfig.class) ---
pub const DEFAULT_EX_BUS_SPEED: u32 = 8;
pub const MIN_EX_BUS_SPEED: u32 = 2;
pub const MAX_EX_BUS_SPEED: u32 = 128;

pub const DEFAULT_INFINITY_CELL_COST: f64 = 8.0;
pub const MIN_INFINITY_CELL_COST: f64 = 0.1;
pub const MAX_INFINITY_CELL_COST: f64 = 64.0;

pub const DEFAULT_WIRELESS_MAX_RANGE: f64 = 1000.0;
pub const MIN_WIRELESS_MAX_RANGE: f64 = 10.0;
pub const MAX_WIRELESS_MAX_RANGE: f64 = 10_000.0;

pub const DEFAULT_WIRELESS_POWER_MULTIPLIER: f64 = 1.0;
pub const MIN_WIRELESS_POWER_MULTIPLIER: f64 = 0.0;
pub const MAX_WIRELESS_POWER_MULTIPLIER: f64 = 100.0;

pub const DEFAULT_MODIFIER_MULTIPLIERS: [u32; 4] = [2, 3, 5, 7];

pub const DEFAULT_OVERSIZE_MULTIPLIER: u32 = 16;
pub const MIN_OVERSIZE_MULTIPLIER: u32 = 2;
pub const MAX_OVERSIZE_MULTIPLIER: u32 = 4096;

pub const DEFAULT_ALLOW_ASSEMBLER_CIRCUITS: bool = true;

pub const DEFAULT_ASSEMBLER_MATRIX_SIZE: i32 = 6;
pub const MIN_ASSEMBLER_MATRIX_SIZE: i32 = 3;
pub const MAX_ASSEMBLER_MATRIX_SIZE: i32 = 16;

// --- Exact machine constants (from Tile*.class) ---
pub const BUDDING_GROWTH_CHANCE: u32 = 3; // 1 in 3 random ticks
pub const BUDDING_DECAY_CHANCE: u32 = 10; // 1 in 10 growths

pub const CRYSTAL_FIXER_POWER_MAX: u32 = 8000;
pub const CRYSTAL_FIXER_MAX_PROGRESS: u32 = 100;
pub const CRYSTAL_FIXER_CHANCE_SCALE: u32 = 10_000;

pub const CRYSTAL_ASSEMBLER_SLOTS: usize = 9;
pub const CRYSTAL_ASSEMBLER_TANK_CAP: u32 = 16_000;
pub const CRYSTAL_ASSEMBLER_POWER_MAX: u32 = 8000;
pub const CRYSTAL_ASSEMBLER_MAX_PROGRESS: u32 = 200;

pub const CIRCUIT_CUTTER_POWER_MAX: u32 = 8000;
pub const CIRCUIT_CUTTER_MAX_PROGRESS: u32 = 200;

pub const WIRELESS_HUB_MAX_PORTS: usize = 8;

pub const EX_DRIVE_CELL_SLOTS: usize = 20;
pub const EX_INTERFACE_SLOTS: usize = 36;
pub const EX_PATTERN_PROVIDER_SLOTS: usize = 36;
pub const EX_MOLECULAR_ASSEMBLER_THREADS: usize = 8;
pub const EX_INSCRIBER_THREADS: usize = 4;
pub const EX_INSCRIBER_STACK_SIZE: u32 = 64;
pub const EX_CHARGER_THREADS: usize = 4;
pub const EX_CHARGER_POWER_MAX: u32 = 3200;
pub const EX_IO_PORT_CELL_SLOTS: usize = 6;
pub const INGREDIENT_BUFFER_SLOTS: usize = 36;
pub const INGREDIENT_BUFFER_FLUID_CAP: u64 = 64_000;
pub const CANER_POWER_MAX: u32 = 3200;
pub const CANER_POWER_USAGE: u32 = 80;
pub const PACKING_TAPE_DURABILITY: u32 = 64;

pub const MATRIX_MIN_SPAN: i32 = 2; // max - min >= 2 => at least 3x3x3
pub const MATRIX_CRAFTER_THREADS: usize = 8;
pub const MATRIX_CRAFTER_MAX_BUFF: usize = 128;
pub const MATRIX_CRAFTER_COOL_TIME: u32 = 100;
pub const MATRIX_PATTERN_SLOTS: usize = 36;

/// All 35 block IDs (without namespace) registered by ExtendedAE.
pub const BLOCK_IDS: &[&str] = &[
    "assembler_matrix_crafter",
    "assembler_matrix_frame",
    "assembler_matrix_glass",
    "assembler_matrix_pattern",
    "assembler_matrix_speed",
    "assembler_matrix_wall",
    "caner",
    "circuit_cutter",
    "crystal_assembler",
    "crystal_fixer",
    "entro_block",
    "entro_budding_fully",
    "entro_budding_half",
    "entro_budding_hardly",
    "entro_budding_mostly",
    "entro_cluster",
    "entro_cluster_large",
    "entro_cluster_medium",
    "entro_cluster_small",
    "ex_charger",
    "ex_drive",
    "ex_emc_interface",
    "ex_inscriber",
    "ex_interface",
    "ex_io_port",
    "ex_molecular_assembler",
    "ex_pattern_provider",
    "fishbig",
    "ingredient_buffer",
    "machine_frame",
    "mddyue",
    "oversize_interface",
    "silicon_block",
    "wireless_connect",
    "wireless_hub",
];

/// Validate a Horizon namespace/resource identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// ExtendedAE runtime configuration matching `EAEConfig`.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub ex_bus_speed: u32,
    pub inf_cell_cost: f64,
    pub wireless_max_range: f64,
    pub wireless_power_multiplier: f64,
    pub modifier_multipliers: [u32; 4],
    pub oversize_multiplier: u32,
    pub allow_assembler_circuits: bool,
    pub assembler_matrix_size: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ex_bus_speed: DEFAULT_EX_BUS_SPEED,
            inf_cell_cost: DEFAULT_INFINITY_CELL_COST,
            wireless_max_range: DEFAULT_WIRELESS_MAX_RANGE,
            wireless_power_multiplier: DEFAULT_WIRELESS_POWER_MULTIPLIER,
            modifier_multipliers: DEFAULT_MODIFIER_MULTIPLIERS,
            oversize_multiplier: DEFAULT_OVERSIZE_MULTIPLIER,
            allow_assembler_circuits: DEFAULT_ALLOW_ASSEMBLER_CIRCUITS,
            assembler_matrix_size: DEFAULT_ASSEMBLER_MATRIX_SIZE,
        }
    }
}

impl Config {
    /// Clamp all fields to `EAEConfig`'s declared NeoForge ranges.
    pub fn clamped(mut self) -> Self {
        self.ex_bus_speed = self.ex_bus_speed.clamp(MIN_EX_BUS_SPEED, MAX_EX_BUS_SPEED);
        self.inf_cell_cost = self
            .inf_cell_cost
            .clamp(MIN_INFINITY_CELL_COST, MAX_INFINITY_CELL_COST);
        self.wireless_max_range = self
            .wireless_max_range
            .clamp(MIN_WIRELESS_MAX_RANGE, MAX_WIRELESS_MAX_RANGE);
        self.wireless_power_multiplier = self
            .wireless_power_multiplier
            .clamp(MIN_WIRELESS_POWER_MULTIPLIER, MAX_WIRELESS_POWER_MULTIPLIER);
        self.oversize_multiplier = self
            .oversize_multiplier
            .clamp(MIN_OVERSIZE_MULTIPLIER, MAX_OVERSIZE_MULTIPLIER);
        self.assembler_matrix_size = self
            .assembler_matrix_size
            .clamp(MIN_ASSEMBLER_MATRIX_SIZE, MAX_ASSEMBLER_MATRIX_SIZE);
        self
    }

    /// Per-slot stack limit for an Oversize Interface.
    pub fn oversize_slot_limit(&self, base_limit: u64) -> u64 {
        base_limit.saturating_mul(u64::from(self.oversize_multiplier))
    }

    /// Pattern multiplier at index `0..4`, falling back to `DEFAULT_MODIFIER_MULTIPLIERS`.
    pub fn pattern_modifier_number(&self, index: usize) -> u32 {
        self.modifier_multipliers
            .get(index)
            .copied()
            .unwrap_or(DEFAULT_MODIFIER_MULTIPLIERS[0])
    }
}

/// Exact port of `FCUtil.speedCardMap(cards, base)`.
pub fn speed_card_map(cards: u32, base: u32) -> u32 {
    let mult = match cards {
        0 => 2,
        1 => 3,
        2 => 5,
        3 => 10,
        _ => 50,
    };
    base.saturating_mul(mult)
}

/// Ticks required to reach `max_progress` at the given speed card count (ceiling division).
pub fn ticks_for_machine(max_progress: u32, speed_cards: u32) -> u32 {
    let per_tick = speed_card_map(speed_cards, 1).max(1);
    max_progress.div_ceil(per_tick)
}

// --- Entro Budding & Cluster Growth ---

/// Degrade one stage of Entro budding fluix (`BlockBuddingEntro.degradeBudding`).
pub fn degrade_entro_budding(block_id: &str) -> Option<&'static str> {
    match block_id {
        "extendedae:entro_budding_fully" => Some("extendedae:entro_budding_mostly"),
        "extendedae:entro_budding_mostly" => Some("extendedae:entro_budding_half"),
        "extendedae:entro_budding_half" => Some("extendedae:entro_budding_hardly"),
        "extendedae:entro_budding_hardly" => Some("minecraft:quartz_block"),
        _ => None,
    }
}

/// Whether `block_id` is one of the four budding Entro blocks.
pub fn is_entro_budding(block_id: &str) -> bool {
    matches!(
        block_id,
        "extendedae:entro_budding_fully"
            | "extendedae:entro_budding_mostly"
            | "extendedae:entro_budding_half"
            | "extendedae:entro_budding_hardly"
    )
}

/// Next cluster growth stage for `neighbor_id` (`BlockBuddingEntro.canClusterGrow`).
/// Returns `None` if the neighbor is blocked or already fully grown.
pub fn next_entro_cluster_stage(neighbor_id: &str) -> Option<&'static str> {
    match neighbor_id {
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" => {
            Some("extendedae:entro_cluster_small")
        }
        "extendedae:entro_cluster_small" => Some("extendedae:entro_cluster_medium"),
        "extendedae:entro_cluster_medium" => Some("extendedae:entro_cluster_large"),
        "extendedae:entro_cluster_large" => Some("extendedae:entro_cluster"),
        _ => None,
    }
}

/// Cardinal direction offsets in standard Minecraft order.
pub const DIRECTIONS: [([i32; 3], &str); 6] = [
    ([0, -1, 0], "down"),
    ([0, 1, 0], "up"),
    ([0, 0, -1], "north"),
    ([0, 0, 1], "south"),
    ([-1, 0, 0], "west"),
    ([1, 0, 0], "east"),
];

/// Compute the outcome of a single random tick on an Entro budding block.
/// `growth_roll` is `0..BUDDING_GROWTH_CHANCE`; `dir_index` is `0..6`; `decay_roll` is `0..BUDDING_DECAY_CHANCE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuddingTickOutcome {
    pub grow_dir: Option<usize>,
    pub new_cluster_block: Option<&'static str>,
    pub degraded_self: Option<&'static str>,
}

pub fn evaluate_entro_random_tick(
    self_block_id: &str,
    neighbor_block_id: &str,
    growth_roll: u32,
    dir_index: usize,
    decay_roll: u32,
) -> BuddingTickOutcome {
    if !is_entro_budding(self_block_id) || growth_roll % BUDDING_GROWTH_CHANCE != 0 {
        return BuddingTickOutcome {
            grow_dir: None,
            new_cluster_block: None,
            degraded_self: None,
        };
    }
    let Some(next_stage) = next_entro_cluster_stage(neighbor_block_id) else {
        return BuddingTickOutcome {
            grow_dir: None,
            new_cluster_block: None,
            degraded_self: None,
        };
    };
    let degraded = if decay_roll % BUDDING_DECAY_CHANCE == 0 {
        degrade_entro_budding(self_block_id)
    } else {
        None
    };
    BuddingTickOutcome {
        grow_dir: Some(dir_index % 6),
        new_cluster_block: Some(next_stage),
        degraded_self: degraded,
    }
}

// --- Crystal Fixer ---

/// A built-in Crystal Fixer recipe matching `data/extendedae/recipe/fixer/*.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixerRecipe {
    pub input: &'static str,
    pub output: &'static str,
    pub fuel: &'static str,
    /// Success chance out of `CRYSTAL_FIXER_CHANCE_SCALE` (10,000).
    pub chance: u32,
}

pub const FIXER_RECIPES: &[FixerRecipe] = &[
    FixerRecipe {
        input: "ae2:damaged_budding_quartz",
        output: "ae2:chipped_budding_quartz",
        fuel: "ae2:charged_certus_quartz_crystal",
        chance: 8000,
    },
    FixerRecipe {
        input: "ae2:chipped_budding_quartz",
        output: "ae2:flawed_budding_quartz",
        fuel: "ae2:charged_certus_quartz_crystal",
        chance: 8000,
    },
    FixerRecipe {
        input: "ae2:flawed_budding_quartz",
        output: "ae2:flawless_budding_quartz",
        fuel: "ae2:charged_certus_quartz_crystal",
        chance: 500,
    },
    FixerRecipe {
        input: "extendedae:entro_budding_hardly",
        output: "extendedae:entro_budding_half",
        fuel: "c:dusts/ender_pearl",
        chance: 7000,
    },
    FixerRecipe {
        input: "extendedae:entro_budding_half",
        output: "extendedae:entro_budding_mostly",
        fuel: "c:dusts/ender_pearl",
        chance: 7000,
    },
    FixerRecipe {
        input: "extendedae:entro_budding_mostly",
        output: "extendedae:entro_budding_fully",
        fuel: "c:dusts/ender_pearl",
        chance: 7000,
    },
];

pub fn find_fixer_recipe(target_block: &str) -> Option<&'static FixerRecipe> {
    FIXER_RECIPES.iter().find(|r| r.input == target_block)
}

/// Pure state machine for a Crystal Fixer block entity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrystalFixerState {
    pub progress: u32,
    pub energy: u32,
    pub fuel_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixerTickResult {
    Idle,
    Working { progress: u32 },
    Succeeded { output: &'static str },
    Failed,
}

impl CrystalFixerState {
    /// Advance Crystal Fixer by one tick.
    /// `progress_step` in ExtendedAE is randomly 2 or 3 (`RandomSource.nextInt(2, 4)`).
    /// `chance_roll` is `0..10_000`.
    pub fn tick(
        &mut self,
        target_block: &str,
        progress_step: u32,
        chance_roll: u32,
    ) -> FixerTickResult {
        let Some(recipe) = find_fixer_recipe(target_block) else {
            self.progress = 0;
            return FixerTickResult::Idle;
        };
        if self.fuel_count == 0 {
            self.progress = 0;
            return FixerTickResult::Idle;
        }
        let step = progress_step.clamp(1, 100);
        self.progress = self.progress.saturating_add(step);
        if self.progress < CRYSTAL_FIXER_MAX_PROGRESS {
            return FixerTickResult::Working {
                progress: self.progress,
            };
        }
        self.progress = 0;
        self.fuel_count = self.fuel_count.saturating_sub(1);
        if chance_roll % CRYSTAL_FIXER_CHANCE_SCALE < recipe.chance {
            FixerTickResult::Succeeded {
                output: recipe.output,
            }
        } else {
            FixerTickResult::Failed
        }
    }
}

// --- Wireless Connector & Hub ---

/// Euclidean distance between two 3D block coordinates.
pub fn block_distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    let dx = f64::from(a[0] - b[0]);
    let dy = f64::from(a[1] - b[1]);
    let dz = f64::from(a[2] - b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Exact energy discount from Energy Cards (`TileWirelessConnector.calculateDisc`).
pub fn wireless_discount(energy_cards: u32, greater_energy_cards: u32) -> f64 {
    (0.1 * f64::from(energy_cards) + 0.2 * f64::from(greater_energy_cards)).clamp(0.0, 1.0)
}

/// Exact wireless connector idle AE/t power usage (`TileWirelessConnector.updatePowerUsage`).
pub fn wireless_link_power(
    distance: f64,
    energy_cards: u32,
    greater_energy_cards: u32,
    power_multiplier: f64,
) -> f64 {
    let factor = 1.0 - wireless_discount(energy_cards, greater_energy_cards);
    let d = distance.max(std::f64::consts::E);
    let base = (d * d.ln() * factor).max(1.0);
    base * power_multiplier
}

/// Idle power usage for an unconnected connector/hub.
pub fn wireless_idle_power(power_multiplier: f64) -> f64 {
    power_multiplier
}

/// Result of attempting to pair two wireless nodes.
#[derive(Debug, Clone, PartialEq)]
pub enum WirelessLinkError {
    SamePosition,
    DifferentDimension,
    OutOfRange { distance: f64, max_range: f64 },
    HubFull,
}

/// Validate a link between two wireless endpoints.
pub fn validate_wireless_link(
    dim_a: &str,
    pos_a: [i32; 3],
    dim_b: &str,
    pos_b: [i32; 3],
    max_range: f64,
) -> Result<f64, WirelessLinkError> {
    if dim_a != dim_b {
        return Err(WirelessLinkError::DifferentDimension);
    }
    if pos_a == pos_b {
        return Err(WirelessLinkError::SamePosition);
    }
    let dist = block_distance(pos_a, pos_b);
    if dist > max_range {
        return Err(WirelessLinkError::OutOfRange {
            distance: dist,
            max_range,
        });
    }
    Ok(dist)
}

/// Tracks up to 8 ports on a Wireless Hub (`TileWirelessHub`).
#[derive(Debug, Clone, PartialEq)]
pub struct WirelessHubState {
    pub ports: [Option<(String, [i32; 3])>; WIRELESS_HUB_MAX_PORTS],
    pub energy_cards: u32,
    pub greater_energy_cards: u32,
}

impl Default for WirelessHubState {
    fn default() -> Self {
        Self {
            ports: Default::default(),
            energy_cards: 0,
            greater_energy_cards: 0,
        }
    }
}

impl WirelessHubState {
    pub fn allocate_port(&mut self, dim: String, target: [i32; 3]) -> Result<usize, WirelessLinkError> {
        if let Some(idx) = self.ports.iter().position(|p| p.is_none()) {
            self.ports[idx] = Some((dim, target));
            Ok(idx)
        } else {
            Err(WirelessLinkError::HubFull)
        }
    }

    pub fn kill_port(&mut self, port: usize) -> Option<(String, [i32; 3])> {
        self.ports.get_mut(port).and_then(Option::take)
    }

    pub fn connected_count(&self) -> usize {
        self.ports.iter().filter(|p| p.is_some()).count()
    }

    /// Total idle AE/t draw across all connected ports (`TileWirelessHub.updatePowerUsage`).
    pub fn total_power_usage(&self, self_pos: [i32; 3], power_multiplier: f64) -> f64 {
        let mut total = 0.0;
        let mut any = false;
        for target in self.ports.iter().flatten() {
            let d = block_distance(self_pos, target.1);
            total += wireless_link_power(
                d,
                self.energy_cards,
                self.greater_energy_cards,
                power_multiplier,
            );
            any = true;
        }
        if any {
            total
        } else {
            wireless_idle_power(power_multiplier)
        }
    }
}

/// 17 AE2 dye/channel colors used by `wireless_connect` and `wireless_hub` (`0..=16`).
pub fn ae_color_name(color_id: u8) -> &'static str {
    match color_id {
        0 => "white",
        1 => "light_gray",
        2 => "gray",
        3 => "black",
        4 => "lime",
        5 => "yellow",
        6 => "orange",
        7 => "brown",
        8 => "red",
        9 => "pink",
        10 => "magenta",
        11 => "purple",
        12 => "blue",
        13 => "light_blue",
        14 => "cyan",
        15 => "green",
        _ => "fluix",
    }
}

// --- Assembler Matrix Multiblock ---

/// Checks whether the bounding-box span satisfies `CalculatorAssemblerMatrix.checkMultiblockScale`.
pub fn check_matrix_scale(min: [i32; 3], max: [i32; 3], max_size: i32) -> bool {
    let dx = max[0] - min[0];
    let dy = max[1] - min[1];
    let dz = max[2] - min[2];
    (MATRIX_MIN_SPAN..=max_size).contains(&dx)
        && (MATRIX_MIN_SPAN..=max_size).contains(&dy)
        && (MATRIX_MIN_SPAN..=max_size).contains(&dz)
}

/// Role of a block position inside an Assembler Matrix cuboid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatrixCellRole {
    Edge,
    Face,
    Interior,
}

pub fn matrix_cell_role(pos: [i32; 3], min: [i32; 3], max: [i32; 3]) -> MatrixCellRole {
    let on_x = pos[0] == min[0] || pos[0] == max[0];
    let on_y = pos[1] == min[1] || pos[1] == max[1];
    let on_z = pos[2] == min[2] || pos[2] == max[2];
    let faces = u8::from(on_x) + u8::from(on_y) + u8::from(on_z);
    match faces {
        2 | 3 => MatrixCellRole::Edge,
        1 => MatrixCellRole::Face,
        _ => MatrixCellRole::Interior,
    }
}

/// Computed stats for a validated Assembler Matrix multiblock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixSummary {
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub crafters: u32,
    pub patterns: u32,
    pub speed_cores: u32,
}

impl MatrixSummary {
    pub fn total_threads(&self) -> usize {
        self.crafters as usize * MATRIX_CRAFTER_THREADS
    }

    pub fn total_pattern_slots(&self) -> usize {
        self.patterns as usize * MATRIX_PATTERN_SLOTS
    }

    pub fn dimensions(&self) -> [i32; 3] {
        [
            self.max[0] - self.min[0] + 1,
            self.max[1] - self.min[1] + 1,
            self.max[2] - self.min[2] + 1,
        ]
    }
}

/// Validate a cuboid of blocks against Assembler Matrix rules.
pub fn validate_matrix<F>(min: [i32; 3], max: [i32; 3], max_size: i32, mut block_at: F) -> Result<MatrixSummary, &'static str>
where
    F: FnMut([i32; 3]) -> Option<String>,
{
    if !check_matrix_scale(min, max, max_size) {
        return Err("Assembler Matrix dimensions out of range (3x3x3 to max+1 cubed)");
    }
    let mut crafters = 0u32;
    let mut patterns = 0u32;
    let mut speed_cores = 0u32;

    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                let p = [x, y, z];
                let Some(id) = block_at(p) else {
                    return Err("Unloaded or missing block inside Assembler Matrix");
                };
                match matrix_cell_role(p, min, max) {
                    MatrixCellRole::Edge => {
                        if id != "extendedae:assembler_matrix_frame" {
                            return Err("Matrix edges must be Assembler Matrix Frames");
                        }
                    }
                    MatrixCellRole::Face => {
                        if id != "extendedae:assembler_matrix_wall"
                            && id != "extendedae:assembler_matrix_glass"
                        {
                            return Err("Matrix faces must be Assembler Matrix Walls or Glass");
                        }
                    }
                    MatrixCellRole::Interior => match id.as_str() {
                        "extendedae:assembler_matrix_crafter" => crafters += 1,
                        "extendedae:assembler_matrix_pattern" => patterns += 1,
                        "extendedae:assembler_matrix_speed" => speed_cores += 1,
                        _ => {
                            return Err(
                                "Matrix interior must contain only Crafter, Pattern, or Speed Cores",
                            );
                        }
                    },
                }
            }
        }
    }
    Ok(MatrixSummary {
        min,
        max,
        crafters,
        patterns,
        speed_cores,
    })
}

// --- Processing Machine State Machine (Crystal Assembler / Circuit Cutter) ---

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineProgress {
    pub progress: u32,
    pub max_progress: u32,
    pub speed_cards: u32,
    pub working: bool,
}

impl MachineProgress {
    pub fn crystal_assembler() -> Self {
        Self {
            progress: 0,
            max_progress: CRYSTAL_ASSEMBLER_MAX_PROGRESS,
            speed_cards: 0,
            working: false,
        }
    }

    pub fn circuit_cutter() -> Self {
        Self {
            progress: 0,
            max_progress: CIRCUIT_CUTTER_MAX_PROGRESS,
            speed_cards: 0,
            working: false,
        }
    }

    /// Tick once. Returns `true` when a craft completes this tick.
    pub fn tick(&mut self, can_run: bool) -> bool {
        if !can_run {
            self.progress = 0;
            self.working = false;
            return false;
        }
        self.working = true;
        self.progress = self
            .progress
            .saturating_add(speed_card_map(self.speed_cards, 1));
        if self.progress >= self.max_progress {
            self.progress = 0;
            true
        } else {
            false
        }
    }

    /// Comparator signal in `0..=15`.
    pub fn analog_output(&self) -> u8 {
        if self.max_progress == 0 || !self.working {
            return 0;
        }
        ((u64::from(self.progress) * 15) / u64::from(self.max_progress)).min(15) as u8
    }
}

// --- Void Cell ---

/// Exact modes of `com.glodblock.github.extendedae.api.VoidMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoidMode {
    #[default]
    Trash,
    MatterBalls,
    Singularity,
}

impl VoidMode {
    pub fn next(self) -> Self {
        match self {
            Self::Trash => Self::MatterBalls,
            Self::MatterBalls => Self::Singularity,
            Self::Singularity => Self::Trash,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Trash => "trash",
            Self::MatterBalls => "matter_balls",
            Self::Singularity => "singularity",
        }
    }

    /// Exact AE2 `CondenserOutput.requiredPower` thresholds.
    pub fn required_energy(self) -> u64 {
        match self {
            Self::Trash => 0,
            Self::MatterBalls => 256,
            Self::Singularity => 256_000,
        }
    }

    pub fn output_item(self) -> Option<&'static str> {
        match self {
            Self::Trash => None,
            Self::MatterBalls => Some("ae2:matter_ball"),
            Self::Singularity => Some("ae2:singularity"),
        }
    }

    /// Absorb `amount` voided items, returning how many output items were produced and remaining energy.
    pub fn absorb(self, current_energy: u64, amount: u64) -> (u64, u64) {
        let req = self.required_energy();
        if req == 0 {
            return (0, 0);
        }
        let total = current_energy.saturating_add(amount);
        (total / req, total % req)
    }
}

// --- Pattern Modifier ---

/// Scale a pattern item amount by `factor`. Division fails cleanly when not evenly divisible.
pub fn scale_pattern_amount(amount: u64, factor: u32, multiply: bool) -> Option<u64> {
    if factor == 0 {
        return None;
    }
    if multiply {
        amount.checked_mul(u64::from(factor))
    } else if amount % u64::from(factor) == 0 {
        Some(amount / u64::from(factor))
    } else {
        None
    }
}

/// Built-in standalone Circuit Slicer recipes matching `data/extendedae/recipe/cutter/*.json`.
pub struct CutterRecipe {
    pub input: &'static str,
    pub output: &'static str,
    pub count: u32,
}

pub const CUTTER_RECIPES: &[CutterRecipe] = &[
    CutterRecipe {
        input: "ae2:quartz_block",
        output: "ae2:printed_calculation_processor",
        count: 4,
    },
    CutterRecipe {
        input: "extendedae:entro_block",
        output: "extendedae:concurrent_processor_print",
        count: 4,
    },
    CutterRecipe {
        input: "extendedae:silicon_block",
        output: "ae2:printed_silicon",
        count: 9,
    },
    CutterRecipe {
        input: "minecraft:gold_block",
        output: "ae2:printed_logic_processor",
        count: 9,
    },
    CutterRecipe {
        input: "minecraft:diamond_block",
        output: "ae2:printed_engineering_processor",
        count: 9,
    },
    CutterRecipe {
        input: "extendedae:fishbig",
        output: "minecraft:pufferfish",
        count: 8,
    },
    CutterRecipe {
        input: "extendedae:mddyue",
        output: "minecraft:egg",
        count: 8,
    },
];

pub fn find_cutter_recipe(input_id: &str) -> Option<&'static CutterRecipe> {
    CUTTER_RECIPES.iter().find(|r| r.input == input_id)
}

/// Returns whether a block ID can be packed with ME Packing Tape (defaults to ExtendedAE machines).
pub fn is_packable_device(block_id: &str) -> bool {
    matches!(
        block_id,
        "extendedae:crystal_assembler"
            | "extendedae:circuit_cutter"
            | "extendedae:crystal_fixer"
            | "extendedae:caner"
            | "extendedae:ingredient_buffer"
            | "extendedae:ex_charger"
            | "extendedae:ex_drive"
            | "extendedae:ex_inscriber"
            | "extendedae:ex_io_port"
            | "extendedae:ex_interface"
            | "extendedae:ex_emc_interface"
            | "extendedae:oversize_interface"
            | "extendedae:ex_molecular_assembler"
            | "extendedae:ex_pattern_provider"
            | "extendedae:wireless_connect"
            | "extendedae:wireless_hub"
    )
}
