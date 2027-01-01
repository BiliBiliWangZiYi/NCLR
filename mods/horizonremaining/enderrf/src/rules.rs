//! Pure domain rules for Ender Storage: Energy (`enderrf`).
//!
//! Zero Horizon types — unit-tested standalone in `tests/logic`.
//! All constants and formulas match `enderrf-1.21.1-1.1.3.jar`:
//! - `EnderEnergyStorage`: capacity `100_000` FE/RF per frequency.
//! - `TileEnderBattery`: ejects up to `4_000` FE/tick per adjacent side when in Output mode.
//! - `EnderChemicalStorage`: capacity `64 * 1_000 = 64_000` mB per frequency.
//! - `TileEnderFlask`: ejects up to `400` mB/tick per adjacent side when in Output mode.
//! - `PressureState`: `a_pressure = false` is Input, `true` is Output; dial toggles both
//!   `a_pressure` and `invert_redstone`; neighbor redstone sets `a_pressure = !invert_redstone`
//!   while powered (exact upstream EnderStorage valve semantics).
//! - Sync packet cadence: every `20` game ticks or on state change.
//! - Comparator output: `(stored * 14 / capacity) + (stored > 0 ? 1 : 0)`.
//! - Rotation: `floor(y_rot * 4 / 360 + 2.5) & 3`, incremented modulo 4 on rotate.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "enderrf";

/// Registered block and item id for the Ender Battery.
pub const ENDER_BATTERY_ID: &str = "enderrf:ender_battery";

/// Registered block and item id for the Ender Flask.
pub const ENDER_FLASK_ID: &str = "enderrf:ender_flask";

/// Shared energy storage capacity per frequency (`EnderEnergyStorage`).
pub const ENDER_BATTERY_CAPACITY: u32 = 100_000;

/// Maximum energy pushed per adjacent direction per tick (`TileEnderBattery.ejectEnergy`).
pub const ENDER_BATTERY_EJECT_RATE: u32 = 4_000;

/// Shared chemical tank capacity per frequency (`EnderChemicalStorage`: `64 * FluidUtils.B`).
pub const ENDER_FLASK_CAPACITY: u64 = 64_000;

/// Maximum chemical volume pushed per adjacent direction per tick (`TileEnderFlask.ejectChemical`).
pub const ENDER_FLASK_EJECT_RATE: u64 = 400;

/// Periodic client sync interval in game ticks (`gameTime % 20 == 0`).
pub const SYNC_INTERVAL_TICKS: u64 = 20;

/// Upstream NBT key for block rotation (`0..=3`).
pub const NBT_ROT: &str = "rot";

/// Upstream NBT key for redstone inversion flag.
pub const NBT_INVERT_REDSTONE: &str = "ir";

/// Upstream NBT key for output mode (`a_pressure`).
pub const NBT_OUTPUT_MODE: &str = "output_mode";

/// NBT key for the 3-color frequency string.
pub const NBT_FREQ: &str = "freq";

/// NBT key for optional private owner string.
pub const NBT_OWNER: &str = "owner";

/// Number of distinct public frequencies (`16 * 16 * 16`).
pub const PUBLIC_FREQUENCY_COUNT: usize = 16 * 16 * 16;

/// All six cardinal neighbor offsets (matches `Direction.values()` iteration).
pub const ALL_OFFSETS: [[i32; 3]; 6] = [
    [0, -1, 0], // down
    [0, 1, 0],  // up
    [0, 0, -1], // north
    [0, 0, 1],  // south
    [-1, 0, 0], // west
    [1, 0, 0],  // east
];

/// Validate a Horizon identifier or namespace string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// The 16 Minecraft wool/dye colors used for EnderStorage frequencies (metadata order `0..=15`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Color {
    White = 0,
    Orange = 1,
    Magenta = 2,
    LightBlue = 3,
    Yellow = 4,
    Lime = 5,
    Pink = 6,
    Gray = 7,
    LightGray = 8,
    Cyan = 9,
    Purple = 10,
    Blue = 11,
    Brown = 12,
    Green = 13,
    Red = 14,
    Black = 15,
}

impl Color {
    /// All 16 colors in canonical metadata order.
    pub const ALL: [Color; 16] = [
        Color::White,
        Color::Orange,
        Color::Magenta,
        Color::LightBlue,
        Color::Yellow,
        Color::Lime,
        Color::Pink,
        Color::Gray,
        Color::LightGray,
        Color::Cyan,
        Color::Purple,
        Color::Blue,
        Color::Brown,
        Color::Green,
        Color::Red,
        Color::Black,
    ];

