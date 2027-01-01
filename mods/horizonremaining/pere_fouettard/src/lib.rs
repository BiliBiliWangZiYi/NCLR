//! The Whip Father: an original winter boss, and the dated Christmas events.
//! `logic.rs` holds the boss's rules, pure and tested; `noel.rs` the Advent
//! calendar, gifts and fireworks; `musique.rs` the fight's music.
pub mod logic;

mod client;
mod model;
mod musique;
mod noel;
mod server;

use mod_api::{
    self, ClientDisconnectingEvent, ClientHost, DimensionKey, Flow, Hooks, HostSide,
    LevelTickPostEvent, MusicEvent, MusicLayersEvent, RegisterCommandsEvent, RunModCommandEvent,
    ServerHost,
};

#[derive(Default)]
struct PereFouettard;

#[mod_api::horizon_mod]
impl Hooks for PereFouettard {
    fn register_entity_renderers(
        &self,
        _: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterEntityRenderersEvent<'_>,
    ) {
        client::register(event);
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        let bell = r.item_key(logic::GRELOT_ITEM);
        r.item_part(bell, server::Grelot);
    }

    fn entity_tick_listened(
        &self,
        _: &mut dyn ServerHost,
        event: &mut mod_api::EntityTickListenedEvent,
    ) {
        event.listened = true;
    }

    fn entity_tick_post(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::EntityTickPostEvent<'_>,
    ) {
        server::entity_tick_post(host, event);
    }

    fn living_incoming_damage(
        &self,
        _: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        server::living_incoming_damage(event)
    }

    fn living_death(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LivingDeathEvent<'_>,
    ) -> Flow {
        server::living_death(host, event)
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        if event.level.dimension() == DimensionKey::OVERWORLD {
            server::overworld_tick(host, event.level);
            noel::tick(host);
        }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        noel::register_commands(event.commands);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        noel::run_mod_command(host, event)
    }

    fn music(&self, _: &dyn ClientHost, event: &mut MusicEvent<'_>) {
        if musique::coupe_la_musique() {
            *event.music = None;
            event.volume = 0.0;
        }
    }

    fn music_layers(&self, host: &dyn ClientHost, event: &mut MusicLayersEvent<'_>) {
        musique::couches(host, event.layers);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        musique::effacer();
    }
}

#[cfg(test)]
mod tests {
    /// Sans bloc `sounds`, une créature au gabarit zombie a la voix du zombie.
    #[test]
    fn aucune_creature_n_a_la_voix_du_zombie() {
        let dossier = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/data/pere_fouettard/horizon/entity_type"
        );
        let mut vues = 0;
        for fichier in std::fs::read_dir(dossier).expect("les types de créatures") {
            let chemin = fichier.expect("un fichier").path();
            let json = std::fs::read_to_string(&chemin).expect("un JSON lisible");
            if !json.contains("\"minecraft:zombie\"") {
                continue;
            }
            vues += 1;
            for cle in ["sounds", "ambient", "hurt", "death", "step"] {
                assert!(
                    json.contains(&format!("\"{cle}\":")),
                    "{} : {cle} manque",
                    chemin.display()
                );
            }
        }
        assert!(vues > 0);
    }
}
