//! Le carnet de survie dans l'inventaire du joueur (`scene_inventaire` de `hud.py`) : un bouton à
//! côté de celui du livre de recettes, une page de 147 × 166 à droite de l'inventaire, qui se décale
//! de 77 px vers la gauche (`screen_room`), un onglet par module actif sur le bord droit, et
//! l'inventaire du jeu passé dans le même sombre. Le carnet et le livre de recettes s'excluent.
//!
//! Rien de tout cela tant que le serveur n'a pas envoyé l'état du mod (`VueClient::pret`) ou
//! qu'aucun module du carnet n'est actif : l'inventaire reste celui du jeu.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use mod_api::{
    ClientHost, DrawContext, GuiDraw, GuiEntity, GuiEntityLook, GuiEntityView, ScreenView, Text,
};

use mod_api::text::TextStyle;

use super::dessin::{self, creux, rect, sprite, texte};
use super::glyphes::{self as g, Glyphe};
use super::places::{self, Danger, Marque, dans};
use super::textes::{self, Bloc, Onglet, Page};
use super::{elements, horloge};
use crate::domaine::reglages::Reglages;
use crate::jeu::etat::{self, MOD_ID, VueClient};
use crate::jeu::langue::Langue;

/// Place demandée à droite de l'inventaire : le jeu décale la fenêtre de la moitié, 77 px.
pub const PLACE: f32 = 154.0;
pub const PAGE_L: f32 = 147.0;
pub const PAGE_H: f32 = 166.0;
/// Largeur utile d'une ligne de la page.
pub const LIGNE_L: f32 = 133.0;
/// L'inventaire du joueur : sa fenêtre et ses cases (`InventoryMenu` : résultat et grille de
/// fabrication, armure, 27 cases, barre d'objets, main secondaire).
pub const INVENTAIRE_L: f32 = 176.0;
pub const INVENTAIRE_H: f32 = 166.0;
pub const CASES_INVENTAIRE: usize = 46;
/// Bord droit des onglets, depuis le bord gauche de l'inventaire.
pub const DROITE_CARNET: f32 = INVENTAIRE_L + 2.0 + PAGE_L - 6.0 + 33.0;
/// Les effets de potion se rangent à `leftPos + imageWidth + 2` : on les pousse après les onglets.
pub const DECALAGE_EFFETS: i32 = (DROITE_CARNET - INVENTAIRE_L) as i32;
/// Largeur d'un effet de potion en compact, en entier (vanilla).
const EFFET_COMPACT_L: i32 = 32;
const EFFET_L: i32 = 120;
/// Couleur des notes grises du bas de page.
const GRIS: u32 = 0x9AA3AB;

static OUVERT: AtomicBool = AtomicBool::new(false);
/// L'onglet ouvert (`Onglet::index`).
static ONGLET: AtomicU8 = AtomicU8::new(0);
/// Le livre de recettes s'est dessiné pendant l'image en cours, puis pendant la dernière.
static LIVRE_CE_CADRE: AtomicBool = AtomicBool::new(false);
static LIVRE_OUVERT: AtomicBool = AtomicBool::new(false);
/// Le jeu a dit où sont les cases à cette image (`slot_boxes`, lu une fois par image dans `fond`) :
/// faux quand le livre de recettes couvre la fenêtre d'un écran étroit.
static CASES_VISIBLES: AtomicBool = AtomicBool::new(false);
/// Les boutons de souris dont le carnet a arrêté la pression : il arrête aussi leur relâchement.
static PRESSES: AtomicU8 = AtomicU8::new(0);
/// Largeur de l'interface (pixels d'interface, bits d'un `f32`), relevée à chaque dessin.
static LARGEUR: AtomicU32 = AtomicU32::new(0);
/// Les effets de potion n'ont pas la place à droite du carnet : cette image, la dernière.
static EFFETS_CE_CADRE: AtomicBool = AtomicBool::new(false);
static EFFETS_CACHES: AtomicBool = AtomicBool::new(false);

// ---------------------------------------------------------------- places (pures)

/// Le bouton du carnet, à droite de celui du livre de recettes (`[x, y, w, h]`).
pub fn bouton(ix: f32, iy: f32) -> [f32; 4] {
    [ix + 126.0, iy + 61.0, 20.0, 18.0]
}

/// Le bouton du livre de recettes du jeu (`InventoryScreen` : `leftPos + 104`, `height / 2 - 22`).
pub fn bouton_livre(ix: f32, iy: f32) -> [f32; 4] {
    [ix + 104.0, iy + 61.0, 20.0, 18.0]
}

/// La page, collée à l'inventaire (2 px d'écart).
pub fn page(ix: f32, iy: f32) -> [f32; 4] {
    [ix + INVENTAIRE_L + 2.0, iy, PAGE_L, PAGE_H]
}

/// Un onglet sur le bord droit de la page, à la place `k` ; l'onglet ouvert est plus large et fait
/// corps avec elle.
pub fn onglet(ix: f32, iy: f32, k: usize, actif: bool) -> [f32; 4] {
    let p = page(ix, iy);
    let (tx, ty) = (p[0] + p[2] - 6.0, iy + 6.0 + k as f32 * 27.0);
    if actif { [tx, ty, 33.0, 25.0] } else { [tx + 4.0, ty, 26.0, 25.0] }
}

/// Le carnet tient-il sur un écran de `gw` pixels d'interface ? La fenêtre, décalée de la moitié
/// de la place, et les onglets doivent tenir entre les deux bords.
pub fn tient(gw: f32) -> bool {
    let ix = ((gw - INVENTAIRE_L) / 2.0).floor() - (PLACE / 2.0).floor();
    gw > 0.0 && ix >= 0.0 && ix + DROITE_CARNET <= gw
}

