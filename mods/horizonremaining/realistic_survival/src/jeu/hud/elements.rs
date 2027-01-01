//! Les éléments du HUD en jeu, au pixel de `hud.py` : `thermique`, `gouttes` et `germe`, `nutrition`,
//! `medaillon` et ses lignes, `carte`. Ils reçoivent des valeurs déjà décidées (`places`, `textes`).

use mod_api::DrawContext;

use super::dessin::{self, rect, sprite, texte};
use super::glyphes::{self as g, Glyphe};
use super::places::{self, Danger, Ecran, Marque, Part, Tendance};
use super::textes::{Carte, Ton};
use crate::jeu::langue::Langue;

/// Ce que dit le panneau de température.
pub struct Thermique<'a> {
    pub corps: f32,
    pub causes: &'a [places::Cause],
    pub danger: Option<Danger>,
    pub tendance: Option<Tendance>,
    /// Le cadre de danger est montré cette image (il clignote quand c'est grave).
    pub cadre_visible: bool,
    pub zone_saine: [f32; 2],
}

/// Largeur du panneau de température.
pub const THERMIQUE_L: f32 = 70.0;
/// Largeur du panneau de nutrition.
pub const NUTRITION_L: f32 = 37.0;

/// Panneau de température posé à l'abscisse `x` (son bord gauche), `bas` son bord bas.
pub fn thermique(draw: &mut dyn DrawContext, t: &Thermique<'_>, x: f32, bas: f32, l: &Langue) {
    let w = THERMIQUE_L;
    let calme = places::calme(t.danger, t.causes, t.tendance);
    let h = places::hauteur_thermique(calme);
    let y = bas - h;
    let alerte = match t.danger {
        Some(Danger::Froid) if t.cadre_visible => Some(g::GIVRE),
        Some(Danger::Chaud) if t.cadre_visible => Some(g::BRAISE),
        _ => None,
    };
    dessin::panneau(draw, x, y, w, h, alerte, 2.0);
    let (gx, gy) = (x + 3.0, y + h - 7.0);
    let mut lot: Vec<_> = g::JAUGE
        .iter()
        .enumerate()
        .map(|(k, c)| dessin::plein(gx + k as f32 * 8.0, gy, 8.0, 4.0, dessin::argb(*c, 1.0)))
        .collect();
    for borne in t.zone_saine {
        lot.push(dessin::plein(places::position_jauge(borne, gx, 63.0), gy - 2.0, 1.0, 2.0, dessin::argb(g::PARCHEMIN, 0.9)));
    }
    let p = places::position_jauge(t.corps, gx, 63.0);
    lot.push(dessin::plein(p - 1.0, gy - 2.0, 3.0, 7.0, dessin::argb(g::ARDOISE, 1.0)));
    lot.push(dessin::plein(p, gy - 1.0, 1.0, 5.0, dessin::argb(g::BLANC, 1.0)));
    dessin::peindre(draw, &lot);
    if !calme {
        let mut tx = x + 3.0;
        if let Some(d) = t.danger {
            sprite(draw, if d == Danger::Froid { g::FLOCON } else { g::FLAMME }, tx, y + 3.0, &[]);
            tx += 9.0;
        }
        let chiffre = format!("{}°", l.nombre(t.corps, 1));
        let couleur = match t.danger {
            Some(Danger::Froid) => g::GIVRE,
            Some(Danger::Chaud) => g::BRAISE_CLAIRE,
            None => g::PARCHEMIN,
        };
        texte(draw, &chiffre, tx, y + 3.0, couleur, true, true);
        tx += dessin::largeur(draw, &chiffre, true) + 2.0;
        if let Some(pente) = t.tendance {
            let f = if pente == Tendance::Baisse { g::FLECHE_BAISSE } else { g::FLECHE_HAUSSE };
            sprite(draw, f, tx, y + 4.0, &[]);
        }
        let mut cx = x + w - 3.0 - 7.0;
        for c in t.causes.iter().rev() {
            sprite(draw, c.glyphe(), cx, y + 3.0, &[]);
            cx -= 9.0;
        }
    }
}

fn goutte(draw: &mut dyn DrawContext, x: f32, y: f32, part: Part, vide: &[(char, char)]) {
    match part {
        Part::Pleine => sprite(draw, g::GOUTTE, x, y, &[]),
        Part::Vide => sprite(draw, g::GOUTTE, x, y, vide),
        Part::Moitie => {
            sprite(draw, &g::GOUTTE[..5], x, y, vide);
            sprite(draw, &g::GOUTTE[5..], x, y + 5.0, &[]);
        }
    }
}

