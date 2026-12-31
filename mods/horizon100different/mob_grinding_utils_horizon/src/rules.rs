//! Pure domain rules for Mob Grinding Utils (zero Horizon types; unit-tested in tests/logic).
//!
//! All numeric constants match `mob_grinding_utils-1.1.10+mc1.21.1.jar`:
//! - Fluid XP ratio: 20 mB per 1 XP point (1000 mB = 50 XP = 1 Jelly Baby).
//! - Bottle o' Enchanting fill cost: 200 mB Fluid XP.
//! - Tanks: Tank 32,000 mB, Jumbo Tank 1,024,000 mB, Absorption Hopper 16,000 mB, XP Solidifier 16,000 mB.
//! - Saw / Masher max upgrades per slot: 10 (ServerConfig.MASHER_MAX_UPGRADES).
//! - Iron Spikes: 5.0 damage, Entity Conveyor: 0.2 push speed.
//! - Ender Inhibitor radius: 8.0 blocks; Wither/Dragon Muffler radius: 16.0 blocks.
//! - XP Solidifier & Entity Spawner base cycles: 100 ticks.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "mob_grinding_utils";

/// Fluid XP registry id.
pub const FLUID_XP_ID: &str = "mob_grinding_utils:fluid_xp";

/// Fluid XP bucket item id.
pub const FLUID_XP_BUCKET_ID: &str = "mob_grinding_utils:fluid_xp_bucket";

/// mB of Fluid XP equal to 1 vanilla experience point.
pub const XP_MB_PER_POINT: u32 = 20;

/// mB of Fluid XP required to fill one glass bottle into an Experience Bottle.
pub const BOTTLE_XP_MB: u32 = 200;

/// XP value granted by eating one `solid_xp_baby` (Jelly Baby).
pub const SOLID_XP_BABY_VALUE: u32 = 50;

/// mB of Fluid XP consumed to solidify one `solid_xp_baby`.
pub const SOLID_XP_BABY_FLUID_MB: u32 = 1_000;

/// XP value equivalent to one `solid_xp_block` (9 Jelly Babies).
pub const SOLID_XP_BLOCK_VALUE: u32 = SOLID_XP_BABY_VALUE * 9;

/// Standard XP tank capacity (32 buckets).
pub const TANK_CAPACITY_MB: u32 = 32_000;

/// Jumbo XP tank capacity (1024 buckets).
pub const JUMBO_TANK_CAPACITY_MB: u32 = 1_024_000;

/// XP Singularity Tank (tank_sink) capacity (32 buckets).
pub const SINK_TANK_CAPACITY_MB: u32 = 32_000;

/// Absorption Hopper internal Fluid XP tank capacity (16 buckets).
pub const HOPPER_TANK_CAPACITY_MB: u32 = 16_000;

/// XP Solidifier internal Fluid XP tank capacity (16 buckets).
pub const SOLIDIFIER_TANK_CAPACITY_MB: u32 = 16_000;

/// Base ticks per XP Solidifier craft cycle.
pub const SOLIDIFIER_BASE_TICKS: u32 = 100;

/// Base ticks per Entity Spawner spawn cycle.
pub const SPAWNER_BASE_TICKS: u32 = 100;

/// Maximum upgrades per slot in the Mob Masher (`ServerConfig.MASHER_MAX_UPGRADES`).
pub const MASHER_MAX_UPGRADES: u32 = 10;

/// Maximum upgrades per slot in the Fan.
pub const FAN_MAX_UPGRADES: u32 = 10;

/// Maximum range upgrades in the Absorption Hopper.
pub const HOPPER_MAX_UPGRADES: u32 = 6;

/// Maximum speed upgrades in the XP Solidifier.
pub const SOLIDIFIER_MAX_UPGRADES: u32 = 9;

/// Maximum range upgrades in the Entity Spawner.
pub const SPAWNER_MAX_UPGRADES: u32 = 6;

/// Base push force per tick applied by the Mob Fan.
pub const FAN_BASE_PUSH: f64 = 0.5;

/// Base push range of the Mob Fan in blocks.
pub const FAN_BASE_RANGE: f64 = 5.0;

/// Base tick interval for the Mob Masher (Saw) damage pulse.
pub const SAW_TICK_INTERVAL: u64 = 10;

/// Base damage of the Mob Masher (Saw) before upgrades.
pub const SAW_BASE_DAMAGE: f32 = 6.0;

/// Damage dealt by Iron Spikes on contact.
pub const SPIKES_DAMAGE: f32 = 5.0;

/// Push velocity applied by Entity Conveyor per entity_inside tick.
pub const CONVEYOR_SPEED: f64 = 0.2;

/// Base radius of the Absorption Hopper ([-3..4] = 3.5 blocks from center).
pub const HOPPER_BASE_RADIUS: f64 = 3.5;

/// Effective radius of an active Ender Inhibitor.
pub const ENDER_INHIBITOR_RADIUS: f64 = 8.0;

/// Effective radius of an active Wither / Dragon Muffler.
pub const MUFFLER_RADIUS: f64 = 16.0;

/// Approximate mB of Fluid XP absorbed per `minecraft:experience_orb` when Horizon
/// does not expose the orb's raw XP value (5 XP * 20 mB/XP = 100 mB).
pub const XP_ORB_DEFAULT_MB: u32 = 5 * XP_MB_PER_POINT;

/// Server tick interval for Dreadful / Delightful Dirt active spawn scans (10 s).
pub const DIRT_TICK_INTERVAL: u64 = 200;

