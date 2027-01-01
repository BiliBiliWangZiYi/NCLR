//! Pure domain rules for Dyenamics (`dyenamics`).
//!
//! Zero Horizon types; thoroughly unit-tested in `tests/logic`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "dyenamics";

/// All 16 vanilla dye colors with exact diffuse RGB, firework RGB, and numeric id (0..=15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VanillaDyeSpec {
    /// Vanilla DyeColor id (0..=15).
    pub id: u8,
    /// Lowercase serialized name (e.g. `"orange"`).
    pub name: &'static str,
    /// Diffuse armor/wool tint RGB (0xRRGGBB).
    pub rgb: u32,
    /// Firework burst RGB (0xRRGGBB).
    pub firework_rgb: u32,
}

/// Vanilla dye table matching `DyenamicDyeColor.java` / `net.minecraft.world.item.DyeColor`.
pub const VANILLA_DYES: &[VanillaDyeSpec] = &[
    VanillaDyeSpec { id: 0, name: "white", rgb: 16_383_998, firework_rgb: 15_790_320 },
    VanillaDyeSpec { id: 1, name: "orange", rgb: 16_351_261, firework_rgb: 15_435_844 },
    VanillaDyeSpec { id: 2, name: "magenta", rgb: 13_061_821, firework_rgb: 12_801_229 },
    VanillaDyeSpec { id: 3, name: "light_blue", rgb: 3_847_130, firework_rgb: 6_719_955 },
    VanillaDyeSpec { id: 4, name: "yellow", rgb: 16_701_501, firework_rgb: 14_602_026 },
    VanillaDyeSpec { id: 5, name: "lime", rgb: 8_439_583, firework_rgb: 4_312_372 },
    VanillaDyeSpec { id: 6, name: "pink", rgb: 15_961_002, firework_rgb: 14_188_952 },
    VanillaDyeSpec { id: 7, name: "gray", rgb: 4_673_362, firework_rgb: 4_408_131 },
    VanillaDyeSpec { id: 8, name: "light_gray", rgb: 10_329_495, firework_rgb: 11_250_603 },
    VanillaDyeSpec { id: 9, name: "cyan", rgb: 1_481_884, firework_rgb: 2_651_799 },
    VanillaDyeSpec { id: 10, name: "purple", rgb: 8_991_416, firework_rgb: 8_073_150 },
    VanillaDyeSpec { id: 11, name: "blue", rgb: 3_949_738, firework_rgb: 2_437_522 },
    VanillaDyeSpec { id: 12, name: "brown", rgb: 8_606_770, firework_rgb: 5_320_730 },
    VanillaDyeSpec { id: 13, name: "green", rgb: 6_192_150, firework_rgb: 3_887_386 },
    VanillaDyeSpec { id: 14, name: "red", rgb: 11_546_150, firework_rgb: 11_743_532 },
    VanillaDyeSpec { id: 15, name: "black", rgb: 1_908_001, firework_rgb: 1_973_019 },
];

/// Metadata for one of the 18 custom Dyenamics dye colors (ids 16..=33).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DyenamicColorSpec {
    /// Upstream numeric id (16..=33).
    pub id: u8,
    /// Lowercase serialized name (e.g. `"peach"`).
    pub name: &'static str,
    /// Primary dye/armor RGB value (0xRRGGBB).
    pub rgb: u32,
    /// Firework burst RGB value (0xRRGGBB).
    pub firework_rgb: u32,
    /// Sign/UI text RGB value (0xRRGGBB).
    pub text_rgb: u32,
    /// Block light emission (0 for most colors; 15 fluorescent, 8 cherenkov).
    pub light_value: u8,
    /// Closest vanilla `DyeColor` id (0..=15).
    pub analogue_id: u8,
    /// Closest vanilla `DyeColor` name.
    pub analogue_name: &'static str,
}

