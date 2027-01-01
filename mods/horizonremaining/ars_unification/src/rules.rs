//! Pure domain rules for Ars Unification (`ars_unification` 1.2.23).
//!
//! Zero Horizon types live in this module so it can be unit-tested standalone
//! in `tests/logic`. Every priority, default, filter condition, cache rule, and
//! glyph-processing formula is ported directly from the upstream jar bytecode.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "ars_unification";

/// Ars Nouveau crush recipe type (target for crush processors).
pub const CRUSH_RECIPE_TYPE: &str = "ars_nouveau:crush";

/// Ars Unification cut recipe type (target for cut processors).
pub const CUT_RECIPE_TYPE: &str = "ars_unification:cut";

/// Ars Unification press/flatten recipe type (target for press processors).
pub const PRESS_RECIPE_TYPE: &str = "ars_unification:press";

/// Modern Industrialization fluids ignored by `ModernIndustrializationCuttingMachineProcessor`.
pub const MI_CUTTING_IGNORED_FLUIDS: &[&str] = &["modern_industrialization:lubricant"];

/// Default AE2 inscriber press allowlist from `Config.java`.
pub const DEFAULT_AE2_PRESSES: &[&str] = &[
    "ae2:calculation_processor_press",
    "ae2:engineering_processor_press",
    "ae2:logic_processor_press",
    "ae2:silicon_press",
    "megacells:accumulation_processor_press",
    "extendedae:concurrent_processor_press",
    "advanced_ae:quantum_processor_press",
    "appflux:energy_processor_press",
];

/// Validate a Horizon namespaced or path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Split a `namespace:path` identifier; defaults namespace to `minecraft` if omitted.
pub fn split_id(id: &str) -> (&str, &str) {
    match id.split_once(':') {
        Some((ns, path)) => (ns, path),
        None => ("minecraft", id),
    }
}

/// The three Ars Nouveau recipe families targeted by Ars Unification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnificationKind {
    Crush,
    Cut,
    Press,
}

impl UnificationKind {
    /// Short recipe prefix used by `RecipeWrapper`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crush => "crush",
            Self::Cut => "cut",
            Self::Press => "press",
        }
    }

    /// Target recipe type identifier.
    pub fn recipe_type_id(self) -> &'static str {
        match self {
            Self::Crush => CRUSH_RECIPE_TYPE,
            Self::Cut => CUT_RECIPE_TYPE,
            Self::Press => PRESS_RECIPE_TYPE,
        }
    }

    /// Parse a kind name case-insensitively (`crush`, `cut`, `press`, `flatten`).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "crush" => Some(Self::Crush),
            "cut" => Some(Self::Cut),
            "press" | "flatten" => Some(Self::Press),
            _ => None,
        }
    }

    /// Mirrors `RecipeWrapper(kind, sourceId, ing)`: `ars_unification:<kind>/<ns>/<path>`.
    pub fn unified_recipe_id(self, source_id: &str) -> String {
        let (ns, path) = split_id(source_id);
        format!("{MOD_ID}:{}/{ns}/{path}", self.as_str())
    }
}

/// All 16 recipe processors registered in `ArsUnification.processRecipes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProcessorKind {
    // Crush (10)
    IntegratedDynamicsSqueezer,
    OccultismCrusher,
    EnderIoSagMill,
    OritechPulverizer,
    MekanismCrusher,
    ModernIndustrializationMacerator,
    ImmersiveEngineeringCrusher,
    ActuallyAdditionsCrusher,
    Ae2InscriberCrush,
    OritechFragmentForge,
    // Cut (4)
    MekanismSawmill,
    ImmersiveEngineeringSawmill,
    FarmersDelightCuttingBoard,
    ModernIndustrializationCuttingMachine,
    // Press (2, gated on not_enough_glyphs upstream)
    Ae2InscriberCircuitPrinting,
    ModernIndustrializationCompressor,
}