/// Ce qu'une pression de souris fait sur l'inventaire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clic {
    /// Ouvre ou ferme le carnet ; la pression s'arrête là.
    Basculer,
    /// Le livre de recettes est ouvert, ou le carnet ne tient pas : le bouton ne répond pas (la
    /// pression s'arrête).
    Refuse,
    /// L'onglet à la place `k`.
    Onglet(usize),
    /// Sur la page : rien, mais la pression ne doit pas lâcher un objet hors de la fenêtre.
    Page,
    /// Le livre de recettes s'ouvre : le carnet se ferme, la pression continue jusqu'au jeu.
    FermerPourLeLivre,
    Rien,
}

/// `onglets` : combien d'onglets sont montrés ; `actif` : la place de l'onglet ouvert.
pub fn clic(ix: f32, iy: f32, souris: [f32; 2], ouvert: bool, refus: bool, onglets: usize, actif: usize) -> Clic {
    if dans(bouton(ix, iy), souris) {
        return if refus { Clic::Refuse } else { Clic::Basculer };
    }
    if !ouvert {
        return Clic::Rien;
    }
    if dans(bouton_livre(ix, iy), souris) {
        return Clic::FermerPourLeLivre;
    }
    for k in 0..onglets {
        if dans(onglet(ix, iy, k, k == actif), souris) {
            return Clic::Onglet(k);
        }
    }
    if dans(page(ix, iy), souris) { Clic::Page } else { Clic::Rien }
}

/// L'inventaire du joueur lui-même : l'écran `inventory` sans menu du serveur ni titre (un coffre,
/// un poste ou la fenêtre d'un autre mod en ont, ou n'ont pas sa taille ou ses cases).
pub fn est_inventaire(id: &str, menu: Option<&str>, titre: bool, rect: [f32; 4], cases: usize) -> bool {
    id == "inventory"
        && menu.is_none()
        && !titre
        && rect[2] == INVENTAIRE_L
        && rect[3] == INVENTAIRE_H
        && cases == CASES_INVENTAIRE
}

fn inventaire(s: &ScreenView<'_>) -> bool {
    est_inventaire(s.id, s.menu, s.title.is_some(), s.rect, s.slots)
}

/// Le carnet a quelque chose à montrer : l'état du mod est arrivé et un de ses modules est actif.
fn disponible(r: &Reglages) -> bool {
    !Onglet::actifs(r).is_empty() && etat::vue_client().pret
}

fn ouvert() -> bool {
    OUVERT.load(Ordering::Relaxed)
}

fn largeur() -> f32 {
    f32::from_bits(LARGEUR.load(Ordering::Relaxed))
}

/// Retient la largeur de l'interface (HUD et écrans ont la même).
pub fn retenir_largeur(gw: f32) {
    if gw.is_finite() {
        LARGEUR.store(gw.to_bits(), Ordering::Relaxed);
    }
}

/// L'onglet ouvert parmi ceux montrés, et sa place ; le premier si le sien n'est plus actif.
fn actif(onglets: &[Onglet]) -> (Onglet, usize) {
    let voulu = Onglet::depuis(ONGLET.load(Ordering::Relaxed));
    match onglets.iter().position(|o| *o == voulu) {
        Some(k) => (voulu, k),
        None => (onglets.first().copied().unwrap_or(Onglet::Corps), 0),
    }
}

// ---------------------------------------------------------------- hooks

/// `screen_room` : la place à droite, carnet ouvert (et qui tient).
pub fn place(s: &ScreenView<'_>, droite: &mut f32) {
    if inventaire(s)
        && ouvert()
        && !LIVRE_OUVERT.load(Ordering::Relaxed)
        && tient(largeur())
        && disponible(&etat::reglages())
    {
        *droite = droite.max(PLACE);
    }
}

/// `screen_render_background` : l'inventaire du jeu passe dans le sombre du carnet. Le fond du jeu
/// est déjà dessiné : on pose par-dessus le cadre sombre, les creux des cases (aux places que
/// donne le jeu) et le joueur, que le cadre recouvre. Les places des cases se lisent ici, une fois
/// par image.
pub fn fond(host: &dyn ClientHost, draw: &mut dyn DrawContext, s: &ScreenView<'_>) {
    retenir_largeur(draw.size()[0]);
    if !inventaire(s) {
        return;
    }
    let boites = host.screen_menu().and_then(|m| m.slot_boxes(host));
    CASES_VISIBLES.store(boites.is_some(), Ordering::Relaxed);
    // Livre de recettes étroit sur la fenêtre : le jeu ne dit pas où sont les cases.
    let Some(boites) = boites else {
        return;
    };
    if !disponible(&etat::reglages()) {
        return;
    }
    let [ix, iy, w, h] = s.rect;
    dessin::cadre_jeu(draw, ix, iy, w, h);
    creux(draw, ix + 25.0, iy + 7.0, 51.0, 72.0);
    for b in boites.into_iter().flatten() {
        creux(draw, b[0] - 1.0, b[1] - 1.0, b[2] + 2.0, b[3] + 2.0);
    }
    if let Some(joueur) = host.local_player() {
        let vue = GuiEntityView::new(
            [ix + 26.0, iy + 8.0, ix + 75.0, iy + 78.0],
            30.0,
            0.0625,
            GuiEntityLook::At(s.mouse),
        );
        let _ = draw.entity(&GuiEntity::existing(joueur.entity()), vue);
    }
}

