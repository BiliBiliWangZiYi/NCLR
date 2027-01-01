//! Fail-closed e4mc relay facade for Horizon WASM.
//!
//! A real e4mc session requires UDP/QUIC sockets plus raw TCP forwarding to the integrated LAN
//! server. ABI 1 offers none of those host capabilities. Commands and settings stay available,
//! and starting a session reports the limitation instead of pretending a public address exists.

use std::sync::Mutex;

pub enum Event {
    Domain(String),
    Broadcast(String),
    Failed(String),
    Stopped,
}

pub struct Session {
    pub port: u16,
    reported: Mutex<bool>,
}

impl Session {
    pub fn start(port: u16) -> Self {
        Self {
            port,
            reported: Mutex::new(false),
        }
    }

    pub fn drain(&self) -> Vec<Event> {
        let mut reported = self.reported.lock().unwrap_or_else(|e| e.into_inner());
        if *reported {
            return Vec::new();
        }
        *reported = true;
        vec![Event::Failed(
            "public relay tunnels need UDP/QUIC and TCP forwarding, which Horizon WASM does not expose"
                .into(),
        )]
    }

    pub fn stop(self) {}
}
