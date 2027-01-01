//! Where party and guild members are, and how the party is doing. Near ones are seen in the
//! world; the rest Wynncraft's public API tells to those they share it with.
use crate::json::Json;
use crate::paint::{GREY, WHITE};
use crate::rules::{ActionBar, Stat};
use mod_api::DrawContext;
use std::collections::HashMap;

pub const PLACES: &str = "/map/locations/player";
/// The API keeps an answer for 15 seconds.
pub const ASK_TICKS: u32 = 310;
pub const TROUBLE_TICKS: u32 = 1200;
/// More guild members than this don't fit the screen.
const GUILD_ROWS: usize = 6;

/// The colour of guild members, who get no arrow at the screen's edge: there can be many.
pub const GUILD: u32 = 0x55_FFFF;

#[derive(Clone, Debug, PartialEq)]
pub struct Mate {
    pub at: [f64; 3],
    pub name: String,
    pub guild: bool,
}

impl Mate {
    pub fn colour(&self) -> u32 {
        if self.guild { GUILD } else { 0xFF_FF55 }
    }
    pub fn away(&self, from: [f64; 3]) -> f64 {
        (0..3).map(|i| (self.at[i] - from[i]).powi(2)).sum::<f64>().sqrt()
    }
}

/// A party member as the sidebar shows them.
#[derive(Clone, Debug, PartialEq)]
pub struct Fellow {
    pub name: String,
    pub online: bool,
    /// Points, and which share of the bar is full, where the sidebar says.
    pub health: Option<(u32, f32)>,
    pub dead: bool,
}

impl Fellow {
    /// `§e- §4[§c||||10§8|2||||§4] §fName§7 [105]`, or `§e- §7Name` when offline.
    pub fn read(line: &str) -> Option<Self> {
        let line = line.replace(['À', '֎'], "");
        let (_, rest) = line.split_once("- ")?;
        let named = |text: &str| {
            let text = crate::quest::plain(text);
            let name = text.split(" [").next().unwrap_or_default().trim().to_owned();
            (!name.is_empty() && !name.contains(['[', ']', '|'])).then_some(name)
        };
        let Some((bar, after)) = rest.split_once('[').filter(|(before, _)| crate::quest::plain(before).is_empty()).and_then(|(_, rest)| rest.split_once(']')) else {
            return Some(Self { name: named(rest)?, online: false, health: None, dead: false });
        };
        let (mut full, mut all, mut digits, mut red) = (0_u32, 0_u32, String::new(), false);
        let mut chars = bar.chars();
        while let Some(c) = chars.next() {
            if c == '§' {
                red = chars.next() == Some('c');
                continue;
            }
            all += 1;
            full += u32::from(red);
            if c.is_ascii_digit() {
                digits.push(c);
            }
        }
        let points = digits.parse().ok()?;
        Some(Self { name: named(after)?, online: true, health: Some((points, full as f32 / all as f32)), dead: after.contains("§m") })
    }
}

/// The party and guild members the API shows on the player's own world.
pub fn places(json: &Json, own: &str) -> Vec<Mate> {
    // One address can have several players.
    let Some(me) = json.items().iter().find(|entry| entry.at(&["name"]).text() == Some(own)) else { return Vec::new() };
    let world = me.at(&["server"]).text();
    let mut found: Vec<Mate> = Vec::new();
    for (list, guild) in [("party", false), ("guild", true)] {
        for entry in me.at(&[list]).items() {
            let Some(name) = entry.at(&["name"]).text().filter(|name| *name != own) else { continue };
            let there = entry.at(&["server"]).text();
            // A party can hardly be apart, so only a guild has to be known to be here.
            let elsewhere = if guild { world.is_none() || there != world } else { world.is_some() && there.is_some() && there != world };
            let at = ["x", "y", "z"].map(|key| entry.at(&[key]).number());
            if let ([Some(x), Some(y), Some(z)], false) = (at, elsewhere || found.iter().any(|mate| mate.name == name)) {
                found.push(Mate { at: [x + 0.5, y, z + 0.5], name: name.to_owned(), guild });
            }
        }
    }
    found
}

/// Those seen in the world stand where they are seen, the rest where they were last told to be.
pub fn joined(near: &[([f64; 3], String)], told: &[Mate], party: &[String]) -> Vec<Mate> {
    let guild = |name: &String| told.iter().any(|mate| mate.guild && mate.name == *name);
    let is_party = |name: &String| party.contains(name) || told.iter().any(|mate| !mate.guild && mate.name == *name);
    let mut all: Vec<Mate> = near
        .iter()
        .filter(|(_, name)| is_party(name) || guild(name))
        .map(|(at, name)| Mate { at: *at, name: name.clone(), guild: !is_party(name) })
        .collect();
    for mate in told {
        if all.iter().all(|seen| seen.name != mate.name) {
            all.push(Mate { guild: !is_party(&mate.name), ..mate.clone() });
        }
    }
    all
}