/// Maximum nearby mobs allowed before Dreadful / Delightful Dirt pauses spawning.
pub const DIRT_DENSITY_CAP: usize = 5;

/// Maximum light level (inclusive) allowing Dreadful Dirt hostile spawns.
pub const DREADFUL_MAX_LIGHT: u8 = 7;

/// Minimum light level (inclusive) allowing Delightful Dirt passive spawns.
pub const DELIGHTFUL_MIN_LIGHT: u8 = 9;

/// All 20 registered MGU block paths (without namespace).
pub const ALL_BLOCKS: &[&str] = &[
    "fan",
    "saw",
    "absorption_hopper",
    "spikes",
    "tank",
    "tank_sink",
    "jumbo_tank",
    "xp_tap",
    "wither_muffler",
    "dragon_muffler",
    "dark_oak_stone",
    "entity_conveyor",
    "ender_inhibitor_on",
    "ender_inhibitor_off",
    "tinted_glass",
    "xpsolidifier",
    "dreadful_dirt",
    "delightful_dirt",
    "solid_xp_block",
    "entity_spawner",
];

/// All 26 registered MGU item paths (including `fluid_xp_bucket`).
pub const ALL_ITEMS: &[&str] = &[
    "fan_upgrade_width",
    "fan_upgrade_height",
    "fan_upgrade_speed",
    "absorption_upgrade",
    "saw_upgrade_arthropod",
    "saw_upgrade_beheading",
    "saw_upgrade_fire",
    "saw_upgrade_looting",
    "saw_upgrade_sharpness",
    "saw_upgrade_smite",
    "mob_swab",
    "mob_swab_used",
    "gm_chicken_feed",
    "gm_chicken_feed_cursed",
    "nutritious_chicken_feed",
    "fluid_xp_bucket",
    "null_sword",
    "rotten_egg",
    "golden_egg",
    "solid_xp_mould_blank",
    "solid_xp_mould_baby",
    "solid_xp_baby",
    "xp_solidifier_upgrade",
    "spawner_upgrade_width",
    "spawner_upgrade_height",
    "monocle",
];

/// Hostile mob pool for Dreadful Dirt.
pub const DREADFUL_MOBS: &[&str] = &[
    "minecraft:zombie",
    "minecraft:skeleton",
    "minecraft:spider",
    "minecraft:creeper",
    "minecraft:enderman",
    "minecraft:witch",
];

/// Passive mob pool for Delightful Dirt.
pub const DELIGHTFUL_MOBS: &[&str] = &[
    "minecraft:cow",
    "minecraft:sheep",
    "minecraft:pig",
    "minecraft:chicken",
    "minecraft:rabbit",
];

/// Entity ids excluded from Mob Swabbing (`tags/entity_type/no_swab.json`).
pub const NO_SWAB_ENTITIES: &[&str] = &["minecraft:wither", "minecraft:ender_dragon"];

/// Undead mob ids for Saw Smite bonus damage.
pub const UNDEAD_MOBS: &[&str] = &[
    "minecraft:zombie",
    "minecraft:zombie_villager",
    "minecraft:husk",
    "minecraft:drowned",
    "minecraft:skeleton",
    "minecraft:stray",
    "minecraft:bogged",
    "minecraft:wither_skeleton",
    "minecraft:wither",
    "minecraft:phantom",
    "minecraft:zombified_piglin",
    "minecraft:zoglin",
    "minecraft:skeleton_horse",
    "minecraft:zombie_horse",
];

/// Arthropod mob ids for Saw Bane of Arthropods bonus damage.
pub const ARTHROPOD_MOBS: &[&str] = &[
    "minecraft:spider",
    "minecraft:cave_spider",
    "minecraft:silverfish",
    "minecraft:endermite",
    "minecraft:bee",
];

/// Validate a Horizon / Minecraft namespace or path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Whether `entity_id` may be captured with a Mob Swab.
pub fn is_swabbable(entity_id: &str) -> bool {
    is_valid_id(entity_id) && !NO_SWAB_ENTITIES.contains(&entity_id)
}

/// Whether `entity_id` is undead (for Saw Smite bonus).
pub fn is_undead(entity_id: &str) -> bool {
    UNDEAD_MOBS.contains(&entity_id)
}

/// Whether `entity_id` is an arthropod (for Saw Arthropod bonus).
pub fn is_arthropod(entity_id: &str) -> bool {
    ARTHROPOD_MOBS.contains(&entity_id)
}

/// Check if a block id belongs to Mob Grinding Utils.
pub fn is_mgu_block(block_id: &str) -> bool {
    block_id
        .strip_prefix("mob_grinding_utils:")
        .is_some_and(|p| ALL_BLOCKS.contains(&p))
}

/// Check if a sound id should be muffled by an active Wither or Dragon muffler.
pub fn is_muffled_sound(sound_id: &str, has_wither_muffler: bool, has_dragon_muffler: bool) -> bool {
    if has_wither_muffler && sound_id.contains("entity.wither.") {
        return true;
    }
    if has_dragon_muffler && sound_id.contains("entity.ender_dragon.") {
        return true;
    }
    false
}

