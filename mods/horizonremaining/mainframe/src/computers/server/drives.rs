// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Disk drives.

use super::*;

pub(super) const DRIVE_METHODS: &[&str] = &[
    "isDiskPresent", "hasData", "getMountPath", "getDiskID", "getDiskLabel", "setDiskLabel", "ejectDisk",
];

/// A disk drive: the disk in it (its ID and label), and what a computer asked of it, which the
/// drive's own tick does to the item.
#[derive(Default)]
pub struct Drive {
    pub disk: Option<(u32, Option<String>)>,
    pub(super) set_label: Option<Option<String>>,
    pub(super) eject: bool,
    pub(super) last_seen: u64,
}

impl Drive {
    /// A program's call to a drive whose disk is mounted at `mount`.
    pub(super) fn call(&mut self, mount: Option<String>, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        let disk = self.disk.clone();
        Ok(match method {
            "isDiskPresent" | "hasData" => vec![Value::Bool(disk.is_some())],
            "getMountPath" => vec![mount.map_or(Value::Nil, Value::from)],
            "getDiskID" => vec![disk.map_or(Value::Nil, |d| Value::from(d.0))],
            "getDiskLabel" => vec![disk.and_then(|d| d.1).map_or(Value::Nil, Value::from)],
            "setDiskLabel" => {
                if disk.is_none() {
                    return Err("No disk in drive".into());
                }
                let label = args.first().and_then(Value::as_str).map(|l| l.chars().take(32).collect::<String>());
                self.set_label = Some(label.filter(|l| !l.is_empty()));
                vec![]
            }
            "ejectDisk" => {
                self.eject = disk.is_some();
                vec![]
            }
            _ => return Err(format!("No such method {method}")),
        })
    }
}

/// What a drive's tick should do to the disk in it.
#[derive(Default)]
pub struct DriveUpdate {
    /// Write this ID and label onto the disk item.
    pub write: Option<(u32, Option<String>)>,
    /// Take the disk out and drop it.
    pub eject: bool,
}

/// A disk drive's tick, with the disk in it (`Some(None)`: a floppy that has no ID yet).
pub fn tick_drive(host: &dyn ServerHost, pos: [i32; 3], disk: Option<(Option<u32>, Option<String>)>) -> DriveUpdate {
    let dimension = host.dimension();
    with(host, |s| {
        let tick = s.tick;
        let mut update = DriveUpdate::default();
        let disk = disk.and_then(|(id, label)| {
            let id = match id {
                Some(id) => id,
                None => {
                    let id = allocate_id(&s.root, "next_disk_id", &mut s.next_disk_id)?;
                    update.write = Some((id, label.clone()));
                    id
                }
            };
            Some((id, label))
        });
        let mut live = s.devices.live.lock().unwrap();
        let drive = live.drives.entry((dimension, pos)).or_default();
        drive.last_seen = tick;
        drive.disk = disk;
        if let (Some(label), Some((id, _))) = (drive.set_label.take(), drive.disk.clone()) {
            drive.disk = Some((id, label.clone()));
            update.write = Some((id, label));
        }
        if std::mem::take(&mut drive.eject) && drive.disk.is_some() {
            update.eject = true;
            drive.disk = None;
        }
        update
    })
    .unwrap_or_default()
}
