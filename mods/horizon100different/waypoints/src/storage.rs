//! Where the waypoints are kept: one file per world or server in the mod's bulk data folder, and
//! version 1's folder, which is only ever read.
use crate::runtime::{OldName, Waypoint, World, decode, encode, is_invite_file, world_file};
use mod_api::{ConfigFileError, ConfigFiles, ConfigPath};
use std::io::ErrorKind;
use std::path::Path;

/// Version 1's folder in the game folder, which is the game's working directory. No host service
/// reads it: the settings service only answers for registered settings.
pub const VERSION_1: &str = "horizon-mods/.horizon-mod-data/waypoints";

/// `world`'s waypoints, and whether they came from version 1's files in `old` and have no file of
/// their own yet. An error is a file that is there and can't be read: writing would lose it.
pub fn read(files: &dyn ConfigFiles, old: &Path, world: &World) -> Result<(Vec<Waypoint>, bool), String> {
    let file = world_file(&world.key);
    let path = ConfigPath::new(&file).map_err(|e| format!("{file}: {e}"))?;
    match files.read(&path) {
        Ok(bytes) => return Ok((decode(&String::from_utf8_lossy(&bytes)), false)),
        Err(ConfigFileError::NotFound) => {}
        Err(e) => return Err(format!("{file}: {e}")),
    }
    // A WASM guest has no host filesystem, so the version-1 directory cannot
    // be inspected. Current save-scoped files above remain fully supported.
    #[cfg(target_arch = "wasm32")]
    {
        let _ = old;
        return Ok((Vec::new(), false));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    let mut names = vec![file];
    match &world.old {
        OldName::Same => {}
        OldName::Key(key) => names.push(world_file(key)),
        OldName::Invite(half) => names.extend(invite_files(old, half)?),
    }
    let mut waypoints: Vec<Waypoint> = Vec::new();
    let mut found = false;
    for name in names {
        let bytes = match std::fs::read(old.join(&name)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", old.join(&name).display())),
        };
        found = true;
        let more = decode(&String::from_utf8_lossy(&bytes));
        let known = waypoints.len();
        for waypoint in more {
            if !waypoints[..known].contains(&waypoint) {
                waypoints.push(waypoint);
            }
        }
    }
    Ok((waypoints, found))
    }
}

/// Replaces `world`'s file.
pub fn write(files: &dyn ConfigFiles, world: &World, waypoints: &[Waypoint]) -> Result<(), ConfigFileError> {
    files.write(&ConfigPath::new(&world_file(&world.key))?, encode(waypoints).as_bytes())
}

