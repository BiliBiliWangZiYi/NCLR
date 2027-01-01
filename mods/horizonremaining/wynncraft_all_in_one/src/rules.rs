//! Wynncraft rules in plain Rust, with no game types, so they are tested without the game.

/// Digits of the health and mana numbers sit at U+E010..=U+E019, their slash at U+E01F.
const STAT_DIGIT: u32 = 0xE010;
const STAT_SLASH: u32 = 0xE01F;
/// The level's digits sit at U+E000..=U+E009.
const LEVEL_DIGIT: u32 = 0xE000;
/// The experience strip is one sign per filled step, between two pen moves of its own.
const XP_STEPS: u32 = 53;
const XP_FIRST: [u32; 2] = [0xE110, 0xE150];
const XP_MOVES: [i32; 2] = [-0x59, -0x5B];
/// The pen move of -1 between two digits of one number.
const DIGIT_JOIN: u32 = 0xCFFFF;
const PEN_ZERO: i32 = 0xD0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub now: u32,
    pub max: u32,
}

impl Stat {
    pub fn fraction(self) -> f32 {
        if self.max == 0 { 0.0 } else { (self.now as f32 / self.max as f32).clamp(0.0, 1.0) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionBar {
    pub mana: Option<Stat>,
    pub health: Option<Stat>,
    pub level: Option<u32>,
    pub xp: Option<Xp>,
}

/// How far the strip above the hotbar is filled. While gathering it is the profession's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xp {
    pub steps: u32,
    pub profession: bool,
}

impl Xp {
    pub fn share(self) -> f32 {
        self.steps as f32 / XP_STEPS as f32
    }
}

fn digit(code: u32, base: u32) -> Option<u32> {
    code.checked_sub(base).filter(|d| *d < 10)
}

pub fn parse_action_bar(text: &str) -> ActionBar {
    let tokens = tokens(text);
    let mut bar = ActionBar::default();
    let mut clash = false;
    let mut i = 0;
    while i < tokens.len() {
        let Some((now, after)) = number(&tokens, i, STAT_DIGIT) else {
            i += 1;
            continue;
        };
        let start = i;
        i = after;
        let slash = skip_move(&tokens, after);
        if tokens.get(slash) == Some(&Token::Glyph(STAT_SLASH))
            && let Some((max, end)) = number(&tokens, skip_move(&tokens, slash + 1), STAT_DIGIT)
        {
            // The server sends the two in either order, but each starts from the screen's
            // centre: health is drawn to its left, mana to its right.
            let side = match start.checked_sub(1).map(|before| tokens[before]) {
                Some(Token::Move(by)) if by < 0 => &mut bar.health,
                Some(Token::Move(_)) => &mut bar.mana,
                _ => return ActionBar::default(),
            };
            clash |= side.replace(Stat { now, max }).is_some();
            i = end;
        }
    }
    // A layout this version doesn't know: showing nothing beats showing wrong bars.
    if clash || bar.health.is_none() || bar.mana.is_none() {
        bar = ActionBar::default();
    }
    bar.xp = tokens.windows(3).find_map(|three| {
        let [Token::Move(before), Token::Glyph(sign), Token::Move(after)] = *three else { return None };
        let kind = XP_FIRST.iter().position(|first| (*first..first + XP_STEPS).contains(&sign))?;
        ([before, after] == XP_MOVES).then(|| Xp { steps: sign - XP_FIRST[kind], profession: kind == 1 })
    });
    bar.level = level(&tokens);
    bar
}

/// The level is centred on its badge: the pen moves back as far before it as after it. The badge
/// itself changes its sign all the time.
fn level(tokens: &[Token]) -> Option<u32> {
    const JOIN: Token = Token::Move(-2);
    let mut parts = tokens.iter().enumerate().filter(|(_, t)| matches!(t, Token::Move(by) if *by < -2));
    parts.find_map(|(at, before)| {
        let end = at + 1 + tokens[at + 1..].iter().position(|t| matches!(t, Token::Move(_)) && *t != JOIN)?;
        let digits: Vec<Token> = tokens[at + 1..end].iter().copied().filter(|t| *t != JOIN).collect();
        let (level, read) = number(&digits, 0, LEVEL_DIGIT)?;
        (tokens[end] == *before && read == digits.len()).then_some(level)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Glyph(u32),
    /// The pen moves by this many pixels. The -1 that joins a number's digits is left out.
    Move(i32),
}

fn tokens(text: &str) -> Vec<Token> {
    text.chars()
        .map(u32::from)
        .filter_map(|code| match code {
            0xE000..=0xF8FF => Some(Token::Glyph(code)),
            DIGIT_JOIN => None,
            0xCF000..=0xD1000 => Some(Token::Move(code as i32 - PEN_ZERO)),
            _ => None,
        })
        .collect()
}

fn skip_move(tokens: &[Token], at: usize) -> usize {
    at + usize::from(matches!(tokens.get(at), Some(Token::Move(_))))
}

fn number(tokens: &[Token], start: usize, base: u32) -> Option<(u32, usize)> {
    let mut value: Option<u32> = None;
    let mut at = start;
    while let Some(Token::Glyph(code)) = tokens.get(at)
        && let Some(d) = digit(*code, base)
    {
        value = Some(value.unwrap_or(0).checked_mul(10)?.checked_add(d)?);
        at += 1;
    }
    value.map(|v| (v, at))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub name: String,
    pub seconds: u32,
    pub colour: u32,
}

/// Timed lines such as `Name (1:30)`, read from the tab list's footer.
pub fn parse_effects(footer: &str) -> Vec<Effect> {
    footer.lines().flat_map(effects_in_line).take(20).collect()
}

fn effects_in_line(line: &str) -> Vec<Effect> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        let Some(len) = rest[open..].find(')') else { break };
        if let Some(seconds) = clock(&rest[open + 1..open + len]) {
            let (name, colour) = coloured(&rest[..open]);
            if !name.is_empty() {
                found.push(Effect { name, seconds, colour });
            }
        }
        rest = &rest[open + len + 1..];
    }
    found
}

/// The words of a text with colour codes, and the colour that stands out: that of the sign before
/// the name, as the name itself is grey.
fn coloured(text: &str) -> (String, u32) {
    const CODES: [u32; 16] = [
        0x00_0000, 0x00_00AA, 0x00_AA00, 0x00_AAAA, 0xAA_0000, 0xAA_00AA, 0xFF_AA00, 0xAA_AAAA,
        0x55_5555, 0x55_55FF, 0x55_FF55, 0x55_FFFF, 0xFF_5555, 0xFF_55FF, 0xFF_FF55, 0xFF_FFFF,
    ];
    let mut colour = 0xFF_FFFF;
    let mut name = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            name.extend(Some(c).filter(|c| c.is_ascii_graphic() || *c == ' '));
            continue;
        }
        let new = match chars.next() {
            Some('#') => {
                let hex: String = chars.by_ref().take(8).collect();
                hex.get(..6).and_then(|rgb| u32::from_str_radix(rgb, 16).ok())
            }
            Some(code) => code.to_digit(16).map(|code| CODES[code as usize]),
            None => None,
        };
        let is_grey = |rgb: u32| rgb >> 16 == rgb >> 8 & 0xFF && rgb >> 16 == rgb & 0xFF;
        colour = new.filter(|rgb| !is_grey(*rgb)).unwrap_or(colour);
    }
    (name.split_whitespace().collect::<Vec<_>>().join(" "), colour)
}

