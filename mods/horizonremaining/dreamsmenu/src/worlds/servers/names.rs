// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What a server is called, and whether a search finds it.
use std::collections::HashMap;

const PREFIXES: [&str; 17] =
    ["play", "mc", "www", "join", "hub", "server", "srv", "go", "us", "eu", "na", "as", "ru", "ua", "pvp", "lobby", "minecraft"];
const SECOND_LEVEL: [&str; 4] = ["co", "com", "net", "org"];

/// Tells servers apart by their addresses, also those with the same one.
pub fn keys<'a>(addresses: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut key = |address: &'a str| {
        let count = seen.entry(address).or_default();
        *count += 1;
        if *count == 1 { address.to_owned() } else { format!("{address}#{count}") }
    };
    addresses.map(&mut key).collect()
}

/// The name the player gave it, or one made from its address in place of the game's `unnamed`.
pub fn display(saved: &str, address: &str, unnamed: &str) -> String {
    let is_named = !saved.trim().is_empty();
    if is_named && saved != unnamed {
        return saved.to_owned();
    }
    let derived = from_address(address);
    match () {
        () if !derived.is_empty() => derived,
        () if is_named => saved.to_owned(),
        () => unnamed.to_owned(),
    }
}

/// `play.sky-block.net:25565` is Sky Block.
pub fn from_address(address: &str) -> String {
    let address = address.trim();
    if address.starts_with('[') {
        return address.to_owned();
    }
    let host = address.rfind(':').filter(|&at| at > 0).map_or(address, |at| &address[..at]);
    let host = host.trim_end_matches('.').to_lowercase();
    if host.is_empty() {
        return String::new();
    }
    if host == "localhost" || host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return address.to_owned();
    }
    let labels: Vec<&str> = host.split('.').collect();
    let mut end = if labels.len() > 1 { labels.len() - 1 } else { labels.len() };
    if end >= 2 && SECOND_LEVEL.contains(&labels[end - 1]) {
        end -= 1;
    }
    let start = labels[..end - 1].iter().take_while(|label| PREFIXES.contains(label)).count();
    let last = labels[end - 1];
    // Too short to say much by itself.
    let is_joined = end - start >= 2 && !PREFIXES.contains(&labels[end - 2]) && last.chars().count() <= 3;
    let main = if is_joined { format!("{}-{last}", labels[end - 2]) } else { last.to_owned() };
    main.split(['-', '_']).filter(|word| !word.is_empty()).map(capitalized).collect::<Vec<_>>().join(" ")
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().collect::<String>() + chars.as_str())
}

/// Whether every word of the search is in one of these.
pub fn matches(query: &str, fields: &[&str]) -> bool {
    let all = fields.iter().map(|field| plain(field).to_lowercase()).collect::<Vec<_>>().join("\n");
    query.to_lowercase().split_whitespace().all(|word| all.contains(word))
}

/// Without the game's codes for colours.
fn plain(text: &str) -> String {
    let mut chars = text.chars();
    let mut out = String::with_capacity(text.len());
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_made_from_the_address() {
        for (address, name) in [
            ("play.sky-block.net:25565", "Sky Block"),
            ("mc.example.co.uk", "Example"),
            ("example.com", "Example"),
            ("play.big.mc.net", "Big Mc"),
            ("127.0.0.1:25566", "127.0.0.1:25566"),
            ("localhost:1", "localhost:1"),
            ("[::1]:25565", "[::1]:25565"),
            ("play.com", "Play"),
            ("server", "Server"),
            ("...", ""),
            ("a..", "A"),
            (".", ""),
            ("", ""),
        ] {
            assert_eq!(from_address(address), name, "{address}");
        }
    }

    #[test]
    fn the_same_address_has_a_key_for_each() {
        assert_eq!(keys(["a", "b", "a", "a"].into_iter()), ["a", "b", "a#2", "a#3"]);
    }

    #[test]
    fn the_players_own_name_comes_first() {
        assert_eq!(display("Mine", "play.a.net", "Minecraft Server"), "Mine");
        assert_eq!(display("Minecraft Server", "play.abcd.net", "Minecraft Server"), "Abcd");
        assert_eq!(display(" ", "", "Minecraft Server"), "Minecraft Server");
    }

    #[test]
    fn every_word_must_be_found() {
        assert!(matches("", &[]) && matches("  ", &["a"]));
        assert!(matches("sky NET", &["§aS§bky", "play.sky.net"]));
        assert!(!matches("sky org", &["Sky", "play.sky.net"]));
    }
}
