//! Les blocs de réserve et d'élevage en jeu (lot E, 15/12/2026, revu après les trois revues ; cahier
//! §10 B et §10 C) : la meule, le tonneau, le séchoir, le râtelier et la litière. Les règles sont
//! dans `domaine::reserves` ; ici, les clics, le suivi, l'état visible et la sauvegarde.
//!
//! Le contenu d'un tonneau, d'un séchoir ou d'un râtelier, et la place de chaque litière, sont
//! suivis par niveau et gardés dans une pièce jointe du niveau (`etat::RESERVES`) : un chunk
//! déchargé garde ses réserves. La pièce jointe se lit et s'écrit au tic du niveau, le seul moment
//! où `Holder::Level` désigne sûrement ce niveau ; un clic change la table, qui est écrite au tic du
//! niveau qui suit, avant la sauvegarde de fin de tic (F9). Avant que la table soit relue, aucun
//! clic ne la change (F10).
//!
//! Un bloc suivi qui disparaît (cassé, explosion, commande) rend son contenu à sa place. Le tonneau
//! compte le temps en tics du calendrier (une nuit dormie compte, A6) ; le séchoir ne sèche que
//! chargé, par temps sec.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use mod_api::{Compound, Hand, Holder, Host, ItemStack, LevelRef, LivingRef, PlayerRef, ServerHost, SoundSource, Tag, Text};

use crate::domaine::conservation;
use crate::domaine::elevage::Fourrage;
use crate::domaine::reserves::{
    self, LAIT, Lieu, Ratelier, Rendu, Reserve, Sechoir, Tonneau, a_portee, chunk_de, dans_l_etable, moulu, mouille,
    source, source_de, va_au_ratelier,
};
use crate::domaine::saisons::Saison;
use crate::jeu::bouilloire::{etat_texte, poser};
use crate::jeu::eau::{dire, son};
use crate::jeu::etat::{MAX_RESERVES_LUES, RESERVES, ReservesSuivies, verrou};
use crate::jeu::fraicheur;
use crate::jeu::serveur::journal_une_fois;

pub const MEULE: &str = "realistic_survival:millstone";
pub const TONNEAU: &str = "realistic_survival:cask";
pub const SECHOIR: &str = "realistic_survival:drying_rack";
pub const RATELIER: &str = "realistic_survival:hay_rack";
pub const LITIERE: &str = "realistic_survival:bedding";
const SEL: &str = "realistic_survival:salt";
const SEAU: &str = "minecraft:bucket";

/// Les réserves suivies d'un niveau.
#[derive(Default)]
struct Niveau {
    blocs: HashMap<[i32; 3], Reserve>,
    /// Les positions suivies par chunk : le quota (S6) et les bêtes qui cherchent un râtelier ou une
    /// litière proche ne parcourent que les chunks voisins.
    chunks: HashMap<[i32; 2], Vec<[i32; 3]>>,
    /// La pièce jointe du niveau a été relue.
    charge: bool,
    /// La table a changé depuis la dernière écriture.
    change: bool,
    /// Entrées gardées sans être lues (format ancien, au-delà du plafond), réécrites telles quelles.
    illisibles: Vec<Tag>,
    /// Une table d'une version plus récente du mod : gardée entière, rien n'y change.
    inconnu: Option<Compound>,
}

impl Niveau {
    fn inserer(&mut self, pos: [i32; 3], r: Reserve) {
        if self.blocs.insert(pos, r).is_none() {
            self.chunks.entry(chunk_de(pos)).or_default().push(pos);
        }
    }

    fn oter(&mut self, pos: [i32; 3]) -> Option<Reserve> {
        let r = self.blocs.remove(&pos)?;
        let c = chunk_de(pos);
        if let Some(v) = self.chunks.get_mut(&c) {
            v.retain(|p| *p != pos);
            if v.is_empty() {
                self.chunks.remove(&c);
            }
        }
        Some(r)
    }

    /// Les réserves des chunks qui touchent le carré de `portee` blocs autour de `pos`.
    fn autour(&self, pos: [i32; 3], portee: i32) -> Vec<([i32; 3], Reserve)> {
        let c0 = chunk_de([pos[0].saturating_sub(portee), 0, pos[2].saturating_sub(portee)]);
        let c1 = chunk_de([pos[0].saturating_add(portee), 0, pos[2].saturating_add(portee)]);
        let mut v = Vec::new();
        for cx in c0[0]..=c1[0] {
            for cz in c0[1]..=c1[1] {
                for p in self.chunks.get(&[cx, cz]).into_iter().flatten() {
                    if let Some(r) = self.blocs.get(p) {
                        v.push((*p, *r));
                    }
                }
            }
        }
        v
    }

    /// Une nouvelle réserve de cette sorte tient-elle dans le quota de son chunk (S6) ?
    fn place_pour(&self, pos: [i32; 3], r: &Reserve) -> Result<(), &'static str> {
        if self.blocs.contains_key(&pos) || r.vide() {
            return Ok(());
        }
        let litiere = r.est_litiere();
        let quota = if litiere { reserves::QUOTA_LITIERES_PAR_CHUNK } else { reserves::QUOTA_PAR_CHUNK };
        let deja = self
            .chunks
            .get(&chunk_de(pos))
            .map_or(0, |v| v.iter().filter(|p| self.blocs.get(*p).is_some_and(|b| b.est_litiere() == litiere)).count());
        if deja < quota && self.blocs.len() < MAX_RESERVES_LUES {
            return Ok(());
        }
        journal_une_fois(
            "réserves : quota du chunk",
            &format!(
                "un chunk a déjà {quota} {} suivis (ou le niveau {MAX_RESERVES_LUES}) : les suivants refusent, avec un message",
                if litiere { "litières" } else { "tonneaux, séchoirs et râteliers garnis" }
            ),
        );
        Err(if litiere { "litieres_chunk_plein" } else { "reserves_chunk_plein" })
    }
}

static SUIVIS: LazyLock<Mutex<HashMap<LevelRef, Niveau>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn suivis() -> MutexGuard<'static, HashMap<LevelRef, Niveau>> {
    verrou(&SUIVIS)
}

/// Le nom du bloc en `pos` (sans ses propriétés), s'il est chargé.
fn nom_en(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    etat_texte(host, level, pos).map(|t| t.split('[').next().unwrap_or_default().to_string())
}

fn attendu(r: &Reserve) -> &'static str {
    match r {
        Reserve::Tonneau(_) => TONNEAU,
        Reserve::Sechoir(_) => SECHOIR,
        Reserve::Ratelier(_) => RATELIER,
        Reserve::Litiere => LITIERE,
    }
}

fn lue(level: LevelRef, pos: [i32; 3]) -> Option<Reserve> {
    suivis().get(&level).and_then(|n| n.blocs.get(&pos).copied())
}