    /// Canonical lowercase name (matches vanilla dye/wool names).
    pub fn name(self) -> &'static str {
        match self {
            Color::White => "white",
            Color::Orange => "orange",
            Color::Magenta => "magenta",
            Color::LightBlue => "light_blue",
            Color::Yellow => "yellow",
            Color::Lime => "lime",
            Color::Pink => "pink",
            Color::Gray => "gray",
            Color::LightGray => "light_gray",
            Color::Cyan => "cyan",
            Color::Purple => "purple",
            Color::Blue => "blue",
            Color::Brown => "brown",
            Color::Green => "green",
            Color::Red => "red",
            Color::Black => "black",
        }
    }

    /// Canonical numeric index `0..=15`.
    pub fn index(self) -> u8 {
        self as u8
    }

    /// Lookup by numeric index (clamped modulo 16).
    pub fn from_index(idx: u8) -> Color {
        Color::ALL[(idx & 0x0f) as usize]
    }

    /// Parse a color name (case-insensitive; accepts `light_gray`/`silver` aliases).
    pub fn parse(raw: &str) -> Option<Color> {
        let low = raw.trim().to_ascii_lowercase().replace('-', "_");
        match low.as_str() {
            "white" => Some(Color::White),
            "orange" => Some(Color::Orange),
            "magenta" => Some(Color::Magenta),
            "light_blue" | "lightblue" => Some(Color::LightBlue),
            "yellow" => Some(Color::Yellow),
            "lime" => Some(Color::Lime),
            "pink" => Some(Color::Pink),
            "gray" | "grey" => Some(Color::Gray),
            "light_gray" | "lightgray" | "light_grey" | "lightgrey" | "silver" => {
                Some(Color::LightGray)
            }
            "cyan" => Some(Color::Cyan),
            "purple" => Some(Color::Purple),
            "blue" => Some(Color::Blue),
            "brown" => Some(Color::Brown),
            "green" => Some(Color::Green),
            "red" => Some(Color::Red),
            "black" => Some(Color::Black),
            _ => None,
        }
    }

    /// Extract a frequency color from a vanilla dye or wool item id (e.g. `minecraft:red_dye`).
    pub fn from_item_id(item_id: &str) -> Option<Color> {
        let path = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
        let color_part = path
            .strip_suffix("_dye")
            .or_else(|| path.strip_suffix("_wool"))?;
        Color::parse(color_part)
    }

    /// Next color in the cycle (for dye-less rotation/helpers).
    pub fn next(self) -> Color {
        Color::from_index((self.index() + 1) & 0x0f)
    }
}

/// Three-color EnderStorage frequency with optional private owner lock.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Frequency {
    pub left: Color,
    pub middle: Color,
    pub right: Color,
    pub owner: Option<String>,
}

impl Default for Frequency {
    fn default() -> Self {
        Self {
            left: Color::White,
            middle: Color::White,
            right: Color::White,
            owner: None,
        }
    }
}

impl Frequency {
    /// Create a public frequency from three dye colors.
    pub fn public(left: Color, middle: Color, right: Color) -> Self {
        Self {
            left,
            middle,
            right,
            owner: None,
        }
    }

    /// Create a private frequency owned by `owner`.
    pub fn private(left: Color, middle: Color, right: Color, owner: impl Into<String>) -> Self {
        Self {
            left,
            middle,
            right,
            owner: Some(owner.into()),
        }
    }

    /// Compact color triplet string (e.g. `"red:green:blue"`).
    pub fn colors_string(&self) -> String {
        format!("{}:{}:{}", self.left.name(), self.middle.name(), self.right.name())
    }

    /// Unique channel storage key distinguishing public vs private owner frequencies.
    pub fn storage_key(&self) -> String {
        match &self.owner {
            Some(owner) if !owner.is_empty() => {
                format!("private:{}:{}", owner, self.colors_string())
            }
            _ => self.colors_string(),
        }
    }

    /// Whether this frequency is locked to a private owner.
    pub fn is_locked(&self) -> bool {
        self.owner.as_ref().is_some_and(|o| !o.is_empty())
    }

