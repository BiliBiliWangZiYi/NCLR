//! Gourdes, filtre à charbon, tisane et boisson fraîche (lot B, 15/12/2026 ; cahier §9.2, §9.3 et
//! §11.1). Les règles sont dans `domaine::eau` ; ce module lit et écrit les objets.
//!
//! Une gourde garde son contenu dans ses données (`minecraft:custom_data`) : la provenance de son
//! eau (même clé que la bouteille, `realistic_survival:eau`), ou `tisane`, `fraiche` ; ses gorgées
//! en texte (`realistic_survival:gorgees`), pour que les recettes du feu de camp la reconnaissent
//! sans dépendre du type de nombre. Le jeu la boit comme un aliment (`minecraft:consumable`) ; à la
//! fin de la gorgée, le mod rend la gourde moins une gorgée (`apres_gorgee`).
//!
//! Le geste d'un clic droit se décide côté serveur (`domaine::eau::geste`) : remplir à la source,
//! verser la bouteille de l'autre main, se verser de l'eau sur la tête, boire. Le client fait le même
//! calcul sur ce qu'il voit, et ne commence à boire que si ce calcul dit « boire » ; sinon il attend
//! la réponse du serveur.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

use mod_api::{
    Compound, Hand, Holder, Host, HostSide, InteractionResult, ItemKey, ItemPlace, ItemStack, LivingRef,
    PlayerRef, ServerHost, Tag, Text,
};

use crate::domaine::eau::{self, Contenu, Geste, Gourde, Modele, Situation, USAGES_FILTRE};
use crate::domaine::hydratation::{self, Boisson, boisson};
use crate::domaine::maladie::Provenance;
use crate::jeu::eau::{
    composant, dire, donnees_changees, eau_bue, eau_visee, est_bouteille_d_eau, json, marquee, message,
    module_actif, nom_de_l_eau, provenance_notee, remplacer, son,
};
use crate::jeu::etat::{self, JOUEUR};
use crate::jeu::serveur;

pub const CUIR: &str = "realistic_survival:leather_canteen";
pub const ISOTHERME: &str = "realistic_survival:insulated_canteen";
pub const FILTRE: &str = "realistic_survival:charcoal_filter";
pub const TISANE: &str = "realistic_survival:herbal_tea";
pub const FRAICHE: &str = "realistic_survival:cold_drink";

/// Clé du contenu : la même que la provenance d'une bouteille.
const CLE_CONTENU: &str = "realistic_survival:eau";
const CLE_GORGEES: &str = "realistic_survival:gorgees";
/// Tic de jeu où une tisane ou une boisson fraîche perd son effet ; 0 : déjà refroidie.
const CLE_EFFET: &str = "realistic_survival:effet_jusqu_a";
/// Deux gestes d'un même joueur à moins de tant de tics : le second est refusé (revues E5, S6).
const ECART_GESTES: i64 = 4;

/// Objets que le mod fabrique ou rend : retenus à l'enregistrement.
struct Cles {
    bouteille_vide: ItemKey,
    bouteille: ItemKey,
}

static CLES: OnceLock<Cles> = OnceLock::new();

/// Dernier geste de gourde accepté, par joueur.
static DERNIERS_GESTES: LazyLock<Mutex<HashMap<u128, i64>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Retient les objets du jeu dont ce module a besoin (`register`).
pub fn retenir(registrar: &mut dyn mod_api::Registrar) {
    let _ = CLES.set(Cles {
        bouteille_vide: registrar.item_key("minecraft:glass_bottle"),
        bouteille: registrar.item_key("minecraft:potion"),
    });
}

/// Une bouteille vide.
pub fn bouteille_vide() -> Option<ItemStack> {
    CLES.get().map(|c| ItemStack::of(c.bouteille_vide))
}

/// Une bouteille d'eau de cette provenance, marquée comme celles que le joueur remplit.
pub fn bouteille_d_eau(p: Provenance) -> Option<ItemStack> {
    let mut s = ItemStack::of(CLES.get()?.bouteille);
    let mut contenu = Compound::new();
    contenu.insert("potion".into(), Tag::String("minecraft:water".into()));
    let mut patch = Compound::new();
    patch.insert("minecraft:potion_contents".into(), Tag::Compound(contenu));
    s.apply_components(&patch).ok()?;
    marquee(&s, p)
}

// ---------------------------------------------------------------- lecture et écriture

fn donnees(stack: &ItemStack) -> Option<&Compound> {
    match composant(stack, "minecraft:custom_data") {
        Some(Tag::Compound(c)) => Some(c),
        _ => None,
    }
}

fn texte(c: &Compound, cle: &str) -> Option<String> {
    match c.get(&cle.into())? {
        Tag::String(s) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }
}

/// Le tic où l'effet d'une boisson s'arrête, s'il est noté.
fn effet_jusqu_a(stack: &ItemStack) -> Option<i64> {
    match donnees(stack)?.get(&CLE_EFFET.into())? {
        Tag::Long(t) => Some(*t),
        Tag::Int(t) => Some(*t as i64),
        _ => None,
    }
}

/// Le modèle de gourde d'un identifiant d'objet.
pub fn modele(id: &str) -> Option<Modele> {
    match id {
        CUIR => Some(Modele::Cuir),
        ISOTHERME => Some(Modele::Isotherme),
        _ => None,
    }
}