/// La réserve `r` peut-elle s'écrire en `pos` ? Sinon, la clé du message qui dit pourquoi : table
/// pas encore relue, d'une version plus récente, ou quota du chunk atteint.
fn accepte(level: LevelRef, pos: [i32; 3], r: Option<&Reserve>) -> Result<(), &'static str> {
    match suivis().get(&level) {
        Some(n) if n.inconnu.is_some() => Err("reserves_figees"),
        Some(n) if n.charge => r.map_or(Ok(()), |r| n.place_pour(pos, r)),
        _ => Err("reserves_attente"),
    }
}

/// Écrit la réserve ; `None` ou une réserve vide la retire (F10). Un refus rend la clé de son
/// message.
fn garder(level: LevelRef, pos: [i32; 3], r: Option<Reserve>) -> Result<(), &'static str> {
    accepte(level, pos, r.as_ref())?;
    let mut s = suivis();
    let Some(n) = s.get_mut(&level) else { return Err("reserves_attente") };
    match r {
        Some(r) if !r.vide() => n.inserer(pos, r),
        _ => {
            n.oter(pos);
        }
    }
    n.change = true;
    Ok(())
}

// ---------------------------------------------------------------- objets rendus

/// Un objet du jeu ou du mod, par son nom.
fn objet(host: &dyn Host, id: &str, n: u32) -> Option<ItemStack> {
    let cle = mod_api::Identifier::parse(id).ok().and_then(|i| host.item_key(&i))?;
    ItemStack::new(cle, n.max(1))
}

/// Le nom traduit d'un objet (« Viande salée »).
fn nom_objet(id: &str) -> Text {
    let (ns, chemin) = id.split_once(':').unwrap_or(("minecraft", id));
    Text::translate(format!("item.{ns}.{chemin}"), vec![])
}

/// Les piles de ce que rend un bloc : par piles pleines, marquées de leur âge (A8) ; un produit
/// garde la faim de sa source (E19).
fn piles(host: &dyn Host, r: &Rendu) -> Vec<ItemStack> {
    let Some(un) = objet(host, r.id, 1) else { return Vec::new() };
    let max = host.max_stack_size(un.item()).unwrap_or(64).max(1);
    let faim = r.source.map(source_de).map(|s| {
        let mut food = Compound::new();
        food.insert("nutrition".into(), Tag::Int(s.faim as i32));
        food.insert("saturation".into(), Tag::Float(s.saturation.to_bits()));
        let mut patch = Compound::new();
        patch.insert("minecraft:food".into(), Tag::Compound(food));
        patch
    });
    let mut v = Vec::new();
    let mut reste = r.n;
    while reste > 0 {
        let k = reste.min(max);
        if let Some(mut s) = objet(host, r.id, k) {
            if let Some(p) = &faim {
                let _ = s.apply_components(p);
            }
            v.push(fraicheur::avec_age(host, s, r.age));
        }
        reste -= k;
    }
    v
}

/// Donne au joueur ; ce qui ne rentre pas tombe à ses pieds.
fn donner(host: &mut dyn ServerHost, player: PlayerRef, r: &Rendu) {
    for s in piles(host, r) {
        let _ = player.give_stack(host, s);
    }
}

/// Fait tomber en `pos` (un bloc suivi qui a disparu).
fn lacher(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], r: &Rendu) {
    for s in piles(host, r) {
        let _ = level.spawn_item(host, pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5, s, 10);
    }
}

/// Ce que rend une réserve dont le bloc a disparu : le produit fini, sinon ce qu'on y a mis. Le lait
/// et la viande crue ont vieilli au tonneau, à `t` °C, celle du lieu (`temperature_du_tonneau`).
fn contenu_rendu(r: Reserve, maintenant: i64, t: f32) -> Vec<Rendu> {
    match r {
        Reserve::Tonneau(tonneau) => tonneau.vieilli(maintenant, t).casse(maintenant).into_iter().collect(),
        Reserve::Sechoir(s) => vec![s.rendu()],
        Reserve::Ratelier(r) => r.rendu(),
        Reserve::Litiere => Vec::new(),
    }
}

/// La température d'un tonneau à sa place, la même que celle des coffres
/// (`serveur::temperature_de_stockage` : la pièce suivie, sinon le lieu, cave comprise) ; illisible,
/// celle d'une pièce (revue de la passe 5 : une seule règle pour la visite et la casse).
fn temperature_du_tonneau(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    crate::jeu::thermique::dimension_de(host, level)
        .and_then(|d| crate::jeu::serveur::temperature_de_stockage(host, level, &d, pos))
        .filter(|t| t.is_finite())
        .unwrap_or(TEMPERATURE_PAR_DEFAUT)
}

/// La température prise quand le lieu ne se lit pas.
const TEMPERATURE_PAR_DEFAUT: f32 = 20.0;

// ---------------------------------------------------------------- état visible

/// L'état visible du bloc d'après son contenu (E5) : `None` pour un bloc sans état.
fn etat_visible(bloc: &str, r: Option<Reserve>, maintenant: i64) -> Option<String> {
    Some(match (bloc, r) {
        (TONNEAU, Some(Reserve::Tonneau(t))) => format!("{TONNEAU}[etat={}]", t.etat(maintenant)),
        (TONNEAU, _) => format!("{TONNEAU}[etat=vide]"),
        (SECHOIR, Some(Reserve::Sechoir(s))) => format!("{SECHOIR}[etat={}]", s.etat()),
        (SECHOIR, _) => format!("{SECHOIR}[etat=vide]"),
        (RATELIER, Some(Reserve::Ratelier(r))) => format!("{RATELIER}[niveau={}]", r.niveau()),
        (RATELIER, _) => format!("{RATELIER}[niveau=0]"),
        _ => return None,
    })
}

/// Met le bloc dans l'état visible de son contenu, s'il n'y est pas. Vrai s'il a changé.
fn montrer(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], bloc: &str, r: Option<Reserve>, maintenant: i64) -> bool {
    let Some(voulu) = etat_visible(bloc, r, maintenant) else { return false };
    if etat_texte(host, level, pos).as_deref() == Some(voulu.as_str()) {
        return false;
    }
    poser(host, level, pos, &voulu)
}

fn centre(pos: [i32; 3]) -> [f64; 3] {
    [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5]
}

// ---------------------------------------------------------------- textes

fn n(v: impl ToString) -> Text {
    Text::literal(v.to_string())
}

/// La clé au singulier (`<clé>_1`) quand le nombre vaut 1 (E18).
pub(crate) fn accorde(cle: &str, nombre: i64) -> String {
    if nombre == 1 { format!("{cle}_1") } else { cle.to_string() }
}

