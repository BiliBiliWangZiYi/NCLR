//! Mise en forme des nombres et des mots montrés au joueur (commande et HUD) : une seule façon.

/// Nombre à la française : virgule décimale, « -0 » évité.
pub fn decimal(v: f32, chiffres: usize) -> String {
    if !v.is_finite() {
        return "?".into();
    }
    let texte = format!("{v:.chiffres$}");
    let texte = if texte
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        texte.trim_start_matches('-').to_string()
    } else {
        texte
    };
    texte.replace('.', ",")
}

/// Un nombre déjà formaté à la française (« 1,2 », « +2,4 ») converti en texte traduit (virgule
/// en français, point en anglais via `nombre_decimal`) ; un entier s'écrit tel quel.
pub(crate) fn nombre_chaine_texte(s: &str) -> mod_api::Text {
    match s.split_once(',') {
        Some((entier, decimales)) => crate::jeu::eau::message(
            "nombre_decimal",
            vec![mod_api::Text::literal(entier), mod_api::Text::literal(decimales)],
        ),
        None => mod_api::Text::literal(s),
    }
}

/// Un nombre pour un message traduit (revue E12) : la virgule en français, le point en anglais,
/// par la clé `nombre_decimal` ; un entier s'écrit tel quel.
pub fn nombre_texte(v: f32, chiffres: usize) -> mod_api::Text {
    nombre_chaine_texte(&decimal(v, chiffres))
}

/// Des textes bout à bout, séparés par `separateur` (F-m1 : une seule fonction partagée).
pub(crate) fn joindre(parties: Vec<mod_api::Text>, separateur: &str) -> mod_api::Text {
    let mut sortie = mod_api::Text::literal("");
    for (k, t) in parties.into_iter().enumerate() {
        if k > 0 {
            sortie = sortie.append(mod_api::Text::literal(separateur));
        }
        sortie = sortie.append(t);
    }
    sortie
}

/// « 14/15, beau fixe », traduit (revue E12).
pub fn barometre(b: u8) -> mod_api::Text {
    let mot = match b {
        0..=3 => "barometre_tempete",
        4..=7 => "barometre_pluie",
        8..=11 => "barometre_variable",
        _ => "barometre_beau",
    };
    crate::jeu::eau::message("barometre", vec![mod_api::Text::literal(b.to_string()), crate::jeu::eau::message(mot, vec![])])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_nombres_sont_a_la_francaise() {
        assert_eq!(decimal(36.94, 1), "36,9");
        assert_eq!(decimal(-0.2, 0), "0");
        assert_eq!(decimal(-12.4, 0), "-12");
        assert_eq!(decimal(f32::NAN, 1), "?");
    }

    #[test]
    fn les_nombres_et_le_barometre_suivent_la_langue() {
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        assert_eq!(rendre(&barometre(14), &fr), "14/15, beau fixe");
        assert_eq!(rendre(&barometre(2), &en), "2/15, stormy");
        assert_eq!(rendre(&nombre_texte(1.2, 1), &fr), "1,2");
        assert_eq!(rendre(&nombre_texte(1.2, 1), &en), "1.2");
        assert_eq!(rendre(&nombre_texte(-3.0, 0), &en), "-3");
    }
}
