//! Pure domain rules for AEInfinityBooster (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Clean-room Rust reimplementation of the exact constants, configuration, slot filter,
//! menu range/drain calculations, screen formatting, and wireless access point signal
//! rules from `aeinfinitybooster-neoforge-1.21.1-1.0.0.58`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "aeinfinitybooster";

/// Registry ID of the Infinity Range Booster card.
pub const INFINITY_CARD_ID: &str = "aeinfinitybooster:infinity_card";

/// Registry ID of the Dimension Card.
pub const DIMENSION_CARD_ID: &str = "aeinfinitybooster:dimension_card";

/// Registry ID of AE2's base Wireless Booster (accepted alongside our cards).
pub const AE2_WIRELESS_BOOSTER_ID: &str = "ae2:wireless_booster";

/// Mod ID of Applied Energistics 2 (required upstream for the mixin targets and infinity card recipe).
pub const AE2_MOD_ID: &str = "ae2";

/// Upstream `new Item.Properties().durability(0)` sets `MAX_STACK_SIZE = 1` in MC 1.16–1.21.1.
/// (We intentionally do not emit `minecraft:max_damage = 0` in MC 26.4.1.)
pub const CARD_MAX_STACK_SIZE: u8 = 1;

/// Creative mode tab identifier (`data/aeinfinitybooster/horizon/creative_tab/aebooster.json`).
pub const CREATIVE_TAB_ID: &str = "aeinfinitybooster:aebooster";

/// Upstream translation key for the creative mode tab (`AEInfinityBooster.java`).
pub const CREATIVE_TAB_TRANSLATION_KEY: &str = "item_group.aeinfinitybooster.tab";

/// Data-pack overlay key for the conditional `infinity_card` recipe (`Hooks::data_pack_files`).
pub const INFINITY_CARD_RECIPE_KEY: &str = "recipe/aeinfinitybooster:infinity_card";

/// Data-pack overlay key for the conditional `infinity_card` unlock advancement.
pub const INFINITY_CARD_ADVANCEMENT_KEY: &str =
    "advancement/aeinfinitybooster:recipes/misc/infinity_card";

/// Common config filename relative to `config/` (matches NeoForge `ModConfig.Type.COMMON` default).
pub const CONFIG_FILE: &str = "aeinfinitybooster-common.toml";

/// Default `general.infinityCardDrain` config value (power drained per tick).
pub const DEFAULT_INFINITY_CARD_DRAIN: i32 = 50;

/// Default `general.dimensionCardDrain` config value (power drained per tick).
pub const DEFAULT_DIMENSION_CARD_DRAIN: i32 = 100;

/// Minimum allowed value for drain config entries (`defineInRange(..., 0, Integer.MAX_VALUE)`).
pub const MIN_CARD_DRAIN: i32 = 0;

/// Maximum allowed value for drain config entries (`defineInRange(..., 0, Integer.MAX_VALUE)`).
pub const MAX_CARD_DRAIN: i32 = i32::MAX;

/// AE2 menu range sentinel for infinite wireless range (`Long.MAX_VALUE` in `MixinWirelessMenu`).
pub const INFINITE_RANGE: i64 = i64::MAX;

/// AE2 menu drain fixed-point scale factor (`100L * config.get()` in `MixinWirelessMenu`).
pub const DRAIN_SCALE: i64 = 100;

/// `AccessPointSignal(distance, drain)` returned for an Infinity Card in the same dimension.
pub const INFINITY_SIGNAL_DISTANCE: f64 = 256.0;
pub const INFINITY_SIGNAL_DRAIN: f64 = 256.0;

/// `AccessPointSignal(distance, drain)` returned for a Dimension Card in any dimension.
pub const DIMENSION_SIGNAL_DISTANCE: f64 = 1024.0;
pub const DIMENSION_SIGNAL_DRAIN: f64 = 1024.0;

/// Translation key for the Dimension Card's warning tooltip.
pub const DIMENSION_CARD_TOOLTIP_KEY: &str = "item.aeinfinitybooster.dimension_card.tooltip";

/// Default English tooltip text for the Dimension Card.
pub const DIMENSION_CARD_TOOLTIP_FALLBACK: &str = "Does not provide chunk loading capabilities.";

/// Hex RGB color matching vanilla `ChatFormatting.DARK_GRAY`.
pub const DARK_GRAY_COLOR: &str = "dark_gray";

