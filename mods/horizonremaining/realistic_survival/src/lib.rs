//! Realistic Survival : température, saisons, météo, abri, soif, nutrition, cultures, élevage et
//! ambiance pour Horizon. Carte du code : `ARCHITECTURE.md`.
//!
//! Ce fichier ne contient aucune règle de jeu : chaque hook appelle une fonction de `jeu`
//! (règle 4 de l'architecture).

pub mod domaine;
pub mod jeu;

use mod_api::{
    self, BabyEntitySpawnEvent, BiomeColorsEvent, ClientHost, ClientTickPostEvent,
    ComputeFogColorEvent, Config, ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent,
    CropGrowPreEvent, DataLoadContext, DataPackFilesEvent, DispenserActsEvent, EntityInteractEvent, EntityPlaceEvent,
    EntityTickListenedEvent, EntityTickPostEvent, ItemPickedUpEvent, MobSpawnPlacementCheckEvent, PlayerContainerCloseEvent,
    PlayerLoggedInEvent, SpawnCheck, SpawnReason,
    FillBucketEvent, Flow,
    GuiLayerDrawEvent, Hooks, HostSide, LevelRandomHost, LevelTickPostEvent,
    LivingEntityUseItemFinishEvent, LivingHealEvent, LoopContext, MusicLayersEvent,
    PlayerCloneEvent, PlayerDeepSleepEvent, PlayerDestroyedBlockEvent, PlayerLeavingEvent, PlayerLoggedOutEvent,
    PlayerTickPostEvent, RecipePropertyAddition, RecipePropertySetsEvent, RegisterCommandsEvent,
    RegisterConfigsEvent, RegisterGuiLayersEvent, RegistrationContext, RightClickBlockEvent,
    RightClickItemEvent, RunModCommandEvent, ServerHost, ShaderParamsEvent, SkyEnvironmentEvent,
    TriState,
};

use domaine::reglages::{Reglages, TEXTE_PAR_DEFAUT};
use jeu::etat::{self, MOD_ID, PARTAGE};
use jeu::{
    air, bouilloire, client, commandes, contenu, cultures, eau, ecran_titre, foyer, fraicheur, glace, gourde, hud, lave, mer,
    reserves, serveur, sol,
};

const FICHIER_REGLAGES: &str = "realistic_survival.toml";

#[derive(Default)]
struct RealisticSurvival;

fn charger_reglages(mod_id: &str, fichier: &str, texte: &str) {
    if mod_id != MOD_ID || fichier != FICHIER_REGLAGES {
        return;
    }
    let (r, refus) = Reglages::depuis_texte(texte);
    // Le climat de la partie au journal ; un changement, aussi aux opérateurs (lot « amplitudes »).
    serveur::noter_le_climat(&r);
    // Au plus vingt lignes par chargement : un fichier cassé n'inonde pas le journal (G-C8).
    const REFUS_MAX: usize = 20;
    for ligne in refus.iter().take(REFUS_MAX) {
        serveur::journal(&format!("réglages : {ligne}"));
    }
    if refus.len() > REFUS_MAX {
        serveur::journal(&format!("réglages : {} autres lignes refusées, non détaillées", refus.len() - REFUS_MAX));
    }
    *PARTAGE.reglages.write().unwrap_or_else(|e| {
        PARTAGE.reglages.clear_poison();
        e.into_inner()
    }) = std::sync::Arc::new(r);
    REGLAGES_LUS.store(true, std::sync::atomic::Ordering::Relaxed);
    etat::reglages_changes();
}

/// Le fichier de réglages a-t-il été lu au moins une fois ? L'enregistrement du bouleau en dépend
/// (revue S3).
static REGLAGES_LUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Le mod prend-il la teinte du bouleau à son compte ? Seulement si les saisons, l'ambiance et les
/// feuillus sont allumés au chargement (revue S3) ; un fichier pas encore lu compte comme les valeurs
/// par défaut (tout allumé). Changer ces réglages en cours de partie ne retire pas l'enregistrement :
/// le bouleau reprend alors la couleur du jeu (`client::couleurs_actives`), mais un autre mod qui
/// teinte le bouleau reste remplacé jusqu'au prochain démarrage.
fn prendre_le_bouleau() -> bool {
    let r = etat::reglages();
    let lus = REGLAGES_LUS.load(std::sync::atomic::Ordering::Relaxed);
    let prend = r.modules.saisons && r.modules.ambiance && r.feuillus;
    client::rapport_bouleau(&format!(
        "{} (réglages {})",
        if prend { "teinte prise par le mod, au rythme des saisons" } else { "couleur du jeu laissée" },
        if lus { "lus" } else { "pas encore lus, valeurs par défaut" },
    ));
    prend
}

