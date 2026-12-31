//! Pure-Rust wire network, loss, capacitor, and electrical shock rules for Immersive Engineering.
//!
//! Zero Horizon types — unit-tested directly in `tests/logic`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Category of an IE wire connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WireCategory {
    LowVoltage,
    MediumVoltage,
    HighVoltage,
    Structure,
    Redstone,
}

/// Wire types matching `IEWireTypes` and `IEServerConfig.Wires` defaults from IE 12.4.2-194.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WireKind {
    Copper,
    Electrum,
    Steel,
    CopperInsulated,
    ElectrumInsulated,
    StructureRope,
    StructureSteel,
    Redstone,
}

impl WireKind {
    /// All player-placeable wire types.
    pub const ALL: [WireKind; 8] = [
        WireKind::Copper,
        WireKind::Electrum,
        WireKind::Steel,
        WireKind::CopperInsulated,
        WireKind::ElectrumInsulated,
        WireKind::StructureRope,
        WireKind::StructureSteel,
        WireKind::Redstone,
    ];

    /// Unique registry/coil item name.
    pub const fn id(self) -> &'static str {
        match self {
            WireKind::Copper => "immersiveengineering:wirecoil_copper",
            WireKind::Electrum => "immersiveengineering:wirecoil_electrum",
            WireKind::Steel => "immersiveengineering:wirecoil_steel",
            WireKind::CopperInsulated => "immersiveengineering:wirecoil_copper_ins",
            WireKind::ElectrumInsulated => "immersiveengineering:wirecoil_electrum_ins",
            WireKind::StructureRope => "immersiveengineering:wirecoil_structure_rope",
            WireKind::StructureSteel => "immersiveengineering:wirecoil_structure_steel",
            WireKind::Redstone => "immersiveengineering:wirecoil_redstone",
        }
    }

    /// Resolve a wire kind from its coil item ID.
    pub fn from_coil_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Compatibility category (connectors only accept matching categories).
    pub const fn category(self) -> WireCategory {
        match self {
            WireKind::Copper | WireKind::CopperInsulated => WireCategory::LowVoltage,
            WireKind::Electrum | WireKind::ElectrumInsulated => WireCategory::MediumVoltage,
            WireKind::Steel => WireCategory::HighVoltage,
            WireKind::StructureRope | WireKind::StructureSteel => WireCategory::Structure,
            WireKind::Redstone => WireCategory::Redstone,
        }
    }

    /// Maximum connection span in blocks (`IEServerConfig.Wires`).
    pub const fn max_length(self) -> u32 {
        match self {
            WireKind::Copper
            | WireKind::CopperInsulated
            | WireKind::Electrum
            | WireKind::ElectrumInsulated => 16,
            WireKind::Steel
            | WireKind::StructureRope
            | WireKind::StructureSteel
            | WireKind::Redstone => 32,
        }
    }

    /// Maximum energy transfer per tick in IF/t (0 for non-power wires).
    pub const fn transfer_rate(self) -> u32 {
        match self {
            WireKind::Copper | WireKind::CopperInsulated => 2048,
            WireKind::Electrum | WireKind::ElectrumInsulated => 8192,
            WireKind::Steel => 32768,
            WireKind::StructureRope | WireKind::StructureSteel | WireKind::Redstone => 0,
        }
    }

    /// Energy loss fraction per block of wire length (`IEServerConfig.Wires`).
    pub const fn loss_per_block(self) -> f64 {
        match self {
            WireKind::Copper | WireKind::CopperInsulated => 0.0125,
            WireKind::Electrum | WireKind::ElectrumInsulated => 0.003,
            WireKind::Steel => 0.0008,
            WireKind::StructureRope | WireKind::StructureSteel | WireKind::Redstone => 0.0,
        }
    }

    /// Whether touching an energized wire of this type can shock living entities.
    pub const fn is_shocking(self) -> bool {
        matches!(self, WireKind::Copper | WireKind::Electrum | WireKind::Steel)
    }

    /// Base shock damage before distance/Faraday attenuation.
    pub const fn shock_damage(self) -> f32 {
        match self {
            WireKind::Copper => 2.0,
            WireKind::Electrum => 4.0,
            WireKind::Steel => 8.0,
            _ => 0.0,
        }
    }

    /// Visual catenary sag factor (clean-room geometric constant).
    pub const fn slack(self) -> f64 {
        match self {
            WireKind::Copper | WireKind::CopperInsulated => 1.005,
            WireKind::Electrum | WireKind::ElectrumInsulated => 1.01,
            WireKind::Steel => 1.02,
            WireKind::StructureRope => 1.015,
            WireKind::StructureSteel => 1.01,
            WireKind::Redstone => 1.008,
        }
    }

    /// Display name for feedback readouts.
    pub const fn label(self) -> &'static str {
        match self {
            WireKind::Copper => "LV Copper Wire",
            WireKind::Electrum => "MV Electrum Wire",
            WireKind::Steel => "HV Steel Wire",
            WireKind::CopperInsulated => "LV Insulated Copper Wire",
            WireKind::ElectrumInsulated => "MV Insulated Electrum Wire",
            WireKind::StructureRope => "Hemp Rope",
            WireKind::StructureSteel => "Steel Cable",
            WireKind::Redstone => "Redstone Wire",
        }
    }
}