/// Un nombre à une décimale, virgule en français, point en anglais (E18).
pub(crate) fn decimal(v: f32) -> Text {
    let dixiemes = if v.is_finite() { (v.max(0.0) * 10.0).round() as i64 } else { 0 };
    if dixiemes % 10 == 0 {
        return n(dixiemes / 10);
    }
    crate::jeu::eau::message("nombre_decimal", vec![n(dixiemes / 10), n(dixiemes % 10)])
}

/// Une durée en jours et heures (E18), arrondie à l'heure au-dessus.
fn duree(tics: i64) -> Text {
    let heures = (tics.max(0) + 999) / 1000;
    let (j, h) = (heures / 24, heures % 24);
    let partie = |cle: &str, v: i64| crate::jeu::eau::message(&accorde(cle, v), vec![n(v)]);
    match (j, h) {
        (0, h) => partie("duree_heures", h),
        (j, 0) => partie("duree_jours", j),
        (j, h) => crate::jeu::eau::message("duree_et", vec![partie("duree_jours", j), partie("duree_heures", h)]),
    }
}

// ---------------------------------------------------------------- clics

/// Le geste sert-il à ce bloc ? La même réponse des deux côtés : elle ne dépend que du bloc et de
/// l'objet tenu. Tout aliment qui s'abîme est retenu (E9) et, s'il ne va pas là, refusé avec sa
/// raison : le client ne le mange pas à la place.
fn geste_retenu(bloc: &str, objet: Option<&str>) -> bool {
    let reserve = matches!(bloc, MEULE | TONNEAU | SECHOIR | RATELIER);
    match objet {
        None => reserve,
        Some(o) if reserve && conservation::duree(o).is_some() => true,
        Some(o) => match bloc {
            MEULE => moulu(o),
            TONNEAU => o == LAIT || o == SEL || o == SEAU || source(o).is_some(),
            SECHOIR => source(o).is_some(),
            RATELIER => va_au_ratelier(o),
            _ => false,
        },
    }
}

/// Le bloc, si le clic est retenu : de la main droite seulement (E8) ; la main gauche n'est jamais
/// prise ni versée.
fn retenu(host: &dyn Host, level: LevelRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>) -> Option<String> {
    if main != Hand::Main {
        return None;
    }
    let bloc = nom_en(host, level, pos)?;
    let o = stack.map(|s| s.item().id(host).to_string());
    geste_retenu(&bloc, o.as_deref()).then_some(bloc)
}

/// Côté client : le clic s'arrête-t-il sur ce bloc ?
pub fn clic_client(host: &dyn Host, level: LevelRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    retenu(host, level, main, pos, stack).is_some()
}

/// Clic droit côté serveur. Vrai si le clic s'arrête là.
pub fn clic(host: &mut dyn ServerHost, player: PlayerRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    let Some(level) = player.level(host) else { return false };
    let Some(bloc) = retenu(host, level, main, pos, stack) else { return false };
    // Un spectateur ne touche à rien.
    if player.is_spectator(host).unwrap_or(false) {
        return true;
    }
    let Some(maintenant) = crate::jeu::etat::calendrier() else { return true };
    let g = Geste {
        player,
        level,
        pos,
        creatif: player.is_creative(host).unwrap_or(false),
        accroupi: player.entity().is_shift_key_down(host).unwrap_or(false),
        maintenant,
    };
    if bloc != MEULE
        && let Err(cle) = accepte(level, pos, None)
    {
        g.dire(host, cle, vec![]);
        return true;
    }
    // Un aliment gâté ne sert plus qu'au compost (A7, F5).
    if let Some(s) = stack
        && bloc != RATELIER
        && g.gate(host, s)
    {
        let id = s.item().id(host);
        g.dire(host, "gate_refuse", vec![nom_objet(&id)]);
        return true;
    }
    match bloc.as_str() {
        MEULE => g.meule(host, stack),
        TONNEAU => g.tonneau(host, stack),
        SECHOIR => g.sechoir(host, stack),
        RATELIER => g.ratelier(host, stack),
        _ => {}
    }
    true
}

/// Un clic sur un bloc de réserve.
struct Geste {
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    creatif: bool,
    accroupi: bool,
    maintenant: i64,
}

impl Geste {
    fn dire(&self, host: &mut dyn ServerHost, cle: &str, args: Vec<Text>) {
        dire(host, self.player, cle, args);
    }

    fn temperature(&self, host: &mut dyn ServerHost) -> f32 {
        fraicheur::temperature_du_joueur(host, self.player.uuid()).unwrap_or(20.0)
    }

    /// L'aliment tenu est-il gâté, à la température du joueur ?
    fn gate(&self, host: &mut dyn ServerHost, s: &ItemStack) -> bool {
        let t = self.temperature(host);
        fraicheur::avarie(host, s, t)
    }

    /// L'âge de l'aliment tenu.
    fn age(&self, host: &mut dyn ServerHost, s: &ItemStack) -> f32 {
        let t = self.temperature(host);
        fraicheur::age_actuel(host, s, t)
    }

    /// Retire d'abord `k` objets de la main droite et vérifie qu'ils sont partis (S7) ; en créatif,
    /// rien n'est retiré. Faux si la main n'a pas changé comme prévu : rien d'autre ne se fait.
    fn prendre(&self, host: &mut dyn ServerHost, s: &ItemStack, k: u32) -> bool {
        if self.creatif || k == 0 {
            return true;
        }
        let main = LivingRef::new(self.player.entity());
        let attendu = s.count().saturating_sub(k);
        if main.set_hand_item(host, Hand::Main, s.clone().shrink(k)) != Ok(true) {
            return false;
        }
        main.hand_item(host, Hand::Main).map_or(0, |h| h.count()) == attendu
    }

    /// Rend `k` objets de la pile tenue (une réserve qui a refusé après coup).
    fn rendre(&self, host: &mut dyn ServerHost, s: &ItemStack, k: u32) {
        let mut b = s.clone();
        if !self.creatif && k > 0 && b.set_count(k).is_ok() {
            let _ = self.player.give_stack(host, b);
        }
    }

