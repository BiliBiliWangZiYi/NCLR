// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! A computer's file system: its own folder on the host, plus the read-only `rom`.
//!
//! Guests only ever see paths relative to the computer's root, with `/` separators. A path that would
//! climb out of the root is refused, and symlinks are never followed, so a guest can't read or write
//! anything else on the host.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use crate::computers::abi::Value;

/// The default capacity of a computer's drive, as in CC (1 MB).
pub const DEFAULT_CAPACITY: u64 = 1_000_000;

/// The read-only files every computer sees under `rom/`.
pub type Rom = &'static [(&'static str, &'static [u8])];

/// A floppy disk's capacity, as in CC.
pub const DISK_CAPACITY: u64 = 125_000;

/// Another folder seen at the top level under `name` (a floppy disk in a drive: `disk`, `disk2`).
#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    pub name: String,
    pub root: PathBuf,
    pub capacity: u64,
}

/// The mounts a computer has; the game changes them as disks come and go.
pub type Mounts = std::sync::Arc<std::sync::Mutex<Vec<Mount>>>;

pub struct FileSystem {
    root: PathBuf,
    capacity: u64,
    rom: Rom,
    mounts: Mounts,
}

/// A path split into its parts, with `.` and `..` resolved.
fn normalise(path: &str) -> Result<Vec<String>, String> {
    let mut parts: Vec<String> = Vec::new();
    for part in path.split(['/', '\\']) {
        let clean: String = part
            .chars()
            .filter(|c| !matches!(c, '"' | ':' | '<' | '>' | '?' | '|' | '*') && !c.is_control())
            .collect();
        match clean.as_str() {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("/{path}: Invalid Path"));
                }
            }
            _ if clean.chars().all(|c| c == '.') => {}
            _ => parts.push(clean),
        }
    }
    Ok(parts)
}

fn is_rom(parts: &[String]) -> bool {
    parts.first().is_some_and(|p| p == "rom")
}

fn join(parts: &[String]) -> String {
    parts.join("/")
}

