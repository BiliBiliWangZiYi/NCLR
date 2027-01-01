//! Small helpers: a wheel of the player's own commands, reminders, sums and items to remember.
use crate::paint::outlined;
use mod_api::DrawContext;

/// Commands around the crosshair while its key is held; letting go sends the one pointed at.
#[derive(Default)]
pub struct Wheel {
    /// How far the mouse has gone from the middle.
    aim: Option<[f64; 2]>,
}

impl Wheel {
    const PARTS: usize = 6;
    const FAR: f64 = 60.0;

    pub fn open(&self) -> bool {
        self.aim.is_some()
    }

    /// Whether the key is held now. Gives the command key, from 1, that was let go on.
    pub fn held(&mut self, held: bool) -> Option<usize> {
        if held {
            self.aim.get_or_insert([0.0; 2]);
            return None;
        }
        self.aim.take().and_then(Self::part).map(|part| part + 1)
    }

    pub fn moved(&mut self, by: [f64; 2]) {
        if let Some(aim) = &mut self.aim {
            let [x, y] = [aim[0] + by[0], aim[1] + by[1]];
            let far = (x.hypot(y) / Self::FAR).max(1.0);
            *aim = [x / far, y / far];
        }
    }

    /// Parts go clockwise from the top.
    fn part([x, y]: [f64; 2]) -> Option<usize> {
        const DEAD: f64 = 15.0;
        let turn = x.atan2(-y).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU;
        (x.hypot(y) >= DEAD).then(|| (turn * Self::PARTS as f64).round() as usize % Self::PARTS)
    }

    pub fn draw<'a>(&self, draw: &mut dyn DrawContext, command: impl Fn(usize) -> Option<&'a str>) {
        const REACH: f32 = 70.0;
        const MOST: usize = 22;
        let Some(aim) = self.aim else { return };
        let picked = Self::part(aim);
        let [cx, cy] = draw.size().map(|n| n / 2.0);
        for part in 0..Self::PARTS {
            let (sin, cos) = (part as f32 / Self::PARTS as f32 * std::f32::consts::TAU).sin_cos();
            let [x, y] = [cx + sin * REACH * 1.5, cy - cos * REACH];
            let text = command(part + 1).map_or_else(|| format!("{}: not set", part + 1), |command| format!("/{command}").chars().take(MOST).collect());
            let wide = draw.text_width(&text) + 10.0;
            let here = picked == Some(part);
            draw.fill([x - wide / 2.0, y - 8.0, wide, 16.0], if here { 0xE050_7030 } else { 0xB010_1218 });
            outlined(draw, &text, [x, y], 1.0, if here { 0xFF_FFFF } else { 0xB0_B0B0 }, 1.0);
        }
        draw.fill([cx + aim[0] as f32 / 2.0 - 1.5, cy + aim[1] as f32 / 2.0 - 1.5, 3.0, 3.0], 0xFFFF_FFFF);
    }
}

/// Things to be told of later, for as long as the game runs.
#[derive(Default)]
pub struct Reminders(Vec<(u64, String)>);

impl Reminders {
    /// `10m sell the loot`, `1h30m` or `45s`.
    pub fn order(&mut self, order: &str, now: u64) -> String {
        const MOST: usize = 20;
        let (time, words) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
        if time == "clear" {
            self.0.clear();
            return "No reminders are left".to_owned();
        }
        let Some(seconds) = span(time) else {
            let list: Vec<String> = self.0.iter().map(|(at, words)| format!("{words} in {}", crate::owners::span(at.saturating_sub(now) / 1000))).collect();
            return format!("/wynntils remind <10m> <words>, remind clear. Waiting: {}", if list.is_empty() { "none".to_owned() } else { list.join(", ") });
        };
        if self.0.len() >= MOST {
            return "Too many reminders wait already".to_owned();
        }
        let words = if words.trim().is_empty() { "Time is up".to_owned() } else { words.trim().to_owned() };
        let answer = format!("\"{words}\" in {time}");
        self.0.push((now + seconds * 1000, words));
        answer
    }

    pub fn due(&mut self, now: u64) -> Option<String> {
        let place = self.0.iter().position(|(at, _)| *at <= now)?;
        Some(self.0.remove(place).1)
    }
}

