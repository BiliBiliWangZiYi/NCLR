//! Local service descriptors only. Child jars and other mods never supply
//! executable classes to this VM, even when their binary names match.
use super::super::semantic;
use super::{Classes, ContentMod, binary_name};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

type Index = BTreeMap<String, Vec<String>>;

pub(crate) fn service_index<R: Read + Seek>(jar: &mut ZipArchive<R>) -> Index {
    let mut index = Index::new();
    let mut left = 128 * 1024u64;
    if jar.len() > 131072 || jar.has_duplicate_names() {
        return index;
    }
    let services: Vec<_> = jar
        .file_names()
        .flatten()
        .filter_map(|name| {
            let service = name.strip_prefix("META-INF/services/")?;
            binary_name(service).then(|| service.to_owned())
        })
        .take(256)
        .collect();
    for service in services {
        let Ok(file) = jar.by_name(&format!("META-INF/services/{service}")) else {
            continue;
        };
        let size = file.size();
        let budget = left.saturating_sub(service.len() as u64);
        if !file.is_file() || size == 0 || size > budget.min(16 * 1024) {
            continue;
        }
        left = budget - size;
        let mut raw = String::new();
        if file.take(size + 1).read_to_string(&mut raw).is_err() || raw.len() as u64 != size {
            continue;
        }
        let mut providers = Vec::<String>::new();
        for line in raw.lines() {
            let name = line.split('#').next().unwrap_or("").trim();
            if name.is_empty() || providers.iter().any(|v| v == name) {
                continue;
            }
            if !binary_name(name) || providers.len() >= 64 {
                providers.clear();
                break;
            }
            providers.push(name.to_owned());
        }
        if !providers.is_empty() {
            index.insert(service, providers);
        }
    }
    index
}

// Legacy imports did not retain META-INF. Only use an exact hash match,
// never a guessed filename or an unrelated provider from a neighbouring jar.
#[derive(Default)]
pub(crate) struct Originals(BTreeMap<PathBuf, BTreeMap<String, PathBuf>>);
impl Originals {
    fn paths(folder: &Path) -> BTreeMap<String, PathBuf> {
        let mut paths = BTreeMap::new();
        if !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return paths;
        }
        let Ok(files) = fs::read_dir(folder) else {
            return paths;
        };
        let mut left = 1024 * 1024 * 1024u64;
        for file in files.take(2048).flatten() {
            let path = file.path();
            if !path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("jar"))
            {
                continue;
            }
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() > left {
                continue;
            }
            left -= meta.len();
            if let Ok(hash) = semantic::digest(&path) {
                paths.insert(hash, path);
            }
        }
        paths
    }

    pub(super) fn recover(&mut self, m: &ContentMod, classes: &Classes) -> Index {
        if !classes.uses_service_loader() {
            return Index::new();
        }
        let hash = semantic::source_hash(m);
        if hash.is_empty() {
            log::warn!(
                "Fabric {}: missing original hash for service discovery, reimport the original JAR",
                m.id
            );
            return Index::new();
        }
        if let Some(mut jar) = self.open_matching(m) {
            return service_index(&mut jar);
        }
        log::warn!(
            "Fabric {}: missing service metadata, reimport the original JAR",
            m.id
        );
        Index::new()
    }

    // Only verified local originals may supplement a legacy analysis index.
    pub(crate) fn open_matching(&mut self, m: &ContentMod) -> Option<ZipArchive<fs::File>> {
        let hash = semantic::source_hash(m);
        if hash.is_empty() {
            return None;
        }
        let Some(folder) = m.content.source().parent().map(|p| p.join("originals")) else {
            return None;
        };
        let paths = self
            .0
            .entry(folder.clone())
            .or_insert_with(|| Self::paths(&folder));
        if let Some(path) = paths.get(&hash)
            && let Ok(mut file) = fs::File::open(path)
            && let Ok(meta) = file.metadata()
            && meta.is_file()
            && meta.len() <= super::super::MAX_JAR as u64
        {
            let mut digest = Sha256::new();
            if std::io::copy(&mut (&mut file).take(meta.len() + 1), &mut digest).ok()
                == Some(meta.len())
                && format!("{:x}", digest.finalize()) == hash
                && file.rewind().is_ok()
                && let Ok(jar) = ZipArchive::new(file)
                && jar.len() <= 131072
                && !jar.has_duplicate_names()
            {
                return Some(jar);
            }
        }
        None
    }
}
