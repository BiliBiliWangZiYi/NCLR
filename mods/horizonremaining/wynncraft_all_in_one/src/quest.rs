//! The quest Wynncraft tracks, read from the sidebar the server sends, as Wynntils does.
use crate::mates::Fellow;
use crate::waypoints::Marker;
use crate::world;
use std::collections::HashMap;

const SIDEBAR: i32 = 1;

/// The server's objectives by name, each with its lines and their scores. A line's text is the
/// name its score is kept under.
#[derive(Default)]
pub struct Board {
    objectives: HashMap<String, HashMap<String, i32>>,
    shown: String,
    pub changed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tracked {
    pub name: String,
    /// Where the current step is, when its text says so.
    pub marker: Option<Marker>,
    /// `Quest`, `Cave` and so on.
    pub kind: String,
    /// What to do now, with colour codes as Wynntils shows them.
    pub task: String,
}

impl Tracked {
    pub fn icon(&self) -> &'static str {
        match self.kind.as_str() {
            "Quest" | "Storyline Quest" => "quest_icon",
            "Mini-Quest" => "mini_quest_icon",
            "Cave" => "cave",
            "Dungeon" => "dungeon_entrance",
            "Raid" => "raid_entrance",
            "Boss Altar" => "boss_altar",
            "Lootrun Camp" => "lootrun_camp",
            "Time Trial" => "time_trial_icon",
            "World Event" => "star",
            _ => "waypoint",
        }
    }
}

/// An objective with a count, such as `Craft Items: 0/5`.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub title: &'static str,
    /// An event adds to its reward.
    pub bonus: bool,
    pub text: String,
    pub have: u32,
    pub want: u32,
}

impl Goal {
    /// None for a part of the sidebar that holds no objectives.
    fn read(part: &[&str]) -> Option<Vec<Goal>> {
        let header = plain(part.first()?);
        let name = header.trim_start_matches(['★', '⭑', ' ']);
        let title = match name {
            "Objective:" | "Objectives:" | "Daily Objective:" | "Daily Objectives:" => "Daily Objective",
            "Weekly Objective:" | "Weekly Objectives:" => "Weekly Objective",
            _ if name.starts_with("Guild Obj:") => "Weekly Guild Objective",
            _ => return None,
        };
        let mut goals = Vec::new();
        let mut text = String::new();
        for line in &part[1..] {
            let line = plain(line);
            text = format!("{text} {}", line.strip_prefix("- ").unwrap_or(&line)).trim().to_owned();
            let count = text.rsplit_once(':').and_then(|(_, count)| count.trim().split_once('/'));
            if let Some((Ok(have), Ok(want))) = count.map(|(have, want)| (have.parse(), want.parse())) {
                goals.push(Goal { title, bonus: name != header, text: std::mem::take(&mut text), have, want });
            }
        }
        // What cannot be read stays in the sidebar.
        text.is_empty().then_some(goals).filter(|goals| !goals.is_empty())
    }
}

pub struct Body<'a>(pub &'a [u8]);