/// Packed ARGB color matching vanilla `ChatFormatting.DARK_GRAY` (`0xFF555555`).
pub const DARK_GRAY_ARGB: u32 = 0xFF55_5555;

/// Vanilla shaped recipe specification for `aeinfinitybooster:infinity_card`.
/// Requires `ae2:wireless_booster` to be present in the item registry.
pub const INFINITY_CARD_RECIPE_PATTERN: [&str; 3] = ["ERE", "RSR", "NNN"];

/// Vanilla shaped recipe specification for `aeinfinitybooster:dimension_card`.
/// Self-contained once `aeinfinitybooster:infinity_card` is registered.
pub const DIMENSION_CARD_RECIPE_PATTERN: [&str; 3] = ["RNR", "NEN", "RNR"];

/// Validate a Horizon identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Items recognized by AEInfinityBooster's wireless access point filter and signal logic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    /// `aeinfinitybooster:infinity_card`
    InfinityCard,
    /// `aeinfinitybooster:dimension_card`
    DimensionCard,
    /// `ae2:wireless_booster`
    WirelessBooster,
    /// Any other item ID.
    Other,
}

impl CardKind {
    /// Classify an item ID, normalizing bare names in `aeinfinitybooster:` when matched by shortcut.
    pub fn from_item_id(id: &str) -> Self {
        match id.trim() {
            INFINITY_CARD_ID | "infinity_card" => Self::InfinityCard,
            DIMENSION_CARD_ID | "dimension_card" => Self::DimensionCard,
            AE2_WIRELESS_BOOSTER_ID | "wireless_booster" => Self::WirelessBooster,
            _ => Self::Other,
        }
    }

    /// Canonical registry ID, or `None` for [`CardKind::Other`].
    pub fn canonical_id(self) -> Option<&'static str> {
        match self {
            Self::InfinityCard => Some(INFINITY_CARD_ID),
            Self::DimensionCard => Some(DIMENSION_CARD_ID),
            Self::WirelessBooster => Some(AE2_WIRELESS_BOOSTER_ID),
            Self::Other => None,
        }
    }

    /// Whether the item displays the enchantment glint (`DimensionCard.isFoil -> true`).
    pub fn is_foil(self) -> bool {
        matches!(self, Self::DimensionCard)
    }

    /// Whether the item belongs to AEInfinityBooster itself (accepted by `MixinRestrictedInputSlot`).
    pub fn is_restricted_slot_override(self) -> bool {
        matches!(self, Self::InfinityCard | Self::DimensionCard)
    }

    /// Whether AE2's `WirelessAccessPointBlockEntity` inventory filter accepts the item
    /// (models `MixinWirelessBlockEntity$1.allowInsert`).
    pub fn is_wap_filter_allowed(self) -> bool {
        matches!(
            self,
            Self::WirelessBooster | Self::InfinityCard | Self::DimensionCard
        )
    }

    /// Whether the item grants infinite range in `MixinWirelessMenu.broadcastChanges`.
    pub fn grants_infinite_range(self) -> bool {
        matches!(self, Self::InfinityCard | Self::DimensionCard)
    }
}

/// Models `AEInfinityBoosterConfig` (`[general]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoosterConfig {
    /// Power drained per tick by an Infinity Card (`general.infinityCardDrain`).
    pub infinity_card_drain: i32,
    /// Power drained per tick by a Dimension Card (`general.dimensionCardDrain`).
    pub dimension_card_drain: i32,
}

impl Default for BoosterConfig {
    fn default() -> Self {
        Self {
            infinity_card_drain: DEFAULT_INFINITY_CARD_DRAIN,
            dimension_card_drain: DEFAULT_DIMENSION_CARD_DRAIN,
        }
    }
}

impl BoosterConfig {
    /// Construct a config with values clamped to `[0, i32::MAX]`.
    pub fn new(infinity_card_drain: i32, dimension_card_drain: i32) -> Self {
        Self {
            infinity_card_drain: infinity_card_drain.clamp(MIN_CARD_DRAIN, MAX_CARD_DRAIN),
            dimension_card_drain: dimension_card_drain.clamp(MIN_CARD_DRAIN, MAX_CARD_DRAIN),
        }
    }

    /// Render the default TOML written to `config/aeinfinitybooster-common.toml`.
    pub fn default_toml() -> String {
        format!(
            "# General settings for AEInfinityBooster\n\
             [general]\n\
             # The amount of power the Dimension Card drains per tick (0..2147483647)\n\
             dimensionCardDrain = {DEFAULT_DIMENSION_CARD_DRAIN}\n\
             # The amount of power the Infinity Card drains per tick (0..2147483647)\n\
             infinityCardDrain = {DEFAULT_INFINITY_CARD_DRAIN}\n"
        )
    }

