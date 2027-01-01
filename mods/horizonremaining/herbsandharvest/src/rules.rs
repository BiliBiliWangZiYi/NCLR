//! Pure domain rules for Mama's Herbs and Harvest (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Faithful clean-room Rust port of every core mechanic inspected from `herbsandharvest-1.21.1-24.jar`:
//! - Cheese Cauldron (`MilkType`, `CheeseStage`, `CheeseRecipeType`, heating thresholds 200 / 400 ticks,
//!   milk combining table, rennet / lemon / cow-milk shortcuts, cream skimming, salt finishing)
//! - Butter Churn (cream -> butter in 200 ticks, `0.005` progress/tick, `0.05` anim phase/tick)
//! - Salt Basin (shovel sand -> dry basin stage 3, water/rain/drip fill -> drying stage 0,
//!   evaporate 0 -> 1 -> 2 -> 3 + salt drop)
//! - Cheese Shelf (2 input + 2 output slots, `MAX_ITEMS = 4`, `TICKS_TO_AGE = 200`,
//!   raw_cheddar/swiss/parmesan/gouda -> aged_*)
//! - Cheese Wheel (8 cheese varieties, soft vs aged, 4 wedges slicing)
//! - Crops, double-tall crops, grape vines, animal milking, pantry storage (crop basket, jar, spice jar)
//! - Command parsing & concise guide/recipe lookups.

pub const MOD_ID: &str = "herbsandharvest";

/// Cheese cauldron cooking threshold: heated milk -> cream (ticks).
pub const MILK_COOK_THRESHOLD: i32 = 200;
/// Cheese cauldron curdling threshold: heated curdling -> curds (ticks).
pub const CURDLING_COOK_THRESHOLD: i32 = 400;
/// Cheese shelf aging threshold: raw cheese -> aged cheese (ticks).
pub const CHEESE_AGE_TICKS: i32 = 200;
/// Cheese shelf container size (2 input + 2 output slots).
pub const CHEESE_SHELF_SLOTS: usize = 4;
/// Crop basket container size.
pub const CROP_BASKET_SLOTS: usize = 8;
/// Butter churn progress gained per server tick (1.0 / 200 ticks = 10 seconds).
pub const CHURN_PROGRESS_STEP: f32 = 0.005;
/// Butter churn animation phase step per tick.
pub const CHURN_ANIM_STEP: f32 = 0.05;
/// Maximum crop growth age (matching `minecraft:wheat`).
pub const MAX_CROP_AGE: u8 = 7;
/// Maximum stack size inside a single-slot jar or spice jar.
pub const JAR_MAX_COUNT: u32 = 64;

/// Validate a Horizon identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

// ---------------------------------------------------------------------------
// Cheese Cauldron
// ---------------------------------------------------------------------------

/// Milk varieties held by a Cheese Cauldron (matching `CheeseCauldronBlock$MilkType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MilkType {
    None,
    Cow,
    Goat,
    Sheep,
    Camel,
    MixCowGoat,
    MixSheepGoat,
    MixCamelGoat,
    MixCamelSheep,
}

