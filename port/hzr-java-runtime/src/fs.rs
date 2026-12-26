//! Bounded virtual filesystem for guest `java.nio.file` calls. Without a
//! host root every file lives in memory for the current runtime. A host may
//! provide a sandbox root; only `config/` and `game/` paths are reachable and
//! symlinks or parent traversal are rejected.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MAX_FILE: usize = 1024 * 1024;
const MAX_FILES: usize = 4096;

#[derive(Clone, Default)]
pub struct VirtualFs {
    root: Option<PathBuf>,
    files: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
}

impl VirtualFs {
    pub fn sandboxed(root: PathBuf) -> Self {
        Self {
            root: Some(root),
            ..Self::default()
        }
    }

    pub fn normalize(path: &str) -> Option<String> {
        if path.len() > 1024 || path.contains('\0') || path.contains('\\') {
            return None;
        }
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                other => {
                    if other.len() > 255 {
                        return None;
                    }
                    parts.push(other);
                }
            }
        }
        if parts.is_empty() {
            return None;
        }
        let normalized = parts.join("/");
        if !matches!(parts.first().copied(), Some("config" | "game")) {
            return None;
        }
        Some(normalized)
    }

    fn real(&self, path: &str) -> Result<Option<PathBuf>, String> {
        let Some(root) = &self.root else {
            return Ok(None);
        };
        let mut current = root.clone();
        for part in path.split('/') {
            current.push(part);
            match std::fs::symlink_metadata(&current) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err("symlink path".into());
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(Some(current))
    }

    fn parent_dirs(path: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut current = String::new();
        for part in path.split('/').take_while(|_| true) {
            if !current.is_empty() {
                out.push(current.clone());
            }
            if current.is_empty() {
                current.push_str(part);
            } else {
                current.push('/');
                current.push_str(part);
            }
        }
        out
    }

    pub fn exists(&self, path: &str) -> bool {
        let Some(path) = Self::normalize(path) else {
            return false;
        };
        if let Ok(Some(real)) = self.real(&path) {
            return std::fs::symlink_metadata(real)
                .is_ok_and(|meta| !meta.file_type().is_symlink());
        }
        if self.files.contains_key(&path) || self.dirs.contains(&path) {
            return true;
        }
        let prefix = format!("{path}/");
        self.files.keys().any(|key| key.starts_with(&prefix))
            || self.dirs.iter().any(|key| key.starts_with(&prefix))
    }

    pub fn is_file(&self, path: &str) -> bool {
        let Some(path) = Self::normalize(path) else {
            return false;
        };
        if let Ok(Some(real)) = self.real(&path) {
            return std::fs::symlink_metadata(real)
                .is_ok_and(|meta| meta.file_type().is_file());
        }
        self.files.contains_key(&path)
    }

    pub fn is_dir(&self, path: &str) -> bool {
        let Some(path) = Self::normalize(path) else {
            return false;
        };
        if let Ok(Some(real)) = self.real(&path) {
            return std::fs::symlink_metadata(real)
                .is_ok_and(|meta| meta.file_type().is_dir());
        }
        if self.dirs.contains(&path) {
            return true;
        }
        let prefix = format!("{path}/");
        self.files.keys().any(|key| key.starts_with(&prefix))
            || self.dirs.iter().any(|key| key.starts_with(&prefix))
    }

    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        let Some(path) = Self::normalize(path) else {
            return Err("invalid path".into());
        };
        if let Some(real) = self.real(&path)? {
            return match std::fs::read(real) {
                Ok(data) if data.len() <= MAX_FILE => Ok(Some(data)),
                Ok(_) => Err("file too large".into()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.to_string()),
            };
        }
        Ok(self.files.get(&path).cloned())
    }

    pub fn write(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        let Some(path) = Self::normalize(path) else {
            return Err("invalid path".into());
        };
        if data.len() > MAX_FILE {
            return Err("file too large".into());
        }
        if let Some(real) = self.real(&path)? {
            if let Some(parent) = real.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            return std::fs::write(real, data).map_err(|e| e.to_string());
        }
        if !self.files.contains_key(&path) && self.files.len() >= MAX_FILES {
            return Err("file limit".into());
        }
        for dir in Self::parent_dirs(&path) {
            self.dirs.insert(dir);
        }
        self.files.insert(path, data.to_vec());
        Ok(())
    }

    pub fn create_dir_all(&mut self, path: &str) -> Result<(), String> {
        let Some(path) = Self::normalize(path) else {
            return Err("invalid path".into());
        };
        if let Some(real) = self.real(&path)? {
            return std::fs::create_dir_all(real).map_err(|e| e.to_string());
        }
        for dir in Self::parent_dirs(&path) {
            self.dirs.insert(dir);
        }
        self.dirs.insert(path);
        Ok(())
    }

    pub fn remove(&mut self, path: &str) -> Result<bool, String> {
        let Some(path) = Self::normalize(path) else {
            return Err("invalid path".into());
        };
        if let Some(real) = self.real(&path)? {
            let meta = match std::fs::symlink_metadata(&real) {
                Ok(meta) => meta,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error.to_string()),
            };
            if meta.file_type().is_dir() {
                std::fs::remove_dir_all(real).map_err(|e| e.to_string())?;
            } else {
                std::fs::remove_file(real).map_err(|e| e.to_string())?;
            }
            return Ok(true);
        }
        let mut removed = self.files.remove(&path).is_some();
        removed |= self.dirs.remove(&path);
        let prefix = format!("{path}/");
        let keys: Vec<_> = self
            .files
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .cloned()
            .collect();
        for key in keys {
            self.files.remove(&key);
            removed = true;
        }
        let dirs: Vec<_> = self
            .dirs
            .iter()
            .filter(|key| key.starts_with(&prefix))
            .cloned()
            .collect();
        for key in dirs {
            self.dirs.remove(&key);
            removed = true;
        }
        Ok(removed)
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        let Some(from) = Self::normalize(from) else {
            return Err("invalid path".into());
        };
        let Some(to) = Self::normalize(to) else {
            return Err("invalid path".into());
        };
        if let (Some(source), Some(target)) = (self.real(&from)?, self.real(&to)?) {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            return std::fs::rename(source, target).map_err(|e| e.to_string());
        }
        let data = self.files.remove(&from).ok_or("missing source")?;
        self.write(&to, &data)
    }

    pub fn copy(&mut self, from: &str, to: &str) -> Result<(), String> {
        let Some(from) = Self::normalize(from) else {
            return Err("invalid path".into());
        };
        let Some(to) = Self::normalize(to) else {
            return Err("invalid path".into());
        };
        if let (Some(source), Some(target)) = (self.real(&from)?, self.real(&to)?) {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            return std::fs::copy(source, target)
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
        let data = self.files.get(&from).cloned().ok_or("missing source")?;
        self.write(&to, &data)
    }

    pub fn list(&self, path: &str) -> Result<Vec<String>, String> {
        let Some(path) = Self::normalize(path) else {
            return Err("invalid path".into());
        };
        if let Some(real) = self.real(&path)? {
            let mut out = Vec::new();
            for entry in std::fs::read_dir(real).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
                    continue;
                }
                if let Some(name) = entry.file_name().to_str() {
                    out.push(format!("{path}/{name}"));
                }
            }
            out.sort();
            return Ok(out);
        }
        let prefix = format!("{path}/");
        let mut out = BTreeSet::new();
        for key in self.files.keys().chain(self.dirs.iter()) {
            if let Some(rest) = key.strip_prefix(&prefix) {
                if let Some(name) = rest.split('/').next() {
                    out.insert(format!("{path}/{name}"));
                }
            }
        }
        Ok(out.into_iter().collect())
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }
}