    /// Retire un objet de la main droite et y met `contre` (un seau rempli ou vidé), marqué de son
    /// âge s'il en a un (le lait repris garde le sien, P5-E-M2).
    ///
    /// En créatif, la main garde son objet ; ce que le bloc rend (le lait repris) est donné quand
    /// même, comme le seau rempli du jeu (`ItemUtils.createFilledResult`) : sinon il se perdrait
    /// (revue de la passe 5). Un seau vide rendu après un versement ne l'est pas.
    fn echanger(&self, host: &mut dyn ServerHost, s: &ItemStack, contre: &str, age: Option<f32>) -> bool {
        if self.creatif && contre != LAIT {
            return true;
        }
        if !self.creatif && !self.prendre(host, s, 1) {
            return false;
        }
        let nouveau = objet(host, contre, 1).map(|o| match age {
            Some(a) => fraicheur::avec_age(host, o, a),
            None => o,
        });
        if self.creatif {
            if let Some(nouveau) = nouveau {
                let _ = self.player.give_stack(host, nouveau);
            }
            return true;
        }
        if let Some(nouveau) = nouveau {
            let main = LivingRef::new(self.player.entity());
            if main.hand_item(host, Hand::Main).is_none() {
                let _ = main.set_hand_item(host, Hand::Main, Some(nouveau));
            } else {
                let _ = self.player.give_stack(host, nouveau);
            }
        }
        true
    }

    /// Écrit la réserve et l'état visible du bloc ; dit le refus sinon.
    fn ecrire(&self, host: &mut dyn ServerHost, bloc: &str, r: Option<Reserve>) -> bool {
        match garder(self.level, self.pos, r) {
            Ok(()) => {
                montrer(host, self.level, self.pos, bloc, r, self.maintenant);
                true
            }
            Err(cle) => {
                self.dire(host, cle, vec![n(reserves::QUOTA_PAR_CHUNK)]);
                false
            }
        }
    }

    /// Vérifie le quota avant de prendre quoi que ce soit (S7).
    fn peut_ecrire(&self, host: &mut dyn ServerHost, r: &Reserve) -> bool {
        match accepte(self.level, self.pos, Some(r)) {
            Ok(()) => true,
            Err(cle) => {
                self.dire(host, cle, vec![n(reserves::QUOTA_PAR_CHUNK)]);
                false
            }
        }
    }

    fn meule(&self, host: &mut dyn ServerHost, stack: Option<&ItemStack>) {
        let Some(s) = stack else {
            self.dire(host, "meule_vide", vec![]);
            return;
        };
        let id = s.item().id(host);
        if !moulu(&id) {
            self.dire(host, "meule_refuse", vec![nom_objet(&id)]);
            return;
        }
        // Accroupi, toute la poignée ; sinon un grain. La farine garde l'âge du grain.
        let k = if self.accroupi { s.count() } else { 1 };
        let age = self.age(host, s);
        if !self.prendre(host, s, k) {
            return;
        }
        donner(host, self.player, &Rendu { id: reserves::FARINE, n: k, age, source: None });
        son(host, self.player, "minecraft:block.grindstone.use");
    }

    fn tonneau(&self, host: &mut dyn ServerHost, stack: Option<&ItemStack>) {
        let t = match lue(self.level, self.pos) {
            Some(Reserve::Tonneau(t)) => t,
            _ => Tonneau::Vide,
        };
        // Le lait et la viande crue ont vieilli depuis le dernier passage, à la température du
        // tonneau à sa place (revue de la passe 5).
        let t = t.vieilli(self.maintenant, temperature_du_tonneau(host, self.level, self.pos));
        let Some(s) = stack else {
            self.tonneau_main_nue(host, t);
            return;
        };
        let id = s.item().id(host);
        // Un seau vide reprend un seau de lait qui n'a pas encore son sel.
        if id == SEAU {
            match t.reprendre().filter(|r| r.0.0 == LAIT) {
                // Le quota d'abord, puis le seau retiré (S7), le lait rendu avec son âge : il ne
                // rajeunit pas en passant par le tonneau (P5-E-M2).
                Some(((_, _, age), apres)) => {
                    if self.peut_ecrire(host, &Reserve::Tonneau(apres))
                        && self.echanger(host, s, LAIT, Some(age))
                        && self.ecrire(host, TONNEAU, Some(Reserve::Tonneau(apres)))
                    {
                        son(host, self.player, "minecraft:item.bucket.fill");
                        self.decrire_tonneau(host, apres);
                    }
                }
                // Un fromage en affinage n'est plus du lait : le tonneau travaille (revue de la
                // passe 5).
                None if matches!(t, Tonneau::Fromage { .. }) => self.dire(host, "tonneau_occupe", vec![]),
                None => self.dire(host, "tonneau_pas_de_lait", vec![]),
            }
            return;
        }
        if fraicheur::congele(s) {
            self.dire(host, "aliment_congele", vec![]);
            return;
        }
        let age = self.age(host, s);
        let resultat = if id == LAIT {
            t.verser_lait(age, self.maintenant).map(|t| (t, 1))
        } else if id == SEL {
            t.saler(s.count(), self.maintenant)
        } else if source(&id).is_some_and(|i| source_de(i).sale.is_some()) {
            t.ajouter_cru(&id, if self.accroupi { s.count() } else { 1 }, age, self.maintenant)
        } else {
            Err("tonneau_refuse")
        };
        let (apres, pris) = match resultat {
            Ok(r) => r,
            Err("tonneau_autre_sorte") => {
                let dedans = match t {
                    Tonneau::Cru { source, .. } | Tonneau::Salaison { source, .. } => source_de(source).id,
                    _ => LAIT,
                };
                self.dire(host, "tonneau_contient", vec![nom_objet(dedans)]);
                return;
            }
            Err(cle) => {
                let sel = t.sel_requis() as i64;
                let cle = if cle == "tonneau_pas_assez_de_sel" { accorde(cle, sel) } else { cle.to_string() };
                self.dire(host, &cle, vec![n(sel), nom_objet(&id)]);
                return;
            }
        };
        if !self.peut_ecrire(host, &Reserve::Tonneau(apres)) {
            return;
        }
        // Retirer d'abord (S7) : le lait rend son seau vide.
        let pris_bien = if id == LAIT { self.echanger(host, s, SEAU, None) } else { self.prendre(host, s, pris as u32) };
        if !pris_bien {
            return;
        }
        if self.ecrire(host, TONNEAU, Some(Reserve::Tonneau(apres))) {
            son(host, self.player, if id == LAIT { "minecraft:item.bucket.empty" } else { "minecraft:block.barrel.close" });
            self.decrire_tonneau(host, apres);
        } else if id != LAIT {
            self.rendre(host, s, pris as u32);
        }
    }