impl ProcessorKind {
    /// Complete ordered list of all upstream processors.
    pub const ALL: &'static [ProcessorKind] = &[
        Self::IntegratedDynamicsSqueezer,
        Self::OccultismCrusher,
        Self::EnderIoSagMill,
        Self::OritechPulverizer,
        Self::MekanismCrusher,
        Self::ModernIndustrializationMacerator,
        Self::ImmersiveEngineeringCrusher,
        Self::ActuallyAdditionsCrusher,
        Self::Ae2InscriberCrush,
        Self::OritechFragmentForge,
        Self::MekanismSawmill,
        Self::ImmersiveEngineeringSawmill,
        Self::FarmersDelightCuttingBoard,
        Self::ModernIndustrializationCuttingMachine,
        Self::Ae2InscriberCircuitPrinting,
        Self::ModernIndustrializationCompressor,
    ];

    /// Upstream config key name (without section prefix or with dotted path).
    pub fn key(self) -> &'static str {
        match self {
            Self::IntegratedDynamicsSqueezer => "integrateddynamics.squeezer",
            Self::OccultismCrusher => "occultism.crusher",
            Self::EnderIoSagMill => "enderio.sag_mill",
            Self::OritechPulverizer => "oritech.pulverizer",
            Self::MekanismCrusher => "mekanism.crusher",
            Self::ModernIndustrializationMacerator => "modern_industrialization.macerator",
            Self::ImmersiveEngineeringCrusher => "immersiveengineering.crusher",
            Self::ActuallyAdditionsCrusher => "actuallyadditions.crusher",
            Self::Ae2InscriberCrush => "ae2.inscriber",
            Self::OritechFragmentForge => "oritech.fragment_forge",
            Self::MekanismSawmill => "mekanism.sawmill",
            Self::ImmersiveEngineeringSawmill => "immersiveengineering.sawmill",
            Self::FarmersDelightCuttingBoard => "farmersdelight.cutting_board",
            Self::ModernIndustrializationCuttingMachine => "modern_industrialization.cutting_machine",
            Self::Ae2InscriberCircuitPrinting => "ae2.inscriber.circuit_printing",
            Self::ModernIndustrializationCompressor => "modern_industrialization.compressor",
        }
    }

    /// Look up a processor by its dotted config key (case-insensitive).
    pub fn from_key(key: &str) -> Option<Self> {
        let lower = key.to_ascii_lowercase();
        Self::ALL.iter().copied().find(|p| p.key() == lower)
    }

    /// Source mod ID that must be loaded for this processor to run.
    pub fn source_mod_id(self) -> &'static str {
        match self {
            Self::IntegratedDynamicsSqueezer => "integrateddynamics",
            Self::OccultismCrusher => "occultism",
            Self::EnderIoSagMill => "enderio_machines",
            Self::OritechPulverizer | Self::OritechFragmentForge => "oritech",
            Self::MekanismCrusher | Self::MekanismSawmill => "mekanism",
            Self::ModernIndustrializationMacerator
            | Self::ModernIndustrializationCuttingMachine
            | Self::ModernIndustrializationCompressor => "modern_industrialization",
            Self::ImmersiveEngineeringCrusher | Self::ImmersiveEngineeringSawmill => {
                "immersiveengineering"
            }
            Self::ActuallyAdditionsCrusher => "actuallyadditions",
            Self::Ae2InscriberCrush | Self::Ae2InscriberCircuitPrinting => "ae2",
            Self::FarmersDelightCuttingBoard => "farmersdelight",
        }
    }

    /// Target Ars Nouveau / Ars Unification recipe kind.
    pub fn kind(self) -> UnificationKind {
        match self {
            Self::IntegratedDynamicsSqueezer
            | Self::OccultismCrusher
            | Self::EnderIoSagMill
            | Self::OritechPulverizer
            | Self::MekanismCrusher
            | Self::ModernIndustrializationMacerator
            | Self::ImmersiveEngineeringCrusher
            | Self::ActuallyAdditionsCrusher
            | Self::Ae2InscriberCrush
            | Self::OritechFragmentForge => UnificationKind::Crush,
            Self::MekanismSawmill
            | Self::ImmersiveEngineeringSawmill
            | Self::FarmersDelightCuttingBoard
            | Self::ModernIndustrializationCuttingMachine => UnificationKind::Cut,
            Self::Ae2InscriberCircuitPrinting | Self::ModernIndustrializationCompressor => {
                UnificationKind::Press
            }
        }
    }

    /// Exact default priority from `Config.java` (`-1` means disabled).
    pub fn default_priority(self) -> i32 {
        match self {
            Self::IntegratedDynamicsSqueezer => 120,
            Self::OccultismCrusher => 115,
            Self::EnderIoSagMill => 110,
            Self::OritechPulverizer => 105,
            Self::MekanismCrusher => 100,
            Self::ModernIndustrializationMacerator => 90,
            Self::ImmersiveEngineeringCrusher => 85,
            Self::ActuallyAdditionsCrusher => 80,
            Self::Ae2InscriberCrush => 20,
            Self::OritechFragmentForge => -1,
            Self::MekanismSawmill => 100,
            Self::ImmersiveEngineeringSawmill => 80,
            Self::FarmersDelightCuttingBoard => 60,
            Self::ModernIndustrializationCuttingMachine => -1,
            Self::Ae2InscriberCircuitPrinting => 200,
            Self::ModernIndustrializationCompressor => -1,
        }
    }

    /// Whether upstream requires `not_enough_glyphs` to register this processor.
    pub fn requires_not_enough_glyphs(self) -> bool {
        matches!(self.kind(), UnificationKind::Press)
    }

    /// Upstream source recipe type ID read from the recipe manager.
    pub fn source_recipe_type(self, id_use_mechanical: bool) -> &'static str {
        match self {
            Self::IntegratedDynamicsSqueezer => {
                if id_use_mechanical {
                    "integrateddynamics:mechanical_squeezer"
                } else {
                    "integrateddynamics:squeezer"
                }
            }
            Self::OccultismCrusher => "occultism:crushing",
            Self::EnderIoSagMill => "enderio:sag_milling",
            Self::OritechPulverizer => "oritech:pulverizer",
            Self::MekanismCrusher => "mekanism:crushing",
            Self::ModernIndustrializationMacerator => "modern_industrialization:macerator",
            Self::ImmersiveEngineeringCrusher => "immersiveengineering:crusher",
            Self::ActuallyAdditionsCrusher => "actuallyadditions:crushing",
            Self::Ae2InscriberCrush | Self::Ae2InscriberCircuitPrinting => "ae2:inscriber",
            Self::OritechFragmentForge => "oritech:grinder",
            Self::MekanismSawmill => "mekanism:sawing",
            Self::ImmersiveEngineeringSawmill => "immersiveengineering:sawmill",
            Self::FarmersDelightCuttingBoard => "farmersdelight:cutting",
            Self::ModernIndustrializationCuttingMachine => {
                "modern_industrialization:cutting_machine"
            }
            Self::ModernIndustrializationCompressor => "modern_industrialization:compressor",
        }
    }
}

