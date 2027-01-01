//! Les gestes de dessin de la maquette (`Toile` de `hud.py`) sur le `DrawContext` du jeu : rectangle
//! plein ou cadre, glyphe, texte, panneau, cadre et creux des écrans du jeu. Tout est en pixels
//! d'interface.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use mod_api::text::TextStyle;
use mod_api::{DrawContext, GuiDraw, Text};

use super::glyphes::{self, Glyphe};

/// Couleur `0xAARRGGBB` d'une couleur RVB et d'une opacité de 0 à 1.
pub fn argb(rgb: u32, a: f32) -> u32 {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (a << 24) | (rgb & 0xFF_FFFF)
}

pub fn rect(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32, rgb: u32, a: f32) {
    if w > 0.0 && h > 0.0 {
        draw.fill([x, y, w, h], argb(rgb, a));
    }
}

/// Cadre de `e` px, tracé à l'intérieur du rectangle (le `trait` de la maquette).
pub fn cadre(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], rgb: u32, a: f32, e: f32) {
    rect(draw, x, y, w, e, rgb, a);
    rect(draw, x, y + h - e, w, e, rgb, a);
    rect(draw, x, y + e, e, h - 2.0 * e, rgb, a);
    rect(draw, x + w - e, y + e, e, h - 2.0 * e, rgb, a);
}

/// Une bande d'un glyphe : `len` pixels de même couleur sur la ligne `y`, à partir de `x`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bande {
    pub x: u8,
    pub y: u8,
    pub len: u8,
    pub argb: u32,
}

/// Les bandes d'un glyphe (les pixels voisins de même couleur fondus), après remplacement.
pub fn bandes(g: Glyphe, remplace: &[(char, char)]) -> Vec<Bande> {
    let mut v = Vec::new();
    for (j, ligne) in g.iter().enumerate() {
        let pixels: Vec<Option<u32>> = ligne
            .chars()
            .map(|c| {
                let c = remplace.iter().find(|(de, _)| *de == c).map_or(c, |(_, en)| *en);
                glyphes::palette(c).map(|(rgb, a)| argb(rgb, a))
            })
            .collect();
        let mut debut: Option<(usize, u32)> = None;
        for i in 0..=pixels.len() {
            let p = pixels.get(i).copied().flatten();
            if let Some((i0, c)) = debut
                && p != Some(c)
            {
                v.push(Bande { x: i0 as u8, y: j as u8, len: (i - i0) as u8, argb: c });
                debut = None;
            }
            if debut.is_none()
                && let Some(c) = p
            {
                debut = Some((i, c));
            }
        }
    }
    v
}

/// Les bandes retenues d'un glyphe, par remplacement de couleurs.
type Variantes = Vec<(Vec<(char, char)>, Arc<[Bande]>)>;

/// Les bandes de chaque glyphe, calculées une fois. La clé est l'adresse du glyphe (`'static`,
/// elle ne change pas) ; le remplacement est comparé par son contenu, pas par son adresse : une
/// tranche temporaire pourrait reprendre l'adresse d'une autre (P4-m3).
fn bandes_retenues(g: Glyphe, remplace: &[(char, char)]) -> Arc<[Bande]> {
    static RETENUES: LazyLock<Mutex<HashMap<(usize, usize), Variantes>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut t = crate::jeu::etat::verrou(&RETENUES);
    retenue(t.entry((g.as_ptr() as usize, g.len())).or_default(), remplace, || bandes(g, remplace).into())
}

/// La variante de ce remplacement, calculée une fois.
fn retenue<T: Clone>(variantes: &mut Vec<(Vec<(char, char)>, T)>, remplace: &[(char, char)], calcul: impl FnOnce() -> T) -> T {
    if let Some((_, b)) = variantes.iter().find(|(r, _)| r.as_slice() == remplace) {
        return b.clone();
    }
    let b = calcul();
    variantes.push((remplace.to_vec(), b.clone()));
    b
}

