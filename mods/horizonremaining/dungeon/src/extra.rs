//! The run from beside: its splits, the blessings, the abilities of the class, and the waits.
//! After NoammAddons' RunSplits, BlessingDisplay, Abilities, ArchitectDraft, WarpCooldown,
//! FreezeDisplay, SBKick and InfoDisplay.

use crate::cfg::{Cat, Feature, argb, checks, choice, color, feature, is, key, keyed, num, on, pick, slide, ticked, toggle};
use crate::hud::{Element, element};
use crate::json::Json;
use crate::pen::{HEIGHT, Pen, WHITE};
use crate::rooms::Kind;
use crate::run::{BLESSINGS, Moment};
use crate::text::{amp, cut, plain};
use crate::world::{What, World};
use mod_api::{ClientHost, Identifier, ServerboundPlayPacket};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Dungeon,
        "splits",
        "Run Splits",
        ["How long each part of the run took, by the clock and by the ticks of the server.", "La durée de chaque partie du donjon, à l'horloge et en ticks du serveur."],
        &[
            toggle("splits.doors", "Show Wither Doors", true).tip("How many wither doors were opened.", "Combien de portes wither ont été ouvertes."),
            toggle("splits.total", "Total Time", true),
            toggle("splits.lost", "Show Time Lost", true).tip("How long the server lagged for.", "Le temps perdu par les lags du serveur."),
            toggle("splits.score", "Show 300 Score Time", true),
            toggle("splits.print", "Print Splits", true).tip("Writes them in the chat at the end of the run.", "Les écrit dans le chat en fin de partie."),
        ],
    ),
    feature(
        Cat::Dungeon,
        "blessings",
        "Blessing Display",
        ["The blessings found in the run, and their levels.", "Les bénédictions trouvées dans la partie, et leurs niveaux."],
        &[
            checks("blessings.which", "Blessings", &[("Power Blessing", true), ("Time Blessing", true), ("Wisdom Blessing", true), ("Life Blessing", true), ("Stone Blessing", true)]),
            color("blessings.power", "Power Color", 0xFFAA_0000, false),
            color("blessings.time", "Time Color", 0xFFAA_00AA, false),
            color("blessings.wisdom", "Wisdom Color", 0xFF55_FFFF, false),
            color("blessings.life", "Life Color", 0xFFFF_5555, false),
            color("blessings.stone", "Stone Color", 0xFFAA_AAAA, false),
        ],
    ),
    feature(
        Cat::Dungeon,
        "abilities",
        "Abilities",
        ["Keys for the abilities of your class. Set none to keep the game's.", "Des touches pour les capacités de votre classe."],
        &[key("abilities.ult", "Ultimate Keybind", ""), key("abilities.ability", "Ability Keybind", "")],
    ),
    feature(Cat::Dungeon, "draft", "Architect Draft", ["Tells the party when your Architect's First Draft resets a puzzle.", "Dit à l'équipe quand votre Architect's First Draft réinitialise un puzzle."], &[toggle("draft.tell", "Announce Draft", true)]),
    feature(Cat::Dungeon, "warp", "Warp Cooldown", ["How long until another run can be entered.", "Le temps avant de pouvoir entrer dans une autre partie."], &[]),
    feature(
        Cat::Misc,
        "freeze",
        "Freeze Display",
        ["How long the server has said nothing.", "Depuis combien de temps le serveur ne répond plus."],
        &[color("freeze.color", "Color", 0xFFF5_4927, false), slide("freeze.least", "Threshold", 500.0, 100.0, 2000.0, 100.0, "ms"), toggle("freeze.dungeons", "Only in Dungeons", true)],
    ),
    feature(Cat::Misc, "sbkick", "SB Kick", ["How long ago SkyBlock kicked you, to know when to join again.", "Depuis quand SkyBlock vous a expulsé, pour savoir quand revenir."], &[toggle("sbkick.tell", "Send Party Message", false)]),
    feature(
        Cat::Visual,
        "clicks",
        "CPS Display",
        ["How many times a second you click, left and right.", "Combien de fois par seconde vous cliquez, à gauche et à droite."],
        &[
            pick("clicks.label", "CPS Label Position", 0, &["Right", "Left", "Hidden"]),
            color("clicks.number", "CPS Number Color", 0xFFFF_FFFF, false),
            color("clicks.line", "CPS Separator Color", 0xFFAA_AAAA, false),
            color("clicks.word", "CPS Label Color", 0xFF55_FFFF, false).among("clicks.label", &[0, 1]),
        ],
    ),
];