    /// La main droite vide : le produit fini se prend ; accroupi, ce qui n'a pas commencé se reprend
    /// (F5) ; sinon le tonneau dit ce qu'il contient.
    fn tonneau_main_nue(&self, host: &mut dyn ServerHost, t: Tonneau) {
        if let Some(p) = t.pret(self.maintenant) {
            // Retirer d'abord, donner ensuite (S7).
            if self.ecrire(host, TONNEAU, None) {
                donner(host, self.player, &p);
                son(host, self.player, "minecraft:block.barrel.open");
                self.dire(host, &accorde("tonneau_pris", p.n as i64), vec![n(p.n), nom_objet(p.id)]);
            }
        } else if self.accroupi
            && let Some(((id, k, age), apres)) = t.reprendre().filter(|r| r.0.0 != LAIT)
        {
            if self.ecrire(host, TONNEAU, Some(Reserve::Tonneau(apres))) {
                donner(host, self.player, &Rendu { id, n: k, age, source: None });
                self.dire(host, "tonneau_repris", vec![n(k), nom_objet(id)]);
            }
        } else if self.accroupi && matches!(t, Tonneau::Lait { .. }) {
            self.dire(host, "tonneau_seau_pour_lait", vec![]);
        } else {
            self.decrire_tonneau(host, t);
        }
    }

    fn decrire_tonneau(&self, host: &mut dyn ServerHost, t: Tonneau) {
        match t {
            Tonneau::Vide => self.dire(host, "tonneau_vide", vec![]),
            Tonneau::Lait { seaux, .. } => {
                self.dire(host, &accorde("tonneau_lait", seaux as i64), vec![n(seaux), n(reserves::SEAUX_MAX)])
            }
            Tonneau::Cru { n: k, source, .. } => {
                let sel = t.sel_requis() as i64;
                self.dire(
                    host,
                    &accorde("tonneau_cru", sel),
                    vec![n(k), n(reserves::MORCEAUX_MAX), nom_objet(source_de(source).id), n(sel)],
                )
            }
            Tonneau::Fromage { .. } | Tonneau::Salaison { .. } => {
                let reste = t.restant(self.maintenant).unwrap_or(0);
                let cle = if matches!(t, Tonneau::Fromage { .. }) { "tonneau_affinage" } else { "tonneau_salaison" };
                self.dire(host, cle, vec![duree(reste)]);
            }
        }
    }

    fn sechoir(&self, host: &mut dyn ServerHost, stack: Option<&ItemStack>) {
        let deja = match lue(self.level, self.pos) {
            Some(Reserve::Sechoir(s)) => Some(s),
            _ => None,
        };
        let Some(s) = stack else {
            self.sechoir_main_nue(host, deja);
            return;
        };
        let id = s.item().id(host);
        if fraicheur::congele(s) {
            self.dire(host, "aliment_congele", vec![]);
            return;
        }
        let age = self.age(host, s);
        let offerts = if self.accroupi { s.count() } else { 1 };
        match Sechoir::poser(deja, &id, offerts, age) {
            Ok((apres, pris)) => {
                if !self.peut_ecrire(host, &Reserve::Sechoir(apres)) || !self.prendre(host, s, pris as u32) {
                    return;
                }
                if !self.ecrire(host, SECHOIR, Some(Reserve::Sechoir(apres))) {
                    self.rendre(host, s, pris as u32);
                    return;
                }
                son(host, self.player, "minecraft:block.wool.place");
                match self.mouille_ici(host) {
                    None => self.dire(host, "sechoir_pose", vec![n(apres.n), n(reserves::SUR_LE_SECHOIR)]),
                    Some(m) => self.dire(host, m.cle(), vec![]),
                }
            }
            Err("sechoir_autre_sorte") => {
                let dedans = deja.map_or(id.as_str(), |d| source_de(d.source).id);
                self.dire(host, "sechoir_contient", vec![nom_objet(dedans)]);
            }
            Err(cle) => self.dire(host, cle, vec![n(reserves::SUR_LE_SECHOIR), nom_objet(&id)]),
        }
    }

    /// La main droite vide : le sec se prend ; accroupi, le frais se reprend (F5) ; sinon le
    /// séchoir dit où il en est, et pourquoi il ne sèche pas (E10).
    fn sechoir_main_nue(&self, host: &mut dyn ServerHost, deja: Option<Sechoir>) {
        match deja {
            Some(d) if d.fini() || self.accroupi => {
                let r = d.rendu();
                if self.ecrire(host, SECHOIR, None) {
                    donner(host, self.player, &r);
                    son(host, self.player, "minecraft:block.wool.break");
                    self.dire(host, &accorde("sechoir_pris", r.n as i64), vec![n(r.n), nom_objet(r.id)]);
                }
            }
            Some(d) => match self.mouille_ici(host) {
                None => {
                    let pour_cent = d.seche as u64 * 100 / reserves::SECHAGE as u64;
                    let reste = (reserves::SECHAGE - d.seche) as i64;
                    self.dire(host, &accorde("sechoir_seche", d.n as i64), vec![n(d.n), n(pour_cent), duree(reste)]);
                }
                Some(m) => self.dire(host, m.cle(), vec![]),
            },
            None => self.dire(host, "sechoir_vide", vec![n(reserves::SUR_LE_SECHOIR)]),
        }
    }

    fn mouille_ici(&self, host: &mut dyn ServerHost) -> Option<reserves::Mouille> {
        mouille_en(host, self.level, self.pos, saison_du_jour())
    }

    fn ratelier(&self, host: &mut dyn ServerHost, stack: Option<&ItemStack>) {
        let r = match lue(self.level, self.pos) {
            Some(Reserve::Ratelier(r)) => r,
            _ => Ratelier::default(),
        };
        let Some(s) = stack else {
            self.decrire_ratelier(host, r);
            return;
        };
        let id = s.item().id(host);
        // Accroupi, toute la pile (E20).
        let offerts = if self.accroupi { s.count() } else { 1 };
        match r.remplir(&id, offerts) {
            Ok((apres, pris)) => {
                if !self.peut_ecrire(host, &Reserve::Ratelier(apres)) || !self.prendre(host, s, pris) {
                    return;
                }
                if !self.ecrire(host, RATELIER, Some(Reserve::Ratelier(apres))) {
                    self.rendre(host, s, pris);
                    return;
                }
                son(host, self.player, "minecraft:block.grass.place");
                self.decrire_ratelier(host, apres);
            }
            Err(cle) => self.dire(host, cle, vec![n(reserves::BALLES_MAX), nom_objet(&id)]),
        }
    }

    fn decrire_ratelier(&self, host: &mut dyn ServerHost, r: Ratelier) {
        if r.vide() {
            self.dire(host, "ratelier_vide", vec![]);
        } else {
            self.dire(host, "ratelier_contenu", vec![decimal(r.foin), n(reserves::BALLES_MAX), n(r.grain), n(r.legumes)]);
        }
    }
}

fn saison_du_jour() -> Saison {
    crate::jeu::serveur::date_du_jour().0.saison
}

/// La dimension du niveau, pour le séchoir (A9).
fn lieu(host: &dyn Host, level: LevelRef) -> Lieu {
    match level.dimension().id(host).map(|d| d.to_string()).as_deref() {
        Some("minecraft:the_nether") => Lieu::Nether,
        Some("minecraft:the_end") => Lieu::End,
        _ => Lieu::Overworld,
    }
}

