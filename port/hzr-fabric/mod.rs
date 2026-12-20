//! Data-only Fabric profiles for Java 26.3. No class loading, recipes or AI.
use horizon_protocol::{Error, Result, buf::Reader, registry::Builtin};

pub const ITEM: &str = "netherite_nugget:netherite_nugget";
const SYNC: &str = "fabric:registry/sync";
const COMPLETE: &str = "fabric:registry/sync/complete";

pub const DUCK: &str = "duckmod:duck";
pub const DUCK_TEXTURE: &str = "duckmod:entity/duck/duck_temperate";
pub const DUCK_MODEL: &str = "duckmod:duck#main";
pub const DUCK_BABY: &str = "duckmod:duck#baby";
pub const DUCK_COLD: &str = "duckmod:duck#cold";
pub const DUCK_VARIANT: &str = "duckmod:duck_variant";
// Duck Mod 5.0.1, after verifying its two registered tracked-data handlers.
pub const DUCK_FIELD: (u8, i32) = (18, 44);

pub fn duck_appearance(variant: u8, baby: bool) -> (&'static str, &'static str) {
    match (variant, baby) {
        (1, false) => (DUCK_MODEL, "duckmod:entity/duck/duck_warm"),
        (1, true) => (DUCK_BABY, "duckmod:entity/duck/duck_warm_baby"),
        (2, false) => (DUCK_COLD, "duckmod:entity/duck/duck_cold"),
        (2, true) => (DUCK_BABY, "duckmod:entity/duck/duck_cold_baby"),
        (_, true) => (DUCK_BABY, "duckmod:entity/duck/duck_temperate_baby"),
        (_, false) => (DUCK_MODEL, DUCK_TEXTURE),
    }
}

pub const MAX_JAR: usize = 64 * 1024 * 1024;
// Registration order observed on the unmodified 5.0.1 Fabric server.
pub const DUCK_ITEMS: [(&str, &str); 6] = [
    ("duck_spawn_egg", "chicken_spawn_egg"),
    ("white_egg", "egg"),
    ("green_egg", "egg"),
    ("cream_egg", "egg"),
    ("raw_duck", "chicken"),
    ("cooked_duck", "cooked_chicken"),
];
const SOUNDS: [&str; 12] = [
    "entity.baby_duck.ambient",
    "entity.baby_duck.death",
    "entity.duck.egg",
    "entity.baby_duck.hurt",
    "entity.duck.step",
    "entity.baby_duck.step",
    "entity.duck.ambient",
    "entity.duck.hurt",
    "entity.duck.death",
    "entity.duck_plucky.ambient",
    "entity.duck_plucky.hurt",
    "entity.duck_plucky.death",
];
const TRACKED: &str = "fabric-object-builder-api-v1:tracked_data_handler";

fn duck_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    names
        .into_iter()
        .map(|path| format!("duckmod:{path}"))
        .collect()
}