/// Complete server configuration model mirroring `dev.qther.ars_unification.Config`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Case-insensitive anchored exclusion patterns matched against `namespace:path`.
    pub exceptions: Vec<String>,
    /// Ars Technica Transmutation Focus doubling toggles.
    pub cut_double_processing_amount: bool,
    pub cut_double_chance_outputs: bool,
    pub press_double_processing_amount: bool,
    pub press_double_chance_outputs: bool,
    /// Use Integrated Dynamics Mechanical Squeezer recipes instead of regular Squeezer.
    pub integrateddynamics_use_mechanical: bool,
    /// Tier (`1..=4`) used when filtering and multiplying Occultism Crusher recipes.
    pub occultism_crusher_tier: i32,
    /// Allowed AE2 circuit printing press item IDs.
    pub ae2_presses: Vec<String>,
    /// Per-processor priorities (`-1` disables a processor).
    priorities: BTreeMap<ProcessorKind, i32>,
}

impl Default for Config {
    fn default() -> Self {
        let mut priorities = BTreeMap::new();
        for &proc_kind in ProcessorKind::ALL {
            priorities.insert(proc_kind, proc_kind.default_priority());
        }
        Self {
            exceptions: Vec::new(),
            cut_double_processing_amount: true,
            cut_double_chance_outputs: true,
            press_double_processing_amount: true,
            press_double_chance_outputs: true,
            integrateddynamics_use_mechanical: true,
            occultism_crusher_tier: 1,
            ae2_presses: DEFAULT_AE2_PRESSES.iter().map(|s| (*s).to_owned()).collect(),
            priorities,
        }
    }
}

impl Config {
    /// Get configured priority for a processor (`-1` means disabled).
    pub fn priority(&self, proc_kind: ProcessorKind) -> i32 {
        self.priorities
            .get(&proc_kind)
            .copied()
            .unwrap_or_else(|| proc_kind.default_priority())
    }

    /// Set configured priority for a processor (clamped to `>= -1`).
    pub fn set_priority(&mut self, proc_kind: ProcessorKind, priority: i32) {
        self.priorities.insert(proc_kind, priority.max(-1));
    }

    /// Set Occultism crusher tier (clamped to upstream range `1..=4`).
    pub fn set_occultism_tier(&mut self, tier: i32) {
        self.occultism_crusher_tier = tier.clamp(1, 4);
    }

    /// Return true if a recipe ID matches any configured exclusion pattern.
    ///
    /// Upstream wraps each pattern in `(^<pat>$)` and compiles with `CASE_INSENSITIVE`.
    /// This clean-room matcher supports exact literals, `.` (any single char), `.*` (any
    /// sequence), `.+` (one or more chars), `|` alternation, and optional `^`/`$` anchors.
    pub fn is_excluded(&self, recipe_id: &str) -> bool {
        if self.exceptions.is_empty() {
            return false;
        }
        let target = recipe_id.to_ascii_lowercase();
        self.exceptions.iter().any(|pat| {
            let pat = pat.trim_start_matches('^').trim_end_matches('$');
            let pat_lower = pat.to_ascii_lowercase();
            pat_lower
                .split('|')
                .any(|alt| simple_regex_full_match(alt, &target))
        })
    }

    /// Return enabled processors sorted by descending priority (filtered by loaded mods).
    pub fn active_processors(&self, loaded_mods: &BTreeSet<String>) -> Vec<(ProcessorKind, i32)> {
        let neg_loaded = loaded_mods.contains("not_enough_glyphs");
        let mut active: Vec<(ProcessorKind, i32)> = ProcessorKind::ALL
            .iter()
            .copied()
            .filter_map(|p| {
                let prio = self.priority(p);
                if prio == -1 {
                    return None;
                }
                if p.requires_not_enough_glyphs() && !neg_loaded {
                    return None;
                }
                if !loaded_mods.contains(p.source_mod_id()) {
                    return None;
                }
                Some((p, prio))
            })
            .collect();
        // Descending priority; tie-break deterministically by ProcessorKind order.
        active.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        active
    }
}