/// The parts of a boss fight: the name of each, and what is said as it ends.
struct Fight {
    start: String,
    parts: Vec<(String, Option<String>)>,
}
static FIGHTS: LazyLock<HashMap<String, Fight>> = LazyLock::new(|| {
    let Some(Json::Map(all)) = Json::parse(include_str!("../assets/dungeon/data/run_splits.json")) else { return HashMap::new() };
    let read = |parts: &Json| {
        let of = |part: &Json, key: &str| part.get(key).and_then(Json::text).map(str::to_owned);
        let parts = parts.items();
        // The last is the whole fight, which is written on its own.
        let own = parts.iter().filter(|p| of(p, "name").is_some_and(|n| n != "&aBoss"));
        Some(Fight { start: of(parts.first()?, "start")?, parts: own.map(|p| (of(p, "name").unwrap_or_default(), of(p, "end"))).collect() })
    };
    all.into_iter().filter_map(|(floor, parts)| Some((floor, read(&parts)?))).collect()
});
fn fight(floor: &str) -> Option<&'static Fight> {
    FIGHTS.get(floor).or_else(|| FIGHTS.get(&floor.replace('M', "F")))
}
#[derive(Default)]
pub struct Extra {
    splits: Vec<Moment>,
    score: Option<Moment>,
    doors: u32,
    lines: Vec<String>,
    print: Option<u64>,
    /// When a run was entered, and when SkyBlock threw the player out.
    entered: Option<u64>,
    kicked: Option<u64>,
    /// Which ability a key asked for.
    pub ability: Option<bool>,
}
/// "[BOSS] Livid", whichever of them speaks.
fn ends(end: &str, said: &str) -> bool {
    end == said || end.ends_with("Livid: Impossible! How did you figure out which one I was?!") && said.starts_with("[BOSS] ") && said.ends_with(" Livid: Impossible! How did you figure out which one I was?!")
}
fn defeated(said: &str) -> bool {
    said.trim_start().starts_with("☠ Defeated ")
}
pub fn hear(w: &mut World, _: &dyn ClientHost, what: &What) {
    match what {
        What::Left => {
            // Going from one world to another ends neither wait.
            let (entered, kicked) = (w.all.extra.entered, w.all.extra.kicked);
            w.all.extra = Extra { entered, kicked, ..Extra::default() };
        }
        What::Score { new, .. } if *new >= 300 && w.all.extra.score.is_none() => w.all.extra.score = Some(w.moment()),
        What::NecronDied => {
            let now = w.moment();
            let all = fight(&w.floor_name()).map_or(0, |f| f.parts.len());
            if (1..all).contains(&w.all.extra.splits.len()) {
                w.all.extra.splits.push(now);
            }
        }
        What::Over if on("splits") && is("splits.print") => w.all.extra.print = Some(w.now + 100),
        What::Tick => {
            if w.dungeon && on("splits") && !w.run.ended && w.ticks % 2 == 0 {
                w.all.extra.lines = lines(w);
            }
            if w.all.extra.print.is_some_and(|at| w.now >= at) {
                w.all.extra.print = None;
                w.all.extra.lines = lines(w);
                w.out.tell("&bRun Splits:");
                w.out.lines.extend(w.all.extra.lines.iter().cloned());
            }
        }
        What::Said(line, said) => listen(w, line, said.trim()),
        _ => {}
    }
}
fn listen(w: &mut World, _: &str, said: &str) {
    if on("warp") && w.all.extra.entered.is_none_or(|at| w.now > at + 30_000) && crate::party::enters(said) {
        w.all.extra.entered = Some(w.now);
    }
    let thrown = matches!(said, "A kick occurred in your connection, so you were put in the SkyBlock lobby!" | "You were kicked while joining that server!");
    if on("sbkick") && w.all.extra.kicked.is_none() && (thrown || said == "There was a problem joining SkyBlock, try again in a moment!") {
        w.all.extra.kicked = Some(w.now);
        if thrown && is("sbkick.tell") {
            w.out.party("You were kicked while joining that server!");
        }
    }
    if !w.dungeon {
        return;
    }
    if on("draft") && is("draft.tell") && !w.boss && w.room().is_some_and(|r| r.data.kind == Kind::Puzzle) && let Some(puzzle) = crate::text::between(said, "You used the Architect's First Draft to reset ", "!") {
        let line = format!("Used Draft to Reset {puzzle}");
        w.out.party(&line);
    }
    if said.ends_with(" opened a WITHER door!") {
        w.all.extra.doors += 1;
    }
    let Some(fight) = fight(&w.floor_name()) else { return };
    let (now, splits) = (w.moment(), &mut w.all.extra.splits);
    let reached = match splits.len() {
        0 => said == fight.start,
        n if n > fight.parts.len() => false,
        _ if defeated(said) => true,
        n => n < fight.parts.len() && fight.parts[n - 1].1.as_deref().is_some_and(|end| ends(end, said)),
    };
    if reached {
        splits.push(now);
    }
}

