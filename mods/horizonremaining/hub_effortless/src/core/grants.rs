//! Which build modes each survival player has been granted, by name, and the server command that
//! grants them:
//!
//! ```text
//! effortless modes <player>                       what the player has
//! effortless modes <player> line,wall,floor       exactly these (replaces what was there)
//! effortless modes <player> none                  nothing past Single
//! effortless modes <player> all                   every mode and the modifiers
//! ```
//!
//! Mode names: `single`, `line`, `wall`, `floor`, `cube`, `diagonal_line`, `diagonal_wall`,
//! `slope_floor`, `circle`, `cylinder`, `sphere`, and `modifiers` for mirror, array and radial
//! mirror. Operators (level 2) and the console run it; the progression mod runs it with
//! `host.run_mod_command` when a player joins or their perks change (trait mods can't call each
//! other). Creative players have everything whatever was granted.
//!
//! The grants are kept in `<config>/effortless/grants.txt`, one player a line: `name<TAB>list`.

use super::shapes::Mode;
use std::collections::BTreeMap;

/// The grant's token for mirror, array and radial mirror.
pub const MODIFIERS: &str = "modifiers";

/// What one player may use beyond vanilla placing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grant {
    /// The shape modes, in the menu's order, without Disabled (always there).
    pub modes: Vec<Mode>,
    /// Mirror, array and radial mirror.
    pub modifiers: bool,
}

impl Grant {
    /// Every mode and the modifiers (creative, or `all`).
    pub fn all() -> Grant {
        Grant { modes: Mode::ALL.iter().copied().filter(|m| *m != Mode::Disabled).collect(), modifiers: true }
    }

    /// Reads a comma list (`line,wall,modifiers`, `all`, `none`). Err names the first word it
    /// doesn't know, for the command's answer.
    pub fn parse(list: &str) -> Result<Grant, String> {
        let mut g = Grant::default();
        let words: Vec<&str> = list.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if words.is_empty() {
            return Err("no modes given (a comma list, \"none\" or \"all\")".into());
        }
        for w in words {
            let w = w.to_ascii_lowercase();
            match w.as_str() {
                "none" => {}
                "all" => return Ok(Grant::all()),
                MODIFIERS => g.modifiers = true,
                id => match Mode::from_id(id) {
                    Some(Mode::Disabled) | None => return Err(format!("unknown mode \"{id}\"")),
                    Some(m) => {
                        if !g.modes.contains(&m) {
                            g.modes.push(m);
                        }
                    }
                },
            }
        }
        g.modes.sort_by_key(|m| Mode::ALL.iter().position(|a| a == m));
        Ok(g)
    }

    /// The comma list `parse` reads back (`none` for nothing).
    pub fn encode(&self) -> String {
        let mut ids: Vec<&str> = self.modes.iter().map(|m| m.id()).collect();
        if self.modifiers {
            ids.push(MODIFIERS);
        }
        if ids.is_empty() { "none".into() } else { ids.join(",") }
    }
}

/// A player name as the command and the file take it: Minecraft's letters, digits and `_`
/// (and `.`/`-` some offline and bridge servers use), no spaces.
pub fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Every player's grant, by lowercase name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grants {
    map: BTreeMap<String, Grant>,
}

impl Grants {
    /// Reads the file's text; lines it can't read are skipped (and named in the second value).
    pub fn parse(text: &str) -> (Grants, Vec<String>) {
        let mut g = Grants::default();
        let mut bad = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let (Some(name), Some(list), None) = (parts.next(), parts.next(), parts.next()) else {
                bad.push(format!("line {}: {line}", i + 1));
                continue;
            };
            match Grant::parse(list) {
                Ok(grant) if valid_name(name) => {
                    g.map.insert(name.to_ascii_lowercase(), grant);
                }
                _ => bad.push(format!("line {}: {line}", i + 1)),
            }
        }
        (g, bad)
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# Effortless Building: modes granted to survival players (\"effortless modes <player> <list>\")\n");
        for (name, grant) in &self.map {
            out.push_str(&format!("{name}\t{}\n", grant.encode()));
        }
        out
    }

    pub fn get(&self, name: &str) -> Option<&Grant> {
        self.map.get(&name.to_ascii_lowercase())
    }

    /// Sets a player's grant; whether it changed.
    pub fn set(&mut self, name: &str, grant: Grant) -> bool {
        self.map.insert(name.to_ascii_lowercase(), grant.clone()) != Some(grant)
    }
}

