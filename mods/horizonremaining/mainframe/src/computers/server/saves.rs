// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! What the world keeps of its computers: their numbers, turtles' bodies, and running computers saved whole.

use super::*;

impl Server {
    /// Save a running computer whole, to carry on when it's loaded again ([`Hibernate`]). Whether it was.
    pub(super) fn hibernate_computer(&mut self, id: u32, mode: Hibernate, wait: Duration) -> bool {
        let stamp = self.host.stamp();
        let Some(entry) = self.computers.get_mut(&id) else { return false };
        let Some(snapshot) = entry.machine.hibernate(mode, wait) else { return false };
        let boots = entry.machine.boots();
        let saved = self.save_snapshot(id, snapshot, stamp);
        if let Some(entry) = self.computers.get_mut(&id) {
            entry.checkpoint = saved.then_some(boots);
        }
        saved
    }

    pub(super) fn save_snapshot(&self, id: u32, mut snapshot: Snapshot, stamp: u64) -> bool {
        snapshot.stamp = stamp;
        snapshot.channels = self.devices.hub.with_network(|n| n.open_channels(id));
        let path = snapshot_path(&self.root, id);
        let written = path.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            && write_world_bytes(&path, &snapshot.encode()).is_ok();
        if !written {
            eprintln!("mainframe: couldn't save computer {id} to {}", path.display());
        }
        written
    }

    /// Every running computer saved whole and stopped: the server is stopping. Asked all at once, so
    /// they reach their waits together.
    pub(super) fn hibernate_all(&mut self) {
        let asked: Vec<u32> = self
            .computers
            .iter_mut()
            .filter_map(|(id, e)| e.machine.request_hibernate(Hibernate::Freeze).then_some(*id))
            .collect();
        let stamp = self.host.stamp();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        for id in asked {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let Some(entry) = self.computers.get_mut(&id) else { continue };
            if let Some(snapshot) = entry.machine.finish_hibernate(left) {
                self.save_snapshot(id, snapshot, stamp);
            }
        }
    }

    /// Write down what a turtle has now, without waiting for its tick.
    pub fn keep_turtle(&self, id: u32, body: &Turtle) {
        if let Err(err) = save_turtle(&self.root, id, body) {
            eprintln!("mainframe: cannot save turtle {id}: {err}");
        }
    }
}

