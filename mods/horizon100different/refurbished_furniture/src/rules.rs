//! Pure domain rules for MrCrayfish's Furniture Mod: Refurbished.
//!
//! Zero Horizon types — thoroughly unit-tested in `tests/logic/`.
//! Every default constant matches `refurbished_furniture-neoforge-1.21.1-1.0.22.jar`
//! (`Config$Server`, `LinkManager`, `ModItems`, and block entity classes).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "refurbished_furniture";

/// World coordinate `(x, y, z)`.
pub type Pos = [i32; 3];

// ---------------------------------------------------------------------------
// Upstream Config$Server & LinkManager Constants
// ---------------------------------------------------------------------------

/// `Config.Server.Electricity.powerableAreaRadius` (default 80, range 1..=256).
pub const POWERABLE_AREA_RADIUS: i32 = 80;
/// `Config.Server.Electricity.maximumLinksPerElectricityNode` (default 6, range 1..=64).
pub const MAX_LINKS_PER_NODE: usize = 6;
/// `Config.Server.Electricity.maximumLinksPerElectricityGenerator` (default 12, range 1..=64).
pub const MAX_LINKS_PER_GENERATOR: usize = 12;
/// `Config.Server.Electricity.fuelToPowerRatio` (default 16, range 1..=128).
pub const FUEL_TO_POWER_RATIO: u32 = 16;
/// `Config.Server.Electricity.maximumNodesInNetwork` (default 64, range 1..=512).
pub const MAX_NODES_IN_NETWORK: usize = 64;
/// `LinkManager.MAX_LINK_LENGTH` (512.0 blocks).
pub const MAX_LINK_LENGTH: f64 = 512.0;

/// Fluid capacities in millibuckets (1 bucket = 1000 mB).
pub const KITCHEN_SINK_CAPACITY_MB: u32 = 3_000;
pub const BASIN_CAPACITY_MB: u32 = 1_000;
pub const BATH_CAPACITY_MB: u32 = 10_000;
pub const TOILET_CAPACITY_MB: u32 = 1_000;
pub const BUCKET_MB: u32 = 1_000;

/// `Config.Server.Mailing` defaults.
pub const MAX_MAILBOXES_PER_PLAYER: usize = 16;
pub const MAILBOX_ROWS_DEFAULT: usize = 1;
pub const MAILBOX_SLOTS_DEFAULT: usize = MAILBOX_ROWS_DEFAULT * 9;
pub const POST_BOX_SLOTS: usize = 6;
pub const DELIVERY_QUEUE_SIZE: usize = 32;

/// `Config.Server.RecycleBin` defaults.
pub const RECYCLE_PROCESSING_TICKS: u32 = 10;
pub const RECYCLE_XP_PER_ITEM: f64 = 0.05;
pub const RECYCLE_MAX_XP_LEVELS: u32 = 5;

/// `Config.Server.Trampoline.maxBounceHeight` default (8.0 blocks).
pub const TRAMPOLINE_MAX_BOUNCE_HEIGHT: f64 = 8.0;

/// `DoorbellBlockEntity.MAX_NAME_LENGTH`.
pub const DOORBELL_MAX_NAME_LENGTH: usize = 32;

/// Custom recipe type IDs shipped by `refurbished_furniture`.
pub const RECIPE_WORKBENCH: &str = "refurbished_furniture:workbench_constructing";
pub const RECIPE_CUTTING_SLICE: &str = "refurbished_furniture:cutting_board_slicing";
pub const RECIPE_CUTTING_COMBINE: &str = "refurbished_furniture:cutting_board_combining";
pub const RECIPE_OVEN: &str = "refurbished_furniture:oven_baking";
pub const RECIPE_FREEZER: &str = "refurbished_furniture:freezer_solidifying";
pub const RECIPE_FRYING_PAN: &str = "refurbished_furniture:frying_pan_cooking";
pub const RECIPE_TOASTER: &str = "refurbished_furniture:toaster_heating";
pub const RECIPE_MICROWAVE: &str = "refurbished_furniture:microwave_heating";
pub const RECIPE_DOOR_MAT_COPY: &str = "refurbished_furniture:crafting_special_door_mat_copy";

/// All 8 machine recipe types registered via `register_recipe_type` + `register_raw_recipe_serializer`.
pub const MACHINE_RECIPE_TYPES: &[&str] = &[
    RECIPE_WORKBENCH,
    RECIPE_CUTTING_SLICE,
    RECIPE_CUTTING_COMBINE,
    RECIPE_OVEN,
    RECIPE_FREEZER,
    RECIPE_FRYING_PAN,
    RECIPE_TOASTER,
    RECIPE_MICROWAVE,
];

/// Validate a lowercase Horizon resource identifier or namespace.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Strip leading `refurbished_furniture:` prefix if present.
pub fn short_id(full_id: &str) -> &str {
    full_id.strip_prefix("refurbished_furniture:").unwrap_or(full_id)
}