/// La gourde que porte cet objet ; `None` si ce n'est pas une gourde.
pub fn gourde_lue(host: &dyn Host, stack: &ItemStack) -> Option<Gourde> {
    let m = modele(&stack.item().id(host))?;
    let Some(d) = donnees(stack) else {
        return Some(Gourde::vide(m));
    };
    let contenu = texte(d, CLE_CONTENU).and_then(|c| Contenu::depuis_code(&c));
    let gorgees = texte(d, CLE_GORGEES).and_then(|g| g.parse::<i64>().ok()).unwrap_or(0);
    Some(Gourde::lue(m, contenu, gorgees))
}

/// L'eau d'une gourde, si elle contient de l'eau.
pub fn eau_de_la_gourde(host: &dyn Host, stack: &ItemStack) -> Option<Provenance> {
    gourde_lue(host, stack)?.eau()
}

/// Les données d'une gourde pleine : celles qu'écrit `avec` et que reconnaissent les recettes du
/// feu (`recettes_du_feu`), une seule fois écrites ici.
fn donnees_de_gourde(contenu: Contenu, gorgees: u8) -> Compound {
    let mut d = Compound::new();
    d.insert(CLE_CONTENU.into(), Tag::String(contenu.code().into()));
    d.insert(CLE_GORGEES.into(), Tag::String(gorgees.to_string().as_str().into()));
    d
}

/// La gourde réécrite : contenu, gorgées et, pour une boisson, la fin de son effet. Les autres
/// données de l'objet restent.
fn avec(stack: &ItemStack, g: Gourde, effet: Option<i64>) -> Option<ItemStack> {
    donnees_changees(stack, |d| {
        for cle in [CLE_CONTENU, CLE_GORGEES, CLE_EFFET] {
            d.remove(&cle.into());
        }
        if let Some(c) = g.contenu.filter(|_| g.gorgees > 0) {
            for (k, v) in donnees_de_gourde(c, g.gorgees).iter() {
                d.insert(k.clone(), v.clone());
            }
            if c.a_un_effet()
                && let Some(t) = effet
            {
                d.insert(CLE_EFFET.into(), Tag::Long(t));
            }
        }
    })
}

/// La gourde réécrite, la fin de l'effet de sa boisson gardée (bouilloire).
pub(crate) fn avec_gourde(stack: &ItemStack, g: Gourde) -> Option<ItemStack> {
    avec(stack, g, effet_jusqu_a(stack))
}

/// Une boisson (tisane, boisson fraîche) avec la fin de son effet notée.
fn datee(stack: &ItemStack, jusqu_a: i64) -> Option<ItemStack> {
    donnees_changees(stack, |d| {
        d.insert(CLE_EFFET.into(), Tag::Long(jusqu_a));
    })
}

/// Les données de la gourde sont-elles exactement celles que reconnaît une recette du feu ? Une
/// donnée de plus (posée par un autre mod, une commande) et le feu de camp la refuse (revue F7).
pub fn reconnue_par_le_feu(host: &dyn Host, stack: &ItemStack) -> bool {
    match gourde_lue(host, stack) {
        Some(g) => match g.contenu.filter(|_| g.gorgees > 0) {
            Some(c) => donnees(stack) == Some(&donnees_de_gourde(c, g.gorgees)),
            None => false,
        },
        None => false,
    }
}

fn autre(main: Hand) -> Hand {
    match main {
        Hand::Main => Hand::Off,
        Hand::Off => Hand::Main,
    }
}

// ---------------------------------------------------------------- boire

/// Ce que boit le joueur : l'identifiant qui compte pour les remèdes et la nutrition, et la
/// boisson. Une bouteille d'eau dit sa provenance ; une gourde, son contenu ; une tisane ou une
/// boisson fraîche refroidie désaltère encore mais ne réchauffe ni ne rafraîchit plus.
pub fn ce_qui_est_bu(host: &dyn Host, stack: &ItemStack, maintenant: i64) -> Option<(String, Boisson)> {
    let eau = eau_bue(host, stack).or_else(|| gourde_lue(host, stack).and_then(|g| g.eau()));
    if let Some(p) = eau {
        return Some(("minecraft:potion".into(), hydratation::eau(p)));
    }
    let id = match gourde_lue(host, stack) {
        Some(g) => match g.contenu.filter(|_| g.gorgees > 0)? {
            Contenu::Tisane => TISANE.to_string(),
            Contenu::Fraiche => FRAICHE.to_string(),
            Contenu::Eau(_) => return None,
        },
        None => stack.item().id(host).to_string(),
    };
    let b = boisson(&id)?;
    let b = if b.chaleur != 0.0 && !eau::encore_efficace(effet_jusqu_a(stack), maintenant) {
        Boisson { chaleur: 0.0, ..b }
    } else {
        b
    };
    Some((id, b))
}

/// Ce qui reste en main après une gorgée de gourde : la même gourde, une gorgée de moins. `None`
/// pour un autre objet (le jeu fait ce qu'il fait d'habitude, et rend une gourde vide : son
/// `use_remainder`, revue F6). Même réponse des deux côtés.
pub fn apres_gorgee(host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    let g = gourde_lue(host, stack)?;
    let reste = avec(stack, g.moins_une(), effet_jusqu_a(stack));
    if reste.is_none() {
        serveur::journal("gourde bue non reconnue : rendue vide");
    }
    reste
}