/// All 18 custom Dyenamics colors in exact upstream `DyenamicDyeColor` order.
pub const DYENAMIC_COLORS: &[DyenamicColorSpec] = &[
    DyenamicColorSpec {
        id: 16, name: "peach", rgb: 12_556_403, firework_rgb: 12_556_403,
        text_rgb: 11_570_292, light_value: 0, analogue_id: 1, analogue_name: "orange",
    },
    DyenamicColorSpec {
        id: 17, name: "aquamarine", rgb: 2_915_711, firework_rgb: 2_915_711,
        text_rgb: 2_717_304, light_value: 0, analogue_id: 9, analogue_name: "cyan",
    },
    DyenamicColorSpec {
        id: 18, name: "fluorescent", rgb: 15_657_398, firework_rgb: 15_657_398,
        text_rgb: 16_117_951, light_value: 15, analogue_id: 4, analogue_name: "yellow",
    },
    DyenamicColorSpec {
        id: 19, name: "mint", rgb: 9_038_008, firework_rgb: 9_038_008,
        text_rgb: 7_917_475, light_value: 0, analogue_id: 5, analogue_name: "lime",
    },
    DyenamicColorSpec {
        id: 20, name: "maroon", rgb: 9_502_720, firework_rgb: 9_502_720,
        text_rgb: 9_502_720, light_value: 0, analogue_id: 14, analogue_name: "red",
    },
    DyenamicColorSpec {
        id: 21, name: "bubblegum", rgb: 16_216_518, firework_rgb: 16_216_518,
        text_rgb: 14_574_769, light_value: 0, analogue_id: 6, analogue_name: "pink",
    },
    DyenamicColorSpec {
        id: 22, name: "lavender", rgb: 14_522_879, firework_rgb: 14_522_879,
        text_rgb: 13_339_371, light_value: 0, analogue_id: 2, analogue_name: "magenta",
    },
    DyenamicColorSpec {
        id: 23, name: "persimmon", rgb: 13_779_225, firework_rgb: 13_779_225,
        text_rgb: 12_203_795, light_value: 0, analogue_id: 1, analogue_name: "orange",
    },
    DyenamicColorSpec {
        id: 24, name: "cherenkov", rgb: 104_655, firework_rgb: 104_655,
        text_rgb: 35_002, light_value: 8, analogue_id: 3, analogue_name: "light_blue",
    },
    DyenamicColorSpec {
        id: 25, name: "amber", rgb: 13_857_561, firework_rgb: 13_857_561,
        text_rgb: 12_801_806, light_value: 0, analogue_id: 1, analogue_name: "orange",
    },
    DyenamicColorSpec {
        id: 26, name: "honey", rgb: 16_757_830, firework_rgb: 16_757_830,
        text_rgb: 16_754_768, light_value: 0, analogue_id: 4, analogue_name: "yellow",
    },
    DyenamicColorSpec {
        id: 27, name: "ultramarine", rgb: 5_655_039, firework_rgb: 5_655_039,
        text_rgb: 3_944_959, light_value: 0, analogue_id: 11, analogue_name: "blue",
    },
    DyenamicColorSpec {
        id: 28, name: "spring_green", rgb: 12_844_953, firework_rgb: 12_844_953,
        text_rgb: 9_437_081, light_value: 0, analogue_id: 5, analogue_name: "lime",
    },
    DyenamicColorSpec {
        id: 29, name: "rose", rgb: 16_722_021, firework_rgb: 16_722_021,
        text_rgb: 14_231_653, light_value: 0, analogue_id: 14, analogue_name: "red",
    },
    DyenamicColorSpec {
        id: 30, name: "navy", rgb: 1_845_361, firework_rgb: 1_845_361,
        text_rgb: 1_187_691, light_value: 0, analogue_id: 11, analogue_name: "blue",
    },
    DyenamicColorSpec {
        id: 31, name: "icy_blue", rgb: 10_414_847, firework_rgb: 10_414_847,
        text_rgb: 7_855_103, light_value: 0, analogue_id: 11, analogue_name: "blue",
    },
    DyenamicColorSpec {
        id: 32, name: "wine", rgb: 7_478_875, firework_rgb: 7_478_875,
        text_rgb: 7_018_338, light_value: 0, analogue_id: 10, analogue_name: "purple",
    },
    DyenamicColorSpec {
        id: 33, name: "conifer", rgb: 12_245_589, firework_rgb: 12_245_589,
        text_rgb: 11_061_816, light_value: 0, analogue_id: 5, analogue_name: "lime",
    },
];

/// All 15 block suffixes registered per color (18 * 15 = 270 blocks).
pub const BLOCK_SUFFIXES: &[&str] = &[
    "banner",
    "wall_banner",
    "bed",
    "candle",
    "candle_cake",
    "carpet",
    "concrete",
    "concrete_powder",
    "glazed_terracotta",
    "rockwool",
    "shulker_box",
    "stained_glass",
    "stained_glass_pane",
    "terracotta",
    "wool",
];