/// Commit a world data file before publishing the corresponding in-memory state.
pub(super) fn write_world_file(path: &std::path::Path, data: &str) -> std::io::Result<()> {
    use std::io::Write;

    let pending = path.with_extension("pending");
    let mut file = std::fs::File::create(&pending)?;
    file.write_all(data.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(pending, path)
}

/// [`write_world_file`] for bytes.
pub(super) fn write_world_bytes(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let pending = path.with_extension("pending");
    let mut file = std::fs::File::create(&pending)?;
    file.write_all(data)?;
    file.sync_all()?;
    std::fs::rename(pending, path)
}

/// Where a hibernating computer is saved: beside the computers' folders, not in one (its files are
/// its own, and a snapshot is the machine's).
pub(super) fn snapshot_path(root: &std::path::Path, id: u32) -> PathBuf {
    root.join("hibernate").join(format!("{id}.bin"))
}

/// The snapshot to resume computer `id` from, if one was saved by this boot image. Taken: the file
/// goes, so a computer never resumes the same snapshot twice.
pub(super) fn take_snapshot(root: &std::path::Path, id: u32, stamp: u64) -> Option<Snapshot> {
    let path = snapshot_path(root, id);
    let bytes = std::fs::read(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let snapshot = Snapshot::decode(&bytes)?;
    if snapshot.stamp != stamp {
        eprintln!("mainframe: computer {id} was saved by another version of Mainframe; booting it");
        return None;
    }
    Some(snapshot)
}

pub(super) fn read_next_id(root: &std::path::Path, counter: &str) -> Option<u32> {
    match std::fs::read_to_string(root.join(counter)) {
        Ok(data) => match data.trim().parse() {
            Ok(next) => Some(next),
            Err(err) => {
                eprintln!("mainframe: invalid {counter} in {}: {err}", root.display());
                None
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Some(0),
        Err(err) => {
            eprintln!("mainframe: cannot read {counter} in {}: {err}", root.display());
            None
        }
    }
}

pub(super) fn allocate_id(root: &std::path::Path, counter: &str, next: &mut Option<u32>) -> Option<u32> {
    let id = (*next)?;
    let incremented = id.checked_add(1).filter(|&n| n <= i32::MAX as u32)?;
    if let Err(err) = write_world_file(&root.join(counter), &incremented.to_string()) {
        eprintln!("mainframe: cannot allocate {counter}: {err}");
        return None;
    }
    *next = Some(incremented);
    Some(id)
}

// Turtle bodies on disk: world/mainframe/turtle/<id>.txt, a line each for fuel, selected slot,
// facing, then one per filled slot.

pub(super) fn turtle_path(root: &std::path::Path, id: u32) -> PathBuf {
    root.join("turtle").join(format!("{id}.txt"))
}

pub(super) fn stack_record(stack: &Stack) -> Result<String, mod_api::NbtError> {
    use std::fmt::Write;

    let mut record = format!("{} {} {}", stack.item, stack.count, stack.max);
    if !stack.components.is_empty() {
        record.push(' ');
        for byte in mod_api::Tag::Compound(stack.components.clone()).to_network_bytes()? {
            let _ = write!(record, "{byte:02x}");
        }
    }
    Ok(record)
}

pub(super) fn read_stack(fields: &[&str]) -> Option<Stack> {
    let [item, count, max, extra @ ..] = fields else { return None };
    let mut stack = Stack::new(item.to_string(), count.parse().ok()?, max.parse().ok()?);
    match extra {
        [] => {}
        [hex] if hex.is_ascii() && hex.len() % 2 == 0 => {
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                .collect::<Result<Vec<_>, _>>().ok()?;
            match mod_api::Tag::from_network_bytes(&bytes, None).ok()? {
                (mod_api::Tag::Compound(components), used) if used == bytes.len() => stack.components = components,
                _ => return None,
            }
        }
        _ => return None,
    }
    Some(stack)
}

pub(super) fn save_turtle(root: &std::path::Path, id: u32, t: &Turtle) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = format!("fuel {}\nselected {}\nfacing {}\n", t.fuel, t.selected, t.facing.name());
    for (side, tool) in [("left", &t.left), ("right", &t.right), ("processor", &t.processor), ("anchor", &t.anchor)] {
        if let Some(s) = tool {
            out.push_str(&format!("{side} {}\n", stack_record(s)?));
        }
    }
    for (i, slot) in t.slots.iter().enumerate() {
        if let Some(s) = slot {
            out.push_str(&format!("slot {i} {}\n", stack_record(s)?));
        }
    }
    let path = turtle_path(root, id);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(out.as_str()) {
        std::fs::create_dir_all(path.parent().unwrap())?;
        write_world_file(&path, &out)?;
    }
    Ok(())
}

pub(super) fn load_turtle(root: &std::path::Path, id: u32, pos: [i32; 3], facing: Facing) -> Turtle {
    let mut t = Turtle::new(pos, facing);
    let Ok(text) = std::fs::read_to_string(turtle_path(root, id)) else {
        return t;
    };
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.as_slice() {
            ["fuel", n] => t.fuel = n.parse().unwrap_or(0),
            ["selected", n] => t.selected = n.parse::<usize>().unwrap_or(0).min(15),
            ["facing", f] => t.facing = Facing::from_name(f).unwrap_or(facing),
            ["left", fields @ ..] => t.left = read_stack(fields),
            ["right", fields @ ..] => t.right = read_stack(fields),
            ["processor", fields @ ..] => t.processor = read_stack(fields),
            ["anchor", fields @ ..] => t.anchor = read_stack(fields),
            ["slot", i, fields @ ..] => {
                if let Ok(i) = i.parse::<usize>()
                    && let Some(slot) = t.slots.get_mut(i)
                {
                    *slot = read_stack(fields);
                }
            }
            _ => {}
        }
    }
    t
}
