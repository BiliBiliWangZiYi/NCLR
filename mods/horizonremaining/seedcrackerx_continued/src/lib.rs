//! SeedCrackerX for Horizon: finds a world's seed from the structures and dungeons in the chunks the client was sent.
//!
//! - It works the seed out from positions alone. It never asks the game for the seed, in single player either.
//! - It uses only the public mod API, makes no network connection and starts no program.
//! - It writes only its settings and what it found, through Horizon's own services for that.
//!
//! The modules named `scx_*` are the port of SeedCrackerX and the SeedFinding libraries (see NOTICE.md).
#![allow(clippy::too_many_arguments)]

#[path = "core/biome.rs"]
pub mod scx_biome;
#[path = "core/dimension.rs"]
pub mod scx_dimension;
#[path = "core/lcg.rs"]
pub mod scx_lcg;
#[path = "core/mth.rs"]
pub mod scx_mth;
#[path = "core/rand.rs"]
pub mod scx_rand;
#[path = "core/seeds.rs"]
pub mod scx_seeds;
#[path = "core/sha256.rs"]
pub mod scx_sha256;
#[path = "core/version.rs"]
pub mod scx_version;
#[path = "core/worldgen_random.rs"]
pub mod scx_worldgen_random;

#[path = "feature/feature.rs"]
pub mod scx_feature;
#[path = "feature/features.rs"]
pub mod scx_features;

#[path = "cracker/data.rs"]
pub mod scx_cracker_data;
#[path = "cracker/dungeons.rs"]
pub mod scx_cracker_dungeons;
#[path = "cracker/lift.rs"]
pub mod scx_cracker_lift;
#[path = "cracker/storage.rs"]
pub mod scx_cracker_storage;
#[path = "cracker/time_machine.rs"]
pub mod scx_cracker_time_machine;

#[path = "finder/finder.rs"]
pub mod scx_finder;
#[path = "finder/piece.rs"]
pub mod scx_finder_piece;
#[path = "finder/structures_dsl.rs"]
pub mod scx_finder_structures;
#[path = "finder/finders.rs"]
pub mod scx_finders;
#[path = "finder/level.rs"]
pub mod scx_level;

#[path = "config/save.rs"]
pub mod scx_save;
#[path = "game/scanner.rs"]
pub mod scx_scanner;
#[path = "game/known.rs"]
pub mod scx_known;
#[path = "game/session.rs"]
pub mod scx_session;
#[path = "game/snapshot.rs"]
pub mod scx_snapshot;
#[path = "threads.rs"]
pub mod scx_threads;
#[path = "game/wait.rs"]
pub mod scx_wait;

mod commands;

use mod_api::{ClientDisconnectingEvent, ClientHost, ClientTickPostEvent, CommandEvent, Flow, Hooks, RegisterClientCommandsEvent, RegistrationContext, Registrar, SettingChangedEvent, SettingSpec, SubmitCustomGeometryEvent};
use scx_finder::FinderType;
use scx_session::{lock, Session, Settings};
use std::sync::Mutex;

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

#[derive(Default)]
struct SeedCracker;

fn setting(registrar: &mut dyn Registrar, mut spec: SettingSpec) {
    let key = spec.key.clone();
    let in_group = key.starts_with("find.");
    if !in_group {
        spec.tooltip = Some(format!("{}.tooltip", spec.label));
    }
    // A refused setting reads as its default.
    if registrar.register_setting(spec).is_ok() && in_group {
        let _ = registrar.categorize_setting(&key, "seedcrackerx_continued.setting.find");
    }
}

fn toggle(key: &str, default: bool) -> SettingSpec {
    SettingSpec::toggle(key, format!("seedcrackerx_continued.setting.{key}"), default)
}

#[mod_api::horizon_mod]
impl Hooks for SeedCracker {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        setting(registrar, toggle("active", true));
        let options = ["off", "on", "xray"].map(|o| format!("seedcrackerx_continued.setting.render.{o}")).to_vec();
        setting(registrar, SettingSpec::choice("render", "seedcrackerx_continued.setting.render", options, 2));
        let distances = ["64", "128", "256", "all"].map(|o| format!("seedcrackerx_continued.setting.distance.{o}")).to_vec();
        setting(registrar, SettingSpec::choice("distance", "seedcrackerx_continued.setting.distance", distances, 1));
        let speeds = ["gentle", "fast"].map(|o| format!("seedcrackerx_continued.setting.search.{o}")).to_vec();
        setting(registrar, SettingSpec::choice("search", "seedcrackerx_continued.setting.search", speeds, 0));
        setting(registrar, toggle("debug", false));
        for t in FinderType::ALL {
            setting(registrar, toggle(&t.setting(), true));
        }
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        if let Some(s) = lock(&SESSION).as_mut() {
            s.apply(Settings::read(host));
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        Session::tick(&mut lock(&SESSION), host);
    }

    fn client_disconnecting(&self, host: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        Session::end(&mut lock(&SESSION), host);
    }

    fn submit_custom_geometry(&self, _: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let lines = scx_session::outlines();
        if lines.is_empty() {
            return;
        }
        // The nearest boxes come first, so what is left out is what is farthest.
        let usage = event.draw.usage();
        let n = scx_session::share(lines.len(), usage.lines, usage.line_capacity);
        if n > 0 {
            let _ = event.draw.lines(&lines[..n]);
        }
    }

    fn register_client_commands(&self, _: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(commands::usages());
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let mut words = event.command.split_whitespace();
        if words.next() != Some("seedcracker") {
            return Flow::Continue;
        }
        let words: Vec<&str> = words.collect();
        commands::run(host, &mut lock(&SESSION), &words);
        Flow::Cancel
    }
}
