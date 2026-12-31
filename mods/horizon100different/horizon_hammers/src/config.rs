use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub(crate) struct Config {
    allow_breaking: AtomicBool,
}

impl Config {
    pub(crate) fn load(&self, instance: &Path) {
        let path = instance.join("config").join("horizon_hammers.conf");
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let allow_breaking = text.lines().filter_map(|line| line.split_once('='))
            .filter(|(key, _)| key.trim() == "allow_hammer_breaking")
            .filter_map(|(_, value)| value.trim().parse::<bool>().ok())
            .last()
            .unwrap_or(false);
        self.allow_breaking.store(allow_breaking, Ordering::Relaxed);
    }

    pub(crate) fn allow_breaking(&self) -> bool {
        self.allow_breaking.load(Ordering::Relaxed)
    }
}
