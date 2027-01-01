//! Raids: which one, which room, how long each took. Ported from WynnExtras (GPL-3.0).
use crate::live::clock;

const LATE: u64 = 5000;
/// How long the sidebar may stay without its raid header after a change of world.
const RESUME: u64 = 5000;
const MOST_KEPT: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Grootslangs,
    Nexus,
    Colossus,
    Anomaly,
    Palace,
}
use Kind::{Anomaly, Colossus, Grootslangs, Nexus, Palace};

pub const KINDS: [Kind; 5] = [Grootslangs, Nexus, Colossus, Anomaly, Palace];

/// What the sidebar says at the start of a room, and the room's name.
type Rooms = &'static [&'static [(&'static str, &'static str)]];

impl Kind {
    pub fn short(self) -> &'static str {
        ["NOTG", "NOL", "TCC", "TNA", "TWP"][self as usize]
    }
    pub fn name(self) -> &'static str {
        ["Nest of the Grootslangs", "Orphion's Nexus of Light", "The Canyon Colossus", "The Nameless Anomaly", "The Wartorn Palace"][self as usize]
    }
    fn rooms(self) -> Rooms {
        match self {
            Grootslangs => &[
                &[("Hold the platform", "Slimey Platform"), ("Hold and defend", "Tower Defense")],
                &[("Collect 10 Slimy Goo", "Slime Gathering")],
                &[("Have a player pick up", "Tunnel Traversal"), ("2 players must", "Minibosses")],
                &[("Slay the Restless", "Grootslang Wyrmling")],
            ],
            Nexus => &[
                &[("Hold the tower", "Decaying Tower"), ("Kill all Crystalline", "Cloud Decay")],
                &[("Collect 10 Light", "Light Gathering"), ("Cleanse the rooms of", "Seek And Destroy")],
                &[("Purify the decaying", "Light Tower"), ("Escort your party to", "Invisible Maze")],
                &[("Save Him.", "Orphion")],
                &[("Finish that which He", "The Parasite")],
            ],
            Colossus => &[
                &[("Hold the Upper and", "2 Platforms"), ("Use water on", "Lava Lake")],
                &[("Find and reach the", "Labyrinth"), ("Wake the ancient", "Golem Escort")],
                &[("Activate 4 Binding", "Binding Seal")],
                &[("Calm the canyon's", "The Canyon Colossus")],
            ],
            Anomaly => &[
                &[("One player must take", "Flooding Canyon"), ("Hold the stump for", "Sunken Grotto")],
                &[("Find and slay all the", "Dark Cave"), ("Find and kill", "Dark Cave"), ("Offer souls to the", "Weeping Soulroot")],
                &[("Protect the Bulb", "Blueshift Wilds"), ("Collect 5 Void Matter", "Twisted Jungle")],
                &[("Survive.", "The Anomaly")],
            ],
            Palace => &[
                &[("Fight through the", "Grand Aisles"), ("Collect the sonic", "Regal Ballroom")],
                &[("Slay the Knightmare", "Statuary Hall"), ("Defend the guards and", "Intruding Rifts")],
                &[("Rip out the artifact", "The Spire's Shadow"), ("Anchors Broken:", "The Spire's Shadow")],
                &[("Put an end to War.", "Anathema")],
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub name: String,
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub kind: Kind,
    pub won: bool,
    pub time: u64,
    pub rooms: Vec<Room>,
}

#[derive(Debug)]
struct Run {
    kind: Kind,
    since: u64,
    rooms: Vec<Room>,
    room: Option<(&'static str, u64)>,
    /// The next count of chains to tell.
    chains: u8,
}

#[derive(Default)]
pub struct Raids {
    run: Option<Run>,
    ended: Option<u64>,
    /// When a finished room's message may still be the one before it.
    late: u64,
    /// The sidebar still shows the last room as finished.
    shown: bool,
    lost: Option<u64>,
    pub past: Vec<Done>,
    /// Raids of this session with when they ended.
    session: Vec<(u64, bool, u64)>,
    began: Option<u64>,
    pub changed: bool,
}

impl Raids {
    pub fn load(&mut self, text: &str) {
        self.past = text.lines().filter_map(parse).collect();
    }
    pub fn save(&self) -> String {
        self.past.iter().map(line).collect()
    }

    pub fn title(&mut self, title: &str, now: u64) {
        let lower = title.to_ascii_lowercase();
        if lower.contains("raid completed") {
            self.end(true, now);
        } else if lower.contains("raid failed") {
            self.end(false, now);
        } else if self.run.is_none()
            && self.ended.is_none_or(|at| now > at + LATE)
            && let Some(kind) = KINDS.into_iter().find(|kind| kind.name().eq_ignore_ascii_case(title.trim()))
        {
            self.run = Some(Run { kind, since: now, rooms: Vec::new(), room: None, chains: 0 });
            self.began.get_or_insert(now);
            (self.late, self.shown, self.lost) = (0, false, None);
        }
    }

    /// Gives a line to print when a room has ended.
    pub fn hear(&mut self, line: &str, now: u64) -> Option<String> {
        if line.contains(": ") {
            return None;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("challenge completed") || lower.contains("room completed") {
            return if now > self.late { self.finish_room(now) } else { None };
        }
        if lower.contains("raid completed") {
            return self.end(true, now);
        }
        lower.contains("raid failed").then(|| self.end(false, now)).flatten()
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    pub fn world_changed(&mut self, now: u64) {
        self.lost = self.run.is_some().then_some(now + RESUME);
    }

    pub fn sidebar(&mut self, lines: &[String], now: u64) -> Option<String> {
        self.run.as_ref()?;
        if lines.iter().any(|l| l == "Raid:") {
            self.lost = None;
        } else if self.lost.is_some_and(|until| now > until) {
            self.run = None;
            self.lost = None;
            return Some("Raid timing was interrupted".to_owned());
        }
        let done = lines.iter().any(|l| l == "Challenge Completed!");
        let fresh = done && !std::mem::replace(&mut self.shown, done);
        if fresh && now > self.late {
            return self.finish_room(now);
        }
        if lines.iter().any(|l| l.starts_with("Too many players have") || l == "You ran out of time!") {
            return self.end(false, now);
        }
        let run = self.run.as_mut()?;
        let next = run.rooms.len() + usize::from(run.room.is_some());
        let signals = run.kind.rooms().get(next)?;
        let (_, name) = signals.iter().find(|(start, _)| lines.iter().any(|l| l.contains(start)))?;
        let told = run.room.is_some().then(|| self.finish_room(now)).flatten();
        // The room before may be reported as done only now.
        self.late = now + if told.is_some() || next == 4 { LATE } else { 0 };
        self.run.as_mut()?.room = Some((name, now));
        told
    }

    fn finish_room(&mut self, now: u64) -> Option<String> {
        let run = self.run.as_mut()?;
        let (name, since) = run.room.take()?;
        let time = now.saturating_sub(since);
        let best = best_room(&self.past, run.kind, name);
        run.rooms.push(Room { name: name.to_owned(), time });
        let note = match best {
            Some(best) if time < best => format!(", best yet (was {})", clock(best / 1000)),
            Some(best) => format!(", best {}", clock(best / 1000)),
            None => String::new(),
        };
        Some(format!("{name}: {}{note}", clock(time / 1000)))
    }

    fn end(&mut self, won: bool, now: u64) -> Option<String> {
        self.finish_room(now);
        let run = self.run.take()?;
        let time = now.saturating_sub(run.since);
        self.ended = Some(now);
        let best = self.best(run.kind);
        self.past.push(Done { kind: run.kind, won, time, rooms: run.rooms });
        let extra = self.past.len().saturating_sub(MOST_KEPT);
        self.past.drain(..extra);
        self.session.push((now, won, time));
        self.changed = true;
        let note = if won && best.is_none_or(|best| time < best) { ", your best" } else { "" };
        Some(format!("{} {} after {}{note}", run.kind.short(), if won { "completed" } else { "failed" }, clock(time / 1000)))
    }

    /// A boss bar counts a raid's chains, `3/6 Chains`. Each count is told once a run.
    pub fn chains(&mut self, title: &str, now: u64) -> Option<String> {
        let run = self.run.as_mut().filter(|_| title.to_lowercase().contains("chain"))?;
        let count = (run.chains..=6).rev().find(|n| title.contains(&format!("{n}/6")))?;
        run.chains = count + 1;
        let time = clock(now.saturating_sub(run.room.map_or(run.since, |(_, since)| since)) / 1000);
        Some(if count == 0 { format!("Chains begin at {time}") } else { format!("{count}/6 chains at {time}") })
    }

    pub fn best(&self, kind: Kind) -> Option<u64> {
        self.past.iter().filter(|d| d.kind == kind && d.won).map(|d| d.time).min()
    }

    pub fn status(&self, now: u64) -> Option<String> {
        let run = self.run.as_ref()?;
        let total = clock(now.saturating_sub(run.since) / 1000);
        let room = run.room.map(|(name, since)| format!("  {name} {}", clock(now.saturating_sub(since) / 1000)));
        Some(format!("{} {total}{}", run.kind.short(), room.unwrap_or_default()))
    }

    /// Runs, fails, runs an hour and the average time since the first raid of this session.
    pub fn session(&self, now: u64) -> Option<String> {
        let wins: Vec<u64> = self.session.iter().filter(|s| s.1).map(|s| s.2).collect();
        let fails = self.session.len() - wins.len();
        let hours = now.saturating_sub(self.began?) as f64 / 3_600_000.0;
        if self.session.is_empty() {
            return None;
        }
        let mean = wins.iter().sum::<u64>() / wins.len().max(1) as u64;
        // The first minutes say little about an hour.
        let rate = wins.len() as f64 / hours.max(0.1);
        Some(format!("{} raids, {fails} failed, {rate:.1} an hour, average {}", wins.len(), clock(mean / 1000)))
    }
}

pub fn best_room(past: &[Done], kind: Kind, name: &str) -> Option<u64> {
    let rooms = past.iter().filter(|d| d.kind == kind && d.won).flat_map(|d| &d.rooms);
    rooms.filter(|r| r.name == name).map(|r| r.time).min()
}

fn line(done: &Done) -> String {
    let rooms: String = done.rooms.iter().map(|r| format!("\t{}\t{}", r.name, r.time)).collect();
    format!("{}\t{}\t{}{rooms}\n", done.kind.short(), if done.won { "won" } else { "lost" }, done.time)
}

fn parse(line: &str) -> Option<Done> {
    let mut parts = line.split('\t');
    let short = parts.next()?;
    let kind = KINDS.into_iter().find(|kind| kind.short() == short)?;
    let won = parts.next()? == "won";
    let time = parts.next()?.parse().ok()?;
    let mut rooms = Vec::new();
    while let (Some(name), Some(time)) = (parts.next(), parts.next()) {
        rooms.push(Room { name: name.to_owned(), time: time.parse().ok()? });
    }
    Some(Done { kind, won, time, rooms })
}

/// Raid messages worth a large word on screen.
pub fn alert(line: &str) -> Option<&'static str> {
    const ALERTS: [(&str, &str); 18] = [
        ("you feel like thousands of eyes", "LOST EYE"),
        ("+1 slimey goo", "+1 GOO"),
        ("+2 slimey goo", "+2 GOO"),
        ("another soul must be given!", "NEXT SOUL"),
        ("+1 void matter", "+1 VOID MATTER"),
        ("the void holes have begun to destabilize!", "KILL THE VOID HOLES"),
        ("+1 light crystal", "+1 CRYSTAL"),
        ("+2 light crystal", "+2 CRYSTALS"),
        ("the players on the", "UPPER PLATFORM"),
        ("a new platform has", "LOWER PLATFORM"),
        ("the artifact's power has been restored", "SPEAR RECHARGED"),
        ("one of your items has reached zero durability", "ITEM BROKE"),
        ("a colossal core has spawned!", "CORE SPAWNED"),
        ("the interdimensional isoptera is in the gray grotto", "GRAY"),
        ("the interdimensional isoptera is in the black grotto", "BLACK"),
        ("the interdimensional isoptera is in the white grotto", "WHITE"),
        ("the interdimensional isoptera is in the orange grotto", "ORANGE"),
        ("the interdimensional isoptera is in the blue grotto", "BLUE"),
    ];
    if line.contains(':') {
        return None;
    }
    let lower = line.to_ascii_lowercase();
    ALERTS.iter().find(|(start, _)| lower.contains(start)).map(|(_, word)| *word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chains_are_told_once_each() {
        let mut raids = Raids::default();
        assert_eq!(raids.chains("0/6 Chains", 0), None);
        raids.run = Some(Run { kind: Anomaly, since: 0, rooms: Vec::new(), room: Some(("The Anomaly", 10_000)), chains: 0 });
        let told: Vec<_> = ["0/6 Chains", "0/6 Chains", "2/6 Chains", "1/6 Chains"].iter().filter_map(|t| raids.chains(t, 75_000)).collect();
        assert_eq!(told, ["Chains begin at 1:05", "2/6 chains at 1:05"]);
    }

    fn side(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn a_raid_is_timed_room_by_room() {
        let mut raids = Raids::default();
        raids.title("The Canyon Colossus", 0);
        raids.sidebar(&side(&["Raid:", "Use water on the lava"]), 10_000);
        assert_eq!(raids.status(20_000).as_deref(), Some("TCC 0:20  Lava Lake 0:10"));
        assert_eq!(raids.hear("Challenge Completed", 70_000).as_deref(), Some("Lava Lake: 1:00"));
        assert_eq!(raids.sidebar(&side(&["Raid:", "Challenge Completed!"]), 70_100), None);
        raids.sidebar(&side(&["Raid:", "Wake the ancient golem"]), 80_000);
        // A room whose end was missed ends when the next begins, and its late message counts once.
        assert_eq!(raids.sidebar(&side(&["Activate 4 Binding Seals"]), 90_000).as_deref(), Some("Golem Escort: 0:10"));
        assert_eq!(raids.hear("Challenge Completed", 91_000), None);
        assert_eq!(raids.hear("Raid Completed!", 120_000).as_deref(), Some("TCC completed after 2:00, your best"));
        assert_eq!(raids.past[0].rooms.len(), 3);
        let mut again = Raids::default();
        again.load(&raids.save());
        assert_eq!((again.past, again.run.is_none()), (raids.past, true));
    }

    #[test]
    fn a_player_cannot_end_a_raid() {
        let mut raids = Raids::default();
        raids.title("The Wartorn Palace", 0);
        assert_eq!(raids.hear("Bob: Raid Completed!", 5), None);
        assert!(raids.run.is_some());
        assert_eq!(alert("Bob: +1 Slimey Goo"), None);
        assert_eq!(alert("[+1 Slimey Goo]"), Some("+1 GOO"));
    }

    #[test]
    fn leaving_for_another_world_drops_the_run() {
        let mut raids = Raids::default();
        raids.title("The Nameless Anomaly", 0);
        raids.world_changed(100);
        assert_eq!(raids.sidebar(&side(&["Daily Objective:"]), 200), None);
        assert!(raids.sidebar(&side(&["Daily Objective:"]), 9000).is_some() && raids.run.is_none());
        assert!(raids.past.is_empty());
    }
}
