//! What the mod does with chat lines: places to click, mentions, filters and short notices.
use mod_api::Text;
use mod_api::text::{TextClick, TextContent, TextHover, TextStyle};
use std::ops::Range;

/// Seconds since 1970, UTC.
pub fn unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// `14:05` at so many hours from UTC.
pub fn time_of_day(unix: u64, offset: f64) -> String {
    let minutes = (unix / 60) as i64 + (offset * 60.0) as i64;
    format!("{:02}:{:02}", minutes.div_euclid(60).rem_euclid(24), minutes.rem_euclid(60))
}

/// Tried on each literal; gives the part to restyle and how.
type Find<'a> = &'a dyn Fn(&str) -> Option<(Range<usize>, TextStyle)>;

/// Restyles every part `find` names, after the first colon when the line has one, so a name in
/// front of a player's message stays as it is.
fn split(text: &mut Text, find: Find<'_>, waiting: &mut bool) -> bool {
    let mut changed = false;
    let mut pieces = Vec::new();
    if let TextContent::Literal(own) = &text.content {
        let mut rest = own.as_str();
        if *waiting && let Some(colon) = rest.find(':') {
            *waiting = false;
            pieces.push(Text::literal(&rest[..=colon]));
            rest = &rest[colon + 1..];
        }
        if !*waiting {
            while let Some((range, style)) = find(rest) {
                pieces.push(Text::literal(&rest[..range.start]));
                pieces.push(Text::literal(&rest[range.clone()]).with_style(style));
                rest = &rest[range.end..];
                changed = true;
            }
        }
        if changed {
            pieces.push(Text::literal(rest));
        }
    }
    let own = changed;
    for child in &mut text.children {
        changed |= split(child, find, waiting);
    }
    if own {
        text.content = TextContent::Literal(String::new());
        pieces.append(&mut text.children);
        text.children = pieces;
    }
    changed
}

fn apply(text: &mut Text, find: Find<'_>) -> bool {
    let mut waiting = text.plain().contains(':');
    split(text, find, &mut waiting)
}

/// Makes places such as `[-1200, 40, 350]` clickable.
pub fn link_places(text: &mut Text) -> bool {
    apply(text, &|part| {
        let (range, at) = place(part)?;
        let mut style = TextStyle::default();
        style.color = Some("aqua".to_owned());
        style.underlined = Some(true);
        style.click = Some(TextClick::RunCommand(format!("/{COMMAND} go {} {} {}", at[0], at[1], at[2])));
        style.hover = Some(TextHover::Text(Box::new(Text::literal("Click to mark this place"))));
        Some((range, style))
    })
}

pub const COMMAND: &str = "wynntils";

/// Three whole numbers in a row, with commas between them or brackets around them.
pub fn place(text: &str) -> Option<(Range<usize>, [i32; 3])> {
    let bytes = text.as_bytes();
    let number = |from: usize| -> Option<(i32, usize)> {
        let digits = from + usize::from(bytes.get(from) == Some(&b'-'));
        let end = digits + bytes[digits..].iter().take_while(|b| b.is_ascii_digit()).count();
        (end > digits && end - digits <= 5).then(|| Some((text[from..end].parse().ok()?, end)))?
    };
    let gap = |from: usize| -> (usize, bool) {
        let comma = bytes.get(from) == Some(&b',');
        let from = from + usize::from(comma);
        (from + bytes[from..].iter().take_while(|b| **b == b' ').count(), comma)
    };
    let mut start = 0;
    while start < bytes.len() {
        let inside = start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || b"-.,:/".contains(&bytes[start - 1]));
        if !inside
            && let Some((x, end)) = number(start)
            && let (next, first) = gap(end)
            && next > end
            && let Some((y, end)) = number(next)
            && let (next, second) = gap(end)
            && next > end
            && let Some((z, end)) = number(next)
        {
            let boxed = start > 0 && bytes[start - 1] == b'[' && bytes.get(end) == Some(&b']');
            let free = bytes.get(end).is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'/' && *b != b':');
            // `1,234,567` is one number.
            let grouped = text[start..end].split(',').skip(1).all(|part| part.len() == 3 && !part.starts_with([' ', '-']));
            if free && !(first && second && grouped) && (boxed || first && second) && y.abs() <= 400 {
                return Some((start..end, [x, y, z]));
            }
        }
        start += 1;
    }
    None
}

