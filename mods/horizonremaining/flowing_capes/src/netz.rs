//! The faces: the cape's box as the game placed it, cut into rows that follow the cloth.
use crate::tuch::{Halt, Reihen, TEILE, V3, einheit, kreuz, laenge, mal, minus, plus};

/// A corner of the box: left or right, inner or outer side, upper or lower end.
type Ecke = [bool; 3];

/// The box the game drew.
pub struct Kasten {
    ecken: [Ecke; 24],
    /// Texture position of each corner in texels, and what a texel is in the atlas.
    texel: [[f32; 2]; 24],
    null: [f32; 2],
    je: [f32; 2],
    pub oben: [[f32; 3]; 2],
    /// One texel in blocks.
    pub px: f64,
}

/// A corner to draw: the game's vertex `aus`, moved.
#[derive(Clone, Copy, Debug)]
pub struct Punkt {
    pub aus: usize,
    pub ort: [f32; 3],
    pub uv: [f32; 2],
    pub normale: [f32; 3],
}

fn weit(a: [f32; 3]) -> V3 {
    a.map(f64::from)
}

/// Reads the game's cape. `None` when it isn't the usual 10x16x1 box (a resource pack's model),
/// which is then drawn as it is.
pub fn lies(v: &[([f32; 3], [f32; 2])]) -> Option<Kasten> {
    let v: &[_; 24] = v.try_into().ok()?;
    let grenze = |a: usize| {
        let w = v.iter().map(|p| p.1[a]);
        (w.clone().fold(f32::MAX, f32::min), w.fold(f32::MIN, f32::max))
    };
    let ((u0, u1), (v0, v1)) = (grenze(0), grenze(1));
    let je = [(u1 - u0) / 22.0, (v1 - v0) / 17.0];
    if !(je[0] > 0.0 && je[1] > 0.0) {
        return None;
    }
    let texel = v.map(|p| [((p.1[0] - u0) / je[0]).round(), ((p.1[1] - v0) / je[1]).round()]);
    // The two big faces: the picture (outside) and the lining, by their place in the texture.
    let suche = |us: [f32; 2], u: f32, tief: f32| {
        texel.chunks(4).zip(v.chunks(4)).find_map(|(t, p)| {
            let ganz = t.iter().all(|t| us.contains(&t[0]) && (t[1] == 1.0 || t[1] == 17.0));
            ganz.then(|| t.iter().position(|t| *t == [u, tief]).map(|i| p[i].0)).flatten()
        })
    };
    let mut acht: Vec<(Ecke, [f32; 3])> = Vec::with_capacity(8);
    for (unten, tief) in [(false, 1.0), (true, 17.0)] {
        for (rechts, aussen, innen) in [(false, 1.0, 22.0), (true, 11.0, 12.0)] {
            acht.push(([rechts, true, unten], suche([1.0, 11.0], aussen, tief)?));
            acht.push(([rechts, false, unten], suche([12.0, 22.0], innen, tief)?));
        }
    }
    let ort = |e: Ecke| acht.iter().find(|a| a.0 == e).map(|a| a.1).unwrap_or_default();
    let oben = [ort([false, false, false]), ort([true, false, false])];
    let breit = laenge(minus(weit(oben[1]), weit(oben[0])));
    if !(breit > 0.01) {
        return None;
    }
    let mut ecken = [[false; 3]; 24];
    for (e, p) in ecken.iter_mut().zip(v) {
        let (nah, d) = acht
            .iter()
            .map(|a| (a.0, laenge(minus(weit(a.1), weit(p.0)))))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        if d > breit * 0.02 {
            return None;
        }
        *e = nah;
    }
    Some(Kasten { ecken, texel, null: [u0, v0], je, oben, px: breit / 10.0 })
}

