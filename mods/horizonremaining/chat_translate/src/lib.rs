//! Chat Translate for Horizon — local chat translation through an
//! OpenAI-compatible API.
//!
//! * `/translate <message>` is a client command. It translates the message
//!   into the configured send language (English by default) and sends it as
//!   ordinary chat, so it works on any server.
//! * Incoming chat is translated into the configured read language (the
//!   interface language by default). The original is shown by default.
//! * The API URL and key come from `OPENAI_BASE_URL` (or `OPENAI_API_BASE`)
//!   and `OPENAI_API_KEY`; the default URL is Ollama's OpenAI-compatible
//!   endpoint. No config file is used.
//! * Requests run on a worker thread; the client tick only collects results.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use mod_api::text::TextContent;
use mod_api::*;

mod glossary;
mod http;
mod lang;

const MAX_CHAT_CHARS: usize = 1000;
const FOLDED_ORIGINAL_UNITS: usize = 56;
const CONTEXT_MESSAGES: usize = 4;
const ACTIVE_WINDOW_MESSAGES: usize = 8;
const CONTEXT_TTL_SECS: u64 = 600;
const CONTEXT_MESSAGE_CHARS: usize = 200;
// Model IDs discovered from OpenAI-compatible /models endpoints at startup.
// Static `lang::MODELS` entries come first, so existing saved selections keep
// their meaning; discovered IDs are appended starting at lang::MODELS.len().
static DISCOVERED_MODELS: OnceLock<Vec<String>> = OnceLock::new();
static UI_NAMES: OnceLock<Mutex<UiNames>> = OnceLock::new();
static PLAYER_NAMES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
const SCAN_PORTS: &[u16] = &[
    11434, // Ollama
    11435, // alternate Ollama / local gateway
    3425,  // Magpie local gateway
    15721, // CC Switch local routing service
    1234,  // LM Studio
    8000,  // vLLM / common OpenAI-compatible server
    8080,  // common reverse proxy
];
const MAX_DISCOVERED_MODELS: usize = 40;

#[derive(Clone)]
struct ContextEntry {
    sender: String,
    message: String,
    at: Instant,
}

#[derive(Clone, Default)]
struct ContextSnapshot {
    recent: Vec<(String, String)>,
    active_ids: Vec<String>,
}

#[derive(Clone, Debug)]
struct UiLanguageName {
    mc: &'static str,
    tg: &'static str,
    label: String,
    target: String,
}

#[derive(Default)]
struct UiNames {
    code: String,
    entries: Vec<UiLanguageName>,
}

impl ContextSnapshot {
    fn is_empty(&self) -> bool {
        self.recent.is_empty() && self.active_ids.is_empty()
    }
}

fn history() -> &'static Mutex<VecDeque<ContextEntry>> {
    static HISTORY: OnceLock<Mutex<VecDeque<ContextEntry>>> = OnceLock::new();
    HISTORY.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn prune_history(history: &mut VecDeque<ContextEntry>) {
    let ttl = Duration::from_secs(CONTEXT_TTL_SECS);
    history.retain(|entry| entry.at.elapsed() <= ttl);
}

/// Extract the sender name from a decorated chat line (for example
/// `2Lost4Minecraft » 2 keys`, `<Alex> hello` or `[VIP] Notch: hi`) by taking
/// the token right before the translated message body.
fn extract_sender(plain: &str, source: &str) -> Option<String> {
    let before_source = plain.rsplit_once(source)?.0.trim_end();
    let prefix = before_source.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '»' | '>' | ':' | '-' | '|' | '→')
    });
    let token = prefix.split_whitespace().last()?;
    let name = token.trim_matches(|c: char| {
        matches!(
            c,
            '<' | '>' | '[' | ']' | '(' | ')' | '«' | '»' | '"' | '\'' | ':' | ','
        )
    });
    if name.is_empty()
        || name.chars().count() > 32
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return None;
    }
    Some(name.to_owned())
}

fn record_history(sender: &str, message: &str) {
    let mut history = history().lock().unwrap();
    prune_history(&mut history);
    if let Some(last) = history.back()
        && last.sender == sender
        && last.message == message
    {
        return;
    }
    history.push_back(ContextEntry {
        sender: sender.to_owned(),
        message: message.to_owned(),
        at: Instant::now(),
    });
    while history.len() > ACTIVE_WINDOW_MESSAGES {
        history.pop_front();
    }
}

fn snapshot_from(
    history: &VecDeque<ContextEntry>,
    current_sender: Option<&str>,
) -> ContextSnapshot {
    let recent: Vec<(String, String)> = history
        .iter()
        .rev()
        .take(CONTEXT_MESSAGES)
        .rev()
        .map(|entry| (entry.sender.clone(), entry.message.clone()))
        .collect();
    let mut active_ids: Vec<String> = Vec::new();
    for entry in history.iter().rev() {
        if !active_ids.contains(&entry.sender) {
            active_ids.push(entry.sender.clone());
        }
    }
    if let Some(sender) = current_sender
        && !active_ids.iter().any(|id| id == sender)
    {
        active_ids.insert(0, sender.to_owned());
    }
    ContextSnapshot { recent, active_ids }
}

fn snapshot_context(current_sender: Option<&str>) -> ContextSnapshot {
    let mut history = history().lock().unwrap();
    prune_history(&mut history);
    snapshot_from(&history, current_sender)
}

fn private_history() -> &'static Mutex<HashMap<String, VecDeque<ContextEntry>>> {
    static HISTORY: OnceLock<Mutex<HashMap<String, VecDeque<ContextEntry>>>> = OnceLock::new();
    HISTORY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prune_private_history(map: &mut HashMap<String, VecDeque<ContextEntry>>) {
    for entries in map.values_mut() {
        prune_history(entries);
    }
    map.retain(|_, entries| !entries.is_empty());
}

fn record_private_history(peer: &str, sender: &str, message: &str) {
    let mut map = private_history().lock().unwrap();
    prune_private_history(&mut map);
    let entries = map.entry(peer.to_owned()).or_default();
    if let Some(last) = entries.back()
        && last.sender == sender
        && last.message == message
    {
        return;
    }
    entries.push_back(ContextEntry {
        sender: sender.to_owned(),
        message: message.to_owned(),
        at: Instant::now(),
    });
    while entries.len() > ACTIVE_WINDOW_MESSAGES {
        entries.pop_front();
    }
}

fn snapshot_private_context(peer: &str, current_sender: Option<&str>) -> ContextSnapshot {
    let mut map = private_history().lock().unwrap();
    prune_private_history(&mut map);
    let empty = VecDeque::new();
    let entries = map.get(peer).unwrap_or(&empty);
    snapshot_from(entries, current_sender)
}

fn ui_names() -> &'static Mutex<UiNames> {
    UI_NAMES.get_or_init(|| Mutex::new(UiNames::default()))
}

fn player_names() -> &'static Mutex<Vec<String>> {
    PLAYER_NAMES.get_or_init(|| Mutex::new(Vec::new()))
}

fn refresh_ui_names(host: &dyn ClientHost) {
    let code = host.client_session().client_language().unwrap_or_default();
    let mut cache = ui_names().lock().unwrap();
    if cache.code == code && !cache.entries.is_empty() {
        return;
    }
    let mut targets: HashMap<&'static str, String> = HashMap::new();
    for language in lang::LANGUAGES {
        targets.entry(language.tg).or_insert_with(|| {
            let key = format!(
                "chat_translate.target.{}",
                language.tg.to_ascii_lowercase().replace('-', "_")
            );
            host.translate(&key)
                .unwrap_or_else(|| language.tg_name.to_owned())
        });
    }
    cache.entries = lang::LANGUAGES
        .iter()
        .map(|language| UiLanguageName {
            mc: language.mc,
            tg: language.tg,
            label: host
                .translate(&format!("chat_translate.lang.{}", language.mc))
                .unwrap_or_else(|| language.tg_name.to_owned()),
            target: targets[language.tg].clone(),
        })
        .collect();
    cache.code = code;
}