/// The seconds of `1h30m`.
fn span(text: &str) -> Option<u64> {
    const DAY: u64 = 86_400;
    let (mut sum, mut number) = (0_u64, None::<u64>);
    for c in text.chars() {
        if let Some(digit) = c.to_digit(10) {
            number = Some(number.unwrap_or(0).checked_mul(10)?.checked_add(u64::from(digit))?);
            continue;
        }
        let unit = match c {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        sum = sum.checked_add(number.take()?.checked_mul(unit)?)?;
    }
    (number.is_none() && (1..=DAY).contains(&sum)).then_some(sum)
}

/// The value of `(3 + 4) * 2le`; emerald units count in emeralds.
pub fn sum(typed: &str) -> Option<f64> {
    let text: Vec<char> = typed.chars().filter(|c| !c.is_whitespace()).collect();
    let mut at = 0;
    let value = added(&text, &mut at, 0)?;
    (at == text.len() && value.is_finite()).then_some(value)
}

fn added(text: &[char], at: &mut usize, deep: u32) -> Option<f64> {
    let mut value = multiplied(text, at, deep)?;
    while let Some(sign @ ('+' | '-')) = text.get(*at) {
        *at += 1;
        let next = multiplied(text, at, deep)?;
        value += if *sign == '+' { next } else { -next };
    }
    Some(value)
}

fn multiplied(text: &[char], at: &mut usize, deep: u32) -> Option<f64> {
    let mut value = single(text, at, deep)?;
    while let Some(sign @ ('*' | 'x' | '/')) = text.get(*at) {
        *at += 1;
        let next = single(text, at, deep)?;
        value = if *sign == '/' { value / next } else { value * next };
    }
    Some(value)
}

fn single(text: &[char], at: &mut usize, deep: u32) -> Option<f64> {
    const DEEPEST: u32 = 50;
    if deep > DEEPEST {
        return None;
    }
    match text.get(*at)? {
        '-' => {
            *at += 1;
            single(text, at, deep + 1).map(|value| -value)
        }
        '(' => {
            *at += 1;
            let value = added(text, at, deep + 1)?;
            (text.get(*at) == Some(&')')).then(|| *at += 1)?;
            Some(value)
        }
        _ => {
            let from = *at;
            while text.get(*at).is_some_and(|c| c.is_ascii_digit() || *c == '.' || *c == ',') {
                *at += 1;
            }
            let number: f64 = text[from..*at].iter().filter(|c| **c != ',').collect::<String>().parse().ok()?;
            const UNITS: [(&str, f64); 6] = [("stx", 262_144.0), ("le", 4096.0), ("eb", 64.0), ("k", 1e3), ("m", 1e6), ("e", 1.0)];
            let unit = UNITS.iter().find(|(unit, _)| text[*at..].iter().copied().take(unit.len()).eq(unit.chars()));
            *at += unit.map_or(0, |(unit, _)| unit.len());
            Some(number * unit.map_or(1.0, |(_, times)| *times))
        }
    }
}

/// A number without needless zeros.
pub fn plain(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Things to do, some of them done.
#[derive(Default)]
pub struct Todo {
    list: Vec<(bool, String)>,
    pub changed: bool,
}

impl Todo {
    pub fn load(&mut self, text: &str) {
        self.list = text.lines().filter_map(|line| line.split_once('\t')).map(|(done, words)| (done == "1", words.to_owned())).collect();
    }

    pub fn save(&self) -> String {
        self.list.iter().map(|(done, words)| format!("{}\t{words}\n", u8::from(*done))).collect()
    }

    /// `add <words>`, `done <number>`, `remove <number>` or `clear`, which drops what is done.
    pub fn order(&mut self, order: &str) -> String {
        const MOST: usize = 30;
        let (verb, rest) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
        let words: String = rest.trim().chars().filter(|c| !c.is_control()).take(60).collect();
        let place = words.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < self.list.len());
        let answer = match (verb, place) {
            ("add", _) if !words.is_empty() && self.list.len() < MOST => {
                self.list.push((false, words));
                format!("Number {} on the list", self.list.len())
            }
            ("done", Some(place)) => {
                let entry = &mut self.list[place];
                entry.0 = !entry.0;
                format!("\"{}\" is {}", entry.1, if entry.0 { "done" } else { "open again" })
            }
            ("remove", Some(place)) => format!("\"{}\" is off the list", self.list.remove(place).1),
            ("clear", _) => {
                self.list.retain(|(done, _)| !done);
                "What was done is off the list".to_owned()
            }
            _ => {
                let list: Vec<String> = self.lines().map(|(done, line)| if done { format!("{line} (done)") } else { line }).collect();
                return format!("/wynntils todo add <words>, done <number>, remove <number>, clear. {}", if list.is_empty() { "The list is empty".to_owned() } else { list.join(", ") });
            }
        };
        self.changed = true;
        answer
    }

    pub fn lines(&self) -> impl Iterator<Item = (bool, String)> + '_ {
        self.list.iter().enumerate().map(|(i, (done, words))| (*done, format!("{}. {words}", i + 1)))
    }
}

/// What was done since the game started.
#[derive(Clone, Copy, Default)]
pub struct Session {
    since: Option<u64>,
    /// The emeralds carried first, and now.
    money: Option<[u32; 2]>,
}

impl Session {
    pub fn see(&mut self, money: u32, now: u64) {
        self.since.get_or_insert(now);
        // The inventory comes some time after the world.
        if money > 0 || self.money.is_some() {
            self.money.get_or_insert([money; 2])[1] = money;
        }
    }

