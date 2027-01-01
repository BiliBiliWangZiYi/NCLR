//! How much memory a schematic needs to load, and whether the computer has it: no file is too
//! large in itself, but one that likely won't fit is loaded only once the player asks again.
//!
//! Linux tells the memory still free (`/proc/meminfo`). Elsewhere nothing is known (the mod API
//! doesn't tell), and nothing is asked.

use std::path::Path;

/// The memory still free (and so what a load may take), where it is known.
pub fn room() -> Option<u64> {
    free()
}

/// `MemAvailable` from `/proc/meminfo`, in bytes.
#[cfg(target_os = "linux")]
fn free() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kib.checked_mul(1024)
}

#[cfg(not(target_os = "linux"))]
fn free() -> Option<u64> {
    None
}

/// About the most memory reading `path` takes at once: the file itself, its unpacked contents
/// and the block arrays read out of them (about as large again).
pub fn need(path: &Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut head = [0u8; 2];
    f.read_exact(&mut head).ok()?;
    let mut tail = [0u8; 4];
    if len >= 4 {
        f.seek(SeekFrom::End(-4)).ok()?;
        f.read_exact(&mut tail).ok()?;
    }
    let unpacked = horizonmatica_core::nbt::unpacked_size(&head, tail, len);
    Some(len.saturating_add(unpacked.saturating_mul(2)))
}