fn minutes(ticks: u64) -> String {
    format!("{}:{:02}", ticks / 1200, ticks / 20 % 60)
}
fn seconds(ticks: u64) -> String {
    (ticks / 20).to_string()
}
fn tenths(ticks: u64) -> String {
    if ticks >= 1200 { minutes(ticks) } else { cut(ticks as f64 / 20.0, 1) }
}
/// "1:07 (1:06)": by the clock, and by the server's ticks.
fn both(from: Moment, to: Moment, write: fn(u64) -> String) -> String {
    format!("{} §7(§b{}§7)", write(to.at.saturating_sub(from.at) / 50), write(to.tick.saturating_sub(from.tick)))
}
fn part(name: &str, from: Moment, to: Moment) -> String {
    format!("{}: {} §7(§b{}§7)", amp(name), cut(to.at.saturating_sub(from.at) as f64 / 1000.0, 2), cut(to.tick.saturating_sub(from.tick) as f64 / 20.0, 2))
}
const LINE: &str = "-----------------------";
fn lines(w: &World) -> Vec<String> {
    let (run, all) = (&w.run, &w.all.extra);
    let now = run.end.unwrap_or(w.moment());
    let unknown = || "?".to_owned();
    let since = |from: Option<Moment>, to: Option<Moment>, write| from.map_or_else(unknown, |from| both(from, to.unwrap_or(now), write));
    let mut out = Vec::new();
    if is("splits.doors") {
        out.push(format!("§8Wither Doors: §7{}", all.doors));
    }
    out.push(format!("§4Blood Open: {}", since(run.start, run.blood, minutes)));
    out.push(format!("§cWatcher Clear: {}", since(run.blood, run.cleared, seconds)));
    out.push(format!("§dPortal: {}", since(run.cleared, run.boss, tenths)));
    if is("splits.score") {
        out.push(format!("§e300 Score: {}", since(run.start, all.score, minutes)));
    }
    out.push(format!("§aBoss Entry: {}", since(run.start, run.boss, minutes)));
    if let (Some(first), Some(fight)) = (all.splits.first(), fight(&w.floor_name())) {
        out.push(LINE.into());
        for (n, (name, _)) in fight.parts.iter().enumerate().take(all.splits.len()) {
            out.push(part(name, all.splits[n], all.splits.get(n + 1).copied().unwrap_or(now)));
        }
        out.push(part("&aBoss", *first, all.splits.get(fight.parts.len()).copied().unwrap_or(now)));
    }
    if let Some(start) = run.start.filter(|_| is("splits.total") || is("splits.lost")) {
        out.push(LINE.into());
        if is("splits.total") {
            out.push(format!("§eTotal: {}", both(start, now, minutes)));
        }
        let lost = now.at.saturating_sub(start.at).saturating_sub(now.tick.saturating_sub(start.tick) * 50);
        if is("splits.lost") && lost >= 1000 {
            out.push(format!("§8Lag Lost: §c+{}s", lost / 1000));
        }
    }
    out
}