/// Peint des rectangles en un seul appel au jeu (`gui_paint`), un par un s'il refuse.
pub fn peindre(draw: &mut dyn DrawContext, lot: &[GuiDraw]) {
    if lot.is_empty() || draw.gui_paint(lot).is_ok() {
        return;
    }
    for d in lot {
        if let GuiDraw::Fill { x0, y0, x1, y1, color } = d {
            draw.fill([*x0 as f32, *y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32], *color);
        }
    }
}

/// Un rectangle pour un lot de `peindre`.
pub fn plein(x: f32, y: f32, w: f32, h: f32, argb: u32) -> GuiDraw {
    let (x0, y0) = (x.round() as i32, y.round() as i32);
    GuiDraw::Fill { x0, y0, x1: x0 + w.round() as i32, y1: y0 + h.round() as i32, color: argb }
}

/// Un glyphe à l'échelle 1.
pub fn sprite(draw: &mut dyn DrawContext, g: Glyphe, x: f32, y: f32, remplace: &[(char, char)]) {
    sprite_echelle(draw, g, x, y, remplace, 1.0);
}

/// Un glyphe, chaque pixel de `echelle` × `echelle` pixels d'interface, en un seul appel au jeu.
pub fn sprite_echelle(draw: &mut dyn DrawContext, g: Glyphe, x: f32, y: f32, remplace: &[(char, char)], echelle: f32) {
    let lot: Vec<GuiDraw> = bandes_retenues(g, remplace)
        .iter()
        .map(|b| {
            plein(x + b.x as f32 * echelle, y + b.y as f32 * echelle, b.len as f32 * echelle, echelle, b.argb)
        })
        .collect();
    peindre(draw, &lot);
}

/// Une ligne de texte dans la police du jeu. Le gras passe par un composant stylé.
pub fn texte(draw: &mut dyn DrawContext, t: &str, x: f32, y: f32, rgb: u32, gras: bool, ombre: bool) {
    if t.is_empty() {
        return;
    }
    if !gras {
        draw.text(t, [x, y], argb(rgb, 1.0), ombre);
        return;
    }
    let mut style = TextStyle::default();
    style.bold = Some(true);
    let composant = Text::literal(t).with_style(style);
    let _ = draw.gui_paint(&[GuiDraw::Text {
        text: composant,
        x: x.round() as i32,
        y: y.round() as i32,
        color: argb(rgb, 1.0),
        shadow: ombre,
    }]);
}

/// Largeur d'un texte dans la police du jeu ; le gras ajoute un pixel par caractère, comme le jeu.
pub fn largeur(draw: &dyn DrawContext, t: &str, gras: bool) -> f32 {
    if t.is_empty() {
        return 0.0;
    }
    let l = draw.text_width(t);
    if gras {
        l + t.chars().filter(|c| !c.is_whitespace()).count() as f32
    } else {
        l
    }
}

/// Panneau ardoise voilé ; liseré parchemin pâle, ou cadre d'alerte de `epais` px.
pub fn panneau(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32, alerte: Option<u32>, epais: f32) {
    rect(draw, x, y, w, h, glyphes::ARDOISE, glyphes::VOILE);
    match alerte {
        Some(c) => cadre(draw, [x, y, w, h], c, 1.0, epais),
        None => cadre(draw, [x, y, w, h], glyphes::PARCHEMIN, 0.22, 1.0),
    }
}

/// Panneau dans la manière des écrans du jeu, en sombre semi-transparent : liseré noir, relief en
/// haut à gauche, ombre en bas à droite (`cadre_jeu(sombre=True)` de la maquette).
pub fn cadre_jeu(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32) {
    use glyphes::{ARDOISE, LUMIERE_SOMBRE, NOIR, OMBRE_SOMBRE, OPACITE_CARNET};
    rect(draw, x, y, w, h, NOIR, OPACITE_CARNET);
    rect(draw, x + 1.0, y + 1.0, w - 2.0, h - 2.0, ARDOISE, OPACITE_CARNET);
    rect(draw, x + 1.0, y + 1.0, w - 3.0, 2.0, LUMIERE_SOMBRE, 1.0);
    rect(draw, x + 1.0, y + 1.0, 2.0, h - 3.0, LUMIERE_SOMBRE, 1.0);
    rect(draw, x + 2.0, y + h - 3.0, w - 3.0, 2.0, OMBRE_SOMBRE, 1.0);
    rect(draw, x + w - 3.0, y + 2.0, 2.0, h - 3.0, OMBRE_SOMBRE, 1.0);
}

