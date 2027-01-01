//! Divination rods (0.2.16): the pure rules behind the nine rods — the
//! rod table from the jar's `ItemRegistry` lambdas (settings range 96,
//! duration 40, uses, mining tier, attunement allowed), the attunement
//! refusal order from `DivinationRodItem.useOn`, the distance buckets
//! from `getDistance`, the scan-target expansion from
//! `getScanTargetsForId`, and the sulfur-source translation from
//! `DivinationRodRecipe` (item stems and block-tag segments).

/// One rod's settings, as registered in the jar's `ItemRegistry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rod {
    /// The full item id (`theurgy:divination_rod_t1`, …).
    pub id: &'static str,
    /// The mining tier's incorrect-blocks-for-drops tag (the attunement
    /// tier gate); empty for netherite, which has none.
    pub incorrect_tag: &'static str,
    /// The rod's allowed-blocks block tag.
    pub allowed_tag: &'static str,
    /// Scan range in blocks (jar: 96 for every rod).
    pub range: i32,
    /// Use duration in ticks (jar: 40 for every rod).
    pub duration: i32,
    /// Successful searches before the rod breaks (jar max damage setting).
    pub uses: u32,
    /// Whether shift-click attunement is allowed (generic tiers only).
    pub allow_attuning: bool,
}

/// Distance bucket for "no block found" (upstream `getDistance(null)`).
pub const DIST_NOT_FOUND: u8 = 7;
/// Distance bucket while a search runs (set by `Item.use`).
pub const DIST_SEARCHING: u8 = 8;

/// The nine rods, in registration order (jar `ItemRegistry` lambdas).
pub const RODS: &[Rod] = &[
    Rod {
        id: "theurgy:divination_rod_t1",
        incorrect_tag: "minecraft:needs_iron_tool",
        allowed_tag: "theurgy:divination_rod_t1_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 8,
        allow_attuning: true,
    },
    Rod {
        id: "theurgy:divination_rod_t2",
        incorrect_tag: "minecraft:needs_diamond_tool",
        allowed_tag: "theurgy:divination_rod_t2_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 16,
        allow_attuning: true,
    },
    Rod {
        id: "theurgy:divination_rod_t3",
        incorrect_tag: "minecraft:needs_netherite_tool",
        allowed_tag: "theurgy:divination_rod_t3_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 32,
        allow_attuning: true,
    },
    Rod {
        id: "theurgy:divination_rod_t4",
        incorrect_tag: "",
        allowed_tag: "theurgy:divination_rod_t4_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 128,
        allow_attuning: true,
    },
    Rod {
        id: "theurgy:sulfur_attuned_divination_rod_abundant",
        incorrect_tag: "minecraft:needs_iron_tool",
        allowed_tag: "theurgy:divination_rod_t1_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 16,
        allow_attuning: false,
    },
    Rod {
        id: "theurgy:sulfur_attuned_divination_rod_common",
        incorrect_tag: "minecraft:needs_iron_tool",
        allowed_tag: "theurgy:divination_rod_t1_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 16,
        allow_attuning: false,
    },
    Rod {
        id: "theurgy:sulfur_attuned_divination_rod_rare",
        incorrect_tag: "minecraft:needs_iron_tool",
        allowed_tag: "theurgy:divination_rod_t2_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 32,
        allow_attuning: false,
    },
    Rod {
        id: "theurgy:sulfur_attuned_divination_rod_precious",
        incorrect_tag: "minecraft:needs_iron_tool",
        allowed_tag: "theurgy:divination_rod_t3_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 32,
        allow_attuning: false,
    },
    Rod {
        id: "theurgy:amethyst_divination_rod",
        incorrect_tag: "minecraft:needs_iron_tool",
        allowed_tag: "theurgy:divination_rod_t1_allowed_blocks",
        range: 96,
        duration: 40,
        uses: 16,
        allow_attuning: false,
    },
];

/// The settings of rod `id`, if it is a divination rod.
pub fn rod_for(id: &str) -> Option<&'static Rod> {
    RODS.iter().find(|rod| rod.id == id)
}

/// The horizontal distance bucket for a target block at (`bx`, `bz`) from
/// a player at (`px`, `pz`): upstream compares the player position with
/// the block centre, y dropped, against 6/15/25/35/45/65.
pub fn distance_bucket(px: f64, pz: f64, bx: i32, bz: i32) -> u8 {
    let dx = px - (f64::from(bx) + 0.5);
    let dz = pz - (f64::from(bz) + 0.5);
    let dist = dx.hypot(dz);
    if dist < 6.0 {
        0
    } else if dist < 15.0 {
        1
    } else if dist < 25.0 {
        2
    } else if dist < 35.0 {
        3
    } else if dist < 45.0 {
        4
    } else if dist < 65.0 {
        5
    } else {
        6
    }
}

/// How a shift-click attunement ends (upstream `useOn` refusal order:
/// attuning not allowed, then tier too low, then block not allowed,
/// then block disallowed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attune {
    /// Attuned: the linked block is set.
    Ok,
    /// This rod type cannot be manually attuned.
    NotAllowed,
    /// The block is below the rod's mining tier.
    TierTooLow,
    /// The block is not in the rod's allowed tag.
    BlockNotAllowed,
    /// The block is in the rod's disallowed tag.
    BlockDisallowed,
}

/// Decide an attunement from the three tag reads `useOn` makes.
pub fn attune_outcome(
    rod: &Rod,
    in_incorrect: bool,
    in_allowed: bool,
    in_disallowed: bool,
) -> Attune {
    if !rod.allow_attuning {
        return Attune::NotAllowed;
    }
    if in_incorrect {
        return Attune::TierTooLow;
    }
    if !in_allowed {
        return Attune::BlockNotAllowed;
    }
    if in_disallowed {
        return Attune::BlockDisallowed;
    }
    Attune::Ok
}

