//! Where the cache lives and how it ages: `FileSystemUtils`, `LastAccessFile` and
//! `Bobby.cleanupOldWorlds`. Plain files; the chunks themselves are the game side's.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config;

/// `PercentEscaper(".-_ ", false)`
fn escape(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b".-_ ".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `resolveSafeDirectoryName`
pub fn safe_directory(parent: &Path, name: &str) -> PathBuf {
    let usable = !name.contains('%') && !name.contains(std::path::MAIN_SEPARATOR) && {
        let path = parent.join(name);
        path.exists() || {
            let _ = fs::create_dir_all(parent);
            fs::create_dir(&path).and_then(|()| fs::remove_dir(&path)).is_ok()
        }
    };
    if usable { parent.join(name) } else { parent.join(escape(name)) }
}

/// `resolveChild`: never out of `parent`.
pub fn child(parent: &Path, child: &str) -> PathBuf {
    let inside = Path::new(child).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    if inside { parent.join(child) } else { parent.join(escape(child)) }
}

/// `.bobby/<server>/<seed>/<namespace>/<path>`
pub fn level_directory(game_dir: &Path, server: &str, seed_hash: i64, level: &str) -> PathBuf {
    let server = if server.is_empty() { "<empty>" } else { server };
    let root = game_dir.join(".bobby");
    let server = if root.join(server).exists() { root.join(server) } else { safe_directory(&root, server) };
    let (namespace, path) = level.split_once(':').unwrap_or(("minecraft", level));
    child(&child(&server.join(seed_hash.to_string()), namespace), path)
}

pub fn now_seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn region_of(name: &str) -> Option<(i32, i32)> {
    let mut parts = name.strip_prefix("r.")?.strip_suffix(".mca")?.split('.');
    let out = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    parts.next().is_none().then_some(out)
}

fn put_var(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn get_var(bytes: &mut &[u8]) -> io::Result<u64> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let (&byte, rest) = bytes.split_first().ok_or(io::ErrorKind::UnexpectedEof)?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift.min(63);
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

/// `LastAccessFile`: when each region was last used, in `last_access`.
#[derive(Debug)]
pub struct LastAccess {
    path: PathBuf,
    regions: BTreeMap<(i32, i32), i64>,
}

impl LastAccess {
    pub fn open(directory: &Path) -> io::Result<LastAccess> {
        let path = directory.join("last_access");
        let mut regions = BTreeMap::new();
        if path.exists() {
            let data = fs::read(&path)?;
            let mut bytes = &data[..];
            get_var(&mut bytes)?; // most recent timestamp
            while !bytes.is_empty() {
                // writeVarInt of a negative coordinate is five bytes of its two's complement
                let x = get_var(&mut bytes)? as u32 as i32;
                let z = get_var(&mut bytes)? as u32 as i32;
                regions.insert((x, z), get_var(&mut bytes)? as i64);
            }
        } else {
            let now = now_seconds();
            for entry in fs::read_dir(directory)?.flatten() {
                if let Some(region) = entry.file_name().to_str().and_then(region_of) {
                    regions.insert(region, now);
                }
            }
        }
        Ok(LastAccess { path, regions })
    }

    pub fn touch(&mut self, region: (i32, i32)) {
        self.regions.insert(region, now_seconds());
    }

    pub fn save(&self) -> io::Result<()> {
        let mut out = Vec::new();
        put_var(&mut out, self.regions.values().copied().max().unwrap_or(0) as u64);
        for (&(x, z), &time) in &self.regions {
            put_var(&mut out, u64::from(x as u32));
            put_var(&mut out, u64::from(z as u32));
            put_var(&mut out, time as u64);
        }
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, out)?;
        fs::rename(&tmp, &self.path)
    }

    /// `pollRegionsOlderThan`
    pub fn take_older_than(&mut self, days: i32) -> Vec<(i32, i32)> {
        let limit = now_seconds() - i64::from(days) * 86_400;
        let old: Vec<_> = self.regions.iter().filter(|(_, t)| **t <= limit).map(|(r, _)| *r).collect();
        for region in &old {
            self.regions.remove(region);
        }
        old
    }

    /// `close`: with a day limit set, the regions past it go first.
    pub fn close(&mut self) -> io::Result<()> {
        let days = config::get().delete_unused_regions_after_days;
        if days >= 0 {
            let directory = self.path.parent().map(Path::to_owned).unwrap_or_default();
            for (x, z) in self.take_older_than(days) {
                let _ = fs::remove_file(directory.join(format!("r.{x}.{z}.mca")));
            }
        }
        self.save()
    }
}

fn everything_older_than(directory: &Path, days: i32) -> io::Result<bool> {
    let path = directory.join("last_access");
    if !path.exists() {
        LastAccess::open(directory)?.save()?;
    }
    let data = fs::read(path)?;
    Ok(get_var(&mut &data[..])? as i64 <= now_seconds() - i64::from(days) * 86_400)
}

fn entries(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory).map(|it| it.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// `cleanupOldWorlds`: whole level folders not visited for the day limit.
pub fn cleanup_old_worlds(game_dir: &Path, days: i32) {
    if days < 0 {
        return;
    }
    // the folders four levels below .bobby
    let mut levels = vec![game_dir.join(".bobby")];
    for _ in 0..4 {
        levels = levels.iter().flat_map(|d| entries(d)).filter(|p| p.is_dir()).collect();
    }
    for directory in levels {
        let delete = (|| -> io::Result<Vec<PathBuf>> {
            let mut delete = Vec::new();
            if directory.join("worlds.meta").exists() {
                let mut still_has_worlds = false;
                for world in entries(&directory).into_iter().filter(|p| p.is_dir()) {
                    if everything_older_than(&world, days)? {
                        delete.extend(entries(&world));
                    } else {
                        still_has_worlds = true;
                    }
                }
                if !still_has_worlds && everything_older_than(&directory, days)? {
                    delete.extend(entries(&directory));
                }
            } else if everything_older_than(&directory, days)? {
                delete.extend(entries(&directory).into_iter().filter(|p| !p.is_dir()));
            }
            Ok(delete)
        })();
        let Ok(delete) = delete else { continue };
        for path in delete {
            if fs::remove_file(&path).or_else(|_| fs::remove_dir(&path)).is_ok() {
                let mut parent = path.parent();
                while let Some(dir) = parent.filter(|d| d.starts_with(game_dir.join(".bobby"))) {
                    if fs::remove_dir(dir).is_err() {
                        break;
                    }
                    parent = dir.parent();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bobby-port-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn folders() {
        let d = scratch("folders");
        assert_eq!(level_directory(&d, "host.net_25565", -5, "minecraft:overworld"), d.join(".bobby/host.net_25565/-5/minecraft/overworld"));
        assert_eq!(safe_directory(&d, "a%b"), d.join("a%25b"));
        assert_eq!(child(&d, "../x"), d.join("..%2Fx"));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn last_access_round_trips_negative_regions_and_cleans() {
        let d = scratch("access");
        let level = d.join(".bobby/s/1/minecraft/overworld");
        fs::create_dir_all(&level).unwrap();
        fs::write(level.join("r.-1.2.mca"), b"x").unwrap();
        let mut a = LastAccess::open(&level).unwrap();
        a.save().unwrap();
        assert_eq!(LastAccess::open(&level).unwrap().regions.keys().copied().collect::<Vec<_>>(), vec![(-1, 2)]);
        cleanup_old_worlds(&d, 1);
        assert!(level.join("r.-1.2.mca").exists());
        cleanup_old_worlds(&d, 0);
        assert!(!d.join(".bobby/s").exists());
        assert_eq!(a.take_older_than(0), vec![(-1, 2)]);
        fs::remove_dir_all(d).unwrap();
    }
}