/// Dix gouttes pleines à droite ; soif basse : contours parchemin, rangée qui tremble d'un pixel
/// (`secousse` alterne d'une image à l'autre, 0 ou 1) ; plus d'eau : contours braise.
pub fn gouttes(draw: &mut dyn DrawContext, x_droite: f32, y: f32, niveau: f32, secousse: u8) {
    let bas = places::soif_basse(niveau);
    let vide = if crate::domaine::hydratation::points(niveau) == 0 {
        g::GOUTTE_VIDE_ZERO
    } else if bas {
        g::GOUTTE_VIDE_ALERTE
    } else {
        g::GOUTTE_VIDE
    };
    for (i, part) in places::gouttes(niveau).into_iter().enumerate() {
        let dy = if bas {
            if (i as u8 + secousse) % 2 == 1 { 1.0 } else { -1.0 }
        } else {
            0.0
        };
        goutte(draw, x_droite - 9.0 - i as f32 * 8.0, y + dy, part, vide);
    }
}

pub fn germe(draw: &mut dyn DrawContext, x: f32, y: f32, stade: u8) {
    rect(draw, x - 2.0, y - 1.0, 26.0, 11.0, g::ARDOISE, g::VOILE);
    sprite(draw, g::GERME, x, y, &[]);
    texte(draw, &format!("{stade}/4"), x + 11.0, y + 1.0, g::PARCHEMIN, true, true);
}

/// Soif et maladie au-dessus de la faim (ou des bulles, `y` le dit).
pub fn soif(draw: &mut dyn DrawContext, e: &Ecran, y: f32, niveau: f32, stade: Option<u8>, secousse: u8) {
    gouttes(draw, e.hb_x + places::BARRE_L, y, niveau, secousse);
    if let Some(s) = stade {
        // Au-dessus des gouttes de droite : la rangée de gauche est celle de l'armure.
        germe(draw, e.hb_x + places::BARRE_L - 24.0, y - 12.0, s);
    }
}

/// Quatre tiges parchemin sous leur pictogramme ; sous 30 %, la tige se creuse, et un « ! » se pose
/// au-dessus du panneau quand le manque du groupe a un effet.
pub fn nutrition(draw: &mut dyn DrawContext, jauges: [f32; 4], x: f32, y: f32) {
    dessin::panneau(draw, x, y, NUTRITION_L, 22.0, None, 1.0);
    for (i, v) in jauges.into_iter().enumerate() {
        let bx = x + 2.0 + i as f32 * 9.0;
        sprite(draw, g::NUTRI[i], bx, y + 2.0, &[]);
        let (tx, ty) = (bx + 2.0, y + 11.0);
        rect(draw, tx, ty, 3.0, 9.0, g::NOIR, 0.5);
        let (h, marque) = places::tige(v, 9.0, i);
        if marque == Marque::Pleine {
            rect(draw, tx, ty + 9.0 - h, 3.0, h, g::PARCHEMIN, 0.92);
            continue;
        }
        dessin::cadre(draw, [tx, ty, 3.0, 9.0], g::PARCHEMIN, 1.0, 1.0);
        rect(draw, tx + 1.0, ty + 9.0 - h, 1.0, h, g::PARCHEMIN, 1.0);
        if marque == Marque::Alerte {
            rect(draw, bx + 1.0, y - 7.0, 5.0, 7.0, g::ARDOISE, g::VOILE);
            sprite(draw, g::EXCL, bx + 3.0, y - 6.0, &[]);
        }
    }
}

/// L'anneau dit la saison (quartier allumé) et le jour ; le centre, le ciel du moment (rien quand
/// le joueur ne le voit pas).
pub fn medaillon(
    draw: &mut dyn DrawContext,
    saison: usize,
    jour_saison: u32,
    jps: u32,
    ciel: Option<Glyphe>,
    x: f32,
    y: f32,
) {
    rect(draw, x - 2.0, y - 2.0, 21.0, 21.0, g::ARDOISE, g::VOILE);
    let mut lot: Vec<_> = places::anneau()
        .iter()
        .map(|(i, j, q)| {
            let a = if *q == saison { 1.0 } else { 0.35 };
            dessin::plein(x + *i as f32, y + *j as f32, 1.0, 1.0, dessin::argb(g::SAISONS[*q], a))
        })
        .collect();
    for (dx, dy) in places::aiguille(saison, jour_saison, jps) {
        lot.push(dessin::plein(x + 8.0 + dx, y + 8.0 + dy, 1.0, 1.0, dessin::argb(g::BLANC, 1.0)));
    }
    dessin::peindre(draw, &lot);
    if let Some(c) = ciel {
        sprite(draw, c, x + 5.0, y + 5.0, &[]);
    }
}