    /// Human-readable display label (e.g. `"White/Orange/Blue"` or `"White/Orange/Blue [locked]"`).
    pub fn display(&self) -> String {
        if self.is_locked() {
            format!(
                "{}/{}/{} [private]",
                self.left.name(),
                self.middle.name(),
                self.right.name()
            )
        } else {
            format!(
                "{}/{}/{}",
                self.left.name(),
                self.middle.name(),
                self.right.name()
            )
        }
    }

    /// Parse a frequency string such as `"red:green:blue"`, `"red/green/blue"`, or `"red-green-blue"`.
    /// Optional trailing `@owner` sets a private owner.
    pub fn parse(spec: &str) -> Option<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (colors_part, owner) = match trimmed.split_once('@') {
            Some((c, o)) if !o.trim().is_empty() => (c, Some(o.trim().to_owned())),
            Some((c, _)) => (c, None),
            None => (trimmed, None),
        };
        let parts: Vec<&str> = colors_part
            .split(|ch: char| ch == ':' || ch == '/' || ch == '-' || ch == ',')
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() != 3 {
            return None;
        }
        let left = Color::parse(parts[0])?;
        let middle = Color::parse(parts[1])?;
        let right = Color::parse(parts[2])?;
        Some(Self {
            left,
            middle,
            right,
            owner,
        })
    }

    /// Return a copy with slot `0` (left), `1` (middle), or `2` (right) updated.
    pub fn with_slot(&self, slot: usize, color: Color) -> Self {
        let mut next = self.clone();
        match slot % 3 {
            0 => next.left = color,
            1 => next.middle = color,
            _ => next.right = color,
        }
        next
    }

    /// Numeric index for public frequencies (`0..4096`).
    pub fn public_index(&self) -> usize {
        (self.left.index() as usize) * 256
            + (self.middle.index() as usize) * 16
            + (self.right.index() as usize)
    }

    /// Whether `actor` is allowed to modify or toggle the lock on this frequency.
    pub fn can_access(&self, actor: Option<&str>) -> bool {
        match &self.owner {
            None => true,
            Some(owner) if owner.is_empty() => true,
            Some(owner) => actor == Some(owner.as_str()),
        }
    }
}

/// Exact valve/pressure state shared by `TileEnderBattery` and `TileEnderFlask`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressureState {
    /// Whether redstone signal inverts the dial output state.
    pub invert_redstone: bool,
    /// Current mode: `false` = Input (receive only), `true` = Output (extract & auto-eject).
    pub a_pressure: bool,
    /// Previous tick's mode (used to detect sync changes).
    pub b_pressure: bool,
    /// Client dial angle interpolation value (degrees: `+90` Input, `-90` Output).
    pub a_rotate: f64,
    /// Previous client dial angle (degrees).
    pub b_rotate: f64,
}

impl Default for PressureState {
    fn default() -> Self {
        Self {
            invert_redstone: false,
            a_pressure: false,
            b_pressure: false,
            a_rotate: 90.0,
            b_rotate: 90.0,
        }
    }
}

impl PressureState {
    /// Create a `PressureState` initialized with the matching dial angle.
    pub fn new(output_mode: bool, invert_redstone: bool) -> Self {
        let angle = if output_mode { -90.0 } else { 90.0 };
        Self {
            invert_redstone,
            a_pressure: output_mode,
            b_pressure: output_mode,
            a_rotate: angle,
            b_rotate: angle,
        }
    }

    /// Human-readable mode name matching upstream action-bar messages.
    pub fn mode_name(&self) -> &'static str {
        if self.a_pressure { "Output" } else { "Input" }
    }

    /// Whether external blocks can insert energy/chemical in this mode.
    pub fn can_receive(&self) -> bool {
        !self.a_pressure
    }

    /// Whether external blocks can extract energy/chemical in this mode.
    pub fn can_extract(&self) -> bool {
        self.a_pressure
    }

    /// Toggle valve mode on dial click (flips BOTH `a_pressure` and `invert_redstone`).
    pub fn toggle(&mut self) -> &'static str {
        self.a_pressure = !self.a_pressure;
        self.invert_redstone = !self.invert_redstone;
        self.mode_name()
    }

    /// Server tick redstone update (matches upstream `PressureState.update(false)`).
    /// Returns `true` when `a_pressure` changed and an update packet should be sent.
    pub fn update_server(&mut self, has_neighbor_signal: bool) -> bool {
        self.b_pressure = self.a_pressure;
        if has_neighbor_signal {
            self.a_pressure = !self.invert_redstone;
        }
        self.a_pressure != self.b_pressure
    }

    /// Target dial rotation angle in degrees (`-90.0` Output, `90.0` Input).
    pub fn approach_rotate(&self) -> f64 {
        if self.a_pressure { -90.0 } else { 90.0 }
    }

    /// Client tick dial interpolation (matches `MathHelper.approachExp(a, target, 0.5, 20.0)`).
    pub fn update_client(&mut self) {
        self.b_rotate = self.a_rotate;
        let target = self.approach_rotate();
        let diff = target - self.a_rotate;
        if diff.abs() <= 0.001 {
            self.a_rotate = target;
        } else {
            let mut step = diff * 0.5;
            if step.abs() > 20.0 {
                step = step.signum() * 20.0;
            }
            self.a_rotate += step;
        }
    }
}

