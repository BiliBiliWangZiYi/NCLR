//! What was found, kept in a file for each world or server, so a later visit goes on from there. A structure is
//! `name;chunkX;chunkZ`, as SeedCrackerX writes it; a dungeon is `dungeon;x;y;z`, its spawner.
use super::scx_feature::{DecoratorDetail, Detail, Feature, FeatureData};
use super::scx_features::Features;

pub fn line(d: &FeatureData) -> Option<String> {
    match (&*d.feature, &d.detail) {
        (Feature::Structure(s), _) => Some(format!("{};{};{}", s.name(), d.chunk_x, d.chunk_z)),
        (_, Detail::Decorator(DecoratorDetail::Dungeon(g))) => Some(format!("dungeon;{};{};{}", (d.chunk_x << 4) + g.offset_x, g.block_y, (d.chunk_z << 4) + g.offset_z)),
        (_, Detail::Decorator(DecoratorDetail::DeepDungeon { offset_x, offset_z, block_y })) => Some(format!("dungeon;{};{};{}", (d.chunk_x << 4) + offset_x, block_y, (d.chunk_z << 4) + offset_z)),
        _ => None,
    }
}

/// A line that cannot be read, or names what the version lacks, is `None`.
pub fn read(line: &str, features: &Features) -> Option<FeatureData> {
    let parts: Vec<&str> = line.trim().split(';').collect();
    match parts.as_slice() {
        ["dungeon", x, y, z] => {
            let (x, y, z) = (x.parse().ok()?, y.parse().ok()?, z.parse().ok()?);
            if y < 0 { Some(FeatureData::deep_dungeon(features.deep_dungeon.as_ref()?, x, y, z, None)) } else { Some(FeatureData::dungeon(features.dungeon.as_ref()?, x, y, z, None, None, None, None)) }
        }
        [name, x, z] => {
            let feature = features.structures().find(|f| f.name() == *name)?;
            Some(FeatureData::structure(feature, x.parse().ok()?, z.parse().ok()?))
        }
        _ => None,
    }
}

/// A file name from a world's folder or a server's address: letters, digits, `-` and `.`, the rest made `_`.
pub fn file_name(kind: &str, name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') { c } else { '_' }).take(100).collect();
    format!("{kind}_{safe}.txt")
}
