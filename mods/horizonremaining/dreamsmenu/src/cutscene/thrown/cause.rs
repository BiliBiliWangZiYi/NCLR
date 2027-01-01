// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Tells a ban from a kick, and both from a connection that was lost.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Ban,
    Kick,
    Lost,
}

/// What a server's own words say. `own` are the game's texts for a ban in the player's language.
pub fn thrown(text: &str, own: &[String]) -> Cause {
    let known = own.iter().filter_map(|text| text.split('%').next()).any(|start| !start.trim().is_empty() && text.starts_with(start));
    if known || is_ban_text(text) { Cause::Ban } else { Cause::Kick }
}

/// The text without the codes that colour it.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

pub fn is_ban_text(text: &str) -> bool {
    let text = plain(&text.to_lowercase().replace('’', "'"));
    let words: Vec<&str> = text.split_whitespace().collect();
    (0..words.len()).any(|i| says_banned(&words[i..])) || starts_with_ban(&text) || ["забанено", "заблокировано"].iter().any(|w| text.contains(w))
}

fn is_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `word` begins with `start` and nothing goes on after it.
fn begins(word: &str, start: &str) -> bool {
    word.strip_prefix(start).is_some_and(|rest| !rest.starts_with(is_part))
}

fn ends(word: &str, end: &str) -> bool {
    word.strip_suffix(end).is_some_and(|rest| !rest.ends_with(is_part))
}

/// "banned" and "ip banned".
fn banned(words: &[&str]) -> bool {
    match words {
        [first, ..] if begins(first, "banned") || begins(first, "ip-banned") => true,
        ["ip", second, ..] => begins(second, "banned"),
        _ => false,
    }
}

/// Whether a phrase that tells of a ban begins here.
fn says_banned(words: &[&str]) -> bool {
    let (first, rest) = (words[0], &words[1..]);
    if first.split(|c| !is_part(c)).any(|w| w.starts_with("zaban")) {
        return true;
    }
    if ends(first, "banned") {
        return matches!(rest, ["from", "this" | "the" | "our", place, ..] if begins(place, "server"));
    }
    if ends(first, "permanently") || ends(first, "temporarily") {
        return banned(rest);
    }
    if ends(first, "your") {
        let said = match rest {
            ["account" | "ip", "is", said @ ..] | ["account" | "ip", "has", "been", said @ ..] => said,
            _ => return false,
        };
        let out = |word: &&str| begins(word, "banned") || begins(word, "blacklisted");
        return said.first().is_some_and(out) || said.get(1).is_some_and(out) && said[0].chars().all(is_part);
    }
    let said = match rest {
        _ if ends(first, "you've") => rest.strip_prefix(&["been"]),
        _ if !ends(first, "you") => None,
        ["are" | "were" | "got", said @ ..] | ["have" | "'ve", "been", said @ ..] => Some(said),
        _ => None,
    };
    said.is_some_and(|said| {
        let between = said.iter().take(2).take_while(|word| word.chars().all(is_part)).count();
        (0..=between).any(|skipped| banned(&said[skipped..]))
    })
}

/// "Banned: griefing".
fn starts_with_ban(text: &str) -> bool {
    let text = text.trim_start();
    let text = text.strip_prefix("ip-").or_else(|| text.strip_prefix("ip ")).unwrap_or(text);
    let rest = text.strip_prefix("banned").or_else(|| text.strip_prefix("blacklisted"));
    rest.is_some_and(|rest| rest.trim_start().starts_with([':', '!', '.', '-']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bans_are_told_from_kicks() {
        for text in [
            "You are banned from this server.\nReason: griefing",
            "§cYou have been §lpermanently§r banned!",
            "You’ve been banned",
            "You are ip-banned",
            "Permanently banned: x-ray",
            "Banned: spam",
            "IP banned - go away",
            "Your account has been temporarily banned",
            "Your ip is blacklisted.",
            "Вас забанено",
            "Zostałeś zabanowany",
        ] {
            assert!(is_ban_text(text), "{text}");
        }
        for text in [
            "",
            "Kicked by an operator",
            "Flying is not enabled on this server",
            "Ban evasion is checked here, please rejoin",
            "You were kicked for saying a word that is banned",
            "unbanned from this server",
        ] {
            assert!(!is_ban_text(text), "{text}");
        }
    }

    #[test]
    fn the_games_own_words_are_known_in_every_language() {
        let own = ["Du bist von diesem Server gebannt.\nGrund: %s".to_owned(), String::new()];
        assert_eq!(thrown("Du bist von diesem Server gebannt.\nGrund: Spam", &own), Cause::Ban);
        assert_eq!(thrown("Du wurdest gekickt", &own), Cause::Kick);
    }
}
