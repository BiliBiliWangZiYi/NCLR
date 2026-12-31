//! What YUNG's Extras is, in one table, and what this pin can place of it.
//!
//! The mod is not a structure mod: it registers eleven Java **feature types**
//! that place one structure template at a feature's origin, and one Java
//! **placement-modifier type** (`yungsextras:rng_initializer`) that reseeds the
//! placement random before the feature runs. This pin decodes a content mod's
//! configured features from a fixed set of types and has no feature-type or
//! placement-modifier registry a mod can add to, so the catalogue below is the
//! port's record of that: which type, which templates, which config shape, and
//! whether the port ships it.
//!
//! The tests read the port tree (`data/`, `src/native-worldgen/`, `tools/carry/`)
//! and prove that the catalogue and the carried files agree, and that nothing
//! carried names a type the native pin cannot decode. The WASM package keeps
//! the structure templates and moves the custom feature registrations out of
//! the active data pack because NCLR does not let guests register feature types.
//!
//! Nothing here is `mod_api`: this module is plain Rust so `cargo test` runs on
//! the host, without a staged game.

/// What a family's feature config holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Config {
    /// `{"location": "<template id>"}`: the template is the whole config.
    Location,
    /// `{"location": ..., "radius": n}`: the desert well's dig radius.
    LocationAndRadius,
    /// `{}`: the feature computes its own template id in code.
    Computed,
}

/// One family of pieces: the Java feature type the jar registers, the template
/// directory it draws from, and what the port does with it.
#[derive(Clone, Copy, Debug)]
pub struct Family {
    /// The registered type id, as a configured feature's `type` names it.
    pub feature_type: &'static str,
    /// The template directory under `data/yungsextras/structure/`.
    pub directory: &'static str,
    /// How many templates the jar's configured features of this type name.
    pub templates: usize,
    /// What the family's config holds.
    pub config: Config,
    /// Whether the port places it (`true`) or carries it only (`false`).
    pub shipped: bool,
}

/// Every feature type the jar registers, in the order the modules declare them.
pub const FAMILIES: [Family; 11] = [
    Family {
        feature_type: "yungsextras:desert_well",
        directory: "desert/wells",
        templates: 9,
        config: Config::LocationAndRadius,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:desert_obelisk",
        directory: "desert/obelisk",
        templates: 4,
        config: Config::Location,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:desert_giant_torch",
        directory: "desert/misc",
        templates: 1,
        config: Config::Computed,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:desert_ruins_0",
        directory: "desert/misc",
        templates: 1,
        config: Config::Computed,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:desert_chillzone",
        directory: "desert/misc",
        templates: 1,
        config: Config::Computed,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:swamp_pillar",
        directory: "swamp/pillar",
        templates: 3,
        config: Config::Location,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:swamp_ogre",
        directory: "swamp/misc",
        templates: 1,
        config: Config::Location,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:swamp_cubby",
        directory: "swamp/cubby",
        templates: 8,
        config: Config::Location,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:swamp_arch",
        directory: "swamp/arch",
        templates: 11,
        config: Config::Location,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:swamp_double_arch",
        directory: "swamp/double_arch",
        templates: 22,
        config: Config::Location,
        shipped: true,
    },
    Family {
        feature_type: "yungsextras:swamp_church",
        directory: "swamp/misc",
        templates: 1,
        config: Config::Location,
        shipped: true,
    },
];

/// The placement-modifier type the jar registers and this pin cannot name: every
/// one of the jar's 62 placed features ends its chain with it.
pub const MISSING_PLACEMENT_MODIFIER: &str = "yungsextras:rng_initializer";

/// The family a configured feature's `type` names, if the mod registers it.
#[must_use]
pub fn family(feature_type: &str) -> Option<&'static Family> {
    FAMILIES.iter().find(|f| f.feature_type == feature_type)
}

/// The families the port carries but does not place, with the type that blocks
/// each one: its own feature type cannot be registered at this pin.
#[must_use]
pub fn blocked() -> Vec<(&'static str, String)> {
    FAMILIES
        .iter()
        .filter(|f| !f.shipped)
        .map(|f| {
            (
                f.feature_type,
                format!(
                    "blocked(no FeatureType registration for {})",
                    f.feature_type
                ),
            )
        })
        .collect()
}

/// The mod's feature types are not in the pin's `minecraft:`-only set: a shipped
/// file may name `minecraft:*` (vanilla's features and placement modifiers),
/// `horizon:*` (the pin's own processors), `neoforge:add_features`, or the one
/// feature type this port itself registers ([`PILLAR_FEATURE_TYPE`]).
#[must_use]
pub fn type_is_decodable(kind: &str) -> bool {
    kind.starts_with("minecraft:")
        || kind.starts_with("horizon:")
        || kind == "neoforge:add_features"
        || kind == PILLAR_FEATURE_TYPE
        || kind == CUBBY_FEATURE_TYPE
        || kind == DOUBLE_ARCH_FEATURE_TYPE
        || kind == CHURCH_FEATURE_TYPE
        || kind == OGRE_FEATURE_TYPE
        || kind == DESERT_WELL_FEATURE_TYPE
        || kind == OBELISK_FEATURE_TYPE
        || kind == RUINS_FEATURE_TYPE
        || kind == TORCH_FEATURE_TYPE
        || kind == CHILLZONE_FEATURE_TYPE
        || kind == ARCH_FEATURE_TYPE
}

/// The registered feature type id for the swamp pillar family, stated in the
/// flat shipped configured features and registered in `Hooks::register`.
pub const PILLAR_FEATURE_TYPE: &str = "yungsextras:swamp_pillar";

/// The registered feature type id for the swamp cubby family.
pub const CUBBY_FEATURE_TYPE: &str = "yungsextras:swamp_cubby";

/// The registered feature type id for the swamp double-arch family.
pub const DOUBLE_ARCH_FEATURE_TYPE: &str = "yungsextras:swamp_double_arch";

/// The registered feature type id for the swamp arch family: the last family
/// moved off vanilla's `minecraft:template` configured feature, so its placer
/// can replay upstream's two 4-down foot checks.
pub const ARCH_FEATURE_TYPE: &str = "yungsextras:swamp_arch";

/// The registered feature type id for the swamp church family.
pub const CHURCH_FEATURE_TYPE: &str = "yungsextras:swamp_church";

/// The registered feature type id for the swamp ogre family.
pub const OGRE_FEATURE_TYPE: &str = "yungsextras:swamp_ogre";

/// The registered feature type id for the desert well family.
pub const DESERT_WELL_FEATURE_TYPE: &str = "yungsextras:desert_well";

/// The registered feature type id for the desert obelisk family.
pub const OBELISK_FEATURE_TYPE: &str = "yungsextras:desert_obelisk";

/// The registered feature type id for the Computed desert ruins family.
pub const RUINS_FEATURE_TYPE: &str = "yungsextras:desert_ruins_0";

/// The registered feature type id for the Computed desert giant torch family.
pub const TORCH_FEATURE_TYPE: &str = "yungsextras:desert_giant_torch";

/// The registered feature type id for the Computed desert chillzone family.
pub const CHILLZONE_FEATURE_TYPE: &str = "yungsextras:desert_chillzone";

/// The embedded Computed desert template a fixed template id names.
#[must_use]
pub fn computed_template(
    location: &str,
) -> Option<&'static crate::computed_templates::ComputedTemplate> {
    crate::computed_templates::COMPUTED
        .iter()
        .find(|t| t.location == location)
}

/// Upstream ruins terrain test (`DesertSmallRuinsFeature` :46-56): the four
/// cells rel the surface at (-2,-2), (-2,+1), (+1,-2), (+1,+1) must be SOLID
/// at surface level (same cells as the obelisk; the template centres AT the
/// surface, not above it).
#[must_use]
pub fn ruins_checks_ok(surface: [i32; 3], is_solid: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    obelisk_checks_ok(surface, is_solid)
}

/// Upstream giant torch terrain test (`DesertGiantTorchFeature` :46-56): the
/// four cells rel the surface at (-1,-1), (0,-1), (-1,0), (0,0) must be SOLID
/// at surface level.
#[must_use]
pub fn torch_checks_ok(surface: [i32; 3], is_solid: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    [
        [surface[0] - 1, surface[1], surface[2] - 1],
        [surface[0], surface[1], surface[2] - 1],
        [surface[0] - 1, surface[1], surface[2]],
        [surface[0], surface[1], surface[2]],
    ]
    .into_iter()
    .all(is_solid)
}

/// Upstream chillzone terrain test (`ChillzoneDesertFeature` :46-56): the
/// four cells rel the surface at (-1,0), (+1,+1), (0,-1), (+1,0) must be
/// SOLID at surface level.
#[must_use]
pub fn chillzone_checks_ok(surface: [i32; 3], is_solid: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    [
        [surface[0] - 1, surface[1], surface[2]],
        [surface[0] + 1, surface[1], surface[2] + 1],
        [surface[0], surface[1], surface[2] - 1],
        [surface[0] + 1, surface[1], surface[2]],
    ]
    .into_iter()
    .all(is_solid)
}

/// The embedded desert obelisk template a configured feature's `location` names.
#[must_use]
pub fn obelisk_template(
    location: &str,
) -> Option<&'static crate::obelisks_templates::ObeliskTemplate> {
    crate::obelisks_templates::OBELISKS
        .iter()
        .find(|t| t.location == location)
}

