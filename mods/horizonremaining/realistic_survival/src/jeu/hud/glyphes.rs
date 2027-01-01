//! Glyphes et couleurs du HUD, en données : chaque glyphe est une matrice de pixels d'interface,
//! une lettre par pixel, `.` pour le vide. Copie exacte de `communication/outils/hud.py` (version
//! validée par Kolann) : changer un glyphe ici, c'est le changer dans la maquette aussi.

/// Couleurs de la charte (RVB, sans alpha).
pub const ARDOISE: u32 = 0x1C2630;
pub const PARCHEMIN: u32 = 0xF1E7D0;
pub const GIVRE: u32 = 0x8EC1DB;
pub const BRAISE: u32 = 0xE06A2C;
pub const ARGILE: u32 = 0x9A5B38;
pub const MOUSSE: u32 = 0x5E7F45;
pub const ARGILE_CLAIR: u32 = 0xC07A52;
pub const MOUSSE_CLAIR: u32 = 0x8DB06A;
pub const GIVRE_FONCE: u32 = 0x4F86B0;
/// Chiffre du corps en danger chaud, ligne « chaud » des cartes.
pub const BRAISE_CLAIRE: u32 = 0xEBC08A;
/// Ligne « carence » des cartes de détail.
pub const CARENCE: u32 = 0xD2A47E;
pub const BLANC: u32 = 0xFFFFFF;
pub const NOIR: u32 = 0x000000;
/// Carnet : fond des creux, relief, ombre, trait sombre des creux.
pub const CREUX: u32 = 0x0F161C;
pub const LUMIERE_SOMBRE: u32 = 0x3E5162;
pub const OMBRE_SOMBRE: u32 = 0x0B1015;
pub const TRAIT_CREUX: u32 = 0x373737;

/// Opacité des voiles ardoise sous le HUD.
pub const VOILE: f32 = 0.75;
/// Opacité du carnet et de l'inventaire sombres.
pub const OPACITE_CARNET: f32 = 0.78;

/// La palette : lettre → (couleur, opacité).
pub fn palette(c: char) -> Option<(u32, f32)> {
    Some(match c {
        'o' => (ARDOISE, 1.0),
        'e' => (ARDOISE, 0.5),
        'w' => (PARCHEMIN, 1.0),
        'W' => (PARCHEMIN, 0.55),
        'g' => (GIVRE, 1.0),
        'G' => (GIVRE_FONCE, 1.0),
        'b' => (BRAISE, 1.0),
        'a' => (ARGILE, 1.0),
        'A' => (ARGILE_CLAIR, 1.0),
        'm' => (MOUSSE, 1.0),
        'M' => (MOUSSE_CLAIR, 1.0),
        'h' => (GIVRE, 0.5),
        'n' => (0xBFC4C8, 0.55),
        'k' => (0x1F1F1F, 1.0),
        _ => return None,
    })
}

/// Un glyphe : ses lignes, de haut en bas.
pub type Glyphe = &'static [&'static str];

pub const GOUTTE: Glyphe = &[
    "....o....", "...owo...", "..owggo..", ".owggggo.", ".ogggggo.", ".ogggGGo.", ".oggGGGo.",
    "..oGGGo..", "...ooo...",
];
pub const GERME: Glyphe = &[
    "....w....", ".w.waw.w.", "..waAaw..", ".waAAaaw.", "waaaaAaaw", ".waaaaaw.", "..waaAw..",
    ".w.waw.w.", "....w....",
];

/// Pictogrammes des quatre groupes, dans l'ordre de `domaine::nutrition::GROUPES`.
pub const NUTRI: [Glyphe; 4] = [
    &["..w.w..", "...w...", "..w.w..", "...w...", "..w.w..", "...w...", "...a..."],
    &[".AAA...", "AAaAA..", "AAAAA..", ".AAAw..", "....w..", ".....ww", ".....w."],
    &["....MMM", "...MmMM", "..MmMM.", ".MmMM..", ".MMM...", "m......", "......."],
    &[".......", ".wwwww.", "wwwwwWa", "wWwwwwa", "wwwwwwa", ".aaaaaa", "......."],
];

pub const ABRI: Glyphe = &["...w...", "..www..", ".wwwww.", "wwwwwww", ".w...w.", ".w.b.w.", ".wwwww."];
pub const VENT: Glyphe = &["gggg...", "....g..", ".gg.g..", "...g...", "ggggggg", "......g", "....gg."];
/// Le même vent en braise : il réchauffe, au-delà de 37 °C.
pub const VENT_BRULANT: Glyphe = &["bbbb...", "....b..", ".bb.b..", "...b...", "bbbbbbb", "......b", "....bb."];
pub const MOUILLE: Glyphe = &["g......", "g...g..", ".......", "..g...g", "..g...g", ".......", "....g.."];
pub const FEU: Glyphe = &["...b...", "..bwb..", "..bwb..", ".bbwbb.", ".......", "aaaaaaa", ".a...a."];