#[mod_api::horizon_mod]
impl Hooks for RealisticSurvival {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        glace::retenir_goutte(registrar.particle_key("minecraft:dripping_water"));
        serveur::retenir_detresse(registrar.particle_key("minecraft:angry_villager"));
        client::retenir_flocon(registrar.particle_key("minecraft:snowflake"));
        jeu::vent::retenir_poussiere(registrar.particle_key("minecraft:trail"));
        mer::declarer(registrar);
        registrar.register_key_mapping(hud::touche_detail());
        // Une glace ramassée entamée garde son froid restant, et le rend au bloc posé.
        for nom in glace::GLACES {
            let objet = registrar.item_key(nom);
            registrar.item_part(objet, glace::GlaceEntameeObjet);
        }
        // Lot B, l'eau : gourdes, tisane et boisson fraîche qui refroidissent, filtre à charbon.
        gourde::retenir(registrar);
        bouilloire::retenir(registrar);
        for nom in [gourde::CUIR, gourde::ISOTHERME] {
            let objet = registrar.item_key(nom);
            registrar.item_part(objet, gourde::GourdeObjet);
        }
        for nom in [gourde::TISANE, gourde::FRAICHE] {
            let objet = registrar.item_key(nom);
            registrar.item_part(objet, gourde::BoissonObjet);
        }
        let filtre = registrar.item_key(gourde::FILTRE);
        registrar.item_part(filtre, gourde::FiltreObjet);
        // Lot C : le masque et la bouteille d'air ne se réparent pas dans la grille.
        for nom in [air::MASQUE, air::BOUTEILLE] {
            let objet = registrar.item_key(nom);
            registrar.item_part(objet, air::NonReparable);
        }
        // Lot D : la terre paillée porte les cultures, le voile se pose sur elles, l'ombrière tient
        // sur ses piquets, la culture morte sur sa terre.
        cultures::retenir(registrar);
        // Lot A2 : le patron d'artisanat qui coud et découd doublures et enduit.
        jeu::vetements::retenir(registrar);
        // Lot « sol » : l'herbe reste de l'herbe sous la neige du mod.
        sol::retenir(registrar);
    }

    fn blocks(&self, _context: &RegistrationContext, event: &mut mod_api::BlocksEvent<'_>) {
        // La bouilloire et le sel gemme (lot B) : leurs états et leur forme se déclarent en code.
        event.blocks.extend(contenu::blocs());
    }

    // ------------------------------------------------------------ réglages

    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event
            .configs
            .push(Config::new(MOD_ID, ConfigKind::Common, TEXTE_PAR_DEFAUT).file(FICHIER_REGLAGES));
    }

    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        charger_reglages(&event.config.mod_id, &event.config.file, &event.config.text);
    }

    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        charger_reglages(&event.config.mod_id, &event.config.file, &event.config.text);
    }

    // ------------------------------------------------------------ serveur

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(h) = host {
            serveur::tick_niveau(h, event.level);
            // Jour des saisons : vitesse de l'horloge de l'Overworld (lot « jour »).
            jeu::jour::tic(h, event.level);
            cultures::sonder_les_mures(h, event.level, etat::game_time());
            cultures::appliquer(h, event.level);
            glace::appliquer(h, event.level);
            // Lot « sol » : neige et feuilles mortes autour des joueurs, budget fixe par tic.
            sol::tic(h, event.level, etat::game_time());
            mer::appliquer(h, event.level);
            bouilloire::appliquer(h, event.level);
            foyer::appliquer(h, event.level);
            reserves::appliquer(h, event.level);
            jeu::thermique::garder_les_airs(h, event.level);
        }
    }

    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut mod_api::ChunkLoadEvent<'_>) {
        // Les océans deviennent eau de mer, une fois par chunk (§8.5).
        mer::chunk_charge(event.dimension, event.chunk);
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(h) = host else { return };
        let joueur = event.player;
        serveur::maintenir(h, joueur);
        air::maintenir(h, joueur);
        jeu::musique::maintenir_serveur(h, joueur);
        let game_time = etat::game_time();
        eau::apres_remplissage(h, joueur, game_time);
        jeu::vent::arrivee(h, joueur);
        // Une fois par seconde, décalé d'un joueur à l'autre.
        if (game_time + (joueur.uuid() % 20) as i64) % 20 == 0 {
            serveur::tick_joueur(h, joueur);
            // Le vent qui pousse (lot « vent ») : envoyé au client, qui pousse le joueur.
            jeu::vent::seconde(h, joueur);
            // Musique d'ambiance (lot « musique ») : monstres hostiles à portée, feu de camp.
            jeu::musique::seconde_serveur(h, joueur);
            // L'air après la chaleur : la zone de la pièce vient d'avancer (lot C).
            air::seconde(h, joueur);
            // Toutes les 10 s : les foyers allumés de sa zone sont suivis (lot C, revue F2).
            if (game_time / 20 + (joueur.uuid() % 10) as i64) % 10 == 0 {
                foyer::retrouver(h, joueur);
            }
        }
        // Une fois par minute, décalé d'un joueur à l'autre : la fraîcheur de ses vivres (lot E).
        if (game_time + (joueur.uuid() % fraicheur::PERIODE as u128) as i64) % fraicheur::PERIODE == 0 {
            fraicheur::inventaire(h, joueur);
        }
    }

    fn player_tick_pre(&self, host: HostSide, event: &mut mod_api::PlayerTickPreEvent) {
        // Le vent pousse le joueur local du côté client, comme un tapis roulant (lot « vent »).
        if let HostSide::Client(h) = host {
            jeu::vent::tic_client(h, event.player);
            // La température du conteneur ouvert, pour son titre (règles du froid, 17/12/2026).
            fraicheur::tic_client(h, event.player);
        }
    }

    /// Un aliment congelé ne se mange pas (règles du froid, 17/12/2026) : la bouchée ne commence
    /// pas, des deux côtés, et le serveur dit pourquoi.
    fn living_entity_use_item_start(&self, host: HostSide, event: &mut mod_api::LivingEntityUseItemStartEvent<'_>) -> Flow {
        if fraicheur::refuse_de_manger(host, event.entity, event.stack) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        // Une gorgée de gourde : la gourde reste en main, une gorgée de moins, des deux côtés.
        // En créatif, rien ne s'use : la gourde reste telle quelle (revue de la passe 5).
        if event.entity.is_none() {
            let (creatif, reste) = match &host {
                HostSide::Server(h) => (
                    h.players().acting_player().and_then(|j| j.is_creative(*h)).unwrap_or(false),
                    gourde::apres_gorgee(*h, event.stack),
                ),
                HostSide::Client(h) => (
                    h.local_player().and_then(|j| j.is_creative(*h)).unwrap_or(false),
                    gourde::apres_gorgee(*h, event.stack),
                ),
            };
            if let Some(r) = reste {
                *event.result = Some(if creatif { event.stack.clone() } else { r });
            }
        }
        if let HostSide::Server(h) = host {
            serveur::objet_consomme(h, event.entity, event.stack);
        }
    }

    /// Le joueur s'en va mais est encore là (inventaire intact, sauvegardé ensuite) : les aliments
    /// tenus vieillissent jusqu'au départ (P5-E-M1). `player_logged_out` vient trop tard : le joueur
    /// n'est déjà plus dans la liste.
    fn player_leaving(&self, host: &mut dyn ServerHost, event: &mut PlayerLeavingEvent<'_>) {
        fraicheur::deconnexion(host, event.player);
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        serveur::depart(event.player);
        etat::oublier(event.player);
        fraicheur::oublier(event.player);
        jeu::thermique::oublier(event.player);
        eau::oublier(event.player);
        gourde::oublier(event.player);
        contenu::oublier(event.player);
        air::oublier(event.player);
        sol::oublier(event.player);
        jeu::vent::oublier(event.player);
        jeu::musique::oublier_serveur(event.player);
    }

    fn block_changed(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockChangedEvent) {
        let dimension = cultures::nom_dimension(event.dimension);
        // Une culture partie (eau, piston, villageois) : sa date « sans ciel » sera effacée (lot D).
        cultures::bloc_change(level, event.dimension, [event.pos.x, event.pos.y, event.pos.z], event.old, event.new);
        // Un feu allumé sous une eau, un chaudron rempli, une bouilloire posée (lot B).
        bouilloire::bloc_change(level, &dimension, [event.pos.x, event.pos.y, event.pos.z], event.new);
        // Tout bloc changé (piston, explosion, commande, eau) : la chaleur relit sa tranche au tick
        // suivant, au lieu d'attendre son tour de balayage (O1).
        if jeu::thermique::aucune_zone() {
            return;
        }
        // La neige et les feuilles mortes que le mod pose et retire laissent passer l'air : leur
        // tranche attend son tour (lot « sol »).
        if sol::change_sans_effet_thermique(level, event.old, event.new) {
            return;
        }
        jeu::thermique::bloc_change(Some(&dimension), [event.pos.x, event.pos.y, event.pos.z]);
    }

    fn block_form(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockFormEvent) -> Flow {
        // L'air du mod décide où la neige du jeu tombe et où son eau gèle (lot « sol », C1 et C13).
        if sol::forme_du_jeu_refusee(level, event.dimension, [event.pos.x, event.pos.y, event.pos.z], event.to) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn moisture_change(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::MoistureChangeEvent) -> Flow {
        // La terre paillée garde son humidité (lot D, revue F1).
        if cultures::garde_l_humidite(level, [event.pos.x, event.pos.y, event.pos.z], event.from, event.to) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn bonemeal(&self, host: HostSide, event: &mut mod_api::BonemealEvent<'_>) -> Flow {
        // La poudre d'os ne force pas une culture que le froid, la chaleur ou la cave arrêtent
        // (lot D, revue F2). Le serveur décide ; le client laisse faire.
        let HostSide::Server(h) = host else { return Flow::Continue };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if cultures::poudre_d_os(h, event.dimension, pos, event.state) == Some(false) {
            if let Some(j) = event.player.and_then(|p| h.player(p)) {
                eau::dire(h, j, "poudre_refusee", vec![]);
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }

    // Écouté en dernier : un mod qui protège une zone a pu refuser la casse avant que le mod ne
    // casse lui-même la glace (un refus saute cet écouteur).
    #[listener(priority = i32::MIN)]
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
        // La glace se récolte à la pioche : le mod casse le bloc lui-même, le jeu n'en fait rien.
        if glace::recolter(host, event.pos, event.state) {
            bloc_retire(host, event.pos);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_destroyed_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerDestroyedBlockEvent,
    ) {
        bloc_retire(host, [event.pos[0], event.pos[1], event.pos[2]]);
        // Une litière cassée ne repousse pas avant l'automne suivant (lot « sol », C9).
        let nom = jeu::lecture::info(host, event.state).nom;
        let joueur = host.players().acting_player();
        sol::bloc_casse(host, joueur, event.pos, &nom);
        jeu::musique::sur_bloc_casse(joueur, event.pos, &nom);
    }

    // Écouté en dernier : un mod qui protège un coffre a pu refuser l'ouverture avant ; le titre ne
    // garde alors pas la température d'un menu qui ne s'ouvre pas (revue du froid, 17/12/2026).
    #[listener(priority = i32::MIN)]
    fn container_opened(&self, host: &mut dyn ServerHost, event: &mut mod_api::ContainerOpenedEvent<'_>) -> Flow {
        let Some(joueur) = host.player(event.player) else { return Flow::Continue };
        // Le titre d'un conteneur dit sa température ; un menu sans bloc efface celle d'avant.
        fraicheur::montrer_temperature(host, joueur, event.pos);
        // Les vivres d'un coffre vieillissent du temps passé dedans, avant d'être vus (lot E).
        if let Some(pos) = event.pos {
            fraicheur::conteneur(host, joueur, pos);
        }
        Flow::Continue
    }

    // Écouté en dernier : un mod qui protège une zone a pu refuser le clic avant (revue S4 du lot D).
    #[listener(priority = i32::MIN)]
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent) -> Flow {
        // Un seau vide sur un chaudron de lave : refusé par le serveur (§8.5, lave).
        // Porte, trappe ou bloc posé contre celui-ci : la chaleur relit ces blocs sans attendre son tour.
        // Une bouteille d'eau sur un feu de camp : le jeu la pose sur le feu, qui la fait bouillir
        // (recettes du mod). L'eau de mer est refusée et le clic s'arrête là ; sans cela le joueur
        // boirait aussitôt sa bouteille.
        let c = event.click;
        let bout = match host {
            HostSide::Server(h) => {
                let joueur = h.player(c.player);
                if let Some(j) = joueur
                    && lave::chaudron_refuse(h, j, c.pos, c.stack)
                {
                    *event.cancellation_result = mod_api::InteractionResult::Fail;
                    return Flow::Cancel;
                }
                let dimension = joueur.and_then(|j| j.dimension(h)).map(|d| d.to_string());
                jeu::thermique::bloc_change(dimension.as_deref(), c.pos);
                // La bouilloire et le chaudron (lot B) : le mod verse, puise, note l'eau. Seulement
                // là où le joueur peut construire et se servir de son objet (revue S4 du lot D).
                joueur.filter(|j| peut_construire(h, *j, c.pos, c.hit.face, c.stack)).is_some_and(|joueur| {
                    let pris = eau::clic_bloc(h, joueur, c.pos, c.stack)
                        || bouilloire::clic(h, joueur, c.hand, c.pos, c.stack)
                        || foyer::clic(h, joueur, c.hand, c.pos, c.stack)
                        || air::clic_pompe(h, joueur, c.hand, c.pos, c.stack, etat::game_time())
                        || cultures::clic(h, joueur, c.hand, c.pos, c.hit.face, c.stack)
                        || reserves::clic(h, joueur, c.hand, c.pos, c.stack);
                    if pris {
                        return true;
                    }
                    if sol::houe_sur_litiere(h, joueur, c.hand, c.pos, c.stack) {
                        jeu::musique::marquer_jardinage(joueur.uuid(), c.pos);
                        return true;
                    }
                    jeu::musique::sur_clic_jardinage(h, joueur, c.pos, c.stack);
                    false
                })
            }
            // Côté client, le même droit de construire que le serveur : sans lui, le clic suit son cours
            // et le serveur refuse (revue S4 et S10 du lot D).
            HostSide::Client(h) => h.local_player().filter(|j| j.may_build(h).unwrap_or(false)).is_some_and(|joueur| {
                joueur.level(h).is_some_and(|level| {
                    matches!(eau::sur_le_feu(h, level, c.pos, c.stack), eau::Feu::Refus(_))
                        || bouilloire::clic_client(h, joueur, level, c.hand, c.pos, c.stack)
                        || foyer::clic_client_des_mains(h, joueur, level, c.hand, c.pos, c.stack)
                        || air::clic_pompe_client(h, level, c.pos, c.stack)
                        || cultures::clic_client(h, level, c.pos, c.hit.face, c.stack)
                        || reserves::clic_client(h, level, c.hand, c.pos, c.stack)
                })
            }),
        };
        if bout {
            *event.cancellation_result = mod_api::InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn cauldron_level_changed(
        &self,
        _level: &dyn mod_api::LevelHost,
        event: &mut mod_api::CauldronLevelChangedEvent<'_>,
    ) -> Flow {
        // La pluie remplit un chaudron : une eau pure, qui croupira (lot B, cahier §9.3).
        let dimension = cultures::nom_dimension(event.dimension);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        bouilloire::niveau_change(&dimension, pos, event.from_level, event.to_level, event.reason);
        Flow::Continue
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppingEvent) {
        // L'horloge repart à la vitesse du jeu avant la sauvegarde de fin (lot « jour »).
        jeu::jour::arret(host);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppedEvent) {
        // Un monde se ferme : en solo, le suivant s'ouvre dans le même processus (G-F3).
        etat::oublier_le_monde();
        serveur::oublier_le_monde();
        cultures::oublier_le_monde();
        glace::oublier_le_monde();
        sol::oublier_le_monde();
        jeu::jour::oublier_le_monde();
        mer::oublier_le_monde();
        eau::oublier_le_monde();
        bouilloire::oublier_le_monde();
        gourde::oublier_le_monde();
        contenu::oublier_le_monde();
        jeu::thermique::oublier_le_monde();
        foyer::oublier_le_monde();
        air::oublier_le_monde();
        reserves::oublier_le_monde();
        fraicheur::oublier_le_monde();
        jeu::vent::oublier_le_monde();
        jeu::musique::oublier_le_monde();
    }

    fn client_disconnecting(
        &self,
        host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientDisconnectingEvent,
    ) {
        etat::oublier_la_vue_client();
        client::oublier_les_couleurs();
        hud::oublier();
        jeu::ciel::quitter_le_monde();
        jeu::vent::oublier_client();
        fraicheur::oublier_client();
        jeu::musique::oublier_client(host);
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut mod_api::LootDropsEvent<'_>) {
        // Graines de lin : seulement l'herbe des plaines (le filtre de biome des tables est ignoré).
        contenu::filtrer_chute(host, event.context, event.drops);
    }

    fn loot_table_load(&self, _context: &dyn DataLoadContext, event: &mut mod_api::LootTableLoadEvent<'_>) {
        // Fourrure des animaux, graines de lin dans l'herbe des plaines (lot A1).
        // Un pool n'est ajouté que si ses objets sont au registre (revue S1 du lot D).
        let objets = _context.registry("minecraft:item");
        let existe = |n: &str| objets.as_ref().is_none_or(|o| o.iter().any(|i| i == n));
        contenu::completer_butin(event.id, event.table, &existe);
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        // Faire bouillir l'eau sur un feu de camp, comme on y cuit un aliment.
        event.files.extend(eau::recettes_du_feu());
    }

    fn recipe_property_sets(
        &self,
        _context: &dyn DataLoadContext,
        event: &mut RecipePropertySetsEvent<'_>,
    ) {
        // Le feu de camp accepte les bouteilles et les gourdes d'eau (ses recettes disent lesquelles).
        let mut au_feu = vec!["minecraft:potion".to_string()];
        au_feu.extend(gourde::SUR_LE_FEU.iter().map(|s| s.to_string()));
        event.additions.push(RecipePropertyAddition::new("minecraft:campfire_input", au_feu));
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        if let HostSide::Server(h) = host
            && let Some(joueur) = h.player(event.click.player)
        {
            // La serviette sèche ; tout autre objet passe à l'eau (bouteille vide tendue vers l'eau).
            if !contenu::clic_objet(h, joueur, event.click.hand, event.click.stack, etat::game_time())
                && !air::clic_objet(h, joueur, event.click.hand, event.click.stack, etat::game_time())
            {
                eau::clic_objet(h, joueur, event.click.stack, etat::game_time());
            }
        }
        Flow::Continue
    }

    fn fill_bucket(&self, host: &mut dyn ServerHost, event: &mut FillBucketEvent<'_>) -> Flow {
        // La lave ne se transporte pas (§8.5).
        if lave::seau_refuse(host, event.stack, event.pos) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn dispenser_acts(
        &self,
        host: &mut dyn ServerHost,
        event: &mut DispenserActsEvent<'_>,
    ) -> Option<mod_api::Dispensed> {
        lave::distributeur(host, event.dimension, event.pos, event.facing, event.stack)
    }

    fn sleep_finished_time(&self, host: &mut dyn ServerHost, event: &mut mod_api::SleepFinishedTimeEvent<'_>) -> Flow {
        // La nuit saute vraiment : les pièces et les foyers la passent (lot C, revue S4), comptée
        // en temps réel (lot « jour ») sur le saut que `time_skip` entend, réglages des mods compris.
        if !event.cancelled {
            serveur::nuit_annoncee(host, event.dimension, event.current);
        }
        Flow::Continue
    }

    fn time_skip(&self, host: &mut dyn ServerHost, event: &mut mod_api::TimeSkipEvent<'_>) -> Flow {
        if !event.cancelled {
            serveur::temps_saute(host, event.dimension, event.from, event.to, event.cause);
        }
        Flow::Continue
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::BuildCreativeModeTabContentsEvent<'_>,
    ) {
        // Les objets du mod dans les onglets du jeu, lus dans la déclaration des objets.
        contenu::remplir_onglet(host, event.tab, event.items);
    }

    fn player_deep_sleep(&self, host: &mut dyn ServerHost, event: &mut PlayerDeepSleepEvent<'_>) {
        serveur::nuit_au_lit(host, event.player);
    }

    fn living_heal(&self, context: &dyn LoopContext, event: &mut LivingHealEvent) -> Flow {
        // Soif ou maladie : la régénération naturelle s'arrête (§9.1 et §9.4). Côté serveur
        // seulement : les numéros d'entité du client ne sont pas ceux de la table (G-C4).
        if context.side() == mod_api::LoopSide::Server
            && serveur::soin_refuse(event.entity, event.amount)
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_clone(&self, host: &mut dyn ServerHost, event: &mut PlayerCloneEvent<'_>) {
        serveur::reapparition(host, event.player, event.was_death);
        fraicheur::oublier(event.player);
        air::oublier(event.player);
        // Le vent repart tout de suite pour le joueur réapparu (revue F6 de la troisième passe).
        jeu::vent::oublier(event.player);
        jeu::musique::oublier_serveur(event.player);
    }

    fn living_damage_post(&self, _level: &mut dyn LevelRandomHost, event: &mut mod_api::LivingDamagePostEvent<'_>) {
        jeu::musique::sur_degats(event.entity, event.source);
    }

    #[listener(priority = i32::MIN)]
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut mod_api::AttackEntityEvent<'_>) -> Flow {
        jeu::musique::sur_attaque(host, event.entity, event.kind);
        Flow::Continue
    }

    #[listener(priority = i32::MIN)]
    fn living_change_target(&self, host: &dyn mod_api::Host, event: &mut mod_api::LivingChangeTargetEvent<'_>) -> Flow {
        jeu::musique::sur_cible_monstre(host, event.mob, *event.new_target);
        Flow::Continue
    }

    /// Sans ce oui, le jeu ne dit le tic d'aucune bête : `entity_tick_post` n'était jamais appelé
    /// (essai du lot E, 15/12/2026) et le stress des bêtes ne tournait pas.
    fn entity_tick_listened(&self, _host: &mut dyn ServerHost, event: &mut EntityTickListenedEvent) {
        if etat::reglages().modules.elevage {
            event.listened = true;
        }
    }

    fn entity_tick_post(&self, host: &mut dyn ServerHost, event: &mut EntityTickPostEvent<'_>) {
        serveur::tick_bete(host, event.dimension, event.entity, event.kind);
    }

    fn baby_entity_spawn(
        &self,
        host: &mut dyn ServerHost,
        event: &mut BabyEntitySpawnEvent<'_>,
    ) -> Flow {
        if serveur::naissance_permise(host, event.parent, event.kind, event.player) {
            // Les parents d'un petit sont des bêtes d'élevage (lot E, A1).
            serveur::parents_d_elevage(host, event.parent, event.partner);
            Flow::Continue
        } else {
            Flow::Cancel
        }
    }

    /// Accroupi main vide : l'état d'une bête ; l'hiver, sa nourriture tendue la nourrit (lot E, E1
    /// et A1). Le serveur seul décide.
    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<mod_api::InteractionResult> {
        let HostSide::Server(h) = host else { return None };
        let joueur = h.players().acting_player()?;
        serveur::bete_cliquee(h, joueur, event.entity, event.kind, event.hand, event.stack)
            .then_some(mod_api::InteractionResult::Success)
    }

    /// Une bête de la table n'apparaît pas d'elle-même là où il fait trop froid ou trop chaud pour
    /// qu'elle survive (lot E, demande de Kolann du 15/12/2026). Seule l'apparition naturelle.
    fn mob_spawn_placement_check(&self, host: &dyn mod_api::Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
        if event.reason != SpawnReason::Natural || event.spawner.is_some() {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if serveur::apparition_refusee(host, event.level, event.dimension, event.kind, pos) {
            *event.result = SpawnCheck::Fail;
        } else if !event.default_result && sol::naissance_sur_la_neige(host, event.level, event.kind, pos) {
            // L'herbe sous la neige du mod reste une herbe pour les bêtes (lot « sol », F13).
            *event.result = SpawnCheck::Succeed;
        }
    }

    /// Une litière posée marque l'étable (lot E, A1 et A3) ; refusée par le quota de son chunk, la
    /// pose est annulée et le joueur le sait.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(placeur) = event.placer else { return Flow::Continue };
        let est_litiere = host.block_state_string(event.state).is_some_and(|t| t.split('[').next() == Some(reserves::LITIERE));
        if !est_litiere {
            return Flow::Continue;
        }
        let Some(level) = placeur.level(host) else { return Flow::Continue };
        match reserves::litiere_posee(level, pos) {
            Ok(()) => Flow::Continue,
            Err(cle) => {
                if let Some(j) = placeur.uuid(host).and_then(|u| host.player(u)) {
                    eau::dire(host, j, cle, vec![]);
                }
                Flow::Cancel
            }
        }
    }

    /// Un aliment ramassé sans marque de fraîcheur est marqué frais (lot E, F6).
    fn item_picked_up(&self, host: &mut dyn ServerHost, event: &mut ItemPickedUpEvent<'_>) {
        fraicheur::ramasse(host, event.item);
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        // Rien ne part au client pendant ses premières secondes (coupure « Backpressure »).
        serveur::arrivee(event.player);
        if let Some(j) = host.player(event.player) {
            // L'inventaire ne vieillit pas hors ligne (lot E, E16) ; la grâce de l'élevage se dit (A2).
            fraicheur::connexion(host, j);
            serveur::prevenir_de_la_grace(host, j);
        }
    }

    fn player_container_close(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerCloseEvent<'_>) {
        // Les vivres laissés dans un coffre notent la température du lieu à la fermeture (lot E, E16).
        if let Some(pos) = event.pos
            && let Some(j) = host.player(event.player)
        {
            fraicheur::conteneur_ferme(host, j, pos);
        }
    }

    fn crop_grow_pre(&self, level: &mut dyn LevelRandomHost, event: &mut CropGrowPreEvent<'_>) {
        let dimension = cultures::nom_dimension(event.dimension);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let avis = cultures::pousse(level, &dimension, pos, event.state, etat::game_time());
        if avis != TriState::Default {
            *event.result = avis;
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        commandes::enregistrer(event.commands);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        commandes::executer(host, event.source, event.command)
    }

    // ------------------------------------------------------------ client

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        ecran_titre::tick(host);
        client::tick(host);
        jeu::ciel::tick(host);
        jeu::musique::tick_client(host);
    }

    fn screen_opening(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::ScreenOpeningEvent<'_>,
    ) -> Option<mod_api::ScreenOpening> {
        jeu::musique::sur_ecran_ouvert(event.new.id);
        None
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut mod_api::ScreenClosingEvent<'_>) {
        jeu::musique::sur_ecran_ferme(event.screen.id);
    }

    fn register_gui_layers(
        &self,
        _context: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        client::enregistrer_hud(event.layers);
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        client::dessiner_hud(host, event.layer, event.draw);
    }

    // ------------------------------------------------------------ carnet de survie (inventaire)

    fn screen_room(&self, _host: &dyn ClientHost, event: &mut mod_api::ScreenRoomEvent<'_>) {
        hud::carnet::place(event.screen, &mut event.right);
    }

    fn screen_render_background(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenRenderBackgroundEvent<'_>,
    ) {
        hud::carnet::fond(host, event.draw, event.screen);
    }

    fn screen_render_foreground(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenRenderForegroundEvent<'_>,
    ) {
        hud::carnet::premier_plan(host, event.draw, event.screen);
        fraicheur::titre_du_conteneur(host, event.draw, event.screen);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        hud::carnet::fin_d_image(event.screen);
        ecran_titre::dessiner(host, event.draw, event.screen);
    }

    // ------------------------------------------------------------ écran titre

    fn screen_render_pre(&self, _host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPreEvent<'_>) -> Flow {
        if ecran_titre::avant(event.screen) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_key_pressed_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if ecran_titre::touche(event.screen, event.key) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn music(&self, host: &dyn ClientHost, event: &mut mod_api::MusicEvent<'_>) {
        ecran_titre::musique(event.music);
        jeu::musique::sur_musique_jeu(host, event.music, &mut event.volume);
    }

    /// Le résolveur du bouleau : sa teinte selon le biome de chaque feuille (revue F3).
    fn register_color_resolvers(&self, _context: &RegistrationContext, event: &mut mod_api::RegisterColorResolversEvent<'_>) {
        client::RESOLVEUR_BOULEAU.get_or_init(|| event.resolvers.register(std::sync::Arc::new(client::BouleauDuBiome)));
    }

    /// Le bouleau roussit et brunit avec les feuillus (décision de Kolann du 16/12/2026) : le jeu lui
    /// donne une couleur fixe, que le mod remplace par la teinte du jour et du biome. Limite (revue
    /// S3) : un autre mod qui teinte aussi le bouleau est remplacé par le dernier enregistré.
    fn register_block_tint_sources(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterBlockTintSourcesEvent<'_>,
    ) {
        if !prendre_le_bouleau() {
            return;
        }
        event.sources.register(
            vec![mod_api::TintLayer::Source(std::sync::Arc::new(client::TeinteBouleau))],
            vec!["minecraft:birch_leaves".into()],
        );
    }

    fn register_texture_atlases(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterTextureAtlasesEvent<'_>,
    ) {
        ecran_titre::declarer_atlas(event.atlases);
    }

    fn texture_atlas_stitched(&self, host: &mut dyn ClientHost, event: &mut mod_api::TextureAtlasStitchedEvent) {
        if event.atlas == mod_api::TextureAtlas::Gui {
            ecran_titre::atlas_assemble(host);
        }
    }

    fn recipe_book_render(&self, _host: &dyn ClientHost, _event: &mut mod_api::RecipeBookRenderEvent<'_>) {
        hud::carnet::livre_dessine();
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if ecran_titre::clic(event.screen, event.button) || hud::carnet::presse(event.screen, event.button) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_button_released_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if hud::carnet::relache(event.button) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_render_inventory_mob_effects(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::ScreenRenderInventoryMobEffectsEvent<'_>,
    ) -> Flow {
        if hud::carnet::effets(
            event.screen,
            event.available_space,
            &mut event.compact,
            &mut event.horizontal_offset,
        ) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_exclusion_areas(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::ScreenExclusionAreasEvent<'_>,
    ) {
        hud::carnet::exclusions(event.screen, event.areas);
    }

    /// Lot A2 : une cisaille cassée en décousant se fait entendre.
    fn item_crafted(&self, host: &mut dyn ServerHost, event: &mut mod_api::ItemCraftedEvent<'_>) {
        jeu::vetements::apres_la_prise(host, event.player, event.recipe, event.inputs);
    }

    /// Lot A2 : à l'enclume, deux pièces pareilles gardent la plus riche des deux coutures.
    fn anvil_update(&self, _host: HostSide, event: &mut mod_api::AnvilUpdateEvent<'_>) -> Flow {
        jeu::vetements::enclume(event.update);
        Flow::Continue
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        let id = event.stack.item().id(host);
        hud::carnet::infobulle(&etat::reglages(), &etat::vue_client(), &id, event.lines);
        let ligne = contenu::infobulle_traduite(&id)
            .map(|cle| mod_api::Text::translate(format!("infobulle.realistic_survival.{cle}"), vec![]));
        hud::carnet::infobulle_objet(ligne, event.lines);
        // Les seuils de la culture qu'une graine sème, celles du jeu comprises (lot D, revue E6).
        if etat::reglages().modules.cultures {
            hud::carnet::infobulle_objet(cultures::seuils_de_la_graine(&id), event.lines);
        }
        // Froid, chaleur et pluie d'une pièce portée, ce qui y est cousu, et les valeurs d'une
        // doublure ou de l'enduit (lot A2) ; le nom d'une pièce cousue dit ses couches.
        for ligne in jeu::vetements::infobulle(host, event.stack).into_iter().rev() {
            hud::carnet::infobulle_objet(Some(ligne), event.lines);
        }
        jeu::vetements::nom_cousu(host, event.stack, event.lines);
        // Les jours de fraîcheur d'un aliment (lot E).
        hud::carnet::infobulle_objet(fraicheur::infobulle(host, event.stack), event.lines);
        // « Congelé » au-dessus, une fois les deux lignes posées (règles du froid, 17/12/2026).
        hud::carnet::infobulle_objet(fraicheur::infobulle_congele(host, event.stack), event.lines);
    }

    fn sky_environment(&self, host: &dyn ClientHost, event: &mut SkyEnvironmentEvent) {
        // La pluie des tropiques suit l'horloge (averse de 18 h, mousson) ; la neige du mod (C1).
        let _ = host;
        client::pluie(event.day_time, &mut event.rain, &mut event.thunder);
        // Le soleil, la lune et les étoiles du mod se voilent sous la même pluie (lot « jour »).
        jeu::ciel::retenir_pluie(event.rain);
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut mod_api::RenderLevelStageEvent<'_>) {
        // Soleil, lune et étoiles à leur hauteur de la saison (lot « jour »).
        jeu::ciel::dessiner(host, event.stage, event.view, event.draw);
    }

    fn add_pack_finders(&self, _host: HostSide, event: &mut mod_api::AddPackFindersEvent<'_>) {
        // Jour des saisons : le pack « astres », visible et actif par défaut, qui rend transparents
        // le soleil et la lune du jeu (le mod les dessine à leur hauteur de la saison, `jeu::ciel`).
        // Le joueur peut le placer sous un pack à lui ; coupé (`astres_du_mod = "non"`, ou jour des
        // saisons coupé au lancement), il n'est pas déclaré (D6 de la revue).
        if event.packs.pack_type() != mod_api::PackType::ClientResources || !jeu::ciel::pack_a_declarer() {
            return;
        }
        let Ok(lieu) = mod_api::Identifier::parse(&format!(
            "{MOD_ID}:assets/{MOD_ID}/resourcepacks/astres"
        )) else {
            return;
        };
        let mut pack = mod_api::PackRegistration::new(
            lieu,
            mod_api::PackType::ClientResources,
            mod_api::Text::translate(format!("pack.{MOD_ID}.astres"), vec![]),
        );
        pack.always_active = true;
        pack.hidden = false;
        pack.position = mod_api::PackPosition::Top;
        if let Err(e) = event.packs.add_pack_finders(pack) {
            serveur::journal(&format!("pack des astres refusé : {e}"));
        }
    }

    fn render_stars(&self, event: &mut mod_api::RenderStarsEvent) -> Flow {
        // Les étoiles du jeu tournent autour d'un axe est-ouest : le mod dessine les siennes, aussi
        // vives au moins que celles du jeu (E10).
        if jeu::ciel::etoiles_du_jeu(event.brightness) { Flow::Cancel } else { Flow::Continue }
    }

    fn compute_fog_color(&self, host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>) {
        jeu::ciel::retenir_brouillard(event.fog_type);
        client::brouillard(host, event.fog_type, event.rgb);
    }

    fn render_fog(&self, host: &dyn ClientHost, event: &mut mod_api::RenderFogEvent<'_>) {
        client::brume(host, event.fog_type, event.fog);
    }

    fn biome_colors(&self, _host: &dyn ClientHost, event: &mut BiomeColorsEvent<'_>) {
        client::couleurs_biome(event.biome, event.colors);
    }

    fn shader_params(&self, host: &dyn ClientHost, event: &mut ShaderParamsEvent<'_>) {
        client::shaders(host, event.params);
    }

    fn music_layers(&self, host: &dyn ClientHost, event: &mut MusicLayersEvent<'_>) {
        client::musique(host, event.layers);
    }
}

/// Un joueur a retiré le bloc en `pos` : ce que les cultures et la glace en savaient s'oublie, la
/// zone thermique le relira, et le joueur a miné.
fn bloc_retire(host: &mut dyn ServerHost, pos: [i32; 3]) {
    cultures::oublier(host, pos);
    glace::oublier(host, pos);
    let joueur = host.players().acting_player();
    let dimension = joueur.and_then(|j| j.dimension(host)).map(|d| d.to_string());
    jeu::thermique::bloc_change(dimension.as_deref(), pos);
    if let Some(joueur) = joueur {
        serveur::a_mine(joueur.uuid());
        if let Some(level) = joueur.level(host) {
            reserves::retire(host, level, pos);
        }
    }
}

/// Le joueur peut-il construire en `pos` et s'y servir de ce qu'il tient ? Un mod de protection ou
/// le mode aventure le refusent. Un joueur dont le jeu ne dit pas s'il peut construire (périmé,
/// autre niveau) est refusé : dans le doute, le mod n'écrit pas (revue de la passe 5).
fn peut_construire(
    host: &dyn mod_api::Host,
    joueur: mod_api::PlayerRef,
    pos: [i32; 3],
    face: [i32; 3],
    stack: Option<&mod_api::ItemStack>,
) -> bool {
    if !joueur.may_build(host).unwrap_or(false) {
        return false;
    }
    let face = match face {
        [0, -1, 0] => mod_api::BlockFace::Down,
        [0, 1, 0] => mod_api::BlockFace::Up,
        [0, 0, -1] => mod_api::BlockFace::North,
        [0, 0, 1] => mod_api::BlockFace::South,
        [-1, 0, 0] => mod_api::BlockFace::West,
        _ => mod_api::BlockFace::East,
    };
    // `may_use_item_at` ne répond que côté serveur (None sur le client), et toujours oui à qui peut
    // construire : seul son refus explicite compte, pour que client et serveur décident pareil
    // (`gourde::vise_le_chaudron`).
    stack.is_none_or(|s| joueur.may_use_item_at(host, pos, face, s).unwrap_or(true))
}
