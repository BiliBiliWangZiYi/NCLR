//! Vêtements (lot A2) : ce qui est cousu sur une pièce portée, gardé dans ses données
//! (`minecraft:custom_data`), le patron d'artisanat qui coud et découd à l'établi, la réparation
//! (grille et enclume), la ligne de `/survie` et l'infobulle.
//!
//! Les règles (valeurs, une couche de chaque, ce que chaque pièce accepte) sont dans
//! `domaine::vetements`. Le serveur lit la couture des pièces portées une fois par seconde
//! (`lecture::pieces_portees`) ; seules la sorte de la doublure et la présence de l'enduit sont
//! gardées sur l'objet, les valeurs viennent du domaine : un objet forgé par un client n'apporte
//! jamais plus qu'une doublure de fourrure et un enduit.

use std::sync::OnceLock;

use mod_api::{Compound, Host, ItemKey, ItemStack, Tag, Text};

use crate::domaine::vetements::{
    Ajout, Couture, Doublure, Equipement, PROTECTION_ENDUIT, VENTILATION_ENDUIT, VETEMENTS_DU_MOD, accepte, piece,
    piece_cousue,
};
use crate::jeu::eau::{composant, donnees_changees};
use crate::jeu::format;

/// Clé de la couture dans les données de l'objet.
pub const CLE_COUTURE: &str = "realistic_survival:couture";
/// Clé du compte des coupes d'une cisaille enchantée de Solidité, dans ses données.
const CLE_COUPES: &str = "realistic_survival:coupes";

pub const DOUBLURE_LAINE: &str = "realistic_survival:wool_lining";
pub const DOUBLURE_FOURRURE: &str = "realistic_survival:fur_lining";
pub const ENDUIT: &str = "realistic_survival:waterproof_coating";
pub const CISAILLE: &str = "minecraft:shears";
/// Identifiant de la recette qui découd (`data/realistic_survival/recipe/decoudre.json`).
pub const RECETTE_DECOUDRE: &str = "realistic_survival:decoudre";

/// Usure de la cisaille du jeu (`max_damage` de `minecraft:shears`), quand l'objet n'en dit pas
/// d'autre.
const USURE_CISAILLE: u32 = 238;
/// Usure la plus grande qu'on lit sur un objet : au-delà, la valeur est tenue pour fausse.
const USURE_MAX_LUE: u32 = 1 << 20;

/// Les matières des armures du jeu, et leurs quatre pièces : tout ce qui se double (§6.1, « sur
/// toute armure »).
const MATIERES: [&str; 7] = ["leather", "chainmail", "iron", "golden", "copper", "diamond", "netherite"];
const PIECES: [&str; 4] = ["helmet", "chestplate", "leggings", "boots"];

/// Tous les objets sur lesquels on coud : armures du jeu, carapace de tortue, vêtements du mod.
pub fn pieces_cousables() -> Vec<String> {
    let mut ids: Vec<String> = MATIERES
        .iter()
        .flat_map(|m| PIECES.iter().map(move |p| format!("minecraft:{m}_{p}")))
        .collect();
    ids.push("minecraft:turtle_helmet".into());
    ids.extend(VETEMENTS_DU_MOD.iter().map(|s| s.to_string()));
    ids
}

/// Ce que le patron d'artisanat reconnaît, sans hôte (il tourne aussi chez le client) : les clés des
/// objets retenues à l'enregistrement.
struct Cles {
    pieces: Vec<(ItemKey, String)>,
    laine: ItemKey,
    fourrure: ItemKey,
    enduit: ItemKey,
    cisaille: ItemKey,
}

static CLES: OnceLock<Cles> = OnceLock::new();

/// Retient les objets, enregistre le patron d'artisanat et refuse la réparation en grille d'une
/// pièce cousue (`register`).
pub fn retenir(registrar: &mut dyn mod_api::Registrar) {
    let pieces: Vec<(ItemKey, String)> = pieces_cousables()
        .into_iter()
        .map(|id| (registrar.item_key(&id), id))
        .collect();
    for (cle, _) in &pieces {
        registrar.item_part(*cle, PieceCousable);
    }
    let _ = CLES.set(Cles {
        pieces,
        laine: registrar.item_key(DOUBLURE_LAINE),
        fourrure: registrar.item_key(DOUBLURE_FOURRURE),
        enduit: registrar.item_key(ENDUIT),
        cisaille: registrar.item_key(CISAILLE),
    });
    registrar.register_crafting_recipe_serializer("couture", Patron);
}

fn module_actif() -> bool {
    crate::jeu::etat::reglages().modules.temperature
}

// ---------------------------------------------------------------- couture gardée sur l'objet

/// La couture lue dans des données d'objet. Une valeur inconnue ou mal formée ne compte pas.
pub fn couture_des_donnees(donnees: &Compound) -> Couture {
    let Some(Tag::Compound(c)) = donnees.get(&CLE_COUTURE.into()) else {
        return Couture::default();
    };
    let doublure = match c.get(&"doublure".into()) {
        Some(Tag::String(s)) => Doublure::depuis_nom(&s.to_string_lossy()),
        _ => None,
    };
    let enduit = matches!(c.get(&"enduit".into()), Some(Tag::Byte(1)) | Some(Tag::Int(1)));
    Couture { doublure, enduit }
}

/// Écrit la couture dans des données d'objet ; une couture vide retire la clé.
fn ecrire_couture(donnees: &mut Compound, couture: Couture) {
    donnees.remove(&CLE_COUTURE.into());
    if couture.est_vide() {
        return;
    }
    let mut c = Compound::new();
    if let Some(d) = couture.doublure {
        c.insert("doublure".into(), Tag::String(d.nom().into()));
    }
    if couture.enduit {
        c.insert("enduit".into(), Tag::Byte(1));
    }
    donnees.insert(CLE_COUTURE.into(), Tag::Compound(c));
}

/// La couture d'un objet.
pub fn couture(stack: &ItemStack) -> Couture {
    match composant(stack, "minecraft:custom_data") {
        Some(Tag::Compound(d)) => couture_des_donnees(d),
        _ => Couture::default(),
    }
}

