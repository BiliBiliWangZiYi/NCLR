//! What a message looks like, without the game.

use serde_json::Value as Json;

pub const COOLDOWN: u64 = 1000;
pub const MAX_LENGTH: usize = 1024;
const PREFIX: &str = "AP";

/// A program's string as text: each byte a character, as computers have them, or UTF-8.
pub fn decode(bytes: &[u8], utf8: bool) -> Result<String, String> {
    if utf8 { String::from_utf8(bytes.to_vec()).map_err(|_| "Not valid UTF-8".into()) } else { Ok(bytes.iter().map(|b| *b as char).collect()) }
}

/// Text as computers have it: a character each, `?` for those they don't.
pub fn encode(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect()
}

/// `&` before a colour's or style's code, as the game's own sign.
pub fn colours(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let code = rest.peek().is_some_and(|n| matches!(n.to_ascii_lowercase(), '0'..='9' | 'a'..='f' | 'k'..='o' | 'r'));
        out.push(if c == '&' && code { '§' } else { c });
    }
    out
}

/// What's before a message, such as `[AP] `.
pub fn before(prefix: Option<&str>, brackets: Option<&str>, colour: Option<&str>) -> Result<String, String> {
    let brackets: Vec<char> = brackets.unwrap_or("[]").chars().collect();
    let [open, close] = brackets[..] else {
        return Err("Incorrect bracket string (e.g. [], {}, <>, ...)".into());
    };
    let (prefix, colour) = (colours(prefix.unwrap_or(PREFIX)), colours(colour.unwrap_or("")));
    Ok(format!("{colour}{open}§r{prefix}§r{colour}{close}§r "))
}

/// What a hidden message says: one that begins with `$`.
pub fn hidden(message: &str) -> Option<&str> {
    message.strip_prefix('$')
}

/// Write a JSON text in today's format, and take out clicks that would make a player run a command.
pub fn harmless(text: &mut Json) {
    match text {
        Json::Array(parts) => parts.iter_mut().for_each(harmless),
        Json::Object(fields) => {
            for (old, new) in [("clickEvent", "click_event"), ("hoverEvent", "hover_event")] {
                if let Some(event) = fields.remove(old) {
                    fields.insert(new.into(), event);
                }
            }
            if let Some(Json::Object(click)) = fields.get_mut("click_event") {
                let action = click.get("action").and_then(Json::as_str).unwrap_or_default().to_string();
                let named = match action.as_str() {
                    "open_url" => Some("url"),
                    "change_page" => Some("page"),
                    _ => None,
                };
                if let Some(name) = named
                    && let Some(value) = click.remove("value")
                {
                    click.insert(name.into(), value);
                }
                if !matches!(action.as_str(), "open_url" | "copy_to_clipboard" | "change_page") {
                    fields.remove("click_event");
                }
            }
            if let Some(Json::Object(hover)) = fields.get_mut("hover_event")
                && let Some(mut shown) = hover.remove("contents")
            {
                // What's shown is written beside the action now, or as `value` when it's a text.
                match (hover.get("action").and_then(Json::as_str), &mut shown) {
                    (Some("show_text"), _) => drop(hover.insert("value".into(), shown)),
                    (_, Json::Object(shown)) => hover.append(shown),
                    _ => {}
                }
            }
            fields.values_mut().for_each(harmless);
        }
        _ => {}
    }
}

/// A program's JSON text, ready for the game.
pub fn formatted(json: &str) -> Result<String, String> {
    let mut text: Json = serde_json::from_str(json).map_err(|e| format!("Incorrect json: {e}"))?;
    harmless(&mut text);
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_before_a_message() {
        assert_eq!(before(None, None, None).unwrap(), "[§rAP§r]§r ");
        assert_eq!(before(Some("&4Box"), Some("<>"), Some("&b")).unwrap(), "§b<§r§4Box§r§b>§r ");
        assert!(before(None, Some("["), None).is_err());
        assert!(before(None, Some("[[]"), None).is_err());
    }

    #[test]
    fn only_codes_are_colours() {
        assert_eq!(colours("&aFish & chips&R &x &"), "§aFish & chips§R &x &");
    }

    #[test]
    fn strings_are_bytes_unless_told_otherwise() {
        assert_eq!(decode(b"ol\xe1", false).unwrap(), "olá");
        assert_eq!(decode("olá".as_bytes(), true).unwrap(), "olá");
        assert!(decode(b"ol\xe1", true).is_err());
        assert_eq!(encode("olá \u{1F600}"), b"ol\xe1 ?");
    }

    #[test]
    fn a_dollar_hides_a_message() {
        assert_eq!(hidden("$open the door"), Some("open the door"));
        assert_eq!(hidden("5$"), None);
    }

    #[test]
    fn the_page_s_own_example_is_understood() {
        let json = r#"[{"text":"Click "},{"text":"here","clickEvent":{"action":"open_url","value":"https://a.b/"}}]"#;
        let text: Json = serde_json::from_str(&formatted(json).unwrap()).unwrap();
        assert_eq!(text[1]["click_event"]["url"], "https://a.b/");
        assert!(formatted("{").is_err());
    }

    #[test]
    fn no_click_runs_a_command() {
        for action in ["run_command", "suggest_command", "show_dialog", "custom"] {
            for name in ["clickEvent", "click_event"] {
                let json = format!(r#"{{"text":"a","extra":[{{"text":"b","{name}":{{"action":"{action}","value":"/op me","command":"/op me"}}}}]}}"#);
                assert!(!formatted(&json).unwrap().contains("/op"), "{action} in {name}");
            }
        }
    }

    #[test]
    fn a_hover_is_kept() {
        let text = formatted(r#"{"text":"a","hoverEvent":{"action":"show_text","contents":"b"}}"#).unwrap();
        assert!(text.contains(r#""value":"b""#), "{text}");
    }
}
