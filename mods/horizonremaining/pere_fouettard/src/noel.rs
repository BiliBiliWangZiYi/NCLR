//! Les événements datés de Noël, sur l'horloge réelle du serveur (heure de
//! Paris) : le calendrier de l'Avent (`/avent`, du 1er au 31 décembre), la
//! pluie de cadeaux des 24 et 25 décembre et les feux d'artifice du passage à
//! la nouvelle année.
//!
//! L'heure n'est lue que dans `maintenant` ; tout le reste la reçoit en
//! paramètre (`Moment`), ce qui permet de tester n'importe quel jour. Ce qu'un
//! joueur a déjà reçu est gardé dans ses données persistantes.
use mod_api::{
    Command, Compound, Flow, Host, Identifier, ItemStack, PlayerRef, RunModCommandEvent,
    ServerHost, SoundSource, Tag, Text,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

const SURFACE: &str = "minecraft:overworld";
/// La clé du mod dans les données persistantes du joueur.
const CLE: &str = "pere_fouettard:noel";
/// Le seul groupe de ces données que le jeu garde après une mort.
const GARDE: &str = "PlayerPersisted";
/// Jours manqués rattrapés à chaque jour de visite : un ami arrivé tard
/// retrouve tout son calendrier en revenant quelques jours.
pub const RATTRAPAGE_PAR_JOUR: usize = 3;
/// Une pluie de cadeaux par joueur et par demi-heure, au plus.
const CRENEAU_PLUIE: i64 = 30 * 60;
/// Pluies par joueur et par jour : rester connecté sans jouer ne paie pas.
const PLUIES_MAX: u32 = 8;
const CADEAUX_PAR_PLUIE: u64 = 3;
/// Hauteur de chute des cadeaux, au-dessus des pieds du joueur.
const HAUTEUR_PLUIE: i32 = 8;
/// Durée des feux d'artifice après minuit, en secondes.
const DUREE_FEUX: u32 = 180;
/// Une fusée par joueur toutes les 30 ticks.
const TICKS_FUSEE: u32 = 30;
/// Le bouquet offert au premier passage dehors le 1er janvier, en fusées.
const FUSEES_BOUQUET: u32 = 12;
/// Les fusées partent assez haut pour ne blesser personne.
const HAUTEUR_FUSEE: f64 = 12.0;

/// Les messages : la clé (après `noel.pere_fouettard.`) et l'anglais, montré à
/// un client sans le mod.
const TEXTES: [(&str, &str); 16] = [
    (
        "indisponible",
        "§cThe Advent calendar is unavailable, please try again.",
    ),
    (
        "hors_decembre",
        "§7The Advent calendar is open from December 1 to 31.",
    ),
    (
        "derniere",
        "§7You have opened the last door of the year. Happy holidays!",
    ),
    (
        "deja_ouvert",
        "§7You have already opened today's door. Come back tomorrow!",
    ),
    ("ouverte", "§6December %s door opened, happy holidays!"),
    ("rattrapes", "§eMissed days recovered: %s."),
    ("reste", "§7Missed doors left: %s. Come back tomorrow."),
    ("par_terre", "§7Some gifts are on the ground at your feet."),
    ("pluie", "§6Sleigh bells ring: gifts are falling near you!"),
    (
        "veille",
        "§6Only a few minutes until the new year: go outside and watch the sky at midnight!",
    ),
    ("bonne_annee", "§6§lHappy New Year %s!"),
    ("bouquet", "§6§lHappy New Year %s! §eLook up."),
    (
        "rappel",
        "§6The December %s door is waiting for you: §f/avent",
    ),
    ("essai_cadeaux", "§7Test: gift rain."),
    ("essai_feux", "§7Test: fireworks for 15 seconds."),
    ("joueurs", "§7Only a player can open the Advent calendar."),
];

fn texte(cle: &str, valeurs: &[String]) -> Text {
    let anglais = TEXTES.iter().find(|(c, _)| *c == cle).map_or(cle, |t| t.1);
    Text::translate_with_fallback(
        format!("noel.pere_fouettard.{cle}"),
        anglais,
        valeurs.iter().map(|v| Text::literal(v.as_str())).collect(),
    )
}

// --- Le monde ----------------------------------------------------------------

#[derive(Clone, Debug)]
struct Joueur {
    uuid: u128,
    dimension: String,
    position: [f64; 3],
    vivant: bool,
    spectateur: bool,
}

/// Ce que les événements demandent au serveur ; les tests en ont un faux.
trait Monde {
    /// Les joueurs connectés, sans les faux joueurs.
    fn joueurs(&self) -> Vec<Joueur>;
    fn donnees(&self, joueur: u128) -> Option<Compound>;
    fn garder_donnees(&mut self, joueur: u128, donnees: Compound) -> bool;
    /// Faux si rien n'a été donné. Le jeu pose lui-même ce qui déborde.
    fn donner(&mut self, joueur: u128, objet: &str, nombre: u32) -> bool;
    fn dire(&mut self, joueur: u128, ligne: Text);
    fn annoncer(&mut self, ligne: Text);
    /// Le bloc de la surface à cet endroit est de l'air.
    fn air(&self, pos: [i32; 3]) -> bool;
    fn invoquer(&mut self, dimension: &str, genre: &str, pos: [f64; 3], nbt: Compound);
    fn tinter(&mut self, pos: [f64; 3]);
}

struct Serveur<'a>(&'a mut dyn ServerHost);