/// Marks the player's name in what others say.
pub fn mark_mentions(text: &mut Text, own: &str) -> bool {
    if own.is_empty() || !text.plain().contains(':') {
        return false;
    }
    let own = own.to_ascii_lowercase();
    apply(text, &|part| {
        let word = |b: Option<u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
        let lower = part.to_ascii_lowercase();
        let (at, _) = lower.match_indices(&own).find(|(at, _)| {
            !word(lower.as_bytes().get(at + own.len()).copied()) && !word(at.checked_sub(1).map(|i| lower.as_bytes()[i]))
        })?;
        let mut style = TextStyle::default();
        style.color = Some("yellow".to_owned());
        Some((at..at + own.len(), style))
    })
}

/// Lines the server sends at every login. `line` has no colours or signs left.
pub fn is_greeting(line: &str) -> bool {
    line == "Loading Resource Pack..."
        || line == "Welcome to Wynncraft!"
        || line.starts_with("Thank you for using the WynnPack.")
        || line.starts_with("Select a character! Each character is saved individually")
        || line.starts_with("play.wynncraft.com -/- ")
}

pub fn is_level_up(line: &str) -> bool {
    !line.contains(':')
        && (line.contains(" is now level ")
            || line.contains(" is now combat level ")
            || line.starts_with("[!] Congratulations to "))
}

pub fn is_party_advert(line: &str) -> bool {
    line.starts_with("Party Finder: Hey ") && line.contains("over here! Join the ")
}

/// The short form of a line that need not stay in chat.
pub fn notice(line: &str) -> Option<String> {
    const SHORT: [(&str, &str); 13] = [
        ("You don't have enough mana to cast that spell!", "Not enough mana"),
        ("You don't have enough health to cast that spell!", "Not enough health"),
        ("Your mana bank is empty!", "Mana bank empty"),
        ("Your items are damaged and have become less effective.", "Items damaged: visit a Blacksmith"),
        ("Your tool has 0 durability left!", "Tool broken: visit a Blacksmith"),
        ("Your mount is scared to come out right now", "Too many mobs for your mount"),
        ("Your mount does not have enough room", "No room for your mount"),
        ("You have no active totems near you", "No totem nearby"),
        ("You already have that potion active", "Potion already active"),
        ("You already are holding the maximum amount of potions", "Potions full"),
        ("Sorry, you can't teleport... Try moving away from blocks.", "Can't teleport here"),
        ("There wasn't enough room in your inventory, so items were dropped.", "Inventory full: items dropped"),
        ("You need to wait before joining another house.", "Wait before joining a house"),
    ];
    if let Some((_, short)) = SHORT.iter().find(|(start, _)| line.starts_with(start)) {
        return Some((*short).to_owned());
    }
    if line.contains(':') {
        return None;
    }
    if let Some((name, rest)) = line.split_once(" has logged into server ") {
        let world = rest.split(' ').next()?;
        return Some(format!("{name} joined {world}"));
    }
    line.strip_suffix(" left the game.").filter(|name| !name.contains(' ')).map(|name| format!("{name} left"))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Channel {
    #[default]
    All,
    Party,
    Guild,
    /// Whoever the last private message was with.
    Reply,
}

impl Channel {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "a" | "all" => Self::All,
            "p" | "party" => Self::Party,
            "g" | "guild" => Self::Guild,
            "r" | "private" => Self::Reply,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "everyone",
            Self::Party => "your party",
            Self::Guild => "your guild",
            Self::Reply => "your last private chat",
        }
    }
    /// The command that says `message` there, or None to say it as typed.
    pub fn say(self, message: &str) -> Option<String> {
        match self {
            Self::All => None,
            Self::Party => Some(format!("/p {message}")),
            Self::Guild => Some(format!("/g {message}")),
            Self::Reply => Some(format!("/r {message}")),
        }
    }
}

/// Whether the server waits for a typed answer, which must not go to a channel.
pub fn asks_for_words(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("type") && (lower.contains("cancel") || lower.contains("clear"))
}