/// A key pressed in play: whether it is one of an ability.
pub fn pressed(w: &mut World, name: &str) {
    if !w.dungeon || !w.run.started || !on("abilities") {
        return;
    }
    if keyed("abilities.ult", name) {
        w.all.extra.ability = Some(true);
    } else if keyed("abilities.ability", name) {
        w.all.extra.ability = Some(false);
    }
}
/// The item is dropped as the key of the game does: one for the ultimate, the stack for the other.
pub fn cast(host: &mut dyn ClientHost, ultimate: bool) {
    // What is done, no block, no face, and no number.
    let mut body = vec![if ultimate { 4 } else { 3 }];
    body.extend([0; 10]);
    if let Ok(id) = Identifier::parse("minecraft:player_action") {
        let _ = host.send_packet(ServerboundPlayPacket::new(id, body));
    }
}

/// When the last clicks were, each button's in its turn.
static CLICKS: [[AtomicU64; 32]; 2] = [const { [const { AtomicU64::new(0) }; 32] }; 2];
static NEXT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
pub fn clicked(button: usize, now: u64) {
    if let Some(all) = CLICKS.get(button) {
        all[NEXT[button].fetch_add(1, Relaxed) as usize % all.len()].store(now, Relaxed);
    }
}
fn rate(button: usize, now: u64) -> usize {
    CLICKS[button].iter().map(|c| c.load(Relaxed)).filter(|c| *c > 0 && *c + 1000 > now).count()
}
/// When the server last said it is there.
pub static ALIVE: AtomicU64 = AtomicU64::new(0);

pub const HUDS: &[Element] = &[
    element("splits", "Run Splits", [10.0, 180.0], || on("splits"), |pen, w, sample| {
        if w.dungeon && !w.all.extra.lines.is_empty() {
            return Some(pen.lines(&w.all.extra.lines));
        }
        sample.then(|| pen.lines(&["§4Blood Open: 1:07 §7(§b1:06§7)", "§cWatcher Clear: 67 §7(§b66§7)", "§dPortal: 4,2 §7(§b4,1§7)", "§aBoss Entry: 5:49 §7(§b5:47§7)"].map(str::to_owned)))
    }),
    element("blessings", "Blessing Display", [10.0, 130.0], || on("blessings"), blessings),
    element("warp", "Warp Cooldown", [440.0, 420.0], || on("warp"), |pen, w, sample| {
        let left = w.all.extra.entered.and_then(|at| (at + 30_000).checked_sub(w.now)).filter(|n| *n > 0).or(sample.then_some(30_000))?;
        Some([pen.text(&format!("§bWarp Cooldown: §f{}s", left.div_ceil(1000)), [0.0; 2], WHITE), HEIGHT])
    }),
    element("freeze", "Freeze Display", [480.0, 200.0], || on("freeze"), |pen, w, sample| {
        let since = ALIVE.load(Relaxed);
        let quiet = pen.now.saturating_sub(since);
        let shows = since > 0 && quiet as f64 > num("freeze.least") && (w.dungeon || !is("freeze.dungeons"));
        let text = format!("{}ms", if shows { quiet } else { sample.then_some(567)? });
        pen.middle(&text, [0.0; 2], argb("freeze.color"), 1.0);
        Some([pen.width(&text), HEIGHT])
    })
    .centred(),
    element("sbkick", "SB Kick", [480.0, 250.0], || on("sbkick"), |pen, w, sample| {
        let since = w.all.extra.kicked.map(|at| w.now.saturating_sub(at)).filter(|n| *n < 60_000 && !(w.dungeon && *n > 10_000)).or(sample.then_some(12_340))?;
        Some(pen.centred(&[format!("§cLast kicked from SkyBlock §b{}s ago", cut(since as f64 / 1000.0, 2))]))
    })
    .centred()
    .sized(1.5),
    element("clicks", "CPS Display", [480.0, 440.0], || on("clicks"), |pen, w, sample| {
        let rates = [rate(0, pen.now), rate(1, pen.now)];
        // Not shown before the game is there.
        if w.ticks == 0 && !sample {
            return None;
        }
        let [left, line, right] = [rates[0].to_string(), " | ".to_owned(), rates[1].to_string()];
        let (word, number) = (argb("clicks.word"), argb("clicks.number"));
        let mut parts = vec![(left, number), (line, argb("clicks.line")), (right, number)];
        match choice("clicks.label") {
            0 => parts.push((" CPS".into(), word)),
            1 => parts.insert(0, ("CPS ".into(), word)),
            _ => {}
        }
        // The line between the two stays where it is.
        let before = parts.iter().position(|p| p.0 == " | ").unwrap_or(0);
        let mut x = -parts[..before].iter().map(|p| pen.width(&p.0)).sum::<f32>() - pen.width(" | ") / 2.0;
        let mut wide = 0.0;
        for (text, tint) in &parts {
            let end = pen.text(text, [x, 0.0], *tint);
            wide += end - x;
            x = end;
        }
        Some([wide, HEIGHT])
    })
    .centred(),
];
fn blessings(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    const SHOWN: [(&str, &str); 5] = [("Power", "blessings.power"), ("Time", "blessings.time"), ("Wisdom", "blessings.wisdom"), ("Life", "blessings.life"), ("Stone", "blessings.stone")];
    let (mut y, mut wide) = (0.0, 0.0_f32);
    for (n, (name, tint)) in SHOWN.iter().enumerate().filter(|(n, _)| ticked("blessings.which", *n)) {
        let _ = n;
        let level = BLESSINGS.iter().position(|b| b == name).map_or(0, |b| w.run.blessings[b]);
        let level = if level > 0 && w.dungeon { level } else if sample { 5 } else { continue };
        wide = wide.max(pen.text(&format!("{name} §f{level}"), [0.0, y], argb(tint)));
        y += HEIGHT;
    }
    (y > 0.0).then_some([wide, y])
}