/// Exact upstream action-bar message when toggling an Ender Battery.
pub fn battery_mode_message(mode: &str) -> String {
    format!("Ender Battery set to: {mode}")
}

/// Exact upstream action-bar message when toggling an Ender Flask.
pub fn flask_mode_message(mode: &str) -> String {
    format!("Ender Flask set to: {mode}")
}

/// Compute initial block rotation `0..=3` from player yaw (`TileEnderBattery.onPlaced`).
pub fn rotation_from_yaw(y_rot: f32) -> i32 {
    ((f64::from(y_rot) * 4.0 / 360.0) + 2.5).floor() as i32 & 3
}

/// Advance block rotation by 90 degrees (`(rotation + 1) % 4`).
pub fn next_rotation(rotation: i32) -> i32 {
    rotation.rem_euclid(4).wrapping_add(1) & 3
}

/// Exact upstream comparator analog signal (`0..=15`) for both Battery and Flask.
///
/// Formula: `(stored * 14 / capacity) + (stored > 0 ? 1 : 0)`.
pub fn comparator_output(stored: u64, capacity: u64) -> i32 {
    if capacity == 0 || stored == 0 {
        return 0;
    }
    let clamped = stored.min(capacity);
    let signal = (clamped.saturating_mul(14) / capacity) + 1;
    signal.min(15) as i32
}

/// Should a periodic sync packet be sent on this game tick?
pub fn should_sync_tick(game_time: u64) -> bool {
    game_time % SYNC_INTERVAL_TICKS == 0
}

/// Choose which frequency dye slot (`0`, `1`, or `2`) was clicked based on hit fraction
/// across the top face and the block's rotation.
pub fn frequency_slot_from_hit(local_x: f64, local_z: f64, rotation: i32) -> usize {
    let u = match rotation & 3 {
        0 => local_x,
        1 => local_z,
        2 => 1.0 - local_x,
        _ => 1.0 - local_z,
    };
    if u < 1.0 / 3.0 {
        0
    } else if u < 2.0 / 3.0 {
        1
    } else {
        2
    }
}

/// Shared FE/RF energy buffer backing a frequency channel (`EnderEnergyStorage`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnderEnergyBuffer {
    energy: u32,
}

impl EnderEnergyBuffer {
    /// Construct a buffer holding `energy` (clamped to `ENDER_BATTERY_CAPACITY`).
    pub fn with_energy(energy: u32) -> Self {
        Self {
            energy: energy.min(ENDER_BATTERY_CAPACITY),
        }
    }

    /// Current stored energy.
    pub fn stored(&self) -> u32 {
        self.energy
    }

    /// Maximum capacity (`100_000` FE).
    pub fn capacity(&self) -> u32 {
        ENDER_BATTERY_CAPACITY
    }

    /// Force-set stored energy (clamped to capacity).
    pub fn set(&mut self, amount: u32) {
        self.energy = amount.min(ENDER_BATTERY_CAPACITY);
    }

    /// Empty stored energy.
    pub fn clear(&mut self) {
        self.energy = 0;
    }

    /// Receive up to `max_receive` FE; returns amount accepted.
    pub fn receive(&mut self, max_receive: u32, simulate: bool) -> u32 {
        let room = ENDER_BATTERY_CAPACITY.saturating_sub(self.energy);
        let accepted = room.min(max_receive);
        if !simulate && accepted > 0 {
            self.energy += accepted;
        }
        accepted
    }