impl Serveur<'_> {
    fn joueur(&self, uuid: u128) -> Option<PlayerRef> {
        let joueurs = self.0.players().server_players();
        joueurs.into_iter().find(|p| p.uuid() == uuid)
    }
}

impl Monde for Serveur<'_> {
    fn joueurs(&self) -> Vec<Joueur> {
        let host: &dyn Host = &*self.0;
        self.0
            .players()
            .server_players()
            .into_iter()
            .filter(|p| p.is_fake(host) != Some(true))
            .filter_map(|p| {
                Some(Joueur {
                    uuid: p.uuid(),
                    dimension: p.level(host)?.dimension().id(host)?,
                    position: p.entity().position(host)?,
                    vivant: host
                        .living(p.entity())
                        .and_then(|l| l.health(host))
                        .is_some_and(|sante| sante > 0.0),
                    spectateur: p.is_spectator(host) == Some(true),
                })
            })
            .collect()
    }

    fn donnees(&self, joueur: u128) -> Option<Compound> {
        self.joueur(joueur)?.persistent_data(&*self.0)
    }

    fn garder_donnees(&mut self, joueur: u128, donnees: Compound) -> bool {
        self.joueur(joueur)
            .is_some_and(|p| p.set_persistent_data(self.0, donnees).is_ok())
    }

    fn donner(&mut self, joueur: u128, objet: &str, nombre: u32) -> bool {
        let Some(joueur) = self.joueur(joueur) else {
            return false;
        };
        Identifier::parse(objet)
            .ok()
            .and_then(|id| self.0.item_key(&id))
            .and_then(|cle| ItemStack::new(cle, nombre))
            .is_some_and(|pile| joueur.give_stack(self.0, pile).is_ok())
    }

    fn dire(&mut self, joueur: u128, ligne: Text) {
        if let Some(joueur) = self.joueur(joueur) {
            let _ = joueur.tell(self.0, ligne);
        }
    }

    fn annoncer(&mut self, ligne: Text) {
        let _ = self.0.messages().broadcast(ligne);
    }

    fn air(&self, pos: [i32; 3]) -> bool {
        let host: &dyn Host = &*self.0;
        host.level(SURFACE)
            .and_then(|surface| surface.block(host, pos))
            .is_some_and(|bloc| {
                matches!(
                    bloc.id(host).as_str(),
                    "minecraft:air" | "minecraft:cave_air"
                )
            })
    }

    fn invoquer(&mut self, dimension: &str, genre: &str, pos: [f64; 3], nbt: Compound) {
        let _ = self.0.summon(dimension, genre, pos, nbt);
    }

    fn tinter(&mut self, pos: [f64; 3]) {
        if let Some(surface) = self.0.level(SURFACE) {
            let son = "minecraft:block.note_block.bell";
            let _ = surface.play_sound(self.0, son, pos, SoundSource::Players, 1.0, 1.4);
        }
    }
}

// --- L'horloge ---------------------------------------------------------------

/// Un instant du calendrier réel, à l'heure de Paris.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub annee: i32,
    pub mois: u32,
    pub jour: u32,
    /// Secondes depuis minuit.
    pub seconde: u32,
    /// Secondes Unix.
    pub unix: i64,
}

impl Moment {
    /// L'heure d'hiver (UTC+1) : tous les événements tombent en hiver.
    pub fn depuis_unix(unix: i64) -> Self {
        let local = unix + 3600;
        // `civil_from_days` de Howard Hinnant.
        let z = local.div_euclid(86_400) + 719_468;
        let ere = z.div_euclid(146_097);
        let jde = z.rem_euclid(146_097);
        let ade = (jde - jde / 1460 + jde / 36_524 - jde / 146_096) / 365;
        let jda = jde - (365 * ade + ade / 4 - ade / 100);
        let mp = (5 * jda + 2) / 153;
        let mois = if mp < 10 { mp + 3 } else { mp - 9 };
        Self {
            annee: (ade + ere * 400 + i64::from(mois <= 2)) as i32,
            mois: mois as u32,
            jour: (jda - (153 * mp + 2) / 5 + 1) as u32,
            seconde: local.rem_euclid(86_400) as u32,
            unix,
        }
    }

    /// `aaaammjj`.
    fn date(self) -> i32 {
        self.annee * 10_000 + (self.mois * 100 + self.jour) as i32
    }
}

fn maintenant() -> Moment {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    Moment::depuis_unix(unix)
}

// --- Les règles --------------------------------------------------------------

/// Le jour du calendrier, du 1er au 31 décembre.
pub fn jour_avent(m: Moment) -> Option<u32> {
    (m.mois == 12).then_some(m.jour)
}

pub fn jour_de_pluie(m: Moment) -> bool {
    m.mois == 12 && matches!(m.jour, 24 | 25)
}

/// Les premières minutes du 1er janvier.
pub fn heure_des_feux(m: Moment) -> bool {
    m.mois == 1 && m.jour == 1 && m.seconde < DUREE_FEUX
}

/// Les cinq dernières minutes de l'année.
fn veille_des_feux(m: Moment) -> bool {
    m.mois == 12 && m.jour == 31 && m.seconde >= 86_400 - 300
}