// ---------------------------------------------------------------- les gestes de la gourde

/// Ce qu'une bouteille tenue apporte à une gourde : son contenu et la fin de son effet.
fn boisson_a_verser(host: &dyn Host, stack: &ItemStack) -> Option<(Contenu, Option<i64>)> {
    if est_bouteille_d_eau(host, stack) {
        return Some((Contenu::Eau(provenance_notee(stack).unwrap_or(Provenance::Inconnue)), None));
    }
    match &*stack.item().id(host) {
        TISANE => Some((Contenu::Tisane, effet_jusqu_a(stack))),
        FRAICHE => Some((Contenu::Fraiche, effet_jusqu_a(stack))),
        _ => None,
    }
}

/// Ce que voit et tient le joueur qui clique avec une gourde, lu dans le monde de ce côté-ci.
fn situation(host: &dyn Host, player: PlayerRef, main: Hand, stack: &ItemStack) -> Situation {
    Situation { source: player.level(host).and_then(|level| eau_visee(host, player, level)), ..posture(host, player, main, stack) }
}

/// La situation sans la source visée : la pile, la posture et l'autre main.
fn posture(host: &dyn Host, player: PlayerRef, main: Hand, stack: &ItemStack) -> Situation {
    let entite = player.entity();
    let autre_main = LivingRef::new(entite).hand_item(host, autre(main));
    Situation {
        pile: stack.count() > 1,
        accroupi: entite.is_shift_key_down(host).unwrap_or(false),
        regard_y: entite.view_vector(host).map_or(0.0, |v| v[1]),
        bouteille_dans_l_autre_main: autre_main.is_some_and(|s| boisson_a_verser(host, &s).is_some()),
        source: None,
    }
}

/// La gourde prend-elle ce chaudron pour source ? Oui si l'ordre des gestes y puiserait, l'eau du
/// chaudron supposée la sienne : le client ne connaît pas cette eau. Une gourde pleine se boit, un
/// geste qui passe avant (s'asperger, verser la bouteille de l'autre main) se fait, une pile se dit
/// par `use_item` (revue de la passe 5).
fn puiserait(g: Gourde, s: Situation) -> bool {
    let supposee = g.eau().unwrap_or(Provenance::Pure);
    matches!(eau::geste(g, Situation { source: Some(supposee), ..s }), Geste::Remplir(_))
}

/// La gourde vise-t-elle ce chaudron ? Un chaudron qui a de l'eau, une gourde qui y puiserait
/// (`puiserait` : vide, ou d'eau sans être pleine ; une tisane ou une boisson fraîche ne s'y mélange
/// pas), un joueur qui n'est pas spectateur et qui peut construire là et s'y servir de sa gourde
/// (zone protégée, mode aventure ; P5-B-M1). Le même tri des deux côtés : le client ne lit pas l'eau
/// notée du chaudron, que le serveur seul connaît.
fn vise_le_chaudron(
    h: &dyn Host,
    player: PlayerRef,
    level: mod_api::LevelRef,
    event: &mod_api::UseOnEvent<'_>,
) -> Option<(Gourde, u8, Situation)> {
    let g = gourde_lue(h, event.stack)?;
    let niveau = crate::jeu::bouilloire::niveau_du_chaudron(h, level, event.pos)?;
    let s = posture(h, player, event.hand, event.stack);
    let permis = !player.is_spectator(h).unwrap_or(false)
        && crate::peut_construire(h, player, event.pos, event.face, Some(event.stack));
    (niveau > 0 && puiserait(g, s) && permis).then_some((g, niveau, s))
}

/// Le joueur vise-t-il, à portée de bras, un chaudron d'eau où il n'a pas le droit de puiser ? Ne
/// sert qu'à choisir le message d'un refus : aucun geste n'en dépend.
fn chaudron_plein_interdit(h: &dyn Host, player: PlayerRef) -> bool {
    let entite = player.entity();
    let (Some(level), Some(oeil), Some(regard)) = (player.level(h), entite.eye_position(h), entite.view_vector(h)) else {
        return false;
    };
    if !regard.iter().chain(oeil.iter()).all(|v| v.is_finite()) {
        return false;
    }
    (0..=25).map(|k| f64::from(k) / 5.0).find_map(|d| {
        let pos = [0, 1, 2].map(|a| (oeil[a] + regard[a] * d).floor() as i32);
        crate::jeu::bouilloire::niveau_du_chaudron(h, level, pos).map(|n| (pos, n))
    })
    .is_some_and(|(pos, n)| n > 0 && !crate::peut_construire(h, player, pos, [0, 1, 0], None))
}

/// La gourde puiserait à ce chaudron, mais le joueur (hors spectateur) n'a pas le droit d'y toucher :
/// le clic s'arrête des deux côtés, et le serveur le dit, plutôt que de boire ou d'annoncer une
/// gourde vide (revue des branchements, passe 5).
fn chaudron_interdit(h: &dyn Host, player: PlayerRef, level: mod_api::LevelRef, event: &mod_api::UseOnEvent<'_>) -> bool {
    let Some(g) = gourde_lue(h, event.stack) else { return false };
    let Some(niveau) = crate::jeu::bouilloire::niveau_du_chaudron(h, level, event.pos) else { return false };
    niveau > 0
        && puiserait(g, posture(h, player, event.hand, event.stack))
        && !player.is_spectator(h).unwrap_or(false)
        && !crate::peut_construire(h, player, event.pos, event.face, Some(event.stack))
}

