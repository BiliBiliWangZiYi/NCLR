//! Horizon WASM does not expose multicast UDP or TCP sockets, so automatic LAN discovery is
//! unavailable. Explicit `/e4mc start <port>` commands remain registered for UI compatibility.

pub struct Watcher;

impl Watcher {
    pub fn start() -> Self {
        Self
    }

    pub fn port(&self) -> Option<u16> {
        None
    }
}
