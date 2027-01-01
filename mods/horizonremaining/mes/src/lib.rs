//! `mes` — Moog's End Structures for Horizon (regenerated subset).
//!
//! The regenerated subset ships five original, procedurally generated End
//! structures (`mes:astral_meteorite`, `mes:enderpin_spikes`,
//! `mes:ender_spire`, `mes:ruined_pillar`, `mes:enderskog`); upstream `.nbt`
//! templates are All Rights Reserved, so
//! no jar byte is carried (see `LICENSE-NOTICE.md` and `tools/gen_assets.py`).
//! The design censuses live in [`runtime`]; the hooks impl is empty because
//! this is worldgen data only.

pub mod runtime;

use mod_api::{self, Hooks};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {}