/// Côté serveur, la gourde puise au chaudron qu'elle vise : jusqu'à être pleine, si elle est vide
/// ou contient déjà cette eau ; sinon le joueur apprend pourquoi.
fn puiser_au_chaudron(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    level: mod_api::LevelRef,
    event: &mod_api::UseOnEvent<'_>,
    g: Gourde,
    niveau: u8,
    s: Situation,
) {
    let p = crate::jeu::bouilloire::provenance_du_chaudron(level, event.pos);
    match eau::geste(g, Situation { source: Some(p), ..s }) {
        Geste::Remplir(p) => {
            let pris = niveau.min(g.capacite() - g.gorgees);
            if crate::jeu::bouilloire::puiser_au_chaudron(h, level, event.pos, niveau, pris) {
                remplir(h, player, event.hand, event.stack, g, p, pris);
            }
        }
        // `puiserait` a écarté la pile, la gourde pleine et les gestes qui passent avant : reste
        // une gourde d'une autre eau.
        _ => dire(h, player, "gourde_autre_eau_chaudron", vec![]),
    }
}

/// Le joueur est-il en créatif ? Il ne vide ni n'use rien (P5-B-m2).
fn creatif(h: &dyn Host, player: PlayerRef) -> bool {
    player.is_creative(h).unwrap_or(false)
}

/// La partie des gourdes (cuir et isotherme).
pub struct GourdeObjet;

#[mod_api::horizon_part]
impl mod_api::ItemPart for GourdeObjet {
    fn use_item(&self, host: HostSide, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(h) => {
                let g = gourde_lue(h, event.stack)?;
                if !module_actif() {
                    return g.est_vide().then_some(InteractionResult::Fail);
                }
                let player = h.local_player()?;
                // Un spectateur ne boit ni ne remplit rien (P5-B-m4).
                if player.is_spectator(h).unwrap_or(false) {
                    return Some(InteractionResult::Fail);
                }
                // Le client ne commence à boire que si le serveur boira aussi (revue S10).
                match eau::geste(g, situation(h, player, event.hand, event.stack)) {
                    Geste::Boire => None,
                    _ => Some(InteractionResult::Success),
                }
            }
            HostSide::Server(h) => {
                let g = gourde_lue(h, event.stack)?;
                // Une gourde vide ne se boit pas, module coupé ou non (revue E19).
                if !module_actif() {
                    return g.est_vide().then_some(InteractionResult::Fail);
                }
                let player = h.player(event.player)?;
                if player.is_spectator(h).unwrap_or(false) {
                    return Some(InteractionResult::Fail);
                }
                let uuid = player.uuid();
                if !crate::jeu::contenu::accepte(
                    &mut etat::verrou(&DERNIERS_GESTES),
                    uuid,
                    etat::game_time(),
                    ECART_GESTES,
                ) {
                    return Some(InteractionResult::Fail);
                }
                let s = situation(h, player, event.hand, event.stack);
                Some(match eau::geste(g, s) {
                    Geste::Boire => return None,
                    Geste::Pile => {
                        dire(h, player, "gourde_pile", vec![]);
                        InteractionResult::Fail
                    }
                    Geste::Vide => {
                        // En mode aventure, le jeu ne passe pas le clic au chaudron (`use_on`) :
                        // le joueur apprend qu'il n'a pas le droit d'y puiser, pas que la gourde
                        // est vide (essai en jeu de la passe 5).
                        let cle = if chaudron_plein_interdit(h, player) { "lieu_protege" } else { "gourde_vide" };
                        dire(h, player, cle, vec![]);
                        InteractionResult::Fail
                    }
                    Geste::Remplir(p) => {
                        remplir(h, player, event.hand, event.stack, g, p, g.capacite());
                        InteractionResult::Success
                    }
                    Geste::Transvaser => {
                        transvaser(h, player, event.hand, event.stack, g);
                        InteractionResult::Success
                    }
                    Geste::Asperger => asperger(h, player, event.hand, event.stack, g),
                })
            }
        }
    }

    /// Un chaudron d'eau : la gourde y puise (P5-B-M1). Le client et le serveur font le même tri
    /// (`vise_le_chaudron`, droit de construire compris) : le clic s'arrête des deux côtés, ou suit
    /// son cours des deux côtés. Le serveur seul lit l'eau notée du chaudron et dit pourquoi il
    /// refuse.
    fn use_on(&self, host: HostSide, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        if !module_actif() {
            return None;
        }
        match host {
            HostSide::Client(h) => {
                let player = h.local_player()?;
                let level = player.level(h)?;
                if chaudron_interdit(h, player, level, event) {
                    return Some(InteractionResult::Fail);
                }
                vise_le_chaudron(h, player, level, event).map(|_| InteractionResult::Success)
            }
            HostSide::Server(h) => {
                let player = h.player(event.player)?;
                let level = player.level(h)?;
                if chaudron_interdit(h, player, level, event) {
                    dire(h, player, "lieu_protege", vec![]);
                    return Some(InteractionResult::Fail);
                }
                let (g, niveau, s) = vise_le_chaudron(h, player, level, event)?;
                puiser_au_chaudron(h, player, level, event, g, niveau, s);
                Some(InteractionResult::Success)
            }
        }
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::InventoryTickEvent<'_>) {
        // Une tisane gardée trop longtemps, même en isotherme, finit par refroidir : notée 0.
        let maintenant = etat::game_time();
        let Some(t) = effet_jusqu_a(event.stack) else { return };
        if t == 0 || eau::encore_efficace(Some(t), maintenant) {
            return;
        }
        let Some(g) = gourde_lue(host, event.stack) else { return };
        let Some(player) = host.players().acting_player() else { return };
        if let Some(s) = avec(event.stack, g, Some(0)) {
            remplacer(host, &ItemPlace::PlayerSlot { player: player.uuid(), slot: event.slot }, s);
        }
    }

    fn tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::TooltipEvent<'_>) {
        let Some(g) = gourde_lue(host, event.stack) else { return };
        for (texte, rouge) in lignes_gourde(g, effet_jusqu_a(event.stack)) {
            event.lines.push(ligne_grise(texte, rouge));
        }
    }

    /// Les gorgées sous l'icône, comme l'usure d'un outil, de la couleur du contenu (revue E20).
    fn item_bar(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        let Some(g) = gourde_lue(host, event.stack) else { return };
        match g.contenu.filter(|_| g.gorgees > 0) {
            None => *event.bar = None,
            Some(c) => {
                let cap = g.capacite().max(1) as i32;
                let largeur = (g.gorgees as i32 * 13 + cap / 2) / cap;
                *event.bar = Some((largeur.clamp(1, 13), couleur(c)));
            }
        }
    }
}

