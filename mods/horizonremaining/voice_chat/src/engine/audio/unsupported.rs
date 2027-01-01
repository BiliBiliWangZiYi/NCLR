use super::MicQueue;
use crate::mix::Mixer;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Devices {
    pub input: Result<String, String>,
    pub output: Result<String, String>,
}

impl Default for Devices {
    fn default() -> Self {
        Self {
            input: Err("not open".into()),
            output: Err("not open".into()),
        }
    }
}

pub struct AudioIo;

impl AudioIo {
    pub fn start(
        _mixer: Arc<Mutex<Mixer>>,
        _mic: Arc<MicQueue>,
        _devices: Arc<Mutex<Devices>>,
        _input: Option<String>,
        _output: Option<String>,
    ) -> Result<Self, String> {
        Err("audio is unavailable on wasm".into())
    }

    pub fn restart(&self, _input: Option<String>, _output: Option<String>) -> Result<(), String> {
        Err("audio is unavailable on wasm".into())
    }
}

pub fn list_devices() -> (Vec<String>, Vec<String>) {
    Default::default()
}
