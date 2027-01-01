//! Une file de changements à faire au tic d'une dimension : un hook qui ne peut pas écrire (pousse
//! d'une culture) ou qui ne connaît pas le niveau en cours (seconde du joueur) y dépose son
//! changement, et le tic du niveau visé l'applique. Les pièces jointes de chunk se lisent dans la
//! dimension du tic : appliquer dans la bonne dimension évite d'écrire dans le mauvais chunk (P2-M1).

use std::sync::Mutex;

use mod_api::{Host, LevelRef};

use crate::jeu::etat::verrou;

pub struct FileParDimension<T> {
    file: Mutex<Vec<(String, T)>>,
    max: usize,
}

impl<T> FileParDimension<T> {
    /// Une file d'au plus `max` changements en attente : un tic manqué ne la fait pas gonfler.
    pub const fn new(max: usize) -> Self {
        FileParDimension {
            file: Mutex::new(Vec::new()),
            max,
        }
    }

    /// Dépose un changement ; faux si la file est pleine.
    pub fn pousser(&self, dimension: &str, e: T) -> bool {
        let mut f = verrou(&self.file);
        if f.len() >= self.max {
            return false;
        }
        f.push((dimension.to_string(), e));
        true
    }

    /// Dépose un changement s'il n'attend pas déjà ; faux si la file est pleine.
    pub fn pousser_une_fois(&self, dimension: &str, e: T) -> bool
    where
        T: PartialEq,
    {
        let mut f = verrou(&self.file);
        if f.iter().any(|(d, x)| *x == e && d == dimension) {
            return true;
        }
        if f.len() >= self.max {
            return false;
        }
        f.push((dimension.to_string(), e));
        true
    }

    /// Retire et rend les changements qui visent `ici`. Ceux d'une autre dimension restent ; ceux
    /// d'une dimension qui n'est plus chargée n'ont plus d'objet et partent.
    pub fn prendre_pour(&self, host: &dyn Host, ici: LevelRef) -> Vec<T> {
        let file = {
            let mut f = verrou(&self.file);
            if f.is_empty() {
                return Vec::new();
            }
            std::mem::take(&mut *f)
        };
        let mut ailleurs = Vec::new();
        let mut a_faire = Vec::new();
        for (dimension, e) in file {
            match host.level(&dimension) {
                Some(l) if l == ici => a_faire.push(e),
                None => {}
                Some(_) => ailleurs.push((dimension, e)),
            }
        }
        if !ailleurs.is_empty() {
            let mut f = verrou(&self.file);
            ailleurs.append(&mut f);
            ailleurs.truncate(self.max);
            *f = ailleurs;
        }
        a_faire
    }

    /// Le serveur s'arrête : la file visait ce monde-là.
    pub fn vider(&self) {
        verrou(&self.file).clear();
    }
}
