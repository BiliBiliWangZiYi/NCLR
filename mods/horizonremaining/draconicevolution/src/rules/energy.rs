//! Pure-Rust energy rules for Draconic Evolution:
//! Energy Core tiers 1-8, OP storage, Energy Crystal Network, and Flux/Fluid Gates.

use std::collections::BTreeMap;

use super::TechLevel;

/// Maximum Energy Core tier.
pub const MAX_CORE_TIER: u8 = 8;

/// Minimum Energy Core tier that requires advanced stabilizers.
pub const ADV_STABILIZER_TIER: u8 = 5;

/// Maximum block distance from Energy Core center to any stabilizer.
pub const MAX_STABILIZER_DIST: i32 = 16;

/// Exact default capacities from `DEConfig.coreCapacity` (tiers 1 through 8).
pub const CORE_CAPACITIES: [i64; 8] = [
    45_500_000,
    273_000_000,
    1_640_000_000,
    9_880_000_000,
    59_300_000_000,
    356_000_000_000,
    2_140_000_000_000,
    i64::MAX,
];

/// Returns the FE/OP capacity of an Energy Core for tier `1..=8`.
pub const fn core_capacity(tier: u8) -> Option<i64> {
    if tier >= 1 && tier <= MAX_CORE_TIER {
        Some(CORE_CAPACITIES[(tier - 1) as usize])
    } else {
        None
    }
}

/// Returns whether the given Energy Core tier requires advanced (tier 5+) stabilizers.
pub const fn requires_adv_stabilizers(tier: u8) -> bool {
    tier >= ADV_STABILIZER_TIER
}

/// Validates stabilizer distance along a single axis relative to the core center.
pub const fn valid_stabilizer_distance(dist: i32) -> bool {
    dist >= 1 && dist <= MAX_STABILIZER_DIST
}

/// 64-bit signed Energy Storage matching Draconic Evolution's `OPStorageOP`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpStorage {
    pub energy: i64,
    pub capacity: i64,
    pub max_receive: i64,
    pub max_extract: i64,
}

impl OpStorage {
    pub fn new(capacity: i64, max_receive: i64, max_extract: i64) -> Self {
        Self {
            energy: 0,
            capacity: capacity.max(0),
            max_receive: max_receive.max(0),
            max_extract: max_extract.max(0),
        }
    }

    pub fn for_core_tier(tier: u8) -> Option<Self> {
        let cap = core_capacity(tier)?;
        Some(Self::new(cap, i64::MAX, i64::MAX))
    }

    /// Inserts up to `amount` energy and returns the amount actually accepted.
    pub fn insert(&mut self, amount: i64, simulate: bool) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let room = self.capacity.saturating_sub(self.energy);
        let accepted = amount.min(self.max_receive).min(room);
        if !simulate {
            self.energy = self.energy.saturating_add(accepted);
        }
        accepted
    }

    /// Extracts up to `amount` energy and returns the amount actually extracted.
    pub fn extract(&mut self, amount: i64, simulate: bool) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let removed = amount.min(self.max_extract).min(self.energy);
        if !simulate {
            self.energy = self.energy.saturating_sub(removed);
        }
        removed
    }

    /// Fill fraction in `0.0..=1.0`.
    pub fn fill_ratio(&self) -> f64 {
        if self.capacity <= 0 {
            0.0
        } else {
            (self.energy as f64 / self.capacity as f64).clamp(0.0, 1.0)
        }
    }
}

/// Role of an Energy Network Crystal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrystalKind {
    Relay,
    DirectIo,
    WirelessIo,
}

/// Tier specifications for Energy Crystals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrystalSpec {
    pub tier: TechLevel,
    pub max_links: usize,
    pub max_range: i32,
    pub capacity: i64,
    pub transfer_rate: i64,
}

/// Returns crystal stats for the given tier (Draconium/Basic, Wyvern, Draconic).
pub const fn crystal_spec(tier: TechLevel) -> CrystalSpec {
    match tier {
        TechLevel::Draconium => CrystalSpec {
            tier,
            max_links: 8,
            max_range: 32,
            capacity: 256_000,
            transfer_rate: 64_000,
        },
        TechLevel::Wyvern => CrystalSpec {
            tier,
            max_links: 16,
            max_range: 64,
            capacity: 4_096_000,
            transfer_rate: 512_000,
        },
        TechLevel::Draconic | TechLevel::Chaotic => CrystalSpec {
            tier: TechLevel::Draconic,
            max_links: 32,
            max_range: 128,
            capacity: 64_000_000,
            transfer_rate: 16_000_000,
        },
    }
}

/// Reasons why linking two energy crystals can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    SelfLink,
    SourceMissing,
    TargetMissing,
    SourceLinkLimit,
    TargetLinkLimit,
    SourceOutOfRange,
    TargetOutOfRange,
}

/// Node in a clean-room Energy Crystal Network.
#[derive(Debug, Clone)]
pub struct CrystalNode {
    pub pos: [i32; 3],
    pub kind: CrystalKind,
    pub tier: TechLevel,
    pub storage: OpStorage,
    pub links: Vec<[i32; 3]>,
}

impl CrystalNode {
    pub fn new(pos: [i32; 3], kind: CrystalKind, tier: TechLevel) -> Self {
        let spec = crystal_spec(tier);
        Self {
            pos,
            kind,
            tier: spec.tier,
            storage: OpStorage::new(spec.capacity, spec.transfer_rate, spec.transfer_rate),
            links: Vec::new(),
        }
    }
}