    /// Parse `[general]` drain values from TOML text, keeping defaults for missing or invalid keys.
    ///
    /// Returns `(parsed_config, warnings)`. Never panics on malformed input.
    pub fn parse_toml(text: &str) -> (Self, Vec<String>) {
        let mut cfg = Self::default();
        let mut warnings = Vec::new();
        let mut section = String::new();

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let stripped = strip_toml_comment(raw_line).trim();
            if stripped.is_empty() {
                continue;
            }
            if stripped.starts_with('[') && stripped.ends_with(']') {
                section = stripped[1..stripped.len() - 1].trim().to_ascii_lowercase();
                continue;
            }
            if !section.is_empty() && section != "general" {
                continue;
            }
            let Some((raw_key, raw_val)) = stripped.split_once('=') else {
                warnings.push(format!("line {line_no}: expected key = value"));
                continue;
            };
            let key = raw_key.trim();
            let val = raw_val.trim();
            match key {
                "dimensionCardDrain" => match parse_clamped_drain(val) {
                    Ok((v, clamped)) => {
                        cfg.dimension_card_drain = v;
                        if clamped {
                            warnings.push(format!(
                                "line {line_no}: dimensionCardDrain clamped to {v}"
                            ));
                        }
                    }
                    Err(msg) => warnings.push(format!("line {line_no}: dimensionCardDrain: {msg}")),
                },
                "infinityCardDrain" => match parse_clamped_drain(val) {
                    Ok((v, clamped)) => {
                        cfg.infinity_card_drain = v;
                        if clamped {
                            warnings.push(format!(
                                "line {line_no}: infinityCardDrain clamped to {v}"
                            ));
                        }
                    }
                    Err(msg) => warnings.push(format!("line {line_no}: infinityCardDrain: {msg}")),
                },
                other => warnings.push(format!("line {line_no}: ignoring unknown key '{other}'")),
            }
        }

        (cfg, warnings)
    }

    /// Returns the AE2 menu drain value (`100L * config`) for a card, if overridden by this mod.
    pub fn scaled_drain(self, card: CardKind) -> Option<i64> {
        match card {
            CardKind::InfinityCard => Some(DRAIN_SCALE * i64::from(self.infinity_card_drain)),
            CardKind::DimensionCard => Some(DRAIN_SCALE * i64::from(self.dimension_card_drain)),
            CardKind::WirelessBooster | CardKind::Other => None,
        }
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_single && !in_double => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_clamped_drain(raw: &str) -> Result<(i32, bool), String> {
    let cleaned = raw.replace('_', "");
    let parsed: i128 = cleaned
        .parse()
        .map_err(|_| format!("expected integer, got '{raw}'"))?;
    if parsed < i128::from(MIN_CARD_DRAIN) {
        Ok((MIN_CARD_DRAIN, true))
    } else if parsed > i128::from(MAX_CARD_DRAIN) {
        Ok((MAX_CARD_DRAIN, true))
    } else {
        Ok((parsed as i32, false))
    }
}

/// Models AE2's `WirelessAccessPointBlockEntity` inventory filter (`MixinWirelessBlockEntity$1`)
/// and `RestrictedInputSlot.mayPlace` (`MixinRestrictedInputSlot`).
pub struct AccessPointFilter;

impl AccessPointFilter {
    /// Extraction from the wireless access point slot is always allowed.
    pub fn allow_extract(_slot: usize, _amount: i32) -> bool {
        true
    }

    /// Insertion accepts `ae2:wireless_booster`, `infinity_card`, and `dimension_card`.
    pub fn allow_insert(_slot: usize, item_id: &str) -> bool {
        CardKind::from_item_id(item_id).is_wap_filter_allowed()
    }

    /// `MixinRestrictedInputSlot.mayPlace` override: returns `Some(true)` for our cards,
    /// or `None` to defer to AE2's default slot predicate.
    pub fn may_place_override(item_id: &str) -> Option<bool> {
        CardKind::from_item_id(item_id)
            .is_restricted_slot_override()
            .then_some(true)
    }
}

/// Range and drain values written by `MixinWirelessMenu.broadcastChanges`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WirelessMenuStats {
    /// Wireless range (`i64::MAX` for infinite range).
    pub range: i64,
    /// Scaled AE2 power drain (`100 * drain_per_tick`).
    pub drain: i64,
}

