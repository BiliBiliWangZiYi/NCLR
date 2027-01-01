//! La cheminée et le poêle (lot C, 15/12/2026 ; cahier §8.2) : on les charge de bois ou de
//! charbon au clic droit, ils brûlent une charge après l'autre et s'éteignent vides.
//!
//! Leur état est celui du bloc (`lit`, `charge`) : il survit à un redémarrage. Les secondes de la
//! charge en cours sont suivies par niveau et gardées dans une pièce jointe du niveau
//! (`etat::FOYERS`, revue F2 et S5) ; un chunk déchargé garde ses foyers en attente. Un foyer
//! allumé que le mod ne suit pas (fichier perdu) est retrouvé par la zone de chaleur d'un joueur
//! proche, que le module air soit allumé ou non ; s'il ne peut pas être suivi, il s'éteint.
//! Leur chaleur est celle de la simulation (`thermique::source_du_nom`), leur fumée celle de l'air.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use mod_api::{Hand, Holder, Host, ItemStack, LevelRef, LivingRef, PlayerRef, ServerHost, Text};

use crate::domaine::chauffage::{self, Combustible, Foyer, Suite, Vu};
use crate::jeu::bouilloire::{etat_texte, poser, proprietes};
use crate::jeu::eau::{dire, son};
use crate::jeu::etat::{FOYERS, FoyersSuivis, verrou};
use crate::jeu::serveur::{journal, journal_une_fois};

/// Les foyers suivis d'un niveau.
#[derive(Default)]
struct Niveau {
    /// Secondes déjà brûlées de la charge en cours, par position.
    foyers: HashMap<[i32; 3], u32>,
    /// La pièce jointe du niveau a été relue.
    charge: bool,
    /// La table a changé depuis la dernière écriture.
    change: bool,
    /// La table vient d'une version plus récente du mod : elle n'est jamais réécrite ; les foyers
    /// allumés brûlent quand même leur charge en mémoire (P5-C-M1).
    fige: bool,
}

static SUIVIS: LazyLock<Mutex<HashMap<LevelRef, Niveau>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn suivis() -> MutexGuard<'static, HashMap<LevelRef, Niveau>> {
    verrou(&SUIVIS)
}

/// Le foyer en `pos`, son état allumé et sa charge, si c'en est un.
pub fn foyer_a(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(Foyer, bool, u8)> {
    let texte = etat_texte(host, level, pos)?;
    let foyer = Foyer::de(texte.split('[').next()?)?;
    let p = proprietes(&texte);
    let (lit, charge) = chauffage::lire(p.get("lit").copied(), p.get("charge").copied());
    Some((foyer, lit, charge))
}

/// Écrit l'état du foyer ; allumé s'il lui reste une charge.
fn ecrire(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], foyer: Foyer, lit: bool, charge: u8) -> bool {
    let Some(texte) = etat_texte(host, level, pos) else { return false };
    let p = proprietes(&texte);
    // La direction (`facing`) et toute autre propriété du bloc sont gardées.
    let mut autres: Vec<String> = p
        .iter()
        .filter(|(k, _)| !matches!(**k, "lit" | "charge"))
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    autres.sort();
    autres.push(format!("lit={}", lit && charge > 0));
    autres.push(format!("charge={}", charge.min(chauffage::CHARGES_MAX)));
    poser(host, level, pos, &format!("{}[{}]", foyer.id(), autres.join(",")))
}

/// Suit un foyer allumé (ou le suit déjà). Faux si la table est pleine : le foyer ne doit pas
/// brûler, et le journal le dit une fois (revue S5).
fn suivre(level: LevelRef, pos: [i32; 3]) -> bool {
    let mut s = suivis();
    if s.get(&level).is_some_and(|n| n.foyers.contains_key(&pos)) {
        return true;
    }
    if !chauffage::peut_suivre(s.values().map(|n| n.foyers.len()).sum()) {
        drop(s);
        journal_une_fois(
            "foyers pleins",
            &format!("plus de {} cheminées et poêles allumés : les suivants ne s'allument pas", chauffage::MAX_FOYERS),
        );
        return false;
    }
    let n = s.entry(level).or_default();
    n.foyers.insert(pos, 0);
    n.change = true;
    true
}

/// L'objet tenu sert-il au foyer ? Combustible (accepté ou non), briquet, ou main nue pour le voir.
fn geste_retenu(host: &dyn Host, stack: Option<&ItemStack>) -> bool {
    match stack {
        None => true,
        Some(s) => {
            let id = s.item().id(host);
            chauffage::combustible(&id).is_some() || allume_feu(&id)
        }
    }
}

fn allume_feu(id: &str) -> bool {
    matches!(id, "minecraft:flint_and_steel" | "minecraft:fire_charge")
}

