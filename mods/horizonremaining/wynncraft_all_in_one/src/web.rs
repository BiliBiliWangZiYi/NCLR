//! Looks up players, guilds, loot pools and rankings from Wynncraft's public API, only when asked.
//! After WynnExtras' profile viewer, guild viewer, loot pools and item weights (GPL-3.0).
use crate::compat::ClientCompat as _;
use crate::feeds::short;
use crate::json::Json;
use crate::menu::Form;
use crate::paint::{GOLD, GREY, WHITE};
use mod_api::{HttpFailure, HttpOutcome, HttpRefusal};
use mod_api::{ClientHost, DrawContext};
use std::collections::HashMap;
use std::sync::OnceLock;

const API: &str = "https://api.wynncraft.com/v3";
const WEIGHTS_FROM: &str = "https://api.wynnpool.com/item/weight/all";
const BOARDS: [&str; 34] = [
    "guildLevel", "guildTerritories", "guildWars", "guildTotalRaids", "totalGlobalLevel", "combatGlobalLevel", "professionsGlobalLevel",
    "totalSoloLevel", "combatSoloLevel", "professionsSoloLevel", "playerContent", "globalPlayerContent", "warsCompletion", "miningLevel",
    "woodcuttingLevel", "farmingLevel", "fishingLevel", "alchemismLevel", "armouringLevel", "cookingLevel", "jewelingLevel", "scribingLevel",
    "tailoringLevel", "weaponsmithingLevel", "woodworkingLevel", "grootslangCompletion", "orphionCompletion", "colossusCompletion",
    "namelessCompletion", "frumaCompletion", "ironmanContent", "hardcoreContent", "craftsmanContent", "huntedContent",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Player(String),
    Guild(String),
    Loot,
    /// What the player typed; no known board gives the list of them.
    Board(String),
}

type Row = (String, String);

#[derive(Debug, Default, PartialEq)]
struct Part {
    title: String,
    rows: Vec<Row>,
}

#[derive(Default)]
struct Page {
    title: String,
    parts: Vec<Part>,
}

/// An item's stats with what each counts, by item name.
type Weights = HashMap<String, Vec<(String, bool, f32)>>;
static WEIGHTS: OnceLock<Weights> = OnceLock::new();

#[derive(Default)]
pub struct Web {
    pub form: Option<Form>,
    page: Page,
    waiting: Option<(u64, Ask)>,
    trouble: String,
    asked: u64,
    weights: Option<u64>,
}

/// `text` as a part of a URL.
pub fn escaped(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn board(typed: &str) -> Option<&'static str> {
    let wanted: String = typed.to_lowercase().split_whitespace().collect();
    let names = || BOARDS.iter().copied();
    names().find(|name| name.to_lowercase() == wanted).or_else(|| names().find(|name| !wanted.is_empty() && name.to_lowercase().contains(&wanted)))
}

impl Ask {
    /// None when it can be answered without asking anyone.
    fn url(&self) -> Option<String> {
        Some(match self {
            Ask::Player(name) => format!("{API}/player/{}?fullResult", escaped(name)),
            // Prefixes are three or four letters; a name that short is found the same way.
            Ask::Guild(name) if name.len() <= 4 => format!("{API}/guild/prefix/{}?identifier=username", escaped(name)),
            Ask::Guild(name) => format!("{API}/guild/{}?identifier=username", escaped(name)),
            Ask::Loot => format!("{API}/map/loot-pools?level=120"),
            Ask::Board(typed) => format!("{API}/leaderboards/{}?resultLimit=100", board(typed)?),
        })
    }

    /// Where a question asked in chat goes.
    pub fn path(&self) -> Option<String> {
        self.url()
    }