/// Pourquoi le bouton ne répond pas, s'il ne répond pas : la clé du texte.
fn refus_du_bouton(livre: bool, gw: f32) -> Option<&'static str> {
    if livre {
        Some("carnet_refus_livre")
    } else if !tient(gw) {
        Some("carnet_refus_etroit")
    } else {
        None
    }
}

/// `screen_render_foreground` : le titre « Fabrication » en parchemin, le bouton du carnet, la page,
/// les infobulles du bouton et des onglets.
pub fn premier_plan(host: &dyn ClientHost, draw: &mut dyn DrawContext, s: &ScreenView<'_>) {
    let r = etat::reglages();
    if !inventaire(s) || !CASES_VISIBLES.load(Ordering::Relaxed) || !disponible(&r) {
        return;
    }
    let [ix, iy, _, _] = s.rect;
    let gw = draw.size()[0];
    // Le jeu écrit ce titre en gris foncé, illisible sur le sombre : on le récrit par-dessus.
    let mut style = TextStyle::default();
    style.color = Some("#F1E7D0".into());
    let titre = Text::translate("container.crafting", Vec::new()).with_style(style);
    let _ = draw.gui_paint(&[GuiDraw::Text {
        text: titre,
        x: (ix + 97.0) as i32,
        y: (iy + 6.0) as i32,
        color: dessin::argb(g::PARCHEMIN, 1.0),
        shadow: false,
    }]);
    let refus = refus_du_bouton(LIVRE_OUVERT.load(Ordering::Relaxed), gw);
    if refus.is_some() {
        OUVERT.store(false, Ordering::Relaxed);
    }
    let [bx, by, bw, bh] = bouton(ix, iy);
    dessin::cadre_jeu(draw, bx, by, bw, bh);
    if ouvert() {
        creux(draw, bx + 3.0, by + 2.0, 14.0, 14.0);
    }
    sprite(draw, g::THERMO, bx + 7.0, by + 5.0, &[]);
    if refus.is_some() {
        rect(draw, bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0, g::ARDOISE, 0.6);
    }
    let onglets = Onglet::actifs(&r);
    if ouvert() {
        let v = etat::vue_client();
        dessiner_page(host, draw, ix, iy, &v, &r, &onglets);
    }
    // Les infobulles en dernier, par-dessus la page, dans la langue du joueur.
    let info = if dans(bouton(ix, iy), s.mouse) {
        Some(refus.unwrap_or("carnet_titre"))
    } else if ouvert() {
        let (_, k_actif) = actif(&onglets);
        onglets
            .iter()
            .enumerate()
            .find(|(k, _)| dans(onglet(ix, iy, *k, *k == k_actif), s.mouse))
            .map(|(_, o)| o.cle())
    } else {
        None
    };
    if let Some(cle) = info {
        let t = crate::jeu::langue::client(host).texte(cle);
        let _ = draw.gui_tooltip(&[Text::literal(t)], s.mouse);
    }
}

/// `screen_mouse_button_pressed_pre` : vrai quand la pression s'arrête au carnet. Tout bouton de
/// la souris est arrêté sur le bouton, les onglets et la page ; seul le gauche agit.
pub fn presse(s: &ScreenView<'_>, bouton_souris: i32) -> bool {
    if !inventaire(s) || !CASES_VISIBLES.load(Ordering::Relaxed) {
        return false;
    }
    let r = etat::reglages();
    if !disponible(&r) {
        return false;
    }
    let onglets = Onglet::actifs(&r);
    let (_, k_actif) = actif(&onglets);
    let [ix, iy, _, _] = s.rect;
    let refus = refus_du_bouton(LIVRE_OUVERT.load(Ordering::Relaxed), largeur()).is_some();
    let gauche = bouton_souris == 0;
    let arretee = match clic(ix, iy, s.mouse, ouvert(), refus, onglets.len(), k_actif) {
        Clic::Basculer => {
            if gauche {
                OUVERT.fetch_xor(true, Ordering::Relaxed);
            }
            true
        }
        Clic::Refuse | Clic::Page => true,
        Clic::Onglet(k) => {
            if gauche && let Some(o) = onglets.get(k) {
                ONGLET.store(o.index() as u8, Ordering::Relaxed);
            }
            true
        }
        Clic::FermerPourLeLivre => {
            if gauche {
                OUVERT.store(false, Ordering::Relaxed);
            }
            false
        }
        Clic::Rien => false,
    };
    if arretee && (0..8).contains(&bouton_souris) {
        PRESSES.fetch_or(1 << bouton_souris, Ordering::Relaxed);
    }
    arretee
}

/// `screen_mouse_button_released_pre` : le relâchement d'une pression arrêtée s'arrête aussi
/// (sinon le jeu lâcherait l'objet tenu hors de la fenêtre).
pub fn relache(bouton_souris: i32) -> bool {
    if !(0..8).contains(&bouton_souris) {
        return false;
    }
    let bit = 1u8 << bouton_souris;
    PRESSES.fetch_and(!bit, Ordering::Relaxed) & bit != 0
}

/// `screen_render_inventory_mob_effects` : carnet ouvert, les effets de potion passent à droite des
/// onglets s'il y a la place (en compact sous 120 px), sinon ils ne se dessinent pas et la page le
/// dit. Vrai : ne rien dessiner.
pub fn effets(s: &ScreenView<'_>, place_dispo: i32, compact: &mut bool, decalage: &mut i32) -> bool {
    if !inventaire(s) || !ouvert() || !disponible(&etat::reglages()) {
        return false;
    }
    let reste = place_dispo - DECALAGE_EFFETS;
    if reste >= EFFET_COMPACT_L {
        *decalage += DECALAGE_EFFETS;
        *compact = *compact || reste < EFFET_L;
        false
    } else {
        EFFETS_CE_CADRE.store(true, Ordering::Relaxed);
        true
    }
}