impl MilkType {
    pub const ALL: &'static [Self] = &[
        Self::None,
        Self::Cow,
        Self::Goat,
        Self::Sheep,
        Self::Camel,
        Self::MixCowGoat,
        Self::MixSheepGoat,
        Self::MixCamelGoat,
        Self::MixCamelSheep,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Cow => "cow",
            Self::Goat => "goat",
            Self::Sheep => "sheep",
            Self::Camel => "camel",
            Self::MixCowGoat => "mix_cow_goat",
            Self::MixSheepGoat => "mix_sheep_goat",
            Self::MixCamelGoat => "mix_camel_goat",
            Self::MixCamelSheep => "mix_camel_sheep",
        }
    }

    pub fn from_name(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "cow" => Self::Cow,
            "goat" => Self::Goat,
            "sheep" => Self::Sheep,
            "camel" => Self::Camel,
            "mix_cow_goat" => Self::MixCowGoat,
            "mix_sheep_goat" => Self::MixSheepGoat,
            "mix_camel_goat" => Self::MixCamelGoat,
            "mix_camel_sheep" => Self::MixCamelSheep,
            _ => Self::None,
        }
    }

    /// Map a bucket item id to its `MilkType`.
    pub fn from_bucket_item(item_id: &str) -> Option<Self> {
        match item_id {
            "minecraft:milk_bucket" => Some(Self::Cow),
            "herbsandharvest:goat_milk_bucket" => Some(Self::Goat),
            "herbsandharvest:sheep_milk_bucket" => Some(Self::Sheep),
            "herbsandharvest:camel_milk_bucket" => Some(Self::Camel),
            _ => None,
        }
    }

    /// Combine two milk types (exact mirror of `MilkUtils.combine`).
    pub fn combine(self, other: Self) -> Self {
        if self == Self::None {
            return other;
        }
        if self == other {
            return self;
        }
        match (self, other) {
            (Self::Cow, Self::Goat) | (Self::Goat, Self::Cow) => Self::MixCowGoat,
            (Self::Goat, Self::Sheep) | (Self::Sheep, Self::Goat) => Self::MixSheepGoat,
            (Self::Goat, Self::Camel) | (Self::Camel, Self::Goat) => Self::MixCamelGoat,
            (Self::Sheep, Self::Camel) | (Self::Camel, Self::Sheep) => Self::MixCamelSheep,
            _ => self,
        }
    }

    /// Default cheese recipe produced from this milk type (exact mirror of `MilkUtils.getRecipe`).
    pub fn recipe(self) -> CheeseRecipeType {
        match self {
            Self::None => CheeseRecipeType::None,
            Self::Cow => CheeseRecipeType::Cheddar,
            Self::Goat => CheeseRecipeType::Chevre,
            Self::Sheep => CheeseRecipeType::Gouda,
            Self::Camel => CheeseRecipeType::Caravane,
            Self::MixCowGoat => CheeseRecipeType::Parmesan,
            Self::MixSheepGoat => CheeseRecipeType::Swiss,
            Self::MixCamelGoat => CheeseRecipeType::Feta,
            Self::MixCamelSheep => CheeseRecipeType::Ricotta,
        }
    }
}

/// Stages of cheesemaking inside a Cheese Cauldron (`CheeseCauldronBlock$CheeseStage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheeseStage {
    Empty,
    Milk,
    Cream,
    Curdling,
    Curds,
}

impl CheeseStage {
    pub const ALL: &'static [Self] = &[Self::Empty, Self::Milk, Self::Cream, Self::Curdling, Self::Curds];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Milk => "milk",
            Self::Cream => "cream",
            Self::Curdling => "curdling",
            Self::Curds => "curds",
        }
    }

    pub fn from_name(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "milk" => Self::Milk,
            "cream" => Self::Cream,
            "curdling" => Self::Curdling,
            "curds" => Self::Curds,
            _ => Self::Empty,
        }
    }
}

/// Cheese recipe types (`CheeseCauldronBlock$CheeseRecipeType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheeseRecipeType {
    None,
    Cheddar,
    Parmesan,
    Swiss,
    Gouda,
    Chevre,
    Caravane,
    Feta,
    Ricotta,
}

impl CheeseRecipeType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Cheddar => "cheddar",
            Self::Parmesan => "parmesan",
            Self::Swiss => "swiss",
            Self::Gouda => "gouda",
            Self::Chevre => "chevre",
            Self::Caravane => "caravane",
            Self::Feta => "feta",
            Self::Ricotta => "ricotta",
        }
    }

    pub fn from_name(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "cheddar" => Self::Cheddar,
            "parmesan" => Self::Parmesan,
            "swiss" => Self::Swiss,
            "gouda" => Self::Gouda,
            "chevre" => Self::Chevre,
            "caravane" => Self::Caravane,
            "feta" => Self::Feta,
            "ricotta" => Self::Ricotta,
            _ => Self::None,
        }
    }

    /// Output item produced when salting `CURDS` (exact mirror of `MilkUtils.getCheeseWheel`).
    pub fn output_wheel_item(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Cheddar => Some("herbsandharvest:raw_cheddar"),
            Self::Parmesan => Some("herbsandharvest:raw_parmesan"),
            Self::Swiss => Some("herbsandharvest:raw_swiss"),
            Self::Gouda => Some("herbsandharvest:raw_gouda"),
            Self::Chevre => Some("herbsandharvest:chevre"),
            Self::Feta => Some("herbsandharvest:feta"),
            Self::Caravane => Some("herbsandharvest:caravane"),
            Self::Ricotta => Some("herbsandharvest:ricotta"),
        }
    }
}

