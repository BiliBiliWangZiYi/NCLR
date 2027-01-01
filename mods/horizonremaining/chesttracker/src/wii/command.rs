//! `/whereis`: any number of criteria one after the other, then the search.
use super::criteria::{Criterion, SearchRequest};
use super::{net, server};
use crate::config::wii;
use crate::item;
use crate::util::{lit, tr, tr_with};
use mod_api::*;
use std::sync::RwLock;

/// Ids to complete and to check against: the registries as the server has them.
#[derive(Default)]
struct Ids {
    items: Vec<String>,
    tags: Vec<String>,
    fluids: Vec<String>,
    enchantments: Vec<String>,
    potions: Vec<String>,
}
static IDS: RwLock<Ids> = RwLock::new(Ids {
    items: Vec::new(),
    tags: Vec::new(),
    fluids: Vec::new(),
    enchantments: Vec::new(),
    potions: Vec::new(),
});

fn ids(h: &dyn Host, registry: &str) -> Vec<String> {
    h.registry_entries(registry).into_iter().flatten().map(|id| id.to_string()).collect()
}
pub fn server_started(h: &dyn Host) {
    let tags = item_tags(h);
    *IDS.write().unwrap_or_else(|e| e.into_inner()) = Ids {
        items: ids(h, "minecraft:item"),
        tags: tags.iter().map(ToString::to_string).collect(),
        fluids: ids(h, "minecraft:fluid"),
        enchantments: ids(h, "minecraft:enchantment"),
        potions: ids(h, "minecraft:potion"),
    };
}

/// Every item tag, by name.
fn item_tags(h: &dyn Host) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    out.extend(h.tags().item_tag_names().into_iter().flatten().map(|t| t.to_string()));
    out
}

/// The text of the chat line to one player.
pub fn tell(h: &mut dyn ServerHost, player: PlayerRef, line: Text) {
    if let Err(e) = player.tell(h, line) {
        log::debug!("message not sent: {e:?}");
    }
}

/// `register`: the first alias and its redirects.
pub fn commands() -> Vec<Command> {
    let all = wii().common.command_aliases.clone();
    all.iter().map(|a| Command::new(&format!("{a} <criteria:chesttracker:criteria>"))).collect()
}

const WORDS: [&str; 6] = ["item", "tag", "name", "fluid", "enchantment", "potion"];

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Item(String),
    Tag(String),
    Name(String),
    Fluid(String),
    Enchantment(String, Option<i32>),
    Potion(String),
}

/// One word or quoted phrase from `at`, and where the next one starts.
fn word(line: &str, at: usize) -> Option<(String, usize)> {
    let rest = &line[at..];
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let mut out = String::new();
        let mut chars = rest.char_indices().skip(1);
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => out.push(chars.next()?.1),
                c if c == quote => return Some((out, at + i + 1)),
                c => out.push(c),
            }
        }
        return None;
    }
    let end = rest.find(' ').unwrap_or(rest.len());
    Some((rest[..end].to_owned(), at + end))
}