fn clock(text: &str) -> Option<u32> {
    let (minutes, seconds) = text.trim().split_once(':')?;
    let (minutes, seconds) = (minutes.parse::<u32>().ok()?, seconds.parse::<u32>().ok()?);
    (seconds < 60).then(|| minutes.checked_mul(60)?.checked_add(seconds)).flatten()
}

pub fn is_wynncraft(address: &str) -> bool {
    let host = address.split(':').next().unwrap_or("").trim_end_matches('.').to_ascii_lowercase();
    host == "wynncraft.com" || host.ends_with(".wynncraft.com")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    Archer,
    Other,
}

/// What the held item's lore says, or None when it is not a class weapon.
pub fn weapon(lore: &[String]) -> Option<Weapon> {
    let line = lore.iter().find(|line| line.contains("Class Type"))?;
    Some(if line.contains("Archer") { Weapon::Archer } else { Weapon::Other })
}

/// The three clicks of spell 0..=3. Archers click every spell with the buttons swapped.
pub fn combo(spell: usize, weapon: Weapon) -> [Click; 3] {
    use Click::{Left as L, Right as R};
    let clicks = [[R, L, R], [R, R, R], [R, L, L], [R, R, L]][spell.min(3)];
    match weapon {
        Weapon::Other => clicks,
        Weapon::Archer => clicks.map(|c| if c == L { R } else { L }),
    }
}