/// What the line over the hotbar loses. Its parts stand apart by several spaces.
pub fn shorten(line: &str, drops: impl Fn(&str) -> bool) -> Option<String> {
    let mut parts: Vec<String> = vec![String::new()];
    let mut spaces = String::new();
    for c in line.chars() {
        if c == ' ' {
            spaces.push(c);
            continue;
        }
        if spaces.len() > 2 && c != '§' || spaces.len() > 2 {
            parts.push(String::new());
        } else {
            let last = parts.last_mut()?;
            last.push_str(&spaces);
        }
        spaces.clear();
        parts.last_mut()?.push(c);
    }
    let all = parts.len();
    parts.retain(|p| !drops(plain(p).trim()));
    (parts.len() < all).then(|| parts.join("     "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone, drawn};

    #[test]
    fn a_fight_is_split() {
        let _alone = alone();
        let mut w = World::default();
        (w.dungeon, w.floor, w.boss) = (true, 7, true);
        w.run.start = Some(Moment { tick: 0, at: 1000 });
        let said = |w: &mut World, at: u64, said: &str| {
            (w.now, w.beat) = (1000 + at * 50, at);
            hear(w, &Fake::default(), &What::Said(said.into(), said.into()));
        };
        said(&mut w, 100, "[BOSS] Maxor: WELL! WELL! WELL! LOOK WHO'S HERE!");
        said(&mut w, 200, "[BOSS] Storm: Pathetic Maxor, just like expected.");
        said(&mut w, 300, "nothing");
        assert_eq!(w.all.extra.splits.len(), 2);
        let all = lines(&w);
        assert!(all.iter().any(|l| l == "§5Maxor: 5,00 §7(§b5,00§7)"), "{all:?}");
        assert!(all.iter().any(|l| l.starts_with("§aBoss: 10,00")), "{all:?}");
        assert!(FIGHTS.len() >= 8, "{}", FIGHTS.len());
        assert!(ends("[BOSS] Crossed Livid: Impossible! How did you figure out which one I was?!", "[BOSS] Doctor Livid: Impossible! How did you figure out which one I was?!"));
    }
    #[test]
    fn the_line_over_the_hotbar_is_shortened() {
        let line = "§c1234/1234❤     §a567§a❈ Defense     §b200/300✎ Mana";
        assert_eq!(shorten(line, |p| p.ends_with("❈ Defense")).as_deref(), Some("§c1234/1234❤     §b200/300✎ Mana"));
        assert_eq!(shorten(line, |_| false), None);
    }
    #[test]
    fn clicks_are_counted_for_a_second() {
        for n in 0..5 {
            clicked(0, 5000 + n * 100);
        }
        assert_eq!((rate(0, 5450), rate(0, 7000), rate(1, 5450)), (5, 0, 0));
        let _alone = alone();
        let log = drawn([960.0, 540.0], &Fake::default(), |pen| assert!((HUDS[5].draw)(pen, &World::default(), true).is_some()));
        assert!(log.contains("CPS"));
    }
}