/// Six cardinal block facings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Facing {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Facing {
    /// Unit offset vector `(dx, dy, dz)`.
    pub const fn offset(self) -> [i32; 3] {
        match self {
            Facing::Down => [0, -1, 0],
            Facing::Up => [0, 1, 0],
            Facing::North => [0, 0, -1],
            Facing::South => [0, 0, 1],
            Facing::West => [-1, 0, 0],
            Facing::East => [1, 0, 0],
        }
    }

    /// Opposite facing.
    pub const fn opposite(self) -> Facing {
        match self {
            Facing::Down => Facing::Up,
            Facing::Up => Facing::Down,
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            Facing::West => Facing::East,
            Facing::East => Facing::West,
        }
    }

    /// Parse a facing name (case-insensitive); defaults to `North` if unknown.
    pub fn from_name(name: &str) -> Option<Facing> {
        match name {
            "down" => Some(Facing::Down),
            "up" => Some(Facing::Up),
            "north" => Some(Facing::North),
            "south" => Some(Facing::South),
            "west" => Some(Facing::West),
            "east" => Some(Facing::East),
            _ => None,
        }
    }

    /// Cycle horizontally (North -> East -> South -> West -> North).
    pub const fn rotate_cw(self) -> Facing {
        match self {
            Facing::North => Facing::East,
            Facing::East => Facing::South,
            Facing::South => Facing::West,
            Facing::West => Facing::North,
            other => other,
        }
    }
}

/// Deterministic xorshift64 PRNG for clean-room mob selection & beheading rolls.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// Seed a new deterministic PRNG (substitutes non-zero seed if 0 given).
    pub const fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    /// Advance and return the next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Return a value in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    /// Return an index in `0..len` (panics if `len == 0`).
    pub fn next_index(&mut self, len: usize) -> usize {
        (self.next_u64() as usize) % len
    }
}

/// Vanilla Minecraft experience math matching `TileEntitySinkTank`.
pub struct XpMath;

impl XpMath {
    /// Total cumulative XP required to reach `level` from level 0.
    pub fn xp_for_level(level: i32) -> i64 {
        if level <= 0 {
            return 0;
        }
        let l = i64::from(level);
        if level <= 16 {
            l * l + 6 * l
        } else if level <= 31 {
            ((2.5 * (l as f64) * (l as f64) - 40.5 * (l as f64) + 360.0).floor()) as i64
        } else {
            ((4.5 * (l as f64) * (l as f64) - 162.5 * (l as f64) + 2220.0).floor()) as i64
        }
    }

    /// Player level corresponding to cumulative `xp`.
    pub fn level_for_xp(xp: i64) -> i32 {
        if xp <= 0 {
            return 0;
        }
        let mut level = 0i32;
        while Self::xp_for_level(level + 1) <= xp {
            level += 1;
        }
        level
    }

    /// Convert XP points to Fluid XP millibuckets (20 mB per point).
    pub const fn xp_to_mb(xp: u32) -> u32 {
        xp.saturating_mul(XP_MB_PER_POINT)
    }

    /// Convert Fluid XP millibuckets to whole XP points (floor division by 20).
    pub const fn mb_to_xp(mb: u32) -> u32 {
        mb / XP_MB_PER_POINT
    }

    /// XP granted when eating `count` Jelly Babies (single or shift-eat whole stack).
    pub const fn solid_xp_total(count: u32, sneaking: bool) -> (u32, u32) {
        let eaten = if sneaking && count > 1 { count } else { 1 };
        (eaten, eaten.saturating_mul(SOLID_XP_BABY_VALUE))
    }
}

/// Fluid XP storage tank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidTank {
    pub capacity_mb: u32,
    pub amount_mb: u32,
}

impl FluidTank {
    /// Create an empty tank with `capacity_mb` capacity.
    pub const fn new(capacity_mb: u32) -> Self {
        Self { capacity_mb, amount_mb: 0 }
    }

    /// Remaining free space in millibuckets.
    pub const fn space_mb(&self) -> u32 {
        self.capacity_mb.saturating_sub(self.amount_mb)
    }

    /// Fill up to `mb` millibuckets; returns amount actually accepted.
    pub fn fill(&mut self, mb: u32) -> u32 {
        let accepted = mb.min(self.space_mb());
        self.amount_mb += accepted;
        accepted
    }

    /// Drain up to `mb` millibuckets; returns amount actually drained.
    pub fn drain(&mut self, mb: u32) -> u32 {
        let drained = mb.min(self.amount_mb);
        self.amount_mb -= drained;
        drained
    }

    /// Fill from raw XP points (20 mB/XP); returns leftover XP points that did not fit.
    pub fn fill_from_xp(&mut self, xp_points: u32) -> u32 {
        let mb = XpMath::xp_to_mb(xp_points);
        let accepted = self.fill(mb);
        xp_points.saturating_sub(XpMath::mb_to_xp(accepted))
    }

    /// Fill level as an integer percentage `0..=100`.
    pub fn fill_pct(&self) -> u32 {
        if self.capacity_mb == 0 {
            0
        } else {
            ((u64::from(self.amount_mb) * 100) / u64::from(self.capacity_mb)) as u32
        }
    }

    /// Try to fill one Experience Bottle (200 mB); returns `true` on success.
    pub fn fill_xp_bottle(&mut self) -> bool {
        if self.amount_mb >= BOTTLE_XP_MB {
            self.amount_mb -= BOTTLE_XP_MB;
            true
        } else {
            false
        }
    }
}

/// Axis-aligned bounding box `[min_x, min_y, min_z, max_x, max_y, max_z]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    /// Whether point `p` lies inside this box (inclusive).
    pub fn contains(&self, p: [f64; 3]) -> bool {
        (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i])
    }
}

/// Mob Fan state and upgrades.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FanState {
    pub facing: Facing,
    pub active: bool,
    pub width_upgrades: u32,
    pub height_upgrades: u32,
    pub speed_upgrades: u32,
}

