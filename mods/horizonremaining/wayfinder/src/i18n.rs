//! UI strings: the selected language's translation, with an English fallback.

use mod_api::ClientHost;
use mod_api::text::{Text, TextContent};

/// Look up a translation key, falling back to `fallback` when the language lacks it.
pub fn tr(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    host.translate(key)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

/// Translate with single-pass `{0}`, `{1}` substitutions (values are never re-scanned).
pub fn tr_args(host: &dyn ClientHost, key: &str, fallback: &str, args: &[&str]) -> String {
    let template = host
        .translate(key)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_owned());
    format_positional(&template, args)
}

fn format_positional(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1
                && j < bytes.len()
                && bytes[j] == b'}'
                && let Ok(idx) = template[i + 1..j].parse::<usize>()
                && let Some(val) = args.get(idx)
            {
                out.push_str(val);
                i = j + 1;
                continue;
            }
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// The full plain text of a component tree, including translation arguments (unlike
/// `Text::plain`, which drops the arguments of a translation without a fallback).
pub fn text_all_plain(text: &Text) -> String {
    fn walk_template(template: &str, arguments: &[Text], out: &mut String) {
        let bytes = template.as_bytes();
        let mut i = 0;
        let mut next_arg = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 1 < bytes.len() {
                if bytes[i + 1] == b'%' {
                    out.push('%');
                    i += 2;
                    continue;
                }
                if bytes[i + 1] == b's' {
                    if let Some(arg) = arguments.get(next_arg) {
                        walk(arg, out);
                    }
                    next_arg += 1;
                    i += 2;
                    continue;
                }
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 1
                    && j + 1 < bytes.len()
                    && bytes[j] == b'$'
                    && bytes[j + 1] == b's'
                    && let Ok(pos) = template[i + 1..j].parse::<usize>()
                    && pos > 0
                {
                    if let Some(arg) = arguments.get(pos - 1) {
                        walk(arg, out);
                    }
                    i = j + 2;
                    continue;
                }
            }
            let ch = template[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    fn walk(t: &Text, out: &mut String) {
        match &t.content {
            TextContent::Literal(value) => out.push_str(value),
            TextContent::Translatable {
                key,
                fallback,
                arguments,
            } => {
                if let Some(template) = fallback {
                    walk_template(template, arguments, out);
                } else if arguments.is_empty() {
                    out.push_str(key);
                } else {
                    for (idx, arg) in arguments.iter().enumerate() {
                        if idx > 0 {
                            out.push(' ');
                        }
                        walk(arg, out);
                    }
                }
            }
            TextContent::Keybind(name) => out.push_str(name),
            TextContent::Selector { .. }
            | TextContent::Score { .. }
            | TextContent::Nbt { .. }
            | TextContent::Object(_) => {}
        }
        for child in &t.children {
            walk(child, out);
        }
    }
    let mut out = String::new();
    walk(text, &mut out);
    out
}

/// A biome's localized display name, falling back to its path in words.
pub fn biome_name(host: &dyn ClientHost, biome: &str) -> String {
    let key = format!("biome.{}", biome.replace(':', "."));
    let raw = host
        .translate(&key)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            biome
                .strip_prefix("minecraft:")
                .unwrap_or(biome)
                .replace('_', " ")
        });
    // Capitalize the first character so biome names are consistently title-cased
    // (host.translate may return a lowercase value for some languages).
    let mut chars = raw.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => raw,
    }
}

/// The movement (block) direction name from a Minecraft yaw.
#[cfg(test)]
pub fn cardinal(yaw: f32) -> &'static str {
    let mut a = yaw.rem_euclid(360.0);
    if a >= 337.5 || a < 22.5 {
        return "S";
    }
    a += 22.5;
    match (a / 45.0) as u32 % 8 {
        1 => "SW",
        2 => "W",
        3 => "NW",
        4 => "N",
        5 => "NE",
        6 => "E",
        7 => "SE",
        _ => "S",
    }
}

/// Formats a distance in blocks, optionally in km past `km_at`.
pub fn format_distance(distance: f32, km_at: f32, precision: usize) -> String {
    if km_at > 0.0 && distance >= km_at {
        format!("{:.prec$}km", distance / 1000.0, prec = precision.min(3))
    } else {
        format!("{}m", distance.round() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cardinal_directions() {
        assert_eq!(cardinal(0.0), "S");
        assert_eq!(cardinal(90.0), "W");
        assert_eq!(cardinal(180.0), "N");
        assert_eq!(cardinal(-90.0), "E");
    }

    #[test]
    fn distance_formatting() {
        assert_eq!(format_distance(12.4, 0.0, 2), "12m");
        assert_eq!(format_distance(1500.0, 1000.0, 2), "1.50km");
        assert_eq!(format_distance(1500.0, 1000.0, 0), "2km");
    }

    #[test]
    fn positional_formatting_is_single_pass() {
        assert_eq!(
            format_positional("{0} -> {1}", &["{1}", "end"]),
            "{1} -> end"
        );
        assert_eq!(format_positional("{0} {2}", &["a", "b"]), "a {2}");
    }

    #[test]
    fn text_all_plain_handles_positional_percent_and_fallback_none() {
        let msg = Text::translate_with_fallback(
            "chat.type.text",
            "%2$s %% %1$s %s",
            vec![Text::literal("first"), Text::literal("second")],
        );
        assert_eq!(text_all_plain(&msg), "second % first first");

        let no_fb = Text::translate(
            "some.key",
            vec![Text::literal("alpha"), Text::literal("beta")],
        );
        assert_eq!(text_all_plain(&no_fb), "alpha beta");
    }
}
