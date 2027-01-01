//! Pure domain rules for Fireproof Boats (`fireproofboats`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic/`.
//! Clean-room Rust rewrite matching ATM10 Aeronautics `fireproofboats-1.21.1-1.0.4` behavior.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "fireproofboats";

/// Mod port version string.
pub const VERSION: &str = "0.1.0-alpha.1";

/// Upstream mod version targeted for behavioral parity.
pub const UPSTREAM_VERSION: &str = "1.21.1-1.0.4";

/// Registry IDs for the four fireproof boat items.
pub const CRIMSON_BOAT_ID: &str = "fireproofboats:crimson_boat";
pub const CRIMSON_CHEST_BOAT_ID: &str = "fireproofboats:crimson_chest_boat";
pub const WARPED_BOAT_ID: &str = "fireproofboats:warped_boat";
pub const WARPED_CHEST_BOAT_ID: &str = "fireproofboats:warped_chest_boat";

/// All four registered item IDs in creative-tab order (matching upstream `EventHandler.buildContents`).
pub const ALL_ITEMS: [&str; 4] = [
    CRIMSON_BOAT_ID,
    CRIMSON_CHEST_BOAT_ID,
    WARPED_BOAT_ID,
    WARPED_CHEST_BOAT_ID,
];

/// Scoreboard entity tags applied to spawned fireproof boat entities for persistence across saves.
pub const TAG_FIREPROOF: &str = "fireproofboats:fireproof";
pub const TAG_CRIMSON: &str = "fireproofboats:crimson";
pub const TAG_WARPED: &str = "fireproofboats:warped";
pub const TAG_CHEST: &str = "fireproofboats:chest";

/// Vanilla entity IDs used as backing boat entities on Horizon 0342a42.
pub const VANILLA_BOAT_ENTITY: &str = "minecraft:oak_boat";
pub const VANILLA_CHEST_BOAT_ENTITY: &str = "minecraft:oak_chest_boat";

/// Vanilla boat drop items matched when swapping drops for destroyed fireproof boats.
pub const VANILLA_BOAT_DROP: &str = "minecraft:oak_boat";
pub const VANILLA_CHEST_BOAT_DROP: &str = "minecraft:oak_chest_boat";

/// Upstream `Config.CLIENT.changeLavaRenderType` default value.
pub const DEFAULT_CHANGE_LAVA_RENDER_TYPE: bool = true;

/// Client configuration filename matching upstream NeoForge convention (`config/fireproofboats-client.toml`).
pub const CONFIG_FILE: &str = "fireproofboats-client.toml";

/// Default TOML text written when `config/fireproofboats-client.toml` does not exist yet.
pub const DEFAULT_CLIENT_CONFIG_TOML: &str = "\
[Client]
# Use a translucent render layer for lava so lava does not visibly clip inside boats.
# May reduce FPS on low-end GPUs. Note: Horizon 0342a42 lacks a client fluid render-layer hook.
changeLavaRenderType = true
";

/// Standard Minecraft boat height in blocks (`EntityType.BOAT` height = `0.5625`).
pub const BOAT_HEIGHT: f64 = 0.5625;

/// Water-like boat resting offset below the fluid surface (`boats/mod.rs`: `0.101`).
pub const LAVA_SURFACE_REST_OFFSET: f64 = 0.101;

/// Boat gravity per tick in blocks/tick^2 (vanilla `AbstractBoat.getDefaultGravity` = `0.04`).
pub const BOAT_GRAVITY: f64 = 0.04;

/// Maximum upward buoyancy impulse per tick when submerged in lava.
pub const LAVA_BUOYANCY_ACCEL: f64 = 0.0615;

/// Horizontal drag factor while floating on lava (water-like instead of vanilla lava's `0.5`).
pub const LAVA_HORIZONTAL_DRAG: f64 = 0.9;

/// Horizontal drag factor when piloted by a rider on lava (gentle gliding feel).
pub const LAVA_PILOTED_DRAG: f64 = 0.92;

/// Vertical drag factor in lava so bobbing settles smoothly.
pub const LAVA_VERTICAL_DRAG: f64 = 0.8;

/// Maximum upward speed clamped during lava buoyancy correction.
pub const LAVA_MAX_RISE_SPEED: f64 = 0.3;

/// Maximum downward sink speed clamped when in lava.
pub const LAVA_MAX_SINK_SPEED: f64 = -0.25;

/// Maximum distance (blocks) to match a destroyed boat to its dropped item entity.
pub const DROP_MATCH_RADIUS: f64 = 2.5;