/// `recipe_book_render` : le livre est ouvert pendant cette image.
pub fn livre_dessine() {
    LIVRE_CE_CADRE.store(true, Ordering::Relaxed);
}

/// `screen_render_post` : fin de l'image. Le livre ouvert ferme le carnet. Les marques de l'image
/// se remettent à zéro sur tout écran : un livre dessiné ailleurs ne compte pas pour l'inventaire.
pub fn fin_d_image(s: &ScreenView<'_>) {
    let livre = LIVRE_CE_CADRE.swap(false, Ordering::Relaxed);
    let effets = EFFETS_CE_CADRE.swap(false, Ordering::Relaxed);
    if !inventaire(s) {
        return;
    }
    LIVRE_OUVERT.store(livre, Ordering::Relaxed);
    EFFETS_CACHES.store(effets, Ordering::Relaxed);
    if livre {
        OUVERT.store(false, Ordering::Relaxed);
    }
}

/// `screen_exclusion_areas` : la page et ses onglets, pour les visionneuses de recettes.
pub fn exclusions(s: &ScreenView<'_>, zones: &mut Vec<[f32; 4]>) {
    if !inventaire(s) || !ouvert() || !disponible(&etat::reglages()) {
        return;
    }
    let [ix, iy, _, _] = s.rect;
    let p = page(ix, iy);
    let o = onglet(ix, iy, 0, true);
    zones.push([p[0], p[1], o[0] + o[2] - p[0], p[3]]);
}

/// La partie d'un aliment, sous son nom : ce qu'il rapporterait maintenant dans chaque groupe
/// (répétitions comprises, `nutrition::apport_effectif`).
pub fn infobulle(r: &Reglages, v: &VueClient, id: &str, lignes: &mut Vec<(Text, u32)>) {
    if !r.modules.nutrition || !v.pret {
        return;
    }
    let Some(apport) = crate::domaine::nutrition::apport_effectif(&v.etat.nutrition, id) else {
        return;
    };
    let insert = 1.min(lignes.len());
    for (k, l) in textes::lignes_apport(apport).into_iter().enumerate() {
        let mut style = TextStyle::default();
        style.color = Some("gray".into());
        lignes.insert(insert + k, (l.with_style(style), u32::MAX));
    }
}

/// Une ligne grise sous le nom d'un objet du mod (`contenu::infobulle`).
pub fn infobulle_objet(ligne: Option<Text>, lignes: &mut Vec<(Text, u32)>) {
    let Some(ligne) = ligne else {
        return;
    };
    let mut style = TextStyle::default();
    style.color = Some("gray".into());
    lignes.insert(1.min(lignes.len()), (ligne.with_style(style), u32::MAX));
}

/// Le joueur quitte le monde : le carnet se referme.
pub fn oublier() {
    OUVERT.store(false, Ordering::Relaxed);
    LIVRE_OUVERT.store(false, Ordering::Relaxed);
    LIVRE_CE_CADRE.store(false, Ordering::Relaxed);
    CASES_VISIBLES.store(false, Ordering::Relaxed);
    PRESSES.store(0, Ordering::Relaxed);
    EFFETS_CE_CADRE.store(false, Ordering::Relaxed);
    EFFETS_CACHES.store(false, Ordering::Relaxed);
}

// ---------------------------------------------------------------- mise en page (pure)

/// Une ligne posée sur la page.
#[derive(Clone, Debug, PartialEq)]
pub enum Trace {
    Texte { y: f32, texte: String, gras: bool },
    Glyphe { y: f32, glyphe: Glyphe, texte: String },
    Fleche { y: f32 },
}

impl Trace {
    /// Le bas de la ligne : 9 px de police, 10 px d'un glyphe dans son creux.
    pub fn bas(&self) -> f32 {
        match self {
            Trace::Texte { y, .. } => y + 9.0,
            Trace::Glyphe { y, .. } => y + 9.0,
            Trace::Fleche { y } => y + 7.0,
        }
    }
}

/// Écart entre l'état, les règles et les actions.
const ECART_SECTIONS: f32 = 2.0;

fn lignes_du_bloc(b: &Bloc, mesure: &dyn Fn(&str, bool) -> f32) -> Vec<String> {
    match b {
        Bloc::Texte(t) => places::couper(t, LIGNE_L, |s| mesure(s, false)),
        Bloc::Action(t) => places::couper(t, LIGNE_L - 7.0, |s| mesure(s, true)),
        Bloc::Glyphes(_) | Bloc::Espace(_) => Vec::new(),
    }
}

fn hauteur_du_bloc(b: &Bloc, mesure: &dyn Fn(&str, bool) -> f32) -> f32 {
    match b {
        Bloc::Texte(_) | Bloc::Action(_) => 10.0 * lignes_du_bloc(b, mesure).len() as f32,
        Bloc::Glyphes(l) => 11.0 * l.len() as f32,
        Bloc::Espace(e) => *e,
    }
}

fn hauteur(sections: &[&[Bloc]], mesure: &dyn Fn(&str, bool) -> f32) -> f32 {
    let pleines: Vec<_> = sections.iter().filter(|s| !s.is_empty()).collect();
    let ecarts = pleines.len().saturating_sub(1) as f32 * ECART_SECTIONS;
    ecarts + pleines.iter().flat_map(|s| s.iter()).map(|b| hauteur_du_bloc(b, mesure)).sum::<f32>()
}