/// Euclidean distance between two block centers.
pub fn block_distance(a: Pos, b: Pos) -> f64 {
    let dx = f64::from(a[0] - b[0]);
    let dy = f64::from(a[1] - b[1]);
    let dz = f64::from(a[2] - b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Whether `target` lies within `radius` (inclusive, cubic Chebyshev area or Euclidean distance).
/// Upstream `ElectricityGenerator` uses a box of radius `powerableAreaRadius` around the generator.
pub fn within_power_area(source: Pos, target: Pos, radius: i32) -> bool {
    (source[0] - target[0]).abs() <= radius
        && (source[1] - target[1]).abs() <= radius
        && (source[2] - target[2]).abs() <= radius
}

// ---------------------------------------------------------------------------
// Food Stats (exact values from ModItems bytecode)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoodSpec {
    pub id: &'static str,
    pub nutrition: u32,
    pub saturation_modifier: f32,
    pub fast: bool,
    pub effect: Option<(&'static str, u32)>,
}

impl FoodSpec {
    /// Total saturation points restored (`2.0 * nutrition * saturation_modifier`).
    pub fn saturation_points(&self) -> f32 {
        2.0 * self.nutrition as f32 * self.saturation_modifier
    }
}

pub const FOODS: &[FoodSpec] = &[
    FoodSpec { id: "refurbished_furniture:bread_slice", nutrition: 1, saturation_modifier: 0.2, fast: true, effect: None },
    FoodSpec { id: "refurbished_furniture:toast", nutrition: 1, saturation_modifier: 0.3, fast: true, effect: None },
    FoodSpec { id: "refurbished_furniture:sweet_berry_jam_toast", nutrition: 6, saturation_modifier: 0.6, fast: false, effect: None },
    FoodSpec { id: "refurbished_furniture:glow_berry_jam_toast", nutrition: 6, saturation_modifier: 0.6, fast: false, effect: None },
    FoodSpec { id: "refurbished_furniture:cheese", nutrition: 2, saturation_modifier: 0.6, fast: false, effect: None },
    FoodSpec { id: "refurbished_furniture:cheese_sandwich", nutrition: 6, saturation_modifier: 0.5, fast: false, effect: None },
    FoodSpec { id: "refurbished_furniture:cheese_toastie", nutrition: 6, saturation_modifier: 0.7, fast: false, effect: None },
    FoodSpec { id: "refurbished_furniture:vegetable_pizza_slice", nutrition: 5, saturation_modifier: 0.8, fast: false, effect: None },
    FoodSpec { id: "refurbished_furniture:meatlovers_pizza_slice", nutrition: 8, saturation_modifier: 0.8, fast: false, effect: Some(("minecraft:haste", 100)) },
];

pub fn food_spec(id: &str) -> Option<&'static FoodSpec> {
    FOODS.iter().find(|f| f.id == id)
}

// ---------------------------------------------------------------------------
// Block Classification & Slot Counts
// ---------------------------------------------------------------------------

pub fn is_generator(id: &str) -> bool {
    short_id(id).ends_with("_electricity_generator")
}
pub fn is_stove(id: &str) -> bool {
    matches!(short_id(id), "dark_stove" | "light_stove")
}
pub fn is_microwave(id: &str) -> bool {
    matches!(short_id(id), "dark_microwave" | "light_microwave")
}
pub fn is_toaster(id: &str) -> bool {
    matches!(short_id(id), "dark_toaster" | "light_toaster")
}
pub fn is_freezer(id: &str) -> bool {
    matches!(short_id(id), "dark_freezer" | "light_freezer")
}
pub fn is_fridge(id: &str) -> bool {
    matches!(short_id(id), "dark_fridge" | "light_fridge")
}
pub fn is_grill(id: &str) -> bool {
    short_id(id).ends_with("_grill")
}
pub fn is_frying_pan(id: &str) -> bool {
    short_id(id) == "frying_pan"
}
pub fn is_recycle_bin(id: &str) -> bool {
    short_id(id) == "recycle_bin"
}
pub fn is_workbench(id: &str) -> bool {
    short_id(id) == "workbench"
}
pub fn is_cutting_board(id: &str) -> bool {
    short_id(id).ends_with("_cutting_board")
}
pub fn is_plate(id: &str) -> bool {
    short_id(id) == "plate"
}
pub fn is_storage_jar(id: &str) -> bool {
    short_id(id).ends_with("_storage_jar")
}
pub fn is_mailbox(id: &str) -> bool {
    short_id(id).ends_with("_mail_box")
}
pub fn is_post_box(id: &str) -> bool {
    short_id(id) == "post_box"
}
pub fn is_lamp(id: &str) -> bool {
    short_id(id).ends_with("_lamp")
}
pub fn is_ceiling_light(id: &str) -> bool {
    matches!(short_id(id), "dark_ceiling_light" | "light_ceiling_light")
}
pub fn is_lightswitch(id: &str) -> bool {
    matches!(short_id(id), "dark_lightswitch" | "light_lightswitch")
}
pub fn is_ceiling_fan(id: &str) -> bool {
    short_id(id).ends_with("_ceiling_fan")
}
pub fn is_doorbell(id: &str) -> bool {
    short_id(id) == "doorbell"
}
pub fn is_television(id: &str) -> bool {
    short_id(id) == "television"
}
pub fn is_computer(id: &str) -> bool {
    short_id(id) == "computer"
}
pub fn is_range_hood(id: &str) -> bool {
    matches!(short_id(id), "dark_range_hood" | "light_range_hood")
}
pub fn is_trampoline(id: &str) -> bool {
    short_id(id).ends_with("_trampoline")
}
pub fn is_sittable(id: &str) -> bool {
    let s = short_id(id);
    s.ends_with("_chair") || s.ends_with("_sofa") || s.ends_with("_stool") || s.ends_with("_toilet")
}
pub fn is_heat_source(id: &str) -> bool {
    is_stove(id)
        || matches!(
            id,
            "minecraft:campfire" | "minecraft:soul_campfire" | "minecraft:magma_block" | "minecraft:lava" | "minecraft:fire"
        )
}
pub fn is_electricity_node(id: &str) -> bool {
    is_generator(id)
        || is_stove(id)
        || is_microwave(id)
        || is_toaster(id)
        || is_freezer(id)
        || is_recycle_bin(id)
        || is_workbench(id)
        || is_lamp(id)
        || is_ceiling_light(id)
        || is_lightswitch(id)
        || is_ceiling_fan(id)
        || is_doorbell(id)
        || is_television(id)
        || is_computer(id)
        || is_range_hood(id)
}

/// Exact container slot counts from upstream block entity classes.
pub fn container_slot_count(id: &str) -> Option<usize> {
    let s = short_id(id);
    if s.ends_with("_crate") || s.ends_with("_storage_cabinet") || s.ends_with("_kitchen_storage_cabinet") || is_fridge(id) {
        Some(27)
    } else if s.ends_with("_cooler") || s.ends_with("_drawer") || s.ends_with("_kitchen_drawer") || is_mailbox(id) {
        Some(9)
    } else if is_storage_jar(id) {
        Some(18)
    } else if is_workbench(id) {
        Some(12)
    } else if is_grill(id) {
        Some(9)
    } else if is_post_box(id) {
        Some(POST_BOX_SLOTS)
    } else if is_stove(id) {
        Some(6) // 3 input + 3 output
    } else if is_cutting_board(id) {
        Some(5)
    } else if is_recycle_bin(id) {
        Some(3)
    } else if is_freezer(id) || is_microwave(id) || is_toaster(id) {
        Some(2) // 1 input + 1 output (or 2 toast slots)
    } else if is_generator(id) || is_frying_pan(id) || is_plate(id) {
        Some(1)
    } else {
        None
    }
}

/// Exact fluid capacity in mB for plumbing fixtures.
pub fn fluid_capacity_mb(id: &str) -> Option<u32> {
    let s = short_id(id);
    if s.ends_with("_kitchen_sink") {
        Some(KITCHEN_SINK_CAPACITY_MB)
    } else if s.ends_with("_basin") {
        Some(BASIN_CAPACITY_MB)
    } else if s.ends_with("_bath") {
        Some(BATH_CAPACITY_MB)
    } else if s.ends_with("_toilet") {
        Some(TOILET_CAPACITY_MB)
    } else {
        None
    }
}

/// Seat Y offset above block origin for sittable furniture.
pub fn seat_y_offset(id: &str) -> Option<f64> {
    let s = short_id(id);
    if s.ends_with("_chair") {
        Some(0.5625)
    } else if s.ends_with("_sofa") {
        Some(0.5)
    } else if s.ends_with("_stool") {
        Some(0.5)
    } else if s.ends_with("_toilet") {
        Some(0.4375)
    } else {
        None
    }
}

/// Furnace burn times (in ticks) for common fuels used by the Electricity Generator.
pub fn vanilla_fuel_burn_ticks(item_id: &str) -> u32 {
    match item_id {
        "minecraft:lava_bucket" => 20_000,
        "minecraft:coal_block" => 16_000,
        "minecraft:dried_kelp_block" => 4_000,
        "minecraft:blaze_rod" => 2_400,
        "minecraft:coal" | "minecraft:charcoal" => 1_600,
        "minecraft:bamboo_mosaic" | "minecraft:oak_planks" | "minecraft:spruce_planks" | "minecraft:birch_planks"
        | "minecraft:jungle_planks" | "minecraft:acacia_planks" | "minecraft:dark_oak_planks"
        | "minecraft:mangrove_planks" | "minecraft:cherry_planks" | "minecraft:crimson_planks"
        | "minecraft:warped_planks" | "minecraft:oak_log" | "minecraft:spruce_log" | "minecraft:birch_log"
        | "minecraft:jungle_log" | "minecraft:acacia_log" | "minecraft:dark_oak_log" => 300,
        "minecraft:stick" | "minecraft:bamboo" => 100,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Electricity Network Graph Solver
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Source,
    Module,
    Switch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeEntry {
    pub kind: NodeKind,
    /// Generator fuel energy remaining (ticks). Always 0 for non-sources.
    pub energy: u32,
    /// Total energy from the last consumed fuel item.
    pub total_energy: u32,
    /// Enabled toggle (for generators and lightswitches).
    pub enabled: bool,
    /// Computed: is this node currently receiving power from a non-overloaded source?
    pub powered: bool,
    /// Computed (sources only): true when reachable nodes exceed `MAX_NODES_IN_NETWORK`.
    pub overloaded: bool,
    /// Computed (sources only): number of module/switch nodes reachable from this generator.
    pub node_count: usize,
    /// Set of connected source positions feeding this node.
    pub sources: BTreeSet<Pos>,
    /// Bidirectional neighbor links.
    pub links: BTreeSet<Pos>,
}

impl NodeEntry {
    pub fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            energy: 0,
            total_energy: 0,
            enabled: true,
            powered: false,
            overloaded: false,
            node_count: 0,
            sources: BTreeSet::new(),
            links: BTreeSet::new(),
        }
    }

    pub fn max_links(&self) -> usize {
        match self.kind {
            NodeKind::Source => MAX_LINKS_PER_GENERATOR,
            NodeKind::Module | NodeKind::Switch => MAX_LINKS_PER_NODE,
        }
    }

    /// True if power can traverse through this node to neighbors.
    /// Switches gate power flow when turned off (`enabled == false`).
    pub fn allows_traversal(&self) -> bool {
        match self.kind {
            NodeKind::Switch => self.enabled,
            NodeKind::Source | NodeKind::Module => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    SamePosition,
    MissingNode(Pos),
    AlreadyLinked,
    TooFar(u32),
    NodeLinkLimitReached(Pos),
    TwoSources,
}

#[derive(Debug, Clone)]
pub struct ElectricityNetwork {
    nodes: BTreeMap<(String, Pos), NodeEntry>,
    pub powerable_radius: i32,
    pub max_nodes_in_network: usize,
    pub free_generator_power: bool,
    pub everything_is_powered: bool,
}

impl Default for ElectricityNetwork {
    fn default() -> Self {
        Self::new()
    }
}

impl ElectricityNetwork {
    pub fn new() -> Self {
        Self {
            nodes: BTreeMap::new(),
            powerable_radius: POWERABLE_AREA_RADIUS,
            max_nodes_in_network: MAX_NODES_IN_NETWORK,
            free_generator_power: false,
            everything_is_powered: false,
        }
    }

    pub fn ensure_node(&mut self, dim: &str, pos: Pos, kind: NodeKind) -> &mut NodeEntry {
        self.nodes
            .entry((dim.to_string(), pos))
            .or_insert_with(|| NodeEntry::new(kind))
    }

    pub fn get(&self, dim: &str, pos: Pos) -> Option<&NodeEntry> {
        self.nodes.get(&(dim.to_string(), pos))
    }

    pub fn get_mut(&mut self, dim: &str, pos: Pos) -> Option<&mut NodeEntry> {
        self.nodes.get_mut(&(dim.to_string(), pos))
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn link_count(&self) -> usize {
        self.nodes.values().map(|n| n.links.len()).sum::<usize>() / 2
    }

    pub fn generator_count(&self) -> usize {
        self.nodes.values().filter(|n| n.kind == NodeKind::Source).count()
    }

    pub fn powered_count(&self) -> usize {
        self.nodes.values().filter(|n| n.powered).count()
    }

    pub fn remove_node(&mut self, dim: &str, pos: Pos) {
        let key = (dim.to_string(), pos);
        let Some(removed) = self.nodes.remove(&key) else { return };
        for neighbor in removed.links {
            if let Some(n) = self.nodes.get_mut(&(dim.to_string(), neighbor)) {
                n.links.remove(&pos);
            }
        }
        self.recompute(dim);
    }

    pub fn link(&mut self, dim: &str, a: Pos, b: Pos) -> Result<(), LinkError> {
        if a == b {
            return Err(LinkError::SamePosition);
        }
        let ka = (dim.to_string(), a);
        let kb = (dim.to_string(), b);
        let na = self.nodes.get(&ka).ok_or(LinkError::MissingNode(a))?;
        let nb = self.nodes.get(&kb).ok_or(LinkError::MissingNode(b))?;
        if na.kind == NodeKind::Source && nb.kind == NodeKind::Source {
            return Err(LinkError::TwoSources);
        }
        if na.links.contains(&b) {
            return Err(LinkError::AlreadyLinked);
        }
        let dist = block_distance(a, b);
        if dist > MAX_LINK_LENGTH || !within_power_area(a, b, self.powerable_radius) {
            return Err(LinkError::TooFar(dist.round() as u32));
        }
        if na.links.len() >= na.max_links() {
            return Err(LinkError::NodeLinkLimitReached(a));
        }
        if nb.links.len() >= nb.max_links() {
            return Err(LinkError::NodeLinkLimitReached(b));
        }
        self.nodes.get_mut(&ka).unwrap().links.insert(b);
        self.nodes.get_mut(&kb).unwrap().links.insert(a);
        self.recompute(dim);
        Ok(())
    }

    pub fn unlink(&mut self, dim: &str, a: Pos, b: Pos) -> bool {
        let removed_a = self.nodes.get_mut(&(dim.to_string(), a)).map(|n| n.links.remove(&b)).unwrap_or(false);
        let removed_b = self.nodes.get_mut(&(dim.to_string(), b)).map(|n| n.links.remove(&a)).unwrap_or(false);
        if removed_a || removed_b {
            self.recompute(dim);
            true
        } else {
            false
        }
    }

    pub fn toggle_link(&mut self, dim: &str, a: Pos, b: Pos) -> Result<bool, LinkError> {
        if self.nodes.get(&(dim.to_string(), a)).is_some_and(|n| n.links.contains(&b)) {
            self.unlink(dim, a, b);
            Ok(false)
        } else {
            self.link(dim, a, b)?;
            Ok(true)
        }
    }

    /// Add fuel burn time (vanilla furnace ticks) to a generator, scaled by `FUEL_TO_POWER_RATIO`.
    pub fn add_fuel(&mut self, dim: &str, pos: Pos, burn_ticks: u32) -> u32 {
        if burn_ticks == 0 {
            return 0;
        }
        let added = burn_ticks.saturating_mul(FUEL_TO_POWER_RATIO);
        if let Some(node) = self.nodes.get_mut(&(dim.to_string(), pos))
            && node.kind == NodeKind::Source
        {
            node.energy = node.energy.saturating_add(added);
            node.total_energy = added;
            self.recompute(dim);
            return added;
        }
        0
    }

    /// Toggle a generator or lightswitch enabled state and recompute network power.
    pub fn toggle_enabled(&mut self, dim: &str, pos: Pos) -> Option<bool> {
        let state = {
            let node = self.nodes.get_mut(&(dim.to_string(), pos))?;
            node.enabled = !node.enabled;
            node.enabled
        };
        self.recompute(dim);
        Some(state)
    }

    /// Advance every generator by one tick. Returns `(pos, powered_now)` changes.
    pub fn tick_dim(&mut self, dim: &str) -> Vec<(Pos, bool)> {
        let before: BTreeMap<Pos, bool> = self
            .nodes
            .iter()
            .filter(|((d, _), _)| d == dim)
            .map(|((_, p), n)| (*p, n.powered))
            .collect();

        let mut dirty = false;
        for ((d, _), node) in &mut self.nodes {
            if d != dim || node.kind != NodeKind::Source {
                continue;
            }
            if node.enabled && !node.overloaded && !self.free_generator_power && node.energy > 0 {
                node.energy -= 1;
                if node.energy == 0 {
                    dirty = true;
                }
            }
        }
        if dirty {
            self.recompute(dim);
        }
        self.nodes
            .iter()
            .filter(|((d, _), _)| d == dim)
            .filter_map(|((_, p), n)| {
                let was = before.get(p).copied().unwrap_or(false);
                (was != n.powered).then_some((*p, n.powered))
            })
            .collect()
    }

    /// Recompute BFS power flow for all nodes in `dim`.
    pub fn recompute(&mut self, dim: &str) {
        let dim_positions: Vec<Pos> = self
            .nodes
            .keys()
            .filter(|(d, _)| d == dim)
            .map(|(_, p)| *p)
            .collect();
        for pos in &dim_positions {
            if let Some(n) = self.nodes.get_mut(&(dim.to_string(), *pos)) {
                n.powered = self.everything_is_powered;
                n.overloaded = false;
                n.node_count = 0;
                n.sources.clear();
            }
        }
        let sources: Vec<Pos> = dim_positions
            .iter()
            .copied()
            .filter(|p| self.nodes.get(&(dim.to_string(), *p)).is_some_and(|n| n.kind == NodeKind::Source))
            .collect();

        for src in sources {
            let (enabled, has_energy) = {
                let n = &self.nodes[&(dim.to_string(), src)];
                (n.enabled, n.energy > 0 || self.free_generator_power)
            };
            // BFS to measure network size and discover reachable nodes within radius.
            let mut visited: BTreeSet<Pos> = BTreeSet::new();
            let mut queue: VecDeque<Pos> = VecDeque::new();
            visited.insert(src);
            queue.push_back(src);
            while let Some(cur) = queue.pop_front() {
                let Some(entry) = self.nodes.get(&(dim.to_string(), cur)) else { continue };
                if cur != src && !entry.allows_traversal() {
                    continue;
                }
                let neighbors: Vec<Pos> = entry.links.iter().copied().collect();
                for next in neighbors {
                    if !visited.contains(&next) && within_power_area(src, next, self.powerable_radius) {
                        visited.insert(next);
                        queue.push_back(next);
                    }
                }
            }
            let reachable_modules = visited.len().saturating_sub(1);
            let overloaded = reachable_modules > self.max_nodes_in_network;
            let active = enabled && has_energy && !overloaded;
            if let Some(sn) = self.nodes.get_mut(&(dim.to_string(), src)) {
                sn.node_count = reachable_modules;
                sn.overloaded = overloaded;
                sn.powered = active || self.everything_is_powered;
            }
            for p in visited {
                if p == src {
                    continue;
                }
                if let Some(n) = self.nodes.get_mut(&(dim.to_string(), p)) {
                    n.sources.insert(src);
                    if active {
                        n.powered = true;
                    }
                }
            }
        }
    }

    pub fn is_powered(&self, dim: &str, pos: Pos) -> bool {
        self.everything_is_powered
            || self.nodes.get(&(dim.to_string(), pos)).is_some_and(|n| n.powered)
    }

    /// Nearest node position within `max_dist` blocks of `origin` in `dim`.
    pub fn nearest_node(&self, dim: &str, origin: Pos, max_dist: f64, only_source: bool) -> Option<Pos> {
        self.nodes
            .iter()
            .filter(|((d, _), n)| d == dim && (!only_source || n.kind == NodeKind::Source))
            .filter_map(|((_, p), _)| {
                let dist = block_distance(origin, *p);
                (dist <= max_dist).then_some((*p, dist))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    }
}

// ---------------------------------------------------------------------------
// Recipes (lightweight zero-dep JSON parsing for Horizon recipes_of_type)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleRecipe {
    pub id: String,
    pub ingredient: String,
    pub result_id: String,
    pub result_count: u32,
    pub time: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombiningRecipe {
    pub id: String,
    pub ingredients: Vec<String>,
    pub result_id: String,
    pub result_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialReq {
    pub id: String,
    pub is_tag: bool,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbenchRecipe {
    pub id: String,
    pub materials: Vec<MaterialReq>,
    pub result_id: String,
    pub result_count: u32,
}

/// Extract a JSON string value for key `"key"` from a slice (simple, non-nested safe helper).
pub fn json_str_field<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let idx = src.find(&needle)?;
    let rest = src[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Extract a JSON integer value for key `"key"`.
pub fn json_u32_field(src: &str, key: &str) -> Option<u32> {
    let needle = format!("\"{key}\"");
    let idx = src.find(&needle)?;
    let rest = src[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Extract the balanced `{...}` object body following `"key":`.
pub fn json_obj_field<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let idx = src.find(&needle)?;
    let rest = src[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let mut depth = 0i32;
    for (i, ch) in rest.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Extract the balanced `[...]` array body following `"key":`.
pub fn json_arr_field<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let idx = src.find(&needle)?;
    let rest = src[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if !rest.starts_with('[') {
        return None;
    }
    let mut depth = 0i32;
    for (i, ch) in rest.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_objects(arr: &str) -> Vec<&str> {
    let inner = arr.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(arr);
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = None;
    for (i, ch) in inner.char_indices() {
        match ch {
            '{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0
                    && let Some(s) = start.take()
                {
                    out.push(&inner[s..=i]);
                }
            }
            _ => {}
        }
    }
    out
}

/// Parse an ingredient object (`{"item":"..."}` or `{"tag":"..."}`) or bare string.
fn parse_ing_entry(obj: &str) -> Option<(String, bool)> {
    if let Some(item) = json_str_field(obj, "item") {
        return Some((item.to_string(), false));
    }
    if let Some(tag) = json_str_field(obj, "tag") {
        return Some((tag.to_string(), true));
    }
    None
}

pub fn parse_simple_recipe(id: &str, json: &str, default_time: u32) -> Option<SimpleRecipe> {
    let ing_obj = json_obj_field(json, "ingredient")?;
    let (ingredient, _) = parse_ing_entry(ing_obj)?;
    let res_obj = json_obj_field(json, "result")?;
    let result_id = json_str_field(res_obj, "id")?.to_string();
    let result_count = json_u32_field(res_obj, "count").unwrap_or(1);
    let time = json_u32_field(json, "time").unwrap_or(default_time);
    Some(SimpleRecipe { id: id.to_string(), ingredient, result_id, result_count, time })
}

pub fn parse_combining_recipe(id: &str, json: &str) -> Option<CombiningRecipe> {
    let arr = json_arr_field(json, "ingredients")?;
    let mut ingredients = Vec::new();
    for obj in split_top_level_objects(arr) {
        let (ing, _) = parse_ing_entry(obj)?;
        ingredients.push(ing);
    }
    if ingredients.is_empty() {
        return None;
    }
    let res_obj = json_obj_field(json, "result")?;
    let result_id = json_str_field(res_obj, "id")?.to_string();
    let result_count = json_u32_field(res_obj, "count").unwrap_or(1);
    Some(CombiningRecipe { id: id.to_string(), ingredients, result_id, result_count })
}

pub fn parse_workbench_recipe(id: &str, json: &str) -> Option<WorkbenchRecipe> {
    let arr = json_arr_field(json, "materials")?;
    let mut materials = Vec::new();
    for obj in split_top_level_objects(arr) {
        let count = json_u32_field(obj, "count").unwrap_or(1);
        let ing_obj = json_obj_field(obj, "ingredient")?;
        let (mid, is_tag) = parse_ing_entry(ing_obj)?;
        materials.push(MaterialReq { id: mid, is_tag, count });
    }
    let res_obj = json_obj_field(json, "result")?;
    let result_id = json_str_field(res_obj, "id")?.to_string();
    let result_count = json_u32_field(res_obj, "count").unwrap_or(1);
    Some(WorkbenchRecipe { id: id.to_string(), materials, result_id, result_count })
}

/// Blockstate boolean property representing a block's active/powered visual state.
/// Matches the exact upstream blockstate JSON properties declared via `state_properties`.
pub fn active_state_property(block_id: &str) -> Option<&'static str> {
    if is_frying_pan(block_id) {
        Some("lit")
    } else if is_generator(block_id)
        || is_toaster(block_id)
        || is_lamp(block_id)
        || is_ceiling_light(block_id)
        || is_ceiling_fan(block_id)
        || is_television(block_id)
        || is_computer(block_id)
        || is_range_hood(block_id)
        || is_lightswitch(block_id)
    {
        Some("powered")
    } else {
        None
    }
}

/// Check if a player's inventory map (`item_id -> count`) satisfies a `WorkbenchRecipe`.
pub fn can_craft_workbench(recipe: &WorkbenchRecipe, inv: &BTreeMap<String, u32>) -> bool {
    can_craft_workbench_with(recipe, inv, |tag| vec![tag.to_string()])
}

/// Tag-aware workbench crafting check. Returns exact `(item_id, count)` deductions when craftable.
pub fn plan_workbench_craft<F>(
    recipe: &WorkbenchRecipe,
    inv: &BTreeMap<String, u32>,
    resolve_tag: F,
) -> Option<Vec<(String, u32)>>
where
    F: Fn(&str) -> Vec<String>,
{
    let mut remaining = inv.clone();
    let mut deductions = Vec::new();
    for req in &recipe.materials {
        let mut need = req.count;
        if req.is_tag {
            let candidates = resolve_tag(&req.id);
            for item_id in candidates {
                if need == 0 {
                    break;
                }
                let avail = remaining.get(&item_id).copied().unwrap_or(0);
                if avail > 0 {
                    let take = avail.min(need);
                    *remaining.get_mut(&item_id).unwrap() -= take;
                    deductions.push((item_id, take));
                    need -= take;
                }
            }
        } else {
            let avail = remaining.get(&req.id).copied().unwrap_or(0);
            if avail >= need {
                *remaining.get_mut(&req.id).unwrap() -= need;
                deductions.push((req.id.clone(), need));
                need = 0;
            }
        }
        if need > 0 {
            return None;
        }
    }
    Some(deductions)
}

/// Tag-aware boolean check for whether `inv` can craft `recipe`.
pub fn can_craft_workbench_with<F>(
    recipe: &WorkbenchRecipe,
    inv: &BTreeMap<String, u32>,
    resolve_tag: F,
) -> bool
where
    F: Fn(&str) -> Vec<String>,
{
    plan_workbench_craft(recipe, inv, resolve_tag).is_some()
}

// ---------------------------------------------------------------------------
// Appliance Processing State Machines
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessingSlot {
    pub item_id: String,
    pub progress: u32,
    pub total_time: u32,
    pub result_id: String,
    pub result_count: u32,
}

impl ProcessingSlot {
    pub fn new(item_id: impl Into<String>, result_id: impl Into<String>, result_count: u32, total_time: u32) -> Self {
        Self {
            item_id: item_id.into(),
            progress: 0,
            total_time: total_time.max(1),
            result_id: result_id.into(),
            result_count: result_count.max(1),
        }
    }

    /// Advance by 1 tick. Returns `Some((result_id, result_count))` when finished.
    pub fn tick(&mut self) -> Option<(String, u32)> {
        self.progress = self.progress.saturating_add(1);
        if self.progress >= self.total_time {
            Some((self.result_id.clone(), self.result_count))
        } else {
            None
        }
    }
}

/// Total vanilla Minecraft XP points needed to reach `level` (for levels 0..=16).
pub fn total_xp_for_level(level: u32) -> f64 {
    let l = f64::from(level);
    if level <= 16 {
        l * l + 6.0 * l
    } else if level <= 31 {
        2.5 * l * l - 40.5 * l + 360.0
    } else {
        4.5 * l * l - 162.5 * l + 2220.0
    }
}

#[derive(Debug, Clone)]
pub struct RecycleBinState {
    pub queue: VecDeque<String>,
    pub progress: u32,
    pub stored_xp: f64,
    pub recycled_count: u64,
}

impl Default for RecycleBinState {
    fn default() -> Self {
        Self { queue: VecDeque::new(), progress: 0, stored_xp: 0.0, recycled_count: 0 }
    }
}

impl RecycleBinState {
    pub fn max_xp(&self) -> f64 {
        total_xp_for_level(RECYCLE_MAX_XP_LEVELS)
    }

    pub fn insert(&mut self, item_id: impl Into<String>) {
        self.queue.push_back(item_id.into());
    }

    /// Tick recycling when powered. Returns true if an item finished recycling.
    pub fn tick(&mut self, powered: bool) -> bool {
        if !powered || self.queue.is_empty() {
            self.progress = 0;
            return false;
        }
        self.progress += 1;
        if self.progress >= RECYCLE_PROCESSING_TICKS {
            self.progress = 0;
            self.queue.pop_front();
            self.recycled_count += 1;
            self.stored_xp = (self.stored_xp + RECYCLE_XP_PER_ITEM).min(self.max_xp());
            true
        } else {
            false
        }
    }

    /// Withdraw whole XP points, retaining fractional remainder.
    pub fn withdraw_xp(&mut self) -> u32 {
        let whole = self.stored_xp.floor() as u32;
        self.stored_xp -= f64::from(whole);
        whole
    }
}

/// Cutting board holds up to 5 stacked items for slicing or combining.
#[derive(Debug, Clone, Default)]
pub struct CuttingBoardState {
    pub stack: Vec<String>,
}

impl CuttingBoardState {
    pub const MAX_ITEMS: usize = 5;

    pub fn push(&mut self, item_id: impl Into<String>) -> bool {
        if self.stack.len() >= Self::MAX_ITEMS {
            return false;
        }
        self.stack.push(item_id.into());
        true
    }

    pub fn pop(&mut self) -> Option<String> {
        self.stack.pop()
    }

    /// Match and apply a slicing recipe to the single top item.
    pub fn try_slice(&mut self, recipes: &[SimpleRecipe]) -> Option<(String, u32)> {
        let top = self.stack.last()?;
        let found = recipes.iter().find(|r| r.ingredient == *top)?;
        self.stack.pop();
        Some((found.result_id.clone(), found.result_count))
    }

    /// Match and apply a combining recipe when the stacked items match in exact order.
    pub fn try_combine(&mut self, recipes: &[CombiningRecipe]) -> Option<(String, u32)> {
        let found = recipes.iter().find(|r| r.ingredients == self.stack)?;
        self.stack.clear();
        Some((found.result_id.clone(), found.result_count))
    }
}

// ---------------------------------------------------------------------------
// Plumbing Fluid Tank
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidTank {
    pub capacity_mb: u32,
    pub water_mb: u32,
    pub dispense_water: bool,
}

impl FluidTank {
    pub fn new(capacity_mb: u32) -> Self {
        Self { capacity_mb, water_mb: 0, dispense_water: true }
    }

    pub fn fill_bucket(&mut self) -> bool {
        if self.water_mb + BUCKET_MB <= self.capacity_mb {
            self.water_mb += BUCKET_MB;
            true
        } else {
            false
        }
    }

    pub fn drain_bucket(&mut self) -> bool {
        if self.water_mb >= BUCKET_MB {
            self.water_mb -= BUCKET_MB;
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Mailing & Post Box System
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagePayload {
    pub sender: u128,
    pub sender_name: String,
    pub message: String,
    pub items: Vec<(String, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxEntry {
    pub owner: u128,
    pub name: String,
    pub dim: String,
    pub pos: Pos,
    pub queue: VecDeque<PackagePayload>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    MailboxLimitReached,
    MailboxNotFound,
    QueueFull,
    EmptyPackage,
    BannedInventoryItem(String),
}

#[derive(Debug, Clone, Default)]
pub struct MailSystem {
    mailboxes: BTreeMap<(String, Pos), MailboxEntry>,
}

impl MailSystem {
    pub fn register_mailbox(&mut self, owner: u128, name: impl Into<String>, dim: &str, pos: Pos) -> Result<(), MailError> {
        let count = self.mailboxes.values().filter(|m| m.owner == owner).count();
        let key = (dim.to_string(), pos);
        if !self.mailboxes.contains_key(&key) && count >= MAX_MAILBOXES_PER_PLAYER {
            return Err(MailError::MailboxLimitReached);
        }
        let clean = truncate_chars(name.into().trim(), 32);
        self.mailboxes.insert(
            key,
            MailboxEntry {
                owner,
                name: if clean.is_empty() { "Mailbox".to_string() } else { clean },
                dim: dim.to_string(),
                pos,
                queue: VecDeque::new(),
            },
        );
        Ok(())
    }

    pub fn remove_mailbox(&mut self, dim: &str, pos: Pos) -> Option<MailboxEntry> {
        self.mailboxes.remove(&(dim.to_string(), pos))
    }

    pub fn list_for_owner(&self, owner: u128) -> Vec<&MailboxEntry> {
        self.mailboxes.values().filter(|m| m.owner == owner).collect()
    }

    pub fn list_all(&self) -> Vec<&MailboxEntry> {
        self.mailboxes.values().collect()
    }

    pub fn send_to_name(&mut self, recipient_name: &str, payload: PackagePayload) -> Result<Pos, MailError> {
        if payload.items.is_empty() {
            return Err(MailError::EmptyPackage);
        }
        for (id, _) in &payload.items {
            if is_banned_package_item(id) {
                return Err(MailError::BannedInventoryItem(id.clone()));
            }
        }
        let mb = self
            .mailboxes
            .values_mut()
            .find(|m| m.name.eq_ignore_ascii_case(recipient_name))
            .ok_or(MailError::MailboxNotFound)?;
        if mb.queue.len() >= DELIVERY_QUEUE_SIZE {
            return Err(MailError::QueueFull);
        }
        let pos = mb.pos;
        mb.queue.push_back(payload);
        Ok(pos)
    }

    pub fn take_next(&mut self, dim: &str, pos: Pos) -> Option<PackagePayload> {
        self.mailboxes.get_mut(&(dim.to_string(), pos))?.queue.pop_front()
    }
}

/// Ban shulker boxes and nested packages when `banSendingItemsWithInventories = true`.
pub fn is_banned_package_item(item_id: &str) -> bool {
    item_id.ends_with("shulker_box") || item_id == "refurbished_furniture:package" || item_id == "minecraft:bundle"
}

pub fn truncate_chars(s: &str, max_len: usize) -> String {
    s.chars().take(max_len).collect()
}

// ---------------------------------------------------------------------------
// Seating, Trampoline & Television Rules
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct SeatingRegistry {
    occupied: BTreeMap<(String, Pos), u128>,
}

impl SeatingRegistry {
    pub fn sit(&mut self, dim: &str, pos: Pos, player: u128) -> bool {
        let key = (dim.to_string(), pos);
        if self.occupied.contains_key(&key) {
            return false;
        }
        self.vacate_player(player);
        self.occupied.insert(key, player);
        true
    }

    pub fn vacate_pos(&mut self, dim: &str, pos: Pos) -> Option<u128> {
        self.occupied.remove(&(dim.to_string(), pos))
    }

    pub fn vacate_player(&mut self, player: u128) -> Option<Pos> {
        let found = self.occupied.iter().find(|(_, p)| **p == player).map(|(k, _)| k.clone())?;
        self.occupied.remove(&found);
        Some(found.1)
    }

    pub fn seat_of(&self, player: u128) -> Option<Pos> {
        self.occupied.iter().find(|(_, p)| **p == player).map(|((_, pos), _)| *pos)
    }

    pub fn occupant(&self, dim: &str, pos: Pos) -> Option<u128> {
        self.occupied.get(&(dim.to_string(), pos)).copied()
    }
}

/// Compute upward bounce velocity for a trampoline given incoming fall distance,
/// capped so the resulting apex never exceeds `TRAMPOLINE_MAX_BOUNCE_HEIGHT` (8.0 blocks).
pub fn trampoline_bounce_velocity(fall_distance: f64, max_height: f64) -> f64 {
    let clamped_height = (fall_distance.max(1.2) * 1.15).min(max_height);
    // Approximate gravity g = 0.08 blocks/tick^2 -> v = sqrt(2 * g * h)
    (2.0 * 0.08 * clamped_height).sqrt()
}

pub const TV_CHANNELS: &[&str] = &["Sunset Plains", "Fireplace", "Ocean Waves", "Retro Static", "Nether Vista"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TelevisionState {
    pub channel: usize,
}

impl Default for TelevisionState {
    fn default() -> Self {
        Self { channel: 0 }
    }
}

impl TelevisionState {
    pub fn next_channel(&mut self) -> &'static str {
        self.channel = (self.channel + 1) % TV_CHANNELS.len();
        TV_CHANNELS[self.channel]
    }

    pub fn current_name(&self, thundering: bool) -> &'static str {
        if thundering {
            "No Signal (Thunderstorm)"
        } else {
            TV_CHANNELS[self.channel % TV_CHANNELS.len()]
        }
    }
}