/// Maximum tick window to match a destroyed boat to its dropped item entity.
pub const DROP_MATCH_MAX_AGE_TICKS: u64 = 20;

/// Client configuration mirroring upstream `Config.Client`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientConfig {
    /// Whether lava render layer would be switched to translucent (fixes lava clipping inside boats).
    pub change_lava_render_type: bool,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            change_lava_render_type: DEFAULT_CHANGE_LAVA_RENDER_TYPE,
        }
    }
}

impl ClientConfig {
    /// Whether `ClientSetup.init` would request changing lava's render layer.
    pub fn should_override_lava_render_type(self) -> bool {
        self.change_lava_render_type
    }
}

/// Parse `config/fireproofboats-client.toml` into a [`ClientConfig`].
///
/// Accepts `changeLavaRenderType` (upstream NeoForge key) or `change_lava_render_type`
/// under `[Client]` (or at root if no section header precedes it). Falls back to defaults
/// for missing or malformed entries.
pub fn parse_client_config_toml(text: &str) -> ClientConfig {
    let mut cfg = ClientConfig::default();
    let mut section = "";
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = rest.trim();
            continue;
        }
        if !section.is_empty() && !section.eq_ignore_ascii_case("client") {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        if key != "changelavarendertype" && key != "change_lava_render_type" {
            continue;
        }
        match v.trim().to_ascii_lowercase().as_str() {
            "true" => cfg.change_lava_render_type = true,
            "false" => cfg.change_lava_render_type = false,
            _ => {}
        }
    }
    cfg
}

/// Serialize a [`ClientConfig`] back to clean-room TOML matching upstream `[Client]` layout.
pub fn format_client_config_toml(cfg: ClientConfig) -> String {
    format!(
        "[Client]\n# Use a translucent render layer for lava so lava does not visibly clip inside boats.\n# May reduce FPS on low-end GPUs. Note: Horizon 0342a42 lacks a client fluid render-layer hook.\nchangeLavaRenderType = {}\n",
        cfg.change_lava_render_type
    )
}

/// Wood species used by boats (nether woods + vanilla overworld woods).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WoodKind {
    Crimson,
    Warped,
    Oak,
    Spruce,
    Birch,
    Jungle,
    Acacia,
    DarkOak,
    Mangrove,
    Cherry,
    Bamboo,
    PaleOak,
}

impl WoodKind {
    /// Short lowercase wood name matching vanilla/upstream `Boat$Type.getName()`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Crimson => "crimson",
            Self::Warped => "warped",
            Self::Oak => "oak",
            Self::Spruce => "spruce",
            Self::Birch => "birch",
            Self::Jungle => "jungle",
            Self::Acacia => "acacia",
            Self::DarkOak => "dark_oak",
            Self::Mangrove => "mangrove",
            Self::Cherry => "cherry",
            Self::Bamboo => "bamboo",
            Self::PaleOak => "pale_oak",
        }
    }

    /// Planks block ID corresponding to `Boat$Type.getPlanks()`.
    pub fn planks_id(self) -> &'static str {
        match self {
            Self::Crimson => "minecraft:crimson_planks",
            Self::Warped => "minecraft:warped_planks",
            Self::Oak => "minecraft:oak_planks",
            Self::Spruce => "minecraft:spruce_planks",
            Self::Birch => "minecraft:birch_planks",
            Self::Jungle => "minecraft:jungle_planks",
            Self::Acacia => "minecraft:acacia_planks",
            Self::DarkOak => "minecraft:dark_oak_planks",
            Self::Mangrove => "minecraft:mangrove_planks",
            Self::Cherry => "minecraft:cherry_planks",
            Self::Bamboo => "minecraft:bamboo_planks",
            Self::PaleOak => "minecraft:pale_oak_planks",
        }
    }

    /// Whether this boat wood is fireproof (`FireBlock.getBurnOdds(planks) == 0`).
    pub fn is_fireproof(self) -> bool {
        is_fireproof_planks(self.planks_id())
    }

    /// Parse a wood name (case-insensitive, optional `minecraft:` or `fireproofboats:` prefix).
    pub fn parse(raw: &str) -> Option<Self> {
        let bare = strip_namespace(raw.trim()).to_ascii_lowercase();
        let trimmed = bare.strip_suffix("_planks").unwrap_or(&bare);
        match trimmed {
            "crimson" => Some(Self::Crimson),
            "warped" => Some(Self::Warped),
            "oak" => Some(Self::Oak),
            "spruce" => Some(Self::Spruce),
            "birch" => Some(Self::Birch),
            "jungle" => Some(Self::Jungle),
            "acacia" => Some(Self::Acacia),
            "dark_oak" => Some(Self::DarkOak),
            "mangrove" => Some(Self::Mangrove),
            "cherry" => Some(Self::Cherry),
            "bamboo" => Some(Self::Bamboo),
            "pale_oak" => Some(Self::PaleOak),
            _ => None,
        }
    }
}

