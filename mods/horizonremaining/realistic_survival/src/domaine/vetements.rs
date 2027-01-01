//! Isolation froide et ventilation des pièces portées (§6.1), avec les doublures et l'enduit cousus
//! sur une pièce (lot A2).

/// Ce qu'apporte une pièce portée.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Piece {
    /// Garde la chaleur.
    pub isolation: f32,
    /// Évacue la chaleur.
    pub ventilation: f32,
    /// Métal : glace par grand froid.
    pub metal: bool,
    /// Enduite : protège de la pluie le quart du corps (les quatre pièces : mouillure divisée par 3).
    pub impermeable: bool,
    /// Couvre la tête contre le soleil.
    pub couvre_tete: bool,
}

/// Les vêtements du mod : ceux du lot A2 et le casque de scaphandre du lot C. La seule liste ; le
/// générateur range les mêmes dans l'onglet Combat (test `la_liste_des_vetements_suit_les_onglets`).
pub const VETEMENTS_DU_MOD: [&str; 9] = [
    "realistic_survival:linen_shirt",
    "realistic_survival:linen_trousers",
    "realistic_survival:linen_hat",
    "realistic_survival:linen_boots",
    "realistic_survival:straw_hat",
    "realistic_survival:fur_coat",
    "realistic_survival:fur_hat",
    "realistic_survival:fur_boots",
    "realistic_survival:diving_helmet",
];

/// Un vêtement du mod (fait pour être doublé), par opposition aux armures du jeu.
pub fn est_vetement_du_mod(id: &str) -> bool {
    VETEMENTS_DU_MOD.contains(&id)
}

/// Isolation d'une pièce, doublure comprise, au plus (arbitrage B1 du lot A2) : un manteau de
/// fourrure doublé de fourrure n'en donne pas plus.
pub const ISOLATION_MAX_PIECE: f32 = 8.0;

/// Valeurs d'une pièce d'après l'identifiant de l'objet. `None` : l'objet ne compte pas. Les
/// armures du jeu ne comptent que sous leur nom `minecraft:` (revue F8) : un objet d'un autre mod
/// nommé `autre:iron_helmet` n'est pas une armure de fer.
pub fn piece(id: &str) -> Option<Piece> {
    let nom = id.strip_prefix("minecraft:").unwrap_or(id);
    // Le chapeau de lin ventile sans arrêter le soleil (revue E12) ; le chapeau de paille et le
    // chapeau fourré couvrent la tête.
    let tete = nom.ends_with("_helmet") || matches!(nom, "realistic_survival:straw_hat" | "realistic_survival:fur_hat");
    let armure = |nom: &str| {
        nom.ends_with("_helmet")
            || nom.ends_with("_chestplate")
            || nom.ends_with("_leggings")
            || nom.ends_with("_boots")
    };
    let mut p = if let Some(propre) = id.strip_prefix("realistic_survival:") {
        match propre {
            // Arbitrage B1 du lot A2 : la fourrure isole plus que le cahier ne disait (4 et 2), pour
            // qu'une tenue fourrée tienne l'hiver sans doublure.
            "fur_coat" => Piece {
                isolation: 6.0,
                ventilation: -2.0,
                ..Default::default()
            },
            "fur_hat" | "fur_boots" => Piece {
                isolation: 3.0,
                ventilation: -1.0,
                ..Default::default()
            },
            "linen_shirt" | "linen_trousers" | "linen_hat" | "linen_boots" => Piece {
                ventilation: 3.0,
                ..Default::default()
            },
            "straw_hat" => Piece {
                ventilation: 1.0,
                ..Default::default()
            },
            // Casque de scaphandre (lot C, §8.4) : cuivre et verre, il enferme la tête.
            "diving_helmet" => Piece {
                isolation: 1.0,
                ventilation: -2.0,
                ..Default::default()
            },
            _ => return None,
        }
    } else if !id.starts_with("minecraft:") {
        return None;
    } else if nom.starts_with("leather_") || nom.starts_with("chainmail_") {
        // Seules les quatre pièces portées comptent : pas l'armure de cheval ni d'autres objets.
        if !armure(nom) {
            return None;
        }
        if nom.starts_with("leather_") {
            Piece {
                isolation: 1.0,
                ..Default::default()
            }
        } else {
            Piece {
                ventilation: 1.0,
                ..Default::default()
            }
        }
    } else if nom.starts_with("iron_") || nom.starts_with("golden_") || nom.starts_with("copper_") {
        if !armure(nom) {
            return None;
        }
        Piece {
            ventilation: -1.0,
            metal: true,
            ..Default::default()
        }
    } else if nom.starts_with("diamond_") || nom.starts_with("netherite_") || nom == "turtle_helmet"
    {
        if !(tete || armure(nom)) {
            return None;
        }
        Piece::default()
    } else {
        return None;
    };
    p.couvre_tete = tete;
    Some(p)
}