/// Minimal clean-room full-string matcher for `.`, `.*`, `.+`, `\<ch>`, and literals.
fn simple_regex_full_match(pattern: &str, text: &str) -> bool {
    #[derive(Clone, Copy)]
    enum Token {
        Literal(char),
        Any,
        AnyZeroOrMore,
        AnyOneOrMore,
    }

    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            tokens.push(Token::Literal(chars[i + 1]));
            i += 2;
        } else if chars[i] == '.' && i + 1 < chars.len() && chars[i + 1] == '*' {
            tokens.push(Token::AnyZeroOrMore);
            i += 2;
        } else if chars[i] == '.' && i + 1 < chars.len() && chars[i + 1] == '+' {
            tokens.push(Token::AnyOneOrMore);
            i += 2;
        } else if chars[i] == '.' {
            tokens.push(Token::Any);
            i += 1;
        } else {
            tokens.push(Token::Literal(chars[i]));
            i += 1;
        }
    }

    let tchars: Vec<char> = text.chars().collect();
    let n = tokens.len();
    let m = tchars.len();
    let mut dp = vec![vec![false; m + 1]; n + 1];
    dp[0][0] = true;
    for ti in 0..n {
        for ci in 0..=m {
            if !dp[ti][ci] {
                continue;
            }
            match tokens[ti] {
                Token::Literal(c) => {
                    if ci < m && tchars[ci] == c {
                        dp[ti + 1][ci + 1] = true;
                    }
                }
                Token::Any => {
                    if ci < m {
                        dp[ti + 1][ci + 1] = true;
                    }
                }
                Token::AnyZeroOrMore => {
                    for k in ci..=m {
                        dp[ti + 1][k] = true;
                    }
                }
                Token::AnyOneOrMore => {
                    for k in (ci + 1)..=m {
                        dp[ti + 1][k] = true;
                    }
                }
            }
        }
    }
    dp[n][m]
}

// ---------------------------------------------------------------------------
// Processor-specific filtering helpers (exact match to upstream bytecode)
// ---------------------------------------------------------------------------

/// Mirrors `OccultismCrusherProcessor.doesTierMatch`:
/// `min_tier == -1` is unbounded below; `max_tier == -1` is unbounded above.
pub fn occultism_tier_matches(configured_tier: i32, min_tier: i32, max_tier: i32) -> bool {
    let min_ok = min_tier < 0 || configured_tier >= min_tier;
    let max_ok = max_tier < 0 || configured_tier <= max_tier;
    min_ok && max_ok
}

/// Default Occultism spirit crusher tier output multipliers (Foliot=1, Djinni=2, Afrit=3, Marid=4).
pub fn occultism_tier_multiplier(configured_tier: i32) -> f32 {
    match configured_tier {
        1 => 1.0,
        2 => 2.0,
        3 => 3.0,
        4 => 4.0,
        _ => 1.0,
    }
}

/// Mirrors `MIProcessor.getIngredient` fluid/item constraints.
pub fn mi_recipe_allowed(
    fluid_outputs_empty: bool,
    fluid_inputs: &[&str],
    ignored_fluids: &[&str],
    item_input_count: usize,
    item_amount: i32,
) -> bool {
    if !fluid_outputs_empty {
        return false;
    }
    if !fluid_inputs.is_empty() {
        if ignored_fluids.is_empty() {
            return false;
        }
        if !fluid_inputs.iter().all(|f| ignored_fluids.contains(f)) {
            return false;
        }
    }
    item_input_count == 1 && item_amount == 1
}

/// Mirrors `OritechProcessor.getIngredient` fluid/item constraints.
pub fn oritech_recipe_allowed(
    fluid_outputs_empty: bool,
    fluid_inputs: &[&str],
    ignored_fluids: &[&str],
    item_input_count: usize,
) -> bool {
    if !fluid_outputs_empty {
        return false;
    }
    if !fluid_inputs.is_empty() {
        if ignored_fluids.is_empty() {
            return false;
        }
        if !fluid_inputs.iter().all(|f| ignored_fluids.contains(f)) {
            return false;
        }
    }
    item_input_count == 1
}

/// Mirrors `MekanismCrusherProcessor.getIngredient`: requires count == 1 and non-empty.
pub fn mekanism_input_allowed(count: i32, empty: bool) -> bool {
    count == 1 && !empty
}

/// Mirrors `IntegratedDynamicsSqueezerProcessor.getIngredient`: rejects recipes with fluid output.
pub fn integrated_dynamics_squeezer_allowed(has_output_fluid: bool, empty: bool) -> bool {
    !has_output_fluid && !empty
}

/// Mirrors `AE2InscriberProcesser.getIngredient` (crush): top & bottom must be empty, middle non-empty.
/// Note: upstream bytecode does NOT check `InscriberProcessType`.
pub fn ae2_inscriber_crush_allowed(
    top_empty: bool,
    bottom_empty: bool,
    middle_empty: bool,
) -> bool {
    top_empty && bottom_empty && !middle_empty
}

/// Mirrors `AE2CircuitPrintingProcesser.getIngredient` (press):
/// must be INSCRIBE, top contains exactly one allowed press item, bottom must be empty,
/// middle non-empty, and result != top press item.
pub fn ae2_inscriber_press_allowed(
    is_inscribe: bool,
    top_items: &[&str],
    bottom_empty: bool,
    middle_empty: bool,
    result_item: &str,
    allowed_presses: &[String],
) -> bool {
    if !is_inscribe || !bottom_empty || middle_empty || top_items.len() != 1 {
        return false;
    }
    let press_item = top_items[0];
    if !allowed_presses.iter().any(|p| p == press_item) {
        return false;
    }
    // Skip press-duplication recipes where the output is itself the press in top.
    result_item != press_item
}