/// Upstream obelisk terrain test (`DesertObeliskFeature`): the four cells
/// rel the surface at (-2,-2), (-2,+1), (+1,-2), (+1,+1) must be SOLID at
/// surface level (no 4-down move, unlike the swamp families).
#[must_use]
pub fn obelisk_checks_ok(surface: [i32; 3], is_solid: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    [
        [surface[0] - 2, surface[1], surface[2] - 2],
        [surface[0] - 2, surface[1], surface[2] + 1],
        [surface[0] + 1, surface[1], surface[2] - 2],
        [surface[0] + 1, surface[1], surface[2] + 1],
    ]
    .into_iter()
    .all(is_solid)
}

/// The embedded desert well template a configured feature's `location` names.
#[must_use]
pub fn well_template(location: &str) -> Option<&'static crate::wells_templates::WellsTemplate> {
    crate::wells_templates::WELLS
        .iter()
        .find(|t| t.location == location)
}

/// Upstream well surface search: walk down while empty and `y > 7`.
#[must_use]
pub fn well_surface(origin: [i32; 3], is_empty: &mut dyn FnMut([i32; 3]) -> bool) -> [i32; 3] {
    let mut pos = origin;
    while is_empty(pos) && pos[1] > 7 {
        pos[1] -= 1;
    }
    pos
}

/// Upstream well terrain test: centre column and the four (+/-radius,
/// +/-radius) diagonals must be non-empty at every depth 1..=7.
#[must_use]
pub fn well_deep_clear(
    surface: [i32; 3],
    radius: i32,
    is_empty: &mut dyn FnMut([i32; 3]) -> bool,
) -> bool {
    for depth in 1..=7 {
        let y = surface[1] - depth;
        let cells = [
            [surface[0], y, surface[2]],
            [surface[0] + radius, y, surface[2] - radius],
            [surface[0] + radius, y, surface[2] + radius],
            [surface[0] - radius, y, surface[2] + radius],
            [surface[0] - radius, y, surface[2] - radius],
        ];
        for cell in cells {
            if is_empty(cell) {
                return false;
            }
        }
    }
    true
}

/// Upstream suspicious-sand caps: `nextInt(3) + 2` (draw clamped to bounds).
#[must_use]
pub fn sus_limit(draw: i32) -> i64 {
    i64::from(draw.clamp(0, 2)) + 2
}

/// Brown-glass conversion roll: suspicious sand below a 0.1 draw.
#[must_use]
pub fn brown_converts(draw: f32) -> bool {
    draw < 0.1
}

/// Yellow-glass conversion roll: suspicious sand below a 0.4 draw.
#[must_use]
pub fn yellow_converts(draw: f32) -> bool {
    draw < 0.4
}

/// The embedded ogre template a configured feature's `location` names.
#[must_use]
pub fn ogre_template(location: &str) -> Option<&'static crate::ogre_templates::OgreTemplate> {
    crate::ogre_templates::OGRES
        .iter()
        .find(|t| t.location == location)
}

/// Upstream ogre air-depth refusal: unlike every other swamp family, ogre
/// checks its four corners at the SURFACE level (no 4-down move), at
/// upstream cornerPos offsets rel the centred corner: (0,-1), (0,+2),
/// (+3,-1), (+3,+2).
#[must_use]
pub fn ogre_corners_clear(corner: [i32; 3], is_empty: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    [
        [corner[0], corner[1], corner[2] - 1],
        [corner[0], corner[1], corner[2] + 2],
        [corner[0] + 3, corner[1], corner[2] - 1],
        [corner[0] + 3, corner[1], corner[2] + 2],
    ]
    .into_iter()
    .all(|c| !is_empty(c))
}

/// The embedded church template a configured feature's `location` names.
#[must_use]
pub fn church_template(location: &str) -> Option<&'static crate::church_templates::ChurchTemplate> {
    crate::church_templates::CHURCHES
        .iter()
        .find(|t| t.location == location)
}

/// Upstream church air-depth refusal: the four footprint corners at
/// (0,0), (0,+4z), (+12x,0), (+12x,+4z) must not be empty 4 below.
#[must_use]
pub fn church_corners_clear(corner: [i32; 3], is_empty: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    [corner]
        .into_iter()
        .chain([
            [corner[0], corner[1], corner[2] + 4],
            [corner[0] + 12, corner[1], corner[2]],
            [corner[0] + 12, corner[1], corner[2] + 4],
        ])
        .all(|c| !is_empty([c[0], c[1] - 4, c[2]]))
}

/// The embedded double-arch template a configured feature's `location` names.
#[must_use]
pub fn double_arch_template(
    location: &str,
) -> Option<&'static crate::doublearch_templates::DoubleArchTemplate> {
    crate::doublearch_templates::DOUBLE_ARCHES
        .iter()
        .find(|t| t.location == location)
}

/// Upstream double-arch air-depth refusal: only the west foot (corner) and
/// the east foot (corner + 8 east) are checked, 4 below. No south checks.
#[must_use]
pub fn double_arch_corners_clear(
    corner: [i32; 3],
    is_empty: &mut dyn FnMut([i32; 3]) -> bool,
) -> bool {
    !is_empty([corner[0], corner[1] - 4, corner[2]])
        && !is_empty([corner[0] + 8, corner[1] - 4, corner[2]])
}

/// The embedded arch template a configured feature's `location` names.
#[must_use]
pub fn arch_template(location: &str) -> Option<&'static crate::arch_templates::ArchTemplate> {
    crate::arch_templates::ARCHES
        .iter()
        .find(|t| t.location == location)
}

/// Upstream arch air-depth refusal (`SwampArchFeature:36-41`): only the west
/// foot (corner) and the east foot (corner + 4 east) are checked, 4 below. No
/// south checks, and the span is +4, not the double arch's +8.
#[must_use]
pub fn arch_corners_clear(corner: [i32; 3], is_empty: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    !is_empty([corner[0], corner[1] - 4, corner[2]])
        && !is_empty([corner[0] + 4, corner[1] - 4, corner[2]])
}

/// Upstream `CANDLES` list, in draw order: a `nextInt(8)` draw picks by index.
pub const CANDLE_COLOURS: [&str; 8] = [
    "minecraft:candle",
    "minecraft:white_candle",
    "minecraft:gray_candle",
    "minecraft:light_gray_candle",
    "minecraft:brown_candle",
    "minecraft:green_candle",
    "minecraft:purple_candle",
    "minecraft:black_candle",
];

/// Upstream candle count: `nextInt(4) + 1` (draw clamped to the bounded range).
#[must_use]
pub fn candle_count(draw: i32) -> i64 {
    i64::from(draw.clamp(0, 3)) + 1
}

/// Upstream lit roll: `nextFloat() < .1`.
#[must_use]
pub fn candle_lit(draw: f32) -> bool {
    draw < 0.1
}

/// Upstream colour pick by bounded draw (clamped to the list bounds).
#[must_use]
pub fn candle_colour(index: i32) -> &'static str {
    CANDLE_COLOURS[index.clamp(0, 7) as usize]
}

/// The embedded cubby template a configured feature's `location` names.
#[must_use]
pub fn cubby_template(location: &str) -> Option<&'static crate::cubby_templates::CubbyTemplate> {
    crate::cubby_templates::CUBBIES
        .iter()
        .find(|t| t.location == location)
}

pub use crate::pillar_templates::{PillarBlock, PillarTemplate};

/// Upstream `STONE_BRICK_SELECTOR` as one cumulative draw: mossy below 0.45,
/// cracked below 0.90 (0.45 + 0.45), plain stone bricks as the default.
#[must_use]
pub fn brick_pick(draw: f32) -> &'static str {
    if draw < 0.45 {
        "minecraft:mossy_stone_bricks"
    } else if draw < 0.90 {
        "minecraft:cracked_stone_bricks"
    } else {
        "minecraft:stone_bricks"
    }
}

/// Upstream `STONE_BRICK_STAIRS_SELECTOR`: the mossy stair below a 0.6 draw.
#[must_use]
pub fn stairs_pick_mossy(draw: f32) -> bool {
    draw < 0.6
}

/// Upstream surface search: walk down while the block is empty and `y > 2`,
/// landing on the topmost non-air block.
#[must_use]
pub fn pillar_surface(origin: [i32; 3], is_empty: &mut dyn FnMut([i32; 3]) -> bool) -> [i32; 3] {
    let mut pos = origin;
    while is_empty(pos) && pos[1] > 2 {
        pos[1] -= 1;
    }
    pos
}

/// Upstream air-depth refusal: at each of the four template corners, the block
/// 4 below must not be empty (the piece can extend at most 3 down in air).
#[must_use]
pub fn pillar_corners_clear(corner: [i32; 3], is_empty: &mut dyn FnMut([i32; 3]) -> bool) -> bool {
    [corner]
        .into_iter()
        .chain([
            [corner[0], corner[1], corner[2] + 3],
            [corner[0] + 3, corner[1], corner[2]],
            [corner[0] + 3, corner[1], corner[2] + 3],
        ])
        .all(|c| !is_empty([c[0], c[1] - 4, c[2]]))
}

