//! Monotonic clock bridge for WASM callbacks.
//!
//! Native unit tests keep using `std::time::Instant`. In a WASM module
//! `Instant::now` is unsupported, so client ticks sync the game clock through
//! `ClientHost::millis`, while server ticks advance a 50 ms tick clock.

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use std::time::Instant;
#[cfg(target_arch = "wasm32")]
pub(crate) use wasm::{Instant, advance, entropy, now_ms, sync};

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    static NOW_MS: AtomicU64 = AtomicU64::new(0);
    static SEED: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub(crate) struct Instant(u64);

    impl Instant {
        pub(crate) fn now() -> Self {
            Self(NOW_MS.load(Ordering::Relaxed))
        }

        pub(crate) fn elapsed(&self) -> Duration {
            Duration::from_millis(Self::now().0.saturating_sub(self.0))
        }

        pub(crate) fn duration_since(&self, earlier: Self) -> Duration {
            Duration::from_millis(self.0.saturating_sub(earlier.0))
        }

        pub(crate) fn saturating_duration_since(&self, earlier: Self) -> Duration {
            self.duration_since(earlier)
        }

        pub(crate) fn checked_duration_since(&self, earlier: Self) -> Option<Duration> {
            (self.0 >= earlier.0).then(|| Duration::from_millis(self.0 - earlier.0))
        }
    }

    impl std::ops::Sub for Instant {
        type Output = Duration;

        fn sub(self, earlier: Self) -> Duration {
            self.duration_since(earlier)
        }
    }

    impl std::ops::Add<Duration> for Instant {
        type Output = Instant;

        fn add(self, duration: Duration) -> Instant {
            Instant(self.0.saturating_add(duration.as_millis().min(u128::from(u64::MAX)) as u64))
        }
    }

    pub(crate) fn sync(host: &dyn mod_api::ClientHost) {
        NOW_MS.store(host.millis(), Ordering::Relaxed);
    }

    pub(crate) fn advance() {
        NOW_MS.fetch_add(50, Ordering::Relaxed);
    }

    pub(crate) fn now_ms() -> u64 {
        NOW_MS.load(Ordering::Relaxed)
    }

    pub(crate) fn entropy() -> u64 {
        let count = SEED.fetch_add(0xD1B5_4A32_D192_ED03, Ordering::Relaxed);
        count ^ NOW_MS.load(Ordering::Relaxed).rotate_left(17)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sync(_host: &dyn mod_api::ClientHost) {}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn advance() {}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(crate) fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(crate) fn entropy() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |elapsed| elapsed.as_nanos() as u64)
}