/// La couleur de la barre d'une gourde : bleu clair pour l'eau potable, vert trouble pour l'eau à
/// rendre potable, bleu sombre pour l'eau de mer, ambre pour la tisane, blanc bleuté pour la
/// boisson fraîche.
fn couleur(c: Contenu) -> u32 {
    match c {
        Contenu::Eau(Provenance::Pure) => 0x55AAFF,
        Contenu::Eau(Provenance::Mer) => 0x2E5E8E,
        Contenu::Eau(_) => 0x7A8F5A,
        Contenu::Tisane => 0xD08A3C,
        Contenu::Fraiche => 0xBFE8FF,
    }
}

/// Les lignes d'infobulle d'une gourde, et si chacune est rouge.
pub fn lignes_gourde(g: Gourde, effet: Option<i64>) -> Vec<(Text, bool)> {
    let mut l = Vec::new();
    match g.contenu.filter(|_| g.gorgees > 0) {
        None => l.push((message("ligne_gourde_vide", vec![]), false)),
        Some(Contenu::Eau(p)) => l.push((nom_de_l_eau(p), p.dangereuse())),
        Some(c) => {
            let froide = effet == Some(0);
            let cle = match (c, froide) {
                (Contenu::Tisane, false) => "ligne_tisane_chaude",
                (Contenu::Tisane, true) => "ligne_tisane_refroidie",
                (_, false) => "ligne_fraiche",
                (_, true) => "ligne_fraiche_tiedie",
            };
            l.push((message(cle, vec![]), false));
        }
    }
    l.push((
        message("ligne_gorgees", vec![Text::literal(g.gorgees.to_string()), Text::literal(g.capacite().to_string())]),
        false,
    ));
    if g.modele.isotherme() {
        l.push((message("ligne_isotherme", vec![]), false));
    }
    l.push((message("ligne_gestes", vec![]), false));
    l
}

#[allow(clippy::too_many_arguments)]
fn remplir(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    main: Hand,
    stack: &ItemStack,
    g: Gourde,
    p: Provenance,
    n: u8,
) {
    match g.verser(Contenu::Eau(p), n) {
        Ok(nouvelle) => {
            if let Some(s) = avec(stack, nouvelle, None) {
                let _ = LivingRef::new(player.entity()).set_hand_item(h, main, Some(s));
                son(h, player, "minecraft:item.bottle.fill");
                annoncer_l_eau(h, player, g, nouvelle);
            }
        }
        Err(cle) => dire(h, player, cle, vec![]),
    }
}

/// Le joueur apprend ce que contient sa gourde ; un mélange qui a gâté l'eau est dit (revue E21).
fn annoncer_l_eau(h: &mut dyn ServerHost, player: PlayerRef, avant: Gourde, apres: Gourde) {
    let Some(p) = apres.eau() else { return };
    let cle = if avant.gatee_par(apres) { "gourde_melange" } else { "gourde_remplie" };
    dire(h, player, cle, vec![nom_de_l_eau(p)]);
}