fn refresh_player_names(host: &dyn ClientHost) {
    if let Some(tab) = host.client_session().client_tab_list() {
        let mut names: Vec<String> = tab
            .entries
            .into_iter()
            .map(|entry| entry.name)
            .filter(|name| !name.trim().is_empty())
            .collect();
        names.sort();
        names.dedup();
        *player_names().lock().unwrap() = names;
    }
}

fn local_player_name(host: &dyn ClientHost) -> Option<String> {
    let uuid = host.local_player()?.uuid();
    host.client_session()
        .client_tab_list()?
        .entries
        .into_iter()
        .find(|entry| entry.uuid == uuid)
        .map(|entry| entry.name)
}

fn chinese_language(traditional: bool) -> lang::Language {
    let tg = if traditional { "zh-Hant" } else { "zh-Hans" };
    lang::LANGUAGES
        .iter()
        .copied()
        .find(|language| language.tg == tg)
        .unwrap_or(lang::LANGUAGES[0])
}

fn default_chinese_language() -> lang::Language {
    let traditional = ui_names()
        .lock()
        .map(|cache| cache.code == "zh_tw" || cache.code == "zh_hk")
        .unwrap_or(false);
    chinese_language(traditional)
}

fn language_alias_candidates() -> Vec<(String, lang::Language)> {
    let mut raw: Vec<(String, lang::Language)> = Vec::new();
    let han = chinese_language(false);
    let hant = chinese_language(true);
    let zh_default = default_chinese_language();
    for language in lang::LANGUAGES {
        raw.push((language.mc.to_owned(), *language));
        raw.push((language.mc.replace('_', "-"), *language));
        raw.push((language.tg.to_owned(), *language));
        raw.push((language.tg.replace('-', "_"), *language));
        raw.push((language.tg_name.to_owned(), *language));
        if !language.tg.starts_with("zh-")
            && let Some(base) = language.tg_name.split(" (").next()
        {
            raw.push((base.to_owned(), *language));
        }
    }
    for alias in ["chinese", "中文", "zh"] {
        raw.push((alias.to_owned(), zh_default));
    }
    for alias in [
        "simplified chinese",
        "chinese (simplified)",
        "chinese simplified",
        "简体中文",
    ] {
        raw.push((alias.to_owned(), han));
    }
    for alias in [
        "traditional chinese",
        "chinese (traditional)",
        "chinese traditional",
        "繁体中文",
        "繁體中文",
    ] {
        raw.push((alias.to_owned(), hant));
    }
    if let Ok(cache) = ui_names().lock() {
        for entry in &cache.entries {
            if let Some(language) = lang::LANGUAGES
                .iter()
                .copied()
                .find(|language| language.mc == entry.mc)
            {
                raw.push((entry.target.clone(), language));
                raw.push((entry.label.clone(), language));
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (name, language) in raw {
        let key = name.trim().to_lowercase();
        if key.is_empty() || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push((name, language));
    }
    out
}

fn resolve_language_name(raw: &str) -> Option<lang::Language> {
    let needle = raw.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let normalized = needle.replace('-', "_");
    for language in lang::LANGUAGES {
        if language.mc.eq_ignore_ascii_case(&normalized) {
            return Some(*language);
        }
    }
    for language in lang::LANGUAGES {
        if language.tg.eq_ignore_ascii_case(&needle)
            || language.tg.to_ascii_lowercase().replace('-', "_") == normalized
        {
            return Some(*language);
        }
    }
    for (name, language) in language_alias_candidates() {
        if name.trim().to_lowercase() == needle {
            return Some(language);
        }
    }
    None
}

fn ci_prefix_len(input: &str, candidate: &str) -> Option<usize> {
    if candidate.is_empty() {
        return None;
    }
    let count = candidate.chars().count();
    let mut matched = 0usize;
    let mut end = 0usize;
    let mut cand = candidate.chars();
    for (index, ch) in input.char_indices() {
        let Some(expected) = cand.next() else {
            break;
        };
        if ch.to_lowercase().collect::<String>() != expected.to_lowercase().collect::<String>() {
            return None;
        }
        matched += 1;
        end = index + ch.len_utf8();
    }
    (matched == count).then_some(end)
}

fn parse_quoted_at(input: &str) -> Result<(String, usize), String> {
    let mut chars = input.char_indices();
    let (_, quote) = chars
        .next()
        .ok_or_else(|| "Missing quoted language.".to_owned())?;
    let mut out = String::new();
    let mut escaped = false;
    for (index, ch) in chars {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return Ok((out, index + ch.len_utf8()));
        } else {
            out.push(ch);
        }
    }
    Err("Unterminated quoted language.".to_owned())
}

const TS_USAGE: &str = "Usage: /ts [@player] [#language] <message>";

fn parse_hash_language(rest: &str) -> Result<(lang::Language, usize), String> {
    let first = rest.chars().next().ok_or_else(|| TS_USAGE.to_owned())?;
    if first == '"' || first == '\'' {
        let (name, consumed) = parse_quoted_at(rest)?;
        if consumed < rest.len()
            && !rest[consumed..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
        {
            return Err(TS_USAGE.to_owned());
        }
        let language = resolve_language_name(&name)
            .ok_or_else(|| format!("Unknown language '#{name}'. Type # to see choices."))?;
        return Ok((language, consumed));
    }
    let mut best: Option<(usize, lang::Language)> = None;
    for (name, language) in language_alias_candidates() {
        if let Some(len) = ci_prefix_len(rest, &name)
            && (len == rest.len() || rest[len..].chars().next().is_some_and(char::is_whitespace))
            && best.is_none_or(|(best_len, _)| len > best_len)
        {
            best = Some((len, language));
        }
    }
    if let Some((len, language)) = best {
        return Ok((language, len));
    }
    let token = rest.split_whitespace().next().unwrap_or("");
    Err(format!(
        "Unknown language '#{token}'. Type # to see choices."
    ))
}

fn valid_player_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 32
        && name
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.'))
}

fn parse_player_token(rest: &str) -> Result<(String, usize), String> {
    if rest.chars().next().is_none_or(char::is_whitespace) {
        return Err("Invalid player '@'.".to_owned());
    }
    let token = rest.split_whitespace().next().unwrap_or("");
    if !valid_player_name(token) {
        return Err(format!("Invalid player '@{token}'."));
    }
    Ok((token.to_owned(), token.len()))
}

#[derive(Clone, Debug)]
struct ParsedTsArgs {
    player: Option<String>,
    language: Option<lang::Language>,
    message: String,
}

fn parse_ts_args(input: &str) -> Result<ParsedTsArgs, String> {
    let mut rest = input.trim_start();
    let mut player = None;
    let mut language = None;
    while !rest.is_empty() {
        if rest == "--"
            || (rest.starts_with("--") && rest[2..].chars().next().is_some_and(char::is_whitespace))
        {
            rest = rest[2..].trim_start();
            break;
        }
        if let Some(after) = rest.strip_prefix('@') {
            if player.is_some() {
                return Err(format!("Only one @player is allowed. {TS_USAGE}"));
            }
            let (name, used) = parse_player_token(after)?;
            player = Some(name);
            rest = after[used..].trim_start();
            continue;
        }
        if let Some(after) = rest.strip_prefix('#') {
            if language.is_some() {
                return Err(format!("Only one #language is allowed. {TS_USAGE}"));
            }
            let (lang, used) = parse_hash_language(after)?;
            language = Some(lang);
            rest = after[used..].trim_start();
            continue;
        }
        break;
    }
    let message = rest.trim().to_owned();
    if message.is_empty() {
        return Err(TS_USAGE.to_owned());
    }
    Ok(ParsedTsArgs {
        player,
        language,
        message,
    })
}

fn current_control_token(prefix: &str) -> Option<(usize, &str)> {
    if prefix.is_empty() || prefix.chars().last().is_some_and(char::is_whitespace) {
        return None;
    }
    let mut tokens: Vec<(usize, &str)> = Vec::new();
    let mut index = 0usize;
    while index < prefix.len() {
        while index < prefix.len() {
            let ch = prefix[index..].chars().next()?;
            if ch.is_whitespace() {
                index += ch.len_utf8();
            } else {
                break;
            }
        }
        if index >= prefix.len() {
            break;
        }
        let start = index;
        let mut quote: Option<char> = None;
        while index < prefix.len() {
            let ch = prefix[index..].chars().next()?;
            if let Some(delimiter) = quote {
                if ch == '\\' {
                    index += ch.len_utf8();
                    if index < prefix.len() {
                        index += prefix[index..].chars().next()?.len_utf8();
                    }
                } else {
                    index += ch.len_utf8();
                    if ch == delimiter {
                        quote = None;
                    }
                }
                continue;
            }
            if ch == '"' || ch == '\'' {
                quote = Some(ch);
                index += ch.len_utf8();
            } else if ch.is_whitespace() {
                break;
            } else {
                index += ch.len_utf8();
            }
        }
        tokens.push((start, &prefix[start..index]));
    }
    let &(start, token) = tokens.last()?;
    let mut in_controls = true;
    for &(_, previous) in tokens.iter().take(tokens.len() - 1) {
        if previous == "--"
            || !((previous.starts_with('@') && previous.len() > 1)
                || (previous.starts_with('#') && previous.len() > 1))
        {
            in_controls = false;
            break;
        }
    }
    in_controls.then_some((start, token))
}

fn unescape_plain(input: &str) -> String {
    let mut out = String::new();
    let mut escaped = false;
    for ch in input.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    out
}

fn target_choices() -> Vec<(lang::Language, String)> {
    let cache = ui_names().lock().unwrap();
    let mut out = Vec::new();
    let mut seen: Vec<&'static str> = Vec::new();
    if !cache.entries.is_empty() {
        for entry in &cache.entries {
            if seen.contains(&entry.tg) {
                continue;
            }
            seen.push(entry.tg);
            if let Some(language) = lang::LANGUAGES
                .iter()
                .copied()
                .find(|language| language.tg == entry.tg)
            {
                out.push((language, entry.target.clone()));
            }
        }
    } else {
        for language in lang::LANGUAGES {
            if seen.contains(&language.tg) {
                continue;
            }
            seen.push(language.tg);
            out.push((*language, language.tg_name.to_owned()));
        }
    }
    out
}

fn target_aliases(language: lang::Language) -> Vec<String> {
    let mut aliases = vec![
        language.mc.to_owned(),
        language.mc.replace('_', "-"),
        language.tg.to_owned(),
        language.tg.replace('-', "_"),
        language.tg_name.to_owned(),
    ];
    if !language.tg.starts_with("zh-")
        && let Some(base) = language.tg_name.split(" (").next()
    {
        aliases.push(base.to_owned());
    }
    match language.tg {
        "zh-Hans" => aliases.extend(
            [
                "chinese",
                "zh",
                "simplified chinese",
                "chinese (simplified)",
                "chinese simplified",
                "简体中文",
            ]
            .into_iter()
            .map(str::to_owned),
        ),
        "zh-Hant" => aliases.extend(
            [
                "traditional chinese",
                "chinese (traditional)",
                "chinese traditional",
                "繁体中文",
                "繁體中文",
            ]
            .into_iter()
            .map(str::to_owned),
        ),
        _ => {}
    }
    aliases
}

fn format_language_suggestion(name: &str, force_quote: bool) -> String {
    let needs_quote = force_quote
        || name.chars().any(char::is_whitespace)
        || name
            .chars()
            .any(|ch| matches!(ch, '"' | '\'' | '\\' | '@' | '#'));
    if needs_quote {
        format!("#\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("#{name}")
    }
}

fn language_suggestions(start: usize, needle: &str, force_quote: bool) -> Vec<CommandSuggestion> {
    let needle = needle.to_lowercase();
    let mut suggestions = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (language, localized) in target_choices() {
        let localized_lower = localized.to_lowercase();
        let mut choice: Option<(String, String)> = None;
        if needle.is_empty() || localized_lower.starts_with(&needle) {
            choice = Some((localized.clone(), language.tg.to_owned()));
        } else {
            let mut best: Option<String> = None;
            for alias in target_aliases(language) {
                if alias.to_lowercase().starts_with(&needle)
                    && best
                        .as_ref()
                        .is_none_or(|current| alias.chars().count() < current.chars().count())
                {
                    best = Some(alias);
                }
            }
            if let Some(alias) = best {
                choice = Some((alias, localized.clone()));
            }
        }
        if let Some((text, tooltip)) = choice {
            let text = format_language_suggestion(&text, force_quote);
            if seen.contains(&text) {
                continue;
            }
            seen.push(text.clone());
            suggestions.push(CommandSuggestion::with_tooltip(text, tooltip).replacing_from(start));
        }
    }
    suggestions
}

fn player_suggestion_candidates() -> Vec<String> {
    let mut names = player_names()
        .lock()
        .map(|names| names.clone())
        .unwrap_or_default();
    {
        let history = history().lock().unwrap();
        for entry in history.iter() {
            names.push(entry.sender.clone());
        }
    }
    {
        let private = private_history().lock().unwrap();
        for (peer, entries) in private.iter() {
            names.push(peer.clone());
            for entry in entries.iter() {
                names.push(entry.sender.clone());
            }
        }
    }
    names.retain(|name| valid_player_name(name) && name != "me");
    names.sort();
    names.dedup();
    names
}

fn player_suggestions(start: usize, needle: &str) -> Vec<CommandSuggestion> {
    let needle = needle.to_lowercase();
    player_suggestion_candidates()
        .into_iter()
        .filter(|name| name.to_lowercase().starts_with(&needle))
        .map(|name| CommandSuggestion::new(format!("@{name}")).replacing_from(start))
        .collect()
}

fn ts_suggestions(prefix: &str) -> Vec<CommandSuggestion> {
    let Some((start, token)) = current_control_token(prefix) else {
        return Vec::new();
    };
    if let Some(rest) = token.strip_prefix('#') {
        let (needle, force_quote) = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let body = rest.strip_prefix(quote).unwrap_or(rest);
                let body = body.strip_suffix(quote).unwrap_or(body);
                (unescape_plain(body), true)
            }
            _ => (rest.to_owned(), false),
        };
        language_suggestions(start, &needle, force_quote)
    } else if let Some(rest) = token.strip_prefix('@') {
        player_suggestions(start, rest)
    } else {
        Vec::new()
    }
}

struct TsArgument;

impl CommandArgumentType for TsArgument {
    fn kind(&self) -> CommandArgumentKind {
        CommandArgumentKind::Greedy
    }

    fn parse(&self, input: &str) -> Result<String, CommandArgumentError> {
        parse_ts_args(input)
            .map(|_| input.to_owned())
            .map_err(|error| CommandArgumentError::new(Text::literal(error)))
    }

    fn suggest(&self, _sender: Option<&CommandSender>, prefix: &str) -> Vec<CommandSuggestion> {
        ts_suggestions(prefix)
    }
}

fn char_units(c: char) -> usize {
    let cp = c as u32;
    if c.is_control() {
        0
    } else if (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE30..=0xFE4F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F300..=0x1FAFF).contains(&cp)
        || (0x20000..=0x3FFFD).contains(&cp)
    {
        2
    } else {
        1
    }
}

/// Collapse an original chat line to one logical line for the folded view.
fn fold_line(text: &str) -> String {
    let one_line: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    if one_line.chars().map(char_units).sum::<usize>() <= FOLDED_ORIGINAL_UNITS {
        return one_line;
    }
    let mut shortened = String::new();
    let mut units = 0;
    for c in one_line.chars() {
        let u = char_units(c);
        if units + u > FOLDED_ORIGINAL_UNITS - 1 {
            break;
        }
        shortened.push(c);
        units += u;
    }
    shortened.push('…');
    shortened
}

/// The message body of a chat component. A chat type's `plain()` is its key
/// when the server sent no fallback; its last argument is the actual text
/// (`chat.type.text` is `<player> <message>`, `chat.type.announcement` is
/// `[source] <message>`).
fn message_body(text: &Text) -> String {
    match &text.content {
        TextContent::Translatable {
            fallback: Some(_), ..
        } => text.plain(),
        TextContent::Translatable { arguments, .. } => arguments
            .last()
            .map(message_body)
            .unwrap_or_else(|| text.plain()),
        _ => text.plain(),
    }
}

fn translated_line(original: &Text, source: &str, translated: &str) -> Text {
    let mut replaced = original.clone();
    if replace_literal(&mut replaced, source, translated) {
        replaced
    } else {
        Text::literal(translated)
    }
}

fn is_server_announcement(chat_type: Option<&str>) -> bool {
    chat_type.is_none() || chat_type == Some("minecraft:say_command")
}

/// Server announcements and messages without player chat info are the system
/// side of chat. Ordinary player chat keeps its own chat type and player info.
fn is_system_message(chat_type: Option<&str>, has_player_message: bool) -> bool {
    !has_player_message || is_server_announcement(chat_type)
}

fn message_key(text: &Text) -> Option<&str> {
    match &text.content {
        TextContent::Translatable { key, .. } => Some(key.as_str()),
        _ => None,
    }
}

fn is_private_incoming_chat(chat_type: Option<&str>, text: &Text) -> bool {
    chat_type.is_some_and(|chat_type| chat_type.ends_with("msg_command_incoming"))
        || message_key(text) == Some("commands.message.display.incoming")
}

fn is_private_outgoing_chat(chat_type: Option<&str>, text: &Text) -> bool {
    chat_type.is_some_and(|chat_type| chat_type.ends_with("msg_command_outgoing"))
        || message_key(text) == Some("commands.message.display.outgoing")
}

/// The peer and the message body of a private-message line. Vanilla uses
/// `commands.message.display.incoming/outgoing` with `[peer, message]`.
fn private_peer_and_body(text: &Text) -> Option<(String, String)> {
    if let TextContent::Translatable { key, arguments, .. } = &text.content
        && (key == "commands.message.display.incoming"
            || key == "commands.message.display.outgoing")
    {
        let peer = arguments.first()?.plain().trim().to_owned();
        let body = arguments.last()?.plain().trim().to_owned();
        if !peer.is_empty() && !body.is_empty() {
            return Some((peer, body));
        }
    }
    let body = message_body(text).trim().to_owned();
    if body.is_empty() {
        return None;
    }
    let plain = text.plain();
    let peer = extract_sender(&plain, &body)?;
    Some((peer, body))
}

/// One translation target: the name and code sent to the model.
#[derive(Clone, Debug)]
struct Target {
    name: String,
    code: String,
}

/// A finished worker request.
struct TranslationResult {
    tag: String,
    result: Result<String, String>,
}

/// A chat line waiting for its translation.
enum Pending {
    Incoming {
        tag: String,
        original: Box<Text>,
        source: String,
        show_original: bool,
        fold_original: bool,
        player: bool,
    },
    Outgoing {
        tag: String,
        original: String,
        show_echo: bool,
        recipient: Option<String>,
        language_label: Option<String>,
    },
}

struct Channel {
    tx: Mutex<Sender<TranslationResult>>,
    rx: Mutex<Receiver<TranslationResult>>,
}

static CHANNEL: OnceLock<Channel> = OnceLock::new();
static PENDING: OnceLock<Mutex<HashMap<String, Pending>>> = OnceLock::new();
static NEXT_TAG: AtomicU64 = AtomicU64::new(1);

fn channel() -> &'static Channel {
    CHANNEL.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        Channel {
            tx: Mutex::new(tx),
            rx: Mutex::new(rx),
        }
    })
}

