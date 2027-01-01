//! The player's own lists: words that raise an alert, words that hide a message, players to hide.
//! After WynnExtras' chat notifier, chat blocker and player hider (GPL-3.0).
use crate::party::is_player_name;
use std::collections::BTreeMap;

pub const COMMAND_KEYS: [&str; 6] = ["command_1", "command_2", "command_3", "command_4", "command_5", "command_6"];

#[derive(Default, Debug, PartialEq)]
pub struct Words {
    /// What to look for, and what to show.
    alerts: Vec<(String, String)>,
    hidden: Vec<String>,
    players: Vec<String>,
    /// What each command key sends, without the slash.
    commands: BTreeMap<usize, String>,
    pub changed: bool,
}

pub const USAGE: &str = "/wynntils alert <words> | <shown>, /wynntils hide <words>, /wynntils hideplayer <name>, /wynntils lists, /wynntils want <number> <item>, /wynntils tab <name>, /wynntils key <1-6> /<command>, /wynntils emeralds <sum>, /wynntils count, /wynntils path, /wynntils build, /wynntils keep [name], /wynntils kept, /wynntils unkeep <name>, /wynntils remind <10m> <words>, /wynntils calc <sum>, /wynntils todo, /wynntils near <service>, /wynntils find <words>, /wynntils session, /wynntils lastseen <player>, /wynntils online <guild>, /wynntils page <name for the open bank page>. Say one again to take it back.";

/// Takes the entry out when it is there, puts it in when it isn't. True when it is now in.
fn toggle<T: PartialEq>(list: &mut Vec<T>, entry: T) -> bool {
    match list.iter().position(|old| *old == entry) {
        Some(at) => {
            list.remove(at);
            false
        }
        None => {
            list.push(entry);
            true
        }
    }
}

impl Words {
    pub fn load(text: &str) -> Self {
        let mut words = Self::default();
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["alert", word, shown] => words.alerts.push((word.to_owned(), shown.to_owned())),
                ["hide", word] => words.hidden.push(word.to_owned()),
                ["player", name] => words.players.push(name.to_owned()),
                ["key", key, command] => drop(key.parse().ok().map(|key| words.commands.insert(key, command.to_owned()))),
                _ => {}
            }
        }
        words
    }

    pub fn save(&self) -> String {
        let alerts = self.alerts.iter().map(|(word, shown)| format!("alert\t{word}\t{shown}"));
        let hidden = self.hidden.iter().map(|word| format!("hide\t{word}"));
        let players = self.players.iter().map(|name| format!("player\t{name}"));
        let commands = self.commands.iter().map(|(key, command)| format!("key\t{key}\t{command}"));
        alerts.chain(hidden).chain(players).chain(commands).collect::<Vec<_>>().join("\n")
    }

    /// Carries out what follows `/wynntils `. None when it is no order of this kind.
    pub fn order(&mut self, order: &str) -> Option<String> {
        let (verb, rest) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
        let rest = rest.replace('\t', " ");
        let word = rest.trim().to_lowercase();
        let on = |is: bool| if is { "on" } else { "off" };
        let answer = match verb {
            "alert" if !word.is_empty() => {
                let (word, shown) = rest.split_once('|').unwrap_or((&rest, &rest));
                let (word, shown) = (word.trim().to_lowercase(), shown.trim().to_owned());
                if word.is_empty() || shown.is_empty() {
                    return Some(USAGE.to_owned());
                }
                let before = self.alerts.len();
                self.alerts.retain(|(old, _)| *old != word);
                if before == self.alerts.len() {
                    self.alerts.push((word.clone(), shown));
                }
                format!("Messages with \"{word}\" raise an alert: {}", on(self.alerts.len() > before))
            }
            "hide" if !word.is_empty() => format!("Messages with \"{word}\" are hidden: {}", on(toggle(&mut self.hidden, word.clone()))),
            "hideplayer" if is_player_name(rest.trim()) => format!("Hiding {}: {}", rest.trim(), on(toggle(&mut self.players, word))),
            "key" => {
                let (key, command) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
                let Some(key) = key.parse::<usize>().ok().filter(|key| (1..=COMMAND_KEYS.len()).contains(key)) else {
                    return Some(USAGE.to_owned());
                };
                match command.trim().strip_prefix('/').filter(|command| !command.is_empty()) {
                    Some(command) => {
                        self.commands.insert(key, command.to_owned());
                        format!("Command key {key} now sends /{command}")
                    }
                    None if command.trim().is_empty() => {
                        self.commands.remove(&key);
                        format!("Command key {key} does nothing now")
                    }
                    None => return Some("A command key sends a command, which begins with /".to_owned()),
                }
            }
            "lists" => {
                let alerts: Vec<&str> = self.alerts.iter().map(|(word, _)| word.as_str()).collect();
                let show = |list: &[&str]| if list.is_empty() { "none".to_owned() } else { list.join(", ") };
                let plain = |list: &[String]| show(&list.iter().map(String::as_str).collect::<Vec<_>>());
                return Some(format!("Alerts: {}. Hidden words: {}. Hidden players: {}.", show(&alerts), plain(&self.hidden), plain(&self.players)));
            }
            "alert" | "hide" | "hideplayer" | "help" => return Some(USAGE.to_owned()),
            _ => return None,
        };
        self.changed = true;
        Some(answer)
    }

    pub fn command(&self, key: usize) -> Option<&str> {
        self.commands.get(&key).map(String::as_str)
    }

    pub fn alert(&self, line: &str) -> Option<&str> {
        let line = line.to_lowercase();
        self.alerts.iter().find(|(word, _)| line.contains(word)).map(|(_, shown)| shown.as_str())
    }

    pub fn hides(&self, line: &str) -> bool {
        let line = line.to_lowercase();
        self.hidden.iter().any(|word| line.contains(word))
    }

    pub fn hides_player(&self, name: &str) -> bool {
        self.players.iter().any(|player| player.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_changed_by_command_and_survive_saving() {
        let mut words = Words::default();
        words.order("alert Selling Warp | SHOP");
        words.order("hide gg");
        words.order("hideplayer Some_One");
        words.order("key 2 /gu territory");
        assert_eq!((words.command(2), words.command(1)), (Some("gu territory"), None));
        assert!(words.order("key 9 /x").as_deref() == Some(USAGE) && words.order("key 1 hello").is_some_and(|line| line.contains("begins")));
        assert_eq!((words.alert("[Shout] selling warp 4"), words.hides("GG all"), words.hides_player("some_one")), (Some("SHOP"), true, true));
        let mut again = Words::load(&words.save());
        again.changed = true;
        assert_eq!(again, words);
        words.order("hide gg");
        assert!(!words.hides("gg"));
        assert_eq!(words.order("go 1 2 3"), None);
        assert_eq!(words.order("hide ").as_deref(), Some(USAGE));
    }
}
