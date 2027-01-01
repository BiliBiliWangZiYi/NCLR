//! The Twilight Forest for Horizon — the portal and the dimension, as one `impl Hooks`.
//!
//! The portal rule is [`runtime`]'s (upstream `TFPortalBlock.recursivelyValidatePortal`): a water
//! pool of at least four blocks, each standing on a sturdy floor, ringed by
//! `#twilightforest:portal/edge` blocks with `#twilightforest:portal/decoration` above them, is lit
//! into `twilightforest:twilight_portal` when a diamond is dropped in. [`portal`] is the glue that
//! asks the game and writes back; this file registers the moment.
//!
//! The dimension is [`dimension`]'s: `twilightforest:twilight_forest` with the jar's dimension
//! type, and a `BiomeSource` that answers `twilightforest:twilight_biomes` from the jar's own
//! biome grid ([`grid`], pure and unit-tested against a Java oracle). The terrain is a recorded
//! gap; `notes.md` says what is missing and why.
//!
//! LOCAL-ONLY until the maintainer approves publication (ARCHITECTURE.md §8): LGPL-2.1, rank 1,
//! publishable under the same licence with this source.

pub mod dimension;
pub mod grid;
pub mod portal;
pub mod protection;
pub mod runtime;

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{
    self, AddPackFindersEvent, Flow, Hooks, HostSide, Identifier, PackPosition, PackRegistration,
    PackType, PlayerTickPostEvent, RegisterCommandsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost,
};

/// The pack's location inside this package: `assets/twilightforest/datapack/` holds a
/// `pack.mcmeta` and the `data/` tree of the world data (`tools/pack.py::PACK_ROOT`).
///
/// A native package's own `data/` is merged as passive content; the level's worldgen registry
/// reads only packs, so the dimension's noise settings, material rule and biomes reach it only
/// through [`Hooks::add_pack_finders`] (notes.md, "The registered data pack").
const PACK_LOCATION: &str = "twilightforest:assets/twilightforest/datapack";

/// The mod's session state: how many server ticks each player has had, so the 20-tick cadence of
/// upstream's scan counts per player and survives across calls.
///
/// `Hooks` is `Any + Send + Sync` and the macro boxes one `Default` instance for the session, so
/// the state is a `Mutex` field, not a `RefCell` or a `static`.
#[derive(Default)]
struct Mod {
    ticks: Mutex<BTreeMap<u128, u32>>,
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Once, at startup: the dimension's biome source, its chunk generator and the level itself.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        dimension::register(r);
    }

    /// Offer the carried world data as a server data pack.
    ///
    /// The noise settings, the material rule and the 14 biomes live in
    /// `assets/twilightforest/datapack/`, a real pack (`pack.mcmeta` + `data/`), registered
    /// always-active and hidden so it loads in every world without a screen entry. The
    /// `horizon/` registry declarations stay in the package's own `data/` tree.
    fn add_pack_finders(&self, _host: HostSide, event: &mut AddPackFindersEvent<'_>) {
        if event.packs.pack_type() != PackType::ServerData {
            return;
        }
        // The id is a constant of this crate; a refusal would be a build-time mistake, and the
        // engine reports it (`PackFinderError`) rather than the mod acting on it.
        let Ok(location) = Identifier::parse(PACK_LOCATION) else {
            return;
        };
        let mut pack = PackRegistration::new(
            location,
            PackType::ServerData,
            mod_api::Text::literal("The Twilight Forest data"),
        );
        pack.always_active = true;
        pack.hidden = true;
        pack.position = PackPosition::Bottom;
        let _ = event.packs.add_pack_finders(pack);
    }

    /// `/twilightforest dimension [<x> <y> <z> <seed>]`: the readout the harness asserts on.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        dimension::register_commands(event);
    }

    /// Answer the readout, and let every other usage through.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        dimension::run_command(host, event)
    }

    /// After a player's tick on both logical sides (NeoForge `PlayerTickEvent.Post`): every 20
    /// ticks, scan 32 blocks around that player for a dropped catalyst standing in a framed pool.
    ///
    /// The client half does nothing: the block write and the lightning are the server's.
    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        portal::on_player_tick(host, event.player, &self.ticks);
    }
}

#[cfg(test)]
mod tests {
    //! The carried world data is a registered server data pack, not the package's passive
    //! `data/` tree (notes.md, "The registered data pack").

    use std::path::{Path, PathBuf};

    use super::PACK_LOCATION;

    /// The package root: the directory `cargo test` runs this crate from.
    fn package() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn pack_root() -> PathBuf {
        package().join("assets/twilightforest/datapack")
    }

    /// Every file under `root`, as paths relative to it.
    fn files(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(directory) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    found.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
                }
            }
        }
        found
    }

    #[test]
    fn the_finder_registers_the_pack_the_carry_writes() {
        assert_eq!(
            PACK_LOCATION, "twilightforest:assets/twilightforest/datapack",
            "the finder would register a directory the tools do not write"
        );
        let meta = std::fs::read_to_string(pack_root().join("pack.mcmeta"))
            .expect("the pack root has no pack.mcmeta: the finder would refuse the pack");
        assert!(
            meta.contains("\"pack_format\": 121"),
            "pack.mcmeta is not 26.3's data pack format: {meta}"
        );
    }

    #[test]
    fn the_pack_holds_the_registry_files_the_dimension_names() {
        let data = pack_root().join("data/twilightforest");
        for path in [
            "worldgen/noise_settings/twilight_noise_gen.json",
            "worldgen/material_rule/twilight_noise_gen.json",
            "worldgen/biome/forest.json",
            "worldgen/biome/clearing.json",
            "worldgen/biome/final_plateau.json",
        ] {
            assert!(
                data.join(path).is_file(),
                "the pack is missing {path}: the worldgen registry would not see it"
            );
        }
    }

    #[test]
    fn the_passive_data_tree_holds_only_registry_declarations() {
        let found = files(&package().join("data"));
        assert!(!found.is_empty(), "the package carries no data tree");
        for path in found {
            let shown = path.display();
            assert!(
                path.starts_with("twilightforest/horizon"),
                "a stray file in the passive data tree: {shown}"
            );
        }
    }
}