/// Outcome of one server tick on a Cheese Cauldron.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauldronTickOutcome {
    Unchanged,
    Changed,
    /// `EMPTY` cauldron reverts to vanilla `minecraft:cauldron`.
    RevertToVanilla,
}

/// Pure state of a Cheese Cauldron block entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CauldronState {
    pub milk: MilkType,
    pub stage: CheeseStage,
    pub recipe: CheeseRecipeType,
    pub heated: bool,
    pub has_rennet: bool,
    pub cook_time: i32,
}

impl Default for CauldronState {
    fn default() -> Self {
        Self {
            milk: MilkType::None,
            stage: CheeseStage::Empty,
            recipe: CheeseRecipeType::None,
            heated: false,
            has_rennet: false,
            cook_time: 0,
        }
    }
}

impl CauldronState {
    /// Start a new cauldron from a milk bucket poured into a vanilla cauldron.
    pub fn with_milk(milk: MilkType, heated: bool) -> Self {
        Self {
            milk,
            stage: CheeseStage::Milk,
            recipe: milk.recipe(),
            heated,
            has_rennet: false,
            cook_time: 0,
        }
    }

    /// Pour a milk bucket into this cauldron. Returns `true` if accepted.
    pub fn add_milk(&mut self, incoming: MilkType) -> bool {
        if incoming == MilkType::None {
            return false;
        }
        if self.stage == CheeseStage::Empty {
            *self = Self::with_milk(incoming, self.heated);
            return true;
        }
        if self.stage != CheeseStage::Milk {
            return false;
        }
        let combined = self.milk.combine(incoming);
        if combined == self.milk && self.milk != MilkType::None {
            return false;
        }
        self.milk = combined;
        self.recipe = combined.recipe();
        self.cook_time = 0;
        true
    }

    /// Apply rennet to `MILK` stage to start curdling.
    pub fn apply_rennet(&mut self) -> bool {
        if self.stage != CheeseStage::Milk || self.has_rennet {
            return false;
        }
        self.has_rennet = true;
        self.stage = CheeseStage::Curdling;
        self.recipe = self.milk.recipe();
        self.cook_time = 0;
        true
    }

    /// Apply lemon shortcut: `MIX_CAMEL_SHEEP` at `MILK` stage -> `CURDLING` (`RICOTTA`).
    pub fn apply_lemon(&mut self) -> bool {
        if self.stage != CheeseStage::Milk || self.milk != MilkType::MixCamelSheep {
            return false;
        }
        self.stage = CheeseStage::Curdling;
        self.recipe = CheeseRecipeType::Ricotta;
        self.cook_time = 0;
        true
    }

    /// Skim cream from `CREAM` stage with an empty bucket, resetting cauldron to empty.
    pub fn skim_cream(&mut self) -> Option<&'static str> {
        if self.stage != CheeseStage::Cream {
            return None;
        }
        *self = Self { heated: self.heated, ..Self::default() };
        Some("herbsandharvest:cream_bucket")
    }

    /// Apply salt to `CURDS` stage, returning the cheese wheel item and resetting cauldron.
    pub fn apply_salt(&mut self) -> Option<&'static str> {
        if self.stage != CheeseStage::Curds {
            return None;
        }
        let wheel = self.recipe.output_wheel_item()?;
        *self = Self { heated: self.heated, ..Self::default() };
        Some(wheel)
    }

    /// Run one server tick. Matches `CheeseCauldronBlockEntity.tick`.
    pub fn tick(&mut self, heat_below: bool) -> CauldronTickOutcome {
        let mut changed = false;
        if self.heated != heat_below {
            self.heated = heat_below;
            changed = true;
        }
        if !self.heated {
            if self.cook_time != 0 {
                self.cook_time = 0;
                changed = true;
            }
            return if changed { CauldronTickOutcome::Changed } else { CauldronTickOutcome::Unchanged };
        }
        match self.stage {
            CheeseStage::Empty => CauldronTickOutcome::RevertToVanilla,
            CheeseStage::Milk => {
                if !self.has_rennet {
                    self.cook_time += 1;
                    if self.cook_time >= MILK_COOK_THRESHOLD {
                        self.stage = CheeseStage::Cream;
                        self.cook_time = 0;
                    }
                    CauldronTickOutcome::Changed
                } else if changed {
                    CauldronTickOutcome::Changed
                } else {
                    CauldronTickOutcome::Unchanged
                }
            }
            CheeseStage::Curdling => {
                self.cook_time += 1;
                if self.cook_time >= CURDLING_COOK_THRESHOLD {
                    self.stage = CheeseStage::Curds;
                    self.cook_time = 0;
                }
                CauldronTickOutcome::Changed
            }
            CheeseStage::Cream | CheeseStage::Curds => {
                if changed { CauldronTickOutcome::Changed } else { CauldronTickOutcome::Unchanged }
            }
        }
    }

    /// Comparator signal (0..=15) based on cheesemaking stage.
    pub fn comparator_output(self) -> i32 {
        match self.stage {
            CheeseStage::Empty => 0,
            CheeseStage::Milk => 4,
            CheeseStage::Cream => 8,
            CheeseStage::Curdling => 12,
            CheeseStage::Curds => 15,
        }
    }
}