// ---------------------------------------------------------------------------
// Recipe representation, unification engine, output rolling, and JSON export
// ---------------------------------------------------------------------------

/// A single output entry for `CutRecipe` or `PressRecipe`.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeOutput {
    pub item_id: String,
    pub count: i32,
    pub chance: f32,
    pub max_range: i32,
}

impl RecipeOutput {
    /// Construct a guaranteed single-roll output (`chance = 1.0, max_range = 1`).
    pub fn fixed(item_id: impl Into<String>, count: i32) -> Self {
        Self {
            item_id: item_id.into(),
            count,
            chance: 1.0,
            max_range: 1,
        }
    }

    /// Construct a probabilistic output (`max_range = 1`).
    pub fn chance(item_id: impl Into<String>, count: i32, chance: f32) -> Self {
        Self {
            item_id: item_id.into(),
            count,
            chance,
            max_range: 1,
        }
    }

    /// Construct a ranged probabilistic output (`1..=max_range` rolls).
    pub fn ranged(item_id: impl Into<String>, count: i32, chance: f32, max_range: i32) -> Self {
        Self {
            item_id: item_id.into(),
            count,
            chance,
            max_range: max_range.max(1),
        }
    }

    /// True iff this output always drops the exact same stack count.
    pub fn is_deterministic(&self) -> bool {
        self.chance >= 1.0 && self.max_range <= 1
    }

    /// Serialize to Horizon 26.4.1 JSON fragment for `CutOutput` / `PressOutput`.
    pub fn to_horizon_json(&self) -> String {
        format!(
            r#"{{"stack":{{"id":"{}","count":{}}},"chance":{},"maxRange":{}}}"#,
            self.item_id, self.count, self.chance, self.max_range
        )
    }
}

/// Optional metadata carried on source recipes for processor-specific filters.
#[derive(Clone, Debug, Default)]
pub struct SourceMetadata {
    pub occultism_min_tier: i32,
    pub occultism_max_tier: i32,
    /// Mirrors `CrushingRecipe.getIgnoreCrushingMultiplier()`: skip tier multiplier when true.
    pub occultism_ignore_multiplier: bool,
    pub has_fluid_output: bool,
    pub fluid_inputs: Vec<String>,
    pub input_count: i32,
    pub ae2_is_inscribe: bool,
    pub ae2_top_items: Vec<String>,
    pub ae2_bottom_items: Vec<String>,
}

/// A recipe discovered from another mod before unification.
#[derive(Clone, Debug)]
pub struct SourceRecipe {
    pub processor: ProcessorKind,
    pub id: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<RecipeOutput>,
    pub meta: SourceMetadata,
}

impl SourceRecipe {
    /// Simple helper for tests and rule evaluation with default single-item metadata.
    pub fn simple(
        processor: ProcessorKind,
        id: impl Into<String>,
        inputs: Vec<&str>,
        outputs: Vec<RecipeOutput>,
    ) -> Self {
        Self {
            processor,
            id: id.into(),
            inputs: inputs.into_iter().map(|s| s.to_owned()).collect(),
            outputs,
            meta: SourceMetadata {
                occultism_min_tier: -1,
                occultism_max_tier: -1,
                input_count: 1,
                ae2_is_inscribe: true,
                ..Default::default()
            },
        }
    }
}

/// A unified recipe produced by the processor pipeline.
#[derive(Clone, Debug, PartialEq)]
pub struct UnifiedRecipe {
    pub id: String,
    pub source_id: String,
    pub processor: ProcessorKind,
    pub kind: UnificationKind,
    pub inputs: Vec<String>,
    pub outputs: Vec<RecipeOutput>,
    pub skip_block_place: bool,
}

impl UnifiedRecipe {
    /// True iff every output in this recipe is deterministic.
    pub fn is_output_deterministic(&self) -> bool {
        self.outputs.iter().all(RecipeOutput::is_deterministic)
    }

    /// True if this recipe matches the given item ID.
    pub fn matches(&self, item_id: &str) -> bool {
        self.inputs.iter().any(|i| i == item_id)
    }

    /// Roll outputs using `rng`, mirroring `CutRecipe.rollOutputs` / `PressRecipe.rollOutputs`.
    pub fn roll_outputs(
        &self,
        rng: &mut DeterministicRng,
        double_chance_outputs: bool,
        out: &mut ItemCollection,
    ) {
        for entry in &self.outputs {
            let should_double = entry.chance < 1.0 && double_chance_outputs;
            if rng.next_f64() <= f64::from(entry.chance) {
                let rolls = if entry.max_range > 1 {
                    rng.next_int(entry.max_range) + 1
                } else {
                    1
                };
                let qty = if should_double {
                    entry.count * 2
                } else {
                    entry.count
                };
                for _ in 0..rolls {
                    out.add(&entry.item_id, qty);
                }
            }
        }
    }

