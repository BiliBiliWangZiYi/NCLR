//! Shared immutable input for exporters which otherwise inflate the same ZIP repeatedly.
use std::{collections::BTreeMap, fs::File, io::Read, path::Path, sync::Arc};

pub struct JarFiles {
    names: std::collections::BTreeSet<String>,
    files: BTreeMap<String, Vec<u8>>,
    // The geometry resolver uses archive order rather than lexical order.
    pub class_names: Vec<String>,
}

impl std::ops::Deref for JarFiles {
    type Target = BTreeMap<String, Vec<u8>>;
    fn deref(&self) -> &Self::Target {
        &self.files
    }
}

impl JarFiles {
    pub fn open(path: &Path) -> Result<Arc<Self>, String> {
        crate::session::cached(
            path,
            |s| &s.files,
            || {
                let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let mut archive =
                    zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", path.display()))?;
                let mut files = BTreeMap::new();
                let mut class_names = Vec::new();
                for i in 0..archive.len() {
                    let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                    if entry.is_dir() {
                        continue;
                    }
                    let name = entry.name().map_err(|e| e.to_string())?.into_owned();
                    if let Some(class) = name.strip_suffix(".class") {
                        class_names.push(class.to_owned());
                    }
                    let mut bytes = Vec::new();
                    entry
                        .read_to_end(&mut bytes)
                        .map_err(|e| format!("{name}: {e}"))?;
                    files.insert(name, bytes);
                }
                Ok(Self {
                    names: class_names.iter().cloned().collect(),
                    files,
                    class_names,
                })
            },
        )
    }
}

/// Sorted internal class names, with byte storage shared by all interpreters.
#[derive(Clone)]
pub struct ClassFiles(Arc<JarFiles>);

impl ClassFiles {
    pub fn open(path: &Path) -> Result<Self, String> {
        JarFiles::open(path).map(Self)
    }
    pub fn get(&self, internal: &str) -> Option<&Vec<u8>> {
        self.0.get(&format!("{internal}.class"))
    }
    pub fn contains_key(&self, internal: &str) -> bool {
        self.0.names.contains(internal)
    }
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.names.iter()
    }
    pub fn by_short(&self, short: fn(&str) -> &str) -> BTreeMap<String, String> {
        self.0
            .class_names
            .iter()
            .map(|name| (short(name).to_owned(), name.clone()))
            .collect()
    }
}