// ---------------------------------------------------------------------------
// Butter Churn
// ---------------------------------------------------------------------------

/// Pure state of a Butter Churn block entity (`ChurnBlockEntity`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChurnState {
    pub is_churning: bool,
    pub churn_progress: f32,
    pub animation_phase: f32,
}

impl Default for ChurnState {
    fn default() -> Self {
        Self { is_churning: false, churn_progress: 0.0, animation_phase: 0.0 }
    }
}

impl ChurnState {
    /// Pour a cream bucket into the churn. Returns `true` if accepted.
    pub fn add_cream(&mut self) -> bool {
        if self.is_churning {
            return false;
        }
        self.is_churning = true;
        self.churn_progress = 0.0;
        true
    }

    /// Advance one server tick. Returns `Some("herbsandharvest:butter")` when complete.
    pub fn tick(&mut self) -> Option<&'static str> {
        self.animation_phase += CHURN_ANIM_STEP;
        if self.animation_phase > 1.0 {
            self.animation_phase -= 1.0;
        }
        if !self.is_churning {
            return None;
        }
        self.churn_progress += CHURN_PROGRESS_STEP;
        if self.churn_progress >= 1.0 - 1e-5 {
            self.churn_progress = 0.0;
            self.is_churning = false;
            return Some("herbsandharvest:butter");
        }
        None
    }

    /// Comparator signal (0..=15) proportional to churn progress.
    pub fn comparator_output(self) -> i32 {
        if !self.is_churning {
            0
        } else {
            ((self.churn_progress.clamp(0.0, 1.0) * 14.0).round() as i32) + 1
        }
    }
}

// ---------------------------------------------------------------------------
// Salt Basin
// ---------------------------------------------------------------------------

/// Pure state of a Salt Basin block (`SaltBasinBlock`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaltBasinState {
    /// 0 = full brine, 1 = half, 2 = nearly dry, 3 = dry empty basin.
    pub stage: u8,
    pub drying: bool,
}

impl Default for SaltBasinState {
    fn default() -> Self {
        Self { stage: 3, drying: false }
    }
}

impl SaltBasinState {
    /// Check if right-clicking a block with a tool should carve a Salt Basin.
    pub fn can_dig_from_sand(block_id: &str, tool_item_id: &str) -> bool {
        block_id == "minecraft:sand" && tool_item_id.ends_with("_shovel")
    }

    /// Fill an empty dry basin with water. Returns `true` if state changed.
    pub fn fill(&mut self) -> bool {
        if self.drying || self.stage != 3 {
            return false;
        }
        self.stage = 0;
        self.drying = true;
        true
    }

    /// Scoop water back out of a freshly filled basin (`stage == 0, drying == true`).
    pub fn collect_water(&mut self) -> bool {
        if !self.drying || self.stage != 0 {
            return false;
        }
        self.stage = 3;
        self.drying = false;
        true
    }

    /// Run one evaporation step. Returns `Some("herbsandharvest:salt")` when salt crystallizes.
    pub fn evaporate(&mut self) -> Option<&'static str> {
        if !self.drying {
            return None;
        }
        if self.stage < 2 {
            self.stage += 1;
            None
        } else {
            self.stage = 3;
            self.drying = false;
            Some("herbsandharvest:salt")
        }
    }

    /// Run one random tick. Returns optional dropped item id.
    pub fn random_tick(&mut self, raining_at_above: bool, water_drip_above: bool) -> Option<&'static str> {
        if self.drying {
            self.evaporate()
        } else if raining_at_above || water_drip_above {
            let _ = self.fill();
            None
        } else {
            None
        }
    }

    /// Canonical Horizon blockstate selector string.
    pub fn blockstate_id(self) -> String {
        format!("herbsandharvest:salt_basin[drying={},stage={}]", self.drying, self.stage.min(3))
    }
}

