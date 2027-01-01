//! A cape inside a skin. A skin is a 64x64 picture, but the player model leaves some corners of it
//! unused. The cape goes there, so whoever gets the skin (and Mojang gives it to everyone) has the
//! cape too: no server of any kind is needed. Without this mod nothing of it shows.
use crate::cape::bild::{self, B, Bild, GROSS, Umhang};
use crate::cape::foto;
use std::collections::HashMap;

const S: usize = 64;
/// Ours, and which version.
const MARKE: [u8; 4] = *b"CCv2";

/// Every pixel of a skin no part of the player shows, in a fixed order.
pub fn stellen() -> Vec<usize> {
    let mut belegt = [false; S * S];
    // Where each box of the model starts, and its width, height and depth. The wide arms, which
    // cover the slim ones too.
    let kisten = [
        (0, 0, 8, 8, 8), (32, 0, 8, 8, 8),
        (0, 16, 4, 12, 4), (16, 16, 8, 12, 4), (40, 16, 4, 12, 4),
        (0, 32, 4, 12, 4), (16, 32, 8, 12, 4), (40, 32, 4, 12, 4),
        (0, 48, 4, 12, 4), (16, 48, 4, 12, 4), (32, 48, 4, 12, 4), (48, 48, 4, 12, 4),
    ];
    for (x, y, w, h, d) in kisten {
        for (rx, ry, rw, rh) in [(x + d, y, 2 * w, d), (x, y + d, 2 * (w + d), h)] {
            for j in ry..ry + rh {
                belegt[j * S + rx..j * S + rx + rw].fill(true);
            }
        }
    }
    (0..S * S).filter(|i| !belegt[*i]).collect()
}
/// The parts of a cape's picture that show: the cape itself, then the elytra's wings.
fn umhang_stellen() -> (Vec<usize>, Vec<usize>) {
    let alle = |r: [(usize, usize, usize, usize); 2]| {
        r.into_iter().flat_map(|(x, y, w, h)| (y..y + h).flat_map(move |j| (x..x + w).map(move |i| j * B + i))).collect()
    };
    (alle([(1, 0, 20, 1), (0, 1, 22, 16)]), alle([(24, 0, 20, 2), (22, 2, 24, 20)]))
}
fn summe(b: &[u8]) -> [u8; 4] {
    b.iter().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193)).to_le_bytes()
}

/// The back of the cape, 10x16: all an animated one keeps; the rest is made from it.
fn ruecken() -> impl Iterator<Item = usize> {
    (1..17).flat_map(|y| (1..11).map(move |x| y * B + x))
}
const FARBEN: usize = 32;

/// At most [`FARBEN`] colours for all of these, by halving the widest group again and again.
fn palette(alle: impl Iterator<Item = [u8; 3]>) -> Vec<[u8; 3]> {
    let mut zahl: HashMap<[u8; 3], u64> = HashMap::new();
    alle.for_each(|c| *zahl.entry(c).or_default() += 1);
    let mut start: Vec<_> = zahl.into_iter().collect();
    start.sort_unstable();
    let mut gruppen = vec![start];
    while gruppen.len() < FARBEN {
        let spanne = |g: &Vec<([u8; 3], u64)>| {
            (0..3).map(|k| (g.iter().map(|c| c.0[k]).max().unwrap_or(0) - g.iter().map(|c| c.0[k]).min().unwrap_or(0), k)).max().unwrap_or((0, 0))
        };
        // Wide groups with many pixels first.
        let wert = |g: &Vec<([u8; 3], u64)>| f64::from(spanne(g).0) * (g.iter().map(|c| c.1).sum::<u64>() as f64).powf(0.35);
        let Some((n, _)) = gruppen.iter().enumerate().filter(|g| g.1.len() > 1).max_by(|a, b| wert(a.1).total_cmp(&wert(b.1))) else { break };
        let mut g = gruppen.swap_remove(n);
        let k = spanne(&g).1;
        g.sort_by_key(|c| (c.0[k], c.0));
        let halb = g.iter().map(|c| c.1).sum::<u64>() / 2;
        let mut bis = 0;
        let schnitt = g.iter().position(|c| { bis += c.1; bis > halb }).unwrap_or(0).clamp(1, g.len() - 1);
        gruppen.push(g.split_off(schnitt));
        gruppen.push(g);
    }
    gruppen
        .iter()
        .map(|g| {
            let n: u64 = g.iter().map(|c| c.1).sum();
            [0, 1, 2].map(|k| ((g.iter().map(|c| u64::from(c.0[k]) * c.1).sum::<u64>() + n / 2) / n.max(1)) as u8)
        })
        .collect()
}
fn farbe(p: &[u8], i: usize) -> [u8; 3] {
    [p[i * 4], p[i * 4 + 1], p[i * 4 + 2]]
}