/// Euclidean distance between two block positions.
pub fn block_distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    let dx = (a[0] - b[0]) as f64;
    let dy = (a[1] - b[1]) as f64;
    let dz = (a[2] - b[2]) as f64;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Deterministic Energy Crystal Network graph backed by `BTreeMap`.
#[derive(Debug, Default, Clone)]
pub struct CrystalNetwork {
    nodes: BTreeMap<[i32; 3], CrystalNode>,
}

impl CrystalNetwork {
    pub fn add_node(&mut self, node: CrystalNode) {
        self.nodes.insert(node.pos, node);
    }

    pub fn get(&self, pos: [i32; 3]) -> Option<&CrystalNode> {
        self.nodes.get(&pos)
    }

    pub fn get_mut(&mut self, pos: [i32; 3]) -> Option<&mut CrystalNode> {
        self.nodes.get_mut(&pos)
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Toggles a bidirectional link between two crystals (or removes it if already linked).
    pub fn toggle_link(&mut self, a: [i32; 3], b: [i32; 3]) -> Result<bool, LinkError> {
        if a == b {
            return Err(LinkError::SelfLink);
        }
        let na = self.nodes.get(&a).ok_or(LinkError::SourceMissing)?;
        let nb = self.nodes.get(&b).ok_or(LinkError::TargetMissing)?;

        if na.links.contains(&b) {
            if let Some(x) = self.nodes.get_mut(&a) {
                x.links.retain(|p| *p != b);
            }
            if let Some(y) = self.nodes.get_mut(&b) {
                y.links.retain(|p| *p != a);
            }
            return Ok(false);
        }

        let spec_a = crystal_spec(na.tier);
        let spec_b = crystal_spec(nb.tier);
        if na.links.len() >= spec_a.max_links {
            return Err(LinkError::SourceLinkLimit);
        }
        if nb.links.len() >= spec_b.max_links {
            return Err(LinkError::TargetLinkLimit);
        }
        let dist = block_distance(a, b);
        if dist > spec_a.max_range as f64 {
            return Err(LinkError::SourceOutOfRange);
        }
        if dist > spec_b.max_range as f64 {
            return Err(LinkError::TargetOutOfRange);
        }

        self.nodes.get_mut(&a).unwrap().links.push(b);
        self.nodes.get_mut(&b).unwrap().links.push(a);
        Ok(true)
    }

    /// Runs one deterministic energy balancing tick across all linked crystal pairs.
    /// Returns the total energy moved this tick.
    pub fn tick_balance(&mut self) -> i64 {
        let mut edges = Vec::new();
        for (&pos, node) in &self.nodes {
            for &peer in &node.links {
                if pos < peer && self.nodes.contains_key(&peer) {
                    edges.push((pos, peer));
                }
            }
        }
        let mut moved_total = 0i64;
        for (a, b) in edges {
            let (ea, eb, ca, cb, ta, tb) = {
                let na = &self.nodes[&a];
                let nb = &self.nodes[&b];
                (
                    na.storage.energy,
                    nb.storage.energy,
                    na.storage.capacity,
                    nb.storage.capacity,
                    na.storage.max_extract,
                    nb.storage.max_extract,
                )
            };
            if ca == 0 || cb == 0 {
                continue;
            }
            let fa = ea as f64 / ca as f64;
            let fb = eb as f64 / cb as f64;
            let rate = ta.min(tb);
            if fa > fb {
                let diff = ((ea - eb).max(0)) / 2;
                let attempt = diff.max(if ea > 0 && eb < cb { 1 } else { 0 }).min(rate);
                let sim = self.nodes.get_mut(&b).unwrap().storage.insert(attempt, true);
                let taken = self.nodes.get_mut(&a).unwrap().storage.extract(sim, false);
                let added = self.nodes.get_mut(&b).unwrap().storage.insert(taken, false);
                moved_total = moved_total.saturating_add(added);
            } else if fb > fa {
                let diff = ((eb - ea).max(0)) / 2;
                let attempt = diff.max(if eb > 0 && ea < ca { 1 } else { 0 }).min(rate);
                let sim = self.nodes.get_mut(&a).unwrap().storage.insert(attempt, true);
                let taken = self.nodes.get_mut(&b).unwrap().storage.extract(sim, false);
                let added = self.nodes.get_mut(&a).unwrap().storage.insert(taken, false);
                moved_total = moved_total.saturating_add(added);
            }
        }
        moved_total
    }
}

/// Redstone-controlled Flux Gate / Fluid Gate flow limiter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowGate {
    pub flow_low: i64,
    pub flow_high: i64,
    pub override_enabled: bool,
    pub override_value: i64,
}

impl Default for FlowGate {
    fn default() -> Self {
        Self {
            flow_low: 0,
            flow_high: 0,
            override_enabled: false,
            override_value: 0,
        }
    }
}

impl FlowGate {
    /// Active maximum flow rate for a given redstone signal strength `0..=15`.
    pub fn active_flow(&self, signal: u8) -> i64 {
        if self.override_enabled {
            return self.override_value.max(0);
        }
        let s = signal.min(15) as f64 / 15.0;
        let low = self.flow_low.max(0) as f64;
        let high = self.flow_high.max(0) as f64;
        (low + (high - low) * s).round().max(0.0) as i64
    }
}