/// The spell a held key casts again once the last one is done: the key pressed last, and only while
/// it stays down. Rule 2 forbids going through different spells, so letting go never falls back to
/// another held key.
#[derive(Debug, Default)]
pub struct Repeat(Option<usize>);

impl Repeat {
    pub fn next(&mut self, fresh: Option<usize>, down: [bool; 4]) -> Option<usize> {
        self.0 = fresh.or(self.0).filter(|spell| down[*spell]);
        self.0
    }
}

/// One spell at a time: Wynncraft's rule 2 allows a macro to enter a single 3-click spell, so
/// a press during a cast is dropped, never queued.
#[derive(Debug, Default)]
pub struct Caster {
    cast: Option<Cast>,
}

#[derive(Debug)]
struct Cast {
    clicks: [Click; 3],
    weapon: Weapon,
    next: usize,
    wait: u32,
}

impl Caster {
    pub fn start(&mut self, spell: usize, weapon: Weapon) -> bool {
        if self.cast.is_some() {
            return false;
        }
        self.cast = Some(Cast { clicks: combo(spell, weapon), weapon, next: 0, wait: 0 });
        true
    }

    pub fn weapon(&self) -> Option<Weapon> {
        self.cast.as_ref().map(|cast| cast.weapon)
    }

    pub fn abort(&mut self) {
        self.cast = None;
    }

    /// Advances one tick: the click to make now, if any. Clicks are `interval` ticks apart.
    pub fn tick(&mut self, interval: u32) -> Option<Click> {
        let cast = self.cast.as_mut()?;
        if cast.wait > 0 {
            cast.wait -= 1;
            return None;
        }
        let Some(click) = cast.clicks.get(cast.next).copied() else {
            self.cast = None;
            return None;
        };
        cast.next += 1;
        cast.wait = interval.max(1) - 1;
        Some(click)
    }
}