/// L'objet avec ces données, ses autres composants gardés ; des données vidées s'effacent.
fn avec_donnees(stack: &ItemStack, f: impl FnOnce(&mut Compound)) -> Option<ItemStack> {
    let s = donnees_changees(stack, f)?;
    let vide = matches!(composant(&s, "minecraft:custom_data"), Some(Tag::Compound(d)) if d.is_empty());
    if !vide {
        return Some(s);
    }
    let mut patch: Compound = s.components().map(Compound::from).unwrap_or_default();
    patch.remove(&"minecraft:custom_data".into());
    let mut net = s.clone();
    net.set_components(patch).ok()?;
    Some(net)
}

/// L'objet avec cette couture, ses autres données gardées.
fn cousu(stack: &ItemStack, c: Couture) -> Option<ItemStack> {
    avec_donnees(stack, |d| ecrire_couture(d, c))
}

/// Valeurs d'une pièce portée, sa couture comprise (lecture du serveur).
pub fn piece_portee(id: &str, stack: &ItemStack) -> Option<crate::domaine::vetements::Piece> {
    piece_cousue(id, couture(stack))
}

// ---------------------------------------------------------------- patron d'artisanat

/// Ce que fait une recette `realistic_survival:couture` : coudre une couche, ou l'ôter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Geste {
    Coudre,
    Decoudre,
}

impl Geste {
    fn code(self) -> u32 {
        match self {
            Geste::Coudre => 0,
            Geste::Decoudre => 1,
        }
    }

    fn du_code(code: u32) -> Option<Geste> {
        match code {
            0 => Some(Geste::Coudre),
            1 => Some(Geste::Decoudre),
            _ => None,
        }
    }

    fn nom(self) -> &'static str {
        match self {
            Geste::Coudre => "coudre",
            Geste::Decoudre => "decoudre",
        }
    }

    /// Le geste d'une recette d'après son JSON (`{"geste": "coudre"}`, type retiré). Le mod n'a pas
    /// de lecteur JSON : on lit la seule valeur attendue, et tout autre texte est refusé.
    fn du_json(json: &str) -> Result<Geste, String> {
        let compact: String = json.chars().filter(|c| !c.is_whitespace()).collect();
        for g in [Geste::Coudre, Geste::Decoudre] {
            if compact == format!("{{\"geste\":\"{}\"}}", g.nom()) {
                return Ok(g);
            }
        }
        Err(format!("couture : geste inconnu dans {json}"))
    }
}

/// Ce qu'est un objet pour le patron, d'après sa seule sorte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sorte {
    /// Une pièce portée ; `doublable` : elle prend une doublure (pas le chapeau de paille ni le
    /// scaphandre).
    Piece { doublable: bool },
    Ajout(Ajout),
    Cisaille,
    Autre,
}

/// Une case de la grille, vue par le patron.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Piece { couture: Couture, doublable: bool },
    Ajout(Ajout),
    Cisaille,
    Autre,
}

/// La case d'un objet : une pièce ou une cisaille ne compte que seule dans sa case (revues F10 et
/// S1) ; une pile de doublures en donne une.
fn case_de(sorte: Sorte, nombre: u32, couture: Couture) -> Case {
    match sorte {
        Sorte::Piece { doublable } if nombre == 1 => Case::Piece { couture, doublable },
        Sorte::Cisaille if nombre == 1 => Case::Cisaille,
        Sorte::Ajout(a) if nombre >= 1 => Case::Ajout(a),
        _ => Case::Autre,
    }
}

/// Ce que donne une grille.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Issue {
    /// La pièce de la case `piece`, avec sa nouvelle couture.
    Cousue { piece: usize, couture: Couture },
    /// La pièce découdue ; la couche ôtée revient dans sa case, la cisaille dans la sienne.
    Decousue { piece: usize, cisaille: usize, couture: Couture, ote: Ajout },
}

/// La règle du patron : exactement une pièce et un ajout qu'elle accepte (coudre), ou une pièce et
/// une cisaille (découdre), rien d'autre dans la grille.
fn issue(geste: Geste, cases: &[Option<Case>]) -> Option<Issue> {
    let pleines: Vec<(usize, Case)> = cases.iter().enumerate().filter_map(|(i, c)| c.map(|c| (i, c))).collect();
    let [(i, a), (j, b)] = pleines.as_slice() else {
        return None;
    };
    let ((ip, couture, doublable), (iavec, avec)) = match (a, b) {
        (Case::Piece { couture, doublable }, autre) => ((*i, *couture, *doublable), (*j, *autre)),
        (autre, Case::Piece { couture, doublable }) => ((*j, *couture, *doublable), (*i, *autre)),
        _ => return None,
    };
    match (geste, avec) {
        (Geste::Coudre, Case::Ajout(Ajout::Doublure(_))) if !doublable => None,
        (Geste::Coudre, Case::Ajout(ajout)) => Some(Issue::Cousue { piece: ip, couture: couture.poser(ajout)? }),
        (Geste::Decoudre, Case::Cisaille) => {
            let (couture, ote) = couture.retirer()?;
            Some(Issue::Decousue { piece: ip, cisaille: iavec, couture, ote })
        }
        _ => None,
    }
}

fn sorte(cles: &Cles, k: ItemKey) -> Sorte {
    if k == cles.laine {
        Sorte::Ajout(Ajout::Doublure(Doublure::Laine))
    } else if k == cles.fourrure {
        Sorte::Ajout(Ajout::Doublure(Doublure::Fourrure))
    } else if k == cles.enduit {
        Sorte::Ajout(Ajout::Enduit)
    } else if k == cles.cisaille {
        Sorte::Cisaille
    } else if let Some((_, id)) = cles.pieces.iter().find(|(p, _)| *p == k) {
        Sorte::Piece { doublable: accepte(id, Ajout::Doublure(Doublure::Laine)) }
    } else {
        Sorte::Autre
    }
}