/// Côté client : le clic s'arrête-t-il sur ce foyer ? Le client ne pose pas la bûche tenue contre
/// lui. Il ne décide de rien d'autre : la charge se fait côté serveur.
pub fn clic_client(host: &dyn Host, level: LevelRef, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    foyer_a(host, level, pos).is_some() && geste_retenu(host, stack)
}

/// Côté client, comme `clic_client`, avec la main et le joueur : une main droite vide ne retient
/// le clic que si l'autre main est vide aussi, comme côté serveur (P5-C-m1). À brancher dans
/// `lib.rs` à la place de `clic_client`.
pub fn clic_client_des_mains(
    host: &dyn Host,
    player: PlayerRef,
    level: LevelRef,
    main: Hand,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    clic_client(host, level, pos, stack)
        && (stack.is_some() || crate::jeu::bouilloire::main_nue(host, player, main, None))
}

/// Clic droit sur un foyer, côté serveur. Vrai si le clic s'arrête là.
pub fn clic(host: &mut dyn ServerHost, player: PlayerRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    let Some(level) = player.level(host) else { return false };
    let Some((foyer, lit, charge)) = foyer_a(host, level, pos) else { return false };
    if !geste_retenu(host, stack) {
        return false;
    }
    // Un spectateur traverse les murs : il ne charge ni n'allume le foyer d'un autre (revue S9).
    if player.is_spectator(host).unwrap_or(false) {
        return true;
    }
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    let creatif = player.is_creative(host).unwrap_or(false);
    let vivant = LivingRef::new(player.entity());
    let Some(s) = stack else {
        // Main droite vide : le foyer se décrit, mais seulement si l'autre main est vide aussi ;
        // sinon le clic de la main gauche (bûche, briquet) garde son tour (P5-C-m1).
        if !crate::jeu::bouilloire::main_nue(host, player, main, None) {
            return false;
        }
        decrire(host, player, level, foyer, (lit, charge), &dimension, pos);
        return true;
    };
    let id = s.item().id(host);
    if allume_feu(&id) {
        if lit {
            decrire(host, player, level, foyer, (lit, charge), &dimension, pos);
        } else if charge == 0 {
            dire(host, player, "foyer_vide", vec![]);
        } else if !suivre(level, pos) {
            dire(host, player, "foyer_trop_nombreux", vec![]);
        } else if ecrire(host, level, pos, foyer, true, charge) {
            son(host, player, "minecraft:item.flintandsteel.use");
            if !creatif {
                if id == "minecraft:fire_charge" {
                    let _ = vivant.set_hand_item(host, main, s.clone().shrink(1));
                } else {
                    // Le briquet s'use d'un coup (`hurt_and_break` ne fait rien depuis ce hook,
                    // lot B) : la main est réécrite.
                    let _ = vivant.set_hand_item(host, main, crate::jeu::contenu::user_de(s.clone(), 1, USAGES_BRIQUET));
                }
            }
            decrire(host, player, level, foyer, (true, charge), &dimension, pos);
        }
        return true;
    }
    let apport = match chauffage::combustible(&id) {
        Some(Combustible::Charges(n)) => n,
        Some(Combustible::BoisDuNether) => {
            dire(host, player, "foyer_bois_du_nether", vec![]);
            return true;
        }
        Some(Combustible::TropPetit) => {
            dire(host, player, "foyer_trop_petit", vec![]);
            return true;
        }
        None => return false,
    };
    let Some(nouvelle) = chauffage::charger(charge, apport) else {
        let cle = if charge >= chauffage::CHARGES_MAX { "foyer_plein" } else { "foyer_pas_la_place" };
        dire(
            host,
            player,
            cle,
            vec![Text::literal(charge.to_string()), Text::literal(chauffage::CHARGES_MAX.to_string())],
        );
        return true;
    };
    if !suivre(level, pos) {
        dire(host, player, "foyer_trop_nombreux", vec![]);
        return true;
    }
    // Ajouter du combustible ranime le feu.
    if ecrire(host, level, pos, foyer, true, nouvelle) {
        if !creatif {
            let _ = vivant.set_hand_item(host, main, s.clone().shrink(1));
        }
        son(host, player, "minecraft:block.fire.ambient");
        decrire(host, player, level, foyer, (true, nouvelle), &dimension, pos);
    }
    true
}

/// Usages du briquet du jeu (`max_damage` du `flint_and_steel`).
const USAGES_BRIQUET: u32 = 64;

