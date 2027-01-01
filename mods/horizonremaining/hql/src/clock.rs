//! Host-backed clock for wasm builds where `std::time` is unavailable.
//!
//! On wasm, host entry points refresh the cached values; callers without a host
//! handle read the cached values so `Hooks::subscribed` never touches `std::time`.

use std::ops::Add;
#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

#[cfg(target_arch = "wasm32")]
static MONO_MS: AtomicU64 = AtomicU64::new(0);
#[cfg(target_arch = "wasm32")]
static UNIX_MS: AtomicI64 = AtomicI64::new(0);

pub fn sync(host: &dyn mod_api::ClientHost) {
    #[cfg(target_arch = "wasm32")]
    {
        MONO_MS.store(host.millis(), Ordering::Relaxed);
        UNIX_MS.store(host.unix_millis(), Ordering::Relaxed);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = host;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant {
    #[cfg(not(target_arch = "wasm32"))]
    inner: std::time::Instant,
    #[cfg(target_arch = "wasm32")]
    ms: u64,
}

pub use std::time::Duration;

impl Instant {
    pub fn now() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self { inner: std::time::Instant::now() }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self { ms: MONO_MS.load(Ordering::Relaxed) }
        }
    }
    pub fn duration_since(self, earlier: Self) -> Duration {
        self - earlier
    }

    pub fn elapsed(self) -> Duration {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.inner.elapsed()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Duration::from_millis(Self::now().ms.saturating_sub(self.ms))
        }
    }
}

impl Add<Duration> for Instant {
    type Output = Self;
    fn add(self, rhs: Duration) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self { inner: self.inner + rhs }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self { ms: self.ms.saturating_add(rhs.as_millis() as u64) }
        }
    }
}

pub fn unix_millis() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
    }
    #[cfg(target_arch = "wasm32")]
    {
        UNIX_MS.load(Ordering::Relaxed).max(0) as u64
    }
}

pub fn unix_secs() -> u64 {
    unix_millis() / 1000
}

impl std::ops::Sub for Instant {
    type Output = Duration;
    fn sub(self, rhs: Self) -> Duration {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.inner.saturating_duration_since(rhs.inner)
        }
        #[cfg(target_arch = "wasm32")]
        {
            Duration::from_millis(self.ms.saturating_sub(rhs.ms))
        }
    }
}