// ---------------------------------------------------------------------------
// Cheese Shelf (aging raw cheese -> aged cheese)
// ---------------------------------------------------------------------------

/// Cheese types represented on a Cheese Shelf (`CheeseShelfBlock$CheeseType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfCheeseType {
    Empty,
    Cheddar,
    Swiss,
    Parmesan,
    Gouda,
    AgedCheddar,
    AgedSwiss,
    AgedParmesan,
    AgedGouda,
}

impl ShelfCheeseType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Cheddar => "cheddar",
            Self::Swiss => "swiss",
            Self::Parmesan => "parmesan",
            Self::Gouda => "gouda",
            Self::AgedCheddar => "aged_cheddar",
            Self::AgedSwiss => "aged_swiss",
            Self::AgedParmesan => "aged_parmesan",
            Self::AgedGouda => "aged_gouda",
        }
    }

    pub fn from_raw_item(item_id: &str) -> Self {
        match item_id {
            "herbsandharvest:raw_cheddar" => Self::Cheddar,
            "herbsandharvest:raw_swiss" => Self::Swiss,
            "herbsandharvest:raw_parmesan" => Self::Parmesan,
            "herbsandharvest:raw_gouda" => Self::Gouda,
            _ => Self::Empty,
        }
    }

    pub fn from_aged_item(item_id: &str) -> Self {
        match item_id {
            "herbsandharvest:aged_cheddar" => Self::AgedCheddar,
            "herbsandharvest:aged_swiss" => Self::AgedSwiss,
            "herbsandharvest:aged_parmesan" => Self::AgedParmesan,
            "herbsandharvest:aged_gouda" => Self::AgedGouda,
            _ => Self::Empty,
        }
    }

    pub fn to_item(self) -> Option<&'static str> {
        match self {
            Self::Empty => None,
            Self::Cheddar => Some("herbsandharvest:raw_cheddar"),
            Self::Swiss => Some("herbsandharvest:raw_swiss"),
            Self::Parmesan => Some("herbsandharvest:raw_parmesan"),
            Self::Gouda => Some("herbsandharvest:raw_gouda"),
            Self::AgedCheddar => Some("herbsandharvest:aged_cheddar"),
            Self::AgedSwiss => Some("herbsandharvest:aged_swiss"),
            Self::AgedParmesan => Some("herbsandharvest:aged_parmesan"),
            Self::AgedGouda => Some("herbsandharvest:aged_gouda"),
        }
    }

    /// Map a raw cheese item id to its aged counterpart.
    pub fn age_item(raw_item_id: &str) -> Option<&'static str> {
        match raw_item_id {
            "herbsandharvest:raw_cheddar" => Some("herbsandharvest:aged_cheddar"),
            "herbsandharvest:raw_swiss" => Some("herbsandharvest:aged_swiss"),
            "herbsandharvest:raw_parmesan" => Some("herbsandharvest:aged_parmesan"),
            "herbsandharvest:raw_gouda" => Some("herbsandharvest:aged_gouda"),
            _ => None,
        }
    }
}

/// Pure state of a Cheese Shelf (2 input slots 0..2, 2 output slots 2..4).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CheeseShelfState {
    pub input: [Option<String>; 2],
    pub output: [Option<String>; 2],
    pub progress: [i32; 2],
}

impl CheeseShelfState {
    /// Insert one raw cheese wheel into the first empty input slot.
    pub fn insert_raw(&mut self, item_id: &str) -> bool {
        if ShelfCheeseType::age_item(item_id).is_none() {
            return false;
        }
        for i in 0..2 {
            if self.input[i].is_none() {
                self.input[i] = Some(item_id.to_string());
                self.progress[i] = 0;
                return true;
            }
        }
        false
    }