/// L'issue d'une grille ; rien quand le module de température est coupé (revue S5) : sans lui, les
/// couches ne comptent pas.
fn issue_de(geste: u32, cellules: &[Option<ItemStack>]) -> Option<Issue> {
    if !module_actif() {
        return None;
    }
    let cles = CLES.get()?;
    let cases: Vec<Option<Case>> = cellules
        .iter()
        .map(|c| c.as_ref().map(|s| case_de(sorte(cles, s.item()), s.count(), couture(s))))
        .collect();
    issue(Geste::du_code(geste)?, &cases)
}

/// L'objet rendu pour une couche ôtée.
fn objet_de(ajout: Ajout) -> Option<ItemStack> {
    let cles = CLES.get()?;
    Some(ItemStack::of(match ajout {
        Ajout::Doublure(Doublure::Laine) => cles.laine,
        Ajout::Doublure(Doublure::Fourrure) => cles.fourrure,
        Ajout::Enduit => cles.enduit,
    }))
}

// ---------------------------------------------------------------- usure de la cisaille

/// Ce que devient une cisaille après une coupe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coupe {
    /// Elle reste, avec cette usure et ce compte de coupes (Solidité).
    Reste { usure: u32, coupes: u32 },
    Cassee,
}

/// L'usure d'une coupe (revue F5) : `incassable` ne s'use pas ; Solidité de niveau `n` n'use
/// qu'une coupe sur `n + 1` (l'espérance du jeu, sans hasard, pour que le client et le serveur
/// voient la même cisaille) ; la cisaille casse quand l'usure atteint `max`. Tout est borné.
fn coupe(usure: u32, max: u32, incassable: bool, solidite: u32, coupes: u32) -> Coupe {
    let max = max.clamp(1, USURE_MAX_LUE);
    let usure = usure.min(max);
    if incassable {
        return Coupe::Reste { usure, coupes };
    }
    let periode = solidite.min(255) + 1;
    let coupes = (coupes % periode) + 1;
    if coupes < periode {
        return Coupe::Reste { usure, coupes };
    }
    let usure = usure + 1;
    if usure >= max { Coupe::Cassee } else { Coupe::Reste { usure, coupes: 0 } }
}

/// Un entier lu dans les composants, borné ; `None` sans valeur entière.
fn entier(tag: Option<&Tag>) -> Option<u32> {
    match tag? {
        Tag::Int(n) => Some((*n).max(0) as u32),
        Tag::Short(n) => Some((*n).max(0) as u32),
        Tag::Byte(n) => Some((*n).max(0) as u32),
        _ => None,
    }
}

/// Le niveau de Solidité d'un objet (`minecraft:enchantments`, sous sa forme courte ou dans
/// `levels`), borné à 255.
fn solidite(stack: &ItemStack) -> u32 {
    let Some(Tag::Compound(e)) = composant(stack, "minecraft:enchantments") else {
        return 0;
    };
    let niveaux = match e.get(&"levels".into()) {
        Some(Tag::Compound(l)) => l,
        _ => e,
    };
    entier(niveaux.get(&"minecraft:unbreaking".into())).unwrap_or(0).min(255)
}

/// Les coupes notées sur la cisaille (Solidité), bornées.
fn coupes_notees(cisaille: &ItemStack) -> u32 {
    match composant(cisaille, "minecraft:custom_data") {
        Some(Tag::Compound(d)) => entier(d.get(&CLE_COUPES.into())).unwrap_or(0).min(255),
        _ => 0,
    }
}

/// La coupe d'une cisaille d'après ce que porte l'objet.
fn coupe_de(cisaille: &ItemStack) -> Coupe {
    let max = entier(composant(cisaille, "minecraft:max_damage")).filter(|m| *m > 0).unwrap_or(USURE_CISAILLE);
    let incassable = composant(cisaille, "minecraft:unbreakable").is_some();
    coupe(cisaille.damage(), max, incassable, solidite(cisaille), coupes_notees(cisaille))
}

/// La cisaille rendue après une coupe : seule, usée ; `None` si elle a cassé. Le compte des coupes
/// n'est écrit que s'il a changé : une cisaille incassable n'en reçoit pas (A2-m2).
fn cisaille_apres(cisaille: &ItemStack) -> Option<ItemStack> {
    let Coupe::Reste { usure, coupes } = coupe_de(cisaille) else {
        return None;
    };
    let mut c = if solidite(cisaille) > 0 && coupes != coupes_notees(cisaille) {
        avec_donnees(cisaille, |d| {
            d.insert(CLE_COUPES.into(), Tag::Int(coupes as i32));
        })?
    } else {
        cisaille.clone()
    };
    c.set_damage(usure);
    c.set_count(1).ok()?;
    Some(c)
}

/// Le patron d'artisanat `realistic_survival:couture` : la pièce et une doublure ou un enduit pour
/// coudre, la pièce et une cisaille pour découdre. Il tourne des deux côtés sans hôte ; le serveur
/// refait la correspondance à la prise, sur sa propre grille.
struct Patron;

impl mod_api::CraftingRecipeKind for Patron {
    type Value = u32;

    fn codec(&self) -> Option<mod_api::CraftingRecipeCodec<u32>> {
        Some(mod_api::CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<u32, String> {
        Geste::du_json(json).map(Geste::code)
    }

    fn write(&self, value: &u32) -> Result<String, String> {
        let g = Geste::du_code(*value).ok_or("couture : geste inconnu")?;
        Ok(format!("{{\"geste\":\"{}\"}}", g.nom()))
    }

    fn matches(&self, value: &u32, grid: mod_api::CraftingGrid) -> bool {
        issue_de(*value, &grid.cells).is_some()
    }

    fn assemble(&self, value: &u32, grid: mod_api::CraftingGrid) -> Option<ItemStack> {
        let (piece, c) = match issue_de(*value, &grid.cells)? {
            Issue::Cousue { piece, couture } => (piece, couture),
            Issue::Decousue { piece, couture, .. } => (piece, couture),
        };
        cousu(grid.cells.get(piece)?.as_ref()?, c)
    }

    fn remaining_items(&self, value: &u32, grid: mod_api::CraftingGrid) -> Option<Vec<Option<ItemStack>>> {
        restes(*value, &grid.cells)
    }
}

/// Ce qui reste dans la grille après une décousure : la couche ôtée dans la case de la pièce, la
/// cisaille usée dans la sienne. `None` pour coudre : le jeu prend un de chaque.
fn restes(geste: u32, cellules: &[Option<ItemStack>]) -> Option<Vec<Option<ItemStack>>> {
    plan_des_restes(issue_de(geste, cellules)?, cellules.len())?
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            Some(match r {
                Reste::Rien => None,
                Reste::Couche(a) => objet_de(a),
                Reste::Cisaille => cisaille_apres(cellules.get(i)?.as_ref()?),
            })
        })
        .collect()
}