/// All 14 item suffixes registered per color (18 * 14 = 252 items).
pub const ITEM_SUFFIXES: &[&str] = &[
    "banner",
    "bed",
    "candle",
    "carpet",
    "concrete",
    "concrete_powder",
    "dye",
    "glazed_terracotta",
    "rockwool",
    "shulker_box",
    "stained_glass",
    "stained_glass_pane",
    "terracotta",
    "wool",
];

/// Validate a lowercase namespaced or bare id string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Look up a custom color by name (e.g. `"peach"`, `"dyenamics:peach"`, or `"minecraft:peach"`
/// after Horizon's `<color:id>` command parser canonicalizes bare tokens).
pub fn color_by_name(name: &str) -> Option<&'static DyenamicColorSpec> {
    let bare = name
        .strip_prefix("dyenamics:")
        .or_else(|| name.strip_prefix("minecraft:"))
        .unwrap_or(name);
    DYENAMIC_COLORS.iter().find(|c| c.name == bare)
}

/// Look up a custom color by numeric id (16..=33).
pub fn color_by_id(id: u8) -> Option<&'static DyenamicColorSpec> {
    DYENAMIC_COLORS.iter().find(|c| c.id == id)
}

/// Look up a custom color from a dye item id (`"dyenamics:<color>_dye"`).
pub fn color_from_dye_item(item_id: &str) -> Option<&'static DyenamicColorSpec> {
    let rest = item_id.strip_prefix("dyenamics:")?.strip_suffix("_dye")?;
    color_by_name(rest)
}

/// Look up a custom color from a banner item id (`"dyenamics:<color>_banner"`).
pub fn color_from_banner_item(item_id: &str) -> Option<&'static DyenamicColorSpec> {
    let rest = item_id.strip_prefix("dyenamics:")?.strip_suffix("_banner")?;
    color_by_name(rest)
}

/// Look up a custom color from a candle item id (`"dyenamics:<color>_candle"`).
pub fn color_from_candle_item(item_id: &str) -> Option<&'static DyenamicColorSpec> {
    let rest = item_id.strip_prefix("dyenamics:")?.strip_suffix("_candle")?;
    color_by_name(rest)
}

/// Look up a custom color from a concrete powder block id (`"dyenamics:<color>_concrete_powder"`).
pub fn color_from_concrete_powder(block_id: &str) -> Option<&'static DyenamicColorSpec> {
    let rest = block_id
        .strip_prefix("dyenamics:")?
        .strip_suffix("_concrete_powder")?;
    color_by_name(rest)
}

/// Look up a custom color from a stained glass block or pane id
/// (`"dyenamics:<color>_stained_glass"` or `"dyenamics:<color>_stained_glass_pane"`).
pub fn color_from_stained_glass(block_id: &str) -> Option<&'static DyenamicColorSpec> {
    let rest = block_id.strip_prefix("dyenamics:")?;
    let color = rest
        .strip_suffix("_stained_glass_pane")
        .or_else(|| rest.strip_suffix("_stained_glass"))?;
    color_by_name(color)
}

/// Compute light emission for a Dyenamic candle block matching `BlockInit` lambda 18:
/// `max(color_light, lit ? 3 * candles : 0)`.
pub fn candle_light_value(color_light: u8, candles: u8, lit: bool) -> u8 {
    let vanilla = if lit { candles.clamp(1, 4) * 3 } else { 0 };
    color_light.max(vanilla).min(15)
}

/// Compute light emission for a Dyenamic candle cake block matching `BlockInit` lambda 20:
/// `color_light > 0 ? color_light : (lit ? 3 : 0)`.
pub fn candle_cake_light_value(color_light: u8, lit: bool) -> u8 {
    if color_light > 0 {
        color_light.min(15)
    } else if lit {
        3
    } else {
        0
    }
}

/// Return the diffuse RGB for any vanilla or dyenamic dye item id.
pub fn dye_rgb_for_item(item_id: &str) -> Option<u32> {
    if let Some(c) = color_from_dye_item(item_id) {
        return Some(c.rgb);
    }
    let rest = item_id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    VANILLA_DYES.iter().find(|v| v.name == rest).map(|v| v.rgb)
}