/// Ce que dit le foyer : allumé, pour combien de temps et quelle pièce il chauffe, ou éteint ; la
/// cheminée sans conduit le dit, puisqu'elle enfume la pièce (revue E11).
fn decrire(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    foyer: Foyer,
    (lit, charge): (bool, u8),
    dimension: &str,
    pos: [i32; 3],
) {
    if !lit {
        let cle = if charge > 0 { "foyer_eteint_charge" } else { "foyer_eteint" };
        dire(host, player, cle, vec![]);
        return;
    }
    let brule = suivis().get(&level).and_then(|n| n.foyers.get(&pos).copied()).unwrap_or(0);
    let minutes = Text::literal(chauffage::secondes_restantes(foyer, charge, brule).div_ceil(60).to_string());
    let sans_conduit = foyer == Foyer::Cheminee && crate::jeu::thermique::conduit(dimension, pos) == Some(false);
    if sans_conduit {
        dire(host, player, "foyer_allume_sans_conduit", vec![minutes]);
        return;
    }
    match crate::jeu::thermique::piece_chauffee(dimension, pos) {
        Some(Some(volume)) => dire(host, player, "foyer_allume", vec![minutes, Text::literal(volume.to_string())]),
        Some(None) => dire(host, player, "foyer_sans_piece", vec![minutes]),
        None => dire(host, player, "foyer_allume_seul", vec![minutes]),
    }
}

/// Relit, une fois, les foyers gardés dans la pièce jointe du niveau. Vrai quand c'est fait : une
/// lecture qui échoue n'est pas une table vide, elle est retentée à la seconde suivante et rien
/// n'est écrit d'ici là (P5-C-M1).
fn charger(host: &mut dyn ServerHost, ici: LevelRef) -> bool {
    if suivis().get(&ici).is_some_and(|n| n.charge) {
        return true;
    }
    let gardes = match FOYERS.get(host.attachments(), Holder::Level) {
        Ok(g) => g,
        Err(e) => {
            journal_une_fois("foyers illisibles", &format!("la pièce jointe des foyers ne se lit pas ({e:?}) : on réessaie"));
            return false;
        }
    };
    let mut s = suivis();
    let total: usize = s.values().map(|n| n.foyers.len()).sum();
    let n = s.entry(ici).or_default();
    n.charge = true;
    if gardes.inconnu.is_some() {
        n.fige = true;
        journal_une_fois("foyers récents", "foyers d'une version plus récente du mod : la table n'est pas réécrite");
        return true;
    }
    let mut place = chauffage::MAX_FOYERS.saturating_sub(total);
    for (pos, brule) in gardes.foyers {
        if place == 0 {
            break;
        }
        if let std::collections::hash_map::Entry::Vacant(v) = n.foyers.entry(pos) {
            v.insert(brule);
            place -= 1;
        }
    }
    true
}

/// Faut-il écrire la table des foyers à cette seconde ? Quand elle a changé ; toutes les 10 s
/// aussi, pour garder les secondes brûlées, s'il y a des foyers (une table vide inchangée n'est
/// pas réécrite, P5-C-M1).
fn a_ecrire(t: i64, change: bool, vide: bool) -> bool {
    change || (t % 200 == 0 && !vide)
}

/// Au tic du niveau `ici`, une fois par seconde : les foyers suivis brûlent leur charge ; toutes
/// les 10 s, la table est écrite dans la pièce jointe du niveau si elle a changé.
pub fn appliquer(host: &mut dyn ServerHost, ici: LevelRef) {
    let Some(t) = ici.game_time(host) else { return };
    if t % 20 != 0 {
        return;
    }
    // Table illisible : les foyers suivis en mémoire brûlent quand même leur charge (ils ne
    // chaufferaient pas sans fin), mais la table n'est pas réécrite (P5-C-M1 ; revue de la passe 5).
    let lue = charger(host, ici);
    let positions: Vec<([i32; 3], u32)> = match suivis().get(&ici) {
        Some(n) => n.foyers.iter().map(|(p, b)| (*p, *b)).collect(),
        None => return,
    };
    let mut suites = Vec::with_capacity(positions.len());
    for (pos, brule) in positions {
        let vu = if !ici.is_loaded(host, pos) {
            Vu::Decharge
        } else {
            match foyer_a(host, ici, pos) {
                Some((foyer, true, charge)) => Vu::Allume { foyer, charge },
                _ => Vu::Parti,
            }
        };
        let suite = chauffage::seconde_de_foyer(vu, brule, 1);
        match (suite, vu) {
            (Suite::Garder { charge: Some(c), .. }, Vu::Allume { foyer, .. }) => {
                ecrire(host, ici, pos, foyer, true, c);
            }
            (Suite::Oublier { eteindre: true }, Vu::Allume { foyer, .. }) => {
                ecrire(host, ici, pos, foyer, false, 0);
            }
            _ => {}
        }
        suites.push((pos, brule, suite));
    }
    let a_ecrire = {
        let mut s = suivis();
        let n = s.entry(ici).or_default();
        for (pos, avant, suite) in suites {
            // Un foyer rechargé pendant la seconde garde sa place.
            if n.foyers.get(&pos) != Some(&avant) {
                continue;
            }
            match suite {
                Suite::Garder { brule, .. } => {
                    n.foyers.insert(pos, brule);
                }
                Suite::Oublier { .. } => {
                    n.foyers.remove(&pos);
                    n.change = true;
                }
            }
        }
        if lue && !n.fige && a_ecrire(t, n.change, n.foyers.is_empty()) {
            n.change = false;
            let mut v: Vec<([i32; 3], u32)> = n.foyers.iter().map(|(p, b)| (*p, *b)).collect();
            v.sort();
            Some(FoyersSuivis { foyers: v, inconnu: None })
        } else {
            None
        }
    };
    if let Some(f) = a_ecrire {
        let _ = FOYERS.set(host.attachments(), Holder::Level, f);
    }
}

