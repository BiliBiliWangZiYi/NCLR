//! `DebugParseUtil`: rebuilds a component from the text of its `toString()`.

use fancy_regex::Regex;
use mod_api::Text;
use mod_api::text::{TextClick, TextContent, TextHover, TextStyle};

const COLORS: [&str; 16] = [
    "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue",
    "green", "aqua", "red", "light_purple", "yellow", "white",
];

fn captures(pattern: &str, text: &str) -> Option<Vec<Option<String>>> {
    let found = Regex::new(pattern).ok()?.captures(text).ok()??;
    Some((0..found.len()).map(|i| found.get(i).map(|m| m.as_str().to_owned())).collect())
}

/// `String.substring(from, length - 1)`
fn inner(text: &str, from: usize) -> Result<&str, ()> {
    text.len().checked_sub(1).and_then(|to| text.get(from..to)).ok_or(())
}

/// `Err` where Java throws, which fails the command.
pub fn parse_component(string: &str) -> Result<Text, ()> {
    let string = string.trim();
    if string.chars().count() < 5 {
        return Ok(Text::literal(string));
    }
    let (mut brackets, mut braces) = (0, 0);
    for c in string.chars() {
        match c {
            '[' => brackets += 1,
            ']' => brackets -= 1,
            '{' => braces += 1,
            '}' => braces -= 1,
            _ => {}
        }
    }
    if brackets != 0 || braces != 0 {
        return Ok(Text::literal(string));
    }
    let (mut core, mut meta) = (string, None);
    if string.ends_with(']') {
        let bytes = string.as_bytes();
        let mut depth = 1;
        let mut at = None;
        for i in (0..bytes.len() - 1).rev() {
            match bytes[i] {
                b']' => depth += 1,
                b'[' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                at = Some(i);
                break;
            }
        }
        let at = at.ok_or(())?;
        core = &string[..at];
        meta = Some(&string[at + 1..string.len() - 1]);
    }
    let mut out = if core.starts_with("empty") {
        Text::literal("")
    } else if core.starts_with("literal{") {
        Text::literal(inner(core, 8)?)
    } else if core.starts_with("translation{") {
        let body = inner(core, 12)?;
        match captures(r"^key='(.*?)', (?:fallback='(.*?)', )?args=\[(.*?)]$", body) {
            Some(found) => {
                let key = found[1].clone().unwrap_or_default();
                let args = split_top_level(found[3].as_deref().unwrap_or(""), ",")
                    .iter()
                    .map(|a| parse_component(a.trim()))
                    .collect::<Result<Vec<_>, _>>()?;
                match &found[2] {
                    Some(fallback) => Text::translate_with_fallback(key, fallback.clone(), args),
                    None => Text::translate(key, args),
                }
            }
            None => Text::literal(core),
        }
    } else if core.starts_with("score{") {
        match captures(r"^name='(.*?)', objective='(.*?)'$", inner(core, 6)?) {
            Some(found) => Text::new(TextContent::Score {
                name: found[1].clone().unwrap_or_default(),
                objective: found[2].clone().unwrap_or_default(),
            }),
            None => Text::literal(core),
        }
    } else if core.starts_with("keybind{") {
        Text::new(TextContent::Keybind(inner(core, 8)?.to_owned()))
    } else if core.starts_with("pattern{") {
        Text::literal(format!("PATTERN:{}", inner(core, 8)?))
    } else {
        Text::literal(core)
    };
    if let Some(meta) = meta {
        let Some(found) = captures(r"^(?:style=\{(.*)}(?:, )?)?(?:siblings=\[(.*)])?$", meta) else {
            return Ok(Text::literal(string));
        };
        if let Some(style) = &found[1] {
            out.style = parse_style(style)?;
        }
        if let Some(siblings) = &found[2] {
            for sibling in split_top_level(siblings, ",") {
                out = out.append(parse_component(sibling.trim())?);
            }
        }
    }
    Ok(out)
}

fn color(value: &str) -> Result<String, ()> {
    let hex = value.strip_prefix('#').is_some_and(|h| u32::from_str_radix(h, 16).is_ok_and(|v| v <= 0xFF_FFFF));
    (hex || COLORS.contains(&value)).then(|| value.to_owned()).ok_or(())
}

fn parse_style(string: &str) -> Result<TextStyle, ()> {
    let mut style = TextStyle::default();
    for s in split_top_level(string, ",") {
        if s.trim().is_empty() {
            continue;
        }
        if let Some(value) = s.strip_prefix("color=") {
            style.color = Some(color(value)?);
        } else if let Some(value) = s.strip_prefix("clickEvent=") {
            style.click = match captures(r"^ClickEvent\{action=(\w+), value='(.*)'}$", value) {
                Some(found) => {
                    let value = found[2].clone().unwrap_or_default();
                    match found[1].as_deref().unwrap_or("") {
                        "OPEN_URL" => Some(TextClick::OpenUrl(value)),
                        // a mod's text has no open-file click
                        "OPEN_FILE" => None,
                        "RUN_COMMAND" => Some(TextClick::RunCommand(value)),
                        "SUGGEST_COMMAND" => Some(TextClick::SuggestCommand(value)),
                        action @ ("SHOW_DIALOG" | "CHANGE_PAGE" | "CUSTOM") => {
                            Some(TextClick::SuggestCommand(format!("{action}:{value}")))
                        }
                        "COPY_TO_CLIPBOARD" => Some(TextClick::CopyToClipboard(value)),
                        _ => return Err(()),
                    }
                }
                None => Some(TextClick::SuggestCommand("Sample click text".into())),
            };
        } else if s.starts_with("hoverEvent=") {
            style.hover = Some(TextHover::Text(Box::new(Text::literal("Sample hover text"))));
        } else if let Some(value) = s.strip_prefix("insertion=") {
            style.insertion = Some(value.to_owned());
        } else if let Some(value) = s.strip_prefix("font=") {
            style.font = Some(value.to_owned());
        } else {
            match s.as_str() {
                "bold" => style.bold = Some(true),
                "italic" => style.italic = Some(true),
                "underlined" => style.underlined = Some(true),
                "strikethrough" => style.strikethrough = Some(true),
                "obfuscated" => style.obfuscated = Some(true),
                _ => {}
            }
        }
    }
    Ok(style)
}

fn split_top_level(string: &str, delimiter: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut builder = String::new();
    let (mut brackets, mut braces) = (0, 0);
    let mut skip = 0;
    for (i, c) in string.char_indices() {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        match c {
            '[' => brackets += 1,
            ']' => brackets -= 1,
            '{' => braces += 1,
            '}' => braces -= 1,
            _ => {}
        }
        if brackets == 0 && braces == 0 && string[i..].starts_with(delimiter) {
            parts.push(std::mem::take(&mut builder));
            skip = delimiter.chars().count() - 1;
        } else {
            builder.push(c);
        }
    }
    if !builder.is_empty() {
        parts.push(builder);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_string_comes_back_styled() {
        let text = parse_component("literal{Hi}[style={color=red,bold}, siblings=[literal{ there}]]").unwrap();
        assert_eq!(text.plain(), "Hi there");
        assert_eq!(text.style.color.as_deref(), Some("red"));
        assert_eq!(text.style.bold, Some(true));
        assert!(parse_component("empty[style={color=nope}]").is_err());
        assert_eq!(parse_component("literal{open").unwrap().plain(), "literal{open");
        assert_eq!(parse_component("keybind{key.jump}").unwrap().content, TextContent::Keybind("key.jump".into()));
    }
}
