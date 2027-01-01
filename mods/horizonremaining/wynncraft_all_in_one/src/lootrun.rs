//! Lootruns: missions, rerolls and sacrifices of the one under way, and those finished. The
//! wordings are those Wynntils' models know (LGPL-3.0).
use crate::live::clock;

const MISSIONS: [&str; 32] = [
    "Cleansing Greed", "Materialism", "Hoarder", "Jester's Trick", "Interest Scheme", "Orphion's Grace",
    "Opal Offering", "Gourmand", "Route Indigo", "Ostinato", "Porphyrophobia", "Radiant Hunter", "Equilibrium",
    "Inner Peace", "Brass Tacks", "Exorcist", "Optimism", "High Spirits", "Beleza Pura", "Backup Beat", "Requiem",
    "Stasis", "Chronokinesis", "Training Arc", "Thrill Seeker", "Knife Edge", "King's Court", "Temporal Spur",
    "High Roller", "Redemption", "Sacrificial Ritual", "Complete Chaos",
];
/// What the sidebar says first while a lootrun goes on.
const TASKS: [&str; 5] = ["Choose a beacon!", "Loot ", "Slay! Wave ", "Destroy the objective!", "Defend for "];
const MOST_KEPT: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Done {
    pub won: bool,
    pub seconds: u64,
    pub pulls: u64,
    pub challenges: u64,
}

#[derive(Default)]
struct Run {
    rerolls: u64,
    sacrifices: u64,
    missions: Vec<&'static str>,
    trials: Vec<String>,
    /// The next line names a trial.
    trial_begins: bool,
    failed: u64,
    /// The beacon the player is nearest to while they choose.
    near: Option<&'static str>,
    choosing: bool,
    beacons: std::collections::BTreeMap<&'static str, u32>,
}

#[derive(Default)]
pub struct Lootruns {
    run: Option<Run>,
    /// The title of a new run is still shown.
    begun: bool,
    /// The closing lines of a run come one by one.
    ending: Option<Done>,
    pub past: Vec<Done>,
    pub changed: bool,
}

impl Lootruns {
    pub fn load(&mut self, text: &str) {
        let row = |line: &str| {
            let n: Vec<u64> = line.split('\t').map_while(|n| n.parse().ok()).collect();
            let [won, seconds, pulls, challenges] = n[..] else { return None };
            Some(Done { won: won == 1, seconds, pulls, challenges })
        };
        self.past = text.lines().filter_map(row).collect();
    }

    pub fn save(&self) -> String {
        let row = |d: &Done| format!("{}\t{}\t{}\t{}\n", u8::from(d.won), d.seconds, d.pulls, d.challenges);
        self.past.iter().map(row).collect()
    }

    pub fn title(&mut self, title: &str) {
        // The title is read many times while it stays.
        let begins = title == "Prepare to Lootrun";
        if begins && !std::mem::replace(&mut self.begun, begins) {
            self.run = Some(Run::default());
        }
        self.begun = begins;
    }

    pub fn sidebar(&mut self, lines: &[String]) {
        if lines.iter().any(|l| l == "Warping back to camp!") {
            self.run = None;
        } else if self.run.is_none() && self.ending.is_none() && lines.iter().any(|l| l.contains("Challenges: ")) {
            let task = |line: &String| TASKS.iter().any(|task| line.starts_with(task));
            self.run = lines.iter().any(task).then(Run::default);
        }
        let Some(run) = &mut self.run else { return };
        let chooses = lines.iter().any(|line| line.starts_with(TASKS[0]));
        let works = lines.iter().any(|line| TASKS[1..].iter().any(|task| line.starts_with(task)));
        if chooses {
            run.choosing = true;
        } else if works && std::mem::take(&mut run.choosing) && let Some(name) = run.near.take() {
            *run.beacons.entry(name).or_default() += 1;
        }
    }