/// The faces along the cloth. `reihen` are in the same space as the box.
pub fn baue(kasten: &Kasten, reihen: &Reihen, halt: &Halt, blockig: bool) -> Vec<Punkt> {
    let quer = einheit(minus(halt.oben[1], halt.oben[0]));
    let sinn = if mal(kreuz(quer, halt.runter), halt.zurueck) < 0.0 { -1.0 } else { 1.0 };
    // At each row: both edges, outwards, and along the cloth.
    let lage: Vec<([V3; 2], V3, V3)> = (0..=TEILE)
        .map(|i| {
            let (a, b) = (reihen[i.saturating_sub(1)], reihen[(i + 1).min(TEILE)]);
            let laengs = einheit(plus(minus(b[0], a[0]), minus(b[1], a[1]), 1.0));
            let quer = einheit(minus(reihen[i][1], reihen[i][0]));
            let aussen = plus([0.0; 3], einheit(kreuz(quer, laengs)), sinn);
            (reihen[i], aussen, laengs)
        })
        .collect();
    let glied = kasten.px * 16.0 / TEILE as f64;
    let mut aus = Vec::with_capacity(24 * TEILE);
    let mut setze = |i: usize, zeile: usize, ecke: Ecke, texel: [f32; 2], normale: V3| {
        let [rechts, aussen, unten] = ecke;
        let ort = if blockig {
            // Each row stands upright at the middle of its piece.
            let k = usize::from(rechts);
            let m = plus(plus([0.0; 3], reihen[zeile][k], 0.5), reihen[zeile + 1][k], 0.5);
            plus(plus(m, halt.runter, if unten { 0.5 } else { -0.5 } * glied), halt.zurueck, if aussen { kasten.px } else { 0.0 })
        } else {
            let (rand, hinaus, _) = &lage[zeile + usize::from(unten)];
            plus(rand[usize::from(rechts)], *hinaus, if aussen { kasten.px } else { 0.0 })
        };
        aus.push(Punkt {
            aus: i,
            ort: ort.map(|c| c as f32),
            uv: [0, 1].map(|a| kasten.null[a] + kasten.je[a] * texel[a]),
            normale: normale.map(|c| c as f32),
        });
    };
    for f in 0..6 {
        let ecken = &kasten.ecken[f * 4..f * 4 + 4];
        let gleich = |a: usize| ecken.iter().all(|e| e[a] == ecken[0][a]).then_some(ecken[0][a]);
        let vor = |b: bool| if b { 1.0 } else { -1.0 };
        if let Some(unten) = gleich(2) {
            // The upper and lower edge; in the blocky look every row has them.
            for zeile in if blockig { 0..TEILE } else if unten { TEILE - 1..TEILE } else { 0..1 } {
                let entlang = if blockig { halt.runter } else { lage[zeile + usize::from(unten)].2 };
                let normale = plus([0.0; 3], entlang, vor(unten));
                for (n, e) in ecken.iter().enumerate() {
                    let ganz = if unten { zeile == TEILE - 1 } else { zeile == 0 };
                    let texel = if ganz {
                        kasten.texel[f * 4 + n]
                    } else {
                        [if e[0] { 11.0 } else { 1.0 }, 1.0 + zeile as f32 + if e[1] { 0.0 } else { 1.0 }]
                    };
                    setze(f * 4 + n, zeile, *e, texel, normale);
                }
            }
            continue;
        }
        for zeile in 0..TEILE {
            for (n, e) in ecken.iter().enumerate() {
                let (_, hinaus, _) = lage[zeile + usize::from(e[2])];
                let normale = match (gleich(1), gleich(0)) {
                    (Some(aussen), _) => plus([0.0; 3], if blockig { halt.zurueck } else { hinaus }, vor(aussen)),
                    (_, rechts) => plus([0.0; 3], quer, vor(rechts == Some(true))),
                };
                let texel = [kasten.texel[f * 4 + n][0], 1.0 + zeile as f32 + if e[2] { 1.0 } else { 0.0 }];
                setze(f * 4 + n, zeile, *e, texel, normale);
            }
        }
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tuch::Tuecher;
    use std::time::Instant;
    /// The box as the game lays it out: up, down, left, front, right, back.
    pub fn kasten() -> Vec<([f32; 3], [f32; 2])> {
        let p = |x: f32, y: f32, z: f32| [x / 16.0 + 3.0, 5.0 - y / 16.0, z / 16.0];
        let uv = |u: f32, v: f32| [0.25 + u / 640.0, 0.5 + v / 640.0];
        // Outside is +z here; x runs from -5 to 5.
        let (l, r) = (-5.0, 5.0);
        let f = |a: [([f32; 3], [f32; 2]); 4]| a;
        [
            f([(p(r, 0., 0.), uv(11., 1.)), (p(l, 0., 0.), uv(1., 1.)), (p(l, 0., 1.), uv(1., 0.)), (p(r, 0., 1.), uv(11., 0.))]),
            f([(p(r, 16., 1.), uv(21., 1.)), (p(l, 16., 1.), uv(11., 1.)), (p(l, 16., 0.), uv(11., 0.)), (p(r, 16., 0.), uv(21., 0.))]),
            f([(p(l, 0., 1.), uv(1., 1.)), (p(l, 0., 0.), uv(0., 1.)), (p(l, 16., 0.), uv(0., 17.)), (p(l, 16., 1.), uv(1., 17.))]),
            f([(p(r, 0., 1.), uv(11., 1.)), (p(l, 0., 1.), uv(1., 1.)), (p(l, 16., 1.), uv(1., 17.)), (p(r, 16., 1.), uv(11., 17.))]),
            f([(p(r, 0., 0.), uv(12., 1.)), (p(r, 0., 1.), uv(11., 1.)), (p(r, 16., 1.), uv(11., 17.)), (p(r, 16., 0.), uv(12., 17.))]),
            f([(p(l, 0., 0.), uv(22., 1.)), (p(r, 0., 0.), uv(12., 1.)), (p(r, 16., 0.), uv(12., 17.)), (p(l, 16., 0.), uv(22., 17.))]),
        ]
        .concat()
    }
    #[test]
    fn gerade_haengend_ist_es_der_kasten_des_spiels() {
        let v = kasten();
        let k = lies(&v).unwrap();
        assert!((k.px - 1.0 / 16.0).abs() < 1e-6);
        assert_eq!(k.oben[0][0], 3.0 - 5.0 / 16.0);
        let halt = Halt { oben: k.oben.map(weit), zurueck: [0.0, 0.0, 1.0], runter: [0.0, -1.0, 0.0] };
        let gerade: Reihen = std::array::from_fn(|i| halt.oben.map(|o| plus(o, halt.runter, i as f64 / 16.0)));
        for blockig in [false, true] {
            let n = baue(&k, &gerade, &halt, blockig);
            assert_eq!(n.len() % 4, 0);
            for (i, p) in v.iter().enumerate() {
                assert!(
                    n.iter().any(|q| q.aus == i && laenge(minus(weit(q.ort), weit(p.0))) < 1e-4 && (q.uv[0] - p.1[0]).abs() < 1e-5 && (q.uv[1] - p.1[1]).abs() < 1e-5),
                    "Ecke {i} fehlt, blockig {blockig}"
                );
            }
            // Every face looks the way it is wound, as the game's do.
            for q in n.chunks(4) {
                let w = kreuz(minus(weit(q[1].ort), weit(q[0].ort)), minus(weit(q[2].ort), weit(q[0].ort)));
                assert!(mal(w, weit(q[0].normale)) > 0.0, "{q:?}");
            }
        }
    }
    #[test]
    fn anderes_modell_bleibt_wie_es_ist() {
        assert!(lies(&kasten()[..20]).is_none());
        let mut v = kasten();
        v[0].0[1] += 1.0;
        assert!(lies(&v).is_none());
        let halt = Halt { oben: [[0.0; 3], [0.6, 0.0, 0.0]], zurueck: [0.0, 0.0, 1.0], runter: [0.0, -1.0, 0.0] };
        let r = Tuecher::default().reihen(1, halt, 0.0, Instant::now(), &crate::Wahl::default());
        assert!(baue(&lies(&kasten()).unwrap(), &r, &halt, false).iter().all(|p| p.ort.iter().chain(&p.normale).all(|c| c.is_finite())));
    }
}