/// A fireproof nether boat variant (wood + chest flag).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoatVariant {
    pub wood: WoodKind,
    pub chest: bool,
}

impl BoatVariant {
    pub const CRIMSON: Self = Self { wood: WoodKind::Crimson, chest: false };
    pub const CRIMSON_CHEST: Self = Self { wood: WoodKind::Crimson, chest: true };
    pub const WARPED: Self = Self { wood: WoodKind::Warped, chest: false };
    pub const WARPED_CHEST: Self = Self { wood: WoodKind::Warped, chest: true };

    /// Construct a new variant only for fireproof wood kinds.
    pub fn new(wood: WoodKind, chest: bool) -> Option<Self> {
        wood.is_fireproof().then_some(Self { wood, chest })
    }

    /// Exact Horizon registry item ID for this fireproof boat variant.
    pub fn item_id(self) -> Option<&'static str> {
        match (self.wood, self.chest) {
            (WoodKind::Crimson, false) => Some(CRIMSON_BOAT_ID),
            (WoodKind::Crimson, true) => Some(CRIMSON_CHEST_BOAT_ID),
            (WoodKind::Warped, false) => Some(WARPED_BOAT_ID),
            (WoodKind::Warped, true) => Some(WARPED_CHEST_BOAT_ID),
            _ => None,
        }
    }

    /// Clean-room human-readable display name.
    pub fn display_name(self) -> &'static str {
        match (self.wood, self.chest) {
            (WoodKind::Crimson, false) => "Crimson Boat",
            (WoodKind::Crimson, true) => "Crimson Chest Boat",
            (WoodKind::Warped, false) => "Warped Boat",
            (WoodKind::Warped, true) => "Warped Chest Boat",
            _ => "Boat",
        }
    }

    /// Backing vanilla entity ID used to spawn this boat on Horizon 0342a42.
    pub fn entity_id(self) -> &'static str {
        if self.chest {
            VANILLA_CHEST_BOAT_ENTITY
        } else {
            VANILLA_BOAT_ENTITY
        }
    }

    /// Vanilla drop item ID produced when the backing entity breaks.
    pub fn backing_drop_item(self) -> &'static str {
        if self.chest {
            VANILLA_CHEST_BOAT_DROP
        } else {
            VANILLA_BOAT_DROP
        }
    }

    /// Whether a spawned dropped item ID matches this variant's backing drop.
    pub fn matches_backing_drop(self, item_id: &str) -> bool {
        normalize_id(item_id) == self.backing_drop_item()
    }

    /// Scoreboard tags identifying this variant across entity loads and saves.
    pub fn tags(self) -> Vec<&'static str> {
        let mut out = vec![TAG_FIREPROOF];
        match self.wood {
            WoodKind::Crimson => out.push(TAG_CRIMSON),
            WoodKind::Warped => out.push(TAG_WARPED),
            _ => {}
        }
        if self.chest {
            out.push(TAG_CHEST);
        }
        out
    }

    /// Resolve a fireproof boat variant from its item ID.
    pub fn from_item_id(id: &str) -> Option<Self> {
        match normalize_id(id).as_str() {
            CRIMSON_BOAT_ID => Some(Self::CRIMSON),
            CRIMSON_CHEST_BOAT_ID => Some(Self::CRIMSON_CHEST),
            WARPED_BOAT_ID => Some(Self::WARPED),
            WARPED_CHEST_BOAT_ID => Some(Self::WARPED_CHEST),
            _ => None,
        }
    }

    /// Resolve a fireproof boat variant from an entity's scoreboard tags.
    pub fn from_tags<S: AsRef<str>>(tags: &[S]) -> Option<Self> {
        let mut fireproof = false;
        let mut wood = None;
        let mut chest = false;
        for tag in tags {
            match tag.as_ref() {
                TAG_FIREPROOF => fireproof = true,
                TAG_CRIMSON => wood = Some(WoodKind::Crimson),
                TAG_WARPED => wood = Some(WoodKind::Warped),
                TAG_CHEST => chest = true,
                _ => {}
            }
        }
        if !fireproof {
            return None;
        }
        let wood = wood.unwrap_or(WoodKind::Crimson);
        wood.is_fireproof().then_some(Self { wood, chest })
    }
}