    /// Extract up to `max_extract` FE; returns amount extracted.
    pub fn extract(&mut self, max_extract: u32, simulate: bool) -> u32 {
        let extracted = self.energy.min(max_extract);
        if !simulate && extracted > 0 {
            self.energy -= extracted;
        }
        extracted
    }

    /// Comparator signal `0..=15` for this buffer.
    pub fn comparator(&self) -> i32 {
        comparator_output(u64::from(self.energy), u64::from(ENDER_BATTERY_CAPACITY))
    }
}

/// Chemical stack stored inside an `EnderChemicalBuffer`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChemicalStack {
    pub id: String,
    pub amount: u64,
}

/// Shared chemical tank backing a frequency channel (`EnderChemicalStorage`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnderChemicalBuffer {
    contents: Option<ChemicalStack>,
}

impl EnderChemicalBuffer {
    /// Current chemical stack (if non-empty).
    pub fn contents(&self) -> Option<&ChemicalStack> {
        self.contents.as_ref().filter(|s| s.amount > 0)
    }

    /// Current stored chemical id (if non-empty).
    pub fn chemical_id(&self) -> Option<&str> {
        self.contents().map(|s| s.id.as_str())
    }

    /// Current stored amount in mB.
    pub fn stored(&self) -> u64 {
        self.contents().map_or(0, |s| s.amount)
    }

    /// Maximum capacity (`64_000` mB).
    pub fn capacity(&self) -> u64 {
        ENDER_FLASK_CAPACITY
    }

    /// Force-set stored chemical (clamped to capacity; `amount == 0` clears).
    pub fn set(&mut self, id: impl Into<String>, amount: u64) {
        let id = id.into();
        let clamped = amount.min(ENDER_FLASK_CAPACITY);
        if clamped == 0 || id.is_empty() {
            self.contents = None;
        } else {
            self.contents = Some(ChemicalStack {
                id,
                amount: clamped,
            });
        }
    }

    /// Empty stored chemical.
    pub fn clear(&mut self) {
        self.contents = None;
    }

    /// Insert up to `amount` mB of `id`; returns amount accepted.
    /// Rejects mixing different chemical ids when non-empty.
    pub fn insert(&mut self, id: &str, amount: u64, simulate: bool) -> u64 {
        if id.is_empty() || amount == 0 {
            return 0;
        }
        let current = match &self.contents {
            Some(stack) if stack.amount > 0 && stack.id != id => return 0,
            Some(stack) => stack.amount,
            None => 0,
        };
        let accepted = ENDER_FLASK_CAPACITY.saturating_sub(current).min(amount);
        if !simulate && accepted > 0 {
            self.contents = Some(ChemicalStack {
                id: id.to_owned(),
                amount: current + accepted,
            });
        }
        accepted
    }

    /// Extract up to `amount` mB; returns the extracted stack (if any).
    pub fn extract(&mut self, amount: u64, simulate: bool) -> Option<ChemicalStack> {
        let stack = self.contents.as_ref()?;
        if stack.amount == 0 || amount == 0 {
            return None;
        }
        let extracted = stack.amount.min(amount);
        let id = stack.id.clone();
        if !simulate {
            let remaining = stack.amount - extracted;
            if remaining == 0 {
                self.contents = None;
            } else {
                self.contents = Some(ChemicalStack {
                    id: id.clone(),
                    amount: remaining,
                });
            }
        }
        Some(ChemicalStack {
            id,
            amount: extracted,
        })
    }

    /// Comparator signal `0..=15` for this buffer.
    pub fn comparator(&self) -> i32 {
        comparator_output(self.stored(), ENDER_FLASK_CAPACITY)
    }
}

/// Which block entity kind a tile state belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Battery,
    Flask,
}

impl DeviceKind {
    /// Block/item identifier.
    pub fn id(self) -> &'static str {
        match self {
            DeviceKind::Battery => ENDER_BATTERY_ID,
            DeviceKind::Flask => ENDER_FLASK_ID,
        }
    }

    /// Format the exact upstream mode-change action-bar message.
    pub fn mode_message(self, mode: &str) -> String {
        match self {
            DeviceKind::Battery => battery_mode_message(mode),
            DeviceKind::Flask => flask_mode_message(mode),
        }
    }
}

/// Per-block runtime state shared by Ender Battery and Ender Flask block entities.
#[derive(Clone, Debug, PartialEq)]
pub struct TileState {
    pub frequency: Frequency,
    pub rotation: i32,
    pub pressure: PressureState,
}

