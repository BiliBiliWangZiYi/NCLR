//! Host-backed monotonic clock for wasm builds where `std::time::Instant::now` panics.

use std::ops::Add;
pub use std::time::Duration;

#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(target_arch = "wasm32")]
static MONO_MS: AtomicU64 = AtomicU64::new(0);

pub fn sync(host: &dyn mod_api::ClientHost) {
    #[cfg(target_arch = "wasm32")]
    MONO_MS.store(host.millis(), Ordering::Relaxed);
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

    pub fn elapsed(&self) -> Duration {
        Self::now().duration_since(*self)
    }

    pub fn duration_since(&self, earlier: Self) -> Duration {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.inner.saturating_duration_since(earlier.inner)
        }
        #[cfg(target_arch = "wasm32")]
        {
            Duration::from_millis(self.ms.saturating_sub(earlier.ms))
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