/// Whether pressing `input` with `held` modifiers presses a binding, by Horizon's own rule:
/// extra held modifiers don't matter.
pub fn pressed_by(input: &str, held: u32, key: &str, modifiers: u32) -> bool {
    input == key && modifiers & held == modifiers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn reads_the_captured_action_bar() {
        let bar = parse_action_bar(include_str!("../tests/data/actionbar_1.txt"));
        assert_eq!(bar.mana, Some(Stat { now: 165, max: 165 }));
        assert_eq!(bar.health, Some(Stat { now: 7385, max: 7385 }));
        assert_eq!(bar.level, Some(76));
        assert_eq!(bar.xp, Some(Xp { steps: 36, profession: false }));
        // Level 77 with the strip almost empty, as sent on 2026-12-26.
        let stats = include_str!("../tests/data/actionbar_1.txt").replace('\u{E134}', "\u{E112}");
        assert_eq!(parse_action_bar(&stats).xp.map(|xp| xp.steps), Some(2));
        assert_eq!(parse_action_bar(&stats).level, Some(76));
        let other = include_str!("../tests/data/actionbar_1.txt").replace('\u{E090}', "\u{E0B5}");
        assert_eq!(parse_action_bar(&other).level, Some(76), "the badge is animated");
    }

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn either_order_reads_the_same() {
        let text = include_str!("../tests/data/actionbar_1.txt");
        let chars: Vec<char> = text.chars().collect();
        let at = |code: u32| chars.iter().position(|c| *c as u32 == code).unwrap();
        // Mana runs from its +45 to its -84, health from its -89 (the one after) to its +38.
        let (mana, health) = (at(0xD0000 + 45), at(0xD0000 - 84) + 1);
        let end = at(0xD0000 + 38) + 1;
        let swapped: String = chars[..mana]
            .iter()
            .chain(&chars[health..end])
            .chain(&chars[mana..health])
            .chain(&chars[end..])
            .collect();
        assert_ne!(swapped, text);
        assert_eq!(parse_action_bar(&swapped), parse_action_bar(text));
    }

    #[test]
    fn unknown_layouts_show_nothing() {
        assert_eq!(parse_action_bar(""), ActionBar::default());
        assert_eq!(parse_action_bar("\u{e011}\u{e01f}\u{e012}").health, None);
        assert_eq!(parse_action_bar("\u{e011}\u{e01f}").mana, None);
        let huge = format!("{}\u{e01f}\u{e011}", "\u{e019}".repeat(40));
        assert_eq!(parse_action_bar(&huge), ActionBar::default());
    }

    #[test]
    fn effects_need_a_name_and_a_clock() {
        let read = parse_effects("Status Effects\n\u{e000} Speed Boost (1:05)  War Scream (0:09)\nx (soon)\n(0:10)");
        assert_eq!(
            read,
            [
                Effect { name: "Speed Boost".into(), seconds: 65, colour: 0xFF_FFFF },
                Effect { name: "War Scream".into(), seconds: 9, colour: 0xFF_FFFF }
            ]
        );
        assert!(parse_effects("bad (1:75) open (1:0").is_empty());
        let coded = parse_effects("§f\u{E010}§b\u{2B24}§7 Corrupted§8 (1:55)  §#ff9500ff\u{E011} §7+10% Damage §8(0:30)");
        assert_eq!(
            coded,
            [
                Effect { name: "Corrupted".into(), seconds: 115, colour: 0x55_FFFF },
                Effect { name: "+10% Damage".into(), seconds: 30, colour: 0xFF_9500 }
            ]
        );
    }

    #[test]
    fn a_held_spell_ends_with_its_key() {
        let mut repeat = Repeat::default();
        assert_eq!(repeat.next(None, [true, false, false, false]), None, "held since before");
        assert_eq!(repeat.next(Some(0), [true, false, false, false]), Some(0));
        assert_eq!(repeat.next(None, [true, false, false, false]), Some(0));
        assert_eq!(repeat.next(Some(2), [true, false, true, false]), Some(2));
        assert_eq!(repeat.next(None, [true, false, false, false]), None, "no fall back to another spell");
    }

    #[test]
    fn only_wynncraft_hosts() {
        assert!(is_wynncraft("play.wynncraft.com:25565"));
        assert!(is_wynncraft("PLAY.WYNNCRAFT.COM."));
        assert!(!is_wynncraft("notwynncraft.com"));
        assert!(!is_wynncraft("wynncraft.com.example.org"));
    }

    #[test]
    fn weapon_from_lore() {
        let lore = |s: &str| vec!["Slow".to_owned(), s.to_owned()];
        assert_eq!(weapon(&lore("Class Type Warrior/Knight")), Some(Weapon::Other));
        assert_eq!(weapon(&lore("Class Type Archer/Hunter")), Some(Weapon::Archer));
        assert_eq!(weapon(&lore("Potion of Healing")), None);
    }

    #[test]
    fn one_press_is_exactly_three_spaced_clicks() {
        use Click::{Left as L, Right as R};
        let mut caster = Caster::default();
        assert!(caster.start(0, Weapon::Other));
        let mut seen = Vec::new();
        for _ in 0..20 {
            seen.push(caster.tick(2));
            assert!(seen.len() > 6 || !caster.start(1, Weapon::Other), "a cast must not queue");
        }
        assert_eq!(seen[..6], [Some(R), None, Some(L), None, Some(R), None]);
        assert!(seen[6..].iter().all(Option::is_none));
        assert_eq!(combo(3, Weapon::Archer), [L, L, R]);
    }

    #[test]
    fn a_chord_only_takes_the_key_while_its_modifiers_are_held() {
        const SHIFT: u32 = 1;
        const CONTROL: u32 = 2;
        assert!(pressed_by("key.mouse.left", 0, "key.mouse.left", 0));
        assert!(pressed_by("key.keyboard.1", CONTROL, "key.keyboard.1", 0));
        assert!(pressed_by("key.keyboard.1", SHIFT | CONTROL, "key.keyboard.1", SHIFT));
        assert!(!pressed_by("key.keyboard.1", 0, "key.keyboard.1", SHIFT));
        assert!(!pressed_by("key.keyboard.1", 0, "key.keyboard.2", 0));
    }
}