/// The ore tag for a block id (upstream `getOreTagFromBlockId`): the path
/// with `_ore`, `ore_`, `_deepslate` and `deepslate_` removed, prefixed
/// `c:ores/`.
pub fn ore_tag_of(block_id: &str) -> String {
    let path = block_id.split(':').nth(1).unwrap_or(block_id);
    let stem = path
        .replace("_ore", "")
        .replace("ore_", "")
        .replace("_deepslate", "")
        .replace("deepslate_", "");
    format!("c:ores/{stem}")
}

/// The deepslate variant of an ore block (`iron_ore` →
/// `deepslate_iron_ore`), if upstream's scan set adds one: the path
/// contains `_ore` and not `deepslate_`.
pub fn deepslate_variant(block_id: &str) -> Option<String> {
    let (namespace, path) = match block_id.split_once(':') {
        Some(pair) => pair,
        None => (block_id, ""),
    };
    if path.contains("_ore") && !path.contains("deepslate_") {
        Some(format!("{namespace}:deepslate_{path}"))
    } else {
        None
    }
}

/// Translate a sulfur source tag to the linked block tag (upstream
/// `translateTagToBlock` without a config mapping, whose jar default is
/// empty): `minecraft:coals` → `c:ores/coal`; an `ingots/`, `nuggets/`,
/// `raw_materials/`, `dusts/`, `storage_blocks/` or `gems/` segment
/// becomes `ores/`; a trailing `/netherite` becomes `/netherite_scrap`.
pub fn translate_tag_to_block_tag(tag: &str) -> String {
    if tag == "minecraft:coals" {
        return "c:ores/coal".to_string();
    }
    let (namespace, path) = match tag.split_once(':') {
        Some(pair) => pair,
        None => (tag, ""),
    };
    let mut rewritten = path.to_string();
    for segment in [
        "ingots/",
        "nuggets/",
        "raw_materials/",
        "dusts/",
        "storage_blocks/",
        "gems/",
    ] {
        if rewritten.contains(segment) {
            rewritten = rewritten.replace(segment, "ores/");
            break;
        }
    }
    if rewritten.contains("/netherite") {
        rewritten = rewritten.replace("/netherite", "/netherite_scrap");
    }
    format!("{namespace}:{rewritten}")
}

/// The material stem of an item source id (upstream `translateToBlock`'s
/// stripping chain): `raw_` anywhere, else `_nugget`, `_ingot`, `_ore`
/// (with `deepslate_` also stripped), `_dust`, `_block` removed.
pub fn item_stem(path: &str) -> String {
    if path.contains("raw_") {
        path.replace("raw_", "")
    } else if path.contains("_nugget") {
        path.replace("_nugget", "")
    } else if path.contains("_ingot") {
        path.replace("_ingot", "")
    } else if path.contains("_ore") {
        let stem = path.replace("_ore", "");
        if path.contains("deepslate_") {
            stem.replace("deepslate_", "")
        } else {
            stem
        }
    } else if path.contains("_dust") {
        path.replace("_dust", "")
    } else if path.contains("_block") {
        path.replace("_block", "")
    } else {
        path.to_string()
    }
}