    /// The answer in one line: when a player was last seen, or who of a guild is online.
    pub fn told(&self, json: &Json) -> String {
        if let Ask::Guild(_) = self {
            let ranks = json.at(&["members"]).entries().iter().flat_map(|(_, list)| list.entries());
            let online: Vec<String> = ranks.filter_map(|(name, m)| Some(format!("{name} ({})", m.at(&["server"]).text()?))).collect();
            let names = if online.is_empty() { "nobody".to_owned() } else { online.join(", ") };
            return format!("{} online: {names}", shown(json.at(&["name"])));
        }
        let name = shown(json.at(&["username"]));
        match json.at(&["server"]).text() {
            Some(server) => format!("{name} is online on {server}"),
            None => {
                let ago = json.at(&["lastJoin"]).text().and_then(crate::owners::seconds).map(|at| crate::owners::span(crate::chat::unix().saturating_sub(at)));
                format!("{name} was last seen {} ago", ago.unwrap_or_else(|| "an unknown time".to_owned()))
            }
        }
    }

    fn read(&self, json: &Json) -> Page {
        match self {
            Ask::Player(_) => player(json),
            Ask::Guild(_) => guild(json),
            Ask::Loot => loot(json),
            Ask::Board(typed) => ranking(board(typed).unwrap_or(""), json),
        }
    }
}

