//! Pure domain rules for AllTheCompressed (zero Horizon types; unit-tested in `tests/logic`).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "allthecompressed";

/// Highest compression tier supported by AllTheCompressed (`9x`).
pub const MAX_TIER: u8 = 9;

/// Number of items combined per compression tier (`3x3` crafting grid).
pub const BLOCKS_PER_TIER: u64 = 9;

/// Standalone base blocks added directly by `ModRegistry` (plain `Block`, no quantity tooltip).
pub const BASE_BLOCKS: &[&str] = &["antimatter_block", "blaze_rod_block", "flint_block"];

/// Tooltip translation key matching `assets/allthecompressed/lang/en_us.json`.
pub const QUANTITY_TOOLTIP_KEY: &str = "tooltip.allthecompressed.quantity";

/// Parsed components of a compressed block id (`allthecompressed:<base>_<1..=9>x`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompressedRef<'a> {
    pub base: &'a str,
    pub tier: u8,
}

/// Returns true if `id` is a valid lowercase namespaced/path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Strip the `allthecompressed:` prefix if present, returning the path.
pub fn strip_mod_prefix(id: &str) -> Option<&str> {
    let path = id.strip_prefix("allthecompressed:")?;
    if path.is_empty() {
        return None;
    }
    Some(path)
}

/// Returns true if `id` names one of the three uncompressed base blocks.
pub fn is_base_block(id: &str) -> bool {
    let path = strip_mod_prefix(id).unwrap_or(id);
    BASE_BLOCKS.contains(&path)
}

/// Parse an `allthecompressed:<base>_<1..=9>x` identifier.
///
/// Rejects non-mod namespaces, missing prefixes, `0x`, tiers above `9x`, empty bases,
/// and base blocks without a compression suffix.
pub fn parse_compressed_id(id: &str) -> Option<CompressedRef<'_>> {
    let path = strip_mod_prefix(id)?;
    let bytes = path.as_bytes();
    if bytes.len() < 4 {
        return None;
    }
    let last = bytes.len();
    if bytes[last - 3] != b'_' || bytes[last - 1] != b'x' {
        return None;
    }
    let digit = bytes[last - 2];
    if !(b'1'..=b'9').contains(&digit) {
        return None;
    }
    let base = &path[..last - 3];
    if base.is_empty() || !is_valid_id(base) {
        return None;
    }
    Some(CompressedRef {
        base,
        tier: digit - b'0',
    })
}

/// Compute the total number of base blocks represented by `tier` (`9^tier`).
pub fn total_blocks(tier: u8) -> Option<u64> {
    if tier == 0 || tier > MAX_TIER {
        return None;
    }
    BLOCKS_PER_TIER.checked_pow(u32::from(tier))
}

/// Format an unsigned integer with ASCII comma thousands separators, matching Java's
/// US `NumberFormat.getInstance().format(...)`.
pub fn format_with_commas(value: u64) -> String {
    let raw = value.to_string();
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

/// Return the formatted quantity argument (`"9"`, `"81"`, ..., `"387,420,489"`) for a tier.
pub fn formatted_quantity(tier: u8) -> Option<String> {
    total_blocks(tier).map(format_with_commas)
}

/// Return the English tooltip line matching `OverlayBlock.appendHoverText`.
pub fn quantity_tooltip_en(tier: u8) -> Option<String> {
    formatted_quantity(tier).map(|q| format!("Total blocks: {q}"))
}

/// Return the exact furnace fuel burn time in ticks matching
/// `data/neoforge/data_maps/item/furnace_fuels.json`.
pub fn furnace_burn_time(id: &str) -> Option<i32> {
    let path = strip_mod_prefix(id)?;
    match path {
        "blaze_rod_block" => Some(24_000),
        "blaze_rod_block_1x" => Some(216_000),
        "blaze_rod_block_2x" => Some(1_944_000),
        "blaze_rod_block_3x" => Some(17_496_000),
        "blaze_rod_block_4x" => Some(157_464_000),
        "blaze_rod_block_5x" => Some(1_417_176_000),
        "coal_block_1x" => Some(144_000),
        "coal_block_2x" => Some(1_296_000),
        "coal_block_3x" => Some(11_664_000),
        "coal_block_4x" => Some(104_976_000),
        "coal_block_5x" => Some(944_784_000),
        _ => None,
    }
}

/// Return the next compressed tier id (`cobblestone_1x` -> `cobblestone_2x`), if any.
pub fn compress_step(id: &str) -> Option<String> {
    if is_base_block(id) {
        let path = strip_mod_prefix(id)?;
        return Some(format!("{MOD_ID}:{path}_1x"));
    }
    let parsed = parse_compressed_id(id)?;
    if parsed.tier >= MAX_TIER {
        return None;
    }
    Some(format!("{MOD_ID}:{}_{}x", parsed.base, parsed.tier + 1))
}

/// Return the previous tier id (`cobblestone_2x` -> `cobblestone_1x`,
/// `flint_block_1x` -> `allthecompressed:flint_block`), if known within `allthecompressed`.
pub fn decompress_step(id: &str) -> Option<String> {
    let parsed = parse_compressed_id(id)?;
    if parsed.tier > 1 {
        return Some(format!("{MOD_ID}:{}_{}x", parsed.base, parsed.tier - 1));
    }
    if BASE_BLOCKS.contains(&parsed.base) {
        return Some(format!("{MOD_ID}:{}", parsed.base));
    }
    None
}

/// Normalize a user-supplied id (allowing bare paths like `cobblestone_9x`).
pub fn normalize_mod_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.contains(':') {
        trimmed.to_owned()
    } else {
        format!("{MOD_ID}:{trimmed}")
    };
    if is_base_block(&candidate) || parse_compressed_id(&candidate).is_some() {
        Some(candidate)
    } else {
        None
    }
}

/// Format a human-readable summary of a compressed or base block for `/atc info <id>`.
pub fn compression_summary(raw_id: &str) -> Option<String> {
    let id = normalize_mod_id(raw_id)?;
    if let Some(parsed) = parse_compressed_id(&id) {
        let count = formatted_quantity(parsed.tier)?;
        let mut line = format!("{id}: tier {}x ({count} base blocks)", parsed.tier);
        if let Some(burn) = furnace_burn_time(&id) {
            line.push_str(&format!(", burn time {} ticks", format_with_commas(burn as u64)));
        }
        if let Some(next) = compress_step(&id) {
            line.push_str(&format!(", next: {next}"));
        }
        Some(line)
    } else if is_base_block(&id) {
        let mut line = format!("{id}: base block (1x storage)");
        if let Some(burn) = furnace_burn_time(&id) {
            line.push_str(&format!(", burn time {} ticks", format_with_commas(burn as u64)));
        }
        if let Some(next) = compress_step(&id) {
            line.push_str(&format!(", next: {next}"));
        }
        Some(line)
    } else {
        None
    }
}