fn transvaser(h: &mut dyn ServerHost, player: PlayerRef, main: Hand, stack: &ItemStack, g: Gourde) {
    let vivant = LivingRef::new(player.entity());
    let Some(bouteille) = vivant.hand_item(h, autre(main)) else { return };
    let Some((contenu, effet)) = boisson_a_verser(h, &bouteille) else { return };
    match g.verser(contenu, 1) {
        Ok(nouvelle) => {
            let maintenant = etat::game_time();
            let deja = effet_jusqu_a(stack).filter(|_| !g.est_vide());
            let effet = contenu.a_un_effet().then(|| eau::effet_verse(g.modele, effet, deja, maintenant));
            let Some(s) = avec(stack, nouvelle, effet) else { return };
            // La bouteille vidée : une de moins dans la pile (les boissons du mod s'empilent), une
            // bouteille vide rendue. En créatif, la bouteille reste (P5-B-m2).
            if !creatif(h, player) {
                let reste = bouteille.clone().shrink(1);
                let _ = vivant.set_hand_item(h, autre(main), reste);
                if let Some(vide) = bouteille_vide() {
                    let _ = player.give_stack(h, vide);
                }
            }
            let _ = vivant.set_hand_item(h, main, Some(s));
            son(h, player, "minecraft:item.bottle.empty");
            if nouvelle.eau().is_some() {
                annoncer_l_eau(h, player, g, nouvelle);
            } else {
                dire(h, player, "gourde_versee", vec![]);
            }
        }
        Err(cle) => dire(h, player, cle, vec![]),
    }
}

/// Une gorgée d'eau versée sur la tête : mouillure +50 %, corps -1 °C sans descendre sous 33 °C.
/// Refusée si le module température, qui tient la mouillure, est coupé (revue E5).
fn asperger(h: &mut dyn ServerHost, player: PlayerRef, main: Hand, stack: &ItemStack, g: Gourde) -> InteractionResult {
    if !etat::reglages().modules.temperature {
        dire(h, player, "verser_sans_temperature", vec![]);
        return InteractionResult::Fail;
    }
    let uuid = player.uuid();
    if let Some(mut e) = serveur::lire(h, &JOUEUR, Holder::Player(uuid)) {
        e.mouillure = eau::mouillure_versee(e.mouillure);
        e.t_corps = eau::corps_apres_verse(e.t_corps);
        serveur::ecrire(h, &JOUEUR, Holder::Player(uuid), e);
    }
    // En créatif, la gorgée reste dans la gourde (P5-B-m2).
    if !creatif(h, player)
        && let Some(s) = avec(stack, g.moins_une(), None)
    {
        let _ = LivingRef::new(player.entity()).set_hand_item(h, main, Some(s));
    }
    son(h, player, "minecraft:entity.generic.splash");
    dire(h, player, "gourde_aspersion", vec![]);
    InteractionResult::Success
}

// ---------------------------------------------------------------- tisane et boisson fraîche

/// La partie de la tisane et de la boisson fraîche : elles refroidissent ou tiédissent dans leur
/// bouteille au bout de `EFFET_EN_BOUTEILLE`.
pub struct BoissonObjet;

#[mod_api::horizon_part]
impl mod_api::ItemPart for BoissonObjet {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::InventoryTickEvent<'_>) {
        let maintenant = etat::game_time();
        if maintenant <= 0 {
            return;
        }
        let nouvelle = match effet_jusqu_a(event.stack) {
            // Tout juste faite : datée au premier tic, à la minute ; deux boissons faites dans la
            // même minute portent la même date et s'empilent (revue F10).
            None => datee(event.stack, eau::date_en_bouteille(maintenant)),
            Some(0) => None,
            Some(t) if eau::encore_efficace(Some(t), maintenant) => None,
            Some(_) => datee(event.stack, 0),
        };
        let Some(s) = nouvelle else { return };
        let Some(player) = host.players().acting_player() else { return };
        remplacer(host, &ItemPlace::PlayerSlot { player: player.uuid(), slot: event.slot }, s);
    }

    fn tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::TooltipEvent<'_>) {
        let tisane = event.stack.item().id(host) == TISANE;
        let cle = match (effet_jusqu_a(event.stack), tisane) {
            (Some(0), true) => "ligne_bouteille_tisane_refroidie",
            (Some(0), false) => "ligne_bouteille_fraiche_tiedie",
            (_, true) => "ligne_bouteille_tisane",
            (_, false) => "ligne_bouteille_fraiche",
        };
        event.lines.push(ligne_grise(message(cle, vec![]), false));
    }
}

/// Une ligne d'infobulle grise, ou rouge pour une eau dangereuse : la couleur est celle du texte
/// (`u32::MAX` la garde), comme les lignes du carnet.
fn ligne_grise(texte: Text, rouge: bool) -> (Text, u32) {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(if rouge { "red" } else { "gray" }.into());
    (texte.with_style(style), u32::MAX)
}

// ---------------------------------------------------------------- filtre à charbon

/// La partie du filtre : clic droit, l'eau de l'autre main devient potable.
pub struct FiltreObjet;

/// Ce que le filtre ferait de l'objet de l'autre main : l'objet filtré et le nombre d'eaux.
fn filtrage(host: &dyn Host, autre_main: &ItemStack) -> Result<(ItemStack, u32), &'static str> {
    if est_bouteille_d_eau(host, autre_main) {
        if autre_main.count() > 1 {
            return Err("filtre_une_bouteille");
        }
        let p = provenance_notee(autre_main).unwrap_or(Provenance::Inconnue);
        let pure = eau::filtrer(p)?;
        return marquee(autre_main, pure).map(|s| (s, 1)).ok_or("filtre_rien");
    }
    match gourde_lue(host, autre_main) {
        Some(g) if autre_main.count() > 1 => Err(if g.est_vide() { "filtre_autre_main" } else { "gourde_pile" }),
        Some(g) => {
            let p = g.eau().ok_or("filtre_autre_main")?;
            let pure = eau::filtrer(p)?;
            let g = Gourde { contenu: Some(Contenu::Eau(pure)), ..g };
            avec(autre_main, g, None).map(|s| (s, g.gorgees as u32)).ok_or("filtre_rien")
        }
        None => Err("filtre_autre_main"),
    }
}

