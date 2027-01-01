//! La musique de combat, côté client : une boucle tant que la barre du boss
//! est à l'écran, arrêtée 5 s après sa disparition.
//!
//! `music_layers` (à chaque tick client) regarde les barres et demande la
//! boucle au moteur, qui la fait entrer et sortir en fondu ; `music` coupe la
//! musique du jeu pendant ce temps. Si un pack retire le fichier .ogg, rien ne
//! change : ni boucle, ni coupure.
use mod_api::{ClientHost, Identifier, MusicLayer, PackType, Text, text::TextContent};
use std::sync::Mutex;

/// Le fondu de sortie du moteur : 0,025 par tick depuis le volume 1.
const FONDU: u32 = 40;
/// Les ticks où la boucle est encore demandée après la dernière barre vue :
/// avec le fondu, le silence tombe 5 s après sa disparition.
const MAINTIEN: u32 = 100 - FONDU;
/// L'événement de `sounds.json`, qui porte le volume, et son fichier.
const SON: &str = "pere_fouettard:musique.noel";
const FICHIER: &str = "pere_fouettard:sounds/musique/noel.ogg";
/// La clé de traduction du nom de la barre.
const NOM: &str = "entity.pere_fouettard.pere_fouettard";

fn est_le_boss(nom: &Text) -> bool {
    matches!(&nom.content, TextContent::Translatable { key, .. } if key == NOM)
}

/// Le combat en cours, vu par ce client.
#[derive(Debug)]
struct Combat {
    en_cours: bool,
    /// Le fichier .ogg est là.
    presente: bool,
    /// Les ticks restants avant de ne plus demander la boucle.
    reste: u32,
}

impl Combat {
    const AUCUN: Self = Self {
        en_cours: false,
        presente: false,
        reste: 0,
    };

    /// La barre est visible. Faux si le combat commence : il faut alors
    /// chercher le fichier et appeler `commencer`.
    fn prolonger(&mut self) -> bool {
        if self.en_cours {
            self.reste = MAINTIEN;
        }
        self.en_cours
    }

    fn commencer(&mut self, presente: bool) {
        *self = Self {
            en_cours: true,
            presente,
            reste: MAINTIEN,
        };
    }

    fn active(&self) -> bool {
        self.en_cours && self.presente
    }

    /// Un tick client : vrai s'il faut demander la boucle maintenant.
    fn tick(&mut self) -> bool {
        if self.reste == 0 {
            *self = Self::AUCUN;
            return false;
        }
        self.reste -= 1;
        self.active()
    }
}

static COMBAT: Mutex<Combat> = Mutex::new(Combat::AUCUN);

/// Crochet `music` : vrai quand la musique du jeu doit se taire.
pub fn coupe_la_musique() -> bool {
    COMBAT.lock().is_ok_and(|c| c.active())
}

/// Crochet `music_layers`, une fois par tick client.
pub fn couches(host: &dyn ClientHost, layers: &mut Vec<MusicLayer>) {
    let visible = host
        .client_session()
        .client_boss_bars()
        .is_some_and(|barres| barres.iter().any(|b| est_le_boss(&b.name)));
    let Ok(mut combat) = COMBAT.lock() else {
        return;
    };
    // Une seule lecture du fichier par combat.
    if visible && !combat.prolonger() {
        combat.commencer(fichier_present(host));
    }
    if combat.tick() {
        layers.push(MusicLayer {
            sound: SON.to_owned(),
            volume: 1.0,
        });
    }
}

fn fichier_present(host: &dyn ClientHost) -> bool {
    Identifier::parse(FICHIER)
        .is_ok_and(|id| host.resource(PackType::ClientResources, &id).is_some())
}

/// Le joueur quitte le monde : plus de combat.
pub fn effacer() {
    if let Ok(mut combat) = COMBAT.lock() {
        *combat = Combat::AUCUN;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seule_la_barre_de_notre_boss_a_la_musique() {
        assert!(est_le_boss(&Text::translate(NOM, vec![])));
        assert!(est_le_boss(&Text::translate_with_fallback(
            NOM,
            "Whip Father",
            vec![]
        )));
        for autre in ["entity.minecraft.ender_dragon", "entity.minecraft.wither"] {
            assert!(!est_le_boss(&Text::translate(autre, vec![])));
        }
        assert!(!est_le_boss(&Text::literal(NOM)));
    }

    #[test]
    fn la_boucle_s_arrete_cinq_secondes_apres_la_barre() {
        let mut combat = Combat::AUCUN;
        assert!(!combat.prolonger());
        combat.commencer(true);
        for _ in 0..500 {
            assert!(combat.prolonger());
            assert!(combat.tick());
        }
        // La barre a disparu.
        let mut ticks = 1;
        while combat.tick() {
            ticks += 1;
        }
        assert_eq!(ticks + FONDU, 100);
        assert!(!combat.active());
    }

    #[test]
    fn sans_fichier_ogg_rien_ne_joue_et_rien_n_est_coupe() {
        let mut combat = Combat::AUCUN;
        combat.commencer(false);
        assert!(!combat.active());
        assert!(!combat.tick());
        // Le fichier n'est pas cherché à nouveau à chaque tick.
        assert!(combat.prolonger());
    }

    #[test]
    fn la_piste_est_declaree_dans_sounds_json() {
        let racine = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/pere_fouettard/");
        let json = std::fs::read_to_string(format!("{racine}sounds.json")).expect("sounds.json");
        let evenement = SON.trim_start_matches("pere_fouettard:");
        assert!(json.contains(&format!("\"{evenement}\"")));
        let fichier = FICHIER.trim_start_matches("pere_fouettard:");
        let nom = fichier
            .trim_start_matches("sounds/")
            .trim_end_matches(".ogg");
        assert!(json.contains(&format!("\"pere_fouettard:{nom}\"")));
        assert!(std::path::Path::new(&format!("{racine}{fichier}")).exists());
    }
}
