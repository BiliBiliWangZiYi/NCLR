//! Détection de l'abri par remplissage d'air (§8.1) et température intérieure (§8.2).

use std::collections::{HashSet, VecDeque};

/// Ce que le remplissage voit d'une case.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cellule {
    /// Laisse passer l'air.
    Air,
    /// Air qui voit le ciel : la pièce n'est pas fermée.
    Ciel,
    /// Paroi, avec son isolation. `verre` : laisse entrer le soleil.
    Paroi { isolation: f32, verre: bool },
}

/// Port de lecture du monde, fourni par l'adaptateur.
pub trait LecteurBlocs {
    fn cellule(&self, pos: [i32; 3]) -> Cellule;
}

/// Isolation d'une paroi d'après l'identifiant du bloc (§8.1). `None` : ce n'est pas une paroi.
pub fn isolation_bloc(id: &str) -> Option<(f32, bool)> {
    let nom = id.rsplit(':').next().unwrap_or(id);
    if nom.ends_with("_wool")
        || nom.ends_with("_carpet")
        || nom == "moss_block"
        || nom == "hay_block"
    {
        return Some((3.0, false));
    }
    if nom.contains("glass") {
        return Some((0.5, true));
    }
    if nom.ends_with("_door") || nom.ends_with("_trapdoor") {
        return Some((1.0, false));
    }
    let bois = ["_planks", "_log", "_wood", "_stem", "_hyphae"];
    if bois.iter().any(|s| nom.ends_with(s)) || nom.starts_with("bamboo") {
        return Some((2.0, false));
    }
    Some((1.5, false))
}

/// Une pièce fermée trouvée autour du joueur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Abri {
    /// Nombre de cases d'air.
    pub volume: u32,
    /// Isolation moyenne des parois rencontrées.
    pub isolation: f32,
    /// Part des parois en verre, de 0 à 1.
    pub part_verre: f32,
}

/// Remplit l'air depuis `depart`, au plus `limite` cases. Renvoie la pièce si elle est fermée.
pub fn detecter(lecteur: &dyn LecteurBlocs, depart: [i32; 3], limite: u32) -> Option<Abri> {
    let mut vus: HashSet<[i32; 3]> = HashSet::new();
    let mut file = VecDeque::new();
    let mut volume = 0u32;
    let mut somme_iso = 0.0f32;
    let mut parois = 0u32;
    let mut verres = 0u32;
    // La tête dans un bloc non plein (dalle, tapis) : on part des pieds, juste en dessous.
    let depart = match lecteur.cellule(depart) {
        Cellule::Air => depart,
        Cellule::Ciel => return None,
        Cellule::Paroi { .. } => {
            let pieds = [depart[0], depart[1] - 1, depart[2]];
            match lecteur.cellule(pieds) {
                Cellule::Air => pieds,
                _ => return None,
            }
        }
    };
    vus.insert(depart);
    file.push_back(depart);
    while let Some(p) = file.pop_front() {
        volume += 1;
        if volume > limite {
            return None;
        }
        for d in [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ] {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if vus.contains(&q) {
                continue;
            }
            match lecteur.cellule(q) {
                Cellule::Ciel => return None,
                Cellule::Air => {
                    vus.insert(q);
                    file.push_back(q);
                }
                Cellule::Paroi { isolation, verre } => {
                    // Une paroi vue depuis plusieurs cases compte pour chaque face.
                    somme_iso += isolation;
                    parois += 1;
                    if verre {
                        verres += 1;
                    }
                }
            }
        }
    }
    if parois == 0 {
        return None;
    }
    Some(Abri {
        volume,
        isolation: somme_iso / parois as f32,
        part_verre: verres as f32 / parois as f32,
    })
}

/// Facteur de volume : une grande pièce chauffe mal, une petite cabane retient bien.
pub fn facteur_volume(volume: u32) -> f32 {
    (40.0 / volume.max(10) as f32).sqrt().clamp(0.4, 1.5)
}

