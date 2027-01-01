//! The record on disk, beside the mod's settings: `snapshot` (the player's own values) and
//! `applied` (the boost's), as version 1 kept them, and `previous` during a switch.
use crate::values::{self, Plan, Record, Switch, Values};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

/// The mod's settings folder, in the game folder.
pub const DIR: &str = "horizon-mods/.horizon-mod-data/perf_boost";
const SNAPSHOT: &str = "snapshot";
const APPLIED: &str = "applied";
const PREVIOUS: &str = "previous";

/// What is stored. A file that is there but can't be read is an error, never "nothing stored":
/// the boosted settings would be taken for the player's own.
fn read(dir: &Path, current: &Values) -> io::Result<Option<Record>> {
    let file = |name: &str| match fs::read_to_string(dir.join(name)) {
        // Version 1 emptied the files instead of removing them.
        Ok(text) if text.trim().is_empty() => Ok(None),
        Ok(text) => Ok(Some(Values::parse(&text, current))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let Some(own) = file(SNAPSHOT)? else {
        return Ok(None);
    };
    Ok(Some(Record {
        own,
        applied: file(APPLIED)?,
        previous: file(PREVIOUS)?,
    }))
}

/// Replaces a file whole: a crash leaves the old one or the new one.
fn write(dir: &Path, name: &str, values: &Values) -> io::Result<()> {
    let new = dir.join(format!("{name}.new"));
    let mut file = fs::File::create(&new)?;
    file.write_all(values.text().as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(new, dir.join(name))
}

fn remove(dir: &Path, name: &str) -> io::Result<()> {
    match fs::remove_file(dir.join(name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Plans the switch and stores what gets the player's settings back, before any of them change.
/// On an error nothing may change.
pub fn begin(dir: &Path, to: Switch, upscaled: bool, current: &Values) -> io::Result<Plan> {
    let stored = read(dir, current)?;
    let plan = values::plan(to, upscaled, current, stored.as_ref());
    if let Some(record) = &plan.record {
        let settled = stored.is_some_and(|s| {
            s.previous.is_none() && s.own == record.own && s.applied == record.applied
        });
        if !settled {
            fs::create_dir_all(dir)?;
            // In this order: whichever are written, `plan` tells the player's values from ours.
            for (name, values) in [
                (PREVIOUS, record.previous.as_ref()),
                (SNAPSHOT, Some(&record.own)),
                (APPLIED, record.applied.as_ref()),
            ] {
                if let Some(values) = values {
                    write(dir, name, values)?;
                }
            }
        }
    }
    Ok(plan)
}

/// The game's settings files hold the plan's values: drops what is no longer needed.
pub fn finish(dir: &Path, plan: &Plan) -> io::Result<()> {
    if plan.record.is_none() {
        // The snapshot first: without it the others mean nothing.
        remove(dir, SNAPSHOT)?;
        remove(dir, APPLIED)?;
    }
    remove(dir, PREVIOUS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::tests::{BALANCED, MAX, OFF, mine};
    use std::path::PathBuf;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("perf-boost-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_boost_and_off_leave_your_settings_and_no_files() {
        let f = Folder::new("round");
        let own = mine();
        let on = begin(&f.0, MAX, false, &own).unwrap();
        assert_eq!(f.names(), ["applied", "previous", "snapshot"]);
        finish(&f.0, &on).unwrap();
        assert_eq!(f.names(), ["applied", "snapshot"]);
        // A restart writes nothing.
        assert_eq!(
            begin(&f.0, MAX, false, &on.values).unwrap().values,
            on.values
        );
        assert_eq!(f.names(), ["applied", "snapshot"]);
        let off = begin(&f.0, OFF, false, &on.values).unwrap();
        assert_eq!(
            f.names(),
            ["applied", "snapshot"],
            "kept until the settings are saved"
        );
        assert_eq!(off.values, own);
        finish(&f.0, &off).unwrap();
        assert!(f.names().is_empty());
    }

    /// Whichever of a switch's writes a crash cuts off, Off gives the player's values back.
    #[test]
    fn a_crash_between_the_writes_loses_nothing() {
        let own = mine();
        for written in 0..=3 {
            let f = Folder::new(&format!("crash-{written}"));
            let max = begin(&f.0, MAX, false, &own).unwrap();
            finish(&f.0, &max).unwrap();
            let mut now = max.values.clone();
            // The player's change, which happens to be Balanced's value.
            now.render_distance = 16;
            let old = |name| fs::read(f.0.join(name)).unwrap();
            let kept = [(SNAPSHOT, old(SNAPSHOT)), (APPLIED, old(APPLIED))];
            begin(&f.0, BALANCED, false, &now).unwrap();
            if written < 1 {
                remove(&f.0, PREVIOUS).unwrap();
            }
            for (i, (name, text)) in kept.iter().enumerate() {
                if written < i + 2 {
                    fs::write(f.0.join(name), text).unwrap();
                }
            }
            let off = begin(&f.0, OFF, false, &now).unwrap();
            let want = Values {
                render_distance: 16,
                ..own.clone()
            };
            assert_eq!(off.values, want, "{written} written");
        }
    }

    #[test]
    fn version_1_files_give_the_settings_back() {
        let f = Folder::new("v1");
        fs::create_dir_all(&f.0).unwrap();
        let snapshot = "render_distance=32\nsimulation_distance=12\nentity_distance=1\n\
            particles=0\nclouds=fast\nentity_shadows=true\nbiome_blend=2\nweather_radius=10\n\
            improved_transparency=true\nentity_culling=false\nleaf_culling=off\nfxaa=false\n\
            taa=false\ntranslucent_batching=false\n";
        let applied = "render_distance=12\nsimulation_distance=6\nentity_distance=0.5\n\
            particles=2\nclouds=false\nentity_shadows=false\nbiome_blend=0\nweather_radius=3\n\
            improved_transparency=false\nentity_culling=true\nleaf_culling=solid_aggressive\n\
            fxaa=false\ntaa=false\ntranslucent_batching=true\n";
        fs::write(f.0.join(SNAPSHOT), snapshot).unwrap();
        fs::write(f.0.join(APPLIED), applied).unwrap();
        let own = Values::parse(snapshot, &mine());
        let boosted = Values::parse(applied, &mine());
        assert_eq!(begin(&f.0, MAX, false, &boosted).unwrap().values, boosted);
        assert_eq!(begin(&f.0, OFF, false, &boosted).unwrap().values, own);
        // Turned off in version 1.
        fs::write(f.0.join(SNAPSHOT), "").unwrap();
        fs::write(f.0.join(APPLIED), "").unwrap();
        assert_eq!(begin(&f.0, OFF, false, &boosted).unwrap().values, boosted);
    }

    #[test]
    fn an_unreadable_snapshot_stops_the_switch() {
        let f = Folder::new("unreadable");
        fs::create_dir_all(&f.0).unwrap();
        fs::write(f.0.join(SNAPSHOT), [0xff, 0xfe]).unwrap();
        assert!(begin(&f.0, MAX, false, &mine()).is_err());
        assert_eq!(fs::read(f.0.join(SNAPSHOT)).unwrap(), [0xff, 0xfe]);
    }
}