impl Body<'_> {
    pub fn varint(&mut self) -> Option<i32> {
        let mut value = 0_u32;
        for shift in (0..35).step_by(7) {
            let (byte, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= u32::from(byte & 0x7F).checked_shl(shift)?;
            if byte & 0x80 == 0 {
                return Some(value as i32);
            }
        }
        None
    }
    pub fn string(&mut self) -> Option<String> {
        let length = usize::try_from(self.varint()?).ok()?;
        let (text, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }
    fn byte(&mut self) -> Option<u8> {
        let (byte, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*byte)
    }
}

impl Board {
    pub fn wants(packet: &str) -> bool {
        matches!(
            packet,
            "minecraft:set_score" | "minecraft:reset_score" | "minecraft:set_objective" | "minecraft:set_display_objective"
        )
    }

    pub fn hear(&mut self, packet: &str, body: &[u8]) {
        self.changed |= self.read(packet, Body(body)).is_some();
    }

    fn read(&mut self, packet: &str, mut body: Body<'_>) -> Option<()> {
        match packet {
            "minecraft:set_score" => {
                let (line, objective, score) = (body.string()?, body.string()?, body.varint()?);
                self.objectives.entry(objective).or_default().insert(line, score);
            }
            "minecraft:reset_score" => {
                let line = body.string()?;
                let only = if body.byte()? == 1 { Some(body.string()?) } else { None };
                for (name, lines) in &mut self.objectives {
                    if only.as_ref().is_none_or(|only| only == name) {
                        lines.remove(&line);
                    }
                }
            }
            "minecraft:set_objective" => {
                const REMOVED: u8 = 1;
                let name = body.string()?;
                if body.byte()? == REMOVED {
                    self.objectives.remove(&name);
                }
            }
            "minecraft:set_display_objective" => {
                if body.varint()? == SIDEBAR {
                    self.shown = body.string()?;
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// The sidebar's lines from the top, without colours and padding.
    pub fn lines(&self) -> Vec<String> {
        let Some(shown) = self.objectives.get(&self.shown) else { return Vec::new() };
        let mut lines: Vec<(&String, &i32)> = shown.iter().collect();
        lines.sort_by_key(|(_, score)| std::cmp::Reverse(**score));
        lines.into_iter().map(|(line, _)| plain(line)).collect()
    }

    /// The sidebar in parts, as sent. Empty lines part them.
    fn parts(&self) -> Vec<Vec<&str>> {
        let Some(shown) = self.objectives.get(&self.shown) else { return Vec::new() };
        let mut lines: Vec<(&String, &i32)> = shown.iter().collect();
        lines.sort_by_key(|(_, score)| std::cmp::Reverse(**score));
        let lines: Vec<&str> = lines.into_iter().map(|(line, _)| line.as_str()).collect();
        lines.split(|line| plain(line).is_empty()).filter(|part| !part.is_empty()).map(<[&str]>::to_vec).collect()
    }

    /// The sidebar without what the mod shows elsewhere. None when that is nothing.
    pub fn rest(&self, tracker: bool, goals: bool, party: bool) -> Option<Vec<&str>> {
        let parts = self.parts();
        let all = parts.len();
        let taken = |part: &Vec<&str>| (tracker && is_header(&plain(part[0]))) || (goals && Goal::read(part).is_some()) || (party && fellows(part).is_some_and(|all| all.len() > 1));
        let rest: Vec<_> = parts.into_iter().filter(|part| !taken(part)).collect();
        (rest.len() < all).then(|| rest.join(&""))
    }

    /// The daily objective and the guild's weekly one.
    pub fn goals(&self) -> Vec<Goal> {
        self.parts().iter().filter_map(|part| Goal::read(part)).flatten().collect()
    }

    /// The party members. None when the sidebar doesn't show them in a way that can be read.
    pub fn party(&self) -> Option<Vec<Fellow>> {
        self.parts().iter().find_map(|part| fellows(part))
    }

    pub fn tracked(&self) -> Option<Tracked> {
        let mut lines: Vec<(&String, &i32)> = self.objectives.get(&self.shown)?.iter().collect();
        lines.sort_by_key(|(_, score)| std::cmp::Reverse(**score));
        tracked(lines.into_iter().map(|(line, _)| line.as_str()))
    }
}

fn fellows(part: &[&str]) -> Option<Vec<Fellow>> {
    let (header, lines) = part.split_first()?;
    plain(header).starts_with("Party:").then(|| lines.iter().map(|line| Fellow::read(line)).collect())?
}

pub fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '§' => {
                chars.next();
            }
            // Padding that sets lines apart or moves them.
            'À' | '֎' => {}
            c => out.push(c),
        }
    }
    out.trim().to_owned()
}

fn is_header(line: &str) -> bool {
    line.split_once("Tracked ").is_some_and(|(_, kind)| kind.ends_with(':'))
}

/// Coded text in lines that fit. Colours go on in the next line.
pub fn wrapped(text: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut codes = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() { format!("{codes}{word}") } else { format!("{line} {word}") };
        if !line.is_empty() && !fits(&longer) {
            lines.push(std::mem::replace(&mut line, format!("{codes}{word}")));
        } else {
            line = longer;
        }
        for code in word.split('§').skip(1).filter_map(|part| part.chars().next()) {
            // A colour also ends bold and the like.
            if code.is_ascii_hexdigit() || code == 'r' {
                codes.clear();
            }
            codes.extend(['§', code]);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The lines under "Tracked Quest:" up to an empty one: the name in white, then what to do.
fn tracked<'a>(lines: impl Iterator<Item = &'a str>) -> Option<Tracked> {
    let mut lines = lines.skip_while(|line| !is_header(&plain(line)));
    let header = plain(lines.next()?);
    let (_, kind) = header.split_once("Tracked ")?;
    let kind = kind.strip_suffix(':')?;
    let mut name: Vec<String> = Vec::new();
    let mut task: Vec<String> = Vec::new();
    let mut coded: Vec<String> = Vec::new();
    for line in lines {
        let text = plain(line);
        if text.is_empty() {
            break;
        }
        let part = if task.is_empty() && line.trim_start_matches('À').starts_with("§f") { &mut name } else { &mut task };
        part.push(text);
        if !task.is_empty() {
            coded.push(line.replace(['À', '֎'], "").replace("§f", "§b").replace("§7", "§f"));
        }
    }
    let name = name.join(" ");
    let mut tracked = Tracked { name, marker: None, kind: kind.to_owned(), task: coded.join(" ") };
    let icon = world::icon(tracked.icon());
    tracked.marker = place(&task.join(" ")).map(|at| Marker { at, name: tracked.name.clone(), icon, colour: 0xFF_FFFF });
    Some(tracked)
}

/// The first "[x, y, z]" of a text, or "[x, z]".
fn place(task: &str) -> Option<[i32; 3]> {
    task.split('[').skip(1).find_map(|part| {
        let (inside, _) = part.split_once(']')?;
        let numbers: Option<Vec<i32>> =
            inside.split([',', ' ']).filter(|n| !n.is_empty()).map(|n| n.parse().ok()).collect();
        match numbers?[..] {
            [x, y, z] => Some([x, y, z]),
            [x, z] => Some([x, 0, z]),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> Vec<u8> {
        assert!(text.len() < 128);
        [&[text.len() as u8], text.as_bytes()].concat()
    }
    fn score(board: &mut Board, line: &str, objective: &str, score: u8) {
        board.hear("minecraft:set_score", &[string(line), string(objective), vec![score, 0, 0]].concat());
    }

    #[test]
    fn a_started_quest_is_followed_step_by_step() {
        let mut board = Board::default();
        for (i, line) in ["À", "§b★ §b§lTracked Quest:", "§f King's ", "§fRecruit", "§7Talk to§f Aledar", "§7at §f[-805, 67,", "§f-1590]", "ÀÀ", "§6Objective [1, 2, 3]"]
            .into_iter()
            .enumerate()
        {
            score(&mut board, line, "sb", 12 - i as u8);
        }
        assert_eq!(board.tracked(), None);
        board.hear("minecraft:set_display_objective", &[vec![1], string("sb")].concat());
        let found = board.tracked().unwrap();
        assert_eq!(found.name, "King's Recruit");
        assert_eq!(found.marker.as_ref().unwrap().at, [-805, 67, -1590]);
        assert_eq!((found.kind.as_str(), found.icon()), ("Quest", "quest_icon"));
        assert_eq!(found.task, "§fTalk to§b Aledar §fat §b[-805, 67, §b-1590]");
        assert_eq!(board.rest(true, true, true).unwrap(), ["§6Objective [1, 2, 3]"]);

        board.hear("minecraft:reset_score", &[string("§7at §f[-805, 67,"), vec![0]].concat());
        board.hear("minecraft:reset_score", &[string("§f-1590]"), vec![1], string("sb")].concat());
        assert_eq!(board.tracked().unwrap().marker, None);
        board.hear("minecraft:set_objective", &[string("sb"), vec![1]].concat());
        assert_eq!(board.tracked(), None);
    }

    #[test]
    fn daily_and_weekly_objectives_leave_the_sidebar() {
        let mut board = Board::default();
        let lines = ["À", "§b★ §c§lDaily Objective:", "§c- §7Craft Items: §f0§7/5", "ÀÀ", "§b§lGuild Obj: §fX", "§b- §7Loot Chests in", "§7the world: §f3§7/15", "ÀÀÀ", "§e§lParty: §6[1]"];
        for (i, line) in lines.iter().enumerate() {
            score(&mut board, line, "sb", 20 - i as u8);
        }
        board.hear("minecraft:set_display_objective", &[vec![1], string("sb")].concat());
        let goals: Vec<_> = board.goals().into_iter().map(|g| (g.title, g.bonus, g.text, g.have, g.want)).collect();
        assert_eq!(goals, [
            ("Daily Objective", true, "Craft Items: 0/5".into(), 0, 5),
            ("Weekly Guild Objective", false, "Loot Chests in the world: 3/15".into(), 3, 15),
        ]);
        assert_eq!(board.rest(false, true, true).unwrap(), ["§e§lParty: §6[1]"]);
        assert_eq!(board.rest(true, false, true), None);
        assert!(Goal::read(&["§c§lDaily Objective:", "§c- §7All done"]).is_none());
    }

    #[test]
    fn a_task_wraps_and_keeps_its_colours() {
        let short = |line: &str| plain(line).chars().count() <= 14;
        assert_eq!(wrapped("§fTalk to§b Aledar §fat §b[-805, 67, §b-1590]", short), ["§fTalk to§b Aledar", "§b§fat §b[-805, 67,", "§b§b-1590]"]);
        assert!(wrapped("", short).is_empty());
    }

    #[test]
    fn broken_packets_change_nothing() {
        let mut board = Board::default();
        board.hear("minecraft:set_score", &[200, 1, 65]);
        board.hear("minecraft:set_score", &[0xFF; 9]);
        board.hear("minecraft:set_objective", &[]);
        assert!(!board.changed);
    }

    #[test]
    fn only_bracketed_numbers_are_a_place() {
        assert_eq!(place("Bring [3 Bones] to Tasim at [-752, -1617]"), Some([-752, 0, -1617]));
        assert_eq!(place("Kill 5, 6, 7 zombies"), None);
    }
}