/// Température intérieure (§8.2). `sources` : somme des sources dans la pièce ;
/// `soleil` : il fait jour et le soleil donne (effet de serre).
///
/// `T_int = T_amb + S × fv − (T_int − T_amb) / (1 + I)` donne `T_int − T_amb = S × fv × (1 + I) / (2 + I)`.
pub fn temperature_interieure(t_amb: f32, abri: &Abri, sources: f32, soleil: bool) -> f32 {
    let i = abri.isolation.max(0.0);
    let serre = if soleil {
        6.0 * abri.part_verre.min(1.0) * 2.0
    } else {
        0.0
    };
    let s = sources * facteur_volume(abri.volume) + serre.min(6.0);
    t_amb + s * (1.0 + i) / (2.0 + i)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une grille en mémoire : murs aux bords d'une boîte, ciel au-dessus si elle est ouverte.
    struct Boite {
        min: [i32; 3],
        max: [i32; 3],
        ouverte: bool,
        iso: f32,
    }

    impl LecteurBlocs for Boite {
        fn cellule(&self, p: [i32; 3]) -> Cellule {
            let dedans = (0..3).all(|i| p[i] > self.min[i] && p[i] < self.max[i]);
            let bord = (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i]);
            if dedans {
                Cellule::Air
            } else if bord && !(self.ouverte && p[1] == self.max[1]) {
                Cellule::Paroi {
                    isolation: self.iso,
                    verre: false,
                }
            } else {
                Cellule::Ciel
            }
        }
    }

    #[test]
    fn une_cabane_fermee_est_un_abri() {
        let b = Boite {
            min: [0, 0, 0],
            max: [4, 4, 4],
            ouverte: false,
            iso: 3.0,
        };
        let a = detecter(&b, [1, 1, 1], 1000).unwrap();
        assert_eq!(a.volume, 27);
        assert_eq!(a.isolation, 3.0);
    }

    #[test]
    fn une_piece_sans_toit_n_en_est_pas_un() {
        let b = Boite {
            min: [0, 0, 0],
            max: [4, 4, 4],
            ouverte: true,
            iso: 3.0,
        };
        assert!(detecter(&b, [1, 1, 1], 1000).is_none());
    }

    #[test]
    fn une_piece_trop_grande_n_est_pas_comptee() {
        let b = Boite {
            min: [0, 0, 0],
            max: [20, 20, 20],
            ouverte: false,
            iso: 1.5,
        };
        assert!(detecter(&b, [1, 1, 1], 1000).is_none());
    }

    #[test]
    fn une_cabane_en_laine_reste_tiede_avec_une_bougie() {
        let petite = Abri {
            volume: 20,
            isolation: 3.0,
            part_verre: 0.0,
        };
        let grande = Abri {
            volume: 800,
            isolation: 1.5,
            part_verre: 0.0,
        };
        let t_petite = temperature_interieure(0.0, &petite, 2.0, false);
        let t_grande = temperature_interieure(0.0, &grande, 2.0, false);
        assert!(t_petite > t_grande);
        assert!(t_petite > 2.0);
    }

    #[test]
    fn les_blocs_ont_leur_isolation() {
        assert_eq!(isolation_bloc("minecraft:white_wool"), Some((3.0, false)));
        assert_eq!(isolation_bloc("minecraft:oak_planks"), Some((2.0, false)));
        assert_eq!(isolation_bloc("minecraft:glass_pane"), Some((0.5, true)));
        assert_eq!(isolation_bloc("minecraft:stone_bricks"), Some((1.5, false)));
    }

    /// Une cabane dont la case de départ (la tête) est une dalle.
    struct AvecDalle(Boite, [i32; 3]);

    impl LecteurBlocs for AvecDalle {
        fn cellule(&self, p: [i32; 3]) -> Cellule {
            if p == self.1 { Cellule::Paroi { isolation: 1.5, verre: false } } else { self.0.cellule(p) }
        }
    }

    #[test]
    fn la_tete_dans_une_dalle_part_des_pieds() {
        let b = Boite { min: [0, 0, 0], max: [4, 4, 4], ouverte: false, iso: 3.0 };
        let a = detecter(&AvecDalle(b, [1, 2, 1]), [1, 2, 1], 1000).unwrap();
        assert_eq!(a.volume, 26);
        // Sans air sous la tête non plus, pas d'abri.
        let b = Boite { min: [0, 0, 0], max: [4, 4, 4], ouverte: false, iso: 3.0 };
        assert!(detecter(&AvecDalle(b, [1, 1, 1]), [1, 1, 1], 1000).is_none());
    }
}