/// Toutes les 10 s pour chaque joueur : les foyers allumés que sa zone de chaleur voit sont suivis,
/// que le module air soit allumé ou non (revue F2). Un foyer allumé qu'on ne peut pas suivre
/// s'éteint : il ne brûlerait pas son bois.
pub fn retrouver(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(level) = player.level(host) else { return };
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    for pos in crate::jeu::thermique::foyers_allumes(player.uuid(), &dimension) {
        if suivre(level, pos) {
            continue;
        }
        if let Some((foyer, true, charge)) = foyer_a(host, level, pos)
            && ecrire(host, level, pos, foyer, false, charge)
        {
            journal(&format!("foyer éteint en {pos:?} : trop de foyers suivis"));
        }
    }
}

/// Les secondes de feu qui restent aux foyers suivis du niveau, pour la nuit de la pièce.
pub fn restes(host: &dyn Host, level: LevelRef) -> Vec<([i32; 3], f32)> {
    let positions: Vec<([i32; 3], u32)> =
        suivis().get(&level).map(|n| n.foyers.iter().map(|(p, b)| (*p, *b)).collect()).unwrap_or_default();
    positions
        .into_iter()
        .filter_map(|(pos, brule)| {
            let (foyer, lit, charge) = foyer_a(host, level, pos)?;
            lit.then(|| (pos, chauffage::secondes_restantes(foyer, charge, brule) as f32))
        })
        .collect()
}

/// La nuit a sauté de `secondes` : les foyers suivis du niveau brûlent leur bois pendant ce temps
/// (revue E13), et s'éteignent vides.
pub fn nuit(host: &mut dyn ServerHost, level: LevelRef, secondes: u32) {
    let positions: Vec<([i32; 3], u32)> =
        suivis().get(&level).map(|n| n.foyers.iter().map(|(p, b)| (*p, *b)).collect()).unwrap_or_default();
    let mut suites = Vec::new();
    for (pos, brule) in positions {
        let Some((foyer, true, charge)) = foyer_a(host, level, pos) else { continue };
        let suite = chauffage::seconde_de_foyer(Vu::Allume { foyer, charge }, brule, secondes);
        match suite {
            Suite::Garder { charge: Some(c), .. } => {
                ecrire(host, level, pos, foyer, true, c);
            }
            Suite::Oublier { .. } => {
                ecrire(host, level, pos, foyer, false, 0);
            }
            _ => {}
        }
        suites.push((pos, suite));
    }
    let mut s = suivis();
    let n = s.entry(level).or_default();
    n.change = true;
    for (pos, suite) in suites {
        match suite {
            Suite::Garder { brule, .. } => {
                n.foyers.insert(pos, brule);
            }
            Suite::Oublier { .. } => {
                n.foyers.remove(&pos);
            }
        }
    }
}

/// Le monde se ferme : les niveaux ne sont plus les mêmes.
pub fn oublier_le_monde() {
    suivis().clear();
}

/// La clé de l'infobulle des blocs de chauffage.
pub fn infobulle(id: &str) -> Option<&'static str> {
    Some(match Foyer::de(id)? {
        Foyer::Cheminee => "fireplace",
        Foyer::Poele => "stove",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_table_de_foyers_vide_et_inchangee_n_est_pas_reecrite() {
        // P5-C-M1 : toutes les 10 s, seulement s'il y a des foyers ; un changement s'écrit toujours.
        assert!(!a_ecrire(200, false, true));
        assert!(a_ecrire(200, false, false));
        assert!(!a_ecrire(220, false, false));
        assert!(a_ecrire(220, true, true), "le dernier foyer parti s'écrit");
    }
}