/// Creux comme une case du jeu : trait sombre en haut à gauche, relief en bas à droite.
pub fn creux(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32) {
    use glyphes::{CREUX, LUMIERE_SOMBRE, TRAIT_CREUX};
    rect(draw, x, y, w, h, CREUX, 0.8);
    rect(draw, x, y, w, 1.0, TRAIT_CREUX, 1.0);
    rect(draw, x, y, 1.0, h, TRAIT_CREUX, 1.0);
    rect(draw, x, y + h - 1.0, w, 1.0, LUMIERE_SOMBRE, 1.0);
    rect(draw, x + w - 1.0, y, 1.0, h, LUMIERE_SOMBRE, 1.0);
}

/// Un glyphe centré dans une case de `cote` px.
pub fn glyphe_centre(draw: &mut dyn DrawContext, g: Glyphe, x: f32, y: f32, cote_x: f32, cote_y: f32) {
    glyphe_centre_echelle(draw, g, [x, y, cote_x, cote_y], 1.0);
}

/// Un glyphe à l'échelle `echelle`, centré dans le rectangle `[x, y, w, h]`.
pub fn glyphe_centre_echelle(draw: &mut dyn DrawContext, g: Glyphe, [x, y, w, h]: [f32; 4], echelle: f32) {
    let gw = glyphes::largeur(g) as f32 * echelle;
    let gh = g.len() as f32 * echelle;
    sprite_echelle(draw, g, x + (w / 2.0 - (gw / 2.0).floor()).floor(), y + (h / 2.0 - (gh / 2.0).floor()).floor(), &[], echelle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_variante_se_retrouve_par_son_contenu() {
        // P4-m3 : deux tranches de même contenu à deux adresses donnent la même variante, et deux
        // contenus différents ne se confondent jamais.
        let mut v: Vec<(Vec<(char, char)>, u32)> = Vec::new();
        let a = vec![('w', 'g')];
        assert_eq!(retenue(&mut v, &a, || 1), 1);
        let b = vec![('w', 'g')];
        assert_eq!(retenue(&mut v, &b, || 2), 1);
        assert_eq!(retenue(&mut v, &[('w', 'b')], || 3), 3);
        assert_eq!(retenue(&mut v, &[], || 4), 4);
        assert_eq!(v.len(), 3);
    }

    #[test]
    fn les_bandes_fondent_les_pixels_voisins() {
        let b = bandes(glyphes::FLECHE_HAUSSE, &[]);
        // « .b. », « bbb », « .b. » ×3 : une bande par ligne.
        assert_eq!(b.len(), 5);
        assert_eq!((b[1].x, b[1].y, b[1].len), (0, 1, 3));
        assert_eq!(b[0].argb, argb(glyphes::BRAISE, 1.0));
        // Le remplacement change les couleurs, pas la forme.
        let vide = bandes(glyphes::GOUTTE, glyphes::GOUTTE_VIDE_ZERO);
        assert!(vide.iter().any(|x| x.argb == argb(glyphes::BRAISE, 1.0)));
    }

    #[test]
    fn l_opacite_se_range_dans_l_octet_haut() {
        assert_eq!(argb(0x1C2630, 1.0), 0xFF1C_2630);
        assert_eq!(argb(0x1C2630, 0.75), 0xBF1C_2630);
        assert_eq!(argb(0xFFFF_FFFF, 0.0), 0x00FF_FFFF);
    }
}