fn pending() -> &'static Mutex<HashMap<String, Pending>> {
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_tag() -> String {
    format!(
        "chat_translate_{}",
        NEXT_TAG.fetch_add(1, Ordering::Relaxed)
    )
}

fn target_for_language(language: lang::Language) -> Target {
    Target {
        name: language.tg_name.to_owned(),
        code: language.tg.to_owned(),
    }
}

fn send_target(host: &dyn ClientHost) -> Target {
    let index = host.setting_choice("send_language").unwrap_or(0) as usize;
    let language = lang::LANGUAGES
        .get(index)
        .copied()
        .unwrap_or(lang::LANGUAGES[0]);
    target_for_language(language)
}

fn read_target(host: &dyn ClientHost) -> Target {
    let index = host.setting_choice("read_language").unwrap_or(0) as usize;
    let language = if index == 0 {
        let ui = host
            .client_session()
            .client_language()
            .unwrap_or_else(|| "en_us".to_owned());
        lang::by_mc(&ui).copied().unwrap_or(lang::LANGUAGES[0])
    } else {
        lang::LANGUAGES
            .get(index - 1)
            .copied()
            .unwrap_or(lang::LANGUAGES[0])
    };
    target_for_language(language)
}

fn model_id(host: &dyn ClientHost) -> String {
    let index = host.setting_choice("model_id").unwrap_or(0) as usize;
    let discovered = DISCOVERED_MODELS
        .get()
        .map_or(&[][..], |models| models.as_slice());
    resolve_model_index(index, discovered)
}