impl Default for TileState {
    fn default() -> Self {
        Self {
            frequency: Frequency::default(),
            rotation: 0,
            pressure: PressureState::default(),
        }
    }
}

impl TileState {
    /// Create a freshly placed tile state facing away from the player's yaw.
    pub fn placed(y_rot: f32) -> Self {
        Self {
            frequency: Frequency::default(),
            rotation: rotation_from_yaw(y_rot),
            pressure: PressureState::default(),
        }
    }

    /// Rotate by 90 degrees (`(rotation + 1) % 4`).
    pub fn rotate(&mut self) -> i32 {
        self.rotation = next_rotation(self.rotation);
        self.rotation
    }

    /// Serialize compactly for block-entity persistence/logging.
    pub fn summary(&self, kind: DeviceKind, stored: u64, capacity: u64) -> String {
        let unit = match kind {
            DeviceKind::Battery => "FE",
            DeviceKind::Flask => "mB",
        };
        let label = match kind {
            DeviceKind::Battery => "Ender Battery",
            DeviceKind::Flask => "Ender Flask",
        };
        format!(
            "{label} [{}] mode={} rot={} {stored}/{capacity} {unit} (cmp={})",
            self.frequency.display(),
            self.pressure.mode_name(),
            self.rotation,
            comparator_output(stored, capacity)
        )
    }
}

/// Deterministic, world-scoped shared Ender network storing all energy & chemical frequencies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnderNetwork {
    energy: BTreeMap<String, EnderEnergyBuffer>,
    chemicals: BTreeMap<String, EnderChemicalBuffer>,
}

impl EnderNetwork {
    /// Create an empty network.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read stored FE on a frequency.
    pub fn energy_stored(&self, freq: &Frequency) -> u32 {
        self.energy
            .get(&freq.storage_key())
            .map_or(0, EnderEnergyBuffer::stored)
    }

    /// Receive energy into a frequency (creates channel if non-zero).
    pub fn receive_energy(&mut self, freq: &Frequency, amount: u32, simulate: bool) -> u32 {
        let key = freq.storage_key();
        if simulate {
            let mut copy = self.energy.get(&key).cloned().unwrap_or_default();
            return copy.receive(amount, true);
        }
        if amount == 0 {
            return 0;
        }
        let buf = self.energy.entry(key.clone()).or_default();
        let accepted = buf.receive(amount, false);
        if buf.stored() == 0 {
            self.energy.remove(&key);
        }
        accepted
    }

    /// Extract energy from a frequency (prunes empty channel).
    pub fn extract_energy(&mut self, freq: &Frequency, amount: u32, simulate: bool) -> u32 {
        let key = freq.storage_key();
        let Some(buf) = self.energy.get_mut(&key) else {
            return 0;
        };
        let extracted = buf.extract(amount, simulate);
        if !simulate && buf.stored() == 0 {
            self.energy.remove(&key);
        }
        extracted
    }

    /// Set exact energy stored on a frequency (prunes if zero).
    pub fn set_energy(&mut self, freq: &Frequency, amount: u32) {
        let key = freq.storage_key();
        let clamped = amount.min(ENDER_BATTERY_CAPACITY);
        if clamped == 0 {
            self.energy.remove(&key);
        } else {
            self.energy.insert(key, EnderEnergyBuffer::with_energy(clamped));
        }
    }

    /// Clear energy stored on a frequency.
    pub fn clear_energy(&mut self, freq: &Frequency) -> bool {
        self.energy.remove(&freq.storage_key()).is_some()
    }

    /// Read stored chemical stack on a frequency.
    pub fn chemical_stored(&self, freq: &Frequency) -> Option<&ChemicalStack> {
        self.chemicals
            .get(&freq.storage_key())
            .and_then(EnderChemicalBuffer::contents)
    }

    /// Insert chemical into a frequency.
    pub fn insert_chemical(
        &mut self,
        freq: &Frequency,
        id: &str,
        amount: u64,
        simulate: bool,
    ) -> u64 {
        let key = freq.storage_key();
        if simulate {
            let mut copy = self.chemicals.get(&key).cloned().unwrap_or_default();
            return copy.insert(id, amount, true);
        }
        if id.is_empty() || amount == 0 {
            return 0;
        }
        let buf = self.chemicals.entry(key.clone()).or_default();
        let accepted = buf.insert(id, amount, false);
        if buf.stored() == 0 {
            self.chemicals.remove(&key);
        }
        accepted
    }