/// Check whether an identifier is syntactically valid (`[a-z0-9_.-:]`).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Strip a leading `namespace:` if present.
pub fn strip_namespace(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, path)| path)
}

/// Normalize an identifier to lowercase, prepending `minecraft:` when bare.
pub fn normalize_id(id: &str) -> String {
    let trimmed = id.trim().to_ascii_lowercase();
    if trimmed.contains(':') {
        trimmed
    } else {
        format!("minecraft:{trimmed}")
    }
}

/// Vanilla Minecraft 1.21.1 / 26.4.1 `FireBlock.getBurnOdds(planks)` table.
///
/// Overworld wooden planks (and bamboo planks) have burn odds `20`.
/// Nether stem planks (`crimson_planks`, `warped_planks`) are non-flammable (`0`).
pub fn planks_burn_odds(block_id: &str) -> i32 {
    match normalize_id(block_id).as_str() {
        "minecraft:crimson_planks"
        | "minecraft:warped_planks"
        | "minecraft:crimson_stem"
        | "minecraft:warped_stem"
        | "minecraft:stripped_crimson_stem"
        | "minecraft:stripped_warped_stem"
        | "minecraft:crimson_hyphae"
        | "minecraft:warped_hyphae"
        | "minecraft:stripped_crimson_hyphae"
        | "minecraft:stripped_warped_hyphae" => 0,
        "minecraft:oak_planks"
        | "minecraft:spruce_planks"
        | "minecraft:birch_planks"
        | "minecraft:jungle_planks"
        | "minecraft:acacia_planks"
        | "minecraft:dark_oak_planks"
        | "minecraft:mangrove_planks"
        | "minecraft:cherry_planks"
        | "minecraft:bamboo_planks"
        | "minecraft:pale_oak_planks" => 20,
        // Unknown modded planks default conservatively to flammable (vanilla planks odds).
        _ => 20,
    }
}

/// Exact port of `FireproofBoats.isFireproofBoat(Boat.Type)`:
/// `((FireBlock) Blocks.FIRE).getBurnOdds(type.getPlanks().defaultBlockState()) == 0`.
pub fn is_fireproof_planks(block_id: &str) -> bool {
    planks_burn_odds(block_id) == 0
}

/// Check if an entity type ID is a vanilla boat, chest boat, or raft.
pub fn is_boat_entity_kind(kind: &str) -> bool {
    let bare = strip_namespace(kind);
    matches!(bare, "boat" | "chest_boat" | "raft" | "chest_raft")
        || bare.ends_with("_boat")
        || bare.ends_with("_chest_boat")
        || bare.ends_with("_raft")
        || bare.ends_with("_chest_raft")
}

/// Exact port of `#minecraft:is_fire` damage types blocked by `Entity.fireImmune()`.
pub fn is_fire_damage_type(damage_type: &str) -> bool {
    matches!(
        normalize_id(damage_type).as_str(),
        "minecraft:in_fire"
            | "minecraft:on_fire"
            | "minecraft:lava"
            | "minecraft:hot_floor"
            | "minecraft:campfire"
            | "minecraft:fireball"
            | "minecraft:unattributed_fireball"
    )
}

/// Exact port of `MixinBoat.canBoatInFluid`:
/// water always supports boating; lava supports boating iff `fireproof`.
pub fn can_boat_in_fluid(fluid_id: &str, fireproof: bool) -> bool {
    match normalize_id(fluid_id).as_str() {
        "minecraft:water" | "minecraft:flowing_water" => true,
        "minecraft:lava" | "minecraft:flowing_lava" => fireproof,
        _ => false,
    }
}

/// Compute the top Y surface of a lava block given block Y and MC fluid `level` property (0..=15).
///
/// - `level == 0` (source): `8.0 / 9.0`
/// - `level in 1..=7` (flowing): `(8 - level) / 9.0`
/// - `level >= 8` (falling): `1.0`
pub fn lava_surface_y_from_fluid_level(block_y: i32, fluid_level: i32) -> f64 {
    let h = if fluid_level >= 8 {
        1.0
    } else if fluid_level <= 0 {
        8.0 / 9.0
    } else {
        (8 - fluid_level) as f64 / 9.0
    };
    block_y as f64 + h
}