/// Ce qui reste de la mouillure gagnée quand tout le corps est enduit : elle est divisée par 3 (§6.1).
pub const PROTECTION_ENDUIT: f32 = 1.0 / 3.0;

/// Nombre de pièces portées (tête, torse, jambes, pieds) : chaque pièce enduite couvre le quart du
/// corps.
pub const PIECES_PORTEES: f32 = 4.0;

/// Une doublure cousue dans une pièce (§6.1) : laine ou fourrure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doublure {
    Laine,
    Fourrure,
}

impl Doublure {
    /// Le nom gardé dans les données de l'objet.
    pub fn nom(self) -> &'static str {
        match self {
            Doublure::Laine => "laine",
            Doublure::Fourrure => "fourrure",
        }
    }

    /// La doublure d'après son nom gardé ; un nom inconnu n'est pas une doublure.
    pub fn depuis_nom(nom: &str) -> Option<Doublure> {
        match nom {
            "laine" => Some(Doublure::Laine),
            "fourrure" => Some(Doublure::Fourrure),
            _ => None,
        }
    }

    /// Isolation et ventilation ajoutées à un vêtement du mod : +2 et -1 pour la laine, +3 et -2
    /// pour la fourrure.
    pub fn valeurs(self) -> (f32, f32) {
        match self {
            Doublure::Laine => (2.0, -1.0),
            Doublure::Fourrure => (3.0, -2.0),
        }
    }

    /// Isolation et ventilation ajoutées à une pièce : entières sur un vêtement du mod ; sur une
    /// armure du jeu, la moitié de l'isolation, arrondie au-dessus (laine +1, fourrure +2), la
    /// ventilation entière (arbitrage B1 du lot A2).
    pub fn valeurs_sur(self, vetement_du_mod: bool) -> (f32, f32) {
        let (isolation, ventilation) = self.valeurs();
        if vetement_du_mod { (isolation, ventilation) } else { ((isolation / 2.0).ceil(), ventilation) }
    }
}

/// Ce qu'on coud sur une pièce, ou qu'on en retire à la cisaille.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ajout {
    Doublure(Doublure),
    Enduit,
}

/// Ventilation retirée par l'enduit (§6.1).
pub const VENTILATION_ENDUIT: f32 = -1.0;

/// Les couches cousues sur une pièce : une doublure au plus, un enduit au plus. Seule la sorte est
/// gardée sur l'objet ; les valeurs viennent de cette table, si bien qu'un objet forgé n'apporte
/// jamais plus qu'une doublure de fourrure et un enduit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Couture {
    pub doublure: Option<Doublure>,
    pub enduit: bool,
}

impl Couture {
    /// Rien de cousu.
    pub fn est_vide(&self) -> bool {
        self.doublure.is_none() && !self.enduit
    }

    /// La pièce après avoir cousu `ajout` ; `None` si la place est prise (une doublure au plus, un
    /// enduit au plus : pour changer de doublure, on retire d'abord l'ancienne).
    pub fn poser(self, ajout: Ajout) -> Option<Couture> {
        match ajout {
            Ajout::Doublure(d) if self.doublure.is_none() => Some(Couture { doublure: Some(d), ..self }),
            Ajout::Enduit if !self.enduit => Some(Couture { enduit: true, ..self }),
            _ => None,
        }
    }

    /// La cisaille retire une couche à la fois : la doublure d'abord, puis l'enduit. Rend la pièce
    /// et la couche retirée ; `None` s'il n'y a rien à retirer.
    pub fn retirer(self) -> Option<(Couture, Ajout)> {
        if let Some(d) = self.doublure {
            Some((Couture { doublure: None, ..self }, Ajout::Doublure(d)))
        } else if self.enduit {
            Some((Couture { enduit: false, ..self }, Ajout::Enduit))
        } else {
            None
        }
    }
}