    /// Extract chemical from a frequency (prunes empty channel).
    pub fn extract_chemical(
        &mut self,
        freq: &Frequency,
        amount: u64,
        simulate: bool,
    ) -> Option<ChemicalStack> {
        let key = freq.storage_key();
        let buf = self.chemicals.get_mut(&key)?;
        let out = buf.extract(amount, simulate);
        if !simulate && buf.stored() == 0 {
            self.chemicals.remove(&key);
        }
        out
    }

    /// Set exact chemical stored on a frequency (prunes if zero).
    pub fn set_chemical(&mut self, freq: &Frequency, id: &str, amount: u64) {
        let key = freq.storage_key();
        let clamped = amount.min(ENDER_FLASK_CAPACITY);
        if clamped == 0 || id.is_empty() {
            self.chemicals.remove(&key);
        } else {
            let mut buf = EnderChemicalBuffer::default();
            buf.set(id, clamped);
            self.chemicals.insert(key, buf);
        }
    }

    /// Clear chemical stored on a frequency.
    pub fn clear_chemical(&mut self, freq: &Frequency) -> bool {
        self.chemicals.remove(&freq.storage_key()).is_some()
    }

    /// Active non-empty energy channel count.
    pub fn energy_channel_count(&self) -> usize {
        self.energy.len()
    }

    /// Active non-empty chemical channel count.
    pub fn chemical_channel_count(&self) -> usize {
        self.chemicals.len()
    }

    /// Total energy stored across all frequencies.
    pub fn total_energy(&self) -> u64 {
        self.energy.values().map(|b| u64::from(b.stored())).sum()
    }

    /// Total chemical mB stored across all frequencies.
    pub fn total_chemical(&self) -> u64 {
        self.chemicals.values().map(EnderChemicalBuffer::stored).sum()
    }

    /// Deterministic snapshot of all energy channels (`(key, amount)`).
    pub fn energy_entries(&self) -> Vec<(String, u32)> {
        self.energy
            .iter()
            .map(|(k, v)| (k.clone(), v.stored()))
            .collect()
    }

    /// Deterministic snapshot of all chemical channels (`(key, id, amount)`).
    pub fn chemical_entries(&self) -> Vec<(String, String, u64)> {
        self.chemicals
            .iter()
            .filter_map(|(k, v)| v.contents().map(|c| (k.clone(), c.id.clone(), c.amount)))
            .collect()
    }

    /// Serialize the entire network deterministically to a simple line-based format
    /// (zero external serde dependency).
    pub fn encode_text(&self) -> String {
        let mut lines = Vec::new();
        for (k, v) in &self.energy {
            lines.push(format!("E\t{k}\t{}", v.stored()));
        }
        for (k, v) in &self.chemicals {
            if let Some(c) = v.contents() {
                lines.push(format!("C\t{k}\t{}\t{}", c.id, c.amount));
            }
        }
        lines.join("\n")
    }

    /// Restore a network from `encode_text` output, ignoring malformed lines.
    pub fn decode_text(input: &str) -> Self {
        let mut net = Self::new();
        for line in input.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["E", key, amount_s] if !key.is_empty() => {
                    if let Ok(amount) = amount_s.parse::<u32>() {
                        let clamped = amount.min(ENDER_BATTERY_CAPACITY);
                        if clamped > 0 {
                            net.energy
                                .insert((*key).to_owned(), EnderEnergyBuffer::with_energy(clamped));
                        }
                    }
                }
                ["C", key, id, amount_s] if !key.is_empty() && !id.is_empty() => {
                    if let Ok(amount) = amount_s.parse::<u64>() {
                        let clamped = amount.min(ENDER_FLASK_CAPACITY);
                        if clamped > 0 {
                            let mut buf = EnderChemicalBuffer::default();
                            buf.set(*id, clamped);
                            net.chemicals.insert((*key).to_owned(), buf);
                        }
                    }
                }
                _ => {}
            }
        }
        net
    }

    /// Formatted status summary for `/enderrf status`.
    pub fn status_summary(&self) -> String {
        format!(
            "enderrf: {} energy ch ({} FE), {} chemical ch ({} mB)",
            self.energy_channel_count(),
            self.total_energy(),
            self.chemical_channel_count(),
            self.total_chemical()
        )
    }
}