/// The `effortless` command, parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Show what a player has.
    Show(String),
    /// Set a player's grant.
    Set(String, Grant),
}

/// The usage shown when the command is wrong.
pub const USAGE: &str = "effortless modes <player> <modes, comma separated | none | all>";

/// Reads a command line (no slash). None when it isn't this mod's (`effortless` first); Err with
/// the reason when it is but is wrong.
pub fn parse_command(line: &str) -> Option<Result<Command, String>> {
    let mut words = line.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("effortless") {
        return None;
    }
    Some((|| {
        if !words.next().is_some_and(|w| w.eq_ignore_ascii_case("modes")) {
            return Err(format!("usage: {USAGE}"));
        }
        let name = words.next().ok_or_else(|| format!("usage: {USAGE}"))?;
        if !valid_name(name) {
            return Err(format!("not a player name: {name}"));
        }
        // The list may come with spaces after its commas ("line, wall").
        let rest: Vec<&str> = words.collect();
        if rest.is_empty() {
            return Ok(Command::Show(name.to_owned()));
        }
        Ok(Command::Set(name.to_owned(), Grant::parse(&rest.join(""))?))
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists() {
        let g = Grant::parse("wall, line ,modifiers,LINE").unwrap();
        assert_eq!(g, Grant { modes: vec![Mode::Line, Mode::Wall], modifiers: true });
        assert_eq!(g.encode(), "line,wall,modifiers");
        assert_eq!(Grant::parse("none").unwrap(), Grant::default());
        assert_eq!(Grant::default().encode(), "none");
        assert_eq!(Grant::parse("all").unwrap(), Grant::all());
        assert_eq!(Grant::all().modes.len(), 11);
        assert_eq!(Grant::parse(&Grant::all().encode()).unwrap(), Grant::all());
        assert!(Grant::parse("line,bogus").is_err());
        assert!(Grant::parse("disabled").is_err());
        assert!(Grant::parse("").is_err());
        assert_eq!(Grant::parse("single").unwrap().modes, vec![Mode::Single]);
    }

    #[test]
    fn file_round_trip() {
        let mut g = Grants::default();
        assert!(g.set("Steve", Grant::parse("line,wall").unwrap()));
        assert!(!g.set("steve", Grant::parse("wall,line").unwrap()));
        g.set("Alex_2", Grant::all());
        g.set("nobody", Grant::default());
        let (back, bad) = Grants::parse(&g.to_text());
        assert!(bad.is_empty());
        assert_eq!(back, g);
        assert_eq!(back.get("STEVE").unwrap().modes, vec![Mode::Line, Mode::Wall]);
        let (_, bad) = Grants::parse("ok line\nbad name here\nx bogus\n# comment\n\n");
        assert_eq!(bad.len(), 2);
    }

    #[test]
    fn commands() {
        assert_eq!(parse_command("say hi"), None);
        assert_eq!(parse_command("effortless modes Steve"), Some(Ok(Command::Show("Steve".into()))));
        assert_eq!(
            parse_command("Effortless modes Steve line, cube,modifiers"),
            Some(Ok(Command::Set("Steve".into(), Grant { modes: vec![Mode::Line, Mode::Cube], modifiers: true })))
        );
        assert_eq!(parse_command("effortless modes Steve none"), Some(Ok(Command::Set("Steve".into(), Grant::default()))));
        assert!(matches!(parse_command("effortless"), Some(Err(_))));
        assert!(matches!(parse_command("effortless modes"), Some(Err(_))));
        assert!(matches!(parse_command("effortless modes St@ve all"), Some(Err(_))));
        assert!(matches!(parse_command("effortless modes Steve teleport"), Some(Err(_))));
    }
}