impl Couture {
    /// Ce que vaut la couture, pour garder la plus riche de deux pièces réparées l'une par l'autre
    /// (arbitrage B2) : la fourrure avant la laine, l'enduit en plus.
    pub fn richesse(self) -> u8 {
        let doublure = match self.doublure {
            Some(Doublure::Fourrure) => 2,
            Some(Doublure::Laine) => 1,
            None => 0,
        };
        doublure * 2 + u8::from(self.enduit)
    }

    /// La plus riche des deux coutures ; à égalité, la première (la pièce de gauche de l'enclume).
    pub fn plus_riche(self, autre: Couture) -> Couture {
        if autre.richesse() > self.richesse() { autre } else { self }
    }
}

/// La pièce accepte-t-elle cet ajout ? Le chapeau de paille et le casque de scaphandre ne
/// prennent que l'enduit (arbitrage B4) ; ce qui ne se porte pas ne prend rien.
pub fn accepte(id: &str, ajout: Ajout) -> bool {
    if piece(id).is_none() {
        return false;
    }
    match ajout {
        Ajout::Enduit => true,
        Ajout::Doublure(_) => !matches!(id, "realistic_survival:straw_hat" | "realistic_survival:diving_helmet"),
    }
}

/// Valeurs d'une pièce portée avec ce qui y est cousu. `None` : l'objet ne compte pas, et rien ne
/// s'y coud. Une couche que la pièce n'accepte pas (une doublure forgée sur un chapeau de paille)
/// ne compte pas ; l'isolation reste sous `ISOLATION_MAX_PIECE`.
pub fn piece_cousue(id: &str, couture: Couture) -> Option<Piece> {
    let mut p = piece(id)?;
    if let Some(d) = couture.doublure.filter(|d| accepte(id, Ajout::Doublure(*d))) {
        let (isolation, ventilation) = d.valeurs_sur(est_vetement_du_mod(id));
        p.isolation = (p.isolation + isolation).min(ISOLATION_MAX_PIECE);
        p.ventilation += ventilation;
    }
    if couture.enduit {
        p.ventilation += VENTILATION_ENDUIT;
        p.impermeable = true;
    }
    Some(p)
}

/// Bilan de l'équipement porté.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Equipement {
    pub isolation: f32,
    pub ventilation: f32,
    /// Part du corps couverte d'enduit, de 0 à 1 (un quart par pièce enduite).
    pub impermeable: f32,
    pub tete_couverte: bool,
}

/// Additionne les pièces. Sous -10 °C, chaque pièce de métal retire 1 d'isolation.
pub fn bilan(pieces: &[Piece], t_amb: f32) -> Equipement {
    let mut e = Equipement::default();
    for p in pieces {
        e.isolation += p.isolation;
        e.ventilation += p.ventilation;
        if p.metal && t_amb < -10.0 {
            e.isolation -= 1.0;
        }
        if p.impermeable {
            e.impermeable += 1.0 / PIECES_PORTEES;
        }
        e.tete_couverte |= p.couvre_tete;
    }
    e.impermeable = e.impermeable.min(1.0);
    e
}