/// What a crafted pre-attuned rod links to: one block or one block tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// A single block id.
    Block(&'static str),
    /// A block tag id.
    Tag(&'static str),
}

// BEGIN GENERATED SULFUR_LINKS
/// Each sulfur item's link, derived from the liquefaction recipe that
/// makes it (its source item or source tag, translated).
pub static SULFUR_LINKS: &[(&str, Link)] = &[
    (
        "theurgy:alchemical_sulfur_allthemodium",
        Link::Tag("c:ores/allthemodium"),
    ),
    (
        "theurgy:alchemical_sulfur_almond",
        Link::Tag("c:crops/almond"),
    ),
    (
        "theurgy:alchemical_sulfur_aluminum",
        Link::Tag("c:ores/aluminum"),
    ),
    (
        "theurgy:alchemical_sulfur_amethyst",
        Link::Tag("c:ores/amethyst"),
    ),
    (
        "theurgy:alchemical_sulfur_apatite",
        Link::Tag("c:ores/apatite"),
    ),
    (
        "theurgy:alchemical_sulfur_apricot",
        Link::Tag("c:crops/apricot"),
    ),
    (
        "theurgy:alchemical_sulfur_archwood",
        Link::Tag("c:logs/archwood"),
    ),
    (
        "theurgy:alchemical_sulfur_artichoke",
        Link::Tag("c:crops/artichoke"),
    ),
    ("theurgy:alchemical_sulfur_ashen", Link::Tag("c:logs/ashen")),
    (
        "theurgy:alchemical_sulfur_asparagus",
        Link::Tag("c:crops/asparagus"),
    ),
    ("theurgy:alchemical_sulfur_aurum", Link::Tag("c:logs/aurum")),
    (
        "theurgy:alchemical_sulfur_avocado",
        Link::Tag("c:crops/avocado"),
    ),
    (
        "theurgy:alchemical_sulfur_azalea",
        Link::Tag("c:logs/azalea"),
    ),
    (
        "theurgy:alchemical_sulfur_azure_silver",
        Link::Tag("c:ores/azure_silver"),
    ),
    (
        "theurgy:alchemical_sulfur_banana",
        Link::Tag("c:crops/banana"),
    ),
    (
        "theurgy:alchemical_sulfur_barley",
        Link::Tag("c:crops/barley"),
    ),
    (
        "theurgy:alchemical_sulfur_basil",
        Link::Tag("c:crops/basil"),
    ),
    (
        "theurgy:alchemical_sulfur_bauxite",
        Link::Tag("c:ores/bauxite"),
    ),
    (
        "theurgy:alchemical_sulfur_bellpepper",
        Link::Tag("c:crops/bellpepper"),
    ),
    (
        "theurgy:alchemical_sulfur_blackbean",
        Link::Tag("c:crops/blackbean"),
    ),
    (
        "theurgy:alchemical_sulfur_blackberry",
        Link::Tag("c:crops/blackberry"),
    ),
    (
        "theurgy:alchemical_sulfur_blueberry",
        Link::Tag("c:crops/blueberry"),
    ),
    (
        "theurgy:alchemical_sulfur_bluebright",
        Link::Tag("c:logs/bluebright"),
    ),
    (
        "theurgy:alchemical_sulfur_broccoli",
        Link::Tag("c:crops/broccoli"),
    ),
    (
        "theurgy:alchemical_sulfur_cabbage",
        Link::Tag("c:crops/cabbage"),
    ),
    (
        "theurgy:alchemical_sulfur_calorite",
        Link::Tag("c:ores/calorite"),
    ),
    (
        "theurgy:alchemical_sulfur_canopy_tree",
        Link::Tag("c:logs/canopy_tree"),
    ),
    (
        "theurgy:alchemical_sulfur_cantaloupe",
        Link::Tag("c:crops/cantaloupe"),
    ),
    (
        "theurgy:alchemical_sulfur_cashew",
        Link::Tag("c:crops/cashew"),
    ),
    (
        "theurgy:alchemical_sulfur_cauliflower",
        Link::Tag("c:crops/cauliflower"),
    ),
    (
        "theurgy:alchemical_sulfur_celery",
        Link::Tag("c:crops/celery"),
    ),
    (
        "theurgy:alchemical_sulfur_certus_quartz",
        Link::Tag("c:ores/certus_quartz"),
    ),
    (
        "theurgy:alchemical_sulfur_cherry",
        Link::Tag("c:crops/cherry"),
    ),
    (
        "theurgy:alchemical_sulfur_chile_pepper",
        Link::Tag("c:crops/chile_pepper"),
    ),
    (
        "theurgy:alchemical_sulfur_chimerite",
        Link::Tag("c:ores/chimerite"),
    ),
    (
        "theurgy:alchemical_sulfur_cinnabar",
        Link::Tag("c:ores/cinnabar"),
    ),
    (
        "theurgy:alchemical_sulfur_cinnamon",
        Link::Tag("c:logs/cinnamon"),
    ),
    (
        "theurgy:alchemical_sulfur_coals",
        Link::Block("minecraft:coal_ore"),
    ),
    (
        "theurgy:alchemical_sulfur_cobbled_deepslate",
        Link::Tag("c:cobblestones/deepslate"),
    ),
    (
        "theurgy:alchemical_sulfur_coconut",
        Link::Tag("c:crops/coconut"),
    ),
    (
        "theurgy:alchemical_sulfur_coffee_beans",
        Link::Tag("c:crops/coffee_beans"),
    ),
    (
        "theurgy:alchemical_sulfur_colorless",
        Link::Tag("c:sands/colorless"),
    ),
    ("theurgy:alchemical_sulfur_comet", Link::Tag("c:logs/comet")),
    (
        "theurgy:alchemical_sulfur_copper",
        Link::Tag("c:ores/copper"),
    ),
    ("theurgy:alchemical_sulfur_corn", Link::Tag("c:crops/corn")),
    (
        "theurgy:alchemical_sulfur_cranberry",
        Link::Tag("c:crops/cranberry"),
    ),
    (
        "theurgy:alchemical_sulfur_crimson_iron",
        Link::Tag("c:ores/crimson_iron"),
    ),
    (
        "theurgy:alchemical_sulfur_crops_fig",
        Link::Tag("c:crops/fig"),
    ),
    (
        "theurgy:alchemical_sulfur_crystallized",
        Link::Tag("c:logs/crystallized"),
    ),
    (
        "theurgy:alchemical_sulfur_cucumber",
        Link::Tag("c:crops/cucumber"),
    ),
    (
        "theurgy:alchemical_sulfur_currant",
        Link::Tag("c:crops/currant"),
    ),
    ("theurgy:alchemical_sulfur_dark", Link::Tag("c:ores/dark")),
    (
        "theurgy:alchemical_sulfur_darkwood",
        Link::Tag("c:logs/darkwood"),
    ),
    ("theurgy:alchemical_sulfur_date", Link::Tag("c:crops/date")),
    ("theurgy:alchemical_sulfur_dead", Link::Tag("c:logs/dead")),
    (
        "theurgy:alchemical_sulfur_demonite",
        Link::Tag("c:ores/demonite"),
    ),
    ("theurgy:alchemical_sulfur_desh", Link::Tag("c:ores/desh")),
    (
        "theurgy:alchemical_sulfur_diamond",
        Link::Tag("c:ores/diamond"),
    ),
    (
        "theurgy:alchemical_sulfur_dragonfruit",
        Link::Tag("c:crops/dragonfruit"),
    ),
    (
        "theurgy:alchemical_sulfur_dreamwood",
        Link::Tag("c:logs/dreamwood"),
    ),
    ("theurgy:alchemical_sulfur_dusk", Link::Tag("c:logs/dusk")),
    ("theurgy:alchemical_sulfur_echo", Link::Tag("c:logs/echo")),
    (
        "theurgy:alchemical_sulfur_eggplant",
        Link::Tag("c:crops/eggplant"),
    ),
    (
        "theurgy:alchemical_sulfur_elderberry",
        Link::Tag("c:crops/elderberry"),
    ),
    (
        "theurgy:alchemical_sulfur_emerald",
        Link::Tag("c:ores/emerald"),
    ),
    (
        "theurgy:alchemical_sulfur_end_stone",
        Link::Tag("c:end_stones"),
    ),
    ("theurgy:alchemical_sulfur_fir", Link::Tag("c:logs/fir")),
    ("theurgy:alchemical_sulfur_flax", Link::Tag("c:crops/flax")),
    ("theurgy:alchemical_sulfur_fluix", Link::Tag("c:ores/fluix")),
    (
        "theurgy:alchemical_sulfur_fluorite",
        Link::Tag("c:ores/fluorite"),
    ),
    (
        "theurgy:alchemical_sulfur_frostbright",
        Link::Tag("c:logs/frostbright"),
    ),
    (
        "theurgy:alchemical_sulfur_garlic",
        Link::Tag("c:crops/garlic"),
    ),
    (
        "theurgy:alchemical_sulfur_ginger",
        Link::Tag("c:crops/ginger"),
    ),
    (
        "theurgy:alchemical_sulfur_glacian",
        Link::Tag("c:logs/glacian"),
    ),
    (
        "theurgy:alchemical_sulfur_glimmering_dreamwood",
        Link::Tag("c:logs/glimmering_dreamwood"),
    ),
    (
        "theurgy:alchemical_sulfur_glimmering_livingwood",
        Link::Tag("c:logs/glimmering_livingwood"),
    ),
    (
        "theurgy:alchemical_sulfur_glowstone",
        Link::Tag("c:ores/glowstone"),
    ),
    ("theurgy:alchemical_sulfur_gold", Link::Tag("c:ores/gold")),
    (
        "theurgy:alchemical_sulfur_golden_oak",
        Link::Tag("c:logs/golden_oak"),
    ),
    (
        "theurgy:alchemical_sulfur_grape",
        Link::Tag("c:crops/grape"),
    ),
    (
        "theurgy:alchemical_sulfur_grapefruit",
        Link::Tag("c:crops/grapefruit"),
    ),
    (
        "theurgy:alchemical_sulfur_greenbean",
        Link::Tag("c:crops/greenbean"),
    ),
    (
        "theurgy:alchemical_sulfur_greenonion",
        Link::Tag("c:crops/greenonion"),
    ),
    (
        "theurgy:alchemical_sulfur_grongle",
        Link::Tag("c:logs/grongle"),
    ),
    (
        "theurgy:alchemical_sulfur_hellbark",
        Link::Tag("c:logs/hellbark"),
    ),
    (
        "theurgy:alchemical_sulfur_honeydew",
        Link::Tag("c:crops/honeydew"),
    ),
    ("theurgy:alchemical_sulfur_hops", Link::Tag("c:crops/hops")),
    (
        "theurgy:alchemical_sulfur_iesnium",
        Link::Tag("c:ores/iesnium"),
    ),
    (
        "theurgy:alchemical_sulfur_illwood",
        Link::Tag("c:logs/illwood"),
    ),
    (
        "theurgy:alchemical_sulfur_infested",
        Link::Tag("c:cobblestones/infested"),
    ),
    (
        "theurgy:alchemical_sulfur_iridium",
        Link::Tag("c:ores/iridium"),
    ),
    ("theurgy:alchemical_sulfur_iron", Link::Tag("c:ores/iron")),
    (
        "theurgy:alchemical_sulfur_jacaranda",
        Link::Tag("c:logs/jacaranda"),
    ),
    (
        "theurgy:alchemical_sulfur_juniper",
        Link::Tag("c:crops/juniper"),
    ),
    ("theurgy:alchemical_sulfur_kale", Link::Tag("c:crops/kale")),
    ("theurgy:alchemical_sulfur_kiwi", Link::Tag("c:crops/kiwi")),
    (
        "theurgy:alchemical_sulfur_kumquat",
        Link::Tag("c:crops/kumquat"),
    ),
    ("theurgy:alchemical_sulfur_lapis", Link::Tag("c:ores/lapis")),
    ("theurgy:alchemical_sulfur_lead", Link::Tag("c:ores/lead")),
    ("theurgy:alchemical_sulfur_leek", Link::Tag("c:crops/leek")),
    (
        "theurgy:alchemical_sulfur_lemon",
        Link::Tag("c:crops/lemon"),
    ),
    (
        "theurgy:alchemical_sulfur_lettuce",
        Link::Tag("c:crops/lettuce"),
    ),
    (
        "theurgy:alchemical_sulfur_lignite_coal",
        Link::Tag("c:ores/lignite_coal"),
    ),
    ("theurgy:alchemical_sulfur_lime", Link::Tag("c:crops/lime")),
    (
        "theurgy:alchemical_sulfur_livingwood",
        Link::Tag("c:logs/livingwood"),
    ),
    (
        "theurgy:alchemical_sulfur_logs_fig",
        Link::Tag("c:logs/fig"),
    ),
    ("theurgy:alchemical_sulfur_lunar", Link::Tag("c:logs/lunar")),
    ("theurgy:alchemical_sulfur_magic", Link::Tag("c:logs/magic")),
    (
        "theurgy:alchemical_sulfur_mahogany",
        Link::Tag("c:logs/mahogany"),
    ),
    (
        "theurgy:alchemical_sulfur_mandarin",
        Link::Tag("c:crops/mandarin"),
    ),
    (
        "theurgy:alchemical_sulfur_mango",
        Link::Tag("c:crops/mango"),
    ),
    ("theurgy:alchemical_sulfur_maple", Link::Tag("c:logs/maple")),
    (
        "theurgy:alchemical_sulfur_menril",
        Link::Tag("c:logs/menril"),
    ),
    (
        "theurgy:alchemical_sulfur_minewood",
        Link::Tag("c:logs/minewood"),
    ),
    (
        "theurgy:alchemical_sulfur_monazite",
        Link::Tag("c:ores/monazite"),
    ),
    (
        "theurgy:alchemical_sulfur_mossy",
        Link::Tag("c:cobblestones/mossy"),
    ),
    (
        "theurgy:alchemical_sulfur_mustard",
        Link::Tag("c:crops/mustard"),
    ),
    (
        "theurgy:alchemical_sulfur_nectarine",
        Link::Tag("c:crops/nectarine"),
    ),
    (
        "theurgy:alchemical_sulfur_netherite",
        Link::Tag("c:ores/netherite_scrap"),
    ),
    (
        "theurgy:alchemical_sulfur_netherrack",
        Link::Tag("c:netherracks"),
    ),
    (
        "theurgy:alchemical_sulfur_netherwood",
        Link::Tag("c:logs/netherwood"),
    ),
    (
        "theurgy:alchemical_sulfur_nickel",
        Link::Tag("c:ores/nickel"),
    ),
    ("theurgy:alchemical_sulfur_niter", Link::Tag("c:ores/niter")),
    (
        "theurgy:alchemical_sulfur_normal",
        Link::Tag("c:cobblestones/normal"),
    ),
    (
        "theurgy:alchemical_sulfur_nutmeg",
        Link::Tag("c:crops/nutmeg"),
    ),
    (
        "theurgy:alchemical_sulfur_oak_log",
        Link::Tag("minecraft:oak_logs"),
    ),
    ("theurgy:alchemical_sulfur_oat", Link::Tag("c:crops/oat")),
    (
        "theurgy:alchemical_sulfur_olive",
        Link::Tag("c:crops/olive"),
    ),
    (
        "theurgy:alchemical_sulfur_onion",
        Link::Tag("c:crops/onion"),
    ),
    (
        "theurgy:alchemical_sulfur_orange",
        Link::Tag("c:crops/orange"),
    ),
    (
        "theurgy:alchemical_sulfur_osmium",
        Link::Tag("c:ores/osmium"),
    ),
    (
        "theurgy:alchemical_sulfur_ostrum",
        Link::Tag("c:ores/ostrum"),
    ),
    (
        "theurgy:alchemical_sulfur_otherworld",
        Link::Tag("c:logs/otherworld"),
    ),
    ("theurgy:alchemical_sulfur_palm", Link::Tag("c:logs/palm")),
    (
        "theurgy:alchemical_sulfur_peach",
        Link::Tag("c:crops/peach"),
    ),
    (
        "theurgy:alchemical_sulfur_peanut",
        Link::Tag("c:crops/peanut"),
    ),
    ("theurgy:alchemical_sulfur_pear", Link::Tag("c:crops/pear")),
    (
        "theurgy:alchemical_sulfur_pecan",
        Link::Tag("c:crops/pecan"),
    ),
    (
        "theurgy:alchemical_sulfur_pepper",
        Link::Tag("c:crops/pepper"),
    ),
    (
        "theurgy:alchemical_sulfur_peridot",
        Link::Tag("c:ores/peridot"),
    ),
    (
        "theurgy:alchemical_sulfur_persimmon",
        Link::Tag("c:crops/persimmon"),
    ),
    (
        "theurgy:alchemical_sulfur_pineapple",
        Link::Tag("c:crops/pineapple"),
    ),
    (
        "theurgy:alchemical_sulfur_platinum",
        Link::Tag("c:ores/platinum"),
    ),
    ("theurgy:alchemical_sulfur_plum", Link::Tag("c:crops/plum")),
    (
        "theurgy:alchemical_sulfur_prismarine",
        Link::Tag("c:ores/prismarine"),
    ),
    (
        "theurgy:alchemical_sulfur_quartz",
        Link::Tag("c:ores/quartz"),
    ),
    (
        "theurgy:alchemical_sulfur_radish",
        Link::Tag("c:crops/radish"),
    ),
    (
        "theurgy:alchemical_sulfur_raspberry",
        Link::Tag("c:crops/raspberry"),
    ),
    ("theurgy:alchemical_sulfur_red", Link::Tag("c:sands/red")),
    (
        "theurgy:alchemical_sulfur_redstone",
        Link::Tag("c:ores/redstone"),
    ),
    (
        "theurgy:alchemical_sulfur_redwood",
        Link::Tag("c:logs/redwood"),
    ),
    (
        "theurgy:alchemical_sulfur_rhubarb",
        Link::Tag("c:crops/rhubarb"),
    ),
    ("theurgy:alchemical_sulfur_rice", Link::Tag("c:crops/rice")),
    ("theurgy:alchemical_sulfur_rowan", Link::Tag("c:logs/rowan")),
    (
        "theurgy:alchemical_sulfur_rubberwood",
        Link::Tag("c:logs/rubberwood"),
    ),
    ("theurgy:alchemical_sulfur_ruby", Link::Tag("c:ores/ruby")),
    (
        "theurgy:alchemical_sulfur_rutabaga",
        Link::Tag("c:crops/rutabaga"),
    ),
    (
        "theurgy:alchemical_sulfur_saguaro",
        Link::Tag("c:crops/saguaro"),
    ),
    (
        "theurgy:alchemical_sulfur_sal_ammoniac",
        Link::Tag("c:ores/sal_ammoniac"),
    ),
    (
        "theurgy:alchemical_sulfur_sapphire",
        Link::Tag("c:ores/sapphire"),
    ),
    (
        "theurgy:alchemical_sulfur_silver",
        Link::Tag("c:ores/silver"),
    ),
    (
        "theurgy:alchemical_sulfur_skyroot",
        Link::Tag("c:logs/skyroot"),
    ),
    (
        "theurgy:alchemical_sulfur_smogstem",
        Link::Tag("c:logs/smogstem"),
    ),
    (
        "theurgy:alchemical_sulfur_sortingwood",
        Link::Tag("c:logs/sortingwood"),
    ),
    (
        "theurgy:alchemical_sulfur_soybean",
        Link::Tag("c:crops/soybean"),
    ),
    (
        "theurgy:alchemical_sulfur_spinach",
        Link::Tag("c:crops/spinach"),
    ),
    (
        "theurgy:alchemical_sulfur_squash",
        Link::Tag("c:crops/squash"),
    ),
    (
        "theurgy:alchemical_sulfur_starlit",
        Link::Tag("c:logs/starlit"),
    ),
    (
        "theurgy:alchemical_sulfur_strawberry",
        Link::Tag("c:crops/strawberry"),
    ),
    (
        "theurgy:alchemical_sulfur_sulfur",
        Link::Tag("c:ores/sulfur"),
    ),
    (
        "theurgy:alchemical_sulfur_sweetpotato",
        Link::Tag("c:crops/sweetpotato"),
    ),
    (
        "theurgy:alchemical_sulfur_tea_leaves",
        Link::Tag("c:crops/tea_leaves"),
    ),
    (
        "theurgy:alchemical_sulfur_terracotta",
        Link::Tag("minecraft:terracotta"),
    ),
    (
        "theurgy:alchemical_sulfur_timewood",
        Link::Tag("c:logs/timewood"),
    ),
    ("theurgy:alchemical_sulfur_tin", Link::Tag("c:ores/tin")),
    (
        "theurgy:alchemical_sulfur_tomatillo",
        Link::Tag("c:crops/tomatillo"),
    ),
    (
        "theurgy:alchemical_sulfur_tomato",
        Link::Tag("c:crops/tomato"),
    ),
    (
        "theurgy:alchemical_sulfur_transwood",
        Link::Tag("c:logs/transwood"),
    ),
    (
        "theurgy:alchemical_sulfur_trumpet",
        Link::Tag("c:logs/trumpet"),
    ),
    (
        "theurgy:alchemical_sulfur_turmeric",
        Link::Tag("c:crops/turmeric"),
    ),
    (
        "theurgy:alchemical_sulfur_turnip",
        Link::Tag("c:crops/turnip"),
    ),
    (
        "theurgy:alchemical_sulfur_twilight_oak",
        Link::Tag("c:logs/twilight_oak"),
    ),
    (
        "theurgy:alchemical_sulfur_umbran",
        Link::Tag("c:logs/umbran"),
    ),
    (
        "theurgy:alchemical_sulfur_undead",
        Link::Tag("c:logs/undead"),
    ),
    (
        "theurgy:alchemical_sulfur_unobtainium",
        Link::Tag("c:ores/unobtainium"),
    ),
    (
        "theurgy:alchemical_sulfur_uraninite",
        Link::Tag("c:ores/uraninite"),
    ),
    (
        "theurgy:alchemical_sulfur_uranium",
        Link::Tag("c:ores/uranium"),
    ),
    (
        "theurgy:alchemical_sulfur_vanilla",
        Link::Tag("c:crops/vanilla"),
    ),
    (
        "theurgy:alchemical_sulfur_vibranium",
        Link::Tag("c:ores/vibranium"),
    ),
    (
        "theurgy:alchemical_sulfur_walnut",
        Link::Tag("c:logs/walnut"),
    ),
    (
        "theurgy:alchemical_sulfur_white_wool",
        Link::Tag("minecraft:wool"),
    ),
    (
        "theurgy:alchemical_sulfur_wigglewood",
        Link::Tag("c:logs/wigglewood"),
    ),
    (
        "theurgy:alchemical_sulfur_willow",
        Link::Tag("c:logs/willow"),
    ),
    (
        "theurgy:alchemical_sulfur_wolfberry",
        Link::Tag("c:logs/wolfberry"),
    ),
    ("theurgy:alchemical_sulfur_yam", Link::Tag("c:crops/yam")),
    ("theurgy:alchemical_sulfur_zinc", Link::Tag("c:ores/zinc")),
    (
        "theurgy:alchemical_sulfur_zucchini",
        Link::Tag("c:crops/zucchini"),
    ),
];
// END GENERATED SULFUR_LINKS

/// The link a sulfur item crafts a pre-attuned rod to, if known.
pub fn sulfur_link(sulfur_id: &str) -> Option<Link> {
    SULFUR_LINKS
        .iter()
        .find(|(id, _)| *id == sulfur_id)
        .map(|(_, link)| *link)
}

/// Whether a scanned block matches a rod's link: for a block link, the
/// block itself, its deepslate variant, or membership of its ore tag;
/// for a tag link, membership of the tag. The two bools are the glue's
/// tag reads (`in_ore_tag` only meaningful for a block link).
pub fn scan_matches(link: Link, block_id: &str, in_ore_tag: bool, in_linked_tag: bool) -> bool {
    match link {
        Link::Block(block) => block_matches_link(Some(block), None, block_id, in_ore_tag, false),
        Link::Tag(_) => block_matches_link(None, Some(""), block_id, false, in_linked_tag),
    }
}

/// [`scan_matches`] over dynamically-owned link ids (the attunement a
/// held rod carries): exactly one of `link_block` / `link_tag` is set.
pub fn block_matches_link(
    link_block: Option<&str>,
    link_tag: Option<&str>,
    block_id: &str,
    in_ore_tag: bool,
    in_linked_tag: bool,
) -> bool {
    match (link_block, link_tag) {
        (Some(block), None) => {
            block_id == block || deepslate_variant(block).as_deref() == Some(block_id) || in_ore_tag
        }
        (None, Some(_)) => in_linked_tag,
        (None, None) => false,
        (Some(_), Some(_)) => in_linked_tag,
    }
}

/// The nearest of `candidates` ((x, y, z, block id) in scan order) to a
/// player at (`px`, `py`, `pz`), by 3D distance to the block centre; a
/// tie keeps the first candidate, as upstream's stream minimum does.
pub fn nearest<'a>(
    candidates: impl IntoIterator<Item = (i32, i32, i32, &'a str)>,
    px: f64,
    py: f64,
    pz: f64,
) -> Option<([i32; 3], &'a str)> {
    let mut best: Option<([i32; 3], &'a str, f64)> = None;
    for (x, y, z, id) in candidates {
        let dx = f64::from(x) + 0.5 - px;
        let dy = f64::from(y) + 0.5 - py;
        let dz = f64::from(z) + 0.5 - pz;
        let dist2 = dx * dx + dy * dy + dz * dz;
        if best.is_none_or(|(_, _, best2)| dist2 < best2) {
            best = Some(([x, y, z], id, dist2));
        }
    }
    best.map(|(pos, id, _)| (pos, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rod_table_is_the_jars_nine_registrations() {
        let want: &[(&str, &str, u32, bool)] = &[
            (
                "theurgy:divination_rod_t1",
                "minecraft:needs_iron_tool",
                8,
                true,
            ),
            (
                "theurgy:divination_rod_t2",
                "minecraft:needs_diamond_tool",
                16,
                true,
            ),
            (
                "theurgy:divination_rod_t3",
                "minecraft:needs_netherite_tool",
                32,
                true,
            ),
            ("theurgy:divination_rod_t4", "", 128, true),
            (
                "theurgy:sulfur_attuned_divination_rod_abundant",
                "minecraft:needs_iron_tool",
                16,
                false,
            ),
            (
                "theurgy:sulfur_attuned_divination_rod_common",
                "minecraft:needs_iron_tool",
                16,
                false,
            ),
            (
                "theurgy:sulfur_attuned_divination_rod_rare",
                "minecraft:needs_iron_tool",
                32,
                false,
            ),
            (
                "theurgy:sulfur_attuned_divination_rod_precious",
                "minecraft:needs_iron_tool",
                32,
                false,
            ),
            (
                "theurgy:amethyst_divination_rod",
                "minecraft:needs_iron_tool",
                16,
                false,
            ),
        ];
        assert_eq!(RODS.len(), want.len(), "nine rod registrations in the jar");
        for (rod, (id, incorrect, uses, attuning)) in RODS.iter().zip(want.iter()) {
            assert_eq!(rod.id, *id);
            assert_eq!(rod.incorrect_tag, *incorrect, "{id}");
            assert_eq!(rod.range, 96, "{id} range");
            assert_eq!(rod.duration, 40, "{id} duration");
            assert_eq!(rod.uses, *uses, "{id} uses");
            assert_eq!(rod.allow_attuning, *attuning, "{id} allow_attuning");
        }
        assert!(rod_for("theurgy:copper_wire").is_none());
        assert_eq!(
            rod_for("theurgy:divination_rod_t4").map(|r| r.uses),
            Some(128)
        );
    }

    #[test]
    fn distance_buckets_follow_the_jar_thresholds() {
        let at = |dist: f64| distance_bucket(0.5 + dist, 0.5, 0, 0);
        assert_eq!(at(0.0), 0);
        assert_eq!(at(5.9), 0);
        assert_eq!(at(6.0), 1, "6 is not < 6");
        assert_eq!(at(14.9), 1);
        assert_eq!(at(15.0), 2);
        assert_eq!(at(24.9), 2);
        assert_eq!(at(25.0), 3);
        assert_eq!(at(34.9), 3);
        assert_eq!(at(35.0), 4);
        assert_eq!(at(44.9), 4);
        assert_eq!(at(45.0), 5);
        assert_eq!(at(64.9), 5);
        assert_eq!(at(65.0), 6);
        assert_eq!(at(500.0), 6, "found but far is 6, not the not-found 7");
        // Diagonal: 3-4-5 in the horizontal plane.
        assert_eq!(distance_bucket(3.5, 4.5, 0, 0), 0, "distance 5");
        assert_eq!(DIST_NOT_FOUND, 7);
        assert_eq!(DIST_SEARCHING, 8);
    }

    #[test]
    fn attunement_refusals_follow_upstreams_order() {
        let t1 = rod_for("theurgy:divination_rod_t1").expect("t1");
        let sulfur = rod_for("theurgy:sulfur_attuned_divination_rod_common").expect("common");
        assert_eq!(
            attune_outcome(sulfur, false, true, false),
            Attune::NotAllowed,
            "pre-attuned rods refuse manual attunement first"
        );
        assert_eq!(
            attune_outcome(t1, true, true, false),
            Attune::TierTooLow,
            "an incorrect-for-drops block is refused before the allowed tag"
        );
        assert_eq!(
            attune_outcome(t1, false, false, true),
            Attune::BlockNotAllowed,
            "not-allowed is refused before disallowed"
        );
        assert_eq!(
            attune_outcome(t1, false, true, true),
            Attune::BlockDisallowed
        );
        assert_eq!(attune_outcome(t1, false, true, false), Attune::Ok);
    }

    #[test]
    fn ore_tags_and_deepslate_variants_follow_get_scan_targets() {
        assert_eq!(ore_tag_of("minecraft:iron_ore"), "c:ores/iron");
        assert_eq!(ore_tag_of("minecraft:deepslate_iron_ore"), "c:ores/iron");
        assert_eq!(
            ore_tag_of("theurgy:sal_ammoniac_ore"),
            "c:ores/sal_ammoniac"
        );
        assert_eq!(
            deepslate_variant("minecraft:iron_ore").as_deref(),
            Some("minecraft:deepslate_iron_ore")
        );
        assert_eq!(
            deepslate_variant("theurgy:sal_ammoniac_ore").as_deref(),
            Some("theurgy:deepslate_sal_ammoniac_ore")
        );
        assert_eq!(deepslate_variant("minecraft:deepslate_iron_ore"), None);
        assert_eq!(deepslate_variant("minecraft:stone"), None);
        assert_eq!(deepslate_variant("minecraft:budding_amethyst"), None);
    }

    #[test]
    fn tag_translation_rewrites_segments_to_ores() {
        assert_eq!(translate_tag_to_block_tag("minecraft:coals"), "c:ores/coal");
        assert_eq!(
            translate_tag_to_block_tag("c:gems/sal_ammoniac"),
            "c:ores/sal_ammoniac"
        );
        assert_eq!(translate_tag_to_block_tag("c:ingots/gold"), "c:ores/gold");
        assert_eq!(
            translate_tag_to_block_tag("c:storage_blocks/iron"),
            "c:ores/iron"
        );
        assert_eq!(
            translate_tag_to_block_tag("c:dusts/redstone"),
            "c:ores/redstone"
        );
        assert_eq!(
            translate_tag_to_block_tag("c:ores/coal"),
            "c:ores/coal",
            "already an ore tag stays"
        );
        assert_eq!(
            translate_tag_to_block_tag("minecraft:logs"),
            "minecraft:logs"
        );
    }

    #[test]
    fn item_stems_strip_the_jar_suffixes() {
        assert_eq!(item_stem("iron_ingot"), "iron");
        assert_eq!(item_stem("raw_iron"), "iron");
        assert_eq!(item_stem("gold_nugget"), "gold");
        assert_eq!(item_stem("deepslate_gold_ore"), "gold");
        assert_eq!(item_stem("iron_ore"), "iron");
        assert_eq!(item_stem("redstone_dust"), "redstone");
        assert_eq!(item_stem("iron_block"), "iron");
        assert_eq!(item_stem("amethyst_shard"), "amethyst_shard");
    }

    #[test]
    fn a_sal_ammoniac_sulfur_links_to_the_sal_ore_tag() {
        assert_eq!(
            sulfur_link("theurgy:alchemical_sulfur_sal_ammoniac"),
            Some(Link::Tag("c:ores/sal_ammoniac")),
            "gems/sal_ammoniac and ores/sal_ammoniac sources both translate here"
        );
        assert_eq!(
            sulfur_link("theurgy:alchemical_sulfur_iron"),
            Some(Link::Tag("c:ores/iron")),
            "iron's liquefaction sources are tags (raw_materials/ingots/ores), \
             all translating to the c:ores/iron block tag"
        );
        assert_eq!(sulfur_link("theurgy:copper_wire"), None);
    }

    #[test]
    fn scan_matching_covers_block_variant_ore_tag_and_tag_links() {
        let iron = Link::Block("minecraft:iron_ore");
        assert!(scan_matches(iron, "minecraft:iron_ore", false, false));
        assert!(scan_matches(
            iron,
            "minecraft:deepslate_iron_ore",
            false,
            false
        ));
        assert!(scan_matches(iron, "minecraft:gold_ore", true, false));
        assert!(!scan_matches(iron, "minecraft:gold_ore", false, false));
        assert!(!scan_matches(iron, "minecraft:stone", false, true));
        let sal = Link::Tag("c:ores/sal_ammoniac");
        assert!(scan_matches(sal, "theurgy:sal_ammoniac_ore", false, true));
        assert!(!scan_matches(sal, "theurgy:sal_ammoniac_ore", false, false));
    }

    #[test]
    fn dynamic_link_matching_agrees_with_the_static_one() {
        assert!(block_matches_link(
            Some("minecraft:iron_ore"),
            None,
            "minecraft:deepslate_iron_ore",
            false,
            false
        ));
        assert!(block_matches_link(
            None,
            Some("c:ores/sal_ammoniac"),
            "theurgy:sal_ammoniac_ore",
            true,
            true
        ));
        assert!(!block_matches_link(
            None,
            Some("c:ores/sal_ammoniac"),
            "theurgy:sal_ammoniac_ore",
            true,
            false
        ));
        assert!(!block_matches_link(
            None,
            None,
            "minecraft:iron_ore",
            true,
            true
        ));
    }

    #[test]
    fn nearest_picks_the_closest_centre_and_keeps_the_first_tie() {
        let found = nearest(
            [
                (10, 64, 0, "minecraft:gold_ore"),
                (3, 64, 0, "minecraft:iron_ore"),
                (3, 64, 0, "minecraft:coal_ore"),
            ],
            0.5,
            64.5,
            0.5,
        );
        assert_eq!(
            found,
            Some(([3, 64, 0], "minecraft:iron_ore")),
            "the 3-block tie keeps the first in scan order"
        );
        assert_eq!(nearest([], 0.0, 0.0, 0.0), None, "no candidates, no result");
    }
}