/// Pose la page entre `y0` et `y_max` : l'état, les règles générales, puis les actions. Tant que
/// tout ne tient pas, les règles générales partent depuis la fin, puis l'état ; les actions restent.
pub fn disposer(page: &Page, y0: f32, y_max: f32, mesure: &dyn Fn(&str, bool) -> f32) -> Vec<Trace> {
    let mut blocs = page.blocs.clone();
    let mut regles = page.regles.clone();
    let actions: Vec<Bloc> = page.actions.iter().map(|a| Bloc::Action(a.clone())).collect();
    let dispo = y_max - y0;
    while hauteur(&[&blocs, &regles, &actions], mesure) > dispo && !regles.is_empty() {
        regles.pop();
    }
    while hauteur(&[&blocs, &regles, &actions], mesure) > dispo && !blocs.is_empty() {
        blocs.pop();
    }
    let mut traces = Vec::new();
    let mut y = y0;
    let mut premiere = true;
    for section in [&blocs, &regles, &actions] {
        if section.is_empty() {
            continue;
        }
        if !premiere {
            y += ECART_SECTIONS;
        }
        premiere = false;
        for b in section.iter() {
            match b {
                Bloc::Texte(_) => {
                    for l in lignes_du_bloc(b, mesure) {
                        traces.push(Trace::Texte { y, texte: l, gras: false });
                        y += 10.0;
                    }
                }
                Bloc::Glyphes(liste) => {
                    for (gl, t) in liste {
                        traces.push(Trace::Glyphe { y, glyphe: gl, texte: t.clone() });
                        y += 11.0;
                    }
                }
                Bloc::Espace(e) => y += e,
                Bloc::Action(_) => {
                    traces.push(Trace::Fleche { y });
                    for l in lignes_du_bloc(b, mesure) {
                        traces.push(Trace::Texte { y, texte: l, gras: true });
                        y += 10.0;
                    }
                }
            }
        }
    }
    traces
}

// ---------------------------------------------------------------- page

fn onglet_jeu(draw: &mut dyn DrawContext, ix: f32, iy: f32, o: Onglet, k: usize, actif: bool) {
    let [x, y, w, h] = onglet(ix, iy, k, actif);
    dessin::cadre_jeu(draw, x, y, w, h);
    let zone = if actif {
        // L'onglet ouvert fait corps avec la page : pas de bord entre eux.
        rect(draw, x, y + 3.0, 8.0, 19.0, g::ARDOISE, 1.0);
        [x + 8.0, y + 3.0, w - 11.0, h - 6.0]
    } else {
        [x + 3.0, y + 3.0, w - 6.0, h - 6.0]
    };
    // Glyphes à l'échelle 2 : lisibles d'un coup d'œil.
    dessin::glyphe_centre_echelle(draw, o.glyphe(), zone, 2.0);
}

/// Le nom d'une touche simple (« key.keyboard.h » → « H ») ; `None` pour une autre, que le jeu nomme.
fn nom_simple(cle: &str) -> Option<String> {
    let nom = cle.strip_prefix("key.keyboard.")?;
    (nom.chars().count() <= 3 && !nom.contains('.')).then(|| nom.to_uppercase())
}

/// Les notes grises du bas de page, de la plus utile à la moins utile, chacune en ses lignes.
fn lignes_notes(host: &dyn ClientHost, draw: &dyn DrawContext, l: &Langue) -> Vec<Vec<Text>> {
    let couper = |t: &str| -> Vec<Text> {
        places::couper(t, LIGNE_L, |s| dessin::largeur(draw, s, false)).into_iter().map(Text::literal).collect()
    };
    let mut notes = Vec::new();
    if EFFETS_CACHES.load(Ordering::Relaxed) {
        notes.push(couper(&l.texte("carnet_effets_caches")));
    }
    let cle = host
        .mod_key(MOD_ID, super::TOUCHE_DETAIL)
        .map(|(k, _)| k)
        .unwrap_or_else(|| super::TOUCHE_DETAIL_DEFAUT.into());
    notes.push(match nom_simple(&cle) {
        Some(nom) => couper(&l.remplir("carnet_touche", &[&nom])),
        // Le jeu traduit le nom de la touche (« Maj gauche », « Bouton 4 ») : une ligne.
        None => vec![crate::jeu::eau::message("carnet_touche_courte", vec![Text::translate(cle, Vec::new())])],
    });
    notes
}

/// Combien de notes (de `lignes`, leurs nombres de lignes) garder pour que les actions, qui
/// commencent au plus haut à `y0` et prennent `h_actions`, tiennent au-dessus d'elles (`bas` : bas
/// de la page) : les notes cèdent la place depuis la dernière.
pub fn notes_gardees(lignes: &[usize], y0: f32, bas: f32, h_actions: f32) -> usize {
    let mut n = lignes.len();
    while n > 0 {
        let haut = bas - 10.0 * lignes[..n].iter().sum::<usize>() as f32;
        if y0 + h_actions <= haut - 2.0 {
            break;
        }
        n -= 1;
    }
    n
}

/// La hauteur des actions seules, l'écart compris.
pub fn hauteur_actions(page: &Page, mesure: &dyn Fn(&str, bool) -> f32) -> f32 {
    let actions: Vec<Bloc> = page.actions.iter().map(|a| Bloc::Action(a.clone())).collect();
    hauteur(&[&actions], mesure)
}