/// Compute menu overrides for the item sitting in `boosterSlot`.
///
/// Returns `None` when the slot does not hold an AEInfinityBooster card (AE2 keeps its normal calculation).
pub fn compute_menu_stats(slot_item: CardKind, config: &BoosterConfig) -> Option<WirelessMenuStats> {
    if !slot_item.grants_infinite_range() {
        return None;
    }
    let drain = config.scaled_drain(slot_item)?;
    Some(WirelessMenuStats {
        range: INFINITE_RANGE,
        drain,
    })
}

/// Format range text matching `MixinWirelessAccessPointScreen.updateBeforeRender`.
///
/// - `range == i64::MAX` -> `"∞"`
/// - `range > 0` -> `range as f64 / 10.0` (e.g. `160` -> `"16"`, `165` -> `"16.5"`)
/// - `range <= 0` -> `""`
pub fn format_range_label(range: i64) -> String {
    if range == INFINITE_RANGE {
        return "∞".to_string();
    }
    if range > 0 {
        let blocks = range as f64 / 10.0;
        let whole = blocks.trunc();
        if (blocks - whole).abs() < f64::EPSILON {
            format!("{whole:.0}")
        } else {
            format!("{blocks:.1}")
        }
    } else {
        String::new()
    }
}

/// Format AE2's fixed-point power drain (`Platform.formatPowerLong(drain, true)` equivalent).
///
/// `drain` is scaled by `100` (so `5000` -> `"50 AE/t"`, `10000` -> `"100 AE/t"`, `150` -> `"1.5 AE/t"`).
pub fn format_power_drain(drain: i64) -> String {
    let whole = drain / DRAIN_SCALE;
    let frac = (drain % DRAIN_SCALE).abs();
    if frac == 0 {
        format!("{whole} AE/t")
    } else if frac % 10 == 0 {
        format!("{whole}.{} AE/t", frac / 10)
    } else {
        format!("{whole}.{frac:02} AE/t")
    }
}

/// Signal strength returned by `MixinWirelessTerminalMenuHost.testWap`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccessPointSignal {
    /// Reported signal distance (used by AE2 to decide connectivity).
    pub distance: f64,
    /// Reported power drain multiplier/value.
    pub drain: f64,
}

impl AccessPointSignal {
    /// Signal for a Dimension Card (works in any dimension).
    pub const DIMENSION: Self = Self {
        distance: DIMENSION_SIGNAL_DISTANCE,
        drain: DIMENSION_SIGNAL_DRAIN,
    };

    /// Signal for an Infinity Card (same dimension only).
    pub const INFINITY: Self = Self {
        distance: INFINITY_SIGNAL_DISTANCE,
        drain: INFINITY_SIGNAL_DRAIN,
    };
}

/// Snapshot of a Wireless Access Point block entity on an AE2 grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessPointSnapshot<'a> {
    /// Dimension ID of the access point (e.g. `"minecraft:overworld"`).
    pub dimension: &'a str,
    /// Registry ID of the item in slot 0 of the access point inventory.
    pub slot0_item: &'a str,
}

/// Evaluate `MixinWirelessTerminalMenuHost.lambda$testWap$0` for one grid machine (`machine`)
/// while testing connectivity against a target access point located in `tested_wap_dimension`.
///
/// Upstream bytecode semantics:
/// 1. If `machine`'s slot 0 holds `aeinfinitybooster:dimension_card`, return `(1024.0, 1024.0)`
///    regardless of player or access-point dimensions.
/// 2. Otherwise, check `player_dimension == tested_wap_dimension` (the *tested* `IWirelessAccessPoint`,
///    not necessarily `machine`'s dimension).
/// 3. If equal and `machine`'s slot 0 holds `aeinfinitybooster:infinity_card`, return `(256.0, 256.0)`.
pub fn evaluate_grid_machine_signal(
    player_dimension: &str,
    tested_wap_dimension: &str,
    machine: &AccessPointSnapshot<'_>,
) -> Option<AccessPointSignal> {
    match CardKind::from_item_id(machine.slot0_item) {
        CardKind::DimensionCard => Some(AccessPointSignal::DIMENSION),
        CardKind::InfinityCard if player_dimension == tested_wap_dimension => {
            Some(AccessPointSignal::INFINITY)
        }
        _ => None,
    }
}