/// Type of wire endpoint node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectorKind {
    LvConnector,
    LvRelay,
    MvConnector,
    MvRelay,
    HvConnector,
    HvRelay,
    RedstoneConnector,
    StructuralConnector,
}

impl ConnectorKind {
    /// Resolve from an IE block ID.
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "immersiveengineering:connector_lv" => Some(Self::LvConnector),
            "immersiveengineering:connector_lv_relay" => Some(Self::LvRelay),
            "immersiveengineering:connector_mv" => Some(Self::MvConnector),
            "immersiveengineering:connector_mv_relay" => Some(Self::MvRelay),
            "immersiveengineering:connector_hv" => Some(Self::HvConnector),
            "immersiveengineering:connector_hv_relay" => Some(Self::HvRelay),
            "immersiveengineering:connector_redstone" => Some(Self::RedstoneConnector),
            "immersiveengineering:connector_structural" => Some(Self::StructuralConnector),
            _ => None,
        }
    }

    pub const fn category(self) -> WireCategory {
        match self {
            Self::LvConnector | Self::LvRelay => WireCategory::LowVoltage,
            Self::MvConnector | Self::MvRelay => WireCategory::MediumVoltage,
            Self::HvConnector | Self::HvRelay => WireCategory::HighVoltage,
            Self::RedstoneConnector => WireCategory::Redstone,
            Self::StructuralConnector => WireCategory::Structure,
        }
    }

    /// Maximum simultaneous wires attached to this node.
    pub const fn max_connections(self) -> usize {
        match self {
            Self::LvConnector | Self::MvConnector | Self::HvConnector => 1,
            Self::LvRelay | Self::MvRelay | Self::HvRelay => 8,
            Self::RedstoneConnector | Self::StructuralConnector => 8,
        }
    }

    /// Whether this node attaches directly to an energy buffer (vs pass-through relay).
    pub const fn is_relay(self) -> bool {
        matches!(self, Self::LvRelay | Self::MvRelay | Self::HvRelay)
    }

    /// Connector transfer limit in IF/t (0 for non-energy nodes).
    pub const fn max_transfer_rate(self) -> u32 {
        match self {
            Self::LvConnector | Self::LvRelay => 2048,
            Self::MvConnector | Self::MvRelay => 8192,
            Self::HvConnector | Self::HvRelay => 32768,
            Self::RedstoneConnector | Self::StructuralConnector => 0,
        }
    }
}

/// Capacitor tier capacities matching `IEServerConfig.Machines.capacitors`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CapacitorTier {
    Lv,
    Mv,
    Hv,
    Creative,
}

impl CapacitorTier {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "immersiveengineering:capacitor_lv" => Some(Self::Lv),
            "immersiveengineering:capacitor_mv" => Some(Self::Mv),
            "immersiveengineering:capacitor_hv" => Some(Self::Hv),
            "immersiveengineering:capacitor_creative" => Some(Self::Creative),
            _ => None,
        }
    }

    /// Storage capacity in Immersive Flux (IF).
    pub const fn capacity(self) -> u32 {
        match self {
            Self::Lv => 100_000,
            Self::Mv => 1_000_000,
            Self::Hv => 4_000_000,
            Self::Creative => u32::MAX,
        }
    }

    /// Max IF/t per side I/O transfer limit.
    pub const fn max_io(self) -> u32 {
        match self {
            Self::Lv => 256,
            Self::Mv => 1024,
            Self::Hv => 4096,
            Self::Creative => u32::MAX,
        }
    }
}

/// Per-face side configuration mode for IE capacitors/machines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SideMode {
    #[default]
    None,
    Input,
    Output,
}