/// The one form a cape is kept in, on disk as in the skin; always small enough for one.
pub fn packe(cape: &Umhang) -> Option<Vec<u8>> {
    let art = if cape.fein() { 2 } else { u8::from(cape.bilder.len() > 1) };
    let mut b = vec![art, cape.bilder.len() as u8];
    b.extend(cape.ms.to_le_bytes());
    if art == 2 {
        let fotos: Vec<Vec<u8>> = cape.bilder.iter().filter_map(|b| b.fein.clone()).collect();
        // Ten bytes go to the mark, the sum and the length.
        b.extend(foto::packe(&fotos, stellen().len() * 3 - 10 - b.len())?);
        return Some(b);
    }
    if let [cape] = cape.bilder.as_slice() {
        let cape = &cape.klein;
        let (tuch, fluegel) = umhang_stellen();
        // Which pixels are there at all, one bit each.
        let da: Vec<bool> = tuch.iter().chain(&fluegel).map(|i| cape[i * 4 + 3] >= 128).collect();
        b.extend(da.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, d)| a | u8::from(*d) << i)));
        tuch.into_iter().for_each(|i| b.extend(farbe(cape, i)));
        // The wings with a little less colour, or it wouldn't fit.
        for i in fluegel {
            let [r, g, bl] = farbe(cape, i).map(u16::from);
            b.extend_from_slice(&((r >> 3) << 11 | (g >> 2) << 5 | bl >> 3).to_le_bytes());
        }
        return Some(b);
    }
    let mut farben = palette(cape.bilder.iter().flat_map(|p| ruecken().map(|i| farbe(&p.klein, i))));
    farben.resize(FARBEN, [0; 3]);
    b.extend(farben.iter().flatten());
    for p in &cape.bilder {
        // Five bits a pixel.
        let mut bits = [0u8; 100];
        for (n, i) in ruecken().enumerate() {
            let c = farbe(&p.klein, i);
            let weit = |f: &[u8; 3]| (0..3).map(|k| (i32::from(f[k]) - i32::from(c[k])).pow(2)).sum::<i32>();
            let nr = (0..FARBEN).min_by_key(|k| weit(&farben[*k])).unwrap_or(0);
            (0..5).filter(|k| nr >> k & 1 == 1).for_each(|k| bits[(n * 5 + k) / 8] |= 1 << ((n * 5 + k) % 8));
        }
        b.extend(bits);
    }
    Some(b)
}
/// Without unpacking it: whether it is a photo, how many pictures, and how long each one shows.
pub fn kopf(b: &[u8]) -> Option<(bool, usize, u16)> {
    let (foto, zahl) = (*b.first()? == 2, usize::from(*b.get(1)?));
    let hoechstens = if foto { bild::FOTOS } else { bild::BILDER };
    let ms = u16::from_le_bytes([*b.get(2)?, *b.get(3)?]);
    (1..=hoechstens).contains(&zahl).then(|| (foto, zahl, bild::dauer(ms.into())))
}
pub fn entpacke(b: &[u8]) -> Option<Umhang> {
    let (kopf, b) = b.split_at_checked(4)?;
    let (art, zahl, ms) = (kopf[0], usize::from(kopf[1]), u32::from(u16::from_le_bytes([kopf[2], kopf[3]])));
    if art == 2 {
        let fotos = (zahl <= bild::FOTOS).then(|| foto::entpacke(b, zahl))??;
        return Umhang::neu(fotos.into_iter().map(Bild::aus_foto).collect(), ms);
    }
    if zahl == 1 {
        let (tuch, fluegel) = umhang_stellen();
        let bits = (tuch.len() + fluegel.len()).div_ceil(8);
        let (da, farben) = b.split_at_checked(bits)?;
        let (f1, f2) = farben.split_at_checked(tuch.len() * 3)?;
        let deckt = |n: usize| if da[n / 8] >> (n % 8) & 1 == 1 { 255 } else { 0 };
        let mut aus = vec![0u8; GROSS];
        for (n, i) in tuch.iter().enumerate() {
            aus[i * 4..i * 4 + 3].copy_from_slice(&f1[n * 3..n * 3 + 3]);
            aus[i * 4 + 3] = deckt(n);
        }
        for (n, i) in fluegel.iter().enumerate() {
            let v = u32::from(u16::from_le_bytes([*f2.get(n * 2)?, *f2.get(n * 2 + 1)?]));
            let farbe = [(v >> 11) * 255 / 31, (v >> 5 & 63) * 255 / 63, (v & 31) * 255 / 31];
            aus[i * 4..i * 4 + 3].copy_from_slice(&farbe.map(|c| c as u8));
            aus[i * 4 + 3] = deckt(tuch.len() + n);
        }
        return Umhang::neu(vec![Bild { klein: aus, fein: None }], ms);
    }
    let (farben, rest) = b.split_at_checked(FARBEN * 3)?;
    let bilder = (0..zahl).map(|z| {
        let bits = rest.get(z * 100..z * 100 + 100)?;
        let mut aus = vec![0u8; GROSS];
        for (n, i) in ruecken().enumerate() {
            let nr = (0..5).fold(0, |a, k| a | usize::from(bits[(n * 5 + k) / 8] >> ((n * 5 + k) % 8) & 1) << k);
            aus[i * 4..i * 4 + 3].copy_from_slice(&farben[nr * 3..nr * 3 + 3]);
            aus[i * 4 + 3] = 255;
        }
        bild::naht(&mut aus);
        bild::fluegel(&mut aus);
        Some(Bild { klein: aus, fein: None })
    });
    Umhang::neu(bilder.collect::<Option<_>>()?, ms)
}

