pub(crate) mod processing;
pub(crate) mod testing;

use crate::opus::SAMPLE_RATE;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct MicQueue {
    pub samples: Mutex<VecDeque<f32>>,
    pub ready: Condvar,
    test_samples: Mutex<VecDeque<f32>>,
    test_ready: Condvar,
    test_enabled: AtomicBool,
}

impl MicQueue {
    pub fn push(&self, samples: &[f32]) {
        let mut q = self.samples.lock().unwrap();
        q.extend(samples);
        let excess = q.len().saturating_sub(SAMPLE_RATE as usize);
        q.drain(..excess);
        drop(q);
        self.ready.notify_one();
        if self.test_enabled.load(Ordering::Relaxed) {
            let mut q = self.test_samples.lock().unwrap();
            q.extend(samples);
            let excess = q.len().saturating_sub(SAMPLE_RATE as usize);
            q.drain(..excess);
            drop(q);
            self.test_ready.notify_one();
        }
    }

    pub fn clear(&self) {
        self.samples.lock().unwrap().clear();
        self.test_samples.lock().unwrap().clear();
    }

    pub(crate) fn start_test(&self) {
        self.test_samples.lock().unwrap().clear();
        self.test_enabled.store(true, Ordering::Relaxed);
    }

    pub(crate) fn stop_test(&self) {
        self.test_enabled.store(false, Ordering::Relaxed);
        self.test_samples.lock().unwrap().clear();
        self.test_ready.notify_all();
    }

    pub(crate) fn test_frame(&self) -> Option<Vec<f32>> {
        let mut q = self.test_samples.lock().unwrap();
        while q.len() < crate::opus::FRAME && self.test_enabled.load(Ordering::Relaxed) {
            q = self
                .test_ready
                .wait_timeout(q, Duration::from_millis(100))
                .unwrap()
                .0;
        }
        if !self.test_enabled.load(Ordering::Relaxed) {
            return None;
        }
        (q.len() >= crate::opus::FRAME).then(|| q.drain(..crate::opus::FRAME).collect())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod cpal;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
mod unsupported;
#[cfg(target_arch = "wasm32")]
pub use unsupported::*;

pub fn install_native_backend() {
    #[cfg(not(target_arch = "wasm32"))]
    cpal::install();
}