/// Convenience wrapper when testing a single access point against itself
/// (`tested_wap_dimension == wap.dimension`).
pub fn evaluate_single_wap_signal(
    player_dimension: &str,
    wap: &AccessPointSnapshot<'_>,
) -> Option<AccessPointSignal> {
    evaluate_grid_machine_signal(player_dimension, wap.dimension, wap)
}

/// Evaluate the grid signal when testing an access point in `tested_wap_dimension`,
/// scanning every `WirelessAccessPointBlockEntity` on the same AE2 grid with deterministic
/// Dimension Card priority.
pub fn evaluate_wap_signal_for_tested_wap(
    player_dimension: &str,
    tested_wap_dimension: &str,
    grid_waps: &[AccessPointSnapshot<'_>],
) -> Option<AccessPointSignal> {
    let mut best: Option<AccessPointSignal> = None;
    for machine in grid_waps {
        match evaluate_grid_machine_signal(player_dimension, tested_wap_dimension, machine) {
            Some(sig) if sig == AccessPointSignal::DIMENSION => return Some(sig),
            Some(sig) => best = Some(sig),
            None => {}
        }
    }
    best
}

/// Reproduces the exact `Set.forEach` overwrite order of the upstream Java bytecode in
/// `MixinWirelessTerminalMenuHost.testWap` for a tested access point in `tested_wap_dimension`,
/// where a later `INFINITY_CARD` on the grid can overwrite an earlier `DIMENSION_CARD`'s
/// `cir.setReturnValue(...)` when `player_dimension == tested_wap_dimension`.
pub fn evaluate_wap_signal_for_tested_wap_upstream_order(
    player_dimension: &str,
    tested_wap_dimension: &str,
    grid_waps: &[AccessPointSnapshot<'_>],
) -> Option<AccessPointSignal> {
    let mut result = None;
    for machine in grid_waps {
        if let Some(sig) =
            evaluate_grid_machine_signal(player_dimension, tested_wap_dimension, machine)
        {
            result = Some(sig);
        }
    }
    result
}

/// Evaluate the grid signal when testing an access point assumed to be in `waps[0]`'s dimension
/// (or empty if `waps` is empty), with deterministic Dimension Card priority.
pub fn evaluate_wap_signal(
    player_dimension: &str,
    waps: &[AccessPointSnapshot<'_>],
) -> Option<AccessPointSignal> {
    let tested_dim = waps.first()?.dimension;
    evaluate_wap_signal_for_tested_wap(player_dimension, tested_dim, waps)
}

/// Reproduces the exact upstream `Set.forEach` overwrite order assuming `waps[0]` is the tested WAP.
pub fn evaluate_wap_signal_upstream_foreach_order(
    player_dimension: &str,
    waps: &[AccessPointSnapshot<'_>],
) -> Option<AccessPointSignal> {
    let tested_dim = waps.first()?.dimension;
    evaluate_wap_signal_for_tested_wap_upstream_order(player_dimension, tested_dim, waps)
}

/// Clean-room MC 26.4.1 JSON for `data/aeinfinitybooster/recipe/infinity_card.json`
/// (pattern `ERE`/`RSR`/`NNN`, requiring `ae2:wireless_booster`).
pub fn infinity_card_recipe_json() -> String {
    format!(
        r#"{{
  "type": "minecraft:crafting_shaped",
  "category": "misc",
  "key": {{
    "E": "minecraft:ender_eye",
    "N": "minecraft:netherite_ingot",
    "R": "{AE2_WIRELESS_BOOSTER_ID}",
    "S": "minecraft:nether_star"
  }},
  "pattern": [
    "ERE",
    "RSR",
    "NNN"
  ],
  "result": {{
    "count": 1,
    "id": "{INFINITY_CARD_ID}"
  }}
}}
"#
    )
}

/// Clean-room MC 26.4.1 JSON for
/// `data/aeinfinitybooster/advancement/recipes/misc/infinity_card.json`.
pub fn infinity_card_advancement_json() -> String {
    format!(
        r#"{{
  "parent": "minecraft:recipes/root",
  "criteria": {{
    "has_item": {{
      "conditions": {{
        "items": [
          {{
            "items": "minecraft:netherite_ingot"
          }}
        ]
      }},
      "trigger": "minecraft:inventory_changed"
    }},
    "has_the_recipe": {{
      "conditions": {{
        "recipe": "{INFINITY_CARD_ID}"
      }},
      "trigger": "minecraft:recipe_unlocked"
    }}
  }},
  "requirements": [
    [
      "has_the_recipe",
      "has_item"
    ]
  ],
  "rewards": {{
    "recipes": [
      "{INFINITY_CARD_ID}"
    ]
  }}
}}
"#
    )
}