/// Ce qui reste dans chaque case, sans les objets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reste {
    Rien,
    Couche(Ajout),
    Cisaille,
}

/// Le plan des restes d'une issue (pur) : rien pour une couture ; pour une décousure, la couche
/// dans la case de la pièce, la cisaille dans la sienne, rien ailleurs.
fn plan_des_restes(issue: Issue, cases: usize) -> Option<Vec<Reste>> {
    let Issue::Decousue { piece, cisaille, ote, .. } = issue else {
        return None;
    };
    let mut plan = vec![Reste::Rien; cases];
    *plan.get_mut(piece)? = Reste::Couche(ote);
    *plan.get_mut(cisaille)? = Reste::Cisaille;
    Some(plan)
}

/// Une décousure prise (`item_crafted`, serveur) : si la cisaille a cassé, le joueur l'entend
/// (revue E13). La coupe se refait sur la grille d'avant la prise, sans hasard : c'est la même.
pub fn apres_la_prise(host: &mut dyn mod_api::ServerHost, joueur: u128, recette: &str, grille: &[Option<ItemStack>]) {
    if recette != RECETTE_DECOUDRE {
        return;
    }
    let Some(cles) = CLES.get() else { return };
    let cassee = grille
        .iter()
        .flatten()
        .any(|s| s.item() == cles.cisaille && coupe_de(s) == Coupe::Cassee);
    // Joué au joueur lui-même : un son joué sur son entité n'est entendu que des autres (vu en jeu).
    if cassee && let Some(p) = host.player(joueur) {
        let _ = p.play_sound(host, "minecraft:entity.item.break", mod_api::SoundSource::Players, 1.0, 1.0);
    }
}

// ---------------------------------------------------------------- réparation

/// Une pièce cousue ne se répare pas en grille (arbitrage B2) : la recette du jeu rendrait une
/// pièce neuve, sans sa couture, et Horizon ne laisse pas changer son résultat
/// (`prepare_item_craft` n'est pas appelé quand le jeu a un résultat). L'infobulle le dit.
pub struct PieceCousable;

#[mod_api::horizon_part]
impl mod_api::ItemPart for PieceCousable {
    fn is_combine_repairable(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::IsCombineRepairableEvent<'_>) {
        if !couture(event.stack).est_vide() {
            event.repairable = false;
        }
    }
}

/// À l'enclume, deux pièces pareilles : le résultat garde la plus riche des deux coutures
/// (arbitrage B2). Le jeu garde celle de gauche.
pub fn enclume(update: &mut mod_api::item::menu::AnvilUpdate) {
    let (Some(sortie), Some(droite)) = (update.output.as_ref(), update.right.as_ref()) else {
        return;
    };
    if droite.item() != update.left.item() || sortie.item() != update.left.item() {
        return;
    }
    let Some(cles) = CLES.get() else { return };
    if !cles.pieces.iter().any(|(k, _)| *k == update.left.item()) {
        return;
    }
    let c = couture(&update.left).plus_riche(couture(droite));
    if c != couture(sortie)
        && let Some(s) = cousu(sortie, c)
    {
        update.output = Some(s);
    }
}

// ---------------------------------------------------------------- /survie

/// Un nombre signé, virgule décimale, sans décimale inutile (« +2 », « -1,5 », « 0 »).
fn signe(v: f32) -> String {
    if !v.is_finite() {
        return "?".into();
    }
    let arrondi = (v * 10.0).round() / 10.0;
    if !arrondi.is_finite() {
        return "?".into();
    }
    let texte = format::decimal(arrondi, if arrondi.fract() == 0.0 { 0 } else { 1 });
    if arrondi > 0.0 { format!("+{texte}") } else { texte }
}

/// Le même nombre signé, traduit pour le client (`+2,4` en français, `+2.4` en anglais).
fn signe_texte(v: f32) -> Text {
    if !v.is_finite() {
        return Text::literal("?");
    }
    let arrondi = (v * 10.0).round() / 10.0;
    if !arrondi.is_finite() {
        return Text::literal("?");
    }
    let chiffres = if arrondi.fract() == 0.0 { 0 } else { 1 };
    let nombre = format::nombre_texte(arrondi, chiffres);
    if arrondi > 0.0 { Text::literal("+").append(nombre) } else { nombre }
}

/// La ligne des vêtements de `/survie` (pure) : ce que le serveur compte, la zone de confort
/// habillée, et « trop couvert » quand le ressenti en dépasse le haut à cause des vêtements
/// (revues E3 et E10). Traduite côté client.
fn ligne_vetements(porte: bool, e: &Equipement, utile: f32, zone: (f32, f32), t_res: f32) -> Text {
    let msg = crate::jeu::eau::message;
    let (bas, haut) = (format::nombre_texte(zone.0, 0), format::nombre_texte(zone.1, 0));
    if !porte {
        return msg("cmd_vetements_aucun", vec![bas, haut]);
    }
    let mouilles = if (utile - e.isolation).abs() >= 0.05 {
        msg("cmd_vetements_mouilles", vec![signe_texte(utile)])
    } else {
        Text::literal("")
    };
    let enduit = if e.impermeable.is_finite() && e.impermeable > 0.0 {
        msg("cmd_vetements_enduit", vec![format::nombre_texte(e.impermeable * 100.0, 0)])
    } else {
        Text::literal("")
    };
    let trop = if t_res.is_finite() && t_res > zone.1 && e.ventilation < 0.0 {
        msg("cmd_vetements_trop_couvert", vec![])
    } else {
        Text::literal("")
    };
    msg(
        "cmd_vetements_ligne",
        vec![signe_texte(e.isolation), mouilles, signe_texte(e.ventilation), enduit, bas, haut, trop],
    )
}