/// Version 1's files of the friend's world whose invite code starts with `half`, by name.
fn invite_files(old: &Path, half: &str) -> Result<Vec<String>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", old.display());
    let entries = match std::fs::read_dir(old) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failed(e)),
    };
    let mut names = Vec::new();
    for entry in entries {
        if let Ok(name) = entry.map_err(failed)?.file_name().into_string()
            && is_invite_file(&name, half)
        {
            names.push(name);
        }
    }
    names.sort_unstable();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{ConfigEntry, ConfigStat};
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    /// A server's file as version 1.1 wrote it: tabs, a hidden one, two dimensions, a death.
    const SERVER: &str = "# waypoints 1\n\
        village\t120\t64\t340\tminecraft:overworld\tAA5500\t0\t0\n\
        mine\t-75\t-9\t12\tminecraft:overworld\tFFAA00\t1\t0\n\
        portal\t15\t56\t42\tminecraft:the_nether\tAA00AA\t0\t0\n\
        Death 16\t-8\t106\t-7\tminecraft:arena_instance_0\tFF5555\t0\t1\n";
    const HOME: &str = "# waypoints 1\nHome\t1\t70\t-3\tminecraft:overworld\t55FF55\t0\t0\n";

    #[derive(Default)]
    struct Memory {
        files: RefCell<BTreeMap<String, Vec<u8>>>,
        broken: Cell<bool>,
    }

    impl ConfigFiles for Memory {
        fn read(&self, file: &ConfigPath) -> Result<Vec<u8>, ConfigFileError> {
            if self.broken.get() {
                return Err(ConfigFileError::Io("broken".into()));
            }
            self.files.borrow().get(file.as_str()).cloned().ok_or(ConfigFileError::NotFound)
        }
        fn write(&self, file: &ConfigPath, bytes: &[u8]) -> Result<(), ConfigFileError> {
            self.files.borrow_mut().insert(file.as_str().into(), bytes.into());
            Ok(())
        }
        fn list(&self, _: &ConfigPath, _: Option<&str>, _: u32) -> Result<Vec<ConfigEntry>, ConfigFileError> {
            unimplemented!()
        }
        fn stat(&self, _: &ConfigPath) -> Result<Option<ConfigStat>, ConfigFileError> {
            unimplemented!()
        }
        fn delete(&self, _: &ConfigPath) -> Result<(), ConfigFileError> {
            unimplemented!()
        }
    }

    /// Version 1's folder with these files, gone with the value.
    struct Old(PathBuf);
    impl Old {
        fn new(test: &str, files: &[(&str, &str)]) -> Self {
            let dir = std::env::temp_dir().join(format!("waypoints-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            for (name, text) in files {
                std::fs::write(dir.join(name), text).unwrap();
            }
            Self(dir)
        }
    }
    impl Drop for Old {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(waypoints: &[Waypoint]) -> Vec<&str> {
        waypoints.iter().map(|w| w.name.as_str()).collect()
    }

    #[test]
    fn a_servers_old_file_moves_over_once_and_stays() {
        let old = Old::new("server", &[("server-play.example.net.txt", SERVER)]);
        let files = Memory::default();
        let world = World::server("Play.example.net");

        let (waypoints, imported) = read(&files, &old.0, &world).unwrap();
        assert!(imported);
        assert_eq!(names(&waypoints), ["village", "mine", "portal", "Death 16"]);
        assert_eq!(waypoints[1].pos, [-75, -9, 12]);
        assert!(waypoints[1].hidden && waypoints[3].death);
        write(&files, &world, &waypoints).unwrap();
        assert_eq!(files.files.borrow()["server-play.example.net.txt"], SERVER.as_bytes());

        // From then on only the new file counts, and the old one is as it was.
        write(&files, &world, &waypoints[..1]).unwrap();
        let (waypoints, imported) = read(&files, &old.0, &world).unwrap();
        assert!(!imported);
        assert_eq!(names(&waypoints), ["village"]);
        assert_eq!(std::fs::read_to_string(old.0.join("server-play.example.net.txt")).unwrap(), SERVER);
    }

    #[test]
    fn a_world_finds_both_names_version_1_gave_it() {
        let shared = format!("{HOME}Mine\t5\t11\t5\tminecraft:overworld\tFFFFFF\t0\t0\n");
        let old = Old::new("world", &[("world-New_World__8_.txt", HOME), ("world-New_World.txt", &shared)]);
        let read = |folder| read(&Memory::default(), &old.0, &World::single_player(folder, Some("New World")));
        let (waypoints, imported) = read("New World (8)").unwrap();
        assert!(imported);
        assert_eq!(names(&waypoints), ["Home", "Mine"]);
        assert_eq!(names(&read("New World (2)").unwrap().0), ["Home", "Mine"]);
        assert_eq!(names(&read("New World").unwrap().0), ["Home", "Mine"]);
    }

    #[test]
    fn a_friends_world_finds_its_old_file() {
        let old = Old::new("friend", &[("server-friend_k7qm-3xpd.txt", HOME), ("server-friend_k7qn-3xpd.txt", SERVER)]);
        let world = World::server("Friend's world (K7QM-****)");
        assert_eq!(names(&read(&Memory::default(), &old.0, &world).unwrap().0), ["Home"]);
    }

    #[test]
    fn nothing_kept_is_no_waypoints_and_no_import() {
        let old = Old::new("nothing", &[]);
        let missing = old.0.join("missing");
        for address in ["play.example.net", "Friend's world (K7QM-****)"] {
            assert_eq!(read(&Memory::default(), &missing, &World::server(address)), Ok((Vec::new(), false)));
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_not_an_empty_list() {
        let old = Old::new("broken", &[("server-a.txt", HOME)]);
        let files = Memory::default();
        files.broken.set(true);
        assert!(read(&files, &old.0, &World::server("a")).is_err());
        std::fs::create_dir(old.0.join("server-b.txt")).unwrap();
        assert!(read(&Memory::default(), &old.0, &World::server("b")).is_err());
    }
}
