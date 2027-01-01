//! Host-backed clock for wasm builds where `std::time` is unavailable.

use std::time::Duration;

#[cfg(target_arch = "wasm32")]
static MONO_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn sync(host: &dyn mod_api::ClientHost) {
    #[cfg(target_arch = "wasm32")]
    MONO_MS.store(host.millis(), std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = host;
}

#[derive(Clone, Copy, Debug)]
pub struct Instant {
    #[cfg(not(target_arch = "wasm32"))]
    inner: std::time::Instant,
    #[cfg(target_arch = "wasm32")]
    ms: u64,
}

impl Instant {
    pub fn now() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self { inner: std::time::Instant::now() }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self { ms: MONO_MS.load(std::sync::atomic::Ordering::Relaxed) }
        }
    }

    #[allow(dead_code)]
    pub fn elapsed(&self) -> Duration {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.inner.elapsed()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Duration::from_millis(MONO_MS.load(std::sync::atomic::Ordering::Relaxed).saturating_sub(self.ms))
        }
    }
}