/// La ligne des vêtements de `/survie` pour ce joueur.
pub fn ligne_survie(
    host: &dyn Host,
    joueur: mod_api::PlayerRef,
    t_amb: f32,
    t_res: f32,
    acclimatation: f32,
    mouillure: f32,
) -> Text {
    let pieces = crate::jeu::lecture::pieces_portees(host, mod_api::LivingRef::new(joueur.entity()));
    let e = crate::domaine::vetements::bilan(&pieces, t_amb);
    let utile = crate::domaine::vetements::isolation_utile(&e, mouillure);
    let zone = crate::domaine::corps::confort_habille(acclimatation, &e, mouillure, &crate::jeu::etat::reglages());
    ligne_vetements(!pieces.is_empty(), &e, utile, zone, t_res)
}

// ---------------------------------------------------------------- infobulle

fn texte(cle: &str, args: Vec<Text>) -> Text {
    Text::translate(format!("infobulle.realistic_survival.{cle}"), args)
}

/// Une ligne d'infobulle : sa clé et ses arguments, eux-mêmes des lignes (traduites) ou du texte.
#[derive(Clone, Debug, PartialEq)]
enum Arg {
    Nombre(String),
    Cle(&'static str, Vec<Arg>),
}

impl Arg {
    fn texte(self) -> Text {
        match self {
            Arg::Nombre(s) => format::nombre_chaine_texte(&s),
            Arg::Cle(cle, args) => texte(cle, args.into_iter().map(Arg::texte).collect()),
        }
    }
}

fn nombre(v: f32) -> Arg {
    Arg::Nombre(signe(v))
}

fn matiere(d: Doublure) -> Arg {
    Arg::Cle(
        match d {
            Doublure::Laine => "vetement_matiere_laine",
            Doublure::Fourrure => "vetement_matiere_fourrure",
        },
        vec![],
    )
}

/// Les lignes d'infobulle d'une pièce (pure) : froid, chaleur et pluie (couture comprise), le
/// métal, la tête couverte, chaque couche, le geste à l'établi, la réparation. Rien pour ce qui ne
/// se porte pas.
fn lignes(id: &str, brute: Couture) -> Vec<Arg> {
    // Ce que la pièce porte vraiment, comme son nom (A2-m1) ; la réparation, elle, regarde la
    // couture brute, que la grille refuse (`PieceCousable`).
    let c = couture_portee(id, brute);
    let Some(p) = piece_cousue(id, c) else {
        return Vec::new();
    };
    let chaleur = if p.ventilation < 0.0 { "vetement_chaleur_etouffe" } else { "vetement_chaleur" };
    let pluie = if p.impermeable { "vetement_pluie_oui" } else { "vetement_pluie_non" };
    let mut l = vec![Arg::Cle(
        "vetement_valeurs",
        vec![nombre(p.isolation), Arg::Cle(chaleur, vec![nombre(p.ventilation)]), Arg::Cle(pluie, vec![])],
    )];
    if p.metal {
        l.push(Arg::Cle("vetement_metal", vec![]));
    }
    if p.couvre_tete {
        l.push(Arg::Cle("vetement_soleil", vec![]));
    }
    // La part de la doublure dans les valeurs ci-dessus (revues E5 et E11), plafond compris.
    if let Some(d) = c.doublure {
        let sans = piece_cousue(id, Couture { doublure: None, ..c }).unwrap_or(p);
        l.push(Arg::Cle(
            "vetement_doublure",
            vec![matiere(d), nombre(p.isolation - sans.isolation), nombre(p.ventilation - sans.ventilation)],
        ));
    }
    if c.enduit {
        l.push(Arg::Cle("vetement_enduit", vec![nombre(VENTILATION_ENDUIT)]));
    }
    let geste = if accepte(id, Ajout::Doublure(Doublure::Laine)) { "vetement_couture" } else { "vetement_couture_enduit" };
    l.push(Arg::Cle(geste, vec![]));
    if !brute.est_vide() {
        l.push(Arg::Cle("vetement_reparer", vec![]));
    }
    l
}

/// Les lignes d'une doublure ou de l'enduit (objets), valeurs tirées du domaine (revue F4), en
/// lignes courtes : l'infobulle ne revient pas à la ligne.
fn lignes_ajout(id: &str) -> Vec<Arg> {
    let doublure = |d: Doublure| {
        let (iso, vent) = d.valeurs_sur(true);
        let (iso_jeu, _) = d.valeurs_sur(false);
        vec![
            Arg::Cle("doublure_objet", vec![nombre(iso), nombre(vent)]),
            Arg::Cle("doublure_objet_jeu", vec![nombre(iso_jeu)]),
            Arg::Cle("doublure_objet_exclus", vec![]),
            Arg::Cle("ajout_geste", vec![]),
        ]
    };
    match id {
        DOUBLURE_LAINE => doublure(Doublure::Laine),
        DOUBLURE_FOURRURE => doublure(Doublure::Fourrure),
        ENDUIT => vec![
            Arg::Cle("enduit_objet", vec![]),
            Arg::Cle("enduit_objet_quatre", vec![Arg::Nombre(format::decimal(1.0 / PROTECTION_ENDUIT, 0))]),
            Arg::Cle("enduit_objet_chaleur", vec![nombre(VENTILATION_ENDUIT)]),
            Arg::Cle("ajout_geste", vec![]),
        ],
        _ => Vec::new(),
    }
}

/// Les lignes grises de l'infobulle d'une pièce portable, d'une doublure ou de l'enduit (client :
/// elle ne fait qu'afficher ce que l'objet porte).
pub fn infobulle(host: &dyn Host, stack: &ItemStack) -> Vec<Text> {
    if !module_actif() {
        return Vec::new();
    }
    let id = stack.item().id(host);
    let ajout = lignes_ajout(&id);
    if !ajout.is_empty() {
        return ajout.into_iter().map(Arg::texte).collect();
    }
    if piece(&id).is_none() {
        return Vec::new();
    }
    lignes(&id, couture(stack)).into_iter().map(Arg::texte).collect()
}

/// Ce que la pièce porte vraiment : une doublure qu'elle n'accepte pas (chapeau de paille, casque
/// de plongée ; données retouchées) n'y compte pas, comme dans ses valeurs (A2-m1).
fn couture_portee(id: &str, c: Couture) -> Couture {
    Couture { doublure: c.doublure.filter(|d| accepte(id, Ajout::Doublure(*d))), ..c }
}

/// L'étiquette d'une pièce cousue (pure), ajoutée à son nom (revue E8) : « doublé de laine »,
/// « enduit », ou les deux.
fn etiquette(c: Couture) -> Option<Arg> {
    let doublure = c.doublure.map(|d| match d {
        Doublure::Laine => Arg::Cle("vetement_etiquette_laine", vec![]),
        Doublure::Fourrure => Arg::Cle("vetement_etiquette_fourrure", vec![]),
    });
    let enduit = c.enduit.then(|| Arg::Cle("vetement_etiquette_enduit", vec![]));
    match (doublure, enduit) {
        (Some(d), Some(e)) => Some(Arg::Cle("vetement_etiquette_deux", vec![d, e])),
        (d, e) => d.or(e),
    }
}

/// Le nom d'une pièce cousue, dans son infobulle, suivi de ce qui y est cousu. Horizon ne laisse
/// pas nommer l'objet dans le patron (il faut un hôte pour écrire un texte dans ses données) ; le
/// nom de l'infobulle se change chez le client.
pub fn nom_cousu(host: &dyn Host, stack: &ItemStack, lignes: &mut [(Text, u32)]) {
    let id = stack.item().id(host);
    if !module_actif() || piece(&id).is_none() {
        return;
    }
    let (Some(e), Some(premiere)) = (etiquette(couture_portee(&id, couture(stack))), lignes.first_mut()) else {
        return;
    };
    let nom = premiere.0.clone();
    premiere.0 = texte("nom_cousu", vec![nom, e.texte()]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::vetements::bilan;

    const NUE: Couture = Couture { doublure: None, enduit: false };
    const LAINE: Ajout = Ajout::Doublure(Doublure::Laine);

    fn piece_nue() -> Option<Case> {
        Some(Case::Piece { couture: NUE, doublable: true })
    }

    #[test]
    fn chaque_piece_cousable_compte_pour_le_domaine() {
        let ids = pieces_cousables();
        assert_eq!(ids.len(), 29 + VETEMENTS_DU_MOD.len());
        for id in &ids {
            assert!(piece(id).is_some(), "{id}");
        }
    }

    /// La liste des vêtements du domaine et l'onglet Combat écrit par le générateur disent les
    /// mêmes objets (revue F3).
    #[test]
    fn la_liste_des_vetements_suit_les_onglets() {
        let onglets: Vec<&str> = crate::jeu::contenu::onglets::ONGLETS.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
        for id in VETEMENTS_DU_MOD {
            assert!(onglets.contains(&id), "{id}");
        }
        for id in onglets.iter().filter(|id| piece(id).is_some()) {
            assert!(VETEMENTS_DU_MOD.contains(id), "{id}");
        }
    }

    #[test]
    fn la_couture_se_garde_et_se_relit() {
        let c = Couture { doublure: Some(Doublure::Fourrure), enduit: true };
        let mut d = Compound::new();
        d.insert("realistic_survival:eau".into(), Tag::String("riviere".into()));
        ecrire_couture(&mut d, c);
        assert_eq!(couture_des_donnees(&d), c);
        // Les autres données restent ; une couture vide retire sa clé.
        ecrire_couture(&mut d, NUE);
        assert_eq!(couture_des_donnees(&d), NUE);
        assert_eq!(d.len(), 1);
    }

    #[test]
    fn une_couture_forgee_ne_donne_que_ce_que_le_domaine_connait() {
        let mut c = Compound::new();
        c.insert("doublure".into(), Tag::String("diamant".into()));
        c.insert("enduit".into(), Tag::Int(99));
        c.insert("isolation".into(), Tag::Int(1000));
        let mut d = Compound::new();
        d.insert(CLE_COUTURE.into(), Tag::Compound(c));
        assert_eq!(couture_des_donnees(&d), NUE);
        let mut d = Compound::new();
        d.insert(CLE_COUTURE.into(), Tag::String("fourrure".into()));
        assert_eq!(couture_des_donnees(&d), NUE);
    }

    #[test]
    fn le_patron_coud_une_piece_et_un_ajout_seulement() {
        let p = piece_nue();
        let a = Some(Case::Ajout(LAINE));
        let doublee = Couture { doublure: Some(Doublure::Laine), enduit: false };
        assert_eq!(issue(Geste::Coudre, &[None, p, None, a]), Some(Issue::Cousue { piece: 1, couture: doublee }));
        assert_eq!(issue(Geste::Coudre, &[a, p]), Some(Issue::Cousue { piece: 1, couture: doublee }));
        // Rien d'autre dans la grille, pas deux pièces, pas de seconde doublure.
        assert_eq!(issue(Geste::Coudre, &[p, a, Some(Case::Autre)]), None);
        assert_eq!(issue(Geste::Coudre, &[p, p]), None);
        assert_eq!(issue(Geste::Coudre, &[p]), None);
        let deja = Some(Case::Piece { couture: doublee, doublable: true });
        assert_eq!(issue(Geste::Coudre, &[deja, Some(Case::Ajout(Ajout::Doublure(Doublure::Fourrure)))]), None);
        // La cisaille ne coud pas, la doublure ne découd pas.
        assert_eq!(issue(Geste::Coudre, &[p, Some(Case::Cisaille)]), None);
        assert_eq!(issue(Geste::Decoudre, &[deja, a]), None);
    }

    #[test]
    fn le_chapeau_de_paille_ne_prend_que_l_enduit() {
        let paille = Some(Case::Piece { couture: NUE, doublable: false });
        assert_eq!(issue(Geste::Coudre, &[paille, Some(Case::Ajout(LAINE))]), None);
        assert_eq!(
            issue(Geste::Coudre, &[paille, Some(Case::Ajout(Ajout::Enduit))]),
            Some(Issue::Cousue { piece: 0, couture: Couture { doublure: None, enduit: true } })
        );
    }

    /// Une pile de deux pièces, ou une cisaille de plus d'un, n'entre pas dans le patron (revues
    /// F10 et S1) ; une pile de doublures en donne une.
    #[test]
    fn une_pile_ne_se_coud_pas() {
        let p = Sorte::Piece { doublable: true };
        assert_eq!(case_de(p, 1, NUE), Case::Piece { couture: NUE, doublable: true });
        assert_eq!(case_de(p, 2, NUE), Case::Autre);
        assert_eq!(case_de(Sorte::Cisaille, 1, NUE), Case::Cisaille);
        assert_eq!(case_de(Sorte::Cisaille, 2, NUE), Case::Autre);
        assert_eq!(case_de(Sorte::Ajout(LAINE), 16, NUE), Case::Ajout(LAINE));
        assert_eq!(case_de(Sorte::Autre, 1, NUE), Case::Autre);
        let grille = [Some(case_de(p, 2, NUE)), Some(case_de(Sorte::Ajout(LAINE), 1, NUE))];
        assert_eq!(issue(Geste::Coudre, &grille), None);
    }

    #[test]
    fn la_cisaille_rend_la_couche_otee() {
        let complete = Couture { doublure: Some(Doublure::Laine), enduit: true };
        assert_eq!(
            issue(Geste::Decoudre, &[Some(Case::Cisaille), None, Some(Case::Piece { couture: complete, doublable: true })]),
            Some(Issue::Decousue { piece: 2, cisaille: 0, couture: Couture { doublure: None, enduit: true }, ote: LAINE })
        );
        // Rien à découdre : la grille ne donne rien.
        assert_eq!(issue(Geste::Decoudre, &[piece_nue(), Some(Case::Cisaille)]), None);
    }

    #[test]
    fn la_decousure_rend_la_couche_et_la_cisaille_a_leur_place() {
        let d = Issue::Decousue { piece: 3, cisaille: 0, couture: NUE, ote: Ajout::Enduit };
        assert_eq!(
            plan_des_restes(d, 4),
            Some(vec![Reste::Cisaille, Reste::Rien, Reste::Rien, Reste::Couche(Ajout::Enduit)])
        );
        // Une case hors de la grille ne donne rien ; coudre ne laisse rien de particulier.
        assert_eq!(plan_des_restes(d, 2), None);
        assert_eq!(plan_des_restes(Issue::Cousue { piece: 0, couture: NUE }, 4), None);
    }

    #[test]
    fn la_cisaille_s_use_casse_et_suit_solidite() {
        // Une coupe, un point.
        assert_eq!(coupe(0, 238, false, 0, 0), Coupe::Reste { usure: 1, coupes: 0 });
        // La dernière la casse.
        assert_eq!(coupe(237, 238, false, 0, 0), Coupe::Cassee);
        // Incassable : rien ne change.
        assert_eq!(coupe(237, 238, true, 0, 0), Coupe::Reste { usure: 237, coupes: 0 });
        // Solidité III : une coupe sur quatre use.
        let mut etat = (0, 0);
        for _ in 0..8 {
            match coupe(etat.0, 238, false, 3, etat.1) {
                Coupe::Reste { usure, coupes } => etat = (usure, coupes),
                Coupe::Cassee => panic!("cassée"),
            }
        }
        assert_eq!(etat.0, 2);
        // Des valeurs forgées restent bornées : une usure au-delà du maximum casse, un maximum nul
        // vaut 1, un compte énorme est ramené à la période.
        assert_eq!(coupe(u32::MAX, 238, false, 0, 0), Coupe::Cassee);
        assert_eq!(coupe(0, 0, false, 0, 0), Coupe::Cassee);
        assert!(matches!(coupe(0, 238, false, u32::MAX, u32::MAX), Coupe::Reste { usure: 0 | 1, .. }));
    }

    #[test]
    fn le_geste_se_lit_dans_la_recette() {
        assert_eq!(Geste::du_json(r#"{ "geste": "coudre" }"#), Ok(Geste::Coudre));
        assert_eq!(Geste::du_json(r#"{"geste":"decoudre"}"#), Ok(Geste::Decoudre));
        assert!(Geste::du_json(r#"{"geste":"tisser"}"#).is_err());
        assert!(Geste::du_json("{").is_err());
        for g in [Geste::Coudre, Geste::Decoudre] {
            assert_eq!(Geste::du_code(g.code()), Some(g));
        }
        assert_eq!(Geste::du_code(7), None);
    }

    fn cles(l: &[Arg]) -> Vec<&'static str> {
        l.iter()
            .map(|a| match a {
                Arg::Cle(c, _) => *c,
                Arg::Nombre(_) => "",
            })
            .collect()
    }

    #[test]
    fn l_infobulle_dit_froid_chaleur_pluie_et_les_couches() {
        let manteau = lignes("realistic_survival:fur_coat", NUE);
        assert_eq!(
            manteau[0],
            Arg::Cle(
                "vetement_valeurs",
                vec![
                    Arg::Nombre("+6".into()),
                    Arg::Cle("vetement_chaleur_etouffe", vec![Arg::Nombre("-2".into())]),
                    Arg::Cle("vetement_pluie_non", vec![])
                ]
            )
        );
        assert_eq!(cles(&manteau), ["vetement_valeurs", "vetement_couture"]);
        // Casque de fer doublé de laine et enduit : métal, tête couverte, la part de la doublure
        // (moitié sur une armure du jeu), l'enduit, la réparation.
        let c = Couture { doublure: Some(Doublure::Laine), enduit: true };
        let l = lignes("minecraft:iron_helmet", c);
        assert_eq!(
            cles(&l),
            ["vetement_valeurs", "vetement_metal", "vetement_soleil", "vetement_doublure", "vetement_enduit", "vetement_couture", "vetement_reparer"]
        );
        assert_eq!(
            l[3],
            Arg::Cle(
                "vetement_doublure",
                vec![Arg::Cle("vetement_matiere_laine", vec![]), Arg::Nombre("+1".into()), Arg::Nombre("-1".into())]
            )
        );
        // Plafond : la part de la doublure dit ce qu'elle ajoute vraiment.
        let f = Couture { doublure: Some(Doublure::Fourrure), enduit: false };
        let m = lignes("realistic_survival:fur_coat", f);
        assert!(matches!(&m[1], Arg::Cle("vetement_doublure", a) if a[1] == Arg::Nombre("+2".into())));
        // Le chapeau de lin ventile sans couvrir du soleil ; le chapeau de paille ne se double pas.
        assert_eq!(cles(&lignes("realistic_survival:linen_hat", NUE)), ["vetement_valeurs", "vetement_couture"]);
        assert_eq!(
            cles(&lignes("realistic_survival:straw_hat", NUE)),
            ["vetement_valeurs", "vetement_soleil", "vetement_couture_enduit"]
        );
        assert!(lignes("minecraft:stone", c).is_empty());
        assert_eq!(signe(0.0), "0");
        assert_eq!(signe(2.4), "+2,4");
    }

    #[test]
    fn les_doublures_et_l_enduit_disent_leurs_valeurs() {
        let f = lignes_ajout(DOUBLURE_FOURRURE);
        assert_eq!(f[0], Arg::Cle("doublure_objet", vec![Arg::Nombre("+3".into()), Arg::Nombre("-2".into())]));
        assert_eq!(f[1], Arg::Cle("doublure_objet_jeu", vec![Arg::Nombre("+2".into())]));
        let e = lignes_ajout(ENDUIT);
        assert_eq!(e[1], Arg::Cle("enduit_objet_quatre", vec![Arg::Nombre("3".into())]));
        assert_eq!(e[2], Arg::Cle("enduit_objet_chaleur", vec![Arg::Nombre("-1".into())]));
        assert!(lignes_ajout("minecraft:stone").is_empty());
    }

    #[test]
    fn l_etiquette_dit_ce_qui_est_cousu() {
        assert_eq!(etiquette(NUE), None);
        assert_eq!(
            etiquette(Couture { doublure: None, enduit: true }),
            Some(Arg::Cle("vetement_etiquette_enduit", vec![]))
        );
        assert!(matches!(
            etiquette(Couture { doublure: Some(Doublure::Fourrure), enduit: true }),
            Some(Arg::Cle("vetement_etiquette_deux", _))
        ));
    }

    #[test]
    fn une_doublure_refusee_ne_s_affiche_pas_dans_le_nom() {
        // A2-m1 : une doublure forgée sur un chapeau de paille n'est ni comptée ni affichée.
        let forgee = Couture { doublure: Some(Doublure::Laine), enduit: false };
        assert_eq!(etiquette(couture_portee("realistic_survival:straw_hat", forgee)), None);
        let deux = Couture { enduit: true, ..forgee };
        assert_eq!(
            etiquette(couture_portee("realistic_survival:straw_hat", deux)),
            Some(Arg::Cle("vetement_etiquette_enduit", vec![]))
        );
        assert_eq!(couture_portee("minecraft:leather_chestplate", forgee), forgee);
        // L'infobulle suit : pas de ligne de doublure, mais la réparation reste refusée.
        let l = cles(&lignes("realistic_survival:straw_hat", forgee));
        assert!(!l.contains(&"vetement_doublure"));
        assert!(l.contains(&"vetement_reparer"));
    }

    /// Chaque clé que ce module peut dire existe en français et en anglais.
    #[test]
    fn chaque_cle_de_l_infobulle_est_traduite() {
        use mod_api::serde_json::Value;
        let fr: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/fr_fr.json")).unwrap();
        let en: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/en_us.json")).unwrap();
        let source = include_str!("vetements.rs");
        let mut n = 0;
        for morceau in source.split('"').skip(1).step_by(2) {
            let est_cle = ["vetement_", "doublure_objet", "enduit_objet", "ajout_geste", "nom_cousu"].iter().any(|p| morceau.starts_with(p))
                && morceau.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            if est_cle {
                let cle = format!("infobulle.realistic_survival.{morceau}");
                assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
                n += 1;
            }
        }
        assert!(n > 15);
    }

    #[test]
    fn la_ligne_de_survie_dit_le_confort_habille() {
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let sans = ligne_vetements(false, &Equipement::default(), 0.0, (15.0, 26.0), 20.0);
        assert_eq!(rendre(&sans, &fr), "Vêtements\u{a0}: aucun · confort de 15 à 26\u{a0}°C");
        assert_eq!(rendre(&sans, &en), "Clothing: none · comfort from 15 to 26\u{a0}°C");
        let fourrure = Couture::default();
        let pieces: Vec<_> = ["realistic_survival:fur_coat", "realistic_survival:fur_hat"]
            .iter()
            .map(|id| piece_cousue(id, fourrure).unwrap())
            .collect();
        let e = bilan(&pieces, 0.0);
        let mouille = ligne_vetements(true, &e, 2.7, (-7.5, 21.5), 25.0);
        assert_eq!(
            rendre(&mouille, &fr),
            "Vêtements\u{a0}: isolation +9, réduite à +2,7 car mouillés · ventilation -3 · confort habillé de -8 à 22\u{a0}°C · trop couvert"
        );
        assert_eq!(
            rendre(&mouille, &en),
            "Clothing: insulation +9, reduced to +2.7 while wet · ventilation -3 · comfort (dressed) -8 to 22\u{a0}°C · overdressed"
        );
        let enduit = piece_cousue("realistic_survival:linen_shirt", Couture { doublure: None, enduit: true }).unwrap();
        let e = bilan(&[enduit], 20.0);
        let lin = ligne_vetements(true, &e, 0.0, (15.0, 29.0), 35.0);
        assert_eq!(
            rendre(&lin, &fr),
            "Vêtements\u{a0}: isolation 0 · ventilation +2 · enduit sur 25\u{a0}% du corps · confort habillé de 15 à 29\u{a0}°C"
        );
        assert_eq!(
            rendre(&lin, &en),
            "Clothing: insulation 0 · ventilation +2 · waterproofed (25%) · comfort (dressed) 15 to 29\u{a0}°C"
        );
    }
}