    pub fn chooses(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.choosing)
    }

    pub fn near(&mut self, beacon: &'static str) {
        if let Some(run) = &mut self.run {
            run.near = Some(beacon);
        }
    }

    /// Reads a chat line. Gives what to say when a run is over.
    pub fn hear(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line == "Lootrun Completed!" || line == "Lootrun Failed!" {
            self.ending = Some(Done { won: line.ends_with("Completed!"), seconds: 0, pulls: 0, challenges: 0 });
            self.run = None;
            return None;
        }
        if let Some(done) = &mut self.ending {
            done.pulls = before(line, " Reward Pulls").unwrap_or(done.pulls);
            done.seconds = line.split_once("Time Elapsed: ").and_then(|(_, time)| elapsed(time)).unwrap_or(done.seconds);
            let (_, count) = line.split_once("Challenges Completed: ")?;
            done.challenges = digits(count)?;
            return self.finish();
        }
        let run = self.run.as_mut()?;
        if line == "Trial Started" {
            run.trial_begins = true;
        } else if !line.is_empty() && std::mem::take(&mut run.trial_begins) {
            run.trials.push(line.chars().take(40).collect());
        }
        run.failed += u64::from(line == "Challenge Failed!");
        if let Some(name) = MISSIONS.into_iter().find(|name| *name == line) {
            if !run.missions.contains(&name) {
                run.missions.push(name);
                run.rerolls += u64::from(name == "Redemption");
                run.sacrifices += u64::from(name == "High Roller");
            }
        }
        let (_, gained) = line.split_once("[+")?;
        run.rerolls += before(gained, " Reward Reroll").unwrap_or(0);
        run.sacrifices += before(gained, " Reward Sacrifice").unwrap_or(0);
        None
    }

    fn finish(&mut self) -> Option<String> {
        let done = self.ending.take()?;
        let best = self.past.iter().filter(|d| d.won).map(|d| d.pulls).max();
        self.past.push(done);
        let extra = self.past.len().saturating_sub(MOST_KEPT);
        self.past.drain(..extra);
        self.changed = true;
        let word = if done.won { "completed" } else { "failed" };
        let mut told = format!("Lootrun {word} after {}, {} challenges", clock(done.seconds), done.challenges);
        if done.won {
            let pulls: u64 = self.past.iter().map(|d| d.pulls).sum();
            let before = best.map(|best| format!(" (best before: {best})")).unwrap_or_default();
            told += &format!(", {} pulls{before}. In all: {pulls} pulls, {} lootruns", done.pulls, self.past.len());
        }
        Some(told)
    }

    /// What the sidebar doesn't say of the run under way.
    pub fn status(&self) -> Vec<String> {
        let Some(run) = &self.run else { return Vec::new() };
        let mut lines = vec![format!("Rerolls {}, sacrifices {}", run.rerolls, run.sacrifices)];
        lines.extend(run.missions.iter().map(|name| format!("- {name}")));
        lines.extend(run.trials.iter().map(|name| format!("Trial: {name}")));
        if !run.beacons.is_empty() {
            let list: Vec<String> = run.beacons.iter().map(|(name, count)| format!("{name} {count}")).collect();
            lines.extend(list.chunks(4).map(|part| part.join(", ")));
        }
        if run.failed > 0 {
            lines.push(format!("Challenges failed: {}", run.failed));
        }
        lines
    }
}

fn digits(text: &str) -> Option<u64> {
    text.trim().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// The number right before `word`.
fn before(line: &str, word: &str) -> Option<u64> {
    let (head, _) = line.split_once(word)?;
    head.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

fn elapsed(text: &str) -> Option<u64> {
    let (minutes, seconds) = text.split_once(':')?;
    Some(digits(minutes)? * 60 + digits(seconds)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_beacon_one_stood_at_is_counted() {
        let mut runs = Lootruns::default();
        let board = |task: &str| [task, "- Challenges: 1/10"].map(str::to_owned);
        for _ in 0..2 {
            runs.sidebar(&board("Choose a beacon!"));
            assert!(runs.chooses());
            runs.near("Blue");
            runs.near("Orange");
            runs.sidebar(&board("Slay! Wave 1"));
            runs.sidebar(&board("Slay! Wave 2"));
        }
        assert!(!runs.chooses() && runs.status().contains(&"Orange 2".to_owned()));
    }

    #[test]
    fn a_lootrun_is_followed_to_its_end() {
        let mut runs = Lootruns::default();
        let board = ["Choose a beacon!", "- Time Left: 5:00", "- Challenges: 1/10"].map(str::to_owned);
        runs.sidebar(&board);
        for line in ["[+2 Reward Rerolls]", "Mission Completed", "High Roller", "High Roller", "someone: Hoarder", "[+1 Reward Sacrifice]"] {
            assert_eq!(runs.hear(line), None);
        }
        assert_eq!(runs.status(), ["Rerolls 2, sacrifices 2", "- High Roller"]);
        for line in ["Lootrun Completed!", "45 Reward Pulls    Time Elapsed: 12:03", "2 Reward Rerolls    Mobs Killed: 90"] {
            assert_eq!(runs.hear(line), None);
        }
        let told = runs.hear("900 Lootrun Experience    Challenges Completed: 9").unwrap();
        assert!(told.starts_with("Lootrun completed after 12:03, 9 challenges, 45 pulls"), "{told}");
        assert!(runs.status().is_empty() && runs.changed);
        let mut again = Lootruns::default();
        again.load(&runs.save());
        assert_eq!(again.past, runs.past);
    }

    #[test]
    fn other_sidebars_are_no_lootrun() {
        let mut runs = Lootruns::default();
        runs.sidebar(&["Loot at the market".to_owned()]);
        assert!(runs.status().is_empty());
    }
}