/// Ce qui empêche de sécher en `pos`, ou `None` s'il fait sec.
fn mouille_en(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], saison: Saison) -> Option<reserves::Mouille> {
    let dessus = [pos[0], pos[1] + 1, pos[2]];
    let ciel = level.can_see_sky(host, dessus).unwrap_or(false);
    let pluie = level.is_raining_at(host, dessus).unwrap_or(false);
    let dimension = level.dimension().id(host).map(|d| d.to_string()).unwrap_or_default();
    let climat = crate::jeu::lecture::climat_retenu(&dimension, pos)
        .or_else(|| crate::jeu::lecture::climat(host, level, pos));
    let humidite = climat.as_ref().map(|c| c.humidite).unwrap_or(0.0);
    // La pluie du lieu : sous les tropiques, celle de l'heure d'horloge (`meteo::pleut_ici`, la seule
    // règle).
    let pluie = match &climat {
        Some(c) => {
            let m = crate::jeu::serveur::moment();
            let globale = crate::domaine::meteo::Precipitation { pluie, orage: false };
            let horloge = m.ciel.heure_horloge_solaire(m.heure);
            crate::domaine::meteo::pleut_ici(c.famille, &m.date, horloge, globale, ciel, &m.reglages).pluie
        }
        None => pluie,
    };
    mouille(lieu(host, level), ciel, pluie, saison, humidite)
}

// ---------------------------------------------------------------- suivi

/// Relit, une fois, les réserves gardées dans la pièce jointe du niveau. Une lecture qui échoue ne
/// marque rien comme relu : on réessaie au tic suivant, et rien n'est écrit entre-temps (F10).
fn charger(host: &mut dyn ServerHost, ici: LevelRef) {
    if suivis().get(&ici).is_some_and(|n| n.charge) {
        return;
    }
    let gardes = match RESERVES.get(host.attachments(), Holder::Level) {
        Ok(g) => g,
        Err(e) => {
            journal_une_fois("réserves illisibles", &format!("la pièce jointe des réserves ne se lit pas ({e:?}) : on réessaie"));
            return;
        }
    };
    let ReservesSuivies { blocs, illisibles, inconnu } = gardes;
    if inconnu.is_some() {
        journal_une_fois(
            "réserves d'une version plus récente",
            "réserves d'une version plus récente du mod : rien n'y change dans cette dimension",
        );
    }
    if !illisibles.is_empty() {
        journal_une_fois(
            "réserves gardées sans être lues",
            &format!("{} réserve(s) d'un format ancien ou au-delà du plafond : gardées telles quelles, non suivies", illisibles.len()),
        );
    }
    let mut s = suivis();
    let n = s.entry(ici).or_default();
    n.charge = true;
    n.illisibles = illisibles;
    n.inconnu = inconnu;
    // Une réserve d'une version 2 n'a pas de date de comptage : elle prend celle du chargement, et
    // la table est réécrite (revue de la passe 5).
    let maintenant = crate::jeu::etat::calendrier();
    for (pos, nombres) in blocs {
        if let Some(r) = Reserve::depuis_nombres(nombres)
            && !n.blocs.contains_key(&pos)
        {
            let datee = maintenant.map_or(r, |m| r.datee(m));
            n.change |= datee != r;
            n.inserer(pos, datee);
        }
    }
}

/// Réserves regardées au plus par tic : chaque position passe une fois par seconde, dans le tic que
/// lui donne sa position (S6), et la passe s'arrête à ce plafond.
const PASSE_MAX: usize = 256;

fn tic_de(pos: [i32; 3]) -> i64 {
    (pos[0].wrapping_mul(31) ^ pos[1].wrapping_mul(7) ^ pos[2].wrapping_mul(17)).rem_euclid(20) as i64
}

/// Au tic du niveau : chaque réserve, une fois par seconde à son tour, voit son bloc (disparu, il
/// rend son contenu), son séchage et son état visible ; la table est écrite dès qu'elle a changé.
pub fn appliquer(host: &mut dyn ServerHost, ici: LevelRef) {
    let Some(t) = ici.game_time(host) else { return };
    charger(host, ici);
    let Some(maintenant) = crate::jeu::etat::calendrier() else { return };
    let tour: Vec<([i32; 3], Reserve)> = match suivis().get(&ici) {
        Some(n) if n.charge && n.inconnu.is_none() => n
            .blocs
            .iter()
            .filter(|(p, r)| !r.est_litiere() && tic_de(**p) == t.rem_euclid(20))
            .take(PASSE_MAX)
            .map(|(p, r)| (*p, *r))
            .collect(),
        _ => Vec::new(),
    };
    let saison = saison_du_jour();
    for (pos, r) in tour {
        if !ici.is_loaded(host, pos) {
            continue;
        }
        // Un bloc illisible (chunk en cours de chargement) n'est pas un bloc disparu.
        let Some(nom) = nom_en(host, ici, pos) else { continue };
        if nom != attendu(&r) {
            if lue(ici, pos) == Some(r) && garder(ici, pos, None).is_ok() {
                let t = temperature_du_tonneau(host, ici, pos);
                for rendu in contenu_rendu(r, maintenant, t) {
                    lacher(host, ici, pos, &rendu);
                }
            }
            continue;
        }
        let apres = match r {
            Reserve::Sechoir(s) if !s.fini() => {
                let sec = mouille_en(host, ici, pos, saison).is_none();
                Reserve::Sechoir(s.passer(20, sec))
            }
            autre => autre,
        };
        if apres != r {
            let mut m = suivis();
            if let Some(n) = m.get_mut(&ici)
                && n.blocs.get(&pos) == Some(&r)
            {
                n.blocs.insert(pos, apres);
                n.change = true;
            }
        }
        // Un tonneau ou un séchoir qui vient de finir le montre et le fait entendre (E5).
        let fini = match apres {
            Reserve::Tonneau(t) => t.pret(maintenant).is_some(),
            Reserve::Sechoir(s) => s.fini(),
            _ => false,
        };
        if montrer(host, ici, pos, &nom, Some(apres), maintenant) && fini {
            let _ = ici.play_sound(host, "minecraft:block.barrel.open", centre(pos), SoundSource::Blocks, 0.6, 1.2);
        }
    }
    // Les litières se revoient une fois par minute : une litière cassée quitte la table.
    if t.rem_euclid(1200) == 0 {
        oublier_les_litieres_disparues(host, ici);
    }
    let a_ecrire = {
        let mut s = suivis();
        match s.get_mut(&ici) {
            Some(n) if n.charge && n.change && n.inconnu.is_none() => {
                n.change = false;
                let mut v: Vec<([i32; 3], reserves::Nombres)> = n.blocs.iter().map(|(p, r)| (*p, r.vers_nombres())).collect();
                v.sort_by_key(|(p, _)| *p);
                Some(ReservesSuivies { blocs: v, illisibles: n.illisibles.clone(), inconnu: None })
            }
            _ => None,
        }
    };
    if let Some(r) = a_ecrire
        && let Err(e) = RESERVES.set(host.attachments(), Holder::Level, r)
    {
        journal_une_fois("réserves non écrites", &format!("la pièce jointe des réserves ne s'écrit pas ({e:?}) : on réessaie"));
        if let Some(n) = suivis().get_mut(&ici) {
            n.change = true;
        }
    }
}