impl SideMode {
    pub const fn cycle(self) -> Self {
        match self {
            Self::None => Self::Input,
            Self::Input => Self::Output,
            Self::Output => Self::None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "Disabled",
            Self::Input => "Input",
            Self::Output => "Output",
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Input => 1,
            Self::Output => 2,
        }
    }

    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Input,
            2 => Self::Output,
            _ => Self::None,
        }
    }
}

/// Stateful capacitor model (currently held in memory; NBT persistence pending).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacitorState {
    pub tier: CapacitorTier,
    pub stored: u32,
    /// Face indices: 0=Down, 1=Up, 2=North, 3=South, 4=West, 5=East.
    pub sides: [SideMode; 6],
}

impl CapacitorState {
    pub fn new(tier: CapacitorTier) -> Self {
        let mut sides = [SideMode::Input; 6];
        sides[0] = SideMode::Output;
        let stored = if tier == CapacitorTier::Creative {
            u32::MAX / 2
        } else {
            0
        };
        Self { tier, stored, sides }
    }

    pub fn capacity(&self) -> u32 {
        self.tier.capacity()
    }

    pub fn max_io(&self) -> u32 {
        self.tier.max_io()
    }

    pub fn insert(&mut self, amount: u32) -> u32 {
        if self.tier == CapacitorTier::Creative {
            return amount;
        }
        let room = self.capacity().saturating_sub(self.stored);
        let moved = amount.min(self.max_io()).min(room);
        self.stored = self.stored.saturating_add(moved);
        moved
    }

    pub fn extract(&mut self, amount: u32) -> u32 {
        if self.tier == CapacitorTier::Creative {
            return amount;
        }
        let moved = amount.min(self.max_io()).min(self.stored);
        self.stored = self.stored.saturating_sub(moved);
        moved
    }

    pub fn cycle_side(&mut self, face: usize) -> SideMode {
        let idx = face.min(5);
        self.sides[idx] = self.sides[idx].cycle();
        self.sides[idx]
    }

    /// Vanilla comparator output 0..=15.
    pub fn comparator_signal(&self) -> u8 {
        if self.tier == CapacitorTier::Creative {
            return 15;
        }
        let cap = self.capacity().max(1) as u64;
        ((self.stored as u64 * 15) / cap).min(15) as u8
    }
}

/// Reason a wire connection attempt failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectError {
    SamePosition,
    TooFar { distance: u32, max_length: u32 },
    CategoryMismatch,
    AlreadyConnected,
    SourceFull { max: usize },
    TargetFull { max: usize },
}

/// Euclidean distance between two block positions.
pub fn block_distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    let dx = f64::from(a[0] - b[0]);
    let dy = f64::from(a[1] - b[1]);
    let dz = f64::from(a[2] - b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Effective energy arriving at the end of a wire after distance loss.
pub fn apply_wire_loss(amount: u32, kind: WireKind, distance: f64) -> (u32, u32) {
    let loss_frac = (kind.loss_per_block() * distance.max(0.0)).clamp(0.0, 0.99);
    let lost = ((amount as f64) * loss_frac).round() as u32;
    let lost = lost.min(amount);
    (amount - lost, lost)
}

/// Compute shock damage for touching a bare energized wire.
/// Faraday armor pieces reduce shock damage linearly; full 4-piece suit grants immunity.
pub fn compute_shock_damage(kind: WireKind, energized: bool, faraday_pieces: u8) -> f32 {
    if !energized || !kind.is_shocking() || faraday_pieces >= 4 {
        return 0.0;
    }
    let reduction = 1.0 - (f32::from(faraday_pieces) * 0.25);
    (kind.shock_damage() * reduction).max(0.0)
}

/// Point along a parabolic catenary sag approximation between `a` and `b` for `t in [0, 1]`.
pub fn wire_curve_point(a: [f64; 3], b: [f64; 3], slack: f64, t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let sag = ((slack - 1.0).max(0.0) * dist * 16.0).clamp(0.0, 4.0);
    let y_drop = 4.0 * t * (1.0 - t) * sag;
    [
        a[0] + dx * t,
        a[1] + dy * t - y_drop,
        a[2] + dz * t,
    ]
}

/// Undirected edge between two connector positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireEdge {
    pub a: [i32; 3],
    pub b: [i32; 3],
    pub kind: WireKind,
}