/// Les lignes à droite du médaillon, sur leur voile.
pub fn lignes_medaillon(draw: &mut dyn DrawContext, lignes: &[(String, u32)], x: f32, y: f32) {
    if lignes.is_empty() {
        return;
    }
    let lw = lignes.iter().map(|(l, _)| dessin::largeur(draw, l, true)).fold(0.0, f32::max) + 6.0;
    let h = if lignes.len() > 1 { 21.0 } else { 11.0 };
    rect(draw, x + 21.0, y - 2.0, lw, h, g::ARDOISE, g::VOILE);
    for (k, (t, c)) in lignes.iter().enumerate() {
        texte(draw, t, x + 24.0, y + k as f32 * 10.0, *c, true, true);
    }
}

/// Une carte de détail coupée à sa largeur : ses lignes de titre et de texte, et sa taille.
pub struct CarteMise {
    pub titre: Vec<String>,
    pub lignes: Vec<(String, Ton)>,
    pub w: f32,
    pub h: f32,
}

/// Coupe la carte à `largeur_max` (bords compris) d'après la mesure de la police (en gras pour le
/// titre et les lignes qui alertent).
pub fn mettre_carte(c: &Carte, largeur_max: f32, mesure: &dyn Fn(&str, bool) -> f32) -> CarteMise {
    let utile = largeur_max - 10.0;
    let titre = places::couper(&c.titre, utile, |s| mesure(s, true));
    let lignes: Vec<(String, Ton)> = c
        .lignes
        .iter()
        .flat_map(|(l, ton)| places::couper(l, utile, |s| mesure(s, ton.gras())).into_iter().map(move |x| (x, *ton)))
        .collect();
    let w = lignes
        .iter()
        .map(|(l, ton)| mesure(l, ton.gras()))
        .chain(titre.iter().map(|l| mesure(l, true)))
        .fold(0.0, f32::max)
        + 10.0;
    let h = 6.0 + 10.0 * (titre.len() + lignes.len()) as f32;
    CarteMise { titre, lignes, w: w.min(largeur_max), h }
}

/// Dessine une carte mise en place, son coin haut gauche en (`x`, `y`).
pub fn carte(draw: &mut dyn DrawContext, c: &CarteMise, x: f32, y: f32) {
    dessin::panneau(draw, x, y, c.w, c.h, None, 1.0);
    let mut ly = y + 4.0;
    for t in &c.titre {
        texte(draw, t, x + 5.0, ly, g::PARCHEMIN, true, true);
        ly += 10.0;
    }
    rect(draw, x + 5.0, ly - 1.0, c.w - 10.0, 1.0, g::PARCHEMIN, 0.3);
    ly += 1.0;
    for (l, ton) in &c.lignes {
        texte(draw, l, x + 5.0, ly, ton.couleur(), ton.gras(), true);
        ly += 10.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_carte_ne_depasse_pas_sa_largeur() {
        let mesure = |t: &str, gras: bool| t.chars().count() as f32 * if gras { 7.0 } else { 6.0 };
        let c = Carte {
            titre: "Soif".into(),
            lignes: vec![
                ("Eau : 9 sur 20".into(), Ton::Normal),
                ("Vous avez soif : vous ne pouvez plus courir. Buvez.".into(), Ton::Carence),
            ],
        };
        let m = mettre_carte(&c, places::CARTE_SOIF_L, &mesure);
        assert!(m.w <= places::CARTE_SOIF_L);
        assert!(m.lignes.len() > 2);
        for (l, ton) in &m.lignes {
            assert!(mesure(l, ton.gras()) <= places::CARTE_SOIF_L - 10.0, "{l}");
        }
        assert_eq!(m.h, 6.0 + 10.0 * (1 + m.lignes.len()) as f32);
    }
}