    /// Take one aged cheese wheel from the first occupied output slot (or raw input if none aged).
    pub fn take_one(&mut self) -> Option<String> {
        for i in 0..2 {
            if let Some(item) = self.output[i].take() {
                return Some(item);
            }
        }
        for i in 0..2 {
            if let Some(item) = self.input[i].take() {
                self.progress[i] = 0;
                return Some(item);
            }
        }
        None
    }

    /// Whether either input slot is actively aging toward an open output slot.
    pub fn is_processing(&self) -> bool {
        (0..2).any(|i| self.input[i].is_some() && self.output[i].is_none())
    }

    /// Run one server tick. Returns `true` if any slot or progress changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        for i in 0..2 {
            let Some(ref raw) = self.input[i] else {
                if self.progress[i] != 0 {
                    self.progress[i] = 0;
                    changed = true;
                }
                continue;
            };
            let Some(aged) = ShelfCheeseType::age_item(raw) else {
                continue;
            };
            if self.output[i].is_some() {
                continue;
            }
            self.progress[i] += 1;
            changed = true;
            if self.progress[i] >= CHEESE_AGE_TICKS {
                self.input[i] = None;
                self.output[i] = Some(aged.to_string());
                self.progress[i] = 0;
            }
        }
        changed
    }

    pub fn comparator_output(&self) -> i32 {
        let filled = self.input.iter().filter(|x| x.is_some()).count()
            + self.output.iter().filter(|x| x.is_some()).count();
        match filled {
            0 => 0,
            1 => 4,
            2 => 8,
            3 => 12,
            _ => 15,
        }
    }
}

// ---------------------------------------------------------------------------
// Cheese Wheel slicing
// ---------------------------------------------------------------------------

/// Cheese wheel types (`CheeseWheelBlock$CheeseType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheeseWheelType {
    Cheddar,
    Swiss,
    Parmesan,
    Gouda,
    Chevre,
    Ricotta,
    Caravane,
    Feta,
}

impl CheeseWheelType {
    pub const ALL: &'static [Self] = &[
        Self::Cheddar,
        Self::Swiss,
        Self::Parmesan,
        Self::Gouda,
        Self::Chevre,
        Self::Ricotta,
        Self::Caravane,
        Self::Feta,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cheddar => "cheddar",
            Self::Swiss => "swiss",
            Self::Parmesan => "parmesan",
            Self::Gouda => "gouda",
            Self::Chevre => "chevre",
            Self::Ricotta => "ricotta",
            Self::Caravane => "caravane",
            Self::Feta => "feta",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "cheddar" => Some(Self::Cheddar),
            "swiss" => Some(Self::Swiss),
            "parmesan" => Some(Self::Parmesan),
            "gouda" => Some(Self::Gouda),
            "chevre" => Some(Self::Chevre),
            "ricotta" => Some(Self::Ricotta),
            "caravane" => Some(Self::Caravane),
            "feta" => Some(Self::Feta),
            _ => None,
        }
    }

    pub fn is_soft(self) -> bool {
        matches!(self, Self::Chevre | Self::Caravane | Self::Feta | Self::Ricotta)
    }

    pub fn wedge_item(self) -> &'static str {
        match self {
            Self::Cheddar => "herbsandharvest:cheddar_wedge",
            Self::Swiss => "herbsandharvest:swiss_wedge",
            Self::Parmesan => "herbsandharvest:parmesan_wedge",
            Self::Gouda => "herbsandharvest:gouda_wedge",
            Self::Chevre => "herbsandharvest:chevre_wedge",
            Self::Ricotta => "herbsandharvest:ricotta_wedge",
            Self::Caravane => "herbsandharvest:caravane_wedge",
            Self::Feta => "herbsandharvest:feta_wedge",
        }
    }
}

/// Slice one wedge from a cheese wheel block. Returns `(wedge_item, remaining_wedges)`.
pub fn slice_cheese_wheel(kind: CheeseWheelType, wedges: u8) -> (&'static str, u8) {
    let remaining = wedges.saturating_sub(1);
    (kind.wedge_item(), remaining)
}

// ---------------------------------------------------------------------------
// Crops, Double-Tall Crops, Milking, Pantry Storage
// ---------------------------------------------------------------------------

/// Returns the milk bucket item produced by milking `entity_kind` with an empty bucket.
pub fn milk_bucket_for_entity(entity_kind: &str) -> Option<&'static str> {
    match entity_kind {
        "minecraft:sheep" => Some("herbsandharvest:sheep_milk_bucket"),
        "minecraft:goat" => Some("herbsandharvest:goat_milk_bucket"),
        "minecraft:camel" => Some("herbsandharvest:camel_milk_bucket"),
        _ => None,
    }
}