    /// Emit valid Horizon 26.4.1 recipe JSON matching `ars_nouveau:crush` /
    /// `ars_unification:cut` / `ars_unification:press` (no `neoforge:conditions`).
    pub fn to_horizon_json(&self) -> String {
        let input_json = if self.inputs.len() == 1 {
            format!(r#"{{"item":"{}"}}"#, self.inputs[0])
        } else {
            let items: Vec<String> = self
                .inputs
                .iter()
                .map(|id| format!(r#"{{"item":"{id}"}}"#))
                .collect();
            format!("[{}]", items.join(","))
        };
        let outputs_json: Vec<String> = self
            .outputs
            .iter()
            .map(RecipeOutput::to_horizon_json)
            .collect();
        match self.kind {
            UnificationKind::Crush => format!(
                r#"{{"type":"{}","input":{},"output":[{}]}}"#,
                self.kind.recipe_type_id(),
                input_json,
                outputs_json.join(",")
            ),
            UnificationKind::Cut => format!(
                r#"{{"type":"{}","input":{},"outputs":[{}],"skipBlockPlace":{}}}"#,
                self.kind.recipe_type_id(),
                input_json,
                outputs_json.join(","),
                self.skip_block_place
            ),
            UnificationKind::Press => format!(
                r#"{{"type":"{}","input":{},"outputs":[{}]}}"#,
                self.kind.recipe_type_id(),
                input_json,
                outputs_json.join(",")
            ),
        }
    }
}

/// Summary report returned by [`unify_recipes`].
#[derive(Clone, Debug, Default)]
pub struct UnificationReport {
    pub recipes: Vec<UnifiedRecipe>,
    pub per_processor: BTreeMap<ProcessorKind, usize>,
    pub skipped_excluded: usize,
    pub skipped_filtered: usize,
    pub skipped_duplicate: usize,
}

/// Check processor-specific acceptance rules for a source recipe.
pub fn source_recipe_allowed(config: &Config, recipe: &SourceRecipe) -> bool {
    if recipe.inputs.is_empty() || recipe.outputs.is_empty() {
        return false;
    }
    match recipe.processor {
        ProcessorKind::IntegratedDynamicsSqueezer => {
            integrated_dynamics_squeezer_allowed(recipe.meta.has_fluid_output, false)
        }
        ProcessorKind::OccultismCrusher => occultism_tier_matches(
            config.occultism_crusher_tier,
            recipe.meta.occultism_min_tier,
            recipe.meta.occultism_max_tier,
        ),
        ProcessorKind::MekanismCrusher => mekanism_input_allowed(recipe.meta.input_count, false),
        ProcessorKind::ModernIndustrializationCuttingMachine => {
            let fluid_refs: Vec<&str> =
                recipe.meta.fluid_inputs.iter().map(|s| s.as_str()).collect();
            mi_recipe_allowed(
                !recipe.meta.has_fluid_output,
                &fluid_refs,
                MI_CUTTING_IGNORED_FLUIDS,
                1,
                recipe.meta.input_count,
            )
        }
        ProcessorKind::ModernIndustrializationMacerator
        | ProcessorKind::ModernIndustrializationCompressor => {
            let fluid_refs: Vec<&str> =
                recipe.meta.fluid_inputs.iter().map(|s| s.as_str()).collect();
            mi_recipe_allowed(
                !recipe.meta.has_fluid_output,
                &fluid_refs,
                &[],
                1,
                recipe.meta.input_count,
            )
        }
        ProcessorKind::OritechPulverizer | ProcessorKind::OritechFragmentForge => {
            let fluid_refs: Vec<&str> =
                recipe.meta.fluid_inputs.iter().map(|s| s.as_str()).collect();
            oritech_recipe_allowed(!recipe.meta.has_fluid_output, &fluid_refs, &[], 1)
        }
        ProcessorKind::Ae2InscriberCrush => ae2_inscriber_crush_allowed(
            recipe.meta.ae2_top_items.is_empty(),
            recipe.meta.ae2_bottom_items.is_empty(),
            false,
        ),
        ProcessorKind::Ae2InscriberCircuitPrinting => {
            let top_refs: Vec<&str> =
                recipe.meta.ae2_top_items.iter().map(|s| s.as_str()).collect();
            let result = recipe.outputs.first().map(|o| o.item_id.as_str()).unwrap_or("");
            ae2_inscriber_press_allowed(
                recipe.meta.ae2_is_inscribe,
                &top_refs,
                recipe.meta.ae2_bottom_items.is_empty(),
                false,
                result,
                &config.ae2_presses,
            )
        }
        ProcessorKind::EnderIoSagMill
        | ProcessorKind::ImmersiveEngineeringCrusher
        | ProcessorKind::ActuallyAdditionsCrusher
        | ProcessorKind::MekanismSawmill
        | ProcessorKind::ImmersiveEngineeringSawmill
        | ProcessorKind::FarmersDelightCuttingBoard => recipe.meta.input_count == 1,
    }
}

/// Run the full Ars Unification processor pipeline matching `ArsUnification.processRecipes`
/// and `Processor.processRecipes`.
pub fn unify_recipes(
    config: &Config,
    loaded_mods: &BTreeSet<String>,
    existing_crush: &BTreeSet<String>,
    existing_cut: &BTreeSet<String>,
    existing_press: &BTreeSet<String>,
    source_recipes: &[SourceRecipe],
) -> UnificationReport {
    let mut seen_crush = existing_crush.clone();
    let mut seen_cut = existing_cut.clone();
    let mut seen_press = existing_press.clone();

    let mut report = UnificationReport::default();
    let active = config.active_processors(loaded_mods);

    for (proc_kind, _prio) in active {
        let mut candidates: Vec<&SourceRecipe> = source_recipes
            .iter()
            .filter(|r| r.processor == proc_kind)
            .collect();
        // Upstream sorts recipes lexicographically by ResourceLocation string.
        candidates.sort_by(|a, b| a.id.cmp(&b.id));

        let mut produced = 0usize;
        for recipe in candidates {
            if config.is_excluded(&recipe.id) {
                report.skipped_excluded += 1;
                continue;
            }
            if !source_recipe_allowed(config, recipe) {
                report.skipped_filtered += 1;
                continue;
            }

            let seen = match proc_kind.kind() {
                UnificationKind::Crush => &mut seen_crush,
                UnificationKind::Cut => &mut seen_cut,
                UnificationKind::Press => &mut seen_press,
            };

            let filtered_inputs: Vec<String> = recipe
                .inputs
                .iter()
                .filter(|item| !seen.contains(*item))
                .cloned()
                .collect();

            if filtered_inputs.is_empty() {
                report.skipped_duplicate += 1;
                continue;
            }

            let mut outputs = recipe.outputs.clone();
            if proc_kind == ProcessorKind::OccultismCrusher
                && !recipe.meta.occultism_ignore_multiplier
            {
                let mult = occultism_tier_multiplier(config.occultism_crusher_tier);
                if (mult - 1.0).abs() > f32::EPSILON {
                    for out in &mut outputs {
                        // Upstream `OccultismCrusherProcessor.processCommon` truncates via `(int)(count * mult)`.
                        out.count = (((out.count as f32) * mult) as i32).max(1);
                    }
                }
            }

            for item in &filtered_inputs {
                seen.insert(item.clone());
            }

            let kind = proc_kind.kind();
            report.recipes.push(UnifiedRecipe {
                id: kind.unified_recipe_id(&recipe.id),
                source_id: recipe.id.clone(),
                processor: proc_kind,
                kind,
                inputs: filtered_inputs,
                outputs,
                skip_block_place: false,
            });
            produced += 1;
        }
        report.per_processor.insert(proc_kind, produced);
    }

    report
}

// ---------------------------------------------------------------------------
// Deterministic RNG (SplitMix64) for clean-room output rolling
// ---------------------------------------------------------------------------

/// Lightweight deterministic PRNG so rolling logic stays zero-dep and testable.
#[derive(Clone, Debug)]
pub struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }

    /// Uniform integer in `[0, bound)`.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as i32
    }
}