fn resolve_model_index(index: usize, discovered: &[String]) -> String {
    let static_len = lang::MODELS.len();
    if index < static_len {
        lang::model_id(index).to_owned()
    } else {
        discovered
            .get(index - static_len)
            .cloned()
            .unwrap_or_else(|| lang::DEFAULT_MODEL.to_owned())
    }
}

fn model_size_b(id: &str) -> Option<f32> {
    let lower = id.to_ascii_lowercase();
    for token in lower.split(|c: char| !c.is_ascii_alphanumeric() && c != '.') {
        if let Some(size) = token
            .strip_suffix('b')
            .and_then(|digits| digits.parse::<f32>().ok())
        {
            return Some(size);
        }
    }
    None
}

/// Rank installed models: our Minecraft fine-tune first, then common
/// translation-model families by ascending parameter size, then the rest.
fn model_rank(id: &str) -> (u8, u32, String) {
    if id == lang::RECOMMENDED_MODEL || id.to_ascii_lowercase().starts_with("hy-mt3-1.8b-mc") {
        return (0, 0, id.to_owned());
    }
    let lower = id.to_ascii_lowercase();
    let known = lower.starts_with("hy-mt3")
        || lower.starts_with("translategemma")
        || lower.starts_with("aya-expanse")
        || lower.starts_with("qwen");
    if known {
        let size = model_size_b(id).unwrap_or(f32::MAX);
        (1, (size * 10.0).round() as u32, id.to_owned())
    } else {
        (2, u32::MAX, id.to_owned())
    }
}