/// Ce qu'un joueur a déjà reçu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suivi {
    /// L'année du calendrier en cours : il repart à zéro à la suivante.
    annee: i32,
    /// Le bit `j - 1` pour chaque jour `j` ouvert.
    jours: u32,
    /// La dernière année dont le joueur a vu les feux.
    feux_annee: i32,
    pluie_date: i32,
    pluie_nombre: u32,
    pluie_creneau: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ouverture {
    HorsDecembre,
    DejaOuvert,
    /// Les jours ouverts : celui d'aujourd'hui, puis les rattrapés, du plus
    /// récent au plus ancien.
    Ouverts(Vec<u32>),
}

impl Suivi {
    fn ouvert(&self, annee: i32, jour: u32) -> bool {
        self.annee == annee && self.jours & (1 << (jour - 1)) != 0
    }

    /// Ouvre la case du jour et rattrape les plus récentes manquées.
    pub fn ouvrir(&mut self, m: Moment) -> Ouverture {
        let Some(jour) = jour_avent(m) else {
            return Ouverture::HorsDecembre;
        };
        if self.ouvert(m.annee, jour) {
            return Ouverture::DejaOuvert;
        }
        if self.annee != m.annee {
            self.annee = m.annee;
            self.jours = 0;
        }
        self.jours |= 1 << (jour - 1);
        let mut ouverts = vec![jour];
        for manque in (1..jour).rev() {
            if ouverts.len() > RATTRAPAGE_PAR_JOUR {
                break;
            }
            if !self.ouvert(m.annee, manque) {
                self.jours |= 1 << (manque - 1);
                ouverts.push(manque);
            }
        }
        Ouverture::Ouverts(ouverts)
    }

    /// Les cases passées encore fermées.
    fn manques(&self, m: Moment) -> usize {
        jour_avent(m).map_or(0, |jour| {
            (1..jour).filter(|j| !self.ouvert(m.annee, *j)).count()
        })
    }

    /// Compte une pluie de cadeaux si le joueur y a droit maintenant.
    pub fn prendre_pluie(&mut self, m: Moment) -> bool {
        if !jour_de_pluie(m) {
            return false;
        }
        let creneau = m.unix.div_euclid(CRENEAU_PLUIE) as i32;
        if self.pluie_date != m.date() {
            self.pluie_date = m.date();
            self.pluie_nombre = 0;
        }
        if self.pluie_creneau == creneau || self.pluie_nombre >= PLUIES_MAX {
            return false;
        }
        self.pluie_creneau = creneau;
        self.pluie_nombre += 1;
        true
    }

    fn encoder(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("annee".into(), Tag::Int(self.annee));
        c.insert("jours".into(), Tag::Int(self.jours as i32));
        c.insert("feux_annee".into(), Tag::Int(self.feux_annee));
        c.insert("pluie_date".into(), Tag::Int(self.pluie_date));
        c.insert("pluie_nombre".into(), Tag::Int(self.pluie_nombre as i32));
        c.insert("pluie_creneau".into(), Tag::Int(self.pluie_creneau));
        c
    }

    fn decoder(c: &Compound) -> Self {
        let entier = |cle: &str| match c.get(&cle.into()) {
            Some(Tag::Int(n)) => *n,
            _ => 0,
        };
        Self {
            annee: entier("annee"),
            jours: entier("jours") as u32,
            feux_annee: entier("feux_annee"),
            pluie_date: entier("pluie_date"),
            pluie_nombre: entier("pluie_nombre") as u32,
            pluie_creneau: entier("pluie_creneau"),
        }
    }
}

type Lot = &'static [(&'static str, u32)];

/// Le contenu de la case `jour` : de quoi manger, bâtir et explorer, un peu
/// mieux les grands jours. Aucune arme.
pub fn recompense(jour: u32) -> Lot {
    match jour {
        31 => &[("minecraft:firework_rocket", 32), ("minecraft:diamond", 3)],
        25 => &[
            ("minecraft:diamond", 5),
            ("minecraft:golden_apple", 2),
            ("minecraft:cake", 1),
        ],
        24 => &[
            ("minecraft:diamond", 3),
            ("minecraft:golden_apple", 1),
            ("minecraft:cookie", 16),
        ],
        6 => &[("minecraft:gold_ingot", 8), ("minecraft:cookie", 16)],
        j => match j % 7 {
            0 => &[("minecraft:diamond", 1), ("minecraft:pumpkin_pie", 4)],
            1 => &[("minecraft:cookie", 12), ("minecraft:torch", 32)],
            2 => &[("minecraft:iron_ingot", 8), ("minecraft:sweet_berries", 8)],
            3 => &[("minecraft:experience_bottle", 8)],
            4 => &[
                ("minecraft:golden_carrot", 8),
                ("minecraft:spruce_sapling", 4),
            ],
            5 => &[("minecraft:emerald", 4), ("minecraft:bread", 8)],
            _ => &[("minecraft:lapis_lazuli", 12), ("minecraft:ender_pearl", 2)],
        },
    }
}