/// Build the conditional data-pack overlay files emitted when AE2 (`ae2` mod or
/// `ae2:wireless_booster` item) is available.
pub fn conditional_data_pack_files(ae2_available: bool) -> Vec<(String, Vec<u8>)> {
    if !ae2_available {
        return Vec::new();
    }
    vec![
        (
            INFINITY_CARD_RECIPE_KEY.to_string(),
            infinity_card_recipe_json().into_bytes(),
        ),
        (
            INFINITY_CARD_ADVANCEMENT_KEY.to_string(),
            infinity_card_advancement_json().into_bytes(),
        ),
    ]
}

/// Format a concise status report for `/aeinfinitybooster status`.
pub fn format_status_report(
    config: &BoosterConfig,
    ae2_loaded: bool,
    config_warnings: usize,
) -> String {
    let inf_scaled = config.scaled_drain(CardKind::InfinityCard).unwrap_or(0);
    let dim_scaled = config.scaled_drain(CardKind::DimensionCard).unwrap_or(0);
    format!(
        "[AEInfinityBooster] items=[{INFINITY_CARD_ID}, {DIMENSION_CARD_ID}] \
         stack={CARD_MAX_STACK_SIZE} \
         infinityCardDrain={} ({}) dimensionCardDrain={} ({}) range={} \
         ae2_loaded={ae2_loaded} config={CONFIG_FILE} warnings={config_warnings}",
        config.infinity_card_drain,
        format_power_drain(inf_scaled),
        config.dimension_card_drain,
        format_power_drain(dim_scaled),
        format_range_label(INFINITE_RANGE),
    )
}

/// Format a card check report for `/aeinfinitybooster check <item>`.
pub fn format_card_check(item_id: &str, config: &BoosterConfig) -> String {
    let kind = CardKind::from_item_id(item_id);
    let allowed = AccessPointFilter::allow_insert(0, item_id);
    let slot_override = AccessPointFilter::may_place_override(item_id);
    match compute_menu_stats(kind, config) {
        Some(stats) => format!(
            "[AEInfinityBooster] item={item_id} kind={kind:?} wap_allowed={allowed} \
             restricted_override={slot_override:?} stack={CARD_MAX_STACK_SIZE} foil={} range={} drain={} (raw={})",
            kind.is_foil(),
            format_range_label(stats.range),
            format_power_drain(stats.drain),
            stats.drain,
        ),
        None => format!(
            "[AEInfinityBooster] item={item_id} kind={kind:?} wap_allowed={allowed} \
             restricted_override={slot_override:?} foil={} range=ae2_default drain=ae2_default",
            kind.is_foil(),
        ),
    }
}

/// Format a signal evaluation report for `/aeinfinitybooster signal <mode> <card>`.
pub fn format_signal_check(mode: &str, card_id: &str) -> Result<String, String> {
    let (player_dim, tested_wap_dim, grid_card_dim) = match mode.trim().to_ascii_lowercase().as_str()
    {
        "same" => (
            "minecraft:overworld",
            "minecraft:overworld",
            "minecraft:overworld",
        ),
        "other" | "cross" => (
            "minecraft:the_nether",
            "minecraft:overworld",
            "minecraft:overworld",
        ),
        "remote_card" => (
            "minecraft:overworld",
            "minecraft:overworld",
            "minecraft:the_nether",
        ),
        other => {
            return Err(format!(
                "[AEInfinityBooster] unknown mode '{other}'; expected 'same', 'other', or 'remote_card'"
            ));
        }
    };
    let machine = AccessPointSnapshot {
        dimension: grid_card_dim,
        slot0_item: card_id,
    };
    match evaluate_grid_machine_signal(player_dim, tested_wap_dim, &machine) {
        Some(sig) => Ok(format!(
            "[AEInfinityBooster] signal mode={mode} (player={player_dim} wap={tested_wap_dim} card_wap={grid_card_dim}) \
             card={card_id} result=connected distance={} drain={}",
            sig.distance, sig.drain
        )),
        None => Ok(format!(
            "[AEInfinityBooster] signal mode={mode} (player={player_dim} wap={tested_wap_dim} card_wap={grid_card_dim}) \
             card={card_id} result=none"
        )),
    }
}
