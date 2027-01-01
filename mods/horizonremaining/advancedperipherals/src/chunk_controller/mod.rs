//! The chunk controller: a turtle that wears it keeps its chunk loaded.

use std::sync::Arc;

use mod_api::ServerHost;
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::Answer;

pub const ITEM: &str = "advancedperipherals:chunk_controller";

pub fn register() {
    register_peripheral(Arc::new(ChunkController));
}

struct ChunkController;

impl PeripheralType for ChunkController {
    fn kind(&self) -> &'static str {
        "chunky"
    }
    fn methods(&self) -> &'static [&'static str] {
        &[]
    }
    fn upgrade(&self) -> Option<&'static str> {
        Some(ITEM)
    }
    fn keeps_loaded(&self) -> bool {
        true
    }
    fn call(&self, _: &mut dyn ServerHost, _: &mut Site<'_>, method: &str, _: &[Value]) -> Answer {
        Err(format!("No such method {method}"))
    }
}
