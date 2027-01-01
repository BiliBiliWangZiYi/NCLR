// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The words of the mod's screens, in the game's language where the original has them in it.
use std::sync::OnceLock;

type Look = fn(&str) -> String;

static GAME: OnceLock<Look> = OnceLock::new();

/// The game's own way of looking words up, which knows the language and the resource packs.
pub fn use_game(look: Look) {
    drop(GAME.set(look));
}

/// Says `key`, one of the original's without its `dreamsmenu.`.
pub fn tr(key: &str) -> String {
    game(&format!("dreamsmenu.{key}"))
}

/// One of the game's own.
pub fn game(key: &str) -> String {
    GAME.get().map_or_else(|| key.to_owned(), |look| look(key))
}

/// `tr` with its `%s` filled in, one after the other.
pub fn trf(key: &str, with: &[&dyn std::fmt::Display]) -> String {
    fill(&tr(key), with)
}

pub fn fill(text: &str, with: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut next = 0;
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out += &rest[..at];
        rest = &rest[at + 1..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if let Some(after) = rest.strip_prefix('%') {
            out.push('%');
            rest = after;
        } else if let Some(after) = rest.strip_prefix('s') {
            if let Some(value) = with.get(next) {
                out += &value.to_string();
            }
            next += 1;
            rest = after;
        } else if digits > 0 && rest[digits..].starts_with("$s") {
            let which = rest[..digits].parse::<usize>().unwrap_or(0);
            if let Some(value) = which.checked_sub(1).and_then(|i| with.get(i)) {
                out += &value.to_string();
            }
            rest = &rest[digits + 2..];
        } else {
            out.push('%');
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::fill;
    use std::collections::BTreeMap;

    /// Each text's name and how many blanks it has.
    fn texts(path: &std::path::Path) -> BTreeMap<String, usize> {
        let file = std::fs::read_to_string(path).unwrap();
        let lines = file.lines().filter_map(|line| line.trim().strip_prefix('"')?.split_once("\": \""));
        lines.map(|(key, text)| (key.to_owned(), text.matches("%s").count() + text.matches("$s").count())).collect()
    }

    #[test]
    fn every_language_has_every_text() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/dreamsmenu/lang");
        let english = texts(&folder.join("en_us.json"));
        assert!(english.len() > 400);
        for file in std::fs::read_dir(&folder).unwrap() {
            let path = file.unwrap().path();
            assert_eq!(texts(&path), english, "{}", path.display());
        }
    }

    #[test]
    fn fills_in_what_the_words_ask_for() {
        assert_eq!(fill("%s of %s", &[&3, &"nine"]), "3 of nine");
        assert_eq!(fill("Volume: %s%%", &[&70]), "Volume: 70%");
        assert_eq!(fill("%2$s, %1$s", &[&"a", &"b"]), "b, a");
        assert_eq!(fill("100% sure", &[]), "100% sure");
    }
}