/// `mobsKilled` as `Mobs killed`.
fn worded(key: &str) -> String {
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else {
            if c.is_ascii_uppercase() {
                out.push(' ');
            }
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

fn shown(json: &Json) -> String {
    match json {
        Json::Number(n) if n.fract() == 0.0 => short(*n),
        Json::Number(n) => format!("{n:.1}"),
        Json::Text(text) => text.clone(),
        Json::Bool(yes) => if *yes { "yes" } else { "no" }.to_owned(),
        _ => "-".to_owned(),
    }
}

/// The day of `2026-12-25T12:53:22Z`.
fn day(json: &Json) -> String {
    json.text().and_then(|text| text.get(..10)).unwrap_or("-").to_owned()
}

/// Every plain number of an object, then the totals of the objects in it.
fn numbers(json: &Json) -> Vec<Row> {
    let plain = json.entries().iter().filter(|(_, v)| v.number().is_some()).map(|(k, v)| (worded(k), shown(v)));
    let totals = json.entries().iter().filter_map(|(k, v)| Some((worded(k), shown(v.at(&["total"]).number().map(|_| v.at(&["total"]))?))));
    plain.chain(totals).collect()
}

/// A list by name, the largest first.
fn counts(title: &str, json: &Json) -> Option<Part> {
    let mut list: Vec<_> = json.entries().iter().filter(|(_, v)| v.number().is_some_and(|n| n > 0.0)).collect();
    list.sort_by(|a, b| b.1.number().partial_cmp(&a.1.number()).unwrap_or(std::cmp::Ordering::Equal));
    let rows: Vec<Row> = list.into_iter().map(|(k, v)| (k.clone(), shown(v))).collect();
    (!rows.is_empty()).then(|| Part { title: title.to_owned(), rows })
}

fn player(json: &Json) -> Page {
    let guild = json.at(&["guild"]);
    let place = match json.at(&["server"]).text() {
        Some(server) => format!("online on {server}"),
        None => format!("last seen {}", day(json.at(&["lastJoin"]))),
    };
    let mut about = vec![
        ("Rank".to_owned(), json.at(&["supportRank"]).text().map_or_else(|| shown(json.at(&["rank"])), worded)),
        ("Joined".to_owned(), day(json.at(&["firstJoin"]))),
        ("Hours played".to_owned(), shown(json.at(&["playtime"]))),
    ];
    if let Some(name) = guild.at(&["name"]).text() {
        about.push(("Guild".to_owned(), format!("{name} [{}]", shown(guild.at(&["prefix"])))));
        about.push(("Guild rank".to_owned(), worded(&shown(guild.at(&["rank"])).to_lowercase())));
    }
    let all = json.at(&["globalData"]);
    let mut parts = vec![Part { title: place, rows: about }, Part { title: "All characters".to_owned(), rows: numbers(all) }];
    parts.extend(counts("Raids", all.at(&["raids", "list"])));
    parts.extend(counts("Guild raids", all.at(&["guildRaids", "list"])));
    parts.extend(counts("Dungeons", all.at(&["dungeons", "list"])));
    parts.extend(Some(Part { title: "Rankings".to_owned(), rows: json.at(&["ranking"]).entries().iter().map(|(k, v)| (worded(k), format!("#{}", v.number().unwrap_or(0.0)))).collect() }).filter(|p| !p.rows.is_empty()));
    let mut characters: Vec<&Json> = json.at(&["characters"]).entries().iter().map(|(_, c)| c).collect();
    characters.sort_by_key(|c| std::cmp::Reverse(c.at(&["totalLevel"]).number().unwrap_or(0.0) as i64));
    for character in characters {
        let kind = character.at(&["reskin"]).text().or(character.at(&["type"]).text()).unwrap_or("?").to_lowercase();
        let mut rows = vec![
            ("Total level".to_owned(), shown(character.at(&["totalLevel"]))),
            ("Hours played".to_owned(), shown(character.at(&["playtime"]))),
            ("Quests".to_owned(), character.at(&["quests"]).items().len().to_string()),
        ];
        let modes: Vec<String> = character.at(&["gamemode"]).items().iter().filter_map(Json::text).map(|m| m.replace('_', " ").to_lowercase()).collect();
        if !modes.is_empty() {
            rows.push(("Modes".to_owned(), modes.join(", ")));
        }
        let points: Vec<String> = character.at(&["skillPoints"]).entries().iter().map(|(k, v)| format!("{} {}", k[..k.len().min(3)].to_owned(), shown(v))).collect();
        if !points.is_empty() {
            rows.push(("Skills".to_owned(), points.join(" ")));
        }
        for (name, work) in character.at(&["professions"]).entries() {
            if work.at(&["level"]).number().is_some_and(|level| level > 1.0) {
                rows.push((worded(name), format!("{} ({}%)", shown(work.at(&["level"])), shown(work.at(&["xpPercent"])))));
            }
        }
        let title = format!("{} {} ({}%)", worded(&kind), shown(character.at(&["level"])), shown(character.at(&["xpPercent"])));
        parts.push(Part { title, rows });
    }
    Page { title: shown(json.at(&["username"])), parts }
}

fn guild(json: &Json) -> Page {
    let members = json.at(&["members"]);
    let mut about = vec![
        ("Level".to_owned(), format!("{} ({}%)", shown(json.at(&["level"])), shown(json.at(&["xpPercent"])))),
        ("Created".to_owned(), day(json.at(&["created"]))),
        ("Members".to_owned(), shown(members.at(&["total"]))),
    ];
    about.extend(["online", "territories", "wars", "raids"].map(|key| (worded(key), shown(json.at(&[key])))));
    let mut parts = vec![Part { title: "Guild".to_owned(), rows: about }];
    let ranks: Vec<_> = members.entries().iter().filter(|(_, v)| !v.entries().is_empty()).collect();
    let online = ranks.iter().flat_map(|(_, list)| list.entries()).filter_map(|(name, m)| Some((name.clone(), m.at(&["server"]).text()?.to_owned())));
    parts.push(Part { title: "Online".to_owned(), rows: online.collect() });
    let seasons: Vec<Row> = json.at(&["seasonRanks"]).entries().iter().rev().take(8).map(|(k, v)| (format!("Season {k}"), shown(v.at(&["rating"])))).collect();
    parts.push(Part { title: "Season rating".to_owned(), rows: seasons });
    for (rank, list) in ranks {
        let mut given: Vec<_> = list.entries().iter().map(|(name, m)| (name.clone(), m.at(&["contributed"]).number().unwrap_or(0.0))).collect();
        given.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        parts.push(Part { title: format!("{}, XP given", worded(rank)), rows: given.into_iter().map(|(name, xp)| (name, short(xp))).collect() });
    }
    parts.retain(|part| !part.rows.is_empty());
    Page { title: format!("{} [{}]", shown(json.at(&["name"])), shown(json.at(&["prefix"]))), parts }
}

/// The best rewards of each camp and raid.
fn loot(json: &Json) -> Page {
    const TIERS: [&str; 2] = ["MYTHIC", "FABLED"];
    let parts = json.items().iter().map(|pool| {
        let rewards = pool.at(&["rewards"]).items();
        let rows = TIERS.iter().flat_map(|tier| {
            rewards.iter().filter(move |r| r.at(&["tier"]).text() == Some(tier)).map(|r| {
                let shiny = if r.at(&["shiny"]) == &Json::Bool(true) { "shiny " } else { "" };
                (shown(r.at(&["name"])), format!("{shiny}{}", tier.to_lowercase()))
            })
        });
        Part { title: shown(pool.at(&["name"])), rows: rows.collect() }
    });
    Page { title: "Loot pools: mythic and fabled".to_owned(), parts: parts.filter(|part| !part.rows.is_empty()).collect() }
}

fn ranking(name: &str, json: &Json) -> Page {
    let score = |entry: &Json| ["score", "level", "territories", "wars"].iter().map(|key| entry.at(&[key])).find(|v| v.number().is_some()).map_or("-".to_owned(), shown);
    let score = |entry: &Json| match name {
        "guildWars" => shown(entry.at(&["wars"])),
        "guildTerritories" => shown(entry.at(&["territories"])),
        _ => score(entry),
    };
    let mut rows: Vec<(u32, Row)> = json
        .entries()
        .iter()
        .filter_map(|(place, entry)| {
            let who = entry.at(&["name"]).text()?;
            let who = if who == "redacted" { "(hidden)" } else { who };
            let tag = entry.at(&["prefix"]).text().map_or(String::new(), |prefix| format!(" [{prefix}]"));
            Some((place.parse().ok()?, (format!("{place}. {who}{tag}"), score(entry))))
        })
        .collect();
    rows.sort_by_key(|(place, _)| *place);
    let rows: Vec<Row> = rows.into_iter().map(|(_, row)| row).collect();
    let parts = rows.chunks(25).map(|chunk| Part { title: format!("From {}", chunk[0].0.split('.').next().unwrap_or("")), rows: chunk.to_vec() });
    Page { title: worded(name), parts: parts.collect() }
}

/// Weights per item, with stats named as in the item table.
fn weights(json: &Json) -> Weights {
    let mut all = Weights::new();
    for entry in json.items() {
        let Some(name) = entry.at(&["item_name"]).text() else { continue };
        let main = entry.at(&["weight_name"]).text() == Some("Main");
        if !main && all.contains_key(name) {
            continue;
        }
        let stats = entry.at(&["identifications"]).entries();
        let stats = stats.iter().filter_map(|(key, weight)| {
            let raw = key.starts_with("raw") || key.ends_with("Raw");
            Some((crate::items::api_label(key), raw, weight.number()? as f32))
        });
        all.insert(name.to_owned(), stats.collect());
    }
    all
}

/// An item's rolls, each stat counted as Wynnpool weighs it.
pub fn weighted(name: &str, lines: &[String]) -> Option<Vec<crate::items::Share>> {
    let weights = WEIGHTS.get()?.get(&crate::items::clean(name))?;
    crate::items::shares(name, lines, weights).filter(|shares| !shares.is_empty())
}

/// The answer as JSON, or what to tell the player.
pub fn parsed(outcome: &HttpOutcome) -> Result<Json, &'static str> {
    match outcome {
        HttpOutcome::Response { status: 200, body, .. } => Json::parse(&String::from_utf8_lossy(body)).ok_or("The answer could not be read"),
        HttpOutcome::Response { status: 403, .. } => Err("This player keeps that hidden"),
        HttpOutcome::Response { status: 404, .. } => Err("Nothing found under that name"),
        HttpOutcome::Response { status: 300, .. } => Err("More than one player has had that name"),
        HttpOutcome::Response { status: 429, .. } => Err("Wynncraft asks to wait a minute"),
        HttpOutcome::Failed(HttpFailure::Timeout) => Err("No answer in time"),
        _ => Err("Wynncraft did not answer"),
    }
}

impl Web {
    pub fn ask(&mut self, host: &mut dyn ClientHost, ask: Ask) {
        self.trouble.clear();
        let Some(url) = ask.url() else {
            self.waiting = None;
            let rows = |list: &[&str]| list.iter().map(|name| (worded(name), String::new())).collect();
            let parts = BOARDS.chunks(12).map(|list| Part { title: "Type one of these".to_owned(), rows: rows(list) });
            self.page = Page { title: "Rankings".to_owned(), parts: parts.collect() };
            return;
        };
        self.asked += 1;
        match host.http_get(&url, self.asked) {
            Ok(_) => self.waiting = Some((self.asked, ask)),
            Err(refusal) => {
                self.waiting = None;
                self.trouble = match refusal {
                    HttpRefusal::TooMany => "Too many questions at once, try again in a moment",
                    HttpRefusal::NotPermitted => "This build of the mod has no network access: the native one is needed",
                    _ => "The question could not be sent",
                }
                .to_owned();
            }
        }
    }

    /// Asks for the item weights, once a session.
    pub fn want_weights(&mut self, host: &mut dyn ClientHost) {
        if self.weights.is_none() && WEIGHTS.get().is_none() {
            self.asked += 1;
            self.weights = Some(self.asked);
            let _ = host.http_get(WEIGHTS_FROM, self.asked);
        }
    }

    /// Asks for something another part of the mod reads itself. Gives the token of its answer.
    pub fn send(&mut self, host: &mut dyn ClientHost, path: &str) -> Option<u64> {
        self.fetch(host, &format!("{API}{path}"))
    }

    pub fn fetch(&mut self, host: &mut dyn ClientHost, url: &str) -> Option<u64> {
        self.asked += 1;
        host.http_get(url, self.asked).ok().map(|_| self.asked)
    }

    pub fn answer(&mut self, token: u64, outcome: &HttpOutcome) {
        let parsed = parsed(outcome);
        if self.weights == Some(token) {
            if let Ok(json) = parsed {
                let _ = WEIGHTS.set(weights(&json));
            }
            return;
        }
        let Some((_, ask)) = self.waiting.take_if(|(waited, _)| *waited == token) else { return };
        match parsed {
            Ok(json) => self.page = ask.read(&json),
            Err(why) => {
                self.page = Page::default();
                self.trouble = why.to_owned();
            }
        }
    }

    pub fn typed(&self) -> String {
        self.form.as_ref().map_or(String::new(), |form| form.value(0).trim().to_owned())
    }

    /// Draws the page below `body`'s top. Gives how far it can scroll.
    pub fn draw(&self, draw: &mut dyn DrawContext, body: [f32; 4], scroll: f32) -> f32 {
        const LINE: f32 = 10.0;
        const GAP: f32 = 8.0;
        const LEAST: f32 = 170.0;
        let [x, y, width, height] = body;
        let status = if self.waiting.is_some() {
            "Asking Wynncraft..."
        } else if !self.trouble.is_empty() {
            &self.trouble
        } else if self.page.parts.is_empty() {
            "Type a player, guild or ranking above. Commands: /pv, /gv, /lootpools, /rankings"
        } else {
            &self.page.title
        };
        draw.text(status, [x + 2.0, y], if self.trouble.is_empty() { GOLD } else { 0xFFFF_7070 }, true);
        let view = [x, y + 13.0, width, height - 13.0];
        let across = ((width / LEAST) as usize).max(1);
        let wide = width / across as f32;
        let mut tops = vec![0.0_f32; across];
        // Each part goes under the shortest column so far.
        let places: Vec<(usize, f32)> = self
            .page
            .parts
            .iter()
            .map(|part| {
                let column = (0..across).min_by(|a, b| tops[*a].total_cmp(&tops[*b])).unwrap_or(0);
                let top = tops[column];
                tops[column] += (part.rows.len() + 1) as f32 * LINE + GAP + 6.0;
                (column, top)
            })
            .collect();
        let most = (tops.iter().copied().fold(0.0, f32::max) - view[3]).max(0.0);
        let scroll = scroll.min(most);
        let _ = draw.push_clip(view);
        for (part, (column, top)) in self.page.parts.iter().zip(places) {
            let left = x + column as f32 * wide;
            let top = view[1] + top - scroll;
            let tall = (part.rows.len() + 1) as f32 * LINE + 6.0;
            if top > view[1] + view[3] || top + tall < view[1] {
                continue;
            }
            draw.fill([left, top, wide - GAP, tall], 0xC010_1218);
            draw.text(&part.title, [left + 4.0, top + 3.0], GOLD, true);
            for (i, (name, value)) in part.rows.iter().enumerate() {
                let line = top + 4.0 + (i + 1) as f32 * LINE;
                if line + LINE < view[1] || line > view[1] + view[3] {
                    continue;
                }
                draw.text(name, [left + 4.0, line], GREY, true);
                let colour = match value.rsplit(' ').next() {
                    Some("mythic") => 0xFFC0_60F0,
                    Some("fabled") => 0xFFFF_6060,
                    _ => WHITE,
                };
                draw.text(value, [left + wide - GAP - 4.0 - draw.text_width(value), line], colour, true);
            }
        }
        let _ = draw.pop_clip();
        most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_go_to_the_right_place() {
        assert_eq!(Ask::Player("a/../b".into()).url().unwrap(), format!("{API}/player/a%2F..%2Fb?fullResult"));
        assert!(Ask::Guild("ANO".into()).url().unwrap().contains("/guild/prefix/ANO"));
        assert!(Ask::Guild("Titans Valor".into()).url().unwrap().contains("/guild/Titans%20Valor?"));
        assert_eq!((board("mining"), board("Guild Wars"), board(""), board("nonsense")), (Some("miningLevel"), Some("guildWars"), None, None));
    }

    #[test]
    fn a_player_becomes_a_page() {
        let json = Json::parse(
            r#"{"username":"Some_One","server":null,"lastJoin":"2026-12-25T12:53:22Z","rank":"Player","guild":null,
            "globalData":{"wars":6,"raids":{"total":2,"list":{"The Nameless Anomaly":2,"Other":0}}},
            "characters":{"x":{"type":"MAGE","reskin":null,"level":50,"xpPercent":3,"totalLevel":70,"quests":["a","b"],"professions":{"mining":{"level":20,"xpPercent":5}}}}}"#,
        )
        .unwrap();
        let page = player(&json);
        assert_eq!((page.title.as_str(), page.parts[0].title.as_str()), ("Some_One", "last seen 2026-12-25"));
        assert_eq!(page.parts[1].rows, [("Wars".to_owned(), "6".to_owned()), ("Raids".to_owned(), "2".to_owned())]);
        assert_eq!(page.parts[2].rows.len(), 1);
        assert_eq!(page.parts[3].title, "Mage 50 (3%)");
        assert!(page.parts[3].rows.contains(&("Mining".to_owned(), "20 (5%)".to_owned())));
    }

    #[test]
    fn a_late_answer_does_not_replace_a_newer_one() {
        let mut web = Web { waiting: Some((2, Ask::Loot)), asked: 2, ..Web::default() };
        web.answer(1, &HttpOutcome::Failed(HttpFailure::Timeout));
        assert!(web.waiting.is_some() && web.trouble.is_empty());
        web.answer(2, &HttpOutcome::Failed(HttpFailure::Timeout));
        assert!(web.waiting.is_none() && !web.trouble.is_empty());
    }
}
