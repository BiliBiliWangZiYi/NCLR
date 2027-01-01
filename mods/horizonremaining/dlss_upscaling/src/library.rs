//! `nvngx_dlss.dll`, NVIDIA's own file: fetched from NVIDIA's own repository once the player turned DLSS on, pinned by
//! version, size and SHA-256, and kept in the player's local application data. This mod never ships it.
use crate::ngx::symbol;
use std::ffi::c_void;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const FILE: &str = "nvngx_dlss.dll";
const VERSION: &str = "310.9.16";
/// Pinned to the commit of NVIDIA's `v310.9.16` tag.
const URL: &str = "https://raw.githubusercontent.com/NVIDIA/DLSS/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Windows_x86_64/rel/nvngx_dlss.dll";
const SIZE: u64 = 58_956_912;
const SHA256: &str = "d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e";

/// Where the library and NGX's own data live, shared by every instance of the game.
pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("horizon-dlss-upscaling").join(VERSION))
}

pub fn installed(folder: &Path) -> bool {
    matches(&folder.join(FILE))
}

/// Downloads the library into `folder`, and keeps it only if it is the pinned file.
pub fn install(folder: &Path) -> Result<(), String> {
    fetch(folder, URL)
}

fn fetch(folder: &Path, url: &str) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    // One name per process: two instances may download at once.
    let part = folder.join(format!("{FILE}.{}.part", std::process::id()));
    let result = download(url, &part).and_then(|()| {
        if !matches(&part) {
            return Err("the file received is not the expected one".into());
        }
        // Another instance may have put it there first, and hold it open.
        fs::rename(&part, folder.join(FILE)).or_else(|e| if installed(folder) { Ok(()) } else { Err(e.to_string()) })
    });
    let _ = fs::remove_file(&part);
    result
}

/// Windows' own `curl.exe`, by its full path: it follows the system's certificates and needs no library here.
fn download(url: &str, to: &Path) -> Result<(), String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let system = std::env::var_os("SystemRoot").ok_or("no SystemRoot")?;
    let status = Command::new(PathBuf::from(system).join(r"System32\curl.exe"))
        .args(["--silent", "--fail", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "30"])
        .args(["--max-filesize", &SIZE.to_string(), "--output"])
        .arg(to)
        .arg(url)
        .creation_flags(NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("download failed ({status})")) }
}

fn matches(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|m| m.len() == SIZE)
        && fs::read(file).ok().and_then(|bytes| sha256(&bytes)).is_some_and(|hash| hash == SHA256)
}

/// Windows' own SHA-256, in hexadecimal.
fn sha256(bytes: &[u8]) -> Option<String> {
    type Hash = unsafe extern "system" fn(usize, *const u8, u32, *const u8, u32, *mut u8, u32) -> i32;
    const SHA256_ALGORITHM: usize = 0x41;
    let hash: *mut c_void = symbol(Path::new("bcrypt.dll"), c"BCryptHash");
    if hash.is_null() {
        return None;
    }
    let mut out = [0u8; 32];
    // Safety: the documented signature, with each buffer's own length.
    let status = unsafe {
        let hash: Hash = std::mem::transmute(hash);
        hash(SHA256_ALGORITHM, std::ptr::null(), 0, bytes.as_ptr(), bytes.len().try_into().ok()?, out.as_mut_ptr(), 32)
    };
    (status == 0).then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_of_abc() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// A wrong file is refused and leaves nothing; the right one (`DLSS_TEST_URL`, a local copy) is kept.
    #[test]
    fn keeps_only_the_pinned_file() {
        let folder = std::env::temp_dir().join(format!("dlss-upscaling-test-{}", std::process::id()));
        let wrong = folder.join("wrong.txt");
        fs::create_dir_all(&folder).unwrap();
        fs::write(&wrong, "not a library").unwrap();
        let url = |p: &Path| format!("file:///{}", p.display().to_string().replace('\\', "/"));
        assert!(fetch(&folder, &url(&wrong)).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "only wrong.txt is left");
        if let Ok(right) = std::env::var("DLSS_TEST_URL") {
            fetch(&folder, &right).unwrap();
            assert!(installed(&folder));
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