/// Direct messages are in a sand colour and name who they are for before the colon.
pub fn is_direct(message: &Text, own: &str) -> bool {
    fn first(text: &Text) -> Option<&str> {
        text.style.color.as_deref().or_else(|| text.children.iter().find_map(first))
    }
    let plain = crate::feeds::bare(&message.plain());
    let Some((head, _)) = plain.split_once(':') else { return false };
    let to: String = head.rsplit(' ').next().unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    first(message).is_some_and(|c| c.eq_ignore_ascii_case("#ddcc99")) && !own.is_empty() && to.eq_ignore_ascii_case(own)
}

/// Short commands written out, as Wynntils' own aliases.
pub fn unalias(command: &str) -> Option<String> {
    let mut parts: Vec<&str> = command.split(' ').collect();
    let before = parts.clone();
    if parts[0] == "pf" {
        parts[0] = "partyfinder";
    }
    if ["guild", "gu", "guilds"].contains(&parts[0]) && parts.len() == 2 {
        parts[1] = match parts[1] {
            "a" => "attack",
            "m" | "man" => "manage",
            "t" | "terr" => "territory",
            other => other,
        };
    }
    (parts != before).then(|| parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_follows_the_offset() {
        assert_eq!(time_of_day(0, 0.0), "00:00");
        assert_eq!(time_of_day(0, -1.5), "22:30");
        assert_eq!(time_of_day(86_400 + 3660, 5.5), "06:31");
    }

    #[test]
    fn places_are_found_and_other_numbers_are_not() {
        let at = |text: &str| place(text).map(|(range, at)| (text[range].to_owned(), at));
        assert_eq!(at("go to [-1200, 40, 350] now"), Some(("-1200, 40, 350".into(), [-1200, 40, 350])));
        assert_eq!(at("[12 40 -350]"), Some(("12 40 -350".into(), [12, 40, -350])));
        assert_eq!(at("100, 60, -20"), Some(("100, 60, -20".into(), [100, 60, -20])));
        for not in ["1 2 3", "1,000,000 emeralds", "1,234,567", "3/5, 10, 20", "12, 9000, 4", "v1.2, 3, 4", "12, 40"] {
            assert_eq!(at(not), None, "{not}");
        }
    }

    #[test]
    fn a_line_keeps_its_words() {
        let mut line = Text::literal("").append(Text::literal("Me: at [1, 2, 3], ")).append(Text::literal("me and Me too"));
        let before = line.plain();
        assert!(link_places(&mut line) && mark_mentions(&mut line, "Me"));
        assert_eq!(line.plain(), before);
        fn yellow(text: &Text) -> usize {
            usize::from(text.style.color.as_deref() == Some("yellow")) + text.children.iter().map(yellow).sum::<usize>()
        }
        assert_eq!(yellow(&line), 2);
        assert!(!mark_mentions(&mut Text::literal("Me left the game."), "Me"));
        assert!(!mark_mentions(&mut Text::literal("Bob: Mean words"), "Me"));
    }

    #[test]
    fn only_the_servers_lines_become_notices() {
        assert_eq!(notice("Someone left the game."), Some("Someone left".into()));
        assert_eq!(notice("Someone has logged into server EU5 as a Mage"), Some("Someone joined EU5".into()));
        assert_eq!(notice("Bob: he left the game."), None);
        assert!(is_level_up("Bob is now level 20") && !is_level_up("Bob: he is now level 20"));
    }

    #[test]
    fn channels_and_direct_messages() {
        assert_eq!(Channel::named("p").and_then(|c| c.say("hi")).as_deref(), Some("/p hi"));
        assert_eq!(Channel::All.say("hi"), None);
        assert!(asks_for_words("Type the item name or type 'cancel' to cancel:"));
        let message = |to: &str| {
            let mut style = TextStyle::default();
            style.color = Some("#DDCC99".to_owned());
            Text::literal("").append(Text::literal(format!("\u{E000} Bob \u{E001} {to}: hi")).with_style(style))
        };
        assert!(is_direct(&message("Me"), "Me") && !is_direct(&message("Bob"), "Me"));
    }

    #[test]
    fn aliases_are_written_out_once() {
        assert_eq!(unalias("pf").as_deref(), Some("partyfinder"));
        assert_eq!(unalias("gu a").as_deref(), Some("gu attack"));
        for not in ["gu attack", "guild invite a", "party list"] {
            assert_eq!(unalias(not), None);
        }
    }
}
