//! `/buildedit files ...`: test commands. `paste x y z` writes every blueprint and schematic of the
//! mod's folders side by side as one edit, `check` compares the world with the files.
use super::{With, cells, open, pick};
use crate::api::Cx;
use crate::world::edit::Builder;
use crate::world::{P, states::is};
use std::sync::Mutex;

type Pasted = (String, Vec<(P, u32)>);
static PASTED: Mutex<Vec<Pasted>> = Mutex::new(Vec::new());

pub fn command(words: &[&str], cx: &mut Cx<'_>) {
    let mut kept = PASTED.lock().unwrap_or_else(|e| e.into_inner());
    match words {
        ["paste", x, y, z] => {
            let [Ok(mut x), Ok(y), Ok(z)] = [x, y, z].map(|v| v.parse::<i32>()) else { return };
            let start = x;
            kept.clear();
            let (mut out, mut row, mut deep) = (Builder::default(), z, 0);
            let mut tiles = Vec::new();
            let states = cx.states.clone();
            let host: &dyn mod_api::ClientHost = cx.game.host();
            let with = With { states: &states, upgrade: &host };
            let ends = ["bp", "schem", "schematic", "litematic", "nbt"];
            for f in ["blueprints", "schematics", "structures"].iter().flat_map(|k| pick::list(&pick::own(k), &ends).1) {
                let name = pick::label(&f);
                match open(&f, &with) {
                    Err(e) => log::warn!("files: {name}: {e}"),
                    Ok(l) => {
                        if let Some(c) = l.complaint() {
                            log::warn!("files: {name}: {c}");
                        }
                        let edit = l.clip.at([x, y, row]);
                        tiles.extend(edit.tiles);
                        let all: Vec<(P, u32)> = cells(&l.clip).map(|(p, s)| ([p[0] + x, p[1] + y, p[2] + row], s)).collect();
                        all.iter().for_each(|(p, s)| out.set(*p, *s));
                        log::info!("files: {name}: {} blocks, {} block entities, {} entities, {:?}", all.len(), l.clip.edit.tiles.len(), l.clip.entities.len(), l.clip.size);
                        kept.push((name, all));
                        deep = deep.max(l.clip.size[2]);
                        x += l.clip.size[0] + 2;
                        if x > start + 90 {
                            (x, row, deep) = (start, row + deep + 2, 0);
                        }
                    }
                }
            }
            let mut edit = out.finish("Paste files");
            edit.tiles = tiles;
            cx.history.run(edit, cx.dimension);
        }
        ["check"] => {
            let mut bad = 0;
            for (name, all) in kept.iter() {
                let wrong: Vec<&(P, u32)> = all.iter().filter(|(p, s)| cx.game.state(*p) != *s).collect();
                if let Some((p, s)) = wrong.first() {
                    bad += 1;
                    log::warn!("files: {name}: {} of {} differ, first {p:?}: {} instead of {}", wrong.len(), all.len(), cx.states.text(cx.game.state(*p)), cx.states.text(*s));
                }
            }
            let blocks = all_blocks(&kept, cx);
            log::info!("files: {} files, {blocks} blocks, {bad} with differences", kept.len());
        }
        // The selection's exact states, and a number that changes with any of them.
        ["count"] => {
            use std::hash::{Hash, Hasher};
            let (mut all, mut hash) = (std::collections::BTreeMap::<u32, u64>::new(), std::hash::DefaultHasher::new());
            for (s, m) in cx.selection.sections() {
                for p in m.iter().map(|i| crate::world::block_at(s, i)) {
                    let state = cx.game.state(p);
                    (p, state).hash(&mut hash);
                    *all.entry(state).or_default() += 1;
                }
            }
            let mut all: Vec<_> = all.into_iter().collect();
            all.sort_by_key(|a| std::cmp::Reverse(a.1));
            log::info!("files: {:x}, {} states: {:?}", hash.finish(), all.len(), all.iter().take(12).map(|(s, n)| (cx.states.text(*s), n)).collect::<Vec<_>>());
        }
        // The user's hotbars and presets as the tools read them.
        ["presets"] => {
            for f in pick::list(&pick::own("tool_presets"), &[]).0 {
                let kind = pick::label(&f);
                log::info!("files: {kind}: {} presets", crate::editor::presets::names(&kind).len());
            }
            let states = cx.states.clone();
            let known = |n: &str| states.parse(n).is_some();
            for n in crate::editor::presets::names("noise_painter") {
                let v = crate::editor::presets::load("noise_painter", &n).unwrap_or_default();
                let all: Vec<&str> = v["blocks"].as_array().into_iter().flatten().filter_map(|b| b["block"].as_str()).collect();
                log::info!("files: {n}: {} of {} blocks known", all.iter().filter(|b| known(b)).count(), all.len());
            }
            for f in std::fs::read_dir(pick::own("hotbars")).into_iter().flatten().flatten() {
                log::info!("files: hotbars {:?}: {:?}", f.file_name(), std::fs::read(f.path()).map_err(|e| e.to_string()).and_then(|b| super::axiom::hotbars(&b)));
            }
        }
        _ => log::warn!("/buildedit files paste X Y Z, /buildedit files check"),
    }
}
fn all_blocks(kept: &[Pasted], cx: &Cx<'_>) -> usize {
    kept.iter().map(|k| k.1.iter().filter(|c| !cx.states.is(c.1, is::AIR)).count()).sum()
}