/// Isolation froide utile : un manteau trempé perd jusqu'à 70 % de son effet.
pub fn isolation_utile(e: &Equipement, mouillure: f32) -> f32 {
    if e.isolation <= 0.0 {
        return e.isolation;
    }
    e.isolation * (1.0 - 0.7 * mouillure.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cuir_isole_et_les_mailles_ventilent() {
        assert_eq!(
            piece("minecraft:leather_chestplate").unwrap().isolation,
            1.0
        );
        assert_eq!(piece("minecraft:chainmail_boots").unwrap().ventilation, 1.0);
        assert!(piece("minecraft:iron_sword").is_none());
        assert!(piece("minecraft:stone").is_none());
    }

    #[test]
    fn le_metal_glace_par_grand_froid() {
        let fer = piece("minecraft:iron_chestplate").unwrap();
        assert_eq!(bilan(&[fer, fer], 0.0).isolation, 0.0);
        assert_eq!(bilan(&[fer, fer], -15.0).isolation, -2.0);
    }

    #[test]
    fn un_manteau_trempe_perd_70_pour_cent() {
        let e = bilan(&[piece("realistic_survival:fur_coat").unwrap()], 0.0);
        assert!((isolation_utile(&e, 1.0) - 1.8).abs() < 1e-4);
    }

    #[test]
    fn un_casque_couvre_la_tete() {
        let e = bilan(&[piece("minecraft:diamond_helmet").unwrap()], 20.0);
        assert!(e.tete_couverte);
    }

    #[test]
    fn le_casque_de_scaphandre_isole_et_etouffe() {
        let s = piece("realistic_survival:diving_helmet").unwrap();
        assert_eq!((s.isolation, s.ventilation, s.couvre_tete), (1.0, -2.0, true));
        assert!(piece("realistic_survival:filter_mask").is_none());
    }

    #[test]
    fn les_vetements_du_lot_a2_ont_les_valeurs_du_cahier() {
        let v = |id: &str| piece(id).map(|p| (p.isolation, p.ventilation, p.couvre_tete));
        // Arbitrage B1 : la fourrure monte (6 et 3 au lieu de 4 et 2).
        assert_eq!(v("realistic_survival:fur_coat"), Some((6.0, -2.0, false)));
        assert_eq!(v("realistic_survival:fur_hat"), Some((3.0, -1.0, true)));
        assert_eq!(v("realistic_survival:fur_boots"), Some((3.0, -1.0, false)));
        // Le lin ventile, le chapeau de lin compris, qui n'arrête pas le soleil (revue E12).
        for lin in ["linen_shirt", "linen_trousers", "linen_boots", "linen_hat"] {
            assert_eq!(v(&format!("realistic_survival:{lin}")), Some((0.0, 3.0, false)));
        }
        // Le chapeau de paille couvre la tête : il annule le soleil direct (§4).
        assert_eq!(v("realistic_survival:straw_hat"), Some((0.0, 1.0, true)));
    }

    #[test]
    fn une_doublure_s_ajoute_a_la_piece() {
        let laine = Couture { doublure: Some(Doublure::Laine), enduit: false };
        let fourrure = Couture { doublure: Some(Doublure::Fourrure), enduit: false };
        // Sur une armure du jeu, la moitié de l'isolation, arrondie au-dessus (arbitrage B1).
        let cuir = piece_cousue("minecraft:leather_chestplate", laine).unwrap();
        assert_eq!((cuir.isolation, cuir.ventilation), (2.0, -1.0));
        let fer = piece_cousue("minecraft:iron_helmet", fourrure).unwrap();
        assert_eq!((fer.isolation, fer.ventilation, fer.metal), (2.0, -3.0, true));
        // Sur un vêtement du mod, entière ; jamais plus de 8 par pièce.
        let lin = piece_cousue("realistic_survival:linen_shirt", laine).unwrap();
        assert_eq!((lin.isolation, lin.ventilation), (2.0, 2.0));
        let manteau = piece_cousue("realistic_survival:fur_coat", fourrure).unwrap();
        assert_eq!((manteau.isolation, manteau.ventilation), (ISOLATION_MAX_PIECE, -4.0));
        // Rien ne se coud sur ce qui n'est pas un vêtement.
        assert!(piece_cousue("minecraft:iron_sword", laine).is_none());
        assert_eq!(piece_cousue("minecraft:leather_boots", Couture::default()), piece("minecraft:leather_boots"));
    }

    #[test]
    fn l_enduit_protege_un_quart_du_corps_par_piece() {
        let enduit = Couture { doublure: None, enduit: true };
        let p = piece_cousue("realistic_survival:linen_shirt", enduit).unwrap();
        assert!(p.impermeable);
        assert_eq!(p.ventilation, 2.0);
        assert_eq!(bilan(&[p], 20.0).impermeable, 0.25);
        assert_eq!(bilan(&[p, p, p, p], 20.0).impermeable, 1.0);
        // Des pièces en trop (un autre mod) ne protègent pas plus qu'un corps entier.
        assert_eq!(bilan(&[p; 6], 20.0).impermeable, 1.0);
        assert_eq!(bilan(&[piece("minecraft:leather_boots").unwrap()], 20.0).impermeable, 0.0);
    }

    #[test]
    fn une_couche_a_la_fois() {
        let nue = Couture::default();
        let doublee = nue.poser(Ajout::Doublure(Doublure::Laine)).unwrap();
        // Une seule doublure : pour en changer, on retire d'abord l'ancienne.
        assert_eq!(doublee.poser(Ajout::Doublure(Doublure::Fourrure)), None);
        let complete = doublee.poser(Ajout::Enduit).unwrap();
        assert_eq!(complete.poser(Ajout::Enduit), None);
        // La cisaille ôte la doublure d'abord, puis l'enduit, puis plus rien.
        let (sans_doublure, ote) = complete.retirer().unwrap();
        assert_eq!(ote, Ajout::Doublure(Doublure::Laine));
        assert_eq!(sans_doublure, Couture { doublure: None, enduit: true });
        let (vide, ote) = sans_doublure.retirer().unwrap();
        assert_eq!(ote, Ajout::Enduit);
        assert!(vide.est_vide());
        assert_eq!(vide.retirer(), None);
    }

    #[test]
    fn les_doublures_se_relisent_par_leur_nom() {
        for d in [Doublure::Laine, Doublure::Fourrure] {
            assert_eq!(Doublure::depuis_nom(d.nom()), Some(d));
        }
        assert_eq!(Doublure::depuis_nom("diamant"), None);
        assert_eq!(Doublure::Fourrure.valeurs(), (3.0, -2.0));
        assert_eq!(Doublure::Laine.valeurs_sur(false), (1.0, -1.0));
        assert_eq!(Doublure::Fourrure.valeurs_sur(false), (2.0, -2.0));
    }

    #[test]
    fn aucune_piece_ne_depasse_huit_d_isolation() {
        let toutes = Couture { doublure: Some(Doublure::Fourrure), enduit: true };
        let armures = ["leather", "chainmail", "iron", "golden", "copper", "diamond", "netherite"]
            .iter()
            .flat_map(|m| ["helmet", "chestplate", "leggings", "boots"].map(|p| format!("minecraft:{m}_{p}")));
        for id in armures.chain(VETEMENTS_DU_MOD.iter().map(|s| s.to_string())) {
            let p = piece_cousue(&id, toutes).unwrap();
            assert!(p.isolation <= ISOLATION_MAX_PIECE, "{id}");
        }
    }

    #[test]
    fn la_paille_et_le_scaphandre_ne_prennent_que_l_enduit() {
        for id in ["realistic_survival:straw_hat", "realistic_survival:diving_helmet"] {
            assert!(accepte(id, Ajout::Enduit));
            assert!(!accepte(id, Ajout::Doublure(Doublure::Laine)));
            // Une doublure forgée sur ces pièces ne compte pas.
            let forgee = Couture { doublure: Some(Doublure::Fourrure), enduit: false };
            assert_eq!(piece_cousue(id, forgee), piece(id));
        }
        assert!(accepte("realistic_survival:fur_hat", Ajout::Doublure(Doublure::Laine)));
        assert!(!accepte("minecraft:stone", Ajout::Enduit));
    }

    #[test]
    fn les_armures_du_jeu_ne_comptent_que_sous_leur_nom() {
        assert!(piece("minecraft:iron_helmet").is_some());
        assert!(piece("autre_mod:iron_helmet").is_none());
        assert!(piece("iron_helmet").is_none());
        assert!(piece("autre_mod:fur_coat").is_none());
    }

    #[test]
    fn la_couture_la_plus_riche_l_emporte() {
        let laine = Couture { doublure: Some(Doublure::Laine), enduit: false };
        let fourrure = Couture { doublure: Some(Doublure::Fourrure), enduit: false };
        let enduit = Couture { doublure: None, enduit: true };
        assert_eq!(laine.plus_riche(fourrure), fourrure);
        assert_eq!(fourrure.plus_riche(laine), fourrure);
        assert_eq!(enduit.plus_riche(laine), laine);
        assert_eq!(Couture::default().plus_riche(enduit), enduit);
        // À égalité, la pièce de gauche.
        let laine_enduite = Couture { doublure: Some(Doublure::Laine), enduit: true };
        assert_eq!(laine_enduite.plus_riche(laine_enduite), laine_enduite);
    }

    #[test]
    fn l_armure_de_cheval_n_est_pas_un_vetement() {
        assert!(piece("minecraft:leather_horse_armor").is_none());
        assert!(piece("minecraft:iron_horse_armor").is_none());
        assert!(piece("minecraft:diamond_horse_armor").is_none());
        assert!(piece("minecraft:leather_chestplate").is_some());
        assert!(piece("minecraft:chainmail_boots").is_some());
    }
}