/// The rows at the left. Answers where they end.
pub fn draw_rows(draw: &mut dyn DrawContext, mut y: f32, fellows: &[Fellow], mates: &[Mate], own: &str, bar: &ActionBar, told: &HashMap<String, Stat>, at: [f64; 3]) -> f32 {
    const WIDE: f32 = 102.0;
    let away = |name: &str| mates.iter().find(|mate| mate.name == name).map(|mate| format!("{:.0}m", mate.away(at)));
    let title = |draw: &mut dyn DrawContext, y: f32, name: &str, colour: u32, right: Option<String>| {
        draw.text(name, [4.0, y], colour, true);
        if let Some(right) = right {
            draw.text(&right, [(4.0 + WIDE - draw.text_width(&right)).max(8.0 + draw.text_width(name)), y], GREY, true);
        }
    };
    for fellow in fellows {
        let mine = fellow.name == own;
        let colour = if fellow.dead || !fellow.online { GREY } else if mine { WHITE } else { 0xFFFF_FF55 };
        title(draw, y, &fellow.name, colour, if fellow.dead { Some("dead".to_owned()) } else { away(&fellow.name) });
        y += 10.0;
        if let Some(health) = bar.health.filter(|_| mine) {
            crate::stat_bar(draw, y, health, 0xFFD8_3A3A);
            y += 13.0;
        } else if let Some((points, share)) = fellow.health {
            crate::share_bar(draw, y, &points.to_string(), share, 0xFFD8_3A3A);
            y += 13.0;
        }
        if let Some(mana) = if mine { bar.mana } else { told.get(&fellow.name).copied() } {
            crate::stat_bar(draw, y, mana, 0xFF2F_9FE0);
            y += 13.0;
        }
        y += 2.0;
    }
    let mut guild: Vec<&Mate> = mates.iter().filter(|mate| mate.guild).collect();
    guild.sort_by(|a, b| a.away(at).total_cmp(&b.away(at)));
    if !guild.is_empty() {
        title(draw, y, &format!("Guild ({})", guild.len()), 0xFF55_FFFF, None);
        y += 10.0;
    }
    for mate in guild.iter().take(GUILD_ROWS) {
        title(draw, y, &mate.name, WHITE, Some(format!("{:.0}m", mate.away(at))));
        y += 10.0;
    }
    y
}

/// The party by its sidebar part, or only by name where there is none.
pub fn fellows(shown: Option<Vec<Fellow>>, members: &[String]) -> Vec<Fellow> {
    let all = shown.unwrap_or_else(|| members.iter().map(|name| Fellow { name: name.clone(), online: true, health: None, dead: false }).collect());
    if all.len() > 1 { all } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_lines_tell_health() {
        let half = Fellow::read("§e- §4[§c|||10§8|2||||§4] §fSome_One§7 [105]").unwrap();
        assert_eq!((half.name.as_str(), half.health, half.dead), ("Some_One", Some((102, 5.0 / 11.0)), false));
        assert!(Fellow::read("§e- §4[§8||||0||||§4] §7§mSome_One§r§7 [9]").unwrap().dead);
        assert_eq!(Fellow::read("§e- §7Gone_One").unwrap().online, false);
        assert_eq!(Fellow::read("§7Talk to someone"), None);
    }

    #[test]
    fn members_on_this_world_have_a_place() {
        let one = |name: &str, server: &str, x: i32| format!(r#"{{"name":"{name}","server":{server},"x":{x},"y":64,"z":-5}}"#);
        let text = format!(
            r#"[{{"name":"Me","server":"WC1","x":0,"y":0,"z":0,"friends":[],"party":[{},{}],"guild":[{},{},{}]}}]"#,
            one("Me", "\"WC1\"", 0), one("Pal", "null", 7), one("Pal", "\"WC1\"", 7), one("Kin", "\"WC1\"", 9), one("Far", "\"WC2\"", 9)
        );
        let told = places(&Json::parse(&text).unwrap(), "Me");
        assert_eq!(told.iter().map(|m| (m.name.as_str(), m.guild)).collect::<Vec<_>>(), [("Pal", false), ("Kin", true)]);
        assert!(places(&Json::parse(&text).unwrap(), "Other").is_empty());

        let near = [([1.0, 2.0, 3.0], "Pal".to_owned()), ([4.0; 3], "Stranger".to_owned())];
        let all = joined(&near, &told, &[]);
        assert_eq!((all.len(), all[0].at, all[1].at[0]), (2, [1.0, 2.0, 3.0], 9.5));
    }
}
