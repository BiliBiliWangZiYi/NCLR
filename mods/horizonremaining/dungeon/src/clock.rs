//! Host-backed clock for wasm builds where `std::time` is unavailable.

#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicI64, Ordering};

#[cfg(target_arch = "wasm32")]
static UNIX_MS: AtomicI64 = AtomicI64::new(0);
#[cfg(target_arch = "wasm32")]
static UNIX_SYNCED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn sync(host: &dyn mod_api::ClientHost) {
    #[cfg(target_arch = "wasm32")]
    {
        UNIX_MS.store(host.unix_millis(), Ordering::Relaxed);
        UNIX_SYNCED.store(true, Ordering::Relaxed);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = host;
}

pub fn unix_secs() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
    }
    #[cfg(target_arch = "wasm32")]
    {
        if UNIX_SYNCED.load(Ordering::Relaxed) {
            UNIX_MS.load(Ordering::Relaxed).max(0) as u64 / 1000
        } else {
            0
        }
    }
}