/// Output of one deterministic lava buoyancy step for a fireproof boat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LavaBuoyancyStep {
    /// Updated velocity `[vx, vy, vz]`.
    pub velocity: [f64; 3],
    /// Optional upward displacement `dy` to keep the boat from sinking beneath the lava surface.
    pub lift_dy: f64,
    /// Whether the boat is considered floating on top of lava.
    pub floating: bool,
}

/// Deterministic lava boating physics for a fireproof boat tick.
///
/// Replaces vanilla lava's sinking/burning behavior with water-like buoyancy matching Horizon's
/// `boats/mod.rs` constants (`resting_y = lava_surface_y - 0.101`).
pub fn compute_lava_tick(
    pos_y: f64,
    velocity: [f64; 3],
    lava_surface_y: f64,
    has_rider: bool,
) -> LavaBuoyancyStep {
    let rest_y = lava_surface_y - LAVA_SURFACE_REST_OFFSET;
    let depth = (lava_surface_y - pos_y).max(0.0);
    let submerged_ratio = (depth / BOAT_HEIGHT).clamp(0.0, 2.0);
    let drag_xz = if has_rider {
        LAVA_PILOTED_DRAG
    } else {
        LAVA_HORIZONTAL_DRAG
    };

    let mut vx = velocity[0] * drag_xz;
    let mut vz = velocity[2] * drag_xz;
    if vx.abs() < 1e-4 {
        vx = 0.0;
    }
    if vz.abs() < 1e-4 {
        vz = 0.0;
    }

    let mut vy = velocity[1] * LAVA_VERTICAL_DRAG;
    let lift_dy;
    let floating;

    if pos_y < rest_y {
        // Submerged below resting line: apply buoyancy pushing back up to rest_y.
        let deficit = rest_y - pos_y;
        vy += LAVA_BUOYANCY_ACCEL * submerged_ratio.max(0.5);
        // Smooth proportional lift keeps the rider above the lava plane immediately.
        lift_dy = (deficit * 0.45).min(0.45);
        vy = vy.clamp(LAVA_MAX_SINK_SPEED, LAVA_MAX_RISE_SPEED);
        floating = deficit < 0.35;
    } else if pos_y <= lava_surface_y + 0.25 {
        // Right at the lava surface: neutralize gravity and gently settle to rest_y.
        let err = rest_y - pos_y;
        vy = (err * 0.25).clamp(-0.08, 0.08);
        lift_dy = 0.0;
        floating = true;
    } else {
        // Slightly above the surface: normal boat gravity brings it back down.
        vy = (vy - BOAT_GRAVITY).max(LAVA_MAX_SINK_SPEED);
        lift_dy = 0.0;
        floating = false;
    }

    LavaBuoyancyStep {
        velocity: [vx, vy, vz],
        lift_dy,
        floating,
    }
}

/// Compute the initial spawn position for a placed fireproof boat from a raycast hit.
pub fn boat_spawn_pos(hit_pos: [f64; 3], is_fluid_hit: bool) -> [f64; 3] {
    if is_fluid_hit {
        // Rest slightly above fluid surface so rider legs never dip into lava on mount.
        [hit_pos[0], hit_pos[1] + 0.05, hit_pos[2]]
    } else {
        [hit_pos[0], hit_pos[1] + 0.1, hit_pos[2]]
    }
}

/// A pending drop replacement recorded when a fireproof boat is destroyed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingDrop {
    pub pos: [f64; 3],
    pub variant: BoatVariant,
    pub tick: u64,
}

/// Pure-Rust FIFO matcher connecting `vehicle_destroy` events to spawned oak boat item drops.
#[derive(Clone, Debug, Default)]
pub struct DropReplacementMatcher {
    pending: Vec<PendingDrop>,
}

impl DropReplacementMatcher {
    pub fn new() -> Self {
        Self { pending: Vec::new() }
    }

    /// Record a destroyed fireproof boat waiting for its backing drop item to spawn.
    pub fn record_destroy(&mut self, pos: [f64; 3], variant: BoatVariant, tick: u64) {
        self.prune(tick);
        self.pending.push(PendingDrop { pos, variant, tick });
    }