fn oublier_les_litieres_disparues(host: &mut dyn ServerHost, ici: LevelRef) {
    let toutes: Vec<[i32; 3]> = match suivis().get(&ici) {
        Some(n) => n.blocs.iter().filter(|(_, r)| r.est_litiere()).map(|(p, _)| *p).collect(),
        None => return,
    };
    // Au plus `PASSE_MAX * 4` par minute, à tour de rôle : sur un grand serveur, toutes finissent
    // par être revues (P5-E-m2).
    let litieres = fenetre(toutes, PASSE_MAX * 4, LITIERES_REVUES.fetch_add(PASSE_MAX * 4, Ordering::Relaxed));
    for p in litieres {
        if nom_en(host, ici, p).is_some_and(|nom| nom != LITIERE) {
            let _ = garder(ici, p, None);
        }
    }
}

/// Le tour des litières revues : où reprend la fenêtre suivante.
static LITIERES_REVUES: AtomicUsize = AtomicUsize::new(0);

/// Au plus `n` positions, triées, à partir de la `debut`-ième (modulo leur nombre) : une fenêtre qui
/// tourne d'une passe à l'autre.
fn fenetre(mut positions: Vec<[i32; 3]>, n: usize, debut: usize) -> Vec<[i32; 3]> {
    if positions.len() <= n {
        return positions;
    }
    positions.sort_unstable();
    let k = debut % positions.len();
    positions.rotate_left(k);
    positions.truncate(n);
    positions
}

/// Un joueur a cassé le bloc en `pos` : s'il était suivi, son contenu tombe tout de suite.
pub fn retire(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(r) = lue(level, pos) else { return };
    if nom_en(host, level, pos).is_none_or(|n| n == attendu(&r)) {
        return;
    }
    let Some(maintenant) = crate::jeu::etat::calendrier() else { return };
    if garder(level, pos, None).is_ok() {
        let t = temperature_du_tonneau(host, level, pos);
        for rendu in contenu_rendu(r, maintenant, t) {
            lacher(host, level, pos, &rendu);
        }
    }
}

/// Une litière va être posée en `pos` : elle marque l'étable (A1, A3). Un refus (quota du chunk,
/// table pas encore relue) rend la clé de son message ; la pose est alors annulée.
pub fn litiere_posee(level: LevelRef, pos: [i32; 3]) -> Result<(), &'static str> {
    garder(level, pos, Some(Reserve::Litiere))
}

// ---------------------------------------------------------------- élevage

/// La bête voit-elle le râtelier en `r` : même pièce, ou à découvert du même côté, sans bloc plein
/// entre eux (A10) ? Le rayon part des yeux de la bête vers le milieu du râtelier.
fn voit(host: &dyn Host, level: LevelRef, yeux: [f64; 3], r: [i32; 3]) -> bool {
    match level.clip(host, yeux, centre(r), mod_api::ClipBlock::Collider, mod_api::ClipFluid::None) {
        Some(hit) => hit.miss || hit.block == r,
        None => false,
    }
}

/// La bête en `pos` (yeux en `yeux`) mange au râtelier visible le plus proche qui a son fourrage
/// (A1, F13). Vrai si elle a trouvé à manger ; le râtelier perd un repas d'un jour.
pub fn nourrir(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], yeux: [f64; 3], fourrage: Fourrage) -> bool {
    let mut candidats: Vec<([i32; 3], Ratelier)> = match suivis().get(&level) {
        Some(n) if n.charge && n.inconnu.is_none() => n
            .autour(pos, reserves::PORTEE_RATELIER)
            .into_iter()
            .filter_map(|(p, r)| match r {
                Reserve::Ratelier(r) if a_portee(p, pos) && r.manger(fourrage).is_some() => Some((p, r)),
                _ => None,
            })
            .collect(),
        _ => return false,
    };
    candidats.sort_by_key(|(p, _)| (p[0] - pos[0]).abs() + (p[1] - pos[1]).abs() + (p[2] - pos[2]).abs());
    let Some((p, r)) = candidats.into_iter().find(|(p, _)| voit(host, level, yeux, *p)) else { return false };
    let Some(apres) = r.manger(fourrage) else { return false };
    if garder(level, p, Some(Reserve::Ratelier(apres))).is_err() {
        return false;
    }
    if let Some(maintenant) = crate::jeu::etat::calendrier() {
        montrer(host, level, p, RATELIER, Some(Reserve::Ratelier(apres)), maintenant);
    }
    true
}

/// La bête en `pos` est-elle dans une étable : à 16 blocs d'une litière ou d'un râtelier garni
/// (A1 : bête d'élevage ; A3 : elle compte comme ayant le ciel) ?
pub fn dans_une_etable(level: LevelRef, pos: [i32; 3]) -> bool {
    suivis().get(&level).is_some_and(|n| {
        n.autour(pos, reserves::PORTEE_ETABLE)
            .iter()
            .any(|(p, r)| matches!(r, Reserve::Litiere | Reserve::Ratelier(_)) && dans_l_etable(*p, pos))
    })
}

/// La bête en `pos` est-elle sur une litière ?
pub fn sur_litiere(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    [pos, [pos[0], pos[1] - 1, pos[2]]].iter().any(|p| nom_en(host, level, *p).as_deref() == Some(LITIERE))
}

/// Le monde se ferme : les niveaux ne sont plus les mêmes.
pub fn oublier_le_monde() {
    suivis().clear();
    LITIERES_REVUES.store(0, Ordering::Relaxed);
}

