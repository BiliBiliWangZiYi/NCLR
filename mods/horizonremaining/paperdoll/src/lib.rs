// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Paper Doll for Horizon: Fuzss's Paper Doll (github.com/Fuzss/paperdoll, branch 26.3.x, commit
// 0883044, MPL-2.0) translated file by file. Each module is the Java file of the same name; only the
// Minecraft/Fabric calls changed, each to its Horizon counterpart (a hook, a mod API call, or a
// `[[native.mixin]]` in horizon-mod.toml, whose helpers are in `src/mixins/`).

pub mod client;
pub mod config;
pub mod fabric;
pub mod horizon;
pub mod mixin;
pub mod paper_doll;
pub use fabric::paper_doll_fabric::{hooks, opened_from_mods_page, take_opened_from_mods_page};
pub use paper_doll::MOD_ID as MODID;