impl FanState {
    /// Create a new active fan facing `facing`.
    pub const fn new(facing: Facing) -> Self {
        Self {
            facing,
            active: true,
            width_upgrades: 0,
            height_upgrades: 0,
            speed_upgrades: 0,
        }
    }

    /// Effective push reach in blocks (`FAN_BASE_RANGE + speed_upgrades`).
    pub fn range(&self) -> f64 {
        FAN_BASE_RANGE + f64::from(self.speed_upgrades.min(FAN_MAX_UPGRADES))
    }

    /// Push velocity vector per tick in blocks/tick.
    pub fn push_vector(&self) -> [f64; 3] {
        if !self.active {
            return [0.0; 3];
        }
        let d = self.facing.offset();
        let scale = FAN_BASE_PUSH * (1.0 + 0.1 * f64::from(self.speed_upgrades.min(FAN_MAX_UPGRADES)));
        [f64::from(d[0]) * scale, f64::from(d[1]) * scale, f64::from(d[2]) * scale]
    }

    /// Compute push AABB starting from block `pos`.
    pub fn aabb(&self, pos: [i32; 3]) -> Aabb {
        let len = self.range();
        let w = f64::from(self.width_upgrades.min(FAN_MAX_UPGRADES));
        let h = f64::from(self.height_upgrades.min(FAN_MAX_UPGRADES));
        let cx = f64::from(pos[0]) + 0.5;
        let cy = f64::from(pos[1]) + 0.5;
        let cz = f64::from(pos[2]) + 0.5;
        match self.facing {
            Facing::North => Aabb {
                min: [cx - 0.5 - w, cy - 0.5 - h, cz - 0.5 - len],
                max: [cx + 0.5 + w, cy + 0.5 + h, cz - 0.5],
            },
            Facing::South => Aabb {
                min: [cx - 0.5 - w, cy - 0.5 - h, cz + 0.5],
                max: [cx + 0.5 + w, cy + 0.5 + h, cz + 0.5 + len],
            },
            Facing::West => Aabb {
                min: [cx - 0.5 - len, cy - 0.5 - h, cz - 0.5 - w],
                max: [cx - 0.5, cy + 0.5 + h, cz + 0.5 + w],
            },
            Facing::East => Aabb {
                min: [cx + 0.5, cy - 0.5 - h, cz - 0.5 - w],
                max: [cx + 0.5 + len, cy + 0.5 + h, cz + 0.5 + w],
            },
            Facing::Up => Aabb {
                min: [cx - 0.5 - w, cy + 0.5, cz - 0.5 - h],
                max: [cx + 0.5 + w, cy + 0.5 + len, cz + 0.5 + h],
            },
            Facing::Down => Aabb {
                min: [cx - 0.5 - w, cy - 0.5 - len, cz - 0.5 - h],
                max: [cx + 0.5 + w, cy - 0.5, cz + 0.5 + h],
            },
        }
    }

    /// Add one upgrade if below cap. Returns `true` if installed.
    pub fn add_upgrade(&mut self, upgrade_item: &str) -> bool {
        match upgrade_item {
            "mob_grinding_utils:fan_upgrade_width" if self.width_upgrades < FAN_MAX_UPGRADES => {
                self.width_upgrades += 1;
                true
            }
            "mob_grinding_utils:fan_upgrade_height" if self.height_upgrades < FAN_MAX_UPGRADES => {
                self.height_upgrades += 1;
                true
            }
            "mob_grinding_utils:fan_upgrade_speed" if self.speed_upgrades < FAN_MAX_UPGRADES => {
                self.speed_upgrades += 1;
                true
            }
            _ => false,
        }
    }
}

/// Mob Masher (Saw) upgrades, each capped at `MASHER_MAX_UPGRADES` (10).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SawUpgrades {
    pub sharpness: u32,
    pub smite: u32,
    pub arthropod: u32,
    pub fire: u32,
    pub looting: u32,
    pub beheading: u32,
}

/// Mob Masher (Saw) machine state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SawState {
    pub active: bool,
    pub upgrades: SawUpgrades,
}

impl Default for SawState {
    fn default() -> Self {
        Self { active: true, upgrades: SawUpgrades::default() }
    }
}

impl SawState {
    /// Damage dealt to `entity_id` per pulse (matches vanilla enchantment math).
    pub fn compute_damage(&self, entity_id: &str) -> f32 {
        let mut dmg = SAW_BASE_DAMAGE;
        if self.upgrades.sharpness > 0 {
            let lvl = self.upgrades.sharpness.min(MASHER_MAX_UPGRADES) as f32;
            dmg += 0.5 * lvl + 0.5;
        }
        if self.upgrades.smite > 0 && is_undead(entity_id) {
            dmg += 2.5 * self.upgrades.smite.min(MASHER_MAX_UPGRADES) as f32;
        }
        if self.upgrades.arthropod > 0 && is_arthropod(entity_id) {
            dmg += 2.5 * self.upgrades.arthropod.min(MASHER_MAX_UPGRADES) as f32;
        }
        dmg
    }

    /// Fire duration in seconds from Fire Aspect upgrades (4s per level).
    pub fn burn_seconds(&self) -> u32 {
        self.upgrades.fire.min(MASHER_MAX_UPGRADES) * 4
    }

    /// Looting bonus level.
    pub fn looting_level(&self) -> u32 {
        self.upgrades.looting.min(MASHER_MAX_UPGRADES)
    }