/// La clé de l'infobulle des blocs et objets du lot E (`infobulle.realistic_survival.<clé>`).
pub fn infobulle(id: &str) -> Option<&'static str> {
    Some(match id.strip_prefix("realistic_survival:")? {
        "millstone" => "millstone",
        "cask" => "cask",
        "drying_rack" => "drying_rack",
        "hay_rack" => "hay_rack",
        "bedding" => "bedding",
        "jar" => "jar",
        "flour" => "flour",
        "cheese" => "cheese",
        "salted_meat" | "salted_fish" => "salted",
        "smoked_meat" | "smoked_fish" => "smoked",
        "jerky" | "dried_fruit" => "dried",
        "preserves" => "preserves",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::reserves::BALLE;

    #[test]
    fn la_fenetre_des_litieres_tourne_et_les_voit_toutes() {
        // P5-E-m2 : 10 litières, 4 par passe ; trois passes les voient toutes.
        let toutes: Vec<[i32; 3]> = (0..10).rev().map(|x| [x, 64, 0]).collect();
        let mut vues = std::collections::HashSet::new();
        for passe in 0..3 {
            let f = fenetre(toutes.clone(), 4, passe * 4);
            assert!(f.len() <= 4);
            vues.extend(f);
        }
        assert_eq!(vues.len(), 10);
        assert_eq!(fenetre(toutes[..3].to_vec(), 4, 7).len(), 3, "peu de litières : toutes");
    }

    #[test]
    fn le_geste_ne_depend_que_du_bloc_et_de_l_objet() {
        assert!(geste_retenu(TONNEAU, Some("minecraft:beef")));
        assert!(geste_retenu(TONNEAU, Some(SEL)));
        assert!(geste_retenu(TONNEAU, Some(SEAU)));
        assert!(geste_retenu(TONNEAU, None));
        assert!(!geste_retenu(TONNEAU, Some("minecraft:stone")));
        assert!(geste_retenu(SECHOIR, Some("minecraft:apple")));
        assert!(geste_retenu(MEULE, Some("realistic_survival:rye")));
        assert!(geste_retenu(RATELIER, Some(BALLE)));
        assert!(geste_retenu(RATELIER, Some("minecraft:wheat_seeds")));
        // Tout aliment est retenu, puis refusé avec sa raison (E9).
        assert!(geste_retenu(MEULE, Some("minecraft:bread")));
        assert!(geste_retenu(SECHOIR, Some("minecraft:cooked_beef")));
        assert!(!geste_retenu(LITIERE, None));
        assert!(!geste_retenu("minecraft:chest", None));
    }

    #[test]
    fn un_bloc_disparu_rend_ce_qu_il_tenait() {
        let r = Ratelier { foin: 2.7, grain: 3, ..Ratelier::default() };
        let rendu = contenu_rendu(Reserve::Ratelier(r), 0, 20.0);
        assert_eq!(rendu.len(), 2);
        assert_eq!((rendu[0].id, rendu[0].n), (BALLE, 2));
        assert!(contenu_rendu(Reserve::Ratelier(Ratelier { foin: 0.4, ..Ratelier::default() }), 0, 20.0).is_empty());
        let s = Sechoir { source: source("minecraft:apple").unwrap(), n: 3, seche: 0, age: 1.5 };
        assert_eq!(contenu_rendu(Reserve::Sechoir(s), 0, 20.0), vec![Rendu { id: "minecraft:apple", n: 3, age: 1.5, source: None }]);
        assert!(contenu_rendu(Reserve::Tonneau(Tonneau::Lait { seaux: 2, age: 0.0, depuis: 0 }), 0, 20.0).is_empty());
        assert!(contenu_rendu(Reserve::Litiere, 0, 20.0).is_empty());
    }

    #[test]
    fn l_etat_visible_suit_le_contenu() {
        assert_eq!(etat_visible(TONNEAU, None, 0).as_deref(), Some("realistic_survival:cask[etat=vide]"));
        let f = Tonneau::Fromage { seaux: 1, debut: 0, age: 0.0 };
        assert_eq!(etat_visible(TONNEAU, Some(Reserve::Tonneau(f)), 1).as_deref(), Some("realistic_survival:cask[etat=travail]"));
        assert_eq!(
            etat_visible(TONNEAU, Some(Reserve::Tonneau(f)), reserves::AFFINAGE).as_deref(),
            Some("realistic_survival:cask[etat=pret]")
        );
        let r = Ratelier { foin: 3.0, ..Ratelier::default() };
        assert_eq!(etat_visible(RATELIER, Some(Reserve::Ratelier(r)), 0).as_deref(), Some("realistic_survival:hay_rack[niveau=2]"));
        assert_eq!(etat_visible(MEULE, None, 0), None);
    }

    #[test]
    fn la_table_par_chunk_suit_les_ajouts_et_les_retraits_et_tient_son_quota() {
        let mut n = Niveau { charge: true, ..Niveau::default() };
        n.inserer([1, 64, 1], Reserve::Litiere);
        n.inserer([40, 64, 1], Reserve::Litiere);
        assert_eq!(n.autour([0, 64, 0], 16).len(), 1);
        assert_eq!(n.oter([1, 64, 1]), Some(Reserve::Litiere));
        assert!(n.autour([0, 64, 0], 16).is_empty());
        assert!(!n.chunks.contains_key(&[0, 0]));
        let r = Reserve::Ratelier(Ratelier { foin: 1.0, ..Ratelier::default() });
        for i in 0..reserves::QUOTA_PAR_CHUNK as i32 {
            assert_eq!(n.place_pour([i % 16, 64 + i / 16, 0], &r), Ok(()));
            n.inserer([i % 16, 64 + i / 16, 0], r);
        }
        assert_eq!(n.place_pour([0, 100, 0], &r), Err("reserves_chunk_plein"));
        // Une litière a son quota à elle ; une réserve vide ne compte pas.
        assert_eq!(n.place_pour([0, 100, 0], &Reserve::Litiere), Ok(()));
        assert_eq!(n.place_pour([0, 100, 0], &Reserve::Tonneau(Tonneau::Vide)), Ok(()));
    }

    #[test]
    fn les_textes_s_accordent() {
        use crate::jeu::langue::essais::{rendre, table};
        assert_eq!(accorde("tonneau_pris", 1), "tonneau_pris_1");
        assert_eq!(accorde("tonneau_pris", 3), "tonneau_pris");
        assert_eq!(accorde("sechoir_seche", 1), "sechoir_seche_1");
        assert_eq!(accorde("sechoir_seche", 3), "sechoir_seche");
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let msg = |k: i64| crate::jeu::eau::message(&accorde("sechoir_seche", k), vec![n(k), n(50), duree(12_000)]);
        assert_eq!(rendre(&msg(1), &fr), "1 morceau, sec à 50 % : encore 12 heures de beau temps.");
        assert_eq!(rendre(&msg(1), &en), "1 piece, 50% dry: 12 hours more of dry weather.");
        assert_eq!(rendre(&msg(3), &en), "3 pieces, 50% dry: 12 hours more of dry weather.");
    }

    #[test]
    fn chaque_position_a_son_tic() {
        for p in [[0, 0, 0], [-5, 70, 12], [i32::MAX, i32::MIN, 3]] {
            assert!((0..20).contains(&tic_de(p)));
        }
    }
}