/// Clé et arguments du message quand le filtre n'a plus assez d'usages (0, 1 ou plusieurs, F2-m1 / E2-m2).
fn cle_et_args_filtre_use(restant: u32) -> (&'static str, Vec<Text>) {
    match restant {
        0 => ("filtre_use_0", vec![]),
        1 => ("filtre_use_1", vec![]),
        n => ("filtre_use", vec![Text::literal(n.to_string())]),
    }
}

#[mod_api::horizon_part]
impl mod_api::ItemPart for FiltreObjet {
    fn use_item(&self, host: HostSide, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        if !module_actif() {
            return None;
        }
        let HostSide::Server(h) = host else {
            return Some(InteractionResult::Success);
        };
        let player = h.player(event.player)?;
        // Un spectateur ne filtre rien ; deux clics rapprochés ne filtrent qu'une fois (P5-B-m4).
        if player.is_spectator(h).unwrap_or(false)
            || !crate::jeu::contenu::accepte(
                &mut etat::verrou(&DERNIERS_GESTES),
                player.uuid(),
                etat::game_time(),
                ECART_GESTES,
            )
        {
            return Some(InteractionResult::Fail);
        }
        let vivant = LivingRef::new(player.entity());
        let resultat = match vivant.hand_item(h, autre(event.hand)) {
            Some(autre_main) => filtrage(h, &autre_main),
            None => Err("filtre_autre_main"),
        };
        match resultat {
            Ok((filtree, eaux)) => {
                let restant = USAGES_FILTRE.saturating_sub(event.stack.damage());
                if eaux > restant {
                    let (cle, args) = cle_et_args_filtre_use(restant);
                    dire(h, player, cle, args);
                    return Some(InteractionResult::Fail);
                }
                let _ = vivant.set_hand_item(h, autre(event.hand), Some(filtree));
                // En créatif, le filtre ne s'use pas (P5-B-m2).
                if !creatif(h, player) {
                    let filtre = crate::jeu::contenu::user_de(event.stack.clone(), eaux, USAGES_FILTRE);
                    if filtre.is_none() {
                        son(h, player, "minecraft:entity.item.break");
                    }
                    let _ = vivant.set_hand_item(h, event.hand, filtre);
                }
                son(h, player, "minecraft:item.bottle.fill");
                dire(h, player, "filtre_ok", vec![]);
                Some(InteractionResult::Success)
            }
            Err(cle) => {
                dire(h, player, cle, vec![]);
                Some(InteractionResult::Fail)
            }
        }
    }
}

// ---------------------------------------------------------------- recettes du feu

/// Un compound de textes en JSON, pour les recettes.
fn json_de(c: &Compound) -> String {
    let mut paires: Vec<String> = c
        .iter()
        .filter_map(|(k, v)| match v {
            Tag::String(s) => Some(format!("{}:{}", json(&k.to_string_lossy()), json(&s.to_string_lossy()))),
            _ => None,
        })
        .collect();
    paires.sort();
    format!("{{{}}}", paires.join(","))
}