/// Parsed `/enderrf ...` command variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnderRfCmd {
    Status,
    BatteryGet {
        freq: Frequency,
    },
    BatterySet {
        freq: Frequency,
        amount: u32,
    },
    BatteryAdd {
        freq: Frequency,
        amount: u32,
    },
    BatteryClear {
        freq: Frequency,
    },
    FlaskGet {
        freq: Frequency,
    },
    FlaskSet {
        freq: Frequency,
        chemical: String,
        amount: u64,
    },
    FlaskClear {
        freq: Frequency,
    },
    AtInfo {
        pos: [i32; 3],
    },
    AtFreq {
        pos: [i32; 3],
        freq: Frequency,
    },
    AtMode {
        pos: [i32; 3],
    },
    AtRotate {
        pos: [i32; 3],
    },
    AtLock {
        pos: [i32; 3],
    },
    AtUnlock {
        pos: [i32; 3],
    },
}

/// Parse a raw `/enderrf ...` (or `enderrf ...`) command line into a structured command.
pub fn parse_command(raw: &str) -> Option<EnderRfCmd> {
    let trimmed = raw.trim().strip_prefix('/').unwrap_or(raw.trim());
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.first().copied() != Some("enderrf") {
        return None;
    }
    match tokens.as_slice() {
        ["enderrf"] | ["enderrf", "status"] => Some(EnderRfCmd::Status),
        ["enderrf", "battery", "get", freq_s] => Some(EnderRfCmd::BatteryGet {
            freq: Frequency::parse(freq_s)?,
        }),
        ["enderrf", "battery", "set", freq_s, amt_s] => Some(EnderRfCmd::BatterySet {
            freq: Frequency::parse(freq_s)?,
            amount: amt_s.parse().ok()?,
        }),
        ["enderrf", "battery", "add", freq_s, amt_s] => Some(EnderRfCmd::BatteryAdd {
            freq: Frequency::parse(freq_s)?,
            amount: amt_s.parse().ok()?,
        }),
        ["enderrf", "battery", "clear", freq_s] => Some(EnderRfCmd::BatteryClear {
            freq: Frequency::parse(freq_s)?,
        }),
        ["enderrf", "flask", "get", freq_s] => Some(EnderRfCmd::FlaskGet {
            freq: Frequency::parse(freq_s)?,
        }),
        ["enderrf", "flask", "set", freq_s, chem, amt_s] => Some(EnderRfCmd::FlaskSet {
            freq: Frequency::parse(freq_s)?,
            chemical: (*chem).to_owned(),
            amount: amt_s.parse().ok()?,
        }),
        ["enderrf", "flask", "clear", freq_s] => Some(EnderRfCmd::FlaskClear {
            freq: Frequency::parse(freq_s)?,
        }),
        ["enderrf", "at", x, y, z, "info"] => Some(EnderRfCmd::AtInfo {
            pos: parse_pos(x, y, z)?,
        }),
        ["enderrf", "at", x, y, z, "freq", left, middle, right] => Some(EnderRfCmd::AtFreq {
            pos: parse_pos(x, y, z)?,
            freq: Frequency::public(
                Color::parse(left)?,
                Color::parse(middle)?,
                Color::parse(right)?,
            ),
        }),
        ["enderrf", "at", x, y, z, "freq", spec] => Some(EnderRfCmd::AtFreq {
            pos: parse_pos(x, y, z)?,
            freq: Frequency::parse(spec)?,
        }),
        ["enderrf", "at", x, y, z, "mode"] => Some(EnderRfCmd::AtMode {
            pos: parse_pos(x, y, z)?,
        }),
        ["enderrf", "at", x, y, z, "rotate"] => Some(EnderRfCmd::AtRotate {
            pos: parse_pos(x, y, z)?,
        }),
        ["enderrf", "at", x, y, z, "lock"] => Some(EnderRfCmd::AtLock {
            pos: parse_pos(x, y, z)?,
        }),
        ["enderrf", "at", x, y, z, "unlock"] => Some(EnderRfCmd::AtUnlock {
            pos: parse_pos(x, y, z)?,
        }),
        _ => None,
    }
}

fn parse_pos(x: &str, y: &str, z: &str) -> Option<[i32; 3]> {
    Some([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?])
}