// Content mods normally receive alphabetical IDs. Change the report only
// for this exact set of additions. Never reorder vanilla or unrelated items.
pub(crate) fn order_registries(registries: &mut Vec<(&'static str, Vec<String>)>) {
    let expected = duck_names(DUCK_ITEMS.map(|(path, _)| path));
    let Some((_, items)) = registries
        .iter_mut()
        .find(|(key, _)| *key == "minecraft:item")
    else {
        return;
    };
    if items.len() == expected.len() && expected.iter().all(|name| items.contains(name)) {
        *items = expected;
        registries.push(("minecraft:sound_event", duck_names(SOUNDS)));
    }
}

/// Only exact audited archives use dedicated profiles. The caller bounds the read
/// to MAX_JAR + 1, so an oversized file cannot masquerade as a valid prefix.
#[cfg(not(target_arch = "wasm32"))]
pub fn convert(bytes: &[u8]) -> std::result::Result<(String, Vec<u8>), String> {
    use serde_json::{Map, Value};
    use sha2::{Digest, Sha256};
    use std::io::{Cursor, Write};
    use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
    let digest = format!("{:x}", Sha256::digest(bytes));
    let (id, name, version, items, languages): (_, _, _, &[(&str, &str)], &[&str]) =
        match (bytes.len(), digest.as_str()) {
            (32705, "92b837b720d557d4f8605e9f5c08e5580f7cc620925c740744ecbc0a38d1b70a") => (
                "netherite_nugget",
                "Netherite Nuggets",
                "1.7.0",
                &[("netherite_nugget", "iron_nugget")],
                &[
                    "en_us", "es_es", "es_mx", "fr_ca", "fr_fr", "lol_us", "pl_pl",
                ],
            ),
            (319974, "35f71f200cef0985012af88c55da6bd61c832c5e66f2f91b3b8f55dc84223f23") => (
                "duckmod",
                "Duck Mod",
                "5.0.1",
                &DUCK_ITEMS,
                &["ar_sa", "en_us", "es_es"],
            ),
            _ => return convert_generic(bytes),
        };
    let mut jar = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut write = |name: &str, data: &str| -> std::result::Result<(), String> {
        out.start_file(name, options).map_err(|e| e.to_string())?;
        out.write_all(data.as_bytes()).map_err(|e| e.to_string())
    };
    write(
        "horizon-mod.toml",
        &format!(
            r#"id = "{id}"
name = "{name} (Fabric 26.3)"
version = "{version}"
description = "Imported from a Fabric JAR for Java Native Server"
api = "0.2"
side = "both"
capabilities = ["registries"]
"#
        ),
    )?;
    let mut assets = Vec::new();
    for (path, template) in items {
        write(
            &format!("data/{id}/horizon/item/{path}.json"),
            &format!(r#"{{"template":"minecraft:{template}"}}"#),
        )?;
        assets.extend([
            format!("items/{path}.json"),
            format!("models/item/{path}.json"),
            format!("textures/item/{path}.png"),
        ]);
    }
    assets.extend(languages.iter().map(|lang| format!("lang/{lang}.json")));
    if id == "duckmod" {
        let mut extracted = hzr_export_models::static_layers(bytes)
            .map_err(|e| format!("Duck Mod model extraction failed: {e}"))?;
        let mut models = Map::new();
        for (key, class) in [
            (DUCK_MODEL, "AdultDuckModel"),
            (DUCK_BABY, "BabyDuckModel"),
            (DUCK_COLD, "ColdDuckModel"),
        ] {
            let factory = format!("duck/modid/client/entity/{class}.createBodyLayer");
            let part = extracted
                .remove(&factory)
                .ok_or_else(|| format!("Duck Mod model factory missing: {factory}"))?;
            models.insert(key.into(), part);
        }
        write(
            "data/duckmod/horizon_entity_model/duck.json",
            &serde_json::to_string(&Value::Object(models)).map_err(|e| e.to_string())?,
        )?;
        write(
            "data/duckmod/horizon/entity_type/duck.json",
            &format!(
                r#"{{"template":"minecraft:chicken","width":0.4,"height":0.7,"eye_height":0.644,"texture":"duckmod:entity/duck/duck_temperate","model":"{DUCK_MODEL}"}}"#
            ),
        )?;
        write(
            "data/duckmod/horizon/entity_type/white_egg.json",
            r#"{"template":"minecraft:snowball","item":"duckmod:white_egg"}"#,
        )?;
        for variant in 0..3 {
            for baby in [false, true] {
                let (_, texture) = duck_appearance(variant, baby);
                assets.push(format!(
                    "textures/{}.png",
                    texture.trim_start_matches("duckmod:")
                ));
            }
        }
        assets.push("sounds.json".into());
        for entry in jar.file_names() {
            let entry = entry.map_err(|e| e.to_string())?;
            if let Some(path) = entry.strip_prefix("assets/duckmod/")
                && path.starts_with("sounds/mob/duck/")
                && path.ends_with(".ogg")
            {
                assets.push(path.to_owned());
            }
        }
    }
    for suffix in assets {
        let path = format!("assets/{id}/{suffix}");
        let mut src = jar.by_name(&path).map_err(|e| e.to_string())?;
        out.start_file(path, options).map_err(|e| e.to_string())?;
        std::io::copy(&mut src, &mut out).map_err(|e| e.to_string())?;
    }
    let data = out.finish().map_err(|e| e.to_string())?.into_inner();
    horizon_mod_package::Package::read_stream(Cursor::new(&data))?;
    Ok((id.to_owned(), data))
}

#[cfg(not(target_arch = "wasm32"))]
fn convert_generic(bytes: &[u8]) -> std::result::Result<(String, Vec<u8>), String> {
    use serde_json::Value;
    use sha2::{Digest, Sha256};
    use std::collections::{BTreeMap, BTreeSet, HashSet};
    use std::io::{Cursor, Read, Write};
    use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

    const MAX_ENTRIES: usize = 131_072;
    const MAX_FILE: u64 = 16 * 1024 * 1024;
    const MAX_EXPANDED: u64 = 192 * 1024 * 1024;
    const MAX_NAMESPACES: usize = 1024;
    const MAX_METADATA: u64 = 1024 * 1024;

    struct Resource {
        index: usize,
        name: String,
        size: u64,
    }

    let digest = format!("{:x}", Sha256::digest(bytes));
    let mut jar = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if jar.len() > MAX_ENTRIES {
        return Err("JAR entry limit exceeded".into());
    }

    let mut meta = None;
    for name in ["fabric.mod.json", "quilt.mod.json"] {
        let Ok(mut entry) = jar.by_name(name) else {
            continue;
        };
        if entry.size() > MAX_METADATA {
            continue;
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry
            .by_ref()
            .take(MAX_METADATA + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_METADATA {
            continue;
        }
        if let Ok(value) = serde_json::from_slice::<Value>(&data) {
            meta = Some((name, value));
            break;
        }
    }

    let (raw_id, raw_name, raw_version) = match meta.as_ref() {
        Some(("fabric.mod.json", value)) => (
            value["id"].as_str().map(str::to_owned),
            value["name"].as_str().map(str::to_owned),
            value["version"].as_str().map(str::to_owned),
        ),
        Some(("quilt.mod.json", value)) => {
            let loader = &value["quilt_loader"];
            (
                loader["id"].as_str().map(str::to_owned),
                loader["metadata"]["name"].as_str().map(str::to_owned),
                loader["version"].as_str().map(str::to_owned),
            )
        }
        _ => (None, None, None),
    };

    let mut candidates = Vec::new();
    let mut class_budget = 16 * 1024 * 1024u64;
    let mut class_count = 0;
    let mut ui = hzr_export_models::screens::ScreenScan::default();
    let mut hints = BTreeMap::<String, String>::new();
    let mut namespaces = BTreeSet::new();
    let mut namespace_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut paths = HashSet::new();
    let mut planned = 0u64;
    for index in 0..jar.len() {
        let entry = jar.by_index_raw(index).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if name.ends_with(".class")
            && entry.size() <= class_budget.min(256 * 1024)
            && class_count < 4096
        {
            let size = entry.size();
            drop(entry);
            class_count += 1;
            class_budget = class_budget.saturating_sub(size + 1);
            let mut class = Vec::new();
            if let Ok(file) = jar.by_index(index)
                && file.take(size + 1).read_to_end(&mut class).is_ok()
                && class.len() as u64 == size
            {
                ui.scan(&class);
                for (key, codec) in hzr_export_models::component_codecs(&class) {
                    if hints.len() >= 1024 {
                        break;
                    }
                    hints.entry(key).and_modify(|v| v.clear()).or_insert(codec);
                }
            }
            continue;
        }
        if name.ends_with("/nclr/fabric_component_codecs.json")
            || name.ends_with("/nclr/fabric_screens.json")
        {
            continue;
        }
        if !(name.starts_with("assets/") || name.starts_with("data/")) {
            continue;
        }
        if horizon_mod_package::content::check_path(&name).is_err() {
            continue;
        }
        let mut parts = name.splitn(3, '/');
        let top = parts.next().unwrap_or("");
        let ns = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");
        if is_shared_namespace(ns) {
            if !shared_path_allowed(top, ns, rest) {
                continue;
            }
        } else if !valid_generic_namespace(ns) {
            continue;
        } else {
            if !namespaces.contains(ns) && namespaces.len() >= MAX_NAMESPACES {
                continue;
            }
            namespaces.insert(ns.to_owned());
            *namespace_counts.entry(ns.to_owned()).or_default() += 1;
        }
        if !paths.insert(name.to_ascii_lowercase()) {
            continue;
        }
        let size = entry.size();
        if size > MAX_FILE {
            continue;
        }
        planned = planned
            .checked_add(size)
            .ok_or("JAR resource size overflow")?;
        if planned > MAX_EXPANDED {
            return Err("expanded Fabric resources exceed 192 MiB".into());
        }
        candidates.push(Resource { index, name, size });
    }
    if meta.is_none() && candidates.is_empty() {
        return Err("JAR does not contain Fabric metadata or usable assets/data".into());
    }

    let fallback_id = namespace_counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(ns, _)| ns.clone());
    let id = raw_id
        .as_deref()
        .filter(|raw| !raw.trim().is_empty())
        .map(|raw| generic_mod_id(raw, &digest))
        .or_else(|| {
            fallback_id
                .as_deref()
                .map(|raw| generic_mod_id(raw, &digest))
        })
        .unwrap_or_else(|| format!("jar_{}", &digest[..12]));
    namespaces.remove(&id);
    if let Some(original) = raw_id.as_deref()
        && valid_generic_namespace(original)
    {
        namespaces.insert(original.to_owned());
    }
    namespaces.remove(&id);
    if namespaces.len() > MAX_NAMESPACES {
        return Err("Fabric JAR uses too many resource namespaces".into());
    }
    let namespaces: Vec<String> = namespaces.into_iter().collect();

    let display = format!(
        "{} (Fabric JAR)",
        generic_mod_name(raw_name.as_deref(), raw_id.as_deref(), &id)
    );
    let mut manifest = format!(
        "id = \"{id}\"\nname = {}\nversion = {}\ndescription = \"Imported from a Fabric JAR for Java Native Server\"\napi = \"0.2\"\nside = \"both\"\ncapabilities = [\"registries\"]\n",
        serde_json::to_string(&display).map_err(|e| e.to_string())?,
        serde_json::to_string(&generic_mod_version(raw_version.as_deref()))
            .map_err(|e| e.to_string())?,
    );
    if !namespaces.is_empty() {
        manifest.push_str(&format!(
            "namespaces = {}\n",
            serde_json::to_string(&namespaces).map_err(|e| e.to_string())?
        ));
    }

    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    out.start_file("horizon-mod.toml", opts)
        .map_err(|e| e.to_string())?;
    out.write_all(manifest.as_bytes())
        .map_err(|e| e.to_string())?;
    hints.retain(|key, codec| {
        !codec.is_empty()
            && key.split_once(':').is_some_and(|(ns, path)| {
                (ns == id || namespaces.iter().any(|s| s == ns))
                    && valid_generic_namespace(ns)
                    && registry::valid_part(path, true)
            })
    });
    let mut expanded = manifest.len() as u64;
    if !hints.is_empty() {
        let json = serde_json::to_vec(&hints).map_err(|e| e.to_string())?;
        expanded += json.len() as u64;
        out.start_file(
            format!("assets/{id}/nclr/fabric_component_codecs.json"),
            opts,
        )
        .map_err(|e| e.to_string())?;
        out.write_all(&json).map_err(|e| e.to_string())?;
    }
    let mut screens = ui.finish(raw_id.as_deref().unwrap_or(&id));
    screens::checked(
        &mut screens,
        |ns| ns == id || namespaces.iter().any(|s| s == ns),
        |path| paths.contains(path),
    );
    if !screens.is_empty() {
        let json = serde_json::to_vec(&screens).map_err(|e| e.to_string())?;
        if json.len() <= 512 * 1024 {
            expanded += json.len() as u64;
            out.start_file(format!("assets/{id}/nclr/fabric_screens.json"), opts)
                .map_err(|e| e.to_string())?;
            out.write_all(&json).map_err(|e| e.to_string())?;
        }
    }
    let mut copied = 0;
    for resource in candidates {
        let mut entry = jar.by_index(resource.index).map_err(|e| e.to_string())?;
        let mut data = Vec::with_capacity(resource.size as usize);
        entry
            .by_ref()
            .take(MAX_FILE + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 != resource.size || data.len() as u64 > MAX_FILE {
            continue;
        }
        if horizon_mod_package::content::check_bytes(&resource.name, &data).is_err() {
            continue;
        }
        expanded = expanded
            .checked_add(data.len() as u64)
            .ok_or("JAR resource size overflow")?;
        if expanded > MAX_EXPANDED {
            return Err("expanded Fabric resources exceed 192 MiB".into());
        }
        out.start_file(&resource.name, opts)
            .map_err(|e| e.to_string())?;
        out.write_all(&data).map_err(|e| e.to_string())?;
        copied += 1;
    }
    if meta.is_none() && copied == 0 {
        return Err("JAR contains no usable Fabric resources".into());
    }
    let package = out.finish().map_err(|e| e.to_string())?.into_inner();
    horizon_mod_package::Package::read_stream(Cursor::new(&package))?;
    Ok((id, package))
}

/// A user-initiated reimport may add codec and static screen metadata.
/// All previous members (including the manifest) must be identical. Compare
/// the compressed streams, so this check never expands an installed archive.
#[cfg(not(target_arch = "wasm32"))]
pub fn is_codec_upgrade(old: &std::path::Path, new: &std::path::Path) -> bool {
    use std::{fs::File, io::Read, path::Path};
    fn compare(old: &Path, new: &Path) -> Option<bool> {
        let id = old.file_stem()?.to_str()?;
        let codec = format!("assets/{id}/nclr/fabric_component_codecs.json");
        let screen = format!("assets/{id}/nclr/fabric_screens.json");
        for path in [old, new] {
            let m = path.symlink_metadata().ok()?;
            if !m.is_file() || m.len() > 256 * 1024 * 1024 {
                return None;
            }
        }
        let mut before = zip::ZipArchive::new(File::open(old).ok()?).ok()?;
        let mut after = zip::ZipArchive::new(File::open(new).ok()?).ok()?;
        if before.is_empty()
            || before.len() > 131072
            || !(1..=2).contains(&after.len().checked_sub(before.len())?)
            || after.by_index_raw(0).ok()?.name_raw() != b"horizon-mod.toml"
        {
            return None;
        }
        // Only these generated entries may be inserted, in converter order.
        // A pre-existing codec map still has to compare byte-for-byte.
        let mut inserted = Vec::new();
        let mut j = 1;
        for metadata in [&codec, &screen] {
            if j < after.len() && after.by_index_raw(j).ok()?.name_raw() == metadata.as_bytes() {
                let old_idx = j - inserted.len();
                if old_idx >= before.len()
                    || before.by_index_raw(old_idx).ok()?.name_raw() != metadata.as_bytes()
                {
                    inserted.push((j, metadata));
                }
                j += 1;
            }
        }
        if inserted.len() != after.len() - before.len() {
            return None;
        }
        let mut a = [0; 8192];
        let mut b = [0; 8192];
        let mut budget = 256 * 1024 * 1024u64;
        let mut index = 0;
        for i in 0..before.len() {
            let mut left = before.by_index_raw(i).ok()?;
            while inserted.iter().any(|(j, _)| *j == index) {
                index += 1;
            }
            let mut right = after.by_index_raw(index).ok()?;
            if left.name_raw() != right.name_raw()
                || inserted
                    .iter()
                    .any(|(_, m)| left.name_raw() == m.as_bytes())
                || !left.is_file()
                || left.encrypted()
                || left.compression() != right.compression()
                || left.size() != right.size()
                || left.crc32() != right.crc32()
                || left.compressed_size() != right.compressed_size()
            {
                return None;
            }
            index += 1;
            let mut remaining = left.compressed_size();
            budget = budget.checked_sub(remaining)?;
            while remaining > 0 {
                let n = remaining.min(a.len() as u64) as usize;
                left.read_exact(&mut a[..n]).ok()?;
                right.read_exact(&mut b[..n]).ok()?;
                if a[..n] != b[..n] {
                    return None;
                }
                remaining -= n as u64;
            }
        }
        Some(true)
    }
    compare(old, new).unwrap_or(false)
}

#[cfg(not(target_arch = "wasm32"))]
fn generic_mod_id(raw: &str, digest: &str) -> String {
    let mut id = String::new();
    for byte in raw.bytes() {
        if id.len() == 64 {
            break;
        }
        id.push(match byte {
            b'a'..=b'z' | b'0'..=b'9' | b'_' => byte as char,
            b'A'..=b'Z' => byte.to_ascii_lowercase() as char,
            _ => '_',
        });
    }
    if id.is_empty() {
        return format!("jar_{}", &digest[..12]);
    }
    if matches!(id.as_str(), "minecraft" | "c" | "horizon") || windows_device_name(&id) {
        return format!("jar_{}", &id[..id.len().min(60)]);
    }
    id
}

#[cfg(not(target_arch = "wasm32"))]
fn generic_mod_name(raw_name: Option<&str>, raw_id: Option<&str>, id: &str) -> String {
    let source = raw_name
        .filter(|name| !name.trim().is_empty())
        .or_else(|| raw_id.filter(|name| !name.trim().is_empty()))
        .unwrap_or(id);
    let cleaned: String = source
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        id.to_owned()
    } else {
        cleaned.to_owned()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn generic_mod_version(raw: Option<&str>) -> String {
    let raw = raw.unwrap_or("").trim();
    let parsed = |value: &str| horizon_mod_package::dependencies::parse_version(value).is_ok();
    if !raw.is_empty() && parsed(raw) {
        return raw.to_owned();
    }
    let stripped = raw
        .strip_prefix('v')
        .or_else(|| raw.strip_prefix('V'))
        .unwrap_or(raw);
    if !stripped.is_empty() && parsed(stripped) {
        return stripped.to_owned();
    }
    let suffix: String = raw
        .bytes()
        .filter(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .take(32)
        .map(char::from)
        .collect();
    let fallback = if suffix.is_empty() {
        "0.0.0+imported".to_owned()
    } else {
        format!("0.0.0+{suffix}")
    };
    if parsed(&fallback) {
        fallback
    } else {
        "0.0.0+imported".to_owned()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn windows_device_name(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || (name.len() == 4
            && (name.starts_with("com") || name.starts_with("lpt"))
            && matches!(name.as_bytes()[3], b'1'..=b'9'))
}

fn is_shared_namespace(namespace: &str) -> bool {
    matches!(namespace, "minecraft" | "c" | "horizon")
}

#[cfg(not(target_arch = "wasm32"))]
fn valid_generic_namespace(namespace: &str) -> bool {
    (1..=64).contains(&namespace.len())
        && !namespace.starts_with('.')
        && !namespace.ends_with('.')
        && !is_shared_namespace(namespace)
        && !windows_device_name(namespace)
        && namespace
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
}

#[cfg(not(target_arch = "wasm32"))]
fn shared_path_allowed(top: &str, namespace: &str, rest: &str) -> bool {
    match namespace {
        "minecraft" | "c" => {
            (top == "data" && rest.starts_with("tags/"))
                || (namespace == "minecraft" && top == "assets" && rest.starts_with("atlases/"))
        }
        "horizon" => {
            top == "data"
                && (rest == "tags/block/golem_heads.json"
                    || rest
                        .strip_prefix("tags/block/villager_secondary_poi/")
                        .and_then(|file| file.strip_suffix(".json"))
                        .is_some_and(|job| {
                            !job.is_empty()
                                && job.bytes().all(|b| {
                                    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'
                                })
                        }))
        }
        _ => false,
    }
}

mod assets;
mod registry;
pub mod screens;
mod states;

pub use assets::apply_armor_tags;
pub(crate) use assets::{Catalog, prepare_assets};
pub(crate) use registry::Handshake;
pub(crate) use states::StateOrders;

#[cfg(test)]
mod tests {
    use super::registry::verify;
    use super::*;
    use horizon_protocol::{buf::Writer, registry::Ids};

    #[cfg(not(target_arch = "wasm32"))]
    fn make_jar(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::{Cursor, Write};
        use zip::{ZipWriter, write::SimpleFileOptions};
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            out.start_file(*name, opts).unwrap();
            out.write_all(bytes).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn package_names(package: &[u8]) -> Vec<String> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
        let mut names = Vec::new();
        for i in 0..archive.len() {
            names.push(archive.by_index(i).unwrap().name().unwrap().into_owned());
        }
        names.sort();
        names
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn legacy_refresh_only_accepts_new_metadata_and_identical_original_files() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("demo.hmod");
        let new = dir.path().join("fresh.hmod");
        let manifest = ("horizon-mod.toml", b"id = \"demo\"".as_slice());
        let map = (
            "assets/demo/nclr/fabric_component_codecs.json",
            b"{}".as_slice(),
        );
        let asset = ("assets/demo/lang/en_us.json", b"abc".as_slice());
        std::fs::write(&old, make_jar(&[manifest, asset])).unwrap();
        std::fs::write(&new, make_jar(&[manifest, map, asset])).unwrap();
        assert!(is_codec_upgrade(&old, &new));
        assert!(!is_codec_upgrade(&old, &old));
        let screen = ("assets/demo/nclr/fabric_screens.json", b"{}".as_slice());
        for prior in [vec![manifest, asset], vec![manifest, map, asset]] {
            std::fs::write(&old, make_jar(&prior)).unwrap();
            std::fs::write(&new, make_jar(&[manifest, map, screen, asset])).unwrap();
            assert!(is_codec_upgrade(&old, &new));
            std::fs::write(&new, make_jar(&[manifest, map, screen, (asset.0, b"xyz")])).unwrap();
            assert!(!is_codec_upgrade(&old, &new));
        }
        std::fs::write(&old, make_jar(&[manifest, asset])).unwrap();
        std::fs::write(&new, make_jar(&[manifest, screen, asset])).unwrap();
        assert!(is_codec_upgrade(&old, &new));
        for different in [
            make_jar(&[manifest, map, (asset.0, b"xyz")]),
            make_jar(&[
                manifest,
                ("assets/other/nclr/fabric_component_codecs.json", b"{}"),
                asset,
            ]),
            make_jar(&[manifest, map, asset, ("extra", b"")]),
            make_jar(&[("horizon-mod.toml", b"bad"), map, asset]),
            vec![0, 1, 2],
        ] {
            std::fs::write(&new, different).unwrap();
            assert!(!is_codec_upgrade(&old, &new));
        }
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn generic_conversion_discards_injected_screens_and_invalid_class_files() {
        let jar = make_jar(&[
            ("fabric.mod.json", br#"{"id":"demo"}"#),
            ("assets/demo/nclr/fabric_screens.json", b"{}"),
            ("assets/foreign/nclr/fabric_screens.json", b"{}"),
            (
                "Bad.class",
                b"net/minecraft/world/inventory/AbstractContainerMenu",
            ),
            ("assets/demo/lang/en_us.json", b"{}"),
        ]);
        let (_, pkg) = convert(&jar).unwrap();
        assert_eq!(
            package_names(&pkg),
            ["assets/demo/lang/en_us.json", "horizon-mod.toml"]
        );
    }

    #[test]
    fn metadata_extension_requires_an_exact_field_and_session() {
        use horizon_protocol::entity_data::{EntityData, Value};
        let data = [16, 8, 1, 18, 44, 2, 0xff];
        for field in [None, Some((17, 44)), Some((18, 43))] {
            assert_eq!(
                EntityData::read_with_id(&mut Reader::new(&data), field)
                    .unwrap()
                    .len(),
                1
            );
        }
        let values = EntityData::read_with_id(&mut Reader::new(&data), Some(DUCK_FIELD)).unwrap();
        assert!(matches!(
            values.as_slice(),
            [(16, 8, Value::Bool(true)), (18, 44, Value::Id(2))]
        ));
        assert!(EntityData::read_with_id(&mut Reader::new(&data[..5]), Some(DUCK_FIELD)).is_err());
    }

    #[test]
    fn exact_registry_required() {
        let mut local = Builtin::default();
        local.registries.insert(
            "minecraft:item".into(),
            Ids::from_names(vec!["minecraft:air".into(), ITEM.into()]),
        );
        let mut w = Writer::new();
        w.varint(1);
        w.string("");
        w.varint(1);
        w.string("item");
        w.u8(0);
        w.varint(2);
        for (ns, path, delta) in [("", "air", 0), ("netherite_nugget", "netherite_nugget", 1)] {
            w.string(ns);
            w.varint(1);
            w.varint(delta);
            w.varint(1);
            w.string(path);
        }
        verify(&w.data, local.clone(), false).unwrap();
        for n in 0..w.data.len() {
            assert!(verify(&w.data[..n], local.clone(), false).is_err());
        }
        for n in 0..w.data.len() {
            let mut bad = w.data.clone();
            bad[n] ^= 0xff;
            assert!(verify(&bad, local.clone(), false).is_err());
        }
        w.data.push(0);
        assert!(verify(&w.data, local.clone(), false).is_err());
    }

    #[test]
    fn duck_tables_are_complete_and_exclusive() {
        let mut local = Builtin::default();
        let mut w = Writer::new();
        w.varint(2);
        w.string("");
        w.varint(4);
        for (registry, paths) in [
            ("item", DUCK_ITEMS.map(|(name, _)| name).to_vec()),
            ("entity_type", vec!["duck", "white_egg"]),
            ("sound_event", SOUNDS.to_vec()),
            (
                "data_component_type",
                vec!["duck/variant", "duck/sound_variant"],
            ),
            (
                "tracked_data_handler",
                vec!["duck_variant", "duck_sound_variant"],
            ),
        ] {
            if registry == "tracked_data_handler" {
                w.string("fabric-object-builder-api-v1");
                w.varint(1);
            } else {
                let mut names = vec!["minecraft:base".to_owned()];
                if registry != "data_component_type" {
                    names.extend(duck_names(paths.iter().copied()));
                }
                local
                    .registries
                    .insert(format!("minecraft:{registry}"), Ids::from_names(names));
            }
            w.string(registry);
            w.u8(0);
            let has_base = registry != "tracked_data_handler";
            w.varint(if has_base { 2 } else { 1 });
            if has_base {
                w.string("");
                w.varint(1);
                w.varint(0);
                w.varint(1);
                w.string("base");
            }
            w.string("duckmod");
            w.varint(1);
            w.varint(i32::from(has_base));
            w.varint(paths.len() as i32);
            for path in paths {
                w.string(path);
            }
        }
        verify(&w.data, local.clone(), true).unwrap();
        assert!(verify(&w.data, local.clone(), false).is_err());
        assert!(verify(&w.data[..w.data.len() - 1], local.clone(), true).is_err());
        for key in [
            "minecraft:item",
            "minecraft:sound_event",
            "minecraft:entity_type",
        ] {
            let mut wrong = local.clone();
            wrong.registries.get_mut(key).unwrap().names.swap(0, 1);
            assert!(verify(&w.data, wrong, true).is_err());
        }
        *w.data.last_mut().unwrap() = b'!';
        assert!(verify(&w.data, local, true).is_err());
    }

    #[test]
    fn unrelated_archives_are_not_converted() {
        assert!(convert(b"PK").is_err());
        assert!(convert(&[0; 32705]).is_err());
        assert!(convert(&vec![0; MAX_JAR]).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn generic_fabric_export_preserves_resources_and_safe_metadata() {
        let meta = br#"{"id":"demo-mod","name":"Demo \"Mod\"","version":"1.2.3+26.3"}"#;
        let png = b"\x89PNG\r\n\x1a\n";
        let lang = br#"{"item.demo-mod.widget":"Widget"}"#;
        let recipe = br#"{"type":"minecraft:crafting_shapeless"}"#;
        let shared = br#"{"sprite":"shared-lib:item/x"}"#;
        let atlas = br#"{"sources":[]}"#;
        let tag = br#"{"values":["demo-mod:widget"]}"#;
        let jar = make_jar(&[
            ("fabric.mod.json", meta),
            ("assets/demo-mod/textures/item/widget.png", png),
            ("assets/demo-mod/lang/en_us.json", lang),
            ("data/demo-mod/recipe/widget.json", recipe),
            ("assets/shared-lib/models/item/x.json", shared),
            ("assets/minecraft/atlases/blocks.json", atlas),
            ("data/minecraft/tags/item/demo.json", tag),
            ("data/c/tags/item/demo.json", tag),
            ("data/horizon/tags/block/golem_heads.json", b"{}"),
            ("assets/demo-mod/run.sh", b"#!/bin/sh\nexit 0\n"),
            ("assets/minecraft/lang/en_us.json", b"{}"),
            ("assets/Bad/Upper.png", png),
            ("data/horizon/other.json", b"{}"),
            ("com/example/Mod.class", b"\xca\xfe\xba\xbe"),
            ("META-INF/jars/nested.jar", b"PK"),
        ]);
        let (id, package) = convert(&jar).unwrap();
        assert_eq!(id, "demo_mod");
        let parsed = horizon_mod_package::Package::read_stream(std::io::Cursor::new(&package))
            .unwrap()
            .manifest;
        assert_eq!(parsed.id, "demo_mod");
        assert_eq!(parsed.name, "Demo \"Mod\" (Fabric JAR)");
        assert_eq!(parsed.version, "1.2.3+26.3");
        assert_eq!(
            parsed.capabilities,
            [horizon_mod_package::Capability::Registries]
        );
        assert_eq!(parsed.namespaces, ["demo-mod", "shared-lib"]);
        assert!(parsed.description.starts_with("Imported from a Fabric JAR"));
        assert_eq!(
            package_names(&package),
            [
                "assets/demo-mod/lang/en_us.json",
                "assets/demo-mod/textures/item/widget.png",
                "assets/minecraft/atlases/blocks.json",
                "assets/shared-lib/models/item/x.json",
                "data/c/tags/item/demo.json",
                "data/demo-mod/recipe/widget.json",
                "data/horizon/tags/block/golem_heads.json",
                "data/minecraft/tags/item/demo.json",
                "horizon-mod.toml",
            ]
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn generic_fabric_export_allows_empty_resources_and_normalizes_metadata() {
        let meta = br#"{"id":"con","name":"Reserved","version":"26w45a"}"#;
        let (id, package) = convert(&make_jar(&[("fabric.mod.json", meta)])).unwrap();
        assert_eq!(id, "jar_con");
        let parsed = horizon_mod_package::Package::read_stream(std::io::Cursor::new(&package))
            .unwrap()
            .manifest;
        assert_eq!(parsed.id, "jar_con");
        assert_eq!(parsed.name, "Reserved (Fabric JAR)");
        assert_eq!(parsed.version, "0.0.0+26w45a");
        assert!(parsed.namespaces.is_empty());
        assert_eq!(package_names(&package), ["horizon-mod.toml"]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn generic_resource_only_jar_uses_its_primary_namespace() {
        let png = b"\x89PNG\r\n\x1a\n";
        let jar = make_jar(&[
            ("assets/fallback-mod/textures/item/a.png", png),
            ("assets/fallback-mod/textures/item/b.png", png),
            ("assets/other/textures/item/c.png", png),
        ]);
        let (id, package) = convert(&jar).unwrap();
        assert_eq!(id, "fallback_mod");
        let parsed = horizon_mod_package::Package::read_stream(std::io::Cursor::new(&package))
            .unwrap()
            .manifest;
        assert_eq!(parsed.name, "fallback_mod (Fabric JAR)");
        assert_eq!(parsed.namespaces, ["fallback-mod", "other"]);
        assert!(
            package_names(&package).contains(&"assets/fallback-mod/textures/item/a.png".into())
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn generic_jar_without_metadata_or_resources_is_rejected() {
        let jar = make_jar(&[("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\n")]);
        assert!(
            convert(&jar)
                .unwrap_err()
                .contains("Fabric metadata or usable assets/data")
        );
    }
}