impl FileSystem {
    pub fn new(root: impl Into<PathBuf>, capacity: u64, rom: Rom) -> std::io::Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(FileSystem {
            root,
            capacity,
            rom,
            mounts: Mounts::default(),
        })
    }

    pub fn with_mounts(mut self, mounts: Mounts) -> Self {
        self.mounts = mounts;
        self
    }

    fn mount(&self, parts: &[String]) -> Option<Mount> {
        let first = parts.first()?;
        self.mounts.lock().unwrap().iter().find(|m| &m.name == first).cloned()
    }

    /// The folder and capacity of the drive `parts` is on.
    fn drive(&self, parts: &[String]) -> (PathBuf, u64) {
        match self.mount(parts) {
            Some(m) => (m.root, m.capacity),
            None => (self.root.clone(), self.capacity),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The host path for a writable path, refusing symlinks anywhere along it.
    fn host(&self, parts: &[String]) -> Result<PathBuf, String> {
        let (mut p, rest) = match self.mount(parts) {
            Some(m) => {
                let _ = std::fs::create_dir_all(&m.root);
                (m.root, &parts[1..])
            }
            None => (self.root.clone(), parts),
        };
        for part in rest {
            p.push(part);
            if let Ok(meta) = std::fs::symlink_metadata(&p)
                && meta.file_type().is_symlink()
            {
                return Err(format!("/{}: Access denied", join(parts)));
            }
        }
        Ok(p)
    }

    fn rom_file(&self, parts: &[String]) -> Option<&'static [u8]> {
        let want = join(parts);
        self.rom.iter().find(|(p, _)| *p == want).map(|(_, c)| *c)
    }

    fn rom_is_dir(&self, parts: &[String]) -> bool {
        let prefix = format!("{}/", join(parts));
        parts.len() == 1 || self.rom.iter().any(|(p, _)| p.starts_with(&prefix))
    }

    fn rom_list(&self, parts: &[String]) -> Vec<String> {
        let prefix = format!("{}/", join(parts));
        let mut names: Vec<String> = self
            .rom
            .iter()
            .filter_map(|(p, _)| p.strip_prefix(&prefix))
            .map(|rest| rest.split('/').next().unwrap_or(rest).to_string())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn exists(&self, path: &str) -> Result<bool, String> {
        let parts = normalise(path)?;
        if parts.is_empty() {
            return Ok(true);
        }
        if is_rom(&parts) {
            return Ok(self.rom_file(&parts).is_some() || self.rom_is_dir(&parts));
        }
        Ok(self.host(&parts)?.exists())
    }

    pub fn is_dir(&self, path: &str) -> Result<bool, String> {
        let parts = normalise(path)?;
        if parts.is_empty() {
            return Ok(true);
        }
        if is_rom(&parts) {
            return Ok(self.rom_file(&parts).is_none() && self.rom_is_dir(&parts));
        }
        Ok(self.host(&parts)?.is_dir())
    }

    pub fn is_read_only(&self, path: &str) -> Result<bool, String> {
        Ok(is_rom(&normalise(path)?))
    }

    pub fn list(&self, path: &str) -> Result<Vec<String>, String> {
        let parts = normalise(path)?;
        if is_rom(&parts) {
            if !self.rom_is_dir(&parts) || self.rom_file(&parts).is_some() {
                return Err(format!("/{}: Not a directory", join(&parts)));
            }
            return Ok(self.rom_list(&parts));
        }
        let dir = self.host(&parts)?;
        if !dir.is_dir() {
            return Err(format!("/{}: Not a directory", join(&parts)));
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        if parts.is_empty() {
            names.push("rom".into());
            names.extend(self.mounts.lock().unwrap().iter().map(|m| m.name.clone()));
        }
        names.sort();
        names.dedup();
        Ok(names)
    }

    pub fn size(&self, path: &str) -> Result<u64, String> {
        let parts = normalise(path)?;
        if is_rom(&parts) {
            return match self.rom_file(&parts) {
                Some(c) => Ok(c.len() as u64),
                None if self.rom_is_dir(&parts) => Ok(0),
                None => Err(format!("/{}: No such file", join(&parts))),
            };
        }
        let p = self.host(&parts)?;
        let meta = std::fs::metadata(&p).map_err(|_| format!("/{}: No such file", join(&parts)))?;
        Ok(if meta.is_dir() { 0 } else { meta.len() })
    }

    fn used(dir: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .filter_map(|e| e.ok())
            .map(|e| match e.file_type() {
                Ok(t) if t.is_dir() => 500 + Self::used(&e.path()),
                Ok(t) if t.is_file() => e.metadata().map(|m| m.len().max(500)).unwrap_or(500),
                _ => 0,
            })
            .sum()
    }

    pub fn free_space(&self) -> u64 {
        self.capacity.saturating_sub(Self::used(&self.root))
    }

    /// Free space on the drive `path` is on.
    pub fn free_space_at(&self, path: &str) -> u64 {
        let parts = normalise(path).unwrap_or_default();
        let (root, capacity) = self.drive(&parts);
        capacity.saturating_sub(Self::used(&root))
    }

    fn writable(&self, path: &str) -> Result<(Vec<String>, PathBuf), String> {
        let parts = normalise(path)?;
        // The root, the rom and a mount itself can't be written, moved or deleted.
        if is_rom(&parts) || parts.is_empty() || (parts.len() == 1 && self.mount(&parts).is_some()) {
            return Err(format!("/{}: Access denied", join(&parts)));
        }
        let host = self.host(&parts)?;
        Ok((parts, host))
    }

    pub fn make_dir(&self, path: &str) -> Result<(), String> {
        let (parts, host) = self.writable(path)?;
        if host.is_file() {
            return Err(format!("/{}: File exists", join(&parts)));
        }
        std::fs::create_dir_all(&host).map_err(|e| e.to_string())
    }

    pub fn delete(&self, path: &str) -> Result<(), String> {
        let (_, host) = self.writable(path)?;
        if host.is_dir() {
            std::fs::remove_dir_all(&host).map_err(|e| e.to_string())
        } else if host.exists() {
            std::fs::remove_file(&host).map_err(|e| e.to_string())
        } else {
            Ok(())
        }
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let parts = normalise(path)?;
        if is_rom(&parts) {
            return self
                .rom_file(&parts)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| format!("/{}: No such file", join(&parts)));
        }
        let host = self.host(&parts)?;
        if host.is_dir() {
            return Err(format!("/{}: Is a directory", join(&parts)));
        }
        std::fs::read(&host).map_err(|_| format!("/{}: No such file", join(&parts)))
    }

    pub fn write(&self, path: &str, data: &[u8], append: bool) -> Result<(), String> {
        let (parts, host) = self.writable(path)?;
        if host.is_dir() {
            return Err(format!("/{}: Cannot write to directory", join(&parts)));
        }
        let old = if host.is_file() {
            std::fs::metadata(&host).map(|m| m.len().max(500)).unwrap_or(0)
        } else {
            0
        };
        let new_len = data.len() as u64 + if append { old } else { 0 };
        if new_len.max(500) > self.free_space_at(&join(&parts)) + old {
            return Err("Out of space".into());
        }
        if let Some(parent) = host.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(&host)
            .map_err(|e| e.to_string())?;
        f.write_all(data).map_err(|e| e.to_string())
    }

    fn copy_tree(&self, from: &[String], to: &[String]) -> Result<(), String> {
        let path = join(from);
        if self.is_dir(&path)? {
            self.make_dir(&join(to))?;
            for name in self.list(&path)? {
                let mut f = from.to_vec();
                f.push(name.clone());
                let mut t = to.to_vec();
                t.push(name);
                self.copy_tree(&f, &t)?;
            }
            Ok(())
        } else {
            let data = self.read(&path)?;
            self.write(&join(to), &data, false)
        }
    }

    pub fn copy(&self, from: &str, to: &str) -> Result<(), String> {
        let f = normalise(from)?;
        let t = normalise(to)?;
        if !self.exists(from)? {
            return Err(format!("/{}: No such file", join(&f)));
        }
        if self.exists(to)? {
            return Err(format!("/{}: File exists", join(&t)));
        }
        if t.starts_with(&f) {
            return Err("Can't copy a directory inside itself".into());
        }
        self.copy_tree(&f, &t)
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), String> {
        let (f, fh) = self.writable(from)?;
        let (t, th) = self.writable(to)?;
        if !fh.exists() {
            return Err(format!("/{}: No such file", join(&f)));
        }
        if th.exists() {
            return Err(format!("/{}: File exists", join(&t)));
        }
        if t.starts_with(&f) {
            return Err("Can't move a directory inside itself".into());
        }
        if let Some(parent) = th.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&fh, &th).map_err(|e| e.to_string())
    }

    /// Run an `fs` method from a guest.
    pub fn call(&self, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        let s = |i: usize| -> Result<String, String> {
            args.get(i)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| format!("bad argument #{} (string expected)", i + 1))
        };
        let unit = |r: Result<(), String>| r.map(|()| vec![]);
        match method {
            "list" => Ok(vec![Value::list(self.list(&s(0)?)?.into_iter().map(Value::from))]),
            "exists" => Ok(vec![Value::Bool(self.exists(&s(0)?).unwrap_or(false))]),
            "isDir" => Ok(vec![Value::Bool(self.is_dir(&s(0)?).unwrap_or(false))]),
            "isReadOnly" => Ok(vec![Value::Bool(self.is_read_only(&s(0)?)?)]),
            "getSize" => Ok(vec![Value::Number(self.size(&s(0)?)? as f64)]),
            "getFreeSpace" => Ok(vec![Value::Number(self.free_space_at(&s(0).unwrap_or_default()) as f64)]),
            "getCapacity" => {
                let parts = normalise(&s(0).unwrap_or_default())?;
                Ok(vec![Value::Number(self.drive(&parts).1 as f64)])
            }
            "getDrive" => {
                let p = s(0)?;
                Ok(vec![if !self.exists(&p)? {
                    Value::Nil
                } else if self.is_read_only(&p)? {
                    Value::str("rom")
                } else if let Some(m) = self.mount(&normalise(&p)?) {
                    Value::from(m.name)
                } else {
                    Value::str("hdd")
                }])
            }
            "makeDir" => unit(self.make_dir(&s(0)?)),
            "delete" => unit(self.delete(&s(0)?)),
            "move" => unit(self.rename(&s(0)?, &s(1)?)),
            "copy" => unit(self.copy(&s(0)?, &s(1)?)),
            // Whole-file reads and writes; the Lua `fs.open` handles buffer on top of these.
            "readFile" => match self.read(&s(0)?) {
                Ok(data) => Ok(vec![Value::String(data)]),
                Err(e) => Ok(vec![Value::Nil, Value::from(e)]),
            },
            "writeFile" => {
                let data = args.get(1).and_then(Value::as_bytes).unwrap_or_default();
                let append = args.get(2).is_some_and(Value::truthy);
                match self.write(&s(0)?, data, append) {
                    Ok(()) => Ok(vec![Value::Bool(true)]),
                    Err(e) => Ok(vec![Value::Nil, Value::from(e)]),
                }
            }
            "attributes" => {
                let p = s(0)?;
                if !self.exists(&p)? {
                    return Err(format!("/{}: No such file", join(&normalise(&p)?)));
                }
                let mut out = vec![
                    (Value::str("size"), Value::Number(self.size(&p)? as f64)),
                    (Value::str("isDir"), Value::Bool(self.is_dir(&p)?)),
                    (Value::str("isReadOnly"), Value::Bool(self.is_read_only(&p)?)),
                ];
                let parts = normalise(&p)?;
                if let Some(meta) = (!is_rom(&parts)).then(|| std::fs::metadata(self.host(&parts).ok()?).ok()).flatten() {
                    let ms = |t: std::io::Result<std::time::SystemTime>| {
                        Some(t.ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as f64)
                    };
                    let times = [("created", ms(meta.created())), ("modified", ms(meta.modified()))];
                    out.extend(times.into_iter().filter_map(|(k, t)| Some((Value::str(k), Value::Number(t?)))));
                }
                Ok(vec![Value::Table(out)])
            }
            _ => Err(format!("No such method {method}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static ROM: Rom = &[
        ("rom/bios.lua", b"-- bios"),
        ("rom/programs/ls.lua", b"-- ls"),
    ];

    fn fs() -> (tempdir::Dir, FileSystem) {
        let d = tempdir::Dir::new();
        let f = FileSystem::new(d.path(), 10_000, ROM).unwrap();
        (d, f)
    }

    #[test]
    fn normalises_paths_and_refuses_escapes() {
        assert_eq!(normalise("/a//b/./c/../d").unwrap(), ["a", "b", "d"]);
        assert_eq!(normalise("a\\b").unwrap(), ["a", "b"]);
        assert!(normalise("..").is_err());
        assert!(normalise("a/../../etc/passwd").is_err());
        assert_eq!(normalise("a/.../b").unwrap(), ["a", "b"]);
        assert_eq!(normalise("we*ird?:name").unwrap(), ["weirdname"]);
    }

    #[test]
    fn reads_writes_and_lists() {
        let (_d, f) = fs();
        f.write("docs/hello.txt", b"hi", false).unwrap();
        f.write("docs/hello.txt", b" there", true).unwrap();
        assert_eq!(f.read("docs/hello.txt").unwrap(), b"hi there");
        assert_eq!(f.list("").unwrap(), ["docs", "rom"]);
        assert_eq!(f.list("docs").unwrap(), ["hello.txt"]);
        assert!(f.is_dir("docs").unwrap());
        f.copy("docs", "backup").unwrap();
        f.rename("backup/hello.txt", "moved.txt").unwrap();
        assert_eq!(f.read("moved.txt").unwrap(), b"hi there");
        f.delete("docs").unwrap();
        assert!(!f.exists("docs").unwrap());
    }

    #[test]
    fn rom_is_read_only_and_listed() {
        let (_d, f) = fs();
        assert_eq!(f.list("rom").unwrap(), ["bios.lua", "programs"]);
        assert_eq!(f.read("/rom/bios.lua").unwrap(), b"-- bios");
        assert!(f.is_dir("rom/programs").unwrap());
        assert!(f.write("rom/x", b"no", false).is_err());
        assert!(f.delete("rom").is_err());
        assert!(f.is_read_only("rom/bios.lua").unwrap());
    }

    #[test]
    fn enforces_capacity() {
        let (_d, f) = fs();
        assert!(f.write("big", &vec![0u8; 20_000], false).is_err());
        f.write("small", &[0u8; 100], false).unwrap();
        assert!(f.free_space() < 10_000);
    }

    #[test]
    fn mounts_show_at_the_top_with_their_own_space() {
        let (_d, f) = fs();
        let disk = tempdir::Dir::new();
        let mounts = Mounts::default();
        let f = f.with_mounts(mounts.clone());
        mounts.lock().unwrap().push(Mount { name: "disk".into(), root: disk.path().to_path_buf(), capacity: 2_000 });
        f.write("disk/hello.lua", b"print(1)", false).unwrap();
        assert_eq!(std::fs::read(disk.path().join("hello.lua")).unwrap(), b"print(1)");
        assert!(f.list("").unwrap().contains(&"disk".to_string()));
        assert!(f.write("disk/big", &[0u8; 3_000], false).is_err(), "the disk's own capacity");
        assert!(f.delete("disk").is_err(), "a mount itself can't be deleted");
        assert_eq!(f.call("getDrive", &[Value::str("disk/hello.lua")]).unwrap(), vec![Value::str("disk")]);
        mounts.lock().unwrap().clear();
        assert!(!f.exists("disk/hello.lua").unwrap(), "gone when the disk is ejected");
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_symlinks() {
        let (d, f) = fs();
        let outside = tempdir::Dir::new();
        std::fs::write(outside.path().join("secret"), b"s").unwrap();
        std::os::unix::fs::symlink(outside.path(), d.path().join("link")).unwrap();
        assert!(f.read("link/secret").is_err());
        assert!(f.write("link/new", b"x", false).is_err());
        assert!(!f.list("").unwrap().contains(&"link".to_string()));
    }

    /// A temporary folder removed on drop (no dev-dependency needed).
    mod tempdir {
        use std::path::{Path, PathBuf};
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        pub struct Dir(PathBuf);
        impl Dir {
            pub fn new() -> Self {
                let p = std::env::temp_dir().join(format!(
                    "mainframe-fs-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
}