impl WireEdge {
    pub fn normalized(a: [i32; 3], b: [i32; 3], kind: WireKind) -> Self {
        if a <= b {
            Self { a, b, kind }
        } else {
            Self { a: b, b: a, kind }
        }
    }

    pub fn length(&self) -> f64 {
        block_distance(self.a, self.b)
    }

    pub fn other(&self, pos: [i32; 3]) -> Option<[i32; 3]> {
        if pos == self.a {
            Some(self.b)
        } else if pos == self.b {
            Some(self.a)
        } else {
            None
        }
    }
}

/// Transfer report from one wire network tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkStepReport {
    pub components: usize,
    pub total_moved: u32,
    pub total_lost: u32,
}

/// Per-dimension wire network graph.
#[derive(Clone, Debug, Default)]
pub struct WireNetwork {
    nodes: BTreeMap<[i32; 3], ConnectorKind>,
    edges: Vec<WireEdge>,
}

impl WireNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_node(&mut self, pos: [i32; 3], kind: ConnectorKind) {
        self.nodes.insert(pos, kind);
    }

    pub fn unregister_node(&mut self, pos: [i32; 3]) -> usize {
        self.nodes.remove(&pos);
        let before = self.edges.len();
        self.edges.retain(|e| e.a != pos && e.b != pos);
        before - self.edges.len()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn node_kind(&self, pos: [i32; 3]) -> Option<ConnectorKind> {
        self.nodes.get(&pos).copied()
    }

    pub fn edges(&self) -> &[WireEdge] {
        &self.edges
    }

    pub fn edges_at(&self, pos: [i32; 3]) -> Vec<&WireEdge> {
        self.edges
            .iter()
            .filter(|e| e.a == pos || e.b == pos)
            .collect()
    }

    pub fn degree(&self, pos: [i32; 3]) -> usize {
        self.edges
            .iter()
            .filter(|e| e.a == pos || e.b == pos)
            .count()
    }

    /// Validate and add a wire connection between two registered nodes.
    pub fn connect(
        &mut self,
        a: [i32; 3],
        b: [i32; 3],
        wire: WireKind,
    ) -> Result<&WireEdge, ConnectError> {
        if a == b {
            return Err(ConnectError::SamePosition);
        }
        let kind_a = self.nodes.get(&a).copied().unwrap_or(ConnectorKind::LvConnector);
        let kind_b = self.nodes.get(&b).copied().unwrap_or(ConnectorKind::LvConnector);
        if kind_a.category() != wire.category() || kind_b.category() != wire.category() {
            return Err(ConnectError::CategoryMismatch);
        }
        let dist = block_distance(a, b);
        if dist > f64::from(wire.max_length()) {
            return Err(ConnectError::TooFar {
                distance: dist.ceil() as u32,
                max_length: wire.max_length(),
            });
        }
        let norm = WireEdge::normalized(a, b, wire);
        if self.edges.iter().any(|e| e.a == norm.a && e.b == norm.b) {
            return Err(ConnectError::AlreadyConnected);
        }
        if self.degree(a) >= kind_a.max_connections() {
            return Err(ConnectError::SourceFull {
                max: kind_a.max_connections(),
            });
        }
        if self.degree(b) >= kind_b.max_connections() {
            return Err(ConnectError::TargetFull {
                max: kind_b.max_connections(),
            });
        }
        self.nodes.entry(a).or_insert(kind_a);
        self.nodes.entry(b).or_insert(kind_b);
        self.edges.push(norm);
        Ok(self.edges.last().expect("edge just pushed"))
    }

    /// Disconnect all wires attached to `pos`. Returns number of removed wires.
    pub fn disconnect_all(&mut self, pos: [i32; 3]) -> usize {
        let before = self.edges.len();
        self.edges.retain(|e| e.a != pos && e.b != pos);
        before - self.edges.len()
    }

    /// BFS connected components of non-relay nodes reachable via edges.
    pub fn connected_components(&self) -> Vec<(Vec<[i32; 3]>, WireKind, f64)> {
        let mut visited: BTreeSet<[i32; 3]> = BTreeSet::new();
        let mut out = Vec::new();
        for &start in self.nodes.keys() {
            if visited.contains(&start) {
                continue;
            }
            let mut queue = VecDeque::new();
            queue.push_back(start);
            visited.insert(start);
            let mut endpoints = Vec::new();
            let mut total_len = 0.0;
            let mut edge_count = 0usize;
            let mut sample_wire = WireKind::Copper;
            while let Some(curr) = queue.pop_front() {
                if let Some(k) = self.nodes.get(&curr)
                    && !k.is_relay()
                {
                    endpoints.push(curr);
                }
                for e in self.edges.iter() {
                    if let Some(next) = e.other(curr) {
                        sample_wire = e.kind;
                        if curr <= next {
                            total_len += e.length();
                            edge_count += 1;
                        }
                        if visited.insert(next) {
                            queue.push_back(next);
                        }
                    }
                }
            }
            if edge_count > 0 && endpoints.len() >= 2 {
                let avg_len = total_len / (edge_count as f64);
                out.push((endpoints, sample_wire, avg_len));
            }
        }
        out
    }

    /// Pure-Rust energy distribution solver for one tick across all connected components.
    ///
    /// `available_fn(pos)` returns extractable IF from the block attached to `pos`.
    /// `demand_fn(pos)` returns insertable room at the block attached to `pos`.
    /// `transfer_fn(pos, delta)` applies extraction (negative) or insertion (positive).
    pub fn distribute<A, D, T>(
        &self,
        mut available_fn: A,
        mut demand_fn: D,
        mut transfer_fn: T,
    ) -> NetworkStepReport
    where
        A: FnMut([i32; 3]) -> u32,
        D: FnMut([i32; 3]) -> u32,
        T: FnMut([i32; 3], i64),
    {
        let mut report = NetworkStepReport::default();
        for (endpoints, wire, avg_len) in self.connected_components() {
            let cap = wire.transfer_rate();
            if cap == 0 {
                continue;
            }
            report.components += 1;
            let mut sources: Vec<([i32; 3], u32)> = Vec::new();
            let mut sinks: Vec<([i32; 3], u32)> = Vec::new();
            let mut total_avail = 0u64;
            let mut total_demand = 0u64;
            for &pos in &endpoints {
                let a = available_fn(pos).min(cap);
                let d = demand_fn(pos).min(cap);
                if a > 0 {
                    sources.push((pos, a));
                    total_avail += u64::from(a);
                }
                if d > 0 {
                    sinks.push((pos, d));
                    total_demand += u64::from(d);
                }
            }
            if total_avail == 0 || total_demand == 0 {
                continue;
            }
            // Don't bounce a source's own energy back into itself when other sinks exist.
            let pure_sinks: Vec<([i32; 3], u32)> = sinks
                .iter()
                .copied()
                .filter(|(p, _)| !sources.iter().any(|(sp, _)| sp == p))
                .collect();
            if !pure_sinks.is_empty() {
                sinks = pure_sinks;
                total_demand = sinks.iter().map(|&(_, d)| u64::from(d)).sum();
            } else if sources.len() == 1 && sinks.len() == 1 && sources[0].0 == sinks[0].0 {
                continue;
            } else {
                // Every node is both a source and a sink: don't churn energy through wire loss.
                continue;
            }
            let send = total_avail.min(total_demand).min(u64::from(cap)) as u32;
            let (deliver, lost) = apply_wire_loss(send, wire, avg_len);
            if send == 0 {
                continue;
            }
            // Proportional pull from sources.
            let mut remaining_pull = send;
            for (i, &(pos, avail)) in sources.iter().enumerate() {
                let take = if i + 1 == sources.len() {
                    remaining_pull.min(avail)
                } else {
                    (((u64::from(send) * u64::from(avail)) / total_avail) as u32)
                        .min(avail)
                        .min(remaining_pull)
                };
                if take > 0 {
                    transfer_fn(pos, -(i64::from(take)));
                    remaining_pull -= take;
                }
            }
            // Proportional push to sinks.
            let actual_sent = send - remaining_pull;
            let (actual_deliver, actual_lost) = if actual_sent == send {
                (deliver, lost)
            } else {
                apply_wire_loss(actual_sent, wire, avg_len)
            };
            let mut remaining_push = actual_deliver;
            for (i, &(pos, room)) in sinks.iter().enumerate() {
                let give = if i + 1 == sinks.len() {
                    remaining_push.min(room)
                } else {
                    (((u64::from(actual_deliver) * u64::from(room)) / total_demand) as u32)
                        .min(room)
                        .min(remaining_push)
                };
                if give > 0 {
                    transfer_fn(pos, i64::from(give));
                    remaining_push -= give;
                }
            }
            let delivered = actual_deliver - remaining_push;
            report.total_moved += delivered;
            report.total_lost += actual_lost;
        }
        report
    }
}
