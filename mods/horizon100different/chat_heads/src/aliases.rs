// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.
//
// Ported from Chat Heads by dzwdz (https://github.com/dzwdz/chat_heads): its name aliases and
// their detection from EssentialsX's `/realname`.

//! Nicknames that servers give players, kept as text: one `nickname = account name` per line,
//! `#` starting a comment. Free of the game's API, so it has tests.

/// More lines than this are not added by the mod.
const MAX_ALIASES: usize = 1000;

/// The `(nickname, account name)` pairs in `text`.
pub fn parse(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(nickname, name)| (nickname.trim().to_owned(), name.trim().to_owned()))
        .filter(|(nickname, name)| !nickname.is_empty() && !name.is_empty())
        .collect()
}

/// `(nickname, account name)` when `line` reads as `/realname`'s answer: `<nickname> is <name>`.
pub fn from_realname(line: &str) -> Option<(String, String)> {
    let (nickname, rest) = line.split_once(' ')?;
    let name = rest.strip_prefix("is ")?;
    let usable = !nickname.is_empty()
        && !nickname.starts_with('#')
        && !nickname.contains('=')
        && !nickname.contains(char::is_control)
        && !name.is_empty()
        && !name.contains(char::is_whitespace);
    (usable && nickname != name).then(|| (nickname.to_owned(), name.to_owned()))
}

/// `text` with `nickname` pointing at `name`, or None when it does already or there is no room.
pub fn add(text: &str, nickname: &str, name: &str) -> Option<String> {
    let known = parse(text);
    if known.iter().any(|(n, target)| n == nickname && target == name) {
        return None;
    }
    let replaces = known.iter().any(|(n, _)| n == nickname);
    if !replaces && known.len() >= MAX_ALIASES {
        return None;
    }
    let mut out = String::new();
    for line in text.lines() {
        let same = !line.trim_start().starts_with('#')
            && line.split_once('=').is_some_and(|(n, _)| n.trim() == nickname);
        if !same {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str(&format!("{nickname} = {name}\n"));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_owned(), b.to_owned())
    }

    #[test]
    fn lines_are_read() {
        let text = "# my friends\nBoss = Alex\n\n  Макс=xX_dark_Xx  \nbroken line\n = nobody\n";
        assert_eq!(parse(text), vec![pair("Boss", "Alex"), pair("Макс", "xX_dark_Xx")]);
    }

    #[test]
    fn realname_answers_are_recognised() {
        assert_eq!(from_realname("Boss is Alex"), Some(pair("Boss", "Alex")));
        assert_eq!(from_realname("Boss is not here"), None);
        assert_eq!(from_realname("<Steve> Boss is Alex"), None);
        assert_eq!(from_realname("Alex is Alex"), None);
        assert_eq!(from_realname("hello"), None);
        assert_eq!(from_realname("a=b is Alex"), None);
    }

    #[test]
    fn a_new_nickname_is_appended() {
        assert_eq!(add("", "Boss", "Alex").as_deref(), Some("Boss = Alex\n"));
        assert_eq!(add("# hi\nA = b", "Boss", "Alex").as_deref(), Some("# hi\nA = b\nBoss = Alex\n"));
    }

    #[test]
    fn a_known_nickname_changes_nothing_or_is_replaced() {
        assert_eq!(add("Boss = Alex\n", "Boss", "Alex"), None);
        assert_eq!(add("Boss = Alex\nA = b\n", "Boss", "Steve").as_deref(), Some("A = b\nBoss = Steve\n"));
    }

    #[test]
    fn the_list_has_a_ceiling() {
        let full: String = (0..MAX_ALIASES).map(|i| format!("n{i} = p{i}\n")).collect();
        assert_eq!(add(&full, "one_more", "Alex"), None);
        assert!(add(&full, "n0", "Alex").is_some());
    }
}
