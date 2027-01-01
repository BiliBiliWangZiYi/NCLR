//! Der Stil des Menüs: schwarzes, halb durchsichtiges Glas mit runden Ecken und weißer Schrift.
//! Was man berührt oder gewählt hat, wird weiß mit schwarzer Schrift.
use crate::compat::*;
use crate::{argb, rgb};
use mod_api::{CursorShape, DrawContext};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

type R = [f32; 4];
pub const GRAU: u32 = 0xA4A4AA;

/// Ein gefülltes Rechteck mit runden Ecken; keine Stelle wird doppelt gemalt.
pub fn rund(draw: &mut dyn DrawContext, [x, y, b, h]: R, ecke: f32, farbe: u32) {
    let ecke = ecke.min((h / 2.0).floor());
    for i in 0..ecke as i32 {
        let d = ecke - i as f32 - 0.5;
        let ein = (ecke - (ecke * ecke - d * d).max(0.0).sqrt()).round();
        draw.fill([x + ein, y + i as f32, b - 2.0 * ein, 1.0], farbe);
        draw.fill([x + ein, y + h - 1.0 - i as f32, b - 2.0 * ein, 1.0], farbe);
    }
    draw.fill([x, y + ecke, b, h - 2.0 * ecke], farbe);
}
/// Wie weit jeder Knopf schon hell ist. Ein Knopf wird an seinem Platz erkannt.
#[derive(Default)]
struct Regung {
    knoepfe: HashMap<[i32; 4], (f32, Instant)>,
    klick: Option<([f32; 2], Instant)>,
}
static REGUNG: Mutex<Option<Regung>> = Mutex::new(None);
fn mit<T>(f: impl FnOnce(&mut Regung) -> T) -> T {
    f(REGUNG.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Regung::default))
}
/// Ein Schritt auf das Ziel zu: in gut einer Zehntelsekunde ist es erreicht.
fn weiter(stand: f32, ziel: f32, dt: f32) -> f32 {
    let neu = stand + (ziel - stand) * (1.0 - (-dt * 22.0).exp());
    if (neu - ziel).abs() < 0.01 { ziel } else { neu }
}
/// Von 0 (ruhig) bis 1 (berührt), weich.
fn regt(r: R, hell: bool) -> f32 {
    let (jetzt, ziel) = (Instant::now(), if hell { 1.0 } else { 0.0 });
    mit(|g| {
        if g.knoepfe.len() > 200 {
            g.knoepfe.retain(|_, k| jetzt.saturating_duration_since(k.1) < Duration::from_secs(1));
        }
        let k = g.knoepfe.entry(r.map(|v| v.round() as i32)).or_insert((ziel, jetzt));
        let dt = jetzt.saturating_duration_since(k.1).as_secs_f32();
        // Eine Weile nicht zu sehen: ohne Übergang so, wie es jetzt ist.
        k.0 = if dt > 0.5 { ziel } else { weiter(k.0, ziel, dt) };
        k.1 = jetzt;
        k.0
    })
}
/// Hier wurde geklickt; der Knopf dort gibt kurz nach.
pub fn geklickt(maus: [f32; 2]) {
    mit(|g| g.klick = Some((maus, Instant::now())));
}
fn druck(r: R) -> f32 {
    let t = mit(|g| g.klick).filter(|k| crate::szene::drin(r, k.0)).map_or(1.0, |k| k.1.elapsed().as_secs_f32() / 0.16);
    if t < 1.0 { (t * std::f32::consts::PI).sin() } else { 0.0 }
}
/// Nur die Fläche: ruhig, berührt oder gewählt. Sagt, wie hell sie gerade ist.
pub fn flaeche(draw: &mut dyn DrawContext, r: R, hell: bool, da: f32) -> f32 {
    let a = regt(r, hell);
    // Berührt wird sie einen Hauch breiter, gedrückt einen Hauch kleiner.
    let (breiter, kleiner) = (a, druck(r));
    let [x, y, b, h] = [r[0] - breiter + kleiner, r[1] + 0.5 * kleiner, r[2] + 2.0 * (breiter - kleiner), r[3] - kleiner];
    rund(draw, [x, y, b, h], 3.0, argb([a; 3], (0.58 + 0.35 * a) * da));
    // Eine feine Kante oben, damit sie sich auch vom dunklen Grund abhebt.
    draw.fill([x + 3.0, y, b - 6.0, 1.0], argb([1.0; 3], 0.13 * (1.0 - a) * da));
    a
}
/// Schriftfarbe auf [`flaeche`].
pub fn schrift(hell: f32, da: f32) -> u32 {
    argb(if hell > 0.45 { [0.04, 0.04, 0.05] } else { [1.0; 3] }, da)
}
pub fn mitte(draw: &mut dyn DrawContext, text: &str, [x, y, b, h]: R, farbe: u32) {
    let w = draw.text_width(text);
    draw.text(text, [(x + (b - w) / 2.0).round(), (y + (h - 8.0) / 2.0).round()], farbe, false);
}
/// Meldet eine Fläche für Tastatur, Controller und Mauszeiger an.
pub fn melde(draw: &mut dyn DrawContext, r: R, hell: bool, da: f32) {
    if da > 0.5 {
        draw.focus_target(r, ());
    }
    if hell {
        draw.request_cursor(CursorShape::PointingHand);
    }
}
pub fn knopf(draw: &mut dyn DrawContext, r: R, text: &str, hell: bool, da: f32) {
    let a = flaeche(draw, r, hell, da);
    mitte(draw, text, r, schrift(a, da));
    melde(draw, r, hell, da);
}
/// Ein Knopf, der gerade nichts tut.
pub fn matt(draw: &mut dyn DrawContext, r: R, text: &str, da: f32) {
    rund(draw, r, 3.0, argb([0.0; 3], 0.30 * da));
    mitte(draw, text, r, argb(rgb(0x77777E), da));
}
/// Die Kachel einer Auswahl. Das Bild darin soll man sehen, also bleibt sie auch berührt dunkel.
pub fn kachel(draw: &mut dyn DrawContext, r @ [x, y, b, h]: R, an: bool, hell: bool, da: f32) {
    let a = regt(r, an || hell);
    rund(draw, r, 3.0, argb([0.0; 3], 0.45 * (1.0 - a) * da));
    rund(draw, r, 3.0, argb([1.0; 3], if an { 0.26 } else { 0.16 } * a * da));
    if an {
        draw.fill([x + 6.0, y + h - 2.0, b - 12.0, 1.0], argb([1.0; 3], da));
    }
}
/// Die Seite links, auf der eine Auswahl liegt.
pub fn seite(draw: &mut dyn DrawContext, breit: f32, h: f32, da: f32) {
    draw.fill([0.0, 0.0, breit, h], argb([0.0; 3], 0.66 * da));
    draw.fill([breit, 0.0, 1.0, h], argb([1.0; 3], 0.14 * da));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn der_uebergang_ist_kurz_und_haengt_nicht_an_der_bildrate() {
        for fps in [30, 60, 144, 1000] {
            let mut a = 0.0;
            for _ in 0..fps / 10 {
                a = weiter(a, 1.0, 1.0 / fps as f32);
            }
            assert!((0.85..0.95).contains(&a), "{a} bei {fps}");
            (0..fps / 5).for_each(|_| a = weiter(a, 1.0, 1.0 / fps as f32));
            assert_eq!(a, 1.0);
        }
    }
}