// ---------------------------------------------------------------------------
// ItemCollection (mirrors dev.qther.ars_unification.util.ItemCollection)
// ---------------------------------------------------------------------------

/// Aggregates item counts by item ID preserving insertion order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemCollection {
    entries: Vec<(String, i32)>,
}

impl ItemCollection {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Add `count` of `item_id` and return the updated total for that item.
    pub fn add(&mut self, item_id: &str, count: i32) -> i32 {
        if let Some((_, existing)) = self.entries.iter_mut().find(|(id, _)| id == item_id) {
            if count != 0 {
                *existing += count;
            }
            return *existing;
        }
        if count == 0 {
            return 0;
        }
        self.entries.push((item_id.to_owned(), count));
        count
    }

    pub fn get(&self, item_id: &str) -> i32 {
        self.entries
            .iter()
            .find(|(id, _)| id == item_id)
            .map(|(_, c)| *c)
            .unwrap_or(0)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, i32)> {
        self.entries.iter().map(|(id, c)| (id.as_str(), *c))
    }

    /// Mirrors `ItemUtil.drop`: split aggregated counts into stacks of at most `max_stack`.
    pub fn split_by_max_stack(&self, max_stack: i32) -> Vec<(String, i32)> {
        let cap = max_stack.max(1);
        let mut out = Vec::new();
        for (id, mut remaining) in self.entries.clone() {
            while remaining > 0 {
                let take = remaining.min(cap);
                out.push((id.clone(), take));
                remaining -= take;
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// GenericRecipeCache (mirrors dev.qther.ars_unification.util.GenericRecipeCache)
// ---------------------------------------------------------------------------

/// Cached lookup entry: `Some(index)` for hit, `None` for cached miss (`EmptyResultRecipe`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct CacheEntry {
    item_id: String,
    recipe_index: Option<usize>,
}

/// Adaptive FIFO recipe cache matching `GenericRecipeCache` (initial size 8, 32-bit growth window).
#[derive(Clone, Debug)]
pub struct RecipeCache {
    capacity: usize,
    entries: VecDeque<CacheEntry>,
    ticks_above_size: u32,
    additions_this_tick: usize,
    hits: u64,
    misses: u64,
}

impl Default for RecipeCache {
    fn default() -> Self {
        Self::new(8)
    }
}

impl RecipeCache {
    pub fn new(initial_size: usize) -> Self {
        let cap = initial_size.max(1);
        Self {
            capacity: cap,
            entries: VecDeque::with_capacity(cap),
            ticks_above_size: 0,
            additions_this_tick: 0,
            hits: 0,
            misses: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn hits(&self) -> u64 {
        self.hits
    }

    pub fn misses(&self) -> u64 {
        self.misses
    }

    pub fn ticks_above_size(&self) -> u32 {
        self.ticks_above_size
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.additions_this_tick = 0;
        self.ticks_above_size = 0;
    }

    /// Look up `item_id` in cache or fall back to linear scan of `recipes`.
    /// Returns `Some(recipe_index)` on match, `None` on no match (and caches the miss).
    pub fn lookup(&mut self, item_id: &str, recipes: &[UnifiedRecipe]) -> Option<usize> {
        if item_id.is_empty() {
            return None;
        }
        if let Some(entry) = self.entries.iter().find(|e| e.item_id == item_id) {
            self.hits += 1;
            return entry.recipe_index;
        }
        self.misses += 1;
        let found = recipes.iter().position(|r| r.matches(item_id));
        self.insert(CacheEntry {
            item_id: item_id.to_owned(),
            recipe_index: found,
        });
        found
    }

    fn insert(&mut self, entry: CacheEntry) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
        self.additions_this_tick += 1;
    }

    /// Mirrors `GenericRecipeCache.onServerTick`:
    /// grow capacity to next power of two >= `additions_this_tick` after 16 congested ticks.
    pub fn end_tick(&mut self) {
        if self.additions_this_tick > self.capacity {
            self.ticks_above_size = (self.ticks_above_size << 1) | 1;
            if self.ticks_above_size.count_ones() >= 16 {
                self.capacity = self.additions_this_tick.next_power_of_two();
            }
        } else {
            self.ticks_above_size <<= 1;
        }
        self.additions_this_tick = 0;
    }
}

// ---------------------------------------------------------------------------
// Glyph processing formulas (EffectCutMixin, EffectFlattenMixin, ItemUtil)
// ---------------------------------------------------------------------------

/// Mirrors `EffectCutMixin` / `EffectFlattenMixin`:
/// `max_items = (4.0 + 4.0 * aoe_multiplier + 4.0 * pierce_count) as i32` (x2 if focus doubles).
pub fn glyph_max_items(aoe_multiplier: f64, pierce_count: i32, double_inputs: bool) -> i32 {
    let base = (4.0 + 4.0 * aoe_multiplier + f64::from(4 * pierce_count.max(0))) as i32;
    if double_inputs { base * 2 } else { base }
}

/// Mirrors `AABB(BlockPos).inflate(aoe_multiplier + 1.0)`.
pub fn glyph_search_radius(aoe_multiplier: f64) -> f64 {
    aoe_multiplier + 1.0
}

/// Result of processing a batch of dropped item stacks with Cut or Flatten.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchResult {
    pub consumed_items: i32,
    pub remaining_inputs: Vec<(String, i32)>,
    pub outputs: ItemCollection,
}

/// Mirrors `ItemUtil.processItems` for a list of `(item_id, stack_count)` stacks.
pub fn process_batch(
    stacks: &[(&str, i32)],
    max_items: i32,
    cache: &mut RecipeCache,
    recipes: &[UnifiedRecipe],
    double_chance_outputs: bool,
    rng: &mut DeterministicRng,
) -> BatchResult {
    let mut result = BatchResult::default();
    if stacks.is_empty() || max_items <= 0 {
        result.remaining_inputs = stacks.iter().map(|(id, c)| ((*id).to_owned(), *c)).collect();
        return result;
    }

    let mut last_idx: Option<usize> = None;
    for &(item_id, count) in stacks {
        if count <= 0 {
            continue;
        }
        if result.consumed_items >= max_items {
            result.remaining_inputs.push((item_id.to_owned(), count));
            continue;
        }

        let matched_idx = match last_idx {
            Some(idx) if recipes.get(idx).is_some_and(|r| r.matches(item_id)) => Some(idx),
            _ => {
                let idx = cache.lookup(item_id, recipes);
                last_idx = idx;
                idx
            }
        };

        let Some(idx) = matched_idx else {
            result.remaining_inputs.push((item_id.to_owned(), count));
            continue;
        };

        let recipe = &recipes[idx];
        let to_process = count.min(max_items - result.consumed_items);
        if recipe.is_output_deterministic() {
            let mut single = ItemCollection::new();
            recipe.roll_outputs(rng, double_chance_outputs, &mut single);
            for (out_id, out_count) in single.iter() {
                result.outputs.add(out_id, out_count * to_process);
            }
        } else {
            for _ in 0..to_process {
                recipe.roll_outputs(rng, double_chance_outputs, &mut result.outputs);
            }
        }

        result.consumed_items += to_process;
        if count > to_process {
            result
                .remaining_inputs
                .push((item_id.to_owned(), count - to_process));
        }
    }

    result
}