/// Un cadeau de la pluie, d'après un tirage.
pub fn cadeau(tirage: u64) -> (&'static str, u32) {
    const TABLE: [(&str, u32); 10] = [
        ("minecraft:cookie", 6),
        ("minecraft:cookie", 6),
        ("minecraft:pumpkin_pie", 2),
        ("minecraft:snowball", 8),
        ("minecraft:golden_carrot", 3),
        ("minecraft:iron_ingot", 4),
        ("minecraft:gold_ingot", 3),
        ("minecraft:experience_bottle", 3),
        ("minecraft:emerald", 2),
        ("minecraft:diamond", 1),
    ];
    TABLE[(tirage % TABLE.len() as u64) as usize]
}

/// Un mélange peu coûteux, pour disperser les cadeaux et les fusées.
fn melange(a: u64) -> u64 {
    let mut h = a.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^ (h >> 29)
}

/// Un écart de -`rayon` à +`rayon` blocs.
fn ecart(tirage: u64, rayon: u64) -> i32 {
    (tirage % (2 * rayon + 1)) as i32 - rayon as i32
}

// --- En jeu --------------------------------------------------------------------

/// Ce qui ne survit pas au redémarrage : les demandes en cours et les annonces.
#[derive(Default)]
struct Etat {
    ticks: u32,
    /// Les joueurs qui ont tapé `/avent`.
    demandes: Vec<u128>,
    /// La date du dernier rappel de chaque joueur.
    rappels: HashMap<u128, i32>,
    /// La date des dernières annonces.
    annonce_veille: i32,
    annonce_feux: i32,
    /// Essais demandés par un opérateur.
    essai_pluie: bool,
    essai_feux: u32,
    /// Les fusées qui restent au bouquet du Nouvel An de chaque joueur.
    bouquets: HashMap<u128, u32>,
}

fn etat() -> MutexGuard<'static, Etat> {
    static ETAT: OnceLock<Mutex<Etat>> = OnceLock::new();
    ETAT.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn lire(host: &dyn Monde, joueur: u128) -> Option<Suivi> {
    let tout = host.donnees(joueur)?;
    let Some(Tag::Compound(garde)) = tout.get(&GARDE.into()) else {
        return Some(Suivi::default());
    };
    Some(match garde.get(&CLE.into()) {
        Some(Tag::Compound(c)) => Suivi::decoder(c),
        _ => Suivi::default(),
    })
}