/// Return the firework burst RGB for any vanilla or dyenamic dye item id.
pub fn firework_rgb_for_dye_item(item_id: &str) -> Option<u32> {
    if let Some(c) = color_from_dye_item(item_id) {
        return Some(c.firework_rgb);
    }
    let rest = item_id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    VANILLA_DYES
        .iter()
        .find(|v| v.name == rest)
        .map(|v| v.firework_rgb)
}

/// Exact port of `ColorUtil.dyeArmor` RGB mixing formula.
///
/// Averages R, G, B and scales so the maximum channel equals the average per-item max channel.
/// Returns `None` when no colors were provided.
pub fn mix_dye_colors(existing_rgb: Option<u32>, dye_rgbs: &[u32]) -> Option<u32> {
    let mut sum_r: u32 = 0;
    let mut sum_g: u32 = 0;
    let mut sum_b: u32 = 0;
    let mut sum_max: u32 = 0;
    let mut count: u32 = 0;

    if let Some(rgb) = existing_rgb {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        sum_max += r.max(g).max(b);
        sum_r += r;
        sum_g += g;
        sum_b += b;
        count += 1;
    }

    for &rgb in dye_rgbs {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        sum_max += r.max(g).max(b);
        sum_r += r;
        sum_g += g;
        sum_b += b;
        count += 1;
    }

    if count == 0 {
        return None;
    }

    let avg_r = sum_r / count;
    let avg_g = sum_g / count;
    let avg_b = sum_b / count;
    let avg_max = sum_max as f32 / count as f32;
    let max_avg = avg_r.max(avg_g).max(avg_b) as f32;

    let (r, g, b) = if max_avg == 0.0 {
        (0, 0, 0)
    } else {
        (
            ((avg_r as f32) * avg_max / max_avg) as u32,
            ((avg_g as f32) * avg_max / max_avg) as u32,
            ((avg_b as f32) * avg_max / max_avg) as u32,
        )
    };

    Some((r.min(255) << 16) | (g.min(255) << 8) | b.min(255))
}

/// Whether `item_id` is any vanilla or dyenamic shulker box.
pub fn is_shulker_box_id(item_id: &str) -> bool {
    if item_id == "minecraft:shulker_box" {
        return true;
    }
    if let Some(rest) = item_id.strip_prefix("minecraft:").and_then(|s| s.strip_suffix("_shulker_box")) {
        return VANILLA_DYES.iter().any(|v| v.name == rest);
    }
    if let Some(rest) = item_id.strip_prefix("dyenamics:").and_then(|s| s.strip_suffix("_shulker_box")) {
        return color_by_name(rest).is_some();
    }
    false
}

/// Determine the resulting colored shulker box from a crafting grid of item ids.
/// Matches `DyenamicShulkerBoxColoringRecipe`: exactly one shulker box and exactly one Dyenamics dye.
pub fn match_shulker_coloring<'a>(cells: &[Option<&'a str>]) -> Option<(usize, &'static DyenamicColorSpec)> {
    let mut shulker_idx: Option<usize> = None;
    let mut dye: Option<&'static DyenamicColorSpec> = None;

    for (idx, cell) in cells.iter().enumerate() {
        let Some(id) = cell else { continue };
        if is_shulker_box_id(id) {
            if shulker_idx.is_some() {
                return None;
            }
            shulker_idx = Some(idx);
        } else if let Some(c) = color_from_dye_item(id) {
            if dye.is_some() {
                return None;
            }
            dye = Some(c);
        } else {
            return None;
        }
    }

    Some((shulker_idx?, dye?))
}

/// Map a firework shape modifier item id to its `FireworkExplosion.Shape` serialized name.
pub fn firework_shape_for_item(item_id: &str) -> Option<&'static str> {
    match item_id {
        "minecraft:fire_charge" => Some("large_ball"),
        "minecraft:feather" => Some("burst"),
        "minecraft:gold_nugget" => Some("star"),
        "minecraft:skeleton_skull"
        | "minecraft:wither_skeleton_skull"
        | "minecraft:player_head"
        | "minecraft:zombie_head"
        | "minecraft:creeper_head"
        | "minecraft:piglin_head"
        | "minecraft:dragon_head" => Some("creeper"),
        _ => None,
    }
}