/// Returns `true` for crops that grow a matching `*_top` block at mature heights.
pub fn is_double_tall_crop(block_id: &str) -> bool {
    let name = block_id.strip_prefix("herbsandharvest:").unwrap_or(block_id);
    matches!(name, "corn_crop" | "eggplant_crop" | "pea_crop" | "tomato_crop")
}

/// Advance crop age by `bonus` (capped at `MAX_CROP_AGE`).
pub fn advance_crop_age(age: u8, bonus: u8) -> u8 {
    age.saturating_add(bonus).min(MAX_CROP_AGE)
}

/// Compute Crop Basket fill level (0..=8) from number of occupied slots.
pub fn basket_fill_level(occupied_slots: usize) -> u8 {
    occupied_slots.min(CROP_BASKET_SLOTS) as u8
}

/// Check if an item stack count fits inside a jar / spice jar.
pub fn jar_can_accept(current_id: Option<&str>, current_count: u32, incoming_id: &str) -> bool {
    match current_id {
        None => true,
        Some(id) if id == incoming_id => current_count < JAR_MAX_COUNT,
        Some(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Command parser & guide text
// ---------------------------------------------------------------------------

/// Parsed `/herbsandharvest` subcommands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandAction {
    Status,
    Guide,
    CheeseInfo(String),
    Starter,
}

/// Parse a raw command invocation into a `CommandAction`.
pub fn parse_command(sub: &str, arg: Option<&str>) -> Option<CommandAction> {
    match sub {
        "status" => Some(CommandAction::Status),
        "guide" => Some(CommandAction::Guide),
        "starter" => Some(CommandAction::Starter),
        "cheese" => arg.map(|a| CommandAction::CheeseInfo(a.strip_prefix("herbsandharvest:").unwrap_or(a).to_string())),
        _ => None,
    }
}

/// Concise in-game guide lines for `/herbsandharvest guide`.
pub fn guide_lines() -> &'static [&'static str] {
    &[
        "Mama's Herbs and Harvest Guide:",
        "1. Milking: Right-click sheep, goats, or camels with a bucket for specialty milk.",
        "2. Salt: Right-click sand with any shovel to carve a Salt Basin. Fill with water and wait for evaporation.",
        "3. Cream & Butter: Pour milk into a cauldron over heat (fire/magma/campfire). Wait 200 ticks for Cream; skim with bucket and churn in a Butter Churn (200 ticks -> Butter).",
        "4. Cheese: Pour milk into a cauldron, add Rennet (or Lemon on camel+sheep milk), wait 400 ticks for Curds, then apply Salt.",
        "5. Aging: Place raw cheddar/swiss/parmesan/gouda on a Cheese Shelf for 200 ticks to age.",
    ]
}

/// Human-readable recipe summary for `/herbsandharvest cheese <name>`.
pub fn cheese_info(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "cheddar" => Some("Cheddar: Cow Milk + Rennet + Heat (400t) + Salt -> raw_cheddar -> Cheese Shelf (200t) -> aged_cheddar"),
        "chevre" => Some("Chevre (soft): Goat Milk + Rennet + Heat (400t) + Salt -> chevre"),
        "gouda" => Some("Gouda: Sheep Milk + Rennet + Heat (400t) + Salt -> raw_gouda -> Cheese Shelf (200t) -> aged_gouda"),
        "caravane" => Some("Caravane (soft): Camel Milk + Rennet + Heat (400t) + Salt -> caravane"),
        "parmesan" => Some("Parmesan: Cow + Goat Milk + Rennet + Heat (400t) + Salt -> raw_parmesan -> Cheese Shelf (200t) -> aged_parmesan"),
        "swiss" => Some("Swiss: Sheep + Goat Milk + Rennet + Heat (400t) + Salt -> raw_swiss -> Cheese Shelf (200t) -> aged_swiss"),
        "feta" => Some("Feta (soft): Camel + Goat Milk + Rennet + Heat (400t) + Salt -> feta"),
        "ricotta" => Some("Ricotta (soft): Camel + Sheep Milk + Lemon (or Rennet) + Heat (400t) + Salt -> ricotta"),
        _ => None,
    }
}