/// Les gourdes d'eau à faire bouillir sur un feu de camp, comme les bouteilles : une recette par
/// provenance et par nombre de gorgées (le résultat d'une recette est fixe : il garde ainsi ses
/// gorgées). Pas de four : il coupe le butin du serveur (revue du lot A1, J3).
pub fn recettes_du_feu() -> Vec<(String, Vec<u8>)> {
    let mut r = Vec::new();
    for (id, m) in [(CUIR, Modele::Cuir), (ISOTHERME, Modele::Isotherme)] {
        let court = id.rsplit(':').next().unwrap_or(id);
        for p in Provenance::TOUTES.into_iter().filter(|p| p.se_fait_bouillir()) {
            for n in 1..=m.capacite() {
                let avant = json_de(&donnees_de_gourde(Contenu::Eau(p), n));
                let apres = json_de(&donnees_de_gourde(Contenu::Eau(Provenance::Pure), n));
                let recette = crate::jeu::eau::recette_du_feu(
                    id,
                    &format!(r#"{{"minecraft:custom_data":{avant}}}"#),
                    &format!(r#"{{"id":{},"count":1,"components":{{"minecraft:custom_data":{apres}}}}}"#, json(id)),
                );
                r.push((format!("recipe/realistic_survival:{court}_bouillie_{}_{n}", p.code()), recette.into_bytes()));
            }
        }
    }
    r
}

/// Les gourdes vont sur le feu de camp, comme les bouteilles (`recipe_property_sets`).
pub const SUR_LE_FEU: [&str; 2] = [CUIR, ISOTHERME];

/// Le monde se ferme : plus de gestes en mémoire.
pub fn oublier_le_monde() {
    etat::verrou(&DERNIERS_GESTES).clear();
}

/// Le joueur part.
pub fn oublier(uuid: u128) {
    etat::verrou(&DERNIERS_GESTES).remove(&uuid);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_gourde_ne_prend_le_chaudron_que_pour_y_puiser() {
        let vide = Gourde::vide(Modele::Cuir);
        let lac = Gourde::lue(Modele::Cuir, Some(Contenu::Eau(Provenance::Lac)), 1);
        let pleine = Gourde::lue(Modele::Cuir, Some(Contenu::Eau(Provenance::Lac)), 3);
        let tisane = Gourde::lue(Modele::Isotherme, Some(Contenu::Tisane), 1);
        let debout = Situation::default();
        assert!(puiserait(vide, debout));
        assert!(puiserait(lac, debout));
        // Revue de la passe 5 : une gourde pleine se boit, une tisane ne se mêle pas à l'eau.
        assert!(!puiserait(pleine, debout));
        assert!(!puiserait(tisane, debout));
        // Accroupi, une bouteille dans l'autre main : elle se verse dans la gourde.
        let verse = Situation { accroupi: true, bouteille_dans_l_autre_main: true, ..debout };
        assert!(!puiserait(vide, verse));
        // Accroupi, le regard en l'air : la gourde d'eau s'asperge.
        assert!(!puiserait(lac, Situation { accroupi: true, regard_y: 0.9, ..debout }));
        assert!(!puiserait(vide, Situation { pile: true, ..debout }));
    }

    #[test]
    fn chaque_gourde_d_eau_a_sa_recette_du_feu_qui_garde_ses_gorgees() {
        let r = recettes_du_feu();
        // 5 provenances à faire bouillir, 3 gorgées pour le cuir, 5 pour l'isotherme
        assert_eq!(r.len(), 5 * 3 + 5 * 5);
        let (nom, octets) = r.iter().find(|(n, _)| n.ends_with("leather_canteen_bouillie_lac_2")).unwrap();
        let t = std::str::from_utf8(octets).unwrap();
        assert!(t.contains(r#""realistic_survival:eau":"lac","realistic_survival:gorgees":"2""#), "{nom}");
        assert!(t.contains(r#""realistic_survival:eau":"pure","realistic_survival:gorgees":"2""#), "{nom}");
        assert!(!t.contains("smelting"));
        assert_eq!(t.matches('{').count(), t.matches('}').count());
        assert!(!r.iter().any(|(n, _)| n.contains("_mer_") || n.contains("_pure_")));
    }

    #[test]
    fn les_donnees_ecrites_dans_la_gourde_sont_celles_que_le_feu_reconnait() {
        // `avec` écrit `donnees_de_gourde` ; la recette lit le même compound (revue F7).
        for (id, m) in [(CUIR, Modele::Cuir), (ISOTHERME, Modele::Isotherme)] {
            let court = id.rsplit(':').next().unwrap();
            let r = recettes_du_feu();
            for n in 1..=m.capacite() {
                let d = json_de(&donnees_de_gourde(Contenu::Eau(Provenance::Marais), n));
                let (_, octets) =
                    r.iter().find(|(nom, _)| nom.ends_with(&format!("{court}_bouillie_marais_{n}"))).unwrap();
                let t = std::str::from_utf8(octets).unwrap();
                assert!(t.contains(&format!(r#""components":{{"minecraft:custom_data":{d}}}"#)), "{t}");
            }
        }
        // les gorgées sont un texte : la recette ne dépend pas du type de nombre
        let d = donnees_de_gourde(Contenu::Tisane, 4);
        assert_eq!(json_de(&d), r#"{"realistic_survival:eau":"tisane","realistic_survival:gorgees":"4"}"#);
    }

    #[test]
    fn l_infobulle_dit_le_contenu_et_les_gorgees() {
        let g = Gourde::vide(Modele::Cuir).verser(Contenu::Eau(Provenance::Marais), 3).unwrap();
        let l = lignes_gourde(g, None);
        assert!(l[0].1, "l'eau de marais est en rouge");
        assert_eq!(l.len(), 3);
        let t = Gourde::vide(Modele::Isotherme).verser(Contenu::Tisane, 1).unwrap();
        assert_eq!(lignes_gourde(t, Some(0)).len(), 4);
        assert_eq!(couleur(Contenu::Eau(Provenance::Pure)), 0x55AAFF);
        assert_ne!(couleur(Contenu::Eau(Provenance::Lac)), couleur(Contenu::Eau(Provenance::Pure)));
    }

    #[test]
    fn le_message_de_filtre_use_s_accorde_en_fr_et_en() {
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let msg = |n: u32| {
            let (cle, args) = cle_et_args_filtre_use(n);
            message(cle, args)
        };
        assert_eq!(
            rendre(&msg(0), &fr),
            "Le filtre est trop usé pour toute cette eau : il ne lui reste plus d'usage."
        );
        assert_eq!(
            rendre(&msg(0), &en),
            "The filter is too worn for that much water: 0 uses left."
        );
        assert_eq!(
            rendre(&msg(1), &fr),
            "Le filtre est trop usé pour toute cette eau : il ne lui reste qu'une eau."
        );
        assert_eq!(
            rendre(&msg(1), &en),
            "The filter is too worn for that much water: only 1 use left."
        );
        assert_eq!(
            rendre(&msg(3), &fr),
            "Le filtre est trop usé pour toute cette eau : il ne lui reste que 3 eaux."
        );
        assert_eq!(
            rendre(&msg(3), &en),
            "The filter is too worn for that much water: only 3 uses left."
        );
    }
}
