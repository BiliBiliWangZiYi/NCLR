//! Client-side `/minekumusic` (alias `/music`) commands (B20), ported from upstream `MusicCommands.java`
//! subcommand surface plus local player controls.

use mod_api::{Command, Text};

#[derive(Debug, Clone, PartialEq)]
pub enum ClientCommand {
    Help(Option<String>),
    Open,
    Join,
    Leave,
    Queue(i64),
    History(i64),
    Search(String),
    SearchPage(i64),
    Request(String),
    Withdraw(String),
    Vote,
    PauseToggle,
    Resume,
    Skip,
    Next,
    Prev,
    Volume(i32),
    LyricsToggle,
    Login(String),
    Quality(i32),
}

pub const USAGE_LINES: &[&str] = &[
    "/minekumusic — open the player UI (alias /music)",
    "/minekumusic open | join | leave",
    "/minekumusic queue [page] | history [page] | search <keyword> | request <keyword>",
    "/minekumusic vote | skip | pause | resume | next | prev",
    "/minekumusic volume <0-100> | lyrics | quality <0-2> | login <netease|qq|kugou>",
    "/minekumusic withdraw <entryId>",
];

/// Client command registrations (returned to `register_client_commands`).
pub fn client_command_specs() -> Vec<Command> {
    vec![
        Command::new("minekumusic").alias("music"),
        Command::new("minekumusic open"),
        Command::new("minekumusic join"),
        Command::new("minekumusic leave"),
        Command::new("minekumusic pause"),
        Command::new("minekumusic resume"),
        Command::new("minekumusic vote"),
        Command::new("minekumusic skip"),
        Command::new("minekumusic next"),
        Command::new("minekumusic prev"),
        Command::new("minekumusic lyrics"),
        Command::new("minekumusic help"),
        Command::new("minekumusic queue <page:integer>"),
        Command::new("minekumusic history <page:integer>"),
        Command::new("minekumusic search <query:text>"),
        Command::new("minekumusic request <query:text>"),
        Command::new("minekumusic withdraw <id:word>"),
        Command::new("minekumusic login <source:word>"),
        Command::new("minekumusic quality <q:integer>"),
        Command::new("minekumusic volume <v:integer>"),
    ]
}

/// Parse an incoming `command` hook line (without leading slash). Returns `None` if not addressed to us.
pub fn parse_line(input: &str) -> Option<Result<ClientCommand, String>> {
    let mut parts = input.trim().split_whitespace();
    let root = parts.next()?;
    if !root.eq_ignore_ascii_case("minekumusic") && !root.eq_ignore_ascii_case("music") {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        return Some(Ok(ClientCommand::Open));
    }
    let sub = rest[0].to_ascii_lowercase();
    let tail = &rest[1..];
    let first_arg = || tail.first().map(|s| s.to_string());
    let joined = tail.join(" ");
    let page_arg = |default: i64| tail.first().and_then(|s| s.parse::<i64>().ok()).unwrap_or(default).max(0);

    let out = match sub.as_str() {
        "help" => ClientCommand::Help(first_arg()),
        "open" => ClientCommand::Open,
        "join" => ClientCommand::Join,
        "leave" => ClientCommand::Leave,
        "queue" => ClientCommand::Queue(page_arg(0)),
        "history" => ClientCommand::History(page_arg(0)),
        "searchpage" => ClientCommand::SearchPage(page_arg(0)),
        "search" => {
            if joined.is_empty() { return Some(Err("Usage: /minekumusic search <keyword>".to_owned())); }
            ClientCommand::Search(joined)
        }
        "request" => {
            if joined.is_empty() { return Some(Err("Usage: /minekumusic request <keyword>".to_owned())); }
            ClientCommand::Request(joined)
        }
        "withdraw" => {
            let Some(id) = first_arg() else { return Some(Err("Usage: /minekumusic withdraw <entryId>".to_owned())) };
            ClientCommand::Withdraw(id)
        }
        "vote" => ClientCommand::Vote,
        "skip" => ClientCommand::Skip,
        "pause" => ClientCommand::PauseToggle,
        "resume" => ClientCommand::Resume,
        "next" => ClientCommand::Next,
        "prev" => ClientCommand::Prev,
        "lyrics" => ClientCommand::LyricsToggle,
        "volume" => {
            let Some(v) = tail.first().and_then(|s| s.parse::<i32>().ok()) else {
                return Some(Err("Usage: /minekumusic volume <0-100>".to_owned()));
            };
            ClientCommand::Volume(v.clamp(0, 100))
        }
        "quality" => {
            let Some(v) = tail.first().and_then(|s| s.parse::<i32>().ok()).filter(|v| (0..=2).contains(v)) else {
                return Some(Err("Usage: /minekumusic quality <0|1|2>".to_owned()));
            };
            ClientCommand::Quality(v)
        }
        "login" => ClientCommand::Login(first_arg().unwrap_or_else(|| "netease".to_owned())),
        other => {
            return Some(Err(format!("Unknown subcommand '{other}'. Try /minekumusic help")));
        }
    };
    Some(Ok(out))
}

pub fn help_lines(topic: Option<&str>) -> Vec<String> {
    match topic {
        Some(t) if !t.is_empty() => {
            let needle = t.to_ascii_lowercase();
            let mut out = Vec::new();
            for l in USAGE_LINES {
                if l.to_ascii_lowercase().contains(&needle) {
                    out.push((*l).to_owned());
                }
            }
            if out.is_empty() { out.push(format!("No help topic for '{t}'. Use /minekumusic help")); }
            out
        }
        _ => USAGE_LINES.iter().map(|s| (*s).to_owned()).collect(),
    }
}

pub fn line_text(msg: &str) -> Text {
    Text::literal(format!("[MineKUmusic] {msg}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_foreign_commands_and_parses_root() {
        assert!(parse_line("time set day").is_none());
        assert_eq!(parse_line("minekumusic").unwrap().unwrap(), ClientCommand::Open);
        assert_eq!(parse_line("music OPEN").unwrap().unwrap(), ClientCommand::Open);
    }

    #[test]
    fn parses_volume_bounds_and_search_tail() {
        assert_eq!(parse_line("minekumusic volume 250").unwrap().unwrap(), ClientCommand::Volume(100));
        assert_eq!(parse_line("minekumusic search 周杰伦 晴天").unwrap().unwrap(), ClientCommand::Search("周杰伦 晴天".to_owned()));
        assert!(parse_line("minekumusic volume abc").unwrap().is_err());
        assert!(parse_line("minekumusic request").unwrap().is_err());
    }

    #[test]
    fn help_filter_matches_subcommand() {
        let lines = help_lines(Some("volume"));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("volume"));
    }
}