    /// Match a spawned item entity at `pos` on `tick`. Consumes the entry and returns the
    /// fireproof boat replacement item ID if a match is found.
    pub fn match_spawn(
        &mut self,
        item_id: &str,
        pos: [f64; 3],
        tick: u64,
    ) -> Option<&'static str> {
        self.prune(tick);
        let max_sq = DROP_MATCH_RADIUS * DROP_MATCH_RADIUS;
        let mut best: Option<(usize, f64)> = None;
        for (idx, entry) in self.pending.iter().enumerate() {
            if !entry.variant.matches_backing_drop(item_id) {
                continue;
            }
            let d2 = dist_sq(entry.pos, pos);
            if d2 <= max_sq && best.is_none_or(|(_, best_d2)| d2 < best_d2) {
                best = Some((idx, d2));
            }
        }
        let (idx, _) = best?;
        let matched = self.pending.remove(idx);
        matched.variant.item_id()
    }

    /// Remove entries older than `DROP_MATCH_MAX_AGE_TICKS`.
    pub fn prune(&mut self, now_tick: u64) {
        self.pending
            .retain(|p| now_tick.saturating_sub(p.tick) <= DROP_MATCH_MAX_AGE_TICKS);
    }

    /// Number of pending entries currently tracked.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Whether no pending entries are currently tracked.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

fn dist_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// Parsed `/fireproofboats` command action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModCommand {
    Status,
    List,
    Check { target: String },
    Spawn { variant: BoatVariant },
    ConfigShow,
    ConfigSetLavaRenderType(bool),
}

/// Parse arguments after `/fireproofboats`.
pub fn parse_command_args(args: &[String]) -> Result<ModCommand, String> {
    if args.is_empty() {
        return Ok(ModCommand::Status);
    }
    match args[0].to_ascii_lowercase().as_str() {
        "status" => Ok(ModCommand::Status),
        "list" => Ok(ModCommand::List),
        "check" => {
            let target = args
                .get(1)
                .ok_or_else(|| "Usage: /fireproofboats check <planks_or_boat_id>".to_string())?;
            Ok(ModCommand::Check { target: target.clone() })
        }
        "spawn" => {
            let wood_raw = args
                .get(1)
                .ok_or_else(|| "Usage: /fireproofboats spawn <crimson|warped> [chest]".to_string())?;
            let wood = WoodKind::parse(wood_raw)
                .filter(|w| w.is_fireproof())
                .ok_or_else(|| format!("Unknown fireproof boat wood '{wood_raw}'. Use 'crimson' or 'warped'."))?;
            let chest = match args.get(2).map(|s| s.to_ascii_lowercase()).as_deref() {
                None => false,
                Some("chest") | Some("chest_boat") | Some("true") => true,
                Some("plain") | Some("boat") | Some("false") => false,
                Some(other) => {
                    return Err(format!("Unknown boat option '{other}'. Use 'chest' or omit."));
                }
            };
            Ok(ModCommand::Spawn { variant: BoatVariant { wood, chest } })
        }
        "config" => {
            if args.len() == 1 {
                return Ok(ModCommand::ConfigShow);
            }
            let key = args[1].to_ascii_lowercase();
            if key != "changelavarendertype" && key != "change_lava_render_type" {
                return Err(format!("Unknown config key '{}'. Expected 'change_lava_render_type'.", args[1]));
            }
            let Some(val_raw) = args.get(2) else {
                return Ok(ModCommand::ConfigShow);
            };
            let val = match val_raw.to_ascii_lowercase().as_str() {
                "true" | "on" | "1" => true,
                "false" | "off" | "0" => false,
                _ => return Err(format!("Expected true/false for change_lava_render_type, got '{val_raw}'.")),
            };
            Ok(ModCommand::ConfigSetLavaRenderType(val))
        }
        other => Err(format!(
            "Unknown subcommand '{other}'. Available: status, list, check, spawn, config"
        )),
    }
}

/// Format the result line for `/fireproofboats check <id>`.
pub fn format_check_result(target: &str) -> String {
    if let Some(variant) = BoatVariant::from_item_id(target) {
        return format!(
            "[FireproofBoats] {} ({}) -> fireproof=true, burn_odds=0, can_boat_in_lava=true",
            variant.display_name(),
            variant.item_id().unwrap_or(target)
        );
    }
    if let Some(wood) = WoodKind::parse(target) {
        let odds = planks_burn_odds(wood.planks_id());
        let fp = odds == 0;
        return format!(
            "[FireproofBoats] {} ({}) -> fireproof={fp}, burn_odds={odds}, can_boat_in_lava={fp}",
            wood.name(),
            wood.planks_id()
        );
    }
    let norm = normalize_id(target);
    let odds = planks_burn_odds(&norm);
    let fp = odds == 0;
    format!(
        "[FireproofBoats] {norm} -> fireproof={fp}, burn_odds={odds}, can_boat_in_lava={fp}"
    )
}
