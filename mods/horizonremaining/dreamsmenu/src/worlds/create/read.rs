// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Reads the lists the game's own editors keep to themselves from how it prints them for debugging.

/// The first two texts of each `kind { a: "…", b: "…"` in what was printed, in their order. A quote
/// within a text is escaped, so no text can pass for one of them.
pub fn pairs(printed: &str, kind: &str, [a, b]: [&str; 2]) -> Vec<[String; 2]> {
    let (start, next) = (format!("{kind} {{ {a}: \""), format!(", {b}: \""));
    let mut found = Vec::new();
    let mut rest = printed;
    while let Some(at) = rest.find(&start) {
        rest = &rest[at + start.len()..];
        let Some((first, after)) = quoted(rest) else { break };
        let Some((second, after)) = after.strip_prefix(&next).and_then(quoted) else { continue };
        found.push([first, second]);
        rest = after;
    }
    found
}

/// The text up to its closing quote, and what is after that.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &text[i + 1..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '0' => out.push('\0'),
                'u' => {
                    let code: String = chars.by_ref().map(|(_, c)| c).take_while(|c| *c != '}').filter(|c| *c != '{').collect();
                    out.push(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32)?);
                }
                other => out.push(other),
            },
            _ => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    struct Biome {
        id: String,
        name: String,
    }

    #[derive(Debug)]
    #[allow(dead_code)]
    struct State {
        query: String,
        biomes: Vec<Biome>,
    }

    #[test]
    fn reads_what_was_printed() {
        let names = ["Plains", "a \"Biome { id: \"x\", name: \"y\" }", "back\\slash\n", "Forêt\u{200b}\0"];
        let biomes = names.iter().enumerate().map(|(i, name)| Biome { id: format!("m:{i}"), name: (*name).into() }).collect();
        let printed = format!("{:?}", State { query: "Biome { id: \"no\", name: \"no\" }".into(), biomes });
        let read = pairs(&printed, "Biome", ["id", "name"]);
        assert_eq!(read.len(), names.len());
        for (i, [id, name]) in read.iter().enumerate() {
            assert_eq!((id.as_str(), name.as_str()), (format!("m:{i}").as_str(), names[i]));
        }
        assert!(pairs(&printed, "Preset", ["id", "display"]).is_empty());
        assert!(pairs("Biome { id: \"cut", "Biome", ["id", "name"]).is_empty());
    }
}
