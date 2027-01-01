//! Reads GIF files, picture by picture. Every size and offset in the file is checked.

struct Leser<'a>(&'a [u8]);
impl<'a> Leser<'a> {
    fn nimm(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn b(&mut self) -> Option<u8> {
        Some(self.nimm(1)?[0])
    }
    fn w(&mut self) -> Option<usize> {
        let b = self.nimm(2)?;
        Some(usize::from(u16::from_le_bytes([b[0], b[1]])))
    }
    /// The data blocks up to the empty one.
    fn bloecke(&mut self) -> Option<Vec<u8>> {
        let mut aus = Vec::new();
        loop {
            match self.b()? {
                0 => return Some(aus),
                n => aus.extend_from_slice(self.nimm(usize::from(n))?),
            }
        }
    }
}

/// GIF's LZW, up to `genug` pixels.
fn entpacke(daten: &[u8], klein: u32, genug: usize) -> Option<Vec<u8>> {
    if !(2..=8).contains(&klein) {
        return None;
    }
    let (leeren, ende) = (1usize << klein, (1usize << klein) + 1);
    // Each entry: the one before it, its last pixel, its length.
    let mut woerter: Vec<(u16, u8, u16)> = Vec::with_capacity(4096);
    let anfang = |w: &mut Vec<(u16, u8, u16)>| {
        w.clear();
        w.extend((0..=ende).map(|i| (u16::MAX, i as u8, 1)));
    };
    anfang(&mut woerter);
    let mut breit = klein + 1;
    let (mut topf, mut bits, mut alt) = (0u32, 0u32, None::<usize>);
    let mut aus = Vec::with_capacity(genug);
    let mut eingang = daten.iter();
    while aus.len() < genug {
        while bits < breit {
            let Some(b) = eingang.next() else { return Some(aus) };
            topf |= u32::from(*b) << bits;
            bits += 8;
        }
        let code = (topf & ((1 << breit) - 1)) as usize;
        topf >>= breit;
        bits -= breit;
        if code == ende {
            break;
        }
        if code == leeren {
            anfang(&mut woerter);
            breit = klein + 1;
            alt = None;
            continue;
        }
        if code > woerter.len() || code == woerter.len() && alt.is_none() {
            return None;
        }
        // A code that is only being made repeats the last word and its first pixel.
        let neu = code == woerter.len();
        let von = if neu { alt? } else { code };
        let lang = usize::from(woerter[von].2);
        let ab = aus.len();
        aus.resize(ab + lang, 0);
        let mut w = von;
        for i in (0..lang).rev() {
            aus[ab + i] = woerter[w].1;
            w = usize::from(woerter[w].0);
        }
        let erstes = aus[ab];
        if neu {
            aus.push(erstes);
        }
        if let Some(a) = alt
            && woerter.len() < 4096
        {
            woerter.push((a as u16, erstes, woerter[a].2.saturating_add(1)));
            if woerter.len() == 1 << breit && breit < 12 {
                breit += 1;
            }
        }
        alt = Some(code);
    }
    aus.truncate(genug);
    Some(aus)
}

/// Calls `bild` with each finished picture (RGBA) and how many milliseconds it stays. Returns the
/// size, or `None` when this is no GIF or nothing in it can be read.
pub fn lies(datei: &[u8], mut bild: impl FnMut(usize, usize, &[u8], u32) -> bool) -> Option<()> {
    let mut l = Leser(datei);
    if !matches!(l.nimm(6)?, b"GIF87a" | b"GIF89a") {
        return None;
    }
    let (w, h) = (l.w()?, l.w()?);
    if w == 0 || h == 0 || w * h > 2_000_000 {
        return None;
    }
    let art = l.b()?;
    l.nimm(2)?;
    let farben = |l: &mut Leser<'_>, art: u8| -> Option<Vec<u8>> {
        Some(if art & 0x80 != 0 { l.nimm(3 << ((art & 7) + 1))?.to_vec() } else { Vec::new() })
    };
    let alle = farben(&mut l, art)?;
    let mut flaeche = vec![0u8; w * h * 4];
    let (mut dauer, mut durch, mut danach) = (100, None, 0);
    let mut etwas = false;
    // A cut-off file still gives the pictures before the cut.
    while let Some(was) = l.b() {
        match was {
            0x21 => {
                let kennung = l.b()?;
                let b = l.bloecke()?;
                if kennung == 0xF9 && b.len() >= 4 {
                    let ms = u32::from(u16::from_le_bytes([b[1], b[2]])) * 10;
                    // As browsers do: too fast to be meant.
                    dauer = if ms <= 10 { 100 } else { ms };
                    durch = (b[0] & 1 == 1).then_some(b[3]);
                    danach = b[0] >> 2 & 7;
                }
            }
            0x2C => {
                let (x, y, b, hh) = (l.w()?, l.w()?, l.w()?, l.w()?);
                let art = l.b()?;
                let eigene = farben(&mut l, art)?;
                let palette = if eigene.is_empty() { &alle } else { &eigene };
                let klein = u32::from(l.b()?);
                let Some(daten) = l.bloecke() else { break };
                if x + b > w || y + hh > h || b == 0 {
                    return None;
                }
                let punkte = entpacke(&daten, klein, b * hh)?;
                let vorher = (danach == 3).then(|| flaeche.clone());
                // Interlaced rows come in four rounds.
                let zeilen: Vec<usize> = if art & 0x40 != 0 {
                    [(0, 8), (4, 8), (2, 4), (1, 2)].iter().flat_map(|(ab, um)| (*ab..hh).step_by(*um)).collect()
                } else {
                    (0..hh).collect()
                };
                for (zeile, j) in punkte.chunks(b).zip(zeilen) {
                    for (i, p) in zeile.iter().enumerate() {
                        let n = usize::from(*p) * 3;
                        if Some(*p) != durch
                            && let Some(f) = palette.get(n..n + 3)
                        {
                            let o = ((y + j) * w + x + i) * 4;
                            flaeche[o..o + 3].copy_from_slice(f);
                            flaeche[o + 3] = 255;
                        }
                    }
                }
                etwas = true;
                if !bild(w, h, &flaeche, dauer) {
                    break;
                }
                match (danach, vorher) {
                    (3, Some(v)) => flaeche = v,
                    (2, _) => (y..y + hh).for_each(|j| flaeche[(j * w + x) * 4..(j * w + x + b) * 4].fill(0)),
                    _ => {}
                }
                (dauer, durch, danach) = (100, None, 0);
            }
            0x3B => break,
            _ => break,
        }
    }
    etwas.then_some(())
}