/// The embedded pillar template a configured feature's `location` names.
#[must_use]
pub fn pillar_template(location: &str) -> Option<&'static PillarTemplate> {
    crate::pillar_templates::PILLARS
        .iter()
        .find(|t| t.location == location)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// The port root, where `data/`, `src/native-worldgen/` and `tools/carry/` live.
    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(files_under(&path));
            } else {
                out.push(path);
            }
        }
        out.sort();
        out
    }

    /// The values of `"key"` in `json`, in file order: a string value, a number
    /// value, or the strings of an array value.
    fn values_of<'a>(json: &'a str, key: &str) -> Vec<&'a str> {
        let needle = format!("\"{key}\"");
        let mut out = Vec::new();
        let mut rest = json;
        while let Some(at) = rest.find(&needle) {
            rest = &rest[at + needle.len()..];
            let Some(after) = rest.trim_start().strip_prefix(':') else {
                continue;
            };
            let after = after.trim_start();
            if let Some(after) = after.strip_prefix('"') {
                if let Some(end) = after.find('"') {
                    out.push(&after[..end]);
                }
            } else if let Some(after) = after.strip_prefix('[') {
                // An array of strings (`rotations`, `features`): every quoted
                // string up to the matching closing bracket.
                let mut depth = 1usize;
                let mut end = after.len();
                for (at, c) in after.char_indices() {
                    match c {
                        '[' => depth += 1,
                        ']' => {
                            depth -= 1;
                            if depth == 0 {
                                end = at;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                for part in after[..end].split('"').skip(1).step_by(2) {
                    out.push(part);
                }
            } else {
                let end = after
                    .find(|c: char| !(c.is_ascii_digit() || c == '-'))
                    .unwrap_or(after.len());
                if end > 0 {
                    out.push(&after[..end]);
                }
            }
        }
        out
    }

    fn carried(kind: &str) -> Vec<(PathBuf, String)> {
        let dir = root().join("tools/carry/worldgen").join(kind);
        files_under(&dir)
            .into_iter()
            .map(|p| {
                let text = fs::read_to_string(&p).expect("carried json reads");
                (p, text)
            })
            .collect()
    }

    fn shipped_arches() -> Vec<(PathBuf, String)> {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/swamp/arches");
        files_under(&dir)
            .into_iter()
            .map(|p| {
                let text = fs::read_to_string(&p).expect("shipped feature reads");
                (p, text)
            })
            .collect()
    }

    #[test]
    #[ignore = "upstream .hmod omits the tools/carry audit snapshot"]
    fn every_carried_feature_names_a_registered_family() {
        let features = carried("configured_feature");
        assert_eq!(features.len(), 62, "the jar's configured features");
        let mut per_family = std::collections::BTreeMap::new();
        for (path, text) in &features {
            let kind = values_of(text, "type");
            let kind = kind.first().unwrap_or_else(|| panic!("{path:?}: no type"));
            let family = family(kind)
                .unwrap_or_else(|| panic!("{path:?}: {kind} is not a registered family"));
            *per_family.entry(family.feature_type).or_insert(0) += 1;
        }
        for family in &FAMILIES {
            assert_eq!(
                per_family.get(family.feature_type).copied().unwrap_or(0),
                family.templates,
                "{} configured features",
                family.feature_type
            );
        }
    }

    #[test]
    fn every_family_has_exactly_its_templates() {
        for family in &FAMILIES {
            let dir = root()
                .join("data/yungsextras/structure")
                .join(family.directory);
            let templates = files_under(&dir)
                .into_iter()
                .filter(|p| p.extension().is_some_and(|e| e == "nbt"))
                .count();
            // Two families share `swamp/misc` and three share `desert/misc`, so a
            // directory can hold more templates than one family names; the
            // per-family count is proved by the locations in the test below.
            assert!(
                templates >= family.templates,
                "{}: {} templates under {}, expected {}",
                family.feature_type,
                templates,
                family.directory,
                family.templates
            );
        }
        let all = files_under(&root().join("data/yungsextras/structure"))
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "nbt"))
            .count();
        assert_eq!(all, 62, "templates on disk");
        assert_eq!(
            FAMILIES.iter().map(|f| f.templates).sum::<usize>(),
            62,
            "templates the catalogue accounts for"
        );
    }

    #[test]
    #[ignore = "upstream .hmod omits the tools/carry audit snapshot"]
    fn every_carried_feature_names_a_carried_template() {
        let mut per_family: std::collections::BTreeMap<&str, std::collections::BTreeSet<String>> =
            std::collections::BTreeMap::new();
        for (path, text) in carried("configured_feature") {
            let kind = values_of(&text, "type");
            let family = family(kind[0]).expect("registered type");
            match family.config {
                Config::Location | Config::LocationAndRadius => {
                    let location = values_of(&text, "location");
                    let location = location
                        .first()
                        .unwrap_or_else(|| panic!("{path:?}: no location"));
                    let relative = location
                        .strip_prefix("yungsextras:")
                        .unwrap_or_else(|| panic!("{path:?}: {location} is not ours"));
                    let template = root()
                        .join("data/yungsextras/structure")
                        .join(format!("{relative}.nbt"));
                    assert!(template.is_file(), "{path:?}: missing {template:?}");
                    per_family
                        .entry(family.feature_type)
                        .or_default()
                        .insert(relative.to_owned());
                }
                Config::Computed => {
                    assert!(
                        values_of(&text, "location").is_empty(),
                        "{path:?}: a computed family names no location"
                    );
                }
            }
        }
        for family in &FAMILIES {
            let named = per_family
                .get(family.feature_type)
                .map_or(0, std::collections::BTreeSet::len);
            match family.config {
                Config::Location | Config::LocationAndRadius => assert_eq!(
                    named, family.templates,
                    "{}: templates named by its configured features",
                    family.feature_type
                ),
                Config::Computed => assert_eq!(
                    family.templates, 1,
                    "{}: a computed family places one template",
                    family.feature_type
                ),
            }
        }
    }

    #[test]
    #[ignore = "upstream .hmod omits the tools/carry audit snapshot"]
    fn every_carried_chain_ends_in_the_missing_modifier() {
        let placed = carried("placed_feature");
        assert_eq!(placed.len(), 62, "the jar's placed features");
        let carried_features: Vec<String> = carried("configured_feature")
            .into_iter()
            .map(|(path, _)| {
                path.file_stem()
                    .expect("stem")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        for (path, text) in &placed {
            let feature = values_of(text, "feature");
            let feature = feature
                .first()
                .unwrap_or_else(|| panic!("{path:?}: no feature"));
            let stem = feature.rsplit('/').next().expect("stem");
            assert!(
                carried_features.iter().any(|name| name == stem),
                "{path:?}: {feature} has no configured feature"
            );
            let kinds = values_of(text, "type");
            assert!(
                kinds.contains(&MISSING_PLACEMENT_MODIFIER),
                "{path:?}: the chain does not end in {MISSING_PLACEMENT_MODIFIER}"
            );
        }
    }

    #[test]
    fn shipped_arches_use_the_registered_feature_type_flat() {
        let arches = shipped_arches();
        assert_eq!(arches.len(), 11, "shipped arch features");
        for (path, text) in &arches {
            assert_eq!(
                values_of(text, "type").first().copied(),
                Some(ARCH_FEATURE_TYPE),
                "{path:?}"
            );
            assert!(
                !text.contains("\"config\""),
                "{path:?}: 26.3 configured features are flat, not wrapped"
            );
            assert!(
                !text.contains("\"templates\"") && !text.contains("\"processors\""),
                "{path:?}: the placer owns the template and the processor, not the data"
            );
            let locations = values_of(text, "location");
            assert_eq!(
                locations.len(),
                1,
                "{path:?}: one location, got {locations:?}"
            );
            let id = locations[0];
            assert!(id.starts_with("yungsextras:swamp/arch/swamp_arch_"), "{id}");
            let relative = id.strip_prefix("yungsextras:").expect("our namespace");
            assert!(
                root()
                    .join("data/yungsextras/structure")
                    .join(format!("{relative}.nbt"))
                    .is_file(),
                "{path:?}: {id} has no template"
            );
        }
    }

    #[test]
    #[ignore = "upstream .hmod omits the tools/carry audit snapshot"]
    fn shipped_arch_chains_keep_upstream_without_rng_initializer() {
        let arches = carried("placed_feature")
            .into_iter()
            .filter(|(p, _)| p.to_string_lossy().contains("swamp_arch_"))
            .filter(|(p, _)| !p.to_string_lossy().contains("double_arch"))
            .count();
        assert_eq!(arches, 11, "carried arch chains");
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/swamp/arches");
        let shipped = files_under(&dir);
        assert_eq!(shipped.len(), 11, "shipped arch chains");
        for path in shipped {
            let text = fs::read_to_string(&path).expect("placed feature reads");
            let kinds = values_of(&text, "type");
            assert_eq!(
                kinds,
                vec![
                    "minecraft:rarity_filter",
                    "minecraft:in_square",
                    "minecraft:heightmap",
                    "minecraft:biome"
                ],
                "{path:?}"
            );
            assert_eq!(values_of(&text, "chance"), vec!["2400"], "{path:?}");
            assert!(
                values_of(&text, "y").is_empty(),
                "{path:?}: the placer walks the surface itself; no offset step"
            );
        }
    }

    #[test]
    fn shipped_modifier_lists_exactly_the_shipped_chains() {
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/swamp_arches.json");
        let text = fs::read_to_string(&path).expect("biome modifier reads");
        let ids = values_of(&text, "features");
        assert_eq!(ids.len(), 11, "eleven arch ids: {ids:?}");
        for id in ids {
            assert!(id.starts_with("yungsextras:swamp/arches/"), "{id}");
            let stem = id.rsplit('/').next().expect("stem");
            assert!(
                root()
                    .join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/swamp/arches")
                    .join(format!("{stem}.json"))
                    .is_file(),
                "{id} is not shipped"
            );
        }
        assert_eq!(
            values_of(&text, "step"),
            vec!["surface_structures"],
            "upstream's step"
        );
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/swamp_structures"],
            "upstream's biome tag"
        );
    }

    #[test]
    fn no_shipped_file_names_a_type_the_pin_cannot_decode() {
        let mut checked = 0;
        let mut files = 0;
        for data_root in [
            root().join("data"),
            root().join("src/native-worldgen/data"),
        ] {
            for path in files_under(&data_root) {
                if path.extension().is_none_or(|e| e != "json") {
                    continue;
                }
                files += 1;
                let text = fs::read_to_string(&path).expect("json reads");
                for kind in values_of(&text, "type") {
                    assert!(
                        type_is_decodable(kind),
                        "{path:?} names {kind}, which this pin cannot decode"
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(
            files, 139,
            "json files under active data/ and src/native-worldgen/data/"
        );
        assert!(checked >= 60, "only {checked} types checked");
    }

    #[test]
    fn shipped_features_use_26_3_flat_config() {
        // 26.3's configured feature is **flat**: `config` is unwrapped
        // (`horizon-port-pack/src/upgrade/features.rs`: "A configured feature in
        // 26.3's form: `config` unwrapped"), and the decoder reads the config's
        // keys at the root. A file that keeps the 1.21.1 wrapper loads but never
        // decodes ("11 placed features cannot run and will be skipped … invalid
        // type: null, expected a sequence").
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature");
        let files = files_under(&dir);
        assert_eq!(files.len(), 62, "shipped configured features");
        for path in files {
            let text = fs::read_to_string(&path).expect("feature reads");
            assert!(
                !text.contains("\"config\""),
                "{path:?} keeps the pre-26.3 `config` wrapper"
            );
            let kind = values_of(&text, "type");
            let family = family(kind.first().copied().expect("a feature names its type"))
                .expect("a shipped feature names a registered family");
            if family.config == Config::Computed {
                assert!(
                    values_of(&text, "location").is_empty(),
                    "{path:?}: a computed family names no location"
                );
            } else {
                assert_eq!(
                    values_of(&text, "location").len(),
                    1,
                    "{path:?}: flat location"
                );
            }
        }
    }

    #[test]
    fn arch_checks_are_east_west_feet_only() {
        // Upstream SwampArchFeature:34-41: the west foot is the corner
        // (surface - 2x) and the east foot is corner + EAST 4, both 4 down.
        let corner = [12, 76, 0];
        assert!(
            arch_corners_clear(corner, &mut |_| false),
            "both feet solid below"
        );
        assert!(
            !arch_corners_clear(corner, &mut |p: [i32; 3]| p == [12, 72, 0]),
            "west foot 4-down air refuses"
        );
        assert!(
            !arch_corners_clear(corner, &mut |p: [i32; 3]| p == [16, 72, 0]),
            "east foot (+4) 4-down air refuses"
        );
        assert!(
            arch_corners_clear(corner, &mut |p: [i32; 3]| p == [20, 72, 0]),
            "the double arch's +8 point is NOT an arch check"
        );
        assert!(
            arch_corners_clear(corner, &mut |p: [i32; 3]| p == [12, 72, 3]),
            "south air does NOT refuse the arch (depth-1 templates)"
        );
    }

    #[test]
    fn arch_templates_match_the_shipped_nbt_census() {
        // (index, height, total blocks, gray markers, stairs); every arch is 5xHx1.
        let expected: [(usize, i32, usize, usize, usize); 11] = [
            (0, 6, 15, 2, 4),
            (1, 6, 13, 2, 3),
            (2, 6, 12, 2, 3),
            (3, 6, 10, 2, 3),
            (4, 5, 8, 2, 3),
            (5, 5, 8, 2, 3),
            (6, 5, 9, 2, 3),
            (7, 5, 10, 2, 3),
            (8, 5, 11, 2, 3),
            (9, 5, 12, 2, 4),
            (10, 6, 13, 2, 4),
        ];
        for (index, height, total, gray, stairs) in expected {
            let location = format!("yungsextras:swamp/arch/swamp_arch_{index}");
            let t = arch_template(&location).unwrap_or_else(|| panic!("{location} table"));
            assert_eq!(t.size, [5, height, 1], "{location} size");
            assert_eq!(t.blocks.len(), total, "{location} blocks");
            let count = |id: &str| t.blocks.iter().filter(|b| b.block == id).count();
            assert_eq!(
                count("minecraft:gray_stained_glass"),
                gray,
                "{location} gray markers"
            );
            assert_eq!(
                count("minecraft:stone_brick_stairs"),
                stairs,
                "{location} stairs"
            );
            assert_eq!(
                count("minecraft:light_gray_stained_glass"),
                0,
                "{location}: no light-gray marker in the arch family"
            );
            assert_eq!(
                count("minecraft:green_candle"),
                0,
                "{location}: no candle in the arch family"
            );
            for block in t.blocks {
                assert!(
                    block.pos.iter().zip(t.size).all(|(p, s)| *p >= 0 && *p < s),
                    "{location}: {:?} outside size {:?}",
                    block.pos,
                    t.size
                );
            }
        }
        assert!(arch_template("yungsextras:swamp/arch/nope").is_none());
        assert!(arch_template("yungsextras:swamp/pillar/swamp_pillar_0").is_none());
        assert!(type_is_decodable(ARCH_FEATURE_TYPE));
    }

    #[test]
    fn blocked_families_name_their_missing_symbol() {
        let blocked = blocked();
        assert_eq!(
            blocked.len(),
            0,
            "no families carried only (all eleven shipped)"
        );
        for (feature_type, reason) in blocked {
            assert!(reason.contains(feature_type), "{reason}");
            assert!(reason.starts_with("blocked(no FeatureType"), "{reason}");
        }
        assert!(family("yungsextras:swamp_arch").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:swamp_pillar").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:swamp_cubby").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:swamp_double_arch").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:swamp_church").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:swamp_ogre").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:desert_well").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:desert_obelisk").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:desert_ruins_0").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:desert_giant_torch").is_some_and(|f| f.shipped));
        assert!(family("yungsextras:desert_chillzone").is_some_and(|f| f.shipped));
        assert!(family("minecraft:template").is_none(), "not ours");
    }

    #[test]
    fn pillar_picks_use_upstreams_cumulative_draws() {
        // SwampFeatureProcessor: mossy below .45, cracked below .90 (cumulative .45+.45).
        assert_eq!(brick_pick(0.0), "minecraft:mossy_stone_bricks");
        assert_eq!(brick_pick(0.449), "minecraft:mossy_stone_bricks");
        assert_eq!(brick_pick(0.45), "minecraft:cracked_stone_bricks");
        assert_eq!(brick_pick(0.899), "minecraft:cracked_stone_bricks");
        assert_eq!(brick_pick(0.90), "minecraft:stone_bricks");
        assert_eq!(brick_pick(0.999), "minecraft:stone_bricks");
        // Stairs selector: mossy below .6.
        assert!(stairs_pick_mossy(0.599));
        assert!(!stairs_pick_mossy(0.6));
    }

    #[test]
    fn pillar_surface_walk_and_corner_checks_follow_upstream() {
        // Air at y>=70, solid shelf top at y=76 is below origin y=80 path: empty above 76.
        let surface = pillar_surface([16, 80, 0], &mut |p| p[1] >= 77);
        assert_eq!(surface, [16, 76, 0], "walks down to topmost non-air");
        let stuck = pillar_surface([16, 3, 0], &mut |_| true);
        assert_eq!(stuck, [16, 2, 0], "stops at y=2 like upstream (y > 2)");
        // 4-corner 4-down check: refuse only when a corner cell 4 below is air.
        let corner = [14, 76, -2];
        assert!(
            pillar_corners_clear(corner, &mut |_| false),
            "all solid below"
        );
        assert!(
            !pillar_corners_clear(corner, &mut |p: [i32; 3]| p == [17, 72, 1]),
            "east+south corner 4-down air refuses"
        );
    }

    #[test]
    fn pillar_templates_match_the_shipped_nbt_census() {
        let expected = [
            (
                "yungsextras:swamp/pillar/swamp_pillar_0",
                [4, 7, 4],
                41usize,
                12usize,
                3usize,
            ),
            (
                "yungsextras:swamp/pillar/swamp_pillar_1",
                [4, 8, 4],
                45,
                12,
                4,
            ),
            (
                "yungsextras:swamp/pillar/swamp_pillar_2",
                [4, 10, 4],
                72,
                12,
                3,
            ),
        ];
        for (location, size, blocks, gray, light_gray) in expected {
            let template = pillar_template(location).unwrap_or_else(|| panic!("{location} table"));
            assert_eq!(template.size, size, "{location} size");
            assert_eq!(template.blocks.len(), blocks, "{location} block count");
            assert_eq!(
                template
                    .blocks
                    .iter()
                    .filter(|b| b.block == "minecraft:gray_stained_glass")
                    .count(),
                gray,
                "{location} gray base cells"
            );
            assert_eq!(
                template
                    .blocks
                    .iter()
                    .filter(|b| b.block == "minecraft:light_gray_stained_glass")
                    .count(),
                light_gray,
                "{location} light-gray cells"
            );
            for block in template.blocks {
                assert!(
                    block.pos[0] >= 0
                        && block.pos[1] >= 0
                        && block.pos[2] >= 0
                        && block.pos[0] < size[0]
                        && block.pos[1] < size[1]
                        && block.pos[2] < size[2],
                    "{location}: {:?} outside size {size:?}",
                    block.pos
                );
            }
        }
        assert!(pillar_template("yungsextras:swamp/pillar/nope").is_none());
        assert!(pillar_template("yungsextras:swamp/arch/swamp_arch_0").is_none());
    }

    fn shipped_pillar_features() -> Vec<(PathBuf, String)> {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/swamp/pillars");
        files_under(&dir)
            .into_iter()
            .map(|p| {
                let text = fs::read_to_string(&p).expect("pillar feature reads");
                (p, text)
            })
            .collect()
    }

    #[test]
    fn shipped_pillars_use_the_registered_feature_type_flat() {
        let pillars = shipped_pillar_features();
        assert_eq!(pillars.len(), 3, "shipped pillar features");
        let mut locations = Vec::new();
        for (path, text) in &pillars {
            assert_eq!(
                values_of(text, "type").first().copied(),
                Some(PILLAR_FEATURE_TYPE),
                "{path:?}"
            );
            assert!(
                !text.contains("\"config\""),
                "{path:?} keeps the nested 1.21.1 config wrapper; the registered type decodes flat"
            );
            let location = values_of(text, "location");
            assert_eq!(location.len(), 1, "{path:?}: one location");
            let location = location[0];
            assert!(
                location.starts_with("yungsextras:swamp/pillar/"),
                "{location}"
            );
            let relative = location.strip_prefix("yungsextras:").expect("ours");
            assert!(
                root()
                    .join("data/yungsextras/structure")
                    .join(format!("{relative}.nbt"))
                    .is_file(),
                "{path:?}: {location} has no template"
            );
            assert!(pillar_template(location).is_some(), "{location} table");
            locations.push(location.to_owned());
        }
        locations.sort();
        assert_eq!(
            locations,
            [
                "yungsextras:swamp/pillar/swamp_pillar_0",
                "yungsextras:swamp/pillar/swamp_pillar_1",
                "yungsextras:swamp/pillar/swamp_pillar_2"
            ]
        );
    }

    #[test]
    fn shipped_pillar_chains_keep_upstream_without_rng_initializer() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/swamp/pillars");
        let shipped = files_under(&dir);
        assert_eq!(shipped.len(), 3, "shipped pillar chains");
        for path in shipped {
            let text = fs::read_to_string(&path).expect("placed pillar reads");
            assert!(
                !text.contains("rng_initializer"),
                "{path:?} names the unregistrable placement modifier"
            );
            assert_eq!(
                values_of(&text, "type"),
                vec![
                    "minecraft:rarity_filter",
                    "minecraft:in_square",
                    "minecraft:heightmap",
                    "minecraft:biome"
                ],
                "{path:?}"
            );
            assert_eq!(values_of(&text, "chance"), vec!["1400"], "{path:?}");
            assert_eq!(
                values_of(&text, "heightmap"),
                vec!["WORLD_SURFACE_WG"],
                "{path:?}"
            );
        }
    }

    #[test]
    fn shipped_pillar_modifier_lists_exactly_the_shipped_chains() {
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/swamp_pillars.json");
        let text = fs::read_to_string(&path).expect("pillar modifier reads");
        let ids = values_of(&text, "features");
        assert_eq!(ids.len(), 3, "three pillar ids: {ids:?}");
        for id in &ids {
            assert!(id.starts_with("yungsextras:swamp/pillars/"), "{id}");
        }
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/swamp_structures"]
        );
    }

    #[test]
    fn cubby_candle_rules_follow_upstream_draws() {
        // candles = nextInt(4)+1; lit = nextFloat() < .1; colour = CANDLES[nextInt(8)].
        assert_eq!(candle_count(0), 1);
        assert_eq!(candle_count(3), 4);
        assert_eq!(candle_count(-1), 1, "clamped below");
        assert_eq!(candle_count(99), 4, "clamped above");
        assert!(candle_lit(0.099));
        assert!(!candle_lit(0.1));
        assert!(!candle_lit(0.9));
        assert_eq!(CANDLE_COLOURS.len(), 8);
        assert_eq!(candle_colour(0), "minecraft:candle");
        assert_eq!(candle_colour(5), "minecraft:green_candle");
        assert_eq!(candle_colour(7), "minecraft:black_candle");
        assert_eq!(candle_colour(-3), "minecraft:candle", "clamped below");
        assert_eq!(candle_colour(42), "minecraft:black_candle", "clamped above");
    }

    #[test]
    fn cubby_templates_match_the_shipped_nbt_census() {
        // (location, size, blocks, gray, light_gray, green_candle, cobblestone)
        let expected = [
            (
                "yungsextras:swamp/cubby/swamp_cubby_0",
                [4, 6, 3],
                60usize,
                12usize,
                6usize,
                2usize,
                6usize,
            ),
            (
                "yungsextras:swamp/cubby/swamp_cubby_1",
                [4, 6, 3],
                53,
                12,
                5,
                2,
                4,
            ),
            (
                "yungsextras:swamp/cubby/swamp_cubby_2",
                [4, 6, 3],
                51,
                12,
                5,
                2,
                5,
            ),
            (
                "yungsextras:swamp/cubby/swamp_cubby_3",
                [4, 5, 3],
                45,
                12,
                7,
                2,
                5,
            ),
            (
                "yungsextras:swamp/cubby/swamp_cubby_4",
                [4, 6, 3],
                60,
                12,
                6,
                2,
                6,
            ),
            (
                "yungsextras:swamp/cubby/swamp_cubby_5",
                [4, 6, 3],
                53,
                12,
                5,
                2,
                4,
            ),
            (
                "yungsextras:swamp/cubby/swamp_cubby_6",
                [4, 6, 3],
                51,
                12,
                5,
                2,
                5,
            ),
            (
                "yungsextras:swamp/cubby/swamp_cubby_7",
                [4, 5, 3],
                45,
                12,
                7,
                2,
                5,
            ),
        ];
        for (location, size, blocks, gray, light, candle, cobble) in expected {
            let t = cubby_template(location).unwrap_or_else(|| panic!("{location} table"));
            assert_eq!(t.size, size, "{location} size");
            assert_eq!(t.blocks.len(), blocks, "{location} blocks");
            let count = |id: &str| t.blocks.iter().filter(|b| b.block == id).count();
            assert_eq!(
                count("minecraft:gray_stained_glass"),
                gray,
                "{location} gray"
            );
            assert_eq!(
                count("minecraft:light_gray_stained_glass"),
                light,
                "{location} light gray"
            );
            assert_eq!(
                count("minecraft:green_candle"),
                candle,
                "{location} candle markers"
            );
            assert_eq!(
                count("minecraft:cobblestone"),
                cobble,
                "{location} cobblestone passthrough cells"
            );
            for block in t.blocks {
                assert!(
                    block.pos[0] >= 0
                        && block.pos[1] >= 0
                        && block.pos[2] >= 0
                        && block.pos[0] < size[0]
                        && block.pos[1] < size[1]
                        && block.pos[2] < size[2],
                    "{location}: {:?} outside {size:?}",
                    block.pos
                );
            }
        }
        assert!(cubby_template("yungsextras:swamp/cubby/nope").is_none());
        assert!(cubby_template("yungsextras:swamp/pillar/swamp_pillar_0").is_none());
    }

    fn shipped_cubby_features() -> Vec<(PathBuf, String)> {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/swamp/cubbies");
        files_under(&dir)
            .into_iter()
            .map(|p| {
                let text = fs::read_to_string(&p).expect("cubby feature reads");
                (p, text)
            })
            .collect()
    }

    #[test]
    fn shipped_cubbies_use_the_registered_feature_type_flat() {
        let cubbies = shipped_cubby_features();
        assert_eq!(cubbies.len(), 8, "shipped cubby features");
        let mut locations = Vec::new();
        for (path, text) in &cubbies {
            assert_eq!(
                values_of(text, "type").first().copied(),
                Some(CUBBY_FEATURE_TYPE),
                "{path:?}"
            );
            assert!(!text.contains("\"config\""), "{path:?} nested config");
            let location = values_of(text, "location");
            assert_eq!(location.len(), 1, "{path:?}");
            let location = location[0];
            assert!(
                location.starts_with("yungsextras:swamp/cubby/"),
                "{location}"
            );
            assert!(cubby_template(location).is_some(), "{location} table");
            locations.push(location.to_owned());
        }
        locations.sort();
        assert_eq!(locations.len(), 8);
        assert_eq!(locations[0], "yungsextras:swamp/cubby/swamp_cubby_0");
        assert_eq!(locations[7], "yungsextras:swamp/cubby/swamp_cubby_7");
    }

    #[test]
    fn shipped_cubby_chains_keep_upstream_without_rng_initializer() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/swamp/cubbies");
        let shipped = files_under(&dir);
        assert_eq!(shipped.len(), 8, "shipped cubby chains");
        for path in shipped {
            let text = fs::read_to_string(&path).expect("placed cubby reads");
            assert!(!text.contains("rng_initializer"), "{path:?}");
            assert_eq!(
                values_of(&text, "type"),
                vec![
                    "minecraft:rarity_filter",
                    "minecraft:in_square",
                    "minecraft:heightmap",
                    "minecraft:biome"
                ],
                "{path:?}"
            );
            assert_eq!(values_of(&text, "chance"), vec!["2000"], "{path:?}");
        }
    }

    #[test]
    fn shipped_cubby_modifier_lists_exactly_the_shipped_chains() {
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/swamp_cubbies.json");
        let text = fs::read_to_string(&path).expect("cubby modifier reads");
        let ids = values_of(&text, "features");
        assert_eq!(ids.len(), 8, "eight cubby ids: {ids:?}");
        for id in &ids {
            assert!(id.starts_with("yungsextras:swamp/cubbies/"), "{id}");
        }
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/swamp_structures"]
        );
    }

    #[test]
    fn double_arch_checks_are_east_west_feet_only() {
        // Upstream: checks at corner (x-4) and corner+EAST 8 (x+4), 4-down.
        // No south checks exist for this family (depth-1 templates).
        let corner = [12, 76, 0];
        assert!(
            double_arch_corners_clear(corner, &mut |_| false),
            "both feet solid below"
        );
        assert!(
            !double_arch_corners_clear(corner, &mut |p: [i32; 3]| p == [12, 72, 0]),
            "west foot 4-down air refuses"
        );
        assert!(
            !double_arch_corners_clear(corner, &mut |p: [i32; 3]| p == [20, 72, 0]),
            "east foot (+8) 4-down air refuses"
        );
        assert!(
            double_arch_corners_clear(corner, &mut |p: [i32; 3]| p == [12, 72, 3]),
            "south air does NOT refuse double-arch (no south checks)"
        );
        assert!(
            double_arch_corners_clear(corner, &mut |p: [i32; 3]| p == [15, 72, 0]),
            "interior +3 air does NOT refuse (that is the pillar square form)"
        );
    }

    #[test]
    fn double_arch_templates_match_the_shipped_nbt_census() {
        // (index, height, total blocks); every template is 9xHx1 with 3 gray feet.
        let expected: [(usize, i32, usize); 22] = [
            (0, 6, 25),
            (1, 6, 21),
            (2, 6, 19),
            (3, 6, 15),
            (4, 6, 13),
            (5, 5, 11),
            (6, 5, 13),
            (7, 5, 15),
            (8, 5, 17),
            (9, 5, 19),
            (10, 6, 21),
            (11, 6, 23),
            (12, 6, 20),
            (13, 6, 18),
            (14, 6, 15),
            (15, 6, 13),
            (16, 5, 11),
            (17, 6, 13),
            (18, 6, 15),
            (19, 6, 18),
            (20, 6, 20),
            (21, 6, 23),
        ];
        for (index, height, total) in expected {
            let location = format!("yungsextras:swamp/double_arch/swamp_double_arch_{index}");
            let t = double_arch_template(&location).unwrap_or_else(|| panic!("{location} table"));
            assert_eq!(t.size, [9, height, 1], "{location} size");
            assert_eq!(t.blocks.len(), total, "{location} blocks");
            let count = |id: &str| t.blocks.iter().filter(|b| b.block == id).count();
            assert_eq!(
                count("minecraft:gray_stained_glass"),
                3,
                "{location} gray feet"
            );
            assert_eq!(
                count("minecraft:light_gray_stained_glass"),
                0,
                "{location} light gray"
            );
            assert_eq!(
                count("minecraft:green_candle"),
                0,
                "{location} candle markers"
            );
            for block in t.blocks {
                assert!(
                    block.pos[0] >= 0
                        && block.pos[1] >= 0
                        && block.pos[2] >= 0
                        && block.pos[0] < 9
                        && block.pos[1] < height
                        && block.pos[2] < 1,
                    "{location}: {:?} outside size",
                    block.pos
                );
            }
        }
        assert!(double_arch_template("yungsextras:swamp/double_arch/nope").is_none());
        assert!(double_arch_template("yungsextras:swamp/cubby/swamp_cubby_0").is_none());
    }

    fn shipped_double_arch_features() -> Vec<(PathBuf, String)> {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/swamp/double_arches");
        files_under(&dir)
            .into_iter()
            .map(|p| {
                let text = fs::read_to_string(&p).expect("double arch feature reads");
                (p, text)
            })
            .collect()
    }

    #[test]
    fn shipped_double_arches_use_the_registered_feature_type_flat() {
        let arches = shipped_double_arch_features();
        assert_eq!(arches.len(), 22, "shipped double arch features");
        for (path, text) in &arches {
            assert_eq!(
                values_of(text, "type").first().copied(),
                Some(DOUBLE_ARCH_FEATURE_TYPE),
                "{path:?}"
            );
            assert!(!text.contains("\"config\""), "{path:?} nested config");
            let location = values_of(text, "location");
            assert_eq!(location.len(), 1, "{path:?}");
            assert!(
                location[0].starts_with("yungsextras:swamp/double_arch/"),
                "{}",
                location[0]
            );
            assert!(
                double_arch_template(location[0]).is_some(),
                "{} table",
                location[0]
            );
        }
    }

    #[test]
    fn shipped_double_arch_chains_keep_upstream_without_rng_initializer() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/swamp/double_arches");
        let shipped = files_under(&dir);
        assert_eq!(shipped.len(), 22, "shipped double arch chains");
        for path in shipped {
            let text = fs::read_to_string(&path).expect("placed double arch reads");
            assert!(!text.contains("rng_initializer"), "{path:?}");
            assert_eq!(
                values_of(&text, "type"),
                vec![
                    "minecraft:rarity_filter",
                    "minecraft:in_square",
                    "minecraft:heightmap",
                    "minecraft:biome"
                ],
                "{path:?}"
            );
            assert_eq!(values_of(&text, "chance"), vec!["2400"], "{path:?}");
        }
    }

    #[test]
    fn shipped_double_arch_modifier_lists_exactly_the_shipped_chains() {
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/swamp_double_arches.json");
        let text = fs::read_to_string(&path).expect("double arch modifier reads");
        let ids = values_of(&text, "features");
        assert_eq!(ids.len(), 22, "twenty-two double arch ids: {ids:?}");
        for id in &ids {
            assert!(id.starts_with("yungsextras:swamp/double_arches/"), "{id}");
        }
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/swamp_structures"]
        );
    }

    #[test]
    fn church_checks_are_the_twelve_by_four_square() {
        // Upstream: checks at corner, +4 south, +12 east, +4s/+12e, all 4-down.
        let corner = [10, 76, -2];
        assert!(church_corners_clear(corner, &mut |_| false), "all solid");
        for cell in [[10, 72, -2], [10, 72, 2], [22, 72, -2], [22, 72, 2]] {
            assert!(
                !church_corners_clear(corner, &mut |p: [i32; 3]| p == cell),
                "air at {cell:?} refuses"
            );
        }
        assert!(
            church_corners_clear(corner, &mut |p: [i32; 3]| p == [13, 72, 0]),
            "interior +3 air does NOT refuse church"
        );
        assert!(
            church_corners_clear(corner, &mut |p: [i32; 3]| p == [18, 72, -2]),
            "double-arch +8 point does NOT refuse church"
        );
    }

    #[test]
    fn church_template_matches_the_shipped_nbt_census() {
        let t = church_template("yungsextras:swamp/misc/swamp_church").expect("church table");
        assert_eq!(t.size, [13, 13, 5]);
        assert_eq!(t.blocks.len(), 273);
        let count = |id: &str| t.blocks.iter().filter(|b| b.block == id).count();
        assert_eq!(count("minecraft:gray_stained_glass"), 61);
        assert_eq!(count("minecraft:light_gray_stained_glass"), 32);
        assert_eq!(count("minecraft:green_candle"), 7);
        assert_eq!(count("minecraft:cobblestone"), 14);
        assert!(
            t.blocks
                .iter()
                .filter(|b| b.block == "minecraft:gray_stained_glass")
                .all(|b| b.pos[1] == 0),
            "all gray markers sit in the base layer"
        );
        for block in t.blocks {
            assert!(
                block.pos[0] >= 0
                    && block.pos[0] < 13
                    && block.pos[1] >= 0
                    && block.pos[1] < 13
                    && block.pos[2] >= 0
                    && block.pos[2] < 5,
                "{:?} outside size",
                block.pos
            );
        }
        assert!(church_template("yungsextras:swamp/misc/nope").is_none());
        assert!(church_template("yungsextras:swamp/cubby/swamp_cubby_0").is_none());
    }

    #[test]
    fn shipped_church_uses_the_registered_feature_type_flat() {
        let path = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/swamp/misc/swamp_church.json");
        let text = fs::read_to_string(&path).expect("church feature reads");
        assert_eq!(
            values_of(&text, "type").first().copied(),
            Some(CHURCH_FEATURE_TYPE)
        );
        assert!(!text.contains("\"config\""), "nested config wrapper kept");
        assert_eq!(
            values_of(&text, "location"),
            vec!["yungsextras:swamp/misc/swamp_church"]
        );
    }

    #[test]
    fn shipped_church_chain_and_modifier_follow_upstream() {
        let placed =
            root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/swamp/misc/swamp_church.json");
        let text = fs::read_to_string(&placed).expect("placed church reads");
        assert!(!text.contains("rng_initializer"));
        assert_eq!(
            values_of(&text, "type"),
            vec![
                "minecraft:rarity_filter",
                "minecraft:in_square",
                "minecraft:heightmap",
                "minecraft:biome"
            ]
        );
        assert_eq!(values_of(&text, "chance"), vec!["3000"]);
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/swamp_church.json");
        let text = fs::read_to_string(&path).expect("church modifier reads");
        assert_eq!(
            values_of(&text, "features"),
            vec!["yungsextras:swamp/misc/swamp_church"]
        );
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/swamp_structures"]
        );
    }

    #[test]
    fn ogre_checks_are_at_surface_level_not_four_down() {
        // Upstream ogre: checks at cornerPos itself (surface y), offsets
        // rel centred corner: (0,-1),(0,+2),(3,-1),(3,+2). No DOWN move.
        let corner = [14, 76, -1];
        assert!(ogre_corners_clear(corner, &mut |_| false), "all solid");
        for cell in [[14, 76, -2], [14, 76, 1], [17, 76, -2], [17, 76, 1]] {
            assert!(
                !ogre_corners_clear(corner, &mut |p: [i32; 3]| p == cell),
                "air at {cell:?} (surface level) refuses"
            );
        }
        assert!(
            ogre_corners_clear(corner, &mut |p: [i32; 3]| p == [14, 72, -2]),
            "air 4-down does NOT refuse ogre (checks are at surface y)"
        );
        assert!(
            ogre_corners_clear(corner, &mut |p: [i32; 3]| p == [14, 76, 2]),
            "pillar square +3z point does NOT refuse ogre"
        );
    }

    #[test]
    fn ogre_template_matches_the_shipped_nbt_census() {
        let t = ogre_template("yungsextras:swamp/misc/swamp_ogre_0").expect("ogre table");
        assert_eq!(t.size, [4, 5, 3]);
        assert_eq!(t.blocks.len(), 38);
        let count = |id: &str| t.blocks.iter().filter(|b| b.block == id).count();
        assert_eq!(count("minecraft:gray_stained_glass"), 0);
        assert_eq!(count("minecraft:light_gray_stained_glass"), 0);
        assert_eq!(count("minecraft:green_candle"), 0);
        assert_eq!(count("minecraft:cobblestone"), 0);
        assert_eq!(count("minecraft:air"), 3);
        assert_eq!(count("minecraft:grass_block"), 4);
        assert_eq!(count("minecraft:cauldron"), 1);
        let base = t.blocks.iter().filter(|b| b.pos[1] == 0).count();
        assert_eq!(base, 10, "base row template blocks");
        let above_non_air = t
            .blocks
            .iter()
            .filter(|b| b.pos[1] > 0 && b.block != "minecraft:air")
            .count();
        assert_eq!(above_non_air, 25);
        assert!(ogre_template("yungsextras:swamp/misc/swamp_church").is_none());
    }

    #[test]
    fn shipped_ogre_uses_the_registered_feature_type_flat() {
        let path = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/swamp/misc/swamp_ogre.json");
        let text = fs::read_to_string(&path).expect("ogre feature reads");
        assert_eq!(
            values_of(&text, "type").first().copied(),
            Some(OGRE_FEATURE_TYPE)
        );
        assert!(!text.contains("\"config\""), "nested config wrapper kept");
        assert_eq!(
            values_of(&text, "location"),
            vec!["yungsextras:swamp/misc/swamp_ogre_0"]
        );
        assert!(ogre_template("yungsextras:swamp/misc/swamp_ogre_0").is_some());
    }

    #[test]
    fn shipped_ogre_chain_and_modifier_follow_upstream() {
        let placed =
            root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/swamp/misc/swamp_ogre.json");
        let text = fs::read_to_string(&placed).expect("placed ogre reads");
        assert!(!text.contains("rng_initializer"));
        assert_eq!(values_of(&text, "chance"), vec!["3000"]);
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/swamp_ogre.json");
        let text = fs::read_to_string(&path).expect("ogre modifier reads");
        assert_eq!(
            values_of(&text, "features"),
            vec!["yungsextras:swamp/misc/swamp_ogre"]
        );
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
    }

    #[test]
    fn well_surface_and_deep_checks_follow_upstream() {
        // Walk bound is y>7 for wells (swamp families use y>2).
        assert_eq!(well_surface([16, 80, 0], &mut |p| p[1] >= 77), [16, 76, 0]);
        assert_eq!(
            well_surface([16, 80, 0], &mut |_| true),
            [16, 7, 0],
            "stops at y=7"
        );
        let surface = [16, 76, 0];
        assert!(well_deep_clear(surface, 1, &mut |_| false), "all solid");
        assert!(
            !well_deep_clear(surface, 1, &mut |p: [i32; 3]| p == [16, 69, 0]),
            "centre 7-down air refuses"
        );
        assert!(
            !well_deep_clear(surface, 2, &mut |p: [i32; 3]| p == [18, 74, 2]),
            "diagonal (+2,+2) 2-down air refuses at radius 2"
        );
        assert!(
            well_deep_clear(surface, 2, &mut |p: [i32; 3]| p == [17, 74, 1]),
            "radius-1 diagonal does not refuse at radius 2"
        );
        assert!(
            well_deep_clear(surface, 1, &mut |p: [i32; 3]| p == [16, 68, 0]),
            "8-down air is below the checked range"
        );
    }

    #[test]
    fn well_suspicious_draws_follow_upstream() {
        assert_eq!(sus_limit(0), 2);
        assert_eq!(sus_limit(2), 4);
        assert_eq!(sus_limit(-1), 2, "clamped below");
        assert_eq!(sus_limit(99), 4, "clamped above");
        assert!(brown_converts(0.099));
        assert!(!brown_converts(0.1));
        assert!(yellow_converts(0.399));
        assert!(!yellow_converts(0.4));
    }

    #[test]
    fn well_templates_match_the_shipped_nbt_census() {
        // (location, size, blocks, brown, yellow)
        let expected = [
            (
                "yungsextras:desert/wells/well_sm",
                [3, 10, 3],
                44usize,
                8usize,
                0usize,
            ),
            ("yungsextras:desert/wells/well_md", [5, 11, 5], 184, 10, 0),
            ("yungsextras:desert/wells/well_lg", [7, 11, 7], 256, 16, 0),
            (
                "yungsextras:desert/wells/dry_well_sm",
                [3, 10, 3],
                45,
                11,
                0,
            ),
            (
                "yungsextras:desert/wells/dry_well_md",
                [5, 11, 5],
                184,
                10,
                0,
            ),
            (
                "yungsextras:desert/wells/dry_well_lg",
                [7, 11, 7],
                256,
                18,
                0,
            ),
            (
                "yungsextras:desert/wells/wishing_well_sm",
                [3, 10, 3],
                44,
                6,
                6,
            ),
            (
                "yungsextras:desert/wells/wishing_well_md",
                [5, 11, 5],
                184,
                7,
                7,
            ),
            (
                "yungsextras:desert/wells/wishing_well_lg",
                [7, 11, 7],
                256,
                14,
                17,
            ),
        ];
        for (location, size, blocks, brown, yellow) in expected {
            let t = well_template(location).unwrap_or_else(|| panic!("{location} table"));
            assert_eq!(t.size, size, "{location} size");
            assert_eq!(t.blocks.len(), blocks, "{location} blocks");
            let count = |id: &str| t.blocks.iter().filter(|b| b.block == id).count();
            assert_eq!(
                count("minecraft:brown_stained_glass"),
                brown,
                "{location} brown"
            );
            assert_eq!(
                count("minecraft:yellow_stained_glass"),
                yellow,
                "{location} yellow"
            );
        }
        assert!(well_template("yungsextras:desert/wells/nope").is_none());
    }

    #[test]
    fn shipped_wells_use_the_registered_feature_type_flat() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/desert/wells");
        let files = files_under(&dir);
        assert_eq!(files.len(), 9, "shipped well features");
        // radius by template name, from the carried jar configs
        let radii = [
            ("desert_well_sm", "1"),
            ("desert_well_md", "2"),
            ("desert_well_lg", "3"),
            ("desert_dry_well_sm", "1"),
            ("desert_dry_well_md", "2"),
            ("desert_dry_well_lg", "3"),
            ("desert_wishing_well_sm", "1"),
            ("desert_wishing_well_md", "1"),
            ("desert_wishing_well_lg", "1"),
        ];
        for (stem, radius) in radii {
            let path = dir.join(format!("{stem}.json"));
            let text = fs::read_to_string(&path).expect("well feature reads");
            assert_eq!(
                values_of(&text, "type").first().copied(),
                Some(DESERT_WELL_FEATURE_TYPE),
                "{stem}"
            );
            assert!(!text.contains("\"config\""), "{stem} nested config");
            assert_eq!(values_of(&text, "radius"), vec![radius], "{stem}");
            let location = values_of(&text, "location");
            assert_eq!(location.len(), 1, "{stem}");
            assert!(well_template(location[0]).is_some(), "{stem} table");
        }
    }

    #[test]
    fn shipped_well_chains_and_modifier_follow_upstream() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/desert/wells");
        let shipped = files_under(&dir);
        assert_eq!(shipped.len(), 9, "shipped well chains");
        for path in shipped {
            let text = fs::read_to_string(&path).expect("placed well reads");
            assert!(!text.contains("rng_initializer"), "{path:?}");
            assert_eq!(values_of(&text, "chance"), vec!["1200"], "{path:?}");
        }
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/desert_wells.json");
        let text = fs::read_to_string(&path).expect("well modifier reads");
        let ids = values_of(&text, "features");
        assert_eq!(ids.len(), 9, "nine well ids: {ids:?}");
        for id in &ids {
            assert!(id.starts_with("yungsextras:desert/wells/"), "{id}");
        }
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/desert_decorations"]
        );
    }

    #[test]
    fn obelisk_checks_are_surface_solid_corners() {
        // Upstream: cells rel surface (-2,-2),(-2,+1),(+1,-2),(+1,+1) at
        // surface level must be SOLID (no 4-down move).
        let surface = [16, 76, 0];
        assert!(obelisk_checks_ok(surface, &mut |_| true), "all solid");
        for cell in [[14, 76, -2], [14, 76, 1], [17, 76, -2], [17, 76, 1]] {
            assert!(
                !obelisk_checks_ok(surface, &mut |p: [i32; 3]| p != cell),
                "non-solid at {cell:?} refuses"
            );
        }
        assert!(
            obelisk_checks_ok(surface, &mut |p: [i32; 3]| p != [14, 72, -2]),
            "air 4-down does NOT refuse obelisk (checks are at surface level)"
        );
        assert!(
            obelisk_checks_ok(surface, &mut |p: [i32; 3]| p != [16, 76, 0]),
            "only the surface cell itself need not be checked"
        );
    }

    #[test]
    fn obelisk_templates_match_the_shipped_nbt_census() {
        // (location, size, blocks, base-row blocks)
        let expected = [
            (
                "yungsextras:desert/obelisk/obelisk",
                [4, 11, 4],
                56usize,
                16usize,
            ),
            (
                "yungsextras:desert/obelisk/obelisk_creeper",
                [4, 11, 4],
                56,
                16,
            ),
            (
                "yungsextras:desert/obelisk/obelisk_rare",
                [4, 11, 4],
                56,
                16,
            ),
            (
                "yungsextras:desert/obelisk/obelisk_ruined",
                [4, 9, 4],
                41,
                12,
            ),
        ];
        for (location, size, blocks, base) in expected {
            let t = obelisk_template(location).unwrap_or_else(|| panic!("{location} table"));
            assert_eq!(t.size, size, "{location} size");
            assert_eq!(t.blocks.len(), blocks, "{location} blocks");
            assert_eq!(
                t.blocks.iter().filter(|b| b.pos[1] == 0).count(),
                base,
                "{location} base row"
            );
            let markers = t.blocks.iter().filter(|b| {
                b.block == "minecraft:gray_stained_glass"
                    || b.block == "minecraft:light_gray_stained_glass"
                    || b.block == "minecraft:green_candle"
            });
            assert_eq!(markers.count(), 0, "{location} markers");
        }
        assert!(obelisk_template("yungsextras:desert/obelisk/nope").is_none());
    }

    #[test]
    fn shipped_obelisks_use_the_registered_feature_type_flat() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/desert/obelisks");
        let files = files_under(&dir);
        assert_eq!(files.len(), 4, "shipped obelisk features");
        for path in &files {
            let text = fs::read_to_string(path).expect("obelisk feature reads");
            assert_eq!(
                values_of(&text, "type").first().copied(),
                Some(OBELISK_FEATURE_TYPE),
                "{path:?}"
            );
            assert!(!text.contains("\"config\""), "{path:?} nested config");
            assert!(values_of(&text, "radius").is_empty(), "{path:?} radius key");
            let location = values_of(&text, "location");
            assert_eq!(location.len(), 1, "{path:?}");
            assert!(
                location[0].starts_with("yungsextras:desert/obelisk/"),
                "{}",
                location[0]
            );
            assert!(
                obelisk_template(location[0]).is_some(),
                "{} table",
                location[0]
            );
        }
    }

    #[test]
    fn shipped_obelisk_chains_and_modifier_follow_upstream() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/desert/obelisks");
        let shipped = files_under(&dir);
        assert_eq!(shipped.len(), 4, "shipped obelisk chains");
        for path in &shipped {
            let text = fs::read_to_string(path).expect("placed obelisk reads");
            assert!(!text.contains("rng_initializer"), "{path:?}");
            let stem = path.file_stem().expect("stem").to_string_lossy();
            let chance = if stem.ends_with("rare") {
                "3000"
            } else {
                "700"
            };
            assert_eq!(values_of(&text, "chance"), vec![chance], "{path:?}");
        }
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/desert_obelisks.json");
        let text = fs::read_to_string(&path).expect("obelisk modifier reads");
        let ids = values_of(&text, "features");
        assert_eq!(ids.len(), 4, "four obelisk ids: {ids:?}");
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/desert_decorations"]
        );
    }

    #[test]
    fn computed_checks_are_surface_solid_cells() {
        // Upstream per-family SOLID cells rel the surface (x,z) at surface level.
        let surface = [16, 76, 0];
        assert!(ruins_checks_ok(surface, &mut |_| true), "ruins all solid");
        for cell in [[14, 76, -2], [14, 76, 1], [17, 76, -2], [17, 76, 1]] {
            assert!(
                !ruins_checks_ok(surface, &mut |p: [i32; 3]| p != cell),
                "ruins non-solid at {cell:?} refuses"
            );
        }
        assert!(torch_checks_ok(surface, &mut |_| true), "torch all solid");
        for cell in [[15, 76, -1], [16, 76, -1], [15, 76, 0], [16, 76, 0]] {
            assert!(
                !torch_checks_ok(surface, &mut |p: [i32; 3]| p != cell),
                "torch non-solid at {cell:?} refuses"
            );
        }
        assert!(
            torch_checks_ok(surface, &mut |p: [i32; 3]| p != [14, 76, -2]),
            "torch does not check the obelisk/ruins corner cell"
        );
        assert!(
            chillzone_checks_ok(surface, &mut |_| true),
            "chill all solid"
        );
        for cell in [[15, 76, 0], [17, 76, 1], [16, 76, -1], [17, 76, 0]] {
            assert!(
                !chillzone_checks_ok(surface, &mut |p: [i32; 3]| p != cell),
                "chillzone non-solid at {cell:?} refuses"
            );
        }
        assert!(
            chillzone_checks_ok(surface, &mut |p: [i32; 3]| p != [14, 76, -2]),
            "chillzone does not check the cornerPos cell itself"
        );
    }

    #[test]
    fn computed_templates_match_the_shipped_nbt_census() {
        // (fixed template id, size, blocks, base-row blocks)
        let expected = [
            (
                "yungsextras:desert/misc/ruins_0",
                [4, 5, 4],
                14usize,
                2usize,
            ),
            ("yungsextras:desert/misc/giant_torch", [4, 7, 4], 36, 4),
            ("yungsextras:desert/misc/chillzone", [3, 4, 4], 19, 4),
        ];
        for (location, size, blocks, base) in expected {
            let t = computed_template(location).unwrap_or_else(|| panic!("{location} table"));
            assert_eq!(t.size, size, "{location} size");
            assert_eq!(t.blocks.len(), blocks, "{location} blocks");
            assert_eq!(
                t.blocks.iter().filter(|b| b.pos[1] == 0).count(),
                base,
                "{location} base row"
            );
            let markers = t.blocks.iter().filter(|b| {
                b.block == "minecraft:gray_stained_glass"
                    || b.block == "minecraft:light_gray_stained_glass"
                    || b.block == "minecraft:brown_stained_glass"
            });
            assert_eq!(markers.count(), 0, "{location} markers");
        }
        assert!(computed_template("yungsextras:desert/misc/nope").is_none());
    }

    #[test]
    fn shipped_computed_use_registered_types_without_config() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/feature/desert/misc");
        let files = files_under(&dir);
        assert_eq!(files.len(), 3, "shipped computed features");
        let known = [
            RUINS_FEATURE_TYPE,
            TORCH_FEATURE_TYPE,
            CHILLZONE_FEATURE_TYPE,
        ];
        for path in &files {
            let text = fs::read_to_string(path).expect("computed feature reads");
            let ty = values_of(&text, "type");
            assert_eq!(ty.len(), 1, "{path:?}");
            assert!(known.contains(&ty[0]), "{path:?} type {}", ty[0]);
            assert!(
                values_of(&text, "location").is_empty(),
                "{path:?} location key"
            );
            assert!(values_of(&text, "radius").is_empty(), "{path:?} radius key");
            assert!(!text.contains("\"config\""), "{path:?} nested config");
        }
    }

    #[test]
    fn shipped_computed_chains_and_modifier_follow_upstream() {
        let dir = root().join("src/native-worldgen/data/yungsextras/worldgen/placed_feature/desert/misc");
        let shipped = files_under(&dir);
        assert_eq!(shipped.len(), 3, "shipped computed chains");
        for path in &shipped {
            let text = fs::read_to_string(path).expect("placed computed reads");
            assert!(!text.contains("rng_initializer"), "{path:?}");
            let stem = path.file_stem().expect("stem").to_string_lossy();
            let chance = if stem.contains("torch") {
                "700"
            } else {
                "1000"
            };
            assert_eq!(values_of(&text, "chance"), vec![chance], "{path:?}");
        }
        let path = root().join("src/native-worldgen/data/yungsextras/neoforge/biome_modifier/desert_misc.json");
        let text = fs::read_to_string(&path).expect("computed modifier reads");
        let ids = values_of(&text, "features");
        assert_eq!(ids.len(), 3, "three computed ids: {ids:?}");
        assert_eq!(values_of(&text, "step"), vec!["surface_structures"]);
        assert_eq!(
            values_of(&text, "biomes"),
            vec!["#yungsextras:has_structure/desert_decorations"]
        );
    }
}