/// Puts a cape in the unused corners of a skin (64x64 RGBA); `None` clears them.
pub fn lege(skin: &mut [u8], gepackt: Option<&[u8]>) -> bool {
    if skin.len() != S * S * 4 {
        return false;
    }
    let stellen = stellen();
    let alles = gepackt.map_or(Vec::new(), |b| {
        // The length too, so what follows can't matter.
        let b = [&(b.len() as u16).to_le_bytes()[..], b].concat();
        [&MARKE[..], &summe(&b), &b].concat()
    });
    if alles.len() > stellen.len() * 3 {
        return false;
    }
    for (n, s) in stellen.into_iter().enumerate() {
        for k in 0..3 {
            skin[s * 4 + k] = alles.get(n * 3 + k).copied().unwrap_or(0);
        }
        // Opaque, so no program on the way drops the colours.
        skin[s * 4 + 3] = if n * 3 < alles.len() { 255 } else { 0 };
    }
    true
}

/// The cape in a skin, if there is one.
pub fn lies(skin: &[u8]) -> Option<Vec<u8>> {
    if skin.len() != S * S * 4 {
        return None;
    }
    let b: Vec<u8> = stellen().into_iter().flat_map(|s| farbe(skin, s)).collect();
    let lang = usize::from(u16::from_le_bytes([b[8], b[9]]));
    let inhalt = b.get(8..10 + lang)?;
    (b[..4] == MARKE && summe(inhalt) == b[4..8]).then(|| inhalt[2..].to_vec())
}

/// RGBA as a PNG, without compression; a skin is small enough.
pub fn png(w: u32, h: u32, p: &[u8]) -> Vec<u8> {
    fn crc(b: &[u8]) -> u32 {
        !b.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
    }
    let mut aus = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut stueck = |art: &[u8; 4], inhalt: &[u8]| {
        let b = [art.as_slice(), inhalt].concat();
        aus.extend((inhalt.len() as u32).to_be_bytes());
        aus.extend(&b);
        aus.extend(crc(&b).to_be_bytes());
    };
    stueck(b"IHDR", &[w.to_be_bytes().as_slice(), &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat());
    let roh: Vec<u8> = p.chunks(w as usize * 4).flat_map(|z| std::iter::once(0).chain(z.iter().copied())).collect();
    let mut z = vec![0x78, 0x01];
    let n = roh.chunks(0xFFFF).count();
    for (i, c) in roh.chunks(0xFFFF).enumerate() {
        z.push(u8::from(i + 1 == n));
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (a, b) = roh.iter().fold((1u32, 0u32), |(a, b), x| { let a = (a + u32::from(*x)) % 65521; (a, (a + b) % 65521) });
    z.extend((b << 16 | a).to_be_bytes());
    stueck(b"IDAT", &z);
    stueck(b"IEND", &[]);
    aus
}
