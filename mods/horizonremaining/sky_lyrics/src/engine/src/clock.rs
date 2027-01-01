//! Monotonic and wall clock backed by the host on wasm, where `std::time::Instant` panics.

use std::ops::Add;
pub use std::time::Duration;

#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

#[cfg(target_arch = "wasm32")]
static MONO_MS: AtomicU64 = AtomicU64::new(0);
#[cfg(target_arch = "wasm32")]
static UNIX_MS: AtomicI64 = AtomicI64::new(0);

pub fn sync_millis(mono_ms: u64, unix_ms: i64) {
    #[cfg(target_arch = "wasm32")]
    {
        MONO_MS.store(mono_ms, Ordering::Relaxed);
        UNIX_MS.store(unix_ms, Ordering::Relaxed);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (mono_ms, unix_ms);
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
        Self::now().saturating_duration_since(*self)
    }

    pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.inner.saturating_duration_since(earlier.inner)
        }
        #[cfg(target_arch = "wasm32")]
        {
            Duration::from_millis(self.ms.saturating_sub(earlier.ms))
        }
    }

    pub fn duration_since(&self, earlier: Self) -> Duration {
        self.saturating_duration_since(earlier)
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

pub fn unix_secs() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
    #[cfg(target_arch = "wasm32")]
    {
        UNIX_MS.load(Ordering::Relaxed).max(0) as u64 / 1000
    }
}