fn preferred_model_id(available: &[String]) -> String {
    if available.is_empty() {
        return lang::DEFAULT_MODEL.to_owned();
    }
    available
        .iter()
        .min_by_key(|id| model_rank(id))
        .cloned()
        .unwrap_or_else(|| lang::DEFAULT_MODEL.to_owned())
}

fn model_choice_index(id: &str, discovered: &[String]) -> Option<usize> {
    if let Some((index, _)) = lang::MODELS
        .iter()
        .enumerate()
        .find(|(_, (mid, _))| *mid == id)
    {
        return Some(index);
    }
    discovered
        .iter()
        .position(|candidate| candidate == id)
        .map(|offset| lang::MODELS.len() + offset)
}

fn discover_models() -> Vec<String> {
    let config = http::ApiConfig::from_env();
    let mut urls: Vec<String> = Vec::new();
    let mut push = |url: String| {
        let url = url.trim().trim_end_matches('/').to_owned();
        if !url.is_empty() && !urls.contains(&url) {
            urls.push(url);
        }
    };
    push(config.base_url.clone());
    for port in SCAN_PORTS {
        push(format!("http://127.0.0.1:{port}/v1"));
    }
    if let Ok(extra) = std::env::var("CHAT_TRANSLATE_SCAN_URLS") {
        for url in extra.split(',') {
            push(url.to_owned());
        }
    }
    let mut found = Vec::new();
    for url in urls {
        if found.len() >= MAX_DISCOVERED_MODELS {
            break;
        }
        let key = discovery_api_key(&url, &config.base_url, &config.api_key);
        if let Ok(ids) = http::list_models(&url, key) {
            for id in ids {
                if !found.contains(&id) {
                    found.push(id);
                    if found.len() >= MAX_DISCOVERED_MODELS {
                        break;
                    }
                }
            }
        }
    }
    found.sort();
    found
}

/// Only the configured API endpoint may receive `OPENAI_API_KEY`. The other
/// startup-probe URLs are local gateways the player did not authorize.
fn discovery_api_key<'a>(url: &str, base_url: &str, api_key: &'a str) -> &'a str {
    let base = base_url.trim().trim_end_matches('/');
    let url = url.trim().trim_end_matches('/');
    if !base.is_empty() && url == base {
        api_key
    } else {
        ""
    }
}

fn spawn_translate(
    tag: String,
    text: String,
    target: Target,
    model: String,
    context: ContextSnapshot,
) {
    let config = http::ApiConfig::from_env();
    std::thread::spawn(move || {
        let chat_context = if context.is_empty() {
            None
        } else {
            Some(http::ChatContext {
                recent: &context.recent,
                active_ids: &context.active_ids,
            })
        };
        let result = http::translate(
            &config,
            &model,
            &target.name,
            &target.code,
            &text,
            chat_context.as_ref(),
        )
        .map_err(|err| {
            let lower = err.to_ascii_lowercase();
            if lower.contains("not found") || lower.contains("404") {
                format!(
                    "{err} (model '{model}' is not available locally; import it with ollama create)"
                )
            } else {
                err
            }
        });
        let _ = channel()
            .tx
            .lock()
            .unwrap()
            .send(TranslationResult { tag, result });
    });
}

/// Replace `from` with `to` in the literal parts of a component tree. This
/// keeps a player's name and the server's decorations while replacing only
/// the message body.
fn replace_literal(text: &mut Text, from: &str, to: &str) -> bool {
    let mut changed = false;
    match &mut text.content {
        TextContent::Literal(value) => {
            if value.contains(from) {
                *value = value.replace(from, to);
                changed = true;
            }
        }
        TextContent::Translatable {
            fallback,
            arguments,
            ..
        } => {
            if let Some(fallback) = fallback
                && fallback.contains(from)
            {
                *fallback = fallback.replace(from, to);
                changed = true;
            }
            for argument in arguments {
                changed |= replace_literal(argument, from, to);
            }
        }
        _ => {}
    }
    for child in &mut text.children {
        changed |= replace_literal(child, from, to);
    }
    changed
}

fn apply_result(host: &mut dyn ClientHost, result: TranslationResult) {
    let Some(pending) = pending().lock().unwrap().remove(&result.tag) else {
        return;
    };
    match pending {
        Pending::Incoming {
            tag,
            original,
            source,
            show_original,
            fold_original,
            player,
        } => {
            let original = *original;
            match result.result {
                Ok(translated) => {
                    let same = translated.trim().eq_ignore_ascii_case(source.trim());
                    let line = if same {
                        if show_original || player {
                            original
                        } else {
                            Text::literal(source)
                        }
                    } else if show_original {
                        if fold_original {
                            let mut gray = Text::literal(fold_line(&source));
                            gray.style.color = Some("gray".to_owned());
                            Text::literal("")
                                .append(gray)
                                .append(Text::literal("\n"))
                                .append(translated_line(&original, &source, &translated))
                        } else if player {
                            let translated = translated_line(&original, &source, &translated);
                            original.append(Text::literal("\n")).append(translated)
                        } else {
                            original
                                .append(Text::literal("\n"))
                                .append(Text::literal(translated))
                        }
                    } else if player {
                        translated_line(&original, &source, &translated)
                    } else {
                        Text::literal(translated)
                    };
                    let _ = host.chat_line_tagged(&tag, line);
                }
                Err(_) => {
                    if !show_original {
                        if player {
                            let _ = host.chat_line_tagged(&tag, original);
                        } else {
                            let _ = host.chat_line_tagged(&tag, Text::literal(source));
                        }
                    }
                }
            }
        }
        Pending::Outgoing {
            tag,
            original,
            show_echo,
            recipient,
            language_label,
        } => match result.result {
            Ok(translated) => {
                let payload = match &recipient {
                    Some(player) => format!("/msg {player} {translated}"),
                    None => translated.clone(),
                };
                match host.send_chat(&payload) {
                    Ok(()) => {
                        if let Some(player) = &recipient {
                            let sender =
                                local_player_name(&*host).unwrap_or_else(|| "You".to_owned());
                            record_private_history(player, &sender, &translated);
                        }
                        if show_echo {
                            let mut tags = Vec::new();
                            if let Some(player) = &recipient {
                                tags.push(format!("→ {player}"));
                            }
                            if let Some(label) = &language_label {
                                tags.push(label.clone());
                            }
                            let prefix = if tags.is_empty() {
                                "[translate]".to_owned()
                            } else {
                                format!("[translate {}]", tags.join(" "))
                            };
                            let line = format!("{prefix} {original} → {translated}");
                            let _ = host.chat_line_tagged(&tag, Text::literal(line));
                        }
                    }
                    Err(error) => {
                        let _ = host.chat_line(Text::literal(format!("[chat_translate] {error}")));
                    }
                }
            }
            Err(error) => {
                let _ = host.chat_line(Text::literal(format!("[chat_translate] {error}")));
            }
        },
    }
}

#[derive(Default)]
struct ChatTranslate;

#[mod_api::horizon_mod]
impl Hooks for ChatTranslate {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        registrar.register_command_argument("chat_translate:ts_args", TsArgument);
        let send_options: Vec<String> = lang::LANGUAGES
            .iter()
            .map(|language| format!("chat_translate.lang.{}", language.mc))
            .collect();
        let mut read_options = vec!["chat_translate.lang.follow_ui".to_owned()];
        read_options.extend(send_options.iter().cloned());
        let mut model_options: Vec<String> = lang::MODELS
            .iter()
            .map(|(_, label)| (*label).to_owned())
            .collect();
        let available = discover_models();
        let discovered: Vec<String> = available
            .iter()
            .filter(|id| {
                !lang::MODELS
                    .iter()
                    .any(|(static_id, _)| *static_id == id.as_str())
            })
            .cloned()
            .collect();
        model_options.extend(discovered.iter().cloned());
        let default_model = preferred_model_id(&available);
        let default_index = model_choice_index(&default_model, &discovered).unwrap_or(0);
        let _ = DISCOVERED_MODELS.set(discovered);