    /// Beheading drop probability in `[0.0, 1.0]` (`10%` per upgrade, capped at 100%).
    pub fn beheading_chance(&self) -> f64 {
        (f64::from(self.upgrades.beheading.min(MASHER_MAX_UPGRADES)) * 0.10).min(1.0)
    }

    /// Install one Saw upgrade if below `MASHER_MAX_UPGRADES`.
    pub fn add_upgrade(&mut self, upgrade_item: &str) -> bool {
        let slot = match upgrade_item {
            "mob_grinding_utils:saw_upgrade_sharpness" => &mut self.upgrades.sharpness,
            "mob_grinding_utils:saw_upgrade_smite" => &mut self.upgrades.smite,
            "mob_grinding_utils:saw_upgrade_arthropod" => &mut self.upgrades.arthropod,
            "mob_grinding_utils:saw_upgrade_fire" => &mut self.upgrades.fire,
            "mob_grinding_utils:saw_upgrade_looting" => &mut self.upgrades.looting,
            "mob_grinding_utils:saw_upgrade_beheading" => &mut self.upgrades.beheading,
            _ => return false,
        };
        if *slot >= MASHER_MAX_UPGRADES {
            return false;
        }
        *slot += 1;
        true
    }
}

/// Vanilla beheading drop table (`data/mob_grinding_utils/recipe/beheading/*.json`).
pub fn beheading_drop(entity_id: &str) -> Option<&'static str> {
    match entity_id {
        "minecraft:zombie" => Some("minecraft:zombie_head"),
        "minecraft:skeleton" => Some("minecraft:skeleton_skull"),
        "minecraft:wither_skeleton" => Some("minecraft:wither_skeleton_skull"),
        "minecraft:creeper" => Some("minecraft:creeper_head"),
        "minecraft:ender_dragon" => Some("minecraft:dragon_head"),
        _ => None,
    }
}

/// Roll a beheading drop using the saw's actual beheading upgrade probability.
pub fn roll_beheading(saw: &SawState, entity_id: &str, rng: &mut Rng) -> Option<&'static str> {
    let chance = saw.beheading_chance();
    if chance <= 0.0 {
        return None;
    }
    let head = beheading_drop(entity_id)?;
    if chance >= 1.0 || rng.next_f64() < chance {
        Some(head)
    } else {
        None
    }
}

/// Compute conveyor push velocity vector along `facing`.
pub const fn conveyor_push_vector(facing: Facing) -> [f64; 3] {
    let d = facing.offset();
    [
        (d[0] as f64) * CONVEYOR_SPEED,
        0.0,
        (d[2] as f64) * CONVEYOR_SPEED,
    ]
}