/// Dessine les notes au bas de la page ; rend l'ordonnée de la première.
fn dessiner_notes(draw: &mut dyn DrawContext, notes: Vec<Vec<Text>>, x: f32, bas: f32) -> f32 {
    let lignes: Vec<Text> = notes.into_iter().flatten().collect();
    let haut = bas - 10.0 * lignes.len() as f32;
    let lot: Vec<GuiDraw> = lignes
        .into_iter()
        .enumerate()
        .map(|(k, l)| GuiDraw::Text {
            text: l,
            x: x as i32,
            y: (haut + 10.0 * k as f32) as i32,
            color: dessin::argb(GRIS, 1.0),
            shadow: true,
        })
        .collect();
    let _ = draw.gui_paint(&lot);
    haut
}

fn dessiner_page(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ix: f32,
    iy: f32,
    v: &VueClient,
    r: &Reglages,
    onglets: &[Onglet],
) {
    let e = &v.etat;
    // Les en-têtes, le ciel et le vent dans la langue du joueur (revue E12).
    let l = crate::jeu::langue::client(host);
    let (actif, k_actif) = actif(onglets);
    for (k, o) in onglets.iter().enumerate() {
        if k != k_actif {
            onglet_jeu(draw, ix, iy, *o, k, false);
        }
    }
    let [px, py, pw, ph] = page(ix, iy);
    dessin::cadre_jeu(draw, px, py, pw, ph);
    onglet_jeu(draw, ix, iy, actif, k_actif, true);
    let clip = draw.push_clip([px, py, pw, ph]).is_ok();
    let x = px + 8.0;
    let mut y = py + 6.0;
    texte(draw, &actif.titre(&l), x, y, g::PARCHEMIN, true, true);
    y += 12.0;
    let day_time = super::jour_client(host);
    let mut page = match actif {
        Onglet::Corps => {
            let etat_corps = e.etat_corps(r);
            let danger = places::danger(etat_corps);
            creux(draw, x - 1.0, y - 1.0, pw - 14.0, 20.0);
            let mut tx = x + 2.0;
            if let Some(d) = danger {
                sprite(draw, if d == Danger::Froid { g::FLOCON } else { g::FLAMME }, tx, y + 1.0, &[]);
                tx += 10.0;
            }
            let couleur = match danger {
                Some(Danger::Froid) => g::GIVRE,
                Some(Danger::Chaud) => g::BRAISE_CLAIRE,
                None => g::PARCHEMIN,
            };
            // Le chiffre en gras, l'état en normal ; un état trop long pour la ligne passe dessous.
            let (chiffre, nom) = textes::entete_corps(e, r, &l);
            texte(draw, &chiffre, tx, y + 1.0, couleur, true, true);
            let suite = format!(" · {nom}");
            let lx = tx + dessin::largeur(draw, &chiffre, true);
            let tient_ligne = lx + dessin::largeur(draw, &suite, false) <= x + LIGNE_L;
            if tient_ligne {
                texte(draw, &suite, lx, y + 1.0, couleur, false, true);
            }
            let lj = pw - 22.0;
            let gx = x + 3.0;
            let lot: Vec<_> = g::JAUGE
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    let x0 = (k as f32 * lj / 8.0).round();
                    let x1 = ((k + 1) as f32 * lj / 8.0).round();
                    dessin::plein(gx + x0, y + 12.0, x1 - x0, 3.0, dessin::argb(*c, 1.0))
                })
                .collect();
            dessin::peindre(draw, &lot);
            // L'aiguille sur son fond ardoise, comme au HUD.
            let p = places::position_jauge(e.t_corps, gx, lj - 1.0);
            rect(draw, p - 1.0, y + 9.0, 3.0, 9.0, g::ARDOISE, 1.0);
            rect(draw, p, y + 10.0, 1.0, 7.0, g::BLANC, 1.0);
            y += 23.0;
            let mut page = textes::page_corps(e, r, &l);
            if !tient_ligne {
                page.blocs.insert(0, Bloc::Texte(textes::majuscule(&nom)));
            }
            page
        }
        Onglet::Eau => {
            creux(draw, x - 1.0, y - 1.0, pw - 14.0, 12.0);
            elements::gouttes(draw, x + 81.0, y, e.soif.niveau, horloge::secousse());
            texte(draw, &textes::eau_sur_20(e, &l), x + 86.0, y + 1.0, g::PARCHEMIN, true, true);
            y += 15.0;
            textes::page_eau(e, r, &l)
        }
        Onglet::Nutrition => {
            creux(draw, x - 1.0, y - 1.0, pw - 14.0, 42.0);
            for (k, v) in e.nutrition.jauges.into_iter().enumerate() {
                let yy = y + 1.0 + k as f32 * 10.0;
                sprite(draw, g::NUTRI[k], x + 2.0, yy, &[]);
                rect(draw, x + 12.0, yy + 2.0, 80.0, 3.0, g::NOIR, 0.5);
                let (plein, marque) = places::tige(v, 80.0, k);
                if marque != Marque::Pleine {
                    dessin::cadre(draw, [x + 12.0, yy + 1.0, 80.0, 5.0], g::PARCHEMIN, 1.0, 1.0);
                }
                if marque == Marque::Alerte {
                    sprite(draw, g::EXCL, x + 96.0, yy + 1.0, &[]);
                }
                rect(draw, x + 12.0, yy + 2.0, plein, 3.0, g::PARCHEMIN, 0.92);
                let pourcent = l.remplir("hud_pourcent", &[&l.nombre(v.clamp(0.0, 100.0), 0)]);
                texte(draw, &pourcent, x + 102.0, yy, g::PARCHEMIN, marque == Marque::Alerte, true);
            }
            y += 45.0;
            textes::page_nutrition(e, r, &l)
        }
        Onglet::Saison => {
            let d = crate::jeu::client::date_client(v, day_time);
            let ciel = super::ciel_du_moment(v, day_time);
            creux(draw, x - 1.0, y - 1.0, pw - 14.0, 24.0);
            let glyphe_ciel = ciel.map(|c| c.glyphe());
            elements::medaillon(draw, d.saison.index(), d.jour_saison, d.jours_par_saison, glyphe_ciel, x + 2.0, y + 2.0);
            let (date, reste) = textes::entete_saison(&d, &l);
            texte(draw, &date, x + 24.0, y + 1.0, g::PARCHEMIN, true, true);
            texte(draw, &reste, x + 24.0, y + 11.0, g::PARCHEMIN, false, true);
            y += 27.0;
            textes::page_saison(e, r, &d, ciel, &l)
        }
    };
    if page.blocs.is_empty() && page.regles.is_empty() && page.actions.is_empty() {
        page.blocs.push(Bloc::Texte(l.texte("carnet_rien")));
    }
    let bas = py + ph - 4.0;
    let mut notes = lignes_notes(host, draw, &l);
    let n_lignes: Vec<usize> = notes.iter().map(Vec::len).collect();
    let h_actions = hauteur_actions(&page, &super::mesureur(draw));
    notes.truncate(notes_gardees(&n_lignes, y, bas, h_actions));
    let haut_notes = dessiner_notes(draw, notes, x, bas);
    let traces = disposer(&page, y, haut_notes - 2.0, &super::mesureur(draw));
    for t in traces {
        match t {
            Trace::Texte { y, texte: l, gras } => texte(draw, &l, if gras { x + 7.0 } else { x }, y, g::PARCHEMIN, gras, true),
            Trace::Glyphe { y, glyphe, texte: l } => {
                creux(draw, x, y - 1.0, 10.0, 10.0);
                dessin::glyphe_centre(draw, glyphe, x, y - 1.0, 10.0, 10.0);
                texte(draw, &l, x + 13.0, y, g::PARCHEMIN, false, true);
            }
            Trace::Fleche { y } => sprite(draw, g::FLECHE_ACTION, x, y, &[]),
        }
    }
    if clip {
        let _ = draw.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jeu::etat::EtatJoueur;

    // Maquette : inventaire à (155, 97) sur un écran de 640 × 360 (décalé de 77 px).
    const IX: f32 = 155.0;
    const IY: f32 = 97.0;

    fn mesure(t: &str, gras: bool) -> f32 {
        t.chars().count() as f32 * if gras { 6.5 } else { 5.5 }
    }

    #[test]
    fn la_place_decale_l_inventaire_de_77_px() {
        assert_eq!((PLACE / 2.0).floor(), 77.0);
        assert_eq!(((640.0 - 176.0) / 2.0f32).floor() - 77.0, IX);
    }

    #[test]
    fn la_page_et_les_onglets_sont_a_droite() {
        assert_eq!(page(IX, IY), [333.0, 97.0, 147.0, 166.0]);
        assert_eq!(onglet(IX, IY, 0, true), [474.0, 103.0, 33.0, 25.0]);
        assert_eq!(onglet(IX, IY, 3, false), [478.0, 184.0, 26.0, 25.0]);
        assert_eq!(bouton(IX, IY), [281.0, 158.0, 20.0, 18.0]);
        let o = onglet(IX, IY, 0, true);
        assert_eq!(IX + DROITE_CARNET, o[0] + o[2]);
    }

    #[test]
    fn le_carnet_ne_s_ouvre_que_s_il_tient() {
        assert!(tient(640.0) && tient(480.0) && tient(426.0));
        assert!(!tient(341.0) && !tient(320.0) && !tient(0.0));
    }

    #[test]
    fn un_clic_ouvre_change_d_onglet_ou_laisse_passer() {
        let b = [290.0, 165.0];
        assert_eq!(clic(IX, IY, b, false, false, 4, 0), Clic::Basculer);
        assert_eq!(clic(IX, IY, b, false, true, 4, 0), Clic::Refuse);
        assert_eq!(clic(IX, IY, [400.0, 150.0], false, false, 4, 0), Clic::Rien);
        assert_eq!(clic(IX, IY, [400.0, 150.0], true, false, 4, 0), Clic::Page);
        assert_eq!(clic(IX, IY, [490.0, 150.0], true, false, 4, 0), Clic::Onglet(1));
        // Deux onglets seulement : la troisième place n'est plus un onglet.
        assert_eq!(clic(IX, IY, [490.0, 165.0], true, false, 2, 0), Clic::Rien);
        assert_eq!(clic(IX, IY, [265.0, 165.0], true, false, 4, 0), Clic::FermerPourLeLivre);
        assert_eq!(clic(IX, IY, [265.0, 165.0], false, false, 4, 0), Clic::Rien);
        assert_eq!(clic(IX, IY, [10.0, 10.0], true, false, 4, 0), Clic::Rien);
    }

    #[test]
    fn le_relachement_suit_la_pression_arretee() {
        PRESSES.store(0, Ordering::Relaxed);
        PRESSES.fetch_or(1 << 1, Ordering::Relaxed);
        assert!(!relache(0));
        assert!(relache(1));
        assert!(!relache(1), "une seule fois");
        assert!(!relache(-1) && !relache(12));
    }

    #[test]
    fn seul_l_inventaire_du_joueur_est_reconnu() {
        let r = [232.0, 97.0, 176.0, 166.0];
        assert!(est_inventaire("inventory", None, false, r, 46));
        // Un coffre (menu du serveur), une fenêtre titrée, une autre taille, d'autres cases.
        assert!(!est_inventaire("inventory", Some("minecraft:generic_9x3"), false, r, 63));
        assert!(!est_inventaire("inventory", None, true, r, 46));
        assert!(!est_inventaire("inventory", None, false, [0.0, 0.0, 176.0, 222.0], 46));
        assert!(!est_inventaire("inventory", None, false, r, 40));
        assert!(!est_inventaire("creative", None, false, r, 46));
    }

    #[test]
    fn les_refus_et_les_notes_du_carnet_ont_leur_texte() {
        let (fr, en) = (crate::jeu::langue::essais::francais(), crate::jeu::langue::essais::anglais());
        assert_eq!(refus_du_bouton(true, 640.0), Some("carnet_refus_livre"));
        assert_eq!(refus_du_bouton(false, 320.0), Some("carnet_refus_etroit"));
        assert_eq!(refus_du_bouton(false, 640.0), None);
        assert_eq!(en.texte("carnet_refus_livre"), "Close the recipe book to open the notebook");
        assert_eq!(en.remplir("carnet_touche", &["H"]), "In game, hold H: details on screen");
        assert_eq!(fr.remplir("carnet_touche", &["H"]), "En jeu, tenez H\u{a0}: le détail sur l'écran");
        assert_eq!(en.texte("carnet_titre"), "Survival notebook");
        assert_eq!(en.texte("carnet_rien"), "Nothing to report.");
        // La touche que le jeu nomme passe par une clé que le jeu traduit.
        let t = crate::jeu::eau::message("carnet_touche_courte", vec![Text::literal("Left Shift")]);
        let rendu = crate::jeu::langue::essais::rendre(&t, &crate::jeu::langue::essais::table("en_us"));
        assert_eq!(rendu, "In game, hold Left Shift: details");
    }

    #[test]
    fn les_effets_passent_a_droite_ou_se_cachent() {
        assert_eq!(DECALAGE_EFFETS, 176);
        assert_eq!(nom_simple("key.keyboard.h").as_deref(), Some("H"));
        assert_eq!(nom_simple("key.keyboard.f6").as_deref(), Some("F6"));
        assert_eq!(nom_simple("key.keyboard.left.shift"), None);
        assert_eq!(nom_simple("key.mouse.4"), None);
    }

    /// La page posée comme `dessiner_page` la pose, avec des notes de `notes` lignes.
    fn bas_de_page(page: &Page, y_blocs: f32, notes: &[usize]) -> (Vec<Trace>, f32) {
        let bas = IY + PAGE_H - 4.0;
        let n = notes_gardees(notes, y_blocs, bas, hauteur_actions(page, &mesure));
        let haut_notes = bas - 10.0 * notes[..n].iter().sum::<usize>() as f32;
        (disposer(page, y_blocs, haut_notes - 2.0, &mesure), haut_notes - 2.0)
    }

    #[test]
    fn aucun_bloc_ne_sort_de_la_page() {
        let r = Reglages::default();
        // Tout va mal : frissons, fièvre, causes, soif, maladie, quatre carences.
        let mut e = EtatJoueur { t_corps: 36.0, t_amb: -5.0, vent: 50.0, mouillure: 0.6, ..EtatJoueur::default() };
        e.soif.niveau = 2.0;
        e.maladie.gravite = 60.0;
        e.nutrition.jauges = [5.0, 5.0, 5.0, 5.0];
        let d = crate::domaine::saisons::date(28 * 3 + 2, 0.5, 28);
        let fr = crate::jeu::langue::essais::francais();
        // Ordonnées des blocs sous l'en-tête de chaque page (`dessiner_page`).
        let pages = [
            (textes::page_corps(&e, &r, &fr), IY + 6.0 + 12.0 + 23.0),
            (textes::page_eau(&e, &r, &fr), IY + 6.0 + 12.0 + 15.0),
            (textes::page_nutrition(&e, &r, &fr), IY + 6.0 + 12.0 + 45.0),
            (textes::page_saison(&e, &r, &d, Some(places::CielVu::Neige), &fr), IY + 6.0 + 12.0 + 27.0),
        ];
        for notes in [&[2][..], &[2, 2][..]] {
            for (p, y0) in &pages {
                let (traces, y_max) = bas_de_page(p, *y0, notes);
                for t in &traces {
                    assert!(t.bas() <= y_max + 1.0, "{t:?} sous {y_max}");
                }
                // Toutes les actions sont là.
                let fleches = traces.iter().filter(|t| matches!(t, Trace::Fleche { .. })).count();
                assert_eq!(fleches, p.actions.len(), "{p:?}");
            }
        }
        // La nutrition a trois actions : les règles cèdent la place.
        let (traces, _) = bas_de_page(&pages[2].0, pages[2].1, &[2]);
        assert!(traces.iter().any(|t| matches!(t, Trace::Texte { texte, .. } if texte.starts_with("Mangez du pain"))));
        assert_eq!(traces.iter().filter(|t| matches!(t, Trace::Fleche { .. })).count(), 3);
        // Les notes cèdent leur place aux actions, pas l'inverse.
        assert_eq!(notes_gardees(&[2, 2], 100.0, 250.0, 40.0), 2);
        assert_eq!(notes_gardees(&[2, 2], 180.0, 250.0, 40.0), 1);
        assert_eq!(notes_gardees(&[2, 2], 230.0, 250.0, 40.0), 0);
    }
}