/// Remplace le suivi du joueur sans toucher aux clés des autres mods.
fn ecrire(host: &mut dyn Monde, joueur: u128, suivi: &Suivi) -> bool {
    let Some(mut tout) = host.donnees(joueur) else {
        return false;
    };
    let mut garde = match tout.get(&GARDE.into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    garde.insert(CLE.into(), Tag::Compound(suivi.encoder()));
    tout.insert(GARDE.into(), Tag::Compound(garde));
    host.garder_donnees(joueur, tout)
}

fn poser_objet(host: &mut dyn Monde, dimension: &str, pos: [f64; 3], objet: &str, nombre: u32) {
    let mut item = Compound::new();
    item.insert("id".into(), Tag::String(objet.into()));
    item.insert("count".into(), Tag::Int(nombre as i32));
    let mut nbt = Compound::new();
    nbt.insert("Item".into(), Tag::Compound(item));
    host.invoquer(dimension, "minecraft:item", pos, nbt);
}

fn servir_avent(host: &mut dyn Monde, joueur: &Joueur, m: Moment) {
    let Some(mut suivi) = lire(host, joueur.uuid) else {
        host.dire(joueur.uuid, texte("indisponible", &[]));
        return;
    };
    let ouverts = match suivi.ouvrir(m) {
        Ouverture::HorsDecembre => {
            host.dire(joueur.uuid, texte("hors_decembre", &[]));
            return;
        }
        Ouverture::DejaOuvert => {
            let cle = if m.jour == 31 {
                "derniere"
            } else {
                "deja_ouvert"
            };
            host.dire(joueur.uuid, texte(cle, &[]));
            return;
        }
        Ouverture::Ouverts(jours) => jours,
    };
    // Écrit avant de donner : une panne ne peut pas offrir deux fois.
    if !ecrire(host, joueur.uuid, &suivi) {
        host.dire(joueur.uuid, texte("indisponible", &[]));
        return;
    }
    let mut par_terre = false;
    for jour in &ouverts {
        for (objet, nombre) in recompense(*jour) {
            if !host.donner(joueur.uuid, objet, *nombre) {
                par_terre = true;
                let [x, y, z] = joueur.position;
                poser_objet(host, &joueur.dimension, [x, y + 0.5, z], objet, *nombre);
            }
        }
    }
    host.dire(joueur.uuid, texte("ouverte", &[ouverts[0].to_string()]));
    if ouverts.len() > 1 {
        let liste: Vec<String> = ouverts[1..].iter().map(u32::to_string).collect();
        host.dire(joueur.uuid, texte("rattrapes", &[liste.join(", ")]));
        let manques = suivi.manques(m);
        if manques > 0 {
            host.dire(joueur.uuid, texte("reste", &[manques.to_string()]));
        }
    }
    if par_terre {
        host.dire(joueur.uuid, texte("par_terre", &[]));
    }
}

fn pluie(host: &mut dyn Monde, joueur: &Joueur, graine: u64) {
    let pieds = joueur.position;
    for i in 0..CADEAUX_PAR_PLUIE {
        let t = melange(graine ^ joueur.uuid as u64 ^ (i << 56));
        let (objet, nombre) = cadeau(t >> 32);
        let bloc = [
            pieds[0].floor() as i32 + ecart(t, 4),
            pieds[1].floor() as i32,
            pieds[2].floor() as i32 + ecart(t >> 8, 4),
        ];
        // À ciel ouvert le cadeau tombe ; sous terre il apparaît aux pieds.
        let libre = (0..=HAUTEUR_PLUIE).all(|dy| host.air([bloc[0], bloc[1] + dy, bloc[2]]));
        let pos = if libre {
            [
                f64::from(bloc[0]) + 0.5,
                f64::from(bloc[1] + HAUTEUR_PLUIE),
                f64::from(bloc[2]) + 0.5,
            ]
        } else {
            [pieds[0], pieds[1] + 0.5, pieds[2]]
        };
        poser_objet(host, SURFACE, pos, objet, nombre);
    }
    host.tinter(pieds);
    host.dire(joueur.uuid, texte("pluie", &[]));
}

fn fusee(host: &mut dyn Monde, joueur: &Joueur, graine: u64) {
    const COULEURS: [i32; 6] = [0xFF3030, 0x30C030, 0xFFD700, 0xFFFFFF, 0x3080FF, 0xC040FF];
    const FORMES: [&str; 4] = ["large_ball", "star", "burst", "small_ball"];
    let t = melange(graine ^ joueur.uuid as u64);
    let couleur = |n: u64| COULEURS[(n % COULEURS.len() as u64) as usize];
    let mut explosion = Compound::new();
    explosion.insert(
        "shape".into(),
        Tag::String(FORMES[(t >> 40) as usize % FORMES.len()].into()),
    );
    explosion.insert(
        "colors".into(),
        Tag::IntArray(vec![couleur(t >> 16), couleur(t >> 24)]),
    );
    explosion.insert("has_trail".into(), Tag::Byte(1));
    let mut feux = Compound::new();
    feux.insert("flight_duration".into(), Tag::Byte(1));
    feux.insert(
        "explosions".into(),
        Tag::List(vec![Tag::Compound(explosion)]),
    );
    let mut composants = Compound::new();
    composants.insert("minecraft:fireworks".into(), Tag::Compound(feux));
    let mut item = Compound::new();
    item.insert("id".into(), Tag::String("minecraft:firework_rocket".into()));
    item.insert("count".into(), Tag::Int(1));
    item.insert("components".into(), Tag::Compound(composants));
    let mut nbt = Compound::new();
    nbt.insert("FireworksItem".into(), Tag::Compound(item));
    nbt.insert("LifeTime".into(), Tag::Int(20 + (t >> 48) as i32 % 12));
    let [x, y, z] = joueur.position;
    let pos = [
        x + f64::from(ecart(t, 12)),
        y + HAUTEUR_FUSEE,
        z + f64::from(ecart(t >> 8, 12)),
    ];
    host.invoquer(SURFACE, "minecraft:firework_rocket", pos, nbt);
}

/// À chaque tick de la surface.
pub fn tick(host: &mut dyn ServerHost) {
    avancer(&mut Serveur(host), &mut etat(), maintenant());
}

fn avancer(host: &mut dyn Monde, etat: &mut Etat, m: Moment) {
    etat.ticks = etat.ticks.wrapping_add(1);
    let demandes = std::mem::take(&mut etat.demandes);
    let seconde = etat.ticks % 20 == 0;
    let essai_feux = etat.essai_feux > 0;
    etat.essai_feux = etat.essai_feux.saturating_sub(1);
    let pour_tous = essai_feux || heure_des_feux(m);
    let salve = etat.ticks % TICKS_FUSEE == 0 && (pour_tous || !etat.bouquets.is_empty());
    if demandes.is_empty() && !seconde && !salve {
        return;
    }
    let joueurs = host.joueurs();
    for joueur in joueurs.iter().filter(|p| demandes.contains(&p.uuid)) {
        servir_avent(host, joueur, m);
    }
    let dehors = |p: &&Joueur| p.dimension == SURFACE && p.vivant && !p.spectateur;
    if salve {
        for joueur in joueurs.iter().filter(dehors) {
            let reste = etat.bouquets.get_mut(&joueur.uuid);
            if !pour_tous && reste.is_none() {
                continue;
            }
            if let Some(reste) = reste {
                *reste = reste.saturating_sub(1);
            }
            fusee(host, joueur, m.unix as u64 ^ (u64::from(etat.ticks) << 32));
        }
        etat.bouquets
            .retain(|uuid, reste| *reste > 0 && joueurs.iter().any(|p| p.uuid == *uuid));
    }
    if !seconde {
        return;
    }
    if veille_des_feux(m) && etat.annonce_veille != m.date() {
        etat.annonce_veille = m.date();
        host.annoncer(texte("veille", &[]));
    }
    if heure_des_feux(m) && etat.annonce_feux != m.date() {
        etat.annonce_feux = m.date();
        host.annoncer(texte("bonne_annee", &[m.annee.to_string()]));
    }
    // Qui n'était pas là à minuit a son bouquet au premier passage dehors.
    if m.mois == 1 && m.jour == 1 {
        for joueur in joueurs.iter().filter(dehors) {
            let Some(mut suivi) = lire(host, joueur.uuid) else {
                continue;
            };
            if suivi.feux_annee == m.annee {
                continue;
            }
            suivi.feux_annee = m.annee;
            if ecrire(host, joueur.uuid, &suivi) && !heure_des_feux(m) {
                etat.bouquets.insert(joueur.uuid, FUSEES_BOUQUET);
                host.dire(joueur.uuid, texte("bouquet", &[m.annee.to_string()]));
            }
        }
    }
    if jour_avent(m).is_some() {
        for joueur in &joueurs {
            if etat.rappels.insert(joueur.uuid, m.date()) == Some(m.date()) {
                continue;
            }
            if lire(host, joueur.uuid).is_some_and(|s| !s.ouvert(m.annee, m.jour)) {
                host.dire(joueur.uuid, texte("rappel", &[m.jour.to_string()]));
            }
        }
    }
    let essai = std::mem::take(&mut etat.essai_pluie);
    if essai || jour_de_pluie(m) {
        for joueur in joueurs.iter().filter(dehors) {
            if !essai {
                let Some(mut suivi) = lire(host, joueur.uuid) else {
                    continue;
                };
                if !suivi.prendre_pluie(m) || !ecrire(host, joueur.uuid, &suivi) {
                    continue;
                }
            }
            pluie(host, joueur, m.unix as u64);
        }
    }
}

// --- Les commandes ---------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
enum Commande {
    Ouvrir,
    EssaiPluie,
    EssaiFeux,
}

/// `None` : la commande n'est pas pour ce mod.
fn commande(mots: &[String]) -> Option<Commande> {
    let mots: Vec<&str> = mots.iter().map(String::as_str).collect();
    match mots[..] {
        ["avent" | "advent"] => Some(Commande::Ouvrir),
        ["avent" | "advent", "test", "gifts"] => Some(Commande::EssaiPluie),
        ["avent" | "advent", "test", "fireworks"] => Some(Commande::EssaiFeux),
        _ => None,
    }
}

pub fn register_commands(commandes: &mut Vec<Command>) {
    commandes.push(Command::new("avent").alias("advent"));
    commandes.push(Command::op("avent test gifts", 2));
    commandes.push(Command::op("avent test fireworks", 2));
}

/// Le serveur a déjà vérifié la syntaxe et le niveau d'opérateur.
pub fn run_mod_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let Some(commande) = commande(&event.command.literals) else {
        return Flow::Continue;
    };
    let reponse = match commande {
        // La case est ouverte au tick suivant, hors de la commande.
        Commande::Ouvrir => match event.command.player() {
            Some(joueur) => {
                let mut etat = etat();
                if !etat.demandes.contains(&joueur.uuid()) {
                    etat.demandes.push(joueur.uuid());
                }
                return Flow::Cancel;
            }
            None => "joueurs",
        },
        Commande::EssaiPluie => {
            etat().essai_pluie = true;
            "essai_cadeaux"
        }
        Commande::EssaiFeux => {
            etat().essai_feux = 15 * 20;
            "essai_feux"
        }
    };
    let _ = host.commands().feedback(texte(reponse, &[]));
    Flow::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1er décembre 2026, minuit à Paris.
    const PREMIER_DECEMBRE: i64 = 20_788 * 86_400 - 3600;
    const JOUEUR: u128 = 0xCAFE;

    fn decembre(jour: i64, heure: i64) -> Moment {
        Moment::depuis_unix(PREMIER_DECEMBRE + (jour - 1) * 86_400 + heure * 3600)
    }

    #[derive(Default)]
    struct Faux {
        joueurs: Vec<Joueur>,
        donnees: Compound,
        donnes: Vec<(String, u32)>,
        invoques: Vec<String>,
        dits: Vec<String>,
        annonces: Vec<String>,
        plein: bool,
        ecriture_refusee: bool,
    }

    impl Monde for Faux {
        fn joueurs(&self) -> Vec<Joueur> {
            self.joueurs.clone()
        }
        fn donnees(&self, _: u128) -> Option<Compound> {
            Some(self.donnees.clone())
        }
        fn garder_donnees(&mut self, _: u128, donnees: Compound) -> bool {
            if self.ecriture_refusee {
                return false;
            }
            self.donnees = donnees;
            true
        }
        fn donner(&mut self, _: u128, objet: &str, nombre: u32) -> bool {
            if self.plein {
                return false;
            }
            self.donnes.push((objet.to_owned(), nombre));
            true
        }
        fn dire(&mut self, _: u128, ligne: Text) {
            self.dits.push(ligne.plain());
        }
        fn annoncer(&mut self, ligne: Text) {
            self.annonces.push(ligne.plain());
        }
        fn air(&self, _: [i32; 3]) -> bool {
            true
        }
        fn invoquer(&mut self, _: &str, genre: &str, _: [f64; 3], _: Compound) {
            self.invoques.push(genre.to_owned());
        }
        fn tinter(&mut self, _: [f64; 3]) {}
    }

    fn monde() -> Faux {
        Faux {
            joueurs: vec![Joueur {
                uuid: JOUEUR,
                dimension: SURFACE.to_owned(),
                position: [0.0, 64.0, 0.0],
                vivant: true,
                spectateur: false,
            }],
            ..Faux::default()
        }
    }

    /// `/avent` tapé puis servi au tick suivant ; un état neuf à chaque fois,
    /// comme après un redémarrage du serveur.
    fn avent(host: &mut Faux, m: Moment) {
        let mut etat = Etat {
            demandes: vec![JOUEUR],
            ..Etat::default()
        };
        avancer(host, &mut etat, m);
        assert!(etat.demandes.is_empty());
    }

    fn secondes(host: &mut Faux, etat: &mut Etat, m: Moment, nombre: u32) {
        for _ in 0..nombre * 20 {
            avancer(host, etat, m);
        }
    }

    #[test]
    fn la_date_est_celle_de_paris() {
        let m = decembre(24, 0);
        assert_eq!((m.annee, m.mois, m.jour, m.seconde), (2026, 12, 24, 0));
        let avant = Moment::depuis_unix(m.unix - 1);
        assert_eq!((avant.mois, avant.jour, avant.seconde), (12, 23, 86_399));
    }

    #[test]
    fn un_jour_deja_pris_ne_redonne_rien_meme_apres_un_redemarrage() {
        let mut host = monde();
        avent(&mut host, decembre(1, 9));
        let recus = host.donnes.len();
        assert_eq!(recus, recompense(1).len());
        avent(&mut host, decembre(1, 23));
        assert_eq!(host.donnes.len(), recus);
        assert!(host.dits.last().unwrap().contains("already opened"));
    }

    #[test]
    fn le_passage_de_minuit_ouvre_la_case_suivante() {
        let mut suivi = Suivi::default();
        let minuit = decembre(2, 0);
        let avant = Moment::depuis_unix(minuit.unix - 1);
        assert_eq!(suivi.ouvrir(avant), Ouverture::Ouverts(vec![1]));
        assert_eq!(suivi.ouvrir(avant), Ouverture::DejaOuvert);
        assert_eq!(suivi.ouvrir(minuit), Ouverture::Ouverts(vec![2]));
    }

    #[test]
    fn un_ami_arrive_tard_retrouve_tout_son_calendrier() {
        let mut suivi = Suivi::default();
        assert_eq!(
            suivi.ouvrir(decembre(23, 12)),
            Ouverture::Ouverts(vec![23, 22, 21, 20])
        );
        assert_eq!(suivi.manques(decembre(23, 12)), 19);
        assert_eq!(suivi.ouvrir(decembre(23, 18)), Ouverture::DejaOuvert);
        for jour in 24..=31 {
            assert!(matches!(
                suivi.ouvrir(decembre(jour, 12)),
                Ouverture::Ouverts(_)
            ));
        }
        assert_eq!(suivi.jours.count_ones(), 31, "toutes les cases");
    }

    #[test]
    fn le_bouquet_attend_le_premier_passage_dehors_du_premier_janvier() {
        let mut host = monde();
        let mut etat = Etat::default();
        let midi = decembre(32, 12);
        host.joueurs[0].dimension = "minecraft:the_nether".to_owned();
        secondes(&mut host, &mut etat, midi, 5);
        assert!(host.invoques.is_empty(), "rien tant qu'il n'est pas dehors");
        host.joueurs[0].dimension = SURFACE.to_owned();
        secondes(&mut host, &mut etat, midi, 60);
        assert_eq!(host.invoques.len(), FUSEES_BOUQUET as usize);
        // Une seule fois, même après un redémarrage, et plus le lendemain.
        secondes(&mut host, &mut Etat::default(), midi, 5);
        secondes(&mut host, &mut Etat::default(), decembre(33, 12), 5);
        assert_eq!(host.invoques.len(), FUSEES_BOUQUET as usize);
    }

    #[test]
    fn rien_hors_decembre() {
        let mut host = monde();
        for m in [decembre(0, 12), decembre(32, 12)] {
            assert_ne!(m.mois, 12);
            avent(&mut host, m);
        }
        assert!(host.donnes.is_empty());
        assert!(host.donnees.is_empty());
        assert!(
            host.dits
                .iter()
                .all(|d| d.contains("from December 1 to 31"))
        );
    }

    #[test]
    fn le_calendrier_repart_a_zero_l_annee_suivante() {
        let mut suivi = Suivi::default();
        suivi.ouvrir(decembre(10, 12));
        let an_prochain = Moment::depuis_unix(decembre(5, 12).unix + 365 * 86_400);
        assert_eq!((an_prochain.annee, an_prochain.jour), (2027, 5));
        assert_eq!(
            suivi.ouvrir(an_prochain),
            Ouverture::Ouverts(vec![5, 4, 3, 2])
        );
    }

    #[test]
    fn le_suivi_se_relit_et_garde_les_cles_des_autres_mods() {
        let mut host = monde();
        host.donnees.insert("autre:mod".into(), Tag::Int(7));
        let mut garde = Compound::new();
        garde.insert("autre:garde".into(), Tag::Int(8));
        host.donnees.insert(GARDE.into(), Tag::Compound(garde));
        let mut suivi = Suivi::default();
        suivi.ouvrir(decembre(31, 12));
        suivi.prendre_pluie(decembre(25, 12));
        assert!(ecrire(&mut host, JOUEUR, &suivi));
        assert_eq!(lire(&host, JOUEUR), Some(suivi));
        assert_eq!(host.donnees.get(&"autre:mod".into()), Some(&Tag::Int(7)));
        // Rangé dans le groupe qui survit à la mort, à côté des autres mods.
        let Some(Tag::Compound(garde)) = host.donnees.get(&GARDE.into()) else {
            panic!("le groupe gardé");
        };
        assert_eq!(garde.get(&"autre:garde".into()), Some(&Tag::Int(8)));
        assert!(garde.get(&CLE.into()).is_some());
    }

    #[test]
    fn rien_n_est_donne_si_la_sauvegarde_echoue() {
        let mut host = monde();
        host.ecriture_refusee = true;
        avent(&mut host, decembre(3, 12));
        assert!(host.donnes.is_empty() && host.invoques.is_empty());
    }

    #[test]
    fn un_inventaire_plein_pose_les_objets_au_sol() {
        let mut host = monde();
        host.plein = true;
        avent(&mut host, decembre(1, 12));
        assert_eq!(host.invoques, vec!["minecraft:item"; recompense(1).len()]);
    }

    #[test]
    fn chaque_case_a_un_cadeau_et_aucune_arme() {
        let objets = (1..=31)
            .flat_map(|j| {
                assert!(!recompense(j).is_empty(), "case {j}");
                recompense(j).iter().copied()
            })
            .chain((0..10).map(cadeau));
        for (objet, nombre) in objets {
            assert!((1..=64).contains(&nombre), "{objet}");
            assert!(objet.starts_with("minecraft:"), "{objet}");
            for arme in [
                "sword",
                "_axe",
                "bow",
                "trident",
                "mace",
                "spear",
                "netherite",
            ] {
                assert!(!objet.contains(arme), "{objet}");
            }
        }
    }

    #[test]
    fn la_pluie_tombe_une_fois_par_demi_heure_les_24_et_25() {
        let mut host = monde();
        let mut etat = Etat::default();
        secondes(&mut host, &mut etat, decembre(23, 12), 2);
        assert!(host.invoques.is_empty());
        secondes(&mut host, &mut etat, decembre(24, 12), 5);
        assert_eq!(host.invoques.len(), CADEAUX_PAR_PLUIE as usize);
        // Un redémarrage dans la même demi-heure ne la relance pas.
        secondes(&mut host, &mut Etat::default(), decembre(24, 12), 5);
        assert_eq!(host.invoques.len(), CADEAUX_PAR_PLUIE as usize);
        secondes(&mut host, &mut etat, decembre(24, 13), 5);
        assert_eq!(host.invoques.len(), 2 * CADEAUX_PAR_PLUIE as usize);
        secondes(&mut host, &mut etat, decembre(26, 12), 5);
        assert_eq!(host.invoques.len(), 2 * CADEAUX_PAR_PLUIE as usize);
    }

    #[test]
    fn les_pluies_sont_limitees_par_jour() {
        let mut suivi = Suivi::default();
        let prises = |suivi: &mut Suivi, jour| {
            (0..24)
                .filter(|h| suivi.prendre_pluie(decembre(jour, *h)))
                .count()
        };
        assert_eq!(prises(&mut suivi, 24), PLUIES_MAX as usize);
        assert_eq!(prises(&mut suivi, 25), PLUIES_MAX as usize);
        assert_eq!(prises(&mut suivi, 26), 0);
    }

    #[test]
    fn les_feux_partent_a_minuit_et_s_arretent() {
        let mut host = monde();
        let mut etat = Etat::default();
        let minuit = decembre(32, 0);
        secondes(
            &mut host,
            &mut etat,
            Moment::depuis_unix(minuit.unix - 1),
            3,
        );
        assert!(host.invoques.is_empty());
        assert_eq!(host.annonces.len(), 1);
        secondes(&mut host, &mut etat, minuit, 3);
        assert_eq!(host.invoques, vec!["minecraft:firework_rocket"; 2]);
        assert_eq!(host.annonces.len(), 2);
        assert!(host.annonces[1].contains("Happy New Year 2027"));
        let fin = Moment::depuis_unix(minuit.unix + i64::from(DUREE_FEUX));
        secondes(&mut host, &mut etat, fin, 3);
        assert_eq!(host.invoques.len(), 2);
    }

    #[test]
    fn la_commande_ne_prend_que_ses_lignes() {
        let commande = |ligne: &str| {
            let mots: Vec<String> = ligne.split(' ').map(str::to_owned).collect();
            super::commande(&mots)
        };
        assert_eq!(commande("avent"), Some(Commande::Ouvrir));
        assert_eq!(commande("advent"), Some(Commande::Ouvrir));
        assert_eq!(commande("avent test fireworks"), Some(Commande::EssaiFeux));
        assert_eq!(commande("avent test gifts"), Some(Commande::EssaiPluie));
        assert_eq!(commande("avent demain"), None);
        assert_eq!(commande("noel gifts"), None);
        assert_eq!(commande("aventure"), None);
    }

    #[test]
    fn chaque_message_est_dans_les_deux_langues() {
        let anglais = include_str!("../assets/pere_fouettard/lang/en_us.json");
        let francais = include_str!("../assets/pere_fouettard/lang/fr_fr.json");
        for (cle, texte) in TEXTES {
            let cle = format!("\"noel.pere_fouettard.{cle}\": \"");
            assert!(anglais.contains(&format!("{cle}{texte}\"")), "{cle}");
            assert!(francais.contains(&cle), "{cle}");
        }
    }
}