fn full(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

fn unknown(id: &str, registry: &str) -> Text {
    tr_with("argument.resource.not_found", [lit(id), lit(registry)])
}

/// The whole line; a mistake answers with the game's own message.
fn parse(line: &str) -> Result<Vec<Part>, Text> {
    let ids = IDS.read().unwrap_or_else(|e| e.into_inner());
    let known = |all: &[String], id: String, registry: &str| {
        let id = full(&id);
        if all.is_empty() || all.contains(&id) { Ok(id) } else { Err(unknown(&id, registry)) }
    };
    let line = line.trim_end();
    let incomplete = || tr("command.unknown.command");
    let mut at = 0;
    let mut next = || {
        while line[at..].starts_with(' ') {
            at += 1;
        }
        let (w, end) = word(line, at)?;
        at = end;
        Some(w)
    };
    let mut out = Vec::new();
    while let Some(kind) = next() {
        if !WORDS.contains(&kind.as_str()) {
            return Err(tr("command.unknown.argument"));
        }
        let value = next().ok_or_else(incomplete)?;
        out.push(match kind.as_str() {
            "item" => Part::Item(known(&ids.items, value, "minecraft:item")?),
            "tag" => Part::Tag(full(&value)),
            "name" => Part::Name(value),
            "fluid" => Part::Fluid(known(&ids.fluids, value, "minecraft:fluid")?),
            "potion" => Part::Potion(known(&ids.potions, value, "minecraft:potion")?),
            _ => {
                let id = known(&ids.enchantments, value, "minecraft:enchantment")?;
                let level = next().ok_or_else(incomplete)?;
                let level = match level.as_str() {
                    "any" => None,
                    n => {
                        let n: i32 = n.parse().map_err(|_| tr_with("parsing.int.invalid", [lit(n)]))?;
                        if n < 0 {
                            return Err(tr_with("argument.integer.low", [lit("0"), lit(n.to_string())]));
                        }
                        Some(n)
                    }
                };
                Part::Enchantment(id, level)
            }
        });
    }
    if out.is_empty() { Err(incomplete()) } else { Ok(out) }
}

/// The argument of `/whereis`.
pub struct Criteria;

impl CommandArgumentType for Criteria {
    fn kind(&self) -> CommandArgumentKind {
        CommandArgumentKind::Greedy
    }
    fn parse(&self, input: &str) -> Result<String, CommandArgumentError> {
        parse(input).map(|_| input.to_owned()).map_err(CommandArgumentError::new)
    }
    fn suggest(&self, _sender: Option<&CommandSender>, prefix: &str) -> Vec<CommandSuggestion> {
        // The words before the one being typed say what it is.
        let start = prefix.rfind(' ').map_or(0, |i| i + 1);
        let typed = prefix[start..].to_lowercase();
        let mut before = Vec::new();
        let mut at = 0;
        while at < start {
            match word(prefix, at) {
                Some((w, end)) if end < start => {
                    before.push(w);
                    at = end + 1;
                }
                _ => return Vec::new(),
            }
        }
        let mut i = 0;
        while i < before.len() {
            let len = if before[i] == "enchantment" { 3 } else { 2 };
            if i + len > before.len() {
                break;
            }
            i += len;
        }
        let ids = IDS.read().unwrap_or_else(|e| e.into_inner());
        let of = |all: &[String]| {
            // `SharedSuggestionProvider.suggestResource`: the path alone matches too.
            let fits = |id: &&String| {
                let path = id.split_once(':').map_or(id.as_str(), |p| p.1);
                id.starts_with(&typed) || !typed.contains(':') && path.split(['_', '/']).enumerate().any(|(n, _)| {
                    let from = path.match_indices(['_', '/']).nth(n.wrapping_sub(1)).map_or(0, |m| m.0 + 1);
                    path[if n == 0 { 0 } else { from }..].starts_with(&typed)
                })
            };
            all.iter().filter(fits).cloned().collect::<Vec<_>>()
        };
        let words = |all: &[&str]| all.iter().filter(|w| w.starts_with(&typed)).map(|w| (*w).to_owned()).collect();
        let found: Vec<String> = match &before[i..] {
            [] => words(&WORDS),
            [_, _] => words(&["any"]),
            [kind] => match kind.as_str() {
                "item" => of(&ids.items),
                "tag" => of(&ids.tags),
                "fluid" => of(&ids.fluids),
                "enchantment" => of(&ids.enchantments),
                "potion" => of(&ids.potions),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        found.into_iter().map(|w| CommandSuggestion::new(w).replacing_from(start)).collect()
    }
}

/// Runs a `/whereis`; false for another command.
pub fn run(h: &mut dyn ServerHost, command: &CommandInvocation) -> bool {
    let Some(CommandArgumentValue::Custom { value, .. }) = command.argument("criteria") else { return false };
    let Some(player) = command.player() else { return true };
    let Ok(parts) = parse(value) else { return true };
    let mut request = SearchRequest::default();
    for part in parts {
        let host = &*h;
        let criterion = match part {
            Part::Item(id) => match item::key(host, &id) {
                Some(key) => Criterion::Item(key),
                None => continue,
            },
            Part::Tag(id) => Criterion::ItemTag(id),
            Part::Name(name) => Criterion::Name(Some(name)),
            Part::Fluid(id) => Criterion::Fluid(id),
            Part::Enchantment(id, level) => Criterion::Enchantment(id, level),
            Part::Potion(id) => Criterion::Potion(id),
        };
        request.accept(host, criterion);
    }
    let entities = server::supports_entity_ids(player.uuid());
    server::handle(h, net::WHEREIS_COMMAND_ID, &request, player, entities);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criteria_follow_each_other() {
        let line = "item stone name \"my box\" enchantment sharpness any enchantment minecraft:mending 1";
        assert_eq!(
            parse(line),
            Ok(vec![
                Part::Item("minecraft:stone".into()),
                Part::Name("my box".into()),
                Part::Enchantment("minecraft:sharpness".into(), None),
                Part::Enchantment("minecraft:mending".into(), Some(1)),
            ])
        );
        assert!(parse("").is_err() && parse("item").is_err() && parse("cheese stone").is_err());
        assert!(parse("enchantment sharpness -1").is_err());
        let texts = |p: &str| Criteria.suggest(None, p).into_iter().map(|s| s.text).collect::<Vec<_>>();
        assert_eq!(texts("item stone na"), ["name"]);
        assert_eq!(texts("enchantment sharpness a"), ["any"]);
        assert_eq!(texts("").len(), 6);
    }
}