/// Map a vanilla mob id to its spawn egg item id (for `gm_chicken_feed` -> chicken).
pub fn spawn_egg_for(entity_id: &str) -> Option<&'static str> {
    match entity_id {
        "minecraft:allay" => Some("minecraft:allay_spawn_egg"),
        "minecraft:armadillo" => Some("minecraft:armadillo_spawn_egg"),
        "minecraft:axolotl" => Some("minecraft:axolotl_spawn_egg"),
        "minecraft:bat" => Some("minecraft:bat_spawn_egg"),
        "minecraft:bee" => Some("minecraft:bee_spawn_egg"),
        "minecraft:blaze" => Some("minecraft:blaze_spawn_egg"),
        "minecraft:bogged" => Some("minecraft:bogged_spawn_egg"),
        "minecraft:breeze" => Some("minecraft:breeze_spawn_egg"),
        "minecraft:camel" => Some("minecraft:camel_spawn_egg"),
        "minecraft:cat" => Some("minecraft:cat_spawn_egg"),
        "minecraft:cave_spider" => Some("minecraft:cave_spider_spawn_egg"),
        "minecraft:chicken" => Some("minecraft:chicken_spawn_egg"),
        "minecraft:cod" => Some("minecraft:cod_spawn_egg"),
        "minecraft:cow" => Some("minecraft:cow_spawn_egg"),
        "minecraft:creeper" => Some("minecraft:creeper_spawn_egg"),
        "minecraft:dolphin" => Some("minecraft:dolphin_spawn_egg"),
        "minecraft:donkey" => Some("minecraft:donkey_spawn_egg"),
        "minecraft:drowned" => Some("minecraft:drowned_spawn_egg"),
        "minecraft:elder_guardian" => Some("minecraft:elder_guardian_spawn_egg"),
        "minecraft:enderman" => Some("minecraft:enderman_spawn_egg"),
        "minecraft:endermite" => Some("minecraft:endermite_spawn_egg"),
        "minecraft:evoker" => Some("minecraft:evoker_spawn_egg"),
        "minecraft:fox" => Some("minecraft:fox_spawn_egg"),
        "minecraft:frog" => Some("minecraft:frog_spawn_egg"),
        "minecraft:ghast" => Some("minecraft:ghast_spawn_egg"),
        "minecraft:glow_squid" => Some("minecraft:glow_squid_spawn_egg"),
        "minecraft:goat" => Some("minecraft:goat_spawn_egg"),
        "minecraft:guardian" => Some("minecraft:guardian_spawn_egg"),
        "minecraft:hoglin" => Some("minecraft:hoglin_spawn_egg"),
        "minecraft:horse" => Some("minecraft:horse_spawn_egg"),
        "minecraft:husk" => Some("minecraft:husk_spawn_egg"),
        "minecraft:iron_golem" => Some("minecraft:iron_golem_spawn_egg"),
        "minecraft:llama" => Some("minecraft:llama_spawn_egg"),
        "minecraft:magma_cube" => Some("minecraft:magma_cube_spawn_egg"),
        "minecraft:mooshroom" => Some("minecraft:mooshroom_spawn_egg"),
        "minecraft:mule" => Some("minecraft:mule_spawn_egg"),
        "minecraft:ocelot" => Some("minecraft:ocelot_spawn_egg"),
        "minecraft:panda" => Some("minecraft:panda_spawn_egg"),
        "minecraft:parrot" => Some("minecraft:parrot_spawn_egg"),
        "minecraft:phantom" => Some("minecraft:phantom_spawn_egg"),
        "minecraft:pig" => Some("minecraft:pig_spawn_egg"),
        "minecraft:piglin" => Some("minecraft:piglin_spawn_egg"),
        "minecraft:piglin_brute" => Some("minecraft:piglin_brute_spawn_egg"),
        "minecraft:pillager" => Some("minecraft:pillager_spawn_egg"),
        "minecraft:polar_bear" => Some("minecraft:polar_bear_spawn_egg"),
        "minecraft:pufferfish" => Some("minecraft:pufferfish_spawn_egg"),
        "minecraft:rabbit" => Some("minecraft:rabbit_spawn_egg"),
        "minecraft:ravager" => Some("minecraft:ravager_spawn_egg"),
        "minecraft:salmon" => Some("minecraft:salmon_spawn_egg"),
        "minecraft:sheep" => Some("minecraft:sheep_spawn_egg"),
        "minecraft:shulker" => Some("minecraft:shulker_spawn_egg"),
        "minecraft:silverfish" => Some("minecraft:silverfish_spawn_egg"),
        "minecraft:skeleton" => Some("minecraft:skeleton_spawn_egg"),
        "minecraft:skeleton_horse" => Some("minecraft:skeleton_horse_spawn_egg"),
        "minecraft:slime" => Some("minecraft:slime_spawn_egg"),
        "minecraft:sniffer" => Some("minecraft:sniffer_spawn_egg"),
        "minecraft:snow_golem" => Some("minecraft:snow_golem_spawn_egg"),
        "minecraft:spider" => Some("minecraft:spider_spawn_egg"),
        "minecraft:squid" => Some("minecraft:squid_spawn_egg"),
        "minecraft:stray" => Some("minecraft:stray_spawn_egg"),
        "minecraft:strider" => Some("minecraft:strider_spawn_egg"),
        "minecraft:tadpole" => Some("minecraft:tadpole_spawn_egg"),
        "minecraft:trader_llama" => Some("minecraft:trader_llama_spawn_egg"),
        "minecraft:tropical_fish" => Some("minecraft:tropical_fish_spawn_egg"),
        "minecraft:turtle" => Some("minecraft:turtle_spawn_egg"),
        "minecraft:vex" => Some("minecraft:vex_spawn_egg"),
        "minecraft:villager" => Some("minecraft:villager_spawn_egg"),
        "minecraft:vindicator" => Some("minecraft:vindicator_spawn_egg"),
        "minecraft:wandering_trader" => Some("minecraft:wandering_trader_spawn_egg"),
        "minecraft:warden" => Some("minecraft:warden_spawn_egg"),
        "minecraft:witch" => Some("minecraft:witch_spawn_egg"),
        "minecraft:wither_skeleton" => Some("minecraft:wither_skeleton_spawn_egg"),
        "minecraft:wolf" => Some("minecraft:wolf_spawn_egg"),
        "minecraft:zoglin" => Some("minecraft:zoglin_spawn_egg"),
        "minecraft:zombie" => Some("minecraft:zombie_spawn_egg"),
        "minecraft:zombie_horse" => Some("minecraft:zombie_horse_spawn_egg"),
        "minecraft:zombie_villager" => Some("minecraft:zombie_villager_spawn_egg"),
        "minecraft:zombified_piglin" => Some("minecraft:zombified_piglin_spawn_egg"),
        _ => None,
    }
}

/// Per-side I/O mode for the Absorption Hopper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideMode {
    None,
    Item,
    Fluid,
}

impl SideMode {
    /// Cycle None -> Item -> Fluid -> None.
    pub const fn next(self) -> Self {
        match self {
            SideMode::None => SideMode::Item,
            SideMode::Item => SideMode::Fluid,
            SideMode::Fluid => SideMode::None,
        }
    }
}

/// Absorption Hopper state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbsorptionHopperState {
    pub tank: FluidTank,
    pub upgrades: u32,
    pub sides: [SideMode; 6],
}

impl Default for AbsorptionHopperState {
    fn default() -> Self {
        Self {
            tank: FluidTank::new(HOPPER_TANK_CAPACITY_MB),
            upgrades: 0,
            sides: [SideMode::None; 6],
        }
    }
}

impl AbsorptionHopperState {
    /// Collection radius in blocks (`3.5 + upgrades`).
    pub fn radius(&self) -> f64 {
        HOPPER_BASE_RADIUS + f64::from(self.upgrades.min(HOPPER_MAX_UPGRADES))
    }

    /// Install an Absorption Upgrade if below cap.
    pub fn add_upgrade(&mut self) -> bool {
        if self.upgrades >= HOPPER_MAX_UPGRADES {
            return false;
        }
        self.upgrades += 1;
        true
    }
}

/// XP Tap state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XpTapState {
    pub active: bool,
}

impl XpTapState {
    /// Attempt to pour 1 XP point (20 mB) from `tank`. Returns XP points poured (`0` or `1`).
    pub fn pour_tick(&self, tank: &mut FluidTank) -> u32 {
        if !self.active || tank.amount_mb < XP_MB_PER_POINT {
            return 0;
        }
        tank.drain(XP_MB_PER_POINT) / XP_MB_PER_POINT
    }
}