/// Decoded crafting result for `DyenamicFireworkStarRecipe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FireworkStarPlan {
    pub shape: &'static str,
    pub colors: Vec<i32>,
    pub has_twinkle: bool,
    pub has_trail: bool,
}

/// Match `DyenamicFireworkStarRecipe`: requires gunpowder + >=1 dye (with at least one dyenamic dye
/// so we don't fight vanilla's firework_star recipe for vanilla-only dyes), plus at most one shape
/// modifier, one glowstone dust (twinkle), and one diamond (trail).
pub fn match_firework_star(cells: &[Option<&str>]) -> Option<FireworkStarPlan> {
    let mut has_gunpowder = false;
    let mut has_shape = false;
    let mut has_twinkle = false;
    let mut has_trail = false;
    let mut has_dyenamic_dye = false;
    let mut shape = "small_ball";
    let mut colors = Vec::new();

    for cell in cells {
        let Some(id) = cell else { continue };
        if let Some(s) = firework_shape_for_item(id) {
            if has_shape {
                return None;
            }
            has_shape = true;
            shape = s;
        } else if *id == "minecraft:glowstone_dust" {
            if has_twinkle {
                return None;
            }
            has_twinkle = true;
        } else if *id == "minecraft:diamond" {
            if has_trail {
                return None;
            }
            has_trail = true;
        } else if *id == "minecraft:gunpowder" {
            if has_gunpowder {
                return None;
            }
            has_gunpowder = true;
        } else if let Some(rgb) = firework_rgb_for_dye_item(id) {
            if color_from_dye_item(id).is_some() {
                has_dyenamic_dye = true;
            }
            colors.push(rgb as i32);
        } else {
            return None;
        }
    }

    if has_gunpowder && has_dyenamic_dye && !colors.is_empty() {
        Some(FireworkStarPlan {
            shape,
            colors,
            has_twinkle,
            has_trail,
        })
    } else {
        None
    }
}

/// Concrete solidification target for a dyenamic concrete powder block id.
pub fn concrete_solidify_target(block_id: &str) -> Option<String> {
    color_from_concrete_powder(block_id).map(|c| format!("dyenamics:{}_concrete", c.name))
}

/// Candle-cake placement target for a dyenamic candle item id.
pub fn candle_cake_target(candle_item_id: &str) -> Option<String> {
    color_from_candle_item(candle_item_id).map(|c| format!("dyenamics:{}_candle_cake[lit=false]", c.name))
}

/// Compute the lowered water cauldron block state string for a given current level (1..=3).
pub fn lowered_water_cauldron_state(level: i32) -> Option<String> {
    match level {
        3 => Some("minecraft:water_cauldron[level=2]".to_string()),
        2 => Some("minecraft:water_cauldron[level=1]".to_string()),
        1 => Some("minecraft:cauldron".to_string()),
        _ => None,
    }
}

/// Sheep/wolf/cat dye outcome when using a Dyenamics dye on an entity whose current vanilla color
/// id is `current_color_id`. Returns the target analogue color id if different.
pub fn entity_dye_analogue_change(current_color_id: i32, dye: &DyenamicColorSpec) -> Option<u8> {
    let target = dye.analogue_id;
    if current_color_id == i32::from(target) {
        None
    } else {
        Some(target)
    }
}

/// Deterministic offspring color selector matching `DyenamicSheep.getDyeColorMixFromParents`.
pub fn breed_color_pick(parent_a: u8, parent_b: u8, pick_first: bool) -> u8 {
    if pick_first {
        parent_a
    } else {
        parent_b
    }
}

/// Format the concise palette list for `/dyenamics colors`.
pub fn format_color_list() -> String {
    let names: Vec<&str> = DYENAMIC_COLORS.iter().map(|c| c.name).collect();
    format!("Dyenamics ({} colors): {}", names.len(), names.join(", "))
}

/// Format detailed info for one color for `/dyenamics info <color>`.
pub fn format_color_info(color: &DyenamicColorSpec) -> String {
    let light = if color.light_value > 0 {
        format!(", light={}", color.light_value)
    } else {
        String::new()
    };
    format!(
        "dyenamics:{} (id={}, rgb=#{:06X}, analogue={}{})",
        color.name, color.id, color.rgb, color.analogue_name, light
    )
}
