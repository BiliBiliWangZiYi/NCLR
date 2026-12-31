//! Pure domain rules and ID catalogs for Immersive Engineering (zero Horizon types).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "immersiveengineering";

/// Canonical tool & functional item/block IDs with active Horizon part bindings.
pub const TOOL_HAMMER: &str = "immersiveengineering:hammer";
pub const TOOL_WIRECUTTER: &str = "immersiveengineering:wirecutter";
pub const TOOL_VOLTMETER: &str = "immersiveengineering:voltmeter";
pub const TOOL_SCREWDRIVER: &str = "immersiveengineering:screwdriver";
pub const ITEM_GLIDER: &str = "immersiveengineering:glider";
pub const BLOCK_RAZOR_WIRE: &str = "immersiveengineering:razor_wire";

/// Canonical capacitor block IDs.
pub const CAPACITORS: &[&str] = &[
    "immersiveengineering:capacitor_lv",
    "immersiveengineering:capacitor_mv",
    "immersiveengineering:capacitor_hv",
    "immersiveengineering:capacitor_creative",
];

/// Canonical wire connector / relay block IDs.
pub const CONNECTORS: &[&str] = &[
    "immersiveengineering:connector_lv",
    "immersiveengineering:connector_lv_relay",
    "immersiveengineering:connector_mv",
    "immersiveengineering:connector_mv_relay",
    "immersiveengineering:connector_hv",
    "immersiveengineering:connector_hv_relay",
    "immersiveengineering:connector_redstone",
    "immersiveengineering:connector_structural",
];

/// Canonical multiblock/machine controller block IDs.
pub const MACHINES: &[&str] = &[
    "immersiveengineering:coke_oven",
    "immersiveengineering:blast_furnace",
    "immersiveengineering:advanced_blast_furnace",
    "immersiveengineering:alloy_smelter",
    "immersiveengineering:dynamo",
    "immersiveengineering:diesel_generator",
    "immersiveengineering:sample_drill",
    "immersiveengineering:crusher",
    "immersiveengineering:metal_press",
    "immersiveengineering:arc_furnace",
    "immersiveengineering:refinery",
    "immersiveengineering:squeezer",
    "immersiveengineering:fermenter",
    "immersiveengineering:mixer",
    "immersiveengineering:cloche",
    "immersiveengineering:furnace_heater",
    "immersiveengineering:blastfurnace_preheater",
    "immersiveengineering:excavator",
    "immersiveengineering:bottling_machine",
    "immersiveengineering:sawmill",
    "immersiveengineering:silo",
    "immersiveengineering:tank",
];

/// Custom recipe type IDs declared in IE 12.4.2-194 data packs.
pub const RECIPE_TYPES: &[&str] = &[
    "immersiveengineering:coke_oven",
    "immersiveengineering:blast_furnace",
    "immersiveengineering:blast_furnace_fuel",
    "immersiveengineering:alloy",
    "immersiveengineering:thermoelectric_source",
    "immersiveengineering:generator_fuel",
    "immersiveengineering:squeezer",
    "immersiveengineering:fermenter",
    "immersiveengineering:refinery",
    "immersiveengineering:mixer",
    "immersiveengineering:fertilizer",
    "immersiveengineering:mineral_mix",
    "immersiveengineering:crusher",
    "immersiveengineering:metal_press",
    "immersiveengineering:arc_furnace",
    "immersiveengineering:sawmill",
    "immersiveengineering:cloche",
    "immersiveengineering:bottling_machine",
    "immersiveengineering:blueprint",
    "immersiveengineering:hammer_crushing",
];

/// Validate a Horizon resource identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Convert a block position to its chunk coordinates `(chunk_x, chunk_z)`.
pub const fn chunk_of(pos: [i32; 3]) -> (i32, i32) {
    (pos[0].div_euclid(16), pos[2].div_euclid(16))
}

/// Direction index (`0=Down, 1=Up, 2=North, 3=South, 4=West, 5=East`) offset vector.
pub const FACE_OFFSETS: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

/// Add two 3D integer positions.
pub const fn add_pos(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Human-readable face name for side configuration messages.
pub const fn face_name(face: usize) -> &'static str {
    match face {
        0 => "Down",
        1 => "Up",
        2 => "North",
        3 => "South",
        4 => "West",
        5 => "East",
        _ => "Unknown",
    }
}