/// XP Solidifier state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XpSolidifierState {
    pub tank: FluidTank,
    pub active: bool,
    pub has_baby_mould: bool,
    pub speed_upgrades: u32,
    pub progress: u32,
}

impl Default for XpSolidifierState {
    fn default() -> Self {
        Self {
            tank: FluidTank::new(SOLIDIFIER_TANK_CAPACITY_MB),
            active: true,
            has_baby_mould: false,
            speed_upgrades: 0,
            progress: 0,
        }
    }
}

impl XpSolidifierState {
    /// Progress gained per server tick (`1 + speed_upgrades`).
    pub fn speed_per_tick(&self) -> u32 {
        1 + self.speed_upgrades.min(SOLIDIFIER_MAX_UPGRADES)
    }

    /// Install one speed upgrade if below cap.
    pub fn add_upgrade(&mut self) -> bool {
        if self.speed_upgrades >= SOLIDIFIER_MAX_UPGRADES {
            return false;
        }
        self.speed_upgrades += 1;
        true
    }

    /// Advance one tick. Returns `true` when one `solid_xp_baby` finishes crafting.
    pub fn tick(&mut self) -> bool {
        if !self.active || !self.has_baby_mould || self.tank.amount_mb < SOLID_XP_BABY_FLUID_MB {
            self.progress = 0;
            return false;
        }
        self.progress = self.progress.saturating_add(self.speed_per_tick());
        if self.progress >= SOLIDIFIER_BASE_TICKS {
            self.progress = 0;
            self.tank.drain(SOLID_XP_BABY_FLUID_MB);
            true
        } else {
            false
        }
    }
}

/// Entity Spawner state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntitySpawnerState {
    pub active: bool,
    pub entity_id: Option<String>,
    pub width_upgrades: u32,
    pub height_upgrades: u32,
    pub progress: u32,
}

impl Default for EntitySpawnerState {
    fn default() -> Self {
        Self {
            active: false,
            entity_id: None,
            width_upgrades: 0,
            height_upgrades: 0,
            progress: 0,
        }
    }
}

impl EntitySpawnerState {
    /// Spawn area half-extent `(xz_radius, y_radius)` in blocks.
    pub fn spawn_radius(&self) -> (i32, i32) {
        (
            1 + self.width_upgrades.min(SPAWNER_MAX_UPGRADES) as i32,
            1 + self.height_upgrades.min(SPAWNER_MAX_UPGRADES) as i32,
        )
    }

    /// Install a width or height upgrade if below cap.
    pub fn add_upgrade(&mut self, upgrade_item: &str) -> bool {
        match upgrade_item {
            "mob_grinding_utils:spawner_upgrade_width"
                if self.width_upgrades < SPAWNER_MAX_UPGRADES =>
            {
                self.width_upgrades += 1;
                true
            }
            "mob_grinding_utils:spawner_upgrade_height"
                if self.height_upgrades < SPAWNER_MAX_UPGRADES =>
            {
                self.height_upgrades += 1;
                true
            }
            _ => false,
        }
    }

    /// Advance one tick. Returns `Some(entity_id)` when a mob should spawn.
    pub fn tick(&mut self) -> Option<String> {
        let entity = self.entity_id.as_ref()?;
        if !self.active {
            self.progress = 0;
            return None;
        }
        self.progress += 1;
        if self.progress >= SPAWNER_BASE_TICKS {
            self.progress = 0;
            Some(entity.clone())
        } else {
            None
        }
    }
}

/// Evaluate whether Dreadful Dirt should spawn a hostile mob and pick one deterministically.
pub fn dreadful_dirt_spawn(light_level: u8, nearby_mobs: usize, rng: &mut Rng) -> Option<&'static str> {
    if light_level > DREADFUL_MAX_LIGHT || nearby_mobs >= DIRT_DENSITY_CAP {
        return None;
    }
    Some(DREADFUL_MOBS[rng.next_index(DREADFUL_MOBS.len())])
}

/// Evaluate whether Delightful Dirt should spawn a passive mob and pick one deterministically.
pub fn delightful_dirt_spawn(
    light_level: u8,
    nearby_mobs: usize,
    rng: &mut Rng,
) -> Option<&'static str> {
    if light_level < DELIGHTFUL_MIN_LIGHT || nearby_mobs >= DIRT_DENSITY_CAP {
        return None;
    }
    Some(DELIGHTFUL_MOBS[rng.next_index(DELIGHTFUL_MOBS.len())])
}

/// Return the spawn-area offsets of a 5×5 patch centered at `center` (for Rotten / Golden Egg).
pub fn egg_patch_offsets() -> Vec<[i32; 3]> {
    let mut out = Vec::with_capacity(25);
    for dx in -2..=2 {
        for dz in -2..=2 {
            out.push([dx, 0, dz]);
        }
    }
    out
}

/// Check Euclidean distance between two positions against `radius`.
pub fn within_radius(a: [f64; 3], b: [f64; 3], radius: f64) -> bool {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz <= radius * radius
}

/// Block coordinate key `(dimension, [x, y, z])`.
pub type BlockCoord = (String, [i32; 3]);