        let _ = registrar.register_setting(
            SettingSpec::toggle("enabled", "chat_translate.setting.enabled", true)
                .tooltip("chat_translate.setting.enabled.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle(
                "show_original",
                "chat_translate.setting.show_original",
                true,
            )
            .tooltip("chat_translate.setting.show_original.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle(
                "fold_original",
                "chat_translate.setting.fold_original",
                true,
            )
            .tooltip("chat_translate.setting.fold_original.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle(
                "translate_system",
                "chat_translate.setting.translate_system",
                true,
            )
            .tooltip("chat_translate.setting.translate_system.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle("show_echo", "chat_translate.setting.show_echo", false)
                .tooltip("chat_translate.setting.show_echo.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::choice(
                "send_language",
                "chat_translate.setting.send_language",
                send_options,
                0,
            )
            .tooltip("chat_translate.setting.send_language.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::choice(
                "read_language",
                "chat_translate.setting.read_language",
                read_options,
                0,
            )
            .tooltip("chat_translate.setting.read_language.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::choice(
                "model_id",
                "chat_translate.setting.model_id",
                model_options,
                default_index,
            )
            .tooltip("chat_translate.setting.model_id.tooltip"),
        );
    }

    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event
            .commands
            .push(Command::new("translate <args:chat_translate:ts_args>"));
        event
            .commands
            .push(Command::new("ts <args:chat_translate:ts_args>"));
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let Some(invocation) = host
            .client_session()
            .client_command_invocation(event.command)
        else {
            return Flow::Continue;
        };
        if !matches!(
            invocation.literals.first().map(String::as_str),
            Some("translate") | Some("ts")
        ) {
            return Flow::Continue;
        }
        if !host.setting_bool("enabled").unwrap_or(true) {
            let _ = host.chat_line(Text::literal("[chat_translate] Chat Translate is off."));
            return Flow::Cancel;
        }
        let raw = match invocation.argument("args") {
            Some(CommandArgumentValue::Custom { value, .. }) => value.clone(),
            Some(CommandArgumentValue::String(value)) => value.clone(),
            _ => return Flow::Continue,
        };
        let parsed = match parse_ts_args(&raw) {
            Ok(parsed) => parsed,
            Err(error) => {
                let _ = host.chat_line(Text::literal(format!("[chat_translate] {error}")));
                return Flow::Cancel;
            }
        };
        let target = parsed
            .language
            .map(target_for_language)
            .unwrap_or_else(|| send_target(&*host));
        let model = model_id(&*host);
        let tag = next_tag();
        let context = match &parsed.player {
            Some(player) => snapshot_private_context(player, Some(player)),
            None => snapshot_context(None),
        };
        let show_echo = host.setting_bool("show_echo").unwrap_or(false);
        pending().lock().unwrap().insert(
            tag.clone(),
            Pending::Outgoing {
                tag: tag.clone(),
                original: parsed.message.clone(),
                show_echo,
                recipient: parsed.player.clone(),
                language_label: parsed.language.map(|language| language.tg_name.to_owned()),
            },
        );
        spawn_translate(tag, parsed.message, target, model, context);
        Flow::Cancel
    }

    fn client_chat_received(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientChatReceivedEvent<'_>,
    ) -> Flow {
        if !host.setting_bool("enabled").unwrap_or(true) {
            return Flow::Continue;
        }
        if event.overlay || event.cancelled {
            return Flow::Continue;
        }
        // Join/leave lines are localized by the client itself from
        // `multiplayer.player.*`; translating them just adds a paraphrase.
        if event.player_message.is_none()
            && let TextContent::Translatable { key, .. } = &event.message.content
            && key.starts_with("multiplayer.player.")
        {
            return Flow::Continue;
        }
        // Private messages are player-to-player chat. They have no signed
        // `player_message`, but must translate without the system-message
        // toggle and always keep their "X whispers to you:" decoration.
        if is_private_outgoing_chat(event.chat_type, event.message)
            && let Some((peer, body)) = private_peer_and_body(event.message)
        {
            let clipped: String = body.chars().take(CONTEXT_MESSAGE_CHARS).collect();
            let sender = local_player_name(&*host).unwrap_or_else(|| "You".to_owned());
            record_private_history(&peer, &sender, &clipped);
            return Flow::Continue;
        }
        if is_private_incoming_chat(event.chat_type, event.message)
            && let Some((peer, body)) = private_peer_and_body(event.message)
        {
            if body.is_empty()
                || body.chars().count() > MAX_CHAT_CHARS
                || !body.chars().any(char::is_alphabetic)
            {
                return Flow::Continue;
            }
            let context = snapshot_private_context(&peer, Some(&peer));
            let clipped: String = body.chars().take(CONTEXT_MESSAGE_CHARS).collect();
            record_private_history(&peer, &peer, &clipped);
            let target = read_target(&*host);
            let model = model_id(&*host);
            let show_original = host.setting_bool("show_original").unwrap_or(true);
            let fold_original = host.setting_bool("fold_original").unwrap_or(true);
            let tag = next_tag();
            let original = event.message.clone();
            if host.chat_line_tagged(&tag, original.clone()).is_err() {
                return Flow::Continue;
            }
            pending().lock().unwrap().insert(
                tag.clone(),
                Pending::Incoming {
                    tag: tag.clone(),
                    original: Box::new(original),
                    source: body.clone(),
                    show_original,
                    fold_original,
                    player: true,
                },
            );
            spawn_translate(tag, body, target, model, context);
            return Flow::Cancel;
        }
        // Keep a short recent-history ring for later translation requests,
        // including the local player's own chat (skipped for translation below).
        let player_chat = event.player_message.map(|player| {
            let source = player
                .unsigned_content
                .as_ref()
                .map(Text::plain)
                .unwrap_or_else(|| player.body.clone());
            let source = source.trim().to_owned();
            let sender = extract_sender(&event.message.plain(), &source);
            (source, sender)
        });
        let current_sender = player_chat
            .as_ref()
            .and_then(|(_, sender)| sender.as_deref());
        let context = snapshot_context(current_sender);
        if let Some((source, Some(sender))) = &player_chat
            && !source.is_empty()
            && source.chars().any(char::is_alphabetic)
        {
            let clipped: String = source.chars().take(CONTEXT_MESSAGE_CHARS).collect();
            record_history(sender, &clipped);
        }
        let own_server_message = is_server_announcement(event.chat_type);
        let system_message = is_system_message(event.chat_type, event.player_message.is_some());
        if system_message && !host.setting_bool("translate_system").unwrap_or(true) {
            return Flow::Continue;
        }
        // Skip the local player's own ordinary chat, but not a server
        // announcement they triggered with /say (`minecraft:say_command`) or
        // a disguised server line with no chat type: those should be
        // translated for their sender too. A normal player chat keeps its
        // own chat type (for example `minecraft:chat`).
        if let Some(local) = host.local_player()
            && event.sender != 0
            && event.sender == local.uuid()
            && !own_server_message
        {
            return Flow::Continue;
        }
        let source = if let Some(player) = event.player_message {
            player
                .unsigned_content
                .as_ref()
                .map(Text::plain)
                .unwrap_or_else(|| player.body.clone())
        } else {
            message_body(event.message)
        };
        let source = source.trim();
        if source.is_empty()
            || source.chars().count() > MAX_CHAT_CHARS
            || !source.chars().any(char::is_alphabetic)
        {
            return Flow::Continue;
        }
        let target = read_target(&*host);
        let model = model_id(&*host);
        let show_original = host.setting_bool("show_original").unwrap_or(true);
        let fold_original = host.setting_bool("fold_original").unwrap_or(true);
        let tag = next_tag();
        let original = event.message.clone();
        if host.chat_line_tagged(&tag, original.clone()).is_err() {
            return Flow::Continue;
        }
        pending().lock().unwrap().insert(
            tag.clone(),
            Pending::Incoming {
                tag: tag.clone(),
                original: Box::new(original),
                source: source.to_owned(),
                show_original,
                fold_original,
                player: event.player_message.is_some(),
            },
        );
        spawn_translate(tag, source.to_owned(), target, model, context);
        Flow::Cancel
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let results: Vec<TranslationResult> = {
            let receiver = channel().rx.lock().unwrap();
            receiver.try_iter().collect()
        };
        if !host.setting_bool("enabled").unwrap_or(true) {
            pending().lock().unwrap().clear();
            return;
        }
        refresh_ui_names(host);
        refresh_player_names(host);
        for result in results {
            apply_result(host, result);
        }
    }

    fn client_player_logging_out(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingOutEvent,
    ) {
        pending().lock().unwrap().clear();
        history().lock().unwrap().clear();
        private_history().lock().unwrap().clear();
        player_names().lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(sender: &str, message: &str) -> ContextEntry {
        ContextEntry {
            sender: sender.to_owned(),
            message: message.to_owned(),
            at: Instant::now(),
        }
    }

    #[test]
    fn extracts_senders_from_common_chat_formats() {
        assert_eq!(
            extract_sender("2Lost4Minecraft » 2 keys", "2 keys").as_deref(),
            Some("2Lost4Minecraft")
        );
        assert_eq!(
            extract_sender("<Alex> hello world", "hello world").as_deref(),
            Some("Alex")
        );
        assert_eq!(
            extract_sender("[VIP] Notch: hi there", "hi there").as_deref(),
            Some("Notch")
        );
        assert_eq!(
            extract_sender("[MVP+] Awin_x » näher", "näher").as_deref(),
            Some("Awin_x")
        );
        assert_eq!(extract_sender("hello world", "hello world"), None);
        assert_eq!(
            extract_sender("[CHAT] 2Lost4Minecraft » 2 keys", "2 keys").as_deref(),
            Some("2Lost4Minecraft")
        );
    }

    #[test]
    fn snapshot_keeps_last_four_messages_and_active_ids() {
        let mut h = VecDeque::new();
        for (sender, message) in [
            ("Old1", "one"),
            ("Old2", "two"),
            ("Alex", "three"),
            ("Alex", "four"),
            ("Notch", "five"),
            ("Alex", "six"),
        ] {
            h.push_back(entry(sender, message));
        }
        let snap = snapshot_from(&h, Some("NewPlayer"));
        assert_eq!(snap.recent.len(), 4);
        assert_eq!(snap.recent[0], ("Alex".to_owned(), "three".to_owned()));
        assert_eq!(snap.recent[3], ("Alex".to_owned(), "six".to_owned()));
        assert_eq!(
            snap.active_ids,
            vec!["NewPlayer", "Alex", "Notch", "Old2", "Old1"]
        );
        let no_current = snapshot_from(&h, None);
        assert_eq!(no_current.active_ids, vec!["Alex", "Notch", "Old2", "Old1"]);
    }

    #[test]
    fn replacing_a_body_keeps_the_decoration() {
        let mut line = Text::literal("<Alex> ").append(Text::literal("hello world"));
        assert!(replace_literal(&mut line, "hello world", "你好世界"));
        assert_eq!(line.plain(), "<Alex> 你好世界");
    }

    #[test]
    fn replacing_inside_translation_arguments_works() {
        let mut line = Text::translate(
            "chat.type.text",
            vec![Text::literal("Alex"), Text::literal("hello world")],
        );
        assert!(replace_literal(&mut line, "hello world", "你好世界"));
        assert_eq!(line.plain(), "chat.type.text");
    }

    #[test]
    fn folding_an_original_keeps_one_line() {
        assert_eq!(fold_line("one\ntwo\rthree"), "one two three");
        let long = "x".repeat(FOLDED_ORIGINAL_UNITS + 20);
        let folded = fold_line(&long);
        assert_eq!(folded.chars().count(), FOLDED_ORIGINAL_UNITS);
        assert!(folded.ends_with('…'));
        let wide = "日".repeat(FOLDED_ORIGINAL_UNITS);
        let folded_wide = fold_line(&wide);
        assert_eq!(folded_wide.chars().count(), FOLDED_ORIGINAL_UNITS / 2);
        assert!(folded_wide.ends_with('…'));
    }

    #[test]
    fn a_chat_types_body_is_its_last_argument() {
        let chat = Text::translate(
            "chat.type.text",
            vec![Text::literal("Alex"), Text::literal("hello")],
        );
        assert_eq!(message_body(&chat), "hello");
        let announcement = Text::translate(
            "chat.type.announcement",
            vec![Text::literal("Server"), Text::literal("restart")],
        );
        assert_eq!(message_body(&announcement), "restart");
    }

    #[test]
    fn classifies_ordinary_player_chat_and_system_messages() {
        assert!(!is_system_message(Some("minecraft:chat"), true));
        assert!(is_system_message(Some("minecraft:say_command"), true));
        assert!(is_system_message(None, true));
        assert!(is_system_message(Some("minecraft:chat"), false));
    }

    #[test]
    fn resolves_static_and_discovered_model_indices() {
        let discovered = vec!["custom:latest".to_owned()];
        assert_eq!(resolve_model_index(0, &discovered), lang::model_id(0));
        assert_eq!(
            resolve_model_index(lang::MODELS.len(), &discovered),
            "custom:latest"
        );
        assert_eq!(
            resolve_model_index(lang::MODELS.len() + 99, &discovered),
            lang::DEFAULT_MODEL
        );
    }

    #[test]
    fn prefers_smallest_common_translation_model_or_first_available() {
        let mc = lang::RECOMMENDED_MODEL.to_owned();
        let all = vec![
            "qwen3.5:9b".to_owned(),
            mc.clone(),
            "translategemma:12b".to_owned(),
            "translategemma:4b".to_owned(),
        ];
        assert_eq!(preferred_model_id(&all), mc);
        assert_eq!(
            preferred_model_id(&[
                "translategemma:12b".to_owned(),
                "translategemma:4b".to_owned(),
                "qwen3.5:9b".to_owned()
            ]),
            "translategemma:4b"
        );
        assert_eq!(
            preferred_model_id(&["zzz:7b".to_owned(), "aaa:9b".to_owned()]),
            "aaa:9b"
        );
        assert_eq!(preferred_model_id(&[]), lang::DEFAULT_MODEL);
        assert_eq!(model_choice_index(&mc, &[]), Some(lang::MODELS.len() - 1));
        assert_eq!(
            model_choice_index("aaa:9b", &["aaa:9b".to_owned()]),
            Some(lang::MODELS.len())
        );
    }

    #[test]
    fn scans_common_openai_gateway_ports() {
        assert!(SCAN_PORTS.contains(&11434)); // Ollama
        assert!(SCAN_PORTS.contains(&3425)); // Magpie
        assert!(SCAN_PORTS.contains(&15721)); // CC Switch
    }

    #[test]
    fn discovery_sends_the_api_key_only_to_the_configured_base_url() {
        assert_eq!(
            discovery_api_key(
                "http://127.0.0.1:11434/v1/",
                "http://127.0.0.1:11434/v1",
                "test-token"
            ),
            "test-token"
        );
        assert_eq!(
            discovery_api_key(
                "http://127.0.0.1:3425/v1",
                "http://127.0.0.1:11434/v1",
                "test-token"
            ),
            ""
        );
        assert_eq!(
            discovery_api_key("http://example.invalid/v1", "", "test-token"),
            ""
        );
    }

    fn test_ui_entry(
        mc: &'static str,
        tg: &'static str,
        label: &str,
        target: &str,
    ) -> UiLanguageName {
        UiLanguageName {
            mc,
            tg,
            label: label.to_owned(),
            target: target.to_owned(),
        }
    }

    #[test]
    fn parses_ts_arguments_and_keeps_message_spaces() {
        let parsed = parse_ts_args("@Alice #ja 你好  世界， how are you?").unwrap();
        assert_eq!(parsed.player.as_deref(), Some("Alice"));
        assert_eq!(parsed.language.unwrap().tg, "ja");
        assert_eq!(parsed.message, "你好  世界， how are you?");

        let parsed = parse_ts_args("hello   world").unwrap();
        assert!(parsed.player.is_none());
        assert!(parsed.language.is_none());
        assert_eq!(parsed.message, "hello   world");

        let parsed = parse_ts_args("#en @Bob hello world").unwrap();
        assert_eq!(parsed.player.as_deref(), Some("Bob"));
        assert_eq!(parsed.language.unwrap().tg, "en");
        assert_eq!(parsed.message, "hello world");

        let parsed = parse_ts_args("-- #en @Bob hello").unwrap();
        assert!(parsed.player.is_none());
        assert!(parsed.language.is_none());
        assert_eq!(parsed.message, "#en @Bob hello");

        assert!(parse_ts_args("#notalanguage hi").is_err());
        assert!(parse_ts_args("#ja").is_err());
        assert!(parse_ts_args("@ Alice hi").is_err());
    }

    #[test]
    fn resolves_language_codes_aliases_and_ui_names() {
        let old = {
            let cache = ui_names().lock().unwrap();
            (cache.code.clone(), cache.entries.clone())
        };
        {
            let mut cache = ui_names().lock().unwrap();
            cache.code = "zh_cn".to_owned();
            cache.entries = vec![
                test_ui_entry("en_us", "en", "英语 (美国)", "英语"),
                test_ui_entry("es_es", "es", "西班牙语 (西班牙)", "西班牙语"),
                test_ui_entry("ru_ru", "ru", "俄语 (俄罗斯)", "俄语"),
                test_ui_entry("fr_fr", "fr", "法语 (法国)", "法语"),
                test_ui_entry("zh_cn", "zh-Hans", "简体中文 (中国)", "简体中文"),
                test_ui_entry("zh_tw", "zh-Hant", "繁体中文 (台湾)", "繁体中文"),
            ];
        }
        assert_eq!(resolve_language_name("es").unwrap().tg, "es");
        assert_eq!(resolve_language_name("zh-Hans").unwrap().tg, "zh-Hans");
        assert_eq!(resolve_language_name("zh-tw").unwrap().tg, "zh-Hant");
        assert_eq!(resolve_language_name("chinese").unwrap().tg, "zh-Hans");
        assert_eq!(
            resolve_language_name("Traditional Chinese").unwrap().tg,
            "zh-Hant"
        );
        assert_eq!(resolve_language_name("西班牙语").unwrap().tg, "es");
        assert_eq!(resolve_language_name("俄语").unwrap().tg, "ru");
        assert_eq!(resolve_language_name("繁体中文").unwrap().tg, "zh-Hant");

        let parsed = parse_ts_args("#西班牙语 hola  mundo").unwrap();
        assert_eq!(parsed.language.unwrap().tg, "es");
        assert_eq!(parsed.message, "hola  mundo");

        let parsed = parse_ts_args("#Traditional Chinese hello").unwrap();
        assert_eq!(parsed.language.unwrap().tg, "zh-Hant");
        assert_eq!(parsed.message, "hello");
        let parsed = parse_ts_args("#\"Traditional Chinese\" hello").unwrap();
        assert_eq!(parsed.language.unwrap().tg, "zh-Hant");
        assert_eq!(parsed.message, "hello");

        let suggestions = ts_suggestions("#");
        assert!(
            suggestions
                .iter()
                .any(|s| s.text == "#西班牙语" && s.tooltip.as_deref() == Some("es")),
            "suggestions: {suggestions:?}"
        );
        assert!(suggestions.iter().all(|s| s.replace_start == Some(0)));
        let suggestions = ts_suggestions("#es");
        assert!(
            suggestions
                .iter()
                .any(|s| s.text == "#es" && s.tooltip.as_deref() == Some("西班牙语")),
            "suggestions: {suggestions:?}"
        );
        assert!(ts_suggestions("#en hola #es").is_empty());

        {
            let mut cache = ui_names().lock().unwrap();
            cache.code = "en_us".to_owned();
            cache.entries = vec![
                test_ui_entry("en_us", "en", "English (United States)", "English"),
                test_ui_entry(
                    "zh_cn",
                    "zh-Hans",
                    "Simplified Chinese (China)",
                    "Simplified Chinese",
                ),
            ];
        }
        let suggestions = ts_suggestions("#simpl");
        assert!(
            suggestions
                .iter()
                .any(|s| s.text == "#\"Simplified Chinese\""),
            "suggestions: {suggestions:?}"
        );

        let mut cache = ui_names().lock().unwrap();
        cache.code = old.0;
        cache.entries = old.1;
    }

    #[test]
    fn private_messages_keep_peer_and_replace_only_the_body() {
        let line = Text::translate(
            "commands.message.display.incoming",
            vec![Text::literal("Alice"), Text::literal("hello world")],
        );
        assert_eq!(
            private_peer_and_body(&line),
            Some(("Alice".to_owned(), "hello world".to_owned()))
        );
        assert!(is_private_incoming_chat(
            Some("minecraft:msg_command_incoming"),
            &line
        ));
        let mut replaced = line.clone();
        assert!(replace_literal(&mut replaced, "hello world", "你好世界"));
        assert_eq!(message_body(&replaced), "你好世界");
        if let TextContent::Translatable { arguments, .. } = &replaced.content {
            assert_eq!(arguments[0].plain(), "Alice");
        } else {
            panic!("expected a translatable private message");
        }

        let outgoing = Text::translate(
            "commands.message.display.outgoing",
            vec![Text::literal("Bob"), Text::literal("see you")],
        );
        assert!(is_private_outgoing_chat(
            Some("minecraft:msg_command_outgoing"),
            &outgoing
        ));
        assert_eq!(
            private_peer_and_body(&outgoing),
            Some(("Bob".to_owned(), "see you".to_owned()))
        );
    }

    #[test]
    fn private_context_is_isolated_per_peer() {
        private_history().lock().unwrap().clear();
        record_private_history("Alice", "Alice", "secret one");
        record_private_history("Bob", "Bob", "secret two");
        let alice = snapshot_private_context("Alice", Some("Alice"));
        assert_eq!(
            alice.recent,
            vec![("Alice".to_owned(), "secret one".to_owned())]
        );
        assert_eq!(alice.active_ids, vec!["Alice"]);
        let bob = snapshot_private_context("Bob", Some("Bob"));
        assert_eq!(
            bob.recent,
            vec![("Bob".to_owned(), "secret two".to_owned())]
        );
        let public = snapshot_context(None);
        assert!(
            public
                .recent
                .iter()
                .all(|(_, message)| message != "secret one" && message != "secret two")
        );
        private_history().lock().unwrap().clear();
    }
}
