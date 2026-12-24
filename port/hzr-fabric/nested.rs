//! Static analysis and resource access to child archives declared through Fabric's jars list.
//! Child classes remain outside the executable entrypoint and VM indexes.
use super::valid_generic_namespace;
use std::io::Cursor;
use zip::ZipArchive;

pub(super) fn archives<'a>(
    outer: ZipArchive<Cursor<&'a [u8]>>,
    children: &'a [Vec<u8>],
    limit: usize,
) -> Result<Vec<ZipArchive<Cursor<&'a [u8]>>>, String> {
    let mut remaining = limit - outer.len();
    let mut sources = vec![outer];
    for bytes in children {
        let jar = ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(|e| e.to_string())?;
        remaining = remaining
            .checked_sub(jar.len())
            .ok_or("Nested JAR entry limit exceeded")?;
        if jar.has_duplicate_names() {
            return Err("duplicate nested JAR entries".into());
        }
        sources.push(jar);
    }
    Ok(sources)
}

pub(super) fn model_asset(name: &str) -> bool {
    let Some((ns, path)) = name.strip_prefix("assets/").and_then(|p| p.split_once('/')) else {
        return false;
    };
    valid_generic_namespace(ns)
        && (path.starts_with("blockstates/")
            || path.starts_with("dynamiclights/item/")
            || path.starts_with("models/")
            || path.starts_with("textures/")
            || path.starts_with("items/")
            || path.starts_with("lang/"))
        && !name.contains("/nclr/")
        && !name.ends_with(".class")
}