/// Deterministic in-memory state store for placed MGU machines and utilities.
#[derive(Debug, Default)]
pub struct WorldState {
    pub tanks: BTreeMap<BlockCoord, FluidTank>,
    pub fans: BTreeMap<BlockCoord, FanState>,
    pub saws: BTreeMap<BlockCoord, SawState>,
    pub hoppers: BTreeMap<BlockCoord, AbsorptionHopperState>,
    pub taps: BTreeMap<BlockCoord, XpTapState>,
    pub solidifiers: BTreeMap<BlockCoord, XpSolidifierState>,
    pub spawners: BTreeMap<BlockCoord, EntitySpawnerState>,
    pub ender_inhibitors: BTreeMap<BlockCoord, bool>,
    pub wither_mufflers: BTreeMap<BlockCoord, bool>,
    pub dragon_mufflers: BTreeMap<BlockCoord, bool>,
    /// Tracked Dreadful (`true`) / Delightful (`false`) dirt coordinates for `server_tick` spawns.
    pub dirt_blocks: BTreeMap<BlockCoord, bool>,
    /// Last swabbed entity id per player UUID.
    pub swabbed_by_player: BTreeMap<u128, String>,
    /// Entity id -> last saw coordinate that damaged it (for death count & beheading roll).
    pub recent_saw_hits: BTreeMap<u32, BlockCoord>,
    /// Total XP mobs killed by Saws (diagnostic counter).
    pub saw_kills: u64,
    /// Total teleports inhibited by Ender Inhibitors (diagnostic counter).
    pub teleports_inhibited: u64,
    /// Total sounds muffled by Wither/Dragon Mufflers (diagnostic counter).
    pub sounds_muffled: u64,
}

impl WorldState {
    /// Register a placed MGU block by un-namespaced path so it begins ticking/tracking immediately.
    pub fn register_placed_block(&mut self, block_path: &str, coord: BlockCoord) {
        match block_path {
            "tank" => {
                self.tanks.entry(coord).or_insert_with(|| FluidTank::new(TANK_CAPACITY_MB));
            }
            "jumbo_tank" => {
                self.tanks
                    .entry(coord)
                    .or_insert_with(|| FluidTank::new(JUMBO_TANK_CAPACITY_MB));
            }
            "tank_sink" => {
                self.tanks
                    .entry(coord)
                    .or_insert_with(|| FluidTank::new(SINK_TANK_CAPACITY_MB));
            }
            "fan" => {
                self.fans.entry(coord).or_insert_with(|| FanState::new(Facing::North));
            }
            "saw" => {
                self.saws.entry(coord).or_default();
            }
            "absorption_hopper" => {
                self.hoppers.entry(coord).or_default();
            }
            "xp_tap" => {
                self.taps.entry(coord).or_default();
            }
            "xpsolidifier" => {
                self.solidifiers.entry(coord).or_default();
            }
            "entity_spawner" => {
                self.spawners.entry(coord).or_default();
            }
            "ender_inhibitor_on" => {
                self.ender_inhibitors.insert(coord, true);
            }
            "ender_inhibitor_off" => {
                self.ender_inhibitors.insert(coord, false);
            }
            "wither_muffler" => {
                self.wither_mufflers.entry(coord).or_insert(true);
            }
            "dragon_muffler" => {
                self.dragon_mufflers.entry(coord).or_insert(true);
            }
            "dreadful_dirt" => {
                self.dirt_blocks.insert(coord, true);
            }
            "delightful_dirt" => {
                self.dirt_blocks.insert(coord, false);
            }
            _ => {}
        }
    }

    /// Remove any tracked machine or utility state at `coord`.
    pub fn remove_placed_block(&mut self, coord: &BlockCoord) {
        self.tanks.remove(coord);
        self.fans.remove(coord);
        self.saws.remove(coord);
        self.hoppers.remove(coord);
        self.taps.remove(coord);
        self.solidifiers.remove(coord);
        self.spawners.remove(coord);
        self.ender_inhibitors.remove(coord);
        self.wither_mufflers.remove(coord);
        self.dragon_mufflers.remove(coord);
        self.dirt_blocks.remove(coord);
    }

    /// Whether any active Ender Inhibitor is within `ENDER_INHIBITOR_RADIUS` of `target`.
    pub fn is_ender_inhibited(&self, dimension: &str, target: [f64; 3]) -> bool {
        self.ender_inhibitors.iter().any(|((dim, pos), &active)| {
            active
                && dim == dimension
                && within_radius(
                    target,
                    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5],
                    ENDER_INHIBITOR_RADIUS,
                )
        })
    }

    /// Whether any active Wither or Dragon muffler covers `sound_id` at `origin`.
    pub fn should_muffle_sound(&self, dimension: &str, origin: [f64; 3], sound_id: &str) -> bool {
        let wither_near = self.wither_mufflers.iter().any(|((dim, pos), &active)| {
            active
                && dim == dimension
                && within_radius(
                    origin,
                    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5],
                    MUFFLER_RADIUS,
                )
        });
        let dragon_near = self.dragon_mufflers.iter().any(|((dim, pos), &active)| {
            active
                && dim == dimension
                && within_radius(
                    origin,
                    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5],
                    MUFFLER_RADIUS,
                )
        });
        is_muffled_sound(sound_id, wither_near, dragon_near)
    }

    /// Total number of tracked MGU machines & utilities.
    pub fn total_machines(&self) -> usize {
        self.tanks.len()
            + self.fans.len()
            + self.saws.len()
            + self.hoppers.len()
            + self.taps.len()
            + self.solidifiers.len()
            + self.spawners.len()
            + self.ender_inhibitors.len()
            + self.wither_mufflers.len()
            + self.dragon_mufflers.len()
    }
}