    pub fn told(&self, [kills, xp]: [u64; 2], now: u64) -> String {
        let played = now.saturating_sub(self.since.unwrap_or(now)) / 1000;
        let [first, last] = self.money.unwrap_or_default();
        let sign = if last < first { "-" } else { "+" };
        let money = crate::extras::emeralds(u64::from(first.abs_diff(last)));
        format!("This session: {} played, {kills} kills, {} XP from them, {sign}{money} carried", crate::owners::span(played), crate::feeds::short(xp as f64))
    }
}

/// Texts kept under a name: builds, and items in the code they are shared with.
#[derive(Default)]
pub struct Shelf(pub Vec<(String, String)>);

impl Shelf {
    pub const MOST: usize = 100;

    pub fn load(text: &str) -> Self {
        Self(text.lines().filter_map(|line| line.split_once('\t')).map(|(name, rest)| (name.to_owned(), rest.to_owned())).collect())
    }

    pub fn save(&self) -> String {
        self.0.iter().map(|(name, rest)| format!("{name}\t{rest}\n")).collect()
    }

    /// Puts it in, in place of one of the same name. False when the shelf is full.
    pub fn put(&mut self, name: &str, rest: String) -> bool {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        self.take(&name);
        let fits = self.0.len() < Self::MOST;
        if fits {
            self.0.push((name, rest));
        }
        fits
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(old, _)| old.eq_ignore_ascii_case(name.trim())).map(|(_, rest)| rest.as_str())
    }

    pub fn take(&mut self, name: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|(old, _)| !old.eq_ignore_ascii_case(name.trim()));
        self.0.len() < before
    }

    pub fn names(&self) -> String {
        let names: Vec<&str> = self.0.iter().map(|(name, _)| name.as_str()).collect();
        if names.is_empty() { "none".to_owned() } else { names.join(", ") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_gives_the_part_it_was_let_go_on() {
        let mut wheel = Wheel::default();
        let mut let_go = |by: [f64; 2]| {
            wheel.held(true);
            wheel.moved(by);
            wheel.held(false)
        };
        assert_eq!([[0.0, -40.0], [40.0, -20.0], [0.0, 900.0], [-40.0, -20.0], [3.0, 3.0]].map(&mut let_go), [Some(1), Some(2), Some(4), Some(6), None]);
        assert_eq!(wheel.held(false), None);
    }

    #[test]
    fn reminders_come_when_due() {
        let mut reminders = Reminders::default();
        assert_eq!(reminders.order("1m30s sell loot", 1000), "\"sell loot\" in 1m30s");
        assert_eq!((reminders.due(90_000), reminders.due(91_000)), (None, Some("sell loot".to_owned())));
        assert_eq!([span("90"), span("2x"), span("99999h"), span("m"), span("99999999999999999999s")], [None; 5]);
        assert!(reminders.order("", 0).ends_with("Waiting: none"));
    }

    #[test]
    fn sums_follow_the_usual_order() {
        assert_eq!([sum("2+3*4"), sum("(2 + 3) * 4"), sum("2le + 5eb"), sum("-6/4"), sum("1,000x3")], [Some(14.0), Some(20.0), Some(8512.0), Some(-1.5), Some(3000.0)]);
        assert_eq!([sum("1/0"), sum("2+"), sum("(2"), sum("hi"), sum(&"(".repeat(9999))], [None; 5]);
        assert_eq!([plain(8512.0), plain(-1.5), plain(0.3333333)], ["8512", "-1.5", "0.333"]);
    }

    #[test]
    fn a_list_is_worked_off() {
        let mut todo = Todo::default();
        assert_eq!(["add sell loot", "add  daily quest", "done 1", "done 9"].map(|order| todo.order(order).starts_with("/wynntils")), [false, false, false, true]);
        let mut again = Todo::default();
        again.load(&todo.save());
        assert_eq!(again.lines().collect::<Vec<_>>(), [(true, "1. sell loot".to_owned()), (false, "2. daily quest".to_owned())]);
        again.order("clear");
        assert_eq!(again.lines().count(), 1);
        again.order("remove 1");
        assert_eq!(again.save(), "");
    }

    #[test]
    fn a_session_counts_from_the_first_money_seen() {
        let mut session = Session::default();
        for (money, now) in [(0, 0), (4096, 1000), (0, 2000), (1024, 3_600_000)] {
            session.see(money, now);
        }
        assert_eq!(session.told([3, 1500], 3_600_000), "This session: 1h 0m played, 3 kills, 1500 XP from them, -48eb carried");
    }

    #[test]
    fn a_shelf_keeps_one_of_a_name() {
        let mut shelf = Shelf::default();
        assert!(shelf.put("Mage", "a\tb".to_owned()) && shelf.put("mage", "c\td".to_owned()));
        let mut again = Shelf::load(&shelf.save());
        assert_eq!((again.get("MAGE"), again.names().as_str()), (Some("c\td"), "mage"));
        assert!(again.take("mage") && !again.take("mage"));
    }
}