pub const BEAU: Glyphe = &["w..w..w", ".wwwww.", ".wbbbw.", "wwbbbww", ".wbbbw.", ".wwwww.", "w..w..w"];
pub const PLUIE: Glyphe = &["..ww...", ".wwwww.", "wwwwwww", ".......", ".g..g..", "g..g..g", "..g..g."];
pub const NEIGE: Glyphe = &["..ww...", ".wwwww.", "wwwwwww", ".......", ".w..w..", "...w..w", ".w..w.."];
pub const NUIT_CLAIRE: Glyphe = &["..www..", ".ww....", "ww.....", "ww.....", "ww....w", ".ww..w.", "..www.."];
pub const BROUILLARD: Glyphe = &["ww.ww..", ".......", "..ww.ww", ".......", "ww.ww.w", ".......", ".ww.ww."];

pub const FLOCON: Glyphe = &["...g...", ".g.g.g.", "..ggg..", "ggggggg", "..ggg..", ".g.g.g.", "...g..."];
pub const FLAMME: Glyphe = &["...b...", "..bb...", "..bbb.b", ".bbwbb.", ".bwwwb.", ".bwwwb.", "..bbb.."];

pub const FLECHE_BAISSE: Glyphe = &[".g.", ".g.", ".g.", "ggg", ".g."];
pub const FLECHE_HAUSSE: Glyphe = &[".b.", "bbb", ".b.", ".b.", ".b."];
pub const EXCL: Glyphe = &["w", "w", "w", ".", "w"];

/// Carnet : bouton et onglet Corps, onglet Saison, flèche d'action.
pub const THERMO: Glyphe = &["..w..", ".wgw.", ".wgw.", ".wgw.", ".wbw.", "wbbbw", "wbbbw", ".www."];
pub const SAISON7: Glyphe = &["..MMb..", ".MMMbb.", "MMMMbbb", "MMM.bbb", "ggg.AAA", ".ggAAA.", "..gAA.."];
pub const FLECHE_ACTION: Glyphe = &["w...", "ww..", "www.", "wwww", "www.", "ww..", "w..."];

/// Les huit paliers de la jauge du corps, du givre à la braise.
pub const JAUGE: [u32; 8] = [0x3E6E9E, 0x5E92BD, GIVRE, 0xC9DCCB, PARCHEMIN, 0xEBC08A, 0xE69253, BRAISE];

/// Couleur des quatre quartiers du médaillon : printemps, été, automne, hiver.
pub const SAISONS: [u32; 4] = [MOUSSE_CLAIR, BRAISE, ARGILE_CLAIR, GIVRE];

/// Remplacement d'une goutte vide : contour givre pâle, ou parchemin quand la soif est basse.
pub const GOUTTE_VIDE: &[(char, char)] = &[('o', 'h'), ('w', 'e'), ('g', 'e'), ('G', 'e')];
pub const GOUTTE_VIDE_ALERTE: &[(char, char)] = &[('o', 'w'), ('w', 'e'), ('g', 'e'), ('G', 'e')];
/// Plus une goutte : contour braise, la soif fait perdre de la vie.
pub const GOUTTE_VIDE_ZERO: &[(char, char)] = &[('o', 'b'), ('w', 'e'), ('g', 'e'), ('G', 'e')];

/// Largeur d'un glyphe.
pub fn largeur(g: Glyphe) -> usize {
    g.first().map_or(0, |l| l.chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tous() -> Vec<Glyphe> {
        let mut v = vec![
            GOUTTE, GERME, ABRI, VENT, VENT_BRULANT, MOUILLE, FEU, BEAU, PLUIE, NEIGE, NUIT_CLAIRE,
            BROUILLARD, FLOCON, FLAMME, FLECHE_BAISSE, FLECHE_HAUSSE, EXCL, THERMO, SAISON7,
            FLECHE_ACTION,
        ];
        v.extend(NUTRI);
        v
    }

    #[test]
    fn chaque_glyphe_est_rectangulaire_et_n_emploie_que_la_palette() {
        for g in tous() {
            let l = largeur(g);
            for ligne in g {
                assert_eq!(ligne.chars().count(), l, "{g:?}");
                for c in ligne.chars() {
                    assert!(c == '.' || palette(c).is_some(), "{c} dans {g:?}");
                }
            }
        }
    }

    #[test]
    fn les_tailles_suivent_la_maquette() {
        assert_eq!((largeur(GOUTTE), GOUTTE.len()), (9, 9));
        assert_eq!((largeur(GERME), GERME.len()), (9, 9));
        for g in NUTRI.iter().chain([ABRI, VENT, VENT_BRULANT, FLOCON, BEAU].iter()) {
            assert_eq!((largeur(g), g.len()), (7, 7));
        }
        assert_eq!((largeur(THERMO), THERMO.len()), (5, 8));
    }
}
