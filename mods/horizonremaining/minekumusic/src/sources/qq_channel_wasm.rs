//! Fail-closed QQ Music QR login facade for Horizon WASM.
//!
//! QQ's QR flow tunnels MQTT over a TLS WebSocket. Horizon WASM has neither raw sockets nor a
//! TLS client host API, so login reports a clear error instead of attempting browser JS imports.

use crate::error::{Error, Result};

use super::accounts::NativeAccount;

pub trait QrObserver {
    fn active(&self) -> bool;
    fn image(&self, png: &[u8]);
    fn state(&self, state: &str);
}

pub struct QqQrLogin;

impl QqQrLogin {
    pub fn run_default(_observer: &dyn QrObserver) -> Result<NativeAccount> {
        Err(Error::source_access(
            "QQ Music QR login requires a TLS WebSocket and is unavailable in Horizon WASM",
        ))
    }
}
